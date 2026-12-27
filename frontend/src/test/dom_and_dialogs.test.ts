import { describe, expect, it } from "vitest";
import indexHtml from "../../index.html?raw";
import { bindEvents, renderAll } from "../app/bootstrap.ts";
import { DEFAULT_DXVK_SETTINGS } from "../core/constants.ts";
import { formatAffinityMode } from "../core/format.ts";
import { cacheDom, getDom } from "../dom/cache.ts";
import {
  isElementFocusable,
  openAncestorDetails,
  openConfirmDialog,
  setSelectValueWithFallback,
} from "../dom/helpers.ts";
import { handleDiscardConfig, renderConfigView } from "../features/config.ts";
import { renderGraphicsView } from "../features/graphics.ts";
import { renderStagingView } from "../features/mods.ts";
import { renderPlayView } from "../features/play.ts";
import { renderSystemView } from "../features/system.ts";
import { state, subscribe } from "../state/store.ts";
import { navigateToVideoSection, renderHeader, renderLaunchDock, switchView } from "../views/shell.ts";

function mountIndexHtml(): void {
  const parsed = new DOMParser().parseFromString(indexHtml, "text/html");
  const nodes = Array.from(parsed.body.childNodes)
    .filter((node) => !(node instanceof Element && node.tagName.toLowerCase() === "script"))
    .map((node) => document.importNode(node, true));
  document.body.replaceChildren(...nodes);
  cacheDom();
}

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

describe("cacheDom and switchView", () => {
  it("caches every required DOM element from real frontend/index.html", () => {
    mountIndexHtml();
    const dom = getDom();
    expect(dom.navButtons).toHaveLength(5);
    expect(dom.viewPanels).toHaveLength(5);
    expect(dom.confirmDialog.tagName.toLowerCase()).toBe("dialog");
  });

  it("updates aria-current, panel hidden state, header actions, and title focus on switchView", () => {
    mountIndexHtml();
    const dom = getDom();

    switchView("video", { focusView: true });
    expect(dom.viewTitle.textContent).toBe("Video & Audio");
    expect(document.activeElement).toBe(dom.viewTitle);

    for (const btn of dom.navButtons) {
      expect(btn.getAttribute("aria-current")).toBe(btn.dataset.nav === "video" ? "page" : null);
    }
    for (const panel of dom.viewPanels) {
      expect(panel.hidden).toBe(panel.dataset.view !== "video");
    }
    expect(dom.btnHeaderOpenGame.hidden).toBe(true);
    expect(dom.btnHeaderOpenConfig.hidden).toBe(false);
    expect(dom.btnHeaderOpenDxvkLog.hidden).toBe(false);

    switchView("mods", { focusView: true });
    expect(dom.viewTitle.textContent).toBe("Mods");
    expect(dom.btnHeaderOpenConfig.hidden).toBe(true);
    expect(dom.btnHeaderOpenDxvkLog.hidden).toBe(true);
  });

  it("toggles #btn-topbar-launch-wrc4 visibility strictly outside the Play view", () => {
    mountIndexHtml();
    const dom = getDom();

    expect(dom.btnTopbarLaunchWrc4.hasAttribute("data-header-view")).toBe(false);

    switchView("play");
    expect(dom.btnTopbarLaunchWrc4.hidden).toBe(true);

    for (const view of ["video", "mods", "tweaks", "system"] as const) {
      switchView(view);
      expect(dom.btnTopbarLaunchWrc4.hidden, view).toBe(false);
    }

    switchView("play");
    expect(dom.btnTopbarLaunchWrc4.hidden).toBe(true);
  });

  it("keeps #launch-feedback-slot outside hidden ancestors across all 5 views", () => {
    mountIndexHtml();
    const dom = getDom();

    for (const view of ["play", "video", "mods", "tweaks", "system"] as const) {
      switchView(view);
      expect(dom.launchFeedbackSlot.hidden, view).toBe(false);
      expect(dom.launchFeedbackSlot.closest("[hidden]"), view).toBeNull();
    }
  });
});

