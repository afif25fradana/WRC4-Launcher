use std::ffi::{OsStr, OsString, c_void};
use std::os::windows::ffi::OsStrExt;
use std::path::Path;

use tauri::Manager;

use windows::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, WIN32_ERROR};
use windows::Win32::System::SystemInformation::{
    CpuSetInformation, GROUP_AFFINITY, GetLogicalProcessorInformationEx,
    GetSystemCpuSetInformation, PROCESSOR_RELATIONSHIP, RelationProcessorCore,
    SYSTEM_CPU_SET_INFORMATION, SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX,
};
use windows::Win32::System::Threading::{
    CREATE_SUSPENDED, CREATE_UNICODE_ENVIRONMENT, CreateProcessW, GetActiveProcessorGroupCount,
    PROCESS_INFORMATION, STARTUPINFOW, SetProcessAffinityMask, SetProcessDefaultCpuSets,
};
use windows::core::{PCWSTR, PWSTR};

use crate::AppState;
use crate::dto::{
    ActiveWrapper, AffinityMode, CpuTopology, DefaultAffinityMode, DxvkHudPreset, LaunchResult,
    PostLaunchBehavior,
};
use crate::error::{ErrorCode, LauncherError};
use crate::game_detect::WRC4_APP_ID;
use crate::settings;
use crate::win32_raii::{OwnedHandle, SuspendedProcessGuard, to_wide_null};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CoreTopologyInput {
    pub efficiency_class: u8,
    pub group_mask: usize,
    pub logical_count: u32,
}

pub(crate) fn summarize_cpu_topology(
    cores: &[CoreTopologyInput],
    group_count: u16,
) -> (CpuTopology, usize) {
    if cores.is_empty() {
        return (
            CpuTopology {
                is_hybrid: false,
                logical_count: 0,
                p_core_count: 0,
                e_core_count: 0,
                default_mode: DefaultAffinityMode::None,
                hard_cap_supported: false,
            },
            0,
        );
    }

    let mut min_eff = u8::MAX;
    let mut max_eff = 0u8;
    let mut logical_count = 0u32;

    for core in cores {
        min_eff = min_eff.min(core.efficiency_class);
        max_eff = max_eff.max(core.efficiency_class);
        logical_count = logical_count.saturating_add(core.logical_count);
    }

    let is_hybrid = max_eff > min_eff;
    let mut p_core_count = 0u32;
    let mut e_core_count = 0u32;
    let mut p_core_mask = 0usize;

    for core in cores {
        if !is_hybrid || core.efficiency_class == max_eff {
            p_core_count = p_core_count.saturating_add(1);
            p_core_mask |= core.group_mask;
        } else {
            e_core_count = e_core_count.saturating_add(1);
        }
    }

    let hard_cap_supported =
        is_hybrid && group_count == 1 && logical_count <= 64 && p_core_mask != 0;
    let default_mode = if is_hybrid {
        DefaultAffinityMode::SoftCpuSets
    } else {
        DefaultAffinityMode::None
    };

    (
        CpuTopology {
            is_hybrid,
            logical_count,
            p_core_count,
            e_core_count,
            default_mode,
            hard_cap_supported,
        },
        p_core_mask,
    )
}

fn parse_processor_topology_bytes(bytes: &[u8]) -> Vec<CoreTopologyInput> {
    let mut cores = Vec::new();
    let base_ptr = bytes.as_ptr();
    let total_bytes = bytes.len();
    let mut offset = 0usize;

    while offset + 8 <= total_bytes {
        // SAFETY: `offset + 8 <= total_bytes` guarantees the 8-byte header is within `bytes`.
        let entry_ptr = unsafe {
            base_ptr
                .add(offset)
                .cast::<SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX>()
        };
        // SAFETY: `Relationship` and `Size` lie within the 8-byte header checked above.
        let relationship =
            unsafe { std::ptr::addr_of!((*entry_ptr).Relationship).read_unaligned() };
        // SAFETY: `Size` lies within the 8-byte header checked above.
        let entry_size = unsafe { std::ptr::addr_of!((*entry_ptr).Size).read_unaligned() } as usize;
        if entry_size < 8
            || offset
                .checked_add(entry_size)
                .is_none_or(|end| end > total_bytes)
        {
            break;
        }

        if relationship == RelationProcessorCore {
            // SAFETY: Computing a field pointer via `addr_of!` does not dereference `entry_ptr`.
            let proc_ptr = unsafe { std::ptr::addr_of!((*entry_ptr).Anonymous.Processor) };
            let min_proc_bytes = (proc_ptr as usize - entry_ptr as usize)
                + std::mem::size_of::<PROCESSOR_RELATIONSHIP>();
            if entry_size >= min_proc_bytes {
                // SAFETY: `entry_size >= min_proc_bytes` and `offset + entry_size <= total_bytes` keep `Processor` fields in bounds.
                let efficiency_class =
                    unsafe { std::ptr::addr_of!((*proc_ptr).EfficiencyClass).read_unaligned() };
                // SAFETY: Same bounds guarantee `GroupCount` is in bounds.
                let group_count =
                    unsafe { std::ptr::addr_of!((*proc_ptr).GroupCount).read_unaligned() };
                if group_count >= 1 {
                    // SAFETY: `PROCESSOR_RELATIONSHIP` includes `GroupMask[0]`.
                    let group_mask_ptr = unsafe { std::ptr::addr_of!((*proc_ptr).GroupMask) }
                        .cast::<GROUP_AFFINITY>();
                    // SAFETY: `group_count >= 1` and `GroupMask[0]` is within `min_proc_bytes`.
                    let mask =
                        unsafe { std::ptr::addr_of!((*group_mask_ptr).Mask).read_unaligned() };
                    cores.push(CoreTopologyInput {
                        efficiency_class,
                        group_mask: mask,
                        logical_count: mask.count_ones(),
                    });
                }
            }
        }

        offset += entry_size;
    }

    cores
}

fn query_cpu_topology_details() -> Result<(CpuTopology, usize, Vec<u32>), LauncherError> {
    let mut byte_len: u32 = 0;
    // SAFETY: Querying required buffer size with null output pointer.
    let first_res =
        unsafe { GetLogicalProcessorInformationEx(RelationProcessorCore, None, &mut byte_len) };
    if let Err(err) = first_res
        && WIN32_ERROR::from_error(&err) != Some(ERROR_INSUFFICIENT_BUFFER)
    {
        return Err(LauncherError::new(
            ErrorCode::Win32ApiError,
            "Failed to query logical processor topology size",
        )
        .with_detail(err.to_string()));
    }

    let elem_size = std::mem::size_of::<SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX>();
    let mut aligned_buf = vec![
        SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX::default();
        (byte_len as usize).div_ceil(elem_size).max(1)
    ];
    let mut out_bytes = (aligned_buf.len() * elem_size) as u32;

    // SAFETY: `aligned_buf` is properly aligned for `SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX` and has `out_bytes` capacity.
    unsafe {
        GetLogicalProcessorInformationEx(
            RelationProcessorCore,
            Some(aligned_buf.as_mut_ptr()),
            &mut out_bytes,
        )
    }
    .map_err(|err| {
        LauncherError::new(
            ErrorCode::Win32ApiError,
            "Failed to query logical processor topology",
        )
        .with_detail(err.to_string())
    })?;

    let total_bytes = (out_bytes as usize).min(aligned_buf.len() * elem_size);
    // SAFETY: `aligned_buf` is initialized and `total_bytes` is bounded by its byte capacity.
    let raw_bytes =
        unsafe { std::slice::from_raw_parts(aligned_buf.as_ptr().cast::<u8>(), total_bytes) };
    let cores = parse_processor_topology_bytes(raw_bytes);

    // SAFETY: No preconditions for `GetActiveProcessorGroupCount`.
    let group_count = unsafe { GetActiveProcessorGroupCount() };
    let (topology, p_core_mask) = summarize_cpu_topology(&cores, group_count);

    let p_core_cpu_set_ids = if topology.is_hybrid {
        query_p_core_cpu_set_ids()?
    } else {
        Vec::new()
    };

    Ok((topology, p_core_mask, p_core_cpu_set_ids))
}

