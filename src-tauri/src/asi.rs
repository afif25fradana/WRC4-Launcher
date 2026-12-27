use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::Manager;

use crate::dto::{AsiInstallState, AsiStatus};
use crate::error::{ErrorCode, LauncherError};
use crate::settings;
use crate::win32_raii::{self, is_wrc4_process_running, write_bytes_atomic};

pub const LAUNCHER_META_DIR: &str = "_wrc4_launcher";
pub const ASI_MANIFEST_FILE: &str = "asi_manifest.json";
pub const ASI_MANIFEST_SCHEMA_VERSION: u32 = 1;
pub const VERSION_DLL_NAME: &str = "version.dll";
pub const UNKNOWN_VERSION_BACKUP_NAME: &str = "unknown_version.dll.bak";

const MAX_ASI_DLL_BYTES: u64 = 16 * 1024 * 1024;

#[cfg(feature = "embed-asi")]
pub const EMBEDDED_ASI_DLL: Option<&[u8]> = Some(include_bytes!(env!("WRC4_ASI_RESOLVED_PATH")));
#[cfg(not(feature = "embed-asi"))]
pub const EMBEDDED_ASI_DLL: Option<&[u8]> = None;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AsiManifest {
    schema_version: u32,
    deployed_sha256: String,
}

fn manifest_path(game_dir: &Path) -> PathBuf {
    game_dir.join(LAUNCHER_META_DIR).join(ASI_MANIFEST_FILE)
}

fn version_dll_path(game_dir: &Path) -> PathBuf {
    game_dir.join(VERSION_DLL_NAME)
}

fn unknown_backup_path(game_dir: &Path) -> PathBuf {
    game_dir
        .join(LAUNCHER_META_DIR)
        .join(UNKNOWN_VERSION_BACKUP_NAME)
}