describe("openAncestorDetails and isElementFocusable", () => {
  it("opens nested closed <details> elements before focus checks while keeping direct <summary> focusable", () => {
    document.body.replaceChildren();
    const outer = document.createElement("details");
    const outerSummary = document.createElement("summary");
    outerSummary.textContent = "Outer";
    const inner = document.createElement("details");
    const innerSummary = document.createElement("summary");
    innerSummary.textContent = "Inner";
    const targetBtn = document.createElement("button");
    targetBtn.type = "button";
    targetBtn.textContent = "Target";

    inner.append(innerSummary, targetBtn);
    outer.append(outerSummary, inner);
    document.body.appendChild(outer);

    expect(isElementFocusable(outerSummary)).toBe(true);
    expect(isElementFocusable(innerSummary)).toBe(false);
    expect(isElementFocusable(targetBtn)).toBe(false);

    outer.open = true;
    expect(isElementFocusable(innerSummary)).toBe(true);
    expect(isElementFocusable(targetBtn)).toBe(false);

    outer.open = false;
    inner.open = false;
    openAncestorDetails(targetBtn);
    expect(outer.open).toBe(true);
    expect(inner.open).toBe(true);
    expect(isElementFocusable(targetBtn)).toBe(true);
    targetBtn.focus();
    expect(document.activeElement).toBe(targetBtn);
  });
});

describe("openConfirmDialog", () => {
  it("resolves true on confirm and closes the dialog", async () => {
    mountIndexHtml();
    const dom = getDom();
    stubDialogMethods(dom.confirmDialog);

    const pending = openConfirmDialog({
      title: "Proceed?",
      description: "Test confirm",
      bullets: ["Bullet one"],
      confirmLabel: "Go",
      danger: true,
    });
    expect(dom.confirmDialog.open).toBe(true);
    expect(dom.dialogBullets.hidden).toBe(false);
    expect(dom.confirmDialog.getAttribute("aria-describedby")).toBe("dialog-desc dialog-bullets");
    expect(dom.dialogConfirmBtn.classList.contains("btn-danger")).toBe(true);

    dom.dialogConfirmBtn.click();
    expect(await pending).toBe(true);
    expect(dom.confirmDialog.open).toBe(false);

    const noBullets = openConfirmDialog({
      title: "Simple confirm",
      description: "No bullets here",
    });
    expect(dom.confirmDialog.getAttribute("aria-describedby")).toBe("dialog-desc");
    dom.dialogCancelBtn.click();
    expect(await noBullets).toBe(false);
  });

  it("resolves false on cancel button and Escape cancel event, restoring focus to trigger", async () => {
    mountIndexHtml();
    const dom = getDom();
    stubDialogMethods(dom.confirmDialog);
    dom.btnRefreshAll.focus();

    const cancelPending = openConfirmDialog({
      title: "Cancel test",
      returnFocusTo: dom.btnRefreshAll,
    });
    dom.dialogCancelBtn.click();
    expect(await cancelPending).toBe(false);
    expect(dom.confirmDialog.open).toBe(false);
    expect(document.activeElement).toBe(dom.btnRefreshAll);

    const escPending = openConfirmDialog({
      title: "Escape test",
      returnFocusTo: dom.btnRefreshAll,
    });
    const cancelEvent = new Event("cancel", { cancelable: true });
    dom.confirmDialog.dispatchEvent(cancelEvent);
    expect(cancelEvent.defaultPrevented).toBe(true);
    expect(await escPending).toBe(false);
    expect(dom.confirmDialog.open).toBe(false);
    expect(document.activeElement).toBe(dom.btnRefreshAll);
  });

  it("closes on backdrop click only when pointerdown started on dialog itself", async () => {
    mountIndexHtml();
    const dom = getDom();
    stubDialogMethods(dom.confirmDialog);

    const pending = openConfirmDialog({
      title: "Backdrop test",
      returnFocusTo: dom.btnRefreshAll,
    });

    // Click without matching pointerdown on dialog should stay open.
    dom.confirmDialog.dispatchEvent(new MouseEvent("click", { bubbles: true }));
    expect(dom.confirmDialog.open).toBe(true);

    // Pointerdown on inner surface + click on dialog should stay open.
    dom.dialogTitle.dispatchEvent(new Event("pointerdown", { bubbles: true }));
    dom.confirmDialog.dispatchEvent(new MouseEvent("click", { bubbles: true }));
    expect(dom.confirmDialog.open).toBe(true);

    // Matching pointerdown + click on dialog itself closes and resolves false.
    dom.confirmDialog.dispatchEvent(new Event("pointerdown", { bubbles: true }));
    dom.confirmDialog.dispatchEvent(new MouseEvent("click", { bubbles: true }));
    expect(await pending).toBe(false);
    expect(dom.confirmDialog.open).toBe(false);
    expect(document.activeElement).toBe(dom.btnRefreshAll);
  });
});

