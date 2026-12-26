import { describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(),
}));

vi.mock("@tauri-apps/plugin-dialog", () => ({
  open: vi.fn(),
}));

import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import indexHtml from "../../index.html?raw";
import { DEFAULT_DXVK_SETTINGS, DEFAULT_GAME_TWEAKS, DEFAULT_WRC4_CONFIG } from "../core/constants.ts";
import { normalizeError } from "../core/errors.ts";
import { cacheDom, getDom } from "../dom/cache.ts";
import { handleStagingError, renderStagingView } from "../features/mods.ts";
import { api, openDialog } from "../ipc/client.ts";
import { state } from "../state/store.ts";

const mockInvoke = vi.mocked(invoke);
const mockOpen = vi.mocked(open);

function mountIndexHtml(): void {
  const parsed = new DOMParser().parseFromString(indexHtml, "text/html");
  const nodes = Array.from(parsed.body.childNodes)
    .filter((node) => !(node instanceof Element && node.tagName.toLowerCase() === "script"))
    .map((node) => document.importNode(node, true));
  document.body.replaceChildren(...nodes);
  cacheDom();
}

describe("normalizeError", () => {
  it("preserves structured ErrorPayload fields verbatim", () => {
    const normalized = normalizeError({
      code: "CONFIG_WRITE_FAILED",
      message: "Fix this in Tab 03.",
      detail: "See 04 Mod Staging and 05 Game Tweaks.",
      recoverable: false,
    });
    expect(normalized).toEqual({
      code: "CONFIG_WRITE_FAILED",
      message: "Fix this in Tab 03.",
      detail: "See 04 Mod Staging and 05 Game Tweaks.",
      recoverable: false,
    });
  });

  it("defaults recoverable to true and empty detail to null on structured errors", () => {
    expect(normalizeError({ code: "NOT_FOUND", message: "Missing file" })).toEqual({
      code: "NOT_FOUND",
      message: "Missing file",
      detail: null,
      recoverable: true,
    });
  });

  it("normalizes string errors to IPC_ERROR verbatim", () => {
    expect(normalizeError("Check Tab 03")).toEqual({
      code: "IPC_ERROR",
      message: "Check Tab 03",
      detail: null,
      recoverable: true,
    });
  });

  it("normalizes generic Error instances to IPC_ERROR verbatim", () => {
    expect(normalizeError(new Error("Boom in 05 Game Tweaks"))).toEqual({
      code: "IPC_ERROR",
      message: "Boom in 05 Game Tweaks",
      detail: null,
      recoverable: true,
    });
  });

  it("falls back cleanly for null and unknown values", () => {
    const fallback = {
      code: "IPC_ERROR",
      message: "Unexpected error occurred.",
      detail: null,
      recoverable: true,
    };
    expect(normalizeError(null)).toEqual(fallback);
    expect(normalizeError(undefined)).toEqual(fallback);
    expect(normalizeError(42)).toEqual(fallback);
    expect(normalizeError({})).toEqual(fallback);
  });

  it("rejects non-string or blank code, trims detail, and falls back on blank messages", () => {
    expect(normalizeError({ code: "", message: "Non-empty msg" })).toEqual({
      code: "IPC_ERROR",
      message: "Non-empty msg",
      detail: null,
      recoverable: true,
    });
    expect(normalizeError({ code: "   ", message: "Non-empty msg" })).toEqual({
      code: "IPC_ERROR",
      message: "Non-empty msg",
      detail: null,
      recoverable: true,
    });
    expect(normalizeError({ code: 500, message: "Numeric code" })).toEqual({
      code: "IPC_ERROR",
      message: "Numeric code",
      detail: null,
      recoverable: true,
    });
    expect(normalizeError({ code: "ERR_CODE", message: 123 })).toEqual({
      code: "IPC_ERROR",
      message: "123",
      detail: null,
      recoverable: true,
    });
    expect(normalizeError({ code: "ERR_CODE", message: "   ", detail: "  \t  " })).toEqual({
      code: "ERR_CODE",
      message: "Unexpected error occurred.",
      detail: null,
      recoverable: true,
    });
    expect(
      normalizeError({ code: "ERR_CODE", message: "Failed", detail: "  extra info  ", recoverable: false })
    ).toEqual({
      code: "ERR_CODE",
      message: "Failed",
      detail: "extra info",
      recoverable: false,
    });
    expect(normalizeError("   ")).toEqual({
      code: "IPC_ERROR",
      message: "Unexpected error occurred.",
      detail: null,
      recoverable: true,
    });
    expect(normalizeError(new Error("   "))).toEqual({
      code: "IPC_ERROR",
      message: "Unexpected error occurred.",
      detail: null,
      recoverable: true,
    });
  });
});

