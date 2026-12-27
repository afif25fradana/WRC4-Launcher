import { VIEW_TITLES } from "../core/constants.ts";
import { hasAnyBusyOperation, isEnvFailed, isGameTweaksDirty } from "../core/domain.ts";
import { countActiveGameTweaks, formatActiveWrapper } from "../core/format.ts";
import { getDom } from "../dom/cache.ts";
import {
  el,
  isElementFocusable,
  openAncestorDetails,
  prefersReducedMotion,
  renderNoticeSlot,
  setButtonText,
} from "../dom/helpers.ts";
import { state } from "../state/store.ts";
import type { ViewId } from "../ipc/types.ts";

export interface ShellHandlers {
  onBrowseGameDir: () => void;
  onLaunchWrc4: () => void;
}

let shellHandlers: ShellHandlers = {
  onBrowseGameDir: () => {},
  onLaunchWrc4: () => {},
};

export function setShellHandlers(handlers: ShellHandlers): void {
  shellHandlers = handlers;
}

export function isViewId(value: string | undefined): value is ViewId {
  return (
    value === "play" ||
    value === "video" ||
    value === "mods" ||
    value === "tweaks" ||
    value === "system"
  );
}

export type VideoSubTabId = "renderer" | "config";

export function setVideoSubTab(tab: VideoSubTabId): void {
  const dom = getDom();
  const isConfig = tab === "config";

  dom.videoSubtabRenderer.setAttribute("aria-selected", isConfig ? "false" : "true");
  dom.videoSubtabRenderer.tabIndex = isConfig ? -1 : 0;

  dom.videoSubtabConfig.setAttribute("aria-selected", isConfig ? "true" : "false");
  dom.videoSubtabConfig.tabIndex = isConfig ? 0 : -1;

  dom.videoRendererSection.hidden = isConfig;
  dom.videoConfigSection.hidden = !isConfig;
}

function resolveVideoSubTab(sectionId?: string, focusEl?: HTMLElement | null): VideoSubTabId {
  const dom = getDom();
  if (sectionId === "video-config-section") {
    return "config";
  }
  if (focusEl && dom.videoConfigSection.contains(focusEl)) {
    return "config";
  }
  if (sectionId) {
    const sectionEl = document.getElementById(sectionId);
    if (sectionEl && dom.videoConfigSection.contains(sectionEl)) {
      return "config";
    }
  }
  return "renderer";
}

export type SystemSubTabId = "env" | "saves";

export function setSystemSubTab(tab: SystemSubTabId): void {
  const dom = getDom();
  const isSaves = tab === "saves";

  dom.systemSubtabEnv.setAttribute("aria-selected", isSaves ? "false" : "true");
  dom.systemSubtabEnv.tabIndex = isSaves ? -1 : 0;

  dom.systemSubtabSaves.setAttribute("aria-selected", isSaves ? "true" : "false");
  dom.systemSubtabSaves.tabIndex = isSaves ? 0 : -1;

  dom.systemEnvPanel.hidden = isSaves;
  dom.saveSnapshotsSection.hidden = !isSaves;
}

function resolveSystemSubTab(sectionId?: string): SystemSubTabId {
  const dom = getDom();
  if (sectionId === "save-snapshots-section") {
    return "saves";
  }
  if (sectionId) {
    const sectionEl = document.getElementById(sectionId);
    if (sectionEl && dom.saveSnapshotsSection.contains(sectionEl)) {
      return "saves";
    }
  }
  return "env";
}

export interface SwitchViewOptions {
  focusView?: boolean;
  sectionId?: string;
}

export function switchView(viewName: ViewId, options?: SwitchViewOptions): void {
  const dom = getDom();
  if (!Object.prototype.hasOwnProperty.call(VIEW_TITLES, viewName)) {
    return;
  }
  state.activeView = viewName;
  dom.viewTitle.textContent = VIEW_TITLES[viewName];

  for (const btn of dom.navButtons) {
    const isCurrent = btn.dataset.nav === viewName;
    if (isCurrent) {
      btn.setAttribute("aria-current", "page");
    } else {
      btn.removeAttribute("aria-current");
    }
  }

  for (const panel of dom.viewPanels) {
    panel.hidden = panel.dataset.view !== viewName;
  }

  for (const btn of dom.headerViewButtons) {
    btn.hidden = btn.dataset.headerView !== viewName;
  }

  dom.btnTopbarLaunchWrc4.hidden = viewName === "play";

  if (options && options.sectionId) {
    if (viewName === "video") {
      setVideoSubTab(resolveVideoSubTab(options.sectionId));
    } else if (viewName === "system") {
      setSystemSubTab(resolveSystemSubTab(options.sectionId));
    }
    const sectionEl = document.getElementById(options.sectionId);
    if (sectionEl) {
      openAncestorDetails(sectionEl);
      if (options.focusView) {
        sectionEl.focus({ preventScroll: true });
      }
      if (typeof sectionEl.scrollIntoView === "function") {
        sectionEl.scrollIntoView({
          behavior: prefersReducedMotion() ? "auto" : "smooth",
          block: "start",
        });
      }
      return;
    }
  }

  const activeEl = document.activeElement;
  if (
    (options && options.focusView) ||
    !activeEl ||
    activeEl === document.body ||
    activeEl.closest("[hidden]")
  ) {
    dom.viewTitle.focus();
  }
}

