pub mod asi;
pub mod config_ini;
pub mod dto;
pub mod error;
pub mod firewall;
pub mod game_detect;
pub mod game_tweaks;
pub mod graphics;
pub mod launch;
pub mod mix;
mod pe32_validator;
pub mod save_snapshots;
pub mod settings;
pub mod staging;
mod vdf;
pub mod win32_raii;

use std::path::{Component, Path, PathBuf, Prefix};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, RwLock};

use tauri::Manager;

use crate::dto::{ConfigSaveResult, EnvironmentStatus, LauncherOpenTarget, Wrc4Config};
use crate::error::{ErrorCode, LauncherError};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PinnedPaths {
    pub game_dir: Option<PathBuf>,
    pub config_path: Option<PathBuf>,
}

#[derive(Debug)]
pub(crate) struct OpGuard<'a> {
    flag: &'a AtomicBool,
}

impl Drop for OpGuard<'_> {
    fn drop(&mut self) {
        self.flag.store(false, Ordering::Release);
    }
}

#[derive(Debug, Default)]
pub struct AppState {
    pinned: RwLock<PinnedPaths>,
    settings_lock: Mutex<()>,
    op_in_progress: AtomicBool,
}

impl AppState {
    pub fn new() -> Self {
        Self::default()
    }

    pub(crate) fn try_begin_op(&self) -> Result<OpGuard<'_>, LauncherError> {
        if self
            .op_in_progress
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
        {
            Ok(OpGuard {
                flag: &self.op_in_progress,
            })
        } else {
            Err(LauncherError::new(
                ErrorCode::StagingConflict,
                "Another launcher operation is already in progress. Wait for it to finish and try again.",
            ))
        }
    }

    pub(crate) fn lock_settings(&self) -> Result<MutexGuard<'_, ()>, LauncherError> {
        self.settings_lock.lock().map_err(|_| {
            LauncherError::new(ErrorCode::Win32ApiError, "AppState settings lock poisoned")
        })
    }

    pub fn snapshot(&self) -> Result<PinnedPaths, LauncherError> {
        self.pinned
            .read()
            .map(|guard| guard.clone())
            .map_err(|_| LauncherError::new(ErrorCode::Win32ApiError, "AppState lock poisoned"))
    }

    pub fn pin_paths(
        &self,
        game_dir: Option<PathBuf>,
        config_path: Option<PathBuf>,
    ) -> Result<(), LauncherError> {
        let mut guard = self
            .pinned
            .write()
            .map_err(|_| LauncherError::new(ErrorCode::Win32ApiError, "AppState lock poisoned"))?;
        guard.game_dir = game_dir;
        guard.config_path = config_path;
        Ok(())
    }

    pub fn set_game_dir(&self, game_dir: PathBuf) -> Result<(), LauncherError> {
        let mut guard = self
            .pinned
            .write()
            .map_err(|_| LauncherError::new(ErrorCode::Win32ApiError, "AppState lock poisoned"))?;
        guard.game_dir = Some(game_dir);
        Ok(())
    }

    pub fn set_config_path(&self, config_path: PathBuf) -> Result<(), LauncherError> {
        let mut guard = self
            .pinned
            .write()
            .map_err(|_| LauncherError::new(ErrorCode::Win32ApiError, "AppState lock poisoned"))?;
        guard.config_path = Some(config_path);
        Ok(())
    }
}