describe("ipc/client api commands", () => {
  const sampleGpu = { deviceName: "Mock GPU", deviceUuid: "<TEST_UUID>" };
  const commands: ReadonlyArray<{
    name: string;
    call: () => Promise<unknown>;
    expectedCmd: string;
    expectedArgs: Record<string, unknown>;
  }> = [
    {
      name: "detectEnvironment",
      call: () => api.detectEnvironment(),
      expectedCmd: "detect_environment",
      expectedArgs: {},
    },
    {
      name: "setManualGameDir",
      call: () => api.setManualGameDir("C:\\Games\\WRC4"),
      expectedCmd: "set_manual_game_dir",
      expectedArgs: { path: "C:\\Games\\WRC4" },
    },
    {
      name: "readConfigIni",
      call: () => api.readConfigIni(),
      expectedCmd: "read_config_ini",
      expectedArgs: {},
    },
    {
      name: "writeConfigIni",
      call: () => api.writeConfigIni(DEFAULT_WRC4_CONFIG, true),
      expectedCmd: "write_config_ini",
      expectedArgs: { config: DEFAULT_WRC4_CONFIG, isReadOnly: true },
    },
    {
      name: "probeGraphicsStatus",
      call: () => api.probeGraphicsStatus(),
      expectedCmd: "probe_graphics_status",
      expectedArgs: {},
    },
    {
      name: "setGraphicsPreferences",
      call: () => api.setGraphicsPreferences(sampleGpu, "FpsGpu"),
      expectedCmd: "set_graphics_preferences",
      expectedArgs: { selectedGpu: sampleGpu, dxvkHud: "FpsGpu" },
    },
    {
      name: "openLauncherTarget",
      call: () => api.openLauncherTarget("DxvkLog"),
      expectedCmd: "open_launcher_target",
      expectedArgs: { target: "DxvkLog" },
    },
    {
      name: "installDxvk",
      call: () => api.installDxvk("V2_7_1", DEFAULT_DXVK_SETTINGS, false),
      expectedCmd: "install_dxvk",
      expectedArgs: {
        version: "V2_7_1",
        settings: DEFAULT_DXVK_SETTINGS,
        replaceExisting: false,
      },
    },
    {
      name: "saveDxvkConfig",
      call: () => api.saveDxvkConfig(DEFAULT_DXVK_SETTINGS),
      expectedCmd: "save_dxvk_config",
      expectedArgs: { settings: DEFAULT_DXVK_SETTINGS },
    },
    {
      name: "importDgVoodoo2",
      call: () => api.importDgVoodoo2("C:\\d3d9.dll", "C:\\dgVoodoo.conf", true),
      expectedCmd: "import_dgvoodoo2",
      expectedArgs: {
        dllPath: "C:\\d3d9.dll",
        confPath: "C:\\dgVoodoo.conf",
        replaceExisting: true,
      },
    },
    {
      name: "removeD3d9Wrapper",
      call: () => api.removeD3d9Wrapper(true),
      expectedCmd: "remove_d3d9_wrapper",
      expectedArgs: { confirmUnknown: true },
    },
    {
      name: "queryFirewallStatus",
      call: () => api.queryFirewallStatus(),
      expectedCmd: "query_firewall_status",
      expectedArgs: {},
    },
    {
      name: "applyFirewallRules",
      call: () => api.applyFirewallRules(true),
      expectedCmd: "apply_firewall_rules",
      expectedArgs: { enable: true },
    },
    {
      name: "probeCpuTopology",
      call: () => api.probeCpuTopology(),
      expectedCmd: "probe_cpu_topology",
      expectedArgs: {},
    },
    {
      name: "launchWrc4",
      call: () => api.launchWrc4("SoftPCores"),
      expectedCmd: "launch_wrc4",
      expectedArgs: { affinityMode: "SoftPCores" },
    },
    {
      name: "setPostLaunchBehavior",
      call: () => api.setPostLaunchBehavior("Minimize"),
      expectedCmd: "set_post_launch_behavior",
      expectedArgs: { behavior: "Minimize" },
    },
    {
      name: "applyPostLaunchBehavior",
      call: () => api.applyPostLaunchBehavior(),
      expectedCmd: "apply_post_launch_behavior",
      expectedArgs: {},
    },
    {
      name: "listSaveSnapshots",
      call: () => api.listSaveSnapshots(),
      expectedCmd: "list_save_snapshots",
      expectedArgs: {},
    },
    {
      name: "createSaveSnapshot",
      call: () => api.createSaveSnapshot("Before rally"),
      expectedCmd: "create_save_snapshot",
      expectedArgs: { label: "Before rally" },
    },
    {
      name: "restoreSaveSnapshot",
      call: () => api.restoreSaveSnapshot("snap-1"),
      expectedCmd: "restore_save_snapshot",
      expectedArgs: { snapshotId: "snap-1" },
    },
    {
      name: "deleteSaveSnapshot",
      call: () => api.deleteSaveSnapshot("snap-2"),
      expectedCmd: "delete_save_snapshot",
      expectedArgs: { snapshotId: "snap-2" },
    },
    {
      name: "getStagingStatus",
      call: () => api.getStagingStatus(),
      expectedCmd: "get_staging_status",
      expectedArgs: {},
    },
    {
      name: "stageModFile",
      call: () => api.stageModFile("Data.mix", "C:\\mods\\Data.mix"),
      expectedCmd: "stage_mod_file",
      expectedArgs: {
        targetRelativePath: "Data.mix",
        modSourcePath: "C:\\mods\\Data.mix",
      },
    },
    {
      name: "restoreVanillaFile",
      call: () => api.restoreVanillaFile("Tracks\\finland.mix"),
      expectedCmd: "restore_vanilla_file",
      expectedArgs: { targetRelativePath: "Tracks\\finland.mix" },
    },
    {
      name: "getGameTweaksStatus",
      call: () => api.getGameTweaksStatus(),
      expectedCmd: "get_game_tweaks_status",
      expectedArgs: {},
    },
    {
      name: "applyGameTweaks",
      call: () => api.applyGameTweaks(DEFAULT_GAME_TWEAKS),
      expectedCmd: "apply_game_tweaks",
      expectedArgs: { tweaks: DEFAULT_GAME_TWEAKS },
    },
    {
      name: "resetGameTweaks",
      call: () => api.resetGameTweaks(),
      expectedCmd: "reset_game_tweaks",
      expectedArgs: {},
    },
    {
      name: "getAsiStatus",
      call: () => api.getAsiStatus(),
      expectedCmd: "get_asi_status",
      expectedArgs: {},
    },
    {
      name: "deployAsiProxy",
      call: () => api.deployAsiProxy(false),
      expectedCmd: "deploy_asi_proxy",
      expectedArgs: { replaceExisting: false },
    },
    {
      name: "setSkipStockDialog",
      call: () => api.setSkipStockDialog(true),
      expectedCmd: "set_skip_stock_dialog",
      expectedArgs: { enabled: true },
    },
    {
      name: "removeAsiProxy",
      call: () => api.removeAsiProxy(false),
      expectedCmd: "remove_asi_proxy",
      expectedArgs: { confirmUnknown: false },
    },
  ];

  it("dispatches all 31 IPC commands with exact snake_case names and camelCase args", async () => {
    expect(commands).toHaveLength(31);
    for (let i = 0; i < commands.length; i += 1) {
      const spec = commands[i];
      if (!spec) throw new Error("Missing command spec");
      const sentinel = { cmdIndex: i };
      mockInvoke.mockResolvedValueOnce(sentinel);
      const result = await spec.call();
      expect(result).toBe(sentinel);
      expect(mockInvoke).toHaveBeenLastCalledWith(spec.expectedCmd, spec.expectedArgs);
    }
    expect(mockInvoke).toHaveBeenCalledTimes(31);
  });

  it("coerces empty optional strings to null for importDgVoodoo2 and createSaveSnapshot", async () => {
    mockInvoke.mockResolvedValueOnce(undefined);
    await api.importDgVoodoo2("C:\\d3d9.dll", "", false);
    expect(mockInvoke).toHaveBeenLastCalledWith("import_dgvoodoo2", {
      dllPath: "C:\\d3d9.dll",
      confPath: null,
      replaceExisting: false,
    });

    mockInvoke.mockResolvedValueOnce(undefined);
    await api.createSaveSnapshot("");
    expect(mockInvoke).toHaveBeenLastCalledWith("create_save_snapshot", { label: null });
  });

  it("normalizes rejected invoke errors", async () => {
    mockInvoke.mockRejectedValueOnce({
      code: "GAME_RUNNING",
      message: "Close WRC4.exe first (Tab 03)",
      detail: "PID 1234",
      recoverable: false,
    });
    await expect(api.detectEnvironment()).rejects.toEqual({
      code: "GAME_RUNNING",
      message: "Close WRC4.exe first (Tab 03)",
      detail: "PID 1234",
      recoverable: false,
    });

    mockInvoke.mockRejectedValueOnce("IPC transport closed");
    await expect(api.readConfigIni()).rejects.toEqual({
      code: "IPC_ERROR",
      message: "IPC transport closed",
      detail: null,
      recoverable: true,
    });
  });

  it("narrows openDialog return values for string, string[], empty array, and null", async () => {
    mockOpen.mockResolvedValueOnce("C:\\mod.mix");
    expect(await openDialog({ multiple: false })).toBe("C:\\mod.mix");

    mockOpen.mockResolvedValueOnce(["C:\\first.mix", "C:\\second.mix"]);
    expect(await openDialog({ multiple: true })).toBe("C:\\first.mix");

    mockOpen.mockResolvedValueOnce([]);
    expect(await openDialog({ multiple: true })).toBeNull();

    mockOpen.mockResolvedValueOnce(null);
    expect(await openDialog({ directory: true })).toBeNull();
  });

  it("normalizes errors thrown by openDialog", async () => {
    mockOpen.mockRejectedValueOnce(new Error("Dialog denied"));
    await expect(openDialog({})).rejects.toEqual({
      code: "IPC_ERROR",
      message: "Dialog denied",
      detail: null,
      recoverable: true,
    });
  });
});

