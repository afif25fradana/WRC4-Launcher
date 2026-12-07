# WRC 4 Launcher — Technical Architecture & Invariants

Implementation reference for `WRC4-Launcher` (`v0.1.2`). Cargo and Tauri manifests carry `version = "0.1.2"`, and release tags (`v<version>`) set the versioned archive names in CI.

---

## 1. Stack, Build Configuration & Lint Policy

### Runtime & Bundling (`src-tauri/tauri.conf.json`, `src-tauri/Cargo.toml`)

- **Desktop shell**: `tauri = "2.13.0"` (`tauri-build = "2.8.0"`, `tauri-plugin-dialog = "2.9.0"`), serving static assets directly from `../src` (`build.frontendDist: "../src"`, `app.withGlobalTauri: true`) with no Node.js runtime dependency or frontend bundler.
- **Window geometry**: Main window (`label: "main"`, title `"WRC 4 Launcher"`) opens at `960x720` with `minWidth: 820`, `minHeight: 600`, `resizable: true`.
- **Packaging & resources**: Portable-only configuration with `bundle.active: false` (retaining `publisher`, `copyright`, and `icon`, without NSIS or `webviewInstallMode`). `.github/workflows/release.yml` stages `LICENSE` and `THIRD_PARTY_NOTICES.md` alongside `wrc4-launcher.exe` inside the portable archive.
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

### 18 Registered Tauri Commands (`src-tauri/src/lib.rs`)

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
| Mod Staging | `get_staging_status` | `StagingStatus` |
| | `stage_mod_file(target_relative_path, mod_source_path)` | `StagingStatus` |
| | `restore_vanilla_file(target_relative_path)` | `StagingStatus` |

- **DTO & settings serialization (`dto.rs`, `settings.rs`)**: All DTO structs use `#[serde(rename_all = "camelCase")]`; enums serialize in `PascalCase` (`ActiveWrapper::Dxvk { version }` is externally tagged). Persistent preferences live in `%APPDATA%\WRC4-Launcher\settings.json` (`SETTINGS_SCHEMA_VERSION = 1`), including `selectedGpu` and `dxvkHud` (with `#[serde(default)]` backward compatibility for `v0.1.1` configs), with automatic recovery that moves unreadable or mismatched schema files to `settings.json.corrupt` when setting a manual game directory.
- **21 `ErrorCode` variants (`error.rs`)**: Serialized as `SCREAMING_SNAKE_CASE` inside `ErrorPayload { code, message, detail, recoverable }`:
  `GAME_NOT_FOUND`, `INVALID_GAME_DIR`, `CONFIG_NOT_FOUND`, `CONFIG_PARSE_FAILED`, `CONFIG_WRITE_FAILED`, `NETWORK_FAILED`, `HASH_MISMATCH`, `ARCHIVE_INVALID`, `WRAPPER_CONFLICT`, `VULKAN_UNAVAILABLE`, `VULKAN_PROBE_FAILED`, `FIREWALL_ACCESS_DENIED`, `FIREWALL_ELEVATION_CANCELLED`, `FIREWALL_UPDATE_FAILED`, `STEAM_NOT_RUNNING`, `STAGING_VANILLA_MISMATCH`, `STAGING_CONFLICT`, `STAGING_IO_FAILED`, `GAME_RUNNING`, `WIN32_API_ERROR`, `NOT_FOUND`.

### `AppState` Path Pinning & Path Validation (`lib.rs`)

- `AppState` owns `RwLock<PinnedPaths { game_dir: Option<PathBuf>, config_path: Option<PathBuf> }>`. Only `detect_environment` and `set_manual_game_dir` mutate these pinned paths; downstream commands (`graphics`, `staging`, `launch`, `config`, `firewall`) read the pinned paths from `AppState` rather than trusting path strings from the WebView.
- `reject_unc_path` rejects empty strings, ASCII/Unicode control characters, and UNC or device namespace prefixes (`\\server\share`, `\\?\UNC\...`, `\\.\...`), allowing only `Prefix::Disk` and `Prefix::VerbatimDisk`.
- `validate_absolute_local_dir` and `validate_absolute_local_file` require local absolute paths, canonicalize them via `std::fs::canonicalize`, and strip the `\\?\` verbatim prefix via `strip_verbatim_drive_prefix`.
- `validate_relative_path` permits only `Component::Normal` segments, rejecting empty paths, `.`, `..`, root slashes, and drive/UNC prefixes.

### WebView Security & Frontend Runtime (`src-tauri/capabilities/default.json`, `src/main.js`, `src/styles.css`)

- **CSP**: `default-src 'self'; connect-src ipc: http://ipc.localhost; style-src 'self'; script-src 'self'; object-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'`.
- **Capabilities**: `capabilities/default.json` grants `"main"` window strictly `["core:default", "dialog:allow-open"]`.
- **DOM & cloning**: `src/main.js` renders all dynamic content using `document.createElement`, `node.textContent`, and `replaceChildren` (zero `innerHTML`, `insertAdjacentHTML`, `outerHTML`, or `eval`), and clones draft state (`DEFAULT_WRC4_CONFIG`, `DEFAULT_DXVK_SETTINGS`, `configDraft`, `dxvkDraft`) via `structuredClone`.
- **Async lock state machine (`state.busy` / `hasAnyBusyOperation()`)**: Tracks `init`, `dirPick`, `filePicker`, `configSave`, `dxvkInstall`, `dxvkConfSave`, `dgVoodooImport`, `wrapperRemove`, `firewall` (+ `firewallAction`), `launch`, and `stagingTarget`. Every mutating/picker handler checks `hasAnyBusyOperation()` at entry and disables navigation-dependent controls while busy. In `handleStageModFile`, transitioning `filePicker = false` to `stagingTarget = targetRelativePath` happens synchronously with no intervening `await`.
- **Accessibility**: `#view-title` uses `tabindex="-1"` for programmatic focus on tab transitions, data tables include `<caption class="sr-only">`, row actions have target-specific `aria-label` attributes, `<dialog id="confirm-dialog">` saves/restores `returnFocusTo`, and `src/styles.css` gates animations under `@media (prefers-reduced-motion: no-preference)` and supports `@media (forced-colors: active)`.

