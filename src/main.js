"use strict";

const VIEW_TITLES = Object.freeze({
  preflight: "Pre-Flight",
  config: "Display & Config",
  graphics: "Graphics",
  staging: "Mod Staging",
  tweaks: "Game Tweaks",
});

const DEFAULT_GAME_TWEAKS = Object.freeze({
  skipIntro: false,
  disableBloom: false,
  disableDof: false,
  disableMotionBlur: false,
  disableLensFlare: false,
  disableVignetting: false,
  shadowQuality: "Stock",
  disableWaterDrops: false,
  cleanCar: false,
});

const DEFAULT_WRC4_CONFIG = Object.freeze({
  languageId: 1,
  videoDeviceId: 0,
  wideScreen: true,
  windowed: false,
  tripleMonitor: false,
  vSync: false,
  multisampleQuality: 0,
  width: 800,
  height: 600,
  refreshRate: 60,
  audioDeviceId: 0,
  voices: 32,
  mute: false,
  speakers: "Stereo",
});

const DEFAULT_DXVK_SETTINGS = Object.freeze({
  maxFrameRate: 60,
  presentInterval: 1,
  dpiAware: true,
  allowFse: false,
  enableGraphicsPipelineLibrary: "Auto",
  samplerAnisotropy: -1,
});

function cloneData(value) {
  return structuredClone(value);
}

function normalizeError(err) {
  if (err && typeof err === "object" && "code" in err && "message" in err) {
    return {
      code: String(err.code),
      message: String(err.message),
      detail: err.detail ? String(err.detail) : null,
      recoverable: err.recoverable !== false,
    };
  }
  if (typeof err === "string") {
    return {
      code: "IPC_ERROR",
      message: err,
      detail: null,
      recoverable: true,
    };
  }
  return {
    code: "IPC_ERROR",
    message: err && err.message ? String(err.message) : "Unexpected error occurred.",
    detail: null,
    recoverable: true,
  };
}

const api = {
  async invoke(command, args) {
    const tauri = window.__TAURI__;
    if (!tauri || !tauri.core || typeof tauri.core.invoke !== "function") {
      throw {
        code: "TAURI_UNAVAILABLE",
        message: "Tauri IPC bridge is unavailable in this environment.",
        detail: null,
        recoverable: false,
      };
    }
    try {
      return await tauri.core.invoke(command, args || {});
    } catch (rawErr) {
      throw normalizeError(rawErr);
    }
  },

  async openDialog(options) {
    const tauri = window.__TAURI__;
    if (!tauri || !tauri.dialog || typeof tauri.dialog.open !== "function") {
      throw {
        code: "DIALOG_UNAVAILABLE",
        message: "Tauri file dialog plugin is unavailable.",
        detail: null,
        recoverable: false,
      };
    }
    try {
      return await tauri.dialog.open(options);
    } catch (rawErr) {
      throw normalizeError(rawErr);
    }
  },

  detectEnvironment() {
    return this.invoke("detect_environment");
  },
  setManualGameDir(path) {
    return this.invoke("set_manual_game_dir", { path });
  },
  readConfigIni() {
    return this.invoke("read_config_ini");
  },
  writeConfigIni(config, isReadOnly) {
    return this.invoke("write_config_ini", { config, isReadOnly });
  },
  probeGraphicsStatus() {
    return this.invoke("probe_graphics_status");
  },
  setGraphicsPreferences(selectedGpu, dxvkHud) {
    return this.invoke("set_graphics_preferences", { selectedGpu, dxvkHud });
  },
  openLauncherTarget(target) {
    return this.invoke("open_launcher_target", { target });
  },
  installDxvk(version, settings, replaceExisting) {
    return this.invoke("install_dxvk", { version, settings, replaceExisting });
  },
  saveDxvkConfig(settings) {
    return this.invoke("save_dxvk_config", { settings });
  },
  importDgVoodoo2(dllPath, confPath, replaceExisting) {
    return this.invoke("import_dgvoodoo2", {
      dllPath,
      confPath: confPath || null,
      replaceExisting,
    });
  },
  removeD3d9Wrapper(confirmUnknown) {
    return this.invoke("remove_d3d9_wrapper", { confirmUnknown });
  },
  queryFirewallStatus() {
    return this.invoke("query_firewall_status");
  },
  applyFirewallRules(enable) {
    return this.invoke("apply_firewall_rules", { enable });
  },
  probeCpuTopology() {
    return this.invoke("probe_cpu_topology");
  },
  launchWrc4(affinityMode) {
    return this.invoke("launch_wrc4", { affinityMode });
  },
  setPostLaunchBehavior(behavior) {
    return this.invoke("set_post_launch_behavior", { behavior });
  },
  applyPostLaunchBehavior() {
    return this.invoke("apply_post_launch_behavior");
  },
  listSaveSnapshots() {
    return this.invoke("list_save_snapshots");
  },
  createSaveSnapshot(label) {
    return this.invoke("create_save_snapshot", { label: label || null });
  },
  restoreSaveSnapshot(snapshotId) {
    return this.invoke("restore_save_snapshot", { snapshotId });
  },
  deleteSaveSnapshot(snapshotId) {
    return this.invoke("delete_save_snapshot", { snapshotId });
  },
  getStagingStatus() {
    return this.invoke("get_staging_status");
  },
  stageModFile(targetRelativePath, modSourcePath) {
    return this.invoke("stage_mod_file", { targetRelativePath, modSourcePath });
  },
  restoreVanillaFile(targetRelativePath) {
    return this.invoke("restore_vanilla_file", { targetRelativePath });
  },
  getGameTweaksStatus() {
    return this.invoke("get_game_tweaks_status");
  },
  applyGameTweaks(tweaks) {
    return this.invoke("apply_game_tweaks", { tweaks });
  },
  resetGameTweaks() {
    return this.invoke("reset_game_tweaks");
  },
  getAsiStatus() {
    return this.invoke("get_asi_status");
  },
  deployAsiProxy(replaceExisting) {
    return this.invoke("deploy_asi_proxy", { replaceExisting });
  },
  setSkipStockDialog(enabled) {
    return this.invoke("set_skip_stock_dialog", { enabled });
  },
  removeAsiProxy(confirmUnknown) {
    return this.invoke("remove_asi_proxy", { confirmUnknown });
  },
};

const state = {
  activeView: "preflight",
  env: null,
  config: null,
  configDraft: cloneData(DEFAULT_WRC4_CONFIG),
  configReadOnlyDraft: false,
  lastConfigSave: null,
  graphics: null,
  dxvkDraft: cloneData(DEFAULT_DXVK_SETTINGS),
  selectedDxvkVersion: "V2_7_1",
  dgVoodooDllPath: "",
  dgVoodooConfPath: "",
  firewall: null,
  asi: null,
  cpu: null,
  cpuError: null,
  postLaunchBehavior: "KeepOpen",
  saveSnapshots: null,
  gameTweaks: null,
  gameTweaksDraft: cloneData(DEFAULT_GAME_TWEAKS),
  errors: {
    env: null,
    config: null,
    firewall: null,
    asi: null,
    graphics: null,
    staging: null,
    saveSnapshots: null,
    gameTweaks: null,
  },
  affinityMode: "Default",
  affinityUserSelected: false,
  launchResult: null,
  staging: null,
  stagingFilterText: "",
  stagingScope: "all",
  pendingRestoreTarget: null,
  busy: {
    init: false,
    dirPick: false,
    filePicker: false,
    configSave: false,
    dxvkInstall: false,
    dxvkConfSave: false,
    graphicsPrefs: false,
    openTarget: false,
    dgVoodooImport: false,
    wrapperRemove: false,
    firewall: false,
    firewallAction: null,
    asi: false,
    postLaunch: false,
    saveSnapshot: false,
    launch: false,
    stagingTarget: null,
    gameTweaks: false,
    gameTweaksAction: null,
  },
  notices: {
    global: null,
    dir: null,
    config: null,
    graphics: null,
    firewall: null,
    asi: null,
    postLaunch: null,
    saveSnapshots: null,
    launch: null,
    staging: null,
    gameTweaks: null,
  },
};

const dom = {};

function cacheDom() {
  dom.viewTitle = document.getElementById("view-title");
  dom.btnRefreshAll = document.getElementById("btn-refresh-all");
  dom.globalBannerSlot = document.getElementById("global-banner-slot");
  dom.navButtons = Array.from(document.querySelectorAll("[data-nav]"));
  dom.viewPanels = Array.from(document.querySelectorAll("[data-view]"));

  dom.railSteamStatus = document.getElementById("rail-steam-status");
  dom.railWrapperStatus = document.getElementById("rail-wrapper-status");
  dom.btnLaunchWrc4 = document.getElementById("btn-launch-wrc4");
  dom.launchFeedbackSlot = document.getElementById("launch-feedback-slot");

  dom.btnBrowseGameDir = document.getElementById("btn-browse-game-dir");
  dom.btnOpenGameDir = document.getElementById("btn-open-game-dir");
  dom.envGameDir = document.getElementById("env-game-dir");
  dom.envGameDirSource = document.getElementById("env-game-dir-source");
  dom.envSteamStatus = document.getElementById("env-steam-status");
  dom.envSteamCloudBadge = document.getElementById("env-steam-cloud-badge");
  dom.preflightDirNotice = document.getElementById("preflight-dir-notice");
  dom.readinessTbody = document.getElementById("readiness-tbody");

  dom.firewallStateBadge = document.getElementById("firewall-state-badge");
  dom.btnFirewallEnable = document.getElementById("btn-firewall-enable");
  dom.btnFirewallDisable = document.getElementById("btn-firewall-disable");
  dom.firewallRulesDetail = document.getElementById("firewall-rules-detail");
  dom.firewallNotice = document.getElementById("firewall-notice");

  dom.cpuTopologySummary = document.getElementById("cpu-topology-summary");
  dom.cpuTopologyDetail = document.getElementById("cpu-topology-detail");
  dom.affinityRadios = Array.from(document.querySelectorAll('input[name="affinityMode"]'));
  dom.affinityHardcapHint = document.getElementById("affinity-hardcap-hint");
  dom.asiStateBadge = document.getElementById("asi-state-badge");
  dom.asiStateDetail = document.getElementById("asi-state-detail");
  dom.asiSkipDialogToggle = document.getElementById("asi-skip-dialog-toggle");
  dom.btnAsiDeploy = document.getElementById("btn-asi-deploy");
  dom.btnAsiRemove = document.getElementById("btn-asi-remove");
  dom.asiNotice = document.getElementById("asi-notice");
  dom.postLaunchBadge = document.getElementById("post-launch-badge");
  dom.postLaunchRadios = Array.from(document.querySelectorAll('input[name="postLaunchBehavior"]'));
  dom.postLaunchNotice = document.getElementById("post-launch-notice");
  dom.saveSnapshotsCountBadge = document.getElementById("save-snapshots-count-badge");
  dom.saveSnapshotsLiveDir = document.getElementById("save-snapshots-live-dir");
  dom.saveSnapshotsStoreDir = document.getElementById("save-snapshots-store-dir");
  dom.saveSnapshotsCloudWarning = document.getElementById("save-snapshots-cloud-warning");
  dom.saveSnapshotLabel = document.getElementById("save-snapshot-label");
  dom.btnCreateSaveSnapshot = document.getElementById("btn-create-save-snapshot");
  dom.saveSnapshotsTbody = document.getElementById("save-snapshots-tbody");
  dom.saveSnapshotsEmptyState = document.getElementById("save-snapshots-empty-state");
  dom.saveSnapshotsNotice = document.getElementById("save-snapshots-notice");

  dom.configNoticeSlot = document.getElementById("config-notice-slot");
  dom.configReadonlyWarning = document.getElementById("config-readonly-warning");
  dom.configCloudWarning = document.getElementById("config-cloud-warning");
  dom.configTuningAdvisory = document.getElementById("config-tuning-advisory");
  dom.configForm = document.getElementById("config-form");
  dom.configFileBadge = document.getElementById("config-file-badge");
  dom.btnOpenConfigDir = document.getElementById("btn-open-config-dir");
  dom.configPathText = document.getElementById("config-path-text");
  dom.cfgReadOnly = document.getElementById("cfg-read-only");
  dom.cfgWidth = document.getElementById("cfg-width");
  dom.cfgHeight = document.getElementById("cfg-height");
  dom.cfgRefreshRate = document.getElementById("cfg-refresh-rate");
  dom.cfgVideoDevice = document.getElementById("cfg-video-device");
  dom.cfgMultisample = document.getElementById("cfg-multisample");
  dom.cfgLanguageId = document.getElementById("cfg-language-id");
  dom.cfgWideScreen = document.getElementById("cfg-widescreen");
  dom.cfgWindowed = document.getElementById("cfg-windowed");
  dom.cfgTripleMonitor = document.getElementById("cfg-triple-monitor");
  dom.cfgVSync = document.getElementById("cfg-vsync");
  dom.cfgAudioDevice = document.getElementById("cfg-audio-device");
  dom.cfgVoices = document.getElementById("cfg-voices");
  dom.cfgSpeakers = document.getElementById("cfg-speakers");
  dom.cfgMute = document.getElementById("cfg-mute");
  dom.btnSaveConfig = document.getElementById("btn-save-config");
  dom.btnResetConfig = document.getElementById("btn-reset-config");

  dom.graphicsOverlayWarning = document.getElementById("graphics-overlay-warning");
  dom.graphicsNoticeSlot = document.getElementById("graphics-notice-slot");
  dom.gfxVulkanBadge = document.getElementById("gfx-vulkan-badge");
  dom.gfxGpuName = document.getElementById("gfx-gpu-name");
  dom.gfxVulkanVersion = document.getElementById("gfx-vulkan-version");
  dom.gfxRecommendedDxvk = document.getElementById("gfx-recommended-dxvk");
  dom.gfxActiveWrapper = document.getElementById("gfx-active-wrapper");
  dom.btnRemoveWrapper = document.getElementById("btn-remove-wrapper");
  dom.gfxVulkanAdvisory = document.getElementById("gfx-vulkan-advisory");

  dom.dxvkVersionRadios = Array.from(document.querySelectorAll('input[name="dxvkVersion"]'));
  dom.dxvkGpuField = document.getElementById("dxvk-gpu-field");
  dom.dxvkPreferredGpu = document.getElementById("dxvk-preferred-gpu");
  dom.dxvkMaxFps = document.getElementById("dxvk-max-fps");
  dom.dxvkPresentInterval = document.getElementById("dxvk-present-interval");
  dom.dxvkGpl = document.getElementById("dxvk-gpl");
  dom.dxvkHud = document.getElementById("dxvk-hud");
  dom.dxvkSamplerAnisotropy = document.getElementById("dxvk-sampler-anisotropy");
  dom.dxvkFpsAdvisory = document.getElementById("dxvk-fps-advisory");
  dom.dxvkDpiAware = document.getElementById("dxvk-dpi-aware");
  dom.dxvkAllowFse = document.getElementById("dxvk-allow-fse");
  dom.btnOpenDxvkLog = document.getElementById("btn-open-dxvk-log");
  dom.btnInstallDxvk = document.getElementById("btn-install-dxvk");
  dom.btnSaveDxvkConf = document.getElementById("btn-save-dxvk-conf");

  dom.dgVoodooDllPath = document.getElementById("dgvoodoo-dll-path");
  dom.dgVoodooConfPath = document.getElementById("dgvoodoo-conf-path");
  dom.btnPickDgVoodooDll = document.getElementById("btn-pick-dgvoodoo-dll");
  dom.btnPickDgVoodooConf = document.getElementById("btn-pick-dgvoodoo-conf");
  dom.btnClearDgVoodooConf = document.getElementById("btn-clear-dgvoodoo-conf");
  dom.btnImportDgVoodoo = document.getElementById("btn-import-dgvoodoo");

  dom.stagingNoticeSlot = document.getElementById("staging-notice-slot");
  dom.stagingCountBadge = document.getElementById("staging-count-badge");
  dom.stagingDirText = document.getElementById("staging-dir-text");
  dom.stagingBackupText = document.getElementById("staging-backup-text");
  dom.stagingSearch = document.getElementById("staging-search");
  dom.scopeButtons = Array.from(document.querySelectorAll("[data-scope]"));
  dom.scopeAll = document.getElementById("scope-all");
  dom.scopeStaged = document.getElementById("scope-staged");
  dom.scopeRoot = document.getElementById("scope-root");
  dom.scopeTracks = document.getElementById("scope-tracks");
  dom.stagingTbody = document.getElementById("staging-tbody");
  dom.stagingEmptyState = document.getElementById("staging-empty-state");

  dom.navTweaksDirtyDot = document.getElementById("nav-tweaks-dirty-dot");
  dom.tweaksNoticeSlot = document.getElementById("tweaks-notice-slot");
  dom.tweaksDriftBanner = document.getElementById("tweaks-drift-banner");
  dom.tweaksShaBanner = document.getElementById("tweaks-sha-banner");
  dom.tweaksStateBadge = document.getElementById("tweaks-state-badge");
  dom.tweaksBaseSource = document.getElementById("tweaks-base-source");
  dom.tweaksActiveCount = document.getElementById("tweaks-active-count");
  dom.tweaksForm = document.getElementById("tweaks-form");
  dom.tweakSkipIntro = document.getElementById("tweak-skip-intro");
  dom.tweakNoWaterDrops = document.getElementById("tweak-no-waterdrops");
  dom.tweakCleanCar = document.getElementById("tweak-clean-car");
  dom.tweakNoBloom = document.getElementById("tweak-no-bloom");
  dom.tweakNoDof = document.getElementById("tweak-no-dof");
  dom.tweakNoMotionBlur = document.getElementById("tweak-no-motion-blur");
  dom.tweakNoLensFlare = document.getElementById("tweak-no-lens-flare");
  dom.tweakNoVignetting = document.getElementById("tweak-no-vignetting");
  dom.tweakShadowRadios = Array.from(document.querySelectorAll('input[name="tweakShadowQuality"]'));
  dom.tweaksDeployMode = document.getElementById("tweaks-deploy-mode");
  dom.tweaksLiveSha = document.getElementById("tweaks-live-sha");
  dom.tweaksExpectedSha = document.getElementById("tweaks-expected-sha");
  dom.tweaksComposedPath = document.getElementById("tweaks-composed-path");
  dom.tweaksManifestPath = document.getElementById("tweaks-manifest-path");
  dom.tweaksDirtyPill = document.getElementById("tweaks-dirty-pill");
  dom.btnApplyTweaks = document.getElementById("btn-apply-tweaks");
  dom.btnDiscardTweaks = document.getElementById("btn-discard-tweaks");
  dom.btnResetTweaks = document.getElementById("btn-reset-tweaks");

  dom.confirmDialog = document.getElementById("confirm-dialog");
  dom.dialogTitle = document.getElementById("dialog-title");
  dom.dialogDesc = document.getElementById("dialog-desc");
  dom.dialogCancelBtn = document.getElementById("dialog-cancel-btn");
  dom.dialogConfirmBtn = document.getElementById("dialog-confirm-btn");
}

