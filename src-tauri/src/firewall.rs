use std::ffi::{OsStr, OsString, c_void};
use std::fs::OpenOptions;
use std::io::Write;
use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use tauri::Manager;
use windows::Win32::Foundation::{
    E_ACCESSDENIED, ERROR_CANCELLED, ERROR_FILE_NOT_FOUND, HWND, VARIANT_TRUE, WAIT_OBJECT_0,
};
use windows::Win32::NetworkManagement::WindowsFirewall::{
    INetFwPolicy2, INetFwRule, NET_FW_ACTION_BLOCK, NET_FW_PROFILE2_ALL, NET_FW_RULE_DIR_OUT,
    NetFwPolicy2, NetFwRule,
};
use windows::Win32::System::Com::{
    BIND_OPTS, BIND_OPTS3, CLSCTX_INPROC_SERVER, CLSCTX_LOCAL_SERVER, CoCreateInstance, CoGetObject,
};
use windows::Win32::System::SystemInformation::GetSystemDirectoryW;
use windows::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject};
use windows::Win32::UI::Shell::{SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW};
use windows::core::{BSTR, HRESULT, PCWSTR, init_sta, w};

use crate::AppState;
use crate::dto::{FirewallState, FirewallStatus};
use crate::error::{ErrorCode, LauncherError};
use crate::win32_raii::{OwnedHandle, TempFileGuard, to_wide_null};

pub const FIREWALL_RULE_NAME: &str = "WRC4-Launcher Outbound Block (WRC4.exe)";

static NETSH_SCRIPT_COUNTER: AtomicU64 = AtomicU64::new(0);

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

fn run_on_sta_thread<T, F>(f: F) -> Result<T, LauncherError>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, LauncherError> + Send + 'static,
{
    let handle = std::thread::spawn(move || {
        let _sta = init_sta().map_err(|err| {
            LauncherError::new(ErrorCode::Win32ApiError, "Failed to initialize COM STA")
                .with_detail(err.to_string())
        })?;
        // Scope all COM objects/BSTRs inside `f()` so they drop before `_sta`.
        f()
    });

    handle.join().map_err(|_| {
        LauncherError::new(
            ErrorCode::Win32ApiError,
            "Firewall COM worker thread panicked",
        )
    })?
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
    // SAFETY: `rules` is a valid elevated `INetFwRules` COM interface; `bstr_name` is a valid BSTR.
    unsafe { rules.Remove(&bstr_name) }?;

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

fn create_netsh_script_guard(contents: &str) -> Result<(TempFileGuard, String), LauncherError> {
    let seq = NETSH_SCRIPT_COUNTER.fetch_add(1, Ordering::Relaxed);
    let script_path =
        std::env::temp_dir().join(format!("wrc4_netsh_{}_{seq}.txt", std::process::id()));
    let raw = script_path.to_string_lossy().into_owned();
    if raw.contains('"') || raw.chars().any(char::is_control) {
        return Err(LauncherError::new(
            ErrorCode::FirewallUpdateFailed,
            "Temporary netsh script path contains disallowed characters",
        ));
    }

    let guard = TempFileGuard::new(script_path.clone());
    let write_res = (|| -> Result<(), std::io::Error> {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&script_path)?;
        file.write_all(contents.as_bytes())?;
        file.sync_all()?;
        Ok(())
    })();

    if let Err(err) = write_res {
        return Err(LauncherError::new(
            ErrorCode::FirewallUpdateFailed,
            "Failed to write temporary netsh script",
        )
        .with_detail(err.to_string()));
    }

    Ok((guard, raw))
}

