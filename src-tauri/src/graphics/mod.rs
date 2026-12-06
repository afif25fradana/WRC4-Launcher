pub mod catalog;
pub mod download;
pub mod vulkan;

use std::ffi::OsStr;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};

use crate::dto::{
    ActiveWrapper, DxvkSettings, DxvkVersionId, GraphicsPipelineLibraryMode, GraphicsStatus,
};
use crate::error::{ErrorCode, LauncherError};
use crate::win32_raii::{TempFileGuard, replace_file_atomic_with_code};
use crate::{
    AppState, canonicalize_local_path, reject_unc_path, settings, strip_verbatim_drive_prefix,
};

pub const WRAPPER_MANIFEST_SCHEMA_VERSION: u32 = 1;
const LAUNCHER_META_DIR: &str = "_wrc4_launcher";
const WRAPPER_MANIFEST_FILE: &str = "wrapper_manifest.json";
const UNKNOWN_D3D9_BACKUP_FILE: &str = "unknown_d3d9.dll.bak";

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WrapperKind {
    Dxvk,
    DgVoodoo2,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WrapperManifest {
    pub schema_version: u32,
    pub wrapper_kind: WrapperKind,
    pub dxvk_version: Option<DxvkVersionId>,
    pub d3d9_sha256: String,
    pub has_dxvk_conf: bool,
    pub has_dgvoodoo_conf: bool,
}

fn require_pinned_game_dir(state: &AppState) -> Result<PathBuf, LauncherError> {
    state.snapshot()?.game_dir.ok_or_else(|| {
        LauncherError::new(
            ErrorCode::GameNotFound,
            "Game directory is not pinned; detect or set game directory first",
        )
    })
}

fn validate_absolute_local_file(raw: &str) -> Result<PathBuf, LauncherError> {
    if raw.trim().is_empty() || raw.chars().any(char::is_control) {
        return Err(LauncherError::new(
            ErrorCode::InvalidGameDir,
            "File path must not be empty or contain control characters",
        ));
    }
    let candidate = Path::new(raw);
    reject_unc_path(candidate)?;
    if !candidate.is_absolute() {
        return Err(LauncherError::new(
            ErrorCode::InvalidGameDir,
            "File path must be an absolute local path",
        )
        .with_detail(raw.to_string()));
    }
    let canonical = canonicalize_local_path(raw)?;
    let normalized = strip_verbatim_drive_prefix(&canonical);
    if !normalized.is_file() {
        return Err(LauncherError::new(
            ErrorCode::InvalidGameDir,
            "Path does not point to an existing file",
        )
        .with_detail(normalized.display().to_string()));
    }
    Ok(normalized)
}

fn write_bytes_atomic(
    target: &Path,
    bytes: &[u8],
    error_code: ErrorCode,
) -> Result<(), LauncherError> {
    let parent = target
        .parent()
        .ok_or_else(|| LauncherError::new(error_code, "Target path has no parent directory"))?;
    std::fs::create_dir_all(parent).map_err(|err| {
        LauncherError::new(error_code, "Failed to create target directory")
            .with_detail(err.to_string())
    })?;

    let seq = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let file_name = target
        .file_name()
        .and_then(OsStr::to_str)
        .unwrap_or("file.tmp");
    let tmp_path = parent.join(format!("{file_name}.tmp.{}.{seq}", std::process::id()));
    let mut guard = TempFileGuard::new(tmp_path.clone());

    let write_res = (|| -> Result<(), std::io::Error> {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp_path)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        Ok(())
    })();

    if let Err(err) = write_res {
        return Err(
            LauncherError::new(error_code, "Failed to write temporary file")
                .with_detail(format!("{}: {err}", tmp_path.display())),
        );
    }

    replace_file_atomic_with_code(target, &tmp_path, error_code)?;
    guard.disarm();
    Ok(())
}

pub fn validate_dxvk_settings(settings: &DxvkSettings) -> Result<(), LauncherError> {
    if settings.max_frame_rate != 0 && !(30..=240).contains(&settings.max_frame_rate) {
        return Err(LauncherError::new(
            ErrorCode::ConfigWriteFailed,
            "maxFrameRate must be 0 (uncapped) or between 30 and 240",
        ));
    }
    if !matches!(settings.present_interval, -1..=2) {
        return Err(LauncherError::new(
            ErrorCode::ConfigWriteFailed,
            "presentInterval must be -1, 0, 1, or 2",
        ));
    }
    Ok(())
}

