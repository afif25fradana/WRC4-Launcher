import { countActiveGameTweaks, hasAnyBusyOperation, isEnvFailed } from "../core/domain.ts";
import { normalizeError } from "../core/errors.ts";
import { getMixTargetDescription, isTrackTarget } from "../core/format.ts";
import { getDom } from "../dom/cache.ts";
import {
  createPill,
  el,
  isElementFocusable,
  renderNoticeSlot,
  revealNoticeSlot,
  setButtonText,
  setPill,
} from "../dom/helpers.ts";
import { api } from "../ipc/client.ts";
import { emitChange, state } from "../state/store.ts";
import { refreshGameTweaksStatusAfterDataMixChange } from "./probes.ts";
import type { ErrorPayload, StagingEntry } from "../ipc/types.ts";

export interface StagingFocusTarget {
  path: string;
  role: "stage" | "restore" | "cancel";
}

export function renderStagingView(focusTarget?: StagingFocusTarget): void {
  const dom = getDom();
  const hasGameDir = Boolean(state.env && state.env.gameDir);
  const envFailed = isEnvFailed(state);
  const staging = state.staging;

  renderNoticeSlot(dom.stagingNoticeSlot, state.notices.staging);

  if (!hasGameDir || !staging) {
    if (envFailed) {
      setPill(dom.stagingCountBadge, "Unavailable", "err");
    } else if (hasGameDir && state.errors.staging) {
      setPill(dom.stagingCountBadge, "Probe failed", "err");
    } else {
      setPill(dom.stagingCountBadge, "0 / 0 replaced", "muted");
    }
    dom.stagingDirText.textContent = "Not available";
    dom.stagingBackupText.textContent = "Not available";
    setButtonText(dom.scopeAll, "All (0)");
    setButtonText(dom.scopeStaged, "Replaced (0)");
    setButtonText(dom.scopeRoot, "Root (0)");
    setButtonText(dom.scopeTracks, "Tracks (0)");
    dom.stagingSearch.disabled = true;
    for (const pill of dom.scopeButtons) {
      pill.disabled = true;
      const isActive = pill.dataset.scope === state.stagingScope;
      pill.classList.toggle("is-active", isActive);
      pill.setAttribute("aria-pressed", String(isActive));
    }
    dom.stagingTbody.replaceChildren();
    dom.stagingEmptyState.hidden = false;
    dom.stagingEmptyState.textContent = envFailed
      ? "Environment detection failed; mods unavailable."
      : hasGameDir && state.errors.staging
        ? "Could not load .MIX mod targets."
        : hasGameDir
          ? "Loading .MIX mod targets..."
          : "Select your WRC 4 folder in System to manage .MIX mods.";
    return;
  }

  dom.stagingSearch.disabled = false;
  for (const pill of dom.scopeButtons) {
    pill.disabled = false;
    const isActive = pill.dataset.scope === state.stagingScope;
    pill.classList.toggle("is-active", isActive);
    pill.setAttribute("aria-pressed", String(isActive));
  }

  const entryByTarget = new Map<string, StagingEntry>();
  for (const entry of staging.entries) {
    entryByTarget.set(entry.relativePath, entry);
  }

  const totalCount = staging.allowlistedTargets.length;
  const stagedCount = staging.entries.length;
  const tracksCount = staging.allowlistedTargets.filter((t) => isTrackTarget(t)).length;
  const rootCount = totalCount - tracksCount;

  setPill(
    dom.stagingCountBadge,
    stagedCount + " / " + totalCount + " replaced",
    stagedCount > 0 ? "ok" : "info"
  );
  dom.stagingDirText.textContent = staging.stagingDir;
  dom.stagingBackupText.textContent = staging.backupDir;

  setButtonText(dom.scopeAll, "All (" + totalCount + ")");
  setButtonText(dom.scopeStaged, "Replaced (" + stagedCount + ")");
  setButtonText(dom.scopeRoot, "Root (" + rootCount + ")");
  setButtonText(dom.scopeTracks, "Tracks (" + tracksCount + ")");

  const needle = state.stagingFilterText.trim().toLowerCase();
  const filteredTargets = staging.allowlistedTargets.filter((target) => {
    if (state.stagingScope === "staged" && !entryByTarget.has(target)) {
      return false;
    }
    if (state.stagingScope === "root" && isTrackTarget(target)) {
      return false;
    }
    if (state.stagingScope === "tracks" && !isTrackTarget(target)) {
      return false;
    }
    if (needle) {
      const desc = getMixTargetDescription(target).toLowerCase();
      if (!target.toLowerCase().includes(needle) && !desc.includes(needle)) {
        return false;
      }
    }
    return true;
  });

  if (filteredTargets.length === 0) {
    dom.stagingTbody.replaceChildren();
    dom.stagingEmptyState.hidden = false;
    dom.stagingEmptyState.textContent = "No .MIX targets match the current filter.";
    return;
  }

  dom.stagingEmptyState.hidden = true;
  const isBusyRowLock = hasAnyBusyOperation(state);

  let pendingFocusNode: HTMLButtonElement | null = null;
  const rowNodes = filteredTargets.map((targetPath) => {
    const entry = entryByTarget.get(targetPath) || null;
    const isRowWorking = state.busy.stagingTarget === targetPath;
    const isConfirmingRestore = state.pendingRestoreTarget === targetPath;

    const tr = document.createElement("tr");

    const targetTd = document.createElement("td");
    const targetWrap = el("div", "mod-target-cell");
    targetWrap.appendChild(el("span", "mod-target-desc", getMixTargetDescription(targetPath)));
    targetWrap.appendChild(el("span", "mod-target-file mono", targetPath));
    targetTd.appendChild(targetWrap);
    tr.appendChild(targetTd);

    const stateTd = document.createElement("td");
    const isDataMixRow = targetPath.toLowerCase() === "data.mix";
    const gt = isDataMixRow ? state.gameTweaks : null;
    const isTweakedLive = Boolean(gt && gt.hasActiveTweaks && gt.liveState === "Tweaked");
    const isTweaksDrifted = Boolean(
      gt && (gt.liveState === "DriftedResetToVanilla" || gt.liveState === "DriftedUnknownExternal")
    );
    const primaryPill = entry ? createPill("Replaced", "ok") : createPill("Vanilla", "muted");
    if (isTweakedLive && gt) {
      const activeTweaksCount = countActiveGameTweaks(gt.appliedTweaks);
      const stack = el("div", "staging-state-stack");
      stack.appendChild(primaryPill);
      const tweaksPill = createPill(
        "+" + activeTweaksCount + (activeTweaksCount === 1 ? " tweak" : " tweaks"),
        "info"
      );
      tweaksPill.title = "Active tweaks are composed onto Data.mix.";
      stack.appendChild(tweaksPill);
      stateTd.appendChild(stack);
    } else if (isTweaksDrifted) {
      const stack = el("div", "staging-state-stack");
      stack.appendChild(primaryPill);
      const driftedPill = createPill("Tweaks drifted", "warn");
      driftedPill.title = "Live Data.mix drifted from expected tweaks checksum.";
      stack.appendChild(driftedPill);
      stateTd.appendChild(stack);
    } else {
      stateTd.appendChild(primaryPill);
    }
    tr.appendChild(stateTd);

    const modeTd = document.createElement("td");
    if (!entry) {
      modeTd.appendChild(el("span", "caption-text", "Stock"));
    } else if (entry.deployMode === "Hardlink") {
      modeTd.appendChild(createPill("Hardlink", "ok"));
    } else {
      const copyPill = createPill("Copy", "warn");
      copyPill.title = "Copied instead of hardlinked (cross-volume or non-NTFS filesystem)";
      modeTd.appendChild(copyPill);
    }
    tr.appendChild(modeTd);

    const hashTd = document.createElement("td");
    if (!entry) {
      hashTd.appendChild(el("span", "caption-text", "n/a"));
    } else {
      const hashSpan = el("span", "staging-hash", entry.deployedSha256.slice(0, 12));
      hashSpan.title =
        "Deployed SHA-256: " + entry.deployedSha256 + "\nVanilla SHA-256: " + entry.vanillaSha256;
      hashTd.appendChild(hashSpan);
    }
    tr.appendChild(hashTd);

    const actionsTd = document.createElement("td");
    const actionGroup = el("div", "inline-actions");

    if (isConfirmingRestore && entry) {
      const confirmBtn = el(
        "button",
        "btn btn-danger",
        isRowWorking ? "Restoring..." : "Confirm restore"
      );
      confirmBtn.type = "button";
      confirmBtn.disabled = isBusyRowLock;
      confirmBtn.setAttribute("aria-label", "Confirm restore vanilla " + targetPath);
      confirmBtn.addEventListener("click", () => {
        void handleRestoreVanilla(targetPath);
      });

      const cancelBtn = el("button", "btn btn-secondary", "Cancel");
      cancelBtn.type = "button";
      cancelBtn.disabled = isBusyRowLock;
      cancelBtn.setAttribute("aria-label", "Cancel restore for " + targetPath);
      cancelBtn.addEventListener("click", () => {
        state.pendingRestoreTarget = null;
        renderStagingView({ path: targetPath, role: "restore" });
      });

      if (focusTarget && focusTarget.path === targetPath && focusTarget.role === "cancel") {
        pendingFocusNode = cancelBtn;
      }

      actionGroup.appendChild(confirmBtn);
      actionGroup.appendChild(cancelBtn);
    } else {
      const stageLabel = isRowWorking
        ? "Working..."
        : entry
          ? "Replace…"
          : "Select Mod (.mix)…";
      const stageBtn = el("button", "btn btn-secondary", stageLabel);
      stageBtn.type = "button";
      stageBtn.disabled = isBusyRowLock;
      stageBtn.setAttribute("aria-label", stageLabel + " for " + targetPath);
      stageBtn.addEventListener("click", () => {
        void handleStageModFile(targetPath);
      });
      actionGroup.appendChild(stageBtn);

      if (focusTarget && focusTarget.path === targetPath && focusTarget.role === "stage") {
        pendingFocusNode = stageBtn;
      }

      if (entry) {
        const restoreBtn = el("button", "btn btn-secondary", "Restore Vanilla");
        restoreBtn.type = "button";
        restoreBtn.disabled = isBusyRowLock;
        restoreBtn.setAttribute("aria-label", "Restore Vanilla " + targetPath);
        restoreBtn.addEventListener("click", () => {
          state.pendingRestoreTarget = targetPath;
          renderStagingView({ path: targetPath, role: "cancel" });
        });
        if (focusTarget && focusTarget.path === targetPath && focusTarget.role === "restore") {
          pendingFocusNode = restoreBtn;
        }
        actionGroup.appendChild(restoreBtn);
      }
    }

    actionsTd.appendChild(actionGroup);
    tr.appendChild(actionsTd);

    return tr;
  });

  dom.stagingTbody.replaceChildren(...rowNodes);
  if (pendingFocusNode) {
    const focusButton: HTMLButtonElement = pendingFocusNode;
    if (!focusButton.disabled) {
      focusButton.focus();
    }
  }
}

