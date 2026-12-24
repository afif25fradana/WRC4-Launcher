use std::ffi::OsString;
use std::fs::OpenOptions;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

use windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_READONLY;

use crate::dto::{ConfigSaveResult, Wrc4Config};
use crate::error::{ErrorCode, LauncherError};
use crate::win32_raii::{
    FileReadOnlyGuard, TempFileGuard, get_file_attributes, next_temp_path, read_file_bounded,
    reject_reparse_point, replace_file_atomic, set_file_attributes,
};

const MAX_CONFIG_INI_BYTES: u64 = 1_048_576;

const READ_ONLY_WARNING: &str =
    "CANNOTSAVECONFIG: Config.ini is marked Read-Only; in-game settings changes will not persist.";

#[derive(Debug, Clone, PartialEq, Eq)]
enum IniLine {
    Raw(String),
    Section {
        raw_name: String,
        section_lower: String,
    },
    KeyValue {
        section_lower: String,
        raw_key: String,
        key_lower: String,
        separator: String,
        raw_value: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedConfigIni {
    lines: Vec<IniLine>,
    trailing_crlf: bool,
}

impl ParsedConfigIni {
    pub fn default_template() -> Self {
        let kv = |sec: &str, key: &str, val: &str| IniLine::KeyValue {
            section_lower: sec.to_string(),
            raw_key: key.to_string(),
            key_lower: key.to_ascii_lowercase(),
            separator: "=".to_string(),
            raw_value: val.to_string(),
        };
        let sec = |name: &str| IniLine::Section {
            raw_name: name.to_string(),
            section_lower: name.to_ascii_lowercase(),
        };

        Self {
            lines: vec![
                sec("Language"),
                kv("language", "LanguageID", "1"),
                IniLine::Raw(String::new()),
                sec("Video Configuration"),
                kv("video configuration", "DeviceID", "0"),
                kv("video configuration", "WideScreen", "1"),
                kv("video configuration", "Windowed", "0"),
                kv("video configuration", "TripleMonitor", "0"),
                kv("video configuration", "VSync", "0"),
                kv("video configuration", "MultisampleQuality", "0"),
                kv("video configuration", "Width", "800"),
                kv("video configuration", "Height", "600"),
                kv("video configuration", "RefreshRate", "60"),
                IniLine::Raw(String::new()),
                sec("Audio Configuration"),
                kv("audio configuration", "DeviceID", "0"),
                kv("audio configuration", "Voices", "32"),
                kv("audio configuration", "Mute", "0"),
                kv("audio configuration", "Speakers", "Stereo"),
            ],
            trailing_crlf: false,
        }
    }
}

impl Default for ParsedConfigIni {
    fn default() -> Self {
        Self::default_template()
    }
}

fn parse_ini_bool(raw: &str, key: &str) -> Result<bool, LauncherError> {
    match raw.trim() {
        "1" => Ok(true),
        "0" => Ok(false),
        other if other.eq_ignore_ascii_case("true") => Ok(true),
        other if other.eq_ignore_ascii_case("false") => Ok(false),
        other => Err(LauncherError::new(
            ErrorCode::ConfigParseFailed,
            format!("Invalid boolean value for {key}: {other}"),
        )),
    }
}

fn parse_ini_u32(raw: &str, key: &str) -> Result<u32, LauncherError> {
    raw.trim().parse::<u32>().map_err(|err| {
        LauncherError::new(
            ErrorCode::ConfigParseFailed,
            format!("Invalid integer value for {key}: {raw}"),
        )
        .with_detail(err.to_string())
    })
}

fn find_key<'a>(lines: &'a [IniLine], section: &str, key: &str) -> Result<&'a str, LauncherError> {
    lines
        .iter()
        .find_map(|line| match line {
            IniLine::KeyValue {
                section_lower,
                key_lower,
                raw_value,
                ..
            } if section_lower == section && key_lower == key => Some(raw_value.as_str()),
            _ => None,
        })
        .ok_or_else(|| {
            LauncherError::new(
                ErrorCode::ConfigParseFailed,
                format!("Missing required Config.ini key [{section}] {key}"),
            )
        })
}

