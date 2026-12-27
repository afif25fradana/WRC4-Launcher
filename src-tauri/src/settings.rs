use std::ffi::{OsStr, OsString};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::dto::{
    AffinityMode, DxvkHudPreset, DxvkSettings, GameTweaksConfig, PostLaunchBehavior, SelectedGpu,
};
use crate::error::{ErrorCode, LauncherError};

pub const SETTINGS_SCHEMA_VERSION: u32 = 1;
const MAX_SETTINGS_BYTES: u64 = 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LauncherSettings {
    pub schema_version: u32,
    #[serde(default)]
    pub manual_game_dir: Option<String>,
    #[serde(default)]
    pub preferred_affinity_mode: AffinityMode,
    #[serde(default)]
    pub last_dxvk_settings: DxvkSettings,
    #[serde(default)]
    pub selected_gpu: Option<SelectedGpu>,
    #[serde(default)]
    pub dxvk_hud: DxvkHudPreset,
    #[serde(default)]
    pub skip_stock_dialog: bool,
    #[serde(default)]
    pub post_launch_behavior: PostLaunchBehavior,
    #[serde(default)]
    pub last_game_tweaks: GameTweaksConfig,
}

impl Default for LauncherSettings {
    fn default() -> Self {
        Self {
            schema_version: SETTINGS_SCHEMA_VERSION,
            manual_game_dir: None,
            preferred_affinity_mode: AffinityMode::Default,
            last_dxvk_settings: DxvkSettings::default(),
            selected_gpu: None,
            dxvk_hud: DxvkHudPreset::Off,
            skip_stock_dialog: false,
            post_launch_behavior: PostLaunchBehavior::KeepOpen,
            last_game_tweaks: GameTweaksConfig::default(),
        }
    }
}

pub fn resolve_settings_path(appdata_dir: Option<&OsStr>) -> Result<PathBuf, LauncherError> {
    let base = appdata_dir
        .filter(|value| !value.is_empty())
        .ok_or_else(|| {
            LauncherError::new(
                ErrorCode::ConfigNotFound,
                "APPDATA environment variable is not set",
            )
        })?;
    Ok(PathBuf::from(base)
        .join("WRC4-Launcher")
        .join("settings.json"))
}

pub fn default_settings_path() -> Result<PathBuf, LauncherError> {
    resolve_settings_path(std::env::var_os("APPDATA").as_deref())
}

fn read_settings_file(path: &Path) -> Result<Option<String>, LauncherError> {
    match std::fs::symlink_metadata(path) {
        Ok(_) => {}
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(None),
        Err(err) => {
            return Err(LauncherError::new(
                ErrorCode::ConfigParseFailed,
                "Failed to inspect settings.json",
            )
            .with_detail(err.to_string()));
        }
    }
    let bytes = crate::win32_raii::read_file_bounded(
        path,
        MAX_SETTINGS_BYTES,
        ErrorCode::ConfigParseFailed,
    )?;
    let mut raw = String::from_utf8(bytes).map_err(|err| {
        LauncherError::new(
            ErrorCode::ConfigParseFailed,
            "settings.json is not valid UTF-8",
        )
        .with_detail(err.to_string())
    })?;
    if raw.starts_with('\u{FEFF}') {
        raw.drain(..'\u{FEFF}'.len_utf8());
    }
    Ok(Some(raw))
}

pub fn load_from_path(path: &Path) -> Result<LauncherSettings, LauncherError> {
    let Some(raw) = read_settings_file(path)? else {
        return Ok(LauncherSettings::default());
    };

    let mut parsed: LauncherSettings = serde_json::from_str(&raw).map_err(|err| {
        LauncherError::new(
            ErrorCode::ConfigParseFailed,
            "Failed to parse settings.json",
        )
        .with_detail(err.to_string())
    })?;

    if parsed.schema_version != SETTINGS_SCHEMA_VERSION {
        return Err(LauncherError::new(
            ErrorCode::ConfigParseFailed,
            format!(
                "Unsupported settings schemaVersion: {}",
                parsed.schema_version
            ),
        ));
    }

    parsed.last_game_tweaks = parsed.last_game_tweaks.normalized();
    Ok(parsed)
}

