use std::collections::HashSet;
use std::fs::OpenOptions;
use std::io::{ErrorKind, Write};
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::Manager;

use crate::dto::{DeployMode, StagingEntry, StagingStatus};
use crate::error::{ErrorCode, LauncherError};
use crate::win32_raii::{
    FileReadOnlyGuard, TempFileGuard, compute_file_sha256_hex, format_sha256_hex,
    is_wrc4_process_running, next_temp_path, read_file_bounded, reject_reparse_point,
    reject_reparse_points_under, remove_file_if_exists_clearing_readonly,
    replace_file_atomic_with_code, stream_copy_and_hash_bounded, write_bytes_atomic,
};
use crate::{AppState, strip_verbatim_drive_prefix};

pub const STAGING_MANIFEST_SCHEMA_VERSION: u32 = 1;
pub(crate) const DATA_MIX_RELATIVE_PATH: &str = "Data.mix";
pub(crate) const VANILLA_DATA_MIX_SHA256: &str =
    "13851f8c190e7e9cb2abb660264e0374d62bf9b5d99fcb802139ff043927a83e";
const LAUNCHER_META_DIR: &str = "_wrc4_launcher";
const STAGING_SUBDIR: &str = "staging";
const VANILLA_BACKUP_SUBDIR: &str = "vanilla_backup";
const STAGING_MANIFEST_FILE: &str = "staging_manifest.json";
const MIXFILES_LST_FILE: &str = "MIXFILES.LST";
pub(crate) const MAX_META_FILE_BYTES: u64 = 1024 * 1024;
pub(crate) const MAX_STAGED_MIX_BYTES: u64 = 4 * 1024 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct MixFileSpec {
    pub relative_path: &'static str,
    pub vanilla_sha256: &'static str,
}

pub(crate) const VANILLA_MIX_FILES: [MixFileSpec; 29] = [
    MixFileSpec {
        relative_path: "Cars.mix",
        vanilla_sha256: "f832f4718a3fb1e5b10f32c4fb679cb85acf9ad579f3cef4610d835a76a08a40",
    },
    MixFileSpec {
        relative_path: "CarSelection.mix",
        vanilla_sha256: "426c59f77130e76924a1ce22f95a670e73a59b9f62fbb1ec5a596023395b48e7",
    },
    MixFileSpec {
        relative_path: "Cockpits.mix",
        vanilla_sha256: "3079efbd0e9d6aeca7dc6f5221906a5e1708ddfee23001e66abbc10e16d75fdd",
    },
    MixFileSpec {
        relative_path: "Data.mix",
        vanilla_sha256: "13851f8c190e7e9cb2abb660264e0374d62bf9b5d99fcb802139ff043927a83e",
    },
    MixFileSpec {
        relative_path: "Driver.mix",
        vanilla_sha256: "2c315dcb6e4e761a53dfd769ebbd8ef6554cf44a85a3bcb6b5524c018da11e78",
    },
    MixFileSpec {
        relative_path: "Gfx.mix",
        vanilla_sha256: "e81e8875f9361093eb018c7f39df7373ca668e216a1af6dec5a6862ff0025914",
    },
    MixFileSpec {
        relative_path: "GfxPak.mix",
        vanilla_sha256: "bf3797d124b4003e2d4b5160f8d5000531c9d8c11e0711768a853a7121f4161f",
    },
    MixFileSpec {
        relative_path: "Media.mix",
        vanilla_sha256: "1be6f0be91fb9d30ac92ba68cd17e0fe7ff0a55973b5456946aca39bdb3fbbb3",
    },
    MixFileSpec {
        relative_path: "Menu.mix",
        vanilla_sha256: "9a6f1526a0f448c40c8ca8efffb4d9580594604d9d07087f8f90712fb4dad888",
    },
    MixFileSpec {
        relative_path: "Menu3d.mix",
        vanilla_sha256: "00e4c1c3f24fa6cd152ac25a5348d7d60aef9d380b811cb22bb321aa0a344960",
    },
    MixFileSpec {
        relative_path: "Movies.mix",
        vanilla_sha256: "e2e50df7843e06f7a920824a5ed6bc51681b9df68a405af6f09097da1782e8fa",
    },
    MixFileSpec {
        relative_path: "Music.mix",
        vanilla_sha256: "c817aeb8da14ec5a5e75204f52029820a2f5ba42195744c199d0b0ad0f2dbdd3",
    },
    MixFileSpec {
        relative_path: "Office.mix",
        vanilla_sha256: "166b8080973148f4f31424600c5f58894560bde438f2577f65e2c553139516bd",
    },
    MixFileSpec {
        relative_path: "Podium.mix",
        vanilla_sha256: "060b2f7dd83c379991dcabd5e71b025c8468de807d82405e123d9efa8b1b974a",
    },
    MixFileSpec {
        relative_path: "ServicePark.mix",
        vanilla_sha256: "1609c4e666ce32b9d1d05a98acf080e6c093cad890818e139dc2af96c52c2966",
    },
    MixFileSpec {
        relative_path: "Sfx.mix",
        vanilla_sha256: "ab726ef7c16953dbb71d1186390534c7350b0b934ce853af3baffce7fb9363d5",
    },
    MixFileSpec {
        relative_path: r"Tracks\Alsace.mix",
        vanilla_sha256: "960ec112adfaca04e282ad0d05bbeaeae7475884f5dc9f4fd544928247d1945b",
    },
    MixFileSpec {
        relative_path: r"Tracks\Argentina.mix",
        vanilla_sha256: "3e041fad3e7ebfcd08516425fa4ed8e3041bde5c00eec2e5e4e964601ac66bfc",
    },
    MixFileSpec {
        relative_path: r"Tracks\Australia.mix",
        vanilla_sha256: "0dfa8dba893f05b3e9618ca7452e7bf52d9742e16b59a0c6ff2999d13aff13af",
    },
    MixFileSpec {
        relative_path: r"Tracks\Finland.mix",
        vanilla_sha256: "ea1de4a567be0315d1db263319b57bae789053580d613fac0e8b18b6224e12cb",
    },
    MixFileSpec {
        relative_path: r"Tracks\Germany.mix",
        vanilla_sha256: "5263e3284e6137da04acef3d536455a2dccf4eb00fb46439602ae615728c0349",
    },
    MixFileSpec {
        relative_path: r"Tracks\Greece.mix",
        vanilla_sha256: "4b052ed8dafee63cb50cd20891978498c8adb4e659acd002c6bc8ef0292cc05a",
    },
    MixFileSpec {
        relative_path: r"Tracks\Mexico.mix",
        vanilla_sha256: "e55d3fadcfcebe39f380f38fec4e2430ed5c3917d925cafd853b7fcf2ef77e69",
    },
    MixFileSpec {
        relative_path: r"Tracks\Montecarlo.mix",
        vanilla_sha256: "5bbf6a72c49b0f136f4dd1d200080ec2563b57bcb61f596d1e52d98975e4eb14",
    },
    MixFileSpec {
        relative_path: r"Tracks\Portugal.mix",
        vanilla_sha256: "4c3157967c61d22e3b5f71cae7ab40c6df2fbcd9b4d9be89b26cd6a577593c95",
    },
    MixFileSpec {
        relative_path: r"Tracks\Sardinia.mix",
        vanilla_sha256: "eabd5f2996c43bb1ff648a700469ab98d02513aa91c570b87920918dde7b97ad",
    },
    MixFileSpec {
        relative_path: r"Tracks\Spain.mix",
        vanilla_sha256: "3f296763818c872c14fab50967b4d2b8462c3c176bdde74c0e492acd7b4b2a46",
    },
    MixFileSpec {
        relative_path: r"Tracks\Sweden.mix",
        vanilla_sha256: "a52aa0cb8a4d61b36692cb2968d439b80b0d1ae522724ea0aab61bb48018219f",
    },
    MixFileSpec {
        relative_path: r"Tracks\Wales.mix",
        vanilla_sha256: "ccd7618e64f34f7fccbe8fcdb21eb03b2af278d91b2d4e7f2f8416f11ad8b6a8",
    },
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StagingManifest {
    schema_version: u32,
    game_dir: String,
    staging_dir: String,
    backup_dir: String,
    entries: Vec<StagingEntry>,
}

pub(crate) fn is_hardlink_fallback_error(err: &std::io::Error) -> bool {
    if matches!(
        err.kind(),
        ErrorKind::CrossesDevices | ErrorKind::Unsupported
    ) {
        return true;
    }
    #[cfg(windows)]
    {
        matches!(err.raw_os_error(), Some(1 | 17 | 50 | 120))
    }
    #[cfg(not(windows))]
    {
        false
    }
}

pub(crate) fn hard_link_paths(original: &Path, link: &Path) -> std::io::Result<()> {
    reject_reparse_point(original, ErrorCode::StagingIoFailed)
        .map_err(|err| std::io::Error::new(ErrorKind::InvalidInput, err.to_string()))?;
    reject_reparse_point(link, ErrorCode::StagingIoFailed)
        .map_err(|err| std::io::Error::new(ErrorKind::InvalidInput, err.to_string()))?;
    std::fs::hard_link(original, link)
}

enum TxnPriorState {
    Absent {
        path: PathBuf,
    },
    Present {
        path: PathBuf,
        backup: TempFileGuard,
    },
}

pub(crate) struct StagingTxnRollback {
    entries: Vec<TxnPriorState>,
    committed: bool,
}

impl StagingTxnRollback {
    pub(crate) fn new() -> Self {
        Self {
            entries: Vec::new(),
            committed: false,
        }
    }

    pub(crate) fn snapshot(&mut self, path: &Path) -> Result<(), LauncherError> {
        reject_reparse_point(path, ErrorCode::StagingIoFailed)?;
        let meta = match std::fs::symlink_metadata(path) {
            Ok(meta) => meta,
            Err(err) if err.kind() == ErrorKind::NotFound => {
                self.entries.push(TxnPriorState::Absent {
                    path: path.to_path_buf(),
                });
                return Ok(());
            }
            Err(err) => {
                return Err(LauncherError::new(
                    ErrorCode::StagingIoFailed,
                    "Failed to inspect file before staging transaction",
                )
                .with_detail(format!("{}: {err}", path.display())));
            }
        };
        if !meta.is_file() {
            return Ok(());
        }
        let backup_tmp = next_temp_path(path, ErrorCode::StagingIoFailed)?;
        let backup_guard = TempFileGuard::new(backup_tmp.clone());
        let _ = stream_copy_and_hash_bounded(
            path,
            &backup_tmp,
            MAX_STAGED_MIX_BYTES,
            ErrorCode::StagingIoFailed,
        )?;
        self.entries.push(TxnPriorState::Present {
            path: path.to_path_buf(),
            backup: backup_guard,
        });
        Ok(())
    }

    pub(crate) fn commit(mut self) {
        self.committed = true;
    }
}

impl Drop for StagingTxnRollback {
    fn drop(&mut self) {
        if self.committed {
            return;
        }
        for entry in self.entries.drain(..).rev() {
            match entry {
                TxnPriorState::Absent { path } => {
                    if let Err(err) =
                        remove_file_if_exists_clearing_readonly(&path, ErrorCode::StagingIoFailed)
                    {
                        eprintln!(
                            "Warning: staging rollback failed to remove {}: {err}",
                            path.display()
                        );
                    }
                }
                TxnPriorState::Present { path, mut backup } => {
                    match atomic_replace_clearing_readonly(&path, backup.path()) {
                        Ok(()) => backup.disarm(),
                        Err(err) => {
                            backup.disarm();
                            eprintln!(
                                "Warning: staging rollback failed to restore {}; preserving backup '{}': {err}",
                                path.display(),
                                backup.path().display()
                            );
                        }
                    }
                }
            }
        }
    }
}

fn write_bytes_to_new_file(path: &Path, bytes: &[u8]) -> Result<(), LauncherError> {
    let mut guard = TempFileGuard::new(path.to_path_buf());
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|err| {
            LauncherError::new(
                ErrorCode::StagingIoFailed,
                "Failed to create staging temporary file",
            )
            .with_detail(format!("{}: {err}", path.display()))
        })?;
    file.write_all(bytes).map_err(|err| {
        LauncherError::new(
            ErrorCode::StagingIoFailed,
            "Failed while writing temporary staged file",
        )
        .with_detail(format!("{}: {err}", path.display()))
    })?;
    file.sync_all().map_err(|err| {
        LauncherError::new(
            ErrorCode::StagingIoFailed,
            "Failed to flush temporary staged file to disk",
        )
        .with_detail(format!("{}: {err}", path.display()))
    })?;
    guard.disarm();
    Ok(())
}

