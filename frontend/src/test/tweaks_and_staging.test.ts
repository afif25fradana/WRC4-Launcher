import { describe, expect, it } from "vitest";
import indexHtml from "../../index.html?raw";
import { DEFAULT_GAME_TWEAKS } from "../core/constants.ts";
import { areGameTweaksEqual, isGameTweaksDirty } from "../core/domain.ts";
import { countActiveGameTweaks, normalizeGameTweaksConfig } from "../core/format.ts";
import { cacheDom, getDom } from "../dom/cache.ts";
import { renderStagingView } from "../features/mods.ts";
import { renderPlayView } from "../features/play.ts";
import { renderGameTweaksView } from "../features/tweaks.ts";
import { state } from "../state/store.ts";
import type { EnvironmentStatus, GameTweaksStatus, StagingStatus } from "../ipc/types.ts";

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
  it("normalizes invalid or missing shadowQuality to Stock and coerces booleans", () => {
    expect(normalizeGameTweaksConfig(null)).toEqual(DEFAULT_GAME_TWEAKS);
    expect(normalizeGameTweaksConfig({ shadowQuality: "Ultra", skipIntro: 1 })).toEqual({
      ...DEFAULT_GAME_TWEAKS,
      skipIntro: true,
      shadowQuality: "Stock",
    });
    expect(normalizeGameTweaksConfig({ shadowQuality: "High" }).shadowQuality).toBe("High");
  });

  it("compares normalized configs with areGameTweaksEqual", () => {
    expect(
      areGameTweaksEqual({ shadowQuality: "Invalid" as "Stock" }, DEFAULT_GAME_TWEAKS)
    ).toBe(true);
    expect(areGameTweaksEqual({ cleanCar: true }, DEFAULT_GAME_TWEAKS)).toBe(false);
    expect(areGameTweaksEqual({ shadowQuality: "Low" }, { shadowQuality: "High" })).toBe(false);
  });

  it("counts active tweaks including non-Stock shadowQuality", () => {
    expect(countActiveGameTweaks(DEFAULT_GAME_TWEAKS)).toBe(0);
    expect(countActiveGameTweaks({ skipIntro: true, shadowQuality: "Low" })).toBe(2);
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
      })
    ).toBe(9);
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
