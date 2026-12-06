use std::ffi::OsStr;
use std::fs::OpenOptions;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};

use crate::dto::{AffinityMode, DxvkSettings};
use crate::error::{ErrorCode, LauncherError};

pub const SETTINGS_SCHEMA_VERSION: u32 = 1;

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LauncherSettings {
    pub schema_version: u32,
    pub manual_game_dir: Option<String>,
    pub preferred_affinity_mode: AffinityMode,
    pub last_dxvk_settings: DxvkSettings,
}

impl Default for LauncherSettings {
    fn default() -> Self {
        Self {
            schema_version: SETTINGS_SCHEMA_VERSION,
            manual_game_dir: None,
            preferred_affinity_mode: AffinityMode::Default,
            last_dxvk_settings: DxvkSettings::default(),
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

pub fn load_from_path(path: &Path) -> Result<LauncherSettings, LauncherError> {
    let raw = match std::fs::read_to_string(path) {
        Ok(content) => content,
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(LauncherSettings::default()),
        Err(err) => {
            return Err(LauncherError::new(
                ErrorCode::ConfigParseFailed,
                "Failed to read settings.json",
            )
            .with_detail(err.to_string()));
        }
    };

    let parsed: LauncherSettings = serde_json::from_str(&raw).map_err(|err| {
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

    Ok(parsed)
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

    let parent = path.parent().ok_or_else(|| {
        LauncherError::new(
            ErrorCode::ConfigWriteFailed,
            "Settings path has no parent directory",
        )
    })?;
    std::fs::create_dir_all(parent).map_err(|err| {
        LauncherError::new(
            ErrorCode::ConfigWriteFailed,
            "Failed to create settings directory",
        )
        .with_detail(err.to_string())
    })?;

    let serialized = serde_json::to_string_pretty(settings).map_err(|err| {
        LauncherError::new(
            ErrorCode::ConfigWriteFailed,
            "Failed to serialize settings.json",
        )
        .with_detail(err.to_string())
    })?;

    let seq = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let file_name = path
        .file_name()
        .and_then(OsStr::to_str)
        .unwrap_or("settings.json");
    let tmp_path = parent.join(format!("{file_name}.tmp.{}.{seq}", std::process::id()));

    let write_result = (|| -> Result<(), std::io::Error> {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp_path)?;
        file.write_all(serialized.as_bytes())?;
        file.sync_all()?;
        Ok(())
    })();

    if let Err(err) = write_result {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(LauncherError::new(
            ErrorCode::ConfigWriteFailed,
            "Failed to write temporary settings file",
        )
        .with_detail(err.to_string()));
    }

    if let Err(err) = std::fs::rename(&tmp_path, path) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(LauncherError::new(
            ErrorCode::ConfigWriteFailed,
            "Failed to replace settings.json atomically",
        )
        .with_detail(err.to_string()));
    }

    Ok(())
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
                    "enableGraphicsPipelineLibrary": "Auto"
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
}
