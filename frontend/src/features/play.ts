import {
  getRendererUiState,
  hasAnyBusyOperation,
  isConfigDirty,
  isDxvkFpsDirty,
  isEnvFailed,
} from "../core/domain.ts";
import { countActiveGameTweaks } from "../core/format.ts";
import { getDom } from "../dom/cache.ts";
import {
  el,
  renderNoticeSlot,
  setButtonText,
  setPill,
  setSelectValueWithFallback,
} from "../dom/helpers.ts";
import { state } from "../state/store.ts";
import { navigateToVideoSection } from "../views/shell.ts";
import { handleInstallDxvk, handleRemoveWrapper } from "./graphics.ts";
import type { PlayRendererIntent } from "../ipc/types.ts";

export function renderPlayView(): void {
  const dom = getDom();
  const env = state.env;
  const hasGameDir = Boolean(env && env.gameDir);
  const envFailed = isEnvFailed(state);
  const anyBusy = hasAnyBusyOperation(state);
  const rState = getRendererUiState(state.graphics, state.selectedDxvkVersion);

  if (envFailed) {
    setPill(dom.playRendererPill, "Unavailable", "err");
  } else if (!hasGameDir) {
    setPill(dom.playRendererPill, "Needs folder", "muted");
  } else if (!state.graphics) {
    setPill(
      dom.playRendererPill,
      state.errors.graphics ? "Probe failed" : "Probing...",
      state.errors.graphics ? "err" : "info"
    );
  } else if (rState.activeKind === "dxvk") {
    setPill(dom.playRendererPill, rState.activeLabel + " active", "ok");
  } else if (rState.activeKind === "dgvoodoo") {
    setPill(dom.playRendererPill, "dgVoodoo2 active", "ok");
  } else if (rState.isUnknownExternal) {
    setPill(dom.playRendererPill, "Unknown d3d9.dll", "amber");
  } else {
    setPill(dom.playRendererPill, "Native DX9", "muted");
  }

  const intent = state.playRendererIntent;
  dom.playSegDxvk.classList.toggle("is-active", rState.activeKind === "dxvk");
  dom.playSegDxvk.classList.toggle("is-intent", intent === "dxvk" && rState.activeKind !== "dxvk");
  dom.playSegDxvk.setAttribute("aria-pressed", String(rState.activeKind === "dxvk"));
  dom.playSegDxvk.disabled = anyBusy || !hasGameDir || !state.graphics || !rState.vulkanReady;
  dom.playSegDxvk.title = state.graphics && !rState.vulkanReady ? rState.vulkanLabel : "";

  dom.playSegNative.classList.toggle("is-active", rState.activeKind === "native");
  dom.playSegNative.classList.toggle(
    "is-intent",
    intent === "native" && rState.activeKind !== "native"
  );
  dom.playSegNative.setAttribute("aria-pressed", String(rState.activeKind === "native"));
  dom.playSegNative.disabled = anyBusy || !hasGameDir || !state.graphics;

  dom.playSegDgVoodoo.classList.toggle("is-active", rState.activeKind === "dgvoodoo");
  dom.playSegDgVoodoo.classList.toggle(
    "is-intent",
    intent === "dgvoodoo" && rState.activeKind !== "dgvoodoo"
  );
  dom.playSegDgVoodoo.setAttribute("aria-pressed", String(rState.activeKind === "dgvoodoo"));
  dom.playSegDgVoodoo.disabled = anyBusy || !hasGameDir || !state.graphics;

  const strip = dom.playRendererStrip;
  let expandedIntent: PlayRendererIntent | null = null;
  if (!hasGameDir || envFailed || !state.graphics) {
    strip.hidden = true;
    strip.replaceChildren();
  } else if (intent === "dxvk" && !rState.dxvkInstalled) {
    expandedIntent = "dxvk";
    strip.hidden = false;
    strip.className = "setup-strip";
    const text = el(
      "span",
      "setup-strip-text",
      rState.canInstallDxvk
        ? "DXVK is not installed yet. Download & verify " +
            (state.selectedDxvkVersion === "V3_2" ? "DXVK v3.2" : "DXVK v2.7.1") +
            " to enable dxvk.conf controls."
        : rState.dxvkInstallDisabledReason
    );
    const nodes: HTMLElement[] = [text];
    if (rState.canInstallDxvk) {
      const btn = el(
        "button",
        "btn btn-primary",
        state.busy.dxvkInstall ? "Installing..." : "Download & Install"
      );
      btn.type = "button";
      btn.disabled = anyBusy;
      btn.addEventListener("click", () => {
        void handleInstallDxvk();
      });
      nodes.push(btn);
    }
    strip.replaceChildren(...nodes);
  } else if (intent === "native" && rState.activeKind !== "native") {
    expandedIntent = "native";
    strip.hidden = false;
    strip.className = "setup-strip amber";
    const btn = el(
      "button",
      "btn btn-danger",
      state.busy.wrapperRemove ? "Removing..." : "Remove wrapper"
    );
    btn.type = "button";
    btn.disabled = anyBusy;
    btn.addEventListener("click", () => {
      void handleRemoveWrapper();
    });
    strip.replaceChildren(
      el("span", "setup-strip-text", "Switching to Native DX9 removes the active d3d9.dll wrapper."),
      btn
    );
  } else if (intent === "dgvoodoo" && rState.dgVoodooNeedsDll) {
    expandedIntent = "dgvoodoo";
    strip.hidden = false;
    strip.className = "setup-strip";
    const btn = el("button", "btn btn-secondary", "Import d3d9.dll…");
    btn.type = "button";
    btn.disabled = anyBusy;
    btn.addEventListener("click", () => {
      navigateToVideoSection("video-renderer-section", {
        focusEl: dom.btnPickDgVoodooDll,
      });
    });
    strip.replaceChildren(
      el("span", "setup-strip-text", "Import a local 32-bit (x86) d3d9.dll from dgVoodoo2."),
      btn
    );
  } else if (!rState.vulkanReady) {
    expandedIntent = intent;
    strip.hidden = false;
    strip.className = "setup-strip amber";
    const btn = el("button", "btn btn-secondary", "Open Video & Audio");
    btn.type = "button";
    btn.addEventListener("click", () => navigateToVideoSection("video-renderer-section"));
    strip.replaceChildren(
      el(
        "span",
        "setup-strip-text",
        rState.vulkanLabel + ". Use Native DX9 or import dgVoodoo2."
      ),
      btn
    );
  } else if (rState.isUnknownExternal) {
    expandedIntent = intent;
    strip.hidden = false;
    strip.className = "setup-strip amber";
    const btn = el("button", "btn btn-secondary", "Manage in Video & Audio");
    btn.type = "button";
    btn.addEventListener("click", () => navigateToVideoSection("video-renderer-section"));
    strip.replaceChildren(
      el(
        "span",
        "setup-strip-text",
        "An unrecognized external d3d9.dll is present in the game folder."
      ),
      btn
    );
  } else {
    strip.hidden = true;
    strip.replaceChildren();
  }

  dom.playSegDxvk.setAttribute("aria-expanded", String(!strip.hidden && expandedIntent === "dxvk"));
  dom.playSegNative.setAttribute(
    "aria-expanded",
    String(!strip.hidden && expandedIntent === "native")
  );
  dom.playSegDgVoodoo.setAttribute(
    "aria-expanded",
    String(!strip.hidden && expandedIntent === "dgvoodoo")
  );

  const fpsDisabled = anyBusy || !hasGameDir || !rState.canUseFpsCap;
  const draftFps = state.dxvkDraft.maxFrameRate;
  const fpsDraftInvalid = !Number.isSafeInteger(draftFps);
  dom.playFpsRow.classList.toggle("is-disabled", !rState.canUseFpsCap);
  dom.playFpsCap.disabled = fpsDisabled;
  setSelectValueWithFallback(dom.playFpsCap, fpsDraftInvalid ? "invalid" : draftFps, (v) =>
    v === "invalid"
      ? "Invalid (Video & Audio)"
      : v === "0"
        ? "Uncapped (0)"
        : v + " FPS (Custom)"
  );
  dom.playFpsHint.textContent = rState.canUseFpsCap
    ? fpsDraftInvalid
      ? "Invalid FPS value in Video & Audio (dxvk.conf). Enter 0 or 30–240."
      : "dxvk.conf (maxFrameRate)"
    : rState.fpsCapDisabledReason || "Requires active DXVK";

  const fpsDirty = rState.canUseFpsCap && isDxvkFpsDirty(state);
  dom.btnPlayApplyFps.hidden = !fpsDirty;
  dom.btnPlayApplyFps.disabled = anyBusy || !fpsDirty || fpsDraftInvalid;
  setButtonText(dom.btnPlayApplyFps, state.busy.dxvkConfSave ? "Applying..." : "Apply");

  if (rState.canUseFpsCap && Number.isInteger(draftFps) && (draftFps === 0 || draftFps > 60)) {
    dom.playFpsAdvisory.hidden = false;
    dom.playFpsAdvisory.textContent =
      "WRC 4 audio, physics, and menus are tuned for 60 FPS. Values above 60 or uncapped (0) may cause quirks.";
  } else {
    dom.playFpsAdvisory.hidden = true;
    dom.playFpsAdvisory.textContent = "";
  }

  if (!hasGameDir || !state.graphics) {
    dom.playRendererSummaryText.textContent = envFailed
      ? "Environment detection failed"
      : !hasGameDir
        ? "Select WRC 4 folder first"
        : state.errors.graphics
          ? "Graphics probe failed"
          : "Probing Vulkan and active d3d9.dll...";
  } else {
    dom.playRendererSummaryText.textContent =
      (state.graphics.gpuName || "GPU detected") + " · " + rState.vulkanLabel;
  }

  const d = state.configDraft;
  const resValue = d.width + "x" + d.height;
  setSelectValueWithFallback(
    dom.playResolution,
    resValue,
    () => d.width + " × " + d.height + " (Custom)"
  );
  setSelectValueWithFallback(dom.playRefreshRate, d.refreshRate, (v) => v + " Hz (Custom)");
  dom.playDisplayMode.value = d.windowed ? "windowed" : "fullscreen";
  dom.playLockConfig.checked = Boolean(state.configReadOnlyDraft);

  dom.playResolution.disabled = anyBusy || envFailed;
  dom.playRefreshRate.disabled = anyBusy || envFailed;
  dom.playDisplayMode.disabled = anyBusy || envFailed;
  dom.playLockConfig.disabled = anyBusy || envFailed;

  const cfgDirty = !envFailed && isConfigDirty(state);
  dom.playConfigDirtyPill.hidden = !cfgDirty;
  dom.btnPlaySaveConfig.hidden = !cfgDirty;
  dom.btnPlaySaveConfig.disabled = anyBusy || !cfgDirty;
  setButtonText(dom.btnPlaySaveConfig, state.busy.configSave ? "Saving..." : "Save");

  const asiBypassActive = Boolean(
    state.asi && state.asi.state === "InstalledManaged" && state.asi.skipStockDialog
  );
  if (state.configReadOnlyDraft || (env && env.configIsReadOnly)) {
    dom.playDisplayNotice.hidden = false;
    dom.playDisplayNotice.textContent = asiBypassActive
      ? "Config.ini is locked Read-Only; Stock Dialog Bypass prevents CANNOTSAVECONFIG."
      : "Config.ini is locked Read-Only. Enable Skip Stock Dialog to avoid CANNOTSAVECONFIG on launch.";
  } else if (env && env.steamCloudActive) {
    dom.playDisplayNotice.hidden = false;
    dom.playDisplayNotice.textContent =
      "Steam Cloud is active and may overwrite local Config.ini changes on launch or exit.";
  } else {
    dom.playDisplayNotice.hidden = true;
    dom.playDisplayNotice.textContent = "";
  }

  if (envFailed) {
    dom.playConfigStatusText.textContent = "Config.ini unavailable";
  } else if (env && !env.configExists && !state.config) {
    dom.playConfigStatusText.textContent = "Config.ini not created yet (defaults loaded)";
  } else if (state.errors.config) {
    dom.playConfigStatusText.textContent = "Config.ini read error (" + state.errors.config.code + ")";
  } else {
    dom.playConfigStatusText.textContent =
      "Config.ini · " + (state.configReadOnlyDraft ? "Read-Only" : "Writable");
  }

  if (envFailed) {
    dom.playModsCount.textContent = "Unavailable";
    dom.playModsSub.textContent = "Environment detection failed.";
  } else if (!hasGameDir) {
    dom.playModsCount.textContent = "";
    dom.playModsSub.textContent = "Select the WRC 4 folder to manage .MIX mods.";
  } else if (!state.staging) {
    dom.playModsCount.textContent = state.errors.staging ? "Error" : "…";
    dom.playModsSub.textContent = state.errors.staging
      ? "Could not load .MIX staging status."
      : "Loading .MIX targets...";
  } else {
    const staged = state.staging.entries.length;
    const total = state.staging.allowlistedTargets.length;
    dom.playModsCount.textContent = staged + " / " + total;
    dom.playModsSub.textContent =
      staged > 0
        ? staged +
          (staged === 1 ? " archive replaced" : " archives replaced") +
          " with vanilla backup"
        : "All allowlisted .MIX files are vanilla.";
  }

  if (envFailed) {
    dom.playTweaksCount.textContent = "Unavailable";
    dom.playTweaksSub.textContent = "Environment detection failed.";
  } else if (!hasGameDir) {
    dom.playTweaksCount.textContent = "";
    dom.playTweaksSub.textContent = "Select the WRC 4 folder to configure tweaks.";
  } else if (!state.gameTweaks) {
    dom.playTweaksCount.textContent = state.errors.gameTweaks ? "Error" : "…";
    dom.playTweaksSub.textContent = state.errors.gameTweaks
      ? "Could not load Data.mix tweaks status."
      : "Checking Data.mix state...";
  } else {
    const gt = state.gameTweaks;
    const isDrifted =
      gt.liveState === "DriftedResetToVanilla" || gt.liveState === "DriftedUnknownExternal";
    const activeCount = countActiveGameTweaks(gt.appliedTweaks);
    if (isDrifted) {
      dom.playTweaksCount.textContent = "Drifted";
      dom.playTweaksSub.textContent =
        "Live Data.mix differs from expected checksum. Review in Tweaks.";
    } else if (gt.hasActiveTweaks) {
      dom.playTweaksCount.textContent = activeCount + " active";
      dom.playTweaksSub.textContent =
        "Patched on " + (gt.baseSource === "StagedMod" ? "staged Data.mix mod." : "vanilla Data.mix.");
    } else if (gt.liveState === "StagedModOnly") {
      dom.playTweaksCount.textContent = "Mod only";
      dom.playTweaksSub.textContent = "Staged external Data.mix mod with no launcher tweaks.";
    } else {
      dom.playTweaksCount.textContent = "Vanilla";
      dom.playTweaksSub.textContent = "No launcher tweaks applied to Data.mix.";
    }
  }

  const fw = state.firewall;
  const fwEnabled = Boolean(fw && fw.state === "Enabled");
  dom.playFirewallToggle.checked = fwEnabled;
  dom.playFirewallToggle.disabled = anyBusy || !hasGameDir || envFailed;
  if (!fw) {
    dom.playFirewallSub.textContent = state.errors.firewall
      ? "Firewall probe failed. Manage in System."
      : "Checking Windows Firewall rule status...";
  } else if (fw.state === "Enabled") {
    dom.playFirewallSub.textContent = "Outbound WRC4.exe traffic blocked (Windows Firewall).";
  } else if (fw.state === "UnknownRequiresElevation") {
    dom.playFirewallSub.textContent = "Status unknown without elevation. Toggle to apply via UAC.";
  } else {
    dom.playFirewallSub.textContent = "Not blocked. Toggle to block outbound traffic (UAC).";
  }
  renderNoticeSlot(dom.playFirewallNotice, state.notices.firewall);

  const asi = state.asi;
  if (envFailed || !hasGameDir || !asi) {
    dom.btnPlayAsiSetup.hidden = false;
    dom.btnPlayAsiSetup.disabled = true;
    setButtonText(dom.btnPlayAsiSetup, "Set up…");
    dom.playAsiToggleWrap.hidden = true;
    dom.playAsiSub.textContent = envFailed
      ? "ASI proxy unavailable."
      : !hasGameDir
        ? "Requires game folder."
        : state.errors.asi
          ? state.errors.asi.message
          : "Checking version.dll status...";
  } else if (asi.state === "InstalledManaged") {
    dom.btnPlayAsiSetup.hidden = true;
    dom.playAsiToggleWrap.hidden = false;
    dom.playAsiToggle.checked = Boolean(asi.skipStockDialog);
    dom.playAsiToggle.disabled = anyBusy;
    dom.playAsiSub.textContent = asi.skipStockDialog
      ? "Managed version.dll active. Skips stock popup when launched here."
      : "Managed version.dll installed. Toggle on to skip stock setup popup.";
  } else if (asi.state === "UnknownExternalVersionDll") {
    dom.btnPlayAsiSetup.hidden = false;
    dom.btnPlayAsiSetup.disabled = anyBusy;
    setButtonText(dom.btnPlayAsiSetup, "Review");
    dom.playAsiToggleWrap.hidden = true;
    dom.playAsiSub.textContent = "Unrecognized version.dll detected in the game folder.";
  } else if (asi.state === "ManifestWithoutDll") {
    dom.btnPlayAsiSetup.hidden = false;
    dom.btnPlayAsiSetup.disabled = anyBusy;
    setButtonText(dom.btnPlayAsiSetup, "Review");
    dom.playAsiToggleWrap.hidden = true;
    dom.playAsiSub.textContent = "Manifest exists, but version.dll is missing from the game folder.";
  } else {
    dom.btnPlayAsiSetup.hidden = false;
    dom.btnPlayAsiSetup.disabled = anyBusy || !asi.embeddedAvailable;
    setButtonText(dom.btnPlayAsiSetup, asi.embeddedAvailable ? "Set up…" : "Unavailable");
    dom.playAsiToggleWrap.hidden = true;
    dom.playAsiSub.textContent = asi.embeddedAvailable
      ? "Optional embedded version.dll bypasses the setup popup."
      : "Embedded wrc4_asi.dll is not included in this build.";
  }
  renderNoticeSlot(dom.playAsiNotice, state.notices.asi);

  const snapStatus = state.saveSnapshots;
  if (!snapStatus) {
    dom.playSavesCount.textContent = state.errors.saveSnapshots ? "Error" : "…";
    dom.playSavesSub.textContent = state.errors.saveSnapshots
      ? state.errors.saveSnapshots.message
      : "Loading save snapshots...";
  } else {
    const count = Array.isArray(snapStatus.snapshots) ? snapStatus.snapshots.length : 0;
    dom.playSavesCount.textContent = count === 1 ? "1 snapshot" : count + " snapshots";
    dom.playSavesSub.textContent = snapStatus.steamCloudActive
      ? "Steam Cloud active. Snapshot before restoring."
      : snapStatus.liveFileCount +
        (snapStatus.liveFileCount === 1 ? " live save file" : " live save files");
  }
  dom.btnPlayBackupNow.disabled =
    anyBusy || envFailed || !snapStatus || snapStatus.liveFileCount === 0;
  setButtonText(dom.btnPlayBackupNow, state.busy.saveSnapshot ? "Working..." : "Backup now");
  renderNoticeSlot(dom.playSavesNotice, state.notices.saveSnapshots);
}
