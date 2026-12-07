pub mod catalog;
pub mod download;
pub mod vulkan;

use std::ffi::OsStr;
use std::fmt::Write as _;
use std::fs::{File, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::Manager;

use crate::dto::{
    ActiveWrapper, DxvkHudPreset, DxvkSettings, DxvkVersionId, GraphicsPipelineLibraryMode,
    GraphicsStatus, SelectedGpu,
};
use crate::error::{ErrorCode, LauncherError};
use crate::win32_raii::{self, TempFileGuard, is_wrc4_process_running, write_bytes_atomic};
use crate::{AppState, settings, validate_absolute_local_file};

pub const WRAPPER_MANIFEST_SCHEMA_VERSION: u32 = 1;
const LAUNCHER_META_DIR: &str = "_wrc4_launcher";
const WRAPPER_MANIFEST_FILE: &str = "wrapper_manifest.json";
const UNKNOWN_D3D9_BACKUP_FILE: &str = "unknown_d3d9.dll.bak";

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
    if settings.sampler_anisotropy != -1 && !(0..=16).contains(&settings.sampler_anisotropy) {
        return Err(LauncherError::new(
            ErrorCode::ConfigWriteFailed,
            "samplerAnisotropy must be -1 (game default) or between 0 and 16",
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
        "d3d9.maxFrameRate = {}\r\nd3d9.presentInterval = {}\r\nd3d9.dpiAware = {dpi_aware}\r\ndxvk.allowFse = {allow_fse}\r\ndxvk.enableGraphicsPipelineLibrary = {gpl}\r\nd3d9.samplerAnisotropy = {}\r\n",
        settings.max_frame_rate, settings.present_interval, settings.sampler_anisotropy
    ))
}

fn update_dxvk_conf_preserving(
    conf_path: &Path,
    settings: &DxvkSettings,
) -> Result<String, LauncherError> {
    validate_dxvk_settings(settings)?;
    if !conf_path.is_file() {
        return render_dxvk_conf(settings);
    }

    let bytes =
        win32_raii::read_file_bounded(conf_path, 1024 * 1024, ErrorCode::ConfigParseFailed)?;
    let raw = String::from_utf8(bytes).map_err(|err| {
        LauncherError::new(ErrorCode::ConfigParseFailed, "dxvk.conf is not valid UTF-8")
            .with_detail(err.to_string())
    })?;
    let content = raw.strip_prefix('\u{FEFF}').unwrap_or(&raw);

    let dpi_aware = if settings.dpi_aware { "True" } else { "False" };
    let allow_fse = if settings.allow_fse { "True" } else { "False" };
    let gpl = match settings.enable_graphics_pipeline_library {
        GraphicsPipelineLibraryMode::Auto => "Auto",
        GraphicsPipelineLibraryMode::True => "True",
        GraphicsPipelineLibraryMode::False => "False",
    };
    let managed: [(&str, String); 6] = [
        ("d3d9.maxFrameRate", settings.max_frame_rate.to_string()),
        (
            "d3d9.presentInterval",
            settings.present_interval.to_string(),
        ),
        ("d3d9.dpiAware", dpi_aware.to_string()),
        ("dxvk.allowFse", allow_fse.to_string()),
        ("dxvk.enableGraphicsPipelineLibrary", gpl.to_string()),
        (
            "d3d9.samplerAnisotropy",
            settings.sampler_anisotropy.to_string(),
        ),
    ];

    let lines: Vec<&str> = content.lines().collect();
    let mut last_idx: [Option<usize>; 6] = [None; 6];
    let mut line_managed_idx: Vec<Option<usize>> = vec![None; lines.len()];

    for (idx, line) in lines.iter().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with(';') {
            continue;
        }
        if let Some((k, _)) = trimmed.split_once('=') {
            let key = k.trim();
            if let Some(m_idx) = managed.iter().position(|(mk, _)| *mk == key) {
                last_idx[m_idx] = Some(idx);
                line_managed_idx[idx] = Some(m_idx);
            }
        }
    }

    let mut out_lines: Vec<String> = Vec::with_capacity(lines.len() + managed.len());
    for (idx, line) in lines.iter().enumerate() {
        if let Some(m_idx) = line_managed_idx[idx] {
            if last_idx[m_idx] == Some(idx) {
                out_lines.push(format!("{} = {}", managed[m_idx].0, managed[m_idx].1));
            }
        } else {
            out_lines.push((*line).to_string());
        }
    }

    for (m_idx, (key, val)) in managed.iter().enumerate() {
        if last_idx[m_idx].is_none() {
            out_lines.push(format!("{key} = {val}"));
        }
    }

    let mut result = out_lines.join("\r\n");
    if !result.is_empty() {
        result.push_str("\r\n");
    }
    Ok(result)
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
            "d3d9.samplerAnisotropy" => {
                if let Ok(parsed) = val.parse::<i32>() {
                    cfg.sampler_anisotropy = parsed;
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
    let bytes = win32_raii::read_file_bounded(
        &manifest_path(game_dir),
        64 * 1024,
        ErrorCode::ConfigParseFailed,
    )
    .ok()?;
    let raw = String::from_utf8(bytes).ok()?;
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

fn stream_sha256_bounded(path: &Path, max_bytes: u64) -> Option<String> {
    let mut file = File::open(path).ok()?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    let mut total: u64 = 0;
    loop {
        let n = file.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        total = total.checked_add(n as u64)?;
        if total > max_bytes {
            return None;
        }
        hasher.update(&buf[..n]);
    }
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(64);
    for b in digest {
        let _ = write!(&mut hex, "{b:02x}");
    }
    Some(hex)
}

pub(crate) fn detect_active_wrapper(game_dir: &Path) -> (ActiveWrapper, Option<DxvkSettings>) {
    let d3d9_path = game_dir.join("d3d9.dll");
    if !d3d9_path.is_file() {
        return (ActiveWrapper::None, None);
    }

    let Some(live_sha) = stream_sha256_bounded(&d3d9_path, download::MAX_DXVK_DOWNLOAD_BYTES)
    else {
        return (ActiveWrapper::UnknownExternalD3d9, None);
    };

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
            let conf = win32_raii::read_file_bounded(
                &game_dir.join("dxvk.conf"),
                1024 * 1024,
                ErrorCode::ConfigParseFailed,
            )
            .ok()
            .and_then(|bytes| String::from_utf8(bytes).ok())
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
    selected_gpu: Option<SelectedGpu>,
    dxvk_hud: DxvkHudPreset,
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
        gpus: vulkan_probe.gpus,
        selected_gpu,
        dxvk_hud,
    }
}

pub fn probe_graphics_status_with(
    state: &AppState,
    vulkan_probe: vulkan::VulkanProbeResult,
) -> Result<GraphicsStatus, LauncherError> {
    probe_graphics_status_with_settings(state, vulkan_probe, None)
}

fn load_graphics_prefs(settings_path: Option<&Path>) -> (Option<SelectedGpu>, DxvkHudPreset) {
    match settings_path {
        Some(path) => match settings::load_from_path(path) {
            Ok(loaded) => (loaded.selected_gpu, loaded.dxvk_hud),
            Err(_) => (None, DxvkHudPreset::Off),
        },
        None => (None, DxvkHudPreset::Off),
    }
}

pub(crate) fn probe_graphics_status_with_settings(
    state: &AppState,
    vulkan_probe: vulkan::VulkanProbeResult,
    settings_path: Option<&Path>,
) -> Result<GraphicsStatus, LauncherError> {
    let pinned = state.snapshot()?;
    let (active_wrapper, dxvk_config) = match pinned.game_dir {
        Some(dir) if dir.is_dir() => detect_active_wrapper(&dir),
        _ => (ActiveWrapper::None, None),
    };
    let (selected_gpu, dxvk_hud) = load_graphics_prefs(settings_path);
    Ok(build_graphics_status(
        vulkan_probe,
        active_wrapper,
        dxvk_config,
        selected_gpu,
        dxvk_hud,
    ))
}

fn sync_last_dxvk_settings(settings_path: &Path, dxvk: &DxvkSettings) -> Result<(), LauncherError> {
    let mut loaded = settings::load_from_path(settings_path)?;
    loaded.last_dxvk_settings = dxvk.clone();
    settings::save_to_path(settings_path, &loaded)
}

fn persist_last_dxvk_settings_non_fatal(settings_path: &Path, dxvk: &DxvkSettings) {
    if let Err(err) = sync_last_dxvk_settings(settings_path, dxvk) {
        eprintln!("Warning: failed to persist last_dxvk_settings: {err}");
    }
}

fn validate_selected_gpu(
    selected_gpu: Option<&SelectedGpu>,
) -> Result<Option<SelectedGpu>, LauncherError> {
    let Some(gpu) = selected_gpu else {
        return Ok(None);
    };
    if gpu.device_name.trim().is_empty()
        || gpu.device_name.chars().any(|c| c == '\0' || c.is_control())
    {
        return Err(LauncherError::new(
            ErrorCode::ConfigWriteFailed,
            "Selected GPU name must not be empty or contain control characters",
        ));
    }
    let normalized_uuid = match &gpu.device_uuid {
        Some(uuid) => {
            if uuid.chars().any(|c| c == '\0' || c.is_control())
                || uuid.len() != 32
                || !uuid.bytes().all(|b| b.is_ascii_hexdigit())
            {
                return Err(LauncherError::new(
                    ErrorCode::ConfigWriteFailed,
                    "Selected GPU UUID must be a 32-character hexadecimal string",
                ));
            }
            Some(uuid.to_ascii_lowercase())
        }
        None => None,
    };
    Ok(Some(SelectedGpu {
        device_name: gpu.device_name.clone(),
        device_uuid: normalized_uuid,
    }))
}

pub fn set_graphics_preferences_at(
    settings_path: &Path,
    selected_gpu: Option<SelectedGpu>,
    dxvk_hud: DxvkHudPreset,
) -> Result<(), LauncherError> {
    let validated_gpu = validate_selected_gpu(selected_gpu.as_ref())?;
    let mut loaded = settings::load_from_path(settings_path)?;
    loaded.selected_gpu = validated_gpu;
    loaded.dxvk_hud = dxvk_hud;
    settings::save_to_path(settings_path, &loaded)
}

fn ensure_game_not_running<R>(is_game_running: R) -> Result<(), LauncherError>
where
    R: FnOnce() -> Result<bool, LauncherError>,
{
    if is_game_running()? {
        return Err(LauncherError::new(
            ErrorCode::GameRunning,
            "Close WRC 4 before modifying d3d9.dll or wrapper settings",
        ));
    }
    Ok(())
}

static ROLLBACK_COUNTER: AtomicU64 = AtomicU64::new(0);

enum FileRollbackEntry {
    RemoveNew(PathBuf),
    RestoreBackup {
        target: PathBuf,
        backup: TempFileGuard,
    },
}

impl FileRollbackEntry {
    fn prepare(target: &Path, max_bytes: u64, label: &str) -> Result<Self, LauncherError> {
        if !target.is_file() {
            return Ok(Self::RemoveNew(target.to_path_buf()));
        }
        let parent = target.parent().ok_or_else(|| {
            LauncherError::new(
                ErrorCode::Win32ApiError,
                format!("{label} has no parent directory"),
            )
        })?;
        let seq = ROLLBACK_COUNTER.fetch_add(1, Ordering::Relaxed);
        let backup_path = parent.join(format!("{label}.bak.{}.{seq}", std::process::id()));
        let backup_guard = TempFileGuard::new(backup_path.clone());

        let mut src = File::open(target).map_err(|err| {
            LauncherError::new(
                ErrorCode::Win32ApiError,
                format!("Failed to open existing {label} for backup"),
            )
            .with_detail(err.to_string())
        })?;
        let mut dst = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&backup_path)
            .map_err(|err| {
                LauncherError::new(
                    ErrorCode::Win32ApiError,
                    format!("Failed to create {label} rollback backup"),
                )
                .with_detail(err.to_string())
            })?;

        let mut buf = [0u8; 64 * 1024];
        let mut total: u64 = 0;
        loop {
            let n = src.read(&mut buf).map_err(|err| {
                LauncherError::new(
                    ErrorCode::Win32ApiError,
                    format!("Failed to read existing {label}"),
                )
                .with_detail(err.to_string())
            })?;
            if n == 0 {
                break;
            }
            total = total.saturating_add(n as u64);
            if total > max_bytes {
                return Err(LauncherError::new(
                    ErrorCode::Win32ApiError,
                    format!("Existing {label} exceeds maximum backup size"),
                ));
            }
            dst.write_all(&buf[..n]).map_err(|err| {
                LauncherError::new(
                    ErrorCode::Win32ApiError,
                    format!("Failed to write {label} rollback backup"),
                )
                .with_detail(err.to_string())
            })?;
        }
        dst.sync_all().map_err(|err| {
            LauncherError::new(
                ErrorCode::Win32ApiError,
                format!("Failed to sync {label} rollback backup"),
            )
            .with_detail(err.to_string())
        })?;

        Ok(Self::RestoreBackup {
            target: target.to_path_buf(),
            backup: backup_guard,
        })
    }

    fn rollback(self) {
        match self {
            Self::RemoveNew(target) => {
                let _ = win32_raii::remove_file_if_exists_clearing_readonly(
                    &target,
                    ErrorCode::Win32ApiError,
                );
            }
            Self::RestoreBackup { target, mut backup } => {
                if win32_raii::replace_file_atomic(&target, backup.path()).is_ok() {
                    backup.disarm();
                }
            }
        }
    }
}

struct D3d9Rollback {
    entries: Vec<FileRollbackEntry>,
}

impl D3d9Rollback {
    fn prepare(game_dir: &Path) -> Result<Self, LauncherError> {
        let entries = vec![
            FileRollbackEntry::prepare(
                &game_dir.join("d3d9.dll"),
                download::MAX_DXVK_DOWNLOAD_BYTES,
                "d3d9.dll",
            )?,
            FileRollbackEntry::prepare(&game_dir.join("dxvk.conf"), 1024 * 1024, "dxvk.conf")?,
            FileRollbackEntry::prepare(
                &game_dir.join("dgVoodoo.conf"),
                1024 * 1024,
                "dgVoodoo.conf",
            )?,
        ];
        Ok(Self { entries })
    }

    fn rollback(self) {
        for entry in self.entries {
            entry.rollback();
        }
    }
}

fn remove_stale_dxvk_log(game_dir: &Path) {
    let log_path = game_dir.join("WRC4_d3d9.log");
    if log_path.is_file() {
        let _ = win32_raii::remove_file_if_exists_clearing_readonly(
            &log_path,
            ErrorCode::ConfigWriteFailed,
        );
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn install_dxvk_from_entry<F, R>(
    state: &AppState,
    entry: &catalog::DxvkCatalogEntry<'_>,
    settings: DxvkSettings,
    replace_existing: bool,
    settings_path: &Path,
    fetch_tarball: F,
    vulkan_probe: vulkan::VulkanProbeResult,
    is_game_running: R,
) -> Result<GraphicsStatus, LauncherError>
where
    F: FnOnce(&str) -> Result<Vec<u8>, LauncherError>,
    R: FnOnce() -> Result<bool, LauncherError>,
{
    let game_dir = crate::require_pinned_game_dir(state)?;
    ensure_game_not_running(is_game_running)?;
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

    let conf_text = update_dxvk_conf_preserving(&game_dir.join("dxvk.conf"), &settings)?;
    let rollback = D3d9Rollback::prepare(&game_dir)?;
    write_bytes_atomic(&d3d9_target, &extracted.bytes, ErrorCode::Win32ApiError)?;

    let commit_res = (|| -> Result<(), LauncherError> {
        write_bytes_atomic(
            &game_dir.join("dxvk.conf"),
            conf_text.as_bytes(),
            ErrorCode::ConfigWriteFailed,
        )?;
        win32_raii::remove_file_if_exists_clearing_readonly(
            &game_dir.join("dgVoodoo.conf"),
            ErrorCode::ConfigWriteFailed,
        )?;

        let manifest = WrapperManifest {
            schema_version: WRAPPER_MANIFEST_SCHEMA_VERSION,
            wrapper_kind: WrapperKind::Dxvk,
            dxvk_version: Some(entry.version),
            d3d9_sha256: extracted.sha256,
            has_dxvk_conf: true,
            has_dgvoodoo_conf: false,
        };
        write_manifest(&game_dir, &manifest)?;
        Ok(())
    })();

    if let Err(err) = commit_res {
        rollback.rollback();
        return Err(err);
    }

    persist_last_dxvk_settings_non_fatal(settings_path, &settings);
    let (selected_gpu, dxvk_hud) = load_graphics_prefs(Some(settings_path));

    Ok(build_graphics_status(
        vulkan_probe,
        ActiveWrapper::Dxvk {
            version: entry.version,
        },
        Some(settings),
        selected_gpu,
        dxvk_hud,
    ))
}

#[allow(clippy::too_many_arguments)]
pub fn install_dxvk_with<F, R>(
    state: &AppState,
    version: DxvkVersionId,
    settings: DxvkSettings,
    replace_existing: bool,
    settings_path: &Path,
    fetch_tarball: F,
    vulkan_probe: vulkan::VulkanProbeResult,
    is_game_running: R,
) -> Result<GraphicsStatus, LauncherError>
where
    F: FnOnce(&str) -> Result<Vec<u8>, LauncherError>,
    R: FnOnce() -> Result<bool, LauncherError>,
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
        is_game_running,
    )
}

pub fn save_dxvk_config_with<R>(
    state: &AppState,
    settings: DxvkSettings,
    settings_path: &Path,
    is_game_running: R,
) -> Result<(), LauncherError>
where
    R: FnOnce() -> Result<bool, LauncherError>,
{
    let game_dir = crate::require_pinned_game_dir(state)?;
    ensure_game_not_running(is_game_running)?;
    let conf_path = game_dir.join("dxvk.conf");
    let conf_text = update_dxvk_conf_preserving(&conf_path, &settings)?;
    write_bytes_atomic(
        &conf_path,
        conf_text.as_bytes(),
        ErrorCode::ConfigWriteFailed,
    )?;
    persist_last_dxvk_settings_non_fatal(settings_path, &settings);
    Ok(())
}

pub fn import_dgvoodoo2_with<R>(
    state: &AppState,
    dll_path: &str,
    conf_path: Option<&str>,
    replace_existing: bool,
    settings_path: Option<&Path>,
    vulkan_probe: vulkan::VulkanProbeResult,
    is_game_running: R,
) -> Result<GraphicsStatus, LauncherError>
where
    R: FnOnce() -> Result<bool, LauncherError>,
{
    let game_dir = crate::require_pinned_game_dir(state)?;
    ensure_game_not_running(is_game_running)?;
    let validated_dll = validate_absolute_local_file(dll_path)?;
    let validated_conf = conf_path
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(validate_absolute_local_file)
        .transpose()?;

    let d3d9_target = game_dir.join("d3d9.dll");
    if d3d9_target.exists() && !replace_existing {
        return Err(LauncherError::new(
            ErrorCode::WrapperConflict,
            "A d3d9.dll wrapper already exists; confirm replacement first",
        ));
    }

    let dll_bytes = win32_raii::read_file_bounded(
        &validated_dll,
        download::MAX_DXVK_DOWNLOAD_BYTES,
        ErrorCode::ArchiveInvalid,
    )?;
    validate_pe32_i386(&dll_bytes)?;
    let dll_sha256 = download::compute_sha256_hex(&dll_bytes);

    let conf_bytes = match &validated_conf {
        Some(path) => Some(win32_raii::read_file_bounded(
            path,
            1024 * 1024,
            ErrorCode::ConfigWriteFailed,
        )?),
        None => None,
    };

    let rollback = D3d9Rollback::prepare(&game_dir)?;
    write_bytes_atomic(&d3d9_target, &dll_bytes, ErrorCode::Win32ApiError)?;

    let commit_res = (|| -> Result<(), LauncherError> {
        win32_raii::remove_file_if_exists_clearing_readonly(
            &game_dir.join("dxvk.conf"),
            ErrorCode::ConfigWriteFailed,
        )?;
        remove_stale_dxvk_log(&game_dir);
        let has_dgvoodoo_conf = if let Some(bytes) = conf_bytes {
            write_bytes_atomic(
                &game_dir.join("dgVoodoo.conf"),
                &bytes,
                ErrorCode::Win32ApiError,
            )?;
            true
        } else {
            win32_raii::remove_file_if_exists_clearing_readonly(
                &game_dir.join("dgVoodoo.conf"),
                ErrorCode::ConfigWriteFailed,
            )?;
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
        Ok(())
    })();

    if let Err(err) = commit_res {
        rollback.rollback();
        return Err(err);
    }

    let (selected_gpu, dxvk_hud) = load_graphics_prefs(settings_path);
    Ok(build_graphics_status(
        vulkan_probe,
        ActiveWrapper::DgVoodoo2,
        None,
        selected_gpu,
        dxvk_hud,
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
            && let Err(err) = std::fs::remove_file(&path)
            && err.kind() != ErrorKind::NotFound
        {
            eprintln!("Warning: failed to remove {}: {err}", path.display());
        }
    }
}

pub fn remove_d3d9_wrapper_with<R>(
    state: &AppState,
    confirm_unknown: bool,
    settings_path: Option<&Path>,
    vulkan_probe: vulkan::VulkanProbeResult,
    is_game_running: R,
) -> Result<GraphicsStatus, LauncherError>
where
    R: FnOnce() -> Result<bool, LauncherError>,
{
    let game_dir = crate::require_pinned_game_dir(state)?;
    ensure_game_not_running(is_game_running)?;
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
            let backup_bytes = win32_raii::read_file_bounded(
                &d3d9_path,
                download::MAX_DXVK_DOWNLOAD_BYTES,
                ErrorCode::ConfigWriteFailed,
            )?;
            let backup_path = game_dir
                .join(LAUNCHER_META_DIR)
                .join(UNKNOWN_D3D9_BACKUP_FILE);
            write_bytes_atomic(&backup_path, &backup_bytes, ErrorCode::Win32ApiError)?;
            win32_raii::remove_file_if_exists_clearing_readonly(
                &d3d9_path,
                ErrorCode::Win32ApiError,
            )?;
        }
        ActiveWrapper::Dxvk { .. } => {
            win32_raii::remove_file_if_exists_clearing_readonly(
                &d3d9_path,
                ErrorCode::Win32ApiError,
            )?;
            win32_raii::remove_file_if_exists_clearing_readonly(
                &game_dir.join("dxvk.conf"),
                ErrorCode::ConfigWriteFailed,
            )?;
            win32_raii::remove_file_if_exists_clearing_readonly(
                &manifest_path(&game_dir),
                ErrorCode::ConfigWriteFailed,
            )?;
            remove_top_level_dxvk_caches(&game_dir);
            remove_stale_dxvk_log(&game_dir);
        }
        ActiveWrapper::DgVoodoo2 => {
            win32_raii::remove_file_if_exists_clearing_readonly(
                &d3d9_path,
                ErrorCode::Win32ApiError,
            )?;
            win32_raii::remove_file_if_exists_clearing_readonly(
                &game_dir.join("dgVoodoo.conf"),
                ErrorCode::ConfigWriteFailed,
            )?;
            win32_raii::remove_file_if_exists_clearing_readonly(
                &manifest_path(&game_dir),
                ErrorCode::ConfigWriteFailed,
            )?;
        }
        ActiveWrapper::None => {
            win32_raii::remove_file_if_exists_clearing_readonly(
                &game_dir.join("dxvk.conf"),
                ErrorCode::ConfigWriteFailed,
            )?;
            win32_raii::remove_file_if_exists_clearing_readonly(
                &game_dir.join("dgVoodoo.conf"),
                ErrorCode::ConfigWriteFailed,
            )?;
            win32_raii::remove_file_if_exists_clearing_readonly(
                &manifest_path(&game_dir),
                ErrorCode::ConfigWriteFailed,
            )?;
            remove_stale_dxvk_log(&game_dir);
        }
    }

    let (selected_gpu, dxvk_hud) = load_graphics_prefs(settings_path);
    Ok(build_graphics_status(
        vulkan_probe,
        ActiveWrapper::None,
        None,
        selected_gpu,
        dxvk_hud,
    ))
}

#[tauri::command]
pub async fn probe_graphics_status(app: tauri::AppHandle) -> Result<GraphicsStatus, LauncherError> {
    crate::run_blocking(move || {
        let state = app.state::<AppState>();
        let settings_path = settings::default_settings_path().ok();
        probe_graphics_status_with_settings(
            &state,
            vulkan::probe_vulkan_live(),
            settings_path.as_deref(),
        )
    })
    .await
}

#[tauri::command]
pub async fn set_graphics_preferences(
    selected_gpu: Option<SelectedGpu>,
    dxvk_hud: DxvkHudPreset,
) -> Result<(), LauncherError> {
    crate::run_blocking(move || {
        let settings_path = settings::default_settings_path()?;
        set_graphics_preferences_at(&settings_path, selected_gpu, dxvk_hud)
    })
    .await
}

#[tauri::command]
pub async fn install_dxvk(
    version: DxvkVersionId,
    settings: DxvkSettings,
    replace_existing: bool,
    app: tauri::AppHandle,
) -> Result<GraphicsStatus, LauncherError> {
    crate::run_blocking(move || {
        let state = app.state::<AppState>();
        let settings_path = settings::default_settings_path()?;
        install_dxvk_with(
            &state,
            version,
            settings,
            replace_existing,
            &settings_path,
            download::download_bytes,
            vulkan::probe_vulkan_live(),
            is_wrc4_process_running,
        )
    })
    .await
}

#[tauri::command]
pub async fn save_dxvk_config(
    app: tauri::AppHandle,
    settings: DxvkSettings,
) -> Result<(), LauncherError> {
    crate::run_blocking(move || {
        let state = app.state::<AppState>();
        let settings_path = settings::default_settings_path()?;
        save_dxvk_config_with(&state, settings, &settings_path, is_wrc4_process_running)
    })
    .await
}

#[tauri::command]
pub async fn import_dgvoodoo2(
    dll_path: String,
    conf_path: Option<String>,
    replace_existing: bool,
    app: tauri::AppHandle,
) -> Result<GraphicsStatus, LauncherError> {
    crate::run_blocking(move || {
        let state = app.state::<AppState>();
        let settings_path = settings::default_settings_path().ok();
        import_dgvoodoo2_with(
            &state,
            &dll_path,
            conf_path.as_deref(),
            replace_existing,
            settings_path.as_deref(),
            vulkan::probe_vulkan_live(),
            is_wrc4_process_running,
        )
    })
    .await
}

#[tauri::command]
pub async fn remove_d3d9_wrapper(
    confirm_unknown: bool,
    app: tauri::AppHandle,
) -> Result<GraphicsStatus, LauncherError> {
    crate::run_blocking(move || {
        let state = app.state::<AppState>();
        let settings_path = settings::default_settings_path().ok();
        remove_d3d9_wrapper_with(
            &state,
            confirm_unknown,
            settings_path.as_deref(),
            vulkan::probe_vulkan_live(),
            is_wrc4_process_running,
        )
    })
    .await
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
            gpus: Vec::new(),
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
            sampler_anisotropy: -1,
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

        let err = save_dxvk_config_with(&state, DxvkSettings::default(), &settings_path, || {
            Ok(false)
        })
        .expect_err("save_dxvk_config requires pinned game_dir");
        assert_eq!(err.code, ErrorCode::GameNotFound);

        let err =
            remove_d3d9_wrapper_with(&state, true, None, fake_vulkan_available(), || Ok(false))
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
            || Ok(false),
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
            || Ok(false),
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
            || Ok(false),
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
            sampler_anisotropy: 8,
        };
        save_dxvk_config_with(&state, custom.clone(), &settings_path, || Ok(false))
            .expect("save dxvk config");
        assert!(game_dir.join("dxvk.conf").is_file());
        let saved_settings = settings::load_from_path(&settings_path).expect("load settings");
        assert_eq!(saved_settings.last_dxvk_settings, custom);

        // Create top-level *.dxvk-cache and nested *.dxvk-cache; only top-level should be removed.
        std::fs::write(game_dir.join("WRC4.dxvk-cache"), b"cache").expect("write cache");
        let nested_dir = game_dir.join("sub");
        std::fs::create_dir_all(&nested_dir).expect("create sub");
        std::fs::write(nested_dir.join("keep.dxvk-cache"), b"keep").expect("write nested cache");

        let removed =
            remove_d3d9_wrapper_with(&state, false, None, fake_vulkan_available(), || Ok(false))
                .expect("remove dxvk");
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

        let conflict =
            remove_d3d9_wrapper_with(&state, false, None, fake_vulkan_available(), || Ok(false))
                .expect_err("must require confirm_unknown");
        assert_eq!(conflict.code, ErrorCode::WrapperConflict);

        let after_remove =
            remove_d3d9_wrapper_with(&state, true, None, fake_vulkan_available(), || Ok(false))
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
            None,
            fake_vulkan_available(),
            || Ok(false),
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
            None,
            fake_vulkan_available(),
            || Ok(false),
        )
        .expect_err("conflict without replace_existing");
        assert_eq!(err_conflict.code, ErrorCode::WrapperConflict);

        let replaced_no_conf = import_dgvoodoo2_with(
            &state,
            &src_dll.to_string_lossy(),
            None,
            true,
            None,
            fake_vulkan_available(),
            || Ok(false),
        )
        .expect("replace dgvoodoo2 without conf");
        assert_eq!(replaced_no_conf.active_wrapper, ActiveWrapper::DgVoodoo2);
        assert!(!replaced_no_conf.steam_overlay_warning);
        assert!(!game_dir.join("dgVoodoo.conf").exists());
        assert!(read_manifest(&game_dir).is_some_and(|m| !m.has_dgvoodoo_conf));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn validate_dxvk_settings_and_parse_dxvk_conf_boundaries() {
        for fps in [0, 30, 240] {
            assert!(
                validate_dxvk_settings(&DxvkSettings {
                    max_frame_rate: fps,
                    ..DxvkSettings::default()
                })
                .is_ok()
            );
        }
        for interval in [-1, 0, 1, 2] {
            assert!(
                validate_dxvk_settings(&DxvkSettings {
                    present_interval: interval,
                    ..DxvkSettings::default()
                })
                .is_ok()
            );
        }
        assert!(
            validate_dxvk_settings(&DxvkSettings {
                present_interval: -2,
                ..DxvkSettings::default()
            })
            .is_err()
        );
        for aniso in [-1, 0, 4, 8, 16] {
            assert!(
                validate_dxvk_settings(&DxvkSettings {
                    sampler_anisotropy: aniso,
                    ..DxvkSettings::default()
                })
                .is_ok(),
                "samplerAnisotropy={aniso} should be valid"
            );
        }
        for bad_aniso in [-2, 17] {
            assert_eq!(
                validate_dxvk_settings(&DxvkSettings {
                    sampler_anisotropy: bad_aniso,
                    ..DxvkSettings::default()
                })
                .expect_err("invalid samplerAnisotropy must fail")
                .code,
                ErrorCode::ConfigWriteFailed
            );
        }

        let parsed = parse_dxvk_conf(
            "# comment\r\n; another\r\ninvalid_line\r\nd3d9.maxFrameRate = not_a_num\r\nd3d9.presentInterval = 2\r\nd3d9.dpiAware = fAlSe\r\ndxvk.allowFse = TRUE\r\ndxvk.enableGraphicsPipelineLibrary = aUtO\r\nd3d9.samplerAnisotropy = 16\r\n",
        );
        assert_eq!(
            parsed.max_frame_rate,
            DxvkSettings::default().max_frame_rate
        );
        assert_eq!(parsed.present_interval, 2);
        assert!(!parsed.dpi_aware);
        assert!(parsed.allow_fse);
        assert_eq!(
            parsed.enable_graphics_pipeline_library,
            GraphicsPipelineLibraryMode::Auto
        );
        assert_eq!(parsed.sampler_anisotropy, 16);

        let legacy_parsed = parse_dxvk_conf("d3d9.maxFrameRate = 60\r\n");
        assert_eq!(legacy_parsed.sampler_anisotropy, -1);
    }

    #[test]
    fn validate_pe32_i386_rejects_bad_mz_lfanew_overflow_and_pe_sig() {
        let mut non_mz = vec![0u8; 128];
        non_mz[0..2].copy_from_slice(b"NO");
        assert_eq!(
            validate_pe32_i386(&non_mz).expect_err("non-MZ").code,
            ErrorCode::ArchiveInvalid
        );

        let mut low_lfanew = minimal_pe(0x014C, 0x010B);
        low_lfanew[0x3C..0x40].copy_from_slice(&(0x20u32).to_le_bytes());
        assert_eq!(
            validate_pe32_i386(&low_lfanew)
                .expect_err("lfanew < 0x40")
                .code,
            ErrorCode::ArchiveInvalid
        );

        let mut overflow_lfanew = minimal_pe(0x014C, 0x010B);
        overflow_lfanew[0x3C..0x40].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(
            validate_pe32_i386(&overflow_lfanew)
                .expect_err("lfanew overflow")
                .code,
            ErrorCode::ArchiveInvalid
        );

        let mut bad_pe = minimal_pe(0x014C, 0x010B);
        bad_pe[0x80..0x84].copy_from_slice(b"BAD!");
        assert_eq!(
            validate_pe32_i386(&bad_pe).expect_err("bad PE sig").code,
            ErrorCode::ArchiveInvalid
        );
    }

    #[test]
    fn detect_active_wrapper_handles_manifest_anomalies_and_missing_conf() {
        let dir = unique_temp_dir("detect_anomalies");
        let dll = minimal_pe(0x014C, 0x010B);
        let sha = download::compute_sha256_hex(&dll);
        std::fs::write(dir.join("d3d9.dll"), &dll).expect("write dll");

        // Manifest SHA mismatch
        write_manifest(
            &dir,
            &WrapperManifest {
                schema_version: WRAPPER_MANIFEST_SCHEMA_VERSION,
                wrapper_kind: WrapperKind::Dxvk,
                dxvk_version: Some(DxvkVersionId::V3_2),
                d3d9_sha256: "0".repeat(64),
                has_dxvk_conf: false,
                has_dgvoodoo_conf: false,
            },
        )
        .expect("write mismatch manifest");
        assert_eq!(
            detect_active_wrapper(&dir),
            (ActiveWrapper::UnknownExternalD3d9, None)
        );

        // schemaVersion != 1
        write_manifest(
            &dir,
            &WrapperManifest {
                schema_version: 2,
                wrapper_kind: WrapperKind::Dxvk,
                dxvk_version: Some(DxvkVersionId::V3_2),
                d3d9_sha256: sha.clone(),
                has_dxvk_conf: false,
                has_dgvoodoo_conf: false,
            },
        )
        .expect("write v2 manifest");
        assert_eq!(
            detect_active_wrapper(&dir),
            (ActiveWrapper::UnknownExternalD3d9, None)
        );

        // Corrupt manifest
        std::fs::write(manifest_path(&dir), b"{not-json").expect("corrupt manifest");
        assert_eq!(
            detect_active_wrapper(&dir),
            (ActiveWrapper::UnknownExternalD3d9, None)
        );

        // Dxvk with dxvk_version: None
        write_manifest(
            &dir,
            &WrapperManifest {
                schema_version: WRAPPER_MANIFEST_SCHEMA_VERSION,
                wrapper_kind: WrapperKind::Dxvk,
                dxvk_version: None,
                d3d9_sha256: sha.clone(),
                has_dxvk_conf: false,
                has_dgvoodoo_conf: false,
            },
        )
        .expect("write none version manifest");
        assert_eq!(
            detect_active_wrapper(&dir),
            (ActiveWrapper::UnknownExternalD3d9, None)
        );

        // Valid Dxvk with missing dxvk.conf -> Dxvk with None config
        write_manifest(
            &dir,
            &WrapperManifest {
                schema_version: WRAPPER_MANIFEST_SCHEMA_VERSION,
                wrapper_kind: WrapperKind::Dxvk,
                dxvk_version: Some(DxvkVersionId::V3_2),
                d3d9_sha256: sha,
                has_dxvk_conf: false,
                has_dgvoodoo_conf: false,
            },
        )
        .expect("write valid manifest");
        assert_eq!(
            detect_active_wrapper(&dir),
            (
                ActiveWrapper::Dxvk {
                    version: DxvkVersionId::V3_2
                },
                None
            )
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn install_dxvk_non_fatal_corrupt_settings_and_readonly_targets_and_rollback() {
        use crate::win32_raii::{get_file_attributes, set_file_attributes};
        use windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_READONLY;

        let dir = unique_temp_dir("dxvk_hardening_red");
        let game_dir = dir.join("game");
        std::fs::create_dir_all(&game_dir).expect("create game dir");
        let settings_path = dir.join("settings.json");
        std::fs::write(&settings_path, b"{corrupt-json").expect("write corrupt settings");

        let state = AppState::new();
        state.set_game_dir(game_dir.clone()).expect("pin game_dir");

        let dll_payload = minimal_pe(0x014C, 0x010B);
        let pinned_entry = catalog::catalog_entry(DxvkVersionId::V2_7_1);
        let (tar_bytes, tar_sha) = make_dxvk_tarball(pinned_entry.archive_d3d9_entry, &dll_payload);
        let test_entry = catalog::DxvkCatalogEntry {
            tarball_sha256: &tar_sha,
            ..*pinned_entry
        };

        // Read-only dgVoodoo.conf and d3d9.dll should be replaced/removed when replace_existing = true
        let d3d9_path = game_dir.join("d3d9.dll");
        let dgv_conf = game_dir.join("dgVoodoo.conf");
        std::fs::write(&d3d9_path, b"old-dll").expect("write old d3d9");
        std::fs::write(&dgv_conf, b"old-conf").expect("write old dgv conf");
        let a1 = get_file_attributes(&d3d9_path).expect("attrs");
        set_file_attributes(&d3d9_path, a1 | FILE_ATTRIBUTE_READONLY.0).expect("set ro d3d9");
        let a2 = get_file_attributes(&dgv_conf).expect("attrs");
        set_file_attributes(&dgv_conf, a2 | FILE_ATTRIBUTE_READONLY.0).expect("set ro dgv");

        // Corrupt settings.json must NOT fail install_dxvk_from_entry (F-26)
        let installed = install_dxvk_from_entry(
            &state,
            &test_entry,
            DxvkSettings::default(),
            true,
            &settings_path,
            |_| Ok(tar_bytes.clone()),
            fake_vulkan_available(),
            || Ok(false),
        )
        .expect("corrupt settings.json must be non-fatal and readonly targets must be cleared");
        assert_eq!(
            installed.active_wrapper,
            ActiveWrapper::Dxvk {
                version: DxvkVersionId::V2_7_1
            }
        );
        assert!(!dgv_conf.exists());

        // Rollback test: if dgVoodoo.conf is a directory, removal fails after d3d9.dll was replaced;
        // d3d9.dll must be restored to its previous contents.
        let before_dll = std::fs::read(&d3d9_path).expect("read current d3d9");
        std::fs::create_dir_all(&dgv_conf).expect("create dir at dgVoodoo.conf to force error");
        let mut new_dll = minimal_pe(0x014C, 0x010B);
        new_dll.extend_from_slice(b"EXTRA");
        let (tb2, sha2) = make_dxvk_tarball(pinned_entry.archive_d3d9_entry, &new_dll);
        let entry2 = catalog::DxvkCatalogEntry {
            tarball_sha256: &sha2,
            ..*pinned_entry
        };
        let err_rb = install_dxvk_from_entry(
            &state,
            &entry2,
            DxvkSettings::default(),
            true,
            &settings_path,
            |_| Ok(tb2.clone()),
            fake_vulkan_available(),
            || Ok(false),
        )
        .expect_err("dir at dgVoodoo.conf must fail");
        assert_eq!(err_rb.code, ErrorCode::ConfigWriteFailed);
        assert_eq!(
            std::fs::read(&d3d9_path).expect("read rolled-back d3d9"),
            before_dll
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn remove_d3d9_wrapper_clears_readonly_and_rejects_oversized_unknown() {
        use crate::win32_raii::{get_file_attributes, set_file_attributes};
        use windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_READONLY;

        let dir = unique_temp_dir("remove_hardening_red");
        let game_dir = dir.join("game");
        std::fs::create_dir_all(&game_dir).expect("create game dir");
        let state = AppState::new();
        state.set_game_dir(game_dir.clone()).expect("pin game_dir");

        // Read-only d3d9.dll + read-only dgVoodoo.conf
        let dll = minimal_pe(0x014C, 0x010B);
        let sha = download::compute_sha256_hex(&dll);
        let d3d9_path = game_dir.join("d3d9.dll");
        let dgv_conf = game_dir.join("dgVoodoo.conf");
        std::fs::write(&d3d9_path, &dll).expect("write dll");
        std::fs::write(&dgv_conf, b"[DirectX]\r\n").expect("write conf");
        write_manifest(
            &dir.join("game"),
            &WrapperManifest {
                schema_version: WRAPPER_MANIFEST_SCHEMA_VERSION,
                wrapper_kind: WrapperKind::DgVoodoo2,
                dxvk_version: None,
                d3d9_sha256: sha,
                has_dxvk_conf: false,
                has_dgvoodoo_conf: true,
            },
        )
        .expect("write manifest");
        let a1 = get_file_attributes(&d3d9_path).expect("attrs");
        set_file_attributes(&d3d9_path, a1 | FILE_ATTRIBUTE_READONLY.0).expect("set ro d3d9");
        let a2 = get_file_attributes(&dgv_conf).expect("attrs");
        set_file_attributes(&dgv_conf, a2 | FILE_ATTRIBUTE_READONLY.0).expect("set ro conf");

        let removed =
            remove_d3d9_wrapper_with(&state, false, None, fake_vulkan_available(), || Ok(false))
                .expect("remove ro");
        assert_eq!(removed.active_wrapper, ActiveWrapper::None);
        assert!(!d3d9_path.exists());
        assert!(!dgv_conf.exists());

        // ActiveWrapper::None cleanup removes stray conf/manifest
        std::fs::write(game_dir.join("dxvk.conf"), b"stray").expect("stray dxvk.conf");
        std::fs::write(&dgv_conf, b"stray").expect("stray dgv.conf");
        let cleaned =
            remove_d3d9_wrapper_with(&state, false, None, fake_vulkan_available(), || Ok(false))
                .expect("none cleanup");
        assert_eq!(cleaned.active_wrapper, ActiveWrapper::None);
        assert!(!game_dir.join("dxvk.conf").exists());
        assert!(!dgv_conf.exists());

        // Oversized unknown d3d9.dll (> 50 MiB) must fail bounded read with ConfigWriteFailed
        {
            let f = std::fs::File::create(&d3d9_path).expect("create oversized");
            f.set_len(download::MAX_DXVK_DOWNLOAD_BYTES + 1)
                .expect("set_len");
        }
        let err_oversized =
            remove_d3d9_wrapper_with(&state, true, None, fake_vulkan_available(), || Ok(false))
                .expect_err("oversized unknown d3d9 must fail");
        assert_eq!(err_oversized.code, ErrorCode::ConfigWriteFailed);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn running_game_rejects_all_graphics_mutations_with_game_running() {
        let dir = unique_temp_dir("game_running");
        let game_dir = dir.join("game");
        std::fs::create_dir_all(&game_dir).expect("create game dir");
        let settings_path = dir.join("settings.json");
        let state = AppState::new();
        state.set_game_dir(game_dir.clone()).expect("pin game_dir");

        // Pre-existing d3d9.dll so we also prove GameRunning wins over WrapperConflict
        std::fs::write(game_dir.join("d3d9.dll"), b"existing").expect("write existing");

        let pinned_entry = catalog::catalog_entry(DxvkVersionId::V2_7_1);
        let err_install = install_dxvk_from_entry(
            &state,
            pinned_entry,
            DxvkSettings::default(),
            false,
            &settings_path,
            |_| panic!("fetch_tarball must not be called when game is running"),
            fake_vulkan_available(),
            || Ok(true),
        )
        .expect_err("install while running");
        assert_eq!(err_install.code, ErrorCode::GameRunning);

        let err_save =
            save_dxvk_config_with(&state, DxvkSettings::default(), &settings_path, || Ok(true))
                .expect_err("save while running");
        assert_eq!(err_save.code, ErrorCode::GameRunning);

        let err_import = import_dgvoodoo2_with(
            &state,
            "C:\\nonexistent\\d3d9.dll",
            None,
            false,
            None,
            fake_vulkan_available(),
            || Ok(true),
        )
        .expect_err("import while running");
        assert_eq!(err_import.code, ErrorCode::GameRunning);

        let err_remove =
            remove_d3d9_wrapper_with(&state, false, None, fake_vulkan_available(), || Ok(true))
                .expect_err("remove while running");
        assert_eq!(err_remove.code, ErrorCode::GameRunning);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn install_dxvk_negative_paths_and_import_dgvoodoo2_negative_paths() {
        let dir = unique_temp_dir("neg_paths");
        let game_dir = dir.join("game");
        std::fs::create_dir_all(&game_dir).expect("create game dir");
        let src_dir = dir.join("src");
        std::fs::create_dir_all(&src_dir).expect("create src dir");
        let settings_path = dir.join("settings.json");

        // Unpinned import_dgvoodoo2_with -> GameNotFound
        let unpinned = AppState::new();
        assert_eq!(
            import_dgvoodoo2_with(
                &unpinned,
                "C:\\fake\\d3d9.dll",
                None,
                false,
                None,
                fake_vulkan_available(),
                || Ok(false),
            )
            .expect_err("unpinned")
            .code,
            ErrorCode::GameNotFound
        );

        let state = AppState::new();
        state.set_game_dir(game_dir.clone()).expect("pin game_dir");

        // install_dxvk_from_entry: known_d3d9_sha256: Some(bad) -> HashMismatch
        let dll_payload = minimal_pe(0x014C, 0x010B);
        let pinned_entry = catalog::catalog_entry(DxvkVersionId::V2_7_1);
        let (tar_bytes, tar_sha) = make_dxvk_tarball(pinned_entry.archive_d3d9_entry, &dll_payload);
        let bad_known_entry = catalog::DxvkCatalogEntry {
            tarball_sha256: &tar_sha,
            known_d3d9_sha256: Some("f".repeat(64).leak()),
            ..*pinned_entry
        };
        assert_eq!(
            install_dxvk_from_entry(
                &state,
                &bad_known_entry,
                DxvkSettings::default(),
                false,
                &settings_path,
                |_| Ok(tar_bytes.clone()),
                fake_vulkan_available(),
                || Ok(false),
            )
            .expect_err("known_d3d9_sha256 mismatch")
            .code,
            ErrorCode::HashMismatch
        );

        // fetch_tarball error propagates
        let ok_entry = catalog::DxvkCatalogEntry {
            tarball_sha256: &tar_sha,
            ..*pinned_entry
        };
        assert_eq!(
            install_dxvk_from_entry(
                &state,
                &ok_entry,
                DxvkSettings::default(),
                false,
                &settings_path,
                |_| Err(LauncherError::new(ErrorCode::NetworkFailed, "offline")),
                fake_vulkan_available(),
                || Ok(false),
            )
            .expect_err("fetch_tarball error")
            .code,
            ErrorCode::NetworkFailed
        );

        // import_dgvoodoo2_with negative paths: missing, UNC, relative, x64, oversized DLL/conf
        for bad_path in [
            src_dir.join("missing.dll").to_string_lossy().into_owned(),
            "\\\\server\\share\\d3d9.dll".to_string(),
            "relative\\d3d9.dll".to_string(),
        ] {
            assert!(
                import_dgvoodoo2_with(
                    &state,
                    &bad_path,
                    None,
                    false,
                    None,
                    fake_vulkan_available(),
                    || Ok(false),
                )
                .is_err()
            );
        }

        let x64_dll = src_dir.join("x64.dll");
        std::fs::write(&x64_dll, minimal_pe(0x8664, 0x020B)).expect("write x64");
        assert_eq!(
            import_dgvoodoo2_with(
                &state,
                &x64_dll.to_string_lossy(),
                None,
                false,
                None,
                fake_vulkan_available(),
                || Ok(false),
            )
            .expect_err("x64 dll")
            .code,
            ErrorCode::ArchiveInvalid
        );

        let oversized_dll = src_dir.join("huge.dll");
        {
            let f = std::fs::File::create(&oversized_dll).expect("create huge dll");
            f.set_len(download::MAX_DXVK_DOWNLOAD_BYTES + 1)
                .expect("set_len");
        }
        assert_eq!(
            import_dgvoodoo2_with(
                &state,
                &oversized_dll.to_string_lossy(),
                None,
                false,
                None,
                fake_vulkan_available(),
                || Ok(false),
            )
            .expect_err("oversized dll")
            .code,
            ErrorCode::ArchiveInvalid
        );

        let valid_dll = src_dir.join("x86.dll");
        std::fs::write(&valid_dll, minimal_pe(0x014C, 0x010B)).expect("write x86");
        let oversized_conf = src_dir.join("huge.conf");
        {
            let f = std::fs::File::create(&oversized_conf).expect("create huge conf");
            f.set_len(1024 * 1024 + 1).expect("set_len");
        }
        assert_eq!(
            import_dgvoodoo2_with(
                &state,
                &valid_dll.to_string_lossy(),
                Some(&oversized_conf.to_string_lossy()),
                false,
                None,
                fake_vulkan_available(),
                || Ok(false),
            )
            .expect_err("oversized conf")
            .code,
            ErrorCode::ConfigWriteFailed
        );

        // Install DXVK, then replace with dgVoodoo2 (whitespace conf_path -> None) -> deletes dxvk.conf
        install_dxvk_from_entry(
            &state,
            &ok_entry,
            DxvkSettings::default(),
            false,
            &settings_path,
            |_| Ok(tar_bytes.clone()),
            fake_vulkan_available(),
            || Ok(false),
        )
        .expect("install dxvk");
        assert!(game_dir.join("dxvk.conf").is_file());

        let imported = import_dgvoodoo2_with(
            &state,
            &valid_dll.to_string_lossy(),
            Some("   "),
            true,
            None,
            fake_vulkan_available(),
            || Ok(false),
        )
        .expect("replace dxvk with dgvoodoo2");
        assert_eq!(imported.active_wrapper, ActiveWrapper::DgVoodoo2);
        assert!(!game_dir.join("dxvk.conf").exists());
        assert!(read_manifest(&game_dir).is_some_and(|m| !m.has_dgvoodoo_conf));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_dxvk_conf_preserves_comments_unknown_keys_and_drops_duplicate_managed_keys() {
        let dir = unique_temp_dir("dxvk_conf_preserve");
        let game_dir = dir.join("game");
        std::fs::create_dir_all(&game_dir).expect("mkdir");
        let settings_path = dir.join("settings.json");

        let state = AppState::new();
        state.set_game_dir(game_dir.clone()).expect("pin");

        let initial = "\u{FEFF}# User comment\n; Semi comment\nd3d9.maxFrameRate = 30\nd3d9.customFlag = True\nd3d9.maxFrameRate = 45\n\nd3d9.dpiAware = False\n";
        std::fs::write(game_dir.join("dxvk.conf"), initial).expect("write initial");

        save_dxvk_config_with(&state, DxvkSettings::default(), &settings_path, || {
            Ok(false)
        })
        .expect("save dxvk conf");

        let saved = std::fs::read_to_string(game_dir.join("dxvk.conf")).expect("read saved");
        assert!(!saved.starts_with('\u{FEFF}'));
        assert!(saved.contains("# User comment\r\n"));
        assert!(saved.contains("; Semi comment\r\n"));
        assert!(saved.contains("d3d9.customFlag = True\r\n"));
        assert_eq!(saved.matches("d3d9.maxFrameRate =").count(), 1);
        assert!(saved.contains("d3d9.maxFrameRate = 60\r\n"));
        assert!(saved.contains("d3d9.dpiAware = True\r\n"));

        // Invalid UTF-8 fails loud.
        std::fs::write(game_dir.join("dxvk.conf"), [0xFF, 0xFE, 0x00]).expect("write bad utf8");
        let err = save_dxvk_config_with(&state, DxvkSettings::default(), &settings_path, || {
            Ok(false)
        })
        .expect_err("invalid utf8 must fail loud");
        assert_eq!(err.code, ErrorCode::ConfigParseFailed);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn set_graphics_preferences_persists_and_rejects_control_chars() {
        let dir = unique_temp_dir("gfx_prefs");
        let settings_path = dir.join("settings.json");

        let gpu = crate::dto::SelectedGpu {
            device_name: "RTX 4070".to_string(),
            device_uuid: Some("00112233445566778899aabbccddeeff".to_string()),
        };
        set_graphics_preferences_at(
            &settings_path,
            Some(gpu.clone()),
            crate::dto::DxvkHudPreset::FpsGpu,
        )
        .expect("save prefs");

        let loaded = settings::load_from_path(&settings_path).expect("load");
        assert_eq!(loaded.selected_gpu, Some(gpu));
        assert_eq!(loaded.dxvk_hud, crate::dto::DxvkHudPreset::FpsGpu);

        let bad_gpu = crate::dto::SelectedGpu {
            device_name: "Bad\0GPU".to_string(),
            device_uuid: None,
        };
        assert_eq!(
            set_graphics_preferences_at(
                &settings_path,
                Some(bad_gpu),
                crate::dto::DxvkHudPreset::Off
            )
            .expect_err("NUL in gpu name must fail")
            .code,
            ErrorCode::ConfigWriteFailed
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn remove_wrapper_clears_readonly_dxvk_log_and_skips_directory() {
        let dir = unique_temp_dir("dxvk_log_cleanup");
        let game_dir = dir.join("game");
        std::fs::create_dir_all(&game_dir).expect("mkdir");
        let state = AppState::new();
        state.set_game_dir(game_dir.clone()).expect("pin");

        let log_file = game_dir.join("WRC4_d3d9.log");
        std::fs::write(&log_file, b"log").expect("write log");
        let attrs = win32_raii::get_file_attributes(&log_file).expect("attrs");
        win32_raii::set_file_attributes(
            &log_file,
            attrs | windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_READONLY.0,
        )
        .expect("set ro");

        remove_d3d9_wrapper_with(&state, false, None, fake_vulkan_available(), || Ok(false))
            .expect("remove none cleans up log");
        assert!(!log_file.exists());

        // Directory named WRC4_d3d9.log is not removed.
        std::fs::create_dir_all(&log_file).expect("mkdir log_file");
        remove_d3d9_wrapper_with(&state, false, None, fake_vulkan_available(), || Ok(false))
            .expect("remove none skips dir");
        assert!(log_file.is_dir());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn import_dgvoodoo2_and_remove_wrapper_preserve_gpu_and_hud_prefs() {
        let dir = unique_temp_dir("preserve_prefs");
        let game_dir = dir.join("game");
        std::fs::create_dir_all(&game_dir).expect("create game dir");
        let src_dir = dir.join("src");
        std::fs::create_dir_all(&src_dir).expect("create src dir");
        let settings_path = dir.join("settings.json");

        let state = AppState::new();
        state.set_game_dir(game_dir.clone()).expect("pin game_dir");

        let preferred_gpu = SelectedGpu {
            device_name: "Test GPU".to_string(),
            device_uuid: Some("a".repeat(32)),
        };
        set_graphics_preferences_at(
            &settings_path,
            Some(preferred_gpu.clone()),
            DxvkHudPreset::Full,
        )
        .expect("persist gpu and hud prefs");

        let src_dll = src_dir.join("D3D9.dll");
        std::fs::write(&src_dll, minimal_pe(0x014C, 0x010B)).expect("write 32-bit dll");

        let imported = import_dgvoodoo2_with(
            &state,
            &src_dll.to_string_lossy(),
            None,
            false,
            Some(&settings_path),
            fake_vulkan_available(),
            || Ok(false),
        )
        .expect("import dgvoodoo2");
        assert_eq!(imported.selected_gpu.as_ref(), Some(&preferred_gpu));
        assert_eq!(imported.dxvk_hud, DxvkHudPreset::Full);

        let removed = remove_d3d9_wrapper_with(
            &state,
            false,
            Some(&settings_path),
            fake_vulkan_available(),
            || Ok(false),
        )
        .expect("remove dgvoodoo2");
        assert_eq!(removed.selected_gpu.as_ref(), Some(&preferred_gpu));
        assert_eq!(removed.dxvk_hud, DxvkHudPreset::Full);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn install_dxvk_reinstall_preserves_existing_dxvk_conf_comments_and_custom_keys() {
        let dir = unique_temp_dir("dxvk_reinstall_preserve");
        let game_dir = dir.join("game");
        std::fs::create_dir_all(&game_dir).expect("mkdir");
        let settings_path = dir.join("settings.json");

        let state = AppState::new();
        state.set_game_dir(game_dir.clone()).expect("pin game_dir");

        let old_dll = b"old-d3d9-wrapper";
        std::fs::write(game_dir.join("d3d9.dll"), old_dll).expect("seed d3d9.dll");
        let initial_conf = "# user note\n; semi note\nd3d9.maxFrameRate = 30\nd3d9.customFlag = True\nd3d9.maxFrameRate = 45\nd3d9.dpiAware = False\n";
        std::fs::write(game_dir.join("dxvk.conf"), initial_conf).expect("seed dxvk.conf");

        let dll_payload = minimal_pe(0x014C, 0x010B);
        let pinned_entry = catalog::catalog_entry(DxvkVersionId::V2_7_1);
        let (tar_bytes, tar_sha) = make_dxvk_tarball(pinned_entry.archive_d3d9_entry, &dll_payload);
        let test_entry = catalog::DxvkCatalogEntry {
            tarball_sha256: &tar_sha,
            ..*pinned_entry
        };

        let updated_settings = DxvkSettings {
            max_frame_rate: 120,
            present_interval: 1,
            dpi_aware: true,
            allow_fse: false,
            enable_graphics_pipeline_library: GraphicsPipelineLibraryMode::False,
            sampler_anisotropy: -1,
        };

        let installed = install_dxvk_from_entry(
            &state,
            &test_entry,
            updated_settings,
            true,
            &settings_path,
            |_| Ok(tar_bytes.clone()),
            fake_vulkan_available(),
            || Ok(false),
        )
        .expect("reinstall dxvk");
        assert_eq!(
            installed.active_wrapper,
            ActiveWrapper::Dxvk {
                version: DxvkVersionId::V2_7_1
            }
        );

        let saved = std::fs::read_to_string(game_dir.join("dxvk.conf")).expect("read dxvk.conf");
        assert!(saved.contains("# user note\r\n"));
        assert!(saved.contains("; semi note\r\n"));
        assert!(saved.contains("d3d9.customFlag = True\r\n"));
        assert_eq!(saved.matches("d3d9.maxFrameRate =").count(), 1);
        assert!(saved.contains("d3d9.maxFrameRate = 120\r\n"));
        assert!(saved.contains("d3d9.presentInterval = 1\r\n"));
        assert!(saved.contains("d3d9.dpiAware = True\r\n"));
        assert!(saved.contains("dxvk.allowFse = False\r\n"));
        assert!(saved.contains("dxvk.enableGraphicsPipelineLibrary = False\r\n"));
        assert!(saved.contains("d3d9.samplerAnisotropy = -1\r\n"));
        assert_eq!(
            std::fs::read(game_dir.join("d3d9.dll")).expect("read new d3d9.dll"),
            dll_payload
        );

        // Invalid UTF-8 in existing dxvk.conf fails loud before touching d3d9.dll.
        std::fs::write(game_dir.join("d3d9.dll"), old_dll).expect("reseed d3d9.dll");
        std::fs::write(game_dir.join("dxvk.conf"), [0xFF, 0xFE, 0x00]).expect("write bad utf8");
        let err = install_dxvk_from_entry(
            &state,
            &test_entry,
            DxvkSettings::default(),
            true,
            &settings_path,
            |_| Ok(tar_bytes.clone()),
            fake_vulkan_available(),
            || Ok(false),
        )
        .expect_err("invalid utf8 dxvk.conf must fail loud");
        assert_eq!(err.code, ErrorCode::ConfigParseFailed);
        assert_eq!(
            std::fs::read(game_dir.join("d3d9.dll")).expect("d3d9.dll untouched"),
            old_dll
        );

        let _ = std::fs::remove_dir_all(&dir);
    }
}