export interface NavigateToVideoOptions {
  focusEl?: HTMLElement | null;
  focusSection?: boolean;
}

export function navigateToVideoSection(
  sectionId?: string,
  options?: NavigateToVideoOptions
): void {
  const dom = getDom();
  const opts = options || {};
  const focusEl = opts.focusEl;
  const focusSection = opts.focusSection !== false;
  switchView("video", { focusView: false });
  setVideoSubTab(resolveVideoSubTab(sectionId, focusEl));

  if (focusEl) {
    openAncestorDetails(focusEl);
    if (isElementFocusable(focusEl)) {
      focusEl.focus({ preventScroll: true });
      if (typeof focusEl.scrollIntoView === "function") {
        focusEl.scrollIntoView({
          behavior: prefersReducedMotion() ? "auto" : "smooth",
          block: "nearest",
        });
      }
      return;
    }
  }

  const sectionEl = sectionId ? document.getElementById(sectionId) : null;
  if (sectionEl) {
    openAncestorDetails(sectionEl);
    if (focusSection) {
      sectionEl.focus({ preventScroll: true });
    }
    if (typeof sectionEl.scrollIntoView === "function") {
      sectionEl.scrollIntoView({
        behavior: prefersReducedMotion() ? "auto" : "smooth",
        block: "start",
      });
    }
  } else if (dom.viewTitle) {
    dom.viewTitle.focus();
  }
}

export function renderHeader(): void {
  const dom = getDom();
  const env = state.env;
  const hasGameDir = Boolean(env && env.gameDir);
  const envFailed = isEnvFailed(state);
  const busy = hasAnyBusyOperation(state);

  dom.btnHeaderOpenGame.disabled = !hasGameDir || busy;
  dom.btnHeaderOpenConfig.disabled = !env || busy;
  dom.btnHeaderOpenDxvkLog.disabled = !hasGameDir || busy;

  if (envFailed) {
    dom.heroStatusDot.className = "status-dot red";
    dom.heroStatusText.textContent = "Environment detection failed";
    dom.heroMetaSep.hidden = true;
    dom.heroSummarySpec.hidden = true;
    return;
  }

  if (!env) {
    dom.heroStatusDot.className = "status-dot muted";
    dom.heroStatusText.textContent = "Checking environment...";
    dom.heroMetaSep.hidden = true;
    dom.heroSummarySpec.hidden = true;
    return;
  }

  if (!hasGameDir) {
    dom.heroStatusDot.className = "status-dot amber";
    dom.heroStatusText.textContent = "Select WRC 4 folder";
    dom.heroMetaSep.hidden = true;
    dom.heroSummarySpec.hidden = true;
    return;
  }

  if (!env.steamRunning) {
    dom.heroStatusDot.className = "status-dot amber";
    dom.heroStatusText.textContent = "Start Steam before playing";
  } else {
    dom.heroStatusDot.className = "status-dot green";
    dom.heroStatusText.textContent = "Ready to race";
  }

  if (state.errors.config) {
    dom.heroMetaSep.hidden = true;
    dom.heroSummarySpec.hidden = true;
    return;
  }

  const d = state.configDraft;
  dom.heroMetaSep.hidden = false;
  dom.heroSummarySpec.hidden = false;
  dom.heroSummarySpec.textContent =
    d.width +
    "×" +
    d.height +
    " · " +
    d.refreshRate +
    " Hz · " +
    (d.windowed ? "Windowed" : "Fullscreen");
}

export function renderGlobalBanner(): void {
  const dom = getDom();
  if (state.notices.global) {
    renderNoticeSlot(dom.globalBannerSlot, state.notices.global);
    return;
  }

  if (state.env && !state.env.gameDir) {
    renderNoticeSlot(dom.globalBannerSlot, {
      tone: "warn",
      title: "WRC 4 installation folder not pinned",
      text: "Auto-detection did not find WRC 4 via Steam. Select your WRC 4 folder (containing WRC4.exe and MIXFILES.LST) to enable Video & Audio, Firewall blocking, Mods, Tweaks, and launching.",
      actionLabel: state.busy.dirPick ? "Selecting..." : "Browse folder…",
      actionDisabled: hasAnyBusyOperation(state),
      onAction: () => shellHandlers.onBrowseGameDir(),
    });
    return;
  }

  renderNoticeSlot(dom.globalBannerSlot, null);
}

