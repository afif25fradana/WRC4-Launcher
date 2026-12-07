use std::ffi::{OsStr, c_void};
use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};

use windows::Win32::Foundation::{
    ERROR_INSUFFICIENT_BUFFER, ERROR_MORE_DATA, ERROR_SUCCESS, STILL_ACTIVE, WIN32_ERROR,
};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RRF_RT_REG_SZ, RegGetValueW,
};
use windows::Win32::System::Threading::{
    GetExitCodeProcess, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    QueryFullProcessImageNameW,
};
use windows::Win32::UI::Shell::{FOLDERID_RoamingAppData, KF_FLAG_DEFAULT, SHGetKnownFolderPath};
use windows::core::{PCWSTR, PWSTR};

use crate::dto::{EnvironmentStatus, GameDirSource};
use crate::error::{ErrorCode, LauncherError};
use crate::win32_raii::{CoTaskMemPwstr, OwnedHandle, is_file_read_only};

pub(crate) const WRC4_APP_ID: &str = "256330";
const STEAM_CLOUD_WARNING: &str =
    "Steam Cloud is enabled for WRC 4 and may overwrite Config.ini on launch.";
const STEAM_CLOUD_PARSE_WARNING: &str = "Unable to verify Steam Cloud status for WRC 4 (malformed Steam VDF); check Steam Cloud settings before launching.";
const STEAM_ID64_BASE: u64 = 76_561_197_960_265_728;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VdfValue {
    Str(String),
    Table(Vec<(String, VdfValue)>),
}

#[derive(Debug, Clone)]
pub struct EnvironmentProbe {
    pub steam_root: Option<PathBuf>,
    pub active_user: Option<u32>,
    pub config_path: PathBuf,
    pub settings_path: PathBuf,
    pub steam_running: bool,
}

pub fn default_roaming_appdata_dir() -> Result<PathBuf, LauncherError> {
    // SAFETY: `FOLDERID_RoamingAppData` is a valid static GUID and `SHGetKnownFolderPath` returns a CoTaskMem-allocated PWSTR.
    let ptr = unsafe { SHGetKnownFolderPath(&FOLDERID_RoamingAppData, KF_FLAG_DEFAULT, None) }
        .map_err(|err| {
            LauncherError::new(
                ErrorCode::Win32ApiError,
                "Failed to resolve Roaming AppData folder",
            )
            .with_detail(err.to_string())
        })?;
    let owned = CoTaskMemPwstr(ptr);
    // SAFETY: `owned.0` is a valid NUL-terminated UTF-16 string returned by `SHGetKnownFolderPath`.
    let appdata = unsafe { owned.0.to_string() }.map_err(|err| {
        LauncherError::new(
            ErrorCode::Win32ApiError,
            "Roaming AppData path is not valid UTF-16",
        )
        .with_detail(err.to_string())
    })?;
    Ok(PathBuf::from(appdata))
}

pub fn default_wrc4_config_path() -> Result<PathBuf, LauncherError> {
    Ok(default_roaming_appdata_dir()?
        .join("Milestone")
        .join("WRC4")
        .join("Config.ini"))
}

pub fn resolve_wrc4_config_path(appdata_dir: Option<&OsStr>) -> Result<PathBuf, LauncherError> {
    let base = appdata_dir
        .filter(|value| !value.is_empty())
        .ok_or_else(|| {
            LauncherError::new(
                ErrorCode::ConfigNotFound,
                "APPDATA environment variable is not set",
            )
        })?;
    Ok(PathBuf::from(base)
        .join("Milestone")
        .join("WRC4")
        .join("Config.ini"))
}

pub fn normalize_steam_path(raw: &str) -> Result<PathBuf, LauncherError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().any(char::is_control) {
        return Err(LauncherError::new(
            ErrorCode::InvalidGameDir,
            "Steam path must not be empty or contain control characters",
        ));
    }

    if trimmed.starts_with(r"\\") || trimmed.starts_with("//") {
        return Err(LauncherError::new(
            ErrorCode::InvalidGameDir,
            "UNC and device paths are rejected",
        )
        .with_detail(trimmed.to_string()));
    }

    let mut collapsed = String::with_capacity(trimmed.len());
    let mut prev_sep = false;
    for ch in trimmed.chars() {
        let mapped = if ch == '/' { '\\' } else { ch };
        if mapped == '\\' {
            if !prev_sep {
                collapsed.push('\\');
                prev_sep = true;
            }
        } else {
            collapsed.push(mapped);
            prev_sep = false;
        }
    }

    while collapsed.len() > 3 && collapsed.ends_with('\\') {
        collapsed.pop();
    }

    let path = PathBuf::from(collapsed);
    crate::reject_unc_path(&path)?;
    Ok(path)
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum VdfToken {
    OpenBrace,
    CloseBrace,
    Atom(String),
}

fn lex_vdf(input: &str) -> Result<Vec<VdfToken>, LauncherError> {
    #[derive(Copy, Clone, PartialEq, Eq)]
    enum State {
        Normal,
        LineComment,
        Quoted { escape: bool },
        Unquoted,
    }

    let mut tokens = Vec::new();
    let mut state = State::Normal;
    let mut buf = String::new();
    let mut chars = input.chars().peekable();

    while let Some(ch) = chars.next() {
        match state {
            State::Normal => match ch {
                c if c.is_whitespace() => {}
                '{' => tokens.push(VdfToken::OpenBrace),
                '}' => tokens.push(VdfToken::CloseBrace),
                '"' => {
                    buf.clear();
                    state = State::Quoted { escape: false };
                }
                '/' if chars.peek() == Some(&'/') => {
                    let _ = chars.next();
                    state = State::LineComment;
                }
                other => {
                    buf.clear();
                    buf.push(other);
                    state = State::Unquoted;
                }
            },
            State::LineComment => {
                if ch == '\n' {
                    state = State::Normal;
                }
            }
            State::Quoted { escape } => {
                if escape {
                    match ch {
                        'n' => buf.push('\n'),
                        't' => buf.push('\t'),
                        'r' => buf.push('\r'),
                        '\\' => buf.push('\\'),
                        '"' => buf.push('"'),
                        other => buf.push(other),
                    }
                    state = State::Quoted { escape: false };
                } else if ch == '\\' {
                    state = State::Quoted { escape: true };
                } else if ch == '"' {
                    tokens.push(VdfToken::Atom(std::mem::take(&mut buf)));
                    state = State::Normal;
                } else {
                    buf.push(ch);
                }
            }
            State::Unquoted => match ch {
                c if c.is_whitespace() => {
                    tokens.push(VdfToken::Atom(std::mem::take(&mut buf)));
                    state = State::Normal;
                }
                '{' => {
                    tokens.push(VdfToken::Atom(std::mem::take(&mut buf)));
                    tokens.push(VdfToken::OpenBrace);
                    state = State::Normal;
                }
                '}' => {
                    tokens.push(VdfToken::Atom(std::mem::take(&mut buf)));
                    tokens.push(VdfToken::CloseBrace);
                    state = State::Normal;
                }
                '"' => {
                    tokens.push(VdfToken::Atom(std::mem::take(&mut buf)));
                    buf.clear();
                    state = State::Quoted { escape: false };
                }
                '/' if chars.peek() == Some(&'/') => {
                    tokens.push(VdfToken::Atom(std::mem::take(&mut buf)));
                    let _ = chars.next();
                    state = State::LineComment;
                }
                other => buf.push(other),
            },
        }
    }

    match state {
        State::Quoted { .. } => Err(LauncherError::new(
            ErrorCode::ConfigParseFailed,
            "Unterminated quoted string in VDF",
        )),
        State::Unquoted => {
            if !buf.is_empty() {
                tokens.push(VdfToken::Atom(buf));
            }
            Ok(tokens)
        }
        State::Normal | State::LineComment => Ok(tokens),
    }
}

