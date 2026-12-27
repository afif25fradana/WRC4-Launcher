export interface DomRefs {
  viewTitle: HTMLHeadingElement;
  heroStatusDot: HTMLElement;
  heroStatusText: HTMLElement;
  heroMetaSep: HTMLElement;
  heroSummarySpec: HTMLElement;
  btnHeaderOpenGame: HTMLButtonElement;
  btnHeaderOpenConfig: HTMLButtonElement;
  btnHeaderOpenDxvkLog: HTMLButtonElement;
  headerViewButtons: HTMLButtonElement[];
  btnRefreshAll: HTMLButtonElement;
  globalBannerSlot: HTMLElement;

  navButtons: HTMLButtonElement[];
  navModsCount: HTMLElement;
  navTweaksCount: HTMLElement;
  navTweaksDirtyDot: HTMLElement;
  viewPanels: HTMLElement[];

  railSteamDot: HTMLElement;
  railSteamStatus: HTMLElement;
  railWrapperStatus: HTMLElement;
  btnTopbarLaunchWrc4: HTMLButtonElement;
  btnLaunchWrc4: HTMLButtonElement;
  launchFeedbackSlot: HTMLElement;

  playRendererPill: HTMLElement;
  playSegDxvk: HTMLButtonElement;
  playSegNative: HTMLButtonElement;
  playSegDgVoodoo: HTMLButtonElement;
  playRendererButtons: HTMLButtonElement[];
  playRendererStrip: HTMLElement;
  playFpsRow: HTMLElement;
  playFpsCap: HTMLSelectElement;
  playFpsHint: HTMLElement;
  btnPlayApplyFps: HTMLButtonElement;
  playFpsAdvisory: HTMLElement;
  playRendererSummaryText: HTMLElement;
  btnPlayOpenGraphics: HTMLButtonElement;

  playConfigStatusText: HTMLElement;
  btnPlayOpenDisplay: HTMLButtonElement;

  playModsCount: HTMLElement;
  playModsSub: HTMLElement;
  btnPlayOpenMods: HTMLButtonElement;
  playTweaksCount: HTMLElement;
  playTweaksSub: HTMLElement;
  btnPlayOpenTweaks: HTMLButtonElement;
  playFirewallSub: HTMLElement;
  playFirewallToggle: HTMLInputElement;
  playFirewallNotice: HTMLElement;
  playAsiSub: HTMLElement;
  btnPlayAsiSetup: HTMLButtonElement;
  playAsiToggleWrap: HTMLElement;
  playAsiToggle: HTMLInputElement;
  playAsiNotice: HTMLElement;
  playSavesCount: HTMLElement;
  playSavesSub: HTMLElement;
  btnPlayBackupNow: HTMLButtonElement;
  btnPlayOpenSystem: HTMLButtonElement;
  playSavesNotice: HTMLElement;
  playCpuAffinityText: HTMLElement;
  playCpuAffinityMeta: HTMLElement;
  btnPlayOpenAffinity: HTMLButtonElement;

  videoSubtabRenderer: HTMLButtonElement;
  videoSubtabConfig: HTMLButtonElement;
  videoSubtabButtons: HTMLButtonElement[];

  videoConfigSection: HTMLElement;
  configNoticeSlot: HTMLElement;
  configReadonlyWarning: HTMLElement;
  configCloudWarning: HTMLElement;
  configTuningAdvisory: HTMLElement;
  configForm: HTMLFormElement;
  configFileBadge: HTMLElement;
  configPathText: HTMLElement;
  cfgReadOnly: HTMLInputElement;
  cfgWidth: HTMLInputElement;
  cfgHeight: HTMLInputElement;
  cfgRefreshRate: HTMLInputElement;
  cfgVideoDevice: HTMLInputElement;
  cfgMultisample: HTMLSelectElement;
  cfgLanguageId: HTMLSelectElement;
  cfgWideScreen: HTMLInputElement;
  cfgWindowed: HTMLInputElement;
  cfgTripleMonitor: HTMLInputElement;
  cfgVSync: HTMLInputElement;
  cfgAudioDevice: HTMLInputElement;
  cfgVoices: HTMLSelectElement;
  cfgSpeakers: HTMLSelectElement;
  cfgMute: HTMLInputElement;
  btnSaveConfig: HTMLButtonElement;
  btnResetConfig: HTMLButtonElement;

  videoRendererSection: HTMLElement;
  graphicsOverlayWarning: HTMLElement;
  graphicsNoticeSlot: HTMLElement;
  gfxVulkanBadge: HTMLElement;
  gfxGpuName: HTMLElement;
  gfxVulkanVersion: HTMLElement;
  gfxRecommendedDxvk: HTMLElement;
  gfxActiveWrapper: HTMLElement;
  btnRemoveWrapper: HTMLButtonElement;
  gfxVulkanAdvisory: HTMLElement;

  dxvkVersionRadios: HTMLInputElement[];
  dxvkV32Hint: HTMLElement;
  dxvkV271Hint: HTMLElement;
  dxvkGateStrip: HTMLElement;
  dxvkGpuField: HTMLElement;
  dxvkPreferredGpu: HTMLSelectElement;
  dxvkMaxFps: HTMLInputElement;
  dxvkPresentInterval: HTMLSelectElement;
  dxvkGpl: HTMLSelectElement;
  dxvkHud: HTMLSelectElement;
  dxvkSamplerAnisotropy: HTMLSelectElement;
  dxvkFpsAdvisory: HTMLElement;
  dxvkDpiAware: HTMLInputElement;
  dxvkAllowFse: HTMLInputElement;
  btnInstallDxvk: HTMLButtonElement;
  btnSaveDxvkConf: HTMLButtonElement;

  dgVoodooDllPath: HTMLElement;
  dgVoodooConfPath: HTMLElement;
  btnPickDgVoodooDll: HTMLButtonElement;
  btnPickDgVoodooConf: HTMLButtonElement;
  btnClearDgVoodooConf: HTMLButtonElement;
  btnImportDgVoodoo: HTMLButtonElement;

  stagingNoticeSlot: HTMLElement;
  stagingCountBadge: HTMLElement;
  stagingDirText: HTMLElement;
  stagingBackupText: HTMLElement;
  stagingSearch: HTMLInputElement;
  scopeButtons: HTMLButtonElement[];
  scopeAll: HTMLButtonElement;
  scopeStaged: HTMLButtonElement;
  scopeRoot: HTMLButtonElement;
  scopeTracks: HTMLButtonElement;
  stagingTbody: HTMLTableSectionElement;
  stagingEmptyState: HTMLElement;

  tweaksNoticeSlot: HTMLElement;
  tweaksDriftBanner: HTMLElement;
  tweaksShaBanner: HTMLElement;
  tweaksModAdvisory: HTMLElement;
  tweaksStateBadge: HTMLElement;
  tweaksBaseSource: HTMLElement;
  tweaksActiveCount: HTMLElement;
  tweaksForm: HTMLFormElement;
  tweakSkipIntro: HTMLInputElement;
  tweakNoWaterDrops: HTMLInputElement;
  tweakCleanCar: HTMLInputElement;
  tweakNoBloom: HTMLInputElement;
  tweakNoBloomHint: HTMLElement;
  tweakNoDof: HTMLInputElement;
  tweakNoMotionBlur: HTMLInputElement;
  tweakNoLensFlare: HTMLInputElement;
  tweakNoVignetting: HTMLInputElement;
  tweakNoGrass: HTMLInputElement;
  tweakShadowRadios: HTMLInputElement[];
  tweakReflectionsQuality: HTMLSelectElement;
  tweakCockpitFov: HTMLSelectElement;
  tweakCockpitFovHint: HTMLElement;
  tweakCockpitInertia: HTMLSelectElement;
  tweaksDeployMode: HTMLElement;
  tweaksLiveSha: HTMLElement;
  tweaksExpectedSha: HTMLElement;
  tweaksComposedPath: HTMLElement;
  tweaksManifestPath: HTMLElement;
  tweaksDirtyPill: HTMLElement;
  btnApplyTweaks: HTMLButtonElement;
  btnDiscardTweaks: HTMLButtonElement;
  btnResetTweaks: HTMLButtonElement;

  systemSubtabEnv: HTMLButtonElement;
  systemSubtabSaves: HTMLButtonElement;
  systemSubtabButtons: HTMLButtonElement[];
  systemEnvPanel: HTMLElement;
  saveSnapshotsSection: HTMLElement;

  btnBrowseGameDir: HTMLButtonElement;
  envGameDir: HTMLElement;
  envGameDirSource: HTMLElement;
  envSteamStatus: HTMLElement;
  envSteamCloudBadge: HTMLElement;
  preflightDirNotice: HTMLElement;

  firewallStateBadge: HTMLElement;
  btnFirewallEnable: HTMLButtonElement;
  btnFirewallDisable: HTMLButtonElement;
  firewallRulesDetail: HTMLElement;
  firewallNotice: HTMLElement;

  cpuTopologySummary: HTMLElement;
  cpuTopologyDetail: HTMLElement;
  affinityRadios: HTMLInputElement[];
  affinityHardcapHint: HTMLElement;

  asiStateBadge: HTMLElement;
  asiStateDetail: HTMLElement;
  asiSkipDialogToggle: HTMLInputElement;
  btnAsiDeploy: HTMLButtonElement;
  btnAsiRemove: HTMLButtonElement;
  asiNotice: HTMLElement;

  postLaunchBadge: HTMLElement;
  postLaunchRadios: HTMLInputElement[];
  postLaunchNotice: HTMLElement;

  saveSnapshotsCountBadge: HTMLElement;
  saveSnapshotsLiveDir: HTMLElement;
  saveSnapshotsStoreDir: HTMLElement;
  saveSnapshotsCloudWarning: HTMLElement;
  saveSnapshotLabel: HTMLInputElement;
  btnCreateSaveSnapshot: HTMLButtonElement;
  saveSnapshotsTbody: HTMLTableSectionElement;
  saveSnapshotsEmptyState: HTMLElement;
  saveSnapshotsNotice: HTMLElement;

  confirmDialog: HTMLDialogElement;
  dialogTitle: HTMLElement;
  dialogDesc: HTMLElement;
  dialogBullets: HTMLElement;
  dialogCancelBtn: HTMLButtonElement;
  dialogConfirmBtn: HTMLButtonElement;
}