pub fn load_or_recover_corrupt_from_path(path: &Path) -> Result<LauncherSettings, LauncherError> {
    let Some(raw) = read_settings_file(path)? else {
        return Ok(LauncherSettings::default());
    };

    if let Ok(mut parsed) = serde_json::from_str::<LauncherSettings>(&raw) {
        if parsed.schema_version == SETTINGS_SCHEMA_VERSION {
            parsed.last_game_tweaks = parsed.last_game_tweaks.normalized();
            return Ok(parsed);
        }
        if parsed.schema_version > SETTINGS_SCHEMA_VERSION {
            return Err(LauncherError::new(
                ErrorCode::ConfigParseFailed,
                format!(
                    "Unsupported settings schemaVersion: {}",
                    parsed.schema_version
                ),
            ));
        }
    }

    let mut corrupt_os = OsString::from(path.as_os_str());
    corrupt_os.push(".corrupt");
    let corrupt_path = PathBuf::from(corrupt_os);

    crate::win32_raii::remove_file_if_exists_clearing_readonly(
        &corrupt_path,
        ErrorCode::ConfigWriteFailed,
    )?;
    let mut ro_guard = crate::win32_raii::FileReadOnlyGuard::clear_if_readonly(path)?;
    if let Err(rename_err) = std::fs::rename(path, &corrupt_path) {
        std::fs::copy(path, &corrupt_path).map_err(|copy_err| {
            LauncherError::new(
                ErrorCode::ConfigWriteFailed,
                "Failed to back up corrupt settings.json",
            )
            .with_detail(format!("rename: {rename_err}; copy: {copy_err}"))
        })?;
        std::fs::remove_file(path).map_err(|remove_err| {
            LauncherError::new(
                ErrorCode::ConfigWriteFailed,
                "Failed to remove corrupt settings.json after backup",
            )
            .with_detail(format!("rename: {rename_err}; remove: {remove_err}"))
        })?;
    }
    if let Some(ref mut guard) = ro_guard {
        guard.disarm();
    }

    eprintln!(
        "Warning: quarantined corrupt settings file {} to {}",
        path.display(),
        corrupt_path.display()
    );

    Ok(LauncherSettings::default())
}