pub fn render_dxvk_conf(settings: &DxvkSettings) -> Result<String, LauncherError> {
    validate_dxvk_settings(settings)?;
    let dpi_aware = if settings.dpi_aware { "True" } else { "False" };
    let allow_fse = if settings.allow_fse { "True" } else { "False" };
    let gpl = match settings.enable_graphics_pipeline_library {
        GraphicsPipelineLibraryMode::Auto => "Auto",
        GraphicsPipelineLibraryMode::True => "True",
        GraphicsPipelineLibraryMode::False => "False",
    };

    Ok(format!(
        "d3d9.maxFrameRate = {}\r\nd3d9.presentInterval = {}\r\nd3d9.dpiAware = {dpi_aware}\r\ndxvk.allowFse = {allow_fse}\r\ndxvk.enableGraphicsPipelineLibrary = {gpl}\r\n",
        settings.max_frame_rate, settings.present_interval
    ))
}

fn parse_dxvk_conf(raw: &str) -> DxvkSettings {
    let mut cfg = DxvkSettings::default();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with(';') {
            continue;
        }
        let Some((k, v)) = trimmed.split_once('=') else {
            continue;
        };
        let key = k.trim();
        let val = v.trim();
        match key {
            "d3d9.maxFrameRate" => {
                if let Ok(parsed) = val.parse::<u32>() {
                    cfg.max_frame_rate = parsed;
                }
            }
            "d3d9.presentInterval" => {
                if let Ok(parsed) = val.parse::<i32>() {
                    cfg.present_interval = parsed;
                }
            }
            "d3d9.dpiAware" => {
                if val.eq_ignore_ascii_case("true") {
                    cfg.dpi_aware = true;
                } else if val.eq_ignore_ascii_case("false") {
                    cfg.dpi_aware = false;
                }
            }
            "dxvk.allowFse" => {
                if val.eq_ignore_ascii_case("true") {
                    cfg.allow_fse = true;
                } else if val.eq_ignore_ascii_case("false") {
                    cfg.allow_fse = false;
                }
            }
            "dxvk.enableGraphicsPipelineLibrary" => {
                if val.eq_ignore_ascii_case("auto") {
                    cfg.enable_graphics_pipeline_library = GraphicsPipelineLibraryMode::Auto;
                } else if val.eq_ignore_ascii_case("true") {
                    cfg.enable_graphics_pipeline_library = GraphicsPipelineLibraryMode::True;
                } else if val.eq_ignore_ascii_case("false") {
                    cfg.enable_graphics_pipeline_library = GraphicsPipelineLibraryMode::False;
                }
            }
            _ => {}
        }
    }
    cfg
}

pub fn validate_pe32_i386(bytes: &[u8]) -> Result<(), LauncherError> {
    if bytes.len() < 0x40 || &bytes[0..2] != b"MZ" {
        return Err(LauncherError::new(
            ErrorCode::ArchiveInvalid,
            "Selected DLL is not a valid PE executable (missing MZ header)",
        ));
    }

    let e_lfanew =
        u32::from_le_bytes([bytes[0x3C], bytes[0x3D], bytes[0x3E], bytes[0x3F]]) as usize;
    if e_lfanew < 0x40 || e_lfanew.checked_add(24).is_none_or(|end| end > bytes.len()) {
        return Err(LauncherError::new(
            ErrorCode::ArchiveInvalid,
            "Selected DLL has an invalid PE header offset",
        ));
    }

    if &bytes[e_lfanew..e_lfanew + 4] != b"PE\0\0" {
        return Err(LauncherError::new(
            ErrorCode::ArchiveInvalid,
            "Selected DLL is missing PE signature",
        ));
    }

    let machine = u16::from_le_bytes([bytes[e_lfanew + 4], bytes[e_lfanew + 5]]);
    if machine != 0x014C {
        return Err(LauncherError::new(
            ErrorCode::ArchiveInvalid,
            format!(
                "Selected DLL must be 32-bit x86 (IMAGE_FILE_MACHINE_I386), got 0x{machine:04X}"
            ),
        ));
    }

    let opt_size = u16::from_le_bytes([bytes[e_lfanew + 20], bytes[e_lfanew + 21]]) as usize;
    if opt_size < 2
        || !e_lfanew
            .checked_add(26)
            .is_some_and(|end| end <= bytes.len())
    {
        return Err(LauncherError::new(
            ErrorCode::ArchiveInvalid,
            "Selected DLL has a missing or truncated PE optional header",
        ));
    }
    let opt_magic = u16::from_le_bytes([bytes[e_lfanew + 24], bytes[e_lfanew + 25]]);
    if opt_magic != 0x010B {
        return Err(LauncherError::new(
            ErrorCode::ArchiveInvalid,
            format!("Selected DLL optional header must be PE32 (0x010B), got 0x{opt_magic:04X}"),
        ));
    }

    Ok(())
}

fn manifest_path(game_dir: &Path) -> PathBuf {
    game_dir.join(LAUNCHER_META_DIR).join(WRAPPER_MANIFEST_FILE)
}