describe("handleStagingError", () => {
  it("reports warning notice when error code is GAME_RUNNING and renders it into stagingNoticeSlot", () => {
    mountIndexHtml();
    const dom = getDom();
    handleStagingError(
      {
        code: "GAME_RUNNING",
        message: "Cannot modify files while wrc4.exe is running.",
        detail: "PID 99",
        recoverable: true,
      },
      "Staging mod"
    );
    expect(state.notices.staging).toEqual({
      tone: "warn",
      title: "WRC4.exe is running",
      text: "Close WRC4.exe before staging or restoring .MIX files.",
      detail: "PID 99",
    });

    renderStagingView();
    expect(dom.stagingNoticeSlot.children.length).toBeGreaterThan(0);
    expect(dom.stagingNoticeSlot.querySelector(".banner")?.className).toContain("banner-warn");
    expect(dom.stagingNoticeSlot.querySelector(".banner-title")?.textContent).toBe(
      "WRC4.exe is running"
    );
    expect(dom.stagingNoticeSlot.querySelector(".banner-detail")?.textContent).toBe("PID 99");
  });

  it("reports error notice when error code is STAGING_CONFLICT and renders it into stagingNoticeSlot", () => {
    mountIndexHtml();
    const dom = getDom();
    handleStagingError(
      {
        code: "STAGING_CONFLICT",
        message: "Manifest lock held while WRC4.exe check was bypassed.",
        detail: null,
        recoverable: true,
      },
      "Staging mod"
    );
    expect(state.notices.staging).toEqual({
      tone: "err",
      title: "Staging mod failed (STAGING_CONFLICT)",
      text: "Manifest lock held while WRC4.exe check was bypassed.",
      detail: null,
    });

    renderStagingView();
    expect(dom.stagingNoticeSlot.children.length).toBeGreaterThan(0);
    expect(dom.stagingNoticeSlot.querySelector(".banner")?.className).toContain("banner-err");
    expect(dom.stagingNoticeSlot.querySelector(".banner-title")?.textContent).toBe(
      "Staging mod failed (STAGING_CONFLICT)"
    );
    expect(dom.stagingNoticeSlot.querySelector(".banner-text")?.textContent).toBe(
      "Manifest lock held while WRC4.exe check was bypassed."
    );
    expect(dom.stagingNoticeSlot.querySelector(".banner-detail")).toBeNull();
  });

  it("maps STAGING_VANILLA_MISMATCH and MIX_PATCH_FAILED to targeted error notices in stagingNoticeSlot", () => {
    mountIndexHtml();
    const dom = getDom();
    handleStagingError(
      {
        code: "STAGING_VANILLA_MISMATCH",
        message: "Expected vanilla hash mismatch",
        detail: "sha mismatch",
        recoverable: true,
      },
      "Staging mod"
    );
    expect(state.notices.staging?.tone).toBe("err");
    expect(state.notices.staging?.title).toBe("Vanilla file checksum mismatch");
    expect(state.notices.staging?.detail).toBe("sha mismatch");

    renderStagingView();
    expect(dom.stagingNoticeSlot.children.length).toBeGreaterThan(0);
    expect(dom.stagingNoticeSlot.querySelector(".banner-title")?.textContent).toBe(
      "Vanilla file checksum mismatch"
    );
    expect(dom.stagingNoticeSlot.querySelector(".banner-detail")?.textContent).toBe("sha mismatch");

    handleStagingError(
      {
        code: "MIX_PATCH_FAILED",
        message: "Unsupported BML layout",
        detail: null,
        recoverable: true,
      },
      "Staging mod"
    );
    expect(state.notices.staging?.tone).toBe("err");
    expect(state.notices.staging?.title).toBe(
      "External Data.mix incompatible with active tweaks"
    );
    expect(state.notices.staging?.detail).toBe("Unsupported BML layout");

    renderStagingView();
    expect(dom.stagingNoticeSlot.children.length).toBeGreaterThan(0);
    expect(dom.stagingNoticeSlot.querySelector(".banner-title")?.textContent).toBe(
      "External Data.mix incompatible with active tweaks"
    );
    expect(dom.stagingNoticeSlot.querySelector(".banner-detail")?.textContent).toBe(
      "Unsupported BML layout"
    );
  });
});