pub fn save_to_path(path: &Path, settings: &LauncherSettings) -> Result<(), LauncherError> {
    if settings.schema_version != SETTINGS_SCHEMA_VERSION {
        return Err(LauncherError::new(
            ErrorCode::ConfigWriteFailed,
            format!(
                "Unsupported settings schemaVersion: {}",
                settings.schema_version
            ),
        ));
    }

    let mut normalized = settings.clone();
    normalized.last_game_tweaks = normalized.last_game_tweaks.normalized();
    let serialized = serde_json::to_string_pretty(&normalized).map_err(|err| {
        LauncherError::new(
            ErrorCode::ConfigWriteFailed,
            "Failed to serialize settings.json",
        )
        .with_detail(err.to_string())
    })?;

    crate::win32_raii::write_bytes_atomic(path, serialized.as_bytes(), ErrorCode::ConfigWriteFailed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dto::GraphicsPipelineLibraryMode;
    use serde_json::json;
    use std::ffi::OsStr;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn unique_temp_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "wrc4_launcher_settings_{label}_{}_{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[test]
    fn default_settings_match_schema_v1() {
        let settings = LauncherSettings::default();
        let val = serde_json::to_value(&settings).expect("serialize LauncherSettings");
        assert_eq!(
            val,
            json!({
                "schemaVersion": 1,
                "manualGameDir": null,
                "preferredAffinityMode": "Default",
                "lastDxvkSettings": {
                    "maxFrameRate": 60,
                    "presentInterval": 1,
                    "dpiAware": true,
                    "allowFse": false,
                    "enableGraphicsPipelineLibrary": "Auto",
                    "samplerAnisotropy": -1
                },
                "selectedGpu": null,
                "dxvkHud": "Off",
                "skipStockDialog": false,
                "postLaunchBehavior": "KeepOpen",
                "lastGameTweaks": {
                    "skipIntro": false,
                    "disableBloom": false,
                    "disableDof": false,
                    "disableMotionBlur": false,
                    "disableLensFlare": false,
                    "disableVignetting": false,
                    "shadowQuality": "Stock",
                    "disableWaterDrops": false,
                    "cleanCar": false,
                    "cockpitFov": "Stock",
                    "cockpitHeadInertia": "Stock",
                    "reflectionsQuality": "Stock",
                    "disableGroundGrass": false
                }
            })
        );
    }

    #[test]
    fn resolve_settings_path_appends_wrc4_launcher_settings_json() {
        let resolved = resolve_settings_path(Some(OsStr::new(r"C:\Users\Test\AppData\Roaming")))
            .expect("resolve settings path");
        assert_eq!(
            resolved,
            PathBuf::from(r"C:\Users\Test\AppData\Roaming")
                .join("WRC4-Launcher")
                .join("settings.json")
        );

        assert!(resolve_settings_path(None).is_err());
        assert!(resolve_settings_path(Some(OsStr::new(""))).is_err());
    }

    #[test]
    fn load_missing_file_returns_defaults() {
        let dir = unique_temp_dir("missing");
        let path = dir.join("settings.json");

        let loaded = load_from_path(&path).expect("missing settings should default");
        assert_eq!(loaded, LauncherSettings::default());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_and_load_round_trip_in_temp_dir() {
        let dir = unique_temp_dir("roundtrip");
        let path = dir.join("nested").join("settings.json");

        let first = LauncherSettings {
            schema_version: SETTINGS_SCHEMA_VERSION,
            manual_game_dir: Some(r"D:\Games\WRC 4".to_string()),
            preferred_affinity_mode: AffinityMode::SoftPCores,
            last_dxvk_settings: DxvkSettings {
                max_frame_rate: 120,
                present_interval: 0,
                dpi_aware: true,
                allow_fse: true,
                enable_graphics_pipeline_library: GraphicsPipelineLibraryMode::True,
                sampler_anisotropy: 16,
            },
            selected_gpu: None,
            dxvk_hud: DxvkHudPreset::Off,
            skip_stock_dialog: false,
            post_launch_behavior: PostLaunchBehavior::KeepOpen,
            last_game_tweaks: GameTweaksConfig {
                skip_intro: true,
                clean_car: true,
                ..GameTweaksConfig::default()
            },
        };
        save_to_path(&path, &first).expect("save first settings");
        let loaded = load_from_path(&path).expect("load first settings");
        assert_eq!(loaded, first);

        let updated = LauncherSettings {
            preferred_affinity_mode: AffinityMode::HardPCoresCap,
            ..first
        };
        save_to_path(&path, &updated).expect("overwrite settings atomically");
        let reloaded = load_from_path(&path).expect("reload updated settings");
        assert_eq!(reloaded, updated);

        let entries: Vec<_> = std::fs::read_dir(path.parent().expect("parent"))
            .expect("read dir")
            .filter_map(Result::ok)
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(entries, vec!["settings.json".to_string()]);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_corrupt_json_fails_loudly() {
        let dir = unique_temp_dir("corrupt");
        let path = dir.join("settings.json");
        std::fs::write(&path, "{bad json").expect("write corrupt settings");

        let err = load_from_path(&path).expect_err("corrupt json must fail");
        assert_eq!(err.code, ErrorCode::ConfigParseFailed);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_unsupported_schema_version_fails_loudly() {
        let dir = unique_temp_dir("bad_schema");
        let path = dir.join("settings.json");
        std::fs::write(
            &path,
            r#"{"schemaVersion":99,"manualGameDir":null,"preferredAffinityMode":"Default","lastDxvkSettings":{"maxFrameRate":60,"presentInterval":1,"dpiAware":true,"allowFse":false,"enableGraphicsPipelineLibrary":"Auto"}}"#,
        )
        .expect("write unsupported schema");

        let err = load_from_path(&path).expect_err("unsupported schema must fail");
        assert_eq!(err.code, ErrorCode::ConfigParseFailed);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_empty_and_directory_paths_fail_loudly() {
        let dir = unique_temp_dir("empty_and_dir");
        let empty = dir.join("empty.json");
        std::fs::write(&empty, b"").expect("write empty");

        let empty_err = load_from_path(&empty).expect_err("empty file must fail");
        assert_eq!(empty_err.code, ErrorCode::ConfigParseFailed);

        let dir_err = load_from_path(&dir).expect_err("directory path must fail");
        assert_eq!(dir_err.code, ErrorCode::ConfigParseFailed);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_to_path_overwrites_readonly_settings_file() {
        use crate::win32_raii::{get_file_attributes, is_file_read_only, set_file_attributes};
        use windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_READONLY;

        let dir = unique_temp_dir("save_ro");
        let path = dir.join("settings.json");
        let first = LauncherSettings::default();
        save_to_path(&path, &first).expect("initial save");

        let attrs = get_file_attributes(&path).expect("attrs");
        set_file_attributes(&path, attrs | FILE_ATTRIBUTE_READONLY.0).expect("set ro");

        let updated = LauncherSettings {
            preferred_affinity_mode: AffinityMode::SoftPCores,
            ..first
        };
        save_to_path(&path, &updated).expect("save overwrites readonly");
        assert!(!is_file_read_only(&path).expect("writable after atomic save"));
        assert_eq!(load_from_path(&path).expect("reload"), updated);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_or_recover_corrupt_from_path_recovers_corrupt_and_fails_loud_on_io_error() {
        let dir = unique_temp_dir("recover_corrupt");
        let missing = dir.join("missing.json");
        assert_eq!(
            load_or_recover_corrupt_from_path(&missing).expect("missing returns default"),
            LauncherSettings::default()
        );

        let corrupt = dir.join("settings.json");
        std::fs::write(&corrupt, "{not valid json").expect("write corrupt");
        let recovered =
            load_or_recover_corrupt_from_path(&corrupt).expect("corrupt recovers to default");
        assert_eq!(recovered, LauncherSettings::default());
        assert!(dir.join("settings.json.corrupt").is_file());

        let bad_schema = dir.join("bad_schema.json");
        std::fs::write(
            &bad_schema,
            r#"{"schemaVersion":99,"manualGameDir":null,"preferredAffinityMode":"Default","lastDxvkSettings":{"maxFrameRate":60,"presentInterval":1,"dpiAware":true,"allowFse":false,"enableGraphicsPipelineLibrary":"Auto"}}"#,
        )
        .expect("write bad schema");
        let bad_schema_err = load_or_recover_corrupt_from_path(&bad_schema)
            .expect_err("future schemaVersion must fail without quarantining");
        assert_eq!(bad_schema_err.code, ErrorCode::ConfigParseFailed);
        assert!(bad_schema.is_file());
        assert!(!dir.join("bad_schema.json.corrupt").exists());

        let io_err = load_or_recover_corrupt_from_path(&dir).expect_err("directory must fail loud");
        assert_eq!(io_err.code, ErrorCode::ConfigParseFailed);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn v011_settings_json_deserializes_with_new_field_defaults_while_empty_object_fails() {
        let dir = unique_temp_dir("v011_upgrade");
        let v011_path = dir.join("v011.json");
        std::fs::write(
            &v011_path,
            r#"{
                "schemaVersion": 1,
                "manualGameDir": "D:\\Games\\WRC 4",
                "preferredAffinityMode": "SoftPCores",
                "lastDxvkSettings": {
                    "maxFrameRate": 120,
                    "presentInterval": 0
                }
            }"#,
        )
        .expect("write v011");

        let loaded = load_from_path(&v011_path).expect("v0.1.1 payload should deserialize");
        assert_eq!(loaded.schema_version, 1);
        assert_eq!(loaded.manual_game_dir.as_deref(), Some(r"D:\Games\WRC 4"));
        assert_eq!(loaded.preferred_affinity_mode, AffinityMode::SoftPCores);
        assert_eq!(loaded.last_dxvk_settings.max_frame_rate, 120);
        assert_eq!(loaded.last_dxvk_settings.present_interval, 0);
        assert!(loaded.last_dxvk_settings.dpi_aware);
        assert_eq!(loaded.selected_gpu, None);
        assert_eq!(loaded.dxvk_hud, crate::dto::DxvkHudPreset::Off);
        assert!(!loaded.skip_stock_dialog);
        assert_eq!(loaded.post_launch_behavior, PostLaunchBehavior::KeepOpen);
        assert_eq!(loaded.last_dxvk_settings.sampler_anisotropy, -1);
        assert!(loaded.last_game_tweaks.is_vanilla());

        let mut updated = loaded.clone();
        updated.skip_stock_dialog = true;
        let roundtrip_path = dir.join("roundtrip.json");
        save_to_path(&roundtrip_path, &updated).expect("save roundtrip");
        let reloaded = load_from_path(&roundtrip_path).expect("reload roundtrip");
        assert!(reloaded.skip_stock_dialog);
        let raw_json = std::fs::read_to_string(&roundtrip_path).expect("read roundtrip json");
        assert!(raw_json.contains("\"skipStockDialog\": true"));

        let empty_obj = dir.join("empty.json");
        std::fs::write(&empty_obj, "{}").expect("write empty obj");
        assert_eq!(
            load_from_path(&empty_obj)
                .expect_err("empty object must fail ConfigParseFailed")
                .code,
            ErrorCode::ConfigParseFailed
        );
        let recovered =
            load_or_recover_corrupt_from_path(&empty_obj).expect("empty object recovers");
        assert_eq!(recovered, LauncherSettings::default());
        assert!(dir.join("empty.json.corrupt").is_file());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_or_recover_corrupt_propagates_config_write_failed_when_backup_fails() {
        let dir = unique_temp_dir("corrupt_backup_fail");
        let corrupt = dir.join("settings.json");
        let blocking_corrupt_dir = dir.join("settings.json.corrupt");
        std::fs::write(&corrupt, "{not valid json").expect("write corrupt");
        std::fs::create_dir_all(&blocking_corrupt_dir).expect("create blocking dir");
        std::fs::write(blocking_corrupt_dir.join("keep.txt"), b"x").expect("populate dir");

        let err = load_or_recover_corrupt_from_path(&corrupt)
            .expect_err("must propagate ConfigWriteFailed when .corrupt backup cannot be written");
        assert_eq!(err.code, ErrorCode::ConfigWriteFailed);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_oversized_settings_fails_cleanly_via_read_file_bounded() {
        let dir = unique_temp_dir("oversized");
        let path = dir.join("settings.json");
        let oversized = vec![b' '; (1024 * 1024) + 1];
        std::fs::write(&path, &oversized).expect("write oversized settings");

        let err = load_from_path(&path).expect_err("oversized settings must fail");
        assert_eq!(err.code, ErrorCode::ConfigParseFailed);
        assert!(
            err.message.contains("exceeds maximum"),
            "unexpected error: {}",
            err.message
        );

        let recover_err = load_or_recover_corrupt_from_path(&path)
            .expect_err("oversized settings must fail without quarantining");
        assert_eq!(recover_err.code, ErrorCode::ConfigParseFailed);
        assert!(
            recover_err.message.contains("exceeds maximum"),
            "unexpected recover error: {}",
            recover_err.message
        );
        assert!(!dir.join("settings.json.corrupt").exists());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_normalizes_legacy_motion_blur_without_bloom() {
        let dir = unique_temp_dir("legacy_motion_blur");
        let path = dir.join("settings.json");
        std::fs::write(
            &path,
            r#"{
                "schemaVersion": 1,
                "lastGameTweaks": {
                    "disableMotionBlur": true,
                    "disableBloom": false
                }
            }"#,
        )
        .expect("write legacy settings");

        let loaded = load_from_path(&path).expect("load_from_path");
        assert!(loaded.last_game_tweaks.disable_motion_blur);
        assert!(loaded.last_game_tweaks.disable_bloom);

        let recovered = load_or_recover_corrupt_from_path(&path).expect("load_or_recover");
        assert!(recovered.last_game_tweaks.disable_motion_blur);
        assert!(recovered.last_game_tweaks.disable_bloom);

        let save_path = dir.join("saved.json");
        let unnormalized = LauncherSettings {
            last_game_tweaks: GameTweaksConfig {
                disable_motion_blur: true,
                disable_bloom: false,
                ..GameTweaksConfig::default()
            },
            ..LauncherSettings::default()
        };
        save_to_path(&save_path, &unnormalized).expect("save_to_path");
        let raw_saved = std::fs::read_to_string(&save_path).expect("read saved");
        assert!(raw_saved.contains("\"disableMotionBlur\": true"));
        assert!(raw_saved.contains("\"disableBloom\": true"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn v03x_9_key_settings_json_deserializes_with_v040_defaults() {
        use crate::dto::{
            CockpitFovPreset, CockpitHeadInertiaPreset, ReflectionsQualityPreset,
            ShadowQualityPreset,
        };

        let dir = unique_temp_dir("v03x_compat");
        let path = dir.join("settings.json");
        std::fs::write(
            &path,
            r#"{
                "schemaVersion": 1,
                "manualGameDir": "D:\\Games\\WRC 4",
                "preferredAffinityMode": "Default",
                "lastDxvkSettings": {
                    "maxFrameRate": 60,
                    "presentInterval": 1,
                    "dpiAware": true,
                    "allowFse": false,
                    "enableGraphicsPipelineLibrary": "Auto",
                    "samplerAnisotropy": -1
                },
                "selectedGpu": null,
                "dxvkHud": "Off",
                "skipStockDialog": false,
                "postLaunchBehavior": "KeepOpen",
                "lastGameTweaks": {
                    "skipIntro": true,
                    "disableBloom": false,
                    "disableDof": true,
                    "disableMotionBlur": false,
                    "disableLensFlare": false,
                    "disableVignetting": true,
                    "shadowQuality": "Low",
                    "disableWaterDrops": false,
                    "cleanCar": true
                }
            }"#,
        )
        .expect("write v0.3.x settings");

        let loaded = load_from_path(&path).expect("v0.3.x 9-key settings must deserialize");
        assert_eq!(loaded.schema_version, 1);
        assert!(loaded.last_game_tweaks.skip_intro);
        assert!(loaded.last_game_tweaks.disable_dof);
        assert!(loaded.last_game_tweaks.disable_vignetting);
        assert_eq!(
            loaded.last_game_tweaks.shadow_quality,
            ShadowQualityPreset::Low
        );
        assert!(loaded.last_game_tweaks.clean_car);
        assert_eq!(loaded.last_game_tweaks.cockpit_fov, CockpitFovPreset::Stock);
        assert_eq!(
            loaded.last_game_tweaks.cockpit_head_inertia,
            CockpitHeadInertiaPreset::Stock
        );
        assert_eq!(
            loaded.last_game_tweaks.reflections_quality,
            ReflectionsQualityPreset::Stock
        );
        assert!(!loaded.last_game_tweaks.disable_ground_grass);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn bom_prefixed_settings_json_loads_without_quarantine() {
        let dir = unique_temp_dir("bom_prefixed");
        let path = dir.join("settings.json");
        let mut corrupt_os = OsString::from(path.as_os_str());
        corrupt_os.push(".corrupt");
        let corrupt_path = PathBuf::from(corrupt_os);

        std::fs::write(
            &path,
            "\u{FEFF}{\"schemaVersion\":1,\"manualGameDir\":\"D:\\\\Games\\\\WRC 4\"}",
        )
        .expect("write BOM-prefixed settings");

        let loaded = load_from_path(&path).expect("load_from_path accepts UTF-8 BOM");
        assert_eq!(loaded.manual_game_dir.as_deref(), Some(r"D:\Games\WRC 4"));

        let recovered = load_or_recover_corrupt_from_path(&path)
            .expect("load_or_recover_corrupt_from_path accepts UTF-8 BOM");
        assert_eq!(
            recovered.manual_game_dir.as_deref(),
            Some(r"D:\Games\WRC 4")
        );
        assert!(!corrupt_path.exists(), "BOM file must not be quarantined");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
