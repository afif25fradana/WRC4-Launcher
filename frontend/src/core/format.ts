import { MIX_TARGET_LABELS } from "./constants.ts";
import type {
  ActiveWrapper,
  AffinityMode,
  BadgeMeta,
  CockpitFovPreset,
  CockpitHeadInertiaPreset,
  DataMixBaseSource,
  DeployMode,
  GameDirSource,
  GameTweaksConfig,
  GameTweaksStatus,
  PostLaunchBehavior,
  ReflectionsQualityPreset,
  ShadowQualityPreset,
  VulkanGpuInfo,
} from "../ipc/types.ts";

const LOCAL_TIMESTAMP_FORMATTER: Intl.DateTimeFormat | null = (() => {
  try {
    return new Intl.DateTimeFormat(undefined, {
      dateStyle: "medium",
      timeStyle: "short",
    });
  } catch {
    return null;
  }
})();

export function isDxvkWrapper(
  activeWrapper: ActiveWrapper | null | undefined
): activeWrapper is { readonly Dxvk: { readonly version: "V3_2" | "V2_7_1" } } {
  return Boolean(activeWrapper && typeof activeWrapper === "object" && "Dxvk" in activeWrapper);
}

export function isTrackTarget(relativePath: string): boolean {
  return /^tracks[\\/]/i.test(relativePath);
}

export function formatLocalTimestamp(utcIso: string | null | undefined): string {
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

export function getMixTargetDescription(relativePath: string): string {
  const key = String(relativePath || "").replace(/\//g, "\\").toLowerCase();
  if (Object.prototype.hasOwnProperty.call(MIX_TARGET_LABELS, key)) {
    const label = MIX_TARGET_LABELS[key];
    if (label !== undefined) {
      return label;
    }
  }
  return isTrackTarget(relativePath) ? "Track archive" : "Game archive";
}

export function formatActiveWrapper(activeWrapper: ActiveWrapper | null | undefined): string {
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

export function formatConflictCurrentWrapper(
  activeWrapper: ActiveWrapper | null | undefined
): string {
  if (!activeWrapper || activeWrapper === "None") {
    return "Existing d3d9.dll (unprobed or added externally)";
  }
  return formatActiveWrapper(activeWrapper);
}

export function formatGpuOptionLabel(gpu: VulkanGpuInfo): string {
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

export function formatTweaksBaseSource(baseSource: DataMixBaseSource): string {
  if (baseSource === "StagedMod") {
    return "Staged external Data.mix mod (Mods)";
  }
  return "Vanilla Data.mix (Build 206910)";
}

export function formatTweaksDeployMode(deployMode: DeployMode | null | undefined): string {
  if (deployMode === "Hardlink") {
    return "Hardlink";
  }
  if (deployMode === "Copy") {
    return "Copy";
  }
  return "None";
}

export function formatGameDirSource(source: GameDirSource): BadgeMeta {
  if (source === "RegistryVdf") {
    return { text: "Steam VDF", tone: "ok" };
  }
  if (source === "Manual") {
    return { text: "Manual folder", tone: "info" };
  }
  return { text: "Not found", tone: "err" };
}

export function formatPostLaunchBehaviorLabel(behavior: PostLaunchBehavior): string {
  if (behavior === "Minimize") {
    return "Minimize";
  }
  if (behavior === "Close") {
    return "Close";
  }
  return "Keep open";
}

export function formatAffinityMode(mode: AffinityMode): string {
  if (mode === "SoftPCores") {
    return "Soft P-core";
  }
  if (mode === "HardPCoresCap") {
    return "Hard P-core cap";
  }
  return "Windows default";
}

export function formatBytes(bytes: number): string {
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

function isValidShadowQuality(value: unknown): value is ShadowQualityPreset {
  return value === "Off" || value === "Low" || value === "Stock" || value === "High";
}

function isValidReflectionsQuality(value: unknown): value is ReflectionsQualityPreset {
  return value === "Stock" || value === "Performance";
}

function isValidCockpitFov(value: unknown): value is CockpitFovPreset {
  return value === "Stock" || value === "Wide" || value === "ExtraWide";
}

function isValidCockpitHeadInertia(value: unknown): value is CockpitHeadInertiaPreset {
  return value === "Stock" || value === "Dynamic" || value === "Aggressive";
}

export function normalizeGameTweaksConfig(raw: unknown): GameTweaksConfig {
  const src = raw && typeof raw === "object" ? (raw as Record<string, unknown>) : {};
  const shadow: ShadowQualityPreset = isValidShadowQuality(src.shadowQuality)
    ? src.shadowQuality
    : "Stock";
  const reflectionsQuality: ReflectionsQualityPreset = isValidReflectionsQuality(
    src.reflectionsQuality
  )
    ? src.reflectionsQuality
    : "Stock";
  const cockpitFov: CockpitFovPreset = isValidCockpitFov(src.cockpitFov)
    ? src.cockpitFov
    : "Stock";
  const cockpitHeadInertia: CockpitHeadInertiaPreset = isValidCockpitHeadInertia(
    src.cockpitHeadInertia
  )
    ? src.cockpitHeadInertia
    : "Stock";
  const disableMotionBlur = Boolean(src.disableMotionBlur);
  const disableBloom = Boolean(src.disableBloom) || disableMotionBlur;
  return {
    skipIntro: Boolean(src.skipIntro),
    disableBloom,
    disableDof: Boolean(src.disableDof),
    disableMotionBlur,
    disableLensFlare: Boolean(src.disableLensFlare),
    disableVignetting: Boolean(src.disableVignetting),
    shadowQuality: shadow,
    disableWaterDrops: Boolean(src.disableWaterDrops),
    cleanCar: Boolean(src.cleanCar),
    disableGroundGrass: Boolean(src.disableGroundGrass),
    reflectionsQuality,
    cockpitFov,
    cockpitHeadInertia,
  };
}

export function countActiveGameTweaks(cfg: Partial<GameTweaksConfig> | null | undefined): number {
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
    Number(c.cleanCar) +
    Number(c.disableGroundGrass) +
    Number(c.reflectionsQuality !== "Stock") +
    Number(c.cockpitFov !== "Stock") +
    Number(c.cockpitHeadInertia !== "Stock")
  );
}

export function formatTweaksLiveStateBadge(status: GameTweaksStatus): BadgeMeta {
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
