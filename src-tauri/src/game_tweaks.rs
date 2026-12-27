use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::Manager;

use crate::AppState;
use crate::dto::{
    CockpitFovPreset, CockpitHeadInertiaPreset, DataMixBaseSource, DataMixLiveState, DeployMode,
    GameTweaksConfig, GameTweaksStatus, ReflectionsQualityPreset, ShadowQualityPreset,
};
use crate::error::{ErrorCode, LauncherError};
use crate::mix::bml::{BmlDocument, BmlNode, parse_bml};
use crate::mix::{
    MAX_MIX_ARCHIVE_BYTES, MixArchive, decompress_entry, parse_mix, patch_bml_entry, serialize_mix,
};
use crate::settings::{default_settings_path, load_or_recover_corrupt_from_path, save_to_path};
use crate::staging::{
    DATA_MIX_RELATIVE_PATH, MAX_META_FILE_BYTES, MixFileSpec, StagingTxnRollback,
    VANILLA_DATA_MIX_SHA256, deploy_staged_file_atomic, ensure_vanilla_backup_for_spec,
    hard_link_paths, meta_dirs, restore_copy_only_atomic, staged_entry_for_data_mix,
};
use crate::win32_raii::{
    compute_file_sha256_hex, format_sha256_hex, is_wrc4_process_running, read_file_bounded,
    reject_reparse_point, remove_file_if_exists_clearing_readonly, write_bytes_atomic,
};

pub const TWEAKS_MANIFEST_SCHEMA_VERSION: u32 = 1;
const LAUNCHER_META_DIR: &str = "_wrc4_launcher";
const TWEAKS_SUBDIR: &str = "tweaks";
const COMPOSED_DATA_MIX_FILE: &str = "Data.mix.composed";
const TWEAKS_MANIFEST_FILE: &str = "tweaks_manifest.json";

const BML_INIT_PHASE: &str = r"DATA\FSM\INITPHASE.BML";
const BML_RENDER_PIPELINE: &str = r"DATA\RENDERPIPELINE_GAMEWORLD.BML";
const BML_RENDER_TARGETS: &str = r"DATA\RENDERTARGETCONFIGURATION.BML";
const BML_DIRT_PROPERTIES: &str = r"DATA\DIRTPROPERTIES.BML";
const BML_CAMERAS: &str = r"DATA\CAMERAS\CAMERAS.BML";

const ALLOWED_BML_TARGETS: [&str; 5] = [
    BML_INIT_PHASE,
    BML_RENDER_PIPELINE,
    BML_RENDER_TARGETS,
    BML_DIRT_PROPERTIES,
    BML_CAMERAS,
];

fn patch_allowlisted_bml_entry(
    archive: &mut MixArchive,
    target_path: &str,
    f: impl FnOnce(&mut BmlDocument) -> Result<(), LauncherError>,
) -> Result<(), LauncherError> {
    if !ALLOWED_BML_TARGETS
        .iter()
        .any(|allowed| allowed.eq_ignore_ascii_case(target_path))
    {
        return Err(LauncherError::new(
            ErrorCode::MixPatchFailed,
            format!("Refusing to patch non-allowlisted BML entry `{target_path}`"),
        ));
    }
    patch_bml_entry(archive, target_path, f)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TweaksManifest {
    pub schema_version: u32,
    pub base_source: DataMixBaseSource,
    pub base_sha256: String,
    pub composed_sha256: String,
    pub deploy_mode: DeployMode,
    pub applied_tweaks: GameTweaksConfig,
}

pub(crate) fn tweaks_paths(game_dir: &Path) -> (PathBuf, PathBuf, PathBuf) {
    let meta = game_dir.join(LAUNCHER_META_DIR);
    let composed_path = meta.join(TWEAKS_SUBDIR).join(COMPOSED_DATA_MIX_FILE);
    let manifest_path = meta.join(TWEAKS_MANIFEST_FILE);
    (meta, composed_path, manifest_path)
}

fn sha256_bytes_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let digest = hasher.finalize();
    format_sha256_hex(&digest)
}

pub(crate) fn load_tweaks_manifest(
    game_dir: &Path,
) -> Result<Option<TweaksManifest>, LauncherError> {
    let (_, _, manifest_path) = tweaks_paths(game_dir);
    reject_reparse_point(&manifest_path, ErrorCode::MixPatchFailed)?;
    match std::fs::symlink_metadata(&manifest_path) {
        Ok(_) => {}
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(err) => {
            return Err(LauncherError::new(
                ErrorCode::MixPatchFailed,
                "Failed to inspect tweaks_manifest.json",
            )
            .with_detail(format!("{}: {err}", manifest_path.display())));
        }
    }
    let bytes = read_file_bounded(
        &manifest_path,
        MAX_META_FILE_BYTES,
        ErrorCode::MixPatchFailed,
    )?;
    let raw = String::from_utf8(bytes).map_err(|err| {
        LauncherError::new(
            ErrorCode::MixPatchFailed,
            "tweaks_manifest.json is not valid UTF-8",
        )
        .with_detail(format!("{}: {err}", manifest_path.display()))
    })?;

    let manifest: TweaksManifest = serde_json::from_str(&raw).map_err(|err| {
        LauncherError::new(
            ErrorCode::MixPatchFailed,
            "tweaks_manifest.json is malformed",
        )
        .with_detail(format!("{}: {err}", manifest_path.display()))
    })?;

    if manifest.schema_version != TWEAKS_MANIFEST_SCHEMA_VERSION {
        return Err(LauncherError::new(
            ErrorCode::MixPatchFailed,
            "Unsupported tweaks_manifest.json schemaVersion",
        )
        .with_detail(format!(
            "expected {}, found {}",
            TWEAKS_MANIFEST_SCHEMA_VERSION, manifest.schema_version
        )));
    }

    Ok(Some(manifest))
}

fn save_tweaks_manifest(
    manifest_path: &Path,
    manifest: &TweaksManifest,
) -> Result<(), LauncherError> {
    let bytes = serde_json::to_vec_pretty(manifest).map_err(|err| {
        LauncherError::new(
            ErrorCode::StagingIoFailed,
            "Failed to serialize tweaks_manifest.json",
        )
        .with_detail(err.to_string())
    })?;
    write_bytes_atomic(manifest_path, &bytes, ErrorCode::StagingIoFailed)
}

fn find_bml_entry(archive: &MixArchive, path: &str) -> Result<BmlDocument, LauncherError> {
    let entry = archive
        .entries
        .iter()
        .find(|e| e.name.eq_ignore_ascii_case(path))
        .ok_or_else(|| {
            LauncherError::new(
                ErrorCode::MixPatchFailed,
                format!("Required BML entry `{path}` missing from Data.mix"),
            )
        })?;
    let raw = decompress_entry(entry)?;
    parse_bml(&raw)
}

fn mutate_initphase(doc: &mut BmlDocument) -> Result<(), LauncherError> {
    let fsm = doc
        .root
        .children
        .iter_mut()
        .find(|c| c.node_type == 1 && c.name == "FSM" && c.get_attr("Name") == Some("InitFlow"))
        .ok_or_else(|| {
            LauncherError::new(
                ErrorCode::MixPatchFailed,
                "FSM[@Name=\"InitFlow\"] not found in DATA\\FSM\\INITPHASE.BML",
            )
        })?;

    let mut updates = 0usize;
    for state in &mut fsm.children {
        if state.node_type != 1 || state.name != "State" {
            continue;
        }
        let Some(sname) = state.get_attr("Name").map(str::to_string) else {
            continue;
        };
        for prop in &mut state.children {
            if prop.node_type != 1 || prop.name != "Property" {
                continue;
            }
            let Some(pname) = prop.get_attr("Name") else {
                continue;
            };
            match (sname.as_str(), pname) {
                ("PreLegals", "Transition") => {
                    prop.set_attr("Value", "INIT_PHASE_PRE_LEGALS,PostLegals")?;
                    updates += 1;
                }
                ("Legals", "AutoSkipTimeMillis") => {
                    prop.set_attr("Value", "0")?;
                    updates += 1;
                }
                ("PostLegals", "Transition") => {
                    prop.set_attr("Value", "INIT_PHASE_POST_LEGALS,PreIntro")?;
                    updates += 1;
                }
                ("PreIntro", "Transition") => {
                    prop.set_attr("Value", "INIT_PHASE_PRE_INTRO,AutosaveWarning")?;
                    updates += 1;
                }
                ("AutosaveWarning", "AutoSkipTimeMillis") => {
                    prop.set_attr("Value", "500")?;
                    updates += 1;
                }
                _ => {}
            }
        }
    }

    if updates != 5 {
        return Err(LauncherError::new(
            ErrorCode::MixPatchFailed,
            format!("Expected 5 InitFlow properties in INITPHASE.BML, updated {updates}"),
        ));
    }
    Ok(())
}

fn remove_render_sections(scene: &mut BmlNode, drop_names: &[&str]) {
    scene.children.retain(|child| {
        !(child.node_type == 1
            && child.name == "RenderSectionName"
            && child
                .get_attr("Name")
                .is_some_and(|name| drop_names.contains(&name)))
    });
}

fn mutate_render_pipeline(
    doc: &mut BmlDocument,
    tweaks: &GameTweaksConfig,
) -> Result<(), LauncherError> {
    if tweaks.disable_motion_blur && !tweaks.disable_bloom {
        return Err(LauncherError::new(
            ErrorCode::MixPatchFailed,
            "Cannot disable MotionBlur without also disabling Bloom",
        ));
    }

    let mut race_drops: Vec<&'static str> = Vec::new();
    if tweaks.disable_bloom {
        race_drops.push("Bloom");
    }
    if tweaks.disable_dof {
        race_drops.push("DOF");
    }
    if tweaks.disable_motion_blur {
        race_drops.push("MotionBlur");
    }
    if tweaks.disable_lens_flare {
        race_drops.push("Flare");
    }
    if tweaks.disable_vignetting {
        race_drops.push("Vignetting");
    }
    if tweaks.disable_water_drops {
        race_drops.push("WaterDrops");
        race_drops.push("WaterDropsCockpit");
    }

    let mut found_race = false;
    let mut found_water = false;
    let mut found_shadow = false;
    let mut found_lowres_shadow = false;

    for scene in &mut doc.root.children {
        if scene.node_type != 1 || scene.name != "Scene" {
            continue;
        }
        match scene.get_attr("Type") {
            Some("Race") => {
                found_race = true;
                if !race_drops.is_empty() {
                    remove_render_sections(scene, &race_drops);
                }
                if tweaks.disable_ground_grass {
                    let before = scene.children.len();
                    remove_render_sections(scene, &["GrassSection"]);
                    if scene.children.len() == before {
                        return Err(LauncherError::new(
                            ErrorCode::MixPatchFailed,
                            "Expected <RenderSectionName Name=\"GrassSection\"> in <Scene Type=\"Race\">",
                        ));
                    }
                }
            }
            Some("WaterDrop") => {
                found_water = true;
                if tweaks.disable_water_drops {
                    remove_render_sections(scene, &["WaterDrops", "WaterDropsCockpit"]);
                }
            }
            Some("Shadowmap") => {
                found_shadow = true;
                if tweaks.shadow_quality == ShadowQualityPreset::Off {
                    remove_render_sections(scene, &["ShadowmapSection"]);
                }
            }
            Some("ShadowMapLowRes") => {
                found_lowres_shadow = true;
                if tweaks.shadow_quality == ShadowQualityPreset::Off {
                    remove_render_sections(scene, &["ShadowmapSectionLowRes"]);
                }
            }
            _ => {}
        }
    }

    if !(found_race && found_water && found_shadow && found_lowres_shadow) {
        return Err(LauncherError::new(
            ErrorCode::MixPatchFailed,
            "Required <Scene> containers missing from DATA\\RENDERPIPELINE_GAMEWORLD.BML",
        ));
    }
    Ok(())
}

fn mutate_render_targets(
    doc: &mut BmlDocument,
    tweaks: &GameTweaksConfig,
) -> Result<(), LauncherError> {
    let shadow_dims = match tweaks.shadow_quality {
        ShadowQualityPreset::Low => Some((("896", "448"), ("256", "256"))),
        ShadowQualityPreset::High => Some((("2048", "1024"), ("1024", "1024"))),
        ShadowQualityPreset::Off | ShadowQualityPreset::Stock => None,
    };
    let patch_reflections = tweaks.reflections_quality == ReflectionsQualityPreset::Performance;
    if shadow_dims.is_none() && !patch_reflections {
        return Ok(());
    }

    const REFL_SPECS: [(&str, &str, &str, &str); 5] = [
        ("Environment", "AbsoluteValue", "64", "64"),
        ("RearView", "AbsoluteValue", "128", "128"),
        ("BonnetReflection", "ScreenPercentage", "25", "25"),
        (
            "DynamicReflection",
            "ClosestPowerOf2OfScreenPercentage",
            "16",
            "16",
        ),
        ("RealTimeScreen", "AbsoluteValue", "256", "128"),
    ];

    let mut shadow_count = 0usize;
    let mut lowres_shadow_count = 0usize;
    let mut refl_counts = [0usize; 5];

    for child in &mut doc.root.children {
        if child.node_type != 1 {
            continue;
        }
        if let Some((s_dims, l_dims)) = shadow_dims
            && child.name == "ShadowRenderTargetSection"
        {
            match child.get_attr("RenderTargetGroup") {
                Some("Shadow") => {
                    if child.get_attr("SizeBehaviour") != Some("AbsoluteValue") {
                        return Err(LauncherError::new(
                            ErrorCode::MixPatchFailed,
                            "Unexpected SizeBehaviour on ShadowRenderTargetSection `Shadow`",
                        ));
                    }
                    child.set_attr("Width", s_dims.0)?;
                    child.set_attr("Height", s_dims.1)?;
                    shadow_count += 1;
                }
                Some("LowResShadow") => {
                    if child.get_attr("SizeBehaviour") != Some("AbsoluteValue") {
                        return Err(LauncherError::new(
                            ErrorCode::MixPatchFailed,
                            "Unexpected SizeBehaviour on ShadowRenderTargetSection `LowResShadow`",
                        ));
                    }
                    child.set_attr("Width", l_dims.0)?;
                    child.set_attr("Height", l_dims.1)?;
                    lowres_shadow_count += 1;
                }
                _ => {}
            }
        }
        if patch_reflections && child.name == "RenderTargetSection" {
            let Some(group) = child.get_attr("RenderTargetGroup") else {
                continue;
            };
            if let Some((idx, (_, expected_sb, w, h))) = REFL_SPECS
                .iter()
                .enumerate()
                .find(|(_, (name, _, _, _))| *name == group)
            {
                if child.get_attr("SizeBehaviour") != Some(*expected_sb) {
                    return Err(LauncherError::new(
                        ErrorCode::MixPatchFailed,
                        format!(
                            "Unexpected SizeBehaviour on RenderTargetSection `{group}` (expected `{expected_sb}`)"
                        ),
                    ));
                }
                child.set_attr("Width", w)?;
                child.set_attr("Height", h)?;
                refl_counts[idx] += 1;
            }
        }
    }

    if shadow_dims.is_some() && (shadow_count != 1 || lowres_shadow_count != 1) {
        return Err(LauncherError::new(
            ErrorCode::MixPatchFailed,
            format!(
                "Expected 1 Shadow and 1 LowResShadow node, updated ({shadow_count}, {lowres_shadow_count})"
            ),
        ));
    }
    if patch_reflections && refl_counts != [1, 1, 1, 1, 1] {
        return Err(LauncherError::new(
            ErrorCode::MixPatchFailed,
            format!(
                "Expected 5 unique reflection RenderTargetSection nodes, updated {refl_counts:?}"
            ),
        ));
    }
    Ok(())
}