fn parse_p_core_cpu_set_bytes(bytes: &[u8]) -> Vec<u32> {
    let mut sets = Vec::new();
    let base_ptr = bytes.as_ptr();
    let total_bytes = bytes.len();
    let mut offset = 0usize;
    let mut max_eff = 0u8;

    while offset + 8 <= total_bytes {
        // SAFETY: `offset + 8 <= total_bytes` guarantees the 8-byte header is within `bytes`.
        let entry_ptr = unsafe { base_ptr.add(offset).cast::<SYSTEM_CPU_SET_INFORMATION>() };
        // SAFETY: `Size` and `Type` lie within the 8-byte header checked above.
        let entry_size = unsafe { std::ptr::addr_of!((*entry_ptr).Size).read_unaligned() } as usize;
        // SAFETY: `Type` lies within the 8-byte header checked above.
        let entry_type = unsafe { std::ptr::addr_of!((*entry_ptr).Type).read_unaligned() };
        if entry_size < 8
            || offset
                .checked_add(entry_size)
                .is_none_or(|end| end > total_bytes)
        {
            break;
        }

        if entry_type == CpuSetInformation {
            // SAFETY: Computing field pointers via `addr_of!` does not dereference `entry_ptr`.
            let cpu_set_ptr = unsafe { std::ptr::addr_of!((*entry_ptr).Anonymous.CpuSet) };
            // SAFETY: Computing field pointer via `addr_of!` does not dereference `cpu_set_ptr`.
            let id_ptr = unsafe { std::ptr::addr_of!((*cpu_set_ptr).Id) };
            let id_end = (id_ptr as usize - entry_ptr as usize) + std::mem::size_of::<u32>();
            // SAFETY: Computing field pointer via `addr_of!` does not dereference `cpu_set_ptr`.
            let eff_ptr = unsafe { std::ptr::addr_of!((*cpu_set_ptr).EfficiencyClass) };
            let eff_end = (eff_ptr as usize - entry_ptr as usize) + std::mem::size_of::<u8>();
            if entry_size >= id_end.max(eff_end) {
                // SAFETY: `entry_size` covers both `Id` and `EfficiencyClass` within `total_bytes`.
                let id = unsafe { id_ptr.read_unaligned() };
                // SAFETY: Same bounds guarantee `EfficiencyClass` is in bounds.
                let eff = unsafe { eff_ptr.read_unaligned() };
                max_eff = max_eff.max(eff);
                sets.push((id, eff));
            }
        }

        offset += entry_size;
    }

    sets.into_iter()
        .filter_map(|(id, eff)| if eff == max_eff { Some(id) } else { None })
        .collect()
}

fn validate_cpu_set_size_probe(ok: bool, raw_err: Option<i32>) -> Result<(), LauncherError> {
    if ok || raw_err == Some(ERROR_INSUFFICIENT_BUFFER.0 as i32) {
        return Ok(());
    }
    Err(LauncherError::new(
        ErrorCode::Win32ApiError,
        "Failed to query system CPU set buffer size",
    )
    .with_detail(format!("OS error: {raw_err:?}")))
}

fn query_p_core_cpu_set_ids() -> Result<Vec<u32>, LauncherError> {
    let mut required_bytes: u32 = 0;
    // SAFETY: Querying required buffer size for `GetSystemCpuSetInformation`.
    let first_ok = unsafe { GetSystemCpuSetInformation(None, 0, &mut required_bytes, None, None) };
    let first_err = (!first_ok.as_bool())
        .then(|| std::io::Error::last_os_error().raw_os_error())
        .flatten();
    validate_cpu_set_size_probe(first_ok.as_bool(), first_err)?;
    if required_bytes == 0 {
        return Ok(Vec::new());
    }

    let elem_size = std::mem::size_of::<SYSTEM_CPU_SET_INFORMATION>();
    let mut buf = vec![
        SYSTEM_CPU_SET_INFORMATION::default();
        (required_bytes as usize).div_ceil(elem_size).max(1)
    ];
    let mut returned_bytes: u32 = 0;
    // SAFETY: `buf` is aligned for `SYSTEM_CPU_SET_INFORMATION` with capacity `buf.len() * elem_size`.
    let ok = unsafe {
        GetSystemCpuSetInformation(
            Some(buf.as_mut_ptr()),
            (buf.len() * elem_size) as u32,
            &mut returned_bytes,
            None,
            None,
        )
    };
    if !ok.as_bool() {
        return Err(LauncherError::new(
            ErrorCode::Win32ApiError,
            "Failed to query system CPU set information",
        )
        .with_detail(std::io::Error::last_os_error().to_string()));
    }

    let total_bytes = (returned_bytes as usize).min(buf.len() * elem_size);
    // SAFETY: `buf` is initialized and `total_bytes` is bounded by its byte capacity.
    let raw_bytes = unsafe { std::slice::from_raw_parts(buf.as_ptr().cast::<u8>(), total_bytes) };
    Ok(parse_p_core_cpu_set_bytes(raw_bytes))
}

pub(crate) fn probe_cpu_topology_sync() -> Result<CpuTopology, LauncherError> {
    let (topology, _, _) = query_cpu_topology_details()?;
    Ok(topology)
}

#[tauri::command]
pub async fn probe_cpu_topology() -> Result<CpuTopology, LauncherError> {
    crate::run_blocking(probe_cpu_topology_sync).await
}

fn contains_interior_nul(os: &OsStr) -> bool {
    os.encode_wide().any(|u| u == 0)
}

fn encode_wide_ascii_upper(os: &OsStr) -> Vec<u16> {
    os.encode_wide()
        .map(|u| {
            if (b'a' as u16..=b'z' as u16).contains(&u) {
                u - 32
            } else {
                u
            }
        })
        .collect()
}

#[cfg(test)]
pub(crate) fn build_steam_env_block<I>(parent_env: I) -> Vec<u16>
where
    I: IntoIterator<Item = (OsString, OsString)>,
{
    build_steam_env_block_with_extra(parent_env, &[]).expect("static steam env")
}

pub(crate) fn resolve_launch_env_overrides(
    skip_stock_dialog: bool,
    asi_active: bool,
) -> Vec<(&'static str, &'static str)> {
    if skip_stock_dialog && asi_active {
        vec![("WRC4_LAUNCHER_SKIP_DIALOG", "1")]
    } else {
        Vec::new()
    }
}

