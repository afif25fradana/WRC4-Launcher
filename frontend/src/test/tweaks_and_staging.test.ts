import { beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(),
}));

import { invoke } from "@tauri-apps/api/core";
import indexHtml from "../../index.html?raw";
import { DEFAULT_GAME_TWEAKS } from "../core/constants.ts";
import { areGameTweaksEqual, isGameTweaksDirty } from "../core/domain.ts";
import { countActiveGameTweaks, normalizeGameTweaksConfig } from "../core/format.ts";
import { cacheDom, getDom } from "../dom/cache.ts";
import { setPill } from "../dom/helpers.ts";
import { renderStagingView } from "../features/mods.ts";
import { renderPlayView } from "../features/play.ts";
import {
  handleApplyGameTweaks,
  handleDiscardGameTweaks,
  handleResetGameTweaks,
  readGameTweaksFromForm,
  renderGameTweaksView,
  syncGameTweaksFormFromDraft,
} from "../features/tweaks.ts";
import { state } from "../state/store.ts";
import type {
  EnvironmentStatus,
  GameTweaksConfig,
  GameTweaksStatus,
  StagingStatus,
} from "../ipc/types.ts";

const mockInvoke = vi.mocked(invoke);

beforeEach(() => {
  mockInvoke.mockReset();
});

function stubDialogMethods(dialog: HTMLDialogElement): void {
  Object.defineProperty(dialog, "showModal", {
    configurable: true,
    value: () => {
      dialog.setAttribute("open", "");
    },
  });
  Object.defineProperty(dialog, "close", {
    configurable: true,
    value: () => {
      dialog.removeAttribute("open");
    },
  });
}

function mountIndexHtml(): void {
  const parsed = new DOMParser().parseFromString(indexHtml, "text/html");
  const nodes = Array.from(parsed.body.childNodes)
    .filter((node) => !(node instanceof Element && node.tagName.toLowerCase() === "script"))
    .map((node) => document.importNode(node, true));
  document.body.replaceChildren(...nodes);
  cacheDom();
}

function makeEnv(): EnvironmentStatus {
  return {
    gameDir: "C:\\Games\\WRC4",
    gameDirSource: "Manual",
    configPath: "C:\\Config.ini",
    configExists: true,
    configIsReadOnly: false,
    steamRunning: true,
    steamCloudActive: false,
    steamCloudWarning: null,
    postLaunchBehavior: "KeepOpen",
  };
}

function makeTweaksStatus(overrides?: Partial<GameTweaksStatus>): GameTweaksStatus {
  return {
    appliedTweaks: structuredClone(DEFAULT_GAME_TWEAKS),
    hasActiveTweaks: false,
    baseSource: "Vanilla",
    liveState: "Vanilla",
    liveSha256: "aaaa1111bbbb2222cccc3333dddd4444",
    expectedSha256: null,
    deployMode: null,
    vanillaBackupExists: true,
    composedPath: "C:\\composed\\Data.mix",
    manifestPath: "C:\\composed\\tweaks.json",
    shaDataMixWarning: false,
    ...overrides,
  };
}

function makeStagingStatus(overrides?: Partial<StagingStatus>): StagingStatus {
  return {
    stagingDir: "C:\\staging",
    backupDir: "C:\\backups",
    allowlistedTargets: ["Data.mix", "Cars.mix", "Tracks\\finland.mix", "Tracks\\alsace.mix"],
    entries: [
      {
        relativePath: "Data.mix",
        deployMode: "Hardlink",
        vanillaSha256: "00001111222233334444555566667777",
        deployedSha256: "88889999aaaabbbbccccddddeeeeffff",
        backupRelPath: "Data.mix",
      },
    ],
    ...overrides,
  };
}

