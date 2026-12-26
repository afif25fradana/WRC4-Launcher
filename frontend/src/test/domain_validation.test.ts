import { describe, expect, it } from "vitest";
import {
  DEFAULT_DXVK_SETTINGS,
  DEFAULT_WRC4_CONFIG,
  U32_MAX,
} from "../core/constants.ts";
import {
  isConfigDirty,
  isDxvkFpsDirty,
  validateConfigValues,
  validateDxvkValues,
  type RawConfigFormValues,
  type RawDxvkFormValues,
} from "../core/domain.ts";
import {
  formatBytes,
  formatLocalTimestamp,
  getMixTargetDescription,
  isTrackTarget,
} from "../core/format.ts";
import { state } from "../state/store.ts";
import type { GraphicsStatus } from "../ipc/types.ts";

function validRawConfig(overrides?: Partial<RawConfigFormValues>): RawConfigFormValues {
  return {
    width: "1920",
    height: "1080",
    refreshRate: "60",
    videoDeviceId: "0",
    multisampleQuality: "4",
    languageId: "9",
    wideScreen: true,
    windowed: false,
    tripleMonitor: false,
    vSync: false,
    audioDeviceId: "0",
    voices: "32",
    mute: false,
    speakers: "Stereo",
    ...overrides,
  };
}

function validRawDxvk(overrides?: Partial<RawDxvkFormValues>): RawDxvkFormValues {
  return {
    maxFrameRate: "60",
    presentInterval: "1",
    enableGraphicsPipelineLibrary: "Auto",
    samplerAnisotropy: "-1",
    dpiAware: true,
    allowFse: false,
    ...overrides,
  };
}

function makeGraphics(overrides?: Partial<GraphicsStatus>): GraphicsStatus {
  return {
    vulkanStatus: "Available",
    vulkanApiVersion: "1.4.300",
    gpuName: "Test GPU",
    recommendedDxvk: "V3_2",
    activeWrapper: { Dxvk: { version: "V3_2" } },
    steamOverlayWarning: false,
    dxvkConfig: structuredClone(DEFAULT_DXVK_SETTINGS),
    gpus: [],
    selectedGpu: null,
    dxvkHud: "Off",
    ...overrides,
  };
}

describe("isConfigDirty", () => {
  it("detects diffs across config fields and configReadOnlyDraft vs baseline", () => {
    state.config = structuredClone(DEFAULT_WRC4_CONFIG);
    state.configDraft = structuredClone(DEFAULT_WRC4_CONFIG);
    state.env = {
      gameDir: "C:\\WRC4",
      gameDirSource: "Manual",
      configPath: "C:\\Config.ini",
      configExists: true,
      configIsReadOnly: false,
      steamRunning: true,
      steamCloudActive: false,
      steamCloudWarning: null,
      postLaunchBehavior: "KeepOpen",
    };
    state.configReadOnlyDraft = false;

    expect(isConfigDirty(state)).toBe(false);

    state.configDraft.width = 1920;
    expect(isConfigDirty(state)).toBe(true);

    state.configDraft.width = DEFAULT_WRC4_CONFIG.width;
    expect(isConfigDirty(state)).toBe(false);

    state.configReadOnlyDraft = true;
    expect(isConfigDirty(state)).toBe(true);

    state.configReadOnlyDraft = false;
    state.configDraft.speakers = "5.1";
    expect(isConfigDirty(state)).toBe(true);
  });

  it("compares against DEFAULT_WRC4_CONFIG when state.config is null", () => {
    state.config = null;
    state.configDraft = structuredClone(DEFAULT_WRC4_CONFIG);
    expect(isConfigDirty(state)).toBe(false);

    state.configDraft.vSync = true;
    expect(isConfigDirty(state)).toBe(true);
  });
});

