<h1><img src="src-tauri/icons/128x128.png" alt="" width="36" align="absmiddle" /> WRC 4 Launcher</h1>

WRC 4 Launcher is a Windows 10/11 (`x86_64`) desktop launcher, display configurator, Direct3D 9 wrapper manager, `.MIX` mod staging tool, and `Data.mix` tweak patcher for *WRC 4: FIA World Rally Championship* (Steam AppID `256330`). Built with Rust, Tauri 2, and TypeScript (Vite), it starts `WRC4.exe` at normal user integrity (`asInvoker`) so Steamworks initializes, isolates elevated Windows Firewall rules behind UAC, and protects `Config.ini` and vanilla `.MIX` archives from destructive edits.

![WRC 4 Launcher Play tab showing renderer controls, launch protections, and setup readiness](docs/images/01-play.png)

## Why I Built This

*WRC 4* was my first rally game and the one I played nonstop back when I was stuck on a super potato laptop, so yeah, I still have a bit of a soft spot for it. I built this purely for the love of the game. I was also just fed up with how ridiculously janky the stock launcher is, and with the modding community pretty quiet these days, I decided to build a proper one myself.

Running *WRC 4* on Windows 10 and 11 usually means dealing with `Config.ini` resetting itself to `800x600`, Direct3D 9 quirks on modern GPUs, RakNet UDP startup stalls, hybrid CPU scheduling issues, and manual `.MIX` swaps without backups. This launcher handles those setup steps in one place for Steam Build `206910` installs.

## Quick Start

### Requirements

- **OS**: Windows 10 or Windows 11 (64-bit `x86_64`)
- **Runtime**: Microsoft Edge WebView2 Runtime (preinstalled on Windows 10/11, or available from Microsoft if missing)
- **Game**: Steam edition of *WRC 4* (AppID `256330`); `.MIX` mod staging and `Data.mix` tweaks require vanilla archives matching Steam Build `206910`
- **Optional for DXVK**: GPU driver supporting Vulkan `1.3` (DXVK `v2.7.1`) or Vulkan `1.4+` (DXVK `v3.2`), plus internet access to download pinned release tarballs from GitHub

### Install

