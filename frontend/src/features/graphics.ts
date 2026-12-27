import {
  findMatchingGpuIndex,
  getRendererUiState,
  hasAnyBusyOperation,
  isEnvFailed,
  validateDxvkValues,
  type DxvkValidationResult,
} from "../core/domain.ts";
import { normalizeError } from "../core/errors.ts";
import {
  formatActiveWrapper,
  formatConflictCurrentWrapper,
  formatGpuOptionLabel,
} from "../core/format.ts";
import { getDom } from "../dom/cache.ts";
import {
  buildBannerElement,
  el,
  openConfirmDialog,
  renderNoticeSlot,
  resolvePlayRendererFocus,
  restoreFocusIfLost,
  revealNoticeSlot,
  setButtonText,
  setPill,
  setSelectValueWithFallback,
  type FocusTarget,
} from "../dom/helpers.ts";
import { api } from "../ipc/client.ts";
import { applyGraphicsProbeResult, emitChange, state } from "../state/store.ts";
import { switchView } from "../views/shell.ts";
import { setGraphicsErrorNotice } from "./probes.ts";
import type { DxvkHudPreset, LauncherOpenTarget, SelectedGpu } from "../ipc/types.ts";

function isDxvkHudPreset(value: string): value is DxvkHudPreset {
  return value === "Off" || value === "FpsGpu" || value === "Full";
}

export function syncGraphicsPreferencesControls(): void {
  const dom = getDom();
  const gfx = state.graphics;
  const gpus = gfx && Array.isArray(gfx.gpus) ? gfx.gpus : [];
  const selectedGpu = gfx && gfx.selectedGpu ? gfx.selectedGpu : null;
  const showGpuField = Boolean(gfx) && (gpus.length > 1 || selectedGpu !== null);

  dom.dxvkGpuField.hidden = !showGpuField;

  const options: HTMLOptionElement[] = [];
  const autoOpt = el("option", null, "Auto (recommended)");
  autoOpt.value = "";
  options.push(autoOpt);

  let matchedIndex = -1;
  if (showGpuField) {
    matchedIndex = findMatchingGpuIndex(gpus, selectedGpu);
    gpus.forEach((gpu, index) => {
      const opt = el("option", null, formatGpuOptionLabel(gpu));
      opt.value = String(index);
      options.push(opt);
    });
    if (selectedGpu !== null && matchedIndex === -1) {
      const missingOpt = el(
        "option",
        null,
        selectedGpu.deviceName + " (Unavailable - reset to Auto)"
      );
      missingOpt.value = "__unavailable__";
      options.push(missingOpt);
    }
  }

  dom.dxvkPreferredGpu.replaceChildren(...options);
  if (!showGpuField || selectedGpu === null) {
    dom.dxvkPreferredGpu.value = "";
  } else if (matchedIndex !== -1) {
    dom.dxvkPreferredGpu.value = String(matchedIndex);
  } else {
    dom.dxvkPreferredGpu.value = "__unavailable__";
  }

  dom.dxvkHud.value = gfx && gfx.dxvkHud ? gfx.dxvkHud : "Off";
}

export function syncDxvkFormFromDraft(): void {
  const dom = getDom();
  const d = state.dxvkDraft;
  dom.dxvkMaxFps.value = Number.isSafeInteger(d.maxFrameRate) ? String(d.maxFrameRate) : "";
  dom.dxvkPresentInterval.value = String(d.presentInterval);
  dom.dxvkGpl.value = String(d.enableGraphicsPipelineLibrary);
  setSelectValueWithFallback(
    dom.dxvkSamplerAnisotropy,
    d.samplerAnisotropy !== undefined && d.samplerAnisotropy !== null ? d.samplerAnisotropy : -1,
    (v) => "Custom (" + v + ")"
  );
  dom.dxvkDpiAware.checked = Boolean(d.dpiAware);
  dom.dxvkAllowFse.checked = Boolean(d.allowFse);

  for (const radio of dom.dxvkVersionRadios) {
    radio.checked = radio.value === state.selectedDxvkVersion;
  }
}