pub fn parse_vdf(input: &str) -> Result<Vec<(String, VdfValue)>, LauncherError> {
    let input = input.strip_prefix('\u{FEFF}').unwrap_or(input);
    type VdfFrame = (Option<String>, Vec<(String, VdfValue)>);
    let tokens = lex_vdf(input)?;
    let mut stack: Vec<VdfFrame> = vec![(None, Vec::new())];
    let mut pending_key: Option<String> = None;

    for token in tokens {
        match token {
            VdfToken::Atom(atom) => {
                if let Some(key) = pending_key.take() {
                    if let Some((_, entries)) = stack.last_mut() {
                        entries.push((key, VdfValue::Str(atom)));
                    }
                } else {
                    pending_key = Some(atom);
                }
            }
            VdfToken::OpenBrace => {
                let Some(key) = pending_key.take() else {
                    return Err(LauncherError::new(
                        ErrorCode::ConfigParseFailed,
                        "Unexpected '{' without key in VDF",
                    ));
                };
                stack.push((Some(key), Vec::new()));
            }
            VdfToken::CloseBrace => {
                if pending_key.is_some() {
                    return Err(LauncherError::new(
                        ErrorCode::ConfigParseFailed,
                        "Key without value before '}' in VDF",
                    ));
                }
                if stack.len() <= 1 {
                    return Err(LauncherError::new(
                        ErrorCode::ConfigParseFailed,
                        "Unmatched '}' in VDF",
                    ));
                }
                if let Some((Some(key), entries)) = stack.pop()
                    && let Some((_, parent)) = stack.last_mut()
                {
                    parent.push((key, VdfValue::Table(entries)));
                }
            }
        }
    }

    if pending_key.is_some() {
        return Err(LauncherError::new(
            ErrorCode::ConfigParseFailed,
            "Dangling key at end of VDF",
        ));
    }

    if stack.len() != 1 {
        return Err(LauncherError::new(
            ErrorCode::ConfigParseFailed,
            "Unclosed '{' in VDF",
        ));
    }

    Ok(stack.pop().map(|(_, entries)| entries).unwrap_or_default())
}

fn find_vdf_ci<'a>(entries: &'a [(String, VdfValue)], key: &str) -> Option<&'a VdfValue> {
    entries
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(key))
        .map(|(_, v)| v)
}

fn find_vdf_table_ci<'a>(
    entries: &'a [(String, VdfValue)],
    key: &str,
) -> Option<&'a [(String, VdfValue)]> {
    match find_vdf_ci(entries, key) {
        Some(VdfValue::Table(t)) => Some(t.as_slice()),
        _ => None,
    }
}

fn find_vdf_str_ci<'a>(entries: &'a [(String, VdfValue)], key: &str) -> Option<&'a str> {
    match find_vdf_ci(entries, key) {
        Some(VdfValue::Str(s)) => Some(s.as_str()),
        _ => None,
    }
}

pub fn validate_game_dir(candidate: &Path) -> Result<PathBuf, LauncherError> {
    let raw = candidate.to_string_lossy();
    let resolved = crate::validate_absolute_local_dir(&raw)?;
    if !resolved.is_dir()
        || !resolved.join("WRC4.exe").is_file()
        || !resolved.join("MIXFILES.LST").is_file()
    {
        return Err(LauncherError::new(
            ErrorCode::InvalidGameDir,
            "Selected folder does not contain WRC4.exe and MIXFILES.LST",
        )
        .with_detail(resolved.display().to_string()));
    }
    Ok(resolved)
}

fn collect_steam_library_roots(steam_root: &Path) -> Vec<PathBuf> {
    let mut prioritized = Vec::new();
    let mut fallback = Vec::new();

    let vdf_path = steam_root.join("steamapps").join("libraryfolders.vdf");
    if let Ok(raw) = std::fs::read_to_string(&vdf_path)
        && let Ok(parsed) = parse_vdf(&raw)
        && let Some(root_table) = find_vdf_table_ci(&parsed, "libraryfolders")
    {
        for (key, value) in root_table {
            if !key.chars().all(|c| c.is_ascii_digit()) {
                continue;
            }
            match value {
                VdfValue::Str(raw_path) => {
                    if let Ok(path) = normalize_steam_path(raw_path) {
                        fallback.push(path);
                    }
                }
                VdfValue::Table(lib_table) => {
                    if let Some(raw_path) = find_vdf_str_ci(lib_table, "path")
                        && let Ok(path) = normalize_steam_path(raw_path)
                    {
                        let has_app = find_vdf_table_ci(lib_table, "apps")
                            .is_some_and(|apps| find_vdf_ci(apps, WRC4_APP_ID).is_some());
                        if has_app {
                            prioritized.push(path);
                        } else {
                            fallback.push(path);
                        }
                    }
                }
            }
        }
    }

    prioritized.extend(fallback);
    if !prioritized.iter().any(|p| p == steam_root) {
        prioritized.push(steam_root.to_path_buf());
    }
    prioritized
}