pub(crate) fn guard_meta_subdirs(game_dir: &Path) -> Result<(), LauncherError> {
    for rel in [
        Path::new(LAUNCHER_META_DIR),
        Path::new(LAUNCHER_META_DIR).join(STAGING_SUBDIR).as_path(),
        Path::new(LAUNCHER_META_DIR)
            .join(VANILLA_BACKUP_SUBDIR)
            .as_path(),
        Path::new(LAUNCHER_META_DIR).join("tweaks").as_path(),
    ] {
        reject_reparse_points_under(game_dir, rel, ErrorCode::StagingIoFailed)?;
    }
    Ok(())
}

#[tauri::command]
pub async fn get_staging_status(app: tauri::AppHandle) -> Result<StagingStatus, LauncherError> {
    crate::run_blocking(move || {
        let state = app.state::<AppState>();
        let game_dir = crate::require_pinned_game_dir(&state)?;
        get_staging_status_with(&game_dir, &VANILLA_MIX_FILES)
    })
    .await
}

#[tauri::command]
pub async fn stage_mod_file(
    app: tauri::AppHandle,
    target_relative_path: String,
    mod_source_path: String,
) -> Result<StagingStatus, LauncherError> {
    crate::run_blocking(move || {
        let state = app.state::<AppState>();
        let _op = state.try_begin_op()?;
        let game_dir = crate::require_pinned_game_dir(&state)?;
        stage_mod_file_with(
            &game_dir,
            &target_relative_path,
            &mod_source_path,
            &VANILLA_MIX_FILES,
            is_wrc4_process_running,
            hard_link_paths,
        )
    })
    .await
}

#[tauri::command]
pub async fn restore_vanilla_file(
    app: tauri::AppHandle,
    target_relative_path: String,
) -> Result<StagingStatus, LauncherError> {
    crate::run_blocking(move || {
        let state = app.state::<AppState>();
        let _op = state.try_begin_op()?;
        let game_dir = crate::require_pinned_game_dir(&state)?;
        restore_vanilla_file_with(
            &game_dir,
            &target_relative_path,
            &VANILLA_MIX_FILES,
            is_wrc4_process_running,
        )
    })
    .await
}

fn normalize_mix_relative_path(raw: &str) -> Option<String> {
    let trimmed = raw.trim().trim_start_matches('@').trim();
    if trimmed.is_empty() || trimmed.chars().any(char::is_control) {
        return None;
    }
    let normalized_slashes = trimmed.replace('/', "\\");
    let mut parts = Vec::new();
    for component in Path::new(&normalized_slashes).components() {
        match component {
            Component::Normal(seg) => parts.push(seg.to_str()?.to_string()),
            _ => return None,
        }
    }
    if parts.is_empty() {
        return None;
    }
    Some(parts.join("\\"))
}

fn parse_allowlisted_mix_files(
    game_dir: &Path,
    catalog: &[MixFileSpec],
) -> Result<Vec<MixFileSpec>, LauncherError> {
    let lst_path = game_dir.join(MIXFILES_LST_FILE);
    reject_reparse_point(&lst_path, ErrorCode::StagingIoFailed)?;
    let bytes = read_file_bounded(&lst_path, MAX_META_FILE_BYTES, ErrorCode::StagingIoFailed)?;
    let content = String::from_utf8(bytes).map_err(|err| {
        LauncherError::new(
            ErrorCode::StagingIoFailed,
            "MIXFILES.LST is not valid UTF-8",
        )
        .with_detail(format!("{}: {err}", lst_path.display()))
    })?;

    let mut seen = HashSet::new();
    let mut allowed = Vec::new();
    for line in content.lines() {
        let Some(normalized) = normalize_mix_relative_path(line) else {
            continue;
        };
        if let Some(spec) = catalog
            .iter()
            .copied()
            .find(|spec| spec.relative_path.eq_ignore_ascii_case(&normalized))
            && seen.insert(spec.relative_path.to_ascii_lowercase())
        {
            allowed.push(spec);
        }
    }
    allowed.sort_by(|a, b| a.relative_path.cmp(b.relative_path));
    Ok(allowed)
}

fn resolve_allowlisted_spec(
    game_dir: &Path,
    target_relative_path: &str,
    catalog: &[MixFileSpec],
) -> Result<(Vec<MixFileSpec>, MixFileSpec), LauncherError> {
    let allowlist = parse_allowlisted_mix_files(game_dir, catalog)?;
    let normalized = normalize_mix_relative_path(target_relative_path).ok_or_else(|| {
        LauncherError::new(
            ErrorCode::StagingConflict,
            "Invalid relative .mix target path",
        )
        .with_detail(target_relative_path.to_string())
    })?;

    let spec = allowlist
        .iter()
        .copied()
        .find(|spec| spec.relative_path.eq_ignore_ascii_case(&normalized))
        .ok_or_else(|| {
            LauncherError::new(
                ErrorCode::StagingConflict,
                "Target .mix file is not in the allowlisted MIXFILES.LST catalog",
            )
            .with_detail(normalized)
        })?;

    Ok((allowlist, spec))
}

pub(crate) fn meta_dirs(game_dir: &Path) -> (PathBuf, PathBuf, PathBuf, PathBuf) {
    let meta = game_dir.join(LAUNCHER_META_DIR);
    let staging_dir = meta.join(STAGING_SUBDIR);
    let backup_dir = meta.join(VANILLA_BACKUP_SUBDIR);
    let manifest_path = meta.join(STAGING_MANIFEST_FILE);
    (meta, staging_dir, backup_dir, manifest_path)
}

fn load_or_default_manifest(
    game_dir: &Path,
    staging_dir: &Path,
    backup_dir: &Path,
    manifest_path: &Path,
) -> Result<StagingManifest, LauncherError> {
    reject_reparse_point(manifest_path, ErrorCode::StagingIoFailed)?;
    match std::fs::symlink_metadata(manifest_path) {
        Ok(_) => {}
        Err(err) if err.kind() == ErrorKind::NotFound => {
            return Ok(StagingManifest {
                schema_version: STAGING_MANIFEST_SCHEMA_VERSION,
                game_dir: game_dir.display().to_string(),
                staging_dir: staging_dir.display().to_string(),
                backup_dir: backup_dir.display().to_string(),
                entries: Vec::new(),
            });
        }
        Err(err) => {
            return Err(LauncherError::new(
                ErrorCode::StagingIoFailed,
                "Failed to inspect staging_manifest.json",
            )
            .with_detail(format!("{}: {err}", manifest_path.display())));
        }
    }

    let bytes = read_file_bounded(
        manifest_path,
        MAX_META_FILE_BYTES,
        ErrorCode::StagingIoFailed,
    )?;
    let raw = String::from_utf8(bytes).map_err(|err| {
        LauncherError::new(
            ErrorCode::StagingIoFailed,
            "staging_manifest.json is not valid UTF-8",
        )
        .with_detail(format!("{}: {err}", manifest_path.display()))
    })?;

    let manifest: StagingManifest = serde_json::from_str(&raw).map_err(|err| {
        LauncherError::new(
            ErrorCode::StagingIoFailed,
            "staging_manifest.json is malformed",
        )
        .with_detail(format!("{}: {err}", manifest_path.display()))
    })?;

    if manifest.schema_version != STAGING_MANIFEST_SCHEMA_VERSION {
        return Err(LauncherError::new(
            ErrorCode::StagingIoFailed,
            "Unsupported staging_manifest.json schemaVersion",
        )
        .with_detail(format!(
            "expected {}, found {}",
            STAGING_MANIFEST_SCHEMA_VERSION, manifest.schema_version
        )));
    }

    Ok(manifest)
}

fn save_manifest(manifest_path: &Path, manifest: &StagingManifest) -> Result<(), LauncherError> {
    let bytes = serde_json::to_vec_pretty(manifest).map_err(|err| {
        LauncherError::new(
            ErrorCode::StagingIoFailed,
            "Failed to serialize staging_manifest.json",
        )
        .with_detail(err.to_string())
    })?;
    write_bytes_atomic(manifest_path, &bytes, ErrorCode::StagingIoFailed)
}

fn to_staging_status(
    staging_dir: &Path,
    backup_dir: &Path,
    allowlist: &[MixFileSpec],
    manifest: &StagingManifest,
) -> StagingStatus {
    StagingStatus {
        staging_dir: staging_dir.display().to_string(),
        backup_dir: backup_dir.display().to_string(),
        allowlisted_targets: allowlist
            .iter()
            .map(|spec| spec.relative_path.to_string())
            .collect(),
        entries: manifest.entries.clone(),
    }
}

fn path_eq_ignore_ascii_case(a: &Path, b: &Path) -> bool {
    let a_str = strip_verbatim_drive_prefix(a).to_string_lossy().to_string();
    let b_str = strip_verbatim_drive_prefix(b).to_string_lossy().to_string();
    a_str.eq_ignore_ascii_case(&b_str)
}