pub fn parse_config_ini(raw_bytes: &[u8]) -> Result<(ParsedConfigIni, Wrc4Config), LauncherError> {
    let text = std::str::from_utf8(raw_bytes).map_err(|err| {
        LauncherError::new(
            ErrorCode::ConfigParseFailed,
            "Config.ini is not valid UTF-8",
        )
        .with_detail(err.to_string())
    })?;
    let text = text.strip_prefix('\u{FEFF}').unwrap_or(text);
    let trailing_crlf = text.ends_with('\n');
    let body = if trailing_crlf {
        text.strip_suffix("\r\n")
            .or_else(|| text.strip_suffix('\n'))
            .unwrap_or(text)
    } else {
        text
    };

    let mut lines = Vec::new();
    let mut current_section: Option<String> = None;

    for raw_line in body.split('\n') {
        let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
        let trimmed = line.trim();

        if trimmed.is_empty() || trimmed.starts_with(';') || trimmed.starts_with('#') {
            lines.push(IniLine::Raw(line.to_string()));
            continue;
        }

        if trimmed.starts_with('[') && trimmed.ends_with(']') && trimmed.len() >= 2 {
            let raw_name = trimmed[1..trimmed.len() - 1].trim().to_string();
            if raw_name.is_empty() {
                return Err(LauncherError::new(
                    ErrorCode::ConfigParseFailed,
                    "Empty section header in Config.ini",
                ));
            }
            let section_lower = raw_name.to_ascii_lowercase();
            current_section = Some(section_lower.clone());
            lines.push(IniLine::Section {
                raw_name,
                section_lower,
            });
            continue;
        }

        let Some((left, right)) = line.split_once('=') else {
            return Err(LauncherError::new(
                ErrorCode::ConfigParseFailed,
                "Malformed line in Config.ini",
            )
            .with_detail(line.to_string()));
        };

        let Some(ref section_lower) = current_section else {
            return Err(LauncherError::new(
                ErrorCode::ConfigParseFailed,
                "Key-value pair found before any section header in Config.ini",
            )
            .with_detail(line.to_string()));
        };

        let left_trimmed_end = left.trim_end();
        let raw_key = left_trimmed_end.trim_start().to_string();
        if raw_key.is_empty() {
            return Err(LauncherError::new(
                ErrorCode::ConfigParseFailed,
                "Empty key name in Config.ini",
            ));
        }
        let eq_prefix = &left[left_trimmed_end.len()..];
        let right_ws_len = right.len() - right.trim_start().len();
        let separator = format!("{eq_prefix}={}", &right[..right_ws_len]);
        let raw_value = right.trim().to_string();
        let key_lower = raw_key.to_ascii_lowercase();

        lines.push(IniLine::KeyValue {
            section_lower: section_lower.clone(),
            raw_key,
            key_lower,
            separator,
            raw_value,
        });
    }

    let config = Wrc4Config {
        language_id: parse_ini_u32(find_key(&lines, "language", "languageid")?, "LanguageID")?,
        video_device_id: parse_ini_u32(
            find_key(&lines, "video configuration", "deviceid")?,
            "Video DeviceID",
        )?,
        wide_screen: parse_ini_bool(
            find_key(&lines, "video configuration", "widescreen")?,
            "WideScreen",
        )?,
        windowed: parse_ini_bool(
            find_key(&lines, "video configuration", "windowed")?,
            "Windowed",
        )?,
        triple_monitor: parse_ini_bool(
            find_key(&lines, "video configuration", "triplemonitor")?,
            "TripleMonitor",
        )?,
        v_sync: parse_ini_bool(find_key(&lines, "video configuration", "vsync")?, "VSync")?,
        multisample_quality: parse_ini_u32(
            find_key(&lines, "video configuration", "multisamplequality")?,
            "MultisampleQuality",
        )?,
        width: parse_ini_u32(find_key(&lines, "video configuration", "width")?, "Width")?,
        height: parse_ini_u32(find_key(&lines, "video configuration", "height")?, "Height")?,
        refresh_rate: parse_ini_u32(
            find_key(&lines, "video configuration", "refreshrate")?,
            "RefreshRate",
        )?,
        audio_device_id: parse_ini_u32(
            find_key(&lines, "audio configuration", "deviceid")?,
            "Audio DeviceID",
        )?,
        voices: parse_ini_u32(find_key(&lines, "audio configuration", "voices")?, "Voices")?,
        mute: parse_ini_bool(find_key(&lines, "audio configuration", "mute")?, "Mute")?,
        speakers: find_key(&lines, "audio configuration", "speakers")?.to_string(),
    };

    Ok((
        ParsedConfigIni {
            lines,
            trailing_crlf,
        },
        config,
    ))
}

fn validate_config_for_write(config: &Wrc4Config) -> Result<(), LauncherError> {
    if config.width == 0 || config.height == 0 || config.refresh_rate == 0 {
        return Err(LauncherError::new(
            ErrorCode::ConfigWriteFailed,
            "Width, Height, and RefreshRate must be greater than zero",
        ));
    }
    if !matches!(config.multisample_quality, 0 | 2 | 4 | 6) {
        return Err(LauncherError::new(
            ErrorCode::ConfigWriteFailed,
            "MultisampleQuality must be 0, 2, 4, or 6",
        ));
    }
    if config.speakers.chars().any(char::is_control) {
        return Err(LauncherError::new(
            ErrorCode::ConfigWriteFailed,
            "Speakers value must not contain control or newline characters",
        ));
    }
    Ok(())
}

fn updated_field_value(section: &str, key: &str, config: &Wrc4Config) -> Option<String> {
    let b = |v: bool| if v { "1" } else { "0" }.to_string();
    match (section, key) {
        ("language", "languageid") => Some(config.language_id.to_string()),
        ("video configuration", "deviceid") => Some(config.video_device_id.to_string()),
        ("video configuration", "widescreen") => Some(b(config.wide_screen)),
        ("video configuration", "windowed") => Some(b(config.windowed)),
        ("video configuration", "triplemonitor") => Some(b(config.triple_monitor)),
        ("video configuration", "vsync") => Some(b(config.v_sync)),
        ("video configuration", "multisamplequality") => {
            Some(config.multisample_quality.to_string())
        }
        ("video configuration", "width") => Some(config.width.to_string()),
        ("video configuration", "height") => Some(config.height.to_string()),
        ("video configuration", "refreshrate") => Some(config.refresh_rate.to_string()),
        ("audio configuration", "deviceid") => Some(config.audio_device_id.to_string()),
        ("audio configuration", "voices") => Some(config.voices.to_string()),
        ("audio configuration", "mute") => Some(b(config.mute)),
        ("audio configuration", "speakers") => Some(config.speakers.clone()),
        _ => None,
    }
}