pub fn resolve_game_dir_from_steam_root(steam_root: &Path) -> Option<PathBuf> {
    for lib_root in collect_steam_library_roots(steam_root) {
        let steamapps = lib_root.join("steamapps");
        let acf_path = steamapps.join(format!("appmanifest_{WRC4_APP_ID}.acf"));
        if let Ok(acf_raw) = std::fs::read_to_string(&acf_path)
            && let Ok(acf_parsed) = parse_vdf(&acf_raw)
            && let Some(app_state) = find_vdf_table_ci(&acf_parsed, "AppState")
            && let Some(install_dir) = find_vdf_str_ci(app_state, "installdir")
            && let Some(rel_install_dir) = crate::validate_relative_path(install_dir).ok()
            && let Ok(valid) = validate_game_dir(&steamapps.join("common").join(rel_install_dir))
        {
            return Some(valid);
        }

        if let Ok(valid) = validate_game_dir(&steamapps.join("common").join("WRC 4")) {
            return Some(valid);
        }
    }
    None
}

fn is_cloud_disabled_in_localconfig(user_dir: &Path) -> Result<bool, LauncherError> {
    let localconfig_path = user_dir.join("config").join("localconfig.vdf");
    let raw = match std::fs::read_to_string(localconfig_path) {
        Ok(raw) => raw,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(_) => return Ok(false),
    };
    let parsed = parse_vdf(&raw)?;
    let Some(store) = find_vdf_table_ci(&parsed, "UserLocalConfigStore") else {
        return Ok(false);
    };
    let Some(software) = find_vdf_table_ci(store, "Software") else {
        return Ok(false);
    };
    let Some(valve) = find_vdf_table_ci(software, "Valve") else {
        return Ok(false);
    };
    let Some(steam) = find_vdf_table_ci(valve, "Steam") else {
        return Ok(false);
    };
    let Some(apps) = find_vdf_table_ci(steam, "apps") else {
        return Ok(false);
    };
    let Some(app_table) = find_vdf_table_ci(apps, WRC4_APP_ID) else {
        return Ok(false);
    };
    Ok(find_vdf_str_ci(app_table, "cloud") == Some("0")
        || find_vdf_str_ci(app_table, "CloudEnabled") == Some("0"))
}

fn check_user_dir_steam_cloud(user_dir: &Path) -> Result<bool, LauncherError> {
    if !user_dir.is_dir() {
        return Ok(false);
    }
    let remotecache_path = user_dir.join(WRC4_APP_ID).join("remotecache.vdf");
    let raw = match std::fs::read_to_string(remotecache_path) {
        Ok(raw) => raw,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(_) => return Ok(false),
    };
    let parsed = parse_vdf(&raw)?;
    let Some(app_table) = find_vdf_table_ci(&parsed, WRC4_APP_ID) else {
        return Ok(false);
    };
    let has_file_entry = app_table
        .iter()
        .any(|(_, v)| matches!(v, VdfValue::Table(_)));
    if !has_file_entry {
        return Ok(false);
    }
    if is_cloud_disabled_in_localconfig(user_dir)? {
        return Ok(false);
    }
    Ok(true)
}

fn resolve_most_recent_login_user_id(steam_root: &Path) -> Result<Option<u32>, LauncherError> {
    let loginusers_path = steam_root.join("config").join("loginusers.vdf");
    let raw = match std::fs::read_to_string(loginusers_path) {
        Ok(raw) => raw,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Ok(None),
    };
    let parsed = parse_vdf(&raw)?;
    let Some(users) = find_vdf_table_ci(&parsed, "users") else {
        return Ok(None);
    };
    for (steam_id_str, val) in users {
        if let VdfValue::Table(fields) = val
            && find_vdf_str_ci(fields, "MostRecent") == Some("1")
            && let Ok(steam_id_64) = steam_id_str.trim().parse::<u64>()
            && let Some(delta) = steam_id_64.checked_sub(STEAM_ID64_BASE)
            && let Ok(id3) = u32::try_from(delta)
            && id3 > 0
        {
            return Ok(Some(id3));
        }
    }
    Ok(None)
}

pub(crate) fn detect_steam_cloud_in_userdata_checked(
    steam_root: &Path,
    active_user: Option<u32>,
) -> Result<bool, LauncherError> {
    let userdata_dir = steam_root.join("userdata");
    if let Some(uid) = active_user.filter(|&u| u > 0) {
        return check_user_dir_steam_cloud(&userdata_dir.join(uid.to_string()));
    }

    if let Some(recent_uid) = resolve_most_recent_login_user_id(steam_root)? {
        let user_dir = userdata_dir.join(recent_uid.to_string());
        if user_dir.is_dir() {
            return check_user_dir_steam_cloud(&user_dir);
        }
    }

    let Ok(entries) = std::fs::read_dir(userdata_dir) else {
        return Ok(false);
    };

    for entry in entries.flatten() {
        let file_name = entry.file_name();
        let name = file_name.to_string_lossy();
        if name.is_empty() || !name.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        if check_user_dir_steam_cloud(&entry.path())? {
            return Ok(true);
        }
    }

    Ok(false)
}

pub fn detect_steam_cloud_in_userdata(steam_root: &Path, active_user: Option<u32>) -> bool {
    detect_steam_cloud_in_userdata_checked(steam_root, active_user).unwrap_or(false)
}

pub fn steam_cloud_warning_for_root(
    steam_root: Option<&Path>,
    active_user: Option<u32>,
) -> Option<String> {
    let root = steam_root?;
    match detect_steam_cloud_in_userdata_checked(root, active_user) {
        Ok(true) => Some(STEAM_CLOUD_WARNING.to_string()),
        Ok(false) => None,
        Err(err) => {
            eprintln!("Warning: failed to verify Steam Cloud status: {err}");
            Some(STEAM_CLOUD_PARSE_WARNING.to_string())
        }
    }
}

fn user_dir_has_pending_syncstate(user_dir: &Path) -> Result<bool, LauncherError> {
    if !user_dir.is_dir() {
        return Ok(false);
    }
    let remotecache_path = user_dir.join(WRC4_APP_ID).join("remotecache.vdf");
    let raw = match std::fs::read_to_string(remotecache_path) {
        Ok(raw) => raw,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(_) => return Ok(false),
    };
    let parsed = parse_vdf(&raw)?;
    let Some(app_table) = find_vdf_table_ci(&parsed, WRC4_APP_ID) else {
        return Ok(false);
    };
    Ok(app_table.iter().any(|(_, val)| {
        if let VdfValue::Table(fields) = val {
            matches!(find_vdf_str_ci(fields, "syncstate"), Some(state) if state != "1")
        } else {
            false
        }
    }))
}