export function handleStagingError(err: ErrorPayload, actionLabel: string): void {
  const dom = getDom();
  if (err.code === "STAGING_VANILLA_MISMATCH") {
    state.notices.staging = {
      tone: "err",
      title: "Vanilla file checksum mismatch",
      text: 'The game file does not match its expected vanilla checksum. Run Steam "Verify integrity of game files" for WRC 4 before staging mods.',
      detail: err.detail || err.message,
    };
    revealNoticeSlot(dom.stagingNoticeSlot);
    return;
  }
  if (err.code === "MIX_PATCH_FAILED") {
    state.notices.staging = {
      tone: "err",
      title: "External Data.mix incompatible with active tweaks",
      text: "The selected Data.mix mod could not be patched with your active tweaks, so no files were modified. Reset Tweaks to Vanilla first or choose a compatible Data.mix.",
      detail: err.detail || err.message,
    };
    revealNoticeSlot(dom.stagingNoticeSlot);
    return;
  }
  if (err.code === "STAGING_CONFLICT" && /WRC4\.exe/i.test(err.message)) {
    state.notices.staging = {
      tone: "warn",
      title: "WRC4.exe is running",
      text: "Close WRC4.exe before staging or restoring .MIX files.",
      detail: err.detail || err.message,
    };
    revealNoticeSlot(dom.stagingNoticeSlot);
    return;
  }
  state.notices.staging = {
    tone: "err",
    title: actionLabel + " failed (" + err.code + ")",
    text: err.message,
    detail: err.detail,
  };
  revealNoticeSlot(dom.stagingNoticeSlot);
}