export function renderDxvkFpsAdvisory(): void {
  const dom = getDom();
  const fps = Number(state.dxvkDraft.maxFrameRate);
  if (Number.isInteger(fps) && (fps === 0 || fps > 60)) {
    dom.dxvkFpsAdvisory.hidden = false;
    dom.dxvkFpsAdvisory.replaceChildren(
      buildBannerElement({
        tone: "warn",
        title: "Frame rate advisory",
        text: "WRC 4 audio, physics, and menus are tuned for 60 FPS. Uncapped (0) or values above 60 FPS can cause audio cut-outs, timing, or physics quirks.",
      })
    );
  } else {
    dom.dxvkFpsAdvisory.hidden = true;
    dom.dxvkFpsAdvisory.replaceChildren();
  }
}

export function renderGraphicsView(): void {
  const dom = getDom();
  const hasGameDir = Boolean(state.env && state.env.gameDir);
  const envFailed = isEnvFailed(state);
  const gfx = state.graphics;
  const rState = getRendererUiState(gfx, state.selectedDxvkVersion);

  renderNoticeSlot(dom.graphicsNoticeSlot, state.notices.graphics);

  if (gfx && gfx.steamOverlayWarning) {
    dom.graphicsOverlayWarning.hidden = false;
    dom.graphicsOverlayWarning.replaceChildren(
      buildBannerElement({
        tone: "warn",
        title: "Steam Overlay advisory",
        text: "DXVK is active. Disable Steam Overlay in WRC 4 Properties on Steam if game startup produces a black screen or crash.",
      })
    );
  } else {
    dom.graphicsOverlayWarning.hidden = true;
    dom.graphicsOverlayWarning.replaceChildren();
  }

  if (envFailed) {
    setPill(dom.gfxVulkanBadge, "Unavailable", "err");
    dom.gfxGpuName.textContent = "Unavailable (environment detection failed)";
    dom.gfxVulkanVersion.textContent = "Unavailable";
    dom.gfxRecommendedDxvk.textContent = "Unavailable";
    setPill(dom.gfxActiveWrapper, "Unavailable", "err");
    dom.btnRemoveWrapper.hidden = true;
    dom.gfxVulkanAdvisory.hidden = true;
  } else if (!hasGameDir) {
    setPill(dom.gfxVulkanBadge, "Needs game folder", "muted");
    dom.gfxGpuName.textContent = "Select the WRC 4 folder first";
    dom.gfxVulkanVersion.textContent = "Not probed";
    dom.gfxRecommendedDxvk.textContent = "None";
    setPill(dom.gfxActiveWrapper, "Unavailable", "muted");
    dom.btnRemoveWrapper.hidden = true;
    dom.gfxVulkanAdvisory.hidden = true;
  } else if (!gfx) {
    if (state.errors.graphics) {
      setPill(dom.gfxVulkanBadge, "Probe failed", "err");
      dom.gfxGpuName.textContent = "Unavailable";
      dom.gfxVulkanVersion.textContent = "Unavailable";
      dom.gfxRecommendedDxvk.textContent = "Unavailable";
      setPill(dom.gfxActiveWrapper, "Unavailable", "err");
    } else {
      setPill(dom.gfxVulkanBadge, "Probing...", "info");
      dom.gfxGpuName.textContent = "Probing...";
      dom.gfxVulkanVersion.textContent = "Probing...";
      dom.gfxRecommendedDxvk.textContent = "Pending";
      setPill(dom.gfxActiveWrapper, "Pending", "info");
    }
    dom.btnRemoveWrapper.hidden = true;
    dom.gfxVulkanAdvisory.hidden = true;
  } else {
    setPill(dom.gfxVulkanBadge, rState.vulkanLabel, rState.vulkanTone);
    dom.gfxGpuName.textContent = gfx.gpuName || "Not detected";
    dom.gfxVulkanVersion.textContent = gfx.vulkanApiVersion || "Not detected";
    dom.gfxRecommendedDxvk.textContent =
      gfx.recommendedDxvk === "V3_2"
        ? "DXVK v3.2 (Vulkan 1.4+)"
        : gfx.recommendedDxvk === "V2_7_1"
          ? "DXVK v2.7.1 (Vulkan 1.3)"
          : "None (use dgVoodoo2 or Native DX9)";

    const wrapperTone =
      gfx.activeWrapper === "None"
        ? "muted"
        : gfx.activeWrapper === "UnknownExternalD3d9"
          ? "warn"
          : "ok";
    setPill(dom.gfxActiveWrapper, formatActiveWrapper(gfx.activeWrapper), wrapperTone);
    dom.btnRemoveWrapper.hidden = gfx.activeWrapper === "None";

    if (!rState.vulkanReady) {
      dom.gfxVulkanAdvisory.hidden = false;
      dom.gfxVulkanAdvisory.replaceChildren(
        buildBannerElement({
          tone: "info",
          title: rState.vulkanLabel,
          text: "Use dgVoodoo2 local x86 import below or keep Native DX9 instead of DXVK.",
        })
      );
    } else {
      dom.gfxVulkanAdvisory.hidden = true;
      dom.gfxVulkanAdvisory.replaceChildren();
    }
  }

  dom.dgVoodooDllPath.textContent = state.dgVoodooDllPath || "No file selected";
  dom.dgVoodooConfPath.textContent = state.dgVoodooConfPath || "None";
  dom.btnClearDgVoodooConf.hidden = !state.dgVoodooConfPath;

  const busyAnyGfx = !hasGameDir || hasAnyBusyOperation(state);
  syncGraphicsPreferencesControls();

  dom.btnRemoveWrapper.disabled = busyAnyGfx;
  setButtonText(dom.btnRemoveWrapper, state.busy.wrapperRemove ? "Removing..." : "Remove wrapper");

  for (const radio of dom.dxvkVersionRadios) {
    if (radio.value === "V3_2") {
      radio.disabled = busyAnyGfx || !gfx || !rState.supportsV32;
    } else {
      radio.disabled = busyAnyGfx || !gfx || !rState.supportsV271;
    }
  }

  dom.dxvkV32Hint.textContent =
    gfx && !rState.supportsV32
      ? rState.vulkanReady
        ? "Requires Vulkan 1.4+ (detected " + (gfx.vulkanApiVersion || "1.3") + ")."
        : rState.vulkanLabel + "."
      : "Requires Vulkan 1.4+ driver support.";
  dom.dxvkV271Hint.textContent =
    gfx && !rState.supportsV271 ? rState.vulkanLabel + "." : "Compatible with Vulkan 1.3 drivers.";

  if (gfx && !rState.canInstallDxvk) {
    dom.dxvkGateStrip.hidden = false;
    dom.dxvkGateStrip.textContent = rState.dxvkInstallDisabledReason;
  } else {
    dom.dxvkGateStrip.hidden = true;
    dom.dxvkGateStrip.textContent = "";
  }

  const dxvkConfDisabled = busyAnyGfx || !rState.canEditDxvkConf;
  dom.dxvkPreferredGpu.disabled = busyAnyGfx;
  dom.dxvkMaxFps.disabled = dxvkConfDisabled;
  dom.dxvkPresentInterval.disabled = dxvkConfDisabled;
  dom.dxvkGpl.disabled = dxvkConfDisabled;
  dom.dxvkHud.disabled = busyAnyGfx;
  dom.dxvkSamplerAnisotropy.disabled = dxvkConfDisabled;
  dom.dxvkDpiAware.disabled = dxvkConfDisabled;
  dom.dxvkAllowFse.disabled = dxvkConfDisabled;
  renderDxvkFpsAdvisory();

  dom.btnInstallDxvk.disabled = busyAnyGfx || !rState.canInstallDxvk;
  dom.btnInstallDxvk.classList.toggle("btn-primary", !rState.dxvkInstalled);
  dom.btnInstallDxvk.classList.toggle("btn-secondary", rState.dxvkInstalled);
  setButtonText(
    dom.btnInstallDxvk,
    state.busy.dxvkInstall ? "Downloading and verifying SHA-256..." : rState.dxvkButtonLabel
  );

  dom.btnSaveDxvkConf.disabled = dxvkConfDisabled;
  dom.btnSaveDxvkConf.classList.toggle("btn-primary", rState.dxvkInstalled);
  dom.btnSaveDxvkConf.classList.toggle("btn-secondary", !rState.dxvkInstalled);
  setButtonText(dom.btnSaveDxvkConf, state.busy.dxvkConfSave ? "Saving..." : "Save dxvk.conf");

  dom.btnPickDgVoodooDll.disabled = busyAnyGfx;
  dom.btnPickDgVoodooConf.disabled = busyAnyGfx;
  dom.btnClearDgVoodooConf.disabled = busyAnyGfx;
  dom.btnImportDgVoodoo.disabled = busyAnyGfx;
  setButtonText(
    dom.btnImportDgVoodoo,
    state.busy.dgVoodooImport ? "Importing..." : "Import dgVoodoo2"
  );
}