fn is_path_inside_dir(path: &Path, dir: &Path) -> bool {
    let norm_path = strip_verbatim_drive_prefix(path);
    let norm_dir = strip_verbatim_drive_prefix(dir);
    let path_comps: Vec<String> = norm_path
        .components()
        .map(|c| c.as_os_str().to_string_lossy().to_ascii_lowercase())
        .collect();
    let dir_comps: Vec<String> = norm_dir
        .components()
        .map(|c| c.as_os_str().to_string_lossy().to_ascii_lowercase())
        .collect();
    !dir_comps.is_empty()
        && path_comps.len() >= dir_comps.len()
        && path_comps[..dir_comps.len()] == dir_comps[..]
}

pub(crate) fn atomic_replace_clearing_readonly(
    target: &Path,
    replacement: &Path,
) -> Result<(), LauncherError> {
    reject_reparse_point(target, ErrorCode::StagingIoFailed)?;
    reject_reparse_point(replacement, ErrorCode::StagingIoFailed)?;
    let mut ro_guard = if std::fs::symlink_metadata(target).is_ok() {
        FileReadOnlyGuard::clear_if_readonly(target)?
    } else {
        None
    };
    replace_file_atomic_with_code(target, replacement, ErrorCode::StagingIoFailed)?;
    if let Some(guard) = ro_guard.as_mut() {
        guard.disarm();
    }
    Ok(())
}

pub(crate) fn get_staging_status_with(
    game_dir: &Path,
    catalog: &[MixFileSpec],
) -> Result<StagingStatus, LauncherError> {
    let allowlist = parse_allowlisted_mix_files(game_dir, catalog)?;
    let game_dir = crate::validate_absolute_local_dir(&game_dir.to_string_lossy())?;
    let (_, staging_dir, backup_dir, manifest_path) = meta_dirs(&game_dir);
    let manifest = load_or_default_manifest(&game_dir, &staging_dir, &backup_dir, &manifest_path)?;
    Ok(to_staging_status(
        &staging_dir,
        &backup_dir,
        &allowlist,
        &manifest,
    ))
}

pub(crate) fn ensure_vanilla_backup_for_spec(
    game_dir: &Path,
    spec: MixFileSpec,
) -> Result<PathBuf, LauncherError> {
    let (_, _, backup_dir, _) = meta_dirs(game_dir);
    let target = game_dir.join(spec.relative_path);
    let backup_rel_path = format!("{}.vanilla", spec.relative_path);
    let backup_path = backup_dir.join(&backup_rel_path);

    guard_meta_subdirs(game_dir)?;
    reject_reparse_points_under(
        game_dir,
        Path::new(spec.relative_path),
        ErrorCode::StagingIoFailed,
    )?;
    reject_reparse_points_under(
        &backup_dir,
        Path::new(&backup_rel_path),
        ErrorCode::StagingIoFailed,
    )?;

    if let Some(parent) = backup_path.parent() {
        std::fs::create_dir_all(parent).map_err(|err| {
            LauncherError::new(
                ErrorCode::StagingIoFailed,
                "Failed to create vanilla_backup directory",
            )
            .with_detail(err.to_string())
        })?;
    }

    if std::fs::symlink_metadata(&backup_path).is_ok() {
        let backup_hash = compute_file_sha256_hex(&backup_path, ErrorCode::StagingIoFailed)?;
        if backup_hash != spec.vanilla_sha256 {
            return Err(LauncherError::new(
                ErrorCode::StagingVanillaMismatch,
                "Existing vanilla backup failed SHA-256 verification",
            )
            .with_detail(format!(
                "{}: expected {}, found {}",
                backup_path.display(),
                spec.vanilla_sha256,
                backup_hash
            )));
        }
    } else {
        if std::fs::symlink_metadata(&target).is_err() {
            return Err(LauncherError::new(
                ErrorCode::StagingVanillaMismatch,
                "Target .mix file is missing and no vanilla backup exists; run Steam Verify integrity of game files",
            )
            .with_detail(target.display().to_string()));
        }
        let target_hash = compute_file_sha256_hex(&target, ErrorCode::StagingIoFailed)?;
        if target_hash != spec.vanilla_sha256 {
            return Err(LauncherError::new(
                ErrorCode::StagingVanillaMismatch,
                "Target .mix file does not match vanilla Build 206910 SHA-256; run Steam Verify integrity of game files",
            )
            .with_detail(format!(
                "{}: expected {}, found {}",
                spec.relative_path, spec.vanilla_sha256, target_hash
            )));
        }

        let backup_tmp = next_temp_path(&backup_path, ErrorCode::StagingIoFailed)?;
        let mut backup_tmp_guard = TempFileGuard::new(backup_tmp.clone());
        let (_, copied_backup_hash) = stream_copy_and_hash_bounded(
            &target,
            &backup_tmp,
            MAX_STAGED_MIX_BYTES,
            ErrorCode::StagingIoFailed,
        )?;
        if copied_backup_hash != spec.vanilla_sha256 {
            return Err(LauncherError::new(
                ErrorCode::StagingVanillaMismatch,
                "Vanilla backup copy failed SHA-256 verification",
            ));
        }
        atomic_replace_clearing_readonly(&backup_path, &backup_tmp)?;
        backup_tmp_guard.disarm();
    }

    Ok(backup_path)
}

pub(crate) fn deploy_staged_file_atomic<L>(
    source_file: &Path,
    target: &Path,
    link_fn: L,
) -> Result<DeployMode, LauncherError>
where
    L: FnOnce(&Path, &Path) -> std::io::Result<()>,
{
    reject_reparse_point(source_file, ErrorCode::StagingIoFailed)?;
    if let Some(parent) = target.parent() {
        reject_reparse_point(parent, ErrorCode::StagingIoFailed)?;
        std::fs::create_dir_all(parent).map_err(|err| {
            LauncherError::new(
                ErrorCode::StagingIoFailed,
                "Failed to ensure target parent directory exists",
            )
            .with_detail(err.to_string())
        })?;
    }

    reject_reparse_point(target, ErrorCode::StagingIoFailed)?;
    let target_tmp = next_temp_path(target, ErrorCode::StagingIoFailed)?;
    let mut target_tmp_guard = TempFileGuard::new(target_tmp.clone());
    let deploy_mode = match link_fn(source_file, &target_tmp) {
        Ok(()) => DeployMode::Hardlink,
        Err(err) if is_hardlink_fallback_error(&err) => {
            let _ = stream_copy_and_hash_bounded(
                source_file,
                &target_tmp,
                MAX_STAGED_MIX_BYTES,
                ErrorCode::StagingIoFailed,
            )?;
            DeployMode::Copy
        }
        Err(err) => {
            return Err(LauncherError::new(
                ErrorCode::StagingIoFailed,
                "Failed to create deployment link for target .mix file",
            )
            .with_detail(format!("{}: {err}", target.display())));
        }
    };

    atomic_replace_clearing_readonly(target, &target_tmp)?;
    target_tmp_guard.disarm();
    Ok(deploy_mode)
}

pub(crate) fn restore_copy_only_atomic(
    backup_path: &Path,
    target: &Path,
    expected_sha256: &str,
) -> Result<(), LauncherError> {
    reject_reparse_point(backup_path, ErrorCode::StagingIoFailed)?;
    if let Some(parent) = target.parent() {
        reject_reparse_point(parent, ErrorCode::StagingIoFailed)?;
        std::fs::create_dir_all(parent).map_err(|err| {
            LauncherError::new(
                ErrorCode::StagingIoFailed,
                "Failed to ensure target parent directory exists",
            )
            .with_detail(err.to_string())
        })?;
    }

    reject_reparse_point(target, ErrorCode::StagingIoFailed)?;
    let target_tmp = next_temp_path(target, ErrorCode::StagingIoFailed)?;
    let mut target_tmp_guard = TempFileGuard::new(target_tmp.clone());
    let (_, copied_hash) = stream_copy_and_hash_bounded(
        backup_path,
        &target_tmp,
        MAX_STAGED_MIX_BYTES,
        ErrorCode::StagingIoFailed,
    )?;
    if copied_hash != expected_sha256 {
        return Err(LauncherError::new(
            ErrorCode::StagingVanillaMismatch,
            "Restored temporary file failed SHA-256 verification",
        ));
    }
    atomic_replace_clearing_readonly(target, &target_tmp)?;
    target_tmp_guard.disarm();
    Ok(())
}

pub(crate) fn staged_entry_for_data_mix(
    game_dir: &Path,
) -> Result<Option<StagingEntry>, LauncherError> {
    let (_, staging_dir, backup_dir, manifest_path) = meta_dirs(game_dir);
    let manifest = load_or_default_manifest(game_dir, &staging_dir, &backup_dir, &manifest_path)?;
    Ok(manifest
        .entries
        .into_iter()
        .find(|e| e.relative_path.eq_ignore_ascii_case(DATA_MIX_RELATIVE_PATH)))
}