fn apply_via_netsh_fallback_with_ops<R, N>(
    hwnd: HWND,
    exe_str: Option<&str>,
    rule_exists: R,
    mut run_netsh: N,
) -> Result<(), LauncherError>
where
    R: FnOnce() -> Result<bool, LauncherError>,
    N: FnMut(HWND, &str) -> Result<u32, LauncherError>,
{
    let delete_line = format!(r#"advfirewall firewall delete rule name="{FIREWALL_RULE_NAME}""#);

    let Some(exe) = exe_str else {
        let (_guard, script_str) = create_netsh_script_guard(&format!("{delete_line}\r\n"))?;
        let args = format!(r#"-f "{script_str}""#);
        let code = run_netsh(hwnd, &args)?;
        return validate_netsh_delete_exit_code(code);
    };

    let add_line = format!(
        r#"advfirewall firewall add rule name="{FIREWALL_RULE_NAME}" dir=out action=block program="{exe}" profile=any enable=yes"#
    );

    match rule_exists() {
        Ok(false) => {
            let (_guard, script_str) = create_netsh_script_guard(&format!("{add_line}\r\n"))?;
            let args = format!(r#"-f "{script_str}""#);
            let code = run_netsh(hwnd, &args)?;
            validate_netsh_add_exit_code(code)
        }
        Ok(true) => {
            let (_guard, script_str) =
                create_netsh_script_guard(&format!("{delete_line}\r\n{add_line}\r\n"))?;
            let args = format!(r#"-f "{script_str}""#);
            let code = run_netsh(hwnd, &args)?;
            validate_netsh_add_exit_code(code)
        }
        Err(_) => {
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
    let raw_hwnd: isize = app
        .get_webview_window("main")
        .and_then(|w| w.hwnd().ok())
        .map(|h| h.0 as isize)
        .unwrap_or(0);
    crate::run_blocking(move || {
        let state = app.state::<AppState>();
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
    R: FnOnce() -> Result<bool, LauncherError>,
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
        Err(_) => {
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
    R: FnOnce() -> Result<bool, LauncherError>,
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
    fn apply_firewall_rules_with_ops_covers_com_cancel_and_netsh_script_paths() {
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

        // COM failure + rule_exists=Ok(false) -> single netsh -f script with add only
        let mut captured_scripts = Vec::new();
        let status = apply_firewall_rules_with_ops(
            0,
            &state,
            true,
            |_, _| Err(windows::core::Error::from_hresult(E_ACCESSDENIED)),
            || Ok(false),
            |_, args| {
                let script_path = args
                    .strip_prefix("-f \"")
                    .and_then(|s| s.strip_suffix('"'))
                    .expect("-f quoted script");
                let bytes = std::fs::read(script_path).expect("read netsh script");
                assert!(!bytes.starts_with(&[0xEF, 0xBB, 0xBF]), "must not have BOM");
                captured_scripts.push(String::from_utf8(bytes).expect("utf8 script"));
                Ok(0)
            },
        )
        .expect("netsh add succeeds");
        assert_eq!(status.state, FirewallState::Enabled);
        assert_eq!(captured_scripts.len(), 1);
        assert!(captured_scripts[0].contains("add rule"));
        assert!(!captured_scripts[0].contains("delete rule"));

        // COM failure + rule_exists=Ok(true) -> single netsh -f script with delete + add
        let mut captured_both = Vec::new();
        apply_firewall_rules_with_ops(
            0,
            &state,
            true,
            |_, _| Err(windows::core::Error::from_hresult(E_ACCESSDENIED)),
            || Ok(true),
            |_, args| {
                let script_path = args
                    .strip_prefix("-f \"")
                    .and_then(|s| s.strip_suffix('"'))
                    .expect("-f quoted script");
                captured_both.push(std::fs::read_to_string(script_path).expect("read script"));
                Ok(0)
            },
        )
        .expect("netsh delete+add succeeds");
        assert_eq!(captured_both.len(), 1);
        assert!(captured_both[0].contains("delete rule"));
        assert!(captured_both[0].contains("add rule"));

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

        // enable = false without pinned game_dir succeeds via netsh delete-only script
        let unpinned = AppState::new();
        let mut disable_scripts = Vec::new();
        let disabled = apply_firewall_rules_with_ops(
            0,
            &unpinned,
            false,
            |_, _| Err(windows::core::Error::from_hresult(E_ACCESSDENIED)),
            || unreachable!("rule_exists not needed when disabling"),
            |_, args| {
                let script_path = args
                    .strip_prefix("-f \"")
                    .and_then(|s| s.strip_suffix('"'))
                    .expect("-f quoted script");
                disable_scripts.push(std::fs::read_to_string(script_path).expect("read script"));
                Ok(1)
            },
        )
        .expect("disable succeeds without pinned game_dir");
        assert_eq!(disabled.state, FirewallState::Disabled);
        assert_eq!(disable_scripts.len(), 1);
        assert!(disable_scripts[0].contains("delete rule"));
        assert!(!disable_scripts[0].contains("add rule"));
    }
}
