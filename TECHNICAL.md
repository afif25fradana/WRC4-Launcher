# WRC 4 Launcher — Technical Architecture & Invariants

Implementation reference for `WRC4-Launcher` (`v0.4.0`). Cargo and Tauri manifests carry `version = "0.4.0"`, and release tags (`v<version>`) set the versioned archive names in CI.

---

## 1. Stack, Build Configuration & Lint Policy

### Runtime & Bundling (`src-tauri/tauri.conf.json`, `src-tauri/Cargo.toml`)

- **Desktop shell**: `tauri = "2.13.0"` (`tauri-build = "2.8.0"`, `tauri-plugin-dialog = "2.9.0"`), bundling a modular vanilla TypeScript + Vite frontend from `frontend/` into `frontend/dist` (`build.frontendDist: "../frontend/dist"`, `build.beforeDevCommand`: `npm run dev` in `../frontend`, `build.beforeBuildCommand`: `npm run build` in `../frontend`, `build.devUrl: "http://127.0.0.1:5173"`, `app.withGlobalTauri: false`). Release executables embed `frontend/dist` via WebView2 with no Node.js runtime needed for end users; Node.js and `npm` are build/test tools only.
- **Window geometry**: Main window (`label: "main"`, title `"WRC 4 Launcher"`) opens at `960x720` with `minWidth: 820`, `minHeight: 600`, `resizable: true`.
- **Packaging & resources**: Portable-only configuration with `bundle.active: false` (retaining `publisher`, `copyright`, and `icon`, without NSIS or `webviewInstallMode`). `.github/workflows/release.yml` stages `LICENSE` and `THIRD_PARTY_NOTICES.md` alongside `wrc4-launcher.exe` inside the portable archive. It never stages a loose `version.dll` next to the 64-bit `wrc4-launcher.exe`; instead, `wrc4-launcher` embeds the 32-bit `wrc4_asi.dll` at compile time when built with `--features embed-asi` (`src-tauri/build.rs` resolves `target/i686-pc-windows-msvc/release/wrc4_asi.dll` and verifies PE32 + 17 `version.dll` exports).
- **Release startup fallback**: Release builds set `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]` (`src-tauri/src/main.rs`) and catch `tauri::Builder::run` failures in `src-tauri/src/lib.rs`. On failure, the app displays a Win32 `MessageBoxW` (`"WRC 4 Launcher — Startup Error"`) asking the user to check Microsoft Edge WebView2 Runtime and exits with status `1`.

### Rust Toolchain, Dependencies & RAII (`Cargo.toml`, `src-tauri/src/win32_raii.rs`)

- **Edition & MSRV**: Workspace `resolver = "3"`, `edition = "2024"`, `rust-version = "1.94"`, `license = "MIT"`.
- **Workspace lints**:
  - `[workspace.lints.rust]`: `unsafe_op_in_unsafe_fn = "deny"`
  - `[workspace.lints.clippy]`: `unwrap_used = "deny"`, `expect_used = "deny"`, `undocumented_unsafe_blocks = "deny"`
  - `src-tauri/clippy.toml` enables `allow-unwrap-in-tests = true` and `allow-expect-in-tests = true`.
- **Win32 API surface (`windows = "0.101.0"`)**: Restricted to 11 features:
  `Win32_Foundation`, `Win32_System_Registry`, `Win32_System_Threading`, `Win32_System_SystemInformation`, `Win32_System_Com`, `Win32_Security`, `Win32_UI_Shell`, `Win32_UI_WindowsAndMessaging`, `Win32_NetworkManagement_WindowsFirewall`, `Win32_Storage_FileSystem`, `Win32_System_Diagnostics_ToolHelp`.
- **RAII wrappers (`win32_raii.rs`)**:
  - `OwnedHandle`: rejects null and `INVALID_HANDLE_VALUE`, calls `CloseHandle` on `Drop`.
  - `CoTaskMemPwstr`: frees `SHGetKnownFolderPath` allocations via `CoTaskMemFree` on `Drop`.
  - `FileReadOnlyGuard`: clears `FILE_ATTRIBUTE_READONLY` and restores original attributes on `Drop` unless `disarm()` is called.
  - `TempFileGuard`: deletes temporary staging files on `Drop` unless `disarm()` is called.
  - `SuspendedProcessGuard`: terminates a `CREATE_SUSPENDED` child via `TerminateProcess(..., 1)` on `Drop` unless `resume()` succeeds and disarms it.
  - `replace_file_atomic_with_code`: uses `ReplaceFileW` (`REPLACEFILE_IGNORE_MERGE_ERRORS`) when the destination exists, or `std::fs::rename` when absent.

---

## 2. IPC Surface, Trust Boundaries & Frontend State Machine

### 31 Registered Tauri Commands (`src-tauri/src/lib.rs`)

All commands execute blocking filesystem, network, Win32, or COM work inside `run_blocking` (`tauri::async_runtime::spawn_blocking`) and map thread panics to `ErrorCode::Win32ApiError`:

| Group | Command | Return Type (`Result<T, LauncherError>`) |
| :--- | :--- | :--- |
| Environment & Config | `detect_environment` | `EnvironmentStatus` |
| | `set_manual_game_dir(path)` | `EnvironmentStatus` |
| | `read_config_ini` | `Wrc4Config` |
| | `write_config_ini(config, is_read_only)` | `ConfigSaveResult` |
| | `open_launcher_target(target)` | `()` |
| Graphics | `probe_graphics_status` | `GraphicsStatus` |
| | `set_graphics_preferences(selected_gpu, dxvk_hud)` | `()` |
| | `install_dxvk(version, settings, replace_existing)` | `GraphicsStatus` |
| | `save_dxvk_config(settings)` | `()` |
| | `import_dgvoodoo2(dll_path, conf_path, replace_existing)` | `GraphicsStatus` |
| | `remove_d3d9_wrapper(confirm_unknown)` | `GraphicsStatus` |
| Firewall & Launch | `query_firewall_status` | `FirewallStatus` |
| | `apply_firewall_rules(enable)` | `FirewallStatus` |
| | `probe_cpu_topology` | `CpuTopology` |
| | `launch_wrc4(affinity_mode)` | `LaunchResult` |
| | `set_post_launch_behavior(behavior)` | `PostLaunchBehavior` |
| | `apply_post_launch_behavior` | `()` |
| Save Snapshots | `list_save_snapshots` | `SaveSnapshotStatus` |
| | `create_save_snapshot(label)` | `SaveSnapshotStatus` |
| | `restore_save_snapshot(snapshot_id)` | `SaveSnapshotStatus` |
| | `delete_save_snapshot(snapshot_id)` | `SaveSnapshotStatus` |
| Mod Staging | `get_staging_status` | `StagingStatus` |
| | `stage_mod_file(target_relative_path, mod_source_path)` | `StagingStatus` |
| | `restore_vanilla_file(target_relative_path)` | `StagingStatus` |
| Game Tweaks | `get_game_tweaks_status` | `GameTweaksStatus` |
| | `apply_game_tweaks(tweaks)` | `GameTweaksStatus` |
| | `reset_game_tweaks` | `GameTweaksStatus` |
| ASI Proxy | `get_asi_status` | `AsiStatus` |
| | `deploy_asi_proxy(replace_existing)` | `AsiStatus` |
| | `set_skip_stock_dialog(enabled)` | `bool` |
| | `remove_asi_proxy(confirm_unknown)` | `AsiStatus` |

- **DTO & settings serialization (`dto.rs`, `settings.rs`)**: All DTO structs use `#[serde(rename_all = "camelCase")]`; enums serialize in `PascalCase` (`ActiveWrapper::Dxvk { version }` is externally tagged). Persistent preferences live in `%APPDATA%\WRC4-Launcher\settings.json` (`SETTINGS_SCHEMA_VERSION = 1`, stripping any leading UTF-8 BOM `\u{FEFF}` on read), including `selectedGpu`, `dxvkHud`, `postLaunchBehavior` (`PostLaunchBehavior::KeepOpen | Minimize | Close`, default `KeepOpen`), `lastDxvkSettings.samplerAnisotropy` (default `-1`), and `lastGameTweaks` (`GameTweaksConfig`, 13 tweak fields defaulting to `false` / `Stock`) with `#[serde(default)]` backward compatibility for earlier `settings.json` files, plus automatic recovery that moves unreadable or mismatched schema files to `settings.json.corrupt` when setting a manual game directory.
- **24 `ErrorCode` variants (`error.rs`)**: Serialized as `SCREAMING_SNAKE_CASE` inside `ErrorPayload { code, message, detail, recoverable }`:
  `GAME_NOT_FOUND`, `INVALID_GAME_DIR`, `CONFIG_NOT_FOUND`, `CONFIG_PARSE_FAILED`, `CONFIG_WRITE_FAILED`, `NETWORK_FAILED`, `HASH_MISMATCH`, `ARCHIVE_INVALID`, `WRAPPER_CONFLICT`, `VULKAN_UNAVAILABLE`, `FIREWALL_ELEVATION_CANCELLED`, `FIREWALL_UPDATE_FAILED`, `STEAM_NOT_RUNNING`, `STAGING_VANILLA_MISMATCH`, `STAGING_CONFLICT`, `STAGING_IO_FAILED`, `GAME_RUNNING`, `WIN32_API_ERROR`, `NOT_FOUND`, `ASI_CONFLICT`, `ASI_UNAVAILABLE`, `SAVE_SNAPSHOT_INVALID`, `SAVE_SNAPSHOT_IO_FAILED`, `MIX_PATCH_FAILED`.

### `AppState` Path Pinning, Concurrency & Path Validation (`lib.rs`)

- `AppState` owns `RwLock<PinnedPaths { game_dir: Option<PathBuf>, config_path: Option<PathBuf> }>`, `settings_lock: Mutex<()>`, and `op_in_progress: AtomicBool`. Only `detect_environment` and `set_manual_game_dir` mutate these pinned paths; both acquire an RAII `_op` guard via `try_begin_op()` (rejecting overlapping operations with `ErrorCode::StagingConflict`) and serialize `settings.json` access via `lock_settings()`. Downstream commands (`graphics`, `staging`, `launch`, `config`, `firewall`) read the pinned paths from `AppState` rather than trusting path strings from the WebView.
- `reject_unc_path` rejects empty strings, ASCII/Unicode control characters, and UNC or device namespace prefixes (`\\server\share`, `\\?\UNC\...`, `\\.\...`), allowing only `Prefix::Disk` and `Prefix::VerbatimDisk`.
- `validate_absolute_local_dir` and `validate_absolute_local_file` require local absolute paths, canonicalize them via `std::fs::canonicalize`, and strip the `\\?\` verbatim prefix via `strip_verbatim_drive_prefix`.
- `validate_relative_path` permits only `Component::Normal` segments, rejecting empty paths, `.`, `..`, root slashes, and drive/UNC prefixes.

### WebView Security & Frontend Runtime (`src-tauri/capabilities/default.json`, `frontend/`)

- **CSP (`src-tauri/tauri.conf.json`)**:
  - Production (`app.security.csp`): `default-src 'self'; connect-src ipc: http://ipc.localhost; style-src 'self'; script-src 'self'; object-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'`.
  - Dev server (`app.security.devCsp`): `default-src 'self'; connect-src 'self' ipc: http://ipc.localhost ws://127.0.0.1:5173 http://127.0.0.1:5173; style-src 'self' 'unsafe-inline'; script-src 'self'; object-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'` (allows Vite HMR WebSocket and injected dev styles on `127.0.0.1:5173` only during dev).