pub(crate) fn steam_cloud_snapshot_status(
    steam_root: Option<&Path>,
    active_user: Option<u32>,
) -> (bool, Option<String>) {
    let Some(root) = steam_root else {
        return (false, None);
    };
    let active = detect_steam_cloud_in_userdata_checked(root, active_user).unwrap_or(false);
    let userdata_dir = root.join("userdata");
    let has_pending = if let Some(uid) = active_user.filter(|&u| u > 0) {
        user_dir_has_pending_syncstate(&userdata_dir.join(uid.to_string())).unwrap_or(false)
    } else if let Ok(Some(recent_uid)) = resolve_most_recent_login_user_id(root) {
        user_dir_has_pending_syncstate(&userdata_dir.join(recent_uid.to_string())).unwrap_or(false)
    } else {
        std::fs::read_dir(userdata_dir)
            .ok()
            .into_iter()
            .flatten()
            .flatten()
            .any(|entry| {
                let name = entry.file_name();
                let name = name.to_string_lossy();
                !name.is_empty()
                    && name.chars().all(|c| c.is_ascii_digit())
                    && user_dir_has_pending_syncstate(&entry.path()).unwrap_or(false)
            })
    };

    if has_pending {
        return (
            true,
            Some(format!(
                "{STEAM_CLOUD_WARNING} Pending unsynced remotecache.vdf entries detected (syncstate != 1)."
            )),
        );
    }

    match steam_cloud_warning_for_root(Some(root), active_user) {
        Some(warning) => (active, Some(warning)),
        None => (active, None),
    }
}

pub fn detect_environment_with(
    probe: &EnvironmentProbe,
) -> Result<EnvironmentStatus, LauncherError> {
    let settings = crate::settings::load_from_path(&probe.settings_path)?;

    let (game_dir, game_dir_source) = match settings
        .manual_game_dir
        .as_deref()
        .and_then(|raw| validate_game_dir(Path::new(raw)).ok())
    {
        Some(valid) => (
            Some(valid.to_string_lossy().into_owned()),
            GameDirSource::Manual,
        ),
        None => match probe
            .steam_root
            .as_deref()
            .and_then(resolve_game_dir_from_steam_root)
        {
            Some(valid) => (
                Some(valid.to_string_lossy().into_owned()),
                GameDirSource::RegistryVdf,
            ),
            None => (None, GameDirSource::NotFound),
        },
    };

    let config_exists = probe.config_path.is_file();
    let config_is_read_only = if config_exists {
        is_file_read_only(&probe.config_path).unwrap_or(false)
    } else {
        false
    };
    let steam_cloud_warning =
        steam_cloud_warning_for_root(probe.steam_root.as_deref(), probe.active_user);
    let steam_cloud_active = steam_cloud_warning.as_deref() == Some(STEAM_CLOUD_WARNING);

    Ok(EnvironmentStatus {
        game_dir,
        game_dir_source,
        config_path: probe.config_path.to_string_lossy().into_owned(),
        config_exists,
        config_is_read_only,
        steam_running: probe.steam_running,
        steam_cloud_active,
        steam_cloud_warning,
        post_launch_behavior: settings.post_launch_behavior,
    })
}

pub fn set_manual_game_dir_with(
    raw_path: &str,
    probe: &EnvironmentProbe,
) -> Result<EnvironmentStatus, LauncherError> {
    let validated = crate::validate_absolute_local_dir(raw_path)?;
    let validated = validate_game_dir(&validated)?;

    let mut settings = crate::settings::load_or_recover_corrupt_from_path(&probe.settings_path)?;
    settings.manual_game_dir = Some(validated.to_string_lossy().into_owned());
    crate::settings::save_to_path(&probe.settings_path, &settings)?;

    detect_environment_with(probe)
}

fn to_wide_null_str(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn reg_get_string(hkey: HKEY, subkey: &str, value_name: &str) -> Option<String> {
    let subkey_w = to_wide_null_str(subkey);
    let value_w = to_wide_null_str(value_name);
    let mut byte_len: u32 = 0;

    // SAFETY: Querying required byte size from `RegGetValueW` with null output buffer.
    let status = unsafe {
        RegGetValueW(
            hkey,
            PCWSTR(subkey_w.as_ptr()),
            PCWSTR(value_w.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            None,
            Some(&mut byte_len),
        )
    };
    if status != ERROR_SUCCESS || byte_len == 0 {
        return None;
    }

    for _ in 0..4 {
        let mut buf = vec![0u16; (byte_len as usize).div_ceil(2) + 1];
        let mut out_bytes = (buf.len() * 2) as u32;
        // SAFETY: `buf` is allocated with `out_bytes` capacity for UTF-16 registry string output.
        let status = unsafe {
            RegGetValueW(
                hkey,
                PCWSTR(subkey_w.as_ptr()),
                PCWSTR(value_w.as_ptr()),
                RRF_RT_REG_SZ,
                None,
                Some(buf.as_mut_ptr().cast::<c_void>()),
                Some(&mut out_bytes),
            )
        };
        if status == ERROR_MORE_DATA {
            byte_len = out_bytes;
            continue;
        }
        if status != ERROR_SUCCESS {
            return None;
        }
        let u16_len = (out_bytes as usize) / 2;
        let slice = &buf[..u16_len.min(buf.len())];
        let nul_pos = slice.iter().position(|&c| c == 0).unwrap_or(slice.len());
        return String::from_utf16(&slice[..nul_pos]).ok();
    }

    None
}

fn reg_get_dword(hkey: HKEY, subkey: &str, value_name: &str) -> Option<u32> {
    let subkey_w = to_wide_null_str(subkey);
    let value_w = to_wide_null_str(value_name);
    let mut val: u32 = 0;
    let mut size: u32 = std::mem::size_of::<u32>() as u32;

    // SAFETY: `val` is a valid 4-byte `u32` buffer matching `size`.
    let status = unsafe {
        RegGetValueW(
            hkey,
            PCWSTR(subkey_w.as_ptr()),
            PCWSTR(value_w.as_ptr()),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut val).cast::<c_void>()),
            Some(&mut size),
        )
    };
    if status == ERROR_SUCCESS {
        Some(val)
    } else {
        None
    }
}

pub fn read_active_steam_user_from_registry() -> Option<u32> {
    reg_get_dword(
        HKEY_CURRENT_USER,
        r"Software\Valve\Steam\ActiveProcess",
        "ActiveUser",
    )
}

pub fn read_steam_root_from_registry() -> Option<PathBuf> {
    let candidates = [
        (HKEY_CURRENT_USER, r"Software\Valve\Steam", "SteamPath"),
        (
            HKEY_LOCAL_MACHINE,
            r"SOFTWARE\WOW6432Node\Valve\Steam",
            "InstallPath",
        ),
        (HKEY_LOCAL_MACHINE, r"SOFTWARE\Valve\Steam", "InstallPath"),
    ];

    for (hive, subkey, value) in candidates {
        if let Some(raw) = reg_get_string(hive, subkey, value)
            && let Ok(normalized) = normalize_steam_path(&raw)
        {
            return Some(normalized);
        }
    }
    None
}