pub fn serialize_config_ini(
    parsed: &ParsedConfigIni,
    config: &Wrc4Config,
) -> Result<Vec<u8>, LauncherError> {
    validate_config_for_write(config)?;

    let mut rendered_lines = Vec::with_capacity(parsed.lines.len());
    for line in &parsed.lines {
        match line {
            IniLine::Raw(raw) => rendered_lines.push(raw.clone()),
            IniLine::Section { raw_name, .. } => rendered_lines.push(format!("[{raw_name}]")),
            IniLine::KeyValue {
                section_lower,
                raw_key,
                key_lower,
                separator,
                raw_value,
            } => {
                let val = updated_field_value(section_lower, key_lower, config)
                    .unwrap_or_else(|| raw_value.clone());
                rendered_lines.push(format!("{raw_key}{separator}{val}"));
            }
        }
    }

    let mut out = rendered_lines.join("\r\n");
    if parsed.trailing_crlf {
        out.push_str("\r\n");
    }
    Ok(out.into_bytes())
}

pub fn read_config_ini_at(config_path: &Path) -> Result<Wrc4Config, LauncherError> {
    reject_reparse_point(config_path, ErrorCode::ConfigParseFailed)?;
    match std::fs::symlink_metadata(config_path) {
        Ok(_) => {}
        Err(err) if err.kind() == ErrorKind::NotFound => {
            return Err(
                LauncherError::new(ErrorCode::ConfigNotFound, "Config.ini does not exist")
                    .with_detail(config_path.display().to_string()),
            );
        }
        Err(err) => {
            return Err(LauncherError::new(
                ErrorCode::ConfigParseFailed,
                "Failed to inspect Config.ini",
            )
            .with_detail(err.to_string()));
        }
    }
    let raw = read_file_bounded(
        config_path,
        MAX_CONFIG_INI_BYTES,
        ErrorCode::ConfigParseFailed,
    )?;

    parse_config_ini(&raw).map(|(_, cfg)| cfg)
}

fn backup_path_for(config_path: &Path) -> PathBuf {
    let mut os = OsString::from(config_path.as_os_str());
    os.push(".bak");
    PathBuf::from(os)
}

fn write_temp_synced(tmp_path: &Path, bytes: &[u8]) -> Result<TempFileGuard, LauncherError> {
    let guard = TempFileGuard::new(tmp_path.to_path_buf());
    let write_res = (|| -> Result<(), std::io::Error> {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(tmp_path)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        Ok(())
    })();

    if let Err(err) = write_res {
        return Err(LauncherError::new(
            ErrorCode::ConfigWriteFailed,
            "Failed to write temporary config file",
        )
        .with_detail(err.to_string()));
    }
    Ok(guard)
}

pub fn create_or_refresh_baseline_backup(
    config_path: &Path,
    overwrite: bool,
) -> Result<bool, LauncherError> {
    let bak_path = backup_path_for(config_path);
    create_or_refresh_baseline_backup_at(config_path, &bak_path, None, overwrite)
}

pub fn create_or_refresh_baseline_backup_at(
    config_path: &Path,
    backup_path: &Path,
    legacy_backup_path: Option<&Path>,
    overwrite: bool,
) -> Result<bool, LauncherError> {
    reject_reparse_point(config_path, ErrorCode::ConfigWriteFailed)?;
    reject_reparse_point(backup_path, ErrorCode::ConfigWriteFailed)?;
    if let Some(legacy_path) = legacy_backup_path {
        reject_reparse_point(legacy_path, ErrorCode::ConfigWriteFailed)?;
    }

    if backup_path.is_file() && !overwrite {
        return Ok(false);
    }

    let parent = backup_path.parent().ok_or_else(|| {
        LauncherError::new(
            ErrorCode::ConfigWriteFailed,
            "Backup path has no parent directory",
        )
    })?;
    std::fs::create_dir_all(parent).map_err(|err| {
        LauncherError::new(
            ErrorCode::ConfigWriteFailed,
            "Failed to create backup directory",
        )
        .with_detail(err.to_string())
    })?;

    if !overwrite
        && !backup_path.is_file()
        && let Some(legacy_path) = legacy_backup_path.filter(|p| p.is_file())
    {
        let legacy_bytes = read_file_bounded(
            legacy_path,
            MAX_CONFIG_INI_BYTES,
            ErrorCode::ConfigWriteFailed,
        )?;
        crate::win32_raii::write_bytes_atomic(
            backup_path,
            &legacy_bytes,
            ErrorCode::ConfigWriteFailed,
        )?;
        return Ok(true);
    }

    match std::fs::symlink_metadata(config_path) {
        Ok(_) => {}
        Err(err) if err.kind() == ErrorKind::NotFound => {
            return Err(LauncherError::new(
                ErrorCode::ConfigNotFound,
                "Config.ini does not exist for backup",
            ));
        }
        Err(err) => {
            return Err(LauncherError::new(
                ErrorCode::ConfigWriteFailed,
                "Failed to inspect Config.ini for backup",
            )
            .with_detail(err.to_string()));
        }
    }
    let pre_edit_bytes = read_file_bounded(
        config_path,
        MAX_CONFIG_INI_BYTES,
        ErrorCode::ConfigWriteFailed,
    )?;

    let tmp_path = next_temp_path(backup_path, ErrorCode::ConfigWriteFailed)?;
    let mut tmp_guard = write_temp_synced(&tmp_path, &pre_edit_bytes)?;

    if backup_path.is_file() {
        let _ro_guard = FileReadOnlyGuard::clear_if_readonly(backup_path)?;
        replace_file_atomic(backup_path, tmp_guard.path())?;
        tmp_guard.disarm();
    } else {
        std::fs::rename(tmp_guard.path(), backup_path).map_err(|err| {
            LauncherError::new(
                ErrorCode::ConfigWriteFailed,
                "Failed to create baseline Config.ini.bak",
            )
            .with_detail(err.to_string())
        })?;
        tmp_guard.disarm();
    }

    Ok(true)
}