pub(crate) fn stage_mod_file_with<G, L>(
    game_dir: &Path,
    target_relative_path: &str,
    mod_source_path: &str,
    catalog: &[MixFileSpec],
    is_game_running: G,
    link_fn: L,
) -> Result<StagingStatus, LauncherError>
where
    G: FnOnce() -> Result<bool, LauncherError>,
    L: FnOnce(&Path, &Path) -> std::io::Result<()>,
{
    if is_game_running()? {
        return Err(LauncherError::new(
            ErrorCode::GameRunning,
            "Cannot stage mod files while WRC4.exe is running",
        ));
    }

    let (allowlist, spec) = resolve_allowlisted_spec(game_dir, target_relative_path, catalog)?;
    let game_dir = crate::validate_absolute_local_dir(&game_dir.to_string_lossy())?;
    let mod_source = crate::validate_absolute_local_file(mod_source_path)?;

    let (meta_dir, staging_dir, backup_dir, manifest_path) = meta_dirs(&game_dir);
    guard_meta_subdirs(&game_dir)?;
    let mut manifest =
        load_or_default_manifest(&game_dir, &staging_dir, &backup_dir, &manifest_path)?;

    let target = game_dir.join(spec.relative_path);
    let staging_file = staging_dir.join(spec.relative_path);
    let backup_rel_path = format!("{}.vanilla", spec.relative_path);
    let backup_path = backup_dir.join(&backup_rel_path);

    if path_eq_ignore_ascii_case(&mod_source, &target)
        || path_eq_ignore_ascii_case(&mod_source, &staging_file)
        || path_eq_ignore_ascii_case(&mod_source, &backup_path)
        || is_path_inside_dir(&mod_source, &meta_dir)
    {
        return Err(LauncherError::new(
            ErrorCode::StagingConflict,
            "Mod source path cannot point to a target or launcher staging/backup file",
        )
        .with_detail(mod_source.display().to_string()));
    }

    reject_reparse_points_under(
        &game_dir,
        Path::new(spec.relative_path),
        ErrorCode::StagingIoFailed,
    )?;
    reject_reparse_points_under(
        &staging_dir,
        Path::new(spec.relative_path),
        ErrorCode::StagingIoFailed,
    )?;
    reject_reparse_points_under(
        &backup_dir,
        Path::new(&backup_rel_path),
        ErrorCode::StagingIoFailed,
    )?;

    if let Some(parent) = staging_file.parent() {
        std::fs::create_dir_all(parent).map_err(|err| {
            LauncherError::new(
                ErrorCode::StagingIoFailed,
                "Failed to create staging directory",
            )
            .with_detail(err.to_string())
        })?;
    }

    let _verified_backup = ensure_vanilla_backup_for_spec(&game_dir, spec)?;

    // Pre-validate compatibility with active Game Tweaks before mutating staging or live Data.mix.
    let active_tweaks = if spec
        .relative_path
        .eq_ignore_ascii_case(DATA_MIX_RELATIVE_PATH)
    {
        crate::game_tweaks::load_tweaks_manifest(&game_dir)?
            .map(|m| m.applied_tweaks.normalized())
            .filter(|t| !t.is_vanilla())
    } else {
        None
    };

    let precomposed_data_mix = if let Some(ref tweaks) = active_tweaks {
        reject_reparse_point(&mod_source, ErrorCode::MixPatchFailed)?;
        let raw_mod = read_file_bounded(
            &mod_source,
            crate::mix::MAX_MIX_ARCHIVE_BYTES as u64,
            ErrorCode::MixPatchFailed,
        )?;
        let composed = crate::game_tweaks::compose_data_mix_bytes(&raw_mod, tweaks)?;
        Some((raw_mod, composed))
    } else {
        None
    };

    let mut txn = StagingTxnRollback::new();
    txn.snapshot(&staging_file)?;
    txn.snapshot(&target)?;
    if active_tweaks.is_some() {
        let (_, composed_path, tweaks_manifest_path) = crate::game_tweaks::tweaks_paths(&game_dir);
        txn.snapshot(&composed_path)?;
        txn.snapshot(&tweaks_manifest_path)?;
    }
    txn.snapshot(&manifest_path)?;

    let staging_tmp = next_temp_path(&staging_file, ErrorCode::StagingIoFailed)?;
    let mut staging_tmp_guard = TempFileGuard::new(staging_tmp.clone());
    let deployed_sha256 = if let Some((ref raw_mod, _)) = precomposed_data_mix {
        write_bytes_to_new_file(&staging_tmp, raw_mod)?;
        format_sha256_hex(&Sha256::digest(raw_mod))
    } else {
        let (_, hash) = stream_copy_and_hash_bounded(
            &mod_source,
            &staging_tmp,
            MAX_STAGED_MIX_BYTES,
            ErrorCode::StagingIoFailed,
        )?;
        hash
    };
    atomic_replace_clearing_readonly(&staging_file, &staging_tmp)?;
    staging_tmp_guard.disarm();

    let deploy_mode = if let (Some(tweaks), Some((_, composed_bytes))) =
        (active_tweaks.as_ref(), precomposed_data_mix.as_ref())
    {
        crate::game_tweaks::deploy_composed_bytes_for_staging(
            &game_dir,
            composed_bytes,
            &deployed_sha256,
            tweaks,
            link_fn,
        )?
    } else {
        deploy_staged_file_atomic(&staging_file, &target, link_fn)?
    };

    let entry = StagingEntry {
        relative_path: spec.relative_path.to_string(),
        deploy_mode,
        vanilla_sha256: spec.vanilla_sha256.to_string(),
        deployed_sha256,
        backup_rel_path,
    };

    if let Some(existing) = manifest
        .entries
        .iter_mut()
        .find(|e| e.relative_path.eq_ignore_ascii_case(spec.relative_path))
    {
        *existing = entry;
    } else {
        manifest.entries.push(entry);
    }
    manifest
        .entries
        .sort_by(|a, b| a.relative_path.cmp(&b.relative_path));

    save_manifest(&manifest_path, &manifest)?;
    txn.commit();
    Ok(to_staging_status(
        &staging_dir,
        &backup_dir,
        &allowlist,
        &manifest,
    ))
}