fn read_manifest(game_dir: &Path) -> Option<WrapperManifest> {
    let raw = std::fs::read_to_string(manifest_path(game_dir)).ok()?;
    let parsed: WrapperManifest = serde_json::from_str(&raw).ok()?;
    if parsed.schema_version != WRAPPER_MANIFEST_SCHEMA_VERSION {
        return None;
    }
    Some(parsed)
}

fn write_manifest(game_dir: &Path, manifest: &WrapperManifest) -> Result<(), LauncherError> {
    let json = serde_json::to_string_pretty(manifest).map_err(|err| {
        LauncherError::new(
            ErrorCode::ConfigWriteFailed,
            "Failed to serialize wrapper_manifest.json",
        )
        .with_detail(err.to_string())
    })?;
    write_bytes_atomic(
        &manifest_path(game_dir),
        json.as_bytes(),
        ErrorCode::ConfigWriteFailed,
    )
}

fn detect_active_wrapper(game_dir: &Path) -> (ActiveWrapper, Option<DxvkSettings>) {
    let d3d9_path = game_dir.join("d3d9.dll");
    if !d3d9_path.is_file() {
        return (ActiveWrapper::None, None);
    }

    let Ok(dll_bytes) = std::fs::read(&d3d9_path) else {
        return (ActiveWrapper::UnknownExternalD3d9, None);
    };
    let live_sha = download::compute_sha256_hex(&dll_bytes);

    let Some(manifest) = read_manifest(game_dir) else {
        return (ActiveWrapper::UnknownExternalD3d9, None);
    };
    if !manifest.d3d9_sha256.eq_ignore_ascii_case(&live_sha) {
        return (ActiveWrapper::UnknownExternalD3d9, None);
    }

    match manifest.wrapper_kind {
        WrapperKind::Dxvk => {
            let Some(version) = manifest.dxvk_version else {
                return (ActiveWrapper::UnknownExternalD3d9, None);
            };
            let conf = std::fs::read_to_string(game_dir.join("dxvk.conf"))
                .ok()
                .map(|raw| parse_dxvk_conf(&raw));
            (ActiveWrapper::Dxvk { version }, conf)
        }
        WrapperKind::DgVoodoo2 => (ActiveWrapper::DgVoodoo2, None),
    }
}

fn build_graphics_status(
    vulkan_probe: vulkan::VulkanProbeResult,
    active_wrapper: ActiveWrapper,
    dxvk_config: Option<DxvkSettings>,
) -> GraphicsStatus {
    let steam_overlay_warning = matches!(active_wrapper, ActiveWrapper::Dxvk { .. });
    GraphicsStatus {
        vulkan_status: vulkan_probe.status,
        vulkan_api_version: vulkan_probe.api_version,
        gpu_name: vulkan_probe.gpu_name,
        recommended_dxvk: vulkan_probe.recommended_dxvk,
        active_wrapper,
        steam_overlay_warning,
        dxvk_config,
    }
}

pub fn probe_graphics_status_with(
    state: &AppState,
    vulkan_probe: vulkan::VulkanProbeResult,
) -> Result<GraphicsStatus, LauncherError> {
    let pinned = state.snapshot()?;
    let (active_wrapper, dxvk_config) = match pinned.game_dir {
        Some(dir) if dir.is_dir() => detect_active_wrapper(&dir),
        _ => (ActiveWrapper::None, None),
    };
    Ok(build_graphics_status(
        vulkan_probe,
        active_wrapper,
        dxvk_config,
    ))
}

fn sync_last_dxvk_settings(settings_path: &Path, dxvk: &DxvkSettings) -> Result<(), LauncherError> {
    let mut loaded = settings::load_from_path(settings_path)?;
    loaded.last_dxvk_settings = dxvk.clone();
    settings::save_to_path(settings_path, &loaded)
}

