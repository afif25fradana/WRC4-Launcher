import {
  DEFAULT_DXVK_SETTINGS,
  DEFAULT_GAME_TWEAKS,
  DEFAULT_WRC4_CONFIG,
} from "../core/constants.ts";
import { isDxvkWrapper } from "../core/format.ts";
import type {
  AppErrors,
  AppNotices,
  AppState,
  CpuTopology,
  GraphicsStatus,
} from "../ipc/types.ts";

export function createEmptyErrors(): AppErrors {
  return {
    env: null,
    config: null,
    firewall: null,
    asi: null,
    graphics: null,
    staging: null,
    saveSnapshots: null,
    gameTweaks: null,
  };
}

export function createEmptyNotices(): AppNotices {
  return {
    global: null,
    dir: null,
    config: null,
    graphics: null,
    firewall: null,
    asi: null,
    postLaunch: null,
    saveSnapshots: null,
    launch: null,
    staging: null,
    gameTweaks: null,
  };
}

export function createInitialState(): AppState {
  return {
    activeView: "play",
    env: null,
    config: null,
    configDraft: structuredClone(DEFAULT_WRC4_CONFIG),
    configReadOnlyDraft: false,
    lastConfigSave: null,
    graphics: null,
    dxvkDraft: structuredClone(DEFAULT_DXVK_SETTINGS),
    selectedDxvkVersion: "V2_7_1",
    playRendererIntent: null,
    dgVoodooDllPath: "",
    dgVoodooConfPath: "",
    firewall: null,
    asi: null,
    cpu: null,
    cpuError: null,
    postLaunchBehavior: "KeepOpen",
    saveSnapshots: null,
    gameTweaks: null,
    gameTweaksDraft: structuredClone(DEFAULT_GAME_TWEAKS),
    errors: createEmptyErrors(),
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
      filePicker: false,
      configSave: false,
      dxvkInstall: false,
      dxvkConfSave: false,
      graphicsPrefs: false,
      openTarget: false,
      dgVoodooImport: false,
      wrapperRemove: false,
      firewall: false,
      firewallAction: null,
      asi: false,
      postLaunch: false,
      saveSnapshot: false,
      launch: false,
      stagingTarget: null,
      gameTweaks: false,
      gameTweaksAction: null,
    },
    notices: createEmptyNotices(),
  };
}

export const state: AppState = createInitialState();

type StateListener = () => void;

const listeners = new Set<StateListener>();

export function subscribe(listener: StateListener): () => void {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

export function emitChange(): void {
  for (const listener of listeners) {
    listener();
  }
}

export function resetState(): void {
  Object.assign(state, createInitialState());
  listeners.clear();
}

export function applyGraphicsProbeResult(gfxStatus: GraphicsStatus): void {
  state.graphics = gfxStatus;
  state.playRendererIntent = null;
  if (gfxStatus.dxvkConfig) {
    state.dxvkDraft = structuredClone(gfxStatus.dxvkConfig);
  } else {
    state.dxvkDraft = structuredClone(DEFAULT_DXVK_SETTINGS);
  }
  if (isDxvkWrapper(gfxStatus.activeWrapper)) {
    state.selectedDxvkVersion = gfxStatus.activeWrapper.Dxvk.version;
  } else if (gfxStatus.recommendedDxvk === "V3_2" || gfxStatus.recommendedDxvk === "V2_7_1") {
    state.selectedDxvkVersion = gfxStatus.recommendedDxvk;
  } else {
    state.selectedDxvkVersion = "V2_7_1";
  }
}

export function applyCpuTopologyResult(cpu: CpuTopology): void {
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