- **Capabilities & IPC imports**: `capabilities/default.json` grants the `"main"` window strictly `["dialog:allow-open"]`. With `withGlobalTauri: false`, `frontend/src/ipc/client.ts` imports `invoke` from `@tauri-apps/api/core` and `open` from `@tauri-apps/plugin-dialog` as ES modules (no `window.__TAURI__` global).
- **Frontend layout & build (`frontend/`)**: Modular vanilla TypeScript (`tsconfig.json`: `strict: true`, `noUncheckedIndexedAccess: true`, `noEmit: true`) bundled by Vite (`vite.config.ts`: `target: "chrome105"`, `assetsInlineLimit: 0`) under `frontend/src/`: `app/bootstrap.ts`, `core/` (`constants.ts`, `domain.ts`, `errors.ts`, `format.ts`), `dom/` (`cache.ts`, `helpers.ts`), `features/` (`config.ts`, `graphics.ts`, `mods.ts`, `play.ts`, `probes.ts`, `system.ts`, `tweaks.ts`), `ipc/` (`client.ts`, `types.ts`), `state/store.ts`, `views/shell.ts`, `main.ts`, `styles.css`, and `test/` (Vitest + `jsdom`).
- **DOM & cloning**: `frontend/src/` renders all dynamic content using `document.createElement`, `node.textContent`, and `replaceChildren` (zero `innerHTML`, `insertAdjacentHTML`, `outerHTML`, or `eval`), and clones draft state (`DEFAULT_WRC4_CONFIG`, `DEFAULT_DXVK_SETTINGS`, `DEFAULT_GAME_TWEAKS`, `configDraft`, `dxvkDraft`, `gameTweaksDraft`) via `cloneData` (`structuredClone`).
- **Async lock state machine (`state.busy` / `hasAnyBusyOperation()`)**: Tracks `init`, `dirPick`, `filePicker`, `configSave`, `dxvkInstall`, `dxvkConfSave`, `graphicsPrefs`, `openTarget`, `dgVoodooImport`, `wrapperRemove`, `firewall` (+ `firewallAction`), `asi`, `postLaunch`, `saveSnapshot`, `launch`, `gameTweaks` (+ `gameTweaksAction`), and `stagingTarget`. Every mutating/picker handler checks `hasAnyBusyOperation()` at entry and disables navigation-dependent controls while busy. In `handleStageModFile` (`frontend/src/features/mods.ts`), transitioning `filePicker = false` to `stagingTarget = targetRelativePath` happens synchronously with no intervening `await`.
- **Accessibility**: Top-level views (`Play`, `Video & Audio`, `Mods`, `Tweaks`, `System`) update `<h1 id="view-title" class="sr-only" tabindex="-1">` for programmatic focus on tab transitions (`views/shell.ts`), while section jumps expand ancestor `<details>` panels before moving focus. Data tables include `<caption class="sr-only">`, row actions have target-specific `aria-label` attributes, `<dialog id="confirm-dialog">` saves/restores `returnFocusTo`, and `frontend/src/styles.css` gates animations under `@media (prefers-reduced-motion: no-preference)` and supports `@media (forced-colors: active)`.

---

## 3. Steam Launch, CPU Affinity & Isolated UAC Firewall

### Game Detection & Cloud Check (`src-tauri/src/game_detect.rs`)

- **Install discovery**: Prefers valid `settings.manual_game_dir`, then checks `HKCU\Software\Valve\Steam\SteamPath`, `HKLM\SOFTWARE\WOW6432Node\Valve\Steam\InstallPath`, and `HKLM\SOFTWARE\Valve\Steam\InstallPath`, parses `<steam_root>\steamapps\libraryfolders.vdf` (both legacy and modern table formats), inspects `appmanifest_256330.acf` (`installdir` validated via `validate_relative_path`) or `steamapps\common\WRC 4`, and requires both `WRC4.exe` and `MIXFILES.LST`.
- **Steam Cloud check**: Scans numeric `<steam_root>\userdata\<account_id>` directories. Flags `steamCloudActive = true` if `<account_id>\256330\remotecache.vdf` holds any nested table under `"256330"` and `<account_id>\config\localconfig.vdf` does not set `cloud == "0"` or `CloudEnabled == "0"` under `UserLocalConfigStore.Software.Valve.Steam.apps.256330`.

### `asInvoker` Steam Launch & Hybrid CPU Topology (`src-tauri/src/launch.rs`)