pub(crate) fn install_dxvk_from_entry<F>(
    state: &AppState,
    entry: &catalog::DxvkCatalogEntry<'_>,
    settings: DxvkSettings,
    replace_existing: bool,
    settings_path: &Path,
    fetch_tarball: F,
    vulkan_probe: vulkan::VulkanProbeResult,
) -> Result<GraphicsStatus, LauncherError>
where
    F: FnOnce(&str) -> Result<Vec<u8>, LauncherError>,
{
    let game_dir = require_pinned_game_dir(state)?;
    validate_dxvk_settings(&settings)?;

    let d3d9_target = game_dir.join("d3d9.dll");
    if d3d9_target.exists() && !replace_existing {
        return Err(LauncherError::new(
            ErrorCode::WrapperConflict,
            "A d3d9.dll wrapper already exists; confirm replacement first",
        ));
    }

    let tarball_bytes = fetch_tarball(entry.url)?;
    let extracted = download::extract_dxvk_d3d9_from_tar_gz(
        &tarball_bytes,
        entry.tarball_sha256,
        entry.archive_d3d9_entry,
    )?;
    if let Some(known_sha) = entry.known_d3d9_sha256 {
        download::verify_sha256_hex(&extracted.bytes, known_sha)?;
    }

    let conf_text = render_dxvk_conf(&settings)?;
    write_bytes_atomic(&d3d9_target, &extracted.bytes, ErrorCode::Win32ApiError)?;
    write_bytes_atomic(
        &game_dir.join("dxvk.conf"),
        conf_text.as_bytes(),
        ErrorCode::ConfigWriteFailed,
    )?;
    let _ = std::fs::remove_file(game_dir.join("dgVoodoo.conf"));

    let manifest = WrapperManifest {
        schema_version: WRAPPER_MANIFEST_SCHEMA_VERSION,
        wrapper_kind: WrapperKind::Dxvk,
        dxvk_version: Some(entry.version),
        d3d9_sha256: extracted.sha256,
        has_dxvk_conf: true,
        has_dgvoodoo_conf: false,
    };
    write_manifest(&game_dir, &manifest)?;
    sync_last_dxvk_settings(settings_path, &settings)?;

    Ok(build_graphics_status(
        vulkan_probe,
        ActiveWrapper::Dxvk {
            version: entry.version,
        },
        Some(settings),
    ))
}

pub fn install_dxvk_with<F>(
    state: &AppState,
    version: DxvkVersionId,
    settings: DxvkSettings,
    replace_existing: bool,
    settings_path: &Path,
    fetch_tarball: F,
    vulkan_probe: vulkan::VulkanProbeResult,
) -> Result<GraphicsStatus, LauncherError>
where
    F: FnOnce(&str) -> Result<Vec<u8>, LauncherError>,
{
    let entry = catalog::catalog_entry(version);
    install_dxvk_from_entry(
        state,
        entry,
        settings,
        replace_existing,
        settings_path,
        fetch_tarball,
        vulkan_probe,
    )
}

pub fn save_dxvk_config_with(
    state: &AppState,
    settings: DxvkSettings,
    settings_path: &Path,
) -> Result<(), LauncherError> {
    let game_dir = require_pinned_game_dir(state)?;
    let conf_text = render_dxvk_conf(&settings)?;
    write_bytes_atomic(
        &game_dir.join("dxvk.conf"),
        conf_text.as_bytes(),
        ErrorCode::ConfigWriteFailed,
    )?;
    sync_last_dxvk_settings(settings_path, &settings)?;
    Ok(())
}

pub fn import_dgvoodoo2_with(
    state: &AppState,
    dll_path: &str,
    conf_path: Option<&str>,
    replace_existing: bool,
    vulkan_probe: vulkan::VulkanProbeResult,
) -> Result<GraphicsStatus, LauncherError> {
    let game_dir = require_pinned_game_dir(state)?;
    let validated_dll = validate_absolute_local_file(dll_path)?;
    let validated_conf = conf_path
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(validate_absolute_local_file)
        .transpose()?;

    let dll_bytes = std::fs::read(&validated_dll).map_err(|err| {
        LauncherError::new(
            ErrorCode::Win32ApiError,
            "Failed to read selected dgVoodoo2 d3d9.dll",
        )
        .with_detail(err.to_string())
    })?;
    validate_pe32_i386(&dll_bytes)?;
    let dll_sha256 = download::compute_sha256_hex(&dll_bytes);

    let conf_bytes = match &validated_conf {
        Some(path) => Some(std::fs::read(path).map_err(|err| {
            LauncherError::new(
                ErrorCode::Win32ApiError,
                "Failed to read selected dgVoodoo.conf",
            )
            .with_detail(err.to_string())
        })?),
        None => None,
    };

    let d3d9_target = game_dir.join("d3d9.dll");
    if d3d9_target.exists() && !replace_existing {
        return Err(LauncherError::new(
            ErrorCode::WrapperConflict,
            "A d3d9.dll wrapper already exists; confirm replacement first",
        ));
    }

    write_bytes_atomic(&d3d9_target, &dll_bytes, ErrorCode::Win32ApiError)?;
    let _ = std::fs::remove_file(game_dir.join("dxvk.conf"));
    let has_dgvoodoo_conf = if let Some(bytes) = conf_bytes {
        write_bytes_atomic(
            &game_dir.join("dgVoodoo.conf"),
            &bytes,
            ErrorCode::Win32ApiError,
        )?;
        true
    } else {
        let _ = std::fs::remove_file(game_dir.join("dgVoodoo.conf"));
        false
    };

    let manifest = WrapperManifest {
        schema_version: WRAPPER_MANIFEST_SCHEMA_VERSION,
        wrapper_kind: WrapperKind::DgVoodoo2,
        dxvk_version: None,
        d3d9_sha256: dll_sha256,
        has_dxvk_conf: false,
        has_dgvoodoo_conf,
    };
    write_manifest(&game_dir, &manifest)?;

    Ok(build_graphics_status(
        vulkan_probe,
        ActiveWrapper::DgVoodoo2,
        None,
    ))
}