pub(crate) fn build_steam_env_block_with_extra<I>(
    parent_env: I,
    extra: &[(&str, &str)],
) -> Result<Vec<u16>, LauncherError>
where
    I: IntoIterator<Item = (OsString, OsString)>,
{
    let steam_app_upper: Vec<u16> = "STEAMAPPID".encode_utf16().collect();
    let steam_game_upper: Vec<u16> = "STEAMGAMEID".encode_utf16().collect();
    let dxvk_hud_upper: Vec<u16> = "DXVK_HUD".encode_utf16().collect();
    let dxvk_filter_prefix_upper: Vec<u16> = "DXVK_FILTER_DEVICE_".encode_utf16().collect();
    let skip_dialog_upper: Vec<u16> = "WRC4_LAUNCHER_SKIP_DIALOG".encode_utf16().collect();
    let mut entries: Vec<(Vec<u16>, OsString, OsString)> = Vec::new();

    for (key, val) in parent_env {
        if contains_interior_nul(&key) || contains_interior_nul(&val) {
            continue;
        }
        let key_upper = encode_wide_ascii_upper(&key);
        if key_upper == steam_app_upper
            || key_upper == steam_game_upper
            || key_upper == dxvk_hud_upper
            || key_upper.starts_with(&dxvk_filter_prefix_upper)
            || key_upper == skip_dialog_upper
        {
            continue;
        }
        if let Some(existing) = entries.iter_mut().find(|(u, _, _)| *u == key_upper) {
            existing.2 = val;
        } else {
            entries.push((key_upper, key, val));
        }
    }

    let mut all_overrides: Vec<(&str, &str)> =
        vec![("SteamAppId", WRC4_APP_ID), ("SteamGameId", WRC4_APP_ID)];
    all_overrides.extend_from_slice(extra);

    for (k, v) in all_overrides {
        if k.is_empty()
            || k.chars().any(|c| c == '\0' || c.is_control())
            || v.chars().any(|c| c == '\0' || c.is_control())
        {
            return Err(LauncherError::new(
                ErrorCode::ConfigWriteFailed,
                "Environment override contains NUL or control characters",
            ));
        }
        let k_os = OsString::from(k);
        let v_os = OsString::from(v);
        let k_upper = encode_wide_ascii_upper(&k_os);
        if let Some(existing) = entries.iter_mut().find(|(u, _, _)| *u == k_upper) {
            existing.1 = k_os;
            existing.2 = v_os;
        } else {
            entries.push((k_upper, k_os, v_os));
        }
    }

    entries.sort_by(|(a, _, _), (b, _, _)| a.cmp(b));

    let mut block = Vec::new();
    for (_, key, val) in entries {
        block.extend(key.encode_wide());
        block.push(b'=' as u16);
        block.extend(val.encode_wide());
        block.push(0);
    }
    block.push(0);
    if block.len() == 1 {
        block.push(0);
    }
    Ok(block)
}

pub(crate) fn build_quoted_command_line(exe_path: &Path) -> Result<Vec<u16>, LauncherError> {
    let mut cmd = OsString::from("\"");
    cmd.push(exe_path.as_os_str());
    cmd.push("\"");
    to_wide_null(&cmd)
}

#[tauri::command]
pub async fn launch_wrc4(
    app: tauri::AppHandle,
    affinity_mode: AffinityMode,
) -> Result<LaunchResult, LauncherError> {
    crate::run_blocking(move || {
        let state = app.state::<AppState>();
        let _op = state.try_begin_op()?;
        let settings_path = settings::default_settings_path()?;
        launch_wrc4_with(&state, affinity_mode, &settings_path)
    })
    .await
}

pub(crate) fn set_post_launch_behavior_with(
    settings_path: &Path,
    behavior: PostLaunchBehavior,
) -> Result<PostLaunchBehavior, LauncherError> {
    let mut current = settings::load_or_recover_corrupt_from_path(settings_path)?;
    current.post_launch_behavior = behavior;
    settings::save_to_path(settings_path, &current)?;
    Ok(behavior)
}

#[tauri::command]
pub async fn set_post_launch_behavior(
    app: tauri::AppHandle,
    behavior: PostLaunchBehavior,
) -> Result<PostLaunchBehavior, LauncherError> {
    crate::run_blocking(move || {
        let state = app.state::<AppState>();
        let _op = state.try_begin_op()?;
        let settings_path = settings::default_settings_path()?;
        let _settings_guard = state.lock_settings()?;
        set_post_launch_behavior_with(&settings_path, behavior)
    })
    .await
}

pub(crate) fn load_post_launch_behavior_with(
    state: &AppState,
    settings_path: &Path,
) -> Result<PostLaunchBehavior, LauncherError> {
    let _settings_guard = state.lock_settings()?;
    settings::load_from_path(settings_path).map(|s| s.post_launch_behavior)
}

pub(crate) fn dispatch_post_launch_behavior<W, M, C>(
    behavior: PostLaunchBehavior,
    window: Option<W>,
    minimize_fn: M,
    close_fn: C,
) -> Result<(), LauncherError>
where
    M: FnOnce(W) -> Result<(), LauncherError>,
    C: FnOnce(W) -> Result<(), LauncherError>,
{
    match behavior {
        PostLaunchBehavior::KeepOpen => Ok(()),
        PostLaunchBehavior::Minimize => {
            let win = window.ok_or_else(|| {
                LauncherError::new(ErrorCode::Win32ApiError, "Main window handle unavailable.")
            })?;
            minimize_fn(win)
        }
        PostLaunchBehavior::Close => {
            let win = window.ok_or_else(|| {
                LauncherError::new(ErrorCode::Win32ApiError, "Main window handle unavailable.")
            })?;
            close_fn(win)
        }
    }
}

#[tauri::command]
pub async fn apply_post_launch_behavior(app: tauri::AppHandle) -> Result<(), LauncherError> {
    let settings_path = settings::default_settings_path()?;
    let app_for_read = app.clone();
    let behavior = crate::run_blocking(move || {
        let state = app_for_read.state::<AppState>();
        load_post_launch_behavior_with(&state, &settings_path)
    })
    .await?;

    dispatch_post_launch_behavior(
        behavior,
        app.get_webview_window("main"),
        |win| {
            win.minimize().map_err(|err| {
                LauncherError::new(ErrorCode::Win32ApiError, "Failed to minimize window")
                    .with_detail(err.to_string())
            })
        },
        |win| {
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(80));
                if let Err(err) = win.close() {
                    eprintln!("Warning: failed to close launcher window after launch: {err}");
                }
            });
            Ok(())
        },
    )
}

pub(crate) fn resolve_effective_affinity(
    requested: AffinityMode,
    topology: &CpuTopology,
    has_p_core_sets: bool,
) -> Result<AffinityMode, LauncherError> {
    match requested {
        AffinityMode::Default | AffinityMode::SoftPCores => {
            if topology.is_hybrid && has_p_core_sets {
                Ok(AffinityMode::SoftPCores)
            } else {
                Ok(AffinityMode::Default)
            }
        }
        AffinityMode::HardPCoresCap => {
            if !topology.is_hybrid || !topology.hard_cap_supported {
                Err(LauncherError::new(
                    ErrorCode::Win32ApiError,
                    "HardPCoresCap is not supported on this CPU topology",
                ))
            } else {
                Ok(AffinityMode::HardPCoresCap)
            }
        }
    }
}