export function readAndValidateDxvkSettings(): DxvkValidationResult {
  const dom = getDom();
  return validateDxvkValues({
    maxFrameRate: dom.dxvkMaxFps.value,
    presentInterval: dom.dxvkPresentInterval.value,
    enableGraphicsPipelineLibrary: dom.dxvkGpl.value,
    samplerAnisotropy: dom.dxvkSamplerAnisotropy.value,
    dpiAware: dom.dxvkDpiAware.checked,
    allowFse: dom.dxvkAllowFse.checked,
  });
}

export async function handleInstallDxvk(): Promise<void> {
  if (hasAnyBusyOperation(state) || !state.env || !state.env.gameDir) {
    return;
  }

  const dom = getDom();
  const rState = getRendererUiState(state.graphics, state.selectedDxvkVersion);
  if (!rState.canInstallDxvk) {
    state.notices.graphics = {
      tone: "warn",
      title: "DXVK install unavailable",
      text: rState.dxvkInstallDisabledReason || "Vulkan 1.3+ is required for DXVK.",
      detail: null,
    };
    emitChange();
    if (state.activeView === "video") {
      revealNoticeSlot(dom.graphicsNoticeSlot);
    }
    return;
  }

  const validation = readAndValidateDxvkSettings();
  if (!validation.ok) {
    state.notices.graphics = {
      tone: "err",
      title: "Check dxvk.conf values",
      text: validation.error,
      detail: null,
    };
    if (state.activeView !== "video") {
      switchView("video", { focusView: true, sectionId: "video-renderer-section" });
    }
    renderGraphicsView();
    revealNoticeSlot(dom.graphicsNoticeSlot);
    return;
  }

  const triggerEl = document.activeElement instanceof HTMLElement ? document.activeElement : null;
  const fromPlayStrip = Boolean(triggerEl && dom.playRendererStrip.contains(triggerEl));
  const returnFocusTarget: FocusTarget = fromPlayStrip
    ? () => resolvePlayRendererFocus(triggerEl)
    : triggerEl;
  state.dxvkDraft = structuredClone(validation.settings);
  const version = state.selectedDxvkVersion;
  const incomingLabel = version === "V3_2" ? "DXVK v3.2" : "DXVK v2.7.1";

  state.busy.dxvkInstall = true;
  state.notices.graphics = null;
  emitChange();

  try {
    let status;
    try {
      status = await api.installDxvk(version, state.dxvkDraft, false);
    } catch (firstErr) {
      const err = normalizeError(firstErr);
      if (err.code !== "WRAPPER_CONFLICT") {
        throw err;
      }
      const currentLabel = formatConflictCurrentWrapper(
        state.graphics && state.graphics.activeWrapper
      );
      const confirmed = await openConfirmDialog({
        title: "Replace existing d3d9.dll?",
        description:
          "Current wrapper: " +
          currentLabel +
          "\nIncoming wrapper: " +
          incomingLabel +
          "\n\nReplacing overwrites d3d9.dll in the WRC 4 folder.",
        confirmLabel: "Replace existing d3d9.dll",
        cancelLabel: "Keep current",
        danger: true,
        returnFocusTo: returnFocusTarget,
      });
      if (!confirmed) {
        state.notices.graphics = {
          tone: "info",
          title: "DXVK install cancelled",
          text: "Existing d3d9.dll was kept unchanged.",
          detail: null,
        };
        return;
      }
      status = await api.installDxvk(version, state.dxvkDraft, true);
    }

    applyGraphicsProbeResult(status);
    syncDxvkFormFromDraft();
    state.errors.graphics = null;
    state.notices.graphics = {
      tone: "ok",
      title: incomingLabel + " installed",
      text: "Downloaded, SHA-256 verified, and deployed d3d9.dll + dxvk.conf.",
      detail: null,
    };
  } catch (rawErr) {
    setGraphicsErrorNotice(normalizeError(rawErr), "DXVK installation failed");
    if (state.activeView !== "video") {
      switchView("video", { focusView: true, sectionId: "video-renderer-section" });
    }
    revealNoticeSlot(dom.graphicsNoticeSlot);
  } finally {
    state.busy.dxvkInstall = false;
    emitChange();
    restoreFocusIfLost(returnFocusTarget);
  }
}