fn is_verbatim_local_drive_prefix(raw: &str) -> bool {
    let bytes = raw.as_bytes();
    bytes.len() >= 7
        && (raw.starts_with(r"\\?\") || raw.starts_with("//?/"))
        && bytes[4].is_ascii_alphabetic()
        && bytes[5] == b':'
        && (bytes[6] == b'\\' || bytes[6] == b'/')
}

pub fn reject_unc_path(path: &Path) -> Result<(), LauncherError> {
    let raw = path.to_string_lossy();
    if raw.trim().is_empty() || raw.chars().any(char::is_control) {
        return Err(LauncherError::new(
            ErrorCode::InvalidGameDir,
            "Path must not be empty or contain control characters",
        ));
    }

    if (raw.starts_with(r"\\") || raw.starts_with("//")) && !is_verbatim_local_drive_prefix(&raw) {
        return Err(LauncherError::new(
            ErrorCode::InvalidGameDir,
            "UNC and device paths are rejected",
        )
        .with_detail(raw.into_owned()));
    }

    for component in path.components() {
        if let Component::Prefix(prefix) = component {
            match prefix.kind() {
                Prefix::Disk(_) | Prefix::VerbatimDisk(_) => {}
                Prefix::UNC(_, _)
                | Prefix::VerbatimUNC(_, _)
                | Prefix::DeviceNS(_)
                | Prefix::Verbatim(_) => {
                    return Err(LauncherError::new(
                        ErrorCode::InvalidGameDir,
                        "UNC and device paths are rejected",
                    )
                    .with_detail(path.display().to_string()));
                }
            }
        }
    }

    Ok(())
}

pub fn canonicalize_local_path(raw: &str) -> Result<PathBuf, LauncherError> {
    if raw.trim().is_empty() || raw.chars().any(char::is_control) {
        return Err(LauncherError::new(
            ErrorCode::InvalidGameDir,
            "Path must not be empty or contain control characters",
        ));
    }

    let candidate = Path::new(raw);
    reject_unc_path(candidate)?;

    let canonical = std::fs::canonicalize(candidate).map_err(|err| {
        LauncherError::new(
            ErrorCode::InvalidGameDir,
            "Failed to resolve local directory path",
        )
        .with_detail(err.to_string())
    })?;
    reject_unc_path(&canonical)?;
    Ok(canonical)
}

pub(crate) fn is_reserved_dos_name(component: &str) -> bool {
    let stem = component
        .split('.')
        .next()
        .unwrap_or(component)
        .trim_end_matches(' ');
    let upper = stem.to_ascii_uppercase();
    matches!(
        upper.as_str(),
        "CON"
            | "CONIN$"
            | "CONOUT$"
            | "CLOCK$"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    )
}

pub fn validate_relative_path(raw: &str) -> Result<PathBuf, LauncherError> {
    if raw.trim().is_empty() || raw.contains(':') || raw.chars().any(char::is_control) {
        return Err(LauncherError::new(
            ErrorCode::InvalidGameDir,
            "Relative path must not be empty or contain ':' or control characters",
        ));
    }

    if raw.split(['\\', '/']).any(|seg| {
        seg.is_empty()
            || seg == "."
            || seg == ".."
            || seg.ends_with('.')
            || seg.ends_with(' ')
            || is_reserved_dos_name(seg)
    }) {
        return Err(LauncherError::new(
            ErrorCode::InvalidGameDir,
            "Relative path contains disallowed segment",
        )
        .with_detail(raw.to_string()));
    }

    let mut normalized = PathBuf::new();
    for component in Path::new(raw).components() {
        match component {
            Component::Normal(seg) => normalized.push(seg),
            Component::CurDir
            | Component::ParentDir
            | Component::RootDir
            | Component::Prefix(_) => {
                return Err(LauncherError::new(
                    ErrorCode::InvalidGameDir,
                    "Relative path contains disallowed segment",
                )
                .with_detail(raw.to_string()));
            }
        }
    }

    if normalized.as_os_str().is_empty() {
        return Err(LauncherError::new(
            ErrorCode::InvalidGameDir,
            "Relative path must contain at least one normal segment",
        ));
    }

    Ok(normalized)
}

pub(crate) fn strip_verbatim_drive_prefix(path: &Path) -> PathBuf {
    let raw = path.to_string_lossy();
    if is_verbatim_local_drive_prefix(&raw) {
        PathBuf::from(&raw[4..])
    } else {
        path.to_path_buf()
    }
}

pub(crate) fn validate_absolute_local_dir(raw: &str) -> Result<PathBuf, LauncherError> {
    if raw.trim().is_empty() || raw.chars().any(char::is_control) {
        return Err(LauncherError::new(
            ErrorCode::InvalidGameDir,
            "Path must not be empty or contain control characters",
        ));
    }
    let candidate = Path::new(raw);
    reject_unc_path(candidate)?;
    if !candidate.is_absolute() {
        return Err(LauncherError::new(
            ErrorCode::InvalidGameDir,
            "Game directory must be an absolute local path",
        )
        .with_detail(raw.to_string()));
    }
    let canonical = canonicalize_local_path(raw)?;
    Ok(strip_verbatim_drive_prefix(&canonical))
}

pub(crate) fn validate_absolute_local_file(raw: &str) -> Result<PathBuf, LauncherError> {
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

pub(crate) fn require_pinned_game_dir(state: &AppState) -> Result<PathBuf, LauncherError> {
    state.snapshot()?.game_dir.ok_or_else(|| {
        LauncherError::new(
            ErrorCode::GameNotFound,
            "Game directory is not pinned; detect or set game directory first",
        )
    })
}

fn resolve_or_pin_config_path(state: &AppState) -> Result<PathBuf, LauncherError> {
    resolve_or_pin_config_path_with(state, game_detect::default_wrc4_config_path)
}

pub(crate) fn resolve_or_pin_config_path_with<F>(
    state: &AppState,
    fallback_fn: F,
) -> Result<PathBuf, LauncherError>
where
    F: FnOnce() -> Result<PathBuf, LauncherError>,
{
    if let Some(config_path) = state.snapshot()?.config_path {
        return Ok(config_path);
    }
    let config_path = fallback_fn()?;
    state.set_config_path(config_path.clone())?;
    Ok(config_path)
}

pub(crate) async fn run_blocking<F, T>(f: F) -> Result<T, LauncherError>
where
    F: FnOnce() -> Result<T, LauncherError> + Send + 'static,
    T: Send + 'static,
{
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|err| {
            LauncherError::new(ErrorCode::Win32ApiError, "Background task failed")
                .with_detail(err.to_string())
        })?
}

fn live_environment_probe() -> Result<game_detect::EnvironmentProbe, LauncherError> {
    Ok(game_detect::EnvironmentProbe {
        steam_root: game_detect::read_steam_root_from_registry(),
        active_user: game_detect::read_active_steam_user_from_registry(),
        config_path: game_detect::default_wrc4_config_path()?,
        settings_path: settings::default_settings_path()?,
        steam_running: game_detect::is_steam_process_running(),
    })
}

#[tauri::command]
async fn detect_environment(app: tauri::AppHandle) -> Result<EnvironmentStatus, LauncherError> {
    run_blocking(move || {
        let state = app.state::<AppState>();
        let _op = state.try_begin_op()?;
        let probe = live_environment_probe()?;
        let status = {
            let _settings_guard = state.lock_settings()?;
            game_detect::detect_environment_with(&probe)?
        };
        state.pin_paths(
            status.game_dir.as_deref().map(PathBuf::from),
            Some(PathBuf::from(&status.config_path)),
        )?;
        Ok(status)
    })
    .await
}

#[tauri::command]
async fn set_manual_game_dir(
    path: String,
    app: tauri::AppHandle,
) -> Result<EnvironmentStatus, LauncherError> {
    run_blocking(move || {
        let state = app.state::<AppState>();
        let _op = state.try_begin_op()?;
        let probe = live_environment_probe()?;
        let status = {
            let _settings_guard = state.lock_settings()?;
            game_detect::set_manual_game_dir_with(&path, &probe)?
        };
        state.pin_paths(
            status.game_dir.as_deref().map(PathBuf::from),
            Some(PathBuf::from(&status.config_path)),
        )?;
        Ok(status)
    })
    .await
}

#[tauri::command]
async fn read_config_ini(app: tauri::AppHandle) -> Result<Wrc4Config, LauncherError> {
    run_blocking(move || {
        let state = app.state::<AppState>();
        let config_path = resolve_or_pin_config_path(&state)?;
        config_ini::read_config_ini_at(&config_path)
    })
    .await
}

#[tauri::command]
async fn write_config_ini(
    app: tauri::AppHandle,
    config: Wrc4Config,
    is_read_only: bool,
) -> Result<ConfigSaveResult, LauncherError> {
    run_blocking(move || {
        let state = app.state::<AppState>();
        let _op = state.try_begin_op()?;
        let config_path = resolve_or_pin_config_path(&state)?;
        if win32_raii::is_wrc4_process_running()? {
            return Err(LauncherError::new(
                ErrorCode::GameRunning,
                "Close WRC 4 before saving Config.ini",
            ));
        }
        let roaming = game_detect::default_roaming_appdata_dir()?;
        let backup_path = roaming
            .join("WRC4-Launcher")
            .join("backups")
            .join("Config.ini.bak");
        let legacy_backup_path = roaming
            .join("Milestone")
            .join("WRC4")
            .join("Config.ini.bak");
        let steam_root = game_detect::read_steam_root_from_registry();
        let active_user = game_detect::read_active_steam_user_from_registry();
        let cloud_warning =
            game_detect::steam_cloud_warning_for_root(steam_root.as_deref(), active_user);
        config_ini::write_config_ini_at_with_backup(
            &config_path,
            &backup_path,
            Some(&legacy_backup_path),
            &config,
            is_read_only,
            cloud_warning,
        )
    })
    .await
}

pub(crate) fn open_launcher_target_with<C, O>(
    state: &AppState,
    target: LauncherOpenTarget,
    config_path_fn: C,
    open_fn: O,
) -> Result<(), LauncherError>
where
    C: FnOnce() -> Result<PathBuf, LauncherError>,
    O: FnOnce(&Path) -> Result<(), LauncherError>,
{
    let target_path = match target {
        LauncherOpenTarget::GameDir => {
            let dir = require_pinned_game_dir(state)?;
            if !dir.is_dir() {
                return Err(LauncherError::new(
                    ErrorCode::NotFound,
                    "Game directory does not exist",
                )
                .with_detail(dir.display().to_string()));
            }
            dir
        }
        LauncherOpenTarget::ConfigDir => {
            let cfg_path = config_path_fn()?;
            let dir = cfg_path.parent().map(Path::to_path_buf).ok_or_else(|| {
                LauncherError::new(ErrorCode::NotFound, "Config directory does not exist")
            })?;
            if !dir.is_dir() {
                return Err(LauncherError::new(
                    ErrorCode::NotFound,
                    "Milestone\\WRC4 directory does not exist",
                )
                .with_detail(dir.display().to_string()));
            }
            dir
        }
        LauncherOpenTarget::DxvkLog => {
            let dir = require_pinned_game_dir(state)?;
            let log_path = dir.join("WRC4_d3d9.log");
            if !log_path.is_file() {
                return Err(LauncherError::new(
                    ErrorCode::NotFound,
                    "WRC4_d3d9.log does not exist yet (launch the game with DXVK first)",
                )
                .with_detail(log_path.display().to_string()));
            }
            log_path
        }
    };
    open_fn(&target_path)
}

#[tauri::command]
async fn open_launcher_target(
    app: tauri::AppHandle,
    target: LauncherOpenTarget,
) -> Result<(), LauncherError> {
    run_blocking(move || {
        let state = app.state::<AppState>();
        open_launcher_target_with(
            &state,
            target,
            game_detect::default_wrc4_config_path,
            win32_raii::open_path_in_shell,
        )
    })
    .await
}

pub(crate) fn format_startup_error(err: &dyn std::fmt::Display) -> String {
    format!(
        "WRC 4 Launcher failed to start.\n\nEnsure Microsoft Edge WebView2 Runtime is installed and up to date.\n\nDetails: {err}"
    )
}

pub fn run() {
    if let Err(err) = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(AppState::new())
        .invoke_handler(tauri::generate_handler![
            detect_environment,
            set_manual_game_dir,
            read_config_ini,
            write_config_ini,
            graphics::probe_graphics_status,
            graphics::set_graphics_preferences,
            graphics::install_dxvk,
            graphics::save_dxvk_config,
            graphics::import_dgvoodoo2,
            graphics::remove_d3d9_wrapper,
            open_launcher_target,
            firewall::query_firewall_status,
            firewall::apply_firewall_rules,
            launch::probe_cpu_topology,
            launch::launch_wrc4,
            launch::set_post_launch_behavior,
            launch::apply_post_launch_behavior,
            save_snapshots::list_save_snapshots,
            save_snapshots::create_save_snapshot,
            save_snapshots::restore_save_snapshot,
            save_snapshots::delete_save_snapshot,
            staging::get_staging_status,
            staging::stage_mod_file,
            staging::restore_vanilla_file,
            game_tweaks::get_game_tweaks_status,
            game_tweaks::apply_game_tweaks,
            game_tweaks::reset_game_tweaks,
            asi::get_asi_status,
            asi::deploy_asi_proxy,
            asi::set_skip_stock_dialog,
            asi::remove_asi_proxy,
        ])
        .run(tauri::generate_context!())
    {
        let msg = format_startup_error(&err);
        eprintln!("{msg}");
        #[cfg(all(windows, not(debug_assertions)))]
        {
            use windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
            use windows::core::{PCWSTR, w};
            let text_w: Vec<u16> = msg.encode_utf16().chain(std::iter::once(0)).collect();
            // SAFETY: `text_w` is NUL-terminated UTF-16 and `w!(...)` is a static wide literal.
            unsafe {
                MessageBoxW(
                    None,
                    PCWSTR(text_w.as_ptr()),
                    w!("WRC 4 Launcher — Startup Error"),
                    MB_OK | MB_ICONERROR,
                );
            }
        }
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn rejects_unc_and_verbatim_unc_paths() {
        let unc_inputs = [
            r"\\server\share\WRC 4",
            r"\\?\UNC\server\share\WRC 4",
            r"\\?\unc\server\share\WRC 4",
            "//server/share/WRC 4",
            r"\\.\PhysicalDrive0",
        ];

        for raw in unc_inputs {
            let err = reject_unc_path(Path::new(raw)).expect_err(raw);
            assert_eq!(err.code, ErrorCode::InvalidGameDir, "path: {raw}");

            let err = canonicalize_local_path(raw).expect_err(raw);
            assert_eq!(err.code, ErrorCode::InvalidGameDir, "path: {raw}");
        }
    }

    #[test]
    fn allows_local_drive_and_verbatim_disk_paths() {
        assert!(reject_unc_path(Path::new(r"C:\Games\WRC 4")).is_ok());
        assert!(reject_unc_path(Path::new(r"\\?\C:\Games\WRC 4")).is_ok());

        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let temp_dir = std::env::temp_dir().join(format!(
            "wrc4_launcher_local_path_{}_{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&temp_dir).expect("create temp dir");

        let canonical = canonicalize_local_path(&temp_dir.to_string_lossy())
            .expect("local temp dir should canonicalize");
        assert!(canonical.is_absolute());
        assert!(reject_unc_path(&canonical).is_ok());

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn validate_relative_path_rejects_non_normal_segments() {
        let invalid = [
            "",
            "   ",
            "../Data.mix",
            r"Tracks\..\Data.mix",
            r"\Data.mix",
            "/Data.mix",
            r"C:\Data.mix",
            "C:Data.mix",
            "./Data.mix",
            r"Tracks\.\Finland.mix",
            "Tracks//Finland.mix",
            "Tracks/",
            r"\\server\share\Data.mix",
            "Saves/foo:stream",
            "foo.bak ",
            "foo.",
            "CON .txt",
        ];

        for raw in invalid {
            assert!(
                validate_relative_path(raw).is_err(),
                "expected rejection for `{raw}`"
            );
        }

        assert_eq!(
            validate_relative_path("Data.mix").expect("valid Data.mix"),
            PathBuf::from("Data.mix")
        );
        assert_eq!(
            validate_relative_path(r"Tracks\Finland.mix").expect("valid Tracks path"),
            PathBuf::from("Tracks").join("Finland.mix")
        );
        assert_eq!(
            validate_relative_path("dxvk-2.7.1/x32/d3d9.dll").expect("valid archive path"),
            PathBuf::from("dxvk-2.7.1").join("x32").join("d3d9.dll")
        );
    }

    #[test]
    fn app_state_pins_and_reads_paths_safely() {
        let state = AppState::new();
        assert_eq!(
            state.snapshot().expect("initial snapshot"),
            PinnedPaths::default()
        );

        let game = PathBuf::from(r"C:\Games\WRC 4");
        let cfg = PathBuf::from(r"C:\Users\Test\AppData\Roaming\Milestone\WRC4\Config.ini");
        state
            .pin_paths(Some(game.clone()), Some(cfg.clone()))
            .expect("pin paths");
        assert_eq!(
            state.snapshot().expect("snapshot after pin"),
            PinnedPaths {
                game_dir: Some(game),
                config_path: Some(cfg),
            }
        );

        let updated_game = PathBuf::from(r"D:\Games\WRC 4");
        state
            .set_game_dir(updated_game.clone())
            .expect("update game_dir");
        assert_eq!(
            state.snapshot().expect("snapshot after update").game_dir,
            Some(updated_game)
        );
    }

    #[test]
    fn validate_absolute_local_dir_rejects_relative_and_unc_and_strips_verbatim() {
        let rel_err = validate_absolute_local_dir(".").expect_err("relative dot");
        assert_eq!(rel_err.code, ErrorCode::InvalidGameDir);

        let parent_err = validate_absolute_local_dir(r"..\WRC 4").expect_err("relative parent");
        assert_eq!(parent_err.code, ErrorCode::InvalidGameDir);

        let unc_err = validate_absolute_local_dir(r"\\server\share\WRC 4").expect_err("unc path");
        assert_eq!(unc_err.code, ErrorCode::InvalidGameDir);

        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let temp_dir =
            std::env::temp_dir().join(format!("wrc4_abs_dir_{}_{nanos}", std::process::id()));
        std::fs::create_dir_all(&temp_dir).expect("create temp dir");

        let validated =
            validate_absolute_local_dir(&temp_dir.to_string_lossy()).expect("valid local dir");
        assert!(validated.is_absolute());
        assert!(!validated.to_string_lossy().starts_with(r"\\?\"));

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn resolve_or_pin_config_path_pins_fallback_without_detect_environment() {
        let state = AppState::new();
        let fallback = PathBuf::from(r"C:\Temp\Milestone\WRC4\Config.ini");

        let resolved1 = resolve_or_pin_config_path_with(&state, || Ok(fallback.clone()))
            .expect("resolve fallback");
        assert_eq!(resolved1, fallback);
        assert_eq!(
            state.snapshot().expect("snapshot").config_path,
            Some(fallback.clone())
        );

        let resolved2 = resolve_or_pin_config_path_with(&state, || {
            Err(LauncherError::new(
                ErrorCode::ConfigNotFound,
                "fallback must not be called when already pinned",
            ))
        })
        .expect("reuse pinned path");
        assert_eq!(resolved2, fallback);
    }

    #[test]
    fn run_blocking_preserves_ok_err_and_maps_panic_to_win32_api_error() {
        let ok = tauri::async_runtime::block_on(run_blocking(|| Ok(42))).expect("ok result");
        assert_eq!(ok, 42);

        let propagated =
            tauri::async_runtime::block_on(run_blocking(|| -> Result<(), LauncherError> {
                Err(LauncherError::new(ErrorCode::GameNotFound, "missing game")
                    .with_detail("custom"))
            }))
            .expect_err("inner LauncherError must propagate");
        assert_eq!(propagated.code, ErrorCode::GameNotFound);
        assert_eq!(propagated.message, "missing game");
        assert_eq!(propagated.detail.as_deref(), Some("custom"));

        let panicked =
            tauri::async_runtime::block_on(run_blocking(|| -> Result<(), LauncherError> {
                panic!("worker exploded")
            }))
            .expect_err("panic must map to LauncherError");
        assert_eq!(panicked.code, ErrorCode::Win32ApiError);
        assert_eq!(panicked.message, "Background task failed");
        assert!(
            panicked
                .detail
                .as_deref()
                .is_some_and(|detail| detail.contains("worker exploded")),
            "unexpected panic detail: {:?}",
            panicked.detail
        );
    }

    #[test]
    fn format_startup_error_mentions_webview2_and_error_details() {
        let msg = format_startup_error(&"missing runtime");
        assert!(msg.contains("WebView2 Runtime"));
        assert!(msg.contains("missing runtime"));
    }

    #[test]
    fn path_validators_and_state_guards_reject_invalid_inputs_and_poisoned_lock() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let temp_dir =
            std::env::temp_dir().join(format!("wrc4_lib_neg_{}_{nanos}", std::process::id()));
        std::fs::create_dir_all(&temp_dir).expect("create temp dir");
        let missing_file = temp_dir.join("missing.mix");

        for bad_file in [
            "",
            "   ",
            "C:\\Games\\bad\n.mix",
            r"relative\file.mix",
            r"\\server\share\file.mix",
            &missing_file.to_string_lossy(),
            &temp_dir.to_string_lossy(),
        ] {
            let err = validate_absolute_local_file(bad_file).expect_err(bad_file);
            assert_eq!(err.code, ErrorCode::InvalidGameDir);
        }

        let ctrl_rel = validate_relative_path("Tracks\\Fin\nland.mix")
            .expect_err("control chars in relative path");
        assert_eq!(ctrl_rel.code, ErrorCode::InvalidGameDir);

        let empty_state = AppState::new();
        assert_eq!(
            require_pinned_game_dir(&empty_state)
                .expect_err("unpinned game dir")
                .code,
            ErrorCode::GameNotFound
        );

        let propagated = resolve_or_pin_config_path_with(&empty_state, || {
            Err(LauncherError::new(
                ErrorCode::ConfigNotFound,
                "APPDATA missing",
            ))
        })
        .expect_err("fallback error propagates");
        assert_eq!(propagated.code, ErrorCode::ConfigNotFound);

        let poisoned = AppState::new();
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _guard = poisoned.pinned.write().expect("lock");
            panic!("poison lock");
        }));
        assert_eq!(
            poisoned.snapshot().expect_err("poisoned read").code,
            ErrorCode::Win32ApiError
        );
        assert_eq!(
            poisoned
                .set_game_dir(temp_dir.clone())
                .expect_err("poisoned write")
                .code,
            ErrorCode::Win32ApiError
        );

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn open_launcher_target_returns_not_found_when_missing() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let temp_dir =
            std::env::temp_dir().join(format!("wrc4_open_target_{}_{nanos}", std::process::id()));
        std::fs::create_dir_all(&temp_dir).expect("mkdir");

        let state = AppState::new();
        state.set_game_dir(temp_dir.clone()).expect("pin");

        let missing_log = open_launcher_target_with(
            &state,
            crate::dto::LauncherOpenTarget::DxvkLog,
            || Ok(temp_dir.join("Milestone").join("WRC4").join("Config.ini")),
            |_| Ok(()),
        )
        .expect_err("missing WRC4_d3d9.log must return NotFound");
        assert_eq!(missing_log.code, ErrorCode::NotFound);

        let missing_cfg_dir = open_launcher_target_with(
            &state,
            crate::dto::LauncherOpenTarget::ConfigDir,
            || Ok(temp_dir.join("Milestone").join("WRC4").join("Config.ini")),
            |_| Ok(()),
        )
        .expect_err("missing Milestone\\WRC4 must return NotFound");
        assert_eq!(missing_cfg_dir.code, ErrorCode::NotFound);

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn app_state_try_begin_op_rejects_concurrent_and_releases_on_drop() {
        let state = AppState::new();
        let first = state.try_begin_op().expect("first op acquires guard");
        let second = state
            .try_begin_op()
            .expect_err("second concurrent op must be rejected");
        assert_eq!(second.code, ErrorCode::StagingConflict);
        assert!(second.recoverable);

        drop(first);

        let third = state
            .try_begin_op()
            .expect("op succeeds again after guard drops");
        drop(third);
    }
}