- **Pre-flight session check**: `verify_steam_session_ready()` reads `HKCU\Software\Valve\Steam\ActiveProcess`, requires `pid > 0` and `ActiveUser > 0`, opens the PID with `PROCESS_QUERY_LIMITED_INFORMATION`, verifies `GetExitCodeProcess == STILL_ACTIVE`, and confirms `QueryFullProcessImageNameW` ends with `steam.exe` (case-insensitive).
- **Environment injection**: `build_steam_env_block_with_extra` strips variables containing interior NULs, any existing `STEAMAPPID`/`STEAMGAMEID`, inherited `DXVK_*` variables (case-insensitive), and inherited `WRC4_LAUNCHER_SKIP_DIALOG`. It injects `SteamAppId=256330` and `SteamGameId=256330`, plus `WRC4_LAUNCHER_SKIP_DIALOG=1` only when `skip_stock_dialog` is enabled in `settings.json` and managed `version.dll` is active (`is_managed_asi_active`), and `DXVK_HUD`, `DXVK_FILTER_DEVICE_UUID`, or unambiguous `DXVK_FILTER_DEVICE_NAME` when `ActiveWrapper::Dxvk` is active, sorting keys case-insensitively in ASCII-upper UTF-16 order for `CREATE_UNICODE_ENVIRONMENT` and emitting a double-NUL-terminated block. `launch_wrc4_with_ops` also checks `is_wrc4_process_running()` (`ErrorCode::GameRunning`) and fails with `ErrorCode::VulkanUnavailable` if a pinned GPU is missing or ambiguous on pre-1.1 Vulkan drivers.
- **CPU topology & affinity**:
  - Queries `GetLogicalProcessorInformationEx(RelationProcessorCore, ...)` and `GetActiveProcessorGroupCount()`.
  - `is_hybrid = max_eff > min_eff`.
  - `hard_cap_supported = is_hybrid && group_count == 1 && logical_count <= 64 && p_core_mask != 0`.
  - Hybrid systems query `GetSystemCpuSetInformation` (`CpuSetInformation`) for max-`EfficiencyClass` CPU Set IDs and default to `SoftCpuSets`; non-hybrid systems use `Default`.
- **Process creation**: Calls `CreateProcessW` at the launcher's `asInvoker` integrity with `CREATE_UNICODE_ENVIRONMENT | CREATE_SUSPENDED`, wraps handles in `OwnedHandle` and `SuspendedProcessGuard`, applies `SetProcessDefaultCpuSets` (`SoftPCores`) or `SetProcessAffinityMask` (`HardPCoresCap`), resumes via `ResumeThread` (disarming the guard), and persists `preferred_affinity_mode` non-fatally to `settings.json`.
- **Post-launch window behavior**: `set_post_launch_behavior` persists `PostLaunchBehavior` (`KeepOpen | Minimize | Close`) to `settings.json`. After launch succeeds, `apply_post_launch_behavior` reads the setting and either leaves the `"main"` window open, calls `win.minimize()`, or spawns a background thread that sleeps 80 ms and calls `win.close()`.

### 32-Bit `version.dll` ASI Proxy (`crates/wrc4-asi`, `src-tauri/src/asi.rs`)

- **Dual-arch workspace layout**: `crates/wrc4-asi` builds a 32-bit `i686-pc-windows-msvc` `cdylib` (`wrc4_asi.dll`) that exports all 17 `version.dll` symbols and forwards them at runtime to `System32\version.dll` (`GetSystemDirectoryW`).
- **Opt-in IAT hook**: On `DLL_PROCESS_ATTACH` inside `WRC4.exe`, `wrc4_asi.dll` checks `GetEnvironmentVariableW("WRC4_LAUNCHER_SKIP_DIALOG")`. Only when `"1"` is present does it patch the `ShowConfigurationDialog` IAT slot in `WRC4.exe` (via `VirtualProtect` RAII guard) so the hook calls the original `ShowConfigurationDialog(1, p_arg2)` (`bSkipDialog = 1` silent mode), running native `GameSettingsStruct` and path initialization without opening `DoModal()`. Direct Steam launches omit `WRC4_LAUNCHER_SKIP_DIALOG` and retain stock behavior.
- **Deployment & cleanup (`asi.rs`)**: `deploy_asi_proxy` verifies the embedded PE32 + 17 exports before writing `<game_dir>\version.dll` and recording its SHA-256 in `_wrc4_launcher\asi_manifest.json` (`schemaVersion: 1`). Unrecognized existing `version.dll` files require `replace_existing` (backing up to `_wrc4_launcher\unknown_version.dll.bak`) or `confirm_unknown` on removal. `remove_asi_proxy` deletes `version.dll` before `asi_manifest.json` so a locked DLL never leaves an untracked file.
- **Defender / SmartScreen trade-off (`MITRE T1574.001`)**: An unsigned local `version.dll` proxy matches DLL search-order hijacking heuristics (`MITRE T1574.001`). Keeping deployment strictly opt-in, embedding `wrc4_asi.dll` inside `wrc4-launcher.exe` rather than staging a loose `version.dll` in `portable-staging/`, and publishing `SHA256SUMS.txt` limits exposure to users who explicitly enable the bypass.

### UAC-Isolated Firewall Boundary (`src-tauri/src/firewall.rs`)

