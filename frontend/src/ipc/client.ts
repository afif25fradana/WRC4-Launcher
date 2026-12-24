import { invoke } from "@tauri-apps/api/core";
import { open, type OpenDialogOptions } from "@tauri-apps/plugin-dialog";
import { normalizeError } from "../core/errors.ts";
import type {
  AffinityMode,
  AsiStatus,
  ConfigSaveResult,
  CpuTopology,
  DxvkHudPreset,
  DxvkSettings,
  DxvkVersionId,
  EnvironmentStatus,
  FirewallStatus,
  GameTweaksConfig,
  GameTweaksStatus,
  GraphicsStatus,
  LaunchResult,
  LauncherOpenTarget,
  PostLaunchBehavior,
  SaveSnapshotStatus,
  SelectedGpu,
  StagingStatus,
  Wrc4Config,
} from "./types.ts";

async function callInvoke<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(command, args ?? {});
  } catch (rawErr) {
    throw normalizeError(rawErr);
  }
}

export async function openDialog(options: OpenDialogOptions): Promise<string | null> {
  try {
    const result = await open(options);
    if (typeof result === "string") {
      return result;
    }
    if (Array.isArray(result)) {
      return result[0] ?? null;
    }
    return null;
  } catch (rawErr) {
    throw normalizeError(rawErr);
  }
}

export const api = {
  openDialog,

  detectEnvironment(): Promise<EnvironmentStatus> {
    return callInvoke<EnvironmentStatus>("detect_environment");
  },
  setManualGameDir(path: string): Promise<EnvironmentStatus> {
    return callInvoke<EnvironmentStatus>("set_manual_game_dir", { path });
  },
  readConfigIni(): Promise<Wrc4Config> {
    return callInvoke<Wrc4Config>("read_config_ini");
  },
  writeConfigIni(config: Wrc4Config, isReadOnly: boolean): Promise<ConfigSaveResult> {
    return callInvoke<ConfigSaveResult>("write_config_ini", { config, isReadOnly });
  },
  probeGraphicsStatus(): Promise<GraphicsStatus> {
    return callInvoke<GraphicsStatus>("probe_graphics_status");
  },
  setGraphicsPreferences(
    selectedGpu: SelectedGpu | null,
    dxvkHud: DxvkHudPreset
  ): Promise<void> {
    return callInvoke<void>("set_graphics_preferences", { selectedGpu, dxvkHud });
  },
  openLauncherTarget(target: LauncherOpenTarget): Promise<void> {
    return callInvoke<void>("open_launcher_target", { target });
  },
  installDxvk(
    version: DxvkVersionId,
    settings: DxvkSettings,
    replaceExisting: boolean
  ): Promise<GraphicsStatus> {
    return callInvoke<GraphicsStatus>("install_dxvk", { version, settings, replaceExisting });
  },
  saveDxvkConfig(settings: DxvkSettings): Promise<void> {
    return callInvoke<void>("save_dxvk_config", { settings });
  },
  importDgVoodoo2(
    dllPath: string,
    confPath: string | null,
    replaceExisting: boolean
  ): Promise<GraphicsStatus> {
    return callInvoke<GraphicsStatus>("import_dgvoodoo2", {
      dllPath,
      confPath: confPath || null,
      replaceExisting,
    });
  },
  removeD3d9Wrapper(confirmUnknown: boolean): Promise<GraphicsStatus> {
    return callInvoke<GraphicsStatus>("remove_d3d9_wrapper", { confirmUnknown });
  },
  queryFirewallStatus(): Promise<FirewallStatus> {
    return callInvoke<FirewallStatus>("query_firewall_status");
  },
  applyFirewallRules(enable: boolean): Promise<FirewallStatus> {
    return callInvoke<FirewallStatus>("apply_firewall_rules", { enable });
  },
  probeCpuTopology(): Promise<CpuTopology> {
    return callInvoke<CpuTopology>("probe_cpu_topology");
  },
  launchWrc4(affinityMode: AffinityMode): Promise<LaunchResult> {
    return callInvoke<LaunchResult>("launch_wrc4", { affinityMode });
  },
  setPostLaunchBehavior(behavior: PostLaunchBehavior): Promise<PostLaunchBehavior> {
    return callInvoke<PostLaunchBehavior>("set_post_launch_behavior", { behavior });
  },
  applyPostLaunchBehavior(): Promise<void> {
    return callInvoke<void>("apply_post_launch_behavior");
  },
  listSaveSnapshots(): Promise<SaveSnapshotStatus> {
    return callInvoke<SaveSnapshotStatus>("list_save_snapshots");
  },
  createSaveSnapshot(label: string | null): Promise<SaveSnapshotStatus> {
    return callInvoke<SaveSnapshotStatus>("create_save_snapshot", { label: label || null });
  },
  restoreSaveSnapshot(snapshotId: string): Promise<SaveSnapshotStatus> {
    return callInvoke<SaveSnapshotStatus>("restore_save_snapshot", { snapshotId });
  },
  deleteSaveSnapshot(snapshotId: string): Promise<SaveSnapshotStatus> {
    return callInvoke<SaveSnapshotStatus>("delete_save_snapshot", { snapshotId });
  },
  getStagingStatus(): Promise<StagingStatus> {
    return callInvoke<StagingStatus>("get_staging_status");
  },
  stageModFile(targetRelativePath: string, modSourcePath: string): Promise<StagingStatus> {
    return callInvoke<StagingStatus>("stage_mod_file", { targetRelativePath, modSourcePath });
  },
  restoreVanillaFile(targetRelativePath: string): Promise<StagingStatus> {
    return callInvoke<StagingStatus>("restore_vanilla_file", { targetRelativePath });
  },
  getGameTweaksStatus(): Promise<GameTweaksStatus> {
    return callInvoke<GameTweaksStatus>("get_game_tweaks_status");
  },
  applyGameTweaks(tweaks: GameTweaksConfig): Promise<GameTweaksStatus> {
    return callInvoke<GameTweaksStatus>("apply_game_tweaks", { tweaks });
  },
  resetGameTweaks(): Promise<GameTweaksStatus> {
    return callInvoke<GameTweaksStatus>("reset_game_tweaks");
  },
  getAsiStatus(): Promise<AsiStatus> {
    return callInvoke<AsiStatus>("get_asi_status");
  },
  deployAsiProxy(replaceExisting: boolean): Promise<AsiStatus> {
    return callInvoke<AsiStatus>("deploy_asi_proxy", { replaceExisting });
  },
  setSkipStockDialog(enabled: boolean): Promise<boolean> {
    return callInvoke<boolean>("set_skip_stock_dialog", { enabled });
  },
  removeAsiProxy(confirmUnknown: boolean): Promise<AsiStatus> {
    return callInvoke<AsiStatus>("remove_asi_proxy", { confirmUnknown });
  },
};
