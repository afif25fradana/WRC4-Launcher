export type ViewId = "play" | "video" | "mods" | "tweaks" | "system";

export type PlayRendererIntent = "dxvk" | "native" | "dgvoodoo";

export type StagingScope = "all" | "staged" | "root" | "tracks";

export type NoticeTone = "info" | "ok" | "warn" | "err";

export type PillTone = "muted" | "info" | "ok" | "warn" | "amber" | "err";

export type ErrorCode =
  | "GAME_NOT_FOUND"
  | "INVALID_GAME_DIR"
  | "CONFIG_NOT_FOUND"
  | "CONFIG_PARSE_FAILED"
  | "CONFIG_WRITE_FAILED"
  | "NETWORK_FAILED"
  | "HASH_MISMATCH"
  | "ARCHIVE_INVALID"
  | "WRAPPER_CONFLICT"
  | "VULKAN_UNAVAILABLE"
  | "FIREWALL_ELEVATION_CANCELLED"
  | "FIREWALL_UPDATE_FAILED"
  | "STEAM_NOT_RUNNING"
  | "STAGING_VANILLA_MISMATCH"
  | "STAGING_CONFLICT"
  | "STAGING_IO_FAILED"
  | "GAME_RUNNING"
  | "WIN32_API_ERROR"
  | "NOT_FOUND"
  | "ASI_CONFLICT"
  | "ASI_UNAVAILABLE"
  | "SAVE_SNAPSHOT_INVALID"
  | "SAVE_SNAPSHOT_IO_FAILED"
  | "MIX_PATCH_FAILED";

export type NormalizedErrorCode = ErrorCode | "IPC_ERROR" | (string & {});

export interface ErrorPayload {
  readonly code: NormalizedErrorCode;
  readonly message: string;
  readonly detail: string | null;
  readonly recoverable: boolean;
}

export type GameDirSource = "RegistryVdf" | "Manual" | "NotFound";

export type PostLaunchBehavior = "KeepOpen" | "Minimize" | "Close";

export interface EnvironmentStatus {
  gameDir: string | null;
  gameDirSource: GameDirSource;
  configPath: string;
  configExists: boolean;
  configIsReadOnly: boolean;
  steamRunning: boolean;
  steamCloudActive: boolean;
  steamCloudWarning: string | null;
  postLaunchBehavior: PostLaunchBehavior;
}

export interface Wrc4Config {
  languageId: number;
  videoDeviceId: number;
  wideScreen: boolean;
  windowed: boolean;
  tripleMonitor: boolean;
  vSync: boolean;
  multisampleQuality: number;
  width: number;
  height: number;
  refreshRate: number;
  audioDeviceId: number;
  voices: number;
  mute: boolean;
  speakers: string;
}

export interface ConfigSaveResult {
  backupCreated: boolean;
  baselineBackupCreated: boolean;
  isReadOnly: boolean;
  readOnlyWarning: string | null;
  steamCloudWarning: string | null;
}

export type DxvkVersionId = "V3_2" | "V2_7_1";

export type GraphicsPipelineLibraryMode = "Auto" | "True" | "False";

export interface DxvkSettings {
  maxFrameRate: number;
  presentInterval: number;
  dpiAware: boolean;
  allowFse: boolean;
  enableGraphicsPipelineLibrary: GraphicsPipelineLibraryMode;
  samplerAnisotropy: number;
}

export type ActiveWrapper =
  | "None"
  | { readonly Dxvk: { readonly version: DxvkVersionId } }
  | "DgVoodoo2"
  | "UnknownExternalD3d9";

export type VulkanStatus = "Available" | "VulkanUnavailable" | "ProbeFailed";

export type DxvkHudPreset = "Off" | "FpsGpu" | "Full";

export interface SelectedGpu {
  deviceName: string;
  deviceUuid: string | null;
}

export interface VulkanGpuInfo {
  deviceName: string;
  apiVersion: string;
  deviceUuid: string | null;
  isDiscrete: boolean;
  nameAmbiguous: boolean;
}

export type LauncherOpenTarget = "GameDir" | "ConfigDir" | "DxvkLog";

