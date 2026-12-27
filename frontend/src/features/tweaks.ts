import { DEFAULT_GAME_TWEAKS } from "../core/constants.ts";
import {
  hasAnyBusyOperation,
  isEnvFailed,
  isGameTweaksDirty,
} from "../core/domain.ts";
import {
  countActiveGameTweaks,
  formatTweaksBaseSource,
  formatTweaksDeployMode,
  formatTweaksLiveStateBadge,
  normalizeGameTweaksConfig,
} from "../core/format.ts";
import { normalizeError } from "../core/errors.ts";
import { getDom } from "../dom/cache.ts";
import {
  buildBannerElement,
  openConfirmDialog,
  renderNoticeSlot,
  restoreFocusIfLost,
  revealNoticeSlot,
  setButtonText,
  setPill,
} from "../dom/helpers.ts";
import { api } from "../ipc/client.ts";
import { emitChange, state } from "../state/store.ts";
import { switchView } from "../views/shell.ts";
import { refreshStagingStatusNonFatal, setGameTweaksErrorNotice } from "./probes.ts";
import type { GameTweaksConfig, NoticeAction } from "../ipc/types.ts";

const DEFAULT_BLOOM_HINT =
  "Also disables dynamic auto-exposure (falls back cleanly to static CLUT lighting).";
const LOCKED_BLOOM_HINT =
  "Required while Disable motion blur is enabled (prevents pitch-black stage lighting).";
const DEFAULT_COCKPIT_FOV_HINT =
  "Widens interior cockpit cameras without changing bonnet or chase views.";
const EXTRA_WIDE_FOV_HINT =
  "Values above 76° can expose bottom-right terrain clipping on some cockpits.";

export function syncGameTweaksFormFromDraft(): void {
  const dom = getDom();
  const d = normalizeGameTweaksConfig(state.gameTweaksDraft);
  dom.tweakSkipIntro.checked = d.skipIntro;
  dom.tweakNoWaterDrops.checked = d.disableWaterDrops;
  dom.tweakCleanCar.checked = d.cleanCar;
  dom.tweakNoBloom.checked = d.disableBloom;
  dom.tweakNoDof.checked = d.disableDof;
  dom.tweakNoMotionBlur.checked = d.disableMotionBlur;
  dom.tweakNoLensFlare.checked = d.disableLensFlare;
  dom.tweakNoVignetting.checked = d.disableVignetting;
  dom.tweakNoGrass.checked = d.disableGroundGrass;
  for (const radio of dom.tweakShadowRadios) {
    radio.checked = radio.value === d.shadowQuality;
  }
  dom.tweakReflectionsQuality.value = d.reflectionsQuality;
  dom.tweakCockpitFov.value = d.cockpitFov;
  dom.tweakCockpitInertia.value = d.cockpitHeadInertia;
}

export function readGameTweaksFromForm(): GameTweaksConfig {
  const dom = getDom();
  const checkedShadow = dom.tweakShadowRadios.find((r) => r.checked);
  return normalizeGameTweaksConfig({
    skipIntro: dom.tweakSkipIntro.checked,
    disableWaterDrops: dom.tweakNoWaterDrops.checked,
    cleanCar: dom.tweakCleanCar.checked,
    disableBloom: dom.tweakNoBloom.checked,
    disableDof: dom.tweakNoDof.checked,
    disableMotionBlur: dom.tweakNoMotionBlur.checked,
    disableLensFlare: dom.tweakNoLensFlare.checked,
    disableVignetting: dom.tweakNoVignetting.checked,
    disableGroundGrass: dom.tweakNoGrass.checked,
    shadowQuality: checkedShadow ? checkedShadow.value : "Stock",
    reflectionsQuality: dom.tweakReflectionsQuality.value,
    cockpitFov: dom.tweakCockpitFov.value,
    cockpitHeadInertia: dom.tweakCockpitInertia.value,
  });
}

