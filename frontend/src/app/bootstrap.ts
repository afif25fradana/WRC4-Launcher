import {
  DEFAULT_DXVK_SETTINGS,
  DEFAULT_GAME_TWEAKS,
  DEFAULT_WRC4_CONFIG,
} from "../core/constants.ts";
import { hasAnyBusyOperation, isEnvFailed, parseDraftSafeInt } from "../core/domain.ts";
import { normalizeError } from "../core/errors.ts";
import { cacheDom, getDom } from "../dom/cache.ts";
import { api } from "../ipc/client.ts";
import {
  createEmptyErrors,
  createEmptyNotices,
  emitChange,
  state,
  subscribe,
} from "../state/store.ts";
import {
  isViewId,
  navigateToVideoSection,
  renderGlobalBanner,
  renderHeader,
  renderLaunchDock,
  renderNavBadges,
  setShellHandlers,
  setSystemSubTab,
  setVideoSubTab,
  switchView,
} from "../views/shell.ts";
import { hydrateProbes, registerFormSyncHooks } from "../features/probes.ts";
import {
  handleDiscardConfig,
  handleSaveConfig,
  renderConfigView,
  syncConfigFormFromDraft,
} from "../features/config.ts";
import {
  handleImportDgVoodoo2,
  handleInstallDxvk,
  handleOpenLauncherTarget,
  handlePickDgVoodooConf,
  handlePickDgVoodooDll,
  handleRemoveWrapper,
  handleSaveDxvkConf,
  handleSaveGraphicsPreferences,
  renderDxvkFpsAdvisory,
  renderGraphicsView,
  syncDxvkFormFromDraft,
} from "../features/graphics.ts";
import { renderStagingView } from "../features/mods.ts";
import {
  handleApplyGameTweaks,
  handleDiscardGameTweaks,
  handleResetGameTweaks,
  readGameTweaksFromForm,
  renderGameTweaksView,
  syncGameTweaksFormFromDraft,
} from "../features/tweaks.ts";
import {
  handleCreateSaveSnapshot,
  handleDeployAsi,
  handleFirewallToggle,
  handleLaunchWrc4,
  handlePostLaunchBehaviorChange,
  handleRemoveAsi,
  handleToggleAsiSkipDialog,
  renderSystemView,
} from "../features/system.ts";
import { renderPlayView } from "../features/play.ts";
import type {
  AffinityMode,
  DxvkVersionId,
  GraphicsPipelineLibraryMode,
  PlayRendererIntent,
  PostLaunchBehavior,
  StagingScope,
} from "../ipc/types.ts";

function isPlayRendererIntent(value: string | undefined): value is PlayRendererIntent {
  return value === "dxvk" || value === "native" || value === "dgvoodoo";
}

function isDxvkVersionId(value: string): value is DxvkVersionId {
  return value === "V3_2" || value === "V2_7_1";
}

function isGplMode(value: string): value is GraphicsPipelineLibraryMode {
  return value === "Auto" || value === "True" || value === "False";
}

function isStagingScope(value: string | undefined): value is StagingScope {
  return value === "all" || value === "staged" || value === "root" || value === "tracks";
}

function isAffinityMode(value: string): value is AffinityMode {
  return value === "Default" || value === "SoftPCores" || value === "HardPCoresCap";
}

function isPostLaunchBehavior(value: string): value is PostLaunchBehavior {
  return value === "KeepOpen" || value === "Minimize" || value === "Close";
}

export function renderAll(): void {
  const dom = getDom();
  renderHeader();
  renderGlobalBanner();
  renderLaunchDock();
  renderNavBadges();
  renderPlayView();
  renderConfigView();
  renderGraphicsView();
  renderStagingView();
  renderGameTweaksView();
  renderSystemView();
  dom.btnRefreshAll.disabled = hasAnyBusyOperation(state);
}

