import { beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(),
}));

import { invoke } from "@tauri-apps/api/core";
import {
  DEFAULT_DXVK_SETTINGS,
  DEFAULT_GAME_TWEAKS,
  DEFAULT_WRC4_CONFIG,
} from "../core/constants.ts";
import { hydrateProbes, registerFormSyncHooks } from "../features/probes.ts";
import { handleLaunchWrc4 } from "../features/system.ts";
import { state } from "../state/store.ts";
import type {
  AsiStatus,
  CpuTopology,
  EnvironmentStatus,
  FirewallStatus,
  GameTweaksStatus,
  GraphicsStatus,
  LaunchResult,
  SaveSnapshotStatus,
  StagingStatus,
  Wrc4Config,
} from "../ipc/types.ts";

const mockInvoke = vi.mocked(invoke);

const SAMPLE_ENV: EnvironmentStatus = {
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

const SAMPLE_CONFIG: Wrc4Config = {
  ...DEFAULT_WRC4_CONFIG,
  width: 1920,
  height: 1080,
};

const SAMPLE_FIREWALL: FirewallStatus = {
  state: "Enabled",
  rulesFound: ["WRC4-Launcher-Block"],
};

const SAMPLE_CPU: CpuTopology = {
  isHybrid: true,
  logicalCount: 16,
  pCoreCount: 8,
  eCoreCount: 8,
  defaultMode: "SoftCpuSets",
  hardCapSupported: true,
};

const SAMPLE_SAVES: SaveSnapshotStatus = {
  liveSaveDir: "C:\\Saves",
  snapshotsDir: "C:\\Snapshots",
  liveFileCount: 1,
  liveTotalBytes: 2048,
  steamCloudActive: false,
  steamCloudWarning: null,
  snapshots: [],
};

const SAMPLE_GRAPHICS: GraphicsStatus = {
  vulkanStatus: "Available",
  vulkanApiVersion: "1.4.303",
  gpuName: "Test GPU",
  recommendedDxvk: "V3_2",
  activeWrapper: { Dxvk: { version: "V3_2" } },
  steamOverlayWarning: true,
  dxvkConfig: { ...DEFAULT_DXVK_SETTINGS, maxFrameRate: 120 },
  gpus: [],
  selectedGpu: null,
  dxvkHud: "FpsGpu",
};

const SAMPLE_STAGING: StagingStatus = {
  stagingDir: "C:\\Staging",
  backupDir: "C:\\Backup",
  allowlistedTargets: ["Data.mix"],
  entries: [],
};

const SAMPLE_ASI: AsiStatus = {
  state: "InstalledManaged",
  embeddedAvailable: true,
  skipStockDialog: true,
  deployedSha256: "<TEST_HASH_SANITIZED>",
  backupExists: false,
};

const SAMPLE_TWEAKS: GameTweaksStatus = {
  appliedTweaks: {
    ...DEFAULT_GAME_TWEAKS,
    skipIntro: true,
    disableGroundGrass: true,
    reflectionsQuality: "Performance",
    cockpitFov: "Wide",
    cockpitHeadInertia: "Dynamic",
  },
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

const SAMPLE_LAUNCH: LaunchResult = {
  pid: 4242,
  affinityApplied: "Default",
  steamAppIdInjected: true,
  dialogSkipActive: false,
};

let syncConfigForm: ReturnType<typeof vi.fn<() => void>>;
let syncDxvkForm: ReturnType<typeof vi.fn<() => void>>;
let syncGameTweaksForm: ReturnType<typeof vi.fn<() => void>>;

function mockProbeResponses(overrides: Partial<Record<string, () => Promise<unknown>>> = {}): void {
  const defaults: Record<string, () => Promise<unknown>> = {
    read_config_ini: () => Promise.resolve(structuredClone(SAMPLE_CONFIG)),
    query_firewall_status: () => Promise.resolve(structuredClone(SAMPLE_FIREWALL)),
    probe_cpu_topology: () => Promise.resolve(structuredClone(SAMPLE_CPU)),
    list_save_snapshots: () => Promise.resolve(structuredClone(SAMPLE_SAVES)),
    probe_graphics_status: () => Promise.resolve(structuredClone(SAMPLE_GRAPHICS)),
    get_staging_status: () => Promise.resolve(structuredClone(SAMPLE_STAGING)),
    get_asi_status: () => Promise.resolve(structuredClone(SAMPLE_ASI)),
    get_game_tweaks_status: () => Promise.resolve(structuredClone(SAMPLE_TWEAKS)),
  };

  mockInvoke.mockImplementation((cmd: string) => {
    const handler = overrides[cmd] ?? defaults[cmd];
    if (!handler) {
      return Promise.reject(new Error(`Unexpected IPC command: ${cmd}`));
    }
    return handler();
  });
}

beforeEach(() => {
  mockInvoke.mockReset();
  syncConfigForm = vi.fn();
  syncDxvkForm = vi.fn();
  syncGameTweaksForm = vi.fn();
  registerFormSyncHooks({
    syncConfigForm,
    syncDxvkForm,
    syncGameTweaksForm,
  });
});

describe("hydrateProbes", () => {
  it("records CONFIG_PARSE_FAILED error, err notice, default draft, and calls syncConfigForm", async () => {
    mockProbeResponses({
      read_config_ini: () =>
        Promise.reject({
          code: "CONFIG_PARSE_FAILED",
          message: "Malformed INI syntax",
          detail: "line 4",
          recoverable: true,
        }),
    });

    await hydrateProbes({
      hasGameDir: true,
      includeConfigAndCpu: true,
      includeSaveSnapshots: true,
      clearConfigNoticeOnSuccess: true,
      resetGameSlicesOnReject: true,
    });

    expect(state.config).toBeNull();
    expect(state.configDraft).toEqual(DEFAULT_WRC4_CONFIG);
    expect(state.errors.config?.code).toBe("CONFIG_PARSE_FAILED");
    expect(state.notices.config?.tone).toBe("err");
    expect(syncConfigForm).toHaveBeenCalledTimes(1);
  });

  it("treats CONFIG_NOT_FOUND as non-error info notice and calls syncConfigForm", async () => {
    mockProbeResponses({
      read_config_ini: () =>
        Promise.reject({
          code: "CONFIG_NOT_FOUND",
          message: "Config.ini missing",
          detail: null,
          recoverable: true,
        }),
    });

    await hydrateProbes({
      hasGameDir: true,
      includeConfigAndCpu: true,
      includeSaveSnapshots: false,
      clearConfigNoticeOnSuccess: true,
      resetGameSlicesOnReject: true,
    });

    expect(state.config).toBeNull();
    expect(state.errors.config).toBeNull();
    expect(state.notices.config?.tone).toBe("info");
    expect(syncConfigForm).toHaveBeenCalledTimes(1);
  });

  it("isolates getAsiStatus CONFIG_PARSE_FAILED to asi slice without breaking sibling probes", async () => {
    mockProbeResponses({
      get_asi_status: () =>
        Promise.reject({
          code: "CONFIG_PARSE_FAILED",
          message: "Corrupt ASI manifest",
          detail: "bad json",
          recoverable: true,
        }),
    });

    await hydrateProbes({
      hasGameDir: true,
      includeConfigAndCpu: true,
      includeSaveSnapshots: true,
      clearConfigNoticeOnSuccess: true,
      resetGameSlicesOnReject: true,
    });

    expect(state.asi).toBeNull();
    expect(state.errors.asi?.code).toBe("CONFIG_PARSE_FAILED");
    expect(state.notices.asi?.tone).toBe("err");

    expect(state.config).toEqual(SAMPLE_CONFIG);
    expect(state.firewall).toEqual(SAMPLE_FIREWALL);
    expect(state.cpu).toEqual(SAMPLE_CPU);
    expect(state.saveSnapshots).toEqual(SAMPLE_SAVES);
    expect(state.graphics).toEqual(SAMPLE_GRAPHICS);
    expect(state.staging).toEqual(SAMPLE_STAGING);
    expect(state.gameTweaks).toEqual(SAMPLE_TWEAKS);
    expect(state.errors.config).toBeNull();
    expect(state.errors.firewall).toBeNull();
    expect(state.errors.graphics).toBeNull();
    expect(state.errors.staging).toBeNull();
    expect(state.errors.gameTweaks).toBeNull();
    expect(syncConfigForm).toHaveBeenCalledTimes(1);
    expect(syncDxvkForm).toHaveBeenCalledTimes(1);
    expect(syncGameTweaksForm).toHaveBeenCalledTimes(1);
  });

  it("clears prior game slices on reject iff resetGameSlicesOnReject is true", async () => {
    const rejectAll = () =>
      Promise.reject({
        code: "IPC_ERROR",
        message: "Probe unavailable",
        detail: null,
        recoverable: true,
      });
    mockProbeResponses({
      query_firewall_status: rejectAll,
      probe_graphics_status: rejectAll,
      get_staging_status: rejectAll,
      get_asi_status: rejectAll,
      get_game_tweaks_status: rejectAll,
    });

    state.firewall = structuredClone(SAMPLE_FIREWALL);
    state.graphics = structuredClone(SAMPLE_GRAPHICS);
    state.dxvkDraft = { ...DEFAULT_DXVK_SETTINGS, maxFrameRate: 120 };
    state.staging = structuredClone(SAMPLE_STAGING);
    state.asi = structuredClone(SAMPLE_ASI);
    state.gameTweaks = structuredClone(SAMPLE_TWEAKS);
    state.gameTweaksDraft = {
      ...DEFAULT_GAME_TWEAKS,
      skipIntro: true,
      disableGroundGrass: true,
      reflectionsQuality: "Performance",
      cockpitFov: "ExtraWide",
      cockpitHeadInertia: "Dynamic",
    };

    await hydrateProbes({
      hasGameDir: true,
      includeConfigAndCpu: false,
      includeSaveSnapshots: false,
      clearConfigNoticeOnSuccess: false,
      resetGameSlicesOnReject: false,
    });

    expect(state.firewall).toEqual(SAMPLE_FIREWALL);
    expect(state.graphics).toEqual(SAMPLE_GRAPHICS);
    expect(state.staging).toEqual(SAMPLE_STAGING);
    expect(state.asi).toEqual(SAMPLE_ASI);
    expect(state.gameTweaks).toEqual(SAMPLE_TWEAKS);
    expect(state.errors.firewall?.code).toBe("IPC_ERROR");
    expect(state.errors.graphics?.code).toBe("IPC_ERROR");
    expect(state.errors.staging?.code).toBe("IPC_ERROR");
    expect(state.errors.asi?.code).toBe("IPC_ERROR");
    expect(state.errors.gameTweaks?.code).toBe("IPC_ERROR");
    expect(syncDxvkForm).not.toHaveBeenCalled();
    expect(syncGameTweaksForm).not.toHaveBeenCalled();

    await hydrateProbes({
      hasGameDir: true,
      includeConfigAndCpu: false,
      includeSaveSnapshots: false,
      clearConfigNoticeOnSuccess: false,
      resetGameSlicesOnReject: true,
    });

    expect(state.firewall).toBeNull();
    expect(state.graphics).toBeNull();
    expect(state.dxvkDraft).toEqual(DEFAULT_DXVK_SETTINGS);
    expect(state.staging).toBeNull();
    expect(state.asi).toBeNull();
    expect(state.gameTweaks).toBeNull();
    expect(state.gameTweaksDraft).toEqual(DEFAULT_GAME_TWEAKS);
    expect(state.gameTweaksDraft.disableGroundGrass).toBe(false);
    expect(state.gameTweaksDraft.reflectionsQuality).toBe("Stock");
    expect(state.gameTweaksDraft.cockpitFov).toBe("Stock");
    expect(state.gameTweaksDraft.cockpitHeadInertia).toBe("Stock");
    expect(syncDxvkForm).toHaveBeenCalledTimes(1);
    expect(syncGameTweaksForm).toHaveBeenCalledTimes(1);
  });

  it("clears prior config notice on fulfilled readConfigIni iff clearConfigNoticeOnSuccess is true", async () => {
    mockProbeResponses();
    const existingNotice = {
      tone: "ok" as const,
      title: "Saved earlier",
      text: "Existing notice",
      detail: null,
    };

    state.notices.config = existingNotice;
    await hydrateProbes({
      hasGameDir: false,
      includeConfigAndCpu: true,
      includeSaveSnapshots: false,
      clearConfigNoticeOnSuccess: false,
      resetGameSlicesOnReject: false,
    });
    expect(state.config).toEqual(SAMPLE_CONFIG);
    expect(state.notices.config).toEqual(existingNotice);

    await hydrateProbes({
      hasGameDir: false,
      includeConfigAndCpu: true,
      includeSaveSnapshots: false,
      clearConfigNoticeOnSuccess: true,
      resetGameSlicesOnReject: false,
    });
    expect(state.config).toEqual(SAMPLE_CONFIG);
    expect(state.notices.config).toBeNull();
  });
});

describe("handleLaunchWrc4 and applyPostLaunchBehavior", () => {
  it("does not invoke apply_post_launch_behavior for KeepOpen and clears busy.launch", async () => {
    state.env = structuredClone(SAMPLE_ENV);
    state.postLaunchBehavior = "KeepOpen";
    mockInvoke.mockResolvedValueOnce(SAMPLE_LAUNCH);

    await handleLaunchWrc4();

    expect(mockInvoke).toHaveBeenCalledTimes(1);
    expect(mockInvoke).toHaveBeenCalledWith("launch_wrc4", { affinityMode: "Default" });
    expect(state.launchResult).toEqual(SAMPLE_LAUNCH);
    expect(state.busy.launch).toBe(false);
  });

  it("holds busy.launch while Minimize apply_post_launch_behavior is in flight and clears once settled", async () => {
    state.env = structuredClone(SAMPLE_ENV);
    state.postLaunchBehavior = "Minimize";

    let resolveApply: (() => void) | undefined;
    let busyDuringApply: boolean | null = null;
    mockInvoke.mockImplementation((cmd: string) => {
      if (cmd === "launch_wrc4") {
        return Promise.resolve(SAMPLE_LAUNCH);
      }
      if (cmd === "apply_post_launch_behavior") {
        busyDuringApply = state.busy.launch;
        return new Promise<void>((resolve) => {
          resolveApply = resolve;
        });
      }
      return Promise.reject(new Error(`Unexpected command: ${cmd}`));
    });

    const launchPromise = handleLaunchWrc4();
    await vi.waitFor(() => {
      expect(resolveApply).toBeDefined();
    });

    expect(busyDuringApply).toBe(true);
    expect(state.busy.launch).toBe(true);

    resolveApply?.();
    await launchPromise;

    expect(state.busy.launch).toBe(false);
    expect(mockInvoke).toHaveBeenCalledWith("apply_post_launch_behavior", {});
  });

  it("keeps busy.launch true when Close apply_post_launch_behavior succeeds", async () => {
    state.env = structuredClone(SAMPLE_ENV);
    state.postLaunchBehavior = "Close";
    state.activeView = "play";
    mockInvoke.mockResolvedValueOnce(SAMPLE_LAUNCH).mockResolvedValueOnce(undefined);

    await handleLaunchWrc4();

    expect(mockInvoke).toHaveBeenLastCalledWith("apply_post_launch_behavior", {});
    expect(state.busy.launch).toBe(true);
  });

  it("clears busy.launch and routes dual notices when Close fails outside system view", async () => {
    state.env = structuredClone(SAMPLE_ENV);
    state.postLaunchBehavior = "Close";
    state.activeView = "play";
    mockInvoke.mockResolvedValueOnce(SAMPLE_LAUNCH).mockRejectedValueOnce({
      code: "WIN32_API_ERROR",
      message: "Main window handle unavailable.",
      detail: "hwnd=0",
      recoverable: true,
    });

    await handleLaunchWrc4();

    expect(state.busy.launch).toBe(false);
    expect(state.notices.postLaunch).toEqual({
      tone: "warn",
      title: "Post-launch window action failed (WIN32_API_ERROR)",
      text: "Main window handle unavailable.",
      detail: "hwnd=0",
    });
    expect(state.notices.launch).toEqual({
      tone: "warn",
      code: "WIN32_API_ERROR",
      text: "Launched PID 4242. Post-launch window action failed (WIN32_API_ERROR): Main window handle unavailable.",
      detail: "hwnd=0",
    });
  });

  it("clears busy.launch and sets only postLaunch notice when Close fails inside system view", async () => {
    state.env = structuredClone(SAMPLE_ENV);
    state.postLaunchBehavior = "Close";
    state.activeView = "system";
    mockInvoke.mockResolvedValueOnce(SAMPLE_LAUNCH).mockRejectedValueOnce({
      code: "WIN32_API_ERROR",
      message: "Close failed.",
      detail: null,
      recoverable: true,
    });

    await handleLaunchWrc4();

    expect(state.busy.launch).toBe(false);
    expect(state.notices.postLaunch).toEqual({
      tone: "warn",
      title: "Post-launch window action failed (WIN32_API_ERROR)",
      text: "Close failed.",
      detail: null,
    });
    expect(state.notices.launch).toBeNull();
  });
});