export function renderGameTweaksView(): void {
  const dom = getDom();
  const hasGameDir = Boolean(state.env && state.env.gameDir);
  const envFailed = isEnvFailed(state);
  const status = state.gameTweaks;
  const anyBusy = hasAnyBusyOperation(state);
  const dirty = hasGameDir && !envFailed && isGameTweaksDirty(state);

  renderNoticeSlot(dom.tweaksNoticeSlot, state.notices.gameTweaks);

  const isDrifted = Boolean(
    status &&
      (status.liveState === "DriftedResetToVanilla" ||
        status.liveState === "DriftedUnknownExternal")
  );

  // Drift banner takes priority and suppresses SHA_DATAMIX_MODIFIED when drifted.
  if (hasGameDir && !envFailed && isDrifted && status) {
    const isVanillaDrift = status.liveState === "DriftedResetToVanilla";
    const actions: NoticeAction[] = [];
    if (status.hasActiveTweaks) {
      actions.push({
        label: "Re-apply tweaks",
        disabled: anyBusy,
        onClick: () => {
          void handleApplyGameTweaks(undefined, status.appliedTweaks);
        },
      });
    }
    if (status.hasActiveTweaks || status.vanillaBackupExists || status.baseSource === "StagedMod") {
      actions.push({
        label: "Reset to Vanilla",
        disabled: anyBusy,
        onClick: () => {
          void handleResetGameTweaks();
        },
      });
    }
    dom.tweaksDriftBanner.hidden = false;
    dom.tweaksDriftBanner.replaceChildren(
      buildBannerElement({
        tone: "warn",
        title: isVanillaDrift
          ? "Live Data.mix was reset to vanilla externally"
          : "Live Data.mix differs from expected launcher checksum",
        text: isVanillaDrift
          ? "Steam Verify or another tool restored vanilla Data.mix on disk. Re-apply your saved tweaks or clear the tweaks manifest with Reset to Vanilla."
          : "Data.mix in the game folder was modified outside WRC 4 Launcher. Re-apply your tweaks over the base archive or restore vanilla.",
        detail:
          status.liveSha256 && status.expectedSha256
            ? "Live: " +
              status.liveSha256.slice(0, 16) +
              "... | Expected: " +
              status.expectedSha256.slice(0, 16) +
              "..."
            : null,
        actions,
      })
    );
    dom.tweaksShaBanner.hidden = true;
    dom.tweaksShaBanner.replaceChildren();
  } else if (hasGameDir && !envFailed && status && status.shaDataMixWarning) {
    dom.tweaksDriftBanner.hidden = true;
    dom.tweaksDriftBanner.replaceChildren();
    dom.tweaksShaBanner.hidden = false;
    dom.tweaksShaBanner.replaceChildren(
      buildBannerElement({
        tone: "info",
        title: "One-time SHA_DATAMIX_MODIFIED menu notice",
        text: "WRC 4 displays a dismissible SHA_DATAMIX_MODIFIED popup in the main menu whenever Data.mix differs from stock. Dismiss it once in-game; car physics and handling (DATA\\PHYSICS\\*) remain completely vanilla.",
      })
    );
  } else {
    dom.tweaksDriftBanner.hidden = true;
    dom.tweaksDriftBanner.replaceChildren();
    dom.tweaksShaBanner.hidden = true;
    dom.tweaksShaBanner.replaceChildren();
  }

  if (
    hasGameDir &&
    !envFailed &&
    status &&
    (status.baseSource === "StagedMod" || status.liveState === "StagedModOnly")
  ) {
    dom.tweaksModAdvisory.hidden = false;
    dom.tweaksModAdvisory.replaceChildren(
      buildBannerElement({
        tone: "info",
        title: "External Data.mix mod in use",
        text:
          status.liveState === "StagedModOnly"
            ? "A staged Data.mix mod is active with no launcher tweaks. WRC 4 may show SHA_DATAMIX_MODIFIED on the main menu even though tweaks are off."
            : isDrifted
              ? "Base archive is your staged external Data.mix mod from Mods. Reset to Vanilla removes launcher tweaks while keeping that staged mod active."
              : "Tweaks are composed on top of your staged external Data.mix mod from Mods. Reset to Vanilla removes launcher tweaks while keeping that staged mod active.",
        actionLabel: "Open Mods",
        onAction: () => switchView("mods", { focusView: true }),
      })
    );
  } else {
    dom.tweaksModAdvisory.hidden = true;
    dom.tweaksModAdvisory.replaceChildren();
  }

  if (envFailed) {
    setPill(dom.tweaksStateBadge, "Unavailable", "err");
    dom.tweaksBaseSource.textContent = "Unavailable";
    dom.tweaksActiveCount.textContent = "0";
    dom.tweaksDeployMode.textContent = "Unavailable";
    dom.tweaksLiveSha.textContent = "Unavailable";
    dom.tweaksExpectedSha.textContent = "Unavailable";
    dom.tweaksComposedPath.textContent = "Unavailable";
    dom.tweaksManifestPath.textContent = "Unavailable";
  } else if (!hasGameDir) {
    setPill(dom.tweaksStateBadge, "Needs game folder", "muted");
    dom.tweaksBaseSource.textContent = "Select WRC 4 folder in System";
    dom.tweaksActiveCount.textContent = "0";
    dom.tweaksDeployMode.textContent = "None";
    dom.tweaksLiveSha.textContent = "Unavailable";
    dom.tweaksExpectedSha.textContent = "Unavailable";
    dom.tweaksComposedPath.textContent = "Unavailable";
    dom.tweaksManifestPath.textContent = "Unavailable";
  } else if (!status) {
    setPill(
      dom.tweaksStateBadge,
      state.errors.gameTweaks ? "Probe failed" : "Checking...",
      state.errors.gameTweaks ? "err" : "info"
    );
    dom.tweaksBaseSource.textContent = state.errors.gameTweaks ? "Unavailable" : "Checking...";
    dom.tweaksActiveCount.textContent = "0";
    dom.tweaksDeployMode.textContent = "None";
    dom.tweaksLiveSha.textContent = "Unavailable";
    dom.tweaksExpectedSha.textContent = "Unavailable";
    dom.tweaksComposedPath.textContent = "Unavailable";
    dom.tweaksManifestPath.textContent = "Unavailable";
  } else {
    const badgeMeta = formatTweaksLiveStateBadge(status);
    setPill(dom.tweaksStateBadge, badgeMeta.text, badgeMeta.tone);
    dom.tweaksBaseSource.textContent = formatTweaksBaseSource(status.baseSource);
    dom.tweaksActiveCount.textContent = String(countActiveGameTweaks(status.appliedTweaks));
    dom.tweaksDeployMode.textContent = formatTweaksDeployMode(status.deployMode);
    dom.tweaksLiveSha.textContent = status.liveSha256 || "Missing";
    dom.tweaksExpectedSha.textContent = status.expectedSha256 || "None";
    dom.tweaksComposedPath.textContent = status.composedPath || "Unavailable";
    dom.tweaksManifestPath.textContent = status.manifestPath || "Unavailable";
  }

  const controlsDisabled = envFailed || !hasGameDir || !status || anyBusy;
  const draft = normalizeGameTweaksConfig(state.gameTweaksDraft);
  dom.tweakNoBloom.checked = draft.disableBloom;
  for (const input of [
    dom.tweakSkipIntro,
    dom.tweakNoWaterDrops,
    dom.tweakCleanCar,
    dom.tweakNoDof,
    dom.tweakNoMotionBlur,
    dom.tweakNoLensFlare,
    dom.tweakNoVignetting,
    dom.tweakNoGrass,
    dom.tweakReflectionsQuality,
    dom.tweakCockpitFov,
    dom.tweakCockpitInertia,
  ]) {
    input.disabled = controlsDisabled;
  }
  dom.tweakNoBloom.disabled = controlsDisabled || draft.disableMotionBlur;
  dom.tweakNoBloomHint.textContent = draft.disableMotionBlur
    ? LOCKED_BLOOM_HINT
    : DEFAULT_BLOOM_HINT;
  const isExtraWide = draft.cockpitFov === "ExtraWide";
  const nextCockpitFovHint = isExtraWide ? EXTRA_WIDE_FOV_HINT : DEFAULT_COCKPIT_FOV_HINT;
  if (dom.tweakCockpitFovHint.textContent !== nextCockpitFovHint) {
    dom.tweakCockpitFovHint.textContent = nextCockpitFovHint;
  }
  dom.tweakCockpitFovHint.classList.toggle("field-hint-warn", isExtraWide);
  for (const radio of dom.tweakShadowRadios) {
    radio.disabled = controlsDisabled;
  }

  if (dirty) {
    setPill(dom.tweaksDirtyPill, "Pending changes", "warn");
  } else if (status && status.hasActiveTweaks) {
    const n = countActiveGameTweaks(status.appliedTweaks);
    setPill(dom.tweaksDirtyPill, "Applied (" + n + ")", "ok");
  } else {
    setPill(dom.tweaksDirtyPill, "Vanilla", "muted");
  }

  const canReset = Boolean(status && (status.hasActiveTweaks || isDrifted));
  dom.btnApplyTweaks.disabled = controlsDisabled || (!dirty && !isDrifted);
  dom.btnDiscardTweaks.disabled = controlsDisabled || !dirty;
  dom.btnResetTweaks.disabled = controlsDisabled || !canReset;

  setButtonText(
    dom.btnApplyTweaks,
    state.busy.gameTweaks && state.busy.gameTweaksAction === "apply"
      ? "Patching Data.mix..."
      : "Apply Tweaks"
  );
  setButtonText(
    dom.btnResetTweaks,
    state.busy.gameTweaks && state.busy.gameTweaksAction === "reset"
      ? "Restoring..."
      : "Reset to Vanilla"
  );
}