describe("game tweaks domain helpers", () => {
  it("normalizes literal 9-key v0.3.x payloads and coerces invalid presets to Stock without false dirty state", () => {
    const legacyV03Payload = {
      skipIntro: false,
      disableBloom: false,
      disableDof: false,
      disableMotionBlur: false,
      disableLensFlare: false,
      disableVignetting: false,
      shadowQuality: "Stock",
      disableWaterDrops: false,
      cleanCar: false,
    };
    const normalizedLegacy = normalizeGameTweaksConfig(legacyV03Payload);
    expect(normalizedLegacy).toEqual({
      ...legacyV03Payload,
      disableGroundGrass: false,
      reflectionsQuality: "Stock",
      cockpitFov: "Stock",
      cockpitHeadInertia: "Stock",
    });
    expect(normalizedLegacy).toEqual(DEFAULT_GAME_TWEAKS);

    state.gameTweaks = makeTweaksStatus({
      appliedTweaks: legacyV03Payload as unknown as GameTweaksConfig,
    });
    state.gameTweaksDraft = structuredClone(DEFAULT_GAME_TWEAKS);
    expect(isGameTweaksDirty(state)).toBe(false);

    expect(normalizeGameTweaksConfig(null)).toEqual(DEFAULT_GAME_TWEAKS);
    expect(
      normalizeGameTweaksConfig({
        shadowQuality: "Ultra",
        reflectionsQuality: "High",
        cockpitFov: "Fixed",
        cockpitHeadInertia: "Locked",
        skipIntro: 1,
        disableGroundGrass: 1,
      })
    ).toEqual({
      ...DEFAULT_GAME_TWEAKS,
      skipIntro: true,
      disableGroundGrass: true,
      shadowQuality: "Stock",
      reflectionsQuality: "Stock",
      cockpitFov: "Stock",
      cockpitHeadInertia: "Stock",
    });
    expect(
      normalizeGameTweaksConfig({
        shadowQuality: "High",
        reflectionsQuality: "Performance",
        cockpitFov: "ExtraWide",
        cockpitHeadInertia: "Dynamic",
      })
    ).toEqual({
      ...DEFAULT_GAME_TWEAKS,
      shadowQuality: "High",
      reflectionsQuality: "Performance",
      cockpitFov: "ExtraWide",
      cockpitHeadInertia: "Dynamic",
    });
    expect(
      normalizeGameTweaksConfig({
        cockpitHeadInertia: "Aggressive",
      })
    ).toEqual({
      ...DEFAULT_GAME_TWEAKS,
      cockpitHeadInertia: "Aggressive",
    });
  });

  it("compares normalized configs with areGameTweaksEqual", () => {
    expect(
      areGameTweaksEqual({ shadowQuality: "Invalid" as "Stock" }, DEFAULT_GAME_TWEAKS)
    ).toBe(true);
    expect(areGameTweaksEqual({ cleanCar: true }, DEFAULT_GAME_TWEAKS)).toBe(false);
    expect(areGameTweaksEqual({ shadowQuality: "Low" }, { shadowQuality: "High" })).toBe(false);
    expect(areGameTweaksEqual({ cockpitFov: "Wide" }, DEFAULT_GAME_TWEAKS)).toBe(false);
    expect(areGameTweaksEqual({ cockpitHeadInertia: "Dynamic" }, DEFAULT_GAME_TWEAKS)).toBe(false);
    expect(areGameTweaksEqual({ reflectionsQuality: "Performance" }, DEFAULT_GAME_TWEAKS)).toBe(false);
    expect(areGameTweaksEqual({ disableGroundGrass: true }, DEFAULT_GAME_TWEAKS)).toBe(false);
  });

  it("counts active tweaks and detects dirty state across every one of the 13 fields", () => {
    expect(countActiveGameTweaks(DEFAULT_GAME_TWEAKS)).toBe(0);

    const singleFieldCases: Array<{
      name: string;
      patch: Partial<GameTweaksConfig>;
      expectedCount: number;
    }> = [
      { name: "skipIntro", patch: { skipIntro: true }, expectedCount: 1 },
      { name: "disableBloom", patch: { disableBloom: true }, expectedCount: 1 },
      { name: "disableDof", patch: { disableDof: true }, expectedCount: 1 },
      { name: "disableMotionBlur", patch: { disableMotionBlur: true }, expectedCount: 2 },
      { name: "disableLensFlare", patch: { disableLensFlare: true }, expectedCount: 1 },
      { name: "disableVignetting", patch: { disableVignetting: true }, expectedCount: 1 },
      { name: "shadowQuality", patch: { shadowQuality: "Low" }, expectedCount: 1 },
      { name: "disableWaterDrops", patch: { disableWaterDrops: true }, expectedCount: 1 },
      { name: "cleanCar", patch: { cleanCar: true }, expectedCount: 1 },
      { name: "disableGroundGrass", patch: { disableGroundGrass: true }, expectedCount: 1 },
      { name: "reflectionsQuality", patch: { reflectionsQuality: "Performance" }, expectedCount: 1 },
      { name: "cockpitFov", patch: { cockpitFov: "Wide" }, expectedCount: 1 },
      { name: "cockpitHeadInertia", patch: { cockpitHeadInertia: "Dynamic" }, expectedCount: 1 },
    ];

    state.gameTweaks = makeTweaksStatus({ appliedTweaks: structuredClone(DEFAULT_GAME_TWEAKS) });
    for (const tc of singleFieldCases) {
      const cfg = normalizeGameTweaksConfig({ ...DEFAULT_GAME_TWEAKS, ...tc.patch });
      expect(countActiveGameTweaks(cfg), tc.name).toBe(tc.expectedCount);
      expect(areGameTweaksEqual(cfg, DEFAULT_GAME_TWEAKS), tc.name).toBe(false);
      state.gameTweaksDraft = cfg;
      expect(isGameTweaksDirty(state), tc.name).toBe(true);
    }

    expect(countActiveGameTweaks(normalizeGameTweaksConfig({ cockpitHeadInertia: "Aggressive" }))).toBe(1);
    expect(
      areGameTweaksEqual(
        normalizeGameTweaksConfig({ cockpitHeadInertia: "Aggressive" }),
        DEFAULT_GAME_TWEAKS
      )
    ).toBe(false);

    expect(
      countActiveGameTweaks({
        skipIntro: true,
        disableBloom: true,
        disableDof: true,
        disableMotionBlur: true,
        disableLensFlare: true,
        disableVignetting: true,
        shadowQuality: "Off",
        disableWaterDrops: true,
        cleanCar: true,
        disableGroundGrass: true,
        reflectionsQuality: "Performance",
        cockpitFov: "ExtraWide",
        cockpitHeadInertia: "Dynamic",
      })
    ).toBe(13);
  });
});