fn remove_top_level_dxvk_caches(game_dir: &Path) {
    let Ok(entries) = std::fs::read_dir(game_dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_file()
            && path
                .extension()
                .and_then(OsStr::to_str)
                .is_some_and(|ext| ext.eq_ignore_ascii_case("dxvk-cache"))
        {
            let _ = std::fs::remove_file(path);
        }
    }
}

pub fn remove_d3d9_wrapper_with(
    state: &AppState,
    confirm_unknown: bool,
    vulkan_probe: vulkan::VulkanProbeResult,
) -> Result<GraphicsStatus, LauncherError> {
    let game_dir = require_pinned_game_dir(state)?;
    let (active, _) = detect_active_wrapper(&game_dir);
    let d3d9_path = game_dir.join("d3d9.dll");

    match active {
        ActiveWrapper::UnknownExternalD3d9 => {
            if !confirm_unknown {
                return Err(LauncherError::new(
                    ErrorCode::WrapperConflict,
                    "Removing an unknown d3d9.dll requires explicit confirmation",
                ));
            }
            let backup_bytes = std::fs::read(&d3d9_path).map_err(|err| {
                LauncherError::new(
                    ErrorCode::Win32ApiError,
                    "Failed to back up unknown d3d9.dll before removal",
                )
                .with_detail(err.to_string())
            })?;
            let backup_path = game_dir
                .join(LAUNCHER_META_DIR)
                .join(UNKNOWN_D3D9_BACKUP_FILE);
            write_bytes_atomic(&backup_path, &backup_bytes, ErrorCode::Win32ApiError)?;
            std::fs::remove_file(&d3d9_path).map_err(|err| {
                LauncherError::new(ErrorCode::Win32ApiError, "Failed to remove d3d9.dll")
                    .with_detail(err.to_string())
            })?;
        }
        ActiveWrapper::Dxvk { .. } => {
            if d3d9_path.exists() {
                std::fs::remove_file(&d3d9_path).map_err(|err| {
                    LauncherError::new(ErrorCode::Win32ApiError, "Failed to remove d3d9.dll")
                        .with_detail(err.to_string())
                })?;
            }
            let _ = std::fs::remove_file(game_dir.join("dxvk.conf"));
            let _ = std::fs::remove_file(manifest_path(&game_dir));
            remove_top_level_dxvk_caches(&game_dir);
        }
        ActiveWrapper::DgVoodoo2 => {
            if d3d9_path.exists() {
                std::fs::remove_file(&d3d9_path).map_err(|err| {
                    LauncherError::new(ErrorCode::Win32ApiError, "Failed to remove d3d9.dll")
                        .with_detail(err.to_string())
                })?;
            }
            let _ = std::fs::remove_file(game_dir.join("dgVoodoo.conf"));
            let _ = std::fs::remove_file(manifest_path(&game_dir));
        }
        ActiveWrapper::None => {
            let _ = std::fs::remove_file(game_dir.join("dxvk.conf"));
            let _ = std::fs::remove_file(game_dir.join("dgVoodoo.conf"));
            let _ = std::fs::remove_file(manifest_path(&game_dir));
        }
    }

    Ok(build_graphics_status(
        vulkan_probe,
        ActiveWrapper::None,
        None,
    ))
}

#[tauri::command]
pub fn probe_graphics_status(
    state: tauri::State<'_, AppState>,
) -> Result<GraphicsStatus, LauncherError> {
    probe_graphics_status_with(&state, vulkan::probe_vulkan_live())
}

#[tauri::command]
pub fn install_dxvk(
    version: DxvkVersionId,
    settings: DxvkSettings,
    replace_existing: bool,
    state: tauri::State<'_, AppState>,
) -> Result<GraphicsStatus, LauncherError> {
    let settings_path = settings::default_settings_path()?;
    install_dxvk_with(
        &state,
        version,
        settings,
        replace_existing,
        &settings_path,
        download::download_bytes,
        vulkan::probe_vulkan_live(),
    )
}

#[tauri::command]
pub fn save_dxvk_config(
    settings: DxvkSettings,
    state: tauri::State<'_, AppState>,
) -> Result<(), LauncherError> {
    let settings_path = settings::default_settings_path()?;
    save_dxvk_config_with(&state, settings, &settings_path)
}