function el(tag, className, text) {
  const node = document.createElement(tag);
  if (className) {
    node.className = className;
  }
  if (text !== undefined && text !== null) {
    node.textContent = String(text);
  }
  return node;
}

function createBadge(text, tone) {
  return el("span", "badge badge-" + (tone || "muted"), text);
}

function buildBannerElement(notice) {
  const banner = el("div", "banner banner-" + (notice.tone || "info"));
  const body = el("div", "banner-body");

  if (notice.title) {
    body.appendChild(el("div", "banner-title", notice.title));
  }
  if (notice.text) {
    body.appendChild(el("div", "banner-text", notice.text));
  }
  if (notice.detail) {
    body.appendChild(el("div", "banner-detail", notice.detail));
  }
  banner.appendChild(body);

  const actionList = Array.isArray(notice.actions)
    ? notice.actions.filter((item) => item && item.label && typeof item.onClick === "function")
    : [];
  if (actionList.length > 0) {
    const actions = el("div", "banner-actions");
    for (const item of actionList) {
      const btn = el(
        "button",
        item.variant === "danger" ? "btn btn-danger" : "btn btn-secondary",
        item.label
      );
      btn.type = "button";
      btn.disabled = Boolean(item.disabled);
      btn.addEventListener("click", item.onClick);
      actions.appendChild(btn);
    }
    banner.appendChild(actions);
  } else if (notice.actionLabel && typeof notice.onAction === "function") {
    const actions = el("div", "banner-actions");
    const btn = el("button", "btn btn-secondary", notice.actionLabel);
    btn.type = "button";
    btn.disabled = Boolean(notice.actionDisabled);
    btn.addEventListener("click", notice.onAction);
    actions.appendChild(btn);
    banner.appendChild(actions);
  }

  return banner;
}

function hasAnyBusyOperation() {
  const b = state.busy;
  return (
    b.init ||
    b.dirPick ||
    b.filePicker ||
    b.configSave ||
    b.dxvkInstall ||
    b.dxvkConfSave ||
    b.graphicsPrefs ||
    b.openTarget ||
    b.dgVoodooImport ||
    b.wrapperRemove ||
    b.firewall ||
    b.asi ||
    b.postLaunch ||
    b.saveSnapshot ||
    b.launch ||
    b.gameTweaks ||
    b.stagingTarget !== null
  );
}

function revealNoticeSlot(slotEl) {
  if (!slotEl || slotEl.closest("[hidden]") || typeof slotEl.scrollIntoView !== "function") {
    return;
  }
  const reduced =
    typeof window.matchMedia === "function" &&
    window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  slotEl.scrollIntoView({ behavior: reduced ? "instant" : "smooth", block: "nearest" });
}

function isElementFocusable(el) {
  return Boolean(
    el &&
      el.isConnected &&
      !el.disabled &&
      !el.hidden &&
      !el.closest("[hidden]")
  );
}

function restoreFocusIfLost(triggerEl) {
  const active = document.activeElement;
  if (
    active === document.body ||
    active === dom.viewTitle ||
    !active ||
    !active.isConnected
  ) {
    if (isElementFocusable(triggerEl)) {
      triggerEl.focus();
    } else if (dom.viewTitle) {
      dom.viewTitle.focus();
    }
  }
}

function formatConflictCurrentWrapper(activeWrapper) {
  if (!activeWrapper || activeWrapper === "None") {
    return "Existing d3d9.dll (unprobed or added externally)";
  }
  return formatActiveWrapper(activeWrapper);
}

function setGraphicsErrorNotice(err, fallbackTitle) {
  if (err.code === "GAME_RUNNING") {
    state.notices.graphics = {
      tone: "warn",
      title: "WRC 4 is running",
      text: "Close WRC 4 before modifying d3d9.dll or wrapper settings.",
      detail: err.detail,
    };
    return;
  }
  state.notices.graphics = {
    tone: "err",
    title: fallbackTitle + " (" + err.code + ")",
    text: err.message,
    detail: err.detail,
  };
}

function renderNoticeSlot(slotEl, notice) {
  if (!notice) {
    slotEl.replaceChildren();
    return;
  }
  slotEl.replaceChildren(buildBannerElement(notice));
}

function isEnvFailed() {
  return Boolean(state.errors.env) || (!state.busy.init && Boolean(state.notices.global) && !state.env);
}

function setBadge(badgeEl, text, tone) {
  badgeEl.className = "badge badge-" + (tone || "muted");
  badgeEl.textContent = text;
}

function setButtonText(buttonEl, text) {
  if (!buttonEl) {
    return;
  }
  const labelEl = buttonEl.querySelector(".btn-label, span");
  if (labelEl) {
    labelEl.textContent = text;
  } else {
    buttonEl.textContent = text;
  }
}

function formatActiveWrapper(activeWrapper) {
  if (!activeWrapper || activeWrapper === "None") {
    return "None (Native D3D9)";
  }
  if (typeof activeWrapper === "object" && activeWrapper.Dxvk && activeWrapper.Dxvk.version) {
    return activeWrapper.Dxvk.version === "V3_2" ? "DXVK v3.2" : "DXVK v2.7.1";
  }
  if (activeWrapper === "DgVoodoo2") {
    return "dgVoodoo2";
  }
  if (activeWrapper === "UnknownExternalD3d9") {
    return "Unknown external d3d9.dll";
  }
  return "Unknown";
}

function isDxvkWrapper(activeWrapper) {
  return Boolean(activeWrapper && typeof activeWrapper === "object" && activeWrapper.Dxvk);
}

function isTrackTarget(relativePath) {
  return /^tracks[\\/]/i.test(relativePath);
}

function openConfirmDialog(options) {
  return new Promise((resolve) => {
    const dialog = dom.confirmDialog;
    const returnFocusTo =
      options.returnFocusTo !== undefined
        ? options.returnFocusTo
        : document.activeElement instanceof HTMLElement
          ? document.activeElement
          : null;
    let settled = false;
    let backdropPointerDown = false;

    dom.dialogTitle.textContent = options.title || "Confirm action";
    dom.dialogDesc.textContent = options.description || "";
    setButtonText(dom.dialogCancelBtn, options.cancelLabel || "Cancel");
    setButtonText(dom.dialogConfirmBtn, options.confirmLabel || "Confirm");
    dom.dialogConfirmBtn.className = options.danger ? "btn btn-danger" : "btn btn-primary";

    function finish(result) {
      if (settled) {
        return;
      }
      settled = true;
      dialog.removeEventListener("cancel", onCancel);
      dialog.removeEventListener("pointerdown", onPointerDown);
      dialog.removeEventListener("click", onBackdropClick);
      dom.dialogCancelBtn.removeEventListener("click", onCancelBtn);
      dom.dialogConfirmBtn.removeEventListener("click", onConfirmBtn);
      if (dialog.open) {
        dialog.close();
      }
      resolve(result);
      if (!result && isElementFocusable(returnFocusTo)) {
        returnFocusTo.focus();
      }
    }

    function onCancel(event) {
      event.preventDefault();
      finish(false);
    }

    function onPointerDown(event) {
      backdropPointerDown = event.target === dialog;
    }

    function onBackdropClick(event) {
      if (backdropPointerDown && event.target === dialog) {
        finish(false);
      }
      backdropPointerDown = false;
    }

    function onCancelBtn() {
      finish(false);
    }

    function onConfirmBtn() {
      finish(true);
    }

    dialog.addEventListener("cancel", onCancel);
    dialog.addEventListener("pointerdown", onPointerDown);
    dialog.addEventListener("click", onBackdropClick);
    dom.dialogCancelBtn.addEventListener("click", onCancelBtn);
    dom.dialogConfirmBtn.addEventListener("click", onConfirmBtn);

    dialog.showModal();
  });
}

function switchView(viewName, options) {
  if (!VIEW_TITLES[viewName]) {
    return;
  }
  state.activeView = viewName;
  dom.viewTitle.textContent = VIEW_TITLES[viewName];

  for (const btn of dom.navButtons) {
    const isCurrent = btn.dataset.nav === viewName;
    if (isCurrent) {
      btn.setAttribute("aria-current", "page");
    } else {
      btn.removeAttribute("aria-current");
    }
  }

  for (const panel of dom.viewPanels) {
    panel.hidden = panel.dataset.view !== viewName;
  }

  const activeEl = document.activeElement;
  if (
    (options && options.focusView) ||
    !activeEl ||
    activeEl === document.body ||
    activeEl.closest("[hidden]")
  ) {
    dom.viewTitle.focus();
  }
}

function renderAll() {
  renderGlobalBanner();
  renderRailFooter();
  renderPreflight();
  renderConfigView();
  renderGraphicsView();
  renderStagingView();
  renderGameTweaksView();
  dom.btnRefreshAll.disabled = hasAnyBusyOperation();
}

function renderGlobalBanner() {
  if (state.notices.global) {
    renderNoticeSlot(dom.globalBannerSlot, state.notices.global);
    return;
  }

  if (state.env && !state.env.gameDir) {
    renderNoticeSlot(dom.globalBannerSlot, {
      tone: "warn",
      title: "WRC 4 installation folder not pinned",
      text: "Auto-detection did not find WRC 4 via Steam. Select your WRC 4 folder (containing WRC4.exe and MIXFILES.LST) to enable Graphics, Firewall blocking, Mod Staging, and launching.",
      actionLabel: state.busy.dirPick ? "Selecting..." : "Browse folder...",
      actionDisabled: hasAnyBusyOperation(),
      onAction: handleBrowseGameDir,
    });
    return;
  }

  renderNoticeSlot(dom.globalBannerSlot, null);
}

function renderRailFooter() {
  const env = state.env;
  const hasGameDir = Boolean(env && env.gameDir);
  const envFailed = isEnvFailed();

  if (!env) {
    dom.railSteamStatus.textContent = envFailed ? "Unavailable" : "Checking...";
    dom.railSteamStatus.className = envFailed ? "rail-meta-value tone-err" : "rail-meta-value";
  } else if (env.steamRunning) {
    dom.railSteamStatus.textContent = env.steamCloudActive ? "Running (Cloud on)" : "Running";
    dom.railSteamStatus.className = "rail-meta-value tone-ok";
  } else {
    dom.railSteamStatus.textContent = "Not running";
    dom.railSteamStatus.className = "rail-meta-value tone-warn";
  }

  if (envFailed) {
    dom.railWrapperStatus.textContent = "Unavailable";
    dom.railWrapperStatus.className = "rail-meta-value tone-err";
  } else if (!hasGameDir) {
    dom.railWrapperStatus.textContent = "No game folder";
    dom.railWrapperStatus.className = "rail-meta-value tone-warn";
  } else if (!state.graphics) {
    if (state.errors.graphics) {
      dom.railWrapperStatus.textContent = "Unavailable (probe failed)";
      dom.railWrapperStatus.className = "rail-meta-value tone-err";
    } else {
      dom.railWrapperStatus.textContent = "Pending";
      dom.railWrapperStatus.className = "rail-meta-value";
    }
  } else {
    const label = formatActiveWrapper(state.graphics.activeWrapper);
    dom.railWrapperStatus.textContent = label;
    dom.railWrapperStatus.className =
      state.graphics.activeWrapper === "UnknownExternalD3d9"
        ? "rail-meta-value tone-warn"
        : "rail-meta-value";
  }

  const anyBusy = hasAnyBusyOperation();
  dom.btnLaunchWrc4.disabled = !hasGameDir || anyBusy;
  setButtonText(dom.btnLaunchWrc4, state.busy.launch ? "Launching..." : "Launch WRC 4");

  const slot = dom.launchFeedbackSlot;
  if (state.notices.launch) {
    slot.hidden = false;
    slot.className = "launch-feedback is-err";
    const children = [el("div", "", state.notices.launch.text)];
    if (state.notices.launch.detail) {
      children.push(el("div", "mono", state.notices.launch.detail));
    }
    if (state.notices.launch.code === "STEAM_NOT_RUNNING") {
      const retryBtn = el("button", "btn btn-secondary", "Retry Launch");
      retryBtn.type = "button";
      retryBtn.disabled = !hasGameDir || anyBusy;
      retryBtn.addEventListener("click", handleLaunchWrc4);
      children.push(retryBtn);
    }
    slot.replaceChildren(...children);
    return;
  }

  if (state.launchResult) {
    slot.hidden = false;
    slot.className = "launch-feedback is-ok tabular-nums";
    const steamTag = state.launchResult.steamAppIdInjected ? "SteamAppId=256330" : "No AppID";
    slot.replaceChildren(
      el(
        "div",
        "",
        "Launched PID " +
          state.launchResult.pid +
          " (" +
          state.launchResult.affinityApplied +
          ", " +
          steamTag +
          ")"
      )
    );
    return;
  }

  slot.hidden = true;
  slot.replaceChildren();
}

function formatGameDirSource(source) {
  if (source === "RegistryVdf") {
    return { text: "Steam VDF", tone: "ok" };
  }
  if (source === "Manual") {
    return { text: "Manual folder", tone: "info" };
  }
  return { text: "Not found", tone: "err" };
}

function renderPreflight() {
  const env = state.env;
  const hasGameDir = Boolean(env && env.gameDir);
  const envFailed = isEnvFailed();

  dom.btnBrowseGameDir.disabled = hasAnyBusyOperation();
  dom.btnOpenGameDir.disabled = !hasGameDir || hasAnyBusyOperation();

  if (!env) {
    if (envFailed) {
      dom.envGameDir.textContent = "Unavailable (environment detection failed)";
      setBadge(dom.envGameDirSource, "Unavailable", "err");
      setBadge(dom.envSteamStatus, "Unavailable", "err");
    } else {
      dom.envGameDir.textContent = "Detecting...";
      setBadge(dom.envGameDirSource, "Pending", "info");
      setBadge(dom.envSteamStatus, "Checking...", "info");
    }
    dom.envSteamCloudBadge.hidden = true;
  } else {
    dom.envGameDir.textContent = env.gameDir || "Not detected (select WRC 4 folder)";
    const srcMeta = formatGameDirSource(env.gameDirSource);
    setBadge(dom.envGameDirSource, srcMeta.text, srcMeta.tone);

    if (env.steamRunning) {
      setBadge(dom.envSteamStatus, "Running", "ok");
    } else {
      setBadge(dom.envSteamStatus, "Not running", "warn");
    }
    dom.envSteamCloudBadge.hidden = !env.steamCloudActive;
  }

  renderNoticeSlot(dom.preflightDirNotice, state.notices.dir);
  renderReadinessTable(hasGameDir);
  renderFirewallSection(hasGameDir);
  renderCpuSection();
  renderAsiSection(hasGameDir);
  renderPostLaunchSection();
  renderSaveSnapshotsSection();
}

function formatPostLaunchBehaviorLabel(behavior) {
  if (behavior === "Minimize") {
    return "Minimize";
  }
  if (behavior === "Close") {
    return "Close";
  }
  return "Keep open";
}

function renderPostLaunchSection() {
  const busy = hasAnyBusyOperation();
  const behavior = state.postLaunchBehavior || "KeepOpen";
  setBadge(dom.postLaunchBadge, formatPostLaunchBehaviorLabel(behavior), "info");

  for (const radio of dom.postLaunchRadios) {
    radio.checked = radio.value === behavior;
    radio.disabled = busy;
  }

  renderNoticeSlot(dom.postLaunchNotice, state.notices.postLaunch);
}

function formatBytes(bytes) {
  const value = Number(bytes);
  if (!Number.isFinite(value) || value <= 0) {
    return "0 B";
  }
  if (value < 1024) {
    return value + " B";
  }
  if (value < 1024 * 1024) {
    return (value / 1024).toFixed(1) + " KB";
  }
  if (value < 1024 * 1024 * 1024) {
    return (value / (1024 * 1024)).toFixed(1) + " MB";
  }
  return (value / (1024 * 1024 * 1024)).toFixed(2) + " GB";
}