describe("game tweaks form round-trip, lifecycle handlers, telemetry copy, and setPill guard", () => {
  it("round-trips all 13 controls between syncGameTweaksFormFromDraft and readGameTweaksFromForm", () => {
    mountIndexHtml();
    const dom = getDom();

    const allActive: GameTweaksConfig = {
      skipIntro: true,
      disableBloom: true,
      disableDof: true,
      disableMotionBlur: true,
      disableLensFlare: true,
      disableVignetting: true,
      shadowQuality: "Low",
      disableWaterDrops: true,
      cleanCar: true,
      disableGroundGrass: true,
      reflectionsQuality: "Performance",
      cockpitFov: "ExtraWide",
      cockpitHeadInertia: "Dynamic",
    };
    state.gameTweaksDraft = structuredClone(allActive);
    syncGameTweaksFormFromDraft();

    expect(dom.tweakNoGrass.checked).toBe(true);
    expect(dom.tweakReflectionsQuality.value).toBe("Performance");
    expect(dom.tweakCockpitFov.value).toBe("ExtraWide");
    expect(dom.tweakCockpitInertia.value).toBe("Dynamic");
    expect(readGameTweaksFromForm()).toEqual(allActive);

    const partial: GameTweaksConfig = {
      ...DEFAULT_GAME_TWEAKS,
      shadowQuality: "High",
      cockpitFov: "Wide",
    };
    state.gameTweaksDraft = structuredClone(partial);
    syncGameTweaksFormFromDraft();

    expect(dom.tweakNoGrass.checked).toBe(false);
    expect(dom.tweakReflectionsQuality.value).toBe("Stock");
    expect(dom.tweakCockpitFov.value).toBe("Wide");
    expect(dom.tweakCockpitInertia.value).toBe("Stock");
    expect(readGameTweaksFromForm()).toEqual(partial);

    const aggressive = normalizeGameTweaksConfig({
      ...DEFAULT_GAME_TWEAKS,
      cockpitHeadInertia: "Aggressive",
    });
    state.gameTweaksDraft = structuredClone(aggressive);
    syncGameTweaksFormFromDraft();
    expect(dom.tweakCockpitInertia.value).toBe("Aggressive");
    expect(readGameTweaksFromForm()).toEqual({
      ...DEFAULT_GAME_TWEAKS,
      cockpitHeadInertia: "Aggressive",
    });
  });

  it("handles handleApplyGameTweaks success and error paths with 13-field payload", async () => {
    mountIndexHtml();
    const dom = getDom();
    state.env = makeEnv();
    state.gameTweaks = makeTweaksStatus();

    const targetTweaks: GameTweaksConfig = {
      ...DEFAULT_GAME_TWEAKS,
      disableGroundGrass: true,
      reflectionsQuality: "Performance",
      cockpitFov: "Wide",
      cockpitHeadInertia: "Dynamic",
    };
    state.gameTweaksDraft = structuredClone(targetTweaks);
    syncGameTweaksFormFromDraft();

    const appliedStatus = makeTweaksStatus({
      appliedTweaks: targetTweaks,
      hasActiveTweaks: true,
      liveState: "Tweaked",
      deployMode: "Hardlink",
      shaDataMixWarning: true,
    });
    mockInvoke.mockImplementation((cmd: string) => {
      if (cmd === "apply_game_tweaks") return Promise.resolve(appliedStatus);
      if (cmd === "get_staging_status") return Promise.resolve(makeStagingStatus());
      return Promise.reject(new Error(`Unexpected command: ${cmd}`));
    });

    await handleApplyGameTweaks();

    expect(mockInvoke).toHaveBeenCalledWith("apply_game_tweaks", { tweaks: targetTweaks });
    expect(state.gameTweaks).toEqual(appliedStatus);
    expect(state.gameTweaksDraft).toEqual(targetTweaks);
    expect(state.busy.gameTweaks).toBe(false);
    expect(state.notices.gameTweaks?.tone).toBe("ok");
    expect(state.notices.gameTweaks?.text).toContain("4 tweaks");

    mockInvoke.mockRejectedValueOnce({
      code: "MIX_PATCH_FAILED",
      message: "Patch failed",
      detail: "missing node",
      recoverable: true,
    });
    dom.tweakCockpitFov.value = "ExtraWide";
    await handleApplyGameTweaks();
    expect(state.busy.gameTweaks).toBe(false);
    expect(state.notices.gameTweaks?.tone).toBe("err");
  });

  it("handles handleDiscardGameTweaks by reverting form and draft to appliedTweaks", () => {
    mountIndexHtml();
    const dom = getDom();
    state.env = makeEnv();
    const applied: GameTweaksConfig = {
      ...DEFAULT_GAME_TWEAKS,
      cockpitFov: "Wide",
    };
    state.gameTweaks = makeTweaksStatus({
      appliedTweaks: applied,
      hasActiveTweaks: true,
      liveState: "Tweaked",
    });
    state.gameTweaksDraft = {
      ...applied,
      disableGroundGrass: true,
      reflectionsQuality: "Performance",
      cockpitHeadInertia: "Dynamic",
    };
    syncGameTweaksFormFromDraft();

    handleDiscardGameTweaks();

    expect(state.gameTweaksDraft).toEqual(applied);
    expect(dom.tweakNoGrass.checked).toBe(false);
    expect(dom.tweakReflectionsQuality.value).toBe("Stock");
    expect(dom.tweakCockpitFov.value).toBe("Wide");
    expect(dom.tweakCockpitInertia.value).toBe("Stock");
    expect(state.notices.gameTweaks?.tone).toBe("info");
  });

  it("handles handleResetGameTweaks cancel and confirm paths", async () => {
    mountIndexHtml();
    const dom = getDom();
    stubDialogMethods(dom.confirmDialog);
    state.env = makeEnv();
    state.gameTweaks = makeTweaksStatus({
      appliedTweaks: { ...DEFAULT_GAME_TWEAKS, cockpitFov: "ExtraWide" },
      hasActiveTweaks: true,
      liveState: "Tweaked",
    });
    state.gameTweaksDraft = structuredClone(state.gameTweaks.appliedTweaks);
    syncGameTweaksFormFromDraft();

    const cancelPromise = handleResetGameTweaks();
    dom.dialogCancelBtn.click();
    await cancelPromise;
    expect(mockInvoke).not.toHaveBeenCalled();

    const vanillaStatus = makeTweaksStatus();
    mockInvoke.mockImplementation((cmd: string) => {
      if (cmd === "reset_game_tweaks") return Promise.resolve(vanillaStatus);
      if (cmd === "get_staging_status") return Promise.resolve(makeStagingStatus());
      return Promise.reject(new Error(`Unexpected command: ${cmd}`));
    });

    const confirmPromise = handleResetGameTweaks();
    dom.dialogConfirmBtn.click();
    await confirmPromise;

    expect(mockInvoke).toHaveBeenCalledWith("reset_game_tweaks", {});
    expect(state.gameTweaks).toEqual(vanillaStatus);
    expect(state.gameTweaksDraft).toEqual(DEFAULT_GAME_TWEAKS);
    expect(dom.tweakCockpitFov.value).toBe("Stock");
    expect(state.busy.gameTweaks).toBe(false);
    expect(state.notices.gameTweaks?.tone).toBe("ok");
  });

  it("lists all 5 allowlisted BML files including CAMERAS.BML in #tweaks-details", () => {
    mountIndexHtml();
    const detailsText = document.getElementById("tweaks-details")?.textContent ?? "";
    expect(detailsText).toContain("DATA\\FSM\\INITPHASE.BML");
    expect(detailsText).toContain("DATA\\RENDERPIPELINE_GAMEWORLD.BML");
    expect(detailsText).toContain("DATA\\RENDERTARGETCONFIGURATION.BML");
    expect(detailsText).toContain("DATA\\DIRTPROPERTIES.BML");
    expect(detailsText).toContain("DATA\\CAMERAS\\CAMERAS.BML");
  });

  it("guards setPill against redundant DOM mutations when label and tone are unchanged", () => {
    const pill = document.createElement("span");
    setPill(pill, "Applied (2)", "ok");
    expect(pill.className).toBe("pill pill-ok");
    expect(pill.textContent).toBe("Applied (2)");

    const classSetter = vi.fn();
    const textSetter = vi.fn();
    let currentClass = pill.className;
    let currentText = pill.textContent;
    Object.defineProperty(pill, "className", {
      configurable: true,
      get: () => currentClass,
      set: (value: string) => {
        classSetter(value);
        currentClass = value;
      },
    });
    Object.defineProperty(pill, "textContent", {
      configurable: true,
      get: () => currentText,
      set: (value: string) => {
        textSetter(value);
        currentText = value;
      },
    });

    setPill(pill, "Applied (2)", "ok");
    expect(classSetter).not.toHaveBeenCalled();
    expect(textSetter).not.toHaveBeenCalled();

    setPill(pill, "Pending changes", "warn");
    expect(classSetter).toHaveBeenCalledTimes(1);
    expect(textSetter).toHaveBeenCalledTimes(1);
    expect(pill.className).toBe("pill pill-warn");
    expect(pill.textContent).toBe("Pending changes");
  });
});