export function renderNavBadges(): void {
  const dom = getDom();
  const hasGameDir = Boolean(state.env && state.env.gameDir);
  if (!hasGameDir) {
    dom.navModsCount.textContent = "0";
  } else if (!state.staging) {
    dom.navModsCount.textContent = state.errors.staging ? "Error" : "…";
  } else {
    dom.navModsCount.textContent = String(state.staging.entries.length);
  }

  const tweaksCount = state.gameTweaks ? countActiveGameTweaks(state.gameTweaks.appliedTweaks) : 0;
  dom.navTweaksCount.textContent = String(tweaksCount);

  const dirty = hasGameDir && !isEnvFailed(state) && isGameTweaksDirty(state);
  dom.navTweaksDirtyDot.hidden = !dirty;
}

export function renderLaunchDock(): void {
  const dom = getDom();
  const env = state.env;
  const hasGameDir = Boolean(env && env.gameDir);
  const envFailed = isEnvFailed(state);

  if (!env) {
    dom.railSteamDot.className = envFailed ? "status-dot red" : "status-dot muted";
    dom.railSteamStatus.textContent = envFailed ? "Unavailable" : "Checking...";
    dom.railSteamStatus.className = envFailed ? "dock-val tone-err" : "dock-val";
  } else if (env.steamRunning) {
    dom.railSteamDot.className = "status-dot green";
    dom.railSteamStatus.textContent = env.steamCloudActive ? "Running (Cloud)" : "Running";
    dom.railSteamStatus.className = "dock-val tone-ok";
  } else {
    dom.railSteamDot.className = "status-dot amber";
    dom.railSteamStatus.textContent = "Not running";
    dom.railSteamStatus.className = "dock-val tone-warn";
  }

  if (envFailed) {
    dom.railWrapperStatus.textContent = "Unavailable";
    dom.railWrapperStatus.className = "dock-val mono tone-err";
  } else if (!hasGameDir) {
    dom.railWrapperStatus.textContent = "No folder";
    dom.railWrapperStatus.className = "dock-val mono tone-warn";
  } else if (!state.graphics) {
    dom.railWrapperStatus.textContent = state.errors.graphics ? "Probe failed" : "Pending";
    dom.railWrapperStatus.className = state.errors.graphics
      ? "dock-val mono tone-err"
      : "dock-val mono";
  } else {
    dom.railWrapperStatus.textContent = formatActiveWrapper(state.graphics.activeWrapper);
    dom.railWrapperStatus.className =
      state.graphics.activeWrapper === "UnknownExternalD3d9"
        ? "dock-val mono tone-warn"
        : "dock-val mono";
  }

  const anyBusy = hasAnyBusyOperation(state);
  const launchLabel = state.busy.launch ? "Launching..." : "Play WRC 4";
  dom.btnLaunchWrc4.disabled = !hasGameDir || anyBusy;
  setButtonText(dom.btnLaunchWrc4, launchLabel);
  dom.btnTopbarLaunchWrc4.disabled = !hasGameDir || anyBusy;
  setButtonText(dom.btnTopbarLaunchWrc4, launchLabel);

  const slot = dom.launchFeedbackSlot;
  if (state.notices.launch) {
    slot.className =
      state.notices.launch.tone === "warn" ? "launch-feedback is-warn" : "launch-feedback is-err";
    const children: HTMLElement[] = [el("div", "", state.notices.launch.text)];
    if (state.notices.launch.detail) {
      children.push(el("div", "mono", state.notices.launch.detail));
    }
    if (state.notices.launch.code === "STEAM_NOT_RUNNING") {
      const retryBtn = el("button", "btn btn-secondary", "Retry Launch");
      retryBtn.type = "button";
      retryBtn.disabled = !hasGameDir || anyBusy;
      retryBtn.addEventListener("click", () => shellHandlers.onLaunchWrc4());
      children.push(retryBtn);
    }
    slot.replaceChildren(...children);
    return;
  }

  if (state.launchResult) {
    slot.className = "launch-feedback is-ok tabular-nums";
    const steamTag = state.launchResult.steamAppIdInjected ? "SteamAppId=256330" : "No AppID";
    const skipTag = state.launchResult.dialogSkipActive ? ", Skip dialog" : "";
    slot.replaceChildren(
      el(
        "div",
        "",
        "Launched PID " +
          state.launchResult.pid +
          " (" +
          state.launchResult.affinityApplied +
          ", " +
          steamTag +
          skipTag +
          ")"
      )
    );
    return;
  }

  slot.className = "launch-feedback";
  slot.replaceChildren();
}