describe("isDxvkFpsDirty", () => {
  it("returns false when no DXVK wrapper is active", () => {
    state.dxvkDraft.maxFrameRate = 120;
    expect(isDxvkFpsDirty(state)).toBe(false);

    state.graphics = makeGraphics({ activeWrapper: "None" });
    expect(isDxvkFpsDirty(state)).toBe(false);

    state.graphics = makeGraphics({ activeWrapper: "DgVoodoo2" });
    expect(isDxvkFpsDirty(state)).toBe(false);

    state.graphics = makeGraphics({ activeWrapper: "UnknownExternalD3d9" });
    expect(isDxvkFpsDirty(state)).toBe(false);
  });

  it("returns true when DXVK active and draft differs or is non-safe-integer", () => {
    state.graphics = makeGraphics({
      dxvkConfig: { ...DEFAULT_DXVK_SETTINGS, maxFrameRate: 60 },
    });
    state.dxvkDraft.maxFrameRate = 60;
    expect(isDxvkFpsDirty(state)).toBe(false);

    state.dxvkDraft.maxFrameRate = 120;
    expect(isDxvkFpsDirty(state)).toBe(true);

    state.dxvkDraft.maxFrameRate = Number.NaN;
    expect(isDxvkFpsDirty(state)).toBe(true);

    state.dxvkDraft.maxFrameRate = 60.5;
    expect(isDxvkFpsDirty(state)).toBe(true);

    state.dxvkDraft.maxFrameRate = Number.MAX_SAFE_INTEGER + 1;
    expect(isDxvkFpsDirty(state)).toBe(true);
  });

  it("falls back to DEFAULT_DXVK_SETTINGS.maxFrameRate when dxvkConfig is null", () => {
    state.graphics = makeGraphics({ dxvkConfig: null });
    state.dxvkDraft.maxFrameRate = DEFAULT_DXVK_SETTINGS.maxFrameRate;
    expect(isDxvkFpsDirty(state)).toBe(false);

    state.dxvkDraft.maxFrameRate = 0;
    expect(isDxvkFpsDirty(state)).toBe(true);
  });
});

describe("validateConfigValues", () => {
  it("accepts valid config and MSAA 0, 2, 4, 6 plus u32::MAX", () => {
    for (const msaa of ["0", "2", "4", "6"]) {
      const result = validateConfigValues(validRawConfig({ multisampleQuality: msaa }));
      expect(result.ok).toBe(true);
      if (result.ok) {
        expect(result.config.multisampleQuality).toBe(Number(msaa));
      }
    }

    const maxResult = validateConfigValues(
      validRawConfig({ width: String(U32_MAX), speakers: "  Surround  " })
    );
    expect(maxResult.ok).toBe(true);
    if (maxResult.ok) {
      expect(maxResult.config.width).toBe(U32_MAX);
      expect(maxResult.config.speakers).toBe("Surround");
    }
  });

  it("rejects zero dimensions/refresh rate, negative IDs, non-integers, overflow, bad MSAA, and invalid speakers", () => {
    expect(validateConfigValues(validRawConfig({ width: "0" })).ok).toBe(false);
    expect(validateConfigValues(validRawConfig({ height: "0" })).ok).toBe(false);
    expect(validateConfigValues(validRawConfig({ refreshRate: "0" })).ok).toBe(false);

    expect(validateConfigValues(validRawConfig({ videoDeviceId: "-1" })).ok).toBe(false);
    expect(validateConfigValues(validRawConfig({ languageId: "-1" })).ok).toBe(false);
    expect(validateConfigValues(validRawConfig({ audioDeviceId: "-1" })).ok).toBe(false);
    expect(validateConfigValues(validRawConfig({ voices: "-1" })).ok).toBe(false);

    expect(validateConfigValues(validRawConfig({ width: "1920.5" })).ok).toBe(false);
    expect(validateConfigValues(validRawConfig({ refreshRate: "60Hz" })).ok).toBe(false);
    expect(validateConfigValues(validRawConfig({ height: "" })).ok).toBe(false);

    expect(validateConfigValues(validRawConfig({ width: String(U32_MAX + 1) })).ok).toBe(false);
    expect(validateConfigValues(validRawConfig({ multisampleQuality: "8" })).ok).toBe(false);
    expect(validateConfigValues(validRawConfig({ multisampleQuality: "3" })).ok).toBe(false);

    expect(validateConfigValues(validRawConfig({ speakers: "   " })).ok).toBe(false);
    expect(validateConfigValues(validRawConfig({ speakers: "Stereo\nLine2" })).ok).toBe(false);
    expect(validateConfigValues(validRawConfig({ speakers: "Stereo\x00" })).ok).toBe(false);
  });
});