function renderSaveSnapshotsSection() {
  const busy = hasAnyBusyOperation();
  const envFailed = isEnvFailed();
  const status = state.saveSnapshots;

  if (envFailed) {
    setBadge(dom.saveSnapshotsCountBadge, "Unavailable", "err");
    dom.saveSnapshotsLiveDir.textContent = "Unavailable";
    dom.saveSnapshotsStoreDir.textContent = "Unavailable";
    dom.saveSnapshotsCloudWarning.hidden = true;
    dom.saveSnapshotsCloudWarning.replaceChildren();
    dom.saveSnapshotsTbody.replaceChildren();
    dom.saveSnapshotsEmptyState.hidden = false;
    dom.saveSnapshotsEmptyState.textContent = "Environment detection failed; save snapshots are unavailable.";
  } else if (!status) {
    if (state.errors.saveSnapshots) {
      setBadge(dom.saveSnapshotsCountBadge, "Unavailable", "err");
      dom.saveSnapshotsLiveDir.textContent = "Unavailable";
      dom.saveSnapshotsStoreDir.textContent = "Unavailable";
      dom.saveSnapshotsEmptyState.hidden = false;
      dom.saveSnapshotsEmptyState.textContent = state.errors.saveSnapshots.message;
    } else {
      setBadge(dom.saveSnapshotsCountBadge, "Checking...", "info");
      dom.saveSnapshotsLiveDir.textContent = "Detecting...";
      dom.saveSnapshotsStoreDir.textContent = "Detecting...";
      dom.saveSnapshotsEmptyState.hidden = false;
      dom.saveSnapshotsEmptyState.textContent = "Loading save snapshots...";
    }
    dom.saveSnapshotsCloudWarning.hidden = true;
    dom.saveSnapshotsCloudWarning.replaceChildren();
    dom.saveSnapshotsTbody.replaceChildren();
  } else {
    const snapshots = Array.isArray(status.snapshots) ? status.snapshots : [];
    const countLabel = snapshots.length === 1 ? "1 snapshot" : snapshots.length + " snapshots";
    setBadge(dom.saveSnapshotsCountBadge, countLabel, snapshots.length > 0 ? "ok" : "info");
    dom.saveSnapshotsLiveDir.textContent =
      status.liveSaveDir +
      " (" +
      status.liveFileCount +
      (status.liveFileCount === 1 ? " file, " : " files, ") +
      formatBytes(status.liveTotalBytes) +
      ")";
    dom.saveSnapshotsStoreDir.textContent = status.snapshotsDir;

    const cloudMsg =
      status.steamCloudWarning ||
      (status.steamCloudActive
        ? "Steam Cloud (remotecache.vdf) is active for WRC 4. Close WRC 4 and Steam before restoring a save snapshot if Cloud sync conflicts occur."
        : null);
    if (cloudMsg) {
      dom.saveSnapshotsCloudWarning.hidden = false;
      dom.saveSnapshotsCloudWarning.replaceChildren(
        buildBannerElement({
          tone: "warn",
          title: "Steam Cloud active",
          text: cloudMsg,
        })
      );
    } else {
      dom.saveSnapshotsCloudWarning.hidden = true;
      dom.saveSnapshotsCloudWarning.replaceChildren();
    }

    if (snapshots.length === 0) {
      dom.saveSnapshotsTbody.replaceChildren();
      dom.saveSnapshotsEmptyState.hidden = false;
      dom.saveSnapshotsEmptyState.textContent =
        "No save snapshots yet. Create a snapshot to back up your current WRC 4 save folder.";
    } else {
      dom.saveSnapshotsEmptyState.hidden = true;
      dom.saveSnapshotsEmptyState.textContent = "";

      const rows = snapshots.map((snap) => {
        const tr = document.createElement("tr");

        const nameTd = document.createElement("td");
        const titleDiv = el("div", "", snap.label || snap.id);
        const metaText = snap.fileCount + (snap.fileCount === 1 ? " file" : " files");
        const metaDiv = el("div", "caption-text tabular-nums", metaText);
        nameTd.appendChild(titleDiv);
        nameTd.appendChild(metaDiv);
        tr.appendChild(nameTd);

        tr.appendChild(el("td", "mono tabular-nums", snap.createdAtUtc));
        tr.appendChild(el("td", "mono tabular-nums", formatBytes(snap.totalBytes)));

        const actionsTd = document.createElement("td");
        const actionsWrap = el("div", "snapshot-actions");

        const restoreBtn = el("button", "btn btn-secondary", "Restore");
        restoreBtn.type = "button";
        restoreBtn.disabled = busy;
        restoreBtn.setAttribute("aria-label", "Restore snapshot " + (snap.label || snap.id));
        restoreBtn.addEventListener("click", () => handleRestoreSaveSnapshot(snap, restoreBtn));

        const deleteBtn = el("button", "btn btn-danger", "Delete");
        deleteBtn.type = "button";
        deleteBtn.disabled = busy;
        deleteBtn.setAttribute("aria-label", "Delete snapshot " + (snap.label || snap.id));
        deleteBtn.addEventListener("click", () => handleDeleteSaveSnapshot(snap, deleteBtn));

        actionsWrap.appendChild(restoreBtn);
        actionsWrap.appendChild(deleteBtn);
        actionsTd.appendChild(actionsWrap);
        tr.appendChild(actionsTd);

        return tr;
      });

      dom.saveSnapshotsTbody.replaceChildren(...rows);
    }
  }

  dom.saveSnapshotLabel.disabled = busy || envFailed;
  dom.btnCreateSaveSnapshot.disabled = busy || envFailed || !status || status.liveFileCount === 0;
  setButtonText(dom.btnCreateSaveSnapshot, state.busy.saveSnapshot ? "Working..." : "Create snapshot");
  renderNoticeSlot(dom.saveSnapshotsNotice, state.notices.saveSnapshots);
}

function renderAsiSection(hasGameDir) {
  const busy = hasAnyBusyOperation();
  const envFailed = isEnvFailed();

  if (envFailed) {
    setBadge(dom.asiStateBadge, "Unavailable", "err");
    dom.asiStateDetail.textContent = "Environment detection failed; ASI proxy status unavailable.";
    dom.asiSkipDialogToggle.checked = false;
    dom.asiSkipDialogToggle.disabled = true;
    dom.btnAsiDeploy.disabled = true;
    dom.btnAsiRemove.disabled = true;
  } else if (!hasGameDir) {
    setBadge(dom.asiStateBadge, "Requires game folder", "muted");
    dom.asiStateDetail.textContent = "Select the WRC 4 installation folder to manage version.dll.";
    dom.asiSkipDialogToggle.checked = false;
    dom.asiSkipDialogToggle.disabled = true;
    dom.btnAsiDeploy.disabled = true;
    dom.btnAsiRemove.disabled = true;
  } else if (!state.asi) {
    setBadge(dom.asiStateBadge, state.errors.asi ? "Unavailable" : "Checking...", state.errors.asi ? "err" : "info");
    dom.asiStateDetail.textContent = state.errors.asi
      ? state.errors.asi.message
      : "Checking version.dll ASI proxy status...";
    dom.asiSkipDialogToggle.checked = false;
    dom.asiSkipDialogToggle.disabled = true;
    dom.btnAsiDeploy.disabled = true;
    dom.btnAsiRemove.disabled = true;
  } else {
    const asi = state.asi;
    dom.asiSkipDialogToggle.checked = Boolean(asi.skipStockDialog);
    dom.asiSkipDialogToggle.disabled = busy || asi.state !== "InstalledManaged";

    if (asi.state === "InstalledManaged") {
      setBadge(dom.asiStateBadge, "Installed (Managed)", "ok");
      dom.asiStateDetail.textContent = asi.skipStockDialog
        ? "Managed version.dll is active and stock dialog bypass is enabled for launcher starts."
        : "Managed version.dll is installed. Enable the checkbox above to skip the stock setup dialog on launch.";
    } else if (asi.state === "UnknownExternalVersionDll") {
      setBadge(dom.asiStateBadge, "Foreign version.dll", "warn");
      dom.asiStateDetail.textContent =
        "An unrecognized version.dll was found in the game folder. Replacing it backs up the original to _wrc4_launcher\\unknown_version.dll.bak.";
    } else if (asi.state === "ManifestWithoutDll") {
      setBadge(dom.asiStateBadge, "Missing version.dll", "warn");
      dom.asiStateDetail.textContent =
        "Launcher manifest exists, but version.dll is missing from the game folder. Reinstall or remove the manifest.";
    } else {
      setBadge(dom.asiStateBadge, "Not installed", "muted");
      dom.asiStateDetail.textContent = asi.embeddedAvailable
        ? "Optional version.dll ASI proxy is not installed. Stock WRC 4 setup dialog will appear on launch."
        : "Embedded wrc4_asi.dll is not included in this build.";
    }

    dom.btnAsiDeploy.disabled = busy || !asi.embeddedAvailable;
    setButtonText(
      dom.btnAsiDeploy,
      state.busy.asi
        ? "Working..."
        : asi.state === "InstalledManaged"
          ? "Reinstall / Update version.dll"
          : "Install version.dll"
    );
    dom.btnAsiRemove.disabled = busy || asi.state === "NotInstalled";
    setButtonText(dom.btnAsiRemove, state.busy.asi ? "Working..." : "Remove version.dll");
  }

  renderNoticeSlot(dom.asiNotice, state.notices.asi);
}

function renderReadinessTable(hasGameDir) {
  const rows = [];
  const envFailed = isEnvFailed();

  // Row 1: Config.ini
  let cfgText = "Checking...";
  let cfgTone = "info";
  if (envFailed) {
    cfgText = "Unavailable";
    cfgTone = "err";
  } else if (state.env && !state.env.configExists && !state.config) {
    cfgText = "Not created yet (defaults ready)";
    cfgTone = "warn";
  } else if (state.config) {
    cfgText =
      state.config.width +
      "x" +
      state.config.height +
      " @ " +
      state.config.refreshRate +
      " Hz" +
      (state.env && state.env.configIsReadOnly ? " (Read-Only)" : " (Writable)");
    cfgTone = state.env && state.env.configIsReadOnly ? "warn" : "ok";
  } else if (state.errors.config) {
    cfgText =
      state.errors.config.code === "CONFIG_PARSE_FAILED"
        ? "Parse error"
        : "Unavailable (read failed)";
    cfgTone = "err";
  } else if (!state.busy.init && !state.busy.dirPick) {
    cfgText = "Unavailable";
    cfgTone = "warn";
  }
  rows.push({
    label: "Config.ini",
    status: cfgText,
    tone: cfgTone,
    btnText: "Edit",
    targetView: "config",
  });

  // Row 2: Graphics Wrapper
  let gfxText = "Requires game folder";
  let gfxTone = "muted";
  if (envFailed) {
    gfxText = "Unavailable";
    gfxTone = "err";
  } else if (hasGameDir) {
    if (!state.graphics) {
      if (state.errors.graphics) {
        gfxText = "Unavailable (probe failed)";
        gfxTone = "err";
      } else if (!state.busy.init && !state.busy.dirPick) {
        gfxText = "Unavailable";
        gfxTone = "warn";
      } else {
        gfxText = "Checking...";
        gfxTone = "info";
      }
    } else {
      const wrapperLabel = formatActiveWrapper(state.graphics.activeWrapper);
      const vk = state.graphics.vulkanApiVersion
        ? "Vulkan " + state.graphics.vulkanApiVersion
        : state.graphics.vulkanStatus;
      gfxText = wrapperLabel + ", " + vk;
      if (state.graphics.steamOverlayWarning) {
        gfxText += " (Steam Overlay advisory)";
      }
      gfxTone =
        state.graphics.activeWrapper === "UnknownExternalD3d9" || state.graphics.steamOverlayWarning
          ? "warn"
          : state.graphics.activeWrapper === "None"
            ? "info"
            : "ok";
    }
  }
  rows.push({
    label: "Graphics",
    status: gfxText,
    tone: gfxTone,
    btnText: "Manage",
    targetView: "graphics",
  });

  // Row 3: Outbound Firewall
  let fwText = "Checking...";
  let fwTone = "info";
  if (state.firewall) {
    if (state.firewall.state === "Enabled") {
      fwText = "Outbound block enabled";
      fwTone = "ok";
    } else if (state.firewall.state === "Disabled") {
      fwText = "Not blocked";
      fwTone = "warn";
    } else {
      fwText = "Unknown (Elevation Required)";
      fwTone = "info";
    }
  } else if (state.errors.firewall) {
    fwText = "Unavailable (probe failed)";
    fwTone = "err";
  } else if (envFailed || (!state.busy.init && !state.busy.dirPick)) {
    fwText = "Unavailable";
    fwTone = envFailed ? "err" : "warn";
  }
  rows.push({
    label: "Firewall",
    status: fwText,
    tone: fwTone,
    btnText: "Review",
    targetView: "preflight",
    onClickOverride: () => {
      if (!dom.btnFirewallEnable.disabled) {
        dom.btnFirewallEnable.focus();
      } else {
        dom.btnBrowseGameDir.focus();
      }
    },
  });

  // Row 4: Mod Staging
  let stgText = "Requires game folder";
  let stgTone = "muted";
  if (envFailed) {
    stgText = "Unavailable";
    stgTone = "err";
  } else if (hasGameDir) {
    if (!state.staging) {
      if (state.errors.staging) {
        stgText = "Unavailable (probe failed)";
        stgTone = "err";
      } else if (!state.busy.init && !state.busy.dirPick) {
        stgText = "Unavailable";
        stgTone = "warn";
      } else {
        stgText = "Checking...";
        stgTone = "info";
      }
    } else {
      const total = state.staging.allowlistedTargets.length;
      const staged = state.staging.entries.length;
      stgText = staged + " / " + total + " staged";
      stgTone = staged > 0 ? "ok" : "info";
    }
  }
  rows.push({
    label: "Mod Staging",
    status: stgText,
    tone: stgTone,
    btnText: "Open",
    targetView: "staging",
  });

  // Row 5: Game Tweaks
  let twkText = "Requires game folder";
  let twkTone = "muted";
  if (envFailed) {
    twkText = "Unavailable";
    twkTone = "err";
  } else if (hasGameDir) {
    const gt = state.gameTweaks;
    if (!gt) {
      if (state.errors.gameTweaks) {
        twkText = "Unavailable (probe failed)";
        twkTone = "err";
      } else if (!state.busy.init && !state.busy.dirPick) {
        twkText = "Unavailable";
        twkTone = "warn";
      } else {
        twkText = "Checking...";
        twkTone = "info";
      }
    } else if (
      gt.liveState === "DriftedResetToVanilla" ||
      gt.liveState === "DriftedUnknownExternal"
    ) {
      twkText = "Drifted (review needed)";
      twkTone = "warn";
    } else if (gt.hasActiveTweaks) {
      const n = countActiveGameTweaks(gt.appliedTweaks);
      twkText = n + (n === 1 ? " tweak active" : " tweaks active");
      twkTone = "ok";
    } else if (gt.liveState === "StagedModOnly") {
      twkText = "Staged mod (no tweaks)";
      twkTone = "info";
    } else if (gt.liveState === "Vanilla") {
      twkText = "Vanilla";
      twkTone = "info";
    } else {
      twkText = "Unknown (" + String(gt.liveState) + ")";
      twkTone = "warn";
    }
  }
  rows.push({
    label: "Game Tweaks",
    status: twkText,
    tone: twkTone,
    btnText: "Configure",
    targetView: "tweaks",
  });

  const trNodes = rows.map((row) => {
    const tr = document.createElement("tr");
    tr.appendChild(el("td", "", row.label));

    const statusTd = document.createElement("td");
    statusTd.appendChild(createBadge(row.status, row.tone));
    tr.appendChild(statusTd);

    const actionTd = document.createElement("td");
    const btn = el("button", "btn btn-secondary", row.btnText);
    btn.type = "button";
    btn.setAttribute("aria-label", row.btnText + " " + row.label);
    btn.addEventListener("click", () => {
      if (typeof row.onClickOverride === "function") {
        row.onClickOverride();
      } else {
        switchView(row.targetView, { focusView: true });
      }
    });
    actionTd.appendChild(btn);
    tr.appendChild(actionTd);

    return tr;
  });

  dom.readinessTbody.replaceChildren(...trNodes);
}

function renderFirewallSection(hasGameDir) {
  const fw = state.firewall;
  const envFailed = isEnvFailed();
  if (!fw) {
    if (state.errors.firewall) {
      setBadge(dom.firewallStateBadge, "Unavailable (probe failed)", "err");
    } else if (envFailed || (!state.busy.init && !state.busy.dirPick)) {
      setBadge(dom.firewallStateBadge, "Unavailable", envFailed ? "err" : "warn");
    } else {
      setBadge(dom.firewallStateBadge, "Checking...", "info");
    }
    dom.firewallRulesDetail.hidden = true;
  } else if (fw.state === "Enabled") {
    setBadge(dom.firewallStateBadge, "Enabled", "ok");
  } else if (fw.state === "Disabled") {
    setBadge(dom.firewallStateBadge, "Disabled", "warn");
  } else {
    setBadge(dom.firewallStateBadge, "Unknown (Elevation Required)", "info");
  }

  if (fw && Array.isArray(fw.rulesFound) && fw.rulesFound.length > 0) {
    dom.firewallRulesDetail.hidden = false;
    dom.firewallRulesDetail.textContent = "Detected rule: " + fw.rulesFound.join(", ");
  } else if (fw && fw.state === "UnknownRequiresElevation") {
    dom.firewallRulesDetail.hidden = false;
    dom.firewallRulesDetail.textContent =
      "Standard-user COM query returned E_ACCESSDENIED (0x80070005). Use UAC controls to apply or remove the rule.";
  } else {
    dom.firewallRulesDetail.hidden = true;
  }

  const busy = hasAnyBusyOperation();
  dom.btnFirewallEnable.disabled = !hasGameDir || busy;
  dom.btnFirewallDisable.disabled = busy;

  setButtonText(
    dom.btnFirewallEnable,
    state.busy.firewall && state.busy.firewallAction === "enable"
      ? "Waiting for UAC..."
      : "Block WRC4.exe outbound (UAC)"
  );
  setButtonText(
    dom.btnFirewallDisable,
    state.busy.firewall && state.busy.firewallAction === "disable"
      ? "Waiting for UAC..."
      : "Remove outbound block (UAC)"
  );

  renderNoticeSlot(dom.firewallNotice, state.notices.firewall);
}

function renderCpuSection() {
  const cpu = state.cpu;
  if (!cpu) {
    if (state.cpuError) {
      setBadge(dom.cpuTopologySummary, "Probe failed", "err");
      dom.cpuTopologyDetail.textContent =
        "Could not detect processor topology (" +
        state.cpuError.code +
        "): " +
        state.cpuError.message +
        " Using Windows default scheduling.";
    } else if (isEnvFailed()) {
      setBadge(dom.cpuTopologySummary, "Unavailable", "warn");
      dom.cpuTopologyDetail.textContent = "Environment detection failed; processor topology unavailable.";
    } else {
      setBadge(dom.cpuTopologySummary, "Probing...", "info");
      dom.cpuTopologyDetail.textContent = "Detecting processor topology...";
    }
  } else {
    if (cpu.isHybrid) {
      setBadge(
        dom.cpuTopologySummary,
        cpu.pCoreCount + " P / " + cpu.eCoreCount + " E (" + cpu.logicalCount + " logical)",
        "ok"
      );
      dom.cpuTopologyDetail.textContent =
        "Hybrid topology detected (" +
        cpu.pCoreCount +
        " P-cores, " +
        cpu.eCoreCount +
        " E-cores, " +
        cpu.logicalCount +
        " logical CPUs). Default: Soft P-core preference.";
    } else {
      setBadge(dom.cpuTopologySummary, cpu.logicalCount + " logical (Uniform)", "info");
      dom.cpuTopologyDetail.textContent =
        "Uniform CPU topology (" +
        cpu.logicalCount +
        " logical CPUs). Affinity pinning is locked to Windows default.";
    }
  }

  const isHybrid = Boolean(cpu && cpu.isHybrid);
  const hardCapOk = Boolean(cpu && cpu.isHybrid && cpu.hardCapSupported);

  for (const radio of dom.affinityRadios) {
    radio.checked = radio.value === state.affinityMode;
    if (radio.value === "Default") {
      radio.disabled = false;
    } else if (radio.value === "SoftPCores") {
      radio.disabled = !isHybrid;
    } else if (radio.value === "HardPCoresCap") {
      radio.disabled = !hardCapOk;
    }
  }

  if (isHybrid && !hardCapOk) {
    dom.affinityHardcapHint.textContent =
      "Unavailable on this system (requires single processor group with 64 or fewer logical CPUs).";
  } else if (!isHybrid) {
    dom.affinityHardcapHint.textContent = "Available only on hybrid P-core / E-core processors.";
  } else {
    dom.affinityHardcapHint.textContent =
      "Pins process affinity mask strictly to P-cores (single processor group, up to 64 logical CPUs).";
  }
}

function setSelectValueWithFallback(selectEl, rawValue, formatCustomLabel) {
  const value = String(rawValue);
  for (const staleOption of selectEl.querySelectorAll('option[data-custom="true"]')) {
    staleOption.remove();
  }
  const hasOption = Array.from(selectEl.options).some((opt) => opt.value === value);
  if (!hasOption) {
    const label = typeof formatCustomLabel === "function" ? formatCustomLabel(value) : "Custom (" + value + ")";
    const customOption = el("option", null, label);
    customOption.value = value;
    customOption.dataset.custom = "true";
    selectEl.appendChild(customOption);
  }
  selectEl.value = value;
}