describe("renderStagingView inline restore confirm", () => {
  it("transfers focus to Cancel on Restore Vanilla click and back to Restore Vanilla on Cancel", () => {
    mountIndexHtml();
    switchView("mods");
    const dom = getDom();
    state.env = {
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
    state.staging = {
      stagingDir: "C:\\staging",
      backupDir: "C:\\backups",
      allowlistedTargets: ["Cars.mix"],
      entries: [
        {
          relativePath: "Cars.mix",
          deployMode: "Hardlink",
          vanillaSha256: "11111111111111111111111111111111",
          deployedSha256: "22222222222222222222222222222222",
          backupRelPath: "Cars.mix",
        },
      ],
    };

    renderStagingView();
    const restoreBtn = dom.stagingTbody.querySelector<HTMLButtonElement>(
      'button[aria-label="Restore Vanilla Cars.mix"]'
    );
    expect(restoreBtn).not.toBeNull();
    restoreBtn?.click();

    const confirmBtn = dom.stagingTbody.querySelector<HTMLButtonElement>(
      'button[aria-label="Confirm restore vanilla Cars.mix"]'
    );
    const cancelBtn = dom.stagingTbody.querySelector<HTMLButtonElement>(
      'button[aria-label="Cancel restore for Cars.mix"]'
    );
    expect(confirmBtn).not.toBeNull();
    expect(cancelBtn).not.toBeNull();
    expect(document.activeElement).toBe(cancelBtn);

    cancelBtn?.click();
    const restoredTrigger = dom.stagingTbody.querySelector<HTMLButtonElement>(
      'button[aria-label="Restore Vanilla Cars.mix"]'
    );
    expect(restoredTrigger).not.toBeNull();
    expect(document.activeElement).toBe(restoredTrigger);
  });
});

describe("setSelectValueWithFallback", () => {
  it("inserts and replaces custom options cleanly without duplicating", () => {
    const select = document.createElement("select");
    const opt60 = document.createElement("option");
    opt60.value = "60";
    opt60.textContent = "60 Hz";
    select.appendChild(opt60);
    document.body.appendChild(select);

    setSelectValueWithFallback(select, 100, (v) => `${v} Hz (Custom)`);
    expect(select.value).toBe("100");
    expect(select.querySelectorAll('option[data-custom="true"]')).toHaveLength(1);
    expect(select.selectedOptions[0]?.textContent).toBe("100 Hz (Custom)");

    setSelectValueWithFallback(select, 165, (v) => `${v} Hz (Custom)`);
    expect(select.value).toBe("165");
    expect(select.querySelectorAll('option[data-custom="true"]')).toHaveLength(1);

    setSelectValueWithFallback(select, 60);
    expect(select.value).toBe("60");
    expect(select.querySelectorAll('option[data-custom="true"]')).toHaveLength(0);
  });
});

describe("renderSystemView CPU affinity gating", () => {
  function getAffinityRadio(value: string): HTMLInputElement {
    const radio = getDom().affinityRadios.find((r) => r.value === value);
    if (!radio) throw new Error(`Missing affinity radio: ${value}`);
    return radio;
  }

  it("disables SoftPCores and HardPCoresCap on uniform CPU", () => {
    mountIndexHtml();
    state.cpu = {
      isHybrid: false,
      logicalCount: 16,
      pCoreCount: 8,
      eCoreCount: 0,
      defaultMode: "None",
      hardCapSupported: false,
    };
    renderSystemView();

    expect(getAffinityRadio("Default").disabled).toBe(false);
    expect(getAffinityRadio("SoftPCores").disabled).toBe(true);
    expect(getAffinityRadio("HardPCoresCap").disabled).toBe(true);
  });

  it("disables only HardPCoresCap when hybrid CPU has hardCapSupported === false", () => {
    mountIndexHtml();
    state.cpu = {
      isHybrid: true,
      logicalCount: 80,
      pCoreCount: 16,
      eCoreCount: 32,
      defaultMode: "SoftCpuSets",
      hardCapSupported: false,
    };
    renderSystemView();

    expect(getAffinityRadio("Default").disabled).toBe(false);
    expect(getAffinityRadio("SoftPCores").disabled).toBe(false);
    expect(getAffinityRadio("HardPCoresCap").disabled).toBe(true);
  });

  it("enables all affinity modes when hybrid CPU supports hard cap", () => {
    mountIndexHtml();
    state.cpu = {
      isHybrid: true,
      logicalCount: 24,
      pCoreCount: 8,
      eCoreCount: 8,
      defaultMode: "SoftCpuSets",
      hardCapSupported: true,
    };
    renderSystemView();

    expect(getAffinityRadio("Default").disabled).toBe(false);
    expect(getAffinityRadio("SoftPCores").disabled).toBe(false);
    expect(getAffinityRadio("HardPCoresCap").disabled).toBe(false);
  });

  it("disables all affinity radios while any operation is busy", () => {
    mountIndexHtml();
    state.cpu = {
      isHybrid: true,
      logicalCount: 24,
      pCoreCount: 8,
      eCoreCount: 8,
      defaultMode: "SoftCpuSets",
      hardCapSupported: true,
    };
    state.busy.launch = true;
    renderSystemView();

    expect(getAffinityRadio("Default").disabled).toBe(true);
    expect(getAffinityRadio("SoftPCores").disabled).toBe(true);
    expect(getAffinityRadio("HardPCoresCap").disabled).toBe(true);
  });
});

describe("WCAG 4.1.3 live regions and Play strip button types", () => {
  it("keeps #launch-feedback-slot persistently in the accessibility tree without hidden", () => {
    mountIndexHtml();
    const dom = getDom();
    expect(dom.launchFeedbackSlot.hidden).toBe(false);

    renderLaunchDock();
    expect(dom.launchFeedbackSlot.hidden).toBe(false);
    expect(dom.launchFeedbackSlot.childNodes).toHaveLength(0);

    state.notices.launch = { code: "STEAM_NOT_RUNNING", text: "Start Steam." };
    renderLaunchDock();
    expect(dom.launchFeedbackSlot.hidden).toBe(false);
    expect(dom.launchFeedbackSlot.textContent).toContain("Start Steam.");

    state.notices.launch = null;
    state.launchResult = null;
    renderLaunchDock();
    expect(dom.launchFeedbackSlot.hidden).toBe(false);
    expect(dom.launchFeedbackSlot.childNodes).toHaveLength(0);
    expect(dom.launchFeedbackSlot.className).toBe("launch-feedback");
  });

  it("sets explicit type=button on Play renderer strip action buttons", () => {
    mountIndexHtml();
    const dom = getDom();
    state.env = {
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

    const baseGraphics = {
      activeWrapper: "None" as const,
      vulkanStatus: "VulkanUnavailable" as const,
      vulkanApiVersion: null,
      gpuName: "Old GPU",
      recommendedDxvk: null,
      steamOverlayWarning: false,
      dxvkConfig: structuredClone(DEFAULT_DXVK_SETTINGS),
      gpus: [],
      selectedGpu: null,
      dxvkHud: "Off" as const,
    };
    state.graphics = baseGraphics;
    renderPlayView();
    const unavailableBtn = dom.playRendererStrip.querySelector<HTMLButtonElement>("button");
    expect(unavailableBtn?.getAttribute("type")).toBe("button");

    state.graphics = {
      ...baseGraphics,
      activeWrapper: "UnknownExternalD3d9",
      vulkanStatus: "Available",
      vulkanApiVersion: "1.3.280",
      recommendedDxvk: "V2_7_1",
    };
    renderPlayView();
    const unknownBtn = dom.playRendererStrip.querySelector<HTMLButtonElement>("button");
    expect(unknownBtn?.getAttribute("type")).toBe("button");
  });
});

describe("renderConfigView and handleDiscardConfig busy guards", () => {
  it("disables all 15 Config.ini form inputs when any operation is busy", () => {
    mountIndexHtml();
    const dom = getDom();
    const inputs = [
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
    ];

    state.busy.configSave = true;
    renderConfigView();
    expect(inputs.every((input) => input.disabled)).toBe(true);

    state.busy.configSave = false;
    renderConfigView();
    expect(inputs.every((input) => !input.disabled)).toBe(true);
  });

  it("ignores handleDiscardConfig while busy", () => {
    mountIndexHtml();
    state.configDraft.width = 2560;
    state.busy.configSave = true;
    handleDiscardConfig();
    expect(state.configDraft.width).toBe(2560);
  });
});

describe("Play CPU Affinity row and System deep-link targets", () => {
  it("formats affinity modes and renders all 5 Play CPU Affinity states including live radio updates", () => {
    expect(formatAffinityMode("SoftPCores")).toBe("Soft P-core");
    expect(formatAffinityMode("HardPCoresCap")).toBe("Hard P-core cap");
    expect(formatAffinityMode("Default")).toBe("Windows default");

    mountIndexHtml();
    const dom = getDom();

    state.errors.env = { code: "ENV_FAIL", message: "boom", detail: null, recoverable: true };
    state.cpu = null;
    state.cpuError = null;
    renderPlayView();
    expect(dom.playCpuAffinityText.textContent).toBe("Unavailable");

    state.errors.env = null;
    state.cpuError = { code: "CPU_FAIL", message: "probe failed", detail: null, recoverable: true };
    renderPlayView();
    expect(dom.playCpuAffinityText.textContent).toBe("Probe failed");

    state.cpuError = null;
    state.cpu = null;
    renderPlayView();
    expect(dom.playCpuAffinityText.textContent).toBe("Probing...");

    state.cpu = {
      isHybrid: false,
      logicalCount: 16,
      pCoreCount: 8,
      eCoreCount: 0,
      defaultMode: "None",
      hardCapSupported: false,
    };
    state.affinityMode = "SoftPCores";
    renderPlayView();
    expect(dom.playCpuAffinityText.textContent).toBe("Windows default");
    expect(dom.playCpuAffinityMeta.textContent).toBe("Uniform CPU topology");

    state.cpu = {
      isHybrid: true,
      logicalCount: 24,
      pCoreCount: 8,
      eCoreCount: 8,
      defaultMode: "SoftCpuSets",
      hardCapSupported: true,
    };
    state.affinityMode = "SoftPCores";
    renderPlayView();
    expect(dom.playCpuAffinityText.textContent).toBe("Soft P-core");
    expect(dom.playCpuAffinityMeta.textContent).toBe("8 P / 8 E cores");

    const unsubscribe = subscribe(renderAll);
    try {
      bindEvents();
      const hardRadio = dom.affinityRadios.find((r) => r.value === "HardPCoresCap");
      const defaultRadio = dom.affinityRadios.find((r) => r.value === "Default");
      expect(hardRadio).toBeDefined();
      expect(defaultRadio).toBeDefined();
      state.busy.configSave = false;

      if (hardRadio) {
        hardRadio.checked = true;
        hardRadio.dispatchEvent(new Event("change", { bubbles: true }));
      }
      expect(state.affinityMode).toBe("HardPCoresCap");
      expect(dom.playCpuAffinityText.textContent).toBe("Hard P-core cap");

      if (defaultRadio) {
        defaultRadio.checked = true;
        defaultRadio.dispatchEvent(new Event("change", { bubbles: true }));
      }
      expect(state.affinityMode).toBe("Default");
      expect(dom.playCpuAffinityText.textContent).toBe("Windows default");
    } finally {
      unsubscribe();
    }
  });

  it("deep-links #btn-play-open-system and #btn-play-open-affinity to tabindex=-1 System sections", () => {
    mountIndexHtml();
    const dom = getDom();
    bindEvents();

    const saveSection = document.getElementById("save-snapshots-section");
    const cpuSection = document.getElementById("system-cpu-section");
    expect(saveSection?.getAttribute("tabindex")).toBe("-1");
    expect(cpuSection?.getAttribute("tabindex")).toBe("-1");

    switchView("play");
    dom.btnPlayOpenSystem.click();
    expect(state.activeView).toBe("system");
    expect(document.activeElement).toBe(saveSection);

    switchView("play");
    dom.btnPlayOpenAffinity.click();
    expect(state.activeView).toBe("system");
    expect(document.activeElement).toBe(cpuSection);
  });
});

describe("Video & Audio sub-tabs, open-details, disambiguation, and sole primary CTA", () => {
  it("switches Video & Audio sub-tabs via click and ArrowLeft/ArrowRight/Home/End keys", () => {
    mountIndexHtml();
    const dom = getDom();
    bindEvents();
    switchView("video");

    expect(dom.videoSubtabRenderer.getAttribute("role")).toBe("tab");
    expect(dom.videoSubtabRenderer.getAttribute("aria-selected")).toBe("true");
    expect(dom.videoSubtabRenderer.getAttribute("aria-controls")).toBe("video-renderer-section");
    expect(dom.videoSubtabRenderer.tabIndex).toBe(0);
    expect(dom.videoRendererSection.hidden).toBe(false);

    expect(dom.videoSubtabConfig.getAttribute("role")).toBe("tab");
    expect(dom.videoSubtabConfig.getAttribute("aria-selected")).toBe("false");
    expect(dom.videoSubtabConfig.getAttribute("aria-controls")).toBe("video-config-section");
    expect(dom.videoSubtabConfig.tabIndex).toBe(-1);
    expect(dom.videoConfigSection.hidden).toBe(true);

    dom.videoSubtabConfig.click();
    expect(dom.videoSubtabConfig.getAttribute("aria-selected")).toBe("true");
    expect(dom.videoSubtabConfig.tabIndex).toBe(0);
    expect(dom.videoSubtabRenderer.getAttribute("aria-selected")).toBe("false");
    expect(dom.videoSubtabRenderer.tabIndex).toBe(-1);
    expect(dom.videoConfigSection.hidden).toBe(false);
    expect(dom.videoRendererSection.hidden).toBe(true);

    dom.videoSubtabConfig.dispatchEvent(
      new KeyboardEvent("keydown", { key: "ArrowLeft", bubbles: true, cancelable: true })
    );
    expect(dom.videoSubtabRenderer.getAttribute("aria-selected")).toBe("true");
    expect(document.activeElement).toBe(dom.videoSubtabRenderer);
    expect(dom.videoRendererSection.hidden).toBe(false);
    expect(dom.videoConfigSection.hidden).toBe(true);

    dom.videoSubtabRenderer.dispatchEvent(
      new KeyboardEvent("keydown", { key: "ArrowRight", bubbles: true, cancelable: true })
    );
    expect(dom.videoSubtabConfig.getAttribute("aria-selected")).toBe("true");
    expect(document.activeElement).toBe(dom.videoSubtabConfig);

    dom.videoSubtabConfig.dispatchEvent(
      new KeyboardEvent("keydown", { key: "Home", bubbles: true, cancelable: true })
    );
    expect(dom.videoSubtabRenderer.getAttribute("aria-selected")).toBe("true");
    expect(document.activeElement).toBe(dom.videoSubtabRenderer);

    dom.videoSubtabRenderer.dispatchEvent(
      new KeyboardEvent("keydown", { key: "End", bubbles: true, cancelable: true })
    );
    expect(dom.videoSubtabConfig.getAttribute("aria-selected")).toBe("true");
    expect(document.activeElement).toBe(dom.videoSubtabConfig);
  });

  it("activates matching sub-tab and auto-opens dgVoodoo2 <details> in navigateToVideoSection", () => {
    mountIndexHtml();
    const dom = getDom();

    const dgDetails = dom.btnPickDgVoodooDll.closest("details");
    expect(dgDetails).not.toBeNull();
    expect(dgDetails?.classList.contains("open-details")).toBe(true);
    expect(dgDetails?.open).toBe(false);

    // Summary badges/actions remain visible outside closed <details>
    expect(dom.gfxVulkanBadge.closest("details")).toBeNull();
    expect(dom.gfxActiveWrapper.closest("details")).toBeNull();
    expect(dom.btnRemoveWrapper.closest("details")).toBeNull();

    navigateToVideoSection("video-config-section");
    expect(state.activeView).toBe("video");
    expect(dom.videoSubtabConfig.getAttribute("aria-selected")).toBe("true");
    expect(dom.videoConfigSection.hidden).toBe(false);
    expect(dom.videoRendererSection.hidden).toBe(true);
    expect(document.activeElement).toBe(dom.videoConfigSection);

    navigateToVideoSection("video-renderer-section", { focusEl: dom.btnPickDgVoodooDll });
    expect(dom.videoSubtabRenderer.getAttribute("aria-selected")).toBe("true");
    expect(dom.videoRendererSection.hidden).toBe(false);
    expect(dom.videoConfigSection.hidden).toBe(true);
    expect(dgDetails?.open).toBe(true);
    expect(document.activeElement).toBe(dom.btnPickDgVoodooDll);

    // switchView with sectionId also activates matching sub-tab
    switchView("video", { focusView: true, sectionId: "video-config-section" });
    expect(dom.videoSubtabConfig.getAttribute("aria-selected")).toBe("true");
    expect(dom.videoConfigSection.hidden).toBe(false);
    expect(document.activeElement).toBe(dom.videoConfigSection);
  });

  it("updates Config.ini disambiguation copy and docks Save Config.ini with form association", () => {
    mountIndexHtml();
    const dom = getDom();

    const msaaZero = dom.cfgMultisample.querySelector<HTMLOptionElement>('option[value="0"]');
    expect(msaaZero?.textContent).toBe("Off (0 — Recommended for DXVK)");
    expect(dom.cfgVSync.getAttribute("aria-describedby")).toBe("cfg-vsync-hint");
    expect(dom.dxvkPresentInterval.getAttribute("aria-describedby")).toBe(
      "dxvk-present-interval-hint"
    );
    expect(dom.btnSaveConfig.getAttribute("form")).toBe("config-form");
    expect(dom.btnSaveConfig.closest("footer.docked-footer")).not.toBeNull();
    expect(dom.btnResetConfig.closest("footer.docked-footer")).not.toBeNull();
  });

  it("swaps sole white primary CTA between #btn-install-dxvk and #btn-save-dxvk-conf", () => {
    mountIndexHtml();
    const dom = getDom();
    state.env = {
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

    const baseGraphics = {
      vulkanStatus: "Available" as const,
      vulkanApiVersion: "1.3.280",
      gpuName: "Test GPU",
      recommendedDxvk: "V2_7_1" as const,
      steamOverlayWarning: false,
      dxvkConfig: structuredClone(DEFAULT_DXVK_SETTINGS),
      gpus: [],
      selectedGpu: null,
      dxvkHud: "Off" as const,
    };

    state.graphics = { ...baseGraphics, activeWrapper: "None" };
    renderGraphicsView();
    expect(dom.btnInstallDxvk.classList.contains("btn-primary")).toBe(true);
    expect(dom.btnInstallDxvk.classList.contains("btn-secondary")).toBe(false);
    expect(dom.btnSaveDxvkConf.classList.contains("btn-secondary")).toBe(true);
    expect(dom.btnSaveDxvkConf.classList.contains("btn-primary")).toBe(false);

    state.graphics = { ...baseGraphics, activeWrapper: { Dxvk: { version: "V2_7_1" } } };
    renderGraphicsView();
    expect(dom.btnInstallDxvk.classList.contains("btn-secondary")).toBe(true);
    expect(dom.btnInstallDxvk.classList.contains("btn-primary")).toBe(false);
    expect(dom.btnSaveDxvkConf.classList.contains("btn-primary")).toBe(true);
    expect(dom.btnSaveDxvkConf.classList.contains("btn-secondary")).toBe(false);
  });
});

describe("System sub-tabs, Mods/Tweaks Open Canvas structure, and docked Tweaks footer", () => {
  it("switches System sub-tabs via click and ArrowLeft/ArrowRight/Home/End keys", () => {
    mountIndexHtml();
    const dom = getDom();
    bindEvents();
    switchView("system");

    expect(dom.systemSubtabEnv.getAttribute("role")).toBe("tab");
    expect(dom.systemSubtabEnv.getAttribute("aria-selected")).toBe("true");
    expect(dom.systemSubtabEnv.getAttribute("aria-controls")).toBe("system-env-panel");
    expect(dom.systemSubtabEnv.tabIndex).toBe(0);
    expect(dom.systemEnvPanel.hidden).toBe(false);

    expect(dom.systemSubtabSaves.getAttribute("role")).toBe("tab");
    expect(dom.systemSubtabSaves.getAttribute("aria-selected")).toBe("false");
    expect(dom.systemSubtabSaves.getAttribute("aria-controls")).toBe("save-snapshots-section");
    expect(dom.systemSubtabSaves.tabIndex).toBe(-1);
    expect(dom.saveSnapshotsSection.hidden).toBe(true);

    dom.systemSubtabSaves.click();
    expect(dom.systemSubtabSaves.getAttribute("aria-selected")).toBe("true");
    expect(dom.systemSubtabSaves.tabIndex).toBe(0);
    expect(dom.systemSubtabEnv.getAttribute("aria-selected")).toBe("false");
    expect(dom.systemSubtabEnv.tabIndex).toBe(-1);
    expect(dom.saveSnapshotsSection.hidden).toBe(false);
    expect(dom.systemEnvPanel.hidden).toBe(true);

    dom.systemSubtabSaves.dispatchEvent(
      new KeyboardEvent("keydown", { key: "ArrowLeft", bubbles: true, cancelable: true })
    );
    expect(dom.systemSubtabEnv.getAttribute("aria-selected")).toBe("true");
    expect(document.activeElement).toBe(dom.systemSubtabEnv);
    expect(dom.systemEnvPanel.hidden).toBe(false);
    expect(dom.saveSnapshotsSection.hidden).toBe(true);

    dom.systemSubtabEnv.dispatchEvent(
      new KeyboardEvent("keydown", { key: "ArrowRight", bubbles: true, cancelable: true })
    );
    expect(dom.systemSubtabSaves.getAttribute("aria-selected")).toBe("true");
    expect(document.activeElement).toBe(dom.systemSubtabSaves);

    dom.systemSubtabSaves.dispatchEvent(
      new KeyboardEvent("keydown", { key: "Home", bubbles: true, cancelable: true })
    );
    expect(dom.systemSubtabEnv.getAttribute("aria-selected")).toBe("true");
    expect(document.activeElement).toBe(dom.systemSubtabEnv);

    dom.systemSubtabEnv.dispatchEvent(
      new KeyboardEvent("keydown", { key: "End", bubbles: true, cancelable: true })
    );
    expect(dom.systemSubtabSaves.getAttribute("aria-selected")).toBe("true");
    expect(document.activeElement).toBe(dom.systemSubtabSaves);
  });

  it("activates matching System sub-tab on switchView with sectionId before focusing", () => {
    mountIndexHtml();
    const dom = getDom();

    switchView("system", { focusView: true, sectionId: "save-snapshots-section" });
    expect(state.activeView).toBe("system");
    expect(dom.systemSubtabSaves.getAttribute("aria-selected")).toBe("true");
    expect(dom.saveSnapshotsSection.hidden).toBe(false);
    expect(dom.systemEnvPanel.hidden).toBe(true);
    expect(document.activeElement).toBe(dom.saveSnapshotsSection);

    switchView("system", { focusView: true, sectionId: "system-cpu-section" });
    expect(state.activeView).toBe("system");
    expect(dom.systemSubtabEnv.getAttribute("aria-selected")).toBe("true");
    expect(dom.systemEnvPanel.hidden).toBe(false);
    expect(dom.saveSnapshotsSection.hidden).toBe(true);
    expect(document.activeElement?.id).toBe("system-cpu-section");
  });

  it("docks Tweaks action buttons in footer.docked-footer with form association and keeps Soft P-core label unpinned", () => {
    mountIndexHtml();
    const dom = getDom();

    expect(dom.btnApplyTweaks.getAttribute("form")).toBe("tweaks-form");
    expect(dom.btnApplyTweaks.closest("footer.docked-footer")).not.toBeNull();
    expect(dom.btnDiscardTweaks.closest("footer.docked-footer")).not.toBeNull();
    expect(dom.btnResetTweaks.closest("footer.docked-footer")).not.toBeNull();

    const softRadioLabel = document.querySelector('label[for="affinity-soft"]');
    expect(softRadioLabel?.textContent).not.toContain("(Recommended)");

    const stagingPathsDetails = dom.stagingDirText.closest("details");
    expect(stagingPathsDetails?.classList.contains("open-details")).toBe(true);
    expect(stagingPathsDetails?.open).toBe(false);
    expect(dom.stagingNoticeSlot.closest("details")).toBeNull();

    const tweaksDetails = document.getElementById("tweaks-details");
    expect(tweaksDetails?.classList.contains("open-details")).toBe(true);
  });
});

describe("renderHeader", () => {
  it("hides #hero-meta-sep and #hero-summary-spec when state.errors.config is non-null and shows them when null", () => {
    mountIndexHtml();
    const dom = getDom();

    state.env = {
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
    state.errors.config = {
      code: "CONFIG_READ_FAILED",
      message: "Failed to read Config.ini",
      detail: null,
      recoverable: true,
    };

    renderHeader();
    expect(dom.heroStatusText.textContent).toBe("Ready to race");
    expect(dom.heroStatusDot.className).toBe("status-dot green");
    expect(dom.heroMetaSep.hidden).toBe(true);
    expect(dom.heroSummarySpec.hidden).toBe(true);
    expect(dom.heroSummarySpec.textContent).not.toContain("800×600");

    state.env.steamRunning = false;
    renderHeader();
    expect(dom.heroStatusText.textContent).toBe("Start Steam before playing");
    expect(dom.heroStatusDot.className).toBe("status-dot amber");
    expect(dom.heroMetaSep.hidden).toBe(true);
    expect(dom.heroSummarySpec.hidden).toBe(true);

    state.env.steamRunning = true;
    state.errors.config = null;
    state.configDraft.width = 1920;
    state.configDraft.height = 1080;
    state.configDraft.refreshRate = 144;
    state.configDraft.windowed = true;

    renderHeader();
    expect(dom.heroMetaSep.hidden).toBe(false);
    expect(dom.heroSummarySpec.hidden).toBe(false);
    expect(dom.heroSummarySpec.textContent).toBe("1920×1080 · 144 Hz · Windowed");

    state.errors.config = {
      code: "CONFIG_READ_FAILED",
      message: "Failed to re-read Config.ini",
      detail: null,
      recoverable: true,
    };
    renderHeader();
    expect(dom.heroMetaSep.hidden).toBe(true);
    expect(dom.heroSummarySpec.hidden).toBe(true);
  });
});
