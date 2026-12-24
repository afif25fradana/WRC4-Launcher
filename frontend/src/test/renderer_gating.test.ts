import { describe, expect, it } from "vitest";
import indexHtml from "../../index.html?raw";
import { DEFAULT_DXVK_SETTINGS, cloneData } from "../core/constants.ts";
import { getRendererUiState } from "../core/domain.ts";
import { cacheDom, getDom } from "../dom/cache.ts";
import { renderPlayView } from "../features/play.ts";
import { state } from "../state/store.ts";
import type { EnvironmentStatus, GraphicsStatus } from "../ipc/types.ts";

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

function makeGraphics(overrides?: Partial<GraphicsStatus>): GraphicsStatus {
  return {
    vulkanStatus: "Available",
    vulkanApiVersion: "1.4.300",
    gpuName: "Test GPU",
    recommendedDxvk: "V3_2",
    activeWrapper: "None",
    steamOverlayWarning: false,
    dxvkConfig: cloneData(DEFAULT_DXVK_SETTINGS),
    gpus: [],
    selectedGpu: null,
    dxvkHud: "Off",
    ...overrides,
  };
}

describe("getRendererUiState", () => {
  it("reports unknown and disables DXVK and FPS cap when graphics probe is null", () => {
    const rState = getRendererUiState(null, "V2_7_1");
    expect(rState.activeKind).toBe("unknown");
    expect(rState.vulkanReady).toBe(false);
    expect(rState.canInstallDxvk).toBe(false);
    expect(rState.canUseFpsCap).toBe(false);
    expect(rState.dxvkInstallDisabledReason).toBeTruthy();
  });

  it("allows both V3_2 and V2_7_1 when Vulkan is Available and recommendedDxvk is V3_2", () => {
    const gfx = makeGraphics({ recommendedDxvk: "V3_2", vulkanApiVersion: "1.4.300" });
    const v32 = getRendererUiState(gfx, "V3_2");
    const v271 = getRendererUiState(gfx, "V2_7_1");

    expect(v32.supportsV32).toBe(true);
    expect(v32.supportsV271).toBe(true);
    expect(v32.canInstallDxvk).toBe(true);
    expect(v32.dxvkInstallDisabledReason).toBeNull();
    expect(v271.canInstallDxvk).toBe(true);
    expect(v271.dxvkInstallDisabledReason).toBeNull();
  });

  it("disables V3_2 with reason and allows V2_7_1 when recommendedDxvk is V2_7_1", () => {
    const gfx = makeGraphics({ recommendedDxvk: "V2_7_1", vulkanApiVersion: "1.3.280" });
    const v32 = getRendererUiState(gfx, "V3_2");
    const v271 = getRendererUiState(gfx, "V2_7_1");

    expect(v32.supportsV32).toBe(false);
    expect(v32.supportsV271).toBe(true);
    expect(v32.canInstallDxvk).toBe(false);
    expect(v32.dxvkInstallDisabledReason).toContain("Vulkan 1.4+");
    expect(v271.canInstallDxvk).toBe(true);
    expect(v271.dxvkInstallDisabledReason).toBeNull();
  });

  it("disables DXVK and FPS cap for Vulkan < 1.3, VulkanUnavailable, and ProbeFailed", () => {
    const below13 = getRendererUiState(
      makeGraphics({
        vulkanStatus: "Available",
        vulkanApiVersion: "1.2.190",
        recommendedDxvk: null,
        activeWrapper: { Dxvk: { version: "V2_7_1" } },
      }),
      "V2_7_1"
    );
    expect(below13.vulkanReady).toBe(false);
    expect(below13.canInstallDxvk).toBe(false);
    expect(below13.canUseFpsCap).toBe(false);

    const unavailable = getRendererUiState(
      makeGraphics({
        vulkanStatus: "VulkanUnavailable",
        vulkanApiVersion: null,
        recommendedDxvk: null,
        activeWrapper: { Dxvk: { version: "V2_7_1" } },
      }),
      "V2_7_1"
    );
    expect(unavailable.vulkanReady).toBe(false);
    expect(unavailable.canInstallDxvk).toBe(false);
    expect(unavailable.canUseFpsCap).toBe(false);

    const failed = getRendererUiState(
      makeGraphics({
        vulkanStatus: "ProbeFailed",
        vulkanApiVersion: null,
        recommendedDxvk: null,
        activeWrapper: { Dxvk: { version: "V2_7_1" } },
      }),
      "V2_7_1"
    );
    expect(failed.vulkanReady).toBe(false);
    expect(failed.vulkanTone).toBe("err");
    expect(failed.canInstallDxvk).toBe(false);
    expect(failed.canUseFpsCap).toBe(false);
  });

  it("enables canUseFpsCap exclusively when DXVK is active and Vulkan is ready", () => {
    expect(
      getRendererUiState(
        makeGraphics({ activeWrapper: { Dxvk: { version: "V3_2" } } }),
        "V3_2"
      ).canUseFpsCap
    ).toBe(true);

    expect(
      getRendererUiState(makeGraphics({ activeWrapper: "None" }), "V3_2").canUseFpsCap
    ).toBe(false);
    expect(
      getRendererUiState(makeGraphics({ activeWrapper: "DgVoodoo2" }), "V3_2").canUseFpsCap
    ).toBe(false);
    expect(
      getRendererUiState(makeGraphics({ activeWrapper: "UnknownExternalD3d9" }), "V3_2")
        .canUseFpsCap
    ).toBe(false);
  });
});

