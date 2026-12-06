"use strict";

const VIEW_TITLES = Object.freeze({
  preflight: "Pre-Flight",
  config: "Display & Config",
  graphics: "Graphics",
  staging: "Mod Staging",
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
});

function cloneData(value) {
  return JSON.parse(JSON.stringify(value));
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
  getStagingStatus() {
    return this.invoke("get_staging_status");
  },
  stageModFile(targetRelativePath, modSourcePath) {
    return this.invoke("stage_mod_file", { targetRelativePath, modSourcePath });
  },
  restoreVanillaFile(targetRelativePath) {
    return this.invoke("restore_vanilla_file", { targetRelativePath });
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
  cpu: null,
  cpuError: null,
  errors: {
    env: null,
    config: null,
    firewall: null,
    graphics: null,
    staging: null,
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
    configSave: false,
    dxvkInstall: false,
    dxvkConfSave: false,
    dgVoodooImport: false,
    wrapperRemove: false,
    firewall: false,
    firewallAction: null,
    launch: false,
    stagingTarget: null,
  },
  notices: {
    global: null,
    dir: null,
    config: null,
    graphics: null,
    firewall: null,
    launch: null,
    staging: null,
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

  dom.configNoticeSlot = document.getElementById("config-notice-slot");
  dom.configReadonlyWarning = document.getElementById("config-readonly-warning");
  dom.configCloudWarning = document.getElementById("config-cloud-warning");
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
  dom.dxvkMaxFps = document.getElementById("dxvk-max-fps");
  dom.dxvkPresentInterval = document.getElementById("dxvk-present-interval");
  dom.dxvkGpl = document.getElementById("dxvk-gpl");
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

  if (notice.actionLabel && typeof notice.onAction === "function") {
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
    const lastFocused = document.activeElement instanceof HTMLElement ? document.activeElement : null;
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
      // Wait one frame so async callers' finally blocks re-enable the trigger button before restoring focus.
      requestAnimationFrame(() => {
        if (
          lastFocused &&
          lastFocused.isConnected &&
          !lastFocused.disabled &&
          !lastFocused.hidden &&
          !lastFocused.closest("[hidden]")
        ) {
          lastFocused.focus();
        }
      });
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

function switchView(viewName) {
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
}

function renderAll() {
  renderGlobalBanner();
  renderRailFooter();
  renderPreflight();
  renderConfigView();
  renderGraphicsView();
  renderStagingView();
  dom.btnRefreshAll.disabled = state.busy.init;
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
      actionDisabled: state.busy.dirPick,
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

  dom.btnLaunchWrc4.disabled = !hasGameDir || state.busy.launch || state.busy.init;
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
      retryBtn.disabled = !hasGameDir || state.busy.launch;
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

  dom.btnBrowseGameDir.disabled = state.busy.dirPick || state.busy.init;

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
  } else if (state.errors.config || (state.notices.config && state.notices.config.tone === "err")) {
    cfgText = "Parse error";
    cfgTone = "err";
  } else if (!state.busy.init) {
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

  const trNodes = rows.map((row) => {
    const tr = document.createElement("tr");
    tr.appendChild(el("td", "", row.label));

    const statusTd = document.createElement("td");
    statusTd.appendChild(createBadge(row.status, row.tone));
    tr.appendChild(statusTd);

    const actionTd = document.createElement("td");
    const btn = el("button", "btn btn-secondary", row.btnText);
    btn.type = "button";
    btn.addEventListener("click", () => {
      if (typeof row.onClickOverride === "function") {
        row.onClickOverride();
      } else {
        switchView(row.targetView);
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

  const busy = state.busy.firewall || state.busy.init;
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

function syncConfigFormFromDraft() {
  const d = state.configDraft;
  dom.cfgReadOnly.checked = Boolean(state.configReadOnlyDraft);
  dom.cfgWidth.value = String(d.width);
  dom.cfgHeight.value = String(d.height);
  dom.cfgRefreshRate.value = String(d.refreshRate);
  dom.cfgVideoDevice.value = String(d.videoDeviceId);
  dom.cfgMultisample.value = String(d.multisampleQuality);
  dom.cfgLanguageId.value = String(d.languageId);
  dom.cfgWideScreen.checked = Boolean(d.wideScreen);
  dom.cfgWindowed.checked = Boolean(d.windowed);
  dom.cfgTripleMonitor.checked = Boolean(d.tripleMonitor);
  dom.cfgVSync.checked = Boolean(d.vSync);
  dom.cfgAudioDevice.value = String(d.audioDeviceId);
  dom.cfgVoices.value = String(d.voices);
  dom.cfgSpeakers.value = String(d.speakers);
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
    const customMsg =
      state.lastConfigSave && state.lastConfigSave.readOnlyWarning
        ? state.lastConfigSave.readOnlyWarning
        : "Read-Only active: clicking Save or Play inside the stock WRC 4 setup dialog triggers CANNOTSAVECONFIG. Use this launcher to edit settings, or uncheck Read-Only.";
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

  dom.btnSaveConfig.disabled = state.busy.configSave || state.busy.init;
  setButtonText(dom.btnSaveConfig, state.busy.configSave ? "Saving Config.ini..." : "Save Config.ini");
  dom.btnResetConfig.disabled = state.busy.configSave || state.busy.init;
}

function syncDxvkFormFromDraft() {
  const d = state.dxvkDraft;
  dom.dxvkMaxFps.value = String(d.maxFrameRate);
  dom.dxvkPresentInterval.value = String(d.presentInterval);
  dom.dxvkGpl.value = String(d.enableGraphicsPipelineLibrary);
  dom.dxvkDpiAware.checked = Boolean(d.dpiAware);
  dom.dxvkAllowFse.checked = Boolean(d.allowFse);

  for (const radio of dom.dxvkVersionRadios) {
    radio.checked = radio.value === state.selectedDxvkVersion;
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

  const busyAnyGfx =
    !hasGameDir ||
    state.busy.init ||
    state.busy.dxvkInstall ||
    state.busy.dxvkConfSave ||
    state.busy.dgVoodooImport ||
    state.busy.wrapperRemove;

  dom.btnRemoveWrapper.disabled = busyAnyGfx;
  setButtonText(dom.btnRemoveWrapper, state.busy.wrapperRemove ? "Removing..." : "Remove wrapper");

  for (const radio of dom.dxvkVersionRadios) {
    radio.disabled = busyAnyGfx;
  }
  dom.dxvkMaxFps.disabled = busyAnyGfx;
  dom.dxvkPresentInterval.disabled = busyAnyGfx;
  dom.dxvkGpl.disabled = busyAnyGfx;
  dom.dxvkDpiAware.disabled = busyAnyGfx;
  dom.dxvkAllowFse.disabled = busyAnyGfx;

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
  const isBusyRowLock = state.busy.stagingTarget !== null || state.busy.init;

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
    stateTd.appendChild(entry ? createBadge("Staged", "ok") : createBadge("Vanilla", "muted"));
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
      confirmBtn.addEventListener("click", () => handleRestoreVanilla(targetPath));

      const cancelBtn = el("button", "btn btn-secondary", "Cancel");
      cancelBtn.type = "button";
      cancelBtn.disabled = isBusyRowLock;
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
      stageBtn.addEventListener("click", () => handleStageModFile(targetPath));
      actionGroup.appendChild(stageBtn);

      if (focusTarget && focusTarget.path === targetPath && focusTarget.role === "stage") {
        pendingFocusNode = stageBtn;
      }

      if (entry) {
        const restoreBtn = el("button", "btn btn-secondary", "Restore vanilla");
        restoreBtn.type = "button";
        restoreBtn.disabled = isBusyRowLock;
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

function applyGraphicsProbeResult(gfxStatus) {
  state.graphics = gfxStatus;
  if (gfxStatus.dxvkConfig) {
    state.dxvkDraft = cloneData(gfxStatus.dxvkConfig);
  }
  if (isDxvkWrapper(gfxStatus.activeWrapper)) {
    state.selectedDxvkVersion = gfxStatus.activeWrapper.Dxvk.version;
  } else if (gfxStatus.recommendedDxvk === "V3_2" || gfxStatus.recommendedDxvk === "V2_7_1") {
    state.selectedDxvkVersion = gfxStatus.recommendedDxvk;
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
  if (state.busy.init) {
    return;
  }
  state.busy.init = true;
  state.env = null;
  state.config = null;
  state.configDraft = cloneData(DEFAULT_WRC4_CONFIG);
  state.configReadOnlyDraft = false;
  state.lastConfigSave = null;
  state.graphics = null;
  state.firewall = null;
  state.cpu = null;
  state.cpuError = null;
  state.staging = null;
  state.launchResult = null;
  state.pendingRestoreTarget = null;
  state.errors = {
    env: null,
    config: null,
    firewall: null,
    graphics: null,
    staging: null,
  };
  state.notices.global = null;
  state.notices.dir = null;
  state.notices.config = null;
  state.notices.graphics = null;
  state.notices.firewall = null;
  state.notices.launch = null;
  state.notices.staging = null;
  syncConfigFormFromDraft();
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

  state.configReadOnlyDraft = Boolean(state.env.configIsReadOnly);
  const hasGameDir = Boolean(state.env.gameDir);

  if (!hasGameDir) {
    state.graphics = null;
    state.staging = null;
  }

  const [cfgRes, fwRes, cpuRes, gfxRes, stgRes] = await Promise.allSettled([
    api.readConfigIni(),
    api.queryFirewallStatus(),
    api.probeCpuTopology(),
    hasGameDir ? api.probeGraphicsStatus() : Promise.resolve(null),
    hasGameDir ? api.getStagingStatus() : Promise.resolve(null),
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
        text: "Default settings (800x600 at 60 Hz) are loaded. Saving will create Config.ini and an immutable Config.ini.bak baseline.",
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

  if (hasGameDir) {
    if (gfxRes.status === "fulfilled" && gfxRes.value) {
      applyGraphicsProbeResult(gfxRes.value);
      state.errors.graphics = null;
      state.notices.graphics = null;
    } else if (gfxRes.status === "rejected") {
      const err = normalizeError(gfxRes.reason);
      state.graphics = null;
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
  }

  state.busy.init = false;
  renderAll();
}

async function handleBrowseGameDir() {
  if (state.busy.dirPick) {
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

    state.env = await api.setManualGameDir(selected);
    state.graphics = null;
    state.firewall = null;
    state.staging = null;
    state.errors.env = null;
    state.errors.graphics = null;
    state.errors.firewall = null;
    state.errors.staging = null;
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
    state.notices.staging = null;
    state.notices.launch = null;

    const [gfxRes, fwRes, stgRes] = await Promise.allSettled([
      api.probeGraphicsStatus(),
      api.queryFirewallStatus(),
      api.getStagingStatus(),
    ]);

    if (gfxRes.status === "fulfilled") {
      applyGraphicsProbeResult(gfxRes.value);
      state.errors.graphics = null;
    } else {
      const err = normalizeError(gfxRes.reason);
      state.graphics = null;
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

function parseIntField(inputEl, label, minValue) {
  const raw = inputEl.value.trim();
  if (!/^-?\d+$/.test(raw)) {
    return { ok: false, error: label + " must be a whole number." };
  }
  const num = Number(raw);
  if (!Number.isSafeInteger(num) || num < minValue) {
    return {
      ok: false,
      error:
        minValue > 0
          ? label + " must be at least " + minValue + "."
          : label + " must be " + minValue + " or greater.",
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

  const msaaRes = parseIntField(dom.cfgMultisample, "Multisample quality", 0);
  if (!msaaRes.ok) return msaaRes;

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
  if (state.busy.configSave) {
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
    return;
  }

  state.configDraft = cloneData(validation.config);
  state.busy.configSave = true;
  renderConfigView();

  try {
    const result = await api.writeConfigIni(state.configDraft, state.configReadOnlyDraft);
    state.config = cloneData(state.configDraft);
    state.lastConfigSave = result;
    if (state.env) {
      state.env.configExists = true;
      state.env.configIsReadOnly = result.isReadOnly;
    }
    state.configReadOnlyDraft = result.isReadOnly;

    let backupNote = "No backup change needed.";
    if (result.baselineBackupCreated) {
      backupNote = "Created baseline Config.ini.bak.";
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

  return {
    ok: true,
    settings: {
      maxFrameRate: fps,
      presentInterval: interval,
      dpiAware: dom.dxvkDpiAware.checked,
      allowFse: dom.dxvkAllowFse.checked,
      enableGraphicsPipelineLibrary: gpl,
    },
  };
}

async function handleInstallDxvk() {
  if (state.busy.dxvkInstall || !state.env || !state.env.gameDir) {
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
    return;
  }

  state.dxvkDraft = cloneData(validation.settings);
  const version = state.selectedDxvkVersion;
  const incomingLabel = version === "V3_2" ? "DXVK v3.2" : "DXVK v2.7.1";

  state.busy.dxvkInstall = true;
  state.notices.graphics = null;
  renderGraphicsView();

  try {
    let status;
    try {
      status = await api.installDxvk(version, state.dxvkDraft, false);
    } catch (firstErr) {
      const err = normalizeError(firstErr);
      if (err.code !== "WRAPPER_CONFLICT") {
        throw err;
      }
      const currentLabel = formatActiveWrapper(state.graphics && state.graphics.activeWrapper);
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
    state.notices.graphics = {
      tone: "ok",
      title: incomingLabel + " installed",
      text: "Downloaded, SHA-256 verified, and deployed d3d9.dll + dxvk.conf.",
      detail: null,
    };
  } catch (rawErr) {
    const err = normalizeError(rawErr);
    state.notices.graphics = {
      tone: "err",
      title: "DXVK installation failed (" + err.code + ")",
      text: err.message,
      detail: err.detail,
    };
  } finally {
    state.busy.dxvkInstall = false;
    renderAll();
  }
}

async function handleSaveDxvkConf() {
  if (state.busy.dxvkConfSave || !state.env || !state.env.gameDir) {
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
    return;
  }

  state.dxvkDraft = cloneData(validation.settings);
  state.busy.dxvkConfSave = true;
  renderGraphicsView();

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
    const err = normalizeError(rawErr);
    state.notices.graphics = {
      tone: "err",
      title: "Could not save dxvk.conf (" + err.code + ")",
      text: err.message,
      detail: err.detail,
    };
  } finally {
    state.busy.dxvkConfSave = false;
    renderGraphicsView();
  }
}

async function handlePickDgVoodooDll() {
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
    renderGraphicsView();
  } catch (rawErr) {
    const err = normalizeError(rawErr);
    state.notices.graphics = {
      tone: "err",
      title: "File picker error (" + err.code + ")",
      text: err.message,
      detail: err.detail,
    };
    renderGraphicsView();
  }
}

async function handlePickDgVoodooConf() {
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
    renderGraphicsView();
  } catch (rawErr) {
    const err = normalizeError(rawErr);
    state.notices.graphics = {
      tone: "err",
      title: "File picker error (" + err.code + ")",
      text: err.message,
      detail: err.detail,
    };
    renderGraphicsView();
  }
}

async function handleImportDgVoodoo2() {
  if (state.busy.dgVoodooImport || !state.env || !state.env.gameDir) {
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
    return;
  }

  state.busy.dgVoodooImport = true;
  state.notices.graphics = null;
  renderGraphicsView();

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
      const currentLabel = formatActiveWrapper(state.graphics && state.graphics.activeWrapper);
      const confirmed = await openConfirmDialog({
        title: "Replace existing d3d9.dll?",
        description:
          "Current wrapper: " +
          currentLabel +
          "\nIncoming wrapper: dgVoodoo2 (x86)\n\nReplacing overwrites d3d9.dll in the WRC 4 folder.",
        confirmLabel: "Replace existing d3d9.dll",
        cancelLabel: "Keep current",
        danger: true,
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
    state.notices.graphics = {
      tone: "ok",
      title: "dgVoodoo2 imported",
      text: "Verified 32-bit x86 d3d9.dll and deployed wrapper to the WRC 4 folder.",
      detail: null,
    };
  } catch (rawErr) {
    const err = normalizeError(rawErr);
    const isArchError = /32-bit|x86|64-bit|i386|machine/i.test(err.message + " " + (err.detail || ""));
    state.notices.graphics = {
      tone: "err",
      title: "dgVoodoo2 import failed (" + err.code + ")",
      text: isArchError
        ? "Select the 32-bit (x86) d3d9.dll from dgVoodoo2; 64-bit DLLs are incompatible with WRC 4."
        : err.message,
      detail: err.detail || (isArchError ? err.message : null),
    };
  } finally {
    state.busy.dgVoodooImport = false;
    renderAll();
  }
}

async function handleRemoveWrapper() {
  if (state.busy.wrapperRemove || !state.graphics || state.graphics.activeWrapper === "None") {
    return;
  }

  const isUnknown = state.graphics.activeWrapper === "UnknownExternalD3d9";
  if (isUnknown) {
    const confirmed = await openConfirmDialog({
      title: "Back up and remove unknown d3d9.dll?",
      description:
        "An unrecognized external d3d9.dll is present in the WRC 4 folder. Removing it will back up the file to _wrc4_launcher\\unknown_d3d9.dll.bak before deleting it.",
      confirmLabel: "Back up and remove",
      cancelLabel: "Cancel",
      danger: true,
    });
    if (!confirmed) {
      return;
    }
  }

  state.busy.wrapperRemove = true;
  state.notices.graphics = null;
  renderGraphicsView();

  try {
    const status = await api.removeD3d9Wrapper(isUnknown);
    applyGraphicsProbeResult(status);
    state.notices.graphics = {
      tone: "ok",
      title: "Wrapper removed",
      text: isUnknown
        ? "Backed up unrecognized d3d9.dll to _wrc4_launcher\\unknown_d3d9.dll.bak and restored native Direct3D 9."
        : "Removed launcher-managed wrapper and restored native Direct3D 9.",
      detail: null,
    };
  } catch (rawErr) {
    const err = normalizeError(rawErr);
    state.notices.graphics = {
      tone: "err",
      title: "Could not remove wrapper (" + err.code + ")",
      text: err.message,
      detail: err.detail,
    };
  } finally {
    state.busy.wrapperRemove = false;
    renderAll();
  }
}

async function handleFirewallToggle(enable) {
  if (state.busy.firewall || (enable && (!state.env || !state.env.gameDir))) {
    return;
  }

  state.busy.firewall = true;
  state.busy.firewallAction = enable ? "enable" : "disable";
  state.notices.firewall = null;
  renderPreflight();

  try {
    state.firewall = await api.applyFirewallRules(enable);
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

async function handleLaunchWrc4() {
  if (state.busy.launch || !state.env || !state.env.gameDir) {
    return;
  }

  state.busy.launch = true;
  state.notices.launch = null;
  renderRailFooter();

  try {
    const result = await api.launchWrc4(state.affinityMode);
    state.launchResult = result;
    if (state.env) {
      state.env.steamRunning = true;
    }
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
}

function handleStagingError(err, actionLabel) {
  if (err.code === "STAGING_VANILLA_MISMATCH") {
    state.notices.staging = {
      tone: "err",
      title: "Vanilla file checksum mismatch",
      text: "The game file does not match its expected vanilla checksum. Run Steam \"Verify integrity of game files\" for WRC 4 before staging mods.",
      detail: err.detail || err.message,
    };
    return;
  }
  if (err.code === "STAGING_CONFLICT" && /WRC4\.exe/i.test(err.message)) {
    state.notices.staging = {
      tone: "warn",
      title: "WRC4.exe is running",
      text: "Close WRC4.exe before staging or restoring .MIX files.",
      detail: err.detail || err.message,
    };
    return;
  }
  state.notices.staging = {
    tone: "err",
    title: actionLabel + " failed (" + err.code + ")",
    text: err.message,
    detail: err.detail,
  };
}

async function handleStageModFile(targetRelativePath) {
  if (state.busy.stagingTarget !== null || !state.env || !state.env.gameDir) {
    return;
  }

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

    state.busy.stagingTarget = targetRelativePath;
    state.pendingRestoreTarget = null;
    state.notices.staging = null;
    renderStagingView();

    const updated = await api.stageModFile(targetRelativePath, picked);
    state.staging = updated;
    const entry = updated.entries.find((item) => item.relativePath === targetRelativePath);
    const modeNote = entry ? " (" + entry.deployMode + ")" : "";
    state.notices.staging = {
      tone: "ok",
      title: "Mod staged",
      text: "Staged " + targetRelativePath + modeNote + " with vanilla backup preserved.",
      detail: null,
    };
  } catch (rawErr) {
    handleStagingError(normalizeError(rawErr), "Staging mod");
  } finally {
    state.busy.stagingTarget = null;
    renderAll();
    if (document.activeElement === document.body) {
      renderStagingView({ path: targetRelativePath, role: "stage" });
    }
  }
}

async function handleRestoreVanilla(targetRelativePath) {
  if (state.busy.stagingTarget !== null || !state.env || !state.env.gameDir) {
    return;
  }

  state.busy.stagingTarget = targetRelativePath;
  state.pendingRestoreTarget = null;
  state.notices.staging = null;
  renderStagingView();

  try {
    state.staging = await api.restoreVanillaFile(targetRelativePath);
    state.notices.staging = {
      tone: "ok",
      title: "Vanilla file restored",
      text: "Restored " + targetRelativePath + " from immutable vanilla backup.",
      detail: null,
    };
  } catch (rawErr) {
    handleStagingError(normalizeError(rawErr), "Vanilla restore");
  } finally {
    state.busy.stagingTarget = null;
    renderAll();
    if (document.activeElement === document.body) {
      renderStagingView({ path: targetRelativePath, role: "stage" });
    }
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
  dom.btnFirewallEnable.addEventListener("click", () => handleFirewallToggle(true));
  dom.btnFirewallDisable.addEventListener("click", () => handleFirewallToggle(false));
  dom.btnLaunchWrc4.addEventListener("click", handleLaunchWrc4);

  for (const radio of dom.affinityRadios) {
    radio.addEventListener("change", () => {
      if (radio.checked) {
        state.affinityMode = radio.value;
        state.affinityUserSelected = true;
      }
    });
  }

  dom.cfgReadOnly.addEventListener("change", () => {
    state.configReadOnlyDraft = dom.cfgReadOnly.checked;
    renderConfigView();
  });
  dom.configForm.addEventListener("submit", handleSaveConfig);
  dom.btnResetConfig.addEventListener("click", handleDiscardConfig);

  for (const radio of dom.dxvkVersionRadios) {
    radio.addEventListener("change", () => {
      if (radio.checked) {
        state.selectedDxvkVersion = radio.value;
      }
    });
  }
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
}

document.addEventListener("DOMContentLoaded", () => {
  cacheDom();
  bindEvents();
  switchView("preflight");
  syncConfigFormFromDraft();
  syncDxvkFormFromDraft();
  renderAll();
  initializeApp();
});