export async function handleSaveDxvkConf(): Promise<void> {
  if (hasAnyBusyOperation(state) || !state.env || !state.env.gameDir) {
    return;
  }

  const dom = getDom();
  const rState = getRendererUiState(state.graphics, state.selectedDxvkVersion);
  if (!rState.canEditDxvkConf) {
    state.notices.graphics = {
      tone: "warn",
      title: "DXVK unavailable",
      text:
        rState.fpsCapDisabledReason ||
        "Vulkan 1.3+ or installed DXVK is required to save dxvk.conf.",
      detail: null,
    };
    emitChange();
    return;
  }

  const validation = readAndValidateDxvkSettings();
  if (!validation.ok) {
    state.notices.graphics = {
      tone: "err",
      title: "Check dxvk.conf values",
      text: validation.error,
      detail: null,
    };
    if (state.activeView !== "video") {
      switchView("video", { focusView: true, sectionId: "video-renderer-section" });
    }
    renderGraphicsView();
    revealNoticeSlot(dom.graphicsNoticeSlot);
    return;
  }

  state.dxvkDraft = structuredClone(validation.settings);
  state.busy.dxvkConfSave = true;
  emitChange();

  try {
    await api.saveDxvkConfig(state.dxvkDraft);
    if (state.graphics) {
      state.graphics.dxvkConfig = structuredClone(state.dxvkDraft);
    }
    state.notices.graphics = {
      tone: "ok",
      title: "dxvk.conf saved",
      text: "Updated dxvk.conf settings in the WRC 4 folder.",
      detail: null,
    };
  } catch (rawErr) {
    setGraphicsErrorNotice(normalizeError(rawErr), "Could not save dxvk.conf");
    if (state.activeView !== "video") {
      switchView("video", { focusView: true, sectionId: "video-renderer-section" });
    }
    revealNoticeSlot(dom.graphicsNoticeSlot);
  } finally {
    state.busy.dxvkConfSave = false;
    emitChange();
  }
}

