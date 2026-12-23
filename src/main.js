"use strict";

const VIEW_TITLES = Object.freeze({
  play: "Play",
  video: "Video & Audio",
  mods: "Mods",
  tweaks: "Tweaks",
  system: "System",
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

const MIX_TARGET_LABELS = Object.freeze({
  "cars.mix": "Car models & liveries",
  "carselection.mix": "Car showroom assets",
  "cockpits.mix": "Interior cockpit views",
  "data.mix": "Game config, UI rules & visual tweaks",
  "driver.mix": "Driver & co-driver models",
  "gfx.mix": "Shared graphics & shaders",
  "gfxpak.mix": "Packed visual assets",
  "media.mix": "Media & gallery assets",
  "menu.mix": "2D menus & HUD",
  "menu3d.mix": "3D menu backgrounds",
  "movies.mix": "Intro & cutscene videos",
  "music.mix": "Soundtrack & menu music",
  "office.mix": "Career office scene",
  "podium.mix": "Podium celebration scene",
  "servicepark.mix": "Service park environment",
  "sfx.mix": "Engine & sound effects",
  "tracks\\alsace.mix": "Rallye de France - Alsace",
  "tracks\\argentina.mix": "Rally Argentina",
  "tracks\\australia.mix": "Rally Australia",
  "tracks\\finland.mix": "Rally Finland",
  "tracks\\germany.mix": "Rallye Deutschland",
  "tracks\\greece.mix": "Acropolis Rally (Greece)",
  "tracks\\mexico.mix": "Rally Mexico",
  "tracks\\montecarlo.mix": "Rallye Monte-Carlo",
  "tracks\\portugal.mix": "Rally de Portugal",
  "tracks\\sardinia.mix": "Rally Italia Sardegna",
  "tracks\\spain.mix": "Rally de España",
  "tracks\\sweden.mix": "Rally Sweden",
  "tracks\\wales.mix": "Wales Rally GB",
});

const LOCAL_TIMESTAMP_FORMATTER = (() => {
  try {
    return new Intl.DateTimeFormat(undefined, {
      dateStyle: "medium",
      timeStyle: "short",
    });
  } catch {
    return null;
  }
})();

function cloneData(value) {
  return structuredClone(value);
}

function normalizeLegacyTabText(text) {
  return String(text)
    .replace(/\bin Tab 03\./gi, "in Video & Audio.")
    .replace(/\bTab 03\b/gi, "Video & Audio")
    .replace(/\b04 Mod Staging\b/gi, "Mods")
    .replace(/\b05 Game Tweaks\b/gi, "Tweaks");
}

function normalizeError(err) {
  if (err && typeof err === "object" && "code" in err && "message" in err) {
    return {
      code: String(err.code),
      message: normalizeLegacyTabText(err.message),
      detail: err.detail ? normalizeLegacyTabText(err.detail) : null,
      recoverable: err.recoverable !== false,
    };
  }
  if (typeof err === "string") {
    return {
      code: "IPC_ERROR",
      message: normalizeLegacyTabText(err),
      detail: null,
      recoverable: true,
    };
  }
  return {
    code: "IPC_ERROR",
    message:
      err && err.message
        ? normalizeLegacyTabText(err.message)
        : "Unexpected error occurred.",
    detail: null,
    recoverable: true,
  };
}

function formatLocalTimestamp(utcIso) {
  if (!utcIso) {
    return "Unknown";
  }
  const raw = String(utcIso);
  const parsed = new Date(raw);
  if (!Number.isFinite(parsed.getTime())) {
    return raw;
  }
  if (LOCAL_TIMESTAMP_FORMATTER) {
    return LOCAL_TIMESTAMP_FORMATTER.format(parsed);
  }
  return parsed.toLocaleString();
}

function getMixTargetDescription(relativePath) {
  const key = String(relativePath || "").replace(/\//g, "\\").toLowerCase();
  if (Object.prototype.hasOwnProperty.call(MIX_TARGET_LABELS, key)) {
    return MIX_TARGET_LABELS[key];
  }
  return isTrackTarget(relativePath) ? "Track archive" : "Game archive";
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
  activeView: "play",
  env: null,
  config: null,
  configDraft: cloneData(DEFAULT_WRC4_CONFIG),
  configReadOnlyDraft: false,
  lastConfigSave: null,
  graphics: null,
  dxvkDraft: cloneData(DEFAULT_DXVK_SETTINGS),
  selectedDxvkVersion: "V2_7_1",
  playRendererIntent: null,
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
  dom.heroStatusDot = document.getElementById("hero-status-dot");
  dom.heroStatusText = document.getElementById("hero-status-text");
  dom.heroMetaSep = document.getElementById("hero-meta-sep");
  dom.heroSummarySpec = document.getElementById("hero-summary-spec");
  dom.btnHeaderOpenGame = document.getElementById("btn-header-open-game");
  dom.btnHeaderOpenConfig = document.getElementById("btn-header-open-config");
  dom.btnHeaderOpenDxvkLog = document.getElementById("btn-header-open-dxvk-log");
  dom.headerViewButtons = Array.from(document.querySelectorAll("[data-header-view]"));
  dom.btnRefreshAll = document.getElementById("btn-refresh-all");
  dom.globalBannerSlot = document.getElementById("global-banner-slot");

  dom.navButtons = Array.from(document.querySelectorAll("[data-nav]"));
  dom.navModsCount = document.getElementById("nav-mods-count");
  dom.navTweaksCount = document.getElementById("nav-tweaks-count");
  dom.navTweaksDirtyDot = document.getElementById("nav-tweaks-dirty-dot");
  dom.viewPanels = Array.from(document.querySelectorAll("[data-view]"));

  dom.railSteamDot = document.getElementById("rail-steam-dot");
  dom.railSteamStatus = document.getElementById("rail-steam-status");
  dom.railWrapperStatus = document.getElementById("rail-wrapper-status");
  dom.btnLaunchWrc4 = document.getElementById("btn-launch-wrc4");
  dom.launchFeedbackSlot = document.getElementById("launch-feedback-slot");

  // Play view
  dom.playRendererPill = document.getElementById("play-renderer-pill");
  dom.playSegDxvk = document.getElementById("play-seg-dxvk");
  dom.playSegNative = document.getElementById("play-seg-native");
  dom.playSegDgVoodoo = document.getElementById("play-seg-dgvoodoo");
  dom.playRendererButtons = [dom.playSegDxvk, dom.playSegNative, dom.playSegDgVoodoo];
  dom.playRendererStrip = document.getElementById("play-renderer-strip");
  dom.playFpsRow = document.getElementById("play-fps-row");
  dom.playFpsCap = document.getElementById("play-fps-cap");
  dom.playFpsHint = document.getElementById("play-fps-hint");
  dom.btnPlayApplyFps = document.getElementById("btn-play-apply-fps");
  dom.playFpsAdvisory = document.getElementById("play-fps-advisory");
  dom.playRendererSummaryText = document.getElementById("play-renderer-summary-text");
  dom.btnPlayOpenGraphics = document.getElementById("btn-play-open-graphics");

  dom.playConfigDirtyPill = document.getElementById("play-config-dirty-pill");
  dom.btnPlaySaveConfig = document.getElementById("btn-play-save-config");
  dom.playDisplayNotice = document.getElementById("play-display-notice");
  dom.playResolution = document.getElementById("play-resolution");
  dom.playRefreshRate = document.getElementById("play-refresh-rate");
  dom.playDisplayMode = document.getElementById("play-display-mode");
  dom.playLockConfig = document.getElementById("play-lock-config");
  dom.playConfigStatusText = document.getElementById("play-config-status-text");
  dom.btnPlayOpenDisplay = document.getElementById("btn-play-open-display");

  dom.playModsCount = document.getElementById("play-mods-count");
  dom.playModsSub = document.getElementById("play-mods-sub");
  dom.btnPlayOpenMods = document.getElementById("btn-play-open-mods");
  dom.playTweaksCount = document.getElementById("play-tweaks-count");
  dom.playTweaksSub = document.getElementById("play-tweaks-sub");
  dom.btnPlayOpenTweaks = document.getElementById("btn-play-open-tweaks");
  dom.playFirewallSub = document.getElementById("play-firewall-sub");
  dom.playFirewallToggle = document.getElementById("play-firewall-toggle");
  dom.playFirewallNotice = document.getElementById("play-firewall-notice");
  dom.playAsiSub = document.getElementById("play-asi-sub");
  dom.btnPlayAsiSetup = document.getElementById("btn-play-asi-setup");
  dom.playAsiToggleWrap = document.getElementById("play-asi-toggle-wrap");
  dom.playAsiToggle = document.getElementById("play-asi-toggle");
  dom.playAsiNotice = document.getElementById("play-asi-notice");
  dom.playSavesCount = document.getElementById("play-saves-count");
  dom.playSavesSub = document.getElementById("play-saves-sub");
  dom.btnPlayBackupNow = document.getElementById("btn-play-backup-now");
  dom.btnPlayOpenSystem = document.getElementById("btn-play-open-system");
  dom.playSavesNotice = document.getElementById("play-saves-notice");

  // Video & Audio view — In-Game Display & Audio section
  dom.videoConfigSection = document.getElementById("video-config-section");
  dom.configNoticeSlot = document.getElementById("config-notice-slot");
  dom.configReadonlyWarning = document.getElementById("config-readonly-warning");
  dom.configCloudWarning = document.getElementById("config-cloud-warning");
  dom.configTuningAdvisory = document.getElementById("config-tuning-advisory");
  dom.configForm = document.getElementById("config-form");
  dom.configFileBadge = document.getElementById("config-file-badge");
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

  // Video & Audio view — Renderer & Wrapper section
  dom.videoRendererSection = document.getElementById("video-renderer-section");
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
  dom.dxvkV32Hint = document.getElementById("dxvk-v3-2-hint");
  dom.dxvkV271Hint = document.getElementById("dxvk-v2-7-1-hint");
  dom.dxvkGateStrip = document.getElementById("dxvk-gate-strip");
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
  dom.btnInstallDxvk = document.getElementById("btn-install-dxvk");
  dom.btnSaveDxvkConf = document.getElementById("btn-save-dxvk-conf");

  dom.dgVoodooDllPath = document.getElementById("dgvoodoo-dll-path");
  dom.dgVoodooConfPath = document.getElementById("dgvoodoo-conf-path");
  dom.btnPickDgVoodooDll = document.getElementById("btn-pick-dgvoodoo-dll");
  dom.btnPickDgVoodooConf = document.getElementById("btn-pick-dgvoodoo-conf");
  dom.btnClearDgVoodooConf = document.getElementById("btn-clear-dgvoodoo-conf");
  dom.btnImportDgVoodoo = document.getElementById("btn-import-dgvoodoo");

  // Mods view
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

  // Tweaks view
  dom.tweaksNoticeSlot = document.getElementById("tweaks-notice-slot");
  dom.tweaksDriftBanner = document.getElementById("tweaks-drift-banner");
  dom.tweaksShaBanner = document.getElementById("tweaks-sha-banner");
  dom.tweaksModAdvisory = document.getElementById("tweaks-mod-advisory");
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

  // System view
  dom.btnBrowseGameDir = document.getElementById("btn-browse-game-dir");
  dom.envGameDir = document.getElementById("env-game-dir");
  dom.envGameDirSource = document.getElementById("env-game-dir-source");
  dom.envSteamStatus = document.getElementById("env-steam-status");
  dom.envSteamCloudBadge = document.getElementById("env-steam-cloud-badge");
  dom.preflightDirNotice = document.getElementById("preflight-dir-notice");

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

  // Shared dialog
  dom.confirmDialog = document.getElementById("confirm-dialog");
  dom.dialogTitle = document.getElementById("dialog-title");
  dom.dialogDesc = document.getElementById("dialog-desc");
  dom.dialogBullets = document.getElementById("dialog-bullets");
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

function createPill(text, tone) {
  return el("span", "pill pill-" + (tone || "muted"), text);
}

function setPill(pillEl, text, tone) {
  if (!pillEl) {
    return;
  }
  pillEl.className = "pill pill-" + (tone || "muted");
  pillEl.textContent = text;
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

function renderNoticeSlot(slotEl, notice) {
  if (!slotEl) {
    return;
  }
  if (!notice) {
    slotEl.replaceChildren();
    return;
  }
  slotEl.replaceChildren(buildBannerElement(notice));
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

function isEnvFailed() {
  return Boolean(state.errors.env) || (!state.busy.init && Boolean(state.notices.global) && !state.env);
}

function isDxvkWrapper(activeWrapper) {
  return Boolean(activeWrapper && typeof activeWrapper === "object" && activeWrapper.Dxvk);
}

function isTrackTarget(relativePath) {
  return /^tracks[\\/]/i.test(relativePath);
}

function formatActiveWrapper(activeWrapper) {
  if (!activeWrapper || activeWrapper === "None") {
    return "Native DX9";
  }
  if (isDxvkWrapper(activeWrapper)) {
    return activeWrapper.Dxvk.version === "V3_2" ? "DXVK v3.2" : "DXVK v2.7.1";
  }
  if (activeWrapper === "DgVoodoo2") {
    return "dgVoodoo2";
  }
  if (activeWrapper === "UnknownExternalD3d9") {
    return "Unknown d3d9.dll";
  }
  return "Unknown";
}

function formatConflictCurrentWrapper(activeWrapper) {
  if (!activeWrapper || activeWrapper === "None") {
    return "Existing d3d9.dll (unprobed or added externally)";
  }
  return formatActiveWrapper(activeWrapper);
}

function getRendererUiState(gfx, selectedDxvkVersion) {
  if (!gfx) {
    return {
      activeKind: "unknown",
      activeLabel: "Pending",
      dxvkInstalled: false,
      isUnknownExternal: false,
      vulkanReady: false,
      vulkanLabel: "Probing...",
      vulkanTone: "info",
      recommendedVersion: null,
      supportsV32: false,
      supportsV271: false,
      supportsSelectedDxvk: false,
      canInstallDxvk: false,
      dxvkInstallDisabledReason: "Select the WRC 4 folder and wait for Vulkan probe.",
      canUseFpsCap: false,
      fpsCapDisabledReason: "DXVK must be installed and active to cap FPS via dxvk.conf.",
      dxvkButtonLabel: "Download & Install",
      dgVoodooNeedsDll: true,
    };
  }

  let activeKind = "native";
  if (isDxvkWrapper(gfx.activeWrapper)) {
    activeKind = "dxvk";
  } else if (gfx.activeWrapper === "DgVoodoo2") {
    activeKind = "dgvoodoo";
  } else if (gfx.activeWrapper === "UnknownExternalD3d9") {
    activeKind = "unknown-external";
  }

  const dxvkInstalled = activeKind === "dxvk";
  const isUnknownExternal = activeKind === "unknown-external";
  const recommendedVersion =
    gfx.recommendedDxvk === "V3_2" || gfx.recommendedDxvk === "V2_7_1"
      ? gfx.recommendedDxvk
      : null;

  let vulkanReady = false;
  let vulkanLabel = "Vulkan unavailable";
  let vulkanTone = "warn";
  if (gfx.vulkanStatus === "Available") {
    if (recommendedVersion === "V3_2") {
      vulkanReady = true;
      vulkanLabel = gfx.vulkanApiVersion ? "Vulkan " + gfx.vulkanApiVersion : "Vulkan 1.4+";
      vulkanTone = "ok";
    } else if (recommendedVersion === "V2_7_1") {
      vulkanReady = true;
      vulkanLabel = gfx.vulkanApiVersion ? "Vulkan " + gfx.vulkanApiVersion : "Vulkan 1.3";
      vulkanTone = "ok";
    } else {
      vulkanReady = false;
      vulkanLabel = "Vulkan 1.3+ required";
      vulkanTone = "warn";
    }
  } else if (gfx.vulkanStatus === "ProbeFailed") {
    vulkanReady = false;
    vulkanLabel = "Probe failed";
    vulkanTone = "err";
  }

  const supportsV32 = vulkanReady && recommendedVersion === "V3_2";
  const supportsV271 = vulkanReady && (recommendedVersion === "V3_2" || recommendedVersion === "V2_7_1");
  const supportsSelectedDxvk = selectedDxvkVersion === "V3_2" ? supportsV32 : supportsV271;

  let dxvkInstallDisabledReason = null;
  if (gfx.vulkanStatus !== "Available") {
    dxvkInstallDisabledReason = "Vulkan unavailable. Use Native DX9 or dgVoodoo2.";
  } else if (!vulkanReady) {
    dxvkInstallDisabledReason = "Vulkan 1.3+ required for DXVK. Use Native DX9 or dgVoodoo2.";
  } else if (!supportsSelectedDxvk) {
    dxvkInstallDisabledReason =
      "DXVK v3.2 requires Vulkan 1.4+. Select DXVK v2.7.1 for Vulkan 1.3 drivers.";
  }

  const canInstallDxvk = dxvkInstallDisabledReason === null;
  const canUseFpsCap = dxvkInstalled && vulkanReady;
  const canEditDxvkConf = vulkanReady || dxvkInstalled;

  let fpsCapDisabledReason = null;
  if (!canUseFpsCap) {
    if (!vulkanReady) {
      fpsCapDisabledReason = "FPS cap uses dxvk.conf and requires Vulkan 1.3+ with DXVK installed.";
    } else if (activeKind === "native") {
      fpsCapDisabledReason = "FPS cap uses dxvk.conf. Install DXVK to enable it.";
    } else if (activeKind === "dgvoodoo") {
      fpsCapDisabledReason = "FPS cap uses dxvk.conf, not dgVoodoo2. Configure caps in dgVoodoo.conf.";
    } else if (isUnknownExternal) {
      fpsCapDisabledReason = "FPS cap requires launcher-managed DXVK in the d3d9.dll slot.";
    } else {
      fpsCapDisabledReason = "Install DXVK to control FPS cap via dxvk.conf.";
    }
  }

  return {
    activeKind,
    activeLabel: formatActiveWrapper(gfx.activeWrapper),
    dxvkInstalled,
    isUnknownExternal,
    vulkanReady,
    vulkanLabel,
    vulkanTone,
    recommendedVersion,
    supportsV32,
    supportsV271,
    supportsSelectedDxvk,
    canInstallDxvk,
    dxvkInstallDisabledReason,
    canUseFpsCap,
    canEditDxvkConf,
    fpsCapDisabledReason,
    dxvkButtonLabel: dxvkInstalled ? "Reinstall DXVK" : "Download & Install",
    dgVoodooNeedsDll: activeKind !== "dgvoodoo",
  };
}

function isConfigDirty() {
  const baselineCfg = state.config || DEFAULT_WRC4_CONFIG;
  const baselineReadOnly = Boolean(state.env && state.env.configIsReadOnly);
  const d = state.configDraft;
  return (
    Boolean(state.configReadOnlyDraft) !== baselineReadOnly ||
    Number(d.languageId) !== Number(baselineCfg.languageId) ||
    Number(d.videoDeviceId) !== Number(baselineCfg.videoDeviceId) ||
    Boolean(d.wideScreen) !== Boolean(baselineCfg.wideScreen) ||
    Boolean(d.windowed) !== Boolean(baselineCfg.windowed) ||
    Boolean(d.tripleMonitor) !== Boolean(baselineCfg.tripleMonitor) ||
    Boolean(d.vSync) !== Boolean(baselineCfg.vSync) ||
    Number(d.multisampleQuality) !== Number(baselineCfg.multisampleQuality) ||
    Number(d.width) !== Number(baselineCfg.width) ||
    Number(d.height) !== Number(baselineCfg.height) ||
    Number(d.refreshRate) !== Number(baselineCfg.refreshRate) ||
    Number(d.audioDeviceId) !== Number(baselineCfg.audioDeviceId) ||
    Number(d.voices) !== Number(baselineCfg.voices) ||
    Boolean(d.mute) !== Boolean(baselineCfg.mute) ||
    String(d.speakers) !== String(baselineCfg.speakers)
  );
}

function isDxvkFpsDirty() {
  if (!state.graphics || !isDxvkWrapper(state.graphics.activeWrapper)) {
    return false;
  }
  const saved = state.graphics.dxvkConfig
    ? Number(state.graphics.dxvkConfig.maxFrameRate)
    : Number(DEFAULT_DXVK_SETTINGS.maxFrameRate);
  return (
    !Number.isSafeInteger(state.dxvkDraft.maxFrameRate) ||
    Number(state.dxvkDraft.maxFrameRate) !== saved
  );
}

function prefersReducedMotion() {
  return (
    typeof window.matchMedia === "function" &&
    window.matchMedia("(prefers-reduced-motion: reduce)").matches
  );
}

function revealNoticeSlot(slotEl) {
  if (!slotEl || slotEl.closest("[hidden]") || typeof slotEl.scrollIntoView !== "function") {
    return;
  }
  slotEl.scrollIntoView({
    behavior: prefersReducedMotion() ? "auto" : "smooth",
    block: "nearest",
  });
}

function isElementFocusable(node) {
  return Boolean(
    node &&
      node.isConnected &&
      !node.disabled &&
      !node.hidden &&
      !node.closest("[hidden]")
  );
}

function resolvePlayRendererFocus(preferredEl) {
  if (isElementFocusable(preferredEl)) {
    return preferredEl;
  }
  if (state.activeView !== "play") {
    return null;
  }
  const stripBtn = dom.playRendererStrip.querySelector("button:not(:disabled)");
  if (isElementFocusable(stripBtn)) {
    return stripBtn;
  }
  const intent = state.playRendererIntent;
  const intentBtn =
    intent === "dxvk"
      ? dom.playSegDxvk
      : intent === "native"
        ? dom.playSegNative
        : intent === "dgvoodoo"
          ? dom.playSegDgVoodoo
          : null;
  if (isElementFocusable(intentBtn)) {
    return intentBtn;
  }
  return (
    dom.playRendererButtons.find(
      (btn) => btn.classList.contains("is-active") && isElementFocusable(btn)
    ) ||
    dom.playRendererButtons.find((btn) => isElementFocusable(btn)) ||
    null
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
    const resolved = typeof triggerEl === "function" ? triggerEl() : triggerEl;
    if (isElementFocusable(resolved)) {
      resolved.focus();
    } else if (dom.viewTitle) {
      dom.viewTitle.focus();
    }
  }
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

    const bullets = Array.isArray(options.bullets) ? options.bullets.filter(Boolean) : [];
    if (bullets.length > 0) {
      dom.dialogBullets.hidden = false;
      dom.dialogBullets.replaceChildren(...bullets.map((line) => el("li", "", line)));
    } else {
      dom.dialogBullets.hidden = true;
      dom.dialogBullets.replaceChildren();
    }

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
      if (!result) {
        const resolvedFocus =
          typeof returnFocusTo === "function" ? returnFocusTo() : returnFocusTo;
        if (isElementFocusable(resolvedFocus)) {
          resolvedFocus.focus();
        }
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

function openAsiConsentDialog(triggerEl) {
  return openConfirmDialog({
    title: "Set up stock dialog bypass (version.dll)?",
    description:
      "This installs an embedded version.dll proxy into your WRC 4 folder so the launcher can skip the stock setup popup when starting the game.",
    bullets: [
      "Embedded in this launcher build with no internet download required.",
      "Only injects WRC4_LAUNCHER_SKIP_DIALOG=1 when launched from WRC 4 Launcher.",
      "Windows Defender or antivirus software may occasionally flag unsigned proxy DLLs as false positives.",
      "You can disable or remove version.dll anytime from System.",
    ],
    confirmLabel: "Install & Enable",
    cancelLabel: "Cancel",
    danger: false,
    returnFocusTo: triggerEl,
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

  for (const btn of dom.headerViewButtons) {
    btn.hidden = btn.dataset.headerView !== viewName;
  }

  if (options && options.sectionId) {
    const sectionEl = document.getElementById(options.sectionId);
    if (sectionEl) {
      if (options.focusView) {
        sectionEl.focus({ preventScroll: true });
      }
      if (typeof sectionEl.scrollIntoView === "function") {
        sectionEl.scrollIntoView({
          behavior: prefersReducedMotion() ? "auto" : "smooth",
          block: "start",
        });
      }
      return;
    }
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

function navigateToVideoSection(sectionId, options) {
  const opts = options || {};
  const focusEl = opts.focusEl;
  const focusSection = opts.focusSection !== false;
  switchView("video", { focusView: false });

  if (focusEl && isElementFocusable(focusEl)) {
    focusEl.focus({ preventScroll: true });
    if (typeof focusEl.scrollIntoView === "function") {
      focusEl.scrollIntoView({
        behavior: prefersReducedMotion() ? "auto" : "smooth",
        block: "nearest",
      });
    }
    return;
  }

  const sectionEl = sectionId ? document.getElementById(sectionId) : null;
  if (sectionEl) {
    if (focusSection) {
      sectionEl.focus({ preventScroll: true });
    }
    if (typeof sectionEl.scrollIntoView === "function") {
      sectionEl.scrollIntoView({
        behavior: prefersReducedMotion() ? "auto" : "smooth",
        block: "start",
      });
    }
  } else if (dom.viewTitle) {
    dom.viewTitle.focus();
  }
}

function renderAll() {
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
  dom.btnRefreshAll.disabled = hasAnyBusyOperation();
}

function renderHeader() {
  const env = state.env;
  const hasGameDir = Boolean(env && env.gameDir);
  const envFailed = isEnvFailed();
  const busy = hasAnyBusyOperation();

  dom.btnHeaderOpenGame.disabled = !hasGameDir || busy;
  dom.btnHeaderOpenConfig.disabled = !env || busy;
  dom.btnHeaderOpenDxvkLog.disabled = !hasGameDir || busy;

  if (envFailed) {
    dom.heroStatusDot.className = "status-dot red";
    dom.heroStatusText.textContent = "Environment detection failed";
    dom.heroMetaSep.hidden = true;
    dom.heroSummarySpec.hidden = true;
    return;
  }

  if (!env) {
    dom.heroStatusDot.className = "status-dot muted";
    dom.heroStatusText.textContent = "Checking environment...";
    dom.heroMetaSep.hidden = true;
    dom.heroSummarySpec.hidden = true;
    return;
  }

  if (!hasGameDir) {
    dom.heroStatusDot.className = "status-dot amber";
    dom.heroStatusText.textContent = "Select WRC 4 folder";
    dom.heroMetaSep.hidden = true;
    dom.heroSummarySpec.hidden = true;
    return;
  }

  if (!env.steamRunning) {
    dom.heroStatusDot.className = "status-dot amber";
    dom.heroStatusText.textContent = "Start Steam before playing";
  } else {
    dom.heroStatusDot.className = "status-dot green";
    dom.heroStatusText.textContent = "Ready to race";
  }

  const d = state.configDraft;
  dom.heroMetaSep.hidden = false;
  dom.heroSummarySpec.hidden = false;
  dom.heroSummarySpec.textContent =
    d.width + "×" + d.height + " · " + d.refreshRate + " Hz · " + (d.windowed ? "Windowed" : "Fullscreen");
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
      text: "Auto-detection did not find WRC 4 via Steam. Select your WRC 4 folder (containing WRC4.exe and MIXFILES.LST) to enable Video & Audio, Firewall blocking, Mods, Tweaks, and launching.",
      actionLabel: state.busy.dirPick ? "Selecting..." : "Browse folder…",
      actionDisabled: hasAnyBusyOperation(),
      onAction: handleBrowseGameDir,
    });
    return;
  }

  renderNoticeSlot(dom.globalBannerSlot, null);
}

function renderNavBadges() {
  const hasGameDir = Boolean(state.env && state.env.gameDir);
  if (!hasGameDir) {
    dom.navModsCount.textContent = "0";
  } else if (!state.staging) {
    dom.navModsCount.textContent = state.errors.staging ? "Error" : "…";
  } else {
    dom.navModsCount.textContent = String(state.staging.entries.length);
  }

  const tweaksCount = state.gameTweaks ? countActiveGameTweaks(state.gameTweaks.appliedTweaks) : 0;
  dom.navTweaksCount.textContent = String(tweaksCount);

  const dirty = hasGameDir && !isEnvFailed() && isGameTweaksDirty();
  dom.navTweaksDirtyDot.hidden = !dirty;
}

function renderLaunchDock() {
  const env = state.env;
  const hasGameDir = Boolean(env && env.gameDir);
  const envFailed = isEnvFailed();

  if (!env) {
    dom.railSteamDot.className = envFailed ? "status-dot red" : "status-dot muted";
    dom.railSteamStatus.textContent = envFailed ? "Unavailable" : "Checking...";
    dom.railSteamStatus.className = envFailed ? "dock-val tone-err" : "dock-val";
  } else if (env.steamRunning) {
    dom.railSteamDot.className = "status-dot green";
    dom.railSteamStatus.textContent = env.steamCloudActive ? "Running (Cloud)" : "Running";
    dom.railSteamStatus.className = "dock-val tone-ok";
  } else {
    dom.railSteamDot.className = "status-dot amber";
    dom.railSteamStatus.textContent = "Not running";
    dom.railSteamStatus.className = "dock-val tone-warn";
  }

  if (envFailed) {
    dom.railWrapperStatus.textContent = "Unavailable";
    dom.railWrapperStatus.className = "dock-val mono tone-err";
  } else if (!hasGameDir) {
    dom.railWrapperStatus.textContent = "No folder";
    dom.railWrapperStatus.className = "dock-val mono tone-warn";
  } else if (!state.graphics) {
    dom.railWrapperStatus.textContent = state.errors.graphics ? "Probe failed" : "Pending";
    dom.railWrapperStatus.className = state.errors.graphics
      ? "dock-val mono tone-err"
      : "dock-val mono";
  } else {
    dom.railWrapperStatus.textContent = formatActiveWrapper(state.graphics.activeWrapper);
    dom.railWrapperStatus.className =
      state.graphics.activeWrapper === "UnknownExternalD3d9"
        ? "dock-val mono tone-warn"
        : "dock-val mono";
  }

  const anyBusy = hasAnyBusyOperation();
  dom.btnLaunchWrc4.disabled = !hasGameDir || anyBusy;
  setButtonText(dom.btnLaunchWrc4, state.busy.launch ? "Launching..." : "Play WRC 4");

  const slot = dom.launchFeedbackSlot;
  if (state.notices.launch) {
    slot.hidden = false;
    slot.className =
      state.notices.launch.tone === "warn"
        ? "launch-feedback is-warn"
        : "launch-feedback is-err";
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
    const skipTag = state.launchResult.dialogSkipActive ? ", Skip dialog" : "";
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
          skipTag +
          ")"
      )
    );
    return;
  }

  slot.hidden = true;
  slot.replaceChildren();
}

function setSelectValueWithFallback(selectEl, rawValue, formatCustomLabel) {
  const value = String(rawValue);
  for (const staleOption of selectEl.querySelectorAll('option[data-custom="true"]')) {
    staleOption.remove();
  }
  const hasOption = Array.from(selectEl.options).some((opt) => opt.value === value);
  if (!hasOption) {
    const label =
      typeof formatCustomLabel === "function" ? formatCustomLabel(value) : "Custom (" + value + ")";
    const customOption = el("option", null, label);
    customOption.value = value;
    customOption.dataset.custom = "true";
    selectEl.appendChild(customOption);
  }
  selectEl.value = value;
}

function renderPlayView() {
  const env = state.env;
  const hasGameDir = Boolean(env && env.gameDir);
  const envFailed = isEnvFailed();
  const anyBusy = hasAnyBusyOperation();
  const rState = getRendererUiState(state.graphics, state.selectedDxvkVersion);

  // Renderer pill + segmented state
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
  dom.playSegDxvk.title =
    state.graphics && !rState.vulkanReady ? rState.vulkanLabel : "";

  dom.playSegNative.classList.toggle("is-active", rState.activeKind === "native");
  dom.playSegNative.classList.toggle("is-intent", intent === "native" && rState.activeKind !== "native");
  dom.playSegNative.setAttribute("aria-pressed", String(rState.activeKind === "native"));
  dom.playSegNative.disabled = anyBusy || !hasGameDir || !state.graphics;

  dom.playSegDgVoodoo.classList.toggle("is-active", rState.activeKind === "dgvoodoo");
  dom.playSegDgVoodoo.classList.toggle("is-intent", intent === "dgvoodoo" && rState.activeKind !== "dgvoodoo");
  dom.playSegDgVoodoo.setAttribute("aria-pressed", String(rState.activeKind === "dgvoodoo"));
  dom.playSegDgVoodoo.disabled = anyBusy || !hasGameDir || !state.graphics;

  // Dynamic setup strip under renderer segmented control
  const strip = dom.playRendererStrip;
  let expandedIntent = null;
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
    const nodes = [text];
    if (rState.canInstallDxvk) {
      const btn = el("button", "btn btn-primary", state.busy.dxvkInstall ? "Installing..." : "Download & Install");
      btn.type = "button";
      btn.disabled = anyBusy;
      btn.addEventListener("click", handleInstallDxvk);
      nodes.push(btn);
    }
    strip.replaceChildren(...nodes);
  } else if (intent === "native" && rState.activeKind !== "native") {
    expandedIntent = "native";
    strip.hidden = false;
    strip.className = "setup-strip amber";
    const btn = el("button", "btn btn-danger", state.busy.wrapperRemove ? "Removing..." : "Remove wrapper");
    btn.type = "button";
    btn.disabled = anyBusy;
    btn.addEventListener("click", handleRemoveWrapper);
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
      el("span", "setup-strip-text", rState.vulkanLabel + ". Use Native DX9 or import dgVoodoo2."),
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
      el("span", "setup-strip-text", "An unrecognized external d3d9.dll is present in the game folder."),
      btn
    );
  } else {
    strip.hidden = true;
    strip.replaceChildren();
  }

  dom.playSegDxvk.setAttribute("aria-expanded", String(!strip.hidden && expandedIntent === "dxvk"));
  dom.playSegNative.setAttribute("aria-expanded", String(!strip.hidden && expandedIntent === "native"));
  dom.playSegDgVoodoo.setAttribute("aria-expanded", String(!strip.hidden && expandedIntent === "dgvoodoo"));

  // Play FPS cap control (dxvk.conf)
  const fpsDisabled = anyBusy || !hasGameDir || !rState.canUseFpsCap;
  const draftFps = state.dxvkDraft.maxFrameRate;
  const fpsDraftInvalid = !Number.isSafeInteger(draftFps);
  dom.playFpsRow.classList.toggle("is-disabled", !rState.canUseFpsCap);
  dom.playFpsCap.disabled = fpsDisabled;
  setSelectValueWithFallback(
    dom.playFpsCap,
    fpsDraftInvalid ? "invalid" : draftFps,
    (v) =>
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

  const fpsDirty = rState.canUseFpsCap && isDxvkFpsDirty();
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

  // Play Display quick card (Config.ini)
  const d = state.configDraft;
  const resValue = d.width + "x" + d.height;
  setSelectValueWithFallback(dom.playResolution, resValue, () => d.width + " × " + d.height + " (Custom)");
  setSelectValueWithFallback(dom.playRefreshRate, d.refreshRate, (v) => v + " Hz (Custom)");
  dom.playDisplayMode.value = d.windowed ? "windowed" : "fullscreen";
  dom.playLockConfig.checked = Boolean(state.configReadOnlyDraft);

  dom.playResolution.disabled = anyBusy || envFailed;
  dom.playRefreshRate.disabled = anyBusy || envFailed;
  dom.playDisplayMode.disabled = anyBusy || envFailed;
  dom.playLockConfig.disabled = anyBusy || envFailed;

  const cfgDirty = !envFailed && isConfigDirty();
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

  // Right surface summary rows
  // Mods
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
        ? staged + (staged === 1 ? " archive replaced" : " archives replaced") + " with vanilla backup"
        : "All allowlisted .MIX files are vanilla.";
  }

  // Tweaks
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
      dom.playTweaksSub.textContent = "Live Data.mix differs from expected checksum. Review in Tweaks.";
    } else if (gt.hasActiveTweaks) {
      dom.playTweaksCount.textContent = activeCount + " active";
      dom.playTweaksSub.textContent = "Patched on " + (gt.baseSource === "StagedMod" ? "staged Data.mix mod." : "vanilla Data.mix.");
    } else if (gt.liveState === "StagedModOnly") {
      dom.playTweaksCount.textContent = "Mod only";
      dom.playTweaksSub.textContent = "Staged external Data.mix mod with no launcher tweaks.";
    } else {
      dom.playTweaksCount.textContent = "Vanilla";
      dom.playTweaksSub.textContent = "No launcher tweaks applied to Data.mix.";
    }
  }

  // Startup Freeze Fix (outbound firewall)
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

  // Skip Stock Dialog (ASI version.dll)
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

  // Save backups summary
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
      : snapStatus.liveFileCount + (snapStatus.liveFileCount === 1 ? " live save file" : " live save files");
  }
  dom.btnPlayBackupNow.disabled = anyBusy || envFailed || !snapStatus || snapStatus.liveFileCount === 0;
  setButtonText(dom.btnPlayBackupNow, state.busy.saveSnapshot ? "Working..." : "Backup now");
  renderNoticeSlot(dom.playSavesNotice, state.notices.saveSnapshots);
}

function syncConfigFormFromDraft(fields) {
  const d = state.configDraft;
  const shouldSync = (name) => !fields || fields.includes(name);
  if (shouldSync("readOnly")) dom.cfgReadOnly.checked = Boolean(state.configReadOnlyDraft);
  if (shouldSync("width")) dom.cfgWidth.value = String(d.width);
  if (shouldSync("height")) dom.cfgHeight.value = String(d.height);
  if (shouldSync("refreshRate")) dom.cfgRefreshRate.value = String(d.refreshRate);
  if (shouldSync("videoDeviceId")) dom.cfgVideoDevice.value = String(d.videoDeviceId);
  if (shouldSync("multisampleQuality")) {
    setSelectValueWithFallback(dom.cfgMultisample, d.multisampleQuality, (v) => "Custom (" + v + ")");
  }
  if (shouldSync("languageId")) {
    setSelectValueWithFallback(dom.cfgLanguageId, d.languageId, (v) => "Custom (ID " + v + ")");
  }
  if (shouldSync("wideScreen")) dom.cfgWideScreen.checked = Boolean(d.wideScreen);
  if (shouldSync("windowed")) dom.cfgWindowed.checked = Boolean(d.windowed);
  if (shouldSync("tripleMonitor")) dom.cfgTripleMonitor.checked = Boolean(d.tripleMonitor);
  if (shouldSync("vSync")) dom.cfgVSync.checked = Boolean(d.vSync);
  if (shouldSync("audioDeviceId")) dom.cfgAudioDevice.value = String(d.audioDeviceId);
  if (shouldSync("voices")) {
    setSelectValueWithFallback(dom.cfgVoices, d.voices, (v) => "Custom (" + v + ")");
  }
  if (shouldSync("speakers")) {
    setSelectValueWithFallback(dom.cfgSpeakers, d.speakers, (v) => "Custom (" + v + ")");
  }
  if (shouldSync("mute")) dom.cfgMute.checked = Boolean(d.mute);
}

function renderConfigTuningAdvisory() {
  const msaa = Number(state.configDraft.multisampleQuality);
  const voices = Number(state.configDraft.voices);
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

function renderConfigView() {
  const env = state.env;
  const envFailed = isEnvFailed();
  dom.configPathText.textContent = env ? env.configPath : envFailed ? "Unavailable" : "Detecting...";

  if (!env) {
    setPill(dom.configFileBadge, envFailed ? "Unavailable" : "Pending", envFailed ? "err" : "info");
  } else if (!env.configExists) {
    setPill(dom.configFileBadge, "Will create on save", "warn");
  } else if (env.configIsReadOnly) {
    setPill(dom.configFileBadge, "Read-Only", "warn");
  } else {
    setPill(dom.configFileBadge, "Writable", "ok");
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
          : "Read-Only active: clicking Save or Play inside the stock WRC 4 setup dialog triggers CANNOTSAVECONFIG. Use this launcher to edit settings, enable Stock Dialog Bypass in System, or uncheck Read-Only.";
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
  dom.btnSaveConfig.disabled = anyBusy;
  setButtonText(dom.btnSaveConfig, state.busy.configSave ? "Saving Config.ini..." : "Save Config.ini");
  dom.btnResetConfig.disabled = anyBusy;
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
      const missingOpt = el("option", null, selectedGpu.deviceName + " (Unavailable - reset to Auto)");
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

function renderDxvkFpsAdvisory() {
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

function renderGraphicsView() {
  const hasGameDir = Boolean(state.env && state.env.gameDir);
  const envFailed = isEnvFailed();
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

  const busyAnyGfx = !hasGameDir || hasAnyBusyOperation();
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
    gfx && !rState.supportsV271
      ? rState.vulkanLabel + "."
      : "Compatible with Vulkan 1.3 drivers.";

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
  setButtonText(
    dom.btnInstallDxvk,
    state.busy.dxvkInstall ? "Downloading and verifying SHA-256..." : rState.dxvkButtonLabel
  );

  dom.btnSaveDxvkConf.disabled = dxvkConfDisabled;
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
      setPill(dom.stagingCountBadge, "Unavailable", "err");
    } else if (hasGameDir && state.errors.staging) {
      setPill(dom.stagingCountBadge, "Probe failed", "err");
    } else {
      setPill(dom.stagingCountBadge, "0 / 0 replaced", "muted");
    }
    dom.stagingDirText.textContent = "Not available";
    dom.stagingBackupText.textContent = "Not available";
    setButtonText(dom.scopeAll, "All (0)");
    setButtonText(dom.scopeStaged, "Replaced (0)");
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
      ? "Environment detection failed; mods unavailable."
      : hasGameDir && state.errors.staging
        ? "Could not load .MIX mod targets."
        : hasGameDir
          ? "Loading .MIX mod targets..."
          : "Select your WRC 4 folder in System to manage .MIX mods.";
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

  setPill(dom.stagingCountBadge, stagedCount + " / " + totalCount + " replaced", stagedCount > 0 ? "ok" : "info");
  dom.stagingDirText.textContent = staging.stagingDir;
  dom.stagingBackupText.textContent = staging.backupDir;

  setButtonText(dom.scopeAll, "All (" + totalCount + ")");
  setButtonText(dom.scopeStaged, "Replaced (" + stagedCount + ")");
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
    if (needle) {
      const desc = getMixTargetDescription(target).toLowerCase();
      if (!target.toLowerCase().includes(needle) && !desc.includes(needle)) {
        return false;
      }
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

    // Target + friendly description
    const targetTd = document.createElement("td");
    const targetWrap = el("div", "mod-target-cell");
    targetWrap.appendChild(el("span", "mod-target-desc", getMixTargetDescription(targetPath)));
    targetWrap.appendChild(el("span", "mod-target-file mono", targetPath));
    targetTd.appendChild(targetWrap);
    tr.appendChild(targetTd);

    // State
    const stateTd = document.createElement("td");
    const isDataMixRow = targetPath.toLowerCase() === "data.mix";
    const gt = isDataMixRow ? state.gameTweaks : null;
    const isTweakedLive = Boolean(gt && gt.hasActiveTweaks && gt.liveState === "Tweaked");
    const isTweaksDrifted = Boolean(
      gt &&
        (gt.liveState === "DriftedResetToVanilla" || gt.liveState === "DriftedUnknownExternal")
    );
    const primaryPill = entry ? createPill("Replaced", "ok") : createPill("Vanilla", "muted");
    if (isTweakedLive) {
      const activeTweaksCount = countActiveGameTweaks(gt.appliedTweaks);
      const stack = el("div", "staging-state-stack");
      stack.appendChild(primaryPill);
      const tweaksPill = createPill(
        "+" + activeTweaksCount + (activeTweaksCount === 1 ? " tweak" : " tweaks"),
        "info"
      );
      tweaksPill.title = "Active tweaks are composed onto Data.mix.";
      stack.appendChild(tweaksPill);
      stateTd.appendChild(stack);
    } else if (isTweaksDrifted) {
      const stack = el("div", "staging-state-stack");
      stack.appendChild(primaryPill);
      const driftedPill = createPill("Tweaks drifted", "warn");
      driftedPill.title = "Live Data.mix drifted from expected tweaks checksum.";
      stack.appendChild(driftedPill);
      stateTd.appendChild(stack);
    } else {
      stateTd.appendChild(primaryPill);
    }
    tr.appendChild(stateTd);

    // Deploy mode
    const modeTd = document.createElement("td");
    if (!entry) {
      modeTd.appendChild(el("span", "caption-text", "Stock"));
    } else if (entry.deployMode === "Hardlink") {
      modeTd.appendChild(createPill("Hardlink", "ok"));
    } else {
      const copyPill = createPill("Copy", "warn");
      copyPill.title = "Copied instead of hardlinked (cross-volume or non-NTFS filesystem)";
      modeTd.appendChild(copyPill);
    }
    tr.appendChild(modeTd);

    // SHA-256
    const hashTd = document.createElement("td");
    if (!entry) {
      hashTd.appendChild(el("span", "caption-text", "n/a"));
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
      const confirmBtn = el(
        "button",
        "btn btn-danger",
        isRowWorking ? "Restoring..." : "Confirm restore"
      );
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
      const stageLabel = isRowWorking
        ? "Working..."
        : entry
          ? "Replace…"
          : "Select Mod (.mix)…";
      const stageBtn = el("button", "btn btn-secondary", stageLabel);
      stageBtn.type = "button";
      stageBtn.disabled = isBusyRowLock;
      stageBtn.setAttribute("aria-label", stageLabel + " for " + targetPath);
      stageBtn.addEventListener("click", () => handleStageModFile(targetPath));
      actionGroup.appendChild(stageBtn);

      if (focusTarget && focusTarget.path === targetPath && focusTarget.role === "stage") {
        pendingFocusNode = stageBtn;
      }

      if (entry) {
        const restoreBtn = el("button", "btn btn-secondary", "Restore Vanilla");
        restoreBtn.type = "button";
        restoreBtn.disabled = isBusyRowLock;
        restoreBtn.setAttribute("aria-label", "Restore Vanilla " + targetPath);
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
    return "Staged external Data.mix mod (Mods)";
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

  renderNoticeSlot(dom.tweaksNoticeSlot, state.notices.gameTweaks);

  const isDrifted = Boolean(
    status &&
      (status.liveState === "DriftedResetToVanilla" ||
        status.liveState === "DriftedUnknownExternal")
  );

  // Drift banner takes priority and suppresses SHA_DATAMIX_MODIFIED when drifted.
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

  // External Data.mix composition advisory when a staged mod is the base or live Data.mix
  if (
    hasGameDir &&
    !envFailed &&
    status &&
    (status.baseSource === "StagedMod" || status.liveState === "StagedModOnly")
  ) {
    dom.tweaksModAdvisory.hidden = false;
    dom.tweaksModAdvisory.replaceChildren(
      buildBannerElement({
        tone: "info",
        title: "External Data.mix mod in use",
        text:
          status.liveState === "StagedModOnly"
            ? "A staged Data.mix mod is active with no launcher tweaks. WRC 4 may show SHA_DATAMIX_MODIFIED on the main menu even though tweaks are off."
            : isDrifted
              ? "Base archive is your staged external Data.mix mod from Mods. Reset to Vanilla removes launcher tweaks while keeping that staged mod active."
              : "Tweaks are composed on top of your staged external Data.mix mod from Mods. Reset to Vanilla removes launcher tweaks while keeping that staged mod active.",
        actionLabel: "Open Mods",
        onAction: () => switchView("mods", { focusView: true }),
      })
    );
  } else {
    dom.tweaksModAdvisory.hidden = true;
    dom.tweaksModAdvisory.replaceChildren();
  }

  if (envFailed) {
    setPill(dom.tweaksStateBadge, "Unavailable", "err");
    dom.tweaksBaseSource.textContent = "Unavailable";
    dom.tweaksActiveCount.textContent = "0";
    dom.tweaksDeployMode.textContent = "Unavailable";
    dom.tweaksLiveSha.textContent = "Unavailable";
    dom.tweaksExpectedSha.textContent = "Unavailable";
    dom.tweaksComposedPath.textContent = "Unavailable";
    dom.tweaksManifestPath.textContent = "Unavailable";
  } else if (!hasGameDir) {
    setPill(dom.tweaksStateBadge, "Needs game folder", "muted");
    dom.tweaksBaseSource.textContent = "Select WRC 4 folder in System";
    dom.tweaksActiveCount.textContent = "0";
    dom.tweaksDeployMode.textContent = "None";
    dom.tweaksLiveSha.textContent = "Unavailable";
    dom.tweaksExpectedSha.textContent = "Unavailable";
    dom.tweaksComposedPath.textContent = "Unavailable";
    dom.tweaksManifestPath.textContent = "Unavailable";
  } else if (!status) {
    setPill(
      dom.tweaksStateBadge,
      state.errors.gameTweaks ? "Probe failed" : "Checking...",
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
    setPill(dom.tweaksStateBadge, badgeMeta.text, badgeMeta.tone);
    dom.tweaksBaseSource.textContent = formatTweaksBaseSource(status.baseSource);
    dom.tweaksActiveCount.textContent = String(countActiveGameTweaks(status.appliedTweaks));
    dom.tweaksDeployMode.textContent = formatTweaksDeployMode(status.deployMode);
    dom.tweaksLiveSha.textContent = status.liveSha256 || "Missing";
    dom.tweaksExpectedSha.textContent = status.expectedSha256 || "None";
    dom.tweaksComposedPath.textContent = status.composedPath || "Unavailable";
    dom.tweaksManifestPath.textContent = status.manifestPath || "Unavailable";
  }

  const controlsDisabled = envFailed || !hasGameDir || !status || anyBusy;
  for (const input of [
    dom.tweakSkipIntro,
    dom.tweakNoWaterDrops,
    dom.tweakCleanCar,
    dom.tweakNoBloom,
    dom.tweakNoDof,
    dom.tweakNoMotionBlur,
    dom.tweakNoLensFlare,
    dom.tweakNoVignetting,
  ]) {
    input.disabled = controlsDisabled;
  }
  for (const radio of dom.tweakShadowRadios) {
    radio.disabled = controlsDisabled;
  }

  if (dirty) {
    setPill(dom.tweaksDirtyPill, "Pending changes", "warn");
  } else if (status && status.hasActiveTweaks) {
    const n = countActiveGameTweaks(status.appliedTweaks);
    setPill(dom.tweaksDirtyPill, "Applied (" + n + ")", "ok");
  } else {
    setPill(dom.tweaksDirtyPill, "Vanilla", "muted");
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

function formatGameDirSource(source) {
  if (source === "RegistryVdf") {
    return { text: "Steam VDF", tone: "ok" };
  }
  if (source === "Manual") {
    return { text: "Manual folder", tone: "info" };
  }
  return { text: "Not found", tone: "err" };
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

function renderSystemView() {
  const env = state.env;
  const hasGameDir = Boolean(env && env.gameDir);
  const envFailed = isEnvFailed();
  const busy = hasAnyBusyOperation();

  dom.btnBrowseGameDir.disabled = busy;

  if (!env) {
    if (envFailed) {
      dom.envGameDir.textContent = "Unavailable (environment detection failed)";
      setPill(dom.envGameDirSource, "Unavailable", "err");
      setPill(dom.envSteamStatus, "Unavailable", "err");
    } else {
      dom.envGameDir.textContent = "Detecting...";
      setPill(dom.envGameDirSource, "Pending", "info");
      setPill(dom.envSteamStatus, "Checking...", "info");
    }
    dom.envSteamCloudBadge.hidden = true;
  } else {
    dom.envGameDir.textContent = env.gameDir || "Not detected (select WRC 4 folder)";
    const srcMeta = formatGameDirSource(env.gameDirSource);
    setPill(dom.envGameDirSource, srcMeta.text, srcMeta.tone);
    setPill(dom.envSteamStatus, env.steamRunning ? "Running" : "Not running", env.steamRunning ? "ok" : "warn");
    dom.envSteamCloudBadge.hidden = !env.steamCloudActive;
  }

  renderNoticeSlot(dom.preflightDirNotice, state.notices.dir);
  renderFirewallSection(hasGameDir);
  renderCpuSection();
  renderAsiSection(hasGameDir);
  renderPostLaunchSection();
  renderSaveSnapshotsSection();
}

function renderFirewallSection(hasGameDir) {
  const fw = state.firewall;
  const envFailed = isEnvFailed();
  if (!fw) {
    if (state.errors.firewall) {
      setPill(dom.firewallStateBadge, "Probe failed", "err");
    } else if (envFailed || (!state.busy.init && !state.busy.dirPick)) {
      setPill(dom.firewallStateBadge, "Unavailable", envFailed ? "err" : "warn");
    } else {
      setPill(dom.firewallStateBadge, "Checking...", "info");
    }
    dom.firewallRulesDetail.hidden = true;
  } else if (fw.state === "Enabled") {
    setPill(dom.firewallStateBadge, "Enabled", "ok");
  } else if (fw.state === "Disabled") {
    setPill(dom.firewallStateBadge, "Disabled", "warn");
  } else {
    setPill(dom.firewallStateBadge, "Unknown (Elevation Required)", "info");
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
      : "Enable block (UAC)"
  );
  setButtonText(
    dom.btnFirewallDisable,
    state.busy.firewall && state.busy.firewallAction === "disable"
      ? "Waiting for UAC..."
      : "Remove block (UAC)"
  );

  renderNoticeSlot(dom.firewallNotice, state.notices.firewall);
}

function renderCpuSection() {
  const cpu = state.cpu;
  if (!cpu) {
    if (state.cpuError) {
      setPill(dom.cpuTopologySummary, "Probe failed", "err");
      dom.cpuTopologyDetail.textContent =
        "Could not detect processor topology (" +
        state.cpuError.code +
        "): " +
        state.cpuError.message +
        " Using Windows default scheduling.";
    } else if (isEnvFailed()) {
      setPill(dom.cpuTopologySummary, "Unavailable", "warn");
      dom.cpuTopologyDetail.textContent = "Environment detection failed; processor topology unavailable.";
    } else {
      setPill(dom.cpuTopologySummary, "Probing...", "info");
      dom.cpuTopologyDetail.textContent = "Detecting processor topology...";
    }
  } else if (cpu.isHybrid) {
    setPill(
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
    setPill(dom.cpuTopologySummary, cpu.logicalCount + " logical (Uniform)", "info");
    dom.cpuTopologyDetail.textContent =
      "Uniform CPU topology (" +
      cpu.logicalCount +
      " logical CPUs). Affinity pinning is locked to Windows default.";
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

function renderAsiSection(hasGameDir) {
  const busy = hasAnyBusyOperation();
  const envFailed = isEnvFailed();

  if (envFailed) {
    setPill(dom.asiStateBadge, "Unavailable", "err");
    dom.asiStateDetail.textContent = "Environment detection failed; ASI proxy status unavailable.";
    dom.asiSkipDialogToggle.checked = false;
    dom.asiSkipDialogToggle.disabled = true;
    dom.btnAsiDeploy.disabled = true;
    dom.btnAsiRemove.disabled = true;
  } else if (!hasGameDir) {
    setPill(dom.asiStateBadge, "Needs game folder", "muted");
    dom.asiStateDetail.textContent = "Select the WRC 4 installation folder to manage version.dll.";
    dom.asiSkipDialogToggle.checked = false;
    dom.asiSkipDialogToggle.disabled = true;
    dom.btnAsiDeploy.disabled = true;
    dom.btnAsiRemove.disabled = true;
  } else if (!state.asi) {
    setPill(
      dom.asiStateBadge,
      state.errors.asi ? "Unavailable" : "Checking...",
      state.errors.asi ? "err" : "info"
    );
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
      setPill(dom.asiStateBadge, "Installed (Managed)", "ok");
      dom.asiStateDetail.textContent = asi.skipStockDialog
        ? "Managed version.dll is active and stock dialog bypass is enabled for launcher starts."
        : "Managed version.dll is installed. Enable the checkbox above to skip the stock setup dialog on launch.";
    } else if (asi.state === "UnknownExternalVersionDll") {
      setPill(dom.asiStateBadge, "Foreign version.dll", "warn");
      dom.asiStateDetail.textContent =
        "An unrecognized version.dll was found in the game folder. Replacing it backs up the original to _wrc4_launcher\\unknown_version.dll.bak.";
    } else if (asi.state === "ManifestWithoutDll") {
      setPill(dom.asiStateBadge, "Missing version.dll", "warn");
      dom.asiStateDetail.textContent =
        "Launcher manifest exists, but version.dll is missing from the game folder. Reinstall or remove the manifest.";
    } else {
      setPill(dom.asiStateBadge, "Not installed", "muted");
      dom.asiStateDetail.textContent = asi.embeddedAvailable
        ? "Optional embedded version.dll ASI proxy is not installed. Stock WRC 4 setup dialog will appear on launch."
        : "Embedded wrc4_asi.dll is not included in this build.";
    }

    dom.btnAsiDeploy.disabled = busy || !asi.embeddedAvailable;
    setButtonText(
      dom.btnAsiDeploy,
      state.busy.asi
        ? "Working..."
        : asi.state === "InstalledManaged"
          ? "Reinstall / Update version.dll"
          : "Set up…"
    );
    dom.btnAsiRemove.disabled = busy || asi.state === "NotInstalled";
    setButtonText(dom.btnAsiRemove, state.busy.asi ? "Working..." : "Remove version.dll");
  }

  renderNoticeSlot(dom.asiNotice, state.notices.asi);
}

function renderPostLaunchSection() {
  const busy = hasAnyBusyOperation();
  const behavior = state.postLaunchBehavior || "KeepOpen";
  setPill(dom.postLaunchBadge, formatPostLaunchBehaviorLabel(behavior), "info");

  for (const radio of dom.postLaunchRadios) {
    radio.checked = radio.value === behavior;
    radio.disabled = busy;
  }

  renderNoticeSlot(dom.postLaunchNotice, state.notices.postLaunch);
}

function renderSaveSnapshotsSection() {
  const busy = hasAnyBusyOperation();
  const envFailed = isEnvFailed();
  const status = state.saveSnapshots;

  if (envFailed) {
    setPill(dom.saveSnapshotsCountBadge, "Unavailable", "err");
    dom.saveSnapshotsLiveDir.textContent = "Unavailable";
    dom.saveSnapshotsStoreDir.textContent = "Unavailable";
    dom.saveSnapshotsCloudWarning.hidden = true;
    dom.saveSnapshotsCloudWarning.replaceChildren();
    dom.saveSnapshotsTbody.replaceChildren();
    dom.saveSnapshotsEmptyState.hidden = false;
    dom.saveSnapshotsEmptyState.textContent = "Environment detection failed; save snapshots are unavailable.";
  } else if (!status) {
    if (state.errors.saveSnapshots) {
      setPill(dom.saveSnapshotsCountBadge, "Unavailable", "err");
      dom.saveSnapshotsLiveDir.textContent = "Unavailable";
      dom.saveSnapshotsStoreDir.textContent = "Unavailable";
      dom.saveSnapshotsEmptyState.hidden = false;
      dom.saveSnapshotsEmptyState.textContent = state.errors.saveSnapshots.message;
    } else {
      setPill(dom.saveSnapshotsCountBadge, "Checking...", "info");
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
    setPill(dom.saveSnapshotsCountBadge, countLabel, snapshots.length > 0 ? "ok" : "info");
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
        nameTd.appendChild(el("div", "", snap.label || snap.id));
        const metaText = snap.fileCount + (snap.fileCount === 1 ? " file" : " files");
        nameTd.appendChild(el("div", "caption-text tabular-nums", metaText));
        tr.appendChild(nameTd);

        const timeTd = el("td", "tabular-nums", formatLocalTimestamp(snap.createdAtUtc));
        timeTd.title = "UTC: " + snap.createdAtUtc;
        tr.appendChild(timeTd);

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

function applyGraphicsProbeResult(gfxStatus) {
  state.graphics = gfxStatus;
  state.playRendererIntent = null;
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
  state.playRendererIntent = null;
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
  state.notices = {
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
  };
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
    state.cpu = null;
    state.cpuError = normalizeError(cpuRes.reason);
    state.affinityMode = "Default";
  }

  if (saveSnapshotsRes.status === "fulfilled") {
    state.saveSnapshots = saveSnapshotsRes.value;
    state.errors.saveSnapshots = null;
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
    } else if (twkRes.status === "rejected") {
      const err = normalizeError(twkRes.reason);
      state.gameTweaks = null;
      state.gameTweaksDraft = cloneData(DEFAULT_GAME_TWEAKS);
      syncGameTweaksFormFromDraft();
      state.errors.gameTweaks = err;
      state.notices.gameTweaks = {
        tone: "err",
        title: "Tweaks probe failed (" + err.code + ")",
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
      !state.env || isEnvFailed() || !state.cpu || (!state.config && !state.errors.config);

    state.env = await api.setManualGameDir(selected);
    state.graphics = null;
    state.dxvkDraft = cloneData(DEFAULT_DXVK_SETTINGS);
    state.selectedDxvkVersion = "V2_7_1";
    state.playRendererIntent = null;
    syncDxvkFormFromDraft();
    state.firewall = null;
    state.asi = null;
    state.staging = null;
    state.gameTweaks = null;
    state.gameTweaksDraft = cloneData(DEFAULT_GAME_TWEAKS);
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
        state.cpu = null;
        state.cpuError = normalizeError(cpuRes.reason);
        state.affinityMode = "Default";
      }
    }

    if (gfxRes.status === "fulfilled") {
      applyGraphicsProbeResult(gfxRes.value);
      state.errors.graphics = null;
    } else {
      const err = normalizeError(gfxRes.reason);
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
    } else {
      const err = normalizeError(fwRes.reason);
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
    } else {
      const err = normalizeError(asiRes.reason);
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
    } else {
      const err = normalizeError(twkRes.reason);
      state.errors.gameTweaks = err;
      state.notices.gameTweaks = {
        tone: "err",
        title: "Tweaks probe failed (" + err.code + ")",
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

  const msaaRes = parseIntField(dom.cfgMultisample, "Anti-aliasing (FSAA / MSAA)", 0);
  if (!msaaRes.ok) return msaaRes;
  if (![0, 2, 4, 6].includes(msaaRes.value)) {
    return { ok: false, error: "Anti-aliasing (FSAA / MSAA) must be 0, 2, 4, or 6." };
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
  if (event && typeof event.preventDefault === "function") {
    event.preventDefault();
  }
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
    if (state.activeView !== "video") {
      switchView("video", { focusView: true, sectionId: "video-config-section" });
    }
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
    if (state.activeView !== "video") {
      switchView("video", { focusView: true, sectionId: "video-config-section" });
    }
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
  renderAll();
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

  const rState = getRendererUiState(state.graphics, state.selectedDxvkVersion);
  if (!rState.canInstallDxvk) {
    state.notices.graphics = {
      tone: "warn",
      title: "DXVK install unavailable",
      text: rState.dxvkInstallDisabledReason || "Vulkan 1.3+ is required for DXVK.",
      detail: null,
    };
    renderAll();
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
  const returnFocusTarget = fromPlayStrip ? () => resolvePlayRendererFocus(triggerEl) : triggerEl;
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
    renderAll();
    restoreFocusIfLost(returnFocusTarget);
  }
}

async function handleSaveDxvkConf() {
  if (hasAnyBusyOperation() || !state.env || !state.env.gameDir) {
    return;
  }

  const rState = getRendererUiState(state.graphics, state.selectedDxvkVersion);
  if (!rState.canEditDxvkConf) {
    state.notices.graphics = {
      tone: "warn",
      title: "DXVK unavailable",
      text: rState.fpsCapDisabledReason || "Vulkan 1.3+ or installed DXVK is required to save dxvk.conf.",
      detail: null,
    };
    renderAll();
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
    if (state.activeView !== "video") {
      switchView("video", { focusView: true, sectionId: "video-renderer-section" });
    }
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
      if (state.activeView !== "video") {
        switchView("video", { focusView: true, sectionId: "video-renderer-section" });
      }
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
    if (state.activeView !== "video") {
      switchView("video", { focusView: true, sectionId: "video-renderer-section" });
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
  const fromPlayStrip = Boolean(triggerEl && dom.playRendererStrip.contains(triggerEl));
  const returnFocusTarget = fromPlayStrip ? () => resolvePlayRendererFocus(triggerEl) : triggerEl;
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
    renderAll();
    restoreFocusIfLost(returnFocusTarget);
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
    } else if (err.code === "FIREWALL_ACCESS_DENIED") {
      state.notices.firewall = {
        tone: "warn",
        title: "Elevation denied",
        text: "Administrator permission is required to modify Windows Firewall rules.",
        detail: err.detail || err.message,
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

async function handleToggleAsiSkipDialog(event) {
  if (hasAnyBusyOperation() || !state.asi || state.asi.state !== "InstalledManaged") {
    return;
  }
  const sourceInput = event && event.currentTarget ? event.currentTarget : dom.asiSkipDialogToggle;
  const desired = Boolean(sourceInput.checked);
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

async function handleDeployAsi(options) {
  if (hasAnyBusyOperation() || !state.env || !state.env.gameDir) {
    return;
  }
  const triggerEl = document.activeElement instanceof HTMLElement ? document.activeElement : null;
  const requireConsent = Boolean(options && options.requireConsent);
  const autoEnableSkip = Boolean(options && options.autoEnableSkip);

  if (requireConsent) {
    const consented = await openAsiConsentDialog(triggerEl);
    if (!consented) {
      return;
    }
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
        description:
          "An existing version.dll not managed by WRC 4 Launcher was detected. Replacing it backs up the original to _wrc4_launcher\\unknown_version.dll.bak.",
        confirmLabel: "Backup & Replace",
        danger: true,
        returnFocusTo: triggerEl,
      });
      if (!confirmed) {
        return;
      }
      state.asi = await api.deployAsiProxy(true);
    }

    let skipToggleError = null;
    if (autoEnableSkip) {
      try {
        const saved = await api.setSkipStockDialog(true);
        state.asi.skipStockDialog = Boolean(saved);
      } catch (rawSkipErr) {
        skipToggleError = normalizeError(rawSkipErr);
      }
    }

    if (skipToggleError) {
      state.notices.asi = {
        tone: "warn",
        title: "version.dll installed, but failed to enable dialog bypass",
        text:
          (state.asi.backupExists
            ? "Managed version.dll installed (previous file backed up to _wrc4_launcher\\unknown_version.dll.bak). "
            : "Managed version.dll installed. ") + skipToggleError.message,
        detail: skipToggleError.detail,
      };
    } else {
      state.notices.asi = {
        tone: "ok",
        title: autoEnableSkip ? "version.dll installed and enabled" : "version.dll installed",
        text: state.asi.backupExists
          ? "Managed version.dll installed. Previous version.dll was backed up to _wrc4_launcher\\unknown_version.dll.bak."
          : autoEnableSkip
            ? "Managed version.dll installed and stock dialog bypass enabled."
            : "Managed version.dll installed.",
      };
    }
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
    restoreFocusIfLost(triggerEl);
  }
}

async function handleRemoveAsi() {
  if (hasAnyBusyOperation() || !state.env || !state.env.gameDir) {
    return;
  }
  const triggerEl = document.activeElement instanceof HTMLElement ? document.activeElement : null;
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
        description:
          "The version.dll in your game folder is not managed by WRC 4 Launcher. Removing it will back up the file to _wrc4_launcher\\unknown_version.dll.bak before deleting it.",
        confirmLabel: "Backup & Delete",
        danger: true,
        returnFocusTo: triggerEl,
      });
      if (!confirmed) {
        return;
      }
      state.asi = await api.removeAsiProxy(true);
    }
    state.notices.asi = {
      tone: "ok",
      title: "version.dll removed",
      text: "Removed version.dll and disabled stock dialog bypass.",
    };
  } catch (rawErr) {
    const err = normalizeError(rawErr);
    if (err.code !== "ASI_CONFLICT") {
      try {
        state.asi = await api.getAsiStatus();
      } catch {
        // Keep previous UI state if re-probing fails.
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
    restoreFocusIfLost(triggerEl);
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

async function handleCreateSaveSnapshot(useEmptyLabel) {
  if (hasAnyBusyOperation() || isEnvFailed()) {
    return;
  }

  const label = useEmptyLabel ? "" : dom.saveSnapshotLabel.value.trim();
  state.busy.saveSnapshot = true;
  state.notices.saveSnapshots = null;
  renderAll();

  try {
    state.saveSnapshots = await api.createSaveSnapshot(label || null);
    state.errors.saveSnapshots = null;
    if (!useEmptyLabel) {
      dom.saveSnapshotLabel.value = "";
    }
    state.notices.saveSnapshots = {
      tone: "ok",
      title: "Save snapshot created",
      text: label ? 'Created snapshot "' + label + '".' : "Created new save snapshot.",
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
    if (state.activeView === "system") {
      revealNoticeSlot(dom.saveSnapshotsNotice);
    }
  } finally {
    state.busy.saveSnapshot = false;
    renderAll();
    restoreFocusIfLost(
      state.activeView === "play" ? dom.btnPlayBackupNow : dom.btnCreateSaveSnapshot
    );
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
      'Restoring "' +
      snapName +
      '" replaces the current files in your live WRC 4 save folder. Close WRC 4 before restoring.',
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
      text: 'Restored "' + snapName + '" to the live save folder.',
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
      'Permanently delete snapshot "' +
      snapName +
      '"? This cannot be undone and does not modify your live save folder.',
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
      text: 'Deleted snapshot "' + snapName + '".',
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
      if (state.activeView !== "system") {
        const pidPrefix = state.launchResult ? "Launched PID " + state.launchResult.pid + ". " : "";
        state.notices.launch = {
          tone: "warn",
          code: err.code,
          text: pidPrefix + "Post-launch window action failed (" + err.code + "): " + err.message,
          detail: err.detail,
        };
      }
      renderAll();
    }
  }
}

function handleStagingError(err, actionLabel) {
  if (err.code === "STAGING_VANILLA_MISMATCH") {
    state.notices.staging = {
      tone: "err",
      title: "Vanilla file checksum mismatch",
      text: 'The game file does not match its expected vanilla checksum. Run Steam "Verify integrity of game files" for WRC 4 before staging mods.',
      detail: err.detail || err.message,
    };
    revealNoticeSlot(dom.stagingNoticeSlot);
    return;
  }
  if (err.code === "MIX_PATCH_FAILED") {
    state.notices.staging = {
      tone: "err",
      title: "External Data.mix incompatible with active tweaks",
      text: "The selected Data.mix mod could not be patched with your active tweaks, so no files were modified. Reset Tweaks to Vanilla first or choose a compatible Data.mix.",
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
  if (active === document.body || active === dom.viewTitle || !active || !active.isConnected) {
    renderStagingView({ path: targetRelativePath, role: "stage" });
    const afterActive = document.activeElement;
    if (afterActive === document.body || !afterActive || !afterActive.isConnected) {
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
        tweaksNote = " Active tweaks were re-composed onto the staged Data.mix.";
      } else if (!gt) {
        tweaksNote = " Could not refresh tweaks status; check Tweaks.";
      }
    }

    const entry = updated.entries.find((item) => item.relativePath === targetRelativePath);
    const modeNote = entry ? " (" + entry.deployMode + ")" : "";
    state.notices.staging = {
      tone: "ok",
      title: "Mod staged",
      text: "Replaced " + targetRelativePath + modeNote + " with vanilla backup preserved." + tweaksNote,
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
        tweaksNote = " Active tweaks remain applied over vanilla Data.mix.";
      } else if (!gt) {
        tweaksNote = " Could not refresh tweaks status; check Tweaks.";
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
      text: 'Data.mix does not match Steam Build 206910. Run Steam "Verify integrity of game files" for WRC 4 before applying tweaks.',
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
      title: "Tweaks probe failed (" + err.code + ")",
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
      title: activeCount > 0 ? "Tweaks applied" : "Data.mix restored to base archive",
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
    setGameTweaksErrorNotice(normalizeError(rawErr), "Could not apply tweaks");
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
    text: "Restored controls to the currently applied tweaks state.",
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
    title: "Reset tweaks to Vanilla?",
    description: hasStagedMod
      ? "Removes all launcher tweaks and deletes the composed archive. Your staged external Data.mix mod from Mods will remain active without launcher tweaks."
      : "Removes all launcher tweaks, deletes the composed archive, and restores pure vanilla Data.mix from backup.",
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
      title: "Tweaks reset",
      text:
        status.baseSource === "StagedMod"
          ? "Removed launcher tweaks; live Data.mix now matches your staged external Data.mix mod."
          : "Restored pure vanilla Data.mix and removed launcher tweak artifacts.",
      detail: null,
    };
  } catch (rawErr) {
    setGameTweaksErrorNotice(normalizeError(rawErr), "Could not reset tweaks");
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
  dom.btnHeaderOpenGame.addEventListener("click", () =>
    handleOpenLauncherTarget("GameDir", dom.btnHeaderOpenGame)
  );
  dom.btnHeaderOpenConfig.addEventListener("click", () =>
    handleOpenLauncherTarget("ConfigDir", dom.btnHeaderOpenConfig)
  );
  dom.btnHeaderOpenDxvkLog.addEventListener("click", () =>
    handleOpenLauncherTarget("DxvkLog", dom.btnHeaderOpenDxvkLog)
  );
  dom.btnLaunchWrc4.addEventListener("click", handleLaunchWrc4);

  // Play renderer quick controls
  for (const btn of dom.playRendererButtons) {
    btn.addEventListener("click", () => {
      const targetIntent = btn.dataset.rendererIntent;
      const rState = getRendererUiState(state.graphics, state.selectedDxvkVersion);
      state.playRendererIntent = targetIntent === rState.activeKind ? null : targetIntent;
      renderPlayView();
    });
  }
  dom.playFpsCap.addEventListener("change", () => {
    const val = Number(dom.playFpsCap.value);
    if (Number.isInteger(val)) {
      state.dxvkDraft.maxFrameRate = val;
      syncDxvkFormFromDraft();
      renderAll();
    }
  });
  dom.btnPlayApplyFps.addEventListener("click", handleSaveDxvkConf);
  dom.btnPlayOpenGraphics.addEventListener("click", () =>
    navigateToVideoSection("video-renderer-section")
  );

  // Play display quick controls (mutate configDraft + sync full form)
  dom.playResolution.addEventListener("change", () => {
    const match = /^(\d+)x(\d+)$/.exec(dom.playResolution.value);
    if (match) {
      state.configDraft.width = Number(match[1]);
      state.configDraft.height = Number(match[2]);
      syncConfigFormFromDraft(["width", "height"]);
      renderAll();
    }
  });
  dom.playRefreshRate.addEventListener("change", () => {
    const val = Number(dom.playRefreshRate.value);
    if (Number.isInteger(val) && val > 0) {
      state.configDraft.refreshRate = val;
      syncConfigFormFromDraft(["refreshRate"]);
      renderAll();
    }
  });
  dom.playDisplayMode.addEventListener("change", () => {
    state.configDraft.windowed = dom.playDisplayMode.value === "windowed";
    syncConfigFormFromDraft(["windowed"]);
    renderAll();
  });
  dom.playLockConfig.addEventListener("change", () => {
    state.configReadOnlyDraft = Boolean(dom.playLockConfig.checked);
    syncConfigFormFromDraft(["readOnly"]);
    renderAll();
  });
  dom.btnPlaySaveConfig.addEventListener("click", handleSaveConfig);
  dom.btnPlayOpenDisplay.addEventListener("click", () =>
    navigateToVideoSection("video-config-section")
  );

  // Play right-surface shortcuts & toggles
  dom.btnPlayOpenMods.addEventListener("click", () => switchView("mods", { focusView: true }));
  dom.btnPlayOpenTweaks.addEventListener("click", () => switchView("tweaks", { focusView: true }));
  dom.playFirewallToggle.addEventListener("change", () => {
    handleFirewallToggle(Boolean(dom.playFirewallToggle.checked));
  });
  dom.btnPlayAsiSetup.addEventListener("click", () => {
    if (state.asi && state.asi.state === "NotInstalled") {
      handleDeployAsi({ requireConsent: true, autoEnableSkip: true });
    } else {
      switchView("system", { focusView: true });
    }
  });
  dom.playAsiToggle.addEventListener("change", handleToggleAsiSkipDialog);
  dom.btnPlayBackupNow.addEventListener("click", () => handleCreateSaveSnapshot(true));
  dom.btnPlayOpenSystem.addEventListener("click", () => switchView("system", { focusView: true }));

  // Video & Audio — In-Game Display & Audio form
  const parseDraftSafeInt = (inputEl, predicate) => {
    const raw = inputEl.value.trim();
    if (raw === "" || !/^-?\d+$/.test(raw)) {
      return null;
    }
    const parsed = Number(raw);
    if (!Number.isSafeInteger(parsed) || !predicate(parsed)) {
      return null;
    }
    return parsed;
  };
  const syncConfigDraftFromInput = () => {
    const widthVal = parseDraftSafeInt(dom.cfgWidth, (v) => v > 0);
    if (widthVal !== null) state.configDraft.width = widthVal;
    const heightVal = parseDraftSafeInt(dom.cfgHeight, (v) => v > 0);
    if (heightVal !== null) state.configDraft.height = heightVal;
    const hzVal = parseDraftSafeInt(dom.cfgRefreshRate, (v) => v > 0);
    if (hzVal !== null) state.configDraft.refreshRate = hzVal;
    const vidVal = parseDraftSafeInt(dom.cfgVideoDevice, (v) => v >= 0);
    if (vidVal !== null) state.configDraft.videoDeviceId = vidVal;
    const msaaVal = parseDraftSafeInt(dom.cfgMultisample, () => true);
    if (msaaVal !== null) state.configDraft.multisampleQuality = msaaVal;
    const langVal = parseDraftSafeInt(dom.cfgLanguageId, () => true);
    if (langVal !== null) state.configDraft.languageId = langVal;
    state.configDraft.wideScreen = Boolean(dom.cfgWideScreen.checked);
    state.configDraft.windowed = Boolean(dom.cfgWindowed.checked);
    state.configDraft.tripleMonitor = Boolean(dom.cfgTripleMonitor.checked);
    state.configDraft.vSync = Boolean(dom.cfgVSync.checked);
    const audVal = parseDraftSafeInt(dom.cfgAudioDevice, (v) => v >= 0);
    if (audVal !== null) state.configDraft.audioDeviceId = audVal;
    const voicesVal = parseDraftSafeInt(dom.cfgVoices, () => true);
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
  dom.configForm.addEventListener("submit", handleSaveConfig);
  dom.btnResetConfig.addEventListener("click", handleDiscardConfig);

  // Video & Audio — Renderer & Wrapper controls
  for (const radio of dom.dxvkVersionRadios) {
    radio.addEventListener("change", () => {
      if (radio.checked) {
        state.selectedDxvkVersion = radio.value;
        renderAll();
      }
    });
  }
  dom.dxvkPreferredGpu.addEventListener("change", () =>
    handleSaveGraphicsPreferences(dom.dxvkPreferredGpu)
  );
  dom.dxvkHud.addEventListener("change", () => handleSaveGraphicsPreferences(dom.dxvkHud));

  const syncDxvkFpsDraft = () => {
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
    state.dxvkDraft.enableGraphicsPipelineLibrary = dom.dxvkGpl.value;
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

  // Mods controls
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

  // Tweaks controls
  const onTweakDraftChange = () => {
    state.gameTweaksDraft = readGameTweaksFromForm();
    renderAll();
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

  // System controls
  dom.btnBrowseGameDir.addEventListener("click", handleBrowseGameDir);
  dom.btnFirewallEnable.addEventListener("click", () => handleFirewallToggle(true));
  dom.btnFirewallDisable.addEventListener("click", () => handleFirewallToggle(false));
  dom.asiSkipDialogToggle.addEventListener("change", handleToggleAsiSkipDialog);
  dom.btnAsiDeploy.addEventListener("click", () => {
    const needConsent = Boolean(state.asi && state.asi.state === "NotInstalled");
    handleDeployAsi({ requireConsent: needConsent, autoEnableSkip: needConsent });
  });
  dom.btnAsiRemove.addEventListener("click", handleRemoveAsi);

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
  dom.btnCreateSaveSnapshot.addEventListener("click", () => handleCreateSaveSnapshot(false));
}

document.addEventListener("DOMContentLoaded", () => {
  cacheDom();
  bindEvents();
  switchView("play");
  syncConfigFormFromDraft();
  syncDxvkFormFromDraft();
  syncGameTweaksFormFromDraft();
  renderAll();
  initializeApp();
});