1. Download `wrc4-launcher-v0.4.0-windows-x86_64-portable.zip` and `SHA256SUMS.txt` from the [GitHub Releases](https://github.com/afif25fradana/WRC4-Launcher/releases) page.
2. Verify the archive checksum in PowerShell:

```powershell
Get-FileHash .\wrc4-launcher-v0.4.0-windows-x86_64-portable.zip -Algorithm SHA256
Get-Content .\SHA256SUMS.txt
```

3. Extract the zip (contains `wrc4-launcher.exe`, `LICENSE`, and `THIRD_PARTY_NOTICES.md`) to any folder and run `wrc4-launcher.exe`.

> [!NOTE]
> `wrc4-launcher.exe` is an unsigned personal-project binary. Windows Defender SmartScreen may show an "Unknown publisher" prompt on first launch; select **More info** and **Run anyway** if the SHA-256 checksum matches `SHA256SUMS.txt`, or follow [Building from Source](#building-from-source).

## Walkthrough

The app uses a five-tab top command bar (**Play**, **Video & Audio**, **Mods**, **Tweaks**, **System**) with live Steam and wrapper status indicators, quick-open folder/log shortcuts, and the **Play WRC 4** launch button.

### Play

- **Renderer & Frame Cap**: Switch between **DXVK**, **Native DX9**, and **dgVoodoo2**, and adjust `dxvk.conf` `d3d9.maxFrameRate` directly from the dashboard.
- **Launch Protections**: Toggle the **Startup freeze fix** (outbound Windows Firewall rule for `WRC4.exe`) and **Skip stock dialog** (opt-in `version.dll` proxy) without leaving the launch screen.
- **Setup Readiness**: Summarizes **Display (`Config.ini`)**, **Mods**, **Tweaks**, **Save snapshots** (with a one-click **Backup now** action), and **CPU Affinity**, with direct links to each settings view.
- **Launching**: Start Steam and sign in before clicking **Play WRC 4**. The launcher checks for a live `steam.exe` session (`ActiveUser > 0`), starts `WRC4.exe` at normal user integrity with `SteamAppId=256330` and `SteamGameId=256330`, applies the configured CPU affinity while suspended, and resumes the process.

### Video & Audio

The **Video & Audio** tab separates wrapper settings (`dxvk.conf`, active only when DXVK is installed) from native game settings (`Config.ini`, always read by *WRC 4*).

| Renderer & Wrapper (`dxvk.conf`) | Display & Audio (`Config.ini`) |
| :---: | :---: |
| ![Renderer and Wrapper sub-tab showing Preferred GPU, DXVK HUD, and dxvk.conf controls](docs/images/02-renderer-wrapper.png) | ![Display and Audio sub-tab showing Config.ini video and audio fields](docs/images/03-display-audio.png) |

- **Renderer & Wrapper (`dxvk.conf`)**: Probes `System32\vulkan-1.dll` to recommend **DXVK v3.2** (Vulkan `1.4+`) or **DXVK v2.7.1** (Vulkan `1.3`), downloads the pinned `.tar.gz` over HTTPS, verifies its SHA-256 checksum before extracting `x32/d3d9.dll`, and manages 6 keys in `dxvk.conf` (`d3d9.maxFrameRate`, `d3d9.presentInterval`, `d3d9.dpiAware`, `dxvk.allowFse`, `dxvk.enableGraphicsPipelineLibrary`, `d3d9.samplerAnisotropy`) while preserving comments and custom keys.
- **Auto-saved DXVK environment options**: **Preferred GPU** (`DXVK_FILTER_DEVICE_UUID`, or `DXVK_FILTER_DEVICE_NAME` when unambiguous) and **DXVK HUD** (`Off`, `FPS + GPU`, `Full`) save automatically to `settings.json` and apply on launch without modifying `dxvk.conf`.
- **VSync handoff and 60 FPS advisory**: Setting `d3d9.presentInterval` to `-1` defers VSync to `Config.ini`, while `0`, `1`, or `2` overrides it when DXVK is active. Setting `d3d9.maxFrameRate` to `0` (uncapped) or above `60` shows an advisory because *WRC 4* audio, timing, and menus are tuned for 60 FPS.
- **dgVoodoo2 & cleanup**: Import a local 32-bit (`x86`) `d3d9.dll` and optional `dgVoodoo.conf` on GPUs without Vulkan `1.3+`. Installing one wrapper removes the other's config file and tracks the active DLL hash in `_wrc4_launcher\wrapper_manifest.json`; removing DXVK cleans up top-level `*.dxvk-cache` files, and unrecognized external `d3d9.dll` files are backed up to `_wrc4_launcher\unknown_d3d9.dll.bak` first.
- **Display & Audio (`Config.ini`)**: Reads and writes `%APPDATA%\Milestone\WRC4\Config.ini` (UTF-8 without BOM, CRLF) while preserving comments and unknown keys. Covers resolution, refresh rate, adapter ID, `MultisampleQuality` (`0`, `2`, `4`, `6`), `LanguageID`, widescreen/windowed/triple-monitor/VSync toggles, and audio device, voices, speaker layout, and mute. Shows advisories when `MultisampleQuality >= 2` under DXVK or `Voices < 32`. On first save over an existing file, saves an immutable baseline to `%APPDATA%\WRC4-Launcher\backups\Config.ini.bak` (outside Steam Auto-Cloud), blocks saves while `WRC4.exe` is running, and optionally sets the Read-Only attribute so *WRC 4* cannot reset custom modes.

### Mods

- Intersects `<game_dir>\MIXFILES.LST` against 29 allowlisted Steam Build `206910` archives (`16` root `.mix` files and `13` `Tracks\*.mix` files), with search and `All` / `Replaced` / `Root` / `Tracks` filters.
- On the first replacement of a target, verifies the live file against its pinned vanilla SHA-256 and copies it to `_wrc4_launcher\vanilla_backup\<target>.vanilla`.
- Stages the replacement under `_wrc4_launcher\staging\` and deploys via NTFS hardlink (falling back to file copy across volumes or on exFAT). Restoring vanilla verifies the backup SHA-256 and restores atomically.

### Tweaks

The **Tweaks** tab patches 5 allowlisted `DATA\*.BML` files inside `Data.mix` in pure Rust while leaving car physics and handling (`DATA\PHYSICS\*`) untouched.

| Mods (`.MIX` Staging) | Tweaks (`Data.mix` Patcher) |
| :---: | :---: |
| ![Mods tab showing allowlisted MIX archives, search, and filter controls](docs/images/04-mods.png) | ![Tweaks tab showing Data.mix post-processing, shadow, reflection, and cockpit camera options](docs/images/05-tweaks.png) |

13 composable tweaks are grouped into three sections:

- **Quick Polish (3)**: Skip intro and legal splash, Disable windshield and camera water drops, Clean car (disable body dirt).
- **PostFX, shadows & world (8)**: Disable bloom *(auto-locked on when Disable motion blur is enabled to prevent pitch-black stage lighting)*, Disable depth of field, Disable motion blur, Disable lens flare, Disable vignetting, Disable ground grass, Dynamic shadow quality (`Off` / `Low` `896x448` / `Stock` `1792x896` / `High` `2048x1024`; `Off` disables dynamic car/object shadows while keeping baked track lightmaps), and Reflections & mirror quality (`Stock` / `Performance`).
- **Cockpit camera (2)**: Cockpit field of view (`Stock 60°–75°` / `Wide 66°–76°` / `Extra Wide 70°–78°`) and Cockpit head inertia (`Stock 0.47` / `Dynamic 0.75` / `Aggressive 1.0`).

Tweaks compose cleanly onto either `_wrc4_launcher\vanilla_backup\Data.mix.vanilla` or an external `Data.mix` mod staged in **Mods**, writing to `_wrc4_launcher\tweaks\Data.mix.composed` and tracking state in `_wrc4_launcher\tweaks_manifest.json`. Drift detection flags external edits and lets you re-apply or **Reset to Vanilla** (restoring vanilla `Data.mix`, or your unmodified staged `Data.mix` mod if one is active).

### System

![System tab showing Steam install detection, outbound firewall, stock dialog bypass, CPU affinity, and post-launch behavior](docs/images/06-system.png)

- **Environment & Fixes**:
  - **Game installation and Steam**: Auto-detects the Steam install via the Windows Registry, `libraryfolders.vdf`, and `appmanifest_256330.acf`, or lets you pin a folder containing `WRC4.exe` and `MIXFILES.LST`.
  - **Outbound firewall**: Creates or removes the Windows Firewall outbound block rule `WRC4-Launcher Outbound Block (WRC4.exe)` via a UAC prompt to prevent RakNet UDP startup hangs.
  - **Stock dialog bypass (`version.dll`)**: Opt-in 32-bit `version.dll` proxy embedded in release builds. Installing writes it to the game folder (tracked in `_wrc4_launcher\asi_manifest.json`; any unrecognized `version.dll` is backed up to `_wrc4_launcher\unknown_version.dll.bak` first). When enabled, **Play WRC 4** passes `WRC4_LAUNCHER_SKIP_DIALOG=1` so the proxy skips `ShowConfigurationDialog`; launching *WRC 4* directly from Steam still opens the stock dialog.
  - **CPU scheduling and launch affinity**: Inspects processor topology. Uniform CPUs use Windows default scheduling. Hybrid CPUs (P-cores + E-cores) apply P-core CPU Sets (`SetProcessDefaultCpuSets`) by default, with an optional **Hard P-core cap** (`SetProcessAffinityMask`) on single-group systems up to 64 logical CPUs.
  - **Launcher behavior on game start**: Choose **Keep open**, **Minimize**, or **Close** after `WRC4.exe` starts.
- **Save Snapshots**: Creates, restores, and deletes labeled snapshots of `%APPDATA%\Milestone\WRC4\` (`Settings.dat` and `Saves/**`, excluding `.bak`/`.tmp`) under `%APPDATA%\WRC4-Launcher\save_snapshots\`. Restores verify SHA-256 checksums, are blocked while `WRC4.exe` is running, and create an automatic pre-restore backup when live save files exist.

## Scope Limits

- **Windows 10/11 (`x86_64`) only**: No Linux, SteamOS, or macOS builds.
- **Steam Build `206910` baseline**: `.MIX` mod staging and `Data.mix` tweaks verify pinned Steam Build `206910` checksums; non-Steam or pre-modified baselines are unsupported.
- **No executable memory hooks**: `Data.mix` tweaks patch `.BML` nodes on disk rather than patching `WRC4.exe` in memory.

## Troubleshooting

- **Steam Cloud overwrites `Config.ini`**: The launcher inspects `<steam_root>\userdata\<account_id>\256330\remotecache.vdf` and `localconfig.vdf` and warns when Steam Cloud is active. Disable Steam Cloud for *WRC 4* in Steam Properties if display settings revert on launch.
- **`CANNOTSAVECONFIG` or Read-Only `Config.ini`**: Read-Only protection prevents *WRC 4* from resetting custom resolutions, which causes `CANNOTSAVECONFIG` if you save settings inside the game. Uncheck **Protect Config.ini (Read-Only)** in **Video & Audio -> Display & Audio** when you want the game itself to save changes.
- **Stock `ShowConfigurationDialog` appears on launch**: `version.dll` is opt-in and not installed by default. Install it in **System -> Environment & Fixes** and enable **Skip stock dialog**.
- **SmartScreen, antivirus, or UAC prompts**: Release binaries are unsigned, so SmartScreen or EDR heuristics may flag `wrc4-launcher.exe`, `d3d9.dll`, or the opt-in 32-bit `version.dll` proxy (local `version.dll` proxies commonly trigger `MITRE T1574.001` DLL search-order heuristics). `version.dll` is never shipped loose alongside the launcher and only skips `ShowConfigurationDialog` when `WRC4_LAUNCHER_SKIP_DIALOG=1` is set; remove it anytime via **Remove version.dll** or by deleting it from the game folder. Toggling the firewall rule triggers UAC because Windows Firewall requires admin privileges, while `WRC4.exe` always runs non-elevated.
- **Vulkan older than `1.3` or unavailable**: DXVK `v2.7.1` requires Vulkan `1.3` and `v3.2` requires Vulkan `1.4+`. Use **dgVoodoo2 local x86 import** or **Native DX9** on older GPUs.
- **Black screen or crash with DXVK and Steam Overlay**: Disable the Steam Overlay in *WRC 4*'s Steam Properties if startup fails under DXVK.
- **`SHA_DATAMIX_MODIFIED` popup in main menu**: *WRC 4* displays a one-time dismissible notice in the main menu whenever `Data.mix` differs from stock. Dismiss the popup once in-game; car physics (`DATA\PHYSICS\*`) remain vanilla.

## Building from Source

Requires Windows with MSVC build tools, Rust `1.94` or newer (`edition = "2024"`), the 32-bit `i686-pc-windows-msvc` target (`rustup target add i686-pc-windows-msvc`), and Node.js with `npm` (CI uses Node `26`).

```powershell
# Install, type-check, test, and build the frontend bundle (frontend/dist)
Push-Location frontend
npm ci
npm run lint
npm test
npm run build
Pop-Location

# Check formatting and build the 32-bit version.dll proxy (required before embed-asi)
cargo fmt --check
cargo clippy -p wrc4-asi --target i686-pc-windows-msvc --all-targets --locked -- -D warnings
cargo test -p wrc4-asi --target i686-pc-windows-msvc --locked
cargo build --release --locked -p wrc4-asi --target i686-pc-windows-msvc

# Run workspace and embed-asi checks
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo clippy --release -p wrc4-launcher --all-targets --locked --features tauri/custom-protocol,embed-asi -- -D warnings
cargo test --workspace --locked
cargo test -p wrc4-launcher --locked --features embed-asi

# Build release executable with embedded 32-bit version.dll proxy
cargo build --release --locked -p wrc4-launcher --bins --features tauri/custom-protocol,embed-asi
```

The release executable is written to `target\release\wrc4-launcher.exe`. For frontend development, run `npm run dev` inside `frontend/` (Vite dev server at `http://127.0.0.1:5173`).

## Architecture & Technical Details

See [TECHNICAL.md](TECHNICAL.md) for the IPC contract, Win32/COM architecture, RAII guards, cryptographic verification rules, and CI/release workflow details.

## License & Third-Party Notices

- Project license: [MIT](LICENSE)
- Third-party dependency notices (including MPL-2.0 source-availability notices for transitive crates): [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)