pub(crate) fn is_steam_pid_alive(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }

    // SAFETY: Opening process handle with limited query rights only; closed via `OwnedHandle`.
    let Ok(raw_handle) = (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) })
    else {
        return false;
    };
    let Some(handle) = OwnedHandle::new(raw_handle) else {
        return false;
    };

    let mut exit_code: u32 = 0;
    // SAFETY: `handle` is a live process handle owned by `OwnedHandle`.
    if unsafe { GetExitCodeProcess(handle.as_raw(), &mut exit_code) }.is_err() {
        return false;
    }
    if exit_code != STILL_ACTIVE.0 as u32 {
        return false;
    }

    let mut buf = vec![0u16; 260];
    for _ in 0..4 {
        let mut cap = buf.len() as u32;
        // SAFETY: `buf` has `cap` UTF-16 code units; `QueryFullProcessImageNameW` writes up to `cap` units.
        match unsafe {
            QueryFullProcessImageNameW(
                handle.as_raw(),
                PROCESS_NAME_WIN32,
                PWSTR(buf.as_mut_ptr()),
                &mut cap,
            )
        } {
            Ok(()) => {
                let os = std::ffi::OsString::from_wide(&buf[..cap as usize]);
                return Path::new(&os)
                    .file_name()
                    .and_then(OsStr::to_str)
                    .is_some_and(|name| name.eq_ignore_ascii_case("steam.exe"));
            }
            Err(err) if WIN32_ERROR::from_error(&err) == Some(ERROR_INSUFFICIENT_BUFFER) => {
                buf.resize(buf.len() * 2, 0);
            }
            Err(_) => return false,
        }
    }

    false
}

pub fn is_steam_process_running() -> bool {
    let Some(pid) = reg_get_dword(
        HKEY_CURRENT_USER,
        r"Software\Valve\Steam\ActiveProcess",
        "pid",
    ) else {
        return false;
    };
    is_steam_pid_alive(pid)
}

pub(crate) fn validate_steam_session(
    pid: Option<u32>,
    active_user: Option<u32>,
    is_pid_steam: impl FnOnce(u32) -> bool,
) -> Result<(), LauncherError> {
    let Some(pid) = pid.filter(|&p| p > 0) else {
        return Err(LauncherError::new(
            ErrorCode::SteamNotRunning,
            "Steam client is not running (no active Steam PID)",
        ));
    };
    if active_user.filter(|&u| u > 0).is_none() {
        return Err(LauncherError::new(
            ErrorCode::SteamNotRunning,
            "Steam user session is not logged in (ActiveUser is 0)",
        ));
    }
    if !is_pid_steam(pid) {
        return Err(LauncherError::new(
            ErrorCode::SteamNotRunning,
            "Steam client process is not active",
        ));
    }
    Ok(())
}

