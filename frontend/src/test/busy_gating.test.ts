import { describe, expect, it } from "vitest";
import indexHtml from "../../index.html?raw";
import { renderAll } from "../app/bootstrap.ts";
import {
  DEFAULT_DXVK_SETTINGS,
  DEFAULT_GAME_TWEAKS,
  DEFAULT_WRC4_CONFIG,
} from "../core/constants.ts";
import { cacheDom, getDom } from "../dom/cache.ts";
import { state } from "../state/store.ts";

function mountIndexHtml(): void {
  const parsed = new DOMParser().parseFromString(indexHtml, "text/html");
  const nodes = Array.from(parsed.body.childNodes)
    .filter((node) => !(node instanceof Element && node.tagName.toLowerCase() === "script"))
    .map((node) => document.importNode(node, true));
  document.body.replaceChildren(...nodes);
  cacheDom();
}

function hydrateFullReadyState(): void {
  state.env = {
    gameDir: "C:\\Games\\WRC4",
    gameDirSource: "Manual",
    configPath: "C:\\Users\\Test\\Documents\\Milestone\\WRC4\\Config.ini",
    configExists: true,
    configIsReadOnly: false,
    steamRunning: true,
    steamCloudActive: false,
    steamCloudWarning: null,
    postLaunchBehavior: "KeepOpen",
  };
  state.config = { ...DEFAULT_WRC4_CONFIG, width: 1920, height: 1080 };
  state.configDraft = { ...DEFAULT_WRC4_CONFIG, width: 2560, height: 1440 };
  state.configReadOnlyDraft = false;

  state.graphics = {
    vulkanStatus: "Available",
    vulkanApiVersion: "1.4.303",
    gpuName: "Test Discrete GPU",
    recommendedDxvk: "V3_2",
    activeWrapper: { Dxvk: { version: "V3_2" } },
    steamOverlayWarning: true,
    dxvkConfig: { ...DEFAULT_DXVK_SETTINGS, maxFrameRate: 60 },
    gpus: [
      {
        deviceName: "Test Discrete GPU",
        apiVersion: "1.4.303",
        deviceUuid: "<TEST_UUID>",
        isDiscrete: true,
        nameAmbiguous: false,
      },
    ],
    selectedGpu: null,
    dxvkHud: "Off",
  };
  state.dxvkDraft = { ...DEFAULT_DXVK_SETTINGS, maxFrameRate: 120 };
  state.selectedDxvkVersion = "V3_2";
  state.dgVoodooConfPath = "C:\\dgVoodoo.conf";

  state.firewall = {
    state: "Disabled",
    rulesFound: [],
  };

  state.cpu = {
    isHybrid: true,
    logicalCount: 16,
    pCoreCount: 8,
    eCoreCount: 8,
    defaultMode: "SoftCpuSets",
    hardCapSupported: true,
  };
  state.affinityMode = "SoftPCores";

  state.asi = {
    state: "InstalledManaged",
    embeddedAvailable: true,
    skipStockDialog: false,
    deployedSha256: "<TEST_HASH_SANITIZED>",
    backupExists: false,
  };

  state.saveSnapshots = {
    liveSaveDir: "C:\\Saves",
    snapshotsDir: "C:\\Snapshots",
    liveFileCount: 2,
    liveTotalBytes: 4096,
    steamCloudActive: false,
    steamCloudWarning: null,
    snapshots: [
      {
        id: "snap-1",
        label: "Baseline",
        createdAtUtc: "2026-01-01T00:00:00Z",
        fileCount: 2,
        totalBytes: 4096,
      },
    ],
  };

  state.staging = {
    stagingDir: "C:\\Staging",
    backupDir: "C:\\Backup",
    allowlistedTargets: ["Data.mix", "Tracks\\finland.mix"],
    entries: [
      {
        relativePath: "Data.mix",
        deployMode: "Hardlink",
        vanillaSha256: "<TEST_HASH_SANITIZED>",
        deployedSha256: "<TEST_HASH_SANITIZED>",
        backupRelPath: "Data.mix",
      },
    ],
  };

  state.gameTweaks = {
    appliedTweaks: { ...DEFAULT_GAME_TWEAKS, skipIntro: true },
    hasActiveTweaks: true,
    baseSource: "Vanilla",
    liveState: "Tweaked",
    liveSha256: "<TEST_HASH_SANITIZED>",
    expectedSha256: "<TEST_HASH_SANITIZED>",
    deployMode: "Hardlink",
    vanillaBackupExists: true,
    composedPath: "C:\\Composed\\Data.mix",
    manifestPath: "C:\\Composed\\manifest.json",
    shaDataMixWarning: true,
  };
  state.gameTweaksDraft = { ...DEFAULT_GAME_TWEAKS, skipIntro: true, cleanCar: true };
}

