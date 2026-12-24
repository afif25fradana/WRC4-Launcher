# WRC 4 Launcher

Windows pre-flight configurator, graphics wrapper manager, `.MIX` mod staging tool, and Steam launch wrapper for *WRC 4: FIA World Rally Championship* (Steam AppID `256330`).

A TypeScript (Vite) + Rust desktop app built with Tauri 2 and Microsoft Edge WebView2. It runs `WRC4.exe` at standard user integrity (`asInvoker`) so Steamworks initializes, isolates elevated Windows Firewall changes, and protects `Config.ini` and vanilla `.MIX` archives from destructive edits.

![WRC 4 Launcher — 01 Pre-Flight](docs/images/01-preflight.png)

## Why I Built This

*WRC 4* was my first rally game and the one I played nonstop back when I was stuck on a super potato laptop, so yeah, I still have a bit of a soft spot for it. I built this purely for the love of the game. I was also just fed up with how ridiculously janky the stock launcher is, and with the modding community pretty quiet these days, I decided to build a proper one myself.

Getting *WRC 4* to run properly on Windows 10/11 usually means fighting `Config.ini` resetting itself to `800x600`, Direct3D 9 quirks on modern GPUs, RakNet UDP connection attempts on startup, hybrid CPU scheduling issues, and manual `.MIX` file swaps with no proper backups. This launcher takes care of that for Windows 10/11 (`x86_64`) Steam installs:

- **Included**: Steam library discovery, `Config.ini` editor with one-time backup and Read-Only protection, `%APPDATA%\WRC4-Launcher\save_snapshots\` save snapshot & restore, Vulkan probe + SHA-256-verified DXVK (`v3.2` / `v2.7.1`) or local 32-bit dgVoodoo2 import, UAC-isolated outbound Windows Firewall rule, hybrid CPU P-core affinity launch options, configurable post-launch window behavior (`KeepOpen`, `Minimize`, `Close`), optional 32-bit `version.dll` proxy to skip *WRC 4*'s `ShowConfigurationDialog` on launcher starts, allowlisted `.MIX` mod staging, and a native `Data.mix` `.MIX`/`.BML` Game Tweaks patcher (intro skip, post-processing, dynamic shadows, water drops, clean car) that keeps vanilla physics untouched.
- **Out of scope**: Non-Windows platforms, and non-Steam or modified `.MIX` baselines outside Steam Build `206910`.

## Requirements

- **OS**: Windows 10 or Windows 11 (64-bit `x86_64`)
- **Runtime**: Microsoft Edge WebView2 Runtime (preinstalled on Windows 10/11, or available via Microsoft's installer if missing)
- **Game**: Steam edition of *WRC 4* (AppID `256330`); `.MIX` mod staging requires vanilla files matching Steam Build `206910`
- **Optional for DXVK**: GPU driver supporting Vulkan `1.3` (for DXVK `v2.7.1`) or Vulkan `1.4+` (for DXVK `v3.2`), plus internet access to download pinned release archives from GitHub

## Installation

### Prebuilt Windows Releases

Download a release from the [GitHub Releases](https://github.com/afif25fradana/WRC4-Launcher/releases) page:

- **Portable archive (`wrc4-launcher-v<version>-windows-x86_64-portable.zip`)**: Contains `wrc4-launcher.exe`, `LICENSE`, and `THIRD_PARTY_NOTICES.md`. Requires Microsoft Edge WebView2 Runtime on the system (preinstalled on Windows 10/11, or available via Microsoft's installer).

Verify the downloaded file against `SHA256SUMS.txt` in PowerShell before running it:

```powershell
Get-FileHash .\wrc4-launcher-v<version>-windows-x86_64-portable.zip -Algorithm SHA256
Get-Content .\SHA256SUMS.txt
```

### Building from Source

Requires Windows with the MSVC build tools, Rust `1.94` or newer (`edition = "2024"`), the 32-bit `i686-pc-windows-msvc` Rust target (`rustup target add i686-pc-windows-msvc`) for the optional `version.dll` proxy, and Node.js with `npm` (CI uses Node `26`) for the TypeScript + Vite frontend under `frontend/`.

```powershell
# Install, type-check, test, and build the frontend bundle (frontend/dist)
Push-Location frontend
npm ci
npm run lint
npm test
npm run build
Pop-Location

# Build and check the 32-bit version.dll proxy first (required before embed-asi)
cargo fmt --check
cargo clippy -p wrc4-asi --target i686-pc-windows-msvc --all-targets --locked -- -D warnings
cargo test -p wrc4-asi --target i686-pc-windows-msvc --locked
cargo build --release --locked -p wrc4-asi --target i686-pc-windows-msvc