- **Rule identity**: `FIREWALL_RULE_NAME = "WRC4-Launcher Outbound Block (WRC4.exe)"` (`NET_FW_RULE_DIR_OUT`, `NET_FW_ACTION_BLOCK`, `NET_FW_PROFILE2_ALL`, verified against `<game_dir>\WRC4.exe`).
- **STA thread isolation**: All COM calls execute inside `std::thread::spawn` initialized with `windows::core::init_sta()`, so COM interfaces and `BSTR`s drop before STA teardown.
- **Unprivileged query**: Uses `CoCreateInstance(&NetFwPolicy2, CLSCTX_INPROC_SERVER)`. `E_ACCESSDENIED` (`0x80070005`) maps to `FirewallState::UnknownRequiresElevation`; `ERROR_FILE_NOT_FOUND` (`0x80070002`) maps to `FirewallState::Disabled`.
- **Elevated mutation & fallback**:
  1. Primary path invokes the COM Elevation Moniker (`CoGetObject("Elevation:Administrator!new:{E2B3C97F-6AE1-41AC-817A-F6F92166D7DD}", BIND_OPTS3 { cbStruct, dwClassContext: CLSCTX_LOCAL_SERVER, hwnd })`), removes matching stale rules via `remove_all_matching_rules_with` (bounded by `MAX_DUP_REMOVALS = 16`), and if enabling creates and adds a new `NetFwRule`.
  2. `ERROR_CANCELLED` (`0x800704C7`) immediately returns `ErrorCode::FirewallElevationCancelled` without invoking `netsh`.
  3. Other COM elevation errors fall back to `System32\netsh.exe` resolved via `GetSystemDirectoryW`, launched with `ShellExecuteExW` (`"runas"`, `nShow: 0`, 30s `WaitForSingleObject` timeout) using direct UTF-16 `netsh advfirewall firewall` command lines (`validate_firewall_exe_path` rejects `"` and control chars). On enable, it probes `rule_exists_com` to run `add rule`, `set rule` (falling back to `delete` + `add`), or `delete` + `add` if the probe fails; on disable (and post-`set` delete), exit code `1` fails closed by re-checking `rule_exists` (`Ok(false)` succeeds, while `Ok(true)` or a probe error returns `ErrorCode::FirewallUpdateFailed`). Add requires exit code `0`.

---

## 4. `Config.ini` Preservation & Atomic Protection (`src-tauri/src/config_ini.rs`)