pub(crate) fn restore_vanilla_file_with<G>(
    game_dir: &Path,
    target_relative_path: &str,
    catalog: &[MixFileSpec],
    is_game_running: G,
) -> Result<StagingStatus, LauncherError>
where
    G: FnOnce() -> Result<bool, LauncherError>,
{
    if is_game_running()? {
        return Err(LauncherError::new(
            ErrorCode::GameRunning,
            "Cannot restore vanilla files while WRC4.exe is running",
        ));
    }

    let (allowlist, spec) = resolve_allowlisted_spec(game_dir, target_relative_path, catalog)?;
    let game_dir = crate::validate_absolute_local_dir(&game_dir.to_string_lossy())?;
    let (_, staging_dir, backup_dir, manifest_path) = meta_dirs(&game_dir);
    guard_meta_subdirs(&game_dir)?;
    let mut manifest =
        load_or_default_manifest(&game_dir, &staging_dir, &backup_dir, &manifest_path)?;

    let backup_rel_path = format!("{}.vanilla", spec.relative_path);
    let backup_path = backup_dir.join(&backup_rel_path);
    reject_reparse_points_under(
        &backup_dir,
        Path::new(&backup_rel_path),
        ErrorCode::StagingIoFailed,
    )?;
    if std::fs::symlink_metadata(&backup_path).is_err() {
        return Err(LauncherError::new(
            ErrorCode::StagingVanillaMismatch,
            "Vanilla backup file is missing; cannot restore",
        )
        .with_detail(backup_path.display().to_string()));
    }

    let backup_hash = compute_file_sha256_hex(&backup_path, ErrorCode::StagingIoFailed)?;
    if backup_hash != spec.vanilla_sha256 {
        return Err(LauncherError::new(
            ErrorCode::StagingVanillaMismatch,
            "Vanilla backup file failed SHA-256 verification",
        )
        .with_detail(format!(
            "{}: expected {}, found {}",
            backup_path.display(),
            spec.vanilla_sha256,
            backup_hash
        )));
    }

    let target = game_dir.join(spec.relative_path);
    let staging_file = staging_dir.join(spec.relative_path);
    reject_reparse_points_under(
        &game_dir,
        Path::new(spec.relative_path),
        ErrorCode::StagingIoFailed,
    )?;
    reject_reparse_points_under(
        &staging_dir,
        Path::new(spec.relative_path),
        ErrorCode::StagingIoFailed,
    )?;
    let active_tweaks = if spec
        .relative_path
        .eq_ignore_ascii_case(DATA_MIX_RELATIVE_PATH)
    {
        crate::game_tweaks::load_tweaks_manifest(&game_dir)?
            .map(|m| m.applied_tweaks.normalized())
            .filter(|t| !t.is_vanilla())
    } else {
        None
    };

    let mut txn = StagingTxnRollback::new();
    txn.snapshot(&target)?;
    txn.snapshot(&staging_file)?;
    if active_tweaks.is_some() {
        let (_, composed_path, tweaks_manifest_path) = crate::game_tweaks::tweaks_paths(&game_dir);
        txn.snapshot(&composed_path)?;
        txn.snapshot(&tweaks_manifest_path)?;
    }
    txn.snapshot(&manifest_path)?;

    if let Some(ref tweaks) = active_tweaks {
        let vanilla_bytes = read_file_bounded(
            &backup_path,
            crate::mix::MAX_MIX_ARCHIVE_BYTES as u64,
            ErrorCode::MixPatchFailed,
        )?;
        let composed_bytes = crate::game_tweaks::compose_data_mix_bytes(&vanilla_bytes, tweaks)?;
        let _ = crate::game_tweaks::deploy_composed_bytes_for_vanilla(
            &game_dir,
            &composed_bytes,
            spec.vanilla_sha256,
            tweaks,
            hard_link_paths,
        )?;
    } else {
        restore_copy_only_atomic(&backup_path, &target, spec.vanilla_sha256)?;
    }

    remove_file_if_exists_clearing_readonly(&staging_file, ErrorCode::StagingIoFailed)?;

    manifest
        .entries
        .retain(|e| !e.relative_path.eq_ignore_ascii_case(spec.relative_path));
    save_manifest(&manifest_path, &manifest)?;
    txn.commit();

    Ok(to_staging_status(
        &staging_dir,
        &backup_dir,
        &allowlist,
        &manifest,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dto::DeployMode;
    use crate::win32_raii::is_file_read_only;
    use sha2::{Digest, Sha256};
    use std::collections::HashSet;
    use std::fs;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};
    use windows::Win32::Storage::FileSystem::{
        FILE_ATTRIBUTE_NORMAL, FILE_ATTRIBUTE_READONLY, SetFileAttributesW,
    };
    use windows::core::PCWSTR;

    static TEST_DIR_SEQ: AtomicU64 = AtomicU64::new(0);

    struct TempDirGuard(PathBuf);

    impl TempDirGuard {
        fn new(label: &str) -> Self {
            let seq = TEST_DIR_SEQ.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!(
                "wrc4_staging_test_{label}_{}_{seq}",
                std::process::id()
            ));
            fs::create_dir_all(&dir).expect("create temp test dir");
            Self(dir)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDirGuard {
        fn drop(&mut self) {
            let _ = clear_readonly_recursive(&self.0);
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn clear_readonly_recursive(dir: &Path) -> std::io::Result<()> {
        if !dir.exists() {
            return Ok(());
        }
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.is_dir() {
                clear_readonly_recursive(&path)?;
            } else {
                let wide: Vec<u16> = path
                    .as_os_str()
                    .to_string_lossy()
                    .encode_utf16()
                    .chain(std::iter::once(0))
                    .collect();
                // SAFETY: `wide` is NUL-terminated UTF-16 for an existing test file.
                let _ = unsafe { SetFileAttributesW(PCWSTR(wide.as_ptr()), FILE_ATTRIBUTE_NORMAL) };
            }
        }
        Ok(())
    }

    fn set_readonly(path: &Path) {
        let wide: Vec<u16> = path
            .as_os_str()
            .to_string_lossy()
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        // SAFETY: `wide` is NUL-terminated UTF-16 for an existing test file.
        unsafe { SetFileAttributesW(PCWSTR(wide.as_ptr()), FILE_ATTRIBUTE_READONLY) }
            .expect("set FILE_ATTRIBUTE_READONLY");
    }

    fn sha256_hex(bytes: &[u8]) -> String {
        let mut hasher = Sha256::new();
        hasher.update(bytes);
        let digest = hasher.finalize();
        format_sha256_hex(&digest)
    }

    fn write_test_file(path: &Path, bytes: &[u8]) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("create parent");
        }
        fs::write(path, bytes).expect("write test file");
    }

    #[test]
    fn pinned_table_has_29_valid_lowercase_entries() {
        assert_eq!(VANILLA_MIX_FILES.len(), 29);
        let mut seen = HashSet::new();
        for spec in VANILLA_MIX_FILES {
            assert!(!spec.relative_path.starts_with('@'));
            assert!(seen.insert(spec.relative_path.to_ascii_lowercase()));
            assert_eq!(spec.vanilla_sha256.len(), 64);
            assert!(
                spec.vanilla_sha256
                    .chars()
                    .all(|c| matches!(c, '0'..='9' | 'a'..='f'))
            );
        }
        assert!(
            VANILLA_MIX_FILES
                .iter()
                .any(|s| s.relative_path == "Data.mix"
                    && s.vanilla_sha256
                        == "13851f8c190e7e9cb2abb660264e0374d62bf9b5d99fcb802139ff043927a83e")
        );
        assert!(
            VANILLA_MIX_FILES
                .iter()
                .any(|s| s.relative_path == r"Tracks\Wales.mix"
                    && s.vanilla_sha256
                        == "ccd7618e64f34f7fccbe8fcdb21eb03b2af278d91b2d4e7f2f8416f11ad8b6a8")
        );
    }

    #[test]
    fn mixfiles_lst_normalization_strips_at_and_normalizes_tracks() {
        let dir = TempDirGuard::new("mixfiles_norm");
        write_test_file(
            &dir.path().join("MIXFILES.LST"),
            b"@Data.mix\r\ntracks/finland.mix\r\nCars.mix\r\nCustomUnlisted.mix\r\n../evil.mix\r\n",
        );
        let status = get_staging_status_with(dir.path(), &VANILLA_MIX_FILES)
            .expect("status with MIXFILES.LST");
        assert_eq!(
            status.allowlisted_targets,
            vec![
                "Cars.mix".to_string(),
                "Data.mix".to_string(),
                r"Tracks\Finland.mix".to_string(),
            ]
        );
        assert!(status.entries.is_empty());

        let missing_dir = TempDirGuard::new("mixfiles_missing");
        let missing_err = get_staging_status_with(missing_dir.path(), &VANILLA_MIX_FILES)
            .expect_err("missing MIXFILES.LST must fail loud");
        assert_eq!(missing_err.code, ErrorCode::StagingIoFailed);
    }

    #[test]
    fn manifest_malformed_or_unsupported_version_fails_loud() {
        let dir = TempDirGuard::new("manifest_bad");
        write_test_file(&dir.path().join("MIXFILES.LST"), b"@Data.mix\n");
        let manifest_path = dir
            .path()
            .join("_wrc4_launcher")
            .join("staging_manifest.json");

        write_test_file(&manifest_path, b"{not valid json");
        let bad_json = get_staging_status_with(dir.path(), &VANILLA_MIX_FILES)
            .expect_err("malformed manifest must fail loud");
        assert_eq!(bad_json.code, ErrorCode::StagingIoFailed);

        write_test_file(
            &manifest_path,
            br#"{"schemaVersion":2,"gameDir":"C:\\G","stagingDir":"C:\\S","backupDir":"C:\\B","entries":[]}"#,
        );
        let bad_ver = get_staging_status_with(dir.path(), &VANILLA_MIX_FILES)
            .expect_err("unsupported schemaVersion must fail loud");
        assert_eq!(bad_ver.code, ErrorCode::StagingIoFailed);
    }

    #[test]
    fn stage_rejects_vanilla_mismatch_without_backup() {
        let dir = TempDirGuard::new("mismatch");
        let vanilla_bytes = b"vanilla-finland-bytes";
        let catalog = [MixFileSpec {
            relative_path: r"Tracks\Finland.mix",
            vanilla_sha256: Box::leak(sha256_hex(vanilla_bytes).into_boxed_str()),
        }];
        write_test_file(&dir.path().join("MIXFILES.LST"), b"Tracks\\Finland.mix\n");
        write_test_file(
            &dir.path().join("Tracks").join("Finland.mix"),
            b"corrupted-target",
        );
        let mod_src = dir.path().join("external_mod.mix");
        write_test_file(&mod_src, b"mod-v1");

        let err = stage_mod_file_with(
            dir.path(),
            "Tracks/Finland.mix",
            &mod_src.to_string_lossy(),
            &catalog,
            || Ok(false),
            hard_link_paths,
        )
        .expect_err("non-vanilla target without backup must fail");
        assert_eq!(err.code, ErrorCode::StagingVanillaMismatch);
        assert_eq!(
            fs::read(dir.path().join("Tracks").join("Finland.mix")).expect("read target"),
            b"corrupted-target"
        );
        assert!(
            !dir.path()
                .join("_wrc4_launcher")
                .join("vanilla_backup")
                .join("Tracks")
                .join("Finland.mix.vanilla")
                .exists()
        );
    }

    #[test]
    fn stage_and_restage_preserves_verified_vanilla_backup() {
        let dir = TempDirGuard::new("restage");
        let mod_dir = TempDirGuard::new("restage_mods");
        let vanilla_bytes = b"vanilla-finland-content";
        let vanilla_hash = sha256_hex(vanilla_bytes);
        let catalog = [MixFileSpec {
            relative_path: r"Tracks\Finland.mix",
            vanilla_sha256: Box::leak(vanilla_hash.clone().into_boxed_str()),
        }];
        write_test_file(&dir.path().join("MIXFILES.LST"), b"Tracks/Finland.mix\n");
        let target = dir.path().join("Tracks").join("Finland.mix");
        write_test_file(&target, vanilla_bytes);
        set_readonly(&target);

        let mod_v1 = mod_dir.path().join("finland_v1.mix");
        write_test_file(&mod_v1, b"mod-v1-payload");
        set_readonly(&mod_v1);

        let status1 = stage_mod_file_with(
            dir.path(),
            r"Tracks\Finland.mix",
            &mod_v1.to_string_lossy(),
            &catalog,
            || Ok(false),
            hard_link_paths,
        )
        .expect("stage mod v1");
        assert_eq!(status1.entries.len(), 1);
        assert_eq!(status1.entries[0].relative_path, r"Tracks\Finland.mix");
        assert_eq!(status1.entries[0].vanilla_sha256, vanilla_hash);
        assert_eq!(
            status1.entries[0].deployed_sha256,
            sha256_hex(b"mod-v1-payload")
        );
        assert!(!is_file_read_only(&target).expect("target readonly check"));
        let staged_file = dir
            .path()
            .join("_wrc4_launcher")
            .join("staging")
            .join("Tracks")
            .join("Finland.mix");
        assert!(!is_file_read_only(&staged_file).expect("staged readonly check"));

        let mod_v2 = mod_dir.path().join("finland_v2.mix");
        write_test_file(&mod_v2, b"mod-v2-payload");
        let status2 = stage_mod_file_with(
            dir.path(),
            r"Tracks\Finland.mix",
            &mod_v2.to_string_lossy(),
            &catalog,
            || Ok(false),
            hard_link_paths,
        )
        .expect("re-stage mod v2");
        assert_eq!(status2.entries.len(), 1);
        assert_eq!(
            status2.entries[0].deployed_sha256,
            sha256_hex(b"mod-v2-payload")
        );
        assert_eq!(fs::read(&target).expect("read target"), b"mod-v2-payload");
        let backup = dir
            .path()
            .join("_wrc4_launcher")
            .join("vanilla_backup")
            .join("Tracks")
            .join("Finland.mix.vanilla");
        assert_eq!(fs::read(&backup).expect("read backup"), vanilla_bytes);
    }

    #[test]
    fn stage_rejects_self_or_internal_mod_source_and_running_wrc4() {
        let dir = TempDirGuard::new("self_guard");
        let vanilla_bytes = b"vanilla-data";
        let catalog = [MixFileSpec {
            relative_path: "Data.mix",
            vanilla_sha256: Box::leak(sha256_hex(vanilla_bytes).into_boxed_str()),
        }];
        write_test_file(&dir.path().join("MIXFILES.LST"), b"@Data.mix\n");
        let target = dir.path().join("Data.mix");
        write_test_file(&target, vanilla_bytes);
        let internal = dir
            .path()
            .join("_wrc4_launcher")
            .join("staging")
            .join("Data.mix");
        write_test_file(&internal, b"staged");

        let err_target = stage_mod_file_with(
            dir.path(),
            "Data.mix",
            &target.to_string_lossy(),
            &catalog,
            || Ok(false),
            hard_link_paths,
        )
        .expect_err("self-target must fail");
        assert_eq!(err_target.code, ErrorCode::StagingConflict);

        let err_internal = stage_mod_file_with(
            dir.path(),
            "Data.mix",
            &internal.to_string_lossy(),
            &catalog,
            || Ok(false),
            hard_link_paths,
        )
        .expect_err("internal _wrc4_launcher source must fail");
        assert_eq!(err_internal.code, ErrorCode::StagingConflict);

        let err_unc = stage_mod_file_with(
            dir.path(),
            "Data.mix",
            r"\\server\share\Data.mix",
            &catalog,
            || Ok(false),
            hard_link_paths,
        )
        .expect_err("UNC source must fail");
        assert_eq!(err_unc.code, ErrorCode::InvalidGameDir);

        let ext_mod_dir = TempDirGuard::new("ext_running");
        let ext_mod = ext_mod_dir.path().join("Data.mix");
        write_test_file(&ext_mod, b"ext");
        let err_running = stage_mod_file_with(
            dir.path(),
            "Data.mix",
            &ext_mod.to_string_lossy(),
            &catalog,
            || Ok(true),
            hard_link_paths,
        )
        .expect_err("running WRC4.exe must fail");
        assert_eq!(err_running.code, ErrorCode::GameRunning);
    }

    #[test]
    fn hardlink_fallback_predicate_handles_cross_device_and_exfat_codes() {
        for raw in [1, 17, 50, 120] {
            let err = std::io::Error::from_raw_os_error(raw);
            assert!(
                is_hardlink_fallback_error(&err),
                "raw OS error {raw} must trigger copy fallback"
            );
        }
        assert!(is_hardlink_fallback_error(&std::io::Error::from(
            std::io::ErrorKind::CrossesDevices
        )));
        assert!(is_hardlink_fallback_error(&std::io::Error::from(
            std::io::ErrorKind::Unsupported
        )));
        assert!(!is_hardlink_fallback_error(
            &std::io::Error::from_raw_os_error(5)
        ));

        let dir = TempDirGuard::new("copy_fallback");
        let mod_dir = TempDirGuard::new("copy_fallback_mod");
        let vanilla_bytes = b"vanilla-cars";
        let catalog = [MixFileSpec {
            relative_path: "Cars.mix",
            vanilla_sha256: Box::leak(sha256_hex(vanilla_bytes).into_boxed_str()),
        }];
        write_test_file(&dir.path().join("MIXFILES.LST"), b"Cars.mix\n");
        write_test_file(&dir.path().join("Cars.mix"), vanilla_bytes);
        let mod_file = mod_dir.path().join("Cars.mix");
        write_test_file(&mod_file, b"mod-cars");

        let status = stage_mod_file_with(
            dir.path(),
            "Cars.mix",
            &mod_file.to_string_lossy(),
            &catalog,
            || Ok(false),
            |_, _| Err(std::io::Error::from_raw_os_error(50)),
        )
        .expect("copy fallback succeeds");
        assert_eq!(status.entries.len(), 1);
        assert_eq!(status.entries[0].deploy_mode, DeployMode::Copy);
        assert_eq!(
            fs::read(dir.path().join("Cars.mix")).expect("read copied target"),
            b"mod-cars"
        );
    }

    #[test]
    fn restore_vanilla_always_copies_clears_readonly_and_cleans_staging() {
        let dir = TempDirGuard::new("restore");
        let mod_dir = TempDirGuard::new("restore_mod");
        let vanilla_bytes = b"vanilla-finland-restore";
        let catalog = [MixFileSpec {
            relative_path: r"Tracks\Finland.mix",
            vanilla_sha256: Box::leak(sha256_hex(vanilla_bytes).into_boxed_str()),
        }];
        write_test_file(&dir.path().join("MIXFILES.LST"), b"Tracks\\Finland.mix\n");
        let target = dir.path().join("Tracks").join("Finland.mix");
        write_test_file(&target, vanilla_bytes);
        let mod_file = mod_dir.path().join("Finland.mix");
        write_test_file(&mod_file, b"mod-finland");

        stage_mod_file_with(
            dir.path(),
            r"Tracks\Finland.mix",
            &mod_file.to_string_lossy(),
            &catalog,
            || Ok(false),
            hard_link_paths,
        )
        .expect("stage before restore");

        set_readonly(&target);
        let staged_file = dir
            .path()
            .join("_wrc4_launcher")
            .join("staging")
            .join("Tracks")
            .join("Finland.mix");
        set_readonly(&staged_file);

        let running_err =
            restore_vanilla_file_with(dir.path(), r"Tracks\Finland.mix", &catalog, || Ok(true))
                .expect_err("running WRC4.exe blocks restore");
        assert_eq!(running_err.code, ErrorCode::GameRunning);

        let restored =
            restore_vanilla_file_with(dir.path(), r"Tracks\Finland.mix", &catalog, || Ok(false))
                .expect("restore succeeds");
        assert!(restored.entries.is_empty());
        assert_eq!(fs::read(&target).expect("read restored"), vanilla_bytes);
        assert!(!is_file_read_only(&target).expect("restored not readonly"));
        assert!(!staged_file.exists());
        let backup = dir
            .path()
            .join("_wrc4_launcher")
            .join("vanilla_backup")
            .join("Tracks")
            .join("Finland.mix.vanilla");
        assert_eq!(fs::read(&backup).expect("backup preserved"), vanilla_bytes);
    }

    #[test]
    fn restore_vanilla_is_idempotent_when_manifest_entry_absent() {
        let dir = TempDirGuard::new("restore_idempotent");
        let vanilla_bytes = b"vanilla-data-idempotent";
        let catalog = [MixFileSpec {
            relative_path: "Data.mix",
            vanilla_sha256: Box::leak(sha256_hex(vanilla_bytes).into_boxed_str()),
        }];
        write_test_file(&dir.path().join("MIXFILES.LST"), b"@Data.mix\n");
        let target = dir.path().join("Data.mix");
        write_test_file(&target, b"stale-mod-data");
        let backup = dir
            .path()
            .join("_wrc4_launcher")
            .join("vanilla_backup")
            .join("Data.mix.vanilla");
        write_test_file(&backup, vanilla_bytes);
        let staging_file = dir
            .path()
            .join("_wrc4_launcher")
            .join("staging")
            .join("Data.mix");
        write_test_file(&staging_file, b"stale-staging-data");

        let status = restore_vanilla_file_with(dir.path(), "Data.mix", &catalog, || Ok(false))
            .expect("idempotent restore succeeds without manifest entry");
        assert!(status.entries.is_empty());
        assert_eq!(fs::read(&target).expect("read restored"), vanilla_bytes);
        assert!(!staging_file.exists());
    }

    #[test]
    fn stage_mod_file_rejects_invalid_targets_game_running_err_corrupt_backup_and_non_fallback_hardlink()
     {
        let dir = TempDirGuard::new("stage_neg");
        let mod_dir = TempDirGuard::new("stage_neg_mod");
        let vanilla_bytes = b"vanilla-cars-neg";
        let catalog = [MixFileSpec {
            relative_path: "Cars.mix",
            vanilla_sha256: Box::leak(sha256_hex(vanilla_bytes).into_boxed_str()),
        }];
        write_test_file(&dir.path().join("MIXFILES.LST"), b"Cars.mix\n");
        let mod_file = mod_dir.path().join("Cars.mix");
        write_test_file(&mod_file, b"mod-cars");

        for bad_target in ["", "   ", "../Cars.mix", "Cars\n.mix", "Unlisted.mix"] {
            let err = stage_mod_file_with(
                dir.path(),
                bad_target,
                &mod_file.to_string_lossy(),
                &catalog,
                || Ok(false),
                hard_link_paths,
            )
            .expect_err("invalid target must fail");
            assert_eq!(err.code, ErrorCode::StagingConflict);
        }

        let probe_err = stage_mod_file_with(
            dir.path(),
            "Cars.mix",
            &mod_file.to_string_lossy(),
            &catalog,
            || {
                Err(LauncherError::new(
                    ErrorCode::Win32ApiError,
                    "snapshot failed",
                ))
            },
            hard_link_paths,
        )
        .expect_err("is_game_running Err must propagate");
        assert_eq!(probe_err.code, ErrorCode::Win32ApiError);

        // Missing target without backup -> StagingVanillaMismatch
        let missing_err = stage_mod_file_with(
            dir.path(),
            "Cars.mix",
            &mod_file.to_string_lossy(),
            &catalog,
            || Ok(false),
            hard_link_paths,
        )
        .expect_err("missing target without backup");
        assert_eq!(missing_err.code, ErrorCode::StagingVanillaMismatch);

        // Corrupt existing backup -> StagingVanillaMismatch
        let backup = dir
            .path()
            .join("_wrc4_launcher")
            .join("vanilla_backup")
            .join("Cars.mix.vanilla");
        write_test_file(&backup, b"corrupt-backup");
        let corrupt_bak_err = stage_mod_file_with(
            dir.path(),
            "Cars.mix",
            &mod_file.to_string_lossy(),
            &catalog,
            || Ok(false),
            hard_link_paths,
        )
        .expect_err("corrupt backup must fail");
        assert_eq!(corrupt_bak_err.code, ErrorCode::StagingVanillaMismatch);

        // Mod source pointing inside backup or _wrc4_launcher -> StagingConflict
        let _ = fs::remove_file(&backup);
        write_test_file(&dir.path().join("Cars.mix"), vanilla_bytes);
        write_test_file(&backup, vanilla_bytes);
        let self_bak_err = stage_mod_file_with(
            dir.path(),
            "Cars.mix",
            &backup.to_string_lossy(),
            &catalog,
            || Ok(false),
            hard_link_paths,
        )
        .expect_err("mod source in backup_path must fail");
        assert_eq!(self_bak_err.code, ErrorCode::StagingConflict);

        let meta_mod = dir.path().join("_wrc4_launcher").join("custom.mix");
        write_test_file(&meta_mod, b"mod");
        let meta_err = stage_mod_file_with(
            dir.path(),
            "Cars.mix",
            &meta_mod.to_string_lossy(),
            &catalog,
            || Ok(false),
            hard_link_paths,
        )
        .expect_err("mod source in _wrc4_launcher must fail");
        assert_eq!(meta_err.code, ErrorCode::StagingConflict);

        // Non-fallback hardlink error (raw_os_error(5) ACCESS_DENIED) -> StagingIoFailed
        let hl_err = stage_mod_file_with(
            dir.path(),
            "Cars.mix",
            &mod_file.to_string_lossy(),
            &catalog,
            || Ok(false),
            |_, _| Err(std::io::Error::from_raw_os_error(5)),
        )
        .expect_err("non-fallback hardlink error must fail");
        assert_eq!(hl_err.code, ErrorCode::StagingIoFailed);
    }

    #[test]
    fn restore_vanilla_file_handles_missing_corrupt_backup_recreates_parent_and_propagates_staging_rm_err()
     {
        let dir = TempDirGuard::new("restore_neg");
        let vanilla_bytes = b"vanilla-finland-neg";
        let catalog = [MixFileSpec {
            relative_path: r"Tracks\Finland.mix",
            vanilla_sha256: Box::leak(sha256_hex(vanilla_bytes).into_boxed_str()),
        }];
        write_test_file(&dir.path().join("MIXFILES.LST"), b"Tracks\\Finland.mix\n");

        // Missing backup -> StagingVanillaMismatch
        let missing_err =
            restore_vanilla_file_with(dir.path(), r"Tracks\Finland.mix", &catalog, || Ok(false))
                .expect_err("missing backup");
        assert_eq!(missing_err.code, ErrorCode::StagingVanillaMismatch);

        // Corrupt backup -> StagingVanillaMismatch
        let backup = dir
            .path()
            .join("_wrc4_launcher")
            .join("vanilla_backup")
            .join("Tracks")
            .join("Finland.mix.vanilla");
        write_test_file(&backup, b"corrupt");
        let corrupt_err =
            restore_vanilla_file_with(dir.path(), r"Tracks\Finland.mix", &catalog, || Ok(false))
                .expect_err("corrupt backup");
        assert_eq!(corrupt_err.code, ErrorCode::StagingVanillaMismatch);

        // Valid backup recreates missing Tracks\ parent dir
        write_test_file(&backup, vanilla_bytes);
        let target = dir.path().join("Tracks").join("Finland.mix");
        assert!(!target.parent().expect("parent").exists());
        restore_vanilla_file_with(dir.path(), r"Tracks\Finland.mix", &catalog, || Ok(false))
            .expect("recreates Tracks parent and restores");
        assert_eq!(fs::read(&target).expect("read restored"), vanilla_bytes);

        // F-33: staging file removal failure (directory at staging_file) propagates Err without clearing manifest
        // and rolls back target bytes modified before the failure.
        let pre_restore_target = b"pre-restore-mod-bytes";
        write_test_file(&target, pre_restore_target);
        let staging_dir = dir.path().join("_wrc4_launcher").join("staging");
        let staging_file = staging_dir.join("Tracks").join("Finland.mix");
        fs::create_dir_all(&staging_file).expect("create dir at staging_file");

        let manifest_path = dir
            .path()
            .join("_wrc4_launcher")
            .join("staging_manifest.json");
        let seeded_manifest = StagingManifest {
            schema_version: STAGING_MANIFEST_SCHEMA_VERSION,
            game_dir: dir.path().to_string_lossy().into_owned(),
            staging_dir: staging_dir.to_string_lossy().into_owned(),
            backup_dir: dir
                .path()
                .join("_wrc4_launcher")
                .join("vanilla_backup")
                .to_string_lossy()
                .into_owned(),
            entries: vec![StagingEntry {
                relative_path: r"Tracks\Finland.mix".to_string(),
                vanilla_sha256: catalog[0].vanilla_sha256.to_string(),
                deployed_sha256: "abc".to_string(),
                backup_rel_path: r"Tracks\Finland.mix.vanilla".to_string(),
                deploy_mode: DeployMode::Copy,
            }],
        };
        save_manifest(&manifest_path, &seeded_manifest).expect("seed manifest");

        let rm_err =
            restore_vanilla_file_with(dir.path(), r"Tracks\Finland.mix", &catalog, || Ok(false))
                .expect_err("F-33: staging removal failure must propagate");
        assert_eq!(rm_err.code, ErrorCode::StagingIoFailed);
        assert_eq!(
            fs::read(&target).expect("read rolled-back target"),
            pre_restore_target,
            "target must be rolled back when staging file removal fails"
        );

        let after = load_or_default_manifest(
            dir.path(),
            &staging_dir,
            &dir.path().join("_wrc4_launcher").join("vanilla_backup"),
            &manifest_path,
        )
        .expect("reload manifest");
        assert_eq!(
            after.entries.len(),
            1,
            "manifest must not be cleared when staging file removal fails"
        );
    }

    #[test]
    fn staging_canonicalizes_game_dir_with_parent_component_for_conflict_checks() {
        let dir = TempDirGuard::new("parent_dir_canon");
        let sub = dir.path().join("sub");
        fs::create_dir_all(&sub).expect("create sub dir");
        let non_canonical_game_dir = sub.join("..");

        let vanilla_bytes = b"vanilla-data-mix";
        let catalog = [MixFileSpec {
            relative_path: "Data.mix",
            vanilla_sha256: Box::leak(sha256_hex(vanilla_bytes).into_boxed_str()),
        }];
        write_test_file(&dir.path().join("MIXFILES.LST"), b"Data.mix\n");
        let target = dir.path().join("Data.mix");
        write_test_file(&target, vanilla_bytes);
        let backup = dir
            .path()
            .join("_wrc4_launcher")
            .join("vanilla_backup")
            .join("Data.mix.vanilla");
        write_test_file(&backup, vanilla_bytes);

        let target_err = stage_mod_file_with(
            &non_canonical_game_dir,
            "Data.mix",
            &target.to_string_lossy(),
            &catalog,
            || Ok(false),
            hard_link_paths,
        )
        .expect_err("self-target Data.mix must fail even when game_dir has ParentDir");
        assert_eq!(target_err.code, ErrorCode::StagingConflict);

        let backup_err = stage_mod_file_with(
            &non_canonical_game_dir,
            "Data.mix",
            &backup.to_string_lossy(),
            &catalog,
            || Ok(false),
            hard_link_paths,
        )
        .expect_err("backup inside _wrc4_launcher must fail even when game_dir has ParentDir");
        assert_eq!(backup_err.code, ErrorCode::StagingConflict);

        let status = get_staging_status_with(&non_canonical_game_dir, &catalog)
            .expect("get_staging_status_with accepts ParentDir game_dir");
        assert_eq!(status.allowlisted_targets, vec!["Data.mix".to_string()]);

        let restored =
            restore_vanilla_file_with(&non_canonical_game_dir, "Data.mix", &catalog, || Ok(false))
                .expect("restore_vanilla_file_with accepts ParentDir game_dir");
        assert!(restored.entries.is_empty());
    }

    #[test]
    fn h8_stage_mod_file_failure_rolls_back_prior_staged_file() {
        let dir = TempDirGuard::new("h8_stage_rollback");
        let mod_dir = TempDirGuard::new("h8_stage_mods");
        let vanilla_bytes = b"vanilla-cars-h8";
        let catalog = [MixFileSpec {
            relative_path: "Cars.mix",
            vanilla_sha256: Box::leak(sha256_hex(vanilla_bytes).into_boxed_str()),
        }];
        write_test_file(&dir.path().join("MIXFILES.LST"), b"Cars.mix\n");
        write_test_file(&dir.path().join("Cars.mix"), vanilla_bytes);

        let mod_v1 = mod_dir.path().join("cars_v1.mix");
        write_test_file(&mod_v1, b"mod-v1-bytes");
        stage_mod_file_with(
            dir.path(),
            "Cars.mix",
            &mod_v1.to_string_lossy(),
            &catalog,
            || Ok(false),
            hard_link_paths,
        )
        .expect("stage v1");

        let staged_file = dir
            .path()
            .join("_wrc4_launcher")
            .join("staging")
            .join("Cars.mix");
        let manifest_path = dir
            .path()
            .join("_wrc4_launcher")
            .join("staging_manifest.json");
        let prior_staged = fs::read(&staged_file).expect("read prior staged");
        let prior_manifest = fs::read(&manifest_path).expect("read prior manifest");

        let mod_v2 = mod_dir.path().join("cars_v2.mix");
        write_test_file(&mod_v2, b"mod-v2-bytes");
        let err = stage_mod_file_with(
            dir.path(),
            "Cars.mix",
            &mod_v2.to_string_lossy(),
            &catalog,
            || Ok(false),
            |_, _| Err(std::io::Error::from_raw_os_error(5)),
        )
        .expect_err("step 2 link failure must fail");
        assert_eq!(err.code, ErrorCode::StagingIoFailed);

        assert_eq!(
            fs::read(&staged_file).expect("staged restored"),
            prior_staged
        );
        assert_eq!(
            fs::read(&manifest_path).expect("manifest restored"),
            prior_manifest
        );
    }

    #[test]
    fn staging_txn_rollback_preserves_backup_when_restore_replace_fails() {
        let dir = TempDirGuard::new("txn_rollback_preserve_backup");
        let target = dir.path().join("Cars.mix");
        let orig_bytes = b"original-staged-bytes";
        write_test_file(&target, orig_bytes);

        let mut txn = StagingTxnRollback::new();
        txn.snapshot(&target).expect("snapshot existing target");
        let backup_path = match &txn.entries[0] {
            TxnPriorState::Present { backup, .. } => backup.path().to_path_buf(),
            TxnPriorState::Absent { .. } => panic!("expected Present entry"),
        };

        // Replace target file with a directory so atomic replace fails on rollback.
        fs::remove_file(&target).expect("remove target file");
        fs::create_dir(&target).expect("create blocking directory");
        drop(txn);

        assert!(
            backup_path.is_file(),
            "backup file must be preserved on disk when rollback replace fails"
        );
        assert_eq!(
            fs::read(&backup_path).expect("read preserved backup"),
            orig_bytes
        );
    }

    #[test]
    fn m14_oversized_manifest_and_mixfiles_lst_are_rejected() {
        let dir = TempDirGuard::new("m14_oversized");
        let big = vec![b' '; (1024 * 1024) + 16];
        write_test_file(&dir.path().join("MIXFILES.LST"), &big);
        let lst_err = get_staging_status_with(dir.path(), &VANILLA_MIX_FILES)
            .expect_err("oversized MIXFILES.LST must fail");
        assert_eq!(lst_err.code, ErrorCode::StagingIoFailed);

        write_test_file(&dir.path().join("MIXFILES.LST"), b"@Data.mix\n");
        let manifest_path = dir
            .path()
            .join("_wrc4_launcher")
            .join("staging_manifest.json");
        write_test_file(&manifest_path, &big);
        let man_err = get_staging_status_with(dir.path(), &VANILLA_MIX_FILES)
            .expect_err("oversized staging_manifest.json must fail");
        assert_eq!(man_err.code, ErrorCode::StagingIoFailed);
        assert!(
            man_err.message.contains("exceeds maximum"),
            "unexpected error: {}",
            man_err.message
        );
    }

    fn create_junction(link: &Path, target: &Path) {
        let status = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(link)
            .arg(target)
            .status()
            .expect("invoke mklink /J");
        assert!(status.success(), "mklink /J must succeed");
    }

    #[test]
    fn meta_junction_fails_without_creating_subdirs_in_external_target() {
        let dir = TempDirGuard::new("meta_junction");
        let outside = TempDirGuard::new("meta_junction_ext");
        let mod_dir = TempDirGuard::new("meta_junction_mods");

        let vanilla_bytes = b"vanilla-finland-junc";
        let catalog = [MixFileSpec {
            relative_path: r"Tracks\Finland.mix",
            vanilla_sha256: Box::leak(sha256_hex(vanilla_bytes).into_boxed_str()),
        }];
        write_test_file(&dir.path().join("MIXFILES.LST"), b"Tracks\\Finland.mix\n");
        write_test_file(
            &dir.path().join("Tracks").join("Finland.mix"),
            vanilla_bytes,
        );
        let mod_file = mod_dir.path().join("Finland.mix");
        write_test_file(&mod_file, b"mod-finland-bytes");

        let meta_dir = dir.path().join("_wrc4_launcher");
        fs::create_dir_all(&meta_dir).expect("create meta dir");

        let ext_backup = outside.path().join("backup_target");
        fs::create_dir_all(&ext_backup).expect("create ext backup");
        let backup_link = meta_dir.join("vanilla_backup");
        create_junction(&backup_link, &ext_backup);

        let backup_err = ensure_vanilla_backup_for_spec(dir.path(), catalog[0])
            .expect_err("junction vanilla_backup must fail");
        assert_eq!(backup_err.code, ErrorCode::StagingIoFailed);
        assert!(
            !ext_backup.join("Tracks").exists(),
            "must not create Tracks\\ inside external backup junction target"
        );
        fs::remove_dir(&backup_link).expect("remove backup junction");

        let ext_staging = outside.path().join("staging_target");
        fs::create_dir_all(&ext_staging).expect("create ext staging");
        let staging_link = meta_dir.join("staging");
        create_junction(&staging_link, &ext_staging);

        let stage_err = stage_mod_file_with(
            dir.path(),
            r"Tracks\Finland.mix",
            &mod_file.to_string_lossy(),
            &catalog,
            || Ok(false),
            hard_link_paths,
        )
        .expect_err("junction staging must fail");
        assert_eq!(stage_err.code, ErrorCode::StagingIoFailed);
        assert!(
            !ext_staging.join("Tracks").exists(),
            "must not create Tracks\\ inside external staging junction target"
        );
        fs::remove_dir(&staging_link).expect("remove staging junction");
    }

    #[test]
    fn intermediate_tracks_junction_is_rejected_for_nested_mix_path() {
        let dir = TempDirGuard::new("tracks_junction");
        let outside = TempDirGuard::new("tracks_junction_ext");
        let mod_dir = TempDirGuard::new("tracks_junction_mods");

        let vanilla_bytes = b"vanilla-tracks-junc";
        let catalog = [MixFileSpec {
            relative_path: r"Tracks\Finland.mix",
            vanilla_sha256: Box::leak(sha256_hex(vanilla_bytes).into_boxed_str()),
        }];
        write_test_file(&dir.path().join("MIXFILES.LST"), b"Tracks\\Finland.mix\n");
        let ext_tracks = outside.path().join("Tracks");
        write_test_file(&ext_tracks.join("Finland.mix"), vanilla_bytes);
        let tracks_link = dir.path().join("Tracks");
        create_junction(&tracks_link, &ext_tracks);

        let mod_file = mod_dir.path().join("Finland.mix");
        write_test_file(&mod_file, b"mod-tracks-bytes");

        let backup_err = ensure_vanilla_backup_for_spec(dir.path(), catalog[0])
            .expect_err("intermediate Tracks junction must fail backup");
        assert_eq!(backup_err.code, ErrorCode::StagingIoFailed);
        assert!(
            backup_err.message.contains("Reparse points"),
            "unexpected backup error: {}",
            backup_err.message
        );

        let stage_err = stage_mod_file_with(
            dir.path(),
            r"Tracks\Finland.mix",
            &mod_file.to_string_lossy(),
            &catalog,
            || Ok(false),
            hard_link_paths,
        )
        .expect_err("intermediate Tracks junction must fail staging");
        assert_eq!(stage_err.code, ErrorCode::StagingIoFailed);
        assert!(
            stage_err.message.contains("Reparse points"),
            "unexpected staging error: {}",
            stage_err.message
        );

        fs::remove_dir(&tracks_link).expect("remove tracks junction");
    }

    #[test]
    fn stage_data_mix_normalizes_legacy_motion_blur_without_bloom() {
        use crate::dto::{DataMixBaseSource, GameTweaksConfig};
        use crate::game_tweaks::{
            TWEAKS_MANIFEST_SCHEMA_VERSION, TweaksManifest, load_tweaks_manifest, tweaks_paths,
        };
        use crate::mix::bml::{BmlAttr, BmlDocument, BmlNode, parse_bml, serialize_bml};
        use crate::mix::{
            EFLAGS_DEFLATE, MixArchive, MixEntry, compress_raw_deflate, decompress_entry,
            parse_mix, serialize_mix,
        };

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

        fn build_data_mix(tag: &str) -> Vec<u8> {
            let rp_doc = BmlDocument {
                version: 0,
                root: elem(
                    "RenderPipeline",
                    vec![],
                    vec![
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
                        elem(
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
                                elem("RenderSectionName", vec![("Name", "MotionBlur")], vec![]),
                                elem("RenderSectionName", vec![("Name", "Bloom")], vec![]),
                            ],
                        ),
                        elem("Scene", vec![("Type", "PhotoMode")], vec![]),
                    ],
                ),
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
                for _ in 0..model_count {
                    children.push(elem(
                        "m_psModelParams",
                        vec![],
                        vec![elem(
                            "m_psParams",
                            vec![("m_fMovementPercentage", "0.2")],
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
                    ],
                    children,
                )
            };
            let cameras_doc = BmlDocument {
                version: 0,
                root: elem(
                    "CamerasRoot",
                    vec![],
                    vec![
                        make_cockpit_cam("COCKPIT_2012", 17),
                        make_cockpit_cam("COCKPIT_2012_NEAR", 15),
                    ],
                ),
            };
            let phys_doc = BmlDocument {
                version: 0,
                root: elem("Physics", vec![("Tag", tag)], vec![]),
            };
            serialize_mix(&MixArchive {
                version: 1,
                flags: 1,
                entries: vec![
                    make_entry(r"DATA\RENDERPIPELINE_GAMEWORLD.BML", rp_doc),
                    make_entry(r"DATA\RENDERTARGETCONFIGURATION.BML", rt_doc),
                    make_entry(r"DATA\CAMERAS\CAMERAS.BML", cameras_doc),
                    make_entry(r"DATA\PHYSICS\CARS.BML", phys_doc),
                ],
            })
            .expect("serialize synthetic Data.mix")
        }

        let dir = TempDirGuard::new("stage_legacy_mblur");
        let mod_dir = TempDirGuard::new("stage_legacy_mblur_mod");
        let vanilla_bytes = build_data_mix("vanilla");
        let vanilla_sha: &'static str = Box::leak(sha256_hex(&vanilla_bytes).into_boxed_str());
        let catalog = [MixFileSpec {
            relative_path: "Data.mix",
            vanilla_sha256: vanilla_sha,
        }];
        write_test_file(&dir.path().join("MIXFILES.LST"), b"@Data.mix\r\n");
        write_test_file(&dir.path().join("Data.mix"), &vanilla_bytes);

        let (_, _, tweaks_manifest_path) = tweaks_paths(dir.path());
        let legacy_manifest = TweaksManifest {
            schema_version: TWEAKS_MANIFEST_SCHEMA_VERSION,
            base_source: DataMixBaseSource::Vanilla,
            base_sha256: vanilla_sha.to_string(),
            composed_sha256: vanilla_sha.to_string(),
            deploy_mode: DeployMode::Hardlink,
            applied_tweaks: GameTweaksConfig {
                disable_motion_blur: true,
                disable_bloom: false,
                ..GameTweaksConfig::default()
            },
        };
        write_test_file(
            &tweaks_manifest_path,
            &serde_json::to_vec_pretty(&legacy_manifest).expect("serialize legacy manifest"),
        );

        let mod_path = mod_dir.path().join("Data.mix");
        write_test_file(&mod_path, &build_data_mix("mod"));

        stage_mod_file_with(
            dir.path(),
            "Data.mix",
            &mod_path.to_string_lossy(),
            &catalog,
            || Ok(false),
            hard_link_paths,
        )
        .expect("stage Data.mix with legacy manifest");

        let live_arch =
            parse_mix(&fs::read(dir.path().join("Data.mix")).expect("read live Data.mix"))
                .expect("parse live");
        let rp_entry = live_arch
            .entries
            .iter()
            .find(|e| {
                e.name
                    .eq_ignore_ascii_case(r"DATA\RENDERPIPELINE_GAMEWORLD.BML")
            })
            .expect("rp entry");
        let rp_doc = parse_bml(&decompress_entry(rp_entry).expect("decompress")).expect("bml");
        let race = rp_doc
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

        let updated_manifest = load_tweaks_manifest(dir.path())
            .expect("reload manifest")
            .expect("manifest exists");
        assert!(updated_manifest.applied_tweaks.disable_motion_blur);
        assert!(updated_manifest.applied_tweaks.disable_bloom);

        // Also verify restore_vanilla_file_with normalizes a legacy unnormalized manifest.
        write_test_file(
            &tweaks_manifest_path,
            &serde_json::to_vec_pretty(&legacy_manifest).expect("re-seed legacy manifest"),
        );
        restore_vanilla_file_with(dir.path(), "Data.mix", &catalog, || Ok(false))
            .expect("restore vanilla with legacy manifest");

        let restored_manifest = load_tweaks_manifest(dir.path())
            .expect("reload restored manifest")
            .expect("manifest exists");
        assert!(restored_manifest.applied_tweaks.disable_motion_blur);
        assert!(restored_manifest.applied_tweaks.disable_bloom);

        let restored_arch =
            parse_mix(&fs::read(dir.path().join("Data.mix")).expect("read restored Data.mix"))
                .expect("parse restored");
        let restored_rp_entry = restored_arch
            .entries
            .iter()
            .find(|e| {
                e.name
                    .eq_ignore_ascii_case(r"DATA\RENDERPIPELINE_GAMEWORLD.BML")
            })
            .expect("rp entry");
        let restored_rp_doc =
            parse_bml(&decompress_entry(restored_rp_entry).expect("decompress")).expect("bml");
        let restored_race = restored_rp_doc
            .root
            .children
            .iter()
            .find(|c| c.get_attr("Type") == Some("Race"))
            .expect("Race scene");
        let restored_names: Vec<&str> = restored_race
            .children
            .iter()
            .filter_map(|c| c.get_attr("Name"))
            .collect();
        assert!(!restored_names.contains(&"MotionBlur"));
        assert!(!restored_names.contains(&"Bloom"));

        // Staging an incompatible third-party Data.mix (missing CAMERAS.BML) while v0.4.0 tweaks are active aborts atomically.
        let v040_manifest = TweaksManifest {
            schema_version: TWEAKS_MANIFEST_SCHEMA_VERSION,
            base_source: DataMixBaseSource::Vanilla,
            base_sha256: vanilla_sha.to_string(),
            composed_sha256: vanilla_sha.to_string(),
            deploy_mode: DeployMode::Hardlink,
            applied_tweaks: GameTweaksConfig {
                cockpit_fov: crate::dto::CockpitFovPreset::Wide,
                reflections_quality: crate::dto::ReflectionsQualityPreset::Performance,
                disable_ground_grass: true,
                ..GameTweaksConfig::default()
            },
        };
        write_test_file(
            &tweaks_manifest_path,
            &serde_json::to_vec_pretty(&v040_manifest).expect("serialize v0.4.0 manifest"),
        );

        let mut incompatible_arch = parse_mix(&build_data_mix("incompat")).expect("parse");
        incompatible_arch
            .entries
            .retain(|e| !e.name.eq_ignore_ascii_case(r"DATA\CAMERAS\CAMERAS.BML"));
        let incompat_mod_path = mod_dir.path().join("incompat_data.mix");
        write_test_file(
            &incompat_mod_path,
            &serialize_mix(&incompatible_arch).expect("serialize incompat"),
        );
        let pre_abort_live = fs::read(dir.path().join("Data.mix")).expect("read pre-abort live");
        let abort_err = stage_mod_file_with(
            dir.path(),
            "Data.mix",
            &incompat_mod_path.to_string_lossy(),
            &catalog,
            || Ok(false),
            hard_link_paths,
        )
        .expect_err("incompatible third-party Data.mix must abort atomically");
        assert_eq!(abort_err.code, ErrorCode::MixPatchFailed);
        assert_eq!(
            fs::read(dir.path().join("Data.mix")).expect("live Data.mix unchanged after abort"),
            pre_abort_live
        );
    }
}