fn sync_preferred_affinity_mode(
    settings_path: &Path,
    affinity_mode: AffinityMode,
) -> Result<(), LauncherError> {
    let mut current_settings = settings::load_from_path(settings_path)?;
    current_settings.preferred_affinity_mode = affinity_mode;
    settings::save_to_path(settings_path, &current_settings)
}

fn persist_preferred_affinity_mode_non_fatal(settings_path: &Path, affinity_mode: AffinityMode) {
    if let Err(err) = sync_preferred_affinity_mode(settings_path, affinity_mode) {
        eprintln!("Warning: failed to persist preferred_affinity_mode: {err}");
    }
}

pub(crate) fn launch_wrc4_with(
    state: &AppState,
    affinity_mode: AffinityMode,
    settings_path: &Path,
) -> Result<LaunchResult, LauncherError> {
    launch_wrc4_with_ops(
        state,
        affinity_mode,
        settings_path,
        crate::win32_raii::is_wrc4_process_running,
        crate::game_detect::verify_steam_session_ready,
        crate::graphics::vulkan::probe_vulkan_live,
    )
}

pub(crate) fn launch_wrc4_with_ops<R, S, V>(
    state: &AppState,
    affinity_mode: AffinityMode,
    settings_path: &Path,
    is_game_running: R,
    verify_steam_ready: S,
    probe_vulkan: V,
) -> Result<LaunchResult, LauncherError>
where
    R: FnOnce() -> Result<bool, LauncherError>,
    S: FnOnce() -> Result<(), LauncherError>,
    V: FnOnce() -> crate::graphics::vulkan::VulkanProbeResult,
{
    let game_dir = crate::require_pinned_game_dir(state)?;
    let exe_path = game_dir.join("WRC4.exe");
    if !exe_path.is_file() {
        return Err(LauncherError::new(
            ErrorCode::GameNotFound,
            "WRC4.exe not found in pinned game directory",
        )
        .with_detail(exe_path.display().to_string()));
    }

    if is_game_running()? {
        return Err(LauncherError::new(
            ErrorCode::GameRunning,
            "WRC4.exe is already running",
        ));
    }

    verify_steam_ready()?;

    let loaded_settings = settings::load_from_path(settings_path)?;
    let mut dxvk_overrides: Vec<(&'static str, String)> = Vec::new();
    if matches!(
        crate::graphics::detect_active_wrapper(&game_dir).0,
        ActiveWrapper::Dxvk { .. }
    ) {
        match loaded_settings.dxvk_hud {
            DxvkHudPreset::Off => {}
            DxvkHudPreset::FpsGpu => {
                dxvk_overrides.push(("DXVK_HUD", "devinfo,fps".to_string()));
            }
            DxvkHudPreset::Full => {
                dxvk_overrides.push(("DXVK_HUD", "full".to_string()));
            }
        }
        if let Some(selected) = &loaded_settings.selected_gpu {
            let probe = probe_vulkan();
            let matched = probe.gpus.iter().find(|gpu| {
                if let Some(sel_uuid) = &selected.device_uuid {
                    gpu.device_uuid
                        .as_deref()
                        .is_some_and(|u| u.eq_ignore_ascii_case(sel_uuid))
                } else {
                    gpu.device_name == selected.device_name
                }
            });
            let Some(gpu) = matched else {
                return Err(LauncherError::new(
                    ErrorCode::VulkanUnavailable,
                    "Preferred GPU is no longer detected. Switch Preferred GPU back to Auto (or re-select a detected GPU) in Video & Audio.",
                ));
            };
            if let Some(uuid) = &gpu.device_uuid {
                dxvk_overrides.push(("DXVK_FILTER_DEVICE_UUID", uuid.clone()));
            } else if !gpu.name_ambiguous {
                dxvk_overrides.push(("DXVK_FILTER_DEVICE_NAME", gpu.device_name.clone()));
            } else {
                return Err(LauncherError::new(
                    ErrorCode::VulkanUnavailable,
                    "Preferred GPU name is ambiguous on this pre-1.1 Vulkan driver. Switch Preferred GPU back to Auto (or re-select a detected GPU) in Video & Audio.",
                ));
            }
        }
    }

    let (topology, p_core_mask, p_core_cpu_set_ids) = query_cpu_topology_details()?;
    let effective_mode =
        resolve_effective_affinity(affinity_mode, &topology, !p_core_cpu_set_ids.is_empty())?;
    if effective_mode == AffinityMode::HardPCoresCap && p_core_mask == 0 {
        return Err(LauncherError::new(
            ErrorCode::Win32ApiError,
            "HardPCoresCap is not supported on this CPU topology",
        ));
    }

    let asi_active = match crate::asi::is_managed_asi_active(&game_dir) {
        Ok(active) => active,
        Err(err) => {
            eprintln!(
                "Warning: failed to check ASI proxy status ({:?}): {}",
                err.code, err.message
            );
            false
        }
    };
    let skip_overrides =
        resolve_launch_env_overrides(loaded_settings.skip_stock_dialog, asi_active);
    let dialog_skip_active = !skip_overrides.is_empty();

    let app_w = to_wide_null(exe_path.as_os_str())?;
    let mut cmd_w = build_quoted_command_line(&exe_path)?;
    let cwd_w = to_wide_null(game_dir.as_os_str())?;
    let mut extra_refs: Vec<(&str, &str)> = dxvk_overrides
        .iter()
        .map(|(k, v)| (*k, v.as_str()))
        .collect();
    extra_refs.extend(skip_overrides);
    let env_block = build_steam_env_block_with_extra(std::env::vars_os(), &extra_refs)?;

    let si = STARTUPINFOW {
        cb: std::mem::size_of::<STARTUPINFOW>() as u32,
        ..Default::default()
    };
    let mut pi = PROCESS_INFORMATION::default();

    // SAFETY: All UTF-16 buffers are NUL-terminated (`env_block` is double-NUL terminated) and valid for the call.
    unsafe {
        CreateProcessW(
            PCWSTR(app_w.as_ptr()),
            Some(PWSTR(cmd_w.as_mut_ptr())),
            None,
            None,
            false,
            CREATE_UNICODE_ENVIRONMENT | CREATE_SUSPENDED,
            Some(env_block.as_ptr().cast::<c_void>()),
            PCWSTR(cwd_w.as_ptr()),
            &si,
            &mut pi,
        )
    }
    .map_err(|err| {
        LauncherError::new(ErrorCode::Win32ApiError, "Failed to launch WRC4.exe")
            .with_detail(err.to_string())
    })?;

    let process_handle = OwnedHandle::new(pi.hProcess).ok_or_else(|| {
        LauncherError::new(
            ErrorCode::Win32ApiError,
            "CreateProcessW returned an invalid process handle",
        )
    })?;
    let thread_handle = OwnedHandle::new(pi.hThread).ok_or_else(|| {
        LauncherError::new(
            ErrorCode::Win32ApiError,
            "CreateProcessW returned an invalid thread handle",
        )
    })?;

    let guard = SuspendedProcessGuard::new(process_handle, thread_handle);

    match effective_mode {
        AffinityMode::HardPCoresCap => {
            // SAFETY: `guard.process_handle()` is a valid suspended process handle; `p_core_mask` is non-zero.
            unsafe { SetProcessAffinityMask(guard.process_handle(), p_core_mask) }.map_err(
                |err| {
                    LauncherError::new(
                        ErrorCode::Win32ApiError,
                        "Failed to apply hard P-core affinity mask",
                    )
                    .with_detail(err.to_string())
                },
            )?;
        }
        AffinityMode::SoftPCores => {
            // SAFETY: `guard.process_handle()` is a valid suspended process handle and `p_core_cpu_set_ids` is non-empty.
            let ok = unsafe {
                SetProcessDefaultCpuSets(guard.process_handle(), Some(&p_core_cpu_set_ids))
            };
            if !ok.as_bool() {
                return Err(LauncherError::new(
                    ErrorCode::Win32ApiError,
                    "Failed to apply soft P-core CPU sets",
                )
                .with_detail(std::io::Error::last_os_error().to_string()));
            }
        }
        AffinityMode::Default => {}
    }

    guard.resume()?;

    match state.lock_settings() {
        Ok(_settings_guard) => {
            persist_preferred_affinity_mode_non_fatal(settings_path, affinity_mode);
        }
        Err(err) => {
            eprintln!("Warning: failed to lock settings for preferred_affinity_mode: {err}");
        }
    }

    Ok(LaunchResult {
        pid: pi.dwProcessId,
        affinity_applied: effective_mode,
        steam_app_id_injected: true,
        dialog_skip_active,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn summarize_cpu_topology_handles_uniform_hybrid_and_multigroup() {
        let uniform = vec![
            CoreTopologyInput {
                efficiency_class: 0,
                group_mask: 0b0011,
                logical_count: 2,
            },
            CoreTopologyInput {
                efficiency_class: 0,
                group_mask: 0b1100,
                logical_count: 2,
            },
        ];
        let (topo_u, mask_u) = summarize_cpu_topology(&uniform, 1);
        assert!(!topo_u.is_hybrid);
        assert_eq!(topo_u.logical_count, 4);
        assert_eq!(topo_u.p_core_count, 2);
        assert_eq!(topo_u.e_core_count, 0);
        assert_eq!(topo_u.default_mode, DefaultAffinityMode::None);
        assert!(!topo_u.hard_cap_supported);
        assert_eq!(mask_u, 0b1111);

        let hybrid = vec![
            CoreTopologyInput {
                efficiency_class: 1,
                group_mask: 0b0011,
                logical_count: 2,
            },
            CoreTopologyInput {
                efficiency_class: 0,
                group_mask: 0b0100,
                logical_count: 1,
            },
        ];
        let (topo_h, mask_h) = summarize_cpu_topology(&hybrid, 1);
        assert!(topo_h.is_hybrid);
        assert_eq!(topo_h.logical_count, 3);
        assert_eq!(topo_h.p_core_count, 1);
        assert_eq!(topo_h.e_core_count, 1);
        assert_eq!(topo_h.default_mode, DefaultAffinityMode::SoftCpuSets);
        assert!(topo_h.hard_cap_supported);
        assert_eq!(mask_h, 0b0011);

        let (topo_multi, _) = summarize_cpu_topology(&hybrid, 2);
        assert!(!topo_multi.hard_cap_supported);
    }

    #[test]
    fn build_steam_env_block_overrides_case_insensitively_sorts_and_double_nuls() {
        let parent = vec![
            (OsString::from("zeta"), OsString::from("1")),
            (OsString::from("STEAMAPPID"), OsString::from("999")),
            (OsString::from("Alpha"), OsString::from("ok")),
            (OsString::from("Bad\0Key"), OsString::from("skip")),
            (OsString::from("SkipVal"), OsString::from("a\0b")),
        ];
        let block = build_steam_env_block(parent);
        assert!(block.ends_with(&[0, 0]), "must end with double NUL");
        let text = String::from_utf16_lossy(&block[..block.len() - 2]);
        let entries: Vec<&str> = text.split('\0').collect();
        assert_eq!(
            entries,
            vec![
                "Alpha=ok",
                "SteamAppId=256330",
                "SteamGameId=256330",
                "zeta=1",
            ]
        );
    }

    #[test]
    fn build_quoted_command_line_wraps_path_with_quotes_and_nul() {
        let cmd = build_quoted_command_line(Path::new(r"C:\Games\WRC 4\WRC4.exe"))
            .expect("quoted command line");
        assert_eq!(cmd.last().copied(), Some(0));
        let text = String::from_utf16_lossy(&cmd[..cmd.len() - 1]);
        assert_eq!(text, r#""C:\Games\WRC 4\WRC4.exe""#);
    }

    #[test]
    fn probe_cpu_topology_returns_consistent_host_topology() {
        let topo = probe_cpu_topology_sync().expect("probe_cpu_topology_sync");
        assert!(topo.logical_count >= 1);
        assert!(topo.p_core_count >= 1);
        if topo.is_hybrid {
            assert_eq!(topo.default_mode, DefaultAffinityMode::SoftCpuSets);
        } else {
            assert_eq!(topo.default_mode, DefaultAffinityMode::None);
            assert!(!topo.hard_cap_supported);
        }
    }

    #[test]
    fn launch_wrc4_with_validates_pinned_dir_and_executable_presence() {
        let state = AppState::new();
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let temp_dir =
            std::env::temp_dir().join(format!("wrc4_launch_test_{}_{nanos}", std::process::id()));
        std::fs::create_dir_all(&temp_dir).expect("create temp dir");
        let settings_path = temp_dir.join("settings.json");

        let err = launch_wrc4_with(&state, AffinityMode::Default, &settings_path)
            .expect_err("unpinned game_dir");
        assert_eq!(err.code, ErrorCode::GameNotFound);

        state
            .set_game_dir(PathBuf::from(&temp_dir))
            .expect("pin temp dir");
        let err = launch_wrc4_with(&state, AffinityMode::Default, &settings_path)
            .expect_err("missing WRC4.exe");
        assert_eq!(err.code, ErrorCode::GameNotFound);

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn resolve_effective_affinity_maps_modes_for_hybrid_and_uniform_topologies() {
        let uniform = CpuTopology {
            is_hybrid: false,
            logical_count: 8,
            p_core_count: 4,
            e_core_count: 0,
            default_mode: DefaultAffinityMode::None,
            hard_cap_supported: false,
        };
        assert_eq!(
            resolve_effective_affinity(AffinityMode::HardPCoresCap, &uniform, false)
                .expect_err("HardPCoresCap must fail on uniform CPU")
                .code,
            ErrorCode::Win32ApiError
        );
        assert_eq!(
            resolve_effective_affinity(AffinityMode::Default, &uniform, false)
                .expect("Default allowed on uniform"),
            AffinityMode::Default
        );
        assert_eq!(
            resolve_effective_affinity(AffinityMode::SoftPCores, &uniform, true)
                .expect("SoftPCores falls back to Default on uniform"),
            AffinityMode::Default
        );

        let hybrid = CpuTopology {
            is_hybrid: true,
            logical_count: 16,
            p_core_count: 8,
            e_core_count: 8,
            default_mode: DefaultAffinityMode::SoftCpuSets,
            hard_cap_supported: true,
        };
        assert_eq!(
            resolve_effective_affinity(AffinityMode::Default, &hybrid, true)
                .expect("Default promotes to SoftPCores on hybrid with CPU sets"),
            AffinityMode::SoftPCores
        );
        assert_eq!(
            resolve_effective_affinity(AffinityMode::Default, &hybrid, false)
                .expect("Default stays Default on hybrid without CPU sets"),
            AffinityMode::Default
        );
        assert_eq!(
            resolve_effective_affinity(AffinityMode::SoftPCores, &hybrid, true)
                .expect("SoftPCores stays SoftPCores on hybrid with CPU sets"),
            AffinityMode::SoftPCores
        );
        assert_eq!(
            resolve_effective_affinity(AffinityMode::SoftPCores, &hybrid, false)
                .expect("SoftPCores falls back to Default without CPU sets"),
            AffinityMode::Default
        );
        assert_eq!(
            resolve_effective_affinity(AffinityMode::HardPCoresCap, &hybrid, true)
                .expect("HardPCoresCap allowed on supported hybrid"),
            AffinityMode::HardPCoresCap
        );

        let hybrid_no_hard_cap = CpuTopology {
            hard_cap_supported: false,
            ..hybrid
        };
        assert_eq!(
            resolve_effective_affinity(AffinityMode::HardPCoresCap, &hybrid_no_hard_cap, true)
                .expect_err("HardPCoresCap must fail when hard_cap_supported is false")
                .code,
            ErrorCode::Win32ApiError
        );
    }

    #[test]
    fn parse_win32_topology_and_cpu_set_bytes_handle_truncated_and_valid_entries() {
        assert!(parse_processor_topology_bytes(&[0u8; 4]).is_empty());
        assert!(parse_p_core_cpu_set_bytes(&[0u8; 4]).is_empty());

        let mut topo_entry = SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX {
            Relationship: RelationProcessorCore,
            Size: std::mem::size_of::<SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX>() as u32,
            ..Default::default()
        };
        // SAFETY: Test fixture initializes the `Processor` union arm for `RelationProcessorCore`.
        unsafe {
            topo_entry.Anonymous.Processor.EfficiencyClass = 1;
            topo_entry.Anonymous.Processor.GroupCount = 1;
            topo_entry.Anonymous.Processor.GroupMask[0].Mask = 0b0011;
        }

        // SAFETY: `topo_entry` is initialized for its full struct size.
        let topo_bytes = unsafe {
            std::slice::from_raw_parts(
                (&raw const topo_entry).cast::<u8>(),
                std::mem::size_of::<SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX>(),
            )
        };
        let mut unaligned_topo = vec![0u8; 1];
        unaligned_topo.extend_from_slice(topo_bytes);
        let parsed_topo = parse_processor_topology_bytes(&unaligned_topo[1..]);
        assert_eq!(
            parsed_topo,
            vec![CoreTopologyInput {
                efficiency_class: 1,
                group_mask: 0b0011,
                logical_count: 2,
            }]
        );

        let mut cpu_set_entry = SYSTEM_CPU_SET_INFORMATION {
            Size: std::mem::size_of::<SYSTEM_CPU_SET_INFORMATION>() as u32,
            Type: CpuSetInformation,
            ..Default::default()
        };
        cpu_set_entry.Anonymous.CpuSet.Id = 256;
        cpu_set_entry.Anonymous.CpuSet.EfficiencyClass = 1;

        // SAFETY: `cpu_set_entry` is initialized for its full struct size.
        let cpu_set_bytes = unsafe {
            std::slice::from_raw_parts(
                (&raw const cpu_set_entry).cast::<u8>(),
                std::mem::size_of::<SYSTEM_CPU_SET_INFORMATION>(),
            )
        };
        let mut unaligned_sets = vec![0u8; 1];
        unaligned_sets.extend_from_slice(cpu_set_bytes);
        assert_eq!(parse_p_core_cpu_set_bytes(&unaligned_sets[1..]), vec![256]);
    }

    #[test]
    fn sync_preferred_affinity_mode_persists_valid_path_and_non_fatal_wrapper_ignores_io_error() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let temp_dir =
            std::env::temp_dir().join(format!("wrc4_sync_test_{}_{nanos}", std::process::id()));
        std::fs::create_dir_all(&temp_dir).expect("create temp dir");
        let settings_path = temp_dir.join("settings.json");

        sync_preferred_affinity_mode(&settings_path, AffinityMode::SoftPCores)
            .expect("sync to valid path");
        let loaded = settings::load_from_path(&settings_path).expect("load persisted settings");
        assert_eq!(loaded.preferred_affinity_mode, AffinityMode::SoftPCores);

        let invalid_path = temp_dir.clone();
        persist_preferred_affinity_mode_non_fatal(&invalid_path, AffinityMode::HardPCoresCap);

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn summarize_cpu_topology_handles_empty_over64_and_zero_mask() {
        let (empty_topo, empty_mask) = summarize_cpu_topology(&[], 1);
        assert!(!empty_topo.is_hybrid);
        assert_eq!(empty_topo.logical_count, 0);
        assert!(!empty_topo.hard_cap_supported);
        assert_eq!(empty_mask, 0);

        let over64 = vec![
            CoreTopologyInput {
                efficiency_class: 1,
                group_mask: 0xFFFF,
                logical_count: 64,
            },
            CoreTopologyInput {
                efficiency_class: 0,
                group_mask: 0x0001,
                logical_count: 1,
            },
        ];
        let (over64_topo, _) = summarize_cpu_topology(&over64, 1);
        assert!(!over64_topo.hard_cap_supported);

        let zero_mask = vec![
            CoreTopologyInput {
                efficiency_class: 1,
                group_mask: 0,
                logical_count: 1,
            },
            CoreTopologyInput {
                efficiency_class: 0,
                group_mask: 1,
                logical_count: 1,
            },
        ];
        let (zero_topo, zero_m) = summarize_cpu_topology(&zero_mask, 1);
        assert_eq!(zero_m, 0);
        assert!(!zero_topo.hard_cap_supported);
    }

    #[test]
    fn parse_topology_and_cpu_set_bytes_reject_invalid_entry_sizes() {
        let mut bad_size = vec![0u8; 16];
        bad_size[4..8].copy_from_slice(&4u32.to_le_bytes()); // entry_size < 8
        assert!(parse_processor_topology_bytes(&bad_size).is_empty());

        let mut overflow = vec![0u8; 16];
        overflow[4..8].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(parse_processor_topology_bytes(&overflow).is_empty());

        let mut cpu_bad = vec![0u8; 16];
        cpu_bad[0..4].copy_from_slice(&4u32.to_le_bytes()); // Size < 8
        assert!(parse_p_core_cpu_set_bytes(&cpu_bad).is_empty());
    }

    #[test]
    fn validate_cpu_set_size_probe_allows_ok_or_insufficient_buffer() {
        validate_cpu_set_size_probe(true, None).expect("ok=true allowed");
        validate_cpu_set_size_probe(true, Some(5)).expect("ok=true ignores stale error");
        validate_cpu_set_size_probe(false, Some(ERROR_INSUFFICIENT_BUFFER.0 as i32))
            .expect("ERROR_INSUFFICIENT_BUFFER allowed");

        let err =
            validate_cpu_set_size_probe(false, Some(5)).expect_err("ERROR_ACCESS_DENIED must fail");
        assert_eq!(err.code, ErrorCode::Win32ApiError);

        let none_err =
            validate_cpu_set_size_probe(false, None).expect_err("missing OS error must fail");
        assert_eq!(none_err.code, ErrorCode::Win32ApiError);
    }

    #[test]
    fn build_steam_env_block_handles_empty_underscore_surrogates_and_steamgameid() {
        use std::os::windows::ffi::OsStringExt;

        let empty = build_steam_env_block(Vec::<(OsString, OsString)>::new());
        assert!(empty.ends_with(&[0, 0]));
        let empty_text = String::from_utf16_lossy(&empty[..empty.len() - 2]);
        assert_eq!(
            empty_text.split('\0').collect::<Vec<_>>(),
            vec!["SteamAppId=256330", "SteamGameId=256330"]
        );

        let surrogate_key = OsString::from_wide(&[b'k' as u16, 0xD800]);
        let surrogate_val = OsString::from_wide(&[0xDC00, b'v' as u16]);
        let block = build_steam_env_block(vec![
            (OsString::from("_Z"), OsString::from("under")),
            (OsString::from("a"), OsString::from("alpha")),
            (OsString::from("STEAMGAMEID"), OsString::from("123")),
            (surrogate_key, surrogate_val),
        ]);

        // Unpaired surrogates 0xD800 and 0xDC00 must be preserved verbatim (not U+FFFD).
        assert!(block.contains(&0xD800));
        assert!(block.contains(&0xDC00));
        assert!(!block.contains(&0xFFFD));

        // ASCII uppercase sorting puts 'A' (65) before '_' (95), unlike lowercase 'a' (97) > '_'.
        let entries: Vec<Vec<u16>> = block[..block.len() - 2]
            .split(|&u| u == 0)
            .map(|s| s.to_vec())
            .collect();
        assert!(entries[0].starts_with(&[b'a' as u16, b'=' as u16]));
        assert!(
            entries
                .last()
                .expect("last")
                .starts_with(&[b'_' as u16, b'Z' as u16])
        );
    }

    #[test]
    fn build_quoted_command_line_rejects_interior_nul_and_launch_rejects_dir_exe() {
        let nul_err = build_quoted_command_line(Path::new("C:\\Games\\WRC4\0.exe"))
            .expect_err("interior NUL must fail");
        assert_eq!(nul_err.code, ErrorCode::Win32ApiError);

        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let temp_dir =
            std::env::temp_dir().join(format!("wrc4_dir_exe_{}_{nanos}", std::process::id()));
        std::fs::create_dir_all(temp_dir.join("WRC4.exe")).expect("create dir named WRC4.exe");
        let state = AppState::new();
        state.set_game_dir(temp_dir.clone()).expect("pin");
        let err = launch_wrc4_with(
            &state,
            AffinityMode::Default,
            &temp_dir.join("settings.json"),
        )
        .expect_err("directory named WRC4.exe must fail");
        assert_eq!(err.code, ErrorCode::GameNotFound);

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn sync_preferred_affinity_mode_fails_loud_on_corrupt_settings() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let temp_dir =
            std::env::temp_dir().join(format!("wrc4_sync_corrupt_{}_{nanos}", std::process::id()));
        std::fs::create_dir_all(&temp_dir).expect("create temp dir");
        let settings_path = temp_dir.join("settings.json");
        std::fs::write(&settings_path, "{corrupt").expect("write corrupt");

        let err = sync_preferred_affinity_mode(&settings_path, AffinityMode::SoftPCores)
            .expect_err("corrupt settings must fail");
        assert_eq!(err.code, ErrorCode::ConfigParseFailed);

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn build_steam_env_block_strips_dxvk_vars_and_injects_validated_overrides() {
        let parent = vec![
            (OsString::from("dxvk_hud"), OsString::from("full")),
            (
                OsString::from("DXVK_FILTER_DEVICE_NAME"),
                OsString::from("OldGPU"),
            ),
            (
                OsString::from("dxvk_filter_device_uuid"),
                OsString::from("deadbeef"),
            ),
            (OsString::from("KEEP"), OsString::from("1")),
        ];
        let block = build_steam_env_block_with_extra(parent, &[("DXVK_HUD", "devinfo,fps")])
            .expect("valid extra");
        let text = String::from_utf16_lossy(&block[..block.len() - 2]);
        let entries: Vec<&str> = text.split('\0').collect();
        assert!(!entries.iter().any(|e| e.contains("OldGPU")));
        assert!(!entries.iter().any(|e| e.contains("deadbeef")));
        assert!(entries.contains(&"DXVK_HUD=devinfo,fps"));
        assert!(entries.contains(&"KEEP=1"));

        // Inherited WRC4_LAUNCHER_SKIP_DIALOG must be stripped case-insensitively.
        let skip_parent = vec![
            (
                OsString::from("wrc4_launcher_skip_dialog"),
                OsString::from("1"),
            ),
            (OsString::from("KEEP"), OsString::from("1")),
        ];
        let stripped_block =
            build_steam_env_block_with_extra(skip_parent, &[]).expect("strip skip dialog");
        let stripped_text = String::from_utf16_lossy(&stripped_block[..stripped_block.len() - 2]);
        let stripped_entries: Vec<&str> = stripped_text.split('\0').collect();
        assert!(
            !stripped_entries
                .iter()
                .any(|e| e.to_ascii_uppercase().contains("WRC4_LAUNCHER_SKIP_DIALOG")),
            "WRC4_LAUNCHER_SKIP_DIALOG must be stripped from parent env"
        );
        assert!(stripped_entries.contains(&"KEEP=1"));

        assert_eq!(
            resolve_launch_env_overrides(true, true),
            vec![("WRC4_LAUNCHER_SKIP_DIALOG", "1")]
        );
        assert!(resolve_launch_env_overrides(true, false).is_empty());
        assert!(resolve_launch_env_overrides(false, true).is_empty());
        assert!(resolve_launch_env_overrides(false, false).is_empty());

        let err = build_steam_env_block_with_extra(
            Vec::<(OsString, OsString)>::new(),
            &[("DXVK_FILTER_DEVICE_NAME", "Bad\nName")],
        )
        .expect_err("control char in injected env must fail");
        assert_eq!(err.code, ErrorCode::ConfigWriteFailed);
    }

    #[test]
    fn launch_wrc4_with_ops_checks_exe_before_process_and_rejects_stale_or_ambiguous_gpu() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let temp_dir =
            std::env::temp_dir().join(format!("wrc4_launch_ops_{}_{nanos}", std::process::id()));
        let game_dir = temp_dir.join("game");
        std::fs::create_dir_all(&game_dir).expect("mkdir");
        let settings_path = temp_dir.join("settings.json");

        let state = AppState::new();
        state.set_game_dir(game_dir.clone()).expect("pin");

        // Missing WRC4.exe must fail GameNotFound BEFORE is_game_running is invoked.
        let mut proc_checked = false;
        let missing_exe = launch_wrc4_with_ops(
            &state,
            AffinityMode::Default,
            &settings_path,
            || {
                proc_checked = true;
                Ok(true)
            },
            || Ok(()),
            || unreachable!("vulkan probe should not run"),
        )
        .expect_err("missing exe must fail");
        assert_eq!(missing_exe.code, ErrorCode::GameNotFound);
        assert!(!proc_checked);

        std::fs::write(game_dir.join("WRC4.exe"), b"MZ").expect("write exe");

        // Running process returns GameRunning.
        let running_err = launch_wrc4_with_ops(
            &state,
            AffinityMode::Default,
            &settings_path,
            || Ok(true),
            || Ok(()),
            || unreachable!("vulkan probe should not run"),
        )
        .expect_err("running game must fail");
        assert_eq!(running_err.code, ErrorCode::GameRunning);

        // Install fake DXVK manifest + d3d9.dll and set stale selected_gpu.
        let dll_bytes = b"MZ_FAKE_DXVK";
        std::fs::write(game_dir.join("d3d9.dll"), dll_bytes).expect("write d3d9");
        let sha = crate::graphics::download::compute_sha256_hex(dll_bytes);
        let manifest = crate::graphics::WrapperManifest {
            schema_version: crate::graphics::WRAPPER_MANIFEST_SCHEMA_VERSION,
            wrapper_kind: crate::graphics::WrapperKind::Dxvk,
            dxvk_version: Some(crate::dto::DxvkVersionId::V2_7_1),
            d3d9_sha256: sha,
            has_dxvk_conf: false,
            has_dgvoodoo_conf: false,
        };
        std::fs::create_dir_all(game_dir.join("_wrc4_launcher")).expect("mkdir meta");
        std::fs::write(
            game_dir
                .join("_wrc4_launcher")
                .join("wrapper_manifest.json"),
            serde_json::to_string(&manifest).expect("json"),
        )
        .expect("write manifest");

        let prefs = settings::LauncherSettings {
            selected_gpu: Some(crate::dto::SelectedGpu {
                device_name: "Missing GPU".to_string(),
                device_uuid: None,
            }),
            ..Default::default()
        };
        settings::save_to_path(&settings_path, &prefs).expect("save prefs");

        let stale_err = launch_wrc4_with_ops(
            &state,
            AffinityMode::Default,
            &settings_path,
            || Ok(false),
            || Ok(()),
            || crate::graphics::vulkan::VulkanProbeResult {
                status: crate::dto::VulkanStatus::Available,
                api_version: Some("1.3.280".to_string()),
                gpu_name: Some("Other GPU".to_string()),
                recommended_dxvk: Some(crate::dto::DxvkVersionId::V2_7_1),
                gpus: vec![],
            },
        )
        .expect_err("stale GPU must fail VulkanUnavailable");
        assert_eq!(stale_err.code, ErrorCode::VulkanUnavailable);
        assert!(stale_err.message.contains("Auto"));
        assert!(stale_err.message.contains("Video & Audio"));
        assert!(!stale_err.message.contains("Tab 03"));

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn set_post_launch_behavior_persists_all_variants() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("time")
            .as_nanos();
        let temp_dir = std::env::temp_dir().join(format!(
            "wrc4_post_launch_behavior_{}_{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&temp_dir).expect("create temp dir");
        let settings_path = temp_dir.join("settings.json");

        for mode in [
            PostLaunchBehavior::KeepOpen,
            PostLaunchBehavior::Minimize,
            PostLaunchBehavior::Close,
        ] {
            let returned =
                set_post_launch_behavior_with(&settings_path, mode).expect("persist behavior");
            assert_eq!(returned, mode);
            let loaded = settings::load_from_path(&settings_path).expect("reload settings");
            assert_eq!(loaded.post_launch_behavior, mode);
        }

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn apply_post_launch_behavior_helpers_handle_variants_missing_window_and_corrupt_settings() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("time")
            .as_nanos();
        let temp_dir = std::env::temp_dir().join(format!(
            "wrc4_apply_post_launch_{}_{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&temp_dir).expect("create temp dir");
        let settings_path = temp_dir.join("settings.json");
        let state = AppState::new();

        // KeepOpen succeeds without touching window handle.
        set_post_launch_behavior_with(&settings_path, PostLaunchBehavior::KeepOpen)
            .expect("save keep open");
        let keep_behavior =
            load_post_launch_behavior_with(&state, &settings_path).expect("load keep open");
        assert_eq!(keep_behavior, PostLaunchBehavior::KeepOpen);
        dispatch_post_launch_behavior(
            keep_behavior,
            None::<()>,
            |()| unreachable!("KeepOpen must not minimize"),
            |()| unreachable!("KeepOpen must not close"),
        )
        .expect("KeepOpen succeeds even with None window");

        // Minimize invokes minimize_fn with Some(win), errors with None.
        set_post_launch_behavior_with(&settings_path, PostLaunchBehavior::Minimize)
            .expect("save minimize");
        let min_behavior =
            load_post_launch_behavior_with(&state, &settings_path).expect("load minimize");
        assert_eq!(min_behavior, PostLaunchBehavior::Minimize);
        let mut minimized = false;
        dispatch_post_launch_behavior(
            min_behavior,
            Some(()),
            |()| {
                minimized = true;
                Ok(())
            },
            |()| unreachable!("Minimize must not close"),
        )
        .expect("Minimize succeeds with window");
        assert!(minimized);
        let min_missing =
            dispatch_post_launch_behavior(min_behavior, None::<()>, |()| Ok(()), |()| Ok(()))
                .expect_err("Minimize without window must fail");
        assert_eq!(min_missing.code, ErrorCode::Win32ApiError);
        assert_eq!(min_missing.message, "Main window handle unavailable.");

        // Close invokes close_fn with Some(win), errors with None.
        set_post_launch_behavior_with(&settings_path, PostLaunchBehavior::Close)
            .expect("save close");
        let close_behavior =
            load_post_launch_behavior_with(&state, &settings_path).expect("load close");
        assert_eq!(close_behavior, PostLaunchBehavior::Close);
        let mut closed = false;
        dispatch_post_launch_behavior(
            close_behavior,
            Some(()),
            |()| unreachable!("Close must not minimize"),
            |()| {
                closed = true;
                Ok(())
            },
        )
        .expect("Close succeeds with window");
        assert!(closed);
        let close_missing =
            dispatch_post_launch_behavior(close_behavior, None::<()>, |()| Ok(()), |()| Ok(()))
                .expect_err("Close without window must fail");
        assert_eq!(close_missing.code, ErrorCode::Win32ApiError);
        assert_eq!(close_missing.message, "Main window handle unavailable.");

        // Corrupt settings.json fails cleanly.
        std::fs::write(&settings_path, b"{not valid json").expect("write corrupt settings");
        let corrupt_err = load_post_launch_behavior_with(&state, &settings_path)
            .expect_err("corrupt settings must return error");
        assert_eq!(corrupt_err.code, ErrorCode::ConfigParseFailed);

        let _ = std::fs::remove_dir_all(&temp_dir);
    }
}