export async function handleSaveGraphicsPreferences(triggerEl?: FocusTarget): Promise<void> {
  if (hasAnyBusyOperation(state) || !state.graphics) {
    return;
  }

  const dom = getDom();
  const gpuValue = dom.dxvkPreferredGpu.value;
  let nextSelectedGpu: SelectedGpu | null = null;
  if (gpuValue === "__unavailable__") {
    nextSelectedGpu = state.graphics.selectedGpu || null;
  } else if (gpuValue !== "") {
    const idx = Number(gpuValue);
    const gpus = Array.isArray(state.graphics.gpus) ? state.graphics.gpus : [];
    const chosen = Number.isInteger(idx) && idx >= 0 && idx < gpus.length ? gpus[idx] : null;
    if (chosen) {
      nextSelectedGpu = {
        deviceName: chosen.deviceName,
        deviceUuid: chosen.deviceUuid || null,
      };
    }
  }

  const nextDxvkHud: DxvkHudPreset = isDxvkHudPreset(dom.dxvkHud.value) ? dom.dxvkHud.value : "Off";
  let shouldRevealNotice = false;

  state.busy.graphicsPrefs = true;
  emitChange();

  try {
    await api.setGraphicsPreferences(nextSelectedGpu, nextDxvkHud);
    if (state.graphics) {
      state.graphics.selectedGpu = nextSelectedGpu;
      state.graphics.dxvkHud = nextDxvkHud;
    }
    state.notices.graphics = {
      tone: "ok",
      title: "Graphics preferences saved",
      text: "Updated preferred GPU and DXVK HUD settings.",
      detail: null,
    };
  } catch (rawErr) {
    setGraphicsErrorNotice(normalizeError(rawErr), "Could not save graphics preferences");
    shouldRevealNotice = true;
  } finally {
    state.busy.graphicsPrefs = false;
    emitChange();
    if (shouldRevealNotice) {
      if (state.activeView !== "video") {
        switchView("video", { focusView: true, sectionId: "video-renderer-section" });
      }
      revealNoticeSlot(dom.graphicsNoticeSlot);
    }
    restoreFocusIfLost(triggerEl);
  }
}