type DisableableControl = HTMLButtonElement | HTMLInputElement | HTMLSelectElement;

function collectGatedControls(): Record<string, DisableableControl[]> {
  const dom = getDom();
  const modRowButtons = Array.from(dom.stagingTbody.querySelectorAll("button"));
  const snapshotRowButtons = Array.from(dom.saveSnapshotsTbody.querySelectorAll("button"));

  expect(modRowButtons.length).toBeGreaterThanOrEqual(3);
  expect(snapshotRowButtons.length).toBe(2);

  return {
    shell: [
      dom.btnHeaderOpenGame,
      dom.btnHeaderOpenConfig,
      dom.btnHeaderOpenDxvkLog,
      dom.btnLaunchWrc4,
      dom.btnRefreshAll,
    ],
    play: [
      dom.playSegDxvk,
      dom.playSegNative,
      dom.playSegDgVoodoo,
      dom.playFpsCap,
      dom.btnPlayApplyFps,
      dom.playResolution,
      dom.playRefreshRate,
      dom.playDisplayMode,
      dom.playLockConfig,
      dom.btnPlaySaveConfig,
      dom.playFirewallToggle,
      dom.playAsiToggle,
      dom.btnPlayBackupNow,
    ],
    video: [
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
      dom.btnSaveConfig,
      dom.btnResetConfig,
      dom.btnRemoveWrapper,
      ...dom.dxvkVersionRadios,
      dom.dxvkPreferredGpu,
      dom.dxvkMaxFps,
      dom.dxvkPresentInterval,
      dom.dxvkGpl,
      dom.dxvkHud,
      dom.dxvkSamplerAnisotropy,
      dom.dxvkDpiAware,
      dom.dxvkAllowFse,
      dom.btnInstallDxvk,
      dom.btnSaveDxvkConf,
      dom.btnPickDgVoodooDll,
      dom.btnPickDgVoodooConf,
      dom.btnClearDgVoodooConf,
      dom.btnImportDgVoodoo,
    ],
    mods: modRowButtons,
    tweaks: [
      dom.tweakSkipIntro,
      dom.tweakNoWaterDrops,
      dom.tweakCleanCar,
      dom.tweakNoBloom,
      dom.tweakNoDof,
      dom.tweakNoMotionBlur,
      dom.tweakNoLensFlare,
      dom.tweakNoVignetting,
      dom.tweakNoGrass,
      ...dom.tweakShadowRadios,
      dom.tweakReflectionsQuality,
      dom.tweakCockpitFov,
      dom.tweakCockpitInertia,
      dom.btnApplyTweaks,
      dom.btnDiscardTweaks,
      dom.btnResetTweaks,
    ],
    system: [
      dom.btnBrowseGameDir,
      dom.btnFirewallEnable,
      dom.btnFirewallDisable,
      ...dom.affinityRadios,
      dom.asiSkipDialogToggle,
      dom.btnAsiDeploy,
      dom.btnAsiRemove,
      ...dom.postLaunchRadios,
      dom.saveSnapshotLabel,
      dom.btnCreateSaveSnapshot,
      ...snapshotRowButtons,
    ],
  };
}

function assertAllDisabledState(expectedDisabled: boolean): void {
  const groups = collectGatedControls();
  for (const [groupName, controls] of Object.entries(groups)) {
    for (const control of controls) {
      const label = control.id || control.getAttribute("aria-label") || control.textContent?.trim() || control.tagName;
      expect(control.disabled, `${groupName}:${label}`).toBe(expectedDisabled);
    }
  }
}

describe("busy gating across all 5 tabs and shell chrome", () => {
  it("disables all gated controls under busy.launch, busy.stagingTarget, and busy.gameTweaks, and enables them when idle", () => {
    mountIndexHtml();
    hydrateFullReadyState();

    renderAll();
    assertAllDisabledState(false);

    state.busy.launch = true;
    renderAll();
    assertAllDisabledState(true);

    state.busy.launch = false;
    state.busy.stagingTarget = "Data.mix";
    renderAll();
    assertAllDisabledState(true);

    state.busy.stagingTarget = null;
    state.busy.gameTweaks = true;
    renderAll();
    assertAllDisabledState(true);

    state.busy.gameTweaks = false;
    renderAll();
    assertAllDisabledState(false);
  });
});