export interface GraphicsStatus {
  vulkanStatus: VulkanStatus;
  vulkanApiVersion: string | null;
  gpuName: string | null;
  recommendedDxvk: DxvkVersionId | null;
  activeWrapper: ActiveWrapper;
  steamOverlayWarning: boolean;
  dxvkConfig: DxvkSettings | null;
  gpus: VulkanGpuInfo[];
  selectedGpu: SelectedGpu | null;
  dxvkHud: DxvkHudPreset;
}

export type FirewallState = "Enabled" | "Disabled" | "UnknownRequiresElevation";

export interface FirewallStatus {
  state: FirewallState;
  rulesFound: string[];
}

export type AffinityMode = "Default" | "SoftPCores" | "HardPCoresCap";

export type DefaultAffinityMode = "SoftCpuSets" | "None";

export interface CpuTopology {
  isHybrid: boolean;
  logicalCount: number;
  pCoreCount: number;
  eCoreCount: number;
  defaultMode: DefaultAffinityMode;
  hardCapSupported: boolean;
}

export type AsiInstallState =
  | "NotInstalled"
  | "InstalledManaged"
  | "UnknownExternalVersionDll"
  | "ManifestWithoutDll";

export interface AsiStatus {
  state: AsiInstallState;
  embeddedAvailable: boolean;
  skipStockDialog: boolean;
  deployedSha256: string | null;
  backupExists: boolean;
}

export interface LaunchResult {
  pid: number;
  affinityApplied: AffinityMode;
  steamAppIdInjected: boolean;
  dialogSkipActive: boolean;
}

export type DeployMode = "Hardlink" | "Copy";

export interface StagingEntry {
  relativePath: string;
  deployMode: DeployMode;
  vanillaSha256: string;
  deployedSha256: string;
  backupRelPath: string;
}

export interface StagingStatus {
  stagingDir: string;
  backupDir: string;
  allowlistedTargets: string[];
  entries: StagingEntry[];
}

export interface SaveSnapshotInfo {
  id: string;
  label: string;
  createdAtUtc: string;
  fileCount: number;
  totalBytes: number;
}

export interface SaveSnapshotStatus {
  liveSaveDir: string;
  snapshotsDir: string;
  liveFileCount: number;
  liveTotalBytes: number;
  steamCloudActive: boolean;
  steamCloudWarning: string | null;
  snapshots: SaveSnapshotInfo[];
}

export type ShadowQualityPreset = "Off" | "Low" | "Stock" | "High";

export type CockpitFovPreset = "Stock" | "Wide" | "ExtraWide";

export type CockpitHeadInertiaPreset = "Stock" | "Dynamic" | "Aggressive";

export type ReflectionsQualityPreset = "Stock" | "Performance";

export interface GameTweaksConfig {
  skipIntro: boolean;
  disableBloom: boolean;
  disableDof: boolean;
  disableMotionBlur: boolean;
  disableLensFlare: boolean;
  disableVignetting: boolean;
  shadowQuality: ShadowQualityPreset;
  disableWaterDrops: boolean;
  cleanCar: boolean;
  disableGroundGrass: boolean;
  reflectionsQuality: ReflectionsQualityPreset;
  cockpitFov: CockpitFovPreset;
  cockpitHeadInertia: CockpitHeadInertiaPreset;
}

export type DataMixBaseSource = "Vanilla" | "StagedMod";

export type DataMixLiveState =
  | "Vanilla"
  | "Tweaked"
  | "StagedModOnly"
  | "DriftedResetToVanilla"
  | "DriftedUnknownExternal";

export interface GameTweaksStatus {
  appliedTweaks: GameTweaksConfig;
  hasActiveTweaks: boolean;
  baseSource: DataMixBaseSource;
  liveState: DataMixLiveState;
  liveSha256: string | null;
  expectedSha256: string | null;
  deployMode: DeployMode | null;
  vanillaBackupExists: boolean;
  composedPath: string;
  manifestPath: string;
  shaDataMixWarning: boolean;
}