---

## 3. Steam Launch, CPU Affinity & Isolated UAC Firewall

### Game Detection & Cloud Check (`src-tauri/src/game_detect.rs`)

- **Install discovery**: Prefers valid `settings.manual_game_dir`, then checks `HKCU\Software\Valve\Steam\SteamPath`, `HKLM\SOFTWARE\WOW6432Node\Valve\Steam\InstallPath`, and `HKLM\SOFTWARE\Valve\Steam\InstallPath`, parses `<steam_root>\steamapps\libraryfolders.vdf` (both legacy and modern table formats), inspects `appmanifest_256330.acf` (`installdir` validated via `validate_relative_path`) or `steamapps\common\WRC 4`, and requires both `WRC4.exe` and `MIXFILES.LST`.
- **Steam Cloud check**: Scans numeric `<steam_root>\userdata\<account_id>` directories. Flags `steamCloudActive = true` if `<account_id>\256330\remotecache.vdf` holds any nested table under `"256330"` and `<account_id>\config\localconfig.vdf` does not set `cloud == "0"` or `CloudEnabled == "0"` under `UserLocalConfigStore.Software.Valve.Steam.apps.256330`.

### `asInvoker` Steam Launch & Hybrid CPU Topology (`src-tauri/src/launch.rs`)

- **Pre-flight session check**: `verify_steam_session_ready()` reads `HKCU\Software\Valve\Steam\ActiveProcess`, requires `pid > 0` and `ActiveUser > 0`, opens the PID with `PROCESS_QUERY_LIMITED_INFORMATION`, verifies `GetExitCodeProcess == STILL_ACTIVE`, and confirms `QueryFullProcessImageNameW` ends with `steam.exe` (case-insensitive).
- **Environment injection**: `build_steam_env_block_with_extra` strips variables containing interior NULs, any existing `STEAMAPPID`/`STEAMGAMEID`, and inherited `DXVK_*` variables (case-insensitive), injects `SteamAppId=256330` and `SteamGameId=256330` plus `DXVK_HUD`, `DXVK_FILTER_DEVICE_UUID`, or unambiguous `DXVK_FILTER_DEVICE_NAME` when `ActiveWrapper::Dxvk` is active, sorts keys case-insensitively in ASCII-upper UTF-16 order for `CREATE_UNICODE_ENVIRONMENT`, and emits a double-NUL-terminated block. `launch_wrc4_with_ops` also checks `is_wrc4_process_running()` (`ErrorCode::GameRunning`) and fails with `ErrorCode::VulkanUnavailable` if a pinned GPU is missing or ambiguous on pre-1.1 Vulkan drivers.
- **CPU topology & affinity**:
  - Queries `GetLogicalProcessorInformationEx(RelationProcessorCore, ...)` and `GetActiveProcessorGroupCount()`.
  - `is_hybrid = max_eff > min_eff`.
  - `hard_cap_supported = is_hybrid && group_count == 1 && logical_count <= 64 && p_core_mask != 0`.
  - Hybrid systems query `GetSystemCpuSetInformation` (`CpuSetInformation`) for max-`EfficiencyClass` CPU Set IDs and default to `SoftCpuSets`; non-hybrid systems use `Default`.
- **Process creation**: Calls `CreateProcessW` at the launcher's `asInvoker` integrity with `CREATE_UNICODE_ENVIRONMENT | CREATE_SUSPENDED`, wraps handles in `OwnedHandle` and `SuspendedProcessGuard`, applies `SetProcessDefaultCpuSets` (`SoftPCores`) or `SetProcessAffinityMask` (`HardPCoresCap`), resumes via `ResumeThread` (disarming the guard), and persists `preferred_affinity_mode` non-fatally to `settings.json`.