function syncConfigFormFromDraft() {
  const d = state.configDraft;
  dom.cfgReadOnly.checked = Boolean(state.configReadOnlyDraft);
  dom.cfgWidth.value = String(d.width);
  dom.cfgHeight.value = String(d.height);
  dom.cfgRefreshRate.value = String(d.refreshRate);
  dom.cfgVideoDevice.value = String(d.videoDeviceId);
  setSelectValueWithFallback(dom.cfgMultisample, d.multisampleQuality, (v) => "Custom (" + v + ")");
  setSelectValueWithFallback(dom.cfgLanguageId, d.languageId, (v) => "Custom (ID " + v + ")");
  dom.cfgWideScreen.checked = Boolean(d.wideScreen);
  dom.cfgWindowed.checked = Boolean(d.windowed);
  dom.cfgTripleMonitor.checked = Boolean(d.tripleMonitor);
  dom.cfgVSync.checked = Boolean(d.vSync);
  dom.cfgAudioDevice.value = String(d.audioDeviceId);
  setSelectValueWithFallback(dom.cfgVoices, d.voices, (v) => "Custom (" + v + ")");
  setSelectValueWithFallback(dom.cfgSpeakers, d.speakers, (v) => "Custom (" + v + ")");
  dom.cfgMute.checked = Boolean(d.mute);
}

function renderConfigView() {
  const env = state.env;
  const envFailed = isEnvFailed();
  dom.configPathText.textContent = env ? env.configPath : envFailed ? "Unavailable" : "Detecting...";

  if (!env) {
    setBadge(dom.configFileBadge, envFailed ? "Unavailable" : "Pending", envFailed ? "err" : "info");
  } else if (!env.configExists) {
    setBadge(dom.configFileBadge, "Will create on save", "warn");
  } else if (env.configIsReadOnly) {
    setBadge(dom.configFileBadge, "Read-Only", "warn");
  } else {
    setBadge(dom.configFileBadge, "Writable", "ok");
  }

  renderNoticeSlot(dom.configNoticeSlot, state.notices.config);

  const showReadOnlyWarning =
    state.configReadOnlyDraft ||
    Boolean(env && env.configIsReadOnly) ||
    Boolean(state.lastConfigSave && state.lastConfigSave.readOnlyWarning);

  if (showReadOnlyWarning) {
    const asiBypassActive = Boolean(
      state.asi && state.asi.state === "InstalledManaged" && state.asi.skipStockDialog
    );
    const customMsg =
      state.lastConfigSave && state.lastConfigSave.readOnlyWarning
        ? state.lastConfigSave.readOnlyWarning
        : asiBypassActive
          ? "Read-Only active with Stock Dialog Bypass enabled: the launcher skips the stock WRC 4 setup dialog (avoiding CANNOTSAVECONFIG) while keeping Config.ini protected from game overwrites."
          : "Read-Only active: clicking Save or Play inside the stock WRC 4 setup dialog triggers CANNOTSAVECONFIG. Use this launcher to edit settings, enable Stock Dialog Bypass in Pre-Flight, or uncheck Read-Only.";
    dom.configReadonlyWarning.hidden = false;
    dom.configReadonlyWarning.replaceChildren(
      buildBannerElement({
        tone: "warn",
        title: "Read-Only protection notice (CANNOTSAVECONFIG)",
        text: customMsg,
      })
    );
  } else {
    dom.configReadonlyWarning.hidden = true;
    dom.configReadonlyWarning.replaceChildren();
  }

  const cloudMsg =
    (state.lastConfigSave && state.lastConfigSave.steamCloudWarning) ||
    (env && env.steamCloudWarning) ||
    (env && env.steamCloudActive
      ? "Steam Cloud (remotecache.vdf) is active for WRC 4 and may overwrite local Config.ini changes on launch or exit."
      : null);

  if (cloudMsg) {
    dom.configCloudWarning.hidden = false;
    dom.configCloudWarning.replaceChildren(
      buildBannerElement({
        tone: "warn",
        title: "Steam Cloud active",
        text: cloudMsg,
      })
    );
  } else {
    dom.configCloudWarning.hidden = true;
    dom.configCloudWarning.replaceChildren();
  }

  renderConfigTuningAdvisory();

  const anyBusy = hasAnyBusyOperation();
  dom.btnOpenConfigDir.disabled = !env || anyBusy;
  dom.btnSaveConfig.disabled = anyBusy;
  setButtonText(dom.btnSaveConfig, state.busy.configSave ? "Saving Config.ini..." : "Save Config.ini");
  dom.btnResetConfig.disabled = anyBusy;
}

function renderConfigTuningAdvisory() {
  const msaa = Number(dom.cfgMultisample.value);
  const voices = Number(dom.cfgVoices.value);
  const reasons = [];

  if (Number.isFinite(msaa) && msaa >= 2) {
    reasons.push("MSAA (" + msaa + "x) can reduce frame pacing under DXVK compared to Off (0).");
  }
  if (Number.isFinite(voices) && voices < 32) {
    reasons.push("Voices below 32 (" + voices + ") may drop engine or co-driver audio channels.");
  }

  if (reasons.length > 0) {
    dom.configTuningAdvisory.hidden = false;
    dom.configTuningAdvisory.replaceChildren(
      buildBannerElement({
        tone: "warn",
        title: "Config.ini tuning advisory",
        text: reasons.join(" "),
      })
    );
  } else {
    dom.configTuningAdvisory.hidden = true;
    dom.configTuningAdvisory.replaceChildren();
  }
}

function findMatchingGpuIndex(gpus, selectedGpu) {
  if (!selectedGpu || !Array.isArray(gpus)) {
    return -1;
  }
  if (selectedGpu.deviceUuid) {
    const byUuid = gpus.findIndex((gpu) => gpu.deviceUuid === selectedGpu.deviceUuid);
    if (byUuid !== -1) {
      return byUuid;
    }
  }
  return gpus.findIndex((gpu) => gpu.deviceName === selectedGpu.deviceName);
}

function formatGpuOptionLabel(gpu) {
  const kind = gpu.isDiscrete ? "Discrete" : "Integrated";
  const parts = [kind];
  if (gpu.apiVersion) {
    parts.push("Vulkan " + gpu.apiVersion);
  }
  if (gpu.nameAmbiguous) {
    parts.push("duplicate name");
  }
  return gpu.deviceName + " (" + parts.join(", ") + ")";
}