export async function handleOpenLauncherTarget(
  target: LauncherOpenTarget,
  triggerEl?: FocusTarget
): Promise<void> {
  if (hasAnyBusyOperation(state)) {
    return;
  }

  const dom = getDom();
  let revealSlot: HTMLElement | null = null;
  state.busy.openTarget = true;
  emitChange();

  try {
    await api.openLauncherTarget(target);
  } catch (rawErr) {
    const err = normalizeError(rawErr);
    if (target === "GameDir") {
      state.notices.dir =
        err.code === "NOT_FOUND"
          ? {
              tone: "warn",
              title: "Game folder not found",
              text: err.message,
              detail: err.detail,
            }
          : {
              tone: "err",
              title: "Could not open game folder (" + err.code + ")",
              text: err.message,
              detail: err.detail,
            };
      if (state.activeView !== "system") {
        switchView("system", { focusView: true });
      }
      revealSlot = dom.preflightDirNotice;
    } else if (target === "ConfigDir") {
      state.notices.config =
        err.code === "NOT_FOUND"
          ? {
              tone: "info",
              title: "Config folder not created yet",
              text: "Milestone\\WRC4 does not exist yet. Save Config.ini or launch WRC 4 once to create it.",
              detail: err.detail,
            }
          : {
              tone: "err",
              title: "Could not open config folder (" + err.code + ")",
              text: err.message,
              detail: err.detail,
            };
      if (state.activeView !== "video") {
        switchView("video", { focusView: true, sectionId: "video-config-section" });
      }
      revealSlot = dom.configNoticeSlot;
    } else if (target === "DxvkLog") {
      state.notices.graphics =
        err.code === "NOT_FOUND"
          ? {
              tone: "info",
              title: "DXVK log not found yet",
              text: "WRC4_d3d9.log does not exist yet. Install DXVK and launch WRC 4 once to generate it.",
              detail: err.detail,
            }
          : {
              tone: "err",
              title: "Could not open DXVK log (" + err.code + ")",
              text: err.message,
              detail: err.detail,
            };
      if (state.activeView !== "video") {
        switchView("video", { focusView: true, sectionId: "video-renderer-section" });
      }
      revealSlot = dom.graphicsNoticeSlot;
    }
  } finally {
    state.busy.openTarget = false;
    emitChange();
    if (revealSlot) {
      revealNoticeSlot(revealSlot);
    }
    restoreFocusIfLost(triggerEl);
  }
}

export async function handlePickDgVoodooDll(): Promise<void> {
  if (hasAnyBusyOperation(state)) {
    return;
  }
  const dom = getDom();
  state.busy.filePicker = true;
  emitChange();
  try {
    const picked = await api.openDialog({
      title: "Select 32-bit dgVoodoo2 d3d9.dll",
      directory: false,
      multiple: false,
      filters: [{ name: "Direct3D 9 DLL", extensions: ["dll"] }],
    });
    if (picked !== null) {
      state.dgVoodooDllPath = picked;
    }
  } catch (rawErr) {
    const err = normalizeError(rawErr);
    state.notices.graphics = {
      tone: "err",
      title: "File picker error (" + err.code + ")",
      text: err.message,
      detail: err.detail,
    };
    revealNoticeSlot(dom.graphicsNoticeSlot);
  } finally {
    state.busy.filePicker = false;
    emitChange();
  }
}