describe("renderGameTweaksView and play tweaks summary", () => {
  it("renders StagedModOnly state accurately and keeps Reset disabled until tweaks exist", () => {
    mountIndexHtml();
    const dom = getDom();
    state.env = makeEnv();
    state.gameTweaks = makeTweaksStatus({
      baseSource: "StagedMod",
      liveState: "StagedModOnly",
      hasActiveTweaks: false,
      shaDataMixWarning: true,
    });
    state.gameTweaksDraft = structuredClone(DEFAULT_GAME_TWEAKS);

    renderGameTweaksView();
    renderPlayView();

    expect(dom.tweaksStateBadge.textContent).toBe("Staged mod (no tweaks)");
    expect(dom.tweaksStateBadge.classList.contains("pill-info")).toBe(true);
    expect(dom.tweaksModAdvisory.hidden).toBe(false);
    expect(dom.tweaksModAdvisory.textContent).toContain("with no launcher tweaks");
    expect(dom.btnResetTweaks.disabled).toBe(true);
    expect(dom.btnApplyTweaks.disabled).toBe(true);
    expect(dom.playTweaksCount.textContent).toBe("Mod only");

    state.gameTweaksDraft.skipIntro = true;
    renderGameTweaksView();
    expect(dom.btnApplyTweaks.disabled).toBe(false);
  });

  it("shows drift banner and suppresses SHA_DATAMIX_MODIFIED for both drifted states", () => {
    mountIndexHtml();
    const dom = getDom();
    state.env = makeEnv();

    for (const driftState of ["DriftedResetToVanilla", "DriftedUnknownExternal"] as const) {
      state.gameTweaks = makeTweaksStatus({
        liveState: driftState,
        hasActiveTweaks: true,
        appliedTweaks: { ...DEFAULT_GAME_TWEAKS, skipIntro: true },
        expectedSha256: "ffff0000eeee1111dddd2222cccc3333",
        shaDataMixWarning: true,
      });
      state.gameTweaksDraft = structuredClone(state.gameTweaks.appliedTweaks);

      renderGameTweaksView();
      expect(dom.tweaksDriftBanner.hidden).toBe(false);
      expect(dom.tweaksShaBanner.hidden).toBe(true);
      expect(dom.tweaksShaBanner.children).toHaveLength(0);
      expect(dom.btnResetTweaks.disabled).toBe(false);
    }
  });

  it("shows composed-on-mod advisory when StagedMod has active tweaks", () => {
    mountIndexHtml();
    const dom = getDom();
    state.env = makeEnv();
    state.gameTweaks = makeTweaksStatus({
      baseSource: "StagedMod",
      liveState: "Tweaked",
      hasActiveTweaks: true,
      appliedTweaks: { ...DEFAULT_GAME_TWEAKS, cleanCar: true, shadowQuality: "High" },
      shaDataMixWarning: true,
    });
    state.gameTweaksDraft = structuredClone(state.gameTweaks.appliedTweaks);

    renderGameTweaksView();
    expect(dom.tweaksModAdvisory.hidden).toBe(false);
    expect(dom.tweaksModAdvisory.textContent).toContain(
      "composed on top of your staged external Data.mix mod"
    );
    expect(dom.tweaksShaBanner.hidden).toBe(false);
    expect(dom.btnResetTweaks.disabled).toBe(false);
  });

  it("couples disableMotionBlur with disableBloom in normalization, count, UI lock/hint, and legacy dirty detection", () => {
    const normalized = normalizeGameTweaksConfig({
      disableMotionBlur: true,
      disableBloom: false,
    });
    expect(normalized.disableMotionBlur).toBe(true);
    expect(normalized.disableBloom).toBe(true);
    expect(countActiveGameTweaks({ disableMotionBlur: true, disableBloom: false })).toBe(2);

    mountIndexHtml();
    const dom = getDom();
    const motionBlurHint = document.getElementById("tweak-no-motion-blur-hint");
    expect(motionBlurHint?.textContent).toBe(
      "Removes speed motion blur; also disables bloom to prevent pitch-black stage lighting."
    );

    state.env = makeEnv();
    const legacyApplied = {
      ...DEFAULT_GAME_TWEAKS,
      disableMotionBlur: true,
      disableBloom: false,
    };
    state.gameTweaks = makeTweaksStatus({
      liveState: "Tweaked",
      hasActiveTweaks: true,
      appliedTweaks: legacyApplied,
    });
    state.gameTweaksDraft = normalizeGameTweaksConfig(legacyApplied);

    expect(isGameTweaksDirty(state)).toBe(true);

    renderGameTweaksView();
    expect(dom.tweakNoBloom.checked).toBe(true);
    expect(dom.tweakNoBloom.disabled).toBe(true);
    expect(dom.tweakNoBloomHint.textContent).toBe(
      "Required while Disable motion blur is enabled (prevents pitch-black stage lighting)."
    );
    expect(dom.btnApplyTweaks.disabled).toBe(false);
    expect(dom.tweaksDirtyPill.textContent).toBe("Pending changes");

    // Turning motion blur off unlocks bloom and restores default hint text.
    state.gameTweaksDraft = {
      ...DEFAULT_GAME_TWEAKS,
      disableMotionBlur: false,
      disableBloom: true,
    };
    renderGameTweaksView();
    expect(dom.tweakNoBloom.checked).toBe(true);
    expect(dom.tweakNoBloom.disabled).toBe(false);
    expect(dom.tweakNoBloomHint.textContent).toBe(
      "Also disables dynamic auto-exposure (falls back cleanly to static CLUT lighting)."
    );
  });

  it("renders updated cockpit camera option labels and toggles ExtraWide inline warning hint", () => {
    mountIndexHtml();
    const dom = getDom();
    state.env = makeEnv();
    state.gameTweaks = makeTweaksStatus();

    const fovOptions = Array.from(dom.tweakCockpitFov.options).map((opt) => [
      opt.value,
      opt.textContent,
    ]);
    expect(fovOptions).toEqual([
      ["Stock", "Stock (60°–75°)"],
      ["Wide", "Wide (66°–76°)"],
      ["ExtraWide", "Extra Wide (70°–78°)"],
    ]);

    const inertiaOptions = Array.from(dom.tweakCockpitInertia.options).map((opt) => [
      opt.value,
      opt.textContent,
    ]);
    expect(inertiaOptions).toEqual([
      ["Stock", "Stock (0.47)"],
      ["Dynamic", "Dynamic (0.75)"],
      ["Aggressive", "Aggressive (1.0)"],
    ]);

    const fovHint = document.getElementById("tweak-cockpit-fov-hint");
    expect(fovHint).not.toBeNull();
    expect(fovHint?.getAttribute("aria-live")).toBe("polite");

    const defaultHint = "Widens interior cockpit cameras without changing bonnet or chase views.";
    const extraWideHint =
      "Values above 76° can expose bottom-right terrain clipping on some cockpits.";

    state.gameTweaksDraft = { ...DEFAULT_GAME_TWEAKS, cockpitFov: "Stock" };
    renderGameTweaksView();
    expect(fovHint?.textContent).toBe(defaultHint);
    expect(fovHint?.classList.contains("field-hint-warn")).toBe(false);

    state.gameTweaksDraft = { ...DEFAULT_GAME_TWEAKS, cockpitFov: "ExtraWide" };
    renderGameTweaksView();
    expect(fovHint?.textContent).toBe(extraWideHint);
    expect(fovHint?.classList.contains("field-hint-warn")).toBe(true);

    state.gameTweaksDraft = { ...DEFAULT_GAME_TWEAKS, cockpitFov: "Wide" };
    renderGameTweaksView();
    expect(fovHint?.textContent).toBe(defaultHint);
    expect(fovHint?.classList.contains("field-hint-warn")).toBe(false);
  });
});

