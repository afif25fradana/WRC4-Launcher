import {
  DEFAULT_DXVK_SETTINGS,
  DEFAULT_GAME_TWEAKS,
  DEFAULT_WRC4_CONFIG,
  U32_MAX,
} from "./constants.ts";
import {
  formatActiveWrapper,
  isDxvkWrapper,
  normalizeGameTweaksConfig,
} from "./format.ts";
import type {
  ActiveWrapperKind,
  AppState,
  DxvkSettings,
  DxvkVersionId,
  GameTweaksConfig,
  GraphicsPipelineLibraryMode,
  GraphicsStatus,
  PillTone,
  RendererUiState,
  SelectedGpu,
  VulkanGpuInfo,
  Wrc4Config,
} from "../ipc/types.ts";

export function hasAnyBusyOperation(state: AppState): boolean {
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

export function isEnvFailed(state: AppState): boolean {
  return (
    Boolean(state.errors.env) ||
    (!state.busy.init && Boolean(state.notices.global) && !state.env)
  );
}

export function getRendererUiState(
  gfx: GraphicsStatus | null,
  selectedDxvkVersion: DxvkVersionId
): RendererUiState {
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
      canEditDxvkConf: false,
      fpsCapDisabledReason: "DXVK must be installed and active to cap FPS via dxvk.conf.",
      dxvkButtonLabel: "Download & Install",
      dgVoodooNeedsDll: true,
    };
  }

  let activeKind: ActiveWrapperKind = "native";
  if (isDxvkWrapper(gfx.activeWrapper)) {
    activeKind = "dxvk";
  } else if (gfx.activeWrapper === "DgVoodoo2") {
    activeKind = "dgvoodoo";
  } else if (gfx.activeWrapper === "UnknownExternalD3d9") {
    activeKind = "unknown-external";
  }

  const dxvkInstalled = activeKind === "dxvk";
  const isUnknownExternal = activeKind === "unknown-external";
  const recommendedVersion: DxvkVersionId | null =
    gfx.recommendedDxvk === "V3_2" || gfx.recommendedDxvk === "V2_7_1"
      ? gfx.recommendedDxvk
      : null;

  let vulkanReady = false;
  let vulkanLabel = "Vulkan unavailable";
  let vulkanTone: PillTone = "warn";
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
  const supportsV271 =
    vulkanReady && (recommendedVersion === "V3_2" || recommendedVersion === "V2_7_1");
  const supportsSelectedDxvk = selectedDxvkVersion === "V3_2" ? supportsV32 : supportsV271;

  let dxvkInstallDisabledReason: string | null = null;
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

  let fpsCapDisabledReason: string | null = null;
  if (!canUseFpsCap) {
    if (!vulkanReady) {
      fpsCapDisabledReason =
        "FPS cap uses dxvk.conf and requires Vulkan 1.3+ with DXVK installed.";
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

export function isConfigDirty(state: AppState): boolean {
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

export function isDxvkFpsDirty(state: AppState): boolean {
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

export function areGameTweaksEqual(
  a: Partial<GameTweaksConfig> | null | undefined,
  b: Partial<GameTweaksConfig> | null | undefined
): boolean {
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
    left.cleanCar === right.cleanCar &&
    left.disableGroundGrass === right.disableGroundGrass &&
    left.reflectionsQuality === right.reflectionsQuality &&
    left.cockpitFov === right.cockpitFov &&
    left.cockpitHeadInertia === right.cockpitHeadInertia
  );
}

export function isGameTweaksDirty(state: AppState): boolean {
  if (!state.gameTweaks) {
    return !areGameTweaksEqual(state.gameTweaksDraft, DEFAULT_GAME_TWEAKS);
  }
  const applied = state.gameTweaks.appliedTweaks;
  if (Boolean(applied.disableMotionBlur) && !Boolean(applied.disableBloom)) {
    return true;
  }
  return !areGameTweaksEqual(state.gameTweaksDraft, applied);
}

export function findMatchingGpuIndex(
  gpus: VulkanGpuInfo[],
  selectedGpu: SelectedGpu | null
): number {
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

export type ParseIntResult =
  | { readonly ok: true; readonly value: number }
  | { readonly ok: false; readonly error: string };

export function parseIntFieldValue(
  rawText: string,
  label: string,
  minValue: number,
  maxValue: number = U32_MAX
): ParseIntResult {
  const raw = rawText.trim();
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

export function parseDraftSafeInt(
  rawText: string,
  predicate: (value: number) => boolean
): number | null {
  const raw = rawText.trim();
  if (raw === "" || !/^-?\d+$/.test(raw)) {
    return null;
  }
  const parsed = Number(raw);
  if (!Number.isSafeInteger(parsed) || !predicate(parsed)) {
    return null;
  }
  return parsed;
}

export interface RawConfigFormValues {
  width: string;
  height: string;
  refreshRate: string;
  videoDeviceId: string;
  multisampleQuality: string;
  languageId: string;
  wideScreen: boolean;
  windowed: boolean;
  tripleMonitor: boolean;
  vSync: boolean;
  audioDeviceId: string;
  voices: string;
  mute: boolean;
  speakers: string;
}

export type ConfigValidationResult =
  | { readonly ok: true; readonly config: Wrc4Config }
  | { readonly ok: false; readonly error: string };

export function validateConfigValues(raw: RawConfigFormValues): ConfigValidationResult {
  const widthRes = parseIntFieldValue(raw.width, "Width", 1);
  if (!widthRes.ok) return widthRes;

  const heightRes = parseIntFieldValue(raw.height, "Height", 1);
  if (!heightRes.ok) return heightRes;

  const refreshRes = parseIntFieldValue(raw.refreshRate, "Refresh rate", 1);
  if (!refreshRes.ok) return refreshRes;

  const videoDevRes = parseIntFieldValue(raw.videoDeviceId, "Video device ID", 0);
  if (!videoDevRes.ok) return videoDevRes;

  const msaaRes = parseIntFieldValue(raw.multisampleQuality, "Anti-aliasing (FSAA / MSAA)", 0);
  if (!msaaRes.ok) return msaaRes;
  if (![0, 2, 4, 6].includes(msaaRes.value)) {
    return { ok: false, error: "Anti-aliasing (FSAA / MSAA) must be 0, 2, 4, or 6." };
  }

  const langRes = parseIntFieldValue(raw.languageId, "Language ID", 0);
  if (!langRes.ok) return langRes;

  const audioDevRes = parseIntFieldValue(raw.audioDeviceId, "Audio device ID", 0);
  if (!audioDevRes.ok) return audioDevRes;

  const voicesRes = parseIntFieldValue(raw.voices, "Voices", 0);
  if (!voicesRes.ok) return voicesRes;

  const speakers = raw.speakers.trim();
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
      wideScreen: raw.wideScreen,
      windowed: raw.windowed,
      tripleMonitor: raw.tripleMonitor,
      vSync: raw.vSync,
      multisampleQuality: msaaRes.value,
      width: widthRes.value,
      height: heightRes.value,
      refreshRate: refreshRes.value,
      audioDeviceId: audioDevRes.value,
      voices: voicesRes.value,
      mute: raw.mute,
      speakers,
    },
  };
}

export interface RawDxvkFormValues {
  maxFrameRate: string;
  presentInterval: string;
  enableGraphicsPipelineLibrary: string;
  samplerAnisotropy: string;
  dpiAware: boolean;
  allowFse: boolean;
}

export type DxvkValidationResult =
  | { readonly ok: true; readonly settings: DxvkSettings }
  | { readonly ok: false; readonly error: string };

function isGplMode(value: string): value is GraphicsPipelineLibraryMode {
  return value === "Auto" || value === "True" || value === "False";
}

export function validateDxvkValues(raw: RawDxvkFormValues): DxvkValidationResult {
  const fpsRes = parseIntFieldValue(raw.maxFrameRate, "Max frame rate", 0);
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

  const interval = Number(raw.presentInterval);
  if (!Number.isInteger(interval) || interval < -1 || interval > 2) {
    return {
      ok: false,
      error: "Present interval must be -1, 0, 1, or 2.",
    };
  }

  if (!isGplMode(raw.enableGraphicsPipelineLibrary)) {
    return {
      ok: false,
      error: "Graphics pipeline library mode must be Auto, True, or False.",
    };
  }

  const samplerAnisotropy = Number(raw.samplerAnisotropy);
  if (!Number.isInteger(samplerAnisotropy) || samplerAnisotropy < -1 || samplerAnisotropy > 16) {
    return {
      ok: false,
      error:
        "Anisotropic filtering must be -1 (application controlled) or an integer between 0 and 16.",
    };
  }

  return {
    ok: true,
    settings: {
      maxFrameRate: fps,
      presentInterval: interval,
      dpiAware: raw.dpiAware,
      allowFse: raw.allowFse,
      enableGraphicsPipelineLibrary: raw.enableGraphicsPipelineLibrary,
      samplerAnisotropy,
    },
  };
}