export async function handlePickDgVoodooConf(): Promise<void> {
  if (hasAnyBusyOperation(state)) {
    return;
  }
  const dom = getDom();
  state.busy.filePicker = true;
  emitChange();
  try {
    const picked = await api.openDialog({
      title: "Select optional dgVoodoo.conf",
      directory: false,
      multiple: false,
      filters: [{ name: "dgVoodoo Configuration", extensions: ["conf"] }],
    });
    if (picked !== null) {
      state.dgVoodooConfPath = picked;
    }
  } catch (rawErr) {
    const err = normalizeError(rawErr);
    state.notices.graphics = {
      tone: "err",
      title: "File picker error (" + err.code + ")",
      text: err.message,
      detail: err.detail,
    };
    revealNoticeSlot(dom.graphicsNoticeSlot);
  } finally {
    state.busy.filePicker = false;
    emitChange();
  }
}

export async function handleImportDgVoodoo2(): Promise<void> {
  if (hasAnyBusyOperation(state) || !state.env || !state.env.gameDir) {
    return;
  }
  const dom = getDom();
  if (!state.dgVoodooDllPath) {
    state.notices.graphics = {
      tone: "err",
      title: "32-bit d3d9.dll required",
      text: "Select the 32-bit (x86) d3d9.dll from dgVoodoo2 before importing.",
      detail: null,
    };
    if (state.activeView !== "video") {
      switchView("video", { focusView: true, sectionId: "video-renderer-section" });
    }
    renderGraphicsView();
    revealNoticeSlot(dom.graphicsNoticeSlot);
    return;
  }

  const triggerEl = document.activeElement instanceof HTMLElement ? document.activeElement : null;
  state.busy.dgVoodooImport = true;
  state.notices.graphics = null;
  emitChange();

  try {
    let status;
    try {
      status = await api.importDgVoodoo2(
        state.dgVoodooDllPath,
        state.dgVoodooConfPath || null,
        false
      );
    } catch (firstErr) {
      const err = normalizeError(firstErr);
      if (err.code !== "WRAPPER_CONFLICT") {
        throw err;
      }
      const currentLabel = formatConflictCurrentWrapper(
        state.graphics && state.graphics.activeWrapper
      );
      const confirmed = await openConfirmDialog({
        title: "Replace existing d3d9.dll?",
        description:
          "Current wrapper: " +
          currentLabel +
          "\nIncoming wrapper: dgVoodoo2 (x86)\n\nReplacing overwrites d3d9.dll in the WRC 4 folder.",
        confirmLabel: "Replace existing d3d9.dll",
        cancelLabel: "Keep current",
        danger: true,
        returnFocusTo: triggerEl,
      });
      if (!confirmed) {
        state.notices.graphics = {
          tone: "info",
          title: "dgVoodoo2 import cancelled",
          text: "Existing d3d9.dll was kept unchanged.",
          detail: null,
        };
        return;
      }
      status = await api.importDgVoodoo2(
        state.dgVoodooDllPath,
        state.dgVoodooConfPath || null,
        true
      );
    }

    applyGraphicsProbeResult(status);
    syncDxvkFormFromDraft();
    state.errors.graphics = null;
    state.notices.graphics = {
      tone: "ok",
      title: "dgVoodoo2 imported",
      text: "Verified 32-bit x86 d3d9.dll and deployed wrapper to the WRC 4 folder.",
      detail: null,
    };
  } catch (rawErr) {
    const err = normalizeError(rawErr);
    if (err.code === "GAME_RUNNING") {
      setGraphicsErrorNotice(err, "dgVoodoo2 import failed");
    } else {
      const isArchError = /32-bit|x86|64-bit|i386|machine/i.test(
        err.message + " " + (err.detail || "")
      );
      state.notices.graphics = {
        tone: "err",
        title: "dgVoodoo2 import failed (" + err.code + ")",
        text: isArchError
          ? "Select the 32-bit (x86) d3d9.dll from dgVoodoo2; 64-bit DLLs are incompatible with WRC 4."
          : err.message,
        detail: err.detail || (isArchError ? err.message : null),
      };
    }
    if (state.activeView !== "video") {
      switchView("video", { focusView: true, sectionId: "video-renderer-section" });
    }
    revealNoticeSlot(dom.graphicsNoticeSlot);
  } finally {
    state.busy.dgVoodooImport = false;
    emitChange();
    restoreFocusIfLost(triggerEl);
  }
}