function restoreStagingFocusIfLost(targetRelativePath: string): void {
  const dom = getDom();
  const active = document.activeElement;
  if (active === document.body || active === dom.viewTitle || !active || !active.isConnected) {
    renderStagingView({ path: targetRelativePath, role: "stage" });
    const afterActive = document.activeElement;
    if (afterActive === document.body || !afterActive || !afterActive.isConnected) {
      if (isElementFocusable(dom.stagingSearch)) {
        dom.stagingSearch.focus();
      } else if (dom.viewTitle) {
        dom.viewTitle.focus();
      }
    }
  }
}

export async function handleStageModFile(targetRelativePath: string): Promise<void> {
  if (hasAnyBusyOperation(state) || !state.env || !state.env.gameDir) {
    return;
  }

  state.busy.filePicker = true;
  emitChange();
  try {
    const picked = await api.openDialog({
      title: "Select modded .mix file for " + targetRelativePath,
      directory: false,
      multiple: false,
      filters: [{ name: "WRC 4 MIX Archive", extensions: ["mix"] }],
    });
    if (picked === null) {
      return;
    }

    state.busy.filePicker = false;
    state.busy.stagingTarget = targetRelativePath;
    state.pendingRestoreTarget = null;
    state.notices.staging = null;
    emitChange();

    const updated = await api.stageModFile(targetRelativePath, picked);
    state.staging = updated;
    state.errors.staging = null;

    let tweaksNote = "";
    if (targetRelativePath.toLowerCase() === "data.mix") {
      const gt = await refreshGameTweaksStatusAfterDataMixChange();
      if (gt && gt.hasActiveTweaks) {
        tweaksNote = " Active tweaks were re-composed onto the staged Data.mix.";
      } else if (!gt) {
        tweaksNote = " Could not refresh tweaks status; check Tweaks.";
      }
    }

    const entry = updated.entries.find((item) => item.relativePath === targetRelativePath);
    const modeNote = entry ? " (" + entry.deployMode + ")" : "";
    state.notices.staging = {
      tone: "ok",
      title: "Mod staged",
      text:
        "Replaced " +
        targetRelativePath +
        modeNote +
        " with vanilla backup preserved." +
        tweaksNote,
      detail: null,
    };
  } catch (rawErr) {
    handleStagingError(normalizeError(rawErr), "Staging mod");
  } finally {
    state.busy.filePicker = false;
    state.busy.stagingTarget = null;
    emitChange();
    restoreStagingFocusIfLost(targetRelativePath);
  }
}