describe("renderStagingView", () => {
  it("renders scope pill counts, filters by scope and search query, and overlays Data.mix tweaks pills", () => {
    mountIndexHtml();
    const dom = getDom();
    state.env = makeEnv();
    state.staging = makeStagingStatus();
    state.gameTweaks = makeTweaksStatus({
      baseSource: "StagedMod",
      liveState: "Tweaked",
      hasActiveTweaks: true,
      appliedTweaks: { ...DEFAULT_GAME_TWEAKS, skipIntro: true, disableBloom: true },
    });

    renderStagingView();
    expect(dom.scopeAll.textContent).toContain("All (4)");
    expect(dom.scopeStaged.textContent).toContain("Replaced (1)");
    expect(dom.scopeRoot.textContent).toContain("Root (2)");
    expect(dom.scopeTracks.textContent).toContain("Tracks (2)");
    expect(dom.stagingTbody.rows).toHaveLength(4);
    expect(dom.stagingTbody.textContent).toContain("+2 tweaks");

    state.gameTweaks = makeTweaksStatus({
      baseSource: "StagedMod",
      liveState: "DriftedUnknownExternal",
      hasActiveTweaks: true,
      appliedTweaks: { ...DEFAULT_GAME_TWEAKS, skipIntro: true },
    });
    renderStagingView();
    expect(dom.stagingTbody.textContent).toContain("Tweaks drifted");

    state.stagingScope = "tracks";
    renderStagingView();
    expect(dom.stagingTbody.rows).toHaveLength(2);
    expect(dom.stagingTbody.textContent).toContain("Rally Finland");
    expect(dom.stagingTbody.textContent).not.toContain("Data.mix");

    state.stagingScope = "all";
    state.stagingFilterText = "finland";
    renderStagingView();
    expect(dom.stagingTbody.rows).toHaveLength(1);
    expect(dom.stagingTbody.textContent).toContain("Tracks\\finland.mix");

    state.stagingFilterText = "data.mix";
    renderStagingView();
    expect(dom.stagingTbody.rows).toHaveLength(1);
    expect(dom.stagingTbody.textContent).toContain("Data.mix");

    state.stagingScope = "staged";
    state.stagingFilterText = "";
    renderStagingView();
    expect(dom.stagingTbody.rows).toHaveLength(1);
    expect(dom.stagingTbody.textContent).toContain("Data.mix");
  });
});