export async function handleRemoveWrapper(): Promise<void> {
  if (hasAnyBusyOperation(state) || !state.graphics || state.graphics.activeWrapper === "None") {
    return;
  }

  const dom = getDom();
  const triggerEl = document.activeElement instanceof HTMLElement ? document.activeElement : null;
  const fromPlayStrip = Boolean(triggerEl && dom.playRendererStrip.contains(triggerEl));
  const returnFocusTarget: FocusTarget = fromPlayStrip
    ? () => resolvePlayRendererFocus(triggerEl)
    : triggerEl;
  let confirmUnknown = state.graphics.activeWrapper === "UnknownExternalD3d9";
  if (confirmUnknown) {
    const confirmed = await openConfirmDialog({
      title: "Back up and remove unknown d3d9.dll?",
      description:
        "An unrecognized external d3d9.dll is present in the WRC 4 folder. Removing it will back up the file to _wrc4_launcher\\unknown_d3d9.dll.bak before deleting it.",
      confirmLabel: "Back up and remove",
      cancelLabel: "Cancel",
      danger: true,
      returnFocusTo: returnFocusTarget,
    });
    if (!confirmed) {
      return;
    }
  }

  state.busy.wrapperRemove = true;
  state.notices.graphics = null;
  emitChange();

  try {
    let status;
    try {
      status = await api.removeD3d9Wrapper(confirmUnknown);
    } catch (firstErr) {
      const err = normalizeError(firstErr);
      if (err.code !== "WRAPPER_CONFLICT" || confirmUnknown) {
        throw err;
      }
      const currentLabel = formatConflictCurrentWrapper(
        state.graphics && state.graphics.activeWrapper
      );
      const confirmed = await openConfirmDialog({
        title: "Back up and remove modified d3d9.dll?",
        description:
          "Current wrapper: " +
          currentLabel +
          "\nThe d3d9.dll on disk changed since the last probe. Removing it will back up the file to _wrc4_launcher\\unknown_d3d9.dll.bak before deleting it.",
        confirmLabel: "Back up and remove",
        cancelLabel: "Cancel",
        danger: true,
        returnFocusTo: returnFocusTarget,
      });
      if (!confirmed) {
        state.notices.graphics = {
          tone: "info",
          title: "Wrapper removal cancelled",
          text: "Existing d3d9.dll was kept unchanged.",
          detail: null,
        };
        return;
      }
      confirmUnknown = true;
      status = await api.removeD3d9Wrapper(true);
    }

    applyGraphicsProbeResult(status);
    syncDxvkFormFromDraft();
    state.errors.graphics = null;
    state.notices.graphics = {
      tone: "ok",
      title: "Wrapper removed",
      text: confirmUnknown
        ? "Backed up unrecognized d3d9.dll to _wrc4_launcher\\unknown_d3d9.dll.bak and restored Native DX9."
        : "Removed launcher-managed wrapper and restored Native DX9.",
      detail: null,
    };
  } catch (rawErr) {
    setGraphicsErrorNotice(normalizeError(rawErr), "Could not remove wrapper");
    if (state.activeView !== "video") {
      switchView("video", { focusView: true, sectionId: "video-renderer-section" });
    }
    revealNoticeSlot(dom.graphicsNoticeSlot);
  } finally {
    state.busy.wrapperRemove = false;
    emitChange();
    restoreFocusIfLost(returnFocusTarget);
  }
}