function mustGetElement(id: string): HTMLElement {
  const node = document.getElementById(id);
  if (!node) {
    throw new Error(`Missing required DOM element: #${id}`);
  }
  return node;
}

function mustGet<T extends HTMLElement>(id: string, ctor: new () => T): T {
  const node = mustGetElement(id);
  if (!(node instanceof ctor)) {
    throw new Error(`DOM element #${id} is not an instance of ${ctor.name}`);
  }
  return node;
}

function queryElements<T extends HTMLElement>(selector: string, ctor: new () => T): T[] {
  const nodes = Array.from(document.querySelectorAll(selector));
  return nodes.filter((node): node is T => node instanceof ctor);
}

let cachedDom: DomRefs | null = null;

export function cacheDom(): DomRefs {
  const playSegDxvk = mustGet("play-seg-dxvk", HTMLButtonElement);
  const playSegNative = mustGet("play-seg-native", HTMLButtonElement);
  const playSegDgVoodoo = mustGet("play-seg-dgvoodoo", HTMLButtonElement);
  const videoSubtabRenderer = mustGet("video-subtab-renderer", HTMLButtonElement);
  const videoSubtabConfig = mustGet("video-subtab-config", HTMLButtonElement);
  const systemSubtabEnv = mustGet("system-subtab-env", HTMLButtonElement);
  const systemSubtabSaves = mustGet("system-subtab-saves", HTMLButtonElement);

  cachedDom = {
    viewTitle: mustGet("view-title", HTMLHeadingElement),
    heroStatusDot: mustGetElement("hero-status-dot"),
    heroStatusText: mustGetElement("hero-status-text"),
    heroMetaSep: mustGetElement("hero-meta-sep"),
    heroSummarySpec: mustGetElement("hero-summary-spec"),
    btnHeaderOpenGame: mustGet("btn-header-open-game", HTMLButtonElement),
    btnHeaderOpenConfig: mustGet("btn-header-open-config", HTMLButtonElement),
    btnHeaderOpenDxvkLog: mustGet("btn-header-open-dxvk-log", HTMLButtonElement),
    headerViewButtons: queryElements("[data-header-view]", HTMLButtonElement),
    btnRefreshAll: mustGet("btn-refresh-all", HTMLButtonElement),
    globalBannerSlot: mustGetElement("global-banner-slot"),

    navButtons: queryElements("[data-nav]", HTMLButtonElement),
    navModsCount: mustGetElement("nav-mods-count"),
    navTweaksCount: mustGetElement("nav-tweaks-count"),
    navTweaksDirtyDot: mustGetElement("nav-tweaks-dirty-dot"),
    viewPanels: queryElements("[data-view]", HTMLElement),

    railSteamDot: mustGetElement("rail-steam-dot"),
    railSteamStatus: mustGetElement("rail-steam-status"),
    railWrapperStatus: mustGetElement("rail-wrapper-status"),
    btnTopbarLaunchWrc4: mustGet("btn-topbar-launch-wrc4", HTMLButtonElement),
    btnLaunchWrc4: mustGet("btn-launch-wrc4", HTMLButtonElement),
    launchFeedbackSlot: mustGetElement("launch-feedback-slot"),

    playRendererPill: mustGetElement("play-renderer-pill"),
    playSegDxvk,
    playSegNative,
    playSegDgVoodoo,
    playRendererButtons: [playSegDxvk, playSegNative, playSegDgVoodoo],
    playRendererStrip: mustGetElement("play-renderer-strip"),
    playFpsRow: mustGetElement("play-fps-row"),
    playFpsCap: mustGet("play-fps-cap", HTMLSelectElement),
    playFpsHint: mustGetElement("play-fps-hint"),
    btnPlayApplyFps: mustGet("btn-play-apply-fps", HTMLButtonElement),
    playFpsAdvisory: mustGetElement("play-fps-advisory"),
    playRendererSummaryText: mustGetElement("play-renderer-summary-text"),
    btnPlayOpenGraphics: mustGet("btn-play-open-graphics", HTMLButtonElement),

    playConfigStatusText: mustGetElement("play-config-status-text"),
    btnPlayOpenDisplay: mustGet("btn-play-open-display", HTMLButtonElement),

    playModsCount: mustGetElement("play-mods-count"),
    playModsSub: mustGetElement("play-mods-sub"),
    btnPlayOpenMods: mustGet("btn-play-open-mods", HTMLButtonElement),
    playTweaksCount: mustGetElement("play-tweaks-count"),
    playTweaksSub: mustGetElement("play-tweaks-sub"),
    btnPlayOpenTweaks: mustGet("btn-play-open-tweaks", HTMLButtonElement),
    playFirewallSub: mustGetElement("play-firewall-sub"),
    playFirewallToggle: mustGet("play-firewall-toggle", HTMLInputElement),
    playFirewallNotice: mustGetElement("play-firewall-notice"),
    playAsiSub: mustGetElement("play-asi-sub"),
    btnPlayAsiSetup: mustGet("btn-play-asi-setup", HTMLButtonElement),
    playAsiToggleWrap: mustGetElement("play-asi-toggle-wrap"),
    playAsiToggle: mustGet("play-asi-toggle", HTMLInputElement),
    playAsiNotice: mustGetElement("play-asi-notice"),
    playSavesCount: mustGetElement("play-saves-count"),
    playSavesSub: mustGetElement("play-saves-sub"),
    btnPlayBackupNow: mustGet("btn-play-backup-now", HTMLButtonElement),
    btnPlayOpenSystem: mustGet("btn-play-open-system", HTMLButtonElement),
    playSavesNotice: mustGetElement("play-saves-notice"),
    playCpuAffinityText: mustGetElement("play-cpu-affinity-text"),
    playCpuAffinityMeta: mustGetElement("play-cpu-affinity-meta"),
    btnPlayOpenAffinity: mustGet("btn-play-open-affinity", HTMLButtonElement),

    videoSubtabRenderer,
    videoSubtabConfig,
    videoSubtabButtons: [videoSubtabRenderer, videoSubtabConfig],

    videoConfigSection: mustGetElement("video-config-section"),
    configNoticeSlot: mustGetElement("config-notice-slot"),
    configReadonlyWarning: mustGetElement("config-readonly-warning"),
    configCloudWarning: mustGetElement("config-cloud-warning"),
    configTuningAdvisory: mustGetElement("config-tuning-advisory"),
    configForm: mustGet("config-form", HTMLFormElement),
    configFileBadge: mustGetElement("config-file-badge"),
    configPathText: mustGetElement("config-path-text"),
    cfgReadOnly: mustGet("cfg-read-only", HTMLInputElement),
    cfgWidth: mustGet("cfg-width", HTMLInputElement),
    cfgHeight: mustGet("cfg-height", HTMLInputElement),
    cfgRefreshRate: mustGet("cfg-refresh-rate", HTMLInputElement),
    cfgVideoDevice: mustGet("cfg-video-device", HTMLInputElement),
    cfgMultisample: mustGet("cfg-multisample", HTMLSelectElement),
    cfgLanguageId: mustGet("cfg-language-id", HTMLSelectElement),
    cfgWideScreen: mustGet("cfg-widescreen", HTMLInputElement),
    cfgWindowed: mustGet("cfg-windowed", HTMLInputElement),
    cfgTripleMonitor: mustGet("cfg-triple-monitor", HTMLInputElement),
    cfgVSync: mustGet("cfg-vsync", HTMLInputElement),
    cfgAudioDevice: mustGet("cfg-audio-device", HTMLInputElement),
    cfgVoices: mustGet("cfg-voices", HTMLSelectElement),
    cfgSpeakers: mustGet("cfg-speakers", HTMLSelectElement),
    cfgMute: mustGet("cfg-mute", HTMLInputElement),
    btnSaveConfig: mustGet("btn-save-config", HTMLButtonElement),
    btnResetConfig: mustGet("btn-reset-config", HTMLButtonElement),

    videoRendererSection: mustGetElement("video-renderer-section"),
    graphicsOverlayWarning: mustGetElement("graphics-overlay-warning"),
    graphicsNoticeSlot: mustGetElement("graphics-notice-slot"),
    gfxVulkanBadge: mustGetElement("gfx-vulkan-badge"),
    gfxGpuName: mustGetElement("gfx-gpu-name"),
    gfxVulkanVersion: mustGetElement("gfx-vulkan-version"),
    gfxRecommendedDxvk: mustGetElement("gfx-recommended-dxvk"),
    gfxActiveWrapper: mustGetElement("gfx-active-wrapper"),
    btnRemoveWrapper: mustGet("btn-remove-wrapper", HTMLButtonElement),
    gfxVulkanAdvisory: mustGetElement("gfx-vulkan-advisory"),

    dxvkVersionRadios: queryElements('input[name="dxvkVersion"]', HTMLInputElement),
    dxvkV32Hint: mustGetElement("dxvk-v3-2-hint"),
    dxvkV271Hint: mustGetElement("dxvk-v2-7-1-hint"),
    dxvkGateStrip: mustGetElement("dxvk-gate-strip"),
    dxvkGpuField: mustGetElement("dxvk-gpu-field"),
    dxvkPreferredGpu: mustGet("dxvk-preferred-gpu", HTMLSelectElement),
    dxvkMaxFps: mustGet("dxvk-max-fps", HTMLInputElement),
    dxvkPresentInterval: mustGet("dxvk-present-interval", HTMLSelectElement),
    dxvkGpl: mustGet("dxvk-gpl", HTMLSelectElement),
    dxvkHud: mustGet("dxvk-hud", HTMLSelectElement),
    dxvkSamplerAnisotropy: mustGet("dxvk-sampler-anisotropy", HTMLSelectElement),
    dxvkFpsAdvisory: mustGetElement("dxvk-fps-advisory"),
    dxvkDpiAware: mustGet("dxvk-dpi-aware", HTMLInputElement),
    dxvkAllowFse: mustGet("dxvk-allow-fse", HTMLInputElement),
    btnInstallDxvk: mustGet("btn-install-dxvk", HTMLButtonElement),
    btnSaveDxvkConf: mustGet("btn-save-dxvk-conf", HTMLButtonElement),

    dgVoodooDllPath: mustGetElement("dgvoodoo-dll-path"),
    dgVoodooConfPath: mustGetElement("dgvoodoo-conf-path"),
    btnPickDgVoodooDll: mustGet("btn-pick-dgvoodoo-dll", HTMLButtonElement),
    btnPickDgVoodooConf: mustGet("btn-pick-dgvoodoo-conf", HTMLButtonElement),
    btnClearDgVoodooConf: mustGet("btn-clear-dgvoodoo-conf", HTMLButtonElement),
    btnImportDgVoodoo: mustGet("btn-import-dgvoodoo", HTMLButtonElement),

    stagingNoticeSlot: mustGetElement("staging-notice-slot"),
    stagingCountBadge: mustGetElement("staging-count-badge"),
    stagingDirText: mustGetElement("staging-dir-text"),
    stagingBackupText: mustGetElement("staging-backup-text"),
    stagingSearch: mustGet("staging-search", HTMLInputElement),
    scopeButtons: queryElements("[data-scope]", HTMLButtonElement),
    scopeAll: mustGet("scope-all", HTMLButtonElement),
    scopeStaged: mustGet("scope-staged", HTMLButtonElement),
    scopeRoot: mustGet("scope-root", HTMLButtonElement),
    scopeTracks: mustGet("scope-tracks", HTMLButtonElement),
    stagingTbody: mustGet("staging-tbody", HTMLTableSectionElement),
    stagingEmptyState: mustGetElement("staging-empty-state"),

    tweaksNoticeSlot: mustGetElement("tweaks-notice-slot"),
    tweaksDriftBanner: mustGetElement("tweaks-drift-banner"),
    tweaksShaBanner: mustGetElement("tweaks-sha-banner"),
    tweaksModAdvisory: mustGetElement("tweaks-mod-advisory"),
    tweaksStateBadge: mustGetElement("tweaks-state-badge"),
    tweaksBaseSource: mustGetElement("tweaks-base-source"),
    tweaksActiveCount: mustGetElement("tweaks-active-count"),
    tweaksForm: mustGet("tweaks-form", HTMLFormElement),
    tweakSkipIntro: mustGet("tweak-skip-intro", HTMLInputElement),
    tweakNoWaterDrops: mustGet("tweak-no-waterdrops", HTMLInputElement),
    tweakCleanCar: mustGet("tweak-clean-car", HTMLInputElement),
    tweakNoBloom: mustGet("tweak-no-bloom", HTMLInputElement),
    tweakNoBloomHint: mustGetElement("tweak-no-bloom-hint"),
    tweakNoDof: mustGet("tweak-no-dof", HTMLInputElement),
    tweakNoMotionBlur: mustGet("tweak-no-motion-blur", HTMLInputElement),
    tweakNoLensFlare: mustGet("tweak-no-lens-flare", HTMLInputElement),
    tweakNoVignetting: mustGet("tweak-no-vignetting", HTMLInputElement),
    tweakNoGrass: mustGet("tweak-no-grass", HTMLInputElement),
    tweakShadowRadios: queryElements('input[name="tweakShadowQuality"]', HTMLInputElement),
    tweakReflectionsQuality: mustGet("tweak-reflections-quality", HTMLSelectElement),
    tweakCockpitFov: mustGet("tweak-cockpit-fov", HTMLSelectElement),
    tweakCockpitFovHint: mustGetElement("tweak-cockpit-fov-hint"),
    tweakCockpitInertia: mustGet("tweak-cockpit-inertia", HTMLSelectElement),
    tweaksDeployMode: mustGetElement("tweaks-deploy-mode"),
    tweaksLiveSha: mustGetElement("tweaks-live-sha"),
    tweaksExpectedSha: mustGetElement("tweaks-expected-sha"),
    tweaksComposedPath: mustGetElement("tweaks-composed-path"),
    tweaksManifestPath: mustGetElement("tweaks-manifest-path"),
    tweaksDirtyPill: mustGetElement("tweaks-dirty-pill"),
    btnApplyTweaks: mustGet("btn-apply-tweaks", HTMLButtonElement),
    btnDiscardTweaks: mustGet("btn-discard-tweaks", HTMLButtonElement),
    btnResetTweaks: mustGet("btn-reset-tweaks", HTMLButtonElement),

    systemSubtabEnv,
    systemSubtabSaves,
    systemSubtabButtons: [systemSubtabEnv, systemSubtabSaves],
    systemEnvPanel: mustGetElement("system-env-panel"),
    saveSnapshotsSection: mustGetElement("save-snapshots-section"),

    btnBrowseGameDir: mustGet("btn-browse-game-dir", HTMLButtonElement),
    envGameDir: mustGetElement("env-game-dir"),
    envGameDirSource: mustGetElement("env-game-dir-source"),
    envSteamStatus: mustGetElement("env-steam-status"),
    envSteamCloudBadge: mustGetElement("env-steam-cloud-badge"),
    preflightDirNotice: mustGetElement("preflight-dir-notice"),

    firewallStateBadge: mustGetElement("firewall-state-badge"),
    btnFirewallEnable: mustGet("btn-firewall-enable", HTMLButtonElement),
    btnFirewallDisable: mustGet("btn-firewall-disable", HTMLButtonElement),
    firewallRulesDetail: mustGetElement("firewall-rules-detail"),
    firewallNotice: mustGetElement("firewall-notice"),

    cpuTopologySummary: mustGetElement("cpu-topology-summary"),
    cpuTopologyDetail: mustGetElement("cpu-topology-detail"),
    affinityRadios: queryElements('input[name="affinityMode"]', HTMLInputElement),
    affinityHardcapHint: mustGetElement("affinity-hardcap-hint"),

    asiStateBadge: mustGetElement("asi-state-badge"),
    asiStateDetail: mustGetElement("asi-state-detail"),
    asiSkipDialogToggle: mustGet("asi-skip-dialog-toggle", HTMLInputElement),
    btnAsiDeploy: mustGet("btn-asi-deploy", HTMLButtonElement),
    btnAsiRemove: mustGet("btn-asi-remove", HTMLButtonElement),
    asiNotice: mustGetElement("asi-notice"),

    postLaunchBadge: mustGetElement("post-launch-badge"),
    postLaunchRadios: queryElements('input[name="postLaunchBehavior"]', HTMLInputElement),
    postLaunchNotice: mustGetElement("post-launch-notice"),

    saveSnapshotsCountBadge: mustGetElement("save-snapshots-count-badge"),
    saveSnapshotsLiveDir: mustGetElement("save-snapshots-live-dir"),
    saveSnapshotsStoreDir: mustGetElement("save-snapshots-store-dir"),
    saveSnapshotsCloudWarning: mustGetElement("save-snapshots-cloud-warning"),
    saveSnapshotLabel: mustGet("save-snapshot-label", HTMLInputElement),
    btnCreateSaveSnapshot: mustGet("btn-create-save-snapshot", HTMLButtonElement),
    saveSnapshotsTbody: mustGet("save-snapshots-tbody", HTMLTableSectionElement),
    saveSnapshotsEmptyState: mustGetElement("save-snapshots-empty-state"),
    saveSnapshotsNotice: mustGetElement("save-snapshots-notice"),

    confirmDialog: mustGet("confirm-dialog", HTMLDialogElement),
    dialogTitle: mustGetElement("dialog-title"),
    dialogDesc: mustGetElement("dialog-desc"),
    dialogBullets: mustGetElement("dialog-bullets"),
    dialogCancelBtn: mustGet("dialog-cancel-btn", HTMLButtonElement),
    dialogConfirmBtn: mustGet("dialog-confirm-btn", HTMLButtonElement),
  };

  return cachedDom;
}

export function getDom(): DomRefs {
  if (!cachedDom) {
    throw new Error("DOM cache not initialized; call cacheDom() first.");
  }
  return cachedDom;
}
