import { describe, expect, it } from "vitest";
import indexHtml from "../../index.html?raw";
import { DEFAULT_DXVK_SETTINGS } from "../core/constants.ts";
import { cacheDom, getDom } from "../dom/cache.ts";
import { openConfirmDialog, setSelectValueWithFallback } from "../dom/helpers.ts";
import { handleDiscardConfig, renderConfigView } from "../features/config.ts";
import { renderStagingView } from "../features/mods.ts";
import { renderPlayView } from "../features/play.ts";
import { renderSystemView } from "../features/system.ts";
import { state } from "../state/store.ts";
import { renderLaunchDock, switchView } from "../views/shell.ts";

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
