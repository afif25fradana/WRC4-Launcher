import {
  DEFAULT_DXVK_SETTINGS,
  DEFAULT_GAME_TWEAKS,
  DEFAULT_WRC4_CONFIG,
} from "../core/constants.ts";
import { isGameTweaksDirty } from "../core/domain.ts";
import { normalizeGameTweaksConfig } from "../core/format.ts";
import { normalizeError } from "../core/errors.ts";
import { api } from "../ipc/client.ts";
import { applyCpuTopologyResult, applyGraphicsProbeResult, state } from "../state/store.ts";
import type { ErrorPayload, GameTweaksStatus } from "../ipc/types.ts";

export interface FormSyncHooks {
  syncConfigForm: () => void;
  syncDxvkForm: () => void;
  syncGameTweaksForm: () => void;
}

let formSyncHooks: FormSyncHooks = {
  syncConfigForm: () => {},
  syncDxvkForm: () => {},
  syncGameTweaksForm: () => {},
};

export function registerFormSyncHooks(hooks: FormSyncHooks): void {
  formSyncHooks = hooks;
}

export function setGraphicsErrorNotice(err: ErrorPayload, fallbackTitle: string): void {
  if (err.code === "GAME_RUNNING") {
    state.notices.graphics = {
      tone: "warn",
      title: "WRC 4 is running",
      text: "Close WRC 4 before modifying d3d9.dll or wrapper settings.",
      detail: err.detail,
    };
    return;
  }
  state.notices.graphics = {
    tone: "err",
    title: fallbackTitle + " (" + err.code + ")",
    text: err.message,
    detail: err.detail,
  };
}

export function setGameTweaksErrorNotice(err: ErrorPayload, actionLabel: string): void {
  if (err.code === "GAME_RUNNING") {
    state.notices.gameTweaks = {
      tone: "warn",
      title: "WRC 4 is running",
      text: "Close WRC4.exe before patching or restoring Data.mix.",
      detail: err.detail || err.message,
    };
    return;
  }
  if (err.code === "STAGING_VANILLA_MISMATCH") {
    state.notices.gameTweaks = {
      tone: "err",
      title: "Vanilla Data.mix checksum mismatch",
      text: 'Data.mix does not match Steam Build 206910. Run Steam "Verify integrity of game files" for WRC 4 before applying tweaks.',
      detail: err.detail || err.message,
    };
    return;
  }
  if (err.code === "MIX_PATCH_FAILED") {
    state.notices.gameTweaks = {
      tone: "err",
      title: "Data.mix patch failed (" + err.code + ")",
      text: err.message,
      detail: err.detail,
    };
    return;
  }
  state.notices.gameTweaks = {
    tone: "err",
    title: actionLabel + " (" + err.code + ")",
    text: err.message,
    detail: err.detail,
  };
}

export async function refreshGameTweaksStatusAfterDataMixChange(): Promise<GameTweaksStatus | null> {
  try {
    const wasDirty = isGameTweaksDirty(state);
    const gt = await api.getGameTweaksStatus();
    state.gameTweaks = gt;
    state.errors.gameTweaks = null;
    state.notices.gameTweaks = null;
    if (!wasDirty) {
      state.gameTweaksDraft = normalizeGameTweaksConfig(gt.appliedTweaks);
      formSyncHooks.syncGameTweaksForm();
    }
    return gt;
  } catch (rawErr) {
    const err = normalizeError(rawErr);
    state.gameTweaks = null;
    state.errors.gameTweaks = err;
    state.notices.gameTweaks = {
      tone: "err",
      title: "Tweaks probe failed (" + err.code + ")",
      text: err.message,
      detail: err.detail,
    };
    return null;
  }
}

export async function refreshStagingStatusNonFatal(): Promise<void> {
  try {
    state.staging = await api.getStagingStatus();
    state.errors.staging = null;
  } catch (rawErr) {
    const err = normalizeError(rawErr);
    state.staging = null;
    state.errors.staging = err;
    state.notices.staging = {
      tone: "err",
      title: "Mod staging probe failed (" + err.code + ")",
      text: err.message,
      detail: err.detail,
    };
  }
}

export interface HydrateProbesOptions {
  hasGameDir: boolean;
  includeConfigAndCpu: boolean;
  includeSaveSnapshots: boolean;
  clearConfigNoticeOnSuccess: boolean;
  resetGameSlicesOnReject: boolean;
}