export async function handleApplyGameTweaks(
  event?: Event,
  overrideTweaks?: GameTweaksConfig | null
): Promise<void> {
  if (event && typeof event.preventDefault === "function") {
    event.preventDefault();
  }
  if (hasAnyBusyOperation(state) || !state.env || !state.env.gameDir) {
    return;
  }

  const dom = getDom();
  const triggerEl = document.activeElement instanceof HTMLElement ? document.activeElement : null;
  const tweaksToApply = overrideTweaks
    ? normalizeGameTweaksConfig(overrideTweaks)
    : readGameTweaksFromForm();

  if (!overrideTweaks) {
    state.gameTweaksDraft = structuredClone(tweaksToApply);
  }
  state.busy.gameTweaks = true;
  state.busy.gameTweaksAction = "apply";
  state.notices.gameTweaks = null;
  emitChange();

  let shouldReveal = false;
  try {
    const status = await api.applyGameTweaks(tweaksToApply);
    state.gameTweaks = status;
    state.gameTweaksDraft = normalizeGameTweaksConfig(status.appliedTweaks);
    syncGameTweaksFormFromDraft();
    state.errors.gameTweaks = null;

    await refreshStagingStatusNonFatal();

    const activeCount = countActiveGameTweaks(status.appliedTweaks);
    state.notices.gameTweaks = {
      tone: "ok",
      title: activeCount > 0 ? "Tweaks applied" : "Data.mix restored to base archive",
      text:
        activeCount > 0
          ? "Patched " +
            activeCount +
            (activeCount === 1 ? " tweak" : " tweaks") +
            " onto " +
            (status.baseSource === "StagedMod" ? "staged Data.mix mod" : "vanilla Data.mix") +
            " (" +
            formatTweaksDeployMode(status.deployMode) +
            ")."
          : "All tweaks are off; live Data.mix matches the unpatched base archive.",
      detail: null,
    };
  } catch (rawErr) {
    setGameTweaksErrorNotice(normalizeError(rawErr), "Could not apply tweaks");
    shouldReveal = true;
  } finally {
    state.busy.gameTweaks = false;
    state.busy.gameTweaksAction = null;
    emitChange();
    if (shouldReveal) {
      revealNoticeSlot(dom.tweaksNoticeSlot);
    }
    restoreFocusIfLost(triggerEl || dom.btnApplyTweaks);
  }
}