fn mutate_single_cockpit_camera(
    cam: &mut BmlNode,
    expected_models: usize,
    tweaks: &GameTweaksConfig,
) -> Result<(), LauncherError> {
    if tweaks.cockpit_fov != CockpitFovPreset::Stock {
        let (min_focal, max_focal) = match tweaks.cockpit_fov {
            CockpitFovPreset::Wide => ("66", "76"),
            CockpitFovPreset::ExtraWide => ("70", "78"),
            CockpitFovPreset::Stock => unreachable!(),
        };
        let mut behaviours: Vec<&mut BmlNode> = cam
            .children
            .iter_mut()
            .filter(|c| {
                c.node_type == 1
                    && c.name == "m_oBehaviours"
                    && c.get_attr("m_uiClassId") == Some("BehavSpeedToFocal")
            })
            .collect();
        if behaviours.len() != 1 {
            return Err(LauncherError::new(
                ErrorCode::MixPatchFailed,
                format!(
                    "Expected 1 BehavSpeedToFocal child on cockpit camera, found {}",
                    behaviours.len()
                ),
            ));
        }
        let behav = &mut behaviours[0];
        let min_speed: f64 = behav
            .get_attr("MinSpeed")
            .ok_or_else(|| {
                LauncherError::new(
                    ErrorCode::MixPatchFailed,
                    "Missing MinSpeed on BehavSpeedToFocal",
                )
            })?
            .parse()
            .map_err(|_| {
                LauncherError::new(
                    ErrorCode::MixPatchFailed,
                    "Invalid MinSpeed float on BehavSpeedToFocal",
                )
            })?;
        let max_speed: f64 = behav
            .get_attr("MaxSpeed")
            .ok_or_else(|| {
                LauncherError::new(
                    ErrorCode::MixPatchFailed,
                    "Missing MaxSpeed on BehavSpeedToFocal",
                )
            })?
            .parse()
            .map_err(|_| {
                LauncherError::new(
                    ErrorCode::MixPatchFailed,
                    "Invalid MaxSpeed float on BehavSpeedToFocal",
                )
            })?;
        if !(min_speed.is_finite() && max_speed.is_finite() && max_speed > min_speed) {
            return Err(LauncherError::new(
                ErrorCode::MixPatchFailed,
                format!("Invalid BehavSpeedToFocal speed range: {min_speed}..{max_speed}"),
            ));
        }
        behav.set_attr("m_bEnabled", "true")?;
        behav.set_attr("MinSpeedFocal", min_focal)?;
        behav.set_attr("MaxSpeedFocal", max_focal)?;
    }

    if tweaks.cockpit_head_inertia != CockpitHeadInertiaPreset::Stock {
        let movement_pct = match tweaks.cockpit_head_inertia {
            CockpitHeadInertiaPreset::Dynamic => "0.75",
            CockpitHeadInertiaPreset::Aggressive => "1.0",
            CockpitHeadInertiaPreset::Stock => unreachable!(),
        };
        cam.set_attr("m_fMovementPercentage", movement_pct)?;
        let mut model_params: Vec<&mut BmlNode> = cam
            .children
            .iter_mut()
            .filter(|c| c.node_type == 1 && c.name == "m_psModelParams")
            .collect();
        if model_params.len() != expected_models {
            return Err(LauncherError::new(
                ErrorCode::MixPatchFailed,
                format!(
                    "Expected {expected_models} <m_psModelParams> children on cockpit camera, found {}",
                    model_params.len()
                ),
            ));
        }
        for mp in &mut model_params {
            let mut params: Vec<&mut BmlNode> = mp
                .children
                .iter_mut()
                .filter(|c| c.node_type == 1 && c.name == "m_psParams")
                .collect();
            if params.len() != 1 {
                return Err(LauncherError::new(
                    ErrorCode::MixPatchFailed,
                    format!(
                        "Expected 1 <m_psParams> child per <m_psModelParams>, found {}",
                        params.len()
                    ),
                ));
            }
            params[0].set_attr("m_fMovementPercentage", movement_pct)?;
        }
    }

    Ok(())
}

fn visit_cockpit_cameras(
    node: &mut BmlNode,
    tweaks: &GameTweaksConfig,
    counts: &mut (usize, usize),
) -> Result<(), LauncherError> {
    if node.node_type == 1
        && node.name == "psCameras"
        && node.get_attr("m_uiClassId") == Some("PhysicCockpitCamera")
    {
        match node.get_attr("m_szCameraName") {
            Some("COCKPIT_2012") => {
                counts.0 += 1;
                mutate_single_cockpit_camera(node, 17, tweaks)?;
            }
            Some("COCKPIT_2012_NEAR") => {
                counts.1 += 1;
                mutate_single_cockpit_camera(node, 15, tweaks)?;
            }
            _ => {}
        }
    }
    for child in &mut node.children {
        visit_cockpit_cameras(child, tweaks, counts)?;
    }
    Ok(())
}

fn mutate_cameras(doc: &mut BmlDocument, tweaks: &GameTweaksConfig) -> Result<(), LauncherError> {
    let mut counts = (0usize, 0usize);
    visit_cockpit_cameras(&mut doc.root, tweaks, &mut counts)?;
    if counts != (1, 1) {
        return Err(LauncherError::new(
            ErrorCode::MixPatchFailed,
            format!(
                "Expected 1 COCKPIT_2012 and 1 COCKPIT_2012_NEAR camera, found {:?}",
                counts
            ),
        ));
    }
    Ok(())
}

fn mutate_dirt_properties(doc: &mut BmlDocument) -> Result<(), LauncherError> {
    let mut updates = 0usize;
    for child in &mut doc.root.children {
        if child.node_type != 1 || child.name != "DirtType" {
            continue;
        }
        if matches!(child.get_attr("id"), Some("Fine" | "Coarse")) {
            child.set_attr("minSpeed", "999")?;
            child.set_attr("maxSpeed", "1000")?;
            child.set_attr("timeToMaxDirt", "99999")?;
            updates += 1;
        }
    }

    if updates != 2 {
        return Err(LauncherError::new(
            ErrorCode::MixPatchFailed,
            format!("Expected 2 DirtType nodes (Fine/Coarse), updated {updates}"),
        ));
    }
    Ok(())
}

fn verify_post_patch_invariants(archive: &MixArchive) -> Result<(), LauncherError> {
    let rt_doc = find_bml_entry(archive, BML_RENDER_TARGETS)?;
    for required_group in [
        "Shadow",
        "LowResShadow",
        "WindshieldDropsAndDirt",
        "Environment",
        "RearView",
        "BonnetReflection",
        "DynamicReflection",
        "RealTimeScreen",
    ] {
        let matches: Vec<&BmlNode> = rt_doc
            .root
            .children
            .iter()
            .filter(|c| c.node_type == 1 && c.get_attr("RenderTargetGroup") == Some(required_group))
            .collect();
        if matches.len() != 1 || matches[0].get_attr("Enabled") != Some("true") {
            return Err(LauncherError::new(
                ErrorCode::MixPatchFailed,
                format!(
                    "Safety invariant failed: RenderTargetGroup `{required_group}` must have a unique Enabled=\"true\" entry"
                ),
            ));
        }

        let node = matches[0];
        let parse_dim = |attr: &str| -> Result<u32, LauncherError> {
            node.get_attr(attr)
                .ok_or_else(|| {
                    LauncherError::new(
                        ErrorCode::MixPatchFailed,
                        format!("Safety invariant failed: `{required_group}` missing `{attr}`"),
                    )
                })?
                .parse::<u32>()
                .map_err(|_| {
                    LauncherError::new(
                        ErrorCode::MixPatchFailed,
                        format!(
                            "Safety invariant failed: `{required_group}` has non-numeric `{attr}`"
                        ),
                    )
                })
        };

        match required_group {
            "Environment" | "RearView" => {
                let w = parse_dim("Width")?;
                let h = parse_dim("Height")?;
                if !(w == h && w >= 16 && w.is_power_of_two()) {
                    return Err(LauncherError::new(
                        ErrorCode::MixPatchFailed,
                        format!(
                            "Safety invariant failed: `{required_group}` dims {w}x{h} must be power-of-two square >= 16"
                        ),
                    ));
                }
            }
            "RealTimeScreen" => {
                let w = parse_dim("Width")?;
                let h = parse_dim("Height")?;
                if w < 16 || h < 16 {
                    return Err(LauncherError::new(
                        ErrorCode::MixPatchFailed,
                        format!(
                            "Safety invariant failed: `RealTimeScreen` dims {w}x{h} must be >= 16"
                        ),
                    ));
                }
            }
            "BonnetReflection" | "DynamicReflection" => {
                let w = parse_dim("Width")?;
                let h = parse_dim("Height")?;
                if !((1..=100).contains(&w) && (1..=100).contains(&h)) {
                    return Err(LauncherError::new(
                        ErrorCode::MixPatchFailed,
                        format!(
                            "Safety invariant failed: `{required_group}` percentage {w}x{h} out of 1..=100"
                        ),
                    ));
                }
            }
            _ => {}
        }
    }

    let rp_doc = find_bml_entry(archive, BML_RENDER_PIPELINE)?;
    for required_scene in [
        "Shadowmap",
        "EnvMap",
        "CubeMap",
        "RearviewMirror",
        "ShadowMapLowRes",
        "Reflection",
        "Reflection_SkyOnly",
        "WaterDrop",
        "Race",
        "PhotoMode",
    ] {
        let present = rp_doc.root.children.iter().any(|c| {
            c.node_type == 1 && c.name == "Scene" && c.get_attr("Type") == Some(required_scene)
        });
        if !present {
            return Err(LauncherError::new(
                ErrorCode::MixPatchFailed,
                format!(
                    "Safety invariant failed: <Scene Type=\"{required_scene}\"> must remain present"
                ),
            ));
        }
    }

    let race_scene = rp_doc
        .root
        .children
        .iter()
        .find(|c| c.node_type == 1 && c.name == "Scene" && c.get_attr("Type") == Some("Race"))
        .ok_or_else(|| {
            LauncherError::new(
                ErrorCode::MixPatchFailed,
                "Safety invariant failed: <Scene Type=\"Race\"> missing",
            )
        })?;
    for required_section in ["FoliageSection", "ParticlesLowRes"] {
        let has_section = race_scene.children.iter().any(|c| {
            c.node_type == 1
                && c.name == "RenderSectionName"
                && c.get_attr("Name") == Some(required_section)
        });
        if !has_section {
            return Err(LauncherError::new(
                ErrorCode::MixPatchFailed,
                format!(
                    "Safety invariant failed: <Scene Type=\"Race\"> must retain `{required_section}`"
                ),
            ));
        }
    }

    Ok(())
}

/// Composes enabled [`GameTweaksConfig`] patches onto an existing `Data.mix` archive buffer.
pub(crate) fn compose_data_mix_bytes(
    base_bytes: &[u8],
    tweaks: &GameTweaksConfig,
) -> Result<Vec<u8>, LauncherError> {
    let tweaks = tweaks.clone().normalized();
    let mut archive = parse_mix(base_bytes)?;

    if tweaks.skip_intro {
        patch_allowlisted_bml_entry(&mut archive, BML_INIT_PHASE, mutate_initphase)?;
    }

    let needs_pipeline_patch = tweaks.disable_bloom
        || tweaks.disable_dof
        || tweaks.disable_motion_blur
        || tweaks.disable_lens_flare
        || tweaks.disable_vignetting
        || tweaks.disable_water_drops
        || tweaks.shadow_quality == ShadowQualityPreset::Off
        || tweaks.disable_ground_grass;
    if needs_pipeline_patch {
        patch_allowlisted_bml_entry(&mut archive, BML_RENDER_PIPELINE, |doc| {
            mutate_render_pipeline(doc, &tweaks)
        })?;
    }

    if matches!(
        tweaks.shadow_quality,
        ShadowQualityPreset::Low | ShadowQualityPreset::High
    ) || tweaks.reflections_quality != ReflectionsQualityPreset::Stock
    {
        patch_allowlisted_bml_entry(&mut archive, BML_RENDER_TARGETS, |doc| {
            mutate_render_targets(doc, &tweaks)
        })?;
    }

    if tweaks.clean_car {
        patch_allowlisted_bml_entry(&mut archive, BML_DIRT_PROPERTIES, mutate_dirt_properties)?;
    }

    if tweaks.cockpit_fov != CockpitFovPreset::Stock
        || tweaks.cockpit_head_inertia != CockpitHeadInertiaPreset::Stock
    {
        patch_allowlisted_bml_entry(&mut archive, BML_CAMERAS, |doc| {
            mutate_cameras(doc, &tweaks)
        })?;
    }

    verify_post_patch_invariants(&archive)?;
    serialize_mix(&archive)
}

fn deploy_composed_bytes_inner<L>(
    game_dir: &Path,
    composed_bytes: &[u8],
    base_source: DataMixBaseSource,
    base_sha256: &str,
    tweaks: &GameTweaksConfig,
    link_fn: L,
) -> Result<DeployMode, LauncherError>
where
    L: FnOnce(&Path, &Path) -> std::io::Result<()>,
{
    let (_, composed_path, manifest_path) = tweaks_paths(game_dir);
    let target = game_dir.join(DATA_MIX_RELATIVE_PATH);
    let composed_sha256 = sha256_bytes_hex(composed_bytes);

    let mut txn = StagingTxnRollback::new();
    txn.snapshot(&composed_path)?;
    txn.snapshot(&target)?;
    txn.snapshot(&manifest_path)?;

    write_bytes_atomic(&composed_path, composed_bytes, ErrorCode::StagingIoFailed)?;
    let deploy_mode = deploy_staged_file_atomic(&composed_path, &target, link_fn)?;

    let manifest = TweaksManifest {
        schema_version: TWEAKS_MANIFEST_SCHEMA_VERSION,
        base_source,
        base_sha256: base_sha256.to_string(),
        composed_sha256,
        deploy_mode,
        applied_tweaks: tweaks.clone(),
    };
    save_tweaks_manifest(&manifest_path, &manifest)?;
    txn.commit();
    Ok(deploy_mode)
}