export async function hydrateProbes(options: HydrateProbesOptions): Promise<void> {
  const {
    hasGameDir,
    includeConfigAndCpu,
    includeSaveSnapshots,
    clearConfigNoticeOnSuccess,
    resetGameSlicesOnReject,
  } = options;

  const [cfgRes, fwRes, cpuRes, saveSnapshotsRes, gfxRes, stgRes, asiRes, twkRes] =
    await Promise.allSettled([
      includeConfigAndCpu ? api.readConfigIni() : Promise.resolve(null),
      api.queryFirewallStatus(),
      includeConfigAndCpu ? api.probeCpuTopology() : Promise.resolve(null),
      includeSaveSnapshots ? api.listSaveSnapshots() : Promise.resolve(null),
      hasGameDir ? api.probeGraphicsStatus() : Promise.resolve(null),
      hasGameDir ? api.getStagingStatus() : Promise.resolve(null),
      hasGameDir ? api.getAsiStatus() : Promise.resolve(null),
      hasGameDir ? api.getGameTweaksStatus() : Promise.resolve(null),
    ]);

  if (includeConfigAndCpu) {
    if (cfgRes.status === "fulfilled" && cfgRes.value) {
      state.config = cfgRes.value;
      state.configDraft = structuredClone(cfgRes.value);
      state.errors.config = null;
      if (clearConfigNoticeOnSuccess) {
        state.notices.config = null;
      }
    } else if (cfgRes.status === "rejected") {
      const err = normalizeError(cfgRes.reason);
      if (err.code === "CONFIG_NOT_FOUND") {
        state.config = null;
        state.configDraft = structuredClone(DEFAULT_WRC4_CONFIG);
        state.errors.config = null;
        state.notices.config = {
          tone: "info",
          title: "Config.ini not found",
          text: "Default settings (800x600 at 60 Hz) are loaded. Saving will create Config.ini and an immutable baseline at %APPDATA%\\WRC4-Launcher\\backups\\Config.ini.bak (outside Steam Auto-Cloud).",
          detail: err.detail,
        };
      } else {
        state.config = null;
        state.configDraft = structuredClone(DEFAULT_WRC4_CONFIG);
        state.errors.config = err;
        state.notices.config = {
          tone: "err",
          title: "Could not read Config.ini (" + err.code + ")",
          text: err.message,
          detail: err.detail,
        };
      }
    }
    formSyncHooks.syncConfigForm();
  }

  if (fwRes.status === "fulfilled") {
    state.firewall = fwRes.value;
    state.errors.firewall = null;
  } else {
    const err = normalizeError(fwRes.reason);
    if (resetGameSlicesOnReject) {
      state.firewall = null;
    }
    state.errors.firewall = err;
    state.notices.firewall = {
      tone: "err",
      title: "Firewall probe failed (" + err.code + ")",
      text: err.message,
      detail: err.detail,
    };
  }

  if (includeConfigAndCpu) {
    if (cpuRes.status === "fulfilled" && cpuRes.value) {
      state.cpuError = null;
      applyCpuTopologyResult(cpuRes.value);
    } else if (cpuRes.status === "rejected") {
      state.cpu = null;
      state.cpuError = normalizeError(cpuRes.reason);
      state.affinityMode = "Default";
    }
  }

  if (includeSaveSnapshots) {
    if (saveSnapshotsRes.status === "fulfilled" && saveSnapshotsRes.value) {
      state.saveSnapshots = saveSnapshotsRes.value;
      state.errors.saveSnapshots = null;
    } else if (saveSnapshotsRes.status === "rejected") {
      const err = normalizeError(saveSnapshotsRes.reason);
      state.saveSnapshots = null;
      state.errors.saveSnapshots = err;
      state.notices.saveSnapshots = {
        tone: "err",
        title: "Save snapshots probe failed (" + err.code + ")",
        text: err.message,
        detail: err.detail,
      };
    }
  }

  if (hasGameDir) {
    if (gfxRes.status === "fulfilled" && gfxRes.value) {
      applyGraphicsProbeResult(gfxRes.value);
      formSyncHooks.syncDxvkForm();
      state.errors.graphics = null;
    } else if (gfxRes.status === "rejected") {
      const err = normalizeError(gfxRes.reason);
      if (resetGameSlicesOnReject) {
        state.graphics = null;
        state.dxvkDraft = structuredClone(DEFAULT_DXVK_SETTINGS);
        state.selectedDxvkVersion = "V2_7_1";
        formSyncHooks.syncDxvkForm();
      }
      state.errors.graphics = err;
      state.notices.graphics = {
        tone: "err",
        title: "Graphics probe failed (" + err.code + ")",
        text: err.message,
        detail: err.detail,
      };
    }

    if (stgRes.status === "fulfilled" && stgRes.value) {
      state.staging = stgRes.value;
      state.errors.staging = null;
    } else if (stgRes.status === "rejected") {
      const err = normalizeError(stgRes.reason);
      if (resetGameSlicesOnReject) {
        state.staging = null;
      }
      state.errors.staging = err;
      state.notices.staging = {
        tone: "err",
        title: "Mod staging probe failed (" + err.code + ")",
        text: err.message,
        detail: err.detail,
      };
    }

    if (asiRes.status === "fulfilled" && asiRes.value) {
      state.asi = asiRes.value;
      state.errors.asi = null;
    } else if (asiRes.status === "rejected") {
      const err = normalizeError(asiRes.reason);
      if (resetGameSlicesOnReject) {
        state.asi = null;
      }
      state.errors.asi = err;
      state.notices.asi = {
        tone: "err",
        title: "ASI proxy probe failed (" + err.code + ")",
        text: err.message,
        detail: err.detail,
      };
    }

    if (twkRes.status === "fulfilled" && twkRes.value) {
      state.gameTweaks = twkRes.value;
      state.gameTweaksDraft = normalizeGameTweaksConfig(twkRes.value.appliedTweaks);
      formSyncHooks.syncGameTweaksForm();
      state.errors.gameTweaks = null;
    } else if (twkRes.status === "rejected") {
      const err = normalizeError(twkRes.reason);
      if (resetGameSlicesOnReject) {
        state.gameTweaks = null;
        state.gameTweaksDraft = structuredClone(DEFAULT_GAME_TWEAKS);
        formSyncHooks.syncGameTweaksForm();
      }
      state.errors.gameTweaks = err;
      state.notices.gameTweaks = {
        tone: "err",
        title: "Tweaks probe failed (" + err.code + ")",
        text: err.message,
        detail: err.detail,
      };
    }
  }
}