### UAC-Isolated Firewall Boundary (`src-tauri/src/firewall.rs`)

- **Rule identity**: `FIREWALL_RULE_NAME = "WRC4-Launcher Outbound Block (WRC4.exe)"` (`NET_FW_RULE_DIR_OUT`, `NET_FW_ACTION_BLOCK`, `NET_FW_PROFILE2_ALL`, verified against `<game_dir>\WRC4.exe`).
- **STA thread isolation**: All COM calls execute inside `std::thread::spawn` initialized with `windows::core::init_sta()`, so COM interfaces and `BSTR`s drop before STA teardown.
- **Unprivileged query**: Uses `CoCreateInstance(&NetFwPolicy2, CLSCTX_INPROC_SERVER)`. `E_ACCESSDENIED` (`0x80070005`) maps to `FirewallState::UnknownRequiresElevation`; `ERROR_FILE_NOT_FOUND` (`0x80070002`) maps to `FirewallState::Disabled`.
- **Elevated mutation & fallback**:
  1. Primary path invokes the COM Elevation Moniker (`CoGetObject("Elevation:Administrator!new:{E2B3C97F-6AE1-41AC-817A-F6F92166D7DD}", BIND_OPTS3 { cbStruct, dwClassContext: CLSCTX_LOCAL_SERVER, hwnd })`), executes a single `rules.Remove` to clear any stale rule, and if enabling creates and adds a new `NetFwRule`.
  2. `ERROR_CANCELLED` (`0x800704C7`) immediately returns `ErrorCode::FirewallElevationCancelled` without invoking `netsh`.
  3. Other COM elevation errors fall back to `System32\netsh.exe` resolved via `GetSystemDirectoryW`, launched with `ShellExecuteExW` (`"runas"`, `nShow: 0`, 30s `WaitForSingleObject` timeout) against a `TempFileGuard`-managed `-f` script (`validate_firewall_exe_path` rejects `"` and control chars). Delete accepts exit codes `0 | 1`; add requires `0`.

---

## 4. `Config.ini` Preservation & Atomic Protection (`src-tauri/src/config_ini.rs`)

- **Location & encoding**: Resolved via `SHGetKnownFolderPath(&FOLDERID_RoamingAppData, KF_FLAG_DEFAULT, None)` + `Milestone\WRC4\Config.ini`. Read/written as UTF-8 without BOM (strips leading `\u{FEFF}` if present, never writes BOM) with `\r\n` line endings.
- **Format preservation**: Preserves trailing-CRLF presence, unknown sections/keys, `;`/`#` comments, blank lines, original key casing, and `=` separator spacing. When absent, `ParsedConfigIni::default_template()` matches the 247-byte vanilla baseline (`800x600`, `60 Hz`, `Stereo`).
- **Validation**: Requires `width > 0`, `height > 0`, `refresh_rate > 0`, and rejects control/newline characters in `speakers`.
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

- **`dxvk.conf`**: Both `install_dxvk_from_entry` and `save_dxvk_config_with` call `update_dxvk_conf_preserving`, preserving comments (`#`/`;`), blank lines, and custom keys while updating managed `d3d9.*` and `dxvk.*` keys (`d3d9.maxFrameRate` = `0` or `30..=240`, default `60`; `d3d9.presentInterval` = `-1..=2`, default `1`; `d3d9.dpiAware` = `True|False`, default `True`; `dxvk.allowFse` = `True|False`, default `False`; `dxvk.enableGraphicsPipelineLibrary` = `Auto|True|False`, default `Auto`) with `\r\n` endings and no `dxgi.*` keys (failing with `ErrorCode::ConfigParseFailed` on invalid UTF-8 before modifying `d3d9.dll`).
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

## 7. Local Build, Lint, Test & Release Workflows

### CI Checks (`.github/workflows/ci.yml`, `windows-latest`, `pwsh`)

No `package.json` or JavaScript unit test suite exists in the repository; frontend verification runs `node --check src/main.js` alongside Rust workspace checks:

```powershell
cargo fmt --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo clippy --release --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
node --check src/main.js
```

### Release Packaging (`.github/workflows/release.yml`)

Triggered on `v*` tags or `workflow_dispatch`:

```powershell
cargo build --release --locked -p wrc4-launcher --bins --features tauri/custom-protocol
```

The workflow stages two artifacts into `dist-release\` (using tag version `v<version>` on tagged runs, or `tauri.conf.json` `version` on manual dispatch):

1. Portable archive: `wrc4-launcher-v<version>-windows-x86_64-portable.zip` containing `wrc4-launcher.exe`, `LICENSE`, and `THIRD_PARTY_NOTICES.md`
2. Checksums: `SHA256SUMS.txt` (UTF-8 without BOM, sorted by filename, lowercase `<sha256>  <filename>`)