export async function handleRestoreVanilla(targetRelativePath: string): Promise<void> {
  if (hasAnyBusyOperation(state) || !state.env || !state.env.gameDir) {
    return;
  }

  state.busy.stagingTarget = targetRelativePath;
  state.pendingRestoreTarget = null;
  state.notices.staging = null;
  emitChange();

  try {
    state.staging = await api.restoreVanillaFile(targetRelativePath);
    state.errors.staging = null;

    let tweaksNote = "";
    if (targetRelativePath.toLowerCase() === "data.mix") {
      const gt = await refreshGameTweaksStatusAfterDataMixChange();
      if (gt && gt.hasActiveTweaks) {
        tweaksNote = " Active tweaks remain applied over vanilla Data.mix.";
      } else if (!gt) {
        tweaksNote = " Could not refresh tweaks status; check Tweaks.";
      }
    }

    state.notices.staging = {
      tone: "ok",
      title: "Vanilla file restored",
      text: "Restored " + targetRelativePath + " from immutable vanilla backup." + tweaksNote,
      detail: null,
    };
  } catch (rawErr) {
    handleStagingError(normalizeError(rawErr), "Vanilla restore");
  } finally {
    state.busy.stagingTarget = null;
    emitChange();
    restoreStagingFocusIfLost(targetRelativePath);
  }
}