- **Location & encoding**: Resolved via `SHGetKnownFolderPath(&FOLDERID_RoamingAppData, KF_FLAG_DEFAULT, None)` + `Milestone\WRC4\Config.ini`. Read/written as UTF-8 without BOM (strips leading `\u{FEFF}` if present, never writes BOM) with `\r\n` line endings.
- **Format preservation**: Preserves trailing-CRLF presence, unknown sections/keys, `;`/`#` comments, blank lines, original key casing, and `=` separator spacing. When absent, `ParsedConfigIni::default_template()` matches the 247-byte vanilla baseline (`800x600`, `60 Hz`, `Stereo`).
- **Validation**: Requires `width > 0`, `height > 0`, `refresh_rate > 0`, `multisample_quality` in `0 | 2 | 4 | 6` on write (while `parse_config_ini` accepts any `u32` when reading existing files), and rejects control/newline characters in `speakers`. In the UI, `renderConfigTuningAdvisory` warns when `MultisampleQuality >= 2` (reduced frame pacing under DXVK compared to `Off (0)`) or when `Voices < 32` (potential dropped engine or co-driver audio channels).
- **Immutable baseline & Read-Only guard**:
  - `write_config_ini` rejects saves while `WRC4.exe` is running (`ErrorCode::GameRunning`). First save over an existing `Config.ini` copies pre-edit bytes to `%APPDATA%\WRC4-Launcher\backups\Config.ini.bak` (`overwrite = false`, outside Steam Auto-Cloud's `%APPDATA%\Milestone\WRC4\` folder, migrating any legacy `Config.ini.bak` there once if present) and leaves it untouched on future saves. Fresh creation does not create `.bak`.
  - Writes to `Config.ini.tmp.<pid>.<seq>` (`TempFileGuard` + `sync_all()`), clears `FILE_ATTRIBUTE_READONLY` via `FileReadOnlyGuard` before `ReplaceFileW` (restoring Read-Only on `Drop` if replacement fails), then sets or clears `FILE_ATTRIBUTE_READONLY` per `is_read_only`.
  - When `is_read_only` is `true`, returns the `CANNOTSAVECONFIG` advisory warning.

---

## 5. Graphics Wrappers & Vulkan Probe (`src-tauri/src/graphics/`)

### Vulkan Physical-Device Probe (`vulkan.rs`)

- Loads `vulkan-1.dll` strictly from `System32` using `libloading::os::windows::Library::load_with_flags("vulkan-1.dll", LOAD_LIBRARY_SEARCH_SYSTEM32)`.
- Creates a temporary `VkInstance` targeting `VK_API_VERSION_1_0` (`0x0040_0000`). `VulkanSession` declares `OwnedVkInstance` before `_library` so `vkDestroyInstance` runs before `FreeLibrary`.
- Asserts `VkPhysicalDeviceProperties` layout at compile time (`size == 824`, `align == 8`), excludes `VK_PHYSICAL_DEVICE_TYPE_CPU` (`4`), selects the hardware GPU with the highest `api_version`, and populates `gpus: Vec<VulkanGpuInfo>`—probing `VkPhysicalDeviceProperties2` + `VkPhysicalDeviceIDProperties` on Vulkan 1.1+ for `device_uuid` and tracking `name_ambiguous` for pre-1.1 drivers.

### DXVK Catalog, Download & Extraction (`catalog.rs`, `download.rs`)

- **Version policy**:
  - `V3_2` (`v3.2`, `dxvk-3.2.tar.gz`, `dxvk-3.2/x32/d3d9.dll`) recommended for Vulkan `>= 1.4`.
  - `V2_7_1` (`v2.7.1`, `dxvk-2.7.1.tar.gz`, `dxvk-2.7.1/x32/d3d9.dll`) recommended for Vulkan `1.3`.
  - Vulkan `< 1.3` or unavailable yields `recommendedDxvk: None` (users fall back to dgVoodoo2 or native D3D9). DXVK `v1.10.3` is excluded.
- **HTTP client (`ureq 3.6.0`)**: Configured with `TlsProvider::NativeTls` + `RootCerts::PlatformVerifier` (Windows SChannel via `native-tls-no-default`), `https_only(true)`, `max_redirects(5)`, `http_status_as_error(true)`, `timeout_global = 120s`, `timeout_per_call = 30s`, an explicit `StatusCode::OK` guard, and a 50 MiB (`50 * 1024 * 1024` bytes) body read limit (`MAX_DXVK_DOWNLOAD_BYTES`).
- **Pre-extraction verification & hash policy**: `extract_dxvk_d3d9_from_tar_gz` computes SHA-256 over the full compressed `.tar.gz` bytes and matches `entry.tarball_sha256` **before** gzip decompression or tar parsing. Tar iteration rejects symlinks, hardlinks, and non-`Component::Normal` paths, extracting only `entry.archive_d3d9_entry`. Both catalog entries set `known_d3d9_sha256: None` because the pinned tarball SHA-256 already fixes the DLL bytes; the computed `d3d9.dll` SHA-256 is written to `_wrc4_launcher\wrapper_manifest.json` (`schemaVersion: 1`) for runtime drift detection.

### `dxvk.conf`, dgVoodoo2 PE Check & Exclusivity (`graphics/mod.rs`)

- **`dxvk.conf` (`graphics/dxvk_conf.rs`)**: Both `install_dxvk_from_entry` and `save_dxvk_config_with` call `update_dxvk_conf_preserving`, which strips any leading UTF-8 BOM (`\u{FEFF}`) on read/parse (`parse_dxvk_conf` does the same) and preserves comments (`#`/`;`), blank lines, and custom keys while updating 6 managed `d3d9.*` and `dxvk.*` keys (`d3d9.maxFrameRate` = `0` or `30..=240`, default `60`; `d3d9.presentInterval` = `-1..=2`, default `1`; `d3d9.dpiAware` = `True|False`, default `True`; `dxvk.allowFse` = `True|False`, default `False`; `dxvk.enableGraphicsPipelineLibrary` = `Auto|True|False`, default `Auto`; `d3d9.samplerAnisotropy` = `-1` or `0..=16`, default `-1`) with `\r\n` endings and no `dxgi.*` keys (failing with `ErrorCode::ConfigParseFailed` on invalid UTF-8 before modifying `d3d9.dll`). In the UI, `renderDxvkFpsAdvisory` displays a warning whenever `d3d9.maxFrameRate` is `0` or `> 60`.
- **dgVoodoo2 PE32 validation (`validate_pe32_i386`)**: Validates `"MZ"`, `e_lfanew >= 0x40` header bounds, `"PE\0\0"`, `Machine == 0x014C` (`IMAGE_FILE_MACHINE_I386`), and optional header magic `0x010B` (`PE32` 32-bit).
- **Exclusivity & lifecycle guards**:
  - All mutations check `is_wrc4_process_running` and return `ErrorCode::GameRunning` if `WRC4.exe` is active.
  - Existing `d3d9.dll` without `replace_existing` returns `ErrorCode::WrapperConflict`. `D3d9Rollback` retains `d3d9.dll.bak.<pid>.<seq>` during swap and restores on failure.
  - DXVK install deletes `dgVoodoo.conf`; dgVoodoo2 import deletes `dxvk.conf` (and deletes `dgVoodoo.conf` if `conf_path` is `None`).
  - Missing or hash-mismatched `wrapper_manifest.json` reports `ActiveWrapper::UnknownExternalD3d9`; removing it requires `confirm_unknown == true` and copies it to `_wrc4_launcher\unknown_d3d9.dll.bak` before deletion. DXVK removal also deletes top-level `*.dxvk-cache` files in `game_dir`.
  - `steamOverlayWarning` is `true` if and only if `activeWrapper` is `ActiveWrapper::Dxvk`.

---

## 6. `.MIX` Mod Staging & Copy-Only Rollback (`src-tauri/src/staging.rs`)

- **Metadata directory**: `<game_dir>\_wrc4_launcher\` stores `staging\`, `vanilla_backup\`, and `staging_manifest.json` (`STAGING_MANIFEST_SCHEMA_VERSION = 1`).
- **Allowlist (`VANILLA_MIX_FILES`)**: Pins 29 Steam Build `206910` `.mix` files (16 root archives from `Cars.mix` to `Sfx.mix` plus 13 `Tracks\*.mix` archives) with expected vanilla SHA-256 digests, intersected against `<game_dir>\MIXFILES.LST` (strips leading `@`, normalizes `/` to `\`, validates relative segments, sorts).
- **Canonicalization & conflict checks**: `get_staging_status_with`, `stage_mod_file_with`, and `restore_vanilla_file_with` canonicalize `game_dir` via `validate_absolute_local_dir` (which resolves Windows 8.3 short names and `..` segments and strips `\\?\`) and `mod_source` via `validate_absolute_local_file`. Staging rejects `mod_source` with `ErrorCode::StagingConflict` if it matches the target file, staged path, backup path (case-insensitive), or lies inside `_wrc4_launcher`.
- **Running-process guard**: `is_wrc4_process_running` snapshots processes via `CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)` + `Process32FirstW`/`Process32NextW` and rejects stage or restore with `ErrorCode::StagingConflict` while `WRC4.exe` is running.
- **Stage & exFAT/cross-volume fallback**:
  1. Verifies existing `vanilla_backup\<rel>.vanilla` against the Build `206910` SHA-256, or hashes the live game file against that SHA-256 and copies it into `vanilla_backup\` on first stage.
  2. Streams and hashes `mod_source` into `staging\<rel>` via temp file + `ReplaceFileW`.
  3. Deploys via `std::fs::hard_link` (`DeployMode::Hardlink`) to `<target>.tmp`, falling back to `DeployMode::Copy` on `ErrorKind::CrossesDevices | ErrorKind::Unsupported` or Windows `raw_os_error()` `1 | 17 | 50 | 120` (`ERROR_INVALID_FUNCTION`, `ERROR_NOT_SAME_DEVICE`, `ERROR_NOT_SUPPORTED`, `ERROR_CALL_NOT_IMPLEMENTED`), then atomically swaps with `ReplaceFileW` clearing Read-Only if present.
- **Restore / unstage**: Verifies the `.vanilla` backup SHA-256, **always copies** (never hardlinks) from `vanilla_backup\<rel>.vanilla` to `<target>.tmp` + `ReplaceFileW`, deletes the staged file from `staging\<rel>`, and updates `staging_manifest.json`.

---

## 7. Save Snapshot & Restore (`src-tauri/src/save_snapshots/`: `mod.rs`, `rollback.rs`)

- **Paths**: Live save files reside under `%APPDATA%\Milestone\WRC4\`; snapshots are stored under `%APPDATA%\WRC4-Launcher\save_snapshots\<snapshot_id>\` (`manifest.json` + `payload\`).
- **Allowlist & bounds**: Captures only `Settings.dat` and `Saves/**` (2–4 path segments), rejecting `.bak`/`.tmp` files, reserved DOS device names, non-normal path components, and Windows reparse points (`reject_reparse_point`). Enforces `SNAPSHOT_SCHEMA_VERSION = 1`, `MAX_SNAPSHOT_FILES = 256`, `MAX_SNAPSHOT_FILE_BYTES = 64 MiB`, `MAX_SNAPSHOT_TOTAL_BYTES = 128 MiB`, and `MAX_MANIFEST_BYTES = 256 KiB`.
- **Atomic snapshot creation**: Copies allowlisted files and writes `manifest.json` (recording per-file `sizeBytes` and `sha256`) inside a `TempDirGuard`-protected `.tmp-<id>-<pid>-<seq>` staging directory before renaming to `<snapshot_id>`.
- **Restore & rollback**: Rejects restore while `WRC4.exe` is running (`ErrorCode::GameRunning`), verifies every payload file's byte size and SHA-256 digest against `manifest.json` before mutating `live_dir`, creates an automatic `"Auto pre-restore backup"` snapshot if live save files exist, writes files through `SaveRestoreRollback` (which stages existing live files and restores them on `Drop` if any write fails), removes live files absent from the restored manifest, and prunes empty `Saves` subdirectories.

---

## 8. Native `.MIX` / `.BML` Patcher & 3-Layer Composition (`src-tauri/src/mix/`, `src-tauri/src/game_tweaks.rs`)

- **`.MIX` v1 codec (`mix/mod.rs`)**: Pure-Rust parser and serializer for Milestone `.MIX` v1 archives (`ver=1, file_count, table_off, flags=1` 32-byte header, 32-byte-aligned entry payloads with raw RFC 1951 deflate via `flate2`, 32-byte-aligned XOR-obfuscated TOC, and 20-byte LE-word SHA-1 tail via `sha1`). Enforces bounded decoding (`MAX_MIX_ARCHIVE_BYTES = 32 MiB`, `MAX_DECOMPRESSED_ENTRY_BYTES = 16 MiB`) and rejects tampered tails or out-of-bounds offsets with `ErrorCode::MixPatchFailed`.
- **`.BML` binary XML codec (`mix/bml.rs`)**: Parses and serializes `.BML` documents (`12`-byte header, `36`-byte node headers, `align4` UTF-16LE NUL-terminated string length prefixes, `MAX_BML_DEPTH = 64`, `MAX_BML_NODES = 200_000`) with byte-exact round-trip fidelity.
- **5-file `.BML` allowlist, 13 tweaks & engine invariants (`game_tweaks.rs`)**: Only patches `DATA\FSM\INITPHASE.BML`, `DATA\RENDERPIPELINE_GAMEWORLD.BML`, `DATA\RENDERTARGETCONFIGURATION.BML`, `DATA\DIRTPROPERTIES.BML`, and `DATA\CAMERAS\CAMERAS.BML` (never `DATA\PHYSICS\*`) across 13 composable tweaks (`skipIntro`, `disableBloom`, `disableDof`, `disableMotionBlur`, `disableLensFlare`, `disableVignetting`, `shadowQuality`, `disableWaterDrops`, `cleanCar`, `cockpitFov`, `cockpitHeadInertia`, `reflectionsQuality`, `disableGroundGrass`). Disabling `MotionBlur` requires `Bloom` to be disabled as well (`MotionBlur`+`Bloom` invariant). Post-patch assertions (`verify_post_patch_invariants`) verify that all 8 required `RenderTargetGroup` entries (`Shadow`, `LowResShadow`, `WindshieldDropsAndDirt`, `Environment`, `RearView`, `BonnetReflection`, `DynamicReflection`, `RealTimeScreen`) keep a unique `Enabled="true"` node with valid dimensions in `RENDERTARGETCONFIGURATION.BML`, that all 10 `<Scene>` containers (`Shadowmap`, `EnvMap`, `CubeMap`, `RearviewMirror`, `ShadowMapLowRes`, `Reflection`, `Reflection_SkyOnly`, `WaterDrop`, `Race`, `PhotoMode`) remain present in `RENDERPIPELINE_GAMEWORLD.BML`, and that `<Scene Type="Race">` retains both `FoliageSection` and `ParticlesLowRes`.
- **3-layer `reconcile_data_mix` pipeline**:
  1. **Layer 0**: Immutable `_wrc4_launcher\vanilla_backup\Data.mix.vanilla` (verified against Steam Build `206910` SHA-256).
  2. **Layer 1 (`Mods`)**: Optional external `Data.mix` mod in `_wrc4_launcher\staging\Data.mix` (`staging_manifest.json`). Staging an external `Data.mix` while tweaks are active pre-validates `.MIX`/`.BML` compatibility in memory before mutating disk state (`ErrorCode::MixPatchFailed` on incompatible mods).
  3. **Layer 2 (`Tweaks`)**: Composed output in `_wrc4_launcher\tweaks\Data.mix.composed`, tracked by `_wrc4_launcher\tweaks_manifest.json` (`schemaVersion: 1`) and deployed atomically (`Hardlink` with `Copy` fallback). Live SHA-256 checks classify `<game_dir>\Data.mix` as `Vanilla`, `Tweaked`, `StagedModOnly`, `DriftedResetToVanilla`, or `DriftedUnknownExternal`.
- **`SHA_DATAMIX_MODIFIED` policy**: Uses pure `.MIX` patching without inline `WRC4.exe` memory hooks; when `Data.mix` differs from stock, the launcher surfaces an informational notice explaining the one-time dismissible in-game menu popup.

---

## 9. Local Build, Lint, Test & Release Workflows

### CI Checks (`.github/workflows/ci.yml`, `windows-latest`, `pwsh`)

Frontend verification runs in `frontend/` using Node `26` (`npm ci`, TypeScript type-check via `tsc --noEmit`, Vitest unit tests across 8 suites under `frontend/src/test/` with `jsdom`: `busy_gating.test.ts`, `concurrency_guards.test.ts`, `dom_and_dialogs.test.ts`, `domain_validation.test.ts`, `errors_and_ipc.test.ts`, `probes_and_launch.test.ts`, `renderer_gating.test.ts`, `tweaks_and_staging.test.ts`, and `vite build`) alongside dual-arch Rust workspace checks (`i686-pc-windows-msvc` for `wrc4-asi` before `x86_64` `embed-asi` builds):

```powershell
Push-Location frontend
npm ci
npm run lint
npm test
npm run build
Pop-Location
cargo fmt --check
cargo clippy -p wrc4-asi --target i686-pc-windows-msvc --all-targets --locked -- -D warnings
cargo test -p wrc4-asi --target i686-pc-windows-msvc --locked
cargo build --release --locked -p wrc4-asi --target i686-pc-windows-msvc
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo clippy --release -p wrc4-launcher --all-targets --locked --features tauri/custom-protocol,embed-asi -- -D warnings
cargo test --workspace --locked
cargo test -p wrc4-launcher --locked --features embed-asi
```

### Release Packaging (`.github/workflows/release.yml`)

Triggered on `v*` tags or `workflow_dispatch`. The workflow verifies version parity across `src-tauri/Cargo.toml`, `src-tauri/tauri.conf.json`, and `frontend/package.json`, runs the frontend checks and build (`npm ci`, `npm run lint`, `npm test`, `npm run build` in `frontend/`), then builds the Rust binaries:

```powershell
cargo build --release --locked -p wrc4-asi --target i686-pc-windows-msvc
cargo build --release --locked -p wrc4-launcher --bins --features tauri/custom-protocol,embed-asi
```

The workflow stages two artifacts into `dist-release\` (using tag version `v<version>` on tagged runs, or `tauri.conf.json` `version` on manual dispatch):

1. Portable archive: `wrc4-launcher-v<version>-windows-x86_64-portable.zip` containing `wrc4-launcher.exe`, `LICENSE`, and `THIRD_PARTY_NOTICES.md` (never a loose `version.dll`)
2. Checksums: `SHA256SUMS.txt` (UTF-8 without BOM, sorted by filename, lowercase `<sha256>  <filename>`)
