use std::ffi::{OsStr, OsString, c_void};
use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};

use tauri::Manager;
use windows::Win32::Foundation::{
    E_ACCESSDENIED, ERROR_ALREADY_EXISTS, ERROR_CANCELLED, ERROR_FILE_NOT_FOUND, HWND,
    VARIANT_TRUE, WAIT_OBJECT_0,
};
use windows::Win32::NetworkManagement::WindowsFirewall::{
    INetFwPolicy2, INetFwRule, NET_FW_ACTION_BLOCK, NET_FW_PROFILE2_ALL, NET_FW_PROFILE2_DOMAIN,
    NET_FW_PROFILE2_PRIVATE, NET_FW_PROFILE2_PUBLIC, NET_FW_RULE_DIR_OUT, NetFwPolicy2, NetFwRule,
};
use windows::Win32::System::Com::{
    BIND_OPTS, BIND_OPTS3, CLSCTX_INPROC_SERVER, CLSCTX_LOCAL_SERVER, CoCreateInstance, CoGetObject,
};
use windows::Win32::System::SystemInformation::GetSystemDirectoryW;
use windows::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject};
use windows::Win32::UI::Shell::{SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW};
use windows::core::{BSTR, HRESULT, PCWSTR, w};

use crate::AppState;
use crate::dto::{FirewallState, FirewallStatus};
use crate::error::{ErrorCode, LauncherError};
use crate::win32_raii::{OwnedHandle, run_on_sta_thread, to_wide_null};

pub const FIREWALL_RULE_NAME: &str = "WRC4-Launcher Outbound Block (WRC4.exe)";

const REQUIRED_PROFILES_MASK: i32 =
    NET_FW_PROFILE2_DOMAIN.0 | NET_FW_PROFILE2_PRIVATE.0 | NET_FW_PROFILE2_PUBLIC.0;
const MAX_DUP_REMOVALS: usize = 16;

fn rule_covers_all_profiles(profiles: i32) -> bool {
    (profiles & REQUIRED_PROFILES_MASK) == REQUIRED_PROFILES_MASK
}