pub fn write_config_ini_at(
    config_path: &Path,
    config: &Wrc4Config,
    is_read_only: bool,
    steam_cloud_warning: Option<String>,
) -> Result<ConfigSaveResult, LauncherError> {
    let bak_path = backup_path_for(config_path);
    write_config_ini_at_with_backup(
        config_path,
        &bak_path,
        None,
        config,
        is_read_only,
        steam_cloud_warning,
    )
}

pub fn write_config_ini_at_with_backup(
    config_path: &Path,
    backup_path: &Path,
    legacy_backup_path: Option<&Path>,
    config: &Wrc4Config,
    is_read_only: bool,
    steam_cloud_warning: Option<String>,
) -> Result<ConfigSaveResult, LauncherError> {
    write_config_ini_with_ops_and_backup(
        config_path,
        backup_path,
        legacy_backup_path,
        config,
        is_read_only,
        steam_cloud_warning,
        replace_file_atomic,
        set_file_attributes,
    )
}

#[cfg(test)]
pub(crate) fn write_config_ini_with_replacer<F>(
    config_path: &Path,
    config: &Wrc4Config,
    is_read_only: bool,
    steam_cloud_warning: Option<String>,
    replace_fn: F,
) -> Result<ConfigSaveResult, LauncherError>
where
    F: FnOnce(&Path, &Path) -> Result<(), LauncherError>,
{
    let bak_path = backup_path_for(config_path);
    write_config_ini_with_ops_and_backup(
        config_path,
        &bak_path,
        None,
        config,
        is_read_only,
        steam_cloud_warning,
        replace_fn,
        set_file_attributes,
    )
}