describe("renderPlayView renderer intent strip and aria state", () => {
  it("expands strip and updates aria-expanded/aria-pressed across dxvk, native, and dgvoodoo", () => {
    mountIndexHtml();
    const dom = getDom();
    state.env = makeEnv();
    state.graphics = makeGraphics({ activeWrapper: "None", recommendedDxvk: "V3_2" });
    state.selectedDxvkVersion = "V3_2";

    state.playRendererIntent = null;
    renderPlayView();
    expect(dom.playRendererStrip.hidden).toBe(true);
    expect(dom.playSegNative.getAttribute("aria-pressed")).toBe("true");
    expect(dom.playSegDxvk.getAttribute("aria-pressed")).toBe("false");
    expect(dom.playSegDgVoodoo.getAttribute("aria-pressed")).toBe("false");
    expect(dom.playSegDxvk.getAttribute("aria-expanded")).toBe("false");
    expect(dom.playSegNative.getAttribute("aria-expanded")).toBe("false");
    expect(dom.playSegDgVoodoo.getAttribute("aria-expanded")).toBe("false");
    expect(dom.playFpsCap.disabled).toBe(true);

    state.playRendererIntent = "dxvk";
    renderPlayView();
    expect(dom.playRendererStrip.hidden).toBe(false);
    expect(dom.playRendererStrip.textContent).toContain("Download & Install");
    expect(dom.playSegDxvk.getAttribute("aria-expanded")).toBe("true");
    expect(dom.playSegNative.getAttribute("aria-expanded")).toBe("false");
    expect(dom.playSegDgVoodoo.getAttribute("aria-expanded")).toBe("false");

    state.playRendererIntent = "dgvoodoo";
    renderPlayView();
    expect(dom.playRendererStrip.hidden).toBe(false);
    expect(dom.playRendererStrip.textContent).toContain("Import d3d9.dll");
    expect(dom.playSegDgVoodoo.getAttribute("aria-expanded")).toBe("true");
    expect(dom.playSegDxvk.getAttribute("aria-expanded")).toBe("false");

    state.graphics = makeGraphics({ activeWrapper: { Dxvk: { version: "V3_2" } } });
    state.playRendererIntent = "native";
    renderPlayView();
    expect(dom.playRendererStrip.hidden).toBe(false);
    expect(dom.playRendererStrip.textContent).toContain("Remove wrapper");
    expect(dom.playSegDxvk.getAttribute("aria-pressed")).toBe("true");
    expect(dom.playSegNative.getAttribute("aria-pressed")).toBe("false");
    expect(dom.playSegNative.getAttribute("aria-expanded")).toBe("true");
    expect(dom.playSegDxvk.getAttribute("aria-expanded")).toBe("false");
    expect(dom.playFpsCap.disabled).toBe(false);

    state.graphics = makeGraphics({ activeWrapper: "DgVoodoo2" });
    state.playRendererIntent = "dgvoodoo";
    renderPlayView();
    expect(dom.playRendererStrip.hidden).toBe(true);
    expect(dom.playSegDgVoodoo.getAttribute("aria-pressed")).toBe("true");
    expect(dom.playSegDgVoodoo.getAttribute("aria-expanded")).toBe("false");
  });

  it("disables DXVK segment and shows amber strip when Vulkan is unavailable", () => {
    mountIndexHtml();
    const dom = getDom();
    state.env = makeEnv();
    state.graphics = makeGraphics({
      vulkanStatus: "VulkanUnavailable",
      vulkanApiVersion: null,
      recommendedDxvk: null,
      activeWrapper: "None",
    });

    renderPlayView();
    expect(dom.playSegDxvk.disabled).toBe(true);
    expect(dom.playRendererStrip.hidden).toBe(false);
    expect(dom.playRendererStrip.classList.contains("amber")).toBe(true);
    expect(dom.playFpsCap.disabled).toBe(true);
  });
});
