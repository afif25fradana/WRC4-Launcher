pub mod dto;
pub mod error;
pub mod settings;
pub mod win32_raii;

use std::path::{Component, Path, PathBuf, Prefix};
use std::sync::RwLock;

use crate::error::{ErrorCode, LauncherError};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PinnedPaths {
    pub game_dir: Option<PathBuf>,
    pub config_path: Option<PathBuf>,
}

#[derive(Debug, Default)]
pub struct AppState {
    pinned: RwLock<PinnedPaths>,
}

impl AppState {
    pub fn new() -> Self {
        Self::default()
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

pub fn validate_relative_path(raw: &str) -> Result<PathBuf, LauncherError> {
    if raw.trim().is_empty() || raw.chars().any(char::is_control) {
        return Err(LauncherError::new(
            ErrorCode::InvalidGameDir,
            "Relative path must not be empty or contain control characters",
        ));
    }

    if raw
        .split(['\\', '/'])
        .any(|seg| seg.is_empty() || seg == "." || seg == "..")
    {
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

pub fn run() {
    if let Err(err) = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(AppState::new())
        .run(tauri::generate_context!())
    {
        eprintln!("error while running WRC4-Launcher: {err}");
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
}
