import { beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(),
}));

vi.mock("@tauri-apps/plugin-dialog", () => ({
  open: vi.fn(),
}));

import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import indexHtml from "../../index.html?raw";
import { bindEvents, handleBrowseGameDir, initializeApp } from "../app/bootstrap.ts";
import { DEFAULT_WRC4_CONFIG } from "../core/constants.ts";
import { cacheDom, getDom } from "../dom/cache.ts";
import { handleSaveConfig, syncConfigFormFromDraft } from "../features/config.ts";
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

const SAMPLE_ENV = {
  gameDir: "C:\\Games\\WRC4",
  gameDirSource: "Manual" as const,
  configPath: "C:\\Config.ini",
  configExists: true,
  configIsReadOnly: false,
  steamRunning: true,
  steamCloudActive: false,
  steamCloudWarning: null,
  postLaunchBehavior: "KeepOpen" as const,
};

beforeEach(() => {
  mockInvoke.mockReset();
  mockOpen.mockReset();
  mountIndexHtml();
});

describe("bootstrap concurrency and recovery", () => {
  it("clears state.busy.init in finally even if post-detect work throws synchronously", async () => {
    const throwingEnv = Object.defineProperty({ ...SAMPLE_ENV }, "postLaunchBehavior", {
      get() {
        throw new Error("Unexpected synchronous failure");
      },
    });
    mockInvoke.mockResolvedValueOnce(throwingEnv);

    await expect(initializeApp()).rejects.toThrow("Unexpected synchronous failure");
    expect(state.busy.init).toBe(false);
  });

  it("recovers Config.ini on handleBrowseGameDir even after prior CONFIG_PARSE_FAILED", async () => {
    state.env = { ...SAMPLE_ENV };
    state.cpu = {
      isHybrid: false,
      logicalCount: 8,
      pCoreCount: 4,
      eCoreCount: 0,
      defaultMode: "None",
      hardCapSupported: false,
    };
    state.config = null;
    state.errors.config = {
      code: "CONFIG_PARSE_FAILED",
      message: "Corrupt Config.ini",
      detail: null,
      recoverable: true,
    };

    mockOpen.mockResolvedValueOnce("D:\\Games\\WRC4");
    mockInvoke.mockImplementation((cmd: string) => {
      if (cmd === "set_manual_game_dir") {
        return Promise.resolve({ ...SAMPLE_ENV, gameDir: "D:\\Games\\WRC4" });
      }
      if (cmd === "read_config_ini") {
        return Promise.resolve({ ...DEFAULT_WRC4_CONFIG, width: 1920, height: 1080 });
      }
      return Promise.reject({ code: "NOT_NEEDED", message: "skip", detail: null, recoverable: true });
    });

    await handleBrowseGameDir();

    expect(mockInvoke).toHaveBeenCalledWith("read_config_ini", {});
    expect(state.config).toEqual({ ...DEFAULT_WRC4_CONFIG, width: 1920, height: 1080 });
    expect(state.errors.config).toBeNull();
  });

  it("ignores affinity radio change events while any operation is busy", () => {
    bindEvents();
    const dom = getDom();
    const softRadio = dom.affinityRadios.find((r) => r.value === "SoftPCores");
    if (!softRadio) throw new Error("Missing SoftPCores radio");

    state.affinityMode = "Default";
    state.affinityUserSelected = false;
    state.busy.launch = true;

    softRadio.checked = true;
    softRadio.dispatchEvent(new Event("change"));

    expect(state.affinityMode).toBe("Default");
    expect(state.affinityUserSelected).toBe(false);
  });
});

describe("handleSaveConfig snapshot isolation", () => {
  it("commits the snapshotted config even if state.configDraft mutates mid-flight", async () => {
    state.env = { ...SAMPLE_ENV };
    state.configDraft = { ...DEFAULT_WRC4_CONFIG, width: 1920, height: 1080 };
    syncConfigFormFromDraft();

    let resolveWrite: ((value: unknown) => void) | undefined;
    mockInvoke.mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          resolveWrite = resolve;
        })
    );

    const savePromise = handleSaveConfig();
    state.configDraft.width = 640;

    resolveWrite?.({
      isReadOnly: false,
      backupCreated: false,
      baselineBackupCreated: false,
      readOnlyWarning: null,
      steamCloudWarning: null,
    });
    await savePromise;

    expect(state.config?.width).toBe(1920);
    expect(state.busy.configSave).toBe(false);
  });
});