pub fn validate_asi_pe32_17_exports(bytes: &[u8]) -> Result<(), LauncherError> {
    crate::pe32_validator::validate_pe32_17_exports(bytes)
        .map_err(|reason| LauncherError::new(ErrorCode::ArchiveInvalid, reason))
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(digest.len() * 2);
    for b in digest {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

fn file_sha256_bounded(path: &Path) -> Result<String, LauncherError> {
    let mut file = File::open(path).map_err(|err| {
        LauncherError::new(
            ErrorCode::Win32ApiError,
            "Failed to open version.dll for hashing",
        )
        .with_detail(err.to_string())
    })?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    let mut total: u64 = 0;
    loop {
        let n = file.read(&mut buf).map_err(|err| {
            LauncherError::new(
                ErrorCode::Win32ApiError,
                "Failed to read version.dll for hashing",
            )
            .with_detail(err.to_string())
        })?;
        if n == 0 {
            break;
        }
        total = total.checked_add(n as u64).ok_or_else(|| {
            LauncherError::new(
                ErrorCode::Win32ApiError,
                "version.dll size overflow during hashing",
            )
        })?;
        if total > MAX_ASI_DLL_BYTES {
            return Err(LauncherError::new(
                ErrorCode::Win32ApiError,
                "version.dll exceeds maximum supported size for hashing",
            ));
        }
        hasher.update(&buf[..n]);
    }
    let digest = hasher.finalize();
    let mut out = String::with_capacity(digest.len() * 2);
    for b in digest {
        out.push_str(&format!("{b:02x}"));
    }
    Ok(out)
}

fn reject_asi_reparse_points(game_dir: &Path) -> Result<(), LauncherError> {
    win32_raii::reject_reparse_point(&game_dir.join(LAUNCHER_META_DIR), ErrorCode::Win32ApiError)?;
    win32_raii::reject_reparse_point(&manifest_path(game_dir), ErrorCode::Win32ApiError)?;
    win32_raii::reject_reparse_point(&version_dll_path(game_dir), ErrorCode::Win32ApiError)?;
    win32_raii::reject_reparse_point(&unknown_backup_path(game_dir), ErrorCode::Win32ApiError)?;
    Ok(())
}

fn read_manifest(game_dir: &Path) -> Result<Option<AsiManifest>, LauncherError> {
    reject_asi_reparse_points(game_dir)?;
    let path = manifest_path(game_dir);
    match std::fs::metadata(&path) {
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(err) => {
            return Err(LauncherError::new(
                ErrorCode::ConfigParseFailed,
                "Failed to inspect asi_manifest.json",
            )
            .with_detail(err.to_string()));
        }
        Ok(_) => {}
    }
    let bytes = win32_raii::read_file_bounded(&path, 64 * 1024, ErrorCode::ConfigParseFailed)?;
    let raw = String::from_utf8(bytes).map_err(|err| {
        LauncherError::new(
            ErrorCode::ConfigParseFailed,
            "asi_manifest.json is not valid UTF-8",
        )
        .with_detail(err.to_string())
    })?;
    let parsed: AsiManifest = serde_json::from_str(&raw).map_err(|err| {
        LauncherError::new(
            ErrorCode::ConfigParseFailed,
            "Failed to parse asi_manifest.json",
        )
        .with_detail(err.to_string())
    })?;
    if parsed.schema_version != ASI_MANIFEST_SCHEMA_VERSION {
        return Err(LauncherError::new(
            ErrorCode::ConfigParseFailed,
            format!(
                "Unsupported asi_manifest.json schemaVersion: {}",
                parsed.schema_version
            ),
        ));
    }
    Ok(Some(parsed))
}

pub fn is_managed_asi_active(game_dir: &Path) -> Result<bool, LauncherError> {
    reject_asi_reparse_points(game_dir)?;
    let Some(manifest) = read_manifest(game_dir)? else {
        return Ok(false);
    };
    let dll = version_dll_path(game_dir);
    if !dll.is_file() {
        return Ok(false);
    }
    let actual = file_sha256_bounded(&dll)?;
    Ok(actual.eq_ignore_ascii_case(&manifest.deployed_sha256))
}

pub fn get_asi_status_at(
    game_dir: &Path,
    skip_stock_dialog: bool,
) -> Result<AsiStatus, LauncherError> {
    reject_asi_reparse_points(game_dir)?;
    let manifest = read_manifest(game_dir)?;
    let dll = version_dll_path(game_dir);
    let dll_exists = dll.is_file();

    let (state, deployed_sha256) = match manifest {
        Some(m) => {
            if !dll_exists {
                (AsiInstallState::ManifestWithoutDll, Some(m.deployed_sha256))
            } else if file_sha256_bounded(&dll)?.eq_ignore_ascii_case(&m.deployed_sha256) {
                (AsiInstallState::InstalledManaged, Some(m.deployed_sha256))
            } else {
                (
                    AsiInstallState::UnknownExternalVersionDll,
                    Some(m.deployed_sha256),
                )
            }
        }
        None => {
            if dll_exists {
                (AsiInstallState::UnknownExternalVersionDll, None)
            } else {
                (AsiInstallState::NotInstalled, None)
            }
        }
    };

    Ok(AsiStatus {
        state,
        embedded_available: EMBEDDED_ASI_DLL.is_some(),
        skip_stock_dialog,
        deployed_sha256,
        backup_exists: unknown_backup_path(game_dir).is_file(),
    })
}

fn probe_status_for_recovery(game_dir: &Path) -> Result<AsiInstallState, LauncherError> {
    match get_asi_status_at(game_dir, false) {
        Ok(status) => Ok(status.state),
        Err(err) if err.code == ErrorCode::ConfigParseFailed => {
            if version_dll_path(game_dir).is_file() {
                Ok(AsiInstallState::UnknownExternalVersionDll)
            } else {
                Ok(AsiInstallState::ManifestWithoutDll)
            }
        }
        Err(err) => Err(err),
    }
}

struct DeployRollbackGuard {
    dll_path: PathBuf,
    in_memory_backup: Option<Vec<u8>>,
    existed_before: bool,
    armed: bool,
}

impl DeployRollbackGuard {
    fn new(dll_path: PathBuf, in_memory_backup: Option<Vec<u8>>, existed_before: bool) -> Self {
        Self {
            dll_path,
            in_memory_backup,
            existed_before,
            armed: true,
        }
    }

    fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for DeployRollbackGuard {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        if let Some(bytes) = &self.in_memory_backup {
            if let Err(err) = write_bytes_atomic(&self.dll_path, bytes, ErrorCode::Win32ApiError) {
                eprintln!(
                    "Warning: ASI rollback failed to restore '{}': {err}",
                    self.dll_path.display()
                );
            }
            return;
        }
        if !self.existed_before
            && let Err(err) = win32_raii::remove_file_if_exists_clearing_readonly(
                &self.dll_path,
                ErrorCode::Win32ApiError,
            )
        {
            eprintln!(
                "Warning: ASI rollback failed to remove '{}': {err}",
                self.dll_path.display()
            );
        }
    }
}

pub fn deploy_asi_with_bytes<F>(
    game_dir: &Path,
    bytes: &[u8],
    replace_existing: bool,
    is_running: F,
) -> Result<AsiStatus, LauncherError>
where
    F: FnOnce() -> Result<bool, LauncherError>,
{
    if is_running()? {
        return Err(LauncherError::new(
            ErrorCode::GameRunning,
            "Close WRC 4 before installing or updating the ASI proxy",
        ));
    }

    validate_asi_pe32_17_exports(bytes)?;
    reject_asi_reparse_points(game_dir)?;

    let current_state = probe_status_for_recovery(game_dir)?;
    let dll_path = version_dll_path(game_dir);
    let existed_before = dll_path.is_file();
    let mut in_memory_backup = None;

    if current_state == AsiInstallState::UnknownExternalVersionDll {
        if !replace_existing {
            return Err(LauncherError::new(
                ErrorCode::AsiConflict,
                "An unrecognized version.dll already exists in the game folder",
            )
            .with_detail(dll_path.display().to_string()));
        }
        let existing_bytes =
            win32_raii::read_file_bounded(&dll_path, MAX_ASI_DLL_BYTES, ErrorCode::Win32ApiError)?;
        let bak_path = unknown_backup_path(game_dir);
        write_bytes_atomic(&bak_path, &existing_bytes, ErrorCode::ConfigWriteFailed)?;
        in_memory_backup = Some(existing_bytes);
    } else if current_state == AsiInstallState::InstalledManaged && existed_before {
        in_memory_backup = Some(win32_raii::read_file_bounded(
            &dll_path,
            MAX_ASI_DLL_BYTES,
            ErrorCode::Win32ApiError,
        )?);
    }

    write_bytes_atomic(&dll_path, bytes, ErrorCode::Win32ApiError)?;
    let mut rollback = DeployRollbackGuard::new(dll_path.clone(), in_memory_backup, existed_before);

    let manifest = AsiManifest {
        schema_version: ASI_MANIFEST_SCHEMA_VERSION,
        deployed_sha256: sha256_hex(bytes),
    };
    let manifest_json = serde_json::to_string_pretty(&manifest).map_err(|err| {
        LauncherError::new(
            ErrorCode::ConfigWriteFailed,
            "Failed to serialize asi_manifest.json",
        )
        .with_detail(err.to_string())
    })?;
    write_bytes_atomic(
        &manifest_path(game_dir),
        manifest_json.as_bytes(),
        ErrorCode::ConfigWriteFailed,
    )?;

    rollback.disarm();
    get_asi_status_at(game_dir, false)
}

pub fn remove_asi_proxy_at<F>(
    game_dir: &Path,
    confirm_unknown: bool,
    is_running: F,
) -> Result<AsiStatus, LauncherError>
where
    F: FnOnce() -> Result<bool, LauncherError>,
{
    if is_running()? {
        return Err(LauncherError::new(
            ErrorCode::GameRunning,
            "Close WRC 4 before removing version.dll",
        ));
    }

    reject_asi_reparse_points(game_dir)?;
    let current_state = probe_status_for_recovery(game_dir)?;
    let dll_path = version_dll_path(game_dir);

    if current_state == AsiInstallState::UnknownExternalVersionDll {
        if !confirm_unknown {
            return Err(LauncherError::new(
                ErrorCode::AsiConflict,
                "version.dll is not managed by WRC 4 Launcher; confirm before deleting it",
            )
            .with_detail(dll_path.display().to_string()));
        }
        let existing_bytes =
            win32_raii::read_file_bounded(&dll_path, MAX_ASI_DLL_BYTES, ErrorCode::Win32ApiError)?;
        write_bytes_atomic(
            &unknown_backup_path(game_dir),
            &existing_bytes,
            ErrorCode::ConfigWriteFailed,
        )?;
    }

    // Delete version.dll before asi_manifest.json so a locked/failed DLL removal never orphans an untracked DLL.
    win32_raii::remove_file_if_exists_clearing_readonly(&dll_path, ErrorCode::Win32ApiError)?;
    win32_raii::remove_file_if_exists_clearing_readonly(
        &manifest_path(game_dir),
        ErrorCode::ConfigWriteFailed,
    )?;

    get_asi_status_at(game_dir, false)
}

pub fn remove_asi_proxy_with_settings_at<F>(
    game_dir: &Path,
    settings_path: &Path,
    confirm_unknown: bool,
    is_running: F,
) -> Result<AsiStatus, LauncherError>
where
    F: FnOnce() -> Result<bool, LauncherError>,
{
    let status = remove_asi_proxy_at(game_dir, confirm_unknown, is_running)?;
    set_skip_stock_dialog_in(settings_path, false)?;
    Ok(status)
}

pub fn set_skip_stock_dialog_in(
    settings_path: &Path,
    enabled: bool,
) -> Result<bool, LauncherError> {
    let mut loaded = settings::load_or_recover_corrupt_from_path(settings_path)?;
    if loaded.skip_stock_dialog == enabled {
        return Ok(enabled);
    }
    loaded.skip_stock_dialog = enabled;
    settings::save_to_path(settings_path, &loaded)?;
    Ok(enabled)
}

fn get_asi_status_from_settings(
    game_dir: &Path,
    settings_path: &Path,
) -> Result<AsiStatus, LauncherError> {
    let loaded = settings::load_from_path(settings_path)?;
    get_asi_status_at(game_dir, loaded.skip_stock_dialog)
}

#[tauri::command]
pub async fn get_asi_status(app: tauri::AppHandle) -> Result<AsiStatus, LauncherError> {
    crate::run_blocking(move || {
        let state = app.state::<crate::AppState>();
        let game_dir = crate::require_pinned_game_dir(&state)?;
        let settings_path = settings::default_settings_path()?;
        get_asi_status_from_settings(&game_dir, &settings_path)
    })
    .await
}

#[tauri::command]
pub async fn deploy_asi_proxy(
    app: tauri::AppHandle,
    replace_existing: bool,
) -> Result<AsiStatus, LauncherError> {
    crate::run_blocking(move || {
        let bytes = EMBEDDED_ASI_DLL.ok_or_else(|| {
            LauncherError::new(
                ErrorCode::AsiUnavailable,
                "Embedded ASI proxy (wrc4_asi.dll) is not included in this build",
            )
        })?;
        let state = app.state::<crate::AppState>();
        let _op = state.try_begin_op()?;
        let game_dir = crate::require_pinned_game_dir(&state)?;
        let settings_path = settings::default_settings_path()?;
        let loaded = settings::load_from_path(&settings_path)?;
        let mut status =
            deploy_asi_with_bytes(&game_dir, bytes, replace_existing, is_wrc4_process_running)?;
        status.skip_stock_dialog = loaded.skip_stock_dialog;
        Ok(status)
    })
    .await
}

#[tauri::command]
pub async fn set_skip_stock_dialog(
    app: tauri::AppHandle,
    enabled: bool,
) -> Result<bool, LauncherError> {
    crate::run_blocking(move || {
        let state = app.state::<crate::AppState>();
        let _op = state.try_begin_op()?;
        let settings_path = settings::default_settings_path()?;
        let _settings_guard = state.lock_settings()?;
        set_skip_stock_dialog_in(&settings_path, enabled)
    })
    .await
}

#[tauri::command]
pub async fn remove_asi_proxy(
    app: tauri::AppHandle,
    confirm_unknown: bool,
) -> Result<AsiStatus, LauncherError> {
    crate::run_blocking(move || {
        let state = app.state::<crate::AppState>();
        let _op = state.try_begin_op()?;
        let game_dir = crate::require_pinned_game_dir(&state)?;
        let settings_path = settings::default_settings_path()?;
        let _settings_guard = state.lock_settings()?;
        remove_asi_proxy_with_settings_at(
            &game_dir,
            &settings_path,
            confirm_unknown,
            is_wrc4_process_running,
        )
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn unique_temp_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let dir =
            std::env::temp_dir().join(format!("wrc4_asi_{label}_{}_{nanos}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    fn build_synthetic_pe32_with_named_exports(
        machine: u16,
        opt_magic: u16,
        characteristics: u16,
        names: &[&str],
    ) -> Vec<u8> {
        let export_rva = 0x200usize;
        let names_table_rva = export_rva + 0x28;
        let strings_start = names_table_rva + names.len() * 4;
        let strings_len: usize = names.iter().map(|s| s.len() + 1).sum();
        let sec_raw_size = (strings_start + strings_len - export_rva).max(0x100);
        let mut buf = vec![0u8; export_rva + sec_raw_size];
        buf[0..2].copy_from_slice(&0x5A4Du16.to_le_bytes());
        buf[0x3C..0x40].copy_from_slice(&0x80u32.to_le_bytes());
        let pe = 0x80usize;
        buf[pe..pe + 4].copy_from_slice(b"PE\0\0");
        buf[pe + 4..pe + 6].copy_from_slice(&machine.to_le_bytes());
        buf[pe + 6..pe + 8].copy_from_slice(&1u16.to_le_bytes());
        buf[pe + 20..pe + 22].copy_from_slice(&0xE0u16.to_le_bytes());
        buf[pe + 22..pe + 24].copy_from_slice(&characteristics.to_le_bytes());
        let opt = pe + 24;
        buf[opt..opt + 2].copy_from_slice(&opt_magic.to_le_bytes());
        buf[opt + 92..opt + 96].copy_from_slice(&16u32.to_le_bytes());
        buf[opt + 96..opt + 100].copy_from_slice(&(export_rva as u32).to_le_bytes());
        buf[opt + 100..opt + 104].copy_from_slice(&0x28u32.to_le_bytes());
        let sec = opt + 0xE0;
        buf[sec..sec + 5].copy_from_slice(b".text");
        buf[sec + 8..sec + 12].copy_from_slice(&(sec_raw_size as u32).to_le_bytes());
        buf[sec + 12..sec + 16].copy_from_slice(&(export_rva as u32).to_le_bytes());
        buf[sec + 16..sec + 20].copy_from_slice(&(sec_raw_size as u32).to_le_bytes());
        buf[sec + 20..sec + 24].copy_from_slice(&(export_rva as u32).to_le_bytes());
        let count = names.len() as u32;
        buf[export_rva + 20..export_rva + 24].copy_from_slice(&count.to_le_bytes());
        buf[export_rva + 24..export_rva + 28].copy_from_slice(&count.to_le_bytes());
        buf[export_rva + 32..export_rva + 36]
            .copy_from_slice(&(names_table_rva as u32).to_le_bytes());
        let mut cursor = strings_start;
        for (idx, name) in names.iter().enumerate() {
            let entry = names_table_rva + idx * 4;
            buf[entry..entry + 4].copy_from_slice(&(cursor as u32).to_le_bytes());
            buf[cursor..cursor + name.len()].copy_from_slice(name.as_bytes());
            buf[cursor + name.len()] = 0;
            cursor += name.len() + 1;
        }
        buf
    }

    fn build_synthetic_pe32_with_exports(
        machine: u16,
        opt_magic: u16,
        export_count: u32,
    ) -> Vec<u8> {
        let count =
            (export_count as usize).min(crate::pe32_validator::REQUIRED_VERSION_EXPORTS.len());
        let mut buf = build_synthetic_pe32_with_named_exports(
            machine,
            opt_magic,
            0x2000,
            &crate::pe32_validator::REQUIRED_VERSION_EXPORTS[..count],
        );
        buf[0x200 + 20..0x200 + 24].copy_from_slice(&export_count.to_le_bytes());
        buf[0x200 + 24..0x200 + 28].copy_from_slice(&export_count.to_le_bytes());
        buf
    }

    #[test]
    fn pe32_validator_accepts_17_exports_and_rejects_invalid_machine_or_count() {
        let valid = build_synthetic_pe32_with_exports(0x014C, 0x010B, 17);
        validate_asi_pe32_17_exports(&valid).expect("valid PE32 with 17 exports");

        let wrong_arch = build_synthetic_pe32_with_exports(0x8664, 0x020B, 17);
        assert_eq!(
            validate_asi_pe32_17_exports(&wrong_arch)
                .expect_err("x64 must fail")
                .code,
            ErrorCode::ArchiveInvalid
        );

        let wrong_count = build_synthetic_pe32_with_exports(0x014C, 0x010B, 15);
        assert_eq!(
            validate_asi_pe32_17_exports(&wrong_count)
                .expect_err("15 exports must fail")
                .code,
            ErrorCode::ArchiveInvalid
        );

        assert_eq!(
            validate_asi_pe32_17_exports(b"not a pe")
                .expect_err("garbage must fail")
                .code,
            ErrorCode::ArchiveInvalid
        );
    }

    #[test]
    fn get_asi_status_leaves_corrupt_settings_untouched() {
        let dir = unique_temp_dir("readonly_probe");
        let settings_path = dir.join("settings.json");
        std::fs::write(&settings_path, "{corrupt json").expect("write corrupt");

        let err = get_asi_status_from_settings(&dir, &settings_path)
            .expect_err("read-only probe must fail on corrupt settings without quarantining");
        assert_eq!(err.code, ErrorCode::ConfigParseFailed);
        assert!(settings_path.is_file());
        assert!(!dir.join("settings.json.corrupt").exists());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn deploy_status_conflict_backup_and_remove_lifecycle() {
        let dir = unique_temp_dir("lifecycle");
        let valid_dll = build_synthetic_pe32_with_exports(0x014C, 0x010B, 17);

        let initial = get_asi_status_at(&dir, false).expect("initial status");
        assert_eq!(initial.state, AsiInstallState::NotInstalled);
        assert!(!is_managed_asi_active(&dir).expect("active check"));

        let running_err = deploy_asi_with_bytes(&dir, &valid_dll, false, || Ok(true))
            .expect_err("running game must block deploy");
        assert_eq!(running_err.code, ErrorCode::GameRunning);

        let deployed = deploy_asi_with_bytes(&dir, &valid_dll, false, || Ok(false))
            .expect("deploy into clean dir");
        assert_eq!(deployed.state, AsiInstallState::InstalledManaged);
        assert!(dir.join(VERSION_DLL_NAME).is_file());
        assert!(
            dir.join(LAUNCHER_META_DIR)
                .join(ASI_MANIFEST_FILE)
                .is_file()
        );
        assert!(is_managed_asi_active(&dir).expect("active check"));

        let rem_running = remove_asi_proxy_at(&dir, false, || Ok(true))
            .expect_err("running game must block remove");
        assert_eq!(rem_running.code, ErrorCode::GameRunning);

        let removed = remove_asi_proxy_at(&dir, false, || Ok(false)).expect("remove managed");
        assert_eq!(removed.state, AsiInstallState::NotInstalled);
        assert!(!dir.join(VERSION_DLL_NAME).exists());
        assert!(!dir.join(LAUNCHER_META_DIR).join(ASI_MANIFEST_FILE).exists());
        assert!(!is_managed_asi_active(&dir).expect("active check"));

        let foreign_bytes = b"foreign-version-dll";
        std::fs::write(dir.join(VERSION_DLL_NAME), foreign_bytes).expect("write foreign");
        let foreign_status = get_asi_status_at(&dir, false).expect("foreign status");
        assert_eq!(
            foreign_status.state,
            AsiInstallState::UnknownExternalVersionDll
        );

        let conflict_err = deploy_asi_with_bytes(&dir, &valid_dll, false, || Ok(false))
            .expect_err("foreign dll without replace_existing must conflict");
        assert_eq!(conflict_err.code, ErrorCode::AsiConflict);

        let rem_conflict = remove_asi_proxy_at(&dir, false, || Ok(false))
            .expect_err("foreign dll remove without confirm must conflict");
        assert_eq!(rem_conflict.code, ErrorCode::AsiConflict);

        let replaced = deploy_asi_with_bytes(&dir, &valid_dll, true, || Ok(false))
            .expect("replace foreign dll");
        assert_eq!(replaced.state, AsiInstallState::InstalledManaged);
        assert!(replaced.backup_exists);
        let bak_bytes = std::fs::read(
            dir.join(LAUNCHER_META_DIR)
                .join(UNKNOWN_VERSION_BACKUP_NAME),
        )
        .expect("read backup");
        assert_eq!(bak_bytes, foreign_bytes);

        std::fs::remove_file(dir.join(VERSION_DLL_NAME)).expect("delete version.dll");
        let orphan = get_asi_status_at(&dir, false).expect("orphan status");
        assert_eq!(orphan.state, AsiInstallState::ManifestWithoutDll);
        assert!(!is_managed_asi_active(&dir).expect("active check"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn remove_unknown_external_version_dll_backs_up_before_deleting() {
        let dir = unique_temp_dir("remove-unknown-bak");
        let foreign_bytes = b"foreign-version-dll-to-remove";
        std::fs::write(dir.join(VERSION_DLL_NAME), foreign_bytes).expect("write foreign");

        let removed =
            remove_asi_proxy_at(&dir, true, || Ok(false)).expect("remove confirmed foreign dll");
        assert_eq!(removed.state, AsiInstallState::NotInstalled);
        assert!(removed.backup_exists);
        assert!(!dir.join(VERSION_DLL_NAME).exists());

        let bak_bytes = std::fs::read(
            dir.join(LAUNCHER_META_DIR)
                .join(UNKNOWN_VERSION_BACKUP_NAME),
        )
        .expect("read backup");
        assert_eq!(bak_bytes, foreign_bytes);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn deploy_rollback_guard_restores_backup_or_deletes_new_dll_on_drop() {
        let dir = unique_temp_dir("rollback");
        let dll = dir.join(VERSION_DLL_NAME);
        let bak = dir
            .join(LAUNCHER_META_DIR)
            .join(UNKNOWN_VERSION_BACKUP_NAME);
        std::fs::create_dir_all(dir.join(LAUNCHER_META_DIR)).expect("mkdir");

        // Case 1: new DLL without prior file -> removed on drop
        std::fs::write(&dll, b"new").expect("write new");
        {
            let _guard = DeployRollbackGuard::new(dll.clone(), None, false);
        }
        assert!(!dll.exists());

        // Case 2: replaced prior DLL with in-memory backup -> restored from memory on drop
        std::fs::write(&bak, b"original-foreign").expect("write bak");
        std::fs::write(&dll, b"overwritten").expect("write overwritten");
        {
            let _guard =
                DeployRollbackGuard::new(dll.clone(), Some(b"original-foreign".to_vec()), true);
        }
        assert_eq!(
            std::fs::read(&dll).expect("read restored"),
            b"original-foreign"
        );

        // Case 3: managed reinstall with in-memory backup -> restores without touching unknown_version.dll.bak
        let _ = std::fs::remove_file(&bak);
        std::fs::write(&dll, b"overwritten-managed").expect("write overwritten managed");
        {
            let _guard =
                DeployRollbackGuard::new(dll.clone(), Some(b"original-managed".to_vec()), true);
        }
        assert_eq!(
            std::fs::read(&dll).expect("read restored managed"),
            b"original-managed"
        );
        assert!(!bak.exists());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn set_skip_stock_dialog_persists_in_settings() {
        let dir = unique_temp_dir("settings");
        let settings_path = dir.join("settings.json");

        assert!(set_skip_stock_dialog_in(&settings_path, true).expect("enable"));
        let loaded = crate::settings::load_from_path(&settings_path).expect("load");
        assert!(loaded.skip_stock_dialog);

        assert!(!set_skip_stock_dialog_in(&settings_path, false).expect("disable"));
        let loaded2 = crate::settings::load_from_path(&settings_path).expect("load2");
        assert!(!loaded2.skip_stock_dialog);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn remove_asi_proxy_resets_skip_stock_dialog_in_settings() {
        let dir = unique_temp_dir("remove_resets_skip");
        let settings_path = dir.join("settings.json");
        let valid_dll = build_synthetic_pe32_with_exports(0x014C, 0x010B, 17);

        deploy_asi_with_bytes(&dir, &valid_dll, false, || Ok(false)).expect("deploy");
        assert!(set_skip_stock_dialog_in(&settings_path, true).expect("enable skip"));

        let err = remove_asi_proxy_with_settings_at(&dir, &settings_path, false, || Ok(true))
            .expect_err("running game must fail");
        assert_eq!(err.code, ErrorCode::GameRunning);
        assert!(
            crate::settings::load_from_path(&settings_path)
                .expect("load after failed remove")
                .skip_stock_dialog
        );

        let status = remove_asi_proxy_with_settings_at(&dir, &settings_path, false, || Ok(false))
            .expect("remove managed");
        assert_eq!(status.state, AsiInstallState::NotInstalled);
        assert!(!status.skip_stock_dialog);
        assert!(
            !crate::settings::load_from_path(&settings_path)
                .expect("load after remove")
                .skip_stock_dialog
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(feature = "embed-asi")]
    #[test]
    fn embedded_asi_dll_is_present_and_valid_pe32_17_exports() {
        let bytes =
            EMBEDDED_ASI_DLL.expect("EMBEDDED_ASI_DLL must be Some when embed-asi is enabled");
        validate_asi_pe32_17_exports(bytes)
            .expect("embedded wrc4_asi.dll must pass PE32 + 17 exports");
    }

    #[test]
    fn corrupt_manifest_surfaces_error_in_status_but_allows_deploy_and_remove_recovery() {
        let dir = unique_temp_dir("corrupt_manifest");
        std::fs::create_dir_all(dir.join(LAUNCHER_META_DIR)).expect("mkdir");
        std::fs::write(manifest_path(&dir), b"{corrupt json").expect("write corrupt manifest");

        // 1. get_asi_status_at and is_managed_asi_active must fail loud with ConfigParseFailed
        let status_err =
            get_asi_status_at(&dir, false).expect_err("corrupt manifest must error in status");
        assert_eq!(status_err.code, ErrorCode::ConfigParseFailed);
        let active_err =
            is_managed_asi_active(&dir).expect_err("corrupt manifest must error in active check");
        assert_eq!(active_err.code, ErrorCode::ConfigParseFailed);

        // 2. remove_asi_proxy_at without version.dll recovers by removing corrupt manifest
        let removed = remove_asi_proxy_at(&dir, false, || Ok(false))
            .expect("remove must recover from corrupt manifest without dll");
        assert_eq!(removed.state, AsiInstallState::NotInstalled);
        assert!(!manifest_path(&dir).exists());

        // 3. deploy_asi_with_bytes without version.dll recovers from corrupt manifest
        std::fs::create_dir_all(dir.join(LAUNCHER_META_DIR)).expect("mkdir");
        std::fs::write(manifest_path(&dir), b"{corrupt json").expect("write corrupt manifest");
        let valid_dll = build_synthetic_pe32_with_exports(0x014C, 0x010B, 17);
        let deployed = deploy_asi_with_bytes(&dir, &valid_dll, false, || Ok(false))
            .expect("deploy must recover from corrupt manifest without dll");
        assert_eq!(deployed.state, AsiInstallState::InstalledManaged);

        // 4. Corrupt manifest WITH existing version.dll is treated as UnknownExternalVersionDll
        std::fs::write(manifest_path(&dir), b"{corrupt json").expect("write corrupt manifest");
        let conflict_deploy = deploy_asi_with_bytes(&dir, &valid_dll, false, || Ok(false))
            .expect_err("must require confirmation when dll exists with corrupt manifest");
        assert_eq!(conflict_deploy.code, ErrorCode::AsiConflict);

        let conflict_remove = remove_asi_proxy_at(&dir, false, || Ok(false))
            .expect_err("must require confirmation to remove dll with corrupt manifest");
        assert_eq!(conflict_remove.code, ErrorCode::AsiConflict);

        let confirmed_remove = remove_asi_proxy_at(&dir, true, || Ok(false))
            .expect("confirmed remove must back up dll and clear corrupt manifest");
        assert_eq!(confirmed_remove.state, AsiInstallState::NotInstalled);
        assert!(confirmed_remove.backup_exists);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn managed_reinstall_does_not_create_unknown_backup_file() {
        let dir = unique_temp_dir("managed_reinstall");
        let valid_dll = build_synthetic_pe32_with_exports(0x014C, 0x010B, 17);
        let first = deploy_asi_with_bytes(&dir, &valid_dll, false, || Ok(false)).expect("first");
        assert_eq!(first.state, AsiInstallState::InstalledManaged);
        assert!(!first.backup_exists);

        let second =
            deploy_asi_with_bytes(&dir, &valid_dll, false, || Ok(false)).expect("reinstall");
        assert_eq!(second.state, AsiInstallState::InstalledManaged);
        assert!(!second.backup_exists);
        assert!(!unknown_backup_path(&dir).exists());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn set_skip_stock_dialog_short_circuits_when_unchanged() {
        let dir = unique_temp_dir("skip_dialog_noop");
        let settings_path = dir.join("settings.json");
        assert!(!set_skip_stock_dialog_in(&settings_path, false).expect("noop false"));
        assert!(
            !settings_path.exists(),
            "settings.json must not be created when skip_stock_dialog is already false"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn pe32_validator_rejects_wrong_export_names_and_overflow_bounds() {
        let mut fake_names = crate::pe32_validator::REQUIRED_VERSION_EXPORTS;
        fake_names[16] = "WrongExportName";
        let fake_exports =
            build_synthetic_pe32_with_named_exports(0x014C, 0x010B, 0x2000, &fake_names);
        assert_eq!(
            validate_asi_pe32_17_exports(&fake_exports)
                .expect_err("PE32 without exact 17 version.dll export names must fail")
                .code,
            ErrorCode::ArchiveInvalid
        );

        let non_dll = build_synthetic_pe32_with_named_exports(
            0x014C,
            0x010B,
            0x0000,
            &crate::pe32_validator::REQUIRED_VERSION_EXPORTS,
        );
        assert_eq!(
            validate_asi_pe32_17_exports(&non_dll)
                .expect_err("PE32 without IMAGE_FILE_DLL must fail")
                .code,
            ErrorCode::ArchiveInvalid
        );

        let mut huge_names = build_synthetic_pe32_with_exports(0x014C, 0x010B, 0x4000_0000);
        huge_names[0x200 + 32..0x200 + 36].copy_from_slice(&0x240u32.to_le_bytes());
        assert_eq!(
            validate_asi_pe32_17_exports(&huge_names)
                .expect_err("num_names = 0x4000_0000 must fail without allocation")
                .code,
            ErrorCode::ArchiveInvalid
        );

        let mut raw_ptr_overflow = build_synthetic_pe32_with_exports(0x014C, 0x010B, 17);
        let sec = 0x80 + 24 + 0xE0;
        raw_ptr_overflow[sec + 12..sec + 16].copy_from_slice(&0x100u32.to_le_bytes());
        raw_ptr_overflow[sec + 20..sec + 24].copy_from_slice(&0xFFFF_FFF0u32.to_le_bytes());
        assert_eq!(
            validate_asi_pe32_17_exports(&raw_ptr_overflow)
                .expect_err("raw_ptr + delta overflow must fail cleanly")
                .code,
            ErrorCode::ArchiveInvalid
        );
    }

    #[test]
    fn deploy_rollback_guard_ignores_removed_or_altered_backup_file() {
        let dir = unique_temp_dir("rollback_mem_only");
        let dll = dir.join(VERSION_DLL_NAME);
        let bak = dir
            .join(LAUNCHER_META_DIR)
            .join(UNKNOWN_VERSION_BACKUP_NAME);
        std::fs::create_dir_all(dir.join(LAUNCHER_META_DIR)).expect("mkdir");
        std::fs::write(&bak, b"original-foreign").expect("write bak");
        std::fs::write(&dll, b"overwritten").expect("write overwritten");
        {
            let _guard =
                DeployRollbackGuard::new(dll.clone(), Some(b"original-foreign".to_vec()), true);
            std::fs::write(&bak, b"tampered-on-disk").expect("tamper bak");
        }
        assert_eq!(
            std::fs::read(&dll).expect("read restored"),
            b"original-foreign"
        );
        std::fs::remove_file(&bak).expect("remove bak");
        std::fs::write(&dll, b"overwritten-2").expect("write overwritten 2");
        {
            let _guard =
                DeployRollbackGuard::new(dll.clone(), Some(b"original-foreign".to_vec()), true);
        }
        assert_eq!(
            std::fs::read(&dll).expect("read restored after remove"),
            b"original-foreign"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn asi_status_rejects_reparse_point_meta_dir() {
        let root = unique_temp_dir("asi_reparse");
        let game_dir = root.join("game");
        let outside = root.join("outside");
        std::fs::create_dir_all(&game_dir).expect("mkdir game");
        std::fs::create_dir_all(&outside).expect("mkdir outside");
        let link = game_dir.join(LAUNCHER_META_DIR);
        let status = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(&link)
            .arg(&outside)
            .status()
            .expect("invoke mklink /J");
        assert!(status.success(), "mklink /J must succeed");

        let err = get_asi_status_at(&game_dir, false)
            .expect_err("junction _wrc4_launcher must be rejected");
        assert_eq!(err.code, ErrorCode::Win32ApiError);

        let _ = std::fs::remove_dir(&link);
        let _ = std::fs::remove_dir_all(&root);
    }
}