function syncGraphicsPreferencesControls() {
  const gfx = state.graphics;
  const gpus = gfx && Array.isArray(gfx.gpus) ? gfx.gpus : [];
  const selectedGpu = gfx && gfx.selectedGpu ? gfx.selectedGpu : null;
  const showGpuField = Boolean(gfx) && (gpus.length > 1 || selectedGpu !== null);

  dom.dxvkGpuField.hidden = !showGpuField;

  const options = [];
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
        selectedGpu.deviceName + " (Unavailable — reset to Auto)"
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

function syncDxvkFormFromDraft() {
  const d = state.dxvkDraft;
  dom.dxvkMaxFps.value = String(d.maxFrameRate);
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

function renderDxvkFpsAdvisory() {
  const raw = dom.dxvkMaxFps.value.trim();
  const fps = raw === "" ? NaN : Number(raw);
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

function renderGraphicsView() {
  const hasGameDir = Boolean(state.env && state.env.gameDir);
  const envFailed = isEnvFailed();
  const gfx = state.graphics;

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
    setBadge(dom.gfxVulkanBadge, "Unavailable", "err");
    dom.gfxGpuName.textContent = "Unavailable (environment detection failed)";
    dom.gfxVulkanVersion.textContent = "Unavailable";
    dom.gfxRecommendedDxvk.textContent = "Unavailable";
    setBadge(dom.gfxActiveWrapper, "Unavailable", "err");
    dom.btnRemoveWrapper.hidden = true;
    dom.gfxVulkanAdvisory.hidden = true;
  } else if (!hasGameDir) {
    setBadge(dom.gfxVulkanBadge, "Needs game folder", "muted");
    dom.gfxGpuName.textContent = "Select the WRC 4 folder first";
    dom.gfxVulkanVersion.textContent = "Not probed";
    dom.gfxRecommendedDxvk.textContent = "None";
    setBadge(dom.gfxActiveWrapper, "Unavailable", "muted");
    dom.btnRemoveWrapper.hidden = true;
    dom.gfxVulkanAdvisory.hidden = true;
  } else if (!gfx) {
    if (state.errors.graphics) {
      setBadge(dom.gfxVulkanBadge, "Unavailable (probe failed)", "err");
      dom.gfxGpuName.textContent = "Unavailable";
      dom.gfxVulkanVersion.textContent = "Unavailable";
      dom.gfxRecommendedDxvk.textContent = "Unavailable";
      setBadge(dom.gfxActiveWrapper, "Unavailable", "err");
    } else {
      setBadge(dom.gfxVulkanBadge, "Probing...", "info");
      dom.gfxGpuName.textContent = "Probing...";
      dom.gfxVulkanVersion.textContent = "Probing...";
      dom.gfxRecommendedDxvk.textContent = "Pending";
      setBadge(dom.gfxActiveWrapper, "Pending", "info");
    }
    dom.btnRemoveWrapper.hidden = true;
    dom.gfxVulkanAdvisory.hidden = true;
  } else {
    if (gfx.vulkanStatus === "Available") {
      setBadge(dom.gfxVulkanBadge, "Vulkan available", "ok");
    } else if (gfx.vulkanStatus === "VulkanUnavailable") {
      setBadge(dom.gfxVulkanBadge, "Vulkan unavailable", "warn");
    } else {
      setBadge(dom.gfxVulkanBadge, "Probe failed", "err");
    }

    dom.gfxGpuName.textContent = gfx.gpuName || "Not detected";
    dom.gfxVulkanVersion.textContent = gfx.vulkanApiVersion || "Not detected";
    dom.gfxRecommendedDxvk.textContent =
      gfx.recommendedDxvk === "V3_2"
        ? "DXVK v3.2 (Vulkan 1.4+)"
        : gfx.recommendedDxvk === "V2_7_1"
          ? "DXVK v2.7.1 (Vulkan 1.3)"
          : "None (use dgVoodoo2 or native D3D9)";

    const wrapperLabel = formatActiveWrapper(gfx.activeWrapper);
    const wrapperTone =
      gfx.activeWrapper === "None"
        ? "muted"
        : gfx.activeWrapper === "UnknownExternalD3d9"
          ? "warn"
          : "ok";
    setBadge(dom.gfxActiveWrapper, wrapperLabel, wrapperTone);
    dom.btnRemoveWrapper.hidden = gfx.activeWrapper === "None";

    if (gfx.vulkanStatus !== "Available" || gfx.recommendedDxvk === null) {
      dom.gfxVulkanAdvisory.hidden = false;
      dom.gfxVulkanAdvisory.replaceChildren(
        buildBannerElement({
          tone: "info",
          title: "Vulkan unavailable or unsupported for DXVK",
          text: "Use dgVoodoo2 local x86 import below or keep native Direct3D 9 instead of DXVK.",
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

  const busyAnyGfx = !hasGameDir || hasAnyBusyOperation();

  syncGraphicsPreferencesControls();

  dom.btnOpenDxvkLog.disabled = busyAnyGfx;
  dom.btnRemoveWrapper.disabled = busyAnyGfx;
  setButtonText(dom.btnRemoveWrapper, state.busy.wrapperRemove ? "Removing..." : "Remove wrapper");

  for (const radio of dom.dxvkVersionRadios) {
    radio.disabled = busyAnyGfx;
  }
  dom.dxvkPreferredGpu.disabled = busyAnyGfx;
  dom.dxvkMaxFps.disabled = busyAnyGfx;
  dom.dxvkPresentInterval.disabled = busyAnyGfx;
  dom.dxvkGpl.disabled = busyAnyGfx;
  dom.dxvkHud.disabled = busyAnyGfx;
  dom.dxvkSamplerAnisotropy.disabled = busyAnyGfx;
  dom.dxvkDpiAware.disabled = busyAnyGfx;
  dom.dxvkAllowFse.disabled = busyAnyGfx;
  renderDxvkFpsAdvisory();

  dom.btnInstallDxvk.disabled = busyAnyGfx;
  setButtonText(
    dom.btnInstallDxvk,
    state.busy.dxvkInstall ? "Downloading and verifying SHA-256..." : "Install DXVK"
  );

  dom.btnSaveDxvkConf.disabled = busyAnyGfx;
  setButtonText(dom.btnSaveDxvkConf, state.busy.dxvkConfSave ? "Saving..." : "Save dxvk.conf");

  dom.btnPickDgVoodooDll.disabled = busyAnyGfx;
  dom.btnPickDgVoodooConf.disabled = busyAnyGfx;
  dom.btnClearDgVoodooConf.disabled = busyAnyGfx;
  dom.btnImportDgVoodoo.disabled = busyAnyGfx;
  setButtonText(dom.btnImportDgVoodoo, state.busy.dgVoodooImport ? "Importing..." : "Import dgVoodoo2");
}

function renderStagingView(focusTarget) {
  const hasGameDir = Boolean(state.env && state.env.gameDir);
  const envFailed = isEnvFailed();
  const staging = state.staging;

  renderNoticeSlot(dom.stagingNoticeSlot, state.notices.staging);

  if (!hasGameDir || !staging) {
    if (envFailed) {
      setBadge(dom.stagingCountBadge, "Unavailable", "err");
    } else if (hasGameDir && state.errors.staging) {
      setBadge(dom.stagingCountBadge, "Unavailable (probe failed)", "err");
    } else {
      setBadge(dom.stagingCountBadge, "0 / 0 staged", "muted");
    }
    dom.stagingDirText.textContent = "Not available";
    dom.stagingBackupText.textContent = "Not available";
    setButtonText(dom.scopeAll, "All (0)");
    setButtonText(dom.scopeStaged, "Staged (0)");
    setButtonText(dom.scopeRoot, "Root (0)");
    setButtonText(dom.scopeTracks, "Tracks (0)");
    dom.stagingSearch.disabled = true;
    for (const pill of dom.scopeButtons) {
      pill.disabled = true;
      const isActive = pill.dataset.scope === state.stagingScope;
      pill.classList.toggle("is-active", isActive);
      pill.setAttribute("aria-pressed", String(isActive));
    }
    dom.stagingTbody.replaceChildren();
    dom.stagingEmptyState.hidden = false;
    dom.stagingEmptyState.textContent = envFailed
      ? "Environment detection failed; mod staging unavailable."
      : hasGameDir && state.errors.staging
        ? "Could not load .MIX staging targets."
        : hasGameDir
          ? "Loading .MIX staging targets..."
          : "Select your WRC 4 folder in Pre-Flight to manage .MIX mod staging.";
    return;
  }

  dom.stagingSearch.disabled = false;
  for (const pill of dom.scopeButtons) {
    pill.disabled = false;
    const isActive = pill.dataset.scope === state.stagingScope;
    pill.classList.toggle("is-active", isActive);
    pill.setAttribute("aria-pressed", String(isActive));
  }

  const entryByTarget = new Map();
  for (const entry of staging.entries) {
    entryByTarget.set(entry.relativePath, entry);
  }

  const totalCount = staging.allowlistedTargets.length;
  const stagedCount = staging.entries.length;
  const tracksCount = staging.allowlistedTargets.filter((t) => isTrackTarget(t)).length;
  const rootCount = totalCount - tracksCount;

  setBadge(dom.stagingCountBadge, stagedCount + " / " + totalCount + " staged", stagedCount > 0 ? "ok" : "info");
  dom.stagingDirText.textContent = staging.stagingDir;
  dom.stagingBackupText.textContent = staging.backupDir;

  setButtonText(dom.scopeAll, "All (" + totalCount + ")");
  setButtonText(dom.scopeStaged, "Staged (" + stagedCount + ")");
  setButtonText(dom.scopeRoot, "Root (" + rootCount + ")");
  setButtonText(dom.scopeTracks, "Tracks (" + tracksCount + ")");

  const needle = state.stagingFilterText.trim().toLowerCase();
  const filteredTargets = staging.allowlistedTargets.filter((target) => {
    if (state.stagingScope === "staged" && !entryByTarget.has(target)) {
      return false;
    }
    if (state.stagingScope === "root" && isTrackTarget(target)) {
      return false;
    }
    if (state.stagingScope === "tracks" && !isTrackTarget(target)) {
      return false;
    }
    if (needle && !target.toLowerCase().includes(needle)) {
      return false;
    }
    return true;
  });

  if (filteredTargets.length === 0) {
    dom.stagingTbody.replaceChildren();
    dom.stagingEmptyState.hidden = false;
    dom.stagingEmptyState.textContent = "No .MIX targets match the current filter.";
    return;
  }

  dom.stagingEmptyState.hidden = true;
  const isBusyRowLock = hasAnyBusyOperation();

  let pendingFocusNode = null;
  const rowNodes = filteredTargets.map((targetPath) => {
    const entry = entryByTarget.get(targetPath) || null;
    const isRowWorking = state.busy.stagingTarget === targetPath;
    const isConfirmingRestore = state.pendingRestoreTarget === targetPath;

    const tr = document.createElement("tr");

    // Target
    tr.appendChild(el("td", "mono", targetPath));

    // State
    const stateTd = document.createElement("td");
    const isDataMixRow = targetPath.toLowerCase() === "data.mix";
    const gt = isDataMixRow ? state.gameTweaks : null;
    const isTweakedLive = Boolean(gt && gt.hasActiveTweaks && gt.liveState === "Tweaked");
    const isTweaksDrifted = Boolean(
      gt &&
        (gt.liveState === "DriftedResetToVanilla" ||
          gt.liveState === "DriftedUnknownExternal")
    );
    const primaryBadge = entry ? createBadge("Staged", "ok") : createBadge("Vanilla", "muted");
    if (isTweakedLive) {
      const activeTweaksCount = countActiveGameTweaks(gt.appliedTweaks);
      const stack = el("div", "staging-state-stack");
      stack.appendChild(primaryBadge);
      const tweaksBadge = createBadge(
        "+" + activeTweaksCount + (activeTweaksCount === 1 ? " tweak" : " tweaks"),
        "info"
      );
      tweaksBadge.title = "Active Game Tweaks are composed onto Data.mix.";
      stack.appendChild(tweaksBadge);
      stateTd.appendChild(stack);
    } else if (isTweaksDrifted) {
      const stack = el("div", "staging-state-stack");
      stack.appendChild(primaryBadge);
      const driftedBadge = createBadge("Tweaks drifted", "warn");
      driftedBadge.title = "Live Data.mix drifted from expected Game Tweaks checksum.";
      stack.appendChild(driftedBadge);
      stateTd.appendChild(stack);
    } else {
      stateTd.appendChild(primaryBadge);
    }
    tr.appendChild(stateTd);

    // Deploy mode
    const modeTd = document.createElement("td");
    if (!entry) {
      modeTd.appendChild(el("span", "caption-text", "—"));
    } else if (entry.deployMode === "Hardlink") {
      modeTd.appendChild(createBadge("Hardlink", "ok"));
    } else {
      const copyBadge = createBadge("Copy", "warn");
      copyBadge.title = "Copied instead of hardlinked (cross-volume or non-NTFS filesystem)";
      modeTd.appendChild(copyBadge);
    }
    tr.appendChild(modeTd);

    // SHA-256
    const hashTd = document.createElement("td");
    if (!entry) {
      hashTd.appendChild(el("span", "caption-text", "—"));
    } else {
      const hashSpan = el("span", "staging-hash", entry.deployedSha256.slice(0, 12));
      hashSpan.title =
        "Deployed SHA-256: " + entry.deployedSha256 + "\nVanilla SHA-256: " + entry.vanillaSha256;
      hashTd.appendChild(hashSpan);
    }
    tr.appendChild(hashTd);

    // Actions
    const actionsTd = document.createElement("td");
    const actionGroup = el("div", "inline-actions");

    if (isConfirmingRestore && entry) {
      const confirmBtn = el("button", "btn btn-danger", isRowWorking ? "Restoring..." : "Confirm restore");
      confirmBtn.type = "button";
      confirmBtn.disabled = isBusyRowLock;
      confirmBtn.setAttribute("aria-label", "Confirm restore vanilla " + targetPath);
      confirmBtn.addEventListener("click", () => handleRestoreVanilla(targetPath));

      const cancelBtn = el("button", "btn btn-secondary", "Cancel");
      cancelBtn.type = "button";
      cancelBtn.disabled = isBusyRowLock;
      cancelBtn.setAttribute("aria-label", "Cancel restore for " + targetPath);
      cancelBtn.addEventListener("click", () => {
        state.pendingRestoreTarget = null;
        renderStagingView({ path: targetPath, role: "restore" });
      });

      if (focusTarget && focusTarget.path === targetPath && focusTarget.role === "cancel") {
        pendingFocusNode = cancelBtn;
      }

      actionGroup.appendChild(confirmBtn);
      actionGroup.appendChild(cancelBtn);
    } else {
      const stageBtn = el("button", "btn btn-secondary", isRowWorking ? "Working..." : "Stage mod...");
      stageBtn.type = "button";
      stageBtn.disabled = isBusyRowLock;
      stageBtn.setAttribute("aria-label", "Stage mod for " + targetPath);
      stageBtn.addEventListener("click", () => handleStageModFile(targetPath));
      actionGroup.appendChild(stageBtn);

      if (focusTarget && focusTarget.path === targetPath && focusTarget.role === "stage") {
        pendingFocusNode = stageBtn;
      }

      if (entry) {
        const restoreBtn = el("button", "btn btn-secondary", "Restore vanilla");
        restoreBtn.type = "button";
        restoreBtn.disabled = isBusyRowLock;
        restoreBtn.setAttribute("aria-label", "Restore vanilla " + targetPath);
        restoreBtn.addEventListener("click", () => {
          state.pendingRestoreTarget = targetPath;
          renderStagingView({ path: targetPath, role: "cancel" });
        });
        if (focusTarget && focusTarget.path === targetPath && focusTarget.role === "restore") {
          pendingFocusNode = restoreBtn;
        }
        actionGroup.appendChild(restoreBtn);
      }
    }

    actionsTd.appendChild(actionGroup);
    tr.appendChild(actionsTd);

    return tr;
  });

  dom.stagingTbody.replaceChildren(...rowNodes);
  if (pendingFocusNode && !pendingFocusNode.disabled) {
    pendingFocusNode.focus();
  }
}

function normalizeGameTweaksConfig(raw) {
  const src = raw && typeof raw === "object" ? raw : {};
  const shadow =
    src.shadowQuality === "Off" ||
    src.shadowQuality === "Low" ||
    src.shadowQuality === "Stock" ||
    src.shadowQuality === "High"
      ? src.shadowQuality
      : "Stock";
  return {
    skipIntro: Boolean(src.skipIntro),
    disableBloom: Boolean(src.disableBloom),
    disableDof: Boolean(src.disableDof),
    disableMotionBlur: Boolean(src.disableMotionBlur),
    disableLensFlare: Boolean(src.disableLensFlare),
    disableVignetting: Boolean(src.disableVignetting),
    shadowQuality: shadow,
    disableWaterDrops: Boolean(src.disableWaterDrops),
    cleanCar: Boolean(src.cleanCar),
  };
}

function areGameTweaksEqual(a, b) {
  const left = normalizeGameTweaksConfig(a);
  const right = normalizeGameTweaksConfig(b);
  return (
    left.skipIntro === right.skipIntro &&
    left.disableBloom === right.disableBloom &&
    left.disableDof === right.disableDof &&
    left.disableMotionBlur === right.disableMotionBlur &&
    left.disableLensFlare === right.disableLensFlare &&
    left.disableVignetting === right.disableVignetting &&
    left.shadowQuality === right.shadowQuality &&
    left.disableWaterDrops === right.disableWaterDrops &&
    left.cleanCar === right.cleanCar
  );
}

function countActiveGameTweaks(cfg) {
  const c = normalizeGameTweaksConfig(cfg);
  return (
    Number(c.skipIntro) +
    Number(c.disableBloom) +
    Number(c.disableDof) +
    Number(c.disableMotionBlur) +
    Number(c.disableLensFlare) +
    Number(c.disableVignetting) +
    Number(c.shadowQuality !== "Stock") +
    Number(c.disableWaterDrops) +
    Number(c.cleanCar)
  );
}

function isGameTweaksVanilla(cfg) {
  return countActiveGameTweaks(cfg) === 0;
}

function isGameTweaksDirty() {
  if (!state.gameTweaks) {
    return !areGameTweaksEqual(state.gameTweaksDraft, DEFAULT_GAME_TWEAKS);
  }
  return !areGameTweaksEqual(state.gameTweaksDraft, state.gameTweaks.appliedTweaks);
}

function syncGameTweaksFormFromDraft() {
  const d = normalizeGameTweaksConfig(state.gameTweaksDraft);
  dom.tweakSkipIntro.checked = d.skipIntro;
  dom.tweakNoWaterDrops.checked = d.disableWaterDrops;
  dom.tweakCleanCar.checked = d.cleanCar;
  dom.tweakNoBloom.checked = d.disableBloom;
  dom.tweakNoDof.checked = d.disableDof;
  dom.tweakNoMotionBlur.checked = d.disableMotionBlur;
  dom.tweakNoLensFlare.checked = d.disableLensFlare;
  dom.tweakNoVignetting.checked = d.disableVignetting;
  for (const radio of dom.tweakShadowRadios) {
    radio.checked = radio.value === d.shadowQuality;
  }
}

function readGameTweaksFromForm() {
  const checkedShadow = dom.tweakShadowRadios.find((r) => r.checked);
  return normalizeGameTweaksConfig({
    skipIntro: dom.tweakSkipIntro.checked,
    disableWaterDrops: dom.tweakNoWaterDrops.checked,
    cleanCar: dom.tweakCleanCar.checked,
    disableBloom: dom.tweakNoBloom.checked,
    disableDof: dom.tweakNoDof.checked,
    disableMotionBlur: dom.tweakNoMotionBlur.checked,
    disableLensFlare: dom.tweakNoLensFlare.checked,
    disableVignetting: dom.tweakNoVignetting.checked,
    shadowQuality: checkedShadow ? checkedShadow.value : "Stock",
  });
}

function formatTweaksBaseSource(baseSource) {
  if (baseSource === "StagedMod") {
    return "Staged external Data.mix mod (04 Mod Staging)";
  }
  return "Vanilla Data.mix (Build 206910)";
}

function formatTweaksDeployMode(deployMode) {
  if (deployMode === "Hardlink") {
    return "Hardlink";
  }
  if (deployMode === "Copy") {
    return "Copy";
  }
  return "None";
}

function formatTweaksLiveStateBadge(status) {
  if (status.liveState === "Tweaked") {
    const n = countActiveGameTweaks(status.appliedTweaks);
    return {
      text: "Tweaked (" + n + (n === 1 ? " active)" : " active)"),
      tone: "ok",
    };
  }
  if (status.liveState === "StagedModOnly") {
    return { text: "Staged mod (no tweaks)", tone: "info" };
  }
  if (status.liveState === "DriftedResetToVanilla") {
    return { text: "Drifted (Vanilla on disk)", tone: "warn" };
  }
  if (status.liveState === "DriftedUnknownExternal") {
    return { text: "Drifted (External Data.mix)", tone: "warn" };
  }
  if (status.liveState === "Vanilla") {
    return { text: "Vanilla", tone: "muted" };
  }
  return { text: "Unknown (" + String(status.liveState) + ")", tone: "warn" };
}

function renderGameTweaksView() {
  const hasGameDir = Boolean(state.env && state.env.gameDir);
  const envFailed = isEnvFailed();
  const status = state.gameTweaks;
  const anyBusy = hasAnyBusyOperation();
  const dirty = hasGameDir && !envFailed && isGameTweaksDirty();

  dom.navTweaksDirtyDot.hidden = !dirty;
  renderNoticeSlot(dom.tweaksNoticeSlot, state.notices.gameTweaks);

  const isDrifted = Boolean(
    status &&
      (status.liveState === "DriftedResetToVanilla" ||
        status.liveState === "DriftedUnknownExternal")
  );

  // Banner priority: show drift recovery first; suppress SHA_DATAMIX_MODIFIED when drifted
  // (especially DriftedResetToVanilla where live Data.mix on disk is currently vanilla).
  if (hasGameDir && !envFailed && isDrifted) {
    const isVanillaDrift = status.liveState === "DriftedResetToVanilla";
    const actions = [];
    if (status.hasActiveTweaks) {
      actions.push({
        label: "Re-apply tweaks",
        disabled: anyBusy,
        onClick: () => handleApplyGameTweaks(null, status.appliedTweaks),
      });
    }
    if (status.hasActiveTweaks || status.vanillaBackupExists || status.baseSource === "StagedMod") {
      actions.push({
        label: "Reset to Vanilla",
        disabled: anyBusy,
        onClick: handleResetGameTweaks,
      });
    }
    dom.tweaksDriftBanner.hidden = false;
    dom.tweaksDriftBanner.replaceChildren(
      buildBannerElement({
        tone: "warn",
        title: isVanillaDrift
          ? "Live Data.mix was reset to vanilla externally"
          : "Live Data.mix differs from expected launcher checksum",
        text: isVanillaDrift
          ? "Steam Verify or another tool restored vanilla Data.mix on disk. Re-apply your saved tweaks or clear the tweaks manifest with Reset to Vanilla."
          : "Data.mix in the game folder was modified outside WRC 4 Launcher. Re-apply your tweaks over the base archive or restore vanilla.",
        detail:
          status.liveSha256 && status.expectedSha256
            ? "Live: " +
              status.liveSha256.slice(0, 16) +
              "... | Expected: " +
              status.expectedSha256.slice(0, 16) +
              "..."
            : null,
        actions,
      })
    );
    dom.tweaksShaBanner.hidden = true;
    dom.tweaksShaBanner.replaceChildren();
  } else if (hasGameDir && !envFailed && status && status.shaDataMixWarning) {
    dom.tweaksDriftBanner.hidden = true;
    dom.tweaksDriftBanner.replaceChildren();
    dom.tweaksShaBanner.hidden = false;
    dom.tweaksShaBanner.replaceChildren(
      buildBannerElement({
        tone: "info",
        title: "One-time SHA_DATAMIX_MODIFIED menu notice",
        text: "WRC 4 displays a dismissible SHA_DATAMIX_MODIFIED popup in the main menu whenever Data.mix differs from stock. Dismiss it once in-game; car physics and handling (DATA\\PHYSICS\\*) remain completely vanilla.",
      })
    );
  } else {
    dom.tweaksDriftBanner.hidden = true;
    dom.tweaksDriftBanner.replaceChildren();
    dom.tweaksShaBanner.hidden = true;
    dom.tweaksShaBanner.replaceChildren();
  }

  if (envFailed) {
    setBadge(dom.tweaksStateBadge, "Unavailable", "err");
    dom.tweaksBaseSource.textContent = "Unavailable";
    dom.tweaksActiveCount.textContent = "0";
    dom.tweaksDeployMode.textContent = "Unavailable";
    dom.tweaksLiveSha.textContent = "Unavailable";
    dom.tweaksExpectedSha.textContent = "Unavailable";
    dom.tweaksComposedPath.textContent = "Unavailable";
    dom.tweaksManifestPath.textContent = "Unavailable";
  } else if (!hasGameDir) {
    setBadge(dom.tweaksStateBadge, "Requires game folder", "muted");
    dom.tweaksBaseSource.textContent = "Select WRC 4 folder in Pre-Flight";
    dom.tweaksActiveCount.textContent = "0";
    dom.tweaksDeployMode.textContent = "None";
    dom.tweaksLiveSha.textContent = "Unavailable";
    dom.tweaksExpectedSha.textContent = "Unavailable";
    dom.tweaksComposedPath.textContent = "Unavailable";
    dom.tweaksManifestPath.textContent = "Unavailable";
  } else if (!status) {
    setBadge(
      dom.tweaksStateBadge,
      state.errors.gameTweaks ? "Unavailable (probe failed)" : "Checking...",
      state.errors.gameTweaks ? "err" : "info"
    );
    dom.tweaksBaseSource.textContent = state.errors.gameTweaks ? "Unavailable" : "Checking...";
    dom.tweaksActiveCount.textContent = "0";
    dom.tweaksDeployMode.textContent = "None";
    dom.tweaksLiveSha.textContent = "Unavailable";
    dom.tweaksExpectedSha.textContent = "Unavailable";
    dom.tweaksComposedPath.textContent = "Unavailable";
    dom.tweaksManifestPath.textContent = "Unavailable";
  } else {
    const badgeMeta = formatTweaksLiveStateBadge(status);
    setBadge(dom.tweaksStateBadge, badgeMeta.text, badgeMeta.tone);
    dom.tweaksBaseSource.textContent = formatTweaksBaseSource(status.baseSource);
    const activeCount = countActiveGameTweaks(status.appliedTweaks);
    dom.tweaksActiveCount.textContent = String(activeCount);
    dom.tweaksDeployMode.textContent = formatTweaksDeployMode(status.deployMode);
    dom.tweaksLiveSha.textContent = status.liveSha256 || "Missing";
    dom.tweaksExpectedSha.textContent = status.expectedSha256 || "None";
    dom.tweaksComposedPath.textContent = status.composedPath || "Unavailable";
    dom.tweaksManifestPath.textContent = status.manifestPath || "Unavailable";
  }

  const controlsDisabled = envFailed || !hasGameDir || !status || anyBusy;
  const checkboxInputs = [
    dom.tweakSkipIntro,
    dom.tweakNoWaterDrops,
    dom.tweakCleanCar,
    dom.tweakNoBloom,
    dom.tweakNoDof,
    dom.tweakNoMotionBlur,
    dom.tweakNoLensFlare,
    dom.tweakNoVignetting,
  ];
  for (const input of checkboxInputs) {
    input.disabled = controlsDisabled;
  }
  for (const radio of dom.tweakShadowRadios) {
    radio.disabled = controlsDisabled;
  }

  if (dirty) {
    setBadge(dom.tweaksDirtyPill, "Pending changes", "warn");
  } else if (status && status.hasActiveTweaks) {
    const n = countActiveGameTweaks(status.appliedTweaks);
    setBadge(dom.tweaksDirtyPill, "Applied (" + n + ")", "ok");
  } else {
    setBadge(dom.tweaksDirtyPill, "Vanilla", "muted");
  }

  const canReset = Boolean(status && (status.hasActiveTweaks || isDrifted));
  dom.btnApplyTweaks.disabled = controlsDisabled || (!dirty && !isDrifted);
  dom.btnDiscardTweaks.disabled = controlsDisabled || !dirty;
  dom.btnResetTweaks.disabled = controlsDisabled || !canReset;

  setButtonText(
    dom.btnApplyTweaks,
    state.busy.gameTweaks && state.busy.gameTweaksAction === "apply"
      ? "Patching Data.mix..."
      : "Apply Tweaks"
  );
  setButtonText(
    dom.btnResetTweaks,
    state.busy.gameTweaks && state.busy.gameTweaksAction === "reset"
      ? "Restoring..."
      : "Reset to Vanilla"
  );
}

function applyGraphicsProbeResult(gfxStatus) {
  state.graphics = gfxStatus;
  if (gfxStatus.dxvkConfig) {
    state.dxvkDraft = cloneData(gfxStatus.dxvkConfig);
  } else {
    state.dxvkDraft = cloneData(DEFAULT_DXVK_SETTINGS);
  }
  if (isDxvkWrapper(gfxStatus.activeWrapper)) {
    state.selectedDxvkVersion = gfxStatus.activeWrapper.Dxvk.version;
  } else if (gfxStatus.recommendedDxvk === "V3_2" || gfxStatus.recommendedDxvk === "V2_7_1") {
    state.selectedDxvkVersion = gfxStatus.recommendedDxvk;
  } else {
    state.selectedDxvkVersion = "V2_7_1";
  }
  syncDxvkFormFromDraft();
}

function applyCpuTopologyResult(cpu) {
  state.cpu = cpu;
  if (!cpu.isHybrid) {
    state.affinityMode = "Default";
    return;
  }
  if (!state.affinityUserSelected) {
    state.affinityMode = cpu.defaultMode === "SoftCpuSets" ? "SoftPCores" : "Default";
    return;
  }
  if (state.affinityMode === "HardPCoresCap" && !cpu.hardCapSupported) {
    state.affinityMode = "SoftPCores";
  }
}

async function initializeApp() {
  if (hasAnyBusyOperation()) {
    return;
  }
  state.busy.init = true;
  state.env = null;
  state.config = null;
  state.configDraft = cloneData(DEFAULT_WRC4_CONFIG);
  state.configReadOnlyDraft = false;
  state.lastConfigSave = null;
  state.graphics = null;
  state.dxvkDraft = cloneData(DEFAULT_DXVK_SETTINGS);
  state.selectedDxvkVersion = "V2_7_1";
  state.firewall = null;
  state.asi = null;
  state.cpu = null;
  state.cpuError = null;
  state.postLaunchBehavior = "KeepOpen";
  state.saveSnapshots = null;
  state.staging = null;
  state.gameTweaks = null;
  state.gameTweaksDraft = cloneData(DEFAULT_GAME_TWEAKS);
  state.launchResult = null;
  state.pendingRestoreTarget = null;
  state.errors = {
    env: null,
    config: null,
    firewall: null,
    asi: null,
    graphics: null,
    staging: null,
    saveSnapshots: null,
    gameTweaks: null,
  };
  state.notices.global = null;
  state.notices.dir = null;
  state.notices.config = null;
  state.notices.graphics = null;
  state.notices.firewall = null;
  state.notices.asi = null;
  state.notices.postLaunch = null;
  state.notices.saveSnapshots = null;
  state.notices.launch = null;
  state.notices.staging = null;
  state.notices.gameTweaks = null;
  syncConfigFormFromDraft();
  syncDxvkFormFromDraft();
  syncGameTweaksFormFromDraft();
  renderAll();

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
    state.busy.init = false;
    renderAll();
    return;
  }

  state.postLaunchBehavior = state.env.postLaunchBehavior || "KeepOpen";
  state.configReadOnlyDraft = Boolean(state.env.configIsReadOnly);
  const hasGameDir = Boolean(state.env.gameDir);

  if (!hasGameDir) {
    state.graphics = null;
    state.staging = null;
    state.asi = null;
    state.gameTweaks = null;
    state.gameTweaksDraft = cloneData(DEFAULT_GAME_TWEAKS);
    syncGameTweaksFormFromDraft();
  }

  const [cfgRes, fwRes, cpuRes, saveSnapshotsRes, gfxRes, stgRes, asiRes, twkRes] =
    await Promise.allSettled([
      api.readConfigIni(),
      api.queryFirewallStatus(),
      api.probeCpuTopology(),
      api.listSaveSnapshots(),
      hasGameDir ? api.probeGraphicsStatus() : Promise.resolve(null),
      hasGameDir ? api.getStagingStatus() : Promise.resolve(null),
      hasGameDir ? api.getAsiStatus() : Promise.resolve(null),
      hasGameDir ? api.getGameTweaksStatus() : Promise.resolve(null),
    ]);

  if (cfgRes.status === "fulfilled") {
    state.config = cfgRes.value;
    state.configDraft = cloneData(cfgRes.value);
    state.errors.config = null;
    state.notices.config = null;
  } else {
    const err = normalizeError(cfgRes.reason);
    if (err.code === "CONFIG_NOT_FOUND") {
      state.config = null;
      state.configDraft = cloneData(DEFAULT_WRC4_CONFIG);
      state.errors.config = null;
      state.notices.config = {
        tone: "info",
        title: "Config.ini not found",
        text: "Default settings (800x600 at 60 Hz) are loaded. Saving will create Config.ini and an immutable baseline at %APPDATA%\\WRC4-Launcher\\backups\\Config.ini.bak (outside Steam Auto-Cloud).",
        detail: err.detail,
      };
    } else {
      state.config = null;
      state.configDraft = cloneData(DEFAULT_WRC4_CONFIG);
      state.errors.config = err;
      state.notices.config = {
        tone: "err",
        title: "Could not read Config.ini (" + err.code + ")",
        text: err.message,
        detail: err.detail,
      };
    }
  }
  syncConfigFormFromDraft();

  if (fwRes.status === "fulfilled") {
    state.firewall = fwRes.value;
    state.errors.firewall = null;
    state.notices.firewall = null;
  } else {
    const err = normalizeError(fwRes.reason);
    state.firewall = null;
    state.errors.firewall = err;
    state.notices.firewall = {
      tone: "err",
      title: "Firewall probe failed (" + err.code + ")",
      text: err.message,
      detail: err.detail,
    };
  }

  if (cpuRes.status === "fulfilled") {
    state.cpuError = null;
    applyCpuTopologyResult(cpuRes.value);
  } else {
    const err = normalizeError(cpuRes.reason);
    state.cpu = null;
    state.cpuError = err;
    state.affinityMode = "Default";
  }

  if (saveSnapshotsRes.status === "fulfilled") {
    state.saveSnapshots = saveSnapshotsRes.value;
    state.errors.saveSnapshots = null;
    state.notices.saveSnapshots = null;
  } else {
    const err = normalizeError(saveSnapshotsRes.reason);
    state.saveSnapshots = null;
    state.errors.saveSnapshots = err;
    state.notices.saveSnapshots = {
      tone: "err",
      title: "Save snapshots probe failed (" + err.code + ")",
      text: err.message,
      detail: err.detail,
    };
  }

  if (hasGameDir) {
    if (gfxRes.status === "fulfilled" && gfxRes.value) {
      applyGraphicsProbeResult(gfxRes.value);
      state.errors.graphics = null;
      state.notices.graphics = null;
    } else if (gfxRes.status === "rejected") {
      const err = normalizeError(gfxRes.reason);
      state.graphics = null;
      state.dxvkDraft = cloneData(DEFAULT_DXVK_SETTINGS);
      state.selectedDxvkVersion = "V2_7_1";
      syncDxvkFormFromDraft();
      state.errors.graphics = err;
      state.notices.graphics = {
        tone: "err",
        title: "Graphics probe failed (" + err.code + ")",
        text: err.message,
        detail: err.detail,
      };
    }

    if (stgRes.status === "fulfilled" && stgRes.value) {
      state.staging = stgRes.value;
      state.errors.staging = null;
      state.notices.staging = null;
    } else if (stgRes.status === "rejected") {
      const err = normalizeError(stgRes.reason);
      state.staging = null;
      state.errors.staging = err;
      state.notices.staging = {
        tone: "err",
        title: "Mod staging probe failed (" + err.code + ")",
        text: err.message,
        detail: err.detail,
      };
    }

    if (asiRes.status === "fulfilled" && asiRes.value) {
      state.asi = asiRes.value;
      state.errors.asi = null;
      state.notices.asi = null;
    } else if (asiRes.status === "rejected") {
      const err = normalizeError(asiRes.reason);
      state.asi = null;
      state.errors.asi = err;
      state.notices.asi = {
        tone: "err",
        title: "ASI proxy probe failed (" + err.code + ")",
        text: err.message,
        detail: err.detail,
      };
    }

    if (twkRes.status === "fulfilled" && twkRes.value) {
      state.gameTweaks = twkRes.value;
      state.gameTweaksDraft = normalizeGameTweaksConfig(twkRes.value.appliedTweaks);
      syncGameTweaksFormFromDraft();
      state.errors.gameTweaks = null;
      state.notices.gameTweaks = null;
    } else if (twkRes.status === "rejected") {
      const err = normalizeError(twkRes.reason);
      state.gameTweaks = null;
      state.gameTweaksDraft = cloneData(DEFAULT_GAME_TWEAKS);
      syncGameTweaksFormFromDraft();
      state.errors.gameTweaks = err;
      state.notices.gameTweaks = {
        tone: "err",
        title: "Game Tweaks probe failed (" + err.code + ")",
        text: err.message,
        detail: err.detail,
      };
    }
  }

  state.busy.init = false;
  renderAll();
}

async function handleBrowseGameDir() {
  if (hasAnyBusyOperation()) {
    return;
  }
  state.busy.dirPick = true;
  state.notices.dir = null;
  renderAll();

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
      !state.env ||
      isEnvFailed() ||
      !state.cpu ||
      (!state.config && !state.errors.config);

    state.env = await api.setManualGameDir(selected);
    state.graphics = null;
    state.dxvkDraft = cloneData(DEFAULT_DXVK_SETTINGS);
    state.selectedDxvkVersion = "V2_7_1";
    syncDxvkFormFromDraft();
    state.firewall = null;
    state.asi = null;
    state.staging = null;
    state.gameTweaks = null;
    state.gameTweaksDraft = cloneData(DEFAULT_GAME_TWEAKS);
    syncGameTweaksFormFromDraft();
    state.launchResult = null;
    state.errors.env = null;
    state.errors.graphics = null;
    state.errors.firewall = null;
    state.errors.asi = null;
    state.errors.staging = null;
    state.errors.gameTweaks = null;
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

    const [gfxRes, fwRes, stgRes, asiRes, twkRes, cfgRes, cpuRes] = await Promise.allSettled([
      api.probeGraphicsStatus(),
      api.queryFirewallStatus(),
      api.getStagingStatus(),
      api.getAsiStatus(),
      api.getGameTweaksStatus(),
      needsConfigAndCpuRecovery ? api.readConfigIni() : Promise.resolve(null),
      needsConfigAndCpuRecovery ? api.probeCpuTopology() : Promise.resolve(null),
    ]);

    if (needsConfigAndCpuRecovery) {
      if (cfgRes.status === "fulfilled" && cfgRes.value) {
        state.config = cfgRes.value;
        state.configDraft = cloneData(cfgRes.value);
        state.errors.config = null;
        state.notices.config = null;
      } else if (cfgRes.status === "rejected") {
        const err = normalizeError(cfgRes.reason);
        if (err.code === "CONFIG_NOT_FOUND") {
          state.config = null;
          state.configDraft = cloneData(DEFAULT_WRC4_CONFIG);
          state.errors.config = null;
          state.notices.config = {
            tone: "info",
            title: "Config.ini not found",
            text: "Default settings (800x600 at 60 Hz) are loaded. Saving will create Config.ini and an immutable baseline at %APPDATA%\\WRC4-Launcher\\backups\\Config.ini.bak (outside Steam Auto-Cloud).",
            detail: err.detail,
          };
        } else {
          state.config = null;
          state.configDraft = cloneData(DEFAULT_WRC4_CONFIG);
          state.errors.config = err;
          state.notices.config = {
            tone: "err",
            title: "Could not read Config.ini (" + err.code + ")",
            text: err.message,
            detail: err.detail,
          };
        }
      }
      syncConfigFormFromDraft();

      if (cpuRes.status === "fulfilled" && cpuRes.value) {
        state.cpuError = null;
        applyCpuTopologyResult(cpuRes.value);
      } else if (cpuRes.status === "rejected") {
        const err = normalizeError(cpuRes.reason);
        state.cpu = null;
        state.cpuError = err;
        state.affinityMode = "Default";
      }
    }

    if (gfxRes.status === "fulfilled") {
      applyGraphicsProbeResult(gfxRes.value);
      state.errors.graphics = null;
    } else {
      const err = normalizeError(gfxRes.reason);
      state.graphics = null;
      state.dxvkDraft = cloneData(DEFAULT_DXVK_SETTINGS);
      state.selectedDxvkVersion = "V2_7_1";
      syncDxvkFormFromDraft();
      state.errors.graphics = err;
      state.notices.graphics = {
        tone: "err",
        title: "Graphics probe failed (" + err.code + ")",
        text: err.message,
        detail: err.detail,
      };
    }

    if (fwRes.status === "fulfilled") {
      state.firewall = fwRes.value;
      state.errors.firewall = null;
      state.notices.firewall = null;
    } else {
      const err = normalizeError(fwRes.reason);
      state.firewall = null;
      state.errors.firewall = err;
      state.notices.firewall = {
        tone: "err",
        title: "Firewall probe failed (" + err.code + ")",
        text: err.message,
        detail: err.detail,
      };
    }

    if (stgRes.status === "fulfilled") {
      state.staging = stgRes.value;
      state.errors.staging = null;
    } else {
      const err = normalizeError(stgRes.reason);
      state.staging = null;
      state.errors.staging = err;
      state.notices.staging = {
        tone: "err",
        title: "Mod staging probe failed (" + err.code + ")",
        text: err.message,
        detail: err.detail,
      };
    }

    if (asiRes.status === "fulfilled") {
      state.asi = asiRes.value;
      state.errors.asi = null;
      state.notices.asi = null;
    } else {
      const err = normalizeError(asiRes.reason);
      state.asi = null;
      state.errors.asi = err;
      state.notices.asi = {
        tone: "err",
        title: "ASI proxy probe failed (" + err.code + ")",
        text: err.message,
        detail: err.detail,
      };
    }

    if (twkRes.status === "fulfilled") {
      state.gameTweaks = twkRes.value;
      state.gameTweaksDraft = normalizeGameTweaksConfig(twkRes.value.appliedTweaks);
      syncGameTweaksFormFromDraft();
      state.errors.gameTweaks = null;
      state.notices.gameTweaks = null;
    } else {
      const err = normalizeError(twkRes.reason);
      state.gameTweaks = null;
      state.gameTweaksDraft = cloneData(DEFAULT_GAME_TWEAKS);
      syncGameTweaksFormFromDraft();
      state.errors.gameTweaks = err;
      state.notices.gameTweaks = {
        tone: "err",
        title: "Game Tweaks probe failed (" + err.code + ")",
        text: err.message,
        detail: err.detail,
      };
    }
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
    renderAll();
  }
}

function parseIntField(inputEl, label, minValue, maxValue = 4294967295) {
  const raw = inputEl.value.trim();
  if (!/^-?\d+$/.test(raw)) {
    return { ok: false, error: label + " must be a whole number." };
  }
  const num = Number(raw);
  if (!Number.isSafeInteger(num) || num < minValue || num > maxValue) {
    return {
      ok: false,
      error: `${label} must be between ${minValue} and ${maxValue}.`,
    };
  }
  return { ok: true, value: num };
}

function readAndValidateConfigDraft() {
  const widthRes = parseIntField(dom.cfgWidth, "Width", 1);
  if (!widthRes.ok) return widthRes;

  const heightRes = parseIntField(dom.cfgHeight, "Height", 1);
  if (!heightRes.ok) return heightRes;

  const refreshRes = parseIntField(dom.cfgRefreshRate, "Refresh rate", 1);
  if (!refreshRes.ok) return refreshRes;

  const videoDevRes = parseIntField(dom.cfgVideoDevice, "Video device ID", 0);
  if (!videoDevRes.ok) return videoDevRes;

  const msaaRes = parseIntField(dom.cfgMultisample, "Anti-Aliasing (FSAA / MSAA)", 0);
  if (!msaaRes.ok) return msaaRes;
  if (![0, 2, 4, 6].includes(msaaRes.value)) {
    return { ok: false, error: "Anti-Aliasing (FSAA / MSAA) must be 0, 2, 4, or 6." };
  }

  const langRes = parseIntField(dom.cfgLanguageId, "Language ID", 0);
  if (!langRes.ok) return langRes;

  const audioDevRes = parseIntField(dom.cfgAudioDevice, "Audio device ID", 0);
  if (!audioDevRes.ok) return audioDevRes;

  const voicesRes = parseIntField(dom.cfgVoices, "Voices", 0);
  if (!voicesRes.ok) return voicesRes;

  const speakers = dom.cfgSpeakers.value.trim();
  if (!speakers) {
    return { ok: false, error: "Speakers cannot be empty (for example, Stereo)." };
  }
  if (/[\u0000-\u001f\u007f]/.test(speakers)) {
    return { ok: false, error: "Speakers must not contain control or newline characters." };
  }

  return {
    ok: true,
    config: {
      languageId: langRes.value,
      videoDeviceId: videoDevRes.value,
      wideScreen: dom.cfgWideScreen.checked,
      windowed: dom.cfgWindowed.checked,
      tripleMonitor: dom.cfgTripleMonitor.checked,
      vSync: dom.cfgVSync.checked,
      multisampleQuality: msaaRes.value,
      width: widthRes.value,
      height: heightRes.value,
      refreshRate: refreshRes.value,
      audioDeviceId: audioDevRes.value,
      voices: voicesRes.value,
      mute: dom.cfgMute.checked,
      speakers,
    },
  };
}

async function handleSaveConfig(event) {
  event.preventDefault();
  if (hasAnyBusyOperation()) {
    return;
  }

  const validation = readAndValidateConfigDraft();
  if (!validation.ok) {
    state.notices.config = {
      tone: "err",
      title: "Check Config.ini values",
      text: validation.error,
      detail: null,
    };
    renderConfigView();
    revealNoticeSlot(dom.configNoticeSlot);
    return;
  }

  state.configDraft = cloneData(validation.config);
  state.busy.configSave = true;
  renderAll();

  try {
    const result = await api.writeConfigIni(state.configDraft, state.configReadOnlyDraft);
    state.config = cloneData(state.configDraft);
    state.lastConfigSave = result;
    state.errors.config = null;
    if (state.env) {
      state.env.configExists = true;
      state.env.configIsReadOnly = result.isReadOnly;
    }
    state.configReadOnlyDraft = result.isReadOnly;

    let backupNote = "No backup change needed.";
    if (result.baselineBackupCreated) {
      backupNote = "Created baseline %APPDATA%\\WRC4-Launcher\\backups\\Config.ini.bak.";
    } else if (result.backupCreated) {
      backupNote = "Updated backup before writing.";
    }

    state.notices.config = {
      tone: "ok",
      title: "Config.ini saved",
      text: backupNote + (result.isReadOnly ? " Read-Only attribute enabled." : " File is writable."),
      detail: null,
    };
  } catch (rawErr) {
    const err = normalizeError(rawErr);
    state.notices.config = {
      tone: "err",
      title: "Could not save Config.ini (" + err.code + ")",
      text: err.message,
      detail: err.detail,
    };
    revealNoticeSlot(dom.configNoticeSlot);
  } finally {
    state.busy.configSave = false;
    renderAll();
  }
}

function handleDiscardConfig() {
  state.configDraft = cloneData(state.config || DEFAULT_WRC4_CONFIG);
  state.configReadOnlyDraft = Boolean(state.env && state.env.configIsReadOnly);
  state.notices.config = {
    tone: "info",
    title: "Unsaved changes discarded",
    text: state.config ? "Restored values from disk Config.ini." : "Restored default Config.ini template values.",
    detail: null,
  };
  syncConfigFormFromDraft();
  renderConfigView();
}

function readAndValidateDxvkSettings() {
  const fpsRes = parseIntField(dom.dxvkMaxFps, "Max frame rate", 0);
  if (!fpsRes.ok) {
    return fpsRes;
  }
  const fps = fpsRes.value;
  if (fps !== 0 && (fps < 30 || fps > 240)) {
    return {
      ok: false,
      error: "Max frame rate must be 0 (uncapped) or between 30 and 240.",
    };
  }

  const interval = Number(dom.dxvkPresentInterval.value);
  if (!Number.isInteger(interval) || interval < -1 || interval > 2) {
    return {
      ok: false,
      error: "Present interval must be -1, 0, 1, or 2.",
    };
  }

  const gpl = dom.dxvkGpl.value;
  if (gpl !== "Auto" && gpl !== "True" && gpl !== "False") {
    return {
      ok: false,
      error: "Graphics pipeline library mode must be Auto, True, or False.",
    };
  }

  const samplerAnisotropy = Number(dom.dxvkSamplerAnisotropy.value);
  if (!Number.isInteger(samplerAnisotropy) || samplerAnisotropy < -1 || samplerAnisotropy > 16) {
    return {
      ok: false,
      error: "Anisotropic filtering must be -1 (application controlled) or an integer between 0 and 16.",
    };
  }

  return {
    ok: true,
    settings: {
      maxFrameRate: fps,
      presentInterval: interval,
      dpiAware: dom.dxvkDpiAware.checked,
      allowFse: dom.dxvkAllowFse.checked,
      enableGraphicsPipelineLibrary: gpl,
      samplerAnisotropy,
    },
  };
}

async function handleInstallDxvk() {
  if (hasAnyBusyOperation() || !state.env || !state.env.gameDir) {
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
    renderGraphicsView();
    revealNoticeSlot(dom.graphicsNoticeSlot);
    return;
  }

  const triggerEl = document.activeElement instanceof HTMLElement ? document.activeElement : null;
  state.dxvkDraft = cloneData(validation.settings);
  const version = state.selectedDxvkVersion;
  const incomingLabel = version === "V3_2" ? "DXVK v3.2" : "DXVK v2.7.1";

  state.busy.dxvkInstall = true;
  state.notices.graphics = null;
  renderAll();

  try {
    let status;
    try {
      status = await api.installDxvk(version, state.dxvkDraft, false);
    } catch (firstErr) {
      const err = normalizeError(firstErr);
      if (err.code !== "WRAPPER_CONFLICT") {
        throw err;
      }
      const currentLabel = formatConflictCurrentWrapper(state.graphics && state.graphics.activeWrapper);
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
        returnFocusTo: triggerEl,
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
    state.errors.graphics = null;
    state.notices.graphics = {
      tone: "ok",
      title: incomingLabel + " installed",
      text: "Downloaded, SHA-256 verified, and deployed d3d9.dll + dxvk.conf.",
      detail: null,
    };
  } catch (rawErr) {
    setGraphicsErrorNotice(normalizeError(rawErr), "DXVK installation failed");
    revealNoticeSlot(dom.graphicsNoticeSlot);
  } finally {
    state.busy.dxvkInstall = false;
    renderAll();
    restoreFocusIfLost(triggerEl);
  }
}

async function handleSaveDxvkConf() {
  if (hasAnyBusyOperation() || !state.env || !state.env.gameDir) {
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
    renderGraphicsView();
    revealNoticeSlot(dom.graphicsNoticeSlot);
    return;
  }

  state.dxvkDraft = cloneData(validation.settings);
  state.busy.dxvkConfSave = true;
  renderAll();

  try {
    await api.saveDxvkConfig(state.dxvkDraft);
    if (state.graphics) {
      state.graphics.dxvkConfig = cloneData(state.dxvkDraft);
    }
    state.notices.graphics = {
      tone: "ok",
      title: "dxvk.conf saved",
      text: "Updated dxvk.conf settings in the WRC 4 folder.",
      detail: null,
    };
  } catch (rawErr) {
    setGraphicsErrorNotice(normalizeError(rawErr), "Could not save dxvk.conf");
    revealNoticeSlot(dom.graphicsNoticeSlot);
  } finally {
    state.busy.dxvkConfSave = false;
    renderAll();
  }
}

async function handleSaveGraphicsPreferences(triggerEl) {
  if (hasAnyBusyOperation() || !state.graphics) {
    return;
  }

  const gpuValue = dom.dxvkPreferredGpu.value;
  let nextSelectedGpu = null;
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

  const nextDxvkHud = dom.dxvkHud.value || "Off";
  let shouldRevealNotice = false;

  state.busy.graphicsPrefs = true;
  renderAll();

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
    renderAll();
    if (shouldRevealNotice) {
      revealNoticeSlot(dom.graphicsNoticeSlot);
    }
    restoreFocusIfLost(triggerEl);
  }
}

async function handleOpenLauncherTarget(target, triggerEl) {
  if (hasAnyBusyOperation()) {
    return;
  }

  let revealSlot = null;
  state.busy.openTarget = true;
  renderAll();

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
      revealSlot = dom.graphicsNoticeSlot;
    }
  } finally {
    state.busy.openTarget = false;
    renderAll();
    if (revealSlot) {
      revealNoticeSlot(revealSlot);
    }
    restoreFocusIfLost(triggerEl);
  }
}

async function handlePickDgVoodooDll() {
  if (hasAnyBusyOperation()) {
    return;
  }
  state.busy.filePicker = true;
  renderAll();
  try {
    const picked = await api.openDialog({
      title: "Select 32-bit dgVoodoo2 d3d9.dll",
      directory: false,
      multiple: false,
      filters: [{ name: "Direct3D 9 DLL", extensions: ["dll"] }],
    });
    if (picked === null) {
      return;
    }
    state.dgVoodooDllPath = picked;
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
    renderAll();
  }
}

async function handlePickDgVoodooConf() {
  if (hasAnyBusyOperation()) {
    return;
  }
  state.busy.filePicker = true;
  renderAll();
  try {
    const picked = await api.openDialog({
      title: "Select optional dgVoodoo.conf",
      directory: false,
      multiple: false,
      filters: [{ name: "dgVoodoo Configuration", extensions: ["conf"] }],
    });
    if (picked === null) {
      return;
    }
    state.dgVoodooConfPath = picked;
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
    renderAll();
  }
}

async function handleImportDgVoodoo2() {
  if (hasAnyBusyOperation() || !state.env || !state.env.gameDir) {
    return;
  }
  if (!state.dgVoodooDllPath) {
    state.notices.graphics = {
      tone: "err",
      title: "32-bit d3d9.dll required",
      text: "Select the 32-bit (x86) d3d9.dll from dgVoodoo2 before importing.",
      detail: null,
    };
    renderGraphicsView();
    revealNoticeSlot(dom.graphicsNoticeSlot);
    return;
  }

  const triggerEl = document.activeElement instanceof HTMLElement ? document.activeElement : null;
  state.busy.dgVoodooImport = true;
  state.notices.graphics = null;
  renderAll();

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
      const currentLabel = formatConflictCurrentWrapper(state.graphics && state.graphics.activeWrapper);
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
      const isArchError = /32-bit|x86|64-bit|i386|machine/i.test(err.message + " " + (err.detail || ""));
      state.notices.graphics = {
        tone: "err",
        title: "dgVoodoo2 import failed (" + err.code + ")",
        text: isArchError
          ? "Select the 32-bit (x86) d3d9.dll from dgVoodoo2; 64-bit DLLs are incompatible with WRC 4."
          : err.message,
        detail: err.detail || (isArchError ? err.message : null),
      };
    }
    revealNoticeSlot(dom.graphicsNoticeSlot);
  } finally {
    state.busy.dgVoodooImport = false;
    renderAll();
    restoreFocusIfLost(triggerEl);
  }
}

async function handleRemoveWrapper() {
  if (hasAnyBusyOperation() || !state.graphics || state.graphics.activeWrapper === "None") {
    return;
  }

  const triggerEl = document.activeElement instanceof HTMLElement ? document.activeElement : null;
  let confirmUnknown = state.graphics.activeWrapper === "UnknownExternalD3d9";
  if (confirmUnknown) {
    const confirmed = await openConfirmDialog({
      title: "Back up and remove unknown d3d9.dll?",
      description:
        "An unrecognized external d3d9.dll is present in the WRC 4 folder. Removing it will back up the file to _wrc4_launcher\\unknown_d3d9.dll.bak before deleting it.",
      confirmLabel: "Back up and remove",
      cancelLabel: "Cancel",
      danger: true,
      returnFocusTo: triggerEl,
    });
    if (!confirmed) {
      return;
    }
  }

  state.busy.wrapperRemove = true;
  state.notices.graphics = null;
  renderAll();

  try {
    let status;
    try {
      status = await api.removeD3d9Wrapper(confirmUnknown);
    } catch (firstErr) {
      const err = normalizeError(firstErr);
      if (err.code !== "WRAPPER_CONFLICT" || confirmUnknown) {
        throw err;
      }
      const currentLabel = formatConflictCurrentWrapper(state.graphics && state.graphics.activeWrapper);
      const confirmed = await openConfirmDialog({
        title: "Back up and remove modified d3d9.dll?",
        description:
          "Current wrapper: " +
          currentLabel +
          "\nThe d3d9.dll on disk changed since the last probe. Removing it will back up the file to _wrc4_launcher\\unknown_d3d9.dll.bak before deleting it.",
        confirmLabel: "Back up and remove",
        cancelLabel: "Cancel",
        danger: true,
        returnFocusTo: triggerEl,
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
    state.errors.graphics = null;
    state.notices.graphics = {
      tone: "ok",
      title: "Wrapper removed",
      text: confirmUnknown
        ? "Backed up unrecognized d3d9.dll to _wrc4_launcher\\unknown_d3d9.dll.bak and restored native Direct3D 9."
        : "Removed launcher-managed wrapper and restored native Direct3D 9.",
      detail: null,
    };
  } catch (rawErr) {
    setGraphicsErrorNotice(normalizeError(rawErr), "Could not remove wrapper");
    revealNoticeSlot(dom.graphicsNoticeSlot);
  } finally {
    state.busy.wrapperRemove = false;
    renderAll();
    restoreFocusIfLost(triggerEl);
  }
}

async function handleFirewallToggle(enable) {
  if (hasAnyBusyOperation() || (enable && (!state.env || !state.env.gameDir))) {
    return;
  }

  state.busy.firewall = true;
  state.busy.firewallAction = enable ? "enable" : "disable";
  state.notices.firewall = null;
  renderAll();

  try {
    state.firewall = await api.applyFirewallRules(enable);
    state.errors.firewall = null;
    state.notices.firewall = {
      tone: "ok",
      title: enable ? "Outbound firewall block enabled" : "Outbound firewall block removed",
      text: enable
        ? "Windows Firewall now blocks outbound WRC4.exe traffic."
        : "Removed WRC4-Launcher outbound firewall rule.",
      detail: null,
    };
  } catch (rawErr) {
    const err = normalizeError(rawErr);
    if (err.code === "FIREWALL_ELEVATION_CANCELLED") {
      state.notices.firewall = {
        tone: "info",
        title: "UAC cancelled",
        text: "UAC prompt was cancelled. Firewall rules were not changed.",
        detail: null,
      };
    } else {
      state.notices.firewall = {
        tone: "err",
        title: "Firewall update failed (" + err.code + ")",
        text: err.message,
        detail: err.detail,
      };
    }
  } finally {
    state.busy.firewall = false;
    state.busy.firewallAction = null;
    renderAll();
  }
}

async function handleToggleAsiSkipDialog() {
  if (hasAnyBusyOperation() || !state.asi || state.asi.state !== "InstalledManaged") {
    return;
  }
  const desired = Boolean(dom.asiSkipDialogToggle.checked);
  state.busy.asi = true;
  state.notices.asi = null;
  renderAll();

  try {
    const saved = await api.setSkipStockDialog(desired);
    state.asi.skipStockDialog = Boolean(saved);
    state.notices.asi = {
      tone: "ok",
      title: saved ? "Stock dialog bypass enabled" : "Stock dialog bypass disabled",
      text: saved
        ? "WRC4_LAUNCHER_SKIP_DIALOG=1 will be injected when launching from this launcher."
        : "WRC 4 will show the stock setup dialog on launch.",
    };
  } catch (rawErr) {
    const err = normalizeError(rawErr);
    state.notices.asi = {
      tone: "err",
      title: "Could not update dialog bypass (" + err.code + ")",
      text: err.message,
      detail: err.detail,
    };
  } finally {
    state.busy.asi = false;
    renderAll();
  }
}

async function handleDeployAsi() {
  if (hasAnyBusyOperation() || !state.env || !state.env.gameDir) {
    return;
  }
  state.busy.asi = true;
  state.notices.asi = null;
  renderAll();

  try {
    try {
      state.asi = await api.deployAsiProxy(false);
    } catch (rawErr) {
      const err = normalizeError(rawErr);
      if (err.code !== "ASI_CONFLICT") {
        throw rawErr;
      }
      const confirmed = await openConfirmDialog({
        title: "Replace unrecognized version.dll?",
        description: "An existing version.dll not managed by WRC 4 Launcher was detected. Replacing it backs up the original to _wrc4_launcher\\unknown_version.dll.bak.",
        confirmLabel: "Backup & Replace",
        danger: true,
      });
      if (!confirmed) {
        return;
      }
      state.asi = await api.deployAsiProxy(true);
    }
    state.notices.asi = {
      tone: "ok",
      title: "version.dll installed",
      text: state.asi.backupExists
        ? "Managed version.dll installed. Previous version.dll was backed up to _wrc4_launcher\\unknown_version.dll.bak."
        : "Managed version.dll installed.",
    };
  } catch (rawErr) {
    const err = normalizeError(rawErr);
    state.notices.asi = {
      tone: "err",
      title: "ASI install failed (" + err.code + ")",
      text: err.message,
      detail: err.detail,
    };
  } finally {
    state.busy.asi = false;
    renderAll();
  }
}

async function handleRemoveAsi() {
  if (hasAnyBusyOperation() || !state.env || !state.env.gameDir) {
    return;
  }
  state.busy.asi = true;
  state.notices.asi = null;
  renderAll();

  try {
    try {
      state.asi = await api.removeAsiProxy(false);
    } catch (rawErr) {
      const err = normalizeError(rawErr);
      if (err.code !== "ASI_CONFLICT") {
        throw rawErr;
      }
      const confirmed = await openConfirmDialog({
        title: "Delete unrecognized version.dll?",
        description: "The version.dll in your game folder is not managed by WRC 4 Launcher. Removing it will back up the file to _wrc4_launcher\\unknown_version.dll.bak before deleting it.",
        confirmLabel: "Backup & Delete",
        danger: true,
      });
      if (!confirmed) {
        return;
      }
      state.asi = await api.removeAsiProxy(true);
    }
    state.notices.asi = {
      tone: "ok",
      title: "version.dll removed",
      text: "Removed version.dll from the game folder.",
    };
  } catch (rawErr) {
    const err = normalizeError(rawErr);
    if (err.code !== "ASI_CONFLICT") {
      try {
        state.asi = await api.getAsiStatus();
      } catch {
        // Preserve prior UI state if re-probing ASI status fails.
      }
    }
    state.notices.asi = {
      tone: "err",
      title: "ASI removal failed (" + err.code + ")",
      text: err.message,
      detail: err.detail,
    };
  } finally {
    state.busy.asi = false;
    renderAll();
  }
}

async function handlePostLaunchBehaviorChange(behavior) {
  if (hasAnyBusyOperation()) {
    return;
  }

  const prevBehavior = state.postLaunchBehavior;
  state.postLaunchBehavior = behavior;
  state.busy.postLaunch = true;
  state.notices.postLaunch = null;
  renderAll();

  try {
    state.postLaunchBehavior = await api.setPostLaunchBehavior(behavior);
    if (state.env) {
      state.env.postLaunchBehavior = state.postLaunchBehavior;
    }
  } catch (rawErr) {
    state.postLaunchBehavior = prevBehavior;
    const err = normalizeError(rawErr);
    state.notices.postLaunch = {
      tone: "err",
      title: "Could not save launcher behavior (" + err.code + ")",
      text: err.message,
      detail: err.detail,
    };
  } finally {
    state.busy.postLaunch = false;
    renderAll();
  }
}

async function handleCreateSaveSnapshot() {
  if (hasAnyBusyOperation() || isEnvFailed()) {
    return;
  }

  const label = dom.saveSnapshotLabel.value.trim();
  state.busy.saveSnapshot = true;
  state.notices.saveSnapshots = null;
  renderAll();

  try {
    state.saveSnapshots = await api.createSaveSnapshot(label || null);
    state.errors.saveSnapshots = null;
    dom.saveSnapshotLabel.value = "";
    state.notices.saveSnapshots = {
      tone: "ok",
      title: "Save snapshot created",
      text: label ? "Created snapshot \"" + label + "\"." : "Created new save snapshot.",
      detail: null,
    };
  } catch (rawErr) {
    const err = normalizeError(rawErr);
    state.notices.saveSnapshots = {
      tone: "err",
      title: "Could not create snapshot (" + err.code + ")",
      text: err.message,
      detail: err.detail,
    };
    revealNoticeSlot(dom.saveSnapshotsNotice);
  } finally {
    state.busy.saveSnapshot = false;
    renderAll();
    restoreFocusIfLost(dom.btnCreateSaveSnapshot);
  }
}

async function handleRestoreSaveSnapshot(snapshot, triggerEl) {
  if (hasAnyBusyOperation() || isEnvFailed() || !snapshot) {
    return;
  }

  const snapName = snapshot.label || snapshot.id;
  const confirmed = await openConfirmDialog({
    title: "Restore save snapshot?",
    description:
      "Restoring \"" +
      snapName +
      "\" replaces the current files in your live WRC 4 save folder. Close WRC 4 before restoring.",
    confirmLabel: "Restore snapshot",
    danger: true,
    returnFocusTo: triggerEl,
  });
  if (!confirmed) {
    return;
  }

  state.busy.saveSnapshot = true;
  state.notices.saveSnapshots = null;
  renderAll();

  try {
    state.saveSnapshots = await api.restoreSaveSnapshot(snapshot.id);
    state.errors.saveSnapshots = null;
    state.notices.saveSnapshots = {
      tone: "ok",
      title: "Save snapshot restored",
      text: "Restored \"" + snapName + "\" to the live save folder.",
      detail: null,
    };
  } catch (rawErr) {
    const err = normalizeError(rawErr);
    state.notices.saveSnapshots = {
      tone: "err",
      title: "Could not restore snapshot (" + err.code + ")",
      text: err.message,
      detail: err.detail,
    };
    revealNoticeSlot(dom.saveSnapshotsNotice);
  } finally {
    state.busy.saveSnapshot = false;
    renderAll();
    restoreFocusIfLost(dom.btnCreateSaveSnapshot);
  }
}

async function handleDeleteSaveSnapshot(snapshot, triggerEl) {
  if (hasAnyBusyOperation() || isEnvFailed() || !snapshot) {
    return;
  }

  const snapName = snapshot.label || snapshot.id;
  const confirmed = await openConfirmDialog({
    title: "Delete save snapshot?",
    description:
      "Permanently delete snapshot \"" +
      snapName +
      "\"? This cannot be undone and does not modify your live save folder.",
    confirmLabel: "Delete snapshot",
    danger: true,
    returnFocusTo: triggerEl,
  });
  if (!confirmed) {
    return;
  }

  state.busy.saveSnapshot = true;
  state.notices.saveSnapshots = null;
  renderAll();

  try {
    state.saveSnapshots = await api.deleteSaveSnapshot(snapshot.id);
    state.errors.saveSnapshots = null;
    state.notices.saveSnapshots = {
      tone: "ok",
      title: "Save snapshot deleted",
      text: "Deleted snapshot \"" + snapName + "\".",
      detail: null,
    };
  } catch (rawErr) {
    const err = normalizeError(rawErr);
    state.notices.saveSnapshots = {
      tone: "err",
      title: "Could not delete snapshot (" + err.code + ")",
      text: err.message,
      detail: err.detail,
    };
    revealNoticeSlot(dom.saveSnapshotsNotice);
  } finally {
    state.busy.saveSnapshot = false;
    renderAll();
    restoreFocusIfLost(dom.btnCreateSaveSnapshot);
  }
}

async function handleLaunchWrc4() {
  if (hasAnyBusyOperation() || !state.env || !state.env.gameDir) {
    return;
  }

  state.busy.launch = true;
  state.launchResult = null;
  state.notices.launch = null;
  renderAll();

  let launchSucceeded = false;
  try {
    const result = await api.launchWrc4(state.affinityMode);
    state.launchResult = result;
    if (state.env) {
      state.env.steamRunning = true;
    }
    launchSucceeded = true;
  } catch (rawErr) {
    const err = normalizeError(rawErr);
    state.launchResult = null;
    state.notices.launch = {
      code: err.code,
      text:
        err.code === "STEAM_NOT_RUNNING"
          ? "Start Steam and sign in before launching WRC 4."
          : err.message,
      detail: err.detail,
    };
  } finally {
    state.busy.launch = false;
    renderAll();
  }

  if (launchSucceeded && state.postLaunchBehavior !== "KeepOpen") {
    try {
      await api.applyPostLaunchBehavior();
    } catch (rawErr) {
      const err = normalizeError(rawErr);
      state.notices.postLaunch = {
        tone: "warn",
        title: "Post-launch window action failed (" + err.code + ")",
        text: err.message,
        detail: err.detail,
      };
      renderAll();
    }
  }
}

function handleStagingError(err, actionLabel) {
  if (err.code === "STAGING_VANILLA_MISMATCH") {
    state.notices.staging = {
      tone: "err",
      title: "Vanilla file checksum mismatch",
      text: "The game file does not match its expected vanilla checksum. Run Steam \"Verify integrity of game files\" for WRC 4 before staging mods.",
      detail: err.detail || err.message,
    };
    revealNoticeSlot(dom.stagingNoticeSlot);
    return;
  }
  if (err.code === "MIX_PATCH_FAILED") {
    state.notices.staging = {
      tone: "err",
      title: "External Data.mix incompatible with active Game Tweaks",
      text: "The selected Data.mix mod could not be patched with your active Game Tweaks, so no files were modified. Reset Game Tweaks to Vanilla first or choose a compatible Data.mix.",
      detail: err.detail || err.message,
    };
    revealNoticeSlot(dom.stagingNoticeSlot);
    return;
  }
  if (err.code === "STAGING_CONFLICT" && /WRC4\.exe/i.test(err.message)) {
    state.notices.staging = {
      tone: "warn",
      title: "WRC4.exe is running",
      text: "Close WRC4.exe before staging or restoring .MIX files.",
      detail: err.detail || err.message,
    };
    revealNoticeSlot(dom.stagingNoticeSlot);
    return;
  }
  state.notices.staging = {
    tone: "err",
    title: actionLabel + " failed (" + err.code + ")",
    text: err.message,
    detail: err.detail,
  };
  revealNoticeSlot(dom.stagingNoticeSlot);
}

function restoreStagingFocusIfLost(targetRelativePath) {
  const active = document.activeElement;
  if (
    active === document.body ||
    active === dom.viewTitle ||
    !active ||
    !active.isConnected
  ) {
    renderStagingView({ path: targetRelativePath, role: "stage" });
    const afterActive = document.activeElement;
    if (
      afterActive === document.body ||
      !afterActive ||
      !afterActive.isConnected
    ) {
      if (isElementFocusable(dom.stagingSearch)) {
        dom.stagingSearch.focus();
      } else if (dom.viewTitle) {
        dom.viewTitle.focus();
      }
    }
  }
}

async function handleStageModFile(targetRelativePath) {
  if (hasAnyBusyOperation() || !state.env || !state.env.gameDir) {
    return;
  }

  state.busy.filePicker = true;
  renderAll();
  try {
    const picked = await api.openDialog({
      title: "Select modded .mix file for " + targetRelativePath,
      directory: false,
      multiple: false,
      filters: [{ name: "WRC 4 MIX Archive", extensions: ["mix"] }],
    });
    if (picked === null) {
      return;
    }

    state.busy.filePicker = false;
    state.busy.stagingTarget = targetRelativePath;
    state.pendingRestoreTarget = null;
    state.notices.staging = null;
    renderAll();

    const updated = await api.stageModFile(targetRelativePath, picked);
    state.staging = updated;
    state.errors.staging = null;

    let tweaksNote = "";
    if (targetRelativePath.toLowerCase() === "data.mix") {
      const gt = await refreshGameTweaksStatusAfterDataMixChange();
      if (gt && gt.hasActiveTweaks) {
        tweaksNote = " Active Game Tweaks were re-composed onto the staged Data.mix.";
      } else if (!gt) {
        tweaksNote = " Could not refresh Game Tweaks status; check 05 Game Tweaks.";
      }
    }

    const entry = updated.entries.find((item) => item.relativePath === targetRelativePath);
    const modeNote = entry ? " (" + entry.deployMode + ")" : "";
    state.notices.staging = {
      tone: "ok",
      title: "Mod staged",
      text: "Staged " + targetRelativePath + modeNote + " with vanilla backup preserved." + tweaksNote,
      detail: null,
    };
  } catch (rawErr) {
    handleStagingError(normalizeError(rawErr), "Staging mod");
  } finally {
    state.busy.filePicker = false;
    state.busy.stagingTarget = null;
    renderAll();
    restoreStagingFocusIfLost(targetRelativePath);
  }
}

async function handleRestoreVanilla(targetRelativePath) {
  if (hasAnyBusyOperation() || !state.env || !state.env.gameDir) {
    return;
  }

  state.busy.stagingTarget = targetRelativePath;
  state.pendingRestoreTarget = null;
  state.notices.staging = null;
  renderAll();

  try {
    state.staging = await api.restoreVanillaFile(targetRelativePath);
    state.errors.staging = null;

    let tweaksNote = "";
    if (targetRelativePath.toLowerCase() === "data.mix") {
      const gt = await refreshGameTweaksStatusAfterDataMixChange();
      if (gt && gt.hasActiveTweaks) {
        tweaksNote = " Active Game Tweaks remain applied over vanilla Data.mix.";
      } else if (!gt) {
        tweaksNote = " Could not refresh Game Tweaks status; check 05 Game Tweaks.";
      }
    }

    state.notices.staging = {
      tone: "ok",
      title: "Vanilla file restored",
      text: "Restored " + targetRelativePath + " from immutable vanilla backup." + tweaksNote,
      detail: null,
    };
  } catch (rawErr) {
    handleStagingError(normalizeError(rawErr), "Vanilla restore");
  } finally {
    state.busy.stagingTarget = null;
    renderAll();
    restoreStagingFocusIfLost(targetRelativePath);
  }
}

function setGameTweaksErrorNotice(err, actionLabel) {
  if (err.code === "GAME_RUNNING") {
    state.notices.gameTweaks = {
      tone: "warn",
      title: "WRC 4 is running",
      text: "Close WRC4.exe before patching or restoring Data.mix.",
      detail: err.detail || err.message,
    };
    return;
  }
  if (err.code === "STAGING_VANILLA_MISMATCH") {
    state.notices.gameTweaks = {
      tone: "err",
      title: "Vanilla Data.mix checksum mismatch",
      text: "Data.mix does not match Steam Build 206910. Run Steam \"Verify integrity of game files\" for WRC 4 before applying tweaks.",
      detail: err.detail || err.message,
    };
    return;
  }
  if (err.code === "MIX_PATCH_FAILED") {
    state.notices.gameTweaks = {
      tone: "err",
      title: "Data.mix patch failed (" + err.code + ")",
      text: err.message,
      detail: err.detail,
    };
    return;
  }
  state.notices.gameTweaks = {
    tone: "err",
    title: actionLabel + " (" + err.code + ")",
    text: err.message,
    detail: err.detail,
  };
}

async function refreshGameTweaksStatusAfterDataMixChange() {
  try {
    const wasDirty = isGameTweaksDirty();
    const gt = await api.getGameTweaksStatus();
    state.gameTweaks = gt;
    state.errors.gameTweaks = null;
    state.notices.gameTweaks = null;
    if (!wasDirty) {
      state.gameTweaksDraft = normalizeGameTweaksConfig(gt.appliedTweaks);
      syncGameTweaksFormFromDraft();
    }
    return gt;
  } catch (rawErr) {
    const err = normalizeError(rawErr);
    state.gameTweaks = null;
    state.errors.gameTweaks = err;
    state.notices.gameTweaks = {
      tone: "err",
      title: "Game Tweaks probe failed (" + err.code + ")",
      text: err.message,
      detail: err.detail,
    };
    return null;
  }
}

async function refreshStagingStatusNonFatal() {
  try {
    state.staging = await api.getStagingStatus();
    state.errors.staging = null;
  } catch (rawErr) {
    const err = normalizeError(rawErr);
    state.staging = null;
    state.errors.staging = err;
    state.notices.staging = {
      tone: "err",
      title: "Mod staging probe failed (" + err.code + ")",
      text: err.message,
      detail: err.detail,
    };
  }
}

async function handleApplyGameTweaks(event, overrideTweaks) {
  if (event && typeof event.preventDefault === "function") {
    event.preventDefault();
  }
  if (hasAnyBusyOperation() || !state.env || !state.env.gameDir) {
    return;
  }

  const triggerEl = document.activeElement instanceof HTMLElement ? document.activeElement : null;
  const tweaksToApply = overrideTweaks
    ? normalizeGameTweaksConfig(overrideTweaks)
    : readGameTweaksFromForm();

  if (!overrideTweaks) {
    state.gameTweaksDraft = cloneData(tweaksToApply);
  }
  state.busy.gameTweaks = true;
  state.busy.gameTweaksAction = "apply";
  state.notices.gameTweaks = null;
  renderAll();

  let shouldReveal = false;
  try {
    const status = await api.applyGameTweaks(tweaksToApply);
    state.gameTweaks = status;
    state.gameTweaksDraft = normalizeGameTweaksConfig(status.appliedTweaks);
    syncGameTweaksFormFromDraft();
    state.errors.gameTweaks = null;

    await refreshStagingStatusNonFatal();

    const activeCount = countActiveGameTweaks(status.appliedTweaks);
    state.notices.gameTweaks = {
      tone: "ok",
      title: activeCount > 0 ? "Game Tweaks applied" : "Data.mix restored to base archive",
      text:
        activeCount > 0
          ? "Patched " +
            activeCount +
            (activeCount === 1 ? " tweak" : " tweaks") +
            " onto " +
            (status.baseSource === "StagedMod" ? "staged Data.mix mod" : "vanilla Data.mix") +
            " (" +
            formatTweaksDeployMode(status.deployMode) +
            ")."
          : "All tweaks are off; live Data.mix matches the unpatched base archive.",
      detail: null,
    };
  } catch (rawErr) {
    setGameTweaksErrorNotice(normalizeError(rawErr), "Could not apply Game Tweaks");
    shouldReveal = true;
  } finally {
    state.busy.gameTweaks = false;
    state.busy.gameTweaksAction = null;
    renderAll();
    if (shouldReveal) {
      revealNoticeSlot(dom.tweaksNoticeSlot);
    }
    restoreFocusIfLost(triggerEl || dom.btnApplyTweaks);
  }
}

function handleDiscardGameTweaks() {
  if (hasAnyBusyOperation()) {
    return;
  }
  state.gameTweaksDraft = state.gameTweaks
    ? normalizeGameTweaksConfig(state.gameTweaks.appliedTweaks)
    : cloneData(DEFAULT_GAME_TWEAKS);
  syncGameTweaksFormFromDraft();
  state.notices.gameTweaks = {
    tone: "info",
    title: "Unsaved tweak edits discarded",
    text: "Restored controls to the currently applied Game Tweaks state.",
    detail: null,
  };
  renderAll();
}

async function handleResetGameTweaks() {
  if (hasAnyBusyOperation() || !state.env || !state.env.gameDir) {
    return;
  }

  const triggerEl = document.activeElement instanceof HTMLElement ? document.activeElement : null;
  const hasStagedMod = Boolean(state.gameTweaks && state.gameTweaks.baseSource === "StagedMod");
  const confirmed = await openConfirmDialog({
    title: "Reset Game Tweaks to Vanilla?",
    description: hasStagedMod
      ? "Removes all Game Tweaks and deletes the composed archive. Your staged external Data.mix mod from 04 Mod Staging will remain active without launcher tweaks."
      : "Removes all Game Tweaks, deletes the composed archive, and restores pure vanilla Data.mix from backup.",
    confirmLabel: "Reset to Vanilla",
    cancelLabel: "Keep current",
    danger: true,
    returnFocusTo: triggerEl,
  });
  if (!confirmed) {
    return;
  }

  state.busy.gameTweaks = true;
  state.busy.gameTweaksAction = "reset";
  state.notices.gameTweaks = null;
  renderAll();

  let shouldReveal = false;
  try {
    const status = await api.resetGameTweaks();
    state.gameTweaks = status;
    state.gameTweaksDraft = normalizeGameTweaksConfig(status.appliedTweaks);
    syncGameTweaksFormFromDraft();
    state.errors.gameTweaks = null;

    await refreshStagingStatusNonFatal();

    state.notices.gameTweaks = {
      tone: "ok",
      title: "Game Tweaks reset",
      text:
        status.baseSource === "StagedMod"
          ? "Removed launcher tweaks; live Data.mix now matches your staged external Data.mix mod."
          : "Restored pure vanilla Data.mix and removed launcher tweak artifacts.",
      detail: null,
    };
  } catch (rawErr) {
    setGameTweaksErrorNotice(normalizeError(rawErr), "Could not reset Game Tweaks");
    shouldReveal = true;
  } finally {
    state.busy.gameTweaks = false;
    state.busy.gameTweaksAction = null;
    renderAll();
    if (shouldReveal) {
      revealNoticeSlot(dom.tweaksNoticeSlot);
    }
    restoreFocusIfLost(triggerEl || dom.btnResetTweaks);
  }
}

function bindEvents() {
  for (const btn of dom.navButtons) {
    btn.addEventListener("click", () => {
      switchView(btn.dataset.nav);
    });
  }

  dom.btnRefreshAll.addEventListener("click", initializeApp);
  dom.btnBrowseGameDir.addEventListener("click", handleBrowseGameDir);
  dom.btnOpenGameDir.addEventListener("click", () => handleOpenLauncherTarget("GameDir", dom.btnOpenGameDir));
  dom.btnFirewallEnable.addEventListener("click", () => handleFirewallToggle(true));
  dom.btnFirewallDisable.addEventListener("click", () => handleFirewallToggle(false));
  dom.asiSkipDialogToggle.addEventListener("change", handleToggleAsiSkipDialog);
  dom.btnAsiDeploy.addEventListener("click", handleDeployAsi);
  dom.btnAsiRemove.addEventListener("click", handleRemoveAsi);
  dom.btnLaunchWrc4.addEventListener("click", handleLaunchWrc4);

  for (const radio of dom.affinityRadios) {
    radio.addEventListener("change", () => {
      if (radio.checked) {
        state.affinityMode = radio.value;
        state.affinityUserSelected = true;
      }
    });
  }

  for (const radio of dom.postLaunchRadios) {
    radio.addEventListener("change", () => {
      if (radio.checked) {
        handlePostLaunchBehaviorChange(radio.value);
      }
    });
  }
  dom.btnCreateSaveSnapshot.addEventListener("click", handleCreateSaveSnapshot);

  dom.cfgReadOnly.addEventListener("change", () => {
    state.configReadOnlyDraft = dom.cfgReadOnly.checked;
    renderConfigView();
  });
  dom.cfgMultisample.addEventListener("change", renderConfigTuningAdvisory);
  dom.cfgVoices.addEventListener("change", renderConfigTuningAdvisory);
  dom.configForm.addEventListener("submit", handleSaveConfig);
  dom.btnResetConfig.addEventListener("click", handleDiscardConfig);
  dom.btnOpenConfigDir.addEventListener("click", () => handleOpenLauncherTarget("ConfigDir", dom.btnOpenConfigDir));

  for (const radio of dom.dxvkVersionRadios) {
    radio.addEventListener("change", () => {
      if (radio.checked) {
        state.selectedDxvkVersion = radio.value;
      }
    });
  }
  dom.dxvkPreferredGpu.addEventListener("change", () => handleSaveGraphicsPreferences(dom.dxvkPreferredGpu));
  dom.dxvkHud.addEventListener("change", () => handleSaveGraphicsPreferences(dom.dxvkHud));
  dom.dxvkMaxFps.addEventListener("input", renderDxvkFpsAdvisory);
  dom.dxvkMaxFps.addEventListener("change", renderDxvkFpsAdvisory);
  dom.btnOpenDxvkLog.addEventListener("click", () => handleOpenLauncherTarget("DxvkLog", dom.btnOpenDxvkLog));
  dom.btnInstallDxvk.addEventListener("click", handleInstallDxvk);
  dom.btnSaveDxvkConf.addEventListener("click", handleSaveDxvkConf);
  dom.btnPickDgVoodooDll.addEventListener("click", handlePickDgVoodooDll);
  dom.btnPickDgVoodooConf.addEventListener("click", handlePickDgVoodooConf);
  dom.btnClearDgVoodooConf.addEventListener("click", () => {
    state.dgVoodooConfPath = "";
    renderGraphicsView();
  });
  dom.btnImportDgVoodoo.addEventListener("click", handleImportDgVoodoo2);
  dom.btnRemoveWrapper.addEventListener("click", handleRemoveWrapper);

  dom.stagingSearch.addEventListener("input", () => {
    state.stagingFilterText = dom.stagingSearch.value;
    renderStagingView();
  });
  for (const pill of dom.scopeButtons) {
    pill.addEventListener("click", () => {
      state.stagingScope = pill.dataset.scope || "all";
      renderStagingView();
    });
  }

  const onTweakDraftChange = () => {
    state.gameTweaksDraft = readGameTweaksFromForm();
    renderGameTweaksView();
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
    ...dom.tweakShadowRadios,
  ]) {
    input.addEventListener("change", onTweakDraftChange);
  }
  dom.tweaksForm.addEventListener("submit", handleApplyGameTweaks);
  dom.btnDiscardTweaks.addEventListener("click", handleDiscardGameTweaks);
  dom.btnResetTweaks.addEventListener("click", handleResetGameTweaks);
}

document.addEventListener("DOMContentLoaded", () => {
  cacheDom();
  bindEvents();
  switchView("preflight");
  syncConfigFormFromDraft();
  syncDxvkFormFromDraft();
  syncGameTweaksFormFromDraft();
  renderAll();
  initializeApp();
});