# Run workspace checks and embed-asi checks
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo clippy --release -p wrc4-launcher --all-targets --locked --features tauri/custom-protocol,embed-asi -- -D warnings
cargo test --workspace --locked
cargo test -p wrc4-launcher --locked --features embed-asi

# Build release executable with embedded 32-bit version.dll proxy
cargo build --release --locked -p wrc4-launcher --bins --features tauri/custom-protocol,embed-asi
```

The release executable is written to `target\release\wrc4-launcher.exe`. For frontend development, run `npm run dev` inside `frontend/` (Vite dev server at `http://127.0.0.1:5173`).

## Usage Walkthrough

The window opens with a persistent left navigation rail (`01` through `05`) and a launch dock at the bottom of the rail showing Steam status, active `d3d9.dll` wrapper status, and the **Launch WRC 4** button.

<details>
<summary>More screenshots: 02 Display &amp; Config, 03 Graphics, 04 Mod Staging</summary>

![WRC 4 Launcher — 02 Display & Config](docs/images/02-display-config.png)

![WRC 4 Launcher — 03 Graphics](docs/images/03-graphics.png)

![WRC 4 Launcher — 04 Mod Staging](docs/images/04-mod-staging.png)

</details>

### 01 Pre-Flight

- **Game installation and Steam**: Auto-detects the WRC 4 folder from the Windows Registry (`HKCU\Software\Valve\Steam\SteamPath`, `HKLM\...\InstallPath`) and Steam `libraryfolders.vdf` / `appmanifest_256330.acf`. Use **Browse folder...** to pin a custom location containing `WRC4.exe` and `MIXFILES.LST`.
- **System readiness**: Summarizes `Config.ini`, `Graphics`, `Firewall`, `Mod Staging`, and `Game Tweaks` states with direct jump buttons to each tab.
- **Outbound firewall (RakNet UDP block)**: Toggles the Windows Firewall outbound block rule `WRC4-Launcher Outbound Block (WRC4.exe)` via a UAC prompt.
- **CPU scheduling and launch affinity**: Inspects processor topology. Hybrid CPUs (P-cores + E-cores) default to **Soft P-core preference** (`SetProcessDefaultCpuSets`), with an optional **Hard P-core cap** (`SetProcessAffinityMask`) on single-group systems up to 64 logical CPUs. Uniform CPUs use **Windows default**.
- **Post-launch behavior**: Choose whether the launcher stays open (`KeepOpen`), minimizes (`Minimize`), or closes (`Close`) after starting `WRC4.exe`.
- **Save snapshots**: Creates, restores, and deletes labeled snapshots of `%APPDATA%\Milestone\WRC4\` (`Settings.dat` and `Saves/**`, excluding `.bak`/`.tmp` files) under `%APPDATA%\WRC4-Launcher\save_snapshots\`. Restores verify SHA-256 checksums, are blocked while `WRC4.exe` is running, and automatically create a pre-restore backup when live save files exist.
- **Stock dialog bypass (`version.dll`)**: Opt-in 32-bit `version.dll` ASI proxy embedded in release builds. Click **Install version.dll** to deploy it to the game folder (tracked in `_wrc4_launcher\asi_manifest.json`; any pre-existing unrecognized `version.dll` is backed up to `_wrc4_launcher\unknown_version.dll.bak` first). When the bypass checkbox is enabled, **Launch WRC 4** sets `WRC4_LAUNCHER_SKIP_DIALOG=1` so the proxy skips `ShowConfigurationDialog`; launching *WRC 4* directly from Steam still shows the stock dialog. Click **Remove version.dll** (or delete `version.dll` from the game folder) to uninstall it cleanly.
- **Quick-open shortcuts**: Opens the **Game folder**, **Config folder** (`%APPDATA%\Milestone\WRC4`), or **DXVK log** (`WRC4_d3d9.log`) directly, returning a not-found error if the target does not exist yet.

### 02 Display & Config

- Reads and writes `%APPDATA%\Milestone\WRC4\Config.ini` using UTF-8 without BOM and CRLF line endings, preserving comments and unrecognized keys.
- Covers `LanguageID`, `DeviceID`, `Width`, `Height`, `RefreshRate`, `MultisampleQuality` (`0`, `2`, `4`, or `6`), `WideScreen`, `Windowed`, `TripleMonitor`, `VSync`, and audio (`DeviceID`, `Voices`, `Mute`, `Speakers`), with human-readable dropdowns for `LanguageID`, `MultisampleQuality`, `Voices`, and `Speakers` (and a `Custom (...)` fallback for unrecognized values).
- Displays a tuning advisory when `MultisampleQuality >= 2` (MSAA can reduce frame pacing under DXVK compared to `Off (0)`) or when `Voices < 32` (may drop engine or co-driver audio channels).
- On the first save over an existing `Config.ini`, copies the original file once to `%APPDATA%\WRC4-Launcher\backups\Config.ini.bak` (outside Steam Auto-Cloud's `%APPDATA%\Milestone\WRC4\` folder, migrating any legacy `.bak` there once) and never overwrites that baseline. Saves are blocked while `WRC4.exe` is running.
- **Protect Config.ini (Read-Only)**: Sets the Windows Read-Only attribute on `Config.ini` after saving so the game cannot reset custom resolution or refresh rate values.

### 03 Graphics

- **Vulkan probe and GPU/HUD options**: Loads `vulkan-1.dll` from `System32` to inspect hardware GPU support, recommend **DXVK v3.2** (Vulkan `1.4+`) or **DXVK v2.7.1** (Vulkan `1.3`), and let you pin a **Preferred GPU** (via `DXVK_FILTER_DEVICE_UUID`, or `DXVK_FILTER_DEVICE_NAME` when unambiguous) and a **DXVK HUD** preset (`Off`, `FPS + GPU`, `Full`) saved in `settings.json`.
- **DXVK installer and `dxvk.conf`**: Downloads the selected DXVK `.tar.gz` over HTTPS, verifies the tarball SHA-256 before extraction, extracts `x32/d3d9.dll` into the game folder, and updates `dxvk.conf` (`d3d9.maxFrameRate`, `d3d9.presentInterval`, `d3d9.dpiAware`, `dxvk.allowFse`, `dxvk.enableGraphicsPipelineLibrary`, `d3d9.samplerAnisotropy`) while preserving existing comments, blank lines, and custom keys on both save and DXVK reinstall. Setting `d3d9.maxFrameRate` to `0` (uncapped) or above `60` displays a frame-rate advisory because *WRC 4* audio, physics, and menus are tuned for 60 FPS (higher or uncapped values can cause audio cut-outs, timing, or physics quirks).
- **dgVoodoo2 local x86 import**: Lets you pick a local 32-bit (`x86`) `d3d9.dll` and optional `dgVoodoo.conf` when Vulkan is unavailable or older than `1.3`.
- **Mutual exclusion and cleanup**: Installing one wrapper removes the other's config file (`dxvk.conf` vs `dgVoodoo.conf`) and tracks the active DLL hash in `_wrc4_launcher\wrapper_manifest.json`. Removing DXVK also cleans up top-level `*.dxvk-cache` files; removing an unrecognized external `d3d9.dll` backs it up to `_wrc4_launcher\unknown_d3d9.dll.bak` first.

### 04 Mod Staging

- Intersects `<game_dir>\MIXFILES.LST` against 29 allowlisted Steam Build `206910` `.mix` files (`16` root archives and `13` `Tracks\*.mix` archives), with search and `All` / `Staged` / `Root` / `Tracks` filters.
- On first stage of a target, verifies the live game file against its pinned vanilla SHA-256 and copies it to `_wrc4_launcher\vanilla_backup\<target>.vanilla`.
- Stages the mod file under `_wrc4_launcher\staging\` and deploys it to the game folder via NTFS hardlink (falling back to file copy across volumes or on exFAT).
- **Restore vanilla** uses an inline two-step confirmation, verifies the `.vanilla` backup SHA-256, copies the vanilla archive back atomically, and removes the staged copy.

### 05 Game Tweaks

- Patches verified `DATA\*.BML` nodes inside `Data.mix` in pure Rust while leaving car physics and handling (`DATA\PHYSICS\*`) completely untouched:
  - **Startup & Visual Polish**: Skip intro & legal splash (`DATA\FSM\INITPHASE.BML`), disable windshield/camera water drops (`WaterDrops` / `WaterDropsCockpit`), and clean car (`DATA\DIRTPROPERTIES.BML`).
  - **Post-Processing & Shadows**: Toggle Bloom *(also disables dynamic auto-exposure, falling back cleanly to static CLUT lighting)*, Depth of Field, Motion Blur, Lens Flare, and Vignetting (`DATA\RENDERPIPELINE_GAMEWORLD.BML`), plus a 4-level dynamic shadow preset (`Off`, `Low` `896x448`, `Stock` `1792x896`, `High` `2048x1024`; `Off` disables dynamic car/object shadows only while baked track lightmaps remain).
- **3-layer composition**: Applies tweaks onto `_wrc4_launcher\vanilla_backup\Data.mix.vanilla` or onto a staged external `Data.mix` mod in `_wrc4_launcher\staging\Data.mix` (writing the composed archive to `_wrc4_launcher\tweaks\Data.mix.composed` and tracking state in `_wrc4_launcher\tweaks_manifest.json`).
- **Drift recovery & reset**: Detects if `Data.mix` was reset to vanilla or modified externally and lets you re-apply tweaks or **Reset to Vanilla** (which restores pure vanilla `Data.mix`, or your unmodified staged `Data.mix` mod if one is active in **04 Mod Staging**).

### Launching

Start Steam and sign in before clicking **Launch WRC 4**. The launcher checks for a live `steam.exe` session (`ActiveUser > 0`), starts `WRC4.exe` at normal user integrity with `SteamAppId=256330` and `SteamGameId=256330` in its environment, applies the selected CPU affinity while suspended, and resumes the game.

## Troubleshooting

- **Steam Cloud overwrites `Config.ini`**: The launcher checks `<steam_root>\userdata\<account_id>\256330\remotecache.vdf` and `<steam_root>\userdata\<account_id>\config\localconfig.vdf` and warns if Steam Cloud is active for WRC 4. Disable Steam Cloud for WRC 4 in Steam Properties if saved display settings revert on launch.
- **`CANNOTSAVECONFIG` or Read-Only `Config.ini`**: Marking `Config.ini` Read-Only keeps WRC 4 from resetting unsupported resolutions, which triggers `CANNOTSAVECONFIG` if you try to save settings inside the game. Uncheck **Protect Config.ini (Read-Only)** in **02 Display & Config** when you want WRC 4 itself to save changes.
- **Stock `ShowConfigurationDialog` appears on launch**: By default, `version.dll` is not installed, so *WRC 4* opens its built-in configuration window before starting the main game. To skip it on launcher starts, click **Install version.dll** and enable the bypass checkbox in **01 Pre-Flight**.
- **Windows SmartScreen, antivirus, or UAC firewall prompts**: Release builds are not Authenticode-signed, so SmartScreen or antivirus tools may prompt on first run or when writing `d3d9.dll` or `version.dll`. In particular, Windows Defender and EDR heuristics often flag unsigned local `version.dll` proxies under `MITRE T1574.001` (DLL search-order hijacking) because `version.dll` sits in the game directory and forwards exports to `System32\version.dll`. The `version.dll` proxy is strictly opt-in, is never shipped loose alongside the 64-bit `wrc4-launcher.exe`, and only skips `ShowConfigurationDialog` when `WRC4_LAUNCHER_SKIP_DIALOG=1` is passed by the launcher. Verify your download against `SHA256SUMS.txt` before running it, and use **Remove version.dll** in **01 Pre-Flight** (or delete `version.dll` from the game folder) to remove it at any time. Enabling or removing the outbound firewall rule triggers a standard Windows UAC prompt because modifying Windows Firewall requires administrator privileges, whereas `WRC4.exe` itself stays non-elevated.
- **Vulkan older than `1.3` or unavailable**: DXVK `v2.7.1` requires Vulkan `1.3` and `v3.2` requires Vulkan `1.4+` (older DXVK `v1.10.3` builds are not offered). On GPUs without Vulkan `1.3+`, use **dgVoodoo2 local x86 import** or remove wrappers to run native Direct3D 9.
- **Black screen or crash with DXVK and Steam Overlay**: When DXVK is active, the **03 Graphics** tab displays a Steam Overlay advisory. Disable the Steam Overlay in WRC 4's Steam Properties if startup fails with a black screen or crash.
- **`SHA_DATAMIX_MODIFIED` popup in main menu**: *WRC 4* checks `Data.mix` on startup and shows a one-time dismissible `SHA_DATAMIX_MODIFIED` notice in the main menu whenever `Data.mix` differs from stock. The launcher uses pure `.MIX` patching without inline executable memory hooks, so simply dismiss the popup once in-game; car physics (`DATA\PHYSICS\*`) remain vanilla.

## Architecture & Technical Details

See [TECHNICAL.md](TECHNICAL.md) for the IPC contract, Win32/COM architecture, RAII guards, cryptographic verification rules, and CI/release workflow details.

## License & Third-Party Notices

- Project license: [MIT](LICENSE)
- Third-party dependency notices (including MPL-2.0 source-availability notices for transitive crates): [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)