export interface NoticeAction {
  label: string;
  variant?: "secondary" | "danger";
  disabled?: boolean;
  onClick: () => void;
}

export interface NoticeBanner {
  tone?: NoticeTone;
  title?: string;
  text?: string;
  detail?: string | null;
  code?: string;
  actions?: NoticeAction[];
  actionLabel?: string;
  actionDisabled?: boolean;
  onAction?: () => void;
}

export interface AppErrors {
  env: ErrorPayload | null;
  config: ErrorPayload | null;
  firewall: ErrorPayload | null;
  asi: ErrorPayload | null;
  graphics: ErrorPayload | null;
  staging: ErrorPayload | null;
  saveSnapshots: ErrorPayload | null;
  gameTweaks: ErrorPayload | null;
}

export interface AppBusy {
  init: boolean;
  dirPick: boolean;
  filePicker: boolean;
  configSave: boolean;
  dxvkInstall: boolean;
  dxvkConfSave: boolean;
  graphicsPrefs: boolean;
  openTarget: boolean;
  dgVoodooImport: boolean;
  wrapperRemove: boolean;
  firewall: boolean;
  firewallAction: "enable" | "disable" | null;
  asi: boolean;
  postLaunch: boolean;
  saveSnapshot: boolean;
  launch: boolean;
  stagingTarget: string | null;
  gameTweaks: boolean;
  gameTweaksAction: "apply" | "reset" | null;
}

export interface AppNotices {
  global: NoticeBanner | null;
  dir: NoticeBanner | null;
  config: NoticeBanner | null;
  graphics: NoticeBanner | null;
  firewall: NoticeBanner | null;
  asi: NoticeBanner | null;
  postLaunch: NoticeBanner | null;
  saveSnapshots: NoticeBanner | null;
  launch: NoticeBanner | null;
  staging: NoticeBanner | null;
  gameTweaks: NoticeBanner | null;
}

export interface AppState {
  activeView: ViewId;
  env: EnvironmentStatus | null;
  config: Wrc4Config | null;
  configDraft: Wrc4Config;
  configReadOnlyDraft: boolean;
  lastConfigSave: ConfigSaveResult | null;
  graphics: GraphicsStatus | null;
  dxvkDraft: DxvkSettings;
  selectedDxvkVersion: DxvkVersionId;
  playRendererIntent: PlayRendererIntent | null;
  dgVoodooDllPath: string;
  dgVoodooConfPath: string;
  firewall: FirewallStatus | null;
  asi: AsiStatus | null;
  cpu: CpuTopology | null;
  cpuError: ErrorPayload | null;
  postLaunchBehavior: PostLaunchBehavior;
  saveSnapshots: SaveSnapshotStatus | null;
  gameTweaks: GameTweaksStatus | null;
  gameTweaksDraft: GameTweaksConfig;
  errors: AppErrors;
  affinityMode: AffinityMode;
  affinityUserSelected: boolean;
  launchResult: LaunchResult | null;
  staging: StagingStatus | null;
  stagingFilterText: string;
  stagingScope: StagingScope;
  pendingRestoreTarget: string | null;
  busy: AppBusy;
  notices: AppNotices;
}

export interface BadgeMeta {
  text: string;
  tone: PillTone;
}

export type ActiveWrapperKind = "unknown" | "native" | "dxvk" | "dgvoodoo" | "unknown-external";

export interface RendererUiState {
  activeKind: ActiveWrapperKind;
  activeLabel: string;
  dxvkInstalled: boolean;
  isUnknownExternal: boolean;
  vulkanReady: boolean;
  vulkanLabel: string;
  vulkanTone: PillTone;
  recommendedVersion: DxvkVersionId | null;
  supportsV32: boolean;
  supportsV271: boolean;
  supportsSelectedDxvk: boolean;
  canInstallDxvk: boolean;
  dxvkInstallDisabledReason: string | null;
  canUseFpsCap: boolean;
  canEditDxvkConf?: boolean;
  fpsCapDisabledReason: string | null;
  dxvkButtonLabel: string;
  dgVoodooNeedsDll: boolean;
}