export async function initializeApp(): Promise<void> {
  if (hasAnyBusyOperation(state)) {
    return;
  }
  state.busy.init = true;
  state.env = null;
  state.config = null;
  state.configDraft = structuredClone(DEFAULT_WRC4_CONFIG);
  state.configReadOnlyDraft = false;
  state.lastConfigSave = null;
  state.graphics = null;
  state.dxvkDraft = structuredClone(DEFAULT_DXVK_SETTINGS);
  state.selectedDxvkVersion = "V2_7_1";
  state.playRendererIntent = null;
  state.firewall = null;
  state.asi = null;
  state.cpu = null;
  state.cpuError = null;
  state.postLaunchBehavior = "KeepOpen";
  state.saveSnapshots = null;
  state.staging = null;
  state.gameTweaks = null;
  state.gameTweaksDraft = structuredClone(DEFAULT_GAME_TWEAKS);
  state.launchResult = null;
  state.pendingRestoreTarget = null;
  state.errors = createEmptyErrors();
  state.notices = createEmptyNotices();
  syncConfigFormFromDraft();
  syncDxvkFormFromDraft();
  syncGameTweaksFormFromDraft();
  emitChange();

  try {
    try {
      state.env = await api.detectEnvironment();
    } catch (rawErr) {
      const err = normalizeError(rawErr);
      state.errors.env = err;
      state.notices.global = {
        tone: "err",
        title: "Environment detection failed (" + err.code + ")",
        text: err.message,
        detail: err.detail,
      };
      return;
    }

    state.postLaunchBehavior = state.env.postLaunchBehavior || "KeepOpen";
    state.configReadOnlyDraft = Boolean(state.env.configIsReadOnly);
    const hasGameDir = Boolean(state.env.gameDir);

    await hydrateProbes({
      hasGameDir,
      includeConfigAndCpu: true,
      includeSaveSnapshots: true,
      clearConfigNoticeOnSuccess: true,
      resetGameSlicesOnReject: true,
    });
  } finally {
    state.busy.init = false;
    emitChange();
  }
}

export async function handleBrowseGameDir(): Promise<void> {
  if (hasAnyBusyOperation(state)) {
    return;
  }
  state.busy.dirPick = true;
  state.notices.dir = null;
  emitChange();

  try {
    const selected = await api.openDialog({
      title: "Select WRC 4 installation folder",
      directory: true,
      multiple: false,
    });
    if (selected === null) {
      return;
    }

    const needsConfigAndCpuRecovery =
      !state.env || isEnvFailed(state) || !state.cpu || !state.config;

    state.env = await api.setManualGameDir(selected);
    state.graphics = null;
    state.dxvkDraft = structuredClone(DEFAULT_DXVK_SETTINGS);
    state.selectedDxvkVersion = "V2_7_1";
    state.playRendererIntent = null;
    syncDxvkFormFromDraft();
    state.firewall = null;
    state.asi = null;
    state.staging = null;
    state.gameTweaks = null;
    state.gameTweaksDraft = structuredClone(DEFAULT_GAME_TWEAKS);
    syncGameTweaksFormFromDraft();
    state.launchResult = null;
    state.errors = {
      env: null,
      config: state.errors.config,
      firewall: null,
      asi: null,
      graphics: null,
      staging: null,
      saveSnapshots: state.errors.saveSnapshots,
      gameTweaks: null,
    };
    state.pendingRestoreTarget = null;
    state.notices.dir = {
      tone: "ok",
      title: "Game folder pinned",
      text: "WRC 4 folder verified and saved.",
      detail: state.env.gameDir,
    };
    state.notices.global = null;
    state.notices.graphics = null;
    state.notices.firewall = null;
    state.notices.asi = null;
    state.notices.staging = null;
    state.notices.gameTweaks = null;
    state.notices.launch = null;

    if (needsConfigAndCpuRecovery) {
      state.errors.config = null;
      state.notices.config = null;
      state.cpuError = null;
      state.configReadOnlyDraft = Boolean(state.env.configIsReadOnly);
    }

    await hydrateProbes({
      hasGameDir: true,
      includeConfigAndCpu: needsConfigAndCpuRecovery,
      includeSaveSnapshots: false,
      clearConfigNoticeOnSuccess: false,
      resetGameSlicesOnReject: false,
    });
  } catch (rawErr) {
    const err = normalizeError(rawErr);
    if (err.code === "INVALID_GAME_DIR") {
      state.notices.dir = {
        tone: "err",
        title: "Invalid WRC 4 folder",
        text: "Selected folder must contain WRC4.exe and MIXFILES.LST on a local drive (network/UNC paths are not supported).",
        detail: err.detail || err.message,
      };
    } else {
      state.notices.dir = {
        tone: "err",
        title: "Could not set game folder (" + err.code + ")",
        text: err.message,
        detail: err.detail,
      };
    }
  } finally {
    state.busy.dirPick = false;
    emitChange();
  }
}