#[allow(clippy::too_many_arguments)]
fn write_config_ini_with_ops_and_backup<F, S>(
    config_path: &Path,
    backup_path: &Path,
    legacy_backup_path: Option<&Path>,
    config: &Wrc4Config,
    is_read_only: bool,
    steam_cloud_warning: Option<String>,
    replace_fn: F,
    set_attrs_fn: S,
) -> Result<ConfigSaveResult, LauncherError>
where
    F: FnOnce(&Path, &Path) -> Result<(), LauncherError>,
    S: FnOnce(&Path, u32) -> Result<(), LauncherError>,
{
    validate_config_for_write(config)?;
    reject_reparse_point(config_path, ErrorCode::ConfigWriteFailed)?;
    reject_reparse_point(backup_path, ErrorCode::ConfigWriteFailed)?;

    let parent = config_path.parent().ok_or_else(|| {
        LauncherError::new(
            ErrorCode::ConfigWriteFailed,
            "Config.ini path has no parent directory",
        )
    })?;
    std::fs::create_dir_all(parent).map_err(|err| {
        LauncherError::new(
            ErrorCode::ConfigWriteFailed,
            "Failed to create Config.ini parent directory",
        )
        .with_detail(err.to_string())
    })?;

    let (parsed, existed) = match std::fs::symlink_metadata(config_path) {
        Ok(_) => {
            let raw_bytes = read_file_bounded(
                config_path,
                MAX_CONFIG_INI_BYTES,
                ErrorCode::ConfigWriteFailed,
            )?;
            (parse_config_ini(&raw_bytes)?.0, true)
        }
        Err(err) if err.kind() == ErrorKind::NotFound => {
            (ParsedConfigIni::default_template(), false)
        }
        Err(err) => {
            return Err(LauncherError::new(
                ErrorCode::ConfigWriteFailed,
                "Failed to inspect existing Config.ini",
            )
            .with_detail(err.to_string()));
        }
    };

    let out_bytes = serialize_config_ini(&parsed, config)?;
    let baseline_backup_created = if existed {
        create_or_refresh_baseline_backup_at(config_path, backup_path, legacy_backup_path, false)?
    } else {
        false
    };

    let tmp_path = next_temp_path(config_path, ErrorCode::ConfigWriteFailed)?;
    let mut tmp_guard = write_temp_synced(&tmp_path, &out_bytes)?;

    let mut ro_guard = if existed {
        FileReadOnlyGuard::clear_if_readonly(config_path)?
    } else {
        None
    };

    if existed {
        replace_fn(config_path, tmp_guard.path())?;
        tmp_guard.disarm();
    } else {
        std::fs::rename(tmp_guard.path(), config_path).map_err(|err| {
            LauncherError::new(
                ErrorCode::ConfigWriteFailed,
                "Failed to move new Config.ini into place",
            )
            .with_detail(err.to_string())
        })?;
        tmp_guard.disarm();
    }

    let current_attrs = get_file_attributes(config_path)?;
    let desired_attrs = if is_read_only {
        current_attrs | FILE_ATTRIBUTE_READONLY.0
    } else {
        current_attrs & !FILE_ATTRIBUTE_READONLY.0
    };
    set_attrs_fn(config_path, desired_attrs)?;
    if let Some(ref mut guard) = ro_guard {
        guard.disarm();
    }

    let read_only_warning = if is_read_only {
        Some(READ_ONLY_WARNING.to_string())
    } else {
        None
    };

    Ok(ConfigSaveResult {
        backup_created: baseline_backup_created,
        baseline_backup_created,
        is_read_only,
        read_only_warning,
        steam_cloud_warning,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::ErrorCode;
    use crate::win32_raii::{get_file_attributes, is_file_read_only, set_file_attributes};
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};
    use windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_READONLY;

    const VANILLA_247_BYTES: &[u8] = b"[Language]\r\nLanguageID=1\r\n\r\n[Video Configuration]\r\nDeviceID=0\r\nWideScreen=1\r\nWindowed=0\r\nTripleMonitor=0\r\nVSync=0\r\nMultisampleQuality=0\r\nWidth=800\r\nHeight=600\r\nRefreshRate=60\r\n\r\n[Audio Configuration]\r\nDeviceID=0\r\nVoices=32\r\nMute=0\r\nSpeakers=Stereo";

    fn unique_temp_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "wrc4_config_ini_{label}_{}_{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[test]
    fn round_trip_247_byte_vanilla_fixture_preserves_crlf_no_bom_casing_and_sections() {
        assert_eq!(VANILLA_247_BYTES.len(), 247);
        let (parsed, cfg) = parse_config_ini(VANILLA_247_BYTES).expect("parse vanilla");
        assert_eq!(cfg.language_id, 1);
        assert_eq!(cfg.width, 800);
        assert_eq!(cfg.height, 600);
        assert_eq!(cfg.speakers, "Stereo");

        let reserialized = serialize_config_ini(&parsed, &cfg).expect("reserialize");
        assert!(!reserialized.starts_with(&[0xEF, 0xBB, 0xBF]));
        assert_eq!(reserialized, VANILLA_247_BYTES);

        let mut with_trailing_crlf = String::from_utf8(VANILLA_247_BYTES.to_vec())
            .expect("utf8")
            .replace("RefreshRate=60", "RefreshRate=48");
        with_trailing_crlf.push_str("\r\n");
        let (parsed_crlf, mut cfg_crlf) =
            parse_config_ini(with_trailing_crlf.as_bytes()).expect("parse trailing crlf");
        assert_eq!(cfg_crlf.refresh_rate, 48);
        cfg_crlf.refresh_rate = 60;

        let mut expected_with_crlf = VANILLA_247_BYTES.to_vec();
        expected_with_crlf.extend_from_slice(b"\r\n");
        let serialized_crlf =
            serialize_config_ini(&parsed_crlf, &cfg_crlf).expect("reserialize trailing crlf");
        assert_eq!(serialized_crlf.len(), expected_with_crlf.len());
        assert_eq!(serialized_crlf, expected_with_crlf);
    }

    #[test]
    fn preserves_unknown_keys_sections_comments_and_original_key_casing() {
        let mut raw = Vec::from(&[0xEF, 0xBB, 0xBF][..]);
        raw.extend_from_slice(
            b"; header comment\r\n[Language]\r\nlanguageid = 2\r\n\r\n[Video Configuration]\r\nDeviceID=1\r\nWideScreen=1\r\nWindowed=0\r\nTripleMonitor=0\r\nVSync=1\r\nMultisampleQuality=4\r\nwidth=1920\r\nheight=1080\r\nRefreshRate=144\r\nCustomShaderFlag=99\r\n\r\n[Audio Configuration]\r\nDeviceID=2\r\nVoices=64\r\nMute=0\r\nSpeakers=5.1\r\n\r\n[CustomSection]\r\nFoo=Bar\r\n",
        );
        let (parsed, mut cfg) = parse_config_ini(&raw).expect("parse with extras");
        assert_eq!(cfg.video_device_id, 1);
        assert_eq!(cfg.audio_device_id, 2);
        cfg.width = 2560;
        cfg.height = 1440;

        let out = serialize_config_ini(&parsed, &cfg).expect("serialize");
        assert!(!out.starts_with(&[0xEF, 0xBB, 0xBF]));
        let text = String::from_utf8(out).expect("utf8");
        assert!(text.contains("; header comment\r\n"));
        assert!(text.contains("languageid = 2\r\n"));
        assert!(text.contains("width=2560\r\n"));
        assert!(text.contains("height=1440\r\n"));
        assert!(text.contains("CustomShaderFlag=99\r\n"));
        assert!(text.contains("[CustomSection]\r\nFoo=Bar\r\n"));
    }

    #[test]
    fn rejects_invalid_ini_and_crlf_injection_in_speakers() {
        let invalid_utf8 = &[0xFF, 0xFE, 0x00, 0x00];
        let err1 = parse_config_ini(invalid_utf8).expect_err("invalid utf8");
        assert_eq!(err1.code, ErrorCode::ConfigParseFailed);

        let missing_section = b"[Language]\r\nLanguageID=1\r\n";
        let err2 = parse_config_ini(missing_section).expect_err("missing sections");
        assert_eq!(err2.code, ErrorCode::ConfigParseFailed);

        let (parsed, mut cfg) = parse_config_ini(VANILLA_247_BYTES).expect("parse vanilla");
        cfg.speakers = "Stereo\r\n[Injected]\r\nEvil=1".to_string();
        let err3 = serialize_config_ini(&parsed, &cfg).expect_err("crlf injection");
        assert_eq!(err3.code, ErrorCode::ConfigWriteFailed);
    }

    #[test]
    fn read_returns_config_not_found_and_write_creates_fresh_ini_without_bak() {
        let root = unique_temp_dir("fresh_write");
        let config_path = root.join("Milestone").join("WRC4").join("Config.ini");

        let read_err = read_config_ini_at(&config_path).expect_err("missing config");
        assert_eq!(read_err.code, ErrorCode::ConfigNotFound);

        let (_, cfg) = parse_config_ini(VANILLA_247_BYTES).expect("template");
        let res = write_config_ini_at(&config_path, &cfg, false, None).expect("fresh write");
        assert!(!res.backup_created);
        assert!(!res.baseline_backup_created);
        assert!(config_path.exists());
        assert!(!config_path.with_extension("ini.bak").exists());
        assert_eq!(
            std::fs::read(&config_path).expect("read fresh config"),
            VANILLA_247_BYTES
        );

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn creates_immutable_baseline_bak_and_never_overwrites_on_second_save() {
        let root = unique_temp_dir("baseline_bak");
        let config_path = root.join("Config.ini");
        std::fs::write(&config_path, VANILLA_247_BYTES).expect("seed Config.ini");

        let (_, mut cfg) = parse_config_ini(VANILLA_247_BYTES).expect("parse");
        cfg.width = 1920;
        let r1 = write_config_ini_at(&config_path, &cfg, false, None).expect("1st save");
        assert!(r1.backup_created);
        assert!(r1.baseline_backup_created);

        let bak_path = root.join("Config.ini.bak");
        assert_eq!(
            std::fs::read(&bak_path).expect("read bak"),
            VANILLA_247_BYTES
        );

        cfg.width = 2560;
        let r2 = write_config_ini_at(&config_path, &cfg, false, None).expect("2nd save");
        assert!(!r2.backup_created);
        assert!(!r2.baseline_backup_created);
        assert_eq!(
            std::fs::read(&bak_path).expect("bak unchanged"),
            VANILLA_247_BYTES
        );

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn refresh_baseline_bak_clears_readonly_and_restores_attribute_via_raii() {
        let root = unique_temp_dir("refresh_bak");
        let config_path = root.join("Config.ini");
        let bak_path = root.join("Config.ini.bak");
        std::fs::write(&config_path, VANILLA_247_BYTES).expect("seed Config.ini");
        std::fs::write(&bak_path, b"old bak").expect("seed old bak");

        let attrs = get_file_attributes(&bak_path).expect("bak attrs");
        set_file_attributes(&bak_path, attrs | FILE_ATTRIBUTE_READONLY.0).expect("bak ro");

        let refreshed = create_or_refresh_baseline_backup(&config_path, true).expect("refresh bak");
        assert!(refreshed);
        assert_eq!(
            std::fs::read(&bak_path).expect("updated bak"),
            VANILLA_247_BYTES
        );
        assert!(is_file_read_only(&bak_path).expect("bak readonly restored"));

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn readonly_config_write_restores_readonly_on_swap_failure_and_cleans_tmp() {
        let root = unique_temp_dir("ro_rollback");
        let config_path = root.join("Config.ini");
        std::fs::write(&config_path, VANILLA_247_BYTES).expect("seed Config.ini");

        let attrs = get_file_attributes(&config_path).expect("attrs");
        set_file_attributes(&config_path, attrs | FILE_ATTRIBUTE_READONLY.0).expect("set ro");

        let (_, mut cfg) = parse_config_ini(VANILLA_247_BYTES).expect("parse");
        cfg.width = 1920;

        let err = write_config_ini_with_replacer(&config_path, &cfg, true, None, |_, _| {
            Err(LauncherError::new(
                ErrorCode::ConfigWriteFailed,
                "simulated swap failure",
            ))
        })
        .expect_err("simulated failure");
        assert_eq!(err.code, ErrorCode::ConfigWriteFailed);
        assert!(is_file_read_only(&config_path).expect("readonly restored"));
        assert_eq!(
            std::fs::read(&config_path).expect("original preserved"),
            VANILLA_247_BYTES
        );
        let leftover_tmps: Vec<_> = std::fs::read_dir(&root)
            .expect("read_dir")
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().contains(".tmp."))
            .collect();
        assert!(leftover_tmps.is_empty(), "temp files must be cleaned up");

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn write_config_ini_toggles_readonly_and_emits_cannotsaveconfig_and_cloud_warnings() {
        let root = unique_temp_dir("ro_toggle");
        let config_path = root.join("Config.ini");
        std::fs::write(&config_path, VANILLA_247_BYTES).expect("seed Config.ini");

        let (_, cfg) = parse_config_ini(VANILLA_247_BYTES).expect("parse");
        let r1 = write_config_ini_at(
            &config_path,
            &cfg,
            true,
            Some("Steam Cloud is enabled".to_string()),
        )
        .expect("write readonly");
        assert!(r1.is_read_only);
        assert!(
            r1.read_only_warning
                .as_deref()
                .is_some_and(|w| w.contains("CANNOTSAVECONFIG"))
        );
        assert_eq!(
            r1.steam_cloud_warning.as_deref(),
            Some("Steam Cloud is enabled")
        );
        assert!(is_file_read_only(&config_path).expect("file is readonly"));

        let r2 = write_config_ini_at(&config_path, &cfg, false, None).expect("clear readonly");
        assert!(!r2.is_read_only);
        assert!(r2.read_only_warning.is_none());
        assert!(!is_file_read_only(&config_path).expect("file is writable"));

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn parse_config_ini_rejects_empty_malformed_and_invalid_values() {
        let malformed_cases: &[&[u8]] = &[
            b"",
            b"[]\r\n",
            b"[Language]\r\nLanguageID\r\n",
            b"LanguageID=1\r\n[Language]\r\n",
            b"[Language]\r\n=1\r\n",
            b"[Language]\r\nLanguageID=1\r\n[Video Configuration]\r\nDeviceID=0\r\nWideScreen=maybe\r\nWindowed=0\r\nTripleMonitor=0\r\nVSync=0\r\nMultisampleQuality=0\r\nWidth=800\r\nHeight=600\r\nRefreshRate=60\r\n[Audio Configuration]\r\nDeviceID=0\r\nVoices=32\r\nMute=0\r\nSpeakers=Stereo",
            b"[Language]\r\nLanguageID=abc\r\n[Video Configuration]\r\nDeviceID=0\r\nWideScreen=1\r\nWindowed=0\r\nTripleMonitor=0\r\nVSync=0\r\nMultisampleQuality=0\r\nWidth=800\r\nHeight=600\r\nRefreshRate=60\r\n[Audio Configuration]\r\nDeviceID=0\r\nVoices=32\r\nMute=0\r\nSpeakers=Stereo",
            b"[Language]\r\nLanguageID=1\r\n[Video Configuration]\r\nDeviceID=0\r\nWideScreen=1\r\nWindowed=0\r\nTripleMonitor=0\r\nVSync=0\r\nMultisampleQuality=0\r\nWidth=800\r\nHeight=600\r\n[Audio Configuration]\r\nDeviceID=0\r\nVoices=32\r\nMute=0\r\nSpeakers=Stereo",
        ];

        for bytes in malformed_cases {
            let err = parse_config_ini(bytes).expect_err("malformed ini must fail");
            assert_eq!(err.code, ErrorCode::ConfigParseFailed);
        }
    }

    #[test]
    fn validate_config_for_write_rejects_zero_dimensions_and_control_chars_in_speakers() {
        let (_, base) = parse_config_ini(VANILLA_247_BYTES).expect("parse");

        let zero_w = Wrc4Config {
            width: 0,
            ..base.clone()
        };
        assert_eq!(
            validate_config_for_write(&zero_w)
                .expect_err("width=0")
                .code,
            ErrorCode::ConfigWriteFailed
        );

        let zero_h = Wrc4Config {
            height: 0,
            ..base.clone()
        };
        assert_eq!(
            validate_config_for_write(&zero_h)
                .expect_err("height=0")
                .code,
            ErrorCode::ConfigWriteFailed
        );

        let zero_rr = Wrc4Config {
            refresh_rate: 0,
            ..base.clone()
        };
        assert_eq!(
            validate_config_for_write(&zero_rr)
                .expect_err("refresh_rate=0")
                .code,
            ErrorCode::ConfigWriteFailed
        );

        let nul_speakers = Wrc4Config {
            speakers: "Stereo\0".to_string(),
            ..base.clone()
        };
        assert_eq!(
            validate_config_for_write(&nul_speakers)
                .expect_err("nul speakers")
                .code,
            ErrorCode::ConfigWriteFailed
        );

        let tab_speakers = Wrc4Config {
            speakers: "Stereo\t5.1".to_string(),
            ..base
        };
        assert_eq!(
            validate_config_for_write(&tab_speakers)
                .expect_err("tab speakers")
                .code,
            ErrorCode::ConfigWriteFailed
        );
    }

    #[test]
    fn validate_config_for_write_rejects_invalid_multisample_quality_while_parse_allows_any_u32() {
        let (_, base) = parse_config_ini(VANILLA_247_BYTES).expect("parse");

        for valid in [0_u32, 2, 4, 6] {
            let cfg = Wrc4Config {
                multisample_quality: valid,
                ..base.clone()
            };
            assert!(
                validate_config_for_write(&cfg).is_ok(),
                "MultisampleQuality={valid} should be valid"
            );
        }

        for invalid in [1_u32, 3, 5, 8] {
            let cfg = Wrc4Config {
                multisample_quality: invalid,
                ..base.clone()
            };
            assert_eq!(
                validate_config_for_write(&cfg)
                    .expect_err(&format!("MultisampleQuality={invalid} should fail"))
                    .code,
                ErrorCode::ConfigWriteFailed
            );
        }

        let odd_ini = b"[Language]\r\nLanguageID=1\r\n[Video Configuration]\r\nDeviceID=0\r\nWideScreen=1\r\nWindowed=0\r\nTripleMonitor=0\r\nVSync=0\r\nMultisampleQuality=3\r\nWidth=800\r\nHeight=600\r\nRefreshRate=60\r\n[Audio Configuration]\r\nDeviceID=0\r\nVoices=32\r\nMute=0\r\nSpeakers=Stereo";
        let (_, parsed_odd) = parse_config_ini(odd_ini).expect("parse odd MultisampleQuality");
        assert_eq!(parsed_odd.multisample_quality, 3);
    }

    #[test]
    fn read_and_backup_handle_missing_corrupt_and_directory_errors() {
        let root = unique_temp_dir("neg_io");
        let missing = root.join("Config.ini");

        assert_eq!(
            create_or_refresh_baseline_backup(&missing, false)
                .expect_err("missing Config.ini for backup")
                .code,
            ErrorCode::ConfigNotFound
        );
        assert_eq!(
            read_config_ini_at(&root)
                .expect_err("directory Config.ini read")
                .code,
            ErrorCode::ConfigParseFailed
        );

        let (_, cfg) = parse_config_ini(VANILLA_247_BYTES).expect("parse");
        std::fs::write(&missing, b"not valid ini").expect("write corrupt");
        assert_eq!(
            write_config_ini_at(&missing, &cfg, false, None)
                .expect_err("corrupt existing Config.ini")
                .code,
            ErrorCode::ConfigParseFailed
        );

        assert_eq!(
            write_config_ini_at(Path::new(""), &cfg, false, None)
                .expect_err("empty path without parent")
                .code,
            ErrorCode::ConfigWriteFailed
        );

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn injected_backup_path_creates_parent_and_migrates_legacy_backup() {
        let root = unique_temp_dir("injected_backup");
        let config_path = root.join("Milestone").join("WRC4").join("Config.ini");
        std::fs::create_dir_all(config_path.parent().expect("parent")).expect("mkdir");
        std::fs::write(&config_path, VANILLA_247_BYTES).expect("write config");

        let legacy_bak = root.join("Milestone").join("WRC4").join("Config.ini.bak");
        std::fs::write(&legacy_bak, b"LEGACY_BACKUP_BYTES").expect("write legacy bak");

        let new_bak = root
            .join("WRC4-Launcher")
            .join("backups")
            .join("Config.ini.bak");

        let (_, mut cfg) = parse_config_ini(VANILLA_247_BYTES).expect("parse");
        cfg.width = 1920;
        let res = write_config_ini_at_with_backup(
            &config_path,
            &new_bak,
            Some(&legacy_bak),
            &cfg,
            false,
            None,
        )
        .expect("write with legacy backup migration");

        assert!(res.baseline_backup_created);
        assert_eq!(
            std::fs::read(&new_bak).expect("read migrated backup"),
            b"LEGACY_BACKUP_BYTES"
        );
        assert_eq!(read_config_ini_at(&config_path).expect("read").width, 1920);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn read_config_ini_rejects_oversized_file_and_reparse_point() {
        let root = unique_temp_dir("oversized_ini");
        let config_path = root.join("Config.ini");
        let mut oversized = VANILLA_247_BYTES.to_vec();
        oversized.extend_from_slice(b"\r\n;");
        oversized.resize(1_048_577, b'A');
        std::fs::write(&config_path, &oversized).expect("write >1 MiB Config.ini");

        let err = read_config_ini_at(&config_path).expect_err(">1 MiB Config.ini must be rejected");
        assert_eq!(err.code, ErrorCode::ConfigParseFailed);

        let target = root.join("target_dir");
        std::fs::create_dir_all(&target).expect("mkdir target");
        let link = root.join("Config.ini.link");
        let status = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(&link)
            .arg(&target)
            .status()
            .expect("invoke mklink /J");
        assert!(status.success(), "mklink /J must succeed");
        let rep_err = read_config_ini_at(&link).expect_err("reparse point Config.ini rejected");
        assert_eq!(rep_err.code, ErrorCode::ConfigParseFailed);

        let _ = std::fs::remove_dir(&link);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn ro_guard_restores_readonly_when_set_file_attributes_fails() {
        let root = unique_temp_dir("ro_guard_set_attrs_fail");
        let config_path = root.join("Config.ini");
        let bak_path = root.join("Config.ini.bak");
        std::fs::write(&config_path, VANILLA_247_BYTES).expect("seed Config.ini");
        let attrs = get_file_attributes(&config_path).expect("attrs");
        set_file_attributes(&config_path, attrs | FILE_ATTRIBUTE_READONLY.0).expect("set ro");

        let (_, mut cfg) = parse_config_ini(VANILLA_247_BYTES).expect("parse");
        cfg.width = 1920;

        let err = write_config_ini_with_ops_and_backup(
            &config_path,
            &bak_path,
            None,
            &cfg,
            false,
            None,
            replace_file_atomic,
            |_, _| {
                Err(LauncherError::new(
                    ErrorCode::Win32ApiError,
                    "simulated attr failure",
                ))
            },
        )
        .expect_err("set_attrs failure must propagate");
        assert_eq!(err.code, ErrorCode::Win32ApiError);
        assert!(
            is_file_read_only(&config_path).expect("query readonly"),
            "ro_guard must stay armed and restore FILE_ATTRIBUTE_READONLY if set_file_attributes fails"
        );

        let _ = std::fs::remove_dir_all(&root);
    }
}