pub(crate) fn deploy_composed_bytes_for_staging<L>(
    game_dir: &Path,
    composed_bytes: &[u8],
    ext_mod_sha256: &str,
    tweaks: &GameTweaksConfig,
    link_fn: L,
) -> Result<DeployMode, LauncherError>
where
    L: FnOnce(&Path, &Path) -> std::io::Result<()>,
{
    deploy_composed_bytes_inner(
        game_dir,
        composed_bytes,
        DataMixBaseSource::StagedMod,
        ext_mod_sha256,
        tweaks,
        link_fn,
    )
}

pub(crate) fn deploy_composed_bytes_for_vanilla<L>(
    game_dir: &Path,
    composed_bytes: &[u8],
    vanilla_sha256: &str,
    tweaks: &GameTweaksConfig,
    link_fn: L,
) -> Result<DeployMode, LauncherError>
where
    L: FnOnce(&Path, &Path) -> std::io::Result<()>,
{
    deploy_composed_bytes_inner(
        game_dir,
        composed_bytes,
        DataMixBaseSource::Vanilla,
        vanilla_sha256,
        tweaks,
        link_fn,
    )
}

fn data_mix_spec(vanilla_sha256: &'static str) -> MixFileSpec {
    MixFileSpec {
        relative_path: DATA_MIX_RELATIVE_PATH,
        vanilla_sha256,
    }
}

pub(crate) fn reconcile_data_mix_with<L>(
    game_dir: &Path,
    tweaks: &GameTweaksConfig,
    vanilla_sha256: &'static str,
    link_fn: L,
) -> Result<(), LauncherError>
where
    L: FnOnce(&Path, &Path) -> std::io::Result<()>,
{
    let tweaks = tweaks.clone().normalized();
    let (_, staging_dir, backup_dir, _) = meta_dirs(game_dir);
    let (_, composed_path, manifest_path) = tweaks_paths(game_dir);
    let target = game_dir.join(DATA_MIX_RELATIVE_PATH);
    let staged_entry = staged_entry_for_data_mix(game_dir)?;

    if tweaks.is_vanilla() {
        crate::staging::guard_meta_subdirs(game_dir)?;
        let mut txn = StagingTxnRollback::new();
        txn.snapshot(&target)?;
        txn.snapshot(&composed_path)?;
        txn.snapshot(&manifest_path)?;

        if let Some(entry) = staged_entry {
            let staging_file = staging_dir.join(&entry.relative_path);
            reject_reparse_point(&staging_file, ErrorCode::StagingIoFailed)?;
            if !staging_file.is_file() {
                return Err(LauncherError::new(
                    ErrorCode::StagingIoFailed,
                    "Staged Data.mix file is missing from _wrc4_launcher\\staging",
                )
                .with_detail(staging_file.display().to_string()));
            }
            let staging_hash = compute_file_sha256_hex(&staging_file, ErrorCode::StagingIoFailed)?;
            if !staging_hash.eq_ignore_ascii_case(&entry.deployed_sha256) {
                return Err(LauncherError::new(
                    ErrorCode::StagingConflict,
                    "Staged Data.mix failed SHA-256 verification against staging manifest",
                )
                .with_detail(format!(
                    "{}: expected {}, found {staging_hash}",
                    staging_file.display(),
                    entry.deployed_sha256
                )));
            }
            let _ = deploy_staged_file_atomic(&staging_file, &target, link_fn)?;
        } else {
            let backup_path = backup_dir.join(format!("{DATA_MIX_RELATIVE_PATH}.vanilla"));
            reject_reparse_point(&backup_path, ErrorCode::StagingIoFailed)?;
            if std::fs::symlink_metadata(&backup_path).is_ok() {
                let backup_hash =
                    compute_file_sha256_hex(&backup_path, ErrorCode::StagingIoFailed)?;
                if backup_hash != vanilla_sha256 {
                    return Err(LauncherError::new(
                        ErrorCode::StagingVanillaMismatch,
                        "Vanilla backup Data.mix.vanilla failed SHA-256 verification",
                    )
                    .with_detail(format!(
                        "{}: expected {vanilla_sha256}, found {backup_hash}",
                        backup_path.display()
                    )));
                }
                restore_copy_only_atomic(&backup_path, &target, vanilla_sha256)?;
            } else if std::fs::symlink_metadata(&target).is_ok() {
                let live_hash = compute_file_sha256_hex(&target, ErrorCode::StagingIoFailed)?;
                if live_hash != vanilla_sha256 {
                    return Err(LauncherError::new(
                        ErrorCode::StagingVanillaMismatch,
                        "Data.mix does not match vanilla Build 206910 SHA-256 and no vanilla backup exists; run Steam Verify integrity of game files",
                    )
                    .with_detail(format!("expected {vanilla_sha256}, found {live_hash}")));
                }
            } else {
                return Err(LauncherError::new(
                    ErrorCode::StagingVanillaMismatch,
                    "Data.mix is missing and no vanilla backup exists; run Steam Verify integrity of game files",
                ));
            }
        }

        remove_file_if_exists_clearing_readonly(&composed_path, ErrorCode::StagingIoFailed)?;
        remove_file_if_exists_clearing_readonly(&manifest_path, ErrorCode::StagingIoFailed)?;
        txn.commit();
        return Ok(());
    }

    let backup_path = ensure_vanilla_backup_for_spec(game_dir, data_mix_spec(vanilla_sha256))?;
    let (base_source, base_path, base_sha256) = if let Some(entry) = staged_entry {
        let staging_file = staging_dir.join(&entry.relative_path);
        reject_reparse_point(&staging_file, ErrorCode::StagingIoFailed)?;
        if !staging_file.is_file() {
            return Err(LauncherError::new(
                ErrorCode::StagingIoFailed,
                "Staged Data.mix file is missing from _wrc4_launcher\\staging",
            )
            .with_detail(staging_file.display().to_string()));
        }
        (
            DataMixBaseSource::StagedMod,
            staging_file,
            entry.deployed_sha256,
        )
    } else {
        (
            DataMixBaseSource::Vanilla,
            backup_path,
            vanilla_sha256.to_string(),
        )
    };

    reject_reparse_point(&base_path, ErrorCode::MixPatchFailed)?;
    let base_bytes = read_file_bounded(
        &base_path,
        MAX_MIX_ARCHIVE_BYTES as u64,
        ErrorCode::MixPatchFailed,
    )?;
    let actual_base_sha256 = sha256_bytes_hex(&base_bytes);
    if !actual_base_sha256.eq_ignore_ascii_case(&base_sha256) {
        return Err(LauncherError::new(
            ErrorCode::HashMismatch,
            "Base Data.mix failed SHA-256 verification before applying Game Tweaks",
        )
        .with_detail(format!(
            "{}: expected {base_sha256}, found {actual_base_sha256}",
            base_path.display()
        )));
    }
    let composed_bytes = compose_data_mix_bytes(&base_bytes, &tweaks)?;
    let _ = deploy_composed_bytes_inner(
        game_dir,
        &composed_bytes,
        base_source,
        &base_sha256,
        &tweaks,
        link_fn,
    )?;
    Ok(())
}

pub(crate) fn get_game_tweaks_status_with(
    game_dir: &Path,
    vanilla_sha256: &'static str,
) -> Result<GameTweaksStatus, LauncherError> {
    let game_dir = crate::validate_absolute_local_dir(&game_dir.to_string_lossy())?;
    let (_, _, backup_dir, _) = meta_dirs(&game_dir);
    let (_, composed_path, manifest_path) = tweaks_paths(&game_dir);

    let backup_path = backup_dir.join(format!("{DATA_MIX_RELATIVE_PATH}.vanilla"));
    let vanilla_backup_exists = backup_path.is_file();
    let target = game_dir.join(DATA_MIX_RELATIVE_PATH);
    let live_sha256 = if target.is_file() {
        Some(compute_file_sha256_hex(
            &target,
            ErrorCode::StagingIoFailed,
        )?)
    } else {
        None
    };

    let staged_entry = staged_entry_for_data_mix(&game_dir)?;
    let tweaks_manifest = load_tweaks_manifest(&game_dir)?;

    let (
        applied_tweaks,
        base_source,
        expected_sha256,
        deploy_mode,
        live_state,
        sha_data_mix_warning,
    ) = if let Some(manifest) = tweaks_manifest {
        let expected = Some(manifest.composed_sha256.clone());
        let state = match live_sha256.as_deref() {
            Some(live) if live == manifest.composed_sha256 => DataMixLiveState::Tweaked,
            Some(live) if live == vanilla_sha256 => DataMixLiveState::DriftedResetToVanilla,
            _ => DataMixLiveState::DriftedUnknownExternal,
        };
        let warning =
            matches!(state, DataMixLiveState::Tweaked) || !manifest.applied_tweaks.is_vanilla();
        (
            manifest.applied_tweaks,
            manifest.base_source,
            expected,
            Some(manifest.deploy_mode),
            state,
            warning,
        )
    } else if let Some(entry) = staged_entry {
        let expected = Some(entry.deployed_sha256.clone());
        let state = match live_sha256.as_deref() {
            Some(live) if live == entry.deployed_sha256 => DataMixLiveState::StagedModOnly,
            Some(live) if live == vanilla_sha256 => DataMixLiveState::DriftedResetToVanilla,
            _ => DataMixLiveState::DriftedUnknownExternal,
        };
        (
            GameTweaksConfig::default(),
            DataMixBaseSource::StagedMod,
            expected,
            Some(entry.deploy_mode),
            state,
            false,
        )
    } else {
        let expected = Some(vanilla_sha256.to_string());
        let state = match live_sha256.as_deref() {
            Some(live) if live == vanilla_sha256 => DataMixLiveState::Vanilla,
            _ => DataMixLiveState::DriftedUnknownExternal,
        };
        (
            GameTweaksConfig::default(),
            DataMixBaseSource::Vanilla,
            expected,
            None,
            state,
            false,
        )
    };

    let has_active_tweaks = !applied_tweaks.is_vanilla();

    Ok(GameTweaksStatus {
        applied_tweaks,
        has_active_tweaks,
        base_source,
        live_state,
        live_sha256,
        expected_sha256,
        deploy_mode,
        vanilla_backup_exists,
        composed_path: composed_path.display().to_string(),
        manifest_path: manifest_path.display().to_string(),
        sha_data_mix_warning,
    })
}

fn persist_last_game_tweaks_nonfatal(settings_path: Option<&Path>, tweaks: &GameTweaksConfig) {
    let Some(path) = settings_path else {
        return;
    };
    match load_or_recover_corrupt_from_path(path) {
        Ok(mut settings) => {
            settings.last_game_tweaks = tweaks.clone();
            if let Err(err) = save_to_path(path, &settings) {
                eprintln!(
                    "Warning: failed to persist lastGameTweaks in {}: {err}",
                    path.display()
                );
            }
        }
        Err(err) => {
            eprintln!(
                "Warning: failed to load {} for lastGameTweaks persistence: {err}",
                path.display()
            );
        }
    }
}

pub(crate) fn apply_game_tweaks_with<G, L>(
    game_dir: &Path,
    tweaks: &GameTweaksConfig,
    vanilla_sha256: &'static str,
    settings_path: Option<&Path>,
    is_game_running: G,
    link_fn: L,
) -> Result<GameTweaksStatus, LauncherError>
where
    G: FnOnce() -> Result<bool, LauncherError>,
    L: FnOnce(&Path, &Path) -> std::io::Result<()>,
{
    if is_game_running()? {
        return Err(LauncherError::new(
            ErrorCode::GameRunning,
            "Close WRC 4 before applying Game Tweaks to Data.mix",
        ));
    }

    let tweaks = tweaks.clone().normalized();
    let game_dir = crate::validate_absolute_local_dir(&game_dir.to_string_lossy())?;
    reconcile_data_mix_with(&game_dir, &tweaks, vanilla_sha256, link_fn)?;
    persist_last_game_tweaks_nonfatal(settings_path, &tweaks);
    get_game_tweaks_status_with(&game_dir, vanilla_sha256)
}

pub(crate) fn reset_game_tweaks_with<G, L>(
    game_dir: &Path,
    vanilla_sha256: &'static str,
    settings_path: Option<&Path>,
    is_game_running: G,
    link_fn: L,
) -> Result<GameTweaksStatus, LauncherError>
where
    G: FnOnce() -> Result<bool, LauncherError>,
    L: FnOnce(&Path, &Path) -> std::io::Result<()>,
{
    if is_game_running()? {
        return Err(LauncherError::new(
            ErrorCode::GameRunning,
            "Close WRC 4 before resetting Game Tweaks",
        ));
    }

    let game_dir = crate::validate_absolute_local_dir(&game_dir.to_string_lossy())?;
    let vanilla_tweaks = GameTweaksConfig::default();
    reconcile_data_mix_with(&game_dir, &vanilla_tweaks, vanilla_sha256, link_fn)?;
    persist_last_game_tweaks_nonfatal(settings_path, &vanilla_tweaks);
    get_game_tweaks_status_with(&game_dir, vanilla_sha256)
}

#[tauri::command]
pub async fn get_game_tweaks_status(
    app: tauri::AppHandle,
) -> Result<GameTweaksStatus, LauncherError> {
    crate::run_blocking(move || {
        let state = app.state::<AppState>();
        let game_dir = crate::require_pinned_game_dir(&state)?;
        get_game_tweaks_status_with(&game_dir, VANILLA_DATA_MIX_SHA256)
    })
    .await
}

fn resolve_settings_path_logged() -> Option<PathBuf> {
    match default_settings_path() {
        Ok(path) => Some(path),
        Err(err) => {
            eprintln!("Warning: failed to resolve settings.json path: {err}");
            None
        }
    }
}