export function handleDiscardGameTweaks(): void {
  if (hasAnyBusyOperation(state)) {
    return;
  }
  state.gameTweaksDraft = state.gameTweaks
    ? normalizeGameTweaksConfig(state.gameTweaks.appliedTweaks)
    : structuredClone(DEFAULT_GAME_TWEAKS);
  syncGameTweaksFormFromDraft();
  state.notices.gameTweaks = {
    tone: "info",
    title: "Unsaved tweak edits discarded",
    text: "Restored controls to the currently applied tweaks state.",
    detail: null,
  };
  emitChange();
}

export async function handleResetGameTweaks(): Promise<void> {
  if (hasAnyBusyOperation(state) || !state.env || !state.env.gameDir) {
    return;
  }

  const dom = getDom();
  const triggerEl = document.activeElement instanceof HTMLElement ? document.activeElement : null;
  const hasStagedMod = Boolean(state.gameTweaks && state.gameTweaks.baseSource === "StagedMod");
  const confirmed = await openConfirmDialog({
    title: "Reset tweaks to Vanilla?",
    description: hasStagedMod
      ? "Removes all launcher tweaks and deletes the composed archive. Your staged external Data.mix mod from Mods will remain active without launcher tweaks."
      : "Removes all launcher tweaks, deletes the composed archive, and restores pure vanilla Data.mix from backup.",
    confirmLabel: "Reset to Vanilla",
    cancelLabel: "Keep current",
    danger: true,
    returnFocusTo: triggerEl,
  });
  if (!confirmed) {
    return;
  }

  state.busy.gameTweaks = true;
  state.busy.gameTweaksAction = "reset";
  state.notices.gameTweaks = null;
  emitChange();

  let shouldReveal = false;
  try {
    const status = await api.resetGameTweaks();
    state.gameTweaks = status;
    state.gameTweaksDraft = normalizeGameTweaksConfig(status.appliedTweaks);
    syncGameTweaksFormFromDraft();
    state.errors.gameTweaks = null;

    await refreshStagingStatusNonFatal();

    state.notices.gameTweaks = {
      tone: "ok",
      title: "Tweaks reset",
      text:
        status.baseSource === "StagedMod"
          ? "Removed launcher tweaks; live Data.mix now matches your staged external Data.mix mod."
          : "Restored pure vanilla Data.mix and removed launcher tweak artifacts.",
      detail: null,
    };
  } catch (rawErr) {
    setGameTweaksErrorNotice(normalizeError(rawErr), "Could not reset tweaks");
    shouldReveal = true;
  } finally {
    state.busy.gameTweaks = false;
    state.busy.gameTweaksAction = null;
    emitChange();
    if (shouldReveal) {
      revealNoticeSlot(dom.tweaksNoticeSlot);
    }
    restoreFocusIfLost(triggerEl || dom.btnResetTweaks);
  }
}