describe("validateDxvkValues", () => {
  it("accepts maxFrameRate 0 or 30..=240, presentInterval -1..=2, gpl Auto|True|False, anisotropy -1..=16", () => {
    for (const fps of ["0", "30", "60", "240"]) {
      expect(validateDxvkValues(validRawDxvk({ maxFrameRate: fps })).ok).toBe(true);
    }
    for (const interval of ["-1", "0", "1", "2"]) {
      expect(validateDxvkValues(validRawDxvk({ presentInterval: interval })).ok).toBe(true);
    }
    for (const gpl of ["Auto", "True", "False"]) {
      expect(
        validateDxvkValues(validRawDxvk({ enableGraphicsPipelineLibrary: gpl })).ok
      ).toBe(true);
    }
    for (const aniso of ["-1", "0", "4", "16"]) {
      expect(validateDxvkValues(validRawDxvk({ samplerAnisotropy: aniso })).ok).toBe(true);
    }
  });

  it("rejects out-of-range or invalid DXVK values", () => {
    expect(validateDxvkValues(validRawDxvk({ maxFrameRate: "1" })).ok).toBe(false);
    expect(validateDxvkValues(validRawDxvk({ maxFrameRate: "29" })).ok).toBe(false);
    expect(validateDxvkValues(validRawDxvk({ maxFrameRate: "241" })).ok).toBe(false);
    expect(validateDxvkValues(validRawDxvk({ maxFrameRate: "-1" })).ok).toBe(false);
    expect(validateDxvkValues(validRawDxvk({ maxFrameRate: "abc" })).ok).toBe(false);

    expect(validateDxvkValues(validRawDxvk({ presentInterval: "-2" })).ok).toBe(false);
    expect(validateDxvkValues(validRawDxvk({ presentInterval: "3" })).ok).toBe(false);
    expect(validateDxvkValues(validRawDxvk({ presentInterval: "1.5" })).ok).toBe(false);

    expect(
      validateDxvkValues(validRawDxvk({ enableGraphicsPipelineLibrary: "Maybe" })).ok
    ).toBe(false);
    expect(
      validateDxvkValues(validRawDxvk({ enableGraphicsPipelineLibrary: "auto" })).ok
    ).toBe(false);

    expect(validateDxvkValues(validRawDxvk({ samplerAnisotropy: "-2" })).ok).toBe(false);
    expect(validateDxvkValues(validRawDxvk({ samplerAnisotropy: "17" })).ok).toBe(false);
    expect(validateDxvkValues(validRawDxvk({ samplerAnisotropy: "4.5" })).ok).toBe(false);
  });
});

describe("format helpers", () => {
  it("formats byte sizes across units and invalid values", () => {
    expect(formatBytes(0)).toBe("0 B");
    expect(formatBytes(-50)).toBe("0 B");
    expect(formatBytes(Number.NaN)).toBe("0 B");
    expect(formatBytes(512)).toBe("512 B");
    expect(formatBytes(2048)).toBe("2.0 KB");
    expect(formatBytes(5 * 1024 * 1024)).toBe("5.0 MB");
    expect(formatBytes(3 * 1024 * 1024 * 1024)).toBe("3.00 GB");
  });

  it("formats valid timestamps and falls back on missing or invalid strings", () => {
    expect(formatLocalTimestamp(null)).toBe("Unknown");
    expect(formatLocalTimestamp("")).toBe("Unknown");
    expect(formatLocalTimestamp("not-a-timestamp")).toBe("not-a-timestamp");

    const formatted = formatLocalTimestamp("2025-05-01T12:30:00Z");
    expect(formatted).not.toBe("Unknown");
    expect(formatted).toContain("2025");
  });

  it("resolves mix target descriptions and detects track targets", () => {
    expect(isTrackTarget("Tracks\\finland.mix")).toBe(true);
    expect(isTrackTarget("tracks/alsace.mix")).toBe(true);
    expect(isTrackTarget("Data.mix")).toBe(false);

    expect(getMixTargetDescription("Data.mix")).toBe("Game config, UI rules & visual tweaks");
    expect(getMixTargetDescription("tracks/finland.mix")).toBe("Rally Finland");
    expect(getMixTargetDescription("TRACKS\\ALSACE.MIX")).toBe("Rallye de France - Alsace");
    expect(getMixTargetDescription("Tracks\\custom.mix")).toBe("Track archive");
    expect(getMixTargetDescription("unknown.mix")).toBe("Game archive");
  });
});