#[tauri::command]
pub fn import_dgvoodoo2(
    dll_path: String,
    conf_path: Option<String>,
    replace_existing: bool,
    state: tauri::State<'_, AppState>,
) -> Result<GraphicsStatus, LauncherError> {
    import_dgvoodoo2_with(
        &state,
        &dll_path,
        conf_path.as_deref(),
        replace_existing,
        vulkan::probe_vulkan_live(),
    )
}

#[tauri::command]
pub fn remove_d3d9_wrapper(
    confirm_unknown: bool,
    state: tauri::State<'_, AppState>,
) -> Result<GraphicsStatus, LauncherError> {
    remove_d3d9_wrapper_with(&state, confirm_unknown, vulkan::probe_vulkan_live())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dto::VulkanStatus;
    use flate2::Compression;
    use flate2::write::GzEncoder;
    use sha2::{Digest, Sha256};
    use std::time::{SystemTime, UNIX_EPOCH};
    use tar::{Builder, Header};

    fn unique_temp_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "wrc4_graphics_test_{label}_{}_{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    fn fake_vulkan_available() -> vulkan::VulkanProbeResult {
        vulkan::VulkanProbeResult {
            status: VulkanStatus::Available,
            api_version: Some("1.3.280".to_string()),
            gpu_name: Some("Test GPU".to_string()),
            recommended_dxvk: Some(DxvkVersionId::V2_7_1),
        }
    }

    fn minimal_pe(machine: u16, opt_magic: u16) -> Vec<u8> {
        let mut bytes = vec![0u8; 0x80 + 24 + 2];
        bytes[0..2].copy_from_slice(b"MZ");
        bytes[0x3C..0x40].copy_from_slice(&(0x80u32).to_le_bytes());
        bytes[0x80..0x84].copy_from_slice(b"PE\0\0");
        bytes[0x84..0x86].copy_from_slice(&machine.to_le_bytes());
        bytes[0x94..0x96].copy_from_slice(&2u16.to_le_bytes());
        bytes[0x98..0x9A].copy_from_slice(&opt_magic.to_le_bytes());
        bytes
    }

    fn make_dxvk_tarball(entry_path: &str, dll_bytes: &[u8]) -> (Vec<u8>, String) {
        let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
        {
            let mut builder = Builder::new(&mut encoder);
            let mut header = Header::new_gnu();
            header.set_size(dll_bytes.len() as u64);
            header.set_mode(0o644);
            header.set_cksum();
            builder
                .append_data(&mut header, entry_path, dll_bytes)
                .expect("append");
            builder.finish().expect("finish");
        }
        let gz = encoder.finish().expect("finish gz");
        let digest = Sha256::digest(&gz);
        let mut hex = String::with_capacity(64);
        for b in digest {
            hex.push_str(&format!("{b:02x}"));
        }
        (gz, hex)
    }

    #[test]
    fn dxvk_conf_generation_rejects_invalid_bounds_and_emits_no_dxgi_keys() {
        assert!(
            validate_dxvk_settings(&DxvkSettings {
                max_frame_rate: 29,
                ..DxvkSettings::default()
            })
            .is_err()
        );
        assert!(
            validate_dxvk_settings(&DxvkSettings {
                max_frame_rate: 241,
                ..DxvkSettings::default()
            })
            .is_err()
        );
        assert!(
            validate_dxvk_settings(&DxvkSettings {
                present_interval: 3,
                ..DxvkSettings::default()
            })
            .is_err()
        );

        let valid = DxvkSettings {
            max_frame_rate: 120,
            present_interval: 0,
            dpi_aware: true,
            allow_fse: true,
            enable_graphics_pipeline_library: GraphicsPipelineLibraryMode::False,
        };
        let conf = render_dxvk_conf(&valid).expect("render dxvk.conf");
        assert!(conf.contains("\r\n"));
        assert!(!conf.starts_with('\u{FEFF}'));
        assert!(!conf.to_ascii_lowercase().contains("dxgi."));
        assert!(conf.contains("d3d9.maxFrameRate = 120\r\n"));
        assert!(conf.contains("d3d9.presentInterval = 0\r\n"));
        assert!(conf.contains("d3d9.dpiAware = True\r\n"));
        assert!(conf.contains("dxvk.allowFse = True\r\n"));
        assert!(conf.contains("dxvk.enableGraphicsPipelineLibrary = False\r\n"));
    }

    #[test]
    fn pe32_validation_accepts_i386_and_rejects_x64_and_corrupt_headers() {
        assert!(validate_pe32_i386(&minimal_pe(0x014C, 0x010B)).is_ok());

        let x64 = validate_pe32_i386(&minimal_pe(0x8664, 0x020B)).expect_err("x64 rejected");
        assert_eq!(x64.code, ErrorCode::ArchiveInvalid);

        let pe32_plus_magic =
            validate_pe32_i386(&minimal_pe(0x014C, 0x020B)).expect_err("PE32+ rejected");
        assert_eq!(pe32_plus_magic.code, ErrorCode::ArchiveInvalid);

        let short = validate_pe32_i386(b"MZ").expect_err("short file rejected");
        assert_eq!(short.code, ErrorCode::ArchiveInvalid);

        let mut zero_opt_size = minimal_pe(0x014C, 0x010B);
        zero_opt_size[0x94..0x96].copy_from_slice(&0u16.to_le_bytes());
        let err_zero_opt =
            validate_pe32_i386(&zero_opt_size).expect_err("opt_size == 0 must be rejected");
        assert_eq!(err_zero_opt.code, ErrorCode::ArchiveInvalid);

        let truncated_opt = minimal_pe(0x014C, 0x010B)[..0x80 + 24 + 1].to_vec();
        let err_truncated =
            validate_pe32_i386(&truncated_opt).expect_err("truncated optional header rejected");
        assert_eq!(err_truncated.code, ErrorCode::ArchiveInvalid);
    }

    #[test]
    fn probe_graphics_status_succeeds_without_pinned_game_dir() {
        let state = AppState::new();
        let status = probe_graphics_status_with(&state, fake_vulkan_available())
            .expect("probe without game_dir must succeed");
        assert_eq!(status.active_wrapper, ActiveWrapper::None);
        assert!(!status.steam_overlay_warning);
        assert_eq!(status.dxvk_config, None);
    }

    #[test]
    fn mutating_commands_require_pinned_game_dir() {
        let state = AppState::new();
        let dir = unique_temp_dir("no_pin");
        let settings_path = dir.join("settings.json");

        let err = save_dxvk_config_with(&state, DxvkSettings::default(), &settings_path)
            .expect_err("save_dxvk_config requires pinned game_dir");
        assert_eq!(err.code, ErrorCode::GameNotFound);

        let err = remove_d3d9_wrapper_with(&state, true, fake_vulkan_available())
            .expect_err("remove_d3d9_wrapper requires pinned game_dir");
        assert_eq!(err.code, ErrorCode::GameNotFound);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn install_dxvk_and_save_config_sync_settings_and_enforce_exclusivity() {
        let dir = unique_temp_dir("dxvk_install");
        let game_dir = dir.join("game");
        std::fs::create_dir_all(&game_dir).expect("create game dir");
        let settings_path = dir.join("settings.json");
        let state = AppState::new();
        state.set_game_dir(game_dir.clone()).expect("pin game_dir");

        let dll_payload = minimal_pe(0x014C, 0x010B);
        let pinned_entry = catalog::catalog_entry(DxvkVersionId::V2_7_1);
        let (tar_bytes, tar_sha) = make_dxvk_tarball(pinned_entry.archive_d3d9_entry, &dll_payload);

        let err_mismatch = install_dxvk_with(
            &state,
            DxvkVersionId::V2_7_1,
            DxvkSettings::default(),
            false,
            &settings_path,
            |_| Ok(tar_bytes.clone()),
            fake_vulkan_available(),
        )
        .expect_err("non-pinned tarball hash must fail");
        assert_eq!(err_mismatch.code, ErrorCode::HashMismatch);

        // Install using matching catalog entry to verify full install + cache cleanup + settings sync.
        let test_entry = catalog::DxvkCatalogEntry {
            tarball_sha256: &tar_sha,
            ..*pinned_entry
        };
        let installed = install_dxvk_from_entry(
            &state,
            &test_entry,
            DxvkSettings::default(),
            false,
            &settings_path,
            |_| Ok(tar_bytes.clone()),
            fake_vulkan_available(),
        )
        .expect("install dxvk");
        assert_eq!(
            installed.active_wrapper,
            ActiveWrapper::Dxvk {
                version: DxvkVersionId::V2_7_1
            }
        );
        assert!(installed.steam_overlay_warning);

        // Re-install without replace_existing -> WrapperConflict
        let err_conflict = install_dxvk_from_entry(
            &state,
            &test_entry,
            DxvkSettings::default(),
            false,
            &settings_path,
            |_| Ok(tar_bytes.clone()),
            fake_vulkan_available(),
        )
        .expect_err("conflict without replace_existing");
        assert_eq!(err_conflict.code, ErrorCode::WrapperConflict);

        // Save config syncs settings.json and writes dxvk.conf:
        let custom = DxvkSettings {
            max_frame_rate: 90,
            present_interval: 1,
            dpi_aware: true,
            allow_fse: true,
            enable_graphics_pipeline_library: GraphicsPipelineLibraryMode::True,
        };
        save_dxvk_config_with(&state, custom.clone(), &settings_path).expect("save dxvk config");
        assert!(game_dir.join("dxvk.conf").is_file());
        let saved_settings = settings::load_from_path(&settings_path).expect("load settings");
        assert_eq!(saved_settings.last_dxvk_settings, custom);

        // Create top-level *.dxvk-cache and nested *.dxvk-cache; only top-level should be removed.
        std::fs::write(game_dir.join("WRC4.dxvk-cache"), b"cache").expect("write cache");
        let nested_dir = game_dir.join("sub");
        std::fs::create_dir_all(&nested_dir).expect("create sub");
        std::fs::write(nested_dir.join("keep.dxvk-cache"), b"keep").expect("write nested cache");

        let removed =
            remove_d3d9_wrapper_with(&state, false, fake_vulkan_available()).expect("remove dxvk");
        assert_eq!(removed.active_wrapper, ActiveWrapper::None);
        assert!(!game_dir.join("WRC4.dxvk-cache").exists());
        assert!(nested_dir.join("keep.dxvk-cache").exists());
        assert!(!game_dir.join("d3d9.dll").exists());
        assert!(!game_dir.join("dxvk.conf").exists());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn dgvoodoo2_import_conflict_and_unknown_d3d9_backup_and_cache_cleanup() {
        let dir = unique_temp_dir("dgvoodoo_and_remove");
        let game_dir = dir.join("game");
        std::fs::create_dir_all(&game_dir).expect("create game dir");
        let src_dir = dir.join("dgvoodoo_src");
        std::fs::create_dir_all(&src_dir).expect("create src dir");

        let state = AppState::new();
        state.set_game_dir(game_dir.clone()).expect("pin game_dir");

        let unknown_bytes = b"unknown-d3d9";
        std::fs::write(game_dir.join("d3d9.dll"), unknown_bytes).expect("write unknown d3d9");

        let probed = probe_graphics_status_with(&state, fake_vulkan_available()).expect("probe");
        assert_eq!(probed.active_wrapper, ActiveWrapper::UnknownExternalD3d9);
        assert!(!probed.steam_overlay_warning);

        let conflict = remove_d3d9_wrapper_with(&state, false, fake_vulkan_available())
            .expect_err("must require confirm_unknown");
        assert_eq!(conflict.code, ErrorCode::WrapperConflict);

        let after_remove = remove_d3d9_wrapper_with(&state, true, fake_vulkan_available())
            .expect("remove unknown with confirmation");
        assert_eq!(after_remove.active_wrapper, ActiveWrapper::None);
        assert!(!game_dir.join("d3d9.dll").exists());
        assert_eq!(
            std::fs::read(game_dir.join("_wrc4_launcher").join("unknown_d3d9.dll.bak"))
                .expect("backup exists"),
            unknown_bytes
        );

        let src_dll = src_dir.join("D3D9.dll");
        std::fs::write(&src_dll, minimal_pe(0x014C, 0x010B)).expect("write 32-bit dll");
        let src_conf = src_dir.join("dgVoodoo.conf");
        std::fs::write(&src_conf, "[DirectX]\r\n").expect("write conf");

        let imported = import_dgvoodoo2_with(
            &state,
            &src_dll.to_string_lossy(),
            Some(&src_conf.to_string_lossy()),
            false,
            fake_vulkan_available(),
        )
        .expect("import dgvoodoo2");
        assert_eq!(imported.active_wrapper, ActiveWrapper::DgVoodoo2);
        assert!(!imported.steam_overlay_warning);
        assert!(game_dir.join("d3d9.dll").is_file());
        assert!(game_dir.join("dgVoodoo.conf").is_file());

        let err_conflict = import_dgvoodoo2_with(
            &state,
            &src_dll.to_string_lossy(),
            None,
            false,
            fake_vulkan_available(),
        )
        .expect_err("conflict without replace_existing");
        assert_eq!(err_conflict.code, ErrorCode::WrapperConflict);

        let replaced_no_conf = import_dgvoodoo2_with(
            &state,
            &src_dll.to_string_lossy(),
            None,
            true,
            fake_vulkan_available(),
        )
        .expect("replace dgvoodoo2 without conf");
        assert_eq!(replaced_no_conf.active_wrapper, ActiveWrapper::DgVoodoo2);
        assert!(!replaced_no_conf.steam_overlay_warning);
        assert!(!game_dir.join("dgVoodoo.conf").exists());
        assert!(read_manifest(&game_dir).is_some_and(|m| !m.has_dgvoodoo_conf));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