pub(crate) fn verify_steam_session_ready() -> Result<(), LauncherError> {
    let pid = reg_get_dword(
        HKEY_CURRENT_USER,
        r"Software\Valve\Steam\ActiveProcess",
        "pid",
    );
    let active_user = reg_get_dword(
        HKEY_CURRENT_USER,
        r"Software\Valve\Steam\ActiveProcess",
        "ActiveUser",
    );
    validate_steam_session(pid, active_user, is_steam_pid_alive)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dto::GameDirSource;
    use crate::error::ErrorCode;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn unique_temp_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "wrc4_game_detect_{label}_{}_{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    fn write_game_markers(dir: &Path) {
        std::fs::create_dir_all(dir).expect("create game dir");
        std::fs::write(dir.join("WRC4.exe"), b"MZ").expect("write WRC4.exe");
        std::fs::write(dir.join("MIXFILES.LST"), b"MIX").expect("write MIXFILES.LST");
    }

    #[test]
    fn normalize_steam_path_handles_forward_and_escaped_slashes() {
        assert_eq!(
            normalize_steam_path(r"c:/program files (x86)/steam").expect("forward"),
            PathBuf::from(r"c:\program files (x86)\steam")
        );
        assert_eq!(
            normalize_steam_path(r"D:\\SteamLibrary\\").expect("escaped"),
            PathBuf::from(r"D:\SteamLibrary")
        );
        let err = normalize_steam_path(r"\\server\share\Steam").expect_err("unc");
        assert_eq!(err.code, ErrorCode::InvalidGameDir);
    }

    #[test]
    fn parse_vdf_handles_modern_and_legacy_libraryfolders_and_escapes() {
        let modern = r#"
// Steam library folders
"libraryfolders"
{
    "0"
    {
        "path"		"C:\\Program Files (x86)\\Steam"
        "label"		"Main \"Drive\""
        "apps"
        {
            "228980"		"123"
        }
    }
    "1"
    {
        "path"		"D:\\SteamLibrary\\"
        "apps"
        {
            "256330"		"5981234"
        }
    }
}
"#;
        let parsed_modern = parse_vdf(modern).expect("modern vdf");
        assert_eq!(parsed_modern.len(), 1);
        assert_eq!(parsed_modern[0].0, "libraryfolders");

        let legacy = r#"
"LibraryFolders"
{
    "TimeNextStatsReport"		"1600000000"
    "1"		"E:\\Games\\SteamLib"
}
"#;
        let parsed_legacy = parse_vdf(legacy).expect("legacy vdf");
        assert_eq!(parsed_legacy.len(), 1);
        assert_eq!(parsed_legacy[0].0, "LibraryFolders");
    }

    #[test]
    fn parse_vdf_rejects_malformed_braces_and_unterminated_quotes() {
        let unterminated = "\"libraryfolders\" { \"0\" { \"path\" \"C:\\\\Steam } }";
        let err1 = parse_vdf(unterminated).expect_err("unterminated quote");
        assert_eq!(err1.code, ErrorCode::ConfigParseFailed);

        let extra_brace = "\"libraryfolders\" { \"0\" { \"path\" \"C:\\\\Steam\" } } }";
        let err2 = parse_vdf(extra_brace).expect_err("extra closing brace");
        assert_eq!(err2.code, ErrorCode::ConfigParseFailed);

        let unclosed_brace = "\"libraryfolders\" { \"0\" { \"path\" \"C:\\\\Steam\" }";
        let err3 = parse_vdf(unclosed_brace).expect_err("unclosed brace");
        assert_eq!(err3.code, ErrorCode::ConfigParseFailed);
    }

    #[test]
    fn detect_environment_resolves_multi_library_and_custom_installdir() {
        let root = unique_temp_dir("multi_lib");
        let steam_root = root.join("Steam");
        let lib2 = root.join("Lib2");
        let game_dir = lib2.join("steamapps").join("common").join("WRC 4 Custom");
        write_game_markers(&game_dir);

        std::fs::create_dir_all(steam_root.join("steamapps")).expect("steamapps");
        std::fs::create_dir_all(lib2.join("steamapps")).expect("lib2 steamapps");

        let lib2_escaped = lib2.to_string_lossy().replace('\\', r"\\");
        let steam_escaped = steam_root.to_string_lossy().replace('\\', r"\\");
        let vdf = format!(
            "\"libraryfolders\"\n{{\n    \"0\" {{ \"path\" \"{steam_escaped}\" \"apps\" {{}} }}\n    \"1\" {{ \"path\" \"{lib2_escaped}\" \"apps\" {{ \"256330\" \"100\" }} }}\n}}\n"
        );
        std::fs::write(steam_root.join("steamapps").join("libraryfolders.vdf"), vdf)
            .expect("write libraryfolders.vdf");

        let acf =
            "\"AppState\"\n{\n    \"appid\" \"256330\"\n    \"installdir\" \"WRC 4 Custom\"\n}\n";
        std::fs::write(lib2.join("steamapps").join("appmanifest_256330.acf"), acf)
            .expect("write acf");

        let probe = EnvironmentProbe {
            steam_root: Some(steam_root),
            active_user: None,
            config_path: root
                .join("AppData")
                .join("Milestone")
                .join("WRC4")
                .join("Config.ini"),
            settings_path: root
                .join("AppData")
                .join("WRC4-Launcher")
                .join("settings.json"),
            steam_running: true,
        };
        let status = detect_environment_with(&probe).expect("detect env");
        assert_eq!(status.game_dir_source, GameDirSource::RegistryVdf);
        assert_eq!(
            status.game_dir.as_deref(),
            Some(
                validate_game_dir(&game_dir)
                    .expect("canonical")
                    .to_string_lossy()
                    .as_ref()
            )
        );
        assert!(status.steam_running);
        assert!(!status.config_exists);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn detect_environment_returns_not_found_when_steam_missing() {
        let root = unique_temp_dir("not_found");
        let probe = EnvironmentProbe {
            steam_root: None,
            active_user: None,
            config_path: root.join("Config.ini"),
            settings_path: root.join("settings.json"),
            steam_running: false,
        };
        let status = detect_environment_with(&probe).expect("detect env missing");
        assert_eq!(status.game_dir_source, GameDirSource::NotFound);
        assert_eq!(status.game_dir, None);
        assert!(!status.steam_running);
        assert!(!status.steam_cloud_active);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn set_manual_game_dir_rejects_unc_relative_and_missing_markers() {
        let root = unique_temp_dir("manual_reject");
        let empty_dir = root.join("empty");
        std::fs::create_dir_all(&empty_dir).expect("empty dir");

        let probe = EnvironmentProbe {
            steam_root: None,
            active_user: None,
            config_path: root.join("Config.ini"),
            settings_path: root.join("settings.json"),
            steam_running: false,
        };

        let unc_err = set_manual_game_dir_with(r"\\server\share\WRC4", &probe).expect_err("unc");
        assert_eq!(unc_err.code, ErrorCode::InvalidGameDir);

        let rel_err = set_manual_game_dir_with(".", &probe).expect_err("relative");
        assert_eq!(rel_err.code, ErrorCode::InvalidGameDir);

        let marker_err =
            set_manual_game_dir_with(&empty_dir.to_string_lossy(), &probe).expect_err("markers");
        assert_eq!(marker_err.code, ErrorCode::InvalidGameDir);

        let data_mix_only = root.join("data_mix_only");
        std::fs::create_dir_all(&data_mix_only).expect("data_mix_only dir");
        std::fs::write(data_mix_only.join("WRC4.exe"), b"MZ").expect("write WRC4.exe");
        std::fs::write(data_mix_only.join("Data.mix"), b"MIX").expect("write Data.mix");
        let missing_mixfiles_err =
            set_manual_game_dir_with(&data_mix_only.to_string_lossy(), &probe)
                .expect_err("missing MIXFILES.LST");
        assert_eq!(missing_mixfiles_err.code, ErrorCode::InvalidGameDir);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn set_manual_game_dir_persists_settings_and_detect_honors_override() {
        let root = unique_temp_dir("manual_persist");
        let game_dir = root.join("ManualWRC4");
        write_game_markers(&game_dir);

        let probe = EnvironmentProbe {
            steam_root: None,
            active_user: None,
            config_path: root.join("Config.ini"),
            settings_path: root.join("settings.json"),
            steam_running: false,
        };

        let saved = set_manual_game_dir_with(&game_dir.to_string_lossy(), &probe)
            .expect("set manual game dir");
        assert_eq!(saved.game_dir_source, GameDirSource::Manual);
        assert_eq!(
            saved.game_dir.as_deref(),
            Some(
                validate_game_dir(&game_dir)
                    .expect("canonical")
                    .to_string_lossy()
                    .as_ref()
            )
        );

        let detected = detect_environment_with(&probe).expect("detect after manual");
        assert_eq!(detected.game_dir_source, GameDirSource::Manual);
        assert_eq!(detected.game_dir, saved.game_dir);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn detect_steam_cloud_handles_active_and_disabled_accounts_without_false_positives() {
        let root = unique_temp_dir("steam_cloud");
        let steam_root = root.join("Steam");

        // Account 1: remotecache.vdf has only ChangeNumber (no file entries) -> false
        let acc1 = steam_root.join("userdata").join("111111").join("256330");
        std::fs::create_dir_all(&acc1).expect("acc1");
        std::fs::write(
            acc1.join("remotecache.vdf"),
            "\"256330\"\n{\n    \"ChangeNumber\" \"0\"\n}\n",
        )
        .expect("write acc1 remotecache");
        assert!(!detect_steam_cloud_in_userdata(&steam_root, None));

        // Account 2: remotecache.vdf has a file entry, but localconfig.vdf has "cloud" "0" -> suppressed
        let acc2_game = steam_root.join("userdata").join("222222").join("256330");
        let acc2_cfg = steam_root.join("userdata").join("222222").join("config");
        std::fs::create_dir_all(&acc2_game).expect("acc2_game");
        std::fs::create_dir_all(&acc2_cfg).expect("acc2_cfg");
        std::fs::write(
            acc2_game.join("remotecache.vdf"),
            "\"256330\"\n{\n    \"Config.ini\"\n    {\n        \"size\" \"247\"\n    }\n}\n",
        )
        .expect("write acc2 remotecache");
        std::fs::write(
            acc2_cfg.join("localconfig.vdf"),
            "\"UserLocalConfigStore\"\n{\n    \"Software\"\n    {\n        \"Valve\"\n        {\n            \"Steam\"\n            {\n                \"apps\"\n                {\n                    \"256330\"\n                    {\n                        \"cloud\" \"0\"\n                    }\n                }\n            }\n        }\n    }\n}\n",
        )
        .expect("write acc2 localconfig");
        assert!(!detect_steam_cloud_in_userdata(&steam_root, None));

        // Enable cloud on Account 2 -> true
        std::fs::write(
            acc2_cfg.join("localconfig.vdf"),
            "\"UserLocalConfigStore\"\n{\n    \"Software\"\n    {\n        \"Valve\"\n        {\n            \"Steam\"\n            {\n                \"apps\"\n                {\n                    \"256330\"\n                    {\n                        \"cloud\" \"1\"\n                    }\n                }\n            }\n        }\n    }\n}\n",
        )
        .expect("enable acc2 cloud");
        assert!(detect_steam_cloud_in_userdata(&steam_root, None));

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn validate_steam_session_requires_nonzero_pid_active_user_and_live_steam() {
        assert_eq!(
            validate_steam_session(None, Some(1), |_| true)
                .expect_err("missing pid")
                .code,
            ErrorCode::SteamNotRunning
        );
        assert_eq!(
            validate_steam_session(Some(0), Some(1), |_| true)
                .expect_err("zero pid")
                .code,
            ErrorCode::SteamNotRunning
        );
        assert_eq!(
            validate_steam_session(Some(4242), None, |_| true)
                .expect_err("missing ActiveUser")
                .code,
            ErrorCode::SteamNotRunning
        );
        assert_eq!(
            validate_steam_session(Some(4242), Some(0), |_| true)
                .expect_err("zero ActiveUser")
                .code,
            ErrorCode::SteamNotRunning
        );
        assert_eq!(
            validate_steam_session(Some(4242), Some(12345), |_| false)
                .expect_err("dead or non-steam pid")
                .code,
            ErrorCode::SteamNotRunning
        );
        validate_steam_session(Some(4242), Some(12345), |pid| pid == 4242)
            .expect("valid steam session");
    }

    #[test]
    fn resolve_wrc4_config_path_and_normalize_steam_path_reject_invalid_inputs() {
        assert_eq!(
            resolve_wrc4_config_path(None)
                .expect_err("None APPDATA")
                .code,
            ErrorCode::ConfigNotFound
        );
        assert_eq!(
            resolve_wrc4_config_path(Some(OsStr::new("")))
                .expect_err("empty APPDATA")
                .code,
            ErrorCode::ConfigNotFound
        );

        for invalid in [
            "",
            "   ",
            "C:\\Ste\nam",
            r"\\server\share",
            "//server/share",
        ] {
            assert_eq!(
                normalize_steam_path(invalid).expect_err(invalid).code,
                ErrorCode::InvalidGameDir
            );
        }

        assert_eq!(
            normalize_steam_path("C:/").expect("drive root"),
            PathBuf::from(r"C:\")
        );
    }

    #[test]
    fn parse_vdf_rejects_malformed_inputs() {
        let malformed = [
            r#""unterminated"#,
            r#"{ "a" "b" }"#,
            r#""Root" { "KeyOnly" }"#,
            r#""Root" { "a" "b" } }"#,
            r#""DanglingKey""#,
            r#""Root" { "a" "b""#,
        ];
        for raw in malformed {
            let err = parse_vdf(raw).expect_err(raw);
            assert_eq!(err.code, ErrorCode::ConfigParseFailed);
        }
    }

    #[test]
    fn detect_environment_with_handles_corrupt_settings_stale_manual_and_readonly_config() {
        use crate::win32_raii::{get_file_attributes, set_file_attributes};
        use windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_READONLY;

        let root = unique_temp_dir("detect_neg");
        let steam_root = root.join("Steam");
        let steam_game = steam_root.join("steamapps").join("common").join("WRC 4");
        write_game_markers(&steam_game);

        let config_path = root.join("Config.ini");
        std::fs::write(&config_path, "[Language]\r\nLanguageID=1\r\n").expect("write config");
        let attrs = get_file_attributes(&config_path).expect("attrs");
        set_file_attributes(&config_path, attrs | FILE_ATTRIBUTE_READONLY.0).expect("set ro");

        let settings_path = root.join("settings.json");
        std::fs::write(&settings_path, "{bad json").expect("write corrupt settings");

        let probe = EnvironmentProbe {
            steam_root: Some(steam_root),
            active_user: None,
            config_path: config_path.clone(),
            settings_path: settings_path.clone(),
            steam_running: false,
        };

        let corrupt_err = detect_environment_with(&probe).expect_err("corrupt settings fails loud");
        assert_eq!(corrupt_err.code, ErrorCode::ConfigParseFailed);

        let stale_settings = crate::settings::LauncherSettings {
            manual_game_dir: Some(root.join("MissingDir").to_string_lossy().into_owned()),
            ..Default::default()
        };
        crate::settings::save_to_path(&settings_path, &stale_settings).expect("save stale");

        let status = detect_environment_with(&probe).expect("falls back to Steam root");
        assert_eq!(status.game_dir_source, GameDirSource::RegistryVdf);
        assert!(status.config_exists);
        assert!(status.config_is_read_only);

        let _ = set_file_attributes(&config_path, attrs);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn detect_steam_cloud_handles_cloud_enabled_zero_non_numeric_and_malformed_vdf() {
        let root = unique_temp_dir("cloud_edge");
        let steam_root = root.join("Steam");

        let non_numeric = steam_root
            .join("userdata")
            .join("not_a_number")
            .join("256330");
        std::fs::create_dir_all(&non_numeric).expect("non_numeric");
        std::fs::write(
            non_numeric.join("remotecache.vdf"),
            "\"256330\"\n{\n    \"Config.ini\"\n    {\n        \"size\" \"247\"\n    }\n}\n",
        )
        .expect("write non_numeric remotecache");

        let malformed = steam_root.join("userdata").join("333333").join("256330");
        std::fs::create_dir_all(&malformed).expect("malformed");
        std::fs::write(malformed.join("remotecache.vdf"), "\"256330\" { \"unclosed")
            .expect("bad vdf");

        let acc_ce = steam_root.join("userdata").join("444444").join("256330");
        let acc_ce_cfg = steam_root.join("userdata").join("444444").join("config");
        std::fs::create_dir_all(&acc_ce).expect("acc_ce");
        std::fs::create_dir_all(&acc_ce_cfg).expect("acc_ce_cfg");
        std::fs::write(
            acc_ce.join("remotecache.vdf"),
            "\"256330\"\n{\n    \"Config.ini\"\n    {\n        \"size\" \"247\"\n    }\n}\n",
        )
        .expect("write acc_ce remotecache");
        std::fs::write(
            acc_ce_cfg.join("localconfig.vdf"),
            "\"UserLocalConfigStore\" { \"Software\" { \"Valve\" { \"Steam\" { \"apps\" { \"256330\" { \"CloudEnabled\" \"0\" } } } } } }",
        )
        .expect("write acc_ce localconfig");

        assert!(!detect_steam_cloud_in_userdata(&steam_root, None));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn resolve_game_dir_rejects_acf_traversal_and_falls_back_to_common_wrc4() {
        let root = unique_temp_dir("acf_traversal");
        let steam_root = root.join("Steam");
        let steamapps = steam_root.join("steamapps");
        let evil_dir = steamapps.join("Evil");
        write_game_markers(&evil_dir);
        let fallback_dir = steamapps.join("common").join("WRC 4");
        write_game_markers(&fallback_dir);

        std::fs::write(
            steamapps.join("appmanifest_256330.acf"),
            "\"AppState\"\n{\n    \"installdir\" \"..\\\\Evil\"\n}\n",
        )
        .expect("write acf");

        let resolved = resolve_game_dir_from_steam_root(&steam_root).expect("fallback to WRC 4");
        assert_eq!(
            resolved,
            validate_game_dir(&fallback_dir).expect("canonical")
        );

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn set_manual_game_dir_recovers_from_corrupt_settings_json() {
        let root = unique_temp_dir("manual_recover");
        let game_dir = root.join("ManualWRC4");
        write_game_markers(&game_dir);
        let settings_path = root.join("settings.json");
        std::fs::write(&settings_path, "{corrupt").expect("write corrupt settings");

        let probe = EnvironmentProbe {
            steam_root: None,
            active_user: None,
            config_path: root.join("Config.ini"),
            settings_path: settings_path.clone(),
            steam_running: false,
        };

        let status = set_manual_game_dir_with(&game_dir.to_string_lossy(), &probe)
            .expect("recovers corrupt settings and sets manual dir");
        assert_eq!(status.game_dir_source, GameDirSource::Manual);
        assert!(root.join("settings.json.corrupt").is_file());

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn parse_vdf_strips_utf8_bom_and_scopes_steam_cloud_by_active_user_and_loginusers() {
        let bom_vdf = "\u{FEFF}\"AppState\"\n{\n    \"installdir\" \"WRC 4\"\n}\n";
        let parsed = parse_vdf(bom_vdf).expect("BOM VDF should parse");
        let app_state = find_vdf_table_ci(&parsed, "AppState").expect("AppState");
        assert_eq!(find_vdf_str_ci(app_state, "installdir"), Some("WRC 4"));

        let root = unique_temp_dir("cloud_scope");
        let steam_root = root.join("Steam");
        // User 111 has cloud active; User 222 has no remotecache.
        let user1_app = steam_root.join("userdata").join("111").join("256330");
        let user2_dir = steam_root.join("userdata").join("222");
        std::fs::create_dir_all(&user1_app).expect("mkdir u1");
        std::fs::create_dir_all(&user2_dir).expect("mkdir u2");
        std::fs::write(
            user1_app.join("remotecache.vdf"),
            "\"256330\"\n{\n    \"Config.ini\"\n    {\n        \"size\" \"247\"\n    }\n}\n",
        )
        .expect("write remotecache");

        // ActiveUser = 222 scopes only to 222 -> false.
        assert!(!detect_steam_cloud_in_userdata(&steam_root, Some(222)));
        // ActiveUser = 111 scopes to 111 -> true.
        assert!(detect_steam_cloud_in_userdata(&steam_root, Some(111)));

        // ActiveUser = None/0 falls back to loginusers.vdf MostRecent == "1" (76561197960265728 + 222 = 76561197960265950).
        std::fs::create_dir_all(steam_root.join("config")).expect("mkdir config");
        std::fs::write(
            steam_root.join("config").join("loginusers.vdf"),
            "\"users\"\n{\n    \"76561197960265950\"\n    {\n        \"MostRecent\" \"1\"\n    }\n}\n",
        )
        .expect("write loginusers");
        assert!(!detect_steam_cloud_in_userdata(&steam_root, Some(0)));

        // Malformed VDF surfaces verification-failure warning instead of silent false.
        std::fs::write(
            steam_root.join("config").join("loginusers.vdf"),
            "\"users\" { \"unclosed\"",
        )
        .expect("write malformed loginusers");
        let warning = steam_cloud_warning_for_root(Some(&steam_root), None)
            .expect("malformed VDF must surface warning");
        assert!(warning.contains("malformed Steam VDF"), "got: {warning}");

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn steam_cloud_snapshot_status_flags_pending_syncstate() {
        let root = unique_temp_dir("cloud_syncstate");
        let steam_root = root.join("Steam");
        let app_dir = steam_root.join("userdata").join("111").join(WRC4_APP_ID);
        std::fs::create_dir_all(&app_dir).expect("mkdir");

        // syncstate "1" is synced and must NOT trigger the pending warning.
        std::fs::write(
            app_dir.join("remotecache.vdf"),
            format!(
                "\"{WRC4_APP_ID}\"\n{{\n    \"Saves/Career\"\n    {{\n        \"root\" \"4\"\n        \"syncstate\" \"1\"\n    }}\n}}\n"
            ),
        )
        .expect("write synced remotecache");
        let (active_synced, warning_synced) =
            steam_cloud_snapshot_status(Some(&steam_root), Some(111));
        assert!(active_synced);
        let synced_msg = warning_synced.expect("active Steam Cloud still warns");
        assert!(
            !synced_msg.contains("syncstate !="),
            "syncstate=1 must not warn as pending, got: {synced_msg}"
        );

        // syncstate "3" is pending/unsynced and MUST trigger the pending warning.
        std::fs::write(
            app_dir.join("remotecache.vdf"),
            format!(
                "\"{WRC4_APP_ID}\"\n{{\n    \"Saves/Career\"\n    {{\n        \"root\" \"4\"\n        \"syncstate\" \"3\"\n    }}\n}}\n"
            ),
        )
        .expect("write pending remotecache");

        let (active, warning) = steam_cloud_snapshot_status(Some(&steam_root), Some(111));
        assert!(active);
        let msg = warning.expect("pending syncstate must warn");
        assert!(msg.contains("syncstate != 1"), "got: {msg}");

        let _ = std::fs::remove_dir_all(&root);
    }
}