export function bindEvents(): void {
  const dom = getDom();

  for (const btn of dom.navButtons) {
    btn.addEventListener("click", () => {
      if (isViewId(btn.dataset.nav)) {
        switchView(btn.dataset.nav);
      }
    });
  }

  for (const tabBtn of dom.videoSubtabButtons) {
    tabBtn.addEventListener("click", () => {
      setVideoSubTab(tabBtn.dataset.videoSubtab === "config" ? "config" : "renderer");
    });
    tabBtn.addEventListener("keydown", (event) => {
      const idx = dom.videoSubtabButtons.indexOf(tabBtn);
      let nextIdx = -1;
      if (event.key === "ArrowRight") {
        nextIdx = (idx + 1) % dom.videoSubtabButtons.length;
      } else if (event.key === "ArrowLeft") {
        nextIdx = (idx - 1 + dom.videoSubtabButtons.length) % dom.videoSubtabButtons.length;
      } else if (event.key === "Home") {
        nextIdx = 0;
      } else if (event.key === "End") {
        nextIdx = dom.videoSubtabButtons.length - 1;
      }
      if (nextIdx !== -1) {
        const nextBtn = dom.videoSubtabButtons[nextIdx];
        if (nextBtn) {
          event.preventDefault();
          setVideoSubTab(nextBtn.dataset.videoSubtab === "config" ? "config" : "renderer");
          nextBtn.focus();
        }
      }
    });
  }

  for (const tabBtn of dom.systemSubtabButtons) {
    tabBtn.addEventListener("click", () => {
      setSystemSubTab(tabBtn.dataset.systemSubtab === "saves" ? "saves" : "env");
    });
    tabBtn.addEventListener("keydown", (event) => {
      const idx = dom.systemSubtabButtons.indexOf(tabBtn);
      let nextIdx = -1;
      if (event.key === "ArrowRight") {
        nextIdx = (idx + 1) % dom.systemSubtabButtons.length;
      } else if (event.key === "ArrowLeft") {
        nextIdx = (idx - 1 + dom.systemSubtabButtons.length) % dom.systemSubtabButtons.length;
      } else if (event.key === "Home") {
        nextIdx = 0;
      } else if (event.key === "End") {
        nextIdx = dom.systemSubtabButtons.length - 1;
      }
      if (nextIdx !== -1) {
        const nextBtn = dom.systemSubtabButtons[nextIdx];
        if (nextBtn) {
          event.preventDefault();
          setSystemSubTab(nextBtn.dataset.systemSubtab === "saves" ? "saves" : "env");
          nextBtn.focus();
        }
      }
    });
  }

  dom.btnRefreshAll.addEventListener("click", () => {
    void initializeApp();
  });
  dom.btnHeaderOpenGame.addEventListener("click", () => {
    void handleOpenLauncherTarget("GameDir", dom.btnHeaderOpenGame);
  });
  dom.btnHeaderOpenConfig.addEventListener("click", () => {
    void handleOpenLauncherTarget("ConfigDir", dom.btnHeaderOpenConfig);
  });
  dom.btnHeaderOpenDxvkLog.addEventListener("click", () => {
    void handleOpenLauncherTarget("DxvkLog", dom.btnHeaderOpenDxvkLog);
  });
  dom.btnLaunchWrc4.addEventListener("click", () => {
    void handleLaunchWrc4();
  });
  dom.btnTopbarLaunchWrc4.addEventListener("click", () => {
    void handleLaunchWrc4();
  });

  for (const btn of dom.playRendererButtons) {
    btn.addEventListener("click", () => {
      const targetIntent = btn.dataset.rendererIntent;
      if (!isPlayRendererIntent(targetIntent)) {
        return;
      }
      const isSameAsActive =
        (targetIntent === "dxvk" && state.graphics?.activeWrapper !== undefined && typeof state.graphics.activeWrapper === "object" && "Dxvk" in state.graphics.activeWrapper) ||
        (targetIntent === "native" && state.graphics?.activeWrapper === "None") ||
        (targetIntent === "dgvoodoo" && state.graphics?.activeWrapper === "DgVoodoo2");
      state.playRendererIntent = isSameAsActive ? null : targetIntent;
      renderPlayView();
    });
  }
  dom.playFpsCap.addEventListener("change", () => {
    const val = Number(dom.playFpsCap.value);
    if (Number.isInteger(val)) {
      state.dxvkDraft.maxFrameRate = val;
      syncDxvkFormFromDraft();
      emitChange();
    }
  });
  dom.btnPlayApplyFps.addEventListener("click", () => {
    void handleSaveDxvkConf();
  });
  dom.btnPlayOpenGraphics.addEventListener("click", () =>
    navigateToVideoSection("video-renderer-section")
  );

  dom.btnPlayOpenDisplay.addEventListener("click", () =>
    navigateToVideoSection("video-config-section")
  );

  dom.btnPlayOpenMods.addEventListener("click", () => switchView("mods", { focusView: true }));
  dom.btnPlayOpenTweaks.addEventListener("click", () => switchView("tweaks", { focusView: true }));
  dom.playFirewallToggle.addEventListener("change", () => {
    void handleFirewallToggle(Boolean(dom.playFirewallToggle.checked));
  });
  dom.btnPlayAsiSetup.addEventListener("click", () => {
    if (state.asi && state.asi.state === "NotInstalled") {
      void handleDeployAsi({ requireConsent: true, autoEnableSkip: true });
    } else {
      switchView("system", { focusView: true });
    }
  });
  dom.playAsiToggle.addEventListener("change", (event) => {
    void handleToggleAsiSkipDialog(event);
  });
  dom.btnPlayBackupNow.addEventListener("click", () => {
    void handleCreateSaveSnapshot(true);
  });
  dom.btnPlayOpenSystem.addEventListener("click", () =>
    switchView("system", { focusView: true, sectionId: "save-snapshots-section" })
  );
  dom.btnPlayOpenAffinity.addEventListener("click", () =>
    switchView("system", { focusView: true, sectionId: "system-cpu-section" })
  );

  const syncConfigDraftFromInput = (): void => {
    const widthVal = parseDraftSafeInt(dom.cfgWidth.value, (v) => v > 0);
    if (widthVal !== null) state.configDraft.width = widthVal;
    const heightVal = parseDraftSafeInt(dom.cfgHeight.value, (v) => v > 0);
    if (heightVal !== null) state.configDraft.height = heightVal;
    const hzVal = parseDraftSafeInt(dom.cfgRefreshRate.value, (v) => v > 0);
    if (hzVal !== null) state.configDraft.refreshRate = hzVal;
    const vidVal = parseDraftSafeInt(dom.cfgVideoDevice.value, (v) => v >= 0);
    if (vidVal !== null) state.configDraft.videoDeviceId = vidVal;
    const msaaVal = parseDraftSafeInt(dom.cfgMultisample.value, () => true);
    if (msaaVal !== null) state.configDraft.multisampleQuality = msaaVal;
    const langVal = parseDraftSafeInt(dom.cfgLanguageId.value, () => true);
    if (langVal !== null) state.configDraft.languageId = langVal;
    state.configDraft.wideScreen = Boolean(dom.cfgWideScreen.checked);
    state.configDraft.windowed = Boolean(dom.cfgWindowed.checked);
    state.configDraft.tripleMonitor = Boolean(dom.cfgTripleMonitor.checked);
    state.configDraft.vSync = Boolean(dom.cfgVSync.checked);
    const audVal = parseDraftSafeInt(dom.cfgAudioDevice.value, (v) => v >= 0);
    if (audVal !== null) state.configDraft.audioDeviceId = audVal;
    const voicesVal = parseDraftSafeInt(dom.cfgVoices.value, () => true);
    if (voicesVal !== null) state.configDraft.voices = voicesVal;
    state.configDraft.speakers = dom.cfgSpeakers.value;
    state.configDraft.mute = Boolean(dom.cfgMute.checked);
    state.configReadOnlyDraft = Boolean(dom.cfgReadOnly.checked);
    renderHeader();
    renderPlayView();
    renderConfigView();
  };
  for (const input of [
    dom.cfgReadOnly,
    dom.cfgWidth,
    dom.cfgHeight,
    dom.cfgRefreshRate,
    dom.cfgVideoDevice,
    dom.cfgMultisample,
    dom.cfgLanguageId,
    dom.cfgWideScreen,
    dom.cfgWindowed,
    dom.cfgTripleMonitor,
    dom.cfgVSync,
    dom.cfgAudioDevice,
    dom.cfgVoices,
    dom.cfgSpeakers,
    dom.cfgMute,
  ]) {
    input.addEventListener("change", syncConfigDraftFromInput);
  }
  dom.configForm.addEventListener("submit", (event) => {
    void handleSaveConfig(event);
  });
  dom.btnResetConfig.addEventListener("click", handleDiscardConfig);

  for (const radio of dom.dxvkVersionRadios) {
    radio.addEventListener("change", () => {
      if (radio.checked && isDxvkVersionId(radio.value)) {
        state.selectedDxvkVersion = radio.value;
        emitChange();
      }
    });
  }
  dom.dxvkPreferredGpu.addEventListener("change", () => {
    void handleSaveGraphicsPreferences(dom.dxvkPreferredGpu);
  });
  dom.dxvkHud.addEventListener("change", () => {
    void handleSaveGraphicsPreferences(dom.dxvkHud);
  });

  const syncDxvkFpsDraft = (): void => {
    const raw = dom.dxvkMaxFps.value.trim();
    const parsed = /^-?\d+$/.test(raw) ? Number(raw) : NaN;
    state.dxvkDraft.maxFrameRate = Number.isSafeInteger(parsed) ? parsed : NaN;
    renderDxvkFpsAdvisory();
    renderPlayView();
  };
  dom.dxvkMaxFps.addEventListener("input", syncDxvkFpsDraft);
  dom.dxvkMaxFps.addEventListener("change", syncDxvkFpsDraft);
  dom.dxvkPresentInterval.addEventListener("change", () => {
    state.dxvkDraft.presentInterval = Number(dom.dxvkPresentInterval.value);
  });
  dom.dxvkGpl.addEventListener("change", () => {
    if (isGplMode(dom.dxvkGpl.value)) {
      state.dxvkDraft.enableGraphicsPipelineLibrary = dom.dxvkGpl.value;
    }
  });
  dom.dxvkSamplerAnisotropy.addEventListener("change", () => {
    state.dxvkDraft.samplerAnisotropy = Number(dom.dxvkSamplerAnisotropy.value);
  });
  dom.dxvkDpiAware.addEventListener("change", () => {
    state.dxvkDraft.dpiAware = Boolean(dom.dxvkDpiAware.checked);
  });
  dom.dxvkAllowFse.addEventListener("change", () => {
    state.dxvkDraft.allowFse = Boolean(dom.dxvkAllowFse.checked);
  });

  dom.btnInstallDxvk.addEventListener("click", () => {
    void handleInstallDxvk();
  });
  dom.btnSaveDxvkConf.addEventListener("click", () => {
    void handleSaveDxvkConf();
  });
  dom.btnPickDgVoodooDll.addEventListener("click", () => {
    void handlePickDgVoodooDll();
  });
  dom.btnPickDgVoodooConf.addEventListener("click", () => {
    void handlePickDgVoodooConf();
  });
  dom.btnClearDgVoodooConf.addEventListener("click", () => {
    state.dgVoodooConfPath = "";
    renderGraphicsView();
  });
  dom.btnImportDgVoodoo.addEventListener("click", () => {
    void handleImportDgVoodoo2();
  });
  dom.btnRemoveWrapper.addEventListener("click", () => {
    void handleRemoveWrapper();
  });

  dom.stagingSearch.addEventListener("input", () => {
    state.stagingFilterText = dom.stagingSearch.value;
    renderStagingView();
  });
  for (const pill of dom.scopeButtons) {
    pill.addEventListener("click", () => {
      state.stagingScope = isStagingScope(pill.dataset.scope) ? pill.dataset.scope : "all";
      renderStagingView();
    });
  }

  const onTweakDraftChange = (): void => {
    if (hasAnyBusyOperation(state)) {
      return;
    }
    state.notices.gameTweaks = null;
    state.gameTweaksDraft = readGameTweaksFromForm();
    syncGameTweaksFormFromDraft();
    emitChange();
  };
  for (const input of [
    dom.tweakSkipIntro,
    dom.tweakNoWaterDrops,
    dom.tweakCleanCar,
    dom.tweakNoBloom,
    dom.tweakNoDof,
    dom.tweakNoMotionBlur,
    dom.tweakNoLensFlare,
    dom.tweakNoVignetting,
    dom.tweakNoGrass,
    dom.tweakReflectionsQuality,
    dom.tweakCockpitFov,
    dom.tweakCockpitInertia,
    ...dom.tweakShadowRadios,
  ]) {
    input.addEventListener("change", onTweakDraftChange);
  }
  dom.tweaksForm.addEventListener("submit", (event) => {
    void handleApplyGameTweaks(event);
  });
  dom.btnDiscardTweaks.addEventListener("click", handleDiscardGameTweaks);
  dom.btnResetTweaks.addEventListener("click", () => {
    void handleResetGameTweaks();
  });

  dom.btnBrowseGameDir.addEventListener("click", () => {
    void handleBrowseGameDir();
  });
  dom.btnFirewallEnable.addEventListener("click", () => {
    void handleFirewallToggle(true);
  });
  dom.btnFirewallDisable.addEventListener("click", () => {
    void handleFirewallToggle(false);
  });
  dom.asiSkipDialogToggle.addEventListener("change", (event) => {
    void handleToggleAsiSkipDialog(event);
  });
  dom.btnAsiDeploy.addEventListener("click", () => {
    const needConsent = Boolean(state.asi && state.asi.state === "NotInstalled");
    void handleDeployAsi({ requireConsent: needConsent, autoEnableSkip: needConsent });
  });
  dom.btnAsiRemove.addEventListener("click", () => {
    void handleRemoveAsi();
  });

  for (const radio of dom.affinityRadios) {
    radio.addEventListener("change", () => {
      if (hasAnyBusyOperation(state)) {
        return;
      }
      if (radio.checked && isAffinityMode(radio.value)) {
        state.affinityMode = radio.value;
        state.affinityUserSelected = true;
        emitChange();
      }
    });
  }

  for (const radio of dom.postLaunchRadios) {
    radio.addEventListener("change", () => {
      if (radio.checked && isPostLaunchBehavior(radio.value)) {
        void handlePostLaunchBehaviorChange(radio.value);
      }
    });
  }
  dom.btnCreateSaveSnapshot.addEventListener("click", () => {
    void handleCreateSaveSnapshot(false);
  });
}

export function bootstrapApp(): void {
  cacheDom();
  setShellHandlers({
    onBrowseGameDir: () => {
      void handleBrowseGameDir();
    },
    onLaunchWrc4: () => {
      void handleLaunchWrc4();
    },
  });
  registerFormSyncHooks({
    syncConfigForm: () => syncConfigFormFromDraft(),
    syncDxvkForm: syncDxvkFormFromDraft,
    syncGameTweaksForm: syncGameTweaksFormFromDraft,
  });
  subscribe(renderAll);
  bindEvents();
  switchView("play");
  syncConfigFormFromDraft();
  syncDxvkFormFromDraft();
  syncGameTweaksFormFromDraft();
  renderAll();
  void initializeApp();
}