fn normalize_win_path_components(raw: &str) -> Vec<String> {
    let trimmed = raw.trim();
    let stripped = trimmed
        .strip_prefix(r"\\?\")
        .or_else(|| trimmed.strip_prefix("//?/"))
        .unwrap_or(trimmed);
    let normalized = stripped.replace('/', "\\");
    Path::new(&normalized)
        .components()
        .map(|c| c.as_os_str().to_string_lossy().to_ascii_lowercase())
        .collect()
}

pub(crate) fn firewall_rule_matches_exe(
    rule_app_name: Option<&str>,
    expected_game_dir: Option<&Path>,
) -> bool {
    let Some(raw) = rule_app_name.map(str::trim).filter(|s| !s.is_empty()) else {
        return false;
    };

    match expected_game_dir {
        Some(dir) => {
            let expected = dir.join("WRC4.exe");
            let expected_raw = expected.to_string_lossy();
            normalize_win_path_components(raw) == normalize_win_path_components(&expected_raw)
        }
        None => {
            let stripped = raw
                .strip_prefix(r"\\?\")
                .or_else(|| raw.strip_prefix("//?/"))
                .unwrap_or(raw);
            let normalized = stripped.replace('/', "\\");
            Path::new(&normalized)
                .file_name()
                .and_then(OsStr::to_str)
                .is_some_and(|name| name.eq_ignore_ascii_case("WRC4.exe"))
        }
    }
}

pub(crate) fn validate_firewall_exe_path(path: &Path) -> Result<String, LauncherError> {
    let raw = path.to_string_lossy();
    if raw.trim().is_empty() || raw.contains('"') || raw.chars().any(char::is_control) {
        return Err(LauncherError::new(
            ErrorCode::InvalidGameDir,
            "Firewall executable path contains disallowed characters",
        )
        .with_detail(raw.into_owned()));
    }
    Ok(raw.into_owned())
}

pub(crate) fn is_elevation_cancelled(hr: HRESULT) -> bool {
    hr == ERROR_CANCELLED.to_hresult()
}

pub(crate) fn map_query_hresult(hr: HRESULT) -> Result<FirewallStatus, LauncherError> {
    if hr == E_ACCESSDENIED {
        return Ok(FirewallStatus {
            state: FirewallState::UnknownRequiresElevation,
            rules_found: Vec::new(),
        });
    }
    if hr == ERROR_FILE_NOT_FOUND.to_hresult() {
        return Ok(FirewallStatus {
            state: FirewallState::Disabled,
            rules_found: Vec::new(),
        });
    }
    Err(LauncherError::new(
        ErrorCode::Win32ApiError,
        "Failed to query Windows Firewall rule",
    )
    .with_detail(format!("HRESULT 0x{:08X}", hr.0 as u32)))
}

pub(crate) fn validate_netsh_delete_exit_code(code: u32) -> Result<(), LauncherError> {
    if code == 0 || code == 1 {
        Ok(())
    } else {
        Err(LauncherError::new(
            ErrorCode::FirewallUpdateFailed,
            "netsh failed to delete firewall rule",
        )
        .with_detail(format!("exit code {code}")))
    }
}

pub(crate) fn validate_netsh_add_exit_code(code: u32) -> Result<(), LauncherError> {
    if code == 0 {
        Ok(())
    } else {
        Err(LauncherError::new(
            ErrorCode::FirewallUpdateFailed,
            "netsh failed to add firewall rule",
        )
        .with_detail(format!("exit code {code}")))
    }
}

#[tauri::command]
pub async fn query_firewall_status(app: tauri::AppHandle) -> Result<FirewallStatus, LauncherError> {
    crate::run_blocking(move || {
        let state = app.state::<AppState>();
        query_firewall_status_with(&state)
    })
    .await
}

pub(crate) fn query_firewall_status_with(
    state: &AppState,
) -> Result<FirewallStatus, LauncherError> {
    let expected_game_dir = state.snapshot()?.game_dir;
    run_on_sta_thread(move || query_firewall_status_com(expected_game_dir.as_deref()))
}

fn query_firewall_status_com(
    expected_game_dir: Option<&Path>,
) -> Result<FirewallStatus, LauncherError> {
    let policy: INetFwPolicy2 =
        // SAFETY: COM STA is initialized on this thread; instantiating `NetFwPolicy2`.
        match unsafe { CoCreateInstance(&NetFwPolicy2, None, CLSCTX_INPROC_SERVER) } {
            Ok(p) => p,
            Err(err) => return map_query_hresult(err.code()),
        };

    // SAFETY: `policy` is a valid `INetFwPolicy2` COM interface.
    let rules = match unsafe { policy.Rules() } {
        Ok(r) => r,
        Err(err) => return map_query_hresult(err.code()),
    };

    let rule_name = BSTR::from(FIREWALL_RULE_NAME);
    // SAFETY: `rules` is a valid `INetFwRules` COM interface; `rule_name` is a valid BSTR.
    let rule = match unsafe { rules.Item(&rule_name) } {
        Ok(r) => r,
        Err(err) => return map_query_hresult(err.code()),
    };

    // SAFETY: `rule` is a valid `INetFwRule` COM interface.
    let enabled = unsafe { rule.Enabled() }.map_err(|err| {
        LauncherError::new(ErrorCode::Win32ApiError, "Failed to read rule Enabled")
            .with_detail(err.to_string())
    })?;
    // SAFETY: `rule` is a valid `INetFwRule` COM interface.
    let action = unsafe { rule.Action() }.map_err(|err| {
        LauncherError::new(ErrorCode::Win32ApiError, "Failed to read rule Action")
            .with_detail(err.to_string())
    })?;
    // SAFETY: `rule` is a valid `INetFwRule` COM interface.
    let direction = unsafe { rule.Direction() }.map_err(|err| {
        LauncherError::new(ErrorCode::Win32ApiError, "Failed to read rule Direction")
            .with_detail(err.to_string())
    })?;
    // SAFETY: `rule` is a valid `INetFwRule` COM interface.
    let profiles = unsafe { rule.Profiles() }.map_err(|err| {
        LauncherError::new(ErrorCode::Win32ApiError, "Failed to read rule Profiles")
            .with_detail(err.to_string())
    })?;
    // SAFETY: `rule` is a valid `INetFwRule` COM interface.
    let app_name = unsafe { rule.ApplicationName() }.map_err(|err| {
        LauncherError::new(
            ErrorCode::Win32ApiError,
            "Failed to read rule ApplicationName",
        )
        .with_detail(err.to_string())
    })?;
    let app_name_str = String::from_utf16_lossy(&app_name);

    if enabled == VARIANT_TRUE
        && action == NET_FW_ACTION_BLOCK
        && direction == NET_FW_RULE_DIR_OUT
        && rule_covers_all_profiles(profiles)
        && firewall_rule_matches_exe(Some(app_name_str.as_str()), expected_game_dir)
    {
        Ok(FirewallStatus {
            state: FirewallState::Enabled,
            rules_found: vec![FIREWALL_RULE_NAME.to_string()],
        })
    } else {
        Ok(FirewallStatus {
            state: FirewallState::Disabled,
            rules_found: Vec::new(),
        })
    }
}

fn rule_exists_com() -> Result<bool, LauncherError> {
    // SAFETY: COM STA is initialized on this thread; instantiating `NetFwPolicy2`.
    let policy: INetFwPolicy2 =
        unsafe { CoCreateInstance(&NetFwPolicy2, None, CLSCTX_INPROC_SERVER) }.map_err(|err| {
            LauncherError::new(ErrorCode::Win32ApiError, "Failed to query Windows Firewall")
                .with_detail(err.to_string())
        })?;
    // SAFETY: `policy` is a valid `INetFwPolicy2` COM interface.
    let rules = unsafe { policy.Rules() }.map_err(|err| {
        LauncherError::new(ErrorCode::Win32ApiError, "Failed to access firewall rules")
            .with_detail(err.to_string())
    })?;
    let rule_name = BSTR::from(FIREWALL_RULE_NAME);
    // SAFETY: `rules` is a valid `INetFwRules` COM interface; `rule_name` is a valid BSTR.
    match unsafe { rules.Item(&rule_name) } {
        Ok(_) => Ok(true),
        Err(err) if err.code() == ERROR_FILE_NOT_FOUND.to_hresult() => Ok(false),
        Err(err) => Err(LauncherError::new(
            ErrorCode::Win32ApiError,
            "Failed to check firewall rule existence",
        )
        .with_detail(err.to_string())),
    }
}

fn remove_all_matching_rules_with<Rm, Check>(
    mut remove_once: Rm,
    mut item_exists: Check,
) -> Result<(), windows::core::Error>
where
    Rm: FnMut() -> Result<(), windows::core::Error>,
    Check: FnMut() -> Result<bool, windows::core::Error>,
{
    for _ in 0..MAX_DUP_REMOVALS {
        remove_once()?;
        if !item_exists()? {
            return Ok(());
        }
    }
    Err(windows::core::Error::from_hresult(
        ERROR_ALREADY_EXISTS.to_hresult(),
    ))
}

fn apply_via_com_moniker(hwnd: HWND, exe_str: Option<&str>) -> Result<(), windows::core::Error> {
    let mut bo = BIND_OPTS3::default();
    bo.Base.Base.cbStruct = std::mem::size_of::<BIND_OPTS3>() as u32;
    bo.Base.dwClassContext = CLSCTX_LOCAL_SERVER.0;
    bo.hwnd = hwnd;

    // SAFETY: `bo` is properly initialized `BIND_OPTS3` cast to `*const BIND_OPTS`; COM STA is active.
    let policy: INetFwPolicy2 = unsafe {
        CoGetObject(
            w!("Elevation:Administrator!new:{E2B3C97F-6AE1-41AC-817A-F6F92166D7DD}"),
            Some((&raw const bo).cast::<BIND_OPTS>()),
        )
    }?;

    // SAFETY: `policy` is a valid elevated `INetFwPolicy2` COM interface.
    let rules = unsafe { policy.Rules() }?;
    let bstr_name = BSTR::from(FIREWALL_RULE_NAME);
    remove_all_matching_rules_with(
        || {
            // SAFETY: `rules` is a valid elevated `INetFwRules` COM interface; `bstr_name` is a valid BSTR.
            match unsafe { rules.Remove(&bstr_name) } {
                Ok(()) => Ok(()),
                Err(err) if err.code() == ERROR_FILE_NOT_FOUND.to_hresult() => Ok(()),
                Err(err) => Err(err),
            }
        },
        || {
            // SAFETY: `rules` is a valid elevated `INetFwRules` COM interface; `bstr_name` is a valid BSTR.
            match unsafe { rules.Item(&bstr_name) } {
                Ok(_) => Ok(true),
                Err(err) if err.code() == ERROR_FILE_NOT_FOUND.to_hresult() => Ok(false),
                Err(err) => Err(err),
            }
        },
    )?;

    if let Some(exe) = exe_str {
        // SAFETY: Instantiating `NetFwRule` in STA.
        let rule: INetFwRule = unsafe { CoCreateInstance(&NetFwRule, None, CLSCTX_INPROC_SERVER) }?;
        // SAFETY: `rule` is a valid `INetFwRule` COM interface; BSTRs are valid.
        unsafe {
            rule.SetName(&bstr_name)?;
            rule.SetApplicationName(&BSTR::from(exe))?;
            rule.SetDirection(NET_FW_RULE_DIR_OUT)?;
            rule.SetAction(NET_FW_ACTION_BLOCK)?;
            rule.SetProfiles(NET_FW_PROFILE2_ALL.0)?;
            rule.SetEnabled(VARIANT_TRUE)?;
            rules.Add(&rule)?;
        }
    }

    Ok(())
}

fn resolve_system_netsh_path() -> Result<PathBuf, LauncherError> {
    let mut buf = vec![0u16; 260];
    // SAFETY: `buf` is a writable UTF-16 buffer of `buf.len()` code units.
    let mut len = unsafe { GetSystemDirectoryW(Some(&mut buf)) };
    if len == 0 {
        return Err(LauncherError::new(
            ErrorCode::Win32ApiError,
            "Failed to resolve Windows System32 directory",
        ));
    }
    if (len as usize) >= buf.len() {
        buf.resize((len as usize) + 1, 0);
        // SAFETY: `buf` was resized to accommodate the required length plus NUL terminator.
        len = unsafe { GetSystemDirectoryW(Some(&mut buf)) };
        if len == 0 || (len as usize) >= buf.len() {
            return Err(LauncherError::new(
                ErrorCode::Win32ApiError,
                "Failed to resolve Windows System32 directory",
            ));
        }
    }
    let sys_dir = PathBuf::from(OsString::from_wide(&buf[..len as usize]));
    let netsh_path = sys_dir.join("netsh.exe");
    if !netsh_path.is_file() {
        return Err(LauncherError::new(
            ErrorCode::Win32ApiError,
            "System32 netsh.exe was not found",
        )
        .with_detail(netsh_path.display().to_string()));
    }
    Ok(netsh_path)
}

fn run_elevated_netsh(hwnd: HWND, netsh_path: &Path, args: &str) -> Result<u32, LauncherError> {
    let verb_w = to_wide_null(OsStr::new("runas"))?;
    let file_w = to_wide_null(netsh_path.as_os_str())?;
    let params_w = to_wide_null(OsStr::new(args))?;

    let mut sei = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS,
        hwnd,
        lpVerb: PCWSTR(verb_w.as_ptr()),
        lpFile: PCWSTR(file_w.as_ptr()),
        lpParameters: PCWSTR(params_w.as_ptr()),
        nShow: 0i32,
        ..Default::default()
    };

    // SAFETY: `sei` points to valid NUL-terminated UTF-16 buffers for the duration of `ShellExecuteExW`.
    if let Err(err) = unsafe { ShellExecuteExW(&mut sei) } {
        if is_elevation_cancelled(err.code()) {
            return Err(LauncherError::new(
                ErrorCode::FirewallElevationCancelled,
                "UAC elevation cancelled by user",
            ));
        }
        return Err(LauncherError::new(
            ErrorCode::FirewallUpdateFailed,
            "Failed to launch elevated netsh process",
        )
        .with_detail(err.to_string()));
    }

    let Some(proc_handle) = OwnedHandle::new(sei.hProcess) else {
        return Err(LauncherError::new(
            ErrorCode::FirewallUpdateFailed,
            "Elevated netsh did not return a process handle",
        ));
    };

    // SAFETY: `proc_handle` is a valid process handle owned by `OwnedHandle`.
    let wait = unsafe { WaitForSingleObject(proc_handle.as_raw(), 30_000) };
    if wait != WAIT_OBJECT_0 {
        return Err(LauncherError::new(
            ErrorCode::FirewallUpdateFailed,
            "Timed out waiting for elevated netsh",
        ));
    }

    let mut exit_code: u32 = 1;
    // SAFETY: `proc_handle` has exited and is owned by `OwnedHandle`.
    unsafe { GetExitCodeProcess(proc_handle.as_raw(), &mut exit_code) }.map_err(|err| {
        LauncherError::new(
            ErrorCode::FirewallUpdateFailed,
            "Failed to read netsh exit code",
        )
        .with_detail(err.to_string())
    })?;

    Ok(exit_code)
}

fn confirm_netsh_delete_exit_code<R>(code: u32, rule_exists: &mut R) -> Result<(), LauncherError>
where
    R: FnMut() -> Result<bool, LauncherError>,
{
    if code == 0 {
        return Ok(());
    }
    if code != 1 {
        return validate_netsh_delete_exit_code(code);
    }
    match rule_exists() {
        Ok(false) => Ok(()),
        Ok(true) => Err(LauncherError::new(
            ErrorCode::FirewallUpdateFailed,
            "Firewall rule still exists after netsh delete returned exit code 1",
        )),
        Err(err) => {
            eprintln!(
                "Warning: COM firewall rule existence re-check failed after netsh delete exit code 1: {err}"
            );
            Err(LauncherError::new(
                ErrorCode::FirewallUpdateFailed,
                "Failed to verify firewall rule removal after netsh delete returned exit code 1",
            )
            .with_detail(err.to_string()))
        }
    }
}

fn apply_via_netsh_fallback_with_ops<R, N>(
    hwnd: HWND,
    exe_str: Option<&str>,
    mut rule_exists: R,
    mut run_netsh: N,
) -> Result<(), LauncherError>
where
    R: FnMut() -> Result<bool, LauncherError>,
    N: FnMut(HWND, &str) -> Result<u32, LauncherError>,
{
    let delete_line = format!(r#"advfirewall firewall delete rule name="{FIREWALL_RULE_NAME}""#);

    let Some(exe) = exe_str else {
        let code = run_netsh(hwnd, &delete_line)?;
        return confirm_netsh_delete_exit_code(code, &mut rule_exists);
    };

    let add_line = format!(
        r#"advfirewall firewall add rule name="{FIREWALL_RULE_NAME}" dir=out action=block program="{exe}" profile=any enable=yes"#
    );
    // netsh requires filtering flags (dir=out) before the `new` keyword.
    let set_line = format!(
        r#"advfirewall firewall set rule name="{FIREWALL_RULE_NAME}" dir=out new program="{exe}" action=block enable=yes profile=any"#
    );

    match rule_exists() {
        Ok(false) => {
            let code = run_netsh(hwnd, &add_line)?;
            validate_netsh_add_exit_code(code)
        }
        Ok(true) => {
            let set_code = run_netsh(hwnd, &set_line)?;
            if set_code == 0 {
                return Ok(());
            }
            let delete_code = run_netsh(hwnd, &delete_line)?;
            confirm_netsh_delete_exit_code(delete_code, &mut rule_exists)?;
            let add_code = run_netsh(hwnd, &add_line)?;
            validate_netsh_add_exit_code(add_code)
        }
        Err(err) => {
            eprintln!(
                "Warning: COM firewall rule existence probe failed: {err}; falling back to delete+add"
            );
            let delete_code = run_netsh(hwnd, &delete_line)?;
            validate_netsh_delete_exit_code(delete_code)?;
            let add_code = run_netsh(hwnd, &add_line)?;
            validate_netsh_add_exit_code(add_code)
        }
    }
}

#[tauri::command]
pub async fn apply_firewall_rules(
    app: tauri::AppHandle,
    enable: bool,
) -> Result<FirewallStatus, LauncherError> {
    let raw_hwnd: isize = match app.get_webview_window("main").and_then(|w| w.hwnd().ok()) {
        Some(h) => h.0 as isize,
        None => {
            eprintln!(
                "Firewall UAC prompt proceeding without parent HWND (main window unavailable)"
            );
            0
        }
    };
    crate::run_blocking(move || {
        let state = app.state::<AppState>();
        let _op = state.try_begin_op()?;
        apply_firewall_rules_with(raw_hwnd, &state, enable)
    })
    .await
}

fn apply_firewall_rules_exe_with_ops<C, R, N>(
    hwnd: HWND,
    exe_str: Option<&str>,
    enable: bool,
    apply_com: C,
    rule_exists: R,
    run_netsh: N,
) -> Result<FirewallStatus, LauncherError>
where
    C: FnOnce(HWND, Option<&str>) -> Result<(), windows::core::Error>,
    R: FnMut() -> Result<bool, LauncherError>,
    N: FnMut(HWND, &str) -> Result<u32, LauncherError>,
{
    match apply_com(hwnd, exe_str) {
        Ok(()) => {}
        Err(err) if is_elevation_cancelled(err.code()) => {
            return Err(LauncherError::new(
                ErrorCode::FirewallElevationCancelled,
                "UAC elevation cancelled by user",
            ));
        }
        Err(err) => {
            eprintln!(
                "COM firewall update failed (HRESULT 0x{:08X}); falling back to netsh",
                err.code().0 as u32
            );
            apply_via_netsh_fallback_with_ops(hwnd, exe_str, rule_exists, run_netsh)?;
        }
    }

    if enable {
        Ok(FirewallStatus {
            state: FirewallState::Enabled,
            rules_found: vec![FIREWALL_RULE_NAME.to_string()],
        })
    } else {
        Ok(FirewallStatus {
            state: FirewallState::Disabled,
            rules_found: Vec::new(),
        })
    }
}

pub(crate) fn apply_firewall_rules_with(
    raw_hwnd: isize,
    state: &AppState,
    enable: bool,
) -> Result<FirewallStatus, LauncherError> {
    let exe_str = if enable {
        let game_dir = crate::require_pinned_game_dir(state)?;
        Some(validate_firewall_exe_path(&game_dir.join("WRC4.exe"))?)
    } else {
        None
    };

    run_on_sta_thread(move || {
        let hwnd = HWND(raw_hwnd as *mut c_void);
        apply_firewall_rules_exe_with_ops(
            hwnd,
            exe_str.as_deref(),
            enable,
            apply_via_com_moniker,
            rule_exists_com,
            |h, args| {
                let netsh_path = resolve_system_netsh_path()?;
                run_elevated_netsh(h, &netsh_path, args)
            },
        )
    })
}

#[cfg(test)]
pub(crate) fn apply_firewall_rules_with_ops<C, R, N>(
    raw_hwnd: isize,
    state: &AppState,
    enable: bool,
    apply_com: C,
    rule_exists: R,
    run_netsh: N,
) -> Result<FirewallStatus, LauncherError>
where
    C: FnOnce(HWND, Option<&str>) -> Result<(), windows::core::Error>,
    R: FnMut() -> Result<bool, LauncherError>,
    N: FnMut(HWND, &str) -> Result<u32, LauncherError>,
{
    let exe_str = if enable {
        let game_dir = crate::require_pinned_game_dir(state)?;
        Some(validate_firewall_exe_path(&game_dir.join("WRC4.exe"))?)
    } else {
        None
    };

    let hwnd = HWND(raw_hwnd as *mut c_void);
    apply_firewall_rules_exe_with_ops(
        hwnd,
        exe_str.as_deref(),
        enable,
        apply_com,
        rule_exists,
        run_netsh,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use windows::Win32::Foundation::{E_ACCESSDENIED, ERROR_CANCELLED, ERROR_FILE_NOT_FOUND};

    #[test]
    fn validate_firewall_exe_path_rejects_quotes_and_control_chars() {
        let quoted = PathBuf::from(r#"C:\Games\"WRC4"\WRC4.exe"#);
        let err = validate_firewall_exe_path(&quoted).expect_err("quotes rejected");
        assert_eq!(err.code, ErrorCode::InvalidGameDir);

        let ctrl = PathBuf::from("C:\\Games\\WRC4\n\\WRC4.exe");
        let err = validate_firewall_exe_path(&ctrl).expect_err("control chars rejected");
        assert_eq!(err.code, ErrorCode::InvalidGameDir);

        let ok = PathBuf::from(r"C:\Games\WRC 4\WRC4.exe");
        assert_eq!(
            validate_firewall_exe_path(&ok).expect("valid path"),
            r"C:\Games\WRC 4\WRC4.exe"
        );
    }

    #[test]
    fn maps_query_hresults_and_elevation_cancellation() {
        let denied = map_query_hresult(E_ACCESSDENIED).expect("E_ACCESSDENIED maps to Ok");
        assert_eq!(denied.state, FirewallState::UnknownRequiresElevation);
        assert!(denied.rules_found.is_empty());

        let missing =
            map_query_hresult(ERROR_FILE_NOT_FOUND.to_hresult()).expect("NOT_FOUND maps to Ok");
        assert_eq!(missing.state, FirewallState::Disabled);
        assert!(missing.rules_found.is_empty());

        assert!(is_elevation_cancelled(ERROR_CANCELLED.to_hresult()));
        assert!(!is_elevation_cancelled(E_ACCESSDENIED));
    }

    #[test]
    fn validate_netsh_exit_codes_follow_guardrail_1() {
        validate_netsh_delete_exit_code(0).expect("delete exit 0 ok");
        validate_netsh_delete_exit_code(1).expect("delete exit 1 (absent) ok");
        assert_eq!(
            validate_netsh_delete_exit_code(2)
                .expect_err("delete exit 2 fails")
                .code,
            ErrorCode::FirewallUpdateFailed
        );

        validate_netsh_add_exit_code(0).expect("add exit 0 ok");
        assert_eq!(
            validate_netsh_add_exit_code(1)
                .expect_err("add exit 1 fails")
                .code,
            ErrorCode::FirewallUpdateFailed
        );
    }

    #[test]
    fn apply_firewall_enable_requires_pinned_game_dir_without_uac() {
        let state = AppState::new();
        let err = apply_firewall_rules_with(0, &state, true).expect_err("unpinned game_dir");
        assert_eq!(err.code, ErrorCode::GameNotFound);
    }

    #[test]
    fn validate_firewall_exe_path_rejects_empty_and_whitespace() {
        for raw in ["", "   "] {
            let err = validate_firewall_exe_path(Path::new(raw)).expect_err("empty rejected");
            assert_eq!(err.code, ErrorCode::InvalidGameDir);
        }
    }

    #[test]
    fn map_query_hresult_maps_unexpected_hresult_to_win32_api_error() {
        let err = map_query_hresult(windows::core::HRESULT(-2147467259i32))
            .expect_err("E_FAIL must error");
        assert_eq!(err.code, ErrorCode::Win32ApiError);
    }

    #[test]
    fn firewall_rule_matches_exe_normalizes_prefixes_slashes_and_case() {
        assert!(!firewall_rule_matches_exe(None, None));
        assert!(!firewall_rule_matches_exe(Some("   "), None));
        assert!(!firewall_rule_matches_exe(
            Some(r"C:\Games\Other\Game.exe"),
            None
        ));
        assert!(firewall_rule_matches_exe(
            Some(r"\\?\c:/games/wrc 4/wrc4.exe"),
            None
        ));
        assert!(firewall_rule_matches_exe(
            Some(r"\\?\C:\Games\WRC 4\WRC4.exe"),
            Some(Path::new(r"c:/games/wrc 4"))
        ));
        assert!(!firewall_rule_matches_exe(
            Some(r"C:\Games\Other\WRC4.exe"),
            Some(Path::new(r"C:\Games\WRC 4"))
        ));
    }

    #[test]
    fn apply_firewall_rules_with_ops_covers_com_cancel_and_netsh_direct_paths() {
        let state = AppState::new();
        state
            .set_game_dir(PathBuf::from(r"C:\Games\WRC 4"))
            .expect("pin game dir");

        // COM elevation cancelled -> FirewallElevationCancelled without netsh fallback
        let cancel_err = apply_firewall_rules_with_ops(
            0,
            &state,
            true,
            |_, _| {
                Err(windows::core::Error::from_hresult(
                    ERROR_CANCELLED.to_hresult(),
                ))
            },
            || unreachable!("rule_exists not called on COM cancel"),
            |_, _| unreachable!("netsh not called on COM cancel"),
        )
        .expect_err("COM cancel must propagate");
        assert_eq!(cancel_err.code, ErrorCode::FirewallElevationCancelled);

        // COM failure + rule_exists=Ok(false) -> single direct add
        let mut add_args = Vec::new();
        let status = apply_firewall_rules_with_ops(
            0,
            &state,
            true,
            |_, _| Err(windows::core::Error::from_hresult(E_ACCESSDENIED)),
            || Ok(false),
            |_, args| {
                add_args.push(args.to_string());
                Ok(0)
            },
        )
        .expect("netsh add succeeds");
        assert_eq!(status.state, FirewallState::Enabled);
        assert_eq!(add_args.len(), 1);
        assert!(add_args[0].contains("add rule"));
        assert!(!add_args[0].contains("delete rule"));

        // COM failure + rule_exists=Ok(true) -> single direct set rule (exit 0)
        let mut set_args = Vec::new();
        apply_firewall_rules_with_ops(
            0,
            &state,
            true,
            |_, _| Err(windows::core::Error::from_hresult(E_ACCESSDENIED)),
            || Ok(true),
            |_, args| {
                set_args.push(args.to_string());
                Ok(0)
            },
        )
        .expect("netsh set succeeds");
        assert_eq!(set_args.len(), 1);
        assert!(set_args[0].contains("set rule"));

        // COM failure + rule_exists=Err -> two-step fallback (delete 0|1 then add 0)
        let mut two_step_args = Vec::new();
        apply_firewall_rules_with_ops(
            0,
            &state,
            true,
            |_, _| Err(windows::core::Error::from_hresult(E_ACCESSDENIED)),
            || Err(LauncherError::new(ErrorCode::Win32ApiError, "probe failed")),
            |_, args| {
                two_step_args.push(args.to_string());
                Ok(if two_step_args.len() == 1 { 1 } else { 0 })
            },
        )
        .expect("two-step fallback succeeds");
        assert_eq!(two_step_args.len(), 2);
        assert!(two_step_args[0].contains("delete rule"));
        assert!(two_step_args[1].contains("add rule"));

        // enable = false without pinned game_dir succeeds via direct delete when rule is confirmed absent
        let unpinned = AppState::new();
        let mut disable_args = Vec::new();
        let disabled = apply_firewall_rules_with_ops(
            0,
            &unpinned,
            false,
            |_, _| Err(windows::core::Error::from_hresult(E_ACCESSDENIED)),
            || Ok(false),
            |_, args| {
                disable_args.push(args.to_string());
                Ok(1)
            },
        )
        .expect("disable succeeds without pinned game_dir");
        assert_eq!(disabled.state, FirewallState::Disabled);
        assert_eq!(disable_args.len(), 1);
        assert!(disable_args[0].contains("delete rule"));
        assert!(!disable_args[0].contains("add rule"));

        // enable = false with netsh delete=1 and rule still present fails closed
        let still_present = apply_firewall_rules_with_ops(
            0,
            &unpinned,
            false,
            |_, _| Err(windows::core::Error::from_hresult(E_ACCESSDENIED)),
            || Ok(true),
            |_, _| Ok(1),
        )
        .expect_err("delete=1 with rule still present must fail");
        assert_eq!(still_present.code, ErrorCode::FirewallUpdateFailed);

        // enable = false with netsh delete=1 and probe error fails closed
        let probe_err = apply_firewall_rules_with_ops(
            0,
            &unpinned,
            false,
            |_, _| Err(windows::core::Error::from_hresult(E_ACCESSDENIED)),
            || Err(LauncherError::new(ErrorCode::Win32ApiError, "probe failed")),
            |_, _| Ok(1),
        )
        .expect_err("delete=1 with probe error must fail");
        assert_eq!(probe_err.code, ErrorCode::FirewallUpdateFailed);
    }

    #[test]
    fn rule_covers_all_profiles_requires_domain_private_and_public() {
        assert!(rule_covers_all_profiles(0x7));
        assert!(rule_covers_all_profiles(NET_FW_PROFILE2_ALL.0));
        for partial in [0, 0x1, 0x2, 0x3, 0x4, 0x5, 0x6] {
            assert!(
                !rule_covers_all_profiles(partial),
                "profiles mask 0x{partial:x} must not satisfy all profiles"
            );
        }
    }

    #[test]
    fn remove_all_matching_rules_with_removes_duplicates_and_fails_closed_at_limit() {
        use std::cell::Cell;

        let remaining = Cell::new(0usize);
        let mut removals = 0usize;
        remove_all_matching_rules_with(
            || {
                removals += 1;
                remaining.set(remaining.get().saturating_sub(1));
                Ok(())
            },
            || Ok(remaining.get() > 0),
        )
        .expect("zero rules succeeds in 1 pass");
        assert_eq!(removals, 1);

        let remaining = Cell::new(3usize);
        let mut removals = 0usize;
        remove_all_matching_rules_with(
            || {
                removals += 1;
                remaining.set(remaining.get().saturating_sub(1));
                Ok(())
            },
            || Ok(remaining.get() > 0),
        )
        .expect("3 duplicate rules removed");
        assert_eq!(removals, 3);

        let mut removals = 0usize;
        let err = remove_all_matching_rules_with(
            || {
                removals += 1;
                Ok(())
            },
            || Ok(true),
        )
        .expect_err("persistent duplicate beyond MAX_DUP_REMOVALS must fail closed");
        assert_eq!(removals, MAX_DUP_REMOVALS);
        assert_eq!(err.code(), ERROR_ALREADY_EXISTS.to_hresult());
    }

    #[test]
    fn netsh_fallback_uses_direct_utf16_args_set_rule_and_no_temp_script() {
        let state = AppState::new();
        let non_ascii_game_dir = PathBuf::from(r"C:\Games\WRC4 — 日本語");
        state
            .set_game_dir(non_ascii_game_dir.clone())
            .expect("pin non-ascii game dir");
        let expected_exe = non_ascii_game_dir.join("WRC4.exe");
        let expected_exe_str = expected_exe.to_string_lossy().into_owned();

        // Ok(false) -> single direct add (no -f script), non-ASCII verbatim
        let mut add_calls = Vec::new();
        apply_firewall_rules_with_ops(
            0,
            &state,
            true,
            |_, _| Err(windows::core::Error::from_hresult(E_ACCESSDENIED)),
            || Ok(false),
            |_, args| {
                add_calls.push(args.to_string());
                Ok(0)
            },
        )
        .expect("direct add succeeds");
        assert_eq!(add_calls.len(), 1);
        assert!(
            !add_calls[0].contains("-f "),
            "must not use temp script: {}",
            add_calls[0]
        );
        assert!(add_calls[0].contains("add rule"));
        assert!(add_calls[0].contains(&expected_exe_str));

        // Ok(true) + set exit 0 -> single set rule with dir=out BEFORE new
        let mut set_calls = Vec::new();
        apply_firewall_rules_with_ops(
            0,
            &state,
            true,
            |_, _| Err(windows::core::Error::from_hresult(E_ACCESSDENIED)),
            || Ok(true),
            |_, args| {
                set_calls.push(args.to_string());
                Ok(0)
            },
        )
        .expect("direct set succeeds");
        assert_eq!(set_calls.len(), 1);
        assert!(!set_calls[0].contains("-f "));
        assert!(set_calls[0].contains("set rule"));
        let dir_pos = set_calls[0].find("dir=out").expect("dir=out required");
        let new_pos = set_calls[0].find(" new ").expect("new keyword required");
        assert!(
            dir_pos < new_pos,
            "dir=out must appear before new in: {}",
            set_calls[0]
        );
        assert!(set_calls[0].contains(&expected_exe_str));

        // Ok(true) + set exit != 0 -> fail closed to delete (0|1 w/ re-check) + add (0)
        let probe_calls = std::cell::Cell::new(0usize);
        let mut fallback_calls = Vec::new();
        apply_firewall_rules_with_ops(
            0,
            &state,
            true,
            |_, _| Err(windows::core::Error::from_hresult(E_ACCESSDENIED)),
            || {
                let n = probe_calls.get();
                probe_calls.set(n + 1);
                Ok(n == 0)
            },
            |_, args| {
                fallback_calls.push(args.to_string());
                match fallback_calls.len() {
                    1 => Ok(1), // set fails
                    2 => Ok(1), // delete returns 1, re-check confirms absent
                    _ => Ok(0), // add requires 0
                }
            },
        )
        .expect("set failure falls back to delete+add");
        assert_eq!(probe_calls.get(), 2);
        assert_eq!(fallback_calls.len(), 3);
        assert!(fallback_calls[0].contains("set rule"));
        assert!(fallback_calls[1].contains("delete rule"));
        assert!(fallback_calls[2].contains("add rule"));

        // Ok(true) + set exit != 0 + delete exit 1 + re-check Ok(true) -> fails closed before add
        let mut stuck_calls = Vec::new();
        let stuck_err = apply_firewall_rules_with_ops(
            0,
            &state,
            true,
            |_, _| Err(windows::core::Error::from_hresult(E_ACCESSDENIED)),
            || Ok(true),
            |_, args| {
                stuck_calls.push(args.to_string());
                Ok(1)
            },
        )
        .expect_err("delete=1 with rule still present must fail before add");
        assert_eq!(stuck_err.code, ErrorCode::FirewallUpdateFailed);
        assert_eq!(stuck_calls.len(), 2);

        // None (disable) -> single direct delete (no -f script)
        let mut del_calls = Vec::new();
        apply_firewall_rules_with_ops(
            0,
            &AppState::new(),
            false,
            |_, _| Err(windows::core::Error::from_hresult(E_ACCESSDENIED)),
            || Ok(false),
            |_, args| {
                del_calls.push(args.to_string());
                Ok(1)
            },
        )
        .expect("direct delete succeeds");
        assert_eq!(del_calls.len(), 1);
        assert!(!del_calls[0].contains("-f "));
        assert!(del_calls[0].contains("delete rule"));
    }
}