#[tauri::command]
pub async fn apply_game_tweaks(
    app: tauri::AppHandle,
    tweaks: GameTweaksConfig,
) -> Result<GameTweaksStatus, LauncherError> {
    crate::run_blocking(move || {
        let tweaks = tweaks.normalized();
        let state = app.state::<AppState>();
        let _op = state.try_begin_op()?;
        let game_dir = crate::require_pinned_game_dir(&state)?;
        let settings_path = resolve_settings_path_logged();
        let status = apply_game_tweaks_with(
            &game_dir,
            &tweaks,
            VANILLA_DATA_MIX_SHA256,
            None,
            is_wrc4_process_running,
            hard_link_paths,
        )?;
        match state.lock_settings() {
            Ok(_settings_guard) => {
                persist_last_game_tweaks_nonfatal(settings_path.as_deref(), &tweaks);
            }
            Err(err) => eprintln!("Warning: failed to lock settings for lastGameTweaks: {err}"),
        }
        Ok(status)
    })
    .await
}

#[tauri::command]
pub async fn reset_game_tweaks(app: tauri::AppHandle) -> Result<GameTweaksStatus, LauncherError> {
    crate::run_blocking(move || {
        let state = app.state::<AppState>();
        let _op = state.try_begin_op()?;
        let game_dir = crate::require_pinned_game_dir(&state)?;
        let settings_path = resolve_settings_path_logged();
        let status = reset_game_tweaks_with(
            &game_dir,
            VANILLA_DATA_MIX_SHA256,
            None,
            is_wrc4_process_running,
            hard_link_paths,
        )?;
        match state.lock_settings() {
            Ok(_settings_guard) => {
                persist_last_game_tweaks_nonfatal(
                    settings_path.as_deref(),
                    &GameTweaksConfig::default(),
                );
            }
            Err(err) => eprintln!("Warning: failed to lock settings for lastGameTweaks: {err}"),
        }
        Ok(status)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mix::bml::{BmlAttr, serialize_bml};
    use crate::mix::{EFLAGS_DEFLATE, MixEntry, compress_raw_deflate};
    use crate::staging::{restore_vanilla_file_with, stage_mod_file_with};
    use std::fs;
    use std::sync::atomic::{AtomicU64, Ordering};

    static TEST_SEQ: AtomicU64 = AtomicU64::new(0);

    struct TempDirGuard(PathBuf);

    impl TempDirGuard {
        fn new(label: &str) -> Self {
            let seq = TEST_SEQ.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!(
                "wrc4_tweaks_test_{label}_{}_{seq}",
                std::process::id()
            ));
            fs::create_dir_all(&dir).expect("create temp dir");
            Self(dir)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDirGuard {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn elem(name: &str, attrs: Vec<(&str, &str)>, children: Vec<BmlNode>) -> BmlNode {
        BmlNode {
            unk0: 0,
            node_type: 1,
            name: name.to_string(),
            val: None,
            attrs: attrs
                .into_iter()
                .map(|(k, v)| BmlAttr {
                    key: k.to_string(),
                    value: v.to_string(),
                    unk: 0,
                })
                .collect(),
            children,
        }
    }

    fn make_entry(path: &str, doc: BmlDocument) -> MixEntry {
        let raw = serialize_bml(&doc).expect("serialize bml");
        let comp = compress_raw_deflate(&raw).expect("compress bml");
        MixEntry {
            name: path.to_string(),
            data_off: 0,
            comp_size: comp.len() as u32,
            uncomp_size: raw.len() as u32,
            eflags: EFLAGS_DEFLATE,
            ft_hi: 0,
            ft_lo: 0,
            payload: comp,
        }
    }

    fn synthetic_data_mix_bytes(mod_tag: Option<&str>, include_race: bool) -> Vec<u8> {
        let init_doc = BmlDocument {
            version: 0,
            root: elem(
                "Root",
                vec![],
                vec![elem(
                    "FSM",
                    vec![("Name", "InitFlow")],
                    vec![
                        elem(
                            "State",
                            vec![("Name", "PreLegals")],
                            vec![elem(
                                "Property",
                                vec![
                                    ("Name", "Transition"),
                                    ("Value", "INIT_PHASE_PRE_LEGALS,Legals"),
                                ],
                                vec![],
                            )],
                        ),
                        elem(
                            "State",
                            vec![("Name", "Legals")],
                            vec![elem(
                                "Property",
                                vec![("Name", "AutoSkipTimeMillis"), ("Value", "3000")],
                                vec![],
                            )],
                        ),
                        elem(
                            "State",
                            vec![("Name", "PostLegals")],
                            vec![elem(
                                "Property",
                                vec![
                                    ("Name", "Transition"),
                                    ("Value", "INIT_PHASE_POST_LEGALS,BigbenVideo"),
                                ],
                                vec![],
                            )],
                        ),
                        elem(
                            "State",
                            vec![("Name", "PreIntro")],
                            vec![elem(
                                "Property",
                                vec![
                                    ("Name", "Transition"),
                                    ("Value", "INIT_PHASE_PRE_INTRO,IntroVideo"),
                                ],
                                vec![],
                            )],
                        ),
                        elem(
                            "State",
                            vec![("Name", "AutosaveWarning")],
                            vec![elem(
                                "Property",
                                vec![("Name", "AutoSkipTimeMillis"), ("Value", "7000")],
                                vec![],
                            )],
                        ),
                    ],
                )],
            ),
        };

        let mut rp_scenes = vec![
            elem(
                "Scene",
                vec![("Type", "Shadowmap")],
                vec![elem(
                    "RenderSectionName",
                    vec![("Name", "ShadowmapSection")],
                    vec![],
                )],
            ),
            elem("Scene", vec![("Type", "EnvMap")], vec![]),
            elem("Scene", vec![("Type", "CubeMap")], vec![]),
            elem("Scene", vec![("Type", "RearviewMirror")], vec![]),
            elem(
                "Scene",
                vec![("Type", "ShadowMapLowRes")],
                vec![elem(
                    "RenderSectionName",
                    vec![("Name", "ShadowmapSectionLowRes")],
                    vec![],
                )],
            ),
            elem("Scene", vec![("Type", "Reflection")], vec![]),
            elem("Scene", vec![("Type", "Reflection_SkyOnly")], vec![]),
            elem(
                "Scene",
                vec![("Type", "WaterDrop")],
                vec![elem(
                    "RenderSectionName",
                    vec![("Name", "WaterDropsCockpit")],
                    vec![],
                )],
            ),
            elem("Scene", vec![("Type", "PhotoMode")], vec![]),
        ];
        if include_race {
            rp_scenes.push(elem(
                "Scene",
                vec![("Type", "Race")],
                vec![
                    elem(
                        "RenderSectionName",
                        vec![("Name", "OpaqueStaticSection")],
                        vec![],
                    ),
                    elem("RenderSectionName", vec![("Name", "GrassSection")], vec![]),
                    elem(
                        "RenderSectionName",
                        vec![("Name", "FoliageSection")],
                        vec![],
                    ),
                    elem(
                        "RenderSectionName",
                        vec![("Name", "ParticlesLowRes")],
                        vec![],
                    ),
                    elem("RenderSectionName", vec![("Name", "Flare")], vec![]),
                    elem("RenderSectionName", vec![("Name", "MotionBlur")], vec![]),
                    elem("RenderSectionName", vec![("Name", "Bloom")], vec![]),
                    elem("RenderSectionName", vec![("Name", "Flare")], vec![]),
                    elem("RenderSectionName", vec![("Name", "DOF")], vec![]),
                    elem("RenderSectionName", vec![("Name", "Flare")], vec![]),
                    elem(
                        "RenderSectionName",
                        vec![("Name", "WaterDropsCockpit")],
                        vec![],
                    ),
                    elem("RenderSectionName", vec![("Name", "WaterDrops")], vec![]),
                    elem("RenderSectionName", vec![("Name", "Vignetting")], vec![]),
                ],
            ));
        }
        let rp_doc = BmlDocument {
            version: 0,
            root: elem("RenderPipeline", vec![], rp_scenes),
        };

        let rt_doc = BmlDocument {
            version: 0,
            root: elem(
                "RenderTargets",
                vec![],
                vec![
                    elem(
                        "ShadowRenderTargetSection",
                        vec![
                            ("RenderTargetGroup", "Shadow"),
                            ("Enabled", "true"),
                            ("SizeBehaviour", "AbsoluteValue"),
                            ("Width", "1792"),
                            ("Height", "896"),
                        ],
                        vec![],
                    ),
                    elem(
                        "ShadowRenderTargetSection",
                        vec![
                            ("RenderTargetGroup", "LowResShadow"),
                            ("Enabled", "true"),
                            ("SizeBehaviour", "AbsoluteValue"),
                            ("Width", "512"),
                            ("Height", "512"),
                        ],
                        vec![],
                    ),
                    elem(
                        "RenderTargetSection",
                        vec![
                            ("RenderTargetGroup", "WindshieldDropsAndDirt"),
                            ("Enabled", "true"),
                        ],
                        vec![],
                    ),
                    elem(
                        "RenderTargetSection",
                        vec![
                            ("RenderTargetGroup", "Environment"),
                            ("Enabled", "true"),
                            ("SizeBehaviour", "AbsoluteValue"),
                            ("Width", "128"),
                            ("Height", "128"),
                        ],
                        vec![],
                    ),
                    elem(
                        "RenderTargetSection",
                        vec![
                            ("RenderTargetGroup", "RearView"),
                            ("Enabled", "true"),
                            ("SizeBehaviour", "AbsoluteValue"),
                            ("Width", "256"),
                            ("Height", "256"),
                        ],
                        vec![],
                    ),
                    elem(
                        "RenderTargetSection",
                        vec![
                            ("RenderTargetGroup", "BonnetReflection"),
                            ("Enabled", "true"),
                            ("SizeBehaviour", "ScreenPercentage"),
                            ("Width", "50"),
                            ("Height", "50"),
                        ],
                        vec![],
                    ),
                    elem(
                        "RenderTargetSection",
                        vec![
                            ("RenderTargetGroup", "DynamicReflection"),
                            ("Enabled", "true"),
                            ("SizeBehaviour", "ClosestPowerOf2OfScreenPercentage"),
                            ("Width", "25"),
                            ("Height", "25"),
                        ],
                        vec![],
                    ),
                    elem(
                        "RenderTargetSection",
                        vec![
                            ("RenderTargetGroup", "RealTimeScreen"),
                            ("Enabled", "true"),
                            ("SizeBehaviour", "AbsoluteValue"),
                            ("Width", "512"),
                            ("Height", "256"),
                        ],
                        vec![],
                    ),
                ],
            ),
        };

        let make_cockpit_cam = |cam_name: &str, model_count: usize| -> BmlNode {
            let mut children = vec![elem(
                "m_oBehaviours",
                vec![
                    ("m_uiClassId", "BehavSpeedToFocal"),
                    ("m_bEnabled", "false"),
                    ("MinSpeed", "10"),
                    ("MaxSpeed", "160"),
                    ("MinSpeedFocal", "58"),
                    ("MaxSpeedFocal", "72"),
                ],
                vec![],
            )];
            for idx in 0..model_count {
                let pos = format!("0.{idx},0.5,1.0");
                children.push(elem(
                    "m_psModelParams",
                    vec![("ModelIndex", "0")],
                    vec![elem(
                        "m_psParams",
                        vec![
                            ("m_fMovementPercentage", "0.2"),
                            ("m_vLocalPos", pos.as_str()),
                        ],
                        vec![],
                    )],
                ));
            }
            elem(
                "psCameras",
                vec![
                    ("m_uiClassId", "PhysicCockpitCamera"),
                    ("m_szCameraName", cam_name),
                    ("m_fMovementPercentage", "0.2"),
                    ("m_fSpeedTargetFactor", "0.5"),
                    ("m_fSpeedTargetLinearity", "1.0"),
                    ("m_bLookToApex", "true"),
                ],
                children,
            )
        };

        let make_other_cam = |class_id: &str, cam_name: &str| -> BmlNode {
            elem(
                "psCameras",
                vec![
                    ("m_uiClassId", class_id),
                    ("m_szCameraName", cam_name),
                    ("m_fMovementPercentage", "0.2"),
                ],
                vec![elem(
                    "m_oBehaviours",
                    vec![
                        ("m_uiClassId", "BehavSpeedToFocal"),
                        ("m_bEnabled", "false"),
                        ("MinSpeed", "10"),
                        ("MaxSpeed", "160"),
                        ("MinSpeedFocal", "55"),
                        ("MaxSpeedFocal", "65"),
                    ],
                    vec![],
                )],
            )
        };

        let cameras_doc = BmlDocument {
            version: 0,
            root: elem(
                "CamerasRoot",
                vec![],
                vec![elem(
                    "CameraGroup",
                    vec![],
                    vec![
                        make_cockpit_cam("COCKPIT_2012", 17),
                        make_cockpit_cam("COCKPIT_2012_NEAR", 15),
                        make_other_cam("PhysicCockpitCamera", "BONNET"),
                        make_other_cam("PhysicGroundCamera", "GROUND"),
                        make_other_cam("Physic3rdPersonCamera", "3RD_PERS_2012"),
                    ],
                )],
            ),
        };

        let dirt_doc = BmlDocument {
            version: 0,
            root: elem(
                "DirtProperties",
                vec![],
                vec![
                    elem(
                        "DirtType",
                        vec![
                            ("id", "Fine"),
                            ("minSpeed", "15"),
                            ("maxSpeed", "80"),
                            ("timeToMaxDirt", "35"),
                        ],
                        vec![],
                    ),
                    elem(
                        "DirtType",
                        vec![
                            ("id", "Coarse"),
                            ("minSpeed", "15"),
                            ("maxSpeed", "70"),
                            ("timeToMaxDirt", "30"),
                        ],
                        vec![],
                    ),
                ],
            ),
        };

        let physics_doc = BmlDocument {
            version: 0,
            root: elem("Physics", vec![("Grip", mod_tag.unwrap_or("1.0"))], vec![]),
        };

        let archive = MixArchive {
            version: 1,
            flags: 1,
            entries: vec![
                make_entry(BML_INIT_PHASE, init_doc),
                make_entry(BML_RENDER_PIPELINE, rp_doc),
                make_entry(BML_RENDER_TARGETS, rt_doc),
                make_entry(BML_DIRT_PROPERTIES, dirt_doc),
                make_entry(r"DATA\PHYSICS\CARS.BML", physics_doc),
                make_entry(BML_CAMERAS, cameras_doc),
            ],
        };
        serialize_mix(&archive).expect("serialize synthetic mix")
    }

    #[test]
    fn compose_applies_all_nine_tweaks_preserves_invariants_and_never_touches_physics() {
        let base = synthetic_data_mix_bytes(None, true);
        let base_archive = parse_mix(&base).expect("parse base");
        let base_physics_payload = base_archive.entries[4].payload.clone();

        let all_tweaks = GameTweaksConfig {
            skip_intro: true,
            disable_bloom: true,
            disable_dof: true,
            disable_motion_blur: true,
            disable_lens_flare: true,
            disable_vignetting: true,
            shadow_quality: ShadowQualityPreset::Off,
            disable_water_drops: true,
            clean_car: true,
            ..GameTweaksConfig::default()
        };
        let composed = compose_data_mix_bytes(&base, &all_tweaks).expect("compose all tweaks");
        let out_archive = parse_mix(&composed).expect("parse composed");

        // Physics payload must be untouched byte-for-byte.
        assert_eq!(out_archive.entries[4].payload, base_physics_payload);

        let rp = find_bml_entry(&out_archive, BML_RENDER_PIPELINE).expect("rp");
        let race = rp
            .root
            .children
            .iter()
            .find(|c| c.get_attr("Type") == Some("Race"))
            .expect("Race scene");
        let race_names: Vec<&str> = race
            .children
            .iter()
            .filter_map(|c| c.get_attr("Name"))
            .collect();
        assert_eq!(
            race_names,
            vec![
                "OpaqueStaticSection",
                "GrassSection",
                "FoliageSection",
                "ParticlesLowRes",
            ]
        );

        let shadow_scene = rp
            .root
            .children
            .iter()
            .find(|c| c.get_attr("Type") == Some("Shadowmap"))
            .expect("Shadowmap scene");
        assert!(shadow_scene.children.is_empty());

        let water_scene = rp
            .root
            .children
            .iter()
            .find(|c| c.get_attr("Type") == Some("WaterDrop"))
            .expect("WaterDrop scene");
        assert!(water_scene.children.is_empty());

        let dirt = find_bml_entry(&out_archive, BML_DIRT_PROPERTIES).expect("dirt");
        for dt in &dirt.root.children {
            assert_eq!(dt.get_attr("timeToMaxDirt"), Some("99999"));
            assert_eq!(dt.get_attr("minSpeed"), Some("999"));
        }

        // Verify Low and High shadow presets.
        for (preset, exp_shadow, exp_low) in [
            (ShadowQualityPreset::Low, ("896", "448"), ("256", "256")),
            (
                ShadowQualityPreset::High,
                ("2048", "1024"),
                ("1024", "1024"),
            ),
        ] {
            let t = GameTweaksConfig {
                shadow_quality: preset,
                ..GameTweaksConfig::default()
            };
            let bytes = compose_data_mix_bytes(&base, &t).expect("compose shadow preset");
            let arch = parse_mix(&bytes).expect("parse");
            let rt = find_bml_entry(&arch, BML_RENDER_TARGETS).expect("rt");
            let s = rt
                .root
                .children
                .iter()
                .find(|c| c.get_attr("RenderTargetGroup") == Some("Shadow"))
                .expect("Shadow");
            let l = rt
                .root
                .children
                .iter()
                .find(|c| c.get_attr("RenderTargetGroup") == Some("LowResShadow"))
                .expect("LowResShadow");
            assert_eq!(
                (s.get_attr("Width"), s.get_attr("Height")),
                (Some(exp_shadow.0), Some(exp_shadow.1))
            );
            assert_eq!(
                (l.get_attr("Width"), l.get_attr("Height")),
                (Some(exp_low.0), Some(exp_low.1))
            );
        }
    }

    #[test]
    fn three_layer_composition_with_staging_drift_and_atomic_abort() {
        let guard = TempDirGuard::new("matrix");
        let game_dir = guard.path().join("WRC 4");
        fs::create_dir_all(&game_dir).expect("mkdir game_dir");
        fs::write(game_dir.join("MIXFILES.LST"), "@Data.mix\r\n").expect("write lst");

        let vanilla_bytes = synthetic_data_mix_bytes(None, true);
        let vanilla_sha_static: &'static str =
            Box::leak(sha256_bytes_hex(&vanilla_bytes).into_boxed_str());
        fs::write(game_dir.join("Data.mix"), &vanilla_bytes).expect("write vanilla Data.mix");

        let catalog = [MixFileSpec {
            relative_path: DATA_MIX_RELATIVE_PATH,
            vanilla_sha256: vanilla_sha_static,
        }];
        let settings_path = guard.path().join("settings.json");

        // 1. Apply tweaks over vanilla.
        let tweaks_a = GameTweaksConfig {
            skip_intro: true,
            disable_bloom: true,
            shadow_quality: ShadowQualityPreset::Off,
            ..GameTweaksConfig::default()
        };
        let status = apply_game_tweaks_with(
            &game_dir,
            &tweaks_a,
            vanilla_sha_static,
            Some(&settings_path),
            || Ok(false),
            hard_link_paths,
        )
        .expect("apply over vanilla");
        assert_eq!(status.live_state, DataMixLiveState::Tweaked);
        assert_eq!(status.base_source, DataMixBaseSource::Vanilla);
        assert!(status.sha_data_mix_warning);
        assert!(status.vanilla_backup_exists);
        let composed_v1_sha = status.expected_sha256.clone().expect("composed sha");

        // 2. Stage an external Data.mix mod while tweaks are active.
        let mod_v1_path = guard.path().join("mod_v1.mix");
        let mod_v1_bytes = synthetic_data_mix_bytes(Some("1.5"), true);
        let mod_v1_sha = sha256_bytes_hex(&mod_v1_bytes);
        fs::write(&mod_v1_path, &mod_v1_bytes).expect("write mod v1");

        let stg_status = stage_mod_file_with(
            &game_dir,
            "Data.mix",
            mod_v1_path.to_str().expect("str"),
            &catalog,
            || Ok(false),
            hard_link_paths,
        )
        .expect("stage external mod v1");
        assert_eq!(stg_status.entries.len(), 1);
        assert_eq!(stg_status.entries[0].deployed_sha256, mod_v1_sha);

        let twk_after_stage =
            get_game_tweaks_status_with(&game_dir, vanilla_sha_static).expect("status");
        assert_eq!(twk_after_stage.live_state, DataMixLiveState::Tweaked);
        assert_eq!(twk_after_stage.base_source, DataMixBaseSource::StagedMod);
        assert_ne!(
            twk_after_stage.live_sha256.as_deref(),
            Some(mod_v1_sha.as_str())
        );
        assert_ne!(
            twk_after_stage.live_sha256.as_deref(),
            Some(composed_v1_sha.as_str())
        );
        // Verify external mod's custom Physics tag survived inside live Data.mix!
        let live_arch = parse_mix(&fs::read(game_dir.join("Data.mix")).expect("read live"))
            .expect("parse live");
        let live_phys = find_bml_entry(&live_arch, r"DATA\PHYSICS\CARS.BML").expect("phys");
        assert_eq!(live_phys.root.get_attr("Grip"), Some("1.5"));

        // 3. Re-stage external Data.mix mod v2 while tweaks are active (no false conflict).
        let mod_v2_path = guard.path().join("mod_v2.mix");
        let mod_v2_bytes = synthetic_data_mix_bytes(Some("2.0"), true);
        let mod_v2_sha = sha256_bytes_hex(&mod_v2_bytes);
        fs::write(&mod_v2_path, &mod_v2_bytes).expect("write mod v2");
        let stg_v2 = stage_mod_file_with(
            &game_dir,
            "Data.mix",
            mod_v2_path.to_str().expect("str"),
            &catalog,
            || Ok(false),
            hard_link_paths,
        )
        .expect("re-stage v2");
        assert_eq!(stg_v2.entries[0].deployed_sha256, mod_v2_sha);

        // 4. Stage an incompatible external Data.mix (missing Race scene) -> atomic MixPatchFailed.
        let bad_mod_path = guard.path().join("bad_mod.mix");
        fs::write(&bad_mod_path, synthetic_data_mix_bytes(Some("9.9"), false))
            .expect("write bad mod");
        let pre_fail_live =
            compute_file_sha256_hex(&game_dir.join("Data.mix"), ErrorCode::StagingIoFailed)
                .expect("live sha");
        let err = stage_mod_file_with(
            &game_dir,
            "Data.mix",
            bad_mod_path.to_str().expect("str"),
            &catalog,
            || Ok(false),
            hard_link_paths,
        )
        .expect_err("incompatible mod must abort");
        assert_eq!(err.code, ErrorCode::MixPatchFailed);
        assert_eq!(
            compute_file_sha256_hex(&game_dir.join("Data.mix"), ErrorCode::StagingIoFailed)
                .expect("live sha unchanged"),
            pre_fail_live
        );

        // 5. Reset tweaks while external mod v2 is staged -> reverts to StagedModOnly.
        let reset_with_mod = reset_game_tweaks_with(
            &game_dir,
            vanilla_sha_static,
            Some(&settings_path),
            || Ok(false),
            hard_link_paths,
        )
        .expect("reset with mod");
        assert_eq!(reset_with_mod.live_state, DataMixLiveState::StagedModOnly);
        assert!(!reset_with_mod.sha_data_mix_warning);
        assert_eq!(
            reset_with_mod.live_sha256.as_deref(),
            Some(mod_v2_sha.as_str())
        );

        // 6. Re-apply tweaks, then unstage external mod -> re-composes onto vanilla!
        let _ = apply_game_tweaks_with(
            &game_dir,
            &tweaks_a,
            vanilla_sha_static,
            Some(&settings_path),
            || Ok(false),
            hard_link_paths,
        )
        .expect("re-apply");
        let after_unstage =
            restore_vanilla_file_with(&game_dir, "Data.mix", &catalog, || Ok(false))
                .expect("unstage Data.mix");
        assert!(after_unstage.entries.is_empty());
        let twk_after_unstage =
            get_game_tweaks_status_with(&game_dir, vanilla_sha_static).expect("status");
        assert_eq!(twk_after_unstage.base_source, DataMixBaseSource::Vanilla);
        assert_eq!(twk_after_unstage.live_state, DataMixLiveState::Tweaked);

        // 7. Drift detection (Steam Verify overwrites Data.mix with vanilla).
        fs::write(game_dir.join("Data.mix"), &vanilla_bytes).expect("simulate steam verify");
        let drifted =
            get_game_tweaks_status_with(&game_dir, vanilla_sha_static).expect("drift status");
        assert_eq!(drifted.live_state, DataMixLiveState::DriftedResetToVanilla);

        // 8. Reset tweaks -> pure Vanilla.
        let pure_vanilla = reset_game_tweaks_with(
            &game_dir,
            vanilla_sha_static,
            Some(&settings_path),
            || Ok(false),
            hard_link_paths,
        )
        .expect("reset to pure vanilla");
        assert_eq!(pure_vanilla.live_state, DataMixLiveState::Vanilla);
        assert!(!pure_vanilla.has_active_tweaks);
        assert!(!pure_vanilla.sha_data_mix_warning);
    }

    #[test]
    fn game_running_and_hardlink_fallback_and_corrupt_manifest_recovery() {
        let guard = TempDirGuard::new("guards");
        let game_dir = guard.path().join("WRC 4");
        fs::create_dir_all(&game_dir).expect("mkdir");
        fs::write(game_dir.join("MIXFILES.LST"), "@Data.mix\r\n").expect("lst");
        let vanilla = synthetic_data_mix_bytes(None, true);
        let vanilla_sha: &'static str = Box::leak(sha256_bytes_hex(&vanilla).into_boxed_str());
        fs::write(game_dir.join("Data.mix"), &vanilla).expect("write");

        let running_err = apply_game_tweaks_with(
            &game_dir,
            &GameTweaksConfig {
                skip_intro: true,
                ..GameTweaksConfig::default()
            },
            vanilla_sha,
            None,
            || Ok(true),
            hard_link_paths,
        )
        .expect_err("game running");
        assert_eq!(running_err.code, ErrorCode::GameRunning);

        // Simulated exFAT / cross-device fallback (ERROR_NOT_SUPPORTED = 50).
        let copy_status = apply_game_tweaks_with(
            &game_dir,
            &GameTweaksConfig {
                clean_car: true,
                ..GameTweaksConfig::default()
            },
            vanilla_sha,
            None,
            || Ok(false),
            |_, _| Err(std::io::Error::from_raw_os_error(50)),
        )
        .expect("copy fallback");
        assert_eq!(copy_status.deploy_mode, Some(DeployMode::Copy));

        // Corrupt tweaks_manifest.json recovers cleanly via reset_game_tweaks_with.
        fs::write(
            game_dir.join(LAUNCHER_META_DIR).join(TWEAKS_MANIFEST_FILE),
            "{corrupt",
        )
        .expect("corrupt manifest");
        let recovered =
            reset_game_tweaks_with(&game_dir, vanilla_sha, None, || Ok(false), hard_link_paths)
                .expect("reset recovers");
        assert_eq!(recovered.live_state, DataMixLiveState::Vanilla);
    }

    #[test]
    #[ignore = "requires local WRC 4 Steam installation with vanilla Data.mix"]
    fn live_vanilla_data_mix_522_bml_and_noop_round_trip() {
        let backup = Path::new(
            r"D:\SteamLibrary\steamapps\common\WRC 4\_wrc4_launcher\vanilla_backup\Data.mix.vanilla",
        );
        let live = Path::new(r"D:\SteamLibrary\steamapps\common\WRC 4\Data.mix");
        let source = if backup.is_file() { backup } else { live };
        let raw = fs::read(source).expect("read vanilla Data.mix");
        assert_eq!(sha256_bytes_hex(&raw), VANILLA_DATA_MIX_SHA256);

        let archive = parse_mix(&raw).expect("parse Data.mix");
        assert_eq!(archive.entries.len(), 562);

        let mut bml_count = 0usize;
        for entry in &archive.entries {
            if !entry.name.ends_with(".BML") || entry.eflags == crate::mix::EFLAGS_EXTERNAL {
                continue;
            }
            let dec = decompress_entry(entry).expect("decompress BML");
            let doc = parse_bml(&dec).expect("parse BML");
            let reenc = serialize_bml(&doc).expect("serialize BML");
            assert_eq!(reenc, dec, "BML round-trip mismatch on {}", entry.name);
            bml_count += 1;
        }
        assert_eq!(bml_count, 522);

        let noop = serialize_mix(&archive).expect("serialize noop Data.mix");
        assert_eq!(
            noop, raw,
            "No-op Data.mix round-trip must be byte-identical"
        );

        let all_tweaks_wide = GameTweaksConfig {
            skip_intro: true,
            disable_bloom: true,
            disable_dof: true,
            disable_motion_blur: true,
            disable_lens_flare: true,
            disable_vignetting: true,
            shadow_quality: ShadowQualityPreset::Off,
            disable_water_drops: true,
            clean_car: true,
            cockpit_fov: CockpitFovPreset::Wide,
            cockpit_head_inertia: CockpitHeadInertiaPreset::Dynamic,
            reflections_quality: ReflectionsQualityPreset::Performance,
            disable_ground_grass: true,
        };
        let patched = compose_data_mix_bytes(&raw, &all_tweaks_wide).expect("compose all tweaks");
        let patched_arch = parse_mix(&patched).expect("re-parse patched");
        verify_post_patch_invariants(&patched_arch).expect("invariants");

        fn collect_cameras<'a>(node: &'a BmlNode, out: &mut Vec<&'a BmlNode>) {
            if node.node_type == 1 && node.name == "psCameras" {
                out.push(node);
            }
            for child in &node.children {
                collect_cameras(child, out);
            }
        }

        let vanilla_cam_doc = find_bml_entry(&archive, BML_CAMERAS).expect("vanilla cameras");
        let patched_cam_doc = find_bml_entry(&patched_arch, BML_CAMERAS).expect("patched cameras");
        let mut vanilla_cams = Vec::new();
        let mut patched_cams = Vec::new();
        collect_cameras(&vanilla_cam_doc.root, &mut vanilla_cams);
        collect_cameras(&patched_cam_doc.root, &mut patched_cams);
        assert_eq!(patched_cams.len(), vanilla_cams.len());

        let mut movement_updated = 0usize;
        let mut checked_cockpit = 0usize;
        for (target_name, expected_models) in [("COCKPIT_2012", 17usize), ("COCKPIT_2012_NEAR", 15)]
        {
            let v_cam = vanilla_cams
                .iter()
                .copied()
                .find(|c| {
                    c.get_attr("m_uiClassId") == Some("PhysicCockpitCamera")
                        && c.get_attr("m_szCameraName") == Some(target_name)
                })
                .unwrap_or_else(|| panic!("missing vanilla {target_name}"));
            let p_cam = patched_cams
                .iter()
                .copied()
                .find(|c| {
                    c.get_attr("m_uiClassId") == Some("PhysicCockpitCamera")
                        && c.get_attr("m_szCameraName") == Some(target_name)
                })
                .unwrap_or_else(|| panic!("missing patched {target_name}"));
            checked_cockpit += 1;

            assert_eq!(p_cam.get_attr("m_fMovementPercentage"), Some("0.75"));
            movement_updated += 1;

            let v_other_attrs: Vec<_> = v_cam
                .attrs
                .iter()
                .filter(|a| a.key != "m_fMovementPercentage")
                .collect();
            let p_other_attrs: Vec<_> = p_cam
                .attrs
                .iter()
                .filter(|a| a.key != "m_fMovementPercentage")
                .collect();
            assert_eq!(
                p_other_attrs, v_other_attrs,
                "non-inertia/Look-to-Apex attrs mutated on {target_name}"
            );

            let v_behav = v_cam
                .children
                .iter()
                .find(|c| {
                    c.node_type == 1
                        && c.name == "m_oBehaviours"
                        && c.get_attr("m_uiClassId") == Some("BehavSpeedToFocal")
                })
                .expect("vanilla BehavSpeedToFocal");
            let p_behav = p_cam
                .children
                .iter()
                .find(|c| {
                    c.node_type == 1
                        && c.name == "m_oBehaviours"
                        && c.get_attr("m_uiClassId") == Some("BehavSpeedToFocal")
                })
                .expect("patched BehavSpeedToFocal");
            assert_eq!(p_behav.get_attr("m_bEnabled"), Some("true"));
            assert_eq!(p_behav.get_attr("MinSpeedFocal"), Some("66"));
            assert_eq!(p_behav.get_attr("MaxSpeedFocal"), Some("76"));
            assert_eq!(p_behav.get_attr("MinSpeed"), v_behav.get_attr("MinSpeed"));
            assert_eq!(p_behav.get_attr("MaxSpeed"), v_behav.get_attr("MaxSpeed"));

            let v_models: Vec<&BmlNode> = v_cam
                .children
                .iter()
                .filter(|c| c.node_type == 1 && c.name == "m_psModelParams")
                .collect();
            let p_models: Vec<&BmlNode> = p_cam
                .children
                .iter()
                .filter(|c| c.node_type == 1 && c.name == "m_psModelParams")
                .collect();
            assert_eq!(p_models.len(), expected_models);
            assert_eq!(v_models.len(), expected_models);
            for (v_mp, p_mp) in v_models.iter().zip(p_models.iter()) {
                let v_p = v_mp
                    .children
                    .iter()
                    .find(|c| c.node_type == 1 && c.name == "m_psParams")
                    .expect("vanilla m_psParams");
                let p_p = p_mp
                    .children
                    .iter()
                    .find(|c| c.node_type == 1 && c.name == "m_psParams")
                    .expect("patched m_psParams");
                assert_eq!(p_p.get_attr("m_fMovementPercentage"), Some("0.75"));
                movement_updated += 1;
                let v_p_other: Vec<_> = v_p
                    .attrs
                    .iter()
                    .filter(|a| a.key != "m_fMovementPercentage")
                    .collect();
                let p_p_other: Vec<_> = p_p
                    .attrs
                    .iter()
                    .filter(|a| a.key != "m_fMovementPercentage")
                    .collect();
                assert_eq!(p_p_other, v_p_other);
            }
        }
        assert_eq!(checked_cockpit, 2);
        assert_eq!(movement_updated, 34);

        for untouched_name in ["BONNET", "GROUND", "3RD_PERS_2012"] {
            let v_matches: Vec<&BmlNode> = vanilla_cams
                .iter()
                .copied()
                .filter(|c| c.get_attr("m_szCameraName") == Some(untouched_name))
                .collect();
            let p_matches: Vec<&BmlNode> = patched_cams
                .iter()
                .copied()
                .filter(|c| c.get_attr("m_szCameraName") == Some(untouched_name))
                .collect();
            assert!(
                !v_matches.is_empty(),
                "expected at least one `{untouched_name}` camera in vanilla Data.mix"
            );
            assert_eq!(
                p_matches, v_matches,
                "`{untouched_name}` camera must remain byte-identical to vanilla"
            );
        }

        // ExtraWide FOV variant on real Build 206910 archive
        let all_tweaks_extrawide = GameTweaksConfig {
            cockpit_fov: CockpitFovPreset::ExtraWide,
            ..all_tweaks_wide
        };
        let ew_patched =
            compose_data_mix_bytes(&raw, &all_tweaks_extrawide).expect("compose extrawide");
        let ew_arch = parse_mix(&ew_patched).expect("re-parse extrawide");
        verify_post_patch_invariants(&ew_arch).expect("extrawide invariants");
        let ew_cam_doc = find_bml_entry(&ew_arch, BML_CAMERAS).expect("extrawide cameras");
        let mut ew_cams = Vec::new();
        collect_cameras(&ew_cam_doc.root, &mut ew_cams);
        for target_name in ["COCKPIT_2012", "COCKPIT_2012_NEAR"] {
            let p_cam = ew_cams
                .iter()
                .copied()
                .find(|c| {
                    c.get_attr("m_uiClassId") == Some("PhysicCockpitCamera")
                        && c.get_attr("m_szCameraName") == Some(target_name)
                })
                .unwrap_or_else(|| panic!("missing extrawide {target_name}"));
            let p_behav = p_cam
                .children
                .iter()
                .find(|c| {
                    c.node_type == 1
                        && c.name == "m_oBehaviours"
                        && c.get_attr("m_uiClassId") == Some("BehavSpeedToFocal")
                })
                .expect("extrawide BehavSpeedToFocal");
            assert_eq!(p_behav.get_attr("m_bEnabled"), Some("true"));
            assert_eq!(p_behav.get_attr("MinSpeedFocal"), Some("70"));
            assert_eq!(p_behav.get_attr("MaxSpeedFocal"), Some("78"));
        }

        // Aggressive head inertia variant on real Build 206910 archive (34 nodes -> "1.0")
        let all_tweaks_aggressive = GameTweaksConfig {
            cockpit_head_inertia: CockpitHeadInertiaPreset::Aggressive,
            ..all_tweaks_wide
        };
        let agg_patched =
            compose_data_mix_bytes(&raw, &all_tweaks_aggressive).expect("compose aggressive");
        let agg_arch = parse_mix(&agg_patched).expect("re-parse aggressive");
        verify_post_patch_invariants(&agg_arch).expect("aggressive invariants");
        let agg_cam_doc = find_bml_entry(&agg_arch, BML_CAMERAS).expect("aggressive cameras");
        let mut agg_cams = Vec::new();
        collect_cameras(&agg_cam_doc.root, &mut agg_cams);
        let mut agg_movement_updated = 0usize;
        for (target_name, expected_models) in [("COCKPIT_2012", 17usize), ("COCKPIT_2012_NEAR", 15)]
        {
            let p_cam = agg_cams
                .iter()
                .copied()
                .find(|c| {
                    c.get_attr("m_uiClassId") == Some("PhysicCockpitCamera")
                        && c.get_attr("m_szCameraName") == Some(target_name)
                })
                .unwrap_or_else(|| panic!("missing aggressive {target_name}"));
            assert_eq!(p_cam.get_attr("m_fMovementPercentage"), Some("1.0"));
            agg_movement_updated += 1;
            let p_models: Vec<&BmlNode> = p_cam
                .children
                .iter()
                .filter(|c| c.node_type == 1 && c.name == "m_psModelParams")
                .collect();
            assert_eq!(p_models.len(), expected_models);
            for p_mp in &p_models {
                let p_p = p_mp
                    .children
                    .iter()
                    .find(|c| c.node_type == 1 && c.name == "m_psParams")
                    .expect("aggressive m_psParams");
                assert_eq!(p_p.get_attr("m_fMovementPercentage"), Some("1.0"));
                agg_movement_updated += 1;
            }
        }
        assert_eq!(agg_movement_updated, 34);

        // Reflections Performance (5 RTs) + all 8 active RTs Enabled="true"
        let rt_doc = find_bml_entry(&patched_arch, BML_RENDER_TARGETS).expect("render targets");
        for (group, exp_w, exp_h) in [
            ("Environment", "64", "64"),
            ("RearView", "128", "128"),
            ("BonnetReflection", "25", "25"),
            ("DynamicReflection", "16", "16"),
            ("RealTimeScreen", "256", "128"),
        ] {
            let node = rt_doc
                .root
                .children
                .iter()
                .find(|c| c.node_type == 1 && c.get_attr("RenderTargetGroup") == Some(group))
                .unwrap_or_else(|| panic!("missing RT `{group}`"));
            assert_eq!(
                (node.get_attr("Width"), node.get_attr("Height")),
                (Some(exp_w), Some(exp_h)),
                "unexpected Performance dims on `{group}`"
            );
        }
        for active_rt in [
            "Shadow",
            "LowResShadow",
            "WindshieldDropsAndDirt",
            "Environment",
            "RearView",
            "BonnetReflection",
            "DynamicReflection",
            "RealTimeScreen",
        ] {
            let node = rt_doc
                .root
                .children
                .iter()
                .find(|c| c.node_type == 1 && c.get_attr("RenderTargetGroup") == Some(active_rt))
                .unwrap_or_else(|| panic!("missing active RT `{active_rt}`"));
            assert_eq!(
                node.get_attr("Enabled"),
                Some("true"),
                "`{active_rt}` must remain Enabled=\"true\""
            );
        }

        // Render pipeline: GrassSection omitted in Race; FoliageSection, ParticlesLowRes, and all 10 Scenes intact
        let rp_doc = find_bml_entry(&patched_arch, BML_RENDER_PIPELINE).expect("render pipeline");
        let scene_types: Vec<&str> = rp_doc
            .root
            .children
            .iter()
            .filter(|c| c.node_type == 1 && c.name == "Scene")
            .filter_map(|c| c.get_attr("Type"))
            .collect();
        for required_scene in [
            "Shadowmap",
            "EnvMap",
            "CubeMap",
            "RearviewMirror",
            "ShadowMapLowRes",
            "Reflection",
            "Reflection_SkyOnly",
            "WaterDrop",
            "Race",
            "PhotoMode",
        ] {
            assert!(
                scene_types.contains(&required_scene),
                "missing <Scene Type=\"{required_scene}\">"
            );
        }
        assert_eq!(scene_types.len(), 10);

        let race_scene = rp_doc
            .root
            .children
            .iter()
            .find(|c| c.node_type == 1 && c.name == "Scene" && c.get_attr("Type") == Some("Race"))
            .expect("Race scene");
        let race_sections: Vec<&str> = race_scene
            .children
            .iter()
            .filter(|c| c.node_type == 1 && c.name == "RenderSectionName")
            .filter_map(|c| c.get_attr("Name"))
            .collect();
        assert!(!race_sections.contains(&"GrassSection"));
        assert!(race_sections.contains(&"FoliageSection"));
        assert!(race_sections.contains(&"ParticlesLowRes"));

        // DATA\PHYSICS\* entries remain byte-identical to vanilla
        let vanilla_physics: Vec<_> = archive
            .entries
            .iter()
            .filter(|e| e.name.to_ascii_uppercase().starts_with(r"DATA\PHYSICS\"))
            .collect();
        let patched_physics: Vec<_> = patched_arch
            .entries
            .iter()
            .filter(|e| e.name.to_ascii_uppercase().starts_with(r"DATA\PHYSICS\"))
            .collect();
        assert!(
            !vanilla_physics.is_empty(),
            "expected DATA\\PHYSICS\\* entries in vanilla Data.mix"
        );
        assert_eq!(patched_physics.len(), vanilla_physics.len());
        for (v_entry, p_entry) in vanilla_physics.iter().zip(patched_physics.iter()) {
            assert_eq!(p_entry.name, v_entry.name);
            assert_eq!(p_entry.eflags, v_entry.eflags);
            assert_eq!(p_entry.uncomp_size, v_entry.uncomp_size);
            assert_eq!(
                p_entry.payload, v_entry.payload,
                "DATA\\PHYSICS entry `{}` must remain byte-identical to vanilla",
                v_entry.name
            );
        }
    }

    #[test]
    fn h7_reconcile_rejects_tampered_staged_data_mix() {
        let guard = TempDirGuard::new("h7_tampered_staging");
        let game_dir = guard.path().join("WRC 4");
        fs::create_dir_all(&game_dir).expect("mkdir");
        fs::write(game_dir.join("MIXFILES.LST"), "@Data.mix\r\n").expect("lst");

        let vanilla = synthetic_data_mix_bytes(None, true);
        let vanilla_sha: &'static str = Box::leak(sha256_bytes_hex(&vanilla).into_boxed_str());
        fs::write(game_dir.join("Data.mix"), &vanilla).expect("write vanilla");

        let catalog = [MixFileSpec {
            relative_path: DATA_MIX_RELATIVE_PATH,
            vanilla_sha256: vanilla_sha,
        }];
        let mod_path = guard.path().join("mod.mix");
        fs::write(&mod_path, synthetic_data_mix_bytes(Some("1.5"), true)).expect("write mod");

        stage_mod_file_with(
            &game_dir,
            "Data.mix",
            mod_path.to_str().expect("str"),
            &catalog,
            || Ok(false),
            hard_link_paths,
        )
        .expect("stage mod");

        let staged_file = game_dir
            .join(LAUNCHER_META_DIR)
            .join("staging")
            .join("Data.mix");
        fs::write(&staged_file, synthetic_data_mix_bytes(Some("9.9"), true)).expect("tamper");

        let err_vanilla = reconcile_data_mix_with(
            &game_dir,
            &GameTweaksConfig::default(),
            vanilla_sha,
            hard_link_paths,
        )
        .expect_err("tampered staging Data.mix must fail on reset");
        assert!(
            matches!(
                err_vanilla.code,
                ErrorCode::StagingConflict | ErrorCode::HashMismatch
            ),
            "unexpected code: {:?}",
            err_vanilla.code
        );

        let err_tweaked = reconcile_data_mix_with(
            &game_dir,
            &GameTweaksConfig {
                skip_intro: true,
                ..GameTweaksConfig::default()
            },
            vanilla_sha,
            hard_link_paths,
        )
        .expect_err("tampered staging Data.mix must fail on tweak compose");
        assert!(
            matches!(
                err_tweaked.code,
                ErrorCode::StagingConflict | ErrorCode::HashMismatch
            ),
            "unexpected code: {:?}",
            err_tweaked.code
        );

        // Tampered vanilla backup with no staging entry fails both reset and compose paths.
        fs::remove_file(
            game_dir
                .join(LAUNCHER_META_DIR)
                .join("staging_manifest.json"),
        )
        .expect("remove staging manifest");
        let backup_path = game_dir
            .join(LAUNCHER_META_DIR)
            .join("vanilla_backup")
            .join("Data.mix.vanilla");
        fs::write(&backup_path, b"corrupt-vanilla-backup").expect("tamper backup");
        let err_bak_reset = reconcile_data_mix_with(
            &game_dir,
            &GameTweaksConfig::default(),
            vanilla_sha,
            hard_link_paths,
        )
        .expect_err("tampered backup must fail reset");
        assert_eq!(err_bak_reset.code, ErrorCode::StagingVanillaMismatch);
        let err_bak_tweak = reconcile_data_mix_with(
            &game_dir,
            &GameTweaksConfig {
                skip_intro: true,
                ..GameTweaksConfig::default()
            },
            vanilla_sha,
            hard_link_paths,
        )
        .expect_err("tampered backup must fail tweak compose");
        assert_eq!(err_bak_tweak.code, ErrorCode::StagingVanillaMismatch);

        // Oversized tweaks_manifest.json (> 1 MiB) is rejected by read_file_bounded.
        let big = vec![b' '; (1024 * 1024) + 16];
        fs::write(
            game_dir.join(LAUNCHER_META_DIR).join(TWEAKS_MANIFEST_FILE),
            big,
        )
        .expect("write oversized tweaks_manifest");
        let err_big =
            load_tweaks_manifest(&game_dir).expect_err("oversized tweaks_manifest must fail");
        assert_eq!(err_big.code, ErrorCode::MixPatchFailed);
    }

    #[test]
    fn h8_deploy_composed_failure_rolls_back_composed_file_and_manifest() {
        let guard = TempDirGuard::new("h8_deploy_rollback");
        let game_dir = guard.path().join("WRC 4");
        fs::create_dir_all(&game_dir).expect("mkdir");
        fs::write(game_dir.join("MIXFILES.LST"), "@Data.mix\r\n").expect("lst");

        let vanilla = synthetic_data_mix_bytes(None, true);
        let vanilla_sha: &'static str = Box::leak(sha256_bytes_hex(&vanilla).into_boxed_str());
        fs::write(game_dir.join("Data.mix"), &vanilla).expect("write vanilla");

        let tweaks_v1 = GameTweaksConfig {
            skip_intro: true,
            ..GameTweaksConfig::default()
        };
        apply_game_tweaks_with(
            &game_dir,
            &tweaks_v1,
            vanilla_sha,
            None,
            || Ok(false),
            hard_link_paths,
        )
        .expect("apply v1");

        let (_, composed_path, manifest_path) = tweaks_paths(&game_dir);
        let prior_composed = fs::read(&composed_path).expect("read prior composed");
        let prior_manifest = fs::read(&manifest_path).expect("read prior manifest");
        let prior_live = fs::read(game_dir.join("Data.mix")).expect("read prior live");

        let tweaks_v2 = GameTweaksConfig {
            clean_car: true,
            ..GameTweaksConfig::default()
        };
        let err = reconcile_data_mix_with(&game_dir, &tweaks_v2, vanilla_sha, |_, _| {
            Err(std::io::Error::from_raw_os_error(5))
        })
        .expect_err("link failure must abort");
        assert_eq!(err.code, ErrorCode::StagingIoFailed);

        assert_eq!(
            fs::read(&composed_path).expect("composed restored"),
            prior_composed
        );
        assert_eq!(
            fs::read(&manifest_path).expect("manifest restored"),
            prior_manifest
        );
        assert_eq!(
            fs::read(game_dir.join("Data.mix")).expect("live restored"),
            prior_live
        );
    }

    #[test]
    fn compose_motion_blur_normalizes_and_enforces_bloom() {
        let base = synthetic_data_mix_bytes(None, true);
        let unnormalized = GameTweaksConfig {
            disable_motion_blur: true,
            disable_bloom: false,
            ..GameTweaksConfig::default()
        };

        let composed = compose_data_mix_bytes(&base, &unnormalized).expect("compose motion blur");
        let arch = parse_mix(&composed).expect("parse composed");
        let rp = find_bml_entry(&arch, BML_RENDER_PIPELINE).expect("rp");
        let race = rp
            .root
            .children
            .iter()
            .find(|c| c.get_attr("Type") == Some("Race"))
            .expect("Race scene");
        let race_names: Vec<&str> = race
            .children
            .iter()
            .filter_map(|c| c.get_attr("Name"))
            .collect();
        assert!(!race_names.contains(&"MotionBlur"));
        assert!(!race_names.contains(&"Bloom"));
        assert!(race_names.contains(&"OpaqueStaticSection"));
        assert!(race_names.contains(&"DOF"));
    }

    #[test]
    fn mutate_render_pipeline_rejects_unnormalized_motion_blur_without_bloom() {
        let base = synthetic_data_mix_bytes(None, true);
        let arch = parse_mix(&base).expect("parse base");
        let mut rp = find_bml_entry(&arch, BML_RENDER_PIPELINE).expect("rp");
        let unnormalized = GameTweaksConfig {
            disable_motion_blur: true,
            disable_bloom: false,
            ..GameTweaksConfig::default()
        };

        let err = mutate_render_pipeline(&mut rp, &unnormalized)
            .expect_err("unnormalized motion blur without bloom must be rejected");
        assert_eq!(err.code, ErrorCode::MixPatchFailed);
    }

    #[test]
    fn apply_game_tweaks_normalizes_manifest_and_preserves_disk_truth_on_legacy_read() {
        let guard = TempDirGuard::new("motion_blur_coupling");
        let game_dir = guard.path().join("WRC 4");
        fs::create_dir_all(&game_dir).expect("mkdir");
        fs::write(game_dir.join("MIXFILES.LST"), "@Data.mix\r\n").expect("lst");

        let vanilla = synthetic_data_mix_bytes(None, true);
        let vanilla_sha: &'static str = Box::leak(sha256_bytes_hex(&vanilla).into_boxed_str());
        fs::write(game_dir.join("Data.mix"), &vanilla).expect("write vanilla");
        let settings_path = guard.path().join("settings.json");

        let unnormalized = GameTweaksConfig {
            disable_motion_blur: true,
            disable_bloom: false,
            ..GameTweaksConfig::default()
        };
        let status = apply_game_tweaks_with(
            &game_dir,
            &unnormalized,
            vanilla_sha,
            Some(&settings_path),
            || Ok(false),
            hard_link_paths,
        )
        .expect("apply unnormalized motion blur");
        assert!(status.applied_tweaks.disable_motion_blur);
        assert!(status.applied_tweaks.disable_bloom);

        let manifest = load_tweaks_manifest(&game_dir)
            .expect("load manifest")
            .expect("manifest exists");
        assert!(manifest.applied_tweaks.disable_motion_blur);
        assert!(manifest.applied_tweaks.disable_bloom);

        let saved_settings =
            crate::settings::load_from_path(&settings_path).expect("load persisted settings");
        assert!(saved_settings.last_game_tweaks.disable_motion_blur);
        assert!(saved_settings.last_game_tweaks.disable_bloom);

        // Simulate a legacy v0.3.0 manifest on disk with disableMotionBlur=true, disableBloom=false.
        let (_, _, manifest_path) = tweaks_paths(&game_dir);
        let legacy_manifest = TweaksManifest {
            applied_tweaks: GameTweaksConfig {
                disable_motion_blur: true,
                disable_bloom: false,
                ..GameTweaksConfig::default()
            },
            ..manifest
        };
        save_tweaks_manifest(&manifest_path, &legacy_manifest).expect("write legacy manifest");

        let read_manifest = load_tweaks_manifest(&game_dir)
            .expect("read legacy manifest")
            .expect("manifest present");
        assert!(read_manifest.applied_tweaks.disable_motion_blur);
        assert!(!read_manifest.applied_tweaks.disable_bloom);

        let legacy_status =
            get_game_tweaks_status_with(&game_dir, vanilla_sha).expect("get legacy status");
        assert!(legacy_status.applied_tweaks.disable_motion_blur);
        assert!(!legacy_status.applied_tweaks.disable_bloom);
    }

    #[test]
    fn v03x_9_key_tweaks_manifest_deserializes_with_v040_defaults() {
        let guard = TempDirGuard::new("v03x_manifest_compat");
        let (_, _, manifest_path) = tweaks_paths(guard.path());
        fs::create_dir_all(manifest_path.parent().expect("parent")).expect("mkdir");
        fs::write(
            &manifest_path,
            r#"{
                "schemaVersion": 1,
                "baseSource": "Vanilla",
                "baseSha256": "aaaa",
                "composedSha256": "bbbb",
                "deployMode": "Hardlink",
                "appliedTweaks": {
                    "skipIntro": true,
                    "disableBloom": false,
                    "disableDof": false,
                    "disableMotionBlur": false,
                    "disableLensFlare": true,
                    "disableVignetting": false,
                    "shadowQuality": "High",
                    "disableWaterDrops": false,
                    "cleanCar": true
                }
            }"#,
        )
        .expect("write v0.3.x manifest");

        let manifest = load_tweaks_manifest(guard.path())
            .expect("load v0.3.x manifest")
            .expect("manifest exists");
        assert_eq!(manifest.schema_version, 1);
        assert!(manifest.applied_tweaks.skip_intro);
        assert!(manifest.applied_tweaks.disable_lens_flare);
        assert_eq!(
            manifest.applied_tweaks.shadow_quality,
            ShadowQualityPreset::High
        );
        assert!(manifest.applied_tweaks.clean_car);
        assert_eq!(manifest.applied_tweaks.cockpit_fov, CockpitFovPreset::Stock);
        assert_eq!(
            manifest.applied_tweaks.cockpit_head_inertia,
            CockpitHeadInertiaPreset::Stock
        );
        assert_eq!(
            manifest.applied_tweaks.reflections_quality,
            ReflectionsQualityPreset::Stock
        );
        assert!(!manifest.applied_tweaks.disable_ground_grass);
    }

    #[test]
    fn patch_allowlisted_bml_entry_rejects_physics_fxobj_and_env_performance() {
        let base = synthetic_data_mix_bytes(None, true);
        let mut archive = parse_mix(&base).expect("parse base");
        for forbidden in [
            r"DATA\PHYSICS\CARS.BML",
            r"DATA\EFFECTS\TEST.FXOBJ",
            r"DATA\ENV_PERFORMANCE.BML",
        ] {
            let err = patch_allowlisted_bml_entry(&mut archive, forbidden, |_doc| Ok(()))
                .expect_err("non-allowlisted BML path must be rejected");
            assert_eq!(err.code, ErrorCode::MixPatchFailed);
        }
    }

    #[test]
    fn cameras_fov_and_head_inertia_mutate_only_cockpit_2012_and_fail_closed() {
        let base = synthetic_data_mix_bytes(None, true);

        // Wide FOV + Dynamic Head Inertia
        let wide_and_inertia = GameTweaksConfig {
            cockpit_fov: CockpitFovPreset::Wide,
            cockpit_head_inertia: CockpitHeadInertiaPreset::Dynamic,
            ..GameTweaksConfig::default()
        };
        let composed =
            compose_data_mix_bytes(&base, &wide_and_inertia).expect("compose wide + inertia");
        let arch = parse_mix(&composed).expect("parse composed");
        let cam_doc = find_bml_entry(&arch, BML_CAMERAS).expect("cameras bml");
        let group = &cam_doc.root.children[0];

        let mut checked_cockpit = 0usize;
        let mut checked_negative = 0usize;
        for cam in &group.children {
            match cam.get_attr("m_szCameraName") {
                Some("COCKPIT_2012" | "COCKPIT_2012_NEAR") => {
                    checked_cockpit += 1;
                    assert_eq!(cam.get_attr("m_fMovementPercentage"), Some("0.75"));
                    assert_eq!(cam.get_attr("m_fSpeedTargetFactor"), Some("0.5"));
                    assert_eq!(cam.get_attr("m_fSpeedTargetLinearity"), Some("1.0"));
                    assert_eq!(cam.get_attr("m_bLookToApex"), Some("true"));

                    let behav = cam
                        .children
                        .iter()
                        .find(|c| c.get_attr("m_uiClassId") == Some("BehavSpeedToFocal"))
                        .expect("BehavSpeedToFocal");
                    assert_eq!(behav.get_attr("m_bEnabled"), Some("true"));
                    assert_eq!(behav.get_attr("MinSpeed"), Some("10"));
                    assert_eq!(behav.get_attr("MaxSpeed"), Some("160"));
                    assert_eq!(behav.get_attr("MinSpeedFocal"), Some("66"));
                    assert_eq!(behav.get_attr("MaxSpeedFocal"), Some("76"));

                    let model_params: Vec<&BmlNode> = cam
                        .children
                        .iter()
                        .filter(|c| c.name == "m_psModelParams")
                        .collect();
                    let expected_models = if cam.get_attr("m_szCameraName") == Some("COCKPIT_2012")
                    {
                        17
                    } else {
                        15
                    };
                    assert_eq!(model_params.len(), expected_models);
                    for (idx, mp) in model_params.iter().enumerate() {
                        let p = &mp.children[0];
                        assert_eq!(p.get_attr("m_fMovementPercentage"), Some("0.75"));
                        let expected_pos = format!("0.{idx},0.5,1.0");
                        assert_eq!(p.get_attr("m_vLocalPos"), Some(expected_pos.as_str()));
                    }
                }
                Some("BONNET" | "GROUND" | "3RD_PERS_2012") => {
                    checked_negative += 1;
                    assert_eq!(cam.get_attr("m_fMovementPercentage"), Some("0.2"));
                    let behav = &cam.children[0];
                    assert_eq!(behav.get_attr("m_bEnabled"), Some("false"));
                    assert_eq!(behav.get_attr("MinSpeedFocal"), Some("55"));
                    assert_eq!(behav.get_attr("MaxSpeedFocal"), Some("65"));
                }
                other => panic!("unexpected camera {other:?}"),
            }
        }
        assert_eq!(checked_cockpit, 2);
        assert_eq!(checked_negative, 3);

        // ExtraWide FOV alone leaves head inertia untouched
        let extrawide = GameTweaksConfig {
            cockpit_fov: CockpitFovPreset::ExtraWide,
            ..GameTweaksConfig::default()
        };
        let ew_bytes = compose_data_mix_bytes(&base, &extrawide).expect("compose extrawide");
        let ew_arch = parse_mix(&ew_bytes).expect("parse extrawide");
        let ew_cam = find_bml_entry(&ew_arch, BML_CAMERAS).expect("cameras");
        for cam in ew_cam.root.children[0].children.iter().take(2) {
            assert_eq!(cam.get_attr("m_fMovementPercentage"), Some("0.2"));
            let behav = &cam.children[0];
            assert_eq!(behav.get_attr("m_bEnabled"), Some("true"));
            assert_eq!(behav.get_attr("MinSpeedFocal"), Some("70"));
            assert_eq!(behav.get_attr("MaxSpeedFocal"), Some("78"));
        }

        // Fail closed when COCKPIT_2012_NEAR is missing
        let mut missing_arch = parse_mix(&base).expect("parse");
        patch_bml_entry(&mut missing_arch, BML_CAMERAS, |doc| {
            doc.root.children[0]
                .children
                .retain(|c| c.get_attr("m_szCameraName") != Some("COCKPIT_2012_NEAR"));
            Ok(())
        })
        .expect("strip near cam");
        let missing_bytes = serialize_mix(&missing_arch).expect("serialize");
        let err_missing = compose_data_mix_bytes(&missing_bytes, &extrawide)
            .expect_err("missing COCKPIT_2012_NEAR must fail closed");
        assert_eq!(err_missing.code, ErrorCode::MixPatchFailed);

        // Fail closed when duplicate COCKPIT_2012 exists
        let mut dup_arch = parse_mix(&base).expect("parse");
        patch_bml_entry(&mut dup_arch, BML_CAMERAS, |doc| {
            let dup = doc.root.children[0].children[0].clone();
            doc.root.children[0].children.push(dup);
            Ok(())
        })
        .expect("dup cockpit");
        let dup_bytes = serialize_mix(&dup_arch).expect("serialize");
        let err_dup = compose_data_mix_bytes(&dup_bytes, &extrawide)
            .expect_err("duplicate COCKPIT_2012 must fail closed");
        assert_eq!(err_dup.code, ErrorCode::MixPatchFailed);

        // Aggressive Head Inertia alone sets 1.0 across all 34 cockpit nodes, leaving FOV and non-cockpit cameras untouched
        let aggressive = GameTweaksConfig {
            cockpit_head_inertia: CockpitHeadInertiaPreset::Aggressive,
            ..GameTweaksConfig::default()
        };
        let agg_bytes = compose_data_mix_bytes(&base, &aggressive).expect("compose aggressive");
        let agg_arch = parse_mix(&agg_bytes).expect("parse aggressive");
        let agg_cam = find_bml_entry(&agg_arch, BML_CAMERAS).expect("cameras");
        let mut agg_nodes_updated = 0usize;
        for cam in &agg_cam.root.children[0].children {
            match cam.get_attr("m_szCameraName") {
                Some("COCKPIT_2012" | "COCKPIT_2012_NEAR") => {
                    assert_eq!(cam.get_attr("m_fMovementPercentage"), Some("1.0"));
                    assert_eq!(cam.get_attr("m_bLookToApex"), Some("true"));
                    agg_nodes_updated += 1;
                    let behav = cam
                        .children
                        .iter()
                        .find(|c| c.get_attr("m_uiClassId") == Some("BehavSpeedToFocal"))
                        .expect("BehavSpeedToFocal");
                    assert_eq!(behav.get_attr("m_bEnabled"), Some("false"));
                    let model_params: Vec<&BmlNode> = cam
                        .children
                        .iter()
                        .filter(|c| c.name == "m_psModelParams")
                        .collect();
                    for (idx, mp) in model_params.iter().enumerate() {
                        let p = &mp.children[0];
                        assert_eq!(p.get_attr("m_fMovementPercentage"), Some("1.0"));
                        let expected_pos = format!("0.{idx},0.5,1.0");
                        assert_eq!(p.get_attr("m_vLocalPos"), Some(expected_pos.as_str()));
                        agg_nodes_updated += 1;
                    }
                }
                Some("BONNET" | "GROUND" | "3RD_PERS_2012") => {
                    assert_eq!(cam.get_attr("m_fMovementPercentage"), Some("0.2"));
                }
                other => panic!("unexpected camera {other:?}"),
            }
        }
        assert_eq!(agg_nodes_updated, 34);

        // Fail closed when m_psModelParams count mismatches for Head Inertia
        let mut bad_models_arch = parse_mix(&base).expect("parse");
        patch_bml_entry(&mut bad_models_arch, BML_CAMERAS, |doc| {
            doc.root.children[0].children[0].children.pop();
            Ok(())
        })
        .expect("pop model param");
        let bad_models_bytes = serialize_mix(&bad_models_arch).expect("serialize");
        for preset in [
            CockpitHeadInertiaPreset::Dynamic,
            CockpitHeadInertiaPreset::Aggressive,
        ] {
            let err_models = compose_data_mix_bytes(
                &bad_models_bytes,
                &GameTweaksConfig {
                    cockpit_head_inertia: preset,
                    ..GameTweaksConfig::default()
                },
            )
            .expect_err("wrong m_psModelParams count must fail closed");
            assert_eq!(err_models.code, ErrorCode::MixPatchFailed);
        }
    }

    #[test]
    fn reflections_performance_5_rt_alone_combined_with_shadows_and_size_behaviour_mismatch() {
        let base = synthetic_data_mix_bytes(None, true);

        // Reflections Performance alone
        let perf_only = GameTweaksConfig {
            reflections_quality: ReflectionsQualityPreset::Performance,
            ..GameTweaksConfig::default()
        };
        let composed = compose_data_mix_bytes(&base, &perf_only).expect("compose perf reflections");
        let arch = parse_mix(&composed).expect("parse");
        let rt = find_bml_entry(&arch, BML_RENDER_TARGETS).expect("rt");
        let expect_dims = |group: &str, w: &str, h: &str| {
            let node = rt
                .root
                .children
                .iter()
                .find(|c| c.get_attr("RenderTargetGroup") == Some(group))
                .expect(group);
            assert_eq!(
                (node.get_attr("Width"), node.get_attr("Height")),
                (Some(w), Some(h)),
                "unexpected dims for {group}"
            );
        };
        expect_dims("Shadow", "1792", "896");
        expect_dims("LowResShadow", "512", "512");
        expect_dims("Environment", "64", "64");
        expect_dims("RearView", "128", "128");
        expect_dims("BonnetReflection", "25", "25");
        expect_dims("DynamicReflection", "16", "16");
        expect_dims("RealTimeScreen", "256", "128");

        // Combined with ShadowQualityPreset::Low in a single pass
        let combined = GameTweaksConfig {
            shadow_quality: ShadowQualityPreset::Low,
            reflections_quality: ReflectionsQualityPreset::Performance,
            ..GameTweaksConfig::default()
        };
        let comb_bytes = compose_data_mix_bytes(&base, &combined).expect("compose combined");
        let comb_arch = parse_mix(&comb_bytes).expect("parse");
        let comb_rt = find_bml_entry(&comb_arch, BML_RENDER_TARGETS).expect("rt");
        let get_pair = |group: &str| {
            let n = comb_rt
                .root
                .children
                .iter()
                .find(|c| c.get_attr("RenderTargetGroup") == Some(group))
                .expect(group);
            (n.get_attr("Width"), n.get_attr("Height"))
        };
        assert_eq!(get_pair("Shadow"), (Some("896"), Some("448")));
        assert_eq!(get_pair("LowResShadow"), (Some("256"), Some("256")));
        assert_eq!(get_pair("Environment"), (Some("64"), Some("64")));
        assert_eq!(get_pair("RealTimeScreen"), (Some("256"), Some("128")));

        // SizeBehaviour mismatch fails closed
        let mut bad_sb_arch = parse_mix(&base).expect("parse");
        patch_bml_entry(&mut bad_sb_arch, BML_RENDER_TARGETS, |doc| {
            let bonnet = doc
                .root
                .children
                .iter_mut()
                .find(|c| c.get_attr("RenderTargetGroup") == Some("BonnetReflection"))
                .expect("BonnetReflection");
            bonnet.set_attr("SizeBehaviour", "AbsoluteValue")
        })
        .expect("mutate SizeBehaviour");
        let bad_sb_bytes = serialize_mix(&bad_sb_arch).expect("serialize");
        let err = compose_data_mix_bytes(&bad_sb_bytes, &perf_only)
            .expect_err("SizeBehaviour mismatch must fail closed");
        assert_eq!(err.code, ErrorCode::MixPatchFailed);
    }

    #[test]
    fn disable_ground_grass_omits_grass_preserves_foliage_particles_physics_and_rejects_zero_removal()
     {
        let base = synthetic_data_mix_bytes(None, true);
        let base_arch = parse_mix(&base).expect("parse base");
        let base_physics_payload = base_arch.entries[4].payload.clone();

        let grass_cfg = GameTweaksConfig {
            disable_ground_grass: true,
            ..GameTweaksConfig::default()
        };
        let composed = compose_data_mix_bytes(&base, &grass_cfg).expect("compose grass off");
        let out_arch = parse_mix(&composed).expect("parse composed");
        assert_eq!(out_arch.entries[4].payload, base_physics_payload);

        let rp = find_bml_entry(&out_arch, BML_RENDER_PIPELINE).expect("rp");
        let race = rp
            .root
            .children
            .iter()
            .find(|c| c.get_attr("Type") == Some("Race"))
            .expect("Race");
        let names: Vec<&str> = race
            .children
            .iter()
            .filter_map(|c| c.get_attr("Name"))
            .collect();
        assert!(!names.contains(&"GrassSection"));
        assert!(names.contains(&"FoliageSection"));
        assert!(names.contains(&"ParticlesLowRes"));

        // 0-removal error when GrassSection is already absent
        let err_zero = compose_data_mix_bytes(&composed, &grass_cfg)
            .expect_err("0 GrassSection removals must fail closed");
        assert_eq!(err_zero.code, ErrorCode::MixPatchFailed);
    }

    #[test]
    fn verify_post_patch_invariants_rejects_disabled_rt_missing_scene_and_missing_foliage_or_particles()
     {
        let base = synthetic_data_mix_bytes(None, true);

        // 1. Enabled="false" on one of the 8 active groups (Environment)
        let mut disabled_rt = parse_mix(&base).expect("parse");
        patch_bml_entry(&mut disabled_rt, BML_RENDER_TARGETS, |doc| {
            let env = doc
                .root
                .children
                .iter_mut()
                .find(|c| c.get_attr("RenderTargetGroup") == Some("Environment"))
                .expect("Environment");
            env.set_attr("Enabled", "false")
        })
        .expect("disable Environment");
        assert_eq!(
            verify_post_patch_invariants(&disabled_rt)
                .expect_err("disabled Environment RT must fail")
                .code,
            ErrorCode::MixPatchFailed
        );

        // 2. Missing top-level <Scene Type="PhotoMode">
        let mut missing_scene = parse_mix(&base).expect("parse");
        patch_bml_entry(&mut missing_scene, BML_RENDER_PIPELINE, |doc| {
            doc.root
                .children
                .retain(|c| c.get_attr("Type") != Some("PhotoMode"));
            Ok(())
        })
        .expect("drop PhotoMode");
        assert_eq!(
            verify_post_patch_invariants(&missing_scene)
                .expect_err("missing PhotoMode scene must fail")
                .code,
            ErrorCode::MixPatchFailed
        );

        // 3. Missing FoliageSection in Race
        let mut missing_foliage = parse_mix(&base).expect("parse");
        patch_bml_entry(&mut missing_foliage, BML_RENDER_PIPELINE, |doc| {
            let race = doc
                .root
                .children
                .iter_mut()
                .find(|c| c.get_attr("Type") == Some("Race"))
                .expect("Race");
            race.children
                .retain(|c| c.get_attr("Name") != Some("FoliageSection"));
            Ok(())
        })
        .expect("drop FoliageSection");
        assert_eq!(
            verify_post_patch_invariants(&missing_foliage)
                .expect_err("missing FoliageSection must fail")
                .code,
            ErrorCode::MixPatchFailed
        );

        // 4. Missing ParticlesLowRes in Race
        let mut missing_particles = parse_mix(&base).expect("parse");
        patch_bml_entry(&mut missing_particles, BML_RENDER_PIPELINE, |doc| {
            let race = doc
                .root
                .children
                .iter_mut()
                .find(|c| c.get_attr("Type") == Some("Race"))
                .expect("Race");
            race.children
                .retain(|c| c.get_attr("Name") != Some("ParticlesLowRes"));
            Ok(())
        })
        .expect("drop ParticlesLowRes");
        assert_eq!(
            verify_post_patch_invariants(&missing_particles)
                .expect_err("missing ParticlesLowRes must fail")
                .code,
            ErrorCode::MixPatchFailed
        );
    }
}
