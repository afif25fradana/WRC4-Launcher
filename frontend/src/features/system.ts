import { hasAnyBusyOperation, isEnvFailed } from "../core/domain.ts";
import { normalizeError } from "../core/errors.ts";
import {
  formatBytes,
  formatGameDirSource,
  formatLocalTimestamp,
  formatPostLaunchBehaviorLabel,
} from "../core/format.ts";
import { getDom } from "../dom/cache.ts";
import {
  buildBannerElement,
  el,
  openAsiConsentDialog,
  openConfirmDialog,
  renderNoticeSlot,
  restoreFocusIfLost,
  revealNoticeSlot,
  setButtonText,
  setPill,
} from "../dom/helpers.ts";
import { api } from "../ipc/client.ts";
import { emitChange, state } from "../state/store.ts";
import type { ErrorPayload, PostLaunchBehavior, SaveSnapshotInfo } from "../ipc/types.ts";

export function renderSystemView(): void {
  const dom = getDom();
  const env = state.env;
  const hasGameDir = Boolean(env && env.gameDir);
  const envFailed = isEnvFailed(state);
  const busy = hasAnyBusyOperation(state);

  dom.btnBrowseGameDir.disabled = busy;

  if (!env) {
    if (envFailed) {
      dom.envGameDir.textContent = "Unavailable (environment detection failed)";
      setPill(dom.envGameDirSource, "Unavailable", "err");
      setPill(dom.envSteamStatus, "Unavailable", "err");
    } else {
      dom.envGameDir.textContent = "Detecting...";
      setPill(dom.envGameDirSource, "Pending", "info");
      setPill(dom.envSteamStatus, "Checking...", "info");
    }
    dom.envSteamCloudBadge.hidden = true;
  } else {
    dom.envGameDir.textContent = env.gameDir || "Not detected (select WRC 4 folder)";
    const srcMeta = formatGameDirSource(env.gameDirSource);
    setPill(dom.envGameDirSource, srcMeta.text, srcMeta.tone);
    setPill(
      dom.envSteamStatus,
      env.steamRunning ? "Running" : "Not running",
      env.steamRunning ? "ok" : "warn"
    );
    dom.envSteamCloudBadge.hidden = !env.steamCloudActive;
  }

  renderNoticeSlot(dom.preflightDirNotice, state.notices.dir);
  renderFirewallSection(hasGameDir);
  renderCpuSection();
  renderAsiSection(hasGameDir);
  renderPostLaunchSection();
  renderSaveSnapshotsSection();
}

export function renderFirewallSection(hasGameDir: boolean): void {
  const dom = getDom();
  const fw = state.firewall;
  const envFailed = isEnvFailed(state);
  if (!fw) {
    if (state.errors.firewall) {
      setPill(dom.firewallStateBadge, "Probe failed", "err");
    } else if (envFailed || (!state.busy.init && !state.busy.dirPick)) {
      setPill(dom.firewallStateBadge, "Unavailable", envFailed ? "err" : "warn");
    } else {
      setPill(dom.firewallStateBadge, "Checking...", "info");
    }
    dom.firewallRulesDetail.hidden = true;
  } else if (fw.state === "Enabled") {
    setPill(dom.firewallStateBadge, "Enabled", "ok");
  } else if (fw.state === "Disabled") {
    setPill(dom.firewallStateBadge, "Disabled", "warn");
  } else {
    setPill(dom.firewallStateBadge, "Unknown (Elevation Required)", "info");
  }

  if (fw && Array.isArray(fw.rulesFound) && fw.rulesFound.length > 0) {
    dom.firewallRulesDetail.hidden = false;
    dom.firewallRulesDetail.textContent = "Detected rule: " + fw.rulesFound.join(", ");
  } else if (fw && fw.state === "UnknownRequiresElevation") {
    dom.firewallRulesDetail.hidden = false;
    dom.firewallRulesDetail.textContent =
      "Standard-user COM query returned E_ACCESSDENIED (0x80070005). Use UAC controls to apply or remove the rule.";
  } else {
    dom.firewallRulesDetail.hidden = true;
  }

  const busy = hasAnyBusyOperation(state);
  dom.btnFirewallEnable.disabled = !hasGameDir || busy;
  dom.btnFirewallDisable.disabled = busy;

  setButtonText(
    dom.btnFirewallEnable,
    state.busy.firewall && state.busy.firewallAction === "enable"
      ? "Waiting for UAC..."
      : "Enable block (UAC)"
  );
  setButtonText(
    dom.btnFirewallDisable,
    state.busy.firewall && state.busy.firewallAction === "disable"
      ? "Waiting for UAC..."
      : "Remove block (UAC)"
  );

  renderNoticeSlot(dom.firewallNotice, state.notices.firewall);
}

export function renderCpuSection(): void {
  const dom = getDom();
  const cpu = state.cpu;
  if (!cpu) {
    if (state.cpuError) {
      setPill(dom.cpuTopologySummary, "Probe failed", "err");
      dom.cpuTopologyDetail.textContent =
        "Could not detect processor topology (" +
        state.cpuError.code +
        "): " +
        state.cpuError.message +
        " Using Windows default scheduling.";
    } else if (isEnvFailed(state)) {
      setPill(dom.cpuTopologySummary, "Unavailable", "warn");
      dom.cpuTopologyDetail.textContent =
        "Environment detection failed; processor topology unavailable.";
    } else {
      setPill(dom.cpuTopologySummary, "Probing...", "info");
      dom.cpuTopologyDetail.textContent = "Detecting processor topology...";
    }
  } else if (cpu.isHybrid) {
    setPill(
      dom.cpuTopologySummary,
      cpu.pCoreCount + " P / " + cpu.eCoreCount + " E (" + cpu.logicalCount + " logical)",
      "ok"
    );
    dom.cpuTopologyDetail.textContent =
      "Hybrid topology detected (" +
      cpu.pCoreCount +
      " P-cores, " +
      cpu.eCoreCount +
      " E-cores, " +
      cpu.logicalCount +
      " logical CPUs). Default: Soft P-core preference.";
  } else {
    setPill(dom.cpuTopologySummary, cpu.logicalCount + " logical (Uniform)", "info");
    dom.cpuTopologyDetail.textContent =
      "Uniform CPU topology (" +
      cpu.logicalCount +
      " logical CPUs). Affinity pinning is locked to Windows default.";
  }

  const isHybrid = Boolean(cpu && cpu.isHybrid);
  const hardCapOk = Boolean(cpu && cpu.isHybrid && cpu.hardCapSupported);

  for (const radio of dom.affinityRadios) {
    radio.checked = radio.value === state.affinityMode;
    if (radio.value === "Default") {
      radio.disabled = false;
    } else if (radio.value === "SoftPCores") {
      radio.disabled = !isHybrid;
    } else if (radio.value === "HardPCoresCap") {
      radio.disabled = !hardCapOk;
    }
  }

  if (isHybrid && !hardCapOk) {
    dom.affinityHardcapHint.textContent =
      "Unavailable on this system (requires single processor group with 64 or fewer logical CPUs).";
  } else if (!isHybrid) {
    dom.affinityHardcapHint.textContent = "Available only on hybrid P-core / E-core processors.";
  } else {
    dom.affinityHardcapHint.textContent =
      "Pins process affinity mask strictly to P-cores (single processor group, up to 64 logical CPUs).";
  }
}

export function renderAsiSection(hasGameDir: boolean): void {
  const dom = getDom();
  const busy = hasAnyBusyOperation(state);
  const envFailed = isEnvFailed(state);

  if (envFailed) {
    setPill(dom.asiStateBadge, "Unavailable", "err");
    dom.asiStateDetail.textContent = "Environment detection failed; ASI proxy status unavailable.";
    dom.asiSkipDialogToggle.checked = false;
    dom.asiSkipDialogToggle.disabled = true;
    dom.btnAsiDeploy.disabled = true;
    dom.btnAsiRemove.disabled = true;
  } else if (!hasGameDir) {
    setPill(dom.asiStateBadge, "Needs game folder", "muted");
    dom.asiStateDetail.textContent =
      "Select the WRC 4 installation folder to manage version.dll.";
    dom.asiSkipDialogToggle.checked = false;
    dom.asiSkipDialogToggle.disabled = true;
    dom.btnAsiDeploy.disabled = true;
    dom.btnAsiRemove.disabled = true;
  } else if (!state.asi) {
    setPill(
      dom.asiStateBadge,
      state.errors.asi ? "Unavailable" : "Checking...",
      state.errors.asi ? "err" : "info"
    );
    dom.asiStateDetail.textContent = state.errors.asi
      ? state.errors.asi.message
      : "Checking version.dll ASI proxy status...";
    dom.asiSkipDialogToggle.checked = false;
    dom.asiSkipDialogToggle.disabled = true;
    dom.btnAsiDeploy.disabled = true;
    dom.btnAsiRemove.disabled = true;
  } else {
    const asi = state.asi;
    dom.asiSkipDialogToggle.checked = Boolean(asi.skipStockDialog);
    dom.asiSkipDialogToggle.disabled = busy || asi.state !== "InstalledManaged";

    if (asi.state === "InstalledManaged") {
      setPill(dom.asiStateBadge, "Installed (Managed)", "ok");
      dom.asiStateDetail.textContent = asi.skipStockDialog
        ? "Managed version.dll is active and stock dialog bypass is enabled for launcher starts."
        : "Managed version.dll is installed. Enable the checkbox above to skip the stock setup dialog on launch.";
    } else if (asi.state === "UnknownExternalVersionDll") {
      setPill(dom.asiStateBadge, "Foreign version.dll", "warn");
      dom.asiStateDetail.textContent =
        "An unrecognized version.dll was found in the game folder. Replacing it backs up the original to _wrc4_launcher\\unknown_version.dll.bak.";
    } else if (asi.state === "ManifestWithoutDll") {
      setPill(dom.asiStateBadge, "Missing version.dll", "warn");
      dom.asiStateDetail.textContent =
        "Launcher manifest exists, but version.dll is missing from the game folder. Reinstall or remove the manifest.";
    } else {
      setPill(dom.asiStateBadge, "Not installed", "muted");
      dom.asiStateDetail.textContent = asi.embeddedAvailable
        ? "Optional embedded version.dll ASI proxy is not installed. Stock WRC 4 setup dialog will appear on launch."
        : "Embedded wrc4_asi.dll is not included in this build.";
    }

    dom.btnAsiDeploy.disabled = busy || !asi.embeddedAvailable;
    setButtonText(
      dom.btnAsiDeploy,
      state.busy.asi
        ? "Working..."
        : asi.state === "InstalledManaged"
          ? "Reinstall / Update version.dll"
          : "Set up…"
    );
    dom.btnAsiRemove.disabled = busy || asi.state === "NotInstalled";
    setButtonText(dom.btnAsiRemove, state.busy.asi ? "Working..." : "Remove version.dll");
  }

  renderNoticeSlot(dom.asiNotice, state.notices.asi);
}

export function renderPostLaunchSection(): void {
  const dom = getDom();
  const busy = hasAnyBusyOperation(state);
  const behavior = state.postLaunchBehavior || "KeepOpen";
  setPill(dom.postLaunchBadge, formatPostLaunchBehaviorLabel(behavior), "info");

  for (const radio of dom.postLaunchRadios) {
    radio.checked = radio.value === behavior;
    radio.disabled = busy;
  }

  renderNoticeSlot(dom.postLaunchNotice, state.notices.postLaunch);
}

export function renderSaveSnapshotsSection(): void {
  const dom = getDom();
  const busy = hasAnyBusyOperation(state);
  const envFailed = isEnvFailed(state);
  const status = state.saveSnapshots;

  if (envFailed) {
    setPill(dom.saveSnapshotsCountBadge, "Unavailable", "err");
    dom.saveSnapshotsLiveDir.textContent = "Unavailable";
    dom.saveSnapshotsStoreDir.textContent = "Unavailable";
    dom.saveSnapshotsCloudWarning.hidden = true;
    dom.saveSnapshotsCloudWarning.replaceChildren();
    dom.saveSnapshotsTbody.replaceChildren();
    dom.saveSnapshotsEmptyState.hidden = false;
    dom.saveSnapshotsEmptyState.textContent =
      "Environment detection failed; save snapshots are unavailable.";
  } else if (!status) {
    if (state.errors.saveSnapshots) {
      setPill(dom.saveSnapshotsCountBadge, "Unavailable", "err");
      dom.saveSnapshotsLiveDir.textContent = "Unavailable";
      dom.saveSnapshotsStoreDir.textContent = "Unavailable";
      dom.saveSnapshotsEmptyState.hidden = false;
      dom.saveSnapshotsEmptyState.textContent = state.errors.saveSnapshots.message;
    } else {
      setPill(dom.saveSnapshotsCountBadge, "Checking...", "info");
      dom.saveSnapshotsLiveDir.textContent = "Detecting...";
      dom.saveSnapshotsStoreDir.textContent = "Detecting...";
      dom.saveSnapshotsEmptyState.hidden = false;
      dom.saveSnapshotsEmptyState.textContent = "Loading save snapshots...";
    }
    dom.saveSnapshotsCloudWarning.hidden = true;
    dom.saveSnapshotsCloudWarning.replaceChildren();
    dom.saveSnapshotsTbody.replaceChildren();
  } else {
    const snapshots = Array.isArray(status.snapshots) ? status.snapshots : [];
    const countLabel = snapshots.length === 1 ? "1 snapshot" : snapshots.length + " snapshots";
    setPill(dom.saveSnapshotsCountBadge, countLabel, snapshots.length > 0 ? "ok" : "info");
    dom.saveSnapshotsLiveDir.textContent =
      status.liveSaveDir +
      " (" +
      status.liveFileCount +
      (status.liveFileCount === 1 ? " file, " : " files, ") +
      formatBytes(status.liveTotalBytes) +
      ")";
    dom.saveSnapshotsStoreDir.textContent = status.snapshotsDir;

    const cloudMsg =
      status.steamCloudWarning ||
      (status.steamCloudActive
        ? "Steam Cloud (remotecache.vdf) is active for WRC 4. Close WRC 4 and Steam before restoring a save snapshot if Cloud sync conflicts occur."
        : null);
    if (cloudMsg) {
      dom.saveSnapshotsCloudWarning.hidden = false;
      dom.saveSnapshotsCloudWarning.replaceChildren(
        buildBannerElement({
          tone: "warn",
          title: "Steam Cloud active",
          text: cloudMsg,
        })
      );
    } else {
      dom.saveSnapshotsCloudWarning.hidden = true;
      dom.saveSnapshotsCloudWarning.replaceChildren();
    }

    if (snapshots.length === 0) {
      dom.saveSnapshotsTbody.replaceChildren();
      dom.saveSnapshotsEmptyState.hidden = false;
      dom.saveSnapshotsEmptyState.textContent =
        "No save snapshots yet. Create a snapshot to back up your current WRC 4 save folder.";
    } else {
      dom.saveSnapshotsEmptyState.hidden = true;
      dom.saveSnapshotsEmptyState.textContent = "";

      const rows = snapshots.map((snap) => {
        const tr = document.createElement("tr");

        const nameTd = document.createElement("td");
        nameTd.appendChild(el("div", "", snap.label || snap.id));
        const metaText = snap.fileCount + (snap.fileCount === 1 ? " file" : " files");
        nameTd.appendChild(el("div", "caption-text tabular-nums", metaText));
        tr.appendChild(nameTd);

        const timeTd = el("td", "tabular-nums", formatLocalTimestamp(snap.createdAtUtc));
        timeTd.title = "UTC: " + snap.createdAtUtc;
        tr.appendChild(timeTd);

        tr.appendChild(el("td", "mono tabular-nums", formatBytes(snap.totalBytes)));

        const actionsTd = document.createElement("td");
        const actionsWrap = el("div", "snapshot-actions");

        const restoreBtn = el("button", "btn btn-secondary", "Restore");
        restoreBtn.type = "button";
        restoreBtn.disabled = busy;
        restoreBtn.setAttribute("aria-label", "Restore snapshot " + (snap.label || snap.id));
        restoreBtn.addEventListener("click", () => {
          void handleRestoreSaveSnapshot(snap, restoreBtn);
        });

        const deleteBtn = el("button", "btn btn-danger", "Delete");
        deleteBtn.type = "button";
        deleteBtn.disabled = busy;
        deleteBtn.setAttribute("aria-label", "Delete snapshot " + (snap.label || snap.id));
        deleteBtn.addEventListener("click", () => {
          void handleDeleteSaveSnapshot(snap, deleteBtn);
        });

        actionsWrap.appendChild(restoreBtn);
        actionsWrap.appendChild(deleteBtn);
        actionsTd.appendChild(actionsWrap);
        tr.appendChild(actionsTd);

        return tr;
      });

      dom.saveSnapshotsTbody.replaceChildren(...rows);
    }
  }

  dom.saveSnapshotLabel.disabled = busy || envFailed;
  dom.btnCreateSaveSnapshot.disabled = busy || envFailed || !status || status.liveFileCount === 0;
  setButtonText(
    dom.btnCreateSaveSnapshot,
    state.busy.saveSnapshot ? "Working..." : "Create snapshot"
  );
  renderNoticeSlot(dom.saveSnapshotsNotice, state.notices.saveSnapshots);
}

export async function handleFirewallToggle(enable: boolean): Promise<void> {
  if (hasAnyBusyOperation(state) || (enable && (!state.env || !state.env.gameDir))) {
    return;
  }

  state.busy.firewall = true;
  state.busy.firewallAction = enable ? "enable" : "disable";
  state.notices.firewall = null;
  emitChange();

  try {
    state.firewall = await api.applyFirewallRules(enable);
    state.errors.firewall = null;
    state.notices.firewall = {
      tone: "ok",
      title: enable ? "Outbound firewall block enabled" : "Outbound firewall block removed",
      text: enable
        ? "Windows Firewall now blocks outbound WRC4.exe traffic."
        : "Removed WRC4-Launcher outbound firewall rule.",
      detail: null,
    };
  } catch (rawErr) {
    const err = normalizeError(rawErr);
    if (err.code === "FIREWALL_ELEVATION_CANCELLED") {
      state.notices.firewall = {
        tone: "info",
        title: "UAC cancelled",
        text: "UAC prompt was cancelled. Firewall rules were not changed.",
        detail: null,
      };
    } else if (err.code === "FIREWALL_ACCESS_DENIED") {
      state.notices.firewall = {
        tone: "warn",
        title: "Elevation denied",
        text: "Administrator permission is required to modify Windows Firewall rules.",
        detail: err.detail || err.message,
      };
    } else {
      state.notices.firewall = {
        tone: "err",
        title: "Firewall update failed (" + err.code + ")",
        text: err.message,
        detail: err.detail,
      };
    }
  } finally {
    state.busy.firewall = false;
    state.busy.firewallAction = null;
    emitChange();
  }
}

export async function handleToggleAsiSkipDialog(event?: Event): Promise<void> {
  if (hasAnyBusyOperation(state) || !state.asi || state.asi.state !== "InstalledManaged") {
    return;
  }
  const dom = getDom();
  const sourceInput =
    event && event.currentTarget instanceof HTMLInputElement
      ? event.currentTarget
      : dom.asiSkipDialogToggle;
  const desired = Boolean(sourceInput.checked);
  state.busy.asi = true;
  state.notices.asi = null;
  emitChange();

  try {
    const saved = await api.setSkipStockDialog(desired);
    state.asi.skipStockDialog = Boolean(saved);
    state.notices.asi = {
      tone: "ok",
      title: saved ? "Stock dialog bypass enabled" : "Stock dialog bypass disabled",
      text: saved
        ? "WRC4_LAUNCHER_SKIP_DIALOG=1 will be injected when launching from this launcher."
        : "WRC 4 will show the stock setup dialog on launch.",
    };
  } catch (rawErr) {
    const err = normalizeError(rawErr);
    state.notices.asi = {
      tone: "err",
      title: "Could not update dialog bypass (" + err.code + ")",
      text: err.message,
      detail: err.detail,
    };
  } finally {
    state.busy.asi = false;
    emitChange();
  }
}

export interface DeployAsiOptions {
  requireConsent?: boolean;
  autoEnableSkip?: boolean;
}

export async function handleDeployAsi(options?: DeployAsiOptions): Promise<void> {
  if (hasAnyBusyOperation(state) || !state.env || !state.env.gameDir) {
    return;
  }
  const triggerEl = document.activeElement instanceof HTMLElement ? document.activeElement : null;
  const requireConsent = Boolean(options && options.requireConsent);
  const autoEnableSkip = Boolean(options && options.autoEnableSkip);

  if (requireConsent) {
    const consented = await openAsiConsentDialog(triggerEl);
    if (!consented) {
      return;
    }
  }

  state.busy.asi = true;
  state.notices.asi = null;
  emitChange();

  try {
    try {
      state.asi = await api.deployAsiProxy(false);
    } catch (rawErr) {
      const err = normalizeError(rawErr);
      if (err.code !== "ASI_CONFLICT") {
        throw rawErr;
      }
      const confirmed = await openConfirmDialog({
        title: "Replace unrecognized version.dll?",
        description:
          "An existing version.dll not managed by WRC 4 Launcher was detected. Replacing it backs up the original to _wrc4_launcher\\unknown_version.dll.bak.",
        confirmLabel: "Backup & Replace",
        danger: true,
        returnFocusTo: triggerEl,
      });
      if (!confirmed) {
        return;
      }
      state.asi = await api.deployAsiProxy(true);
    }

    let skipToggleError: ErrorPayload | null = null;
    if (autoEnableSkip) {
      try {
        const saved = await api.setSkipStockDialog(true);
        state.asi.skipStockDialog = Boolean(saved);
      } catch (rawSkipErr) {
        skipToggleError = normalizeError(rawSkipErr);
      }
    }

    if (skipToggleError) {
      state.notices.asi = {
        tone: "warn",
        title: "version.dll installed, but failed to enable dialog bypass",
        text:
          (state.asi.backupExists
            ? "Managed version.dll installed (previous file backed up to _wrc4_launcher\\unknown_version.dll.bak). "
            : "Managed version.dll installed. ") + skipToggleError.message,
        detail: skipToggleError.detail,
      };
    } else {
      state.notices.asi = {
        tone: "ok",
        title: autoEnableSkip ? "version.dll installed and enabled" : "version.dll installed",
        text: state.asi.backupExists
          ? "Managed version.dll installed. Previous version.dll was backed up to _wrc4_launcher\\unknown_version.dll.bak."
          : autoEnableSkip
            ? "Managed version.dll installed and stock dialog bypass enabled."
            : "Managed version.dll installed.",
      };
    }
  } catch (rawErr) {
    const err = normalizeError(rawErr);
    state.notices.asi = {
      tone: "err",
      title: "ASI install failed (" + err.code + ")",
      text: err.message,
      detail: err.detail,
    };
  } finally {
    state.busy.asi = false;
    emitChange();
    restoreFocusIfLost(triggerEl);
  }
}

export async function handleRemoveAsi(): Promise<void> {
  if (hasAnyBusyOperation(state) || !state.env || !state.env.gameDir) {
    return;
  }
  const triggerEl = document.activeElement instanceof HTMLElement ? document.activeElement : null;
  state.busy.asi = true;
  state.notices.asi = null;
  emitChange();

  try {
    try {
      state.asi = await api.removeAsiProxy(false);
    } catch (rawErr) {
      const err = normalizeError(rawErr);
      if (err.code !== "ASI_CONFLICT") {
        throw rawErr;
      }
      const confirmed = await openConfirmDialog({
        title: "Delete unrecognized version.dll?",
        description:
          "The version.dll in your game folder is not managed by WRC 4 Launcher. Removing it will back up the file to _wrc4_launcher\\unknown_version.dll.bak before deleting it.",
        confirmLabel: "Backup & Delete",
        danger: true,
        returnFocusTo: triggerEl,
      });
      if (!confirmed) {
        return;
      }
      state.asi = await api.removeAsiProxy(true);
    }
    state.notices.asi = {
      tone: "ok",
      title: "version.dll removed",
      text: "Removed version.dll and disabled stock dialog bypass.",
    };
  } catch (rawErr) {
    const err = normalizeError(rawErr);
    if (err.code !== "ASI_CONFLICT") {
      try {
        state.asi = await api.getAsiStatus();
      } catch {
        // Keep previous UI state if re-probing fails.
      }
    }
    state.notices.asi = {
      tone: "err",
      title: "ASI removal failed (" + err.code + ")",
      text: err.message,
      detail: err.detail,
    };
  } finally {
    state.busy.asi = false;
    emitChange();
    restoreFocusIfLost(triggerEl);
  }
}

export async function handlePostLaunchBehaviorChange(
  behavior: PostLaunchBehavior
): Promise<void> {
  if (hasAnyBusyOperation(state)) {
    return;
  }

  const prevBehavior = state.postLaunchBehavior;
  state.postLaunchBehavior = behavior;
  state.busy.postLaunch = true;
  state.notices.postLaunch = null;
  emitChange();

  try {
    state.postLaunchBehavior = await api.setPostLaunchBehavior(behavior);
    if (state.env) {
      state.env.postLaunchBehavior = state.postLaunchBehavior;
    }
  } catch (rawErr) {
    state.postLaunchBehavior = prevBehavior;
    const err = normalizeError(rawErr);
    state.notices.postLaunch = {
      tone: "err",
      title: "Could not save launcher behavior (" + err.code + ")",
      text: err.message,
      detail: err.detail,
    };
  } finally {
    state.busy.postLaunch = false;
    emitChange();
  }
}

export async function handleCreateSaveSnapshot(useEmptyLabel: boolean): Promise<void> {
  if (hasAnyBusyOperation(state) || isEnvFailed(state)) {
    return;
  }

  const dom = getDom();
  const label = useEmptyLabel ? "" : dom.saveSnapshotLabel.value.trim();
  state.busy.saveSnapshot = true;
  state.notices.saveSnapshots = null;
  emitChange();

  try {
    state.saveSnapshots = await api.createSaveSnapshot(label || null);
    state.errors.saveSnapshots = null;
    if (!useEmptyLabel) {
      dom.saveSnapshotLabel.value = "";
    }
    state.notices.saveSnapshots = {
      tone: "ok",
      title: "Save snapshot created",
      text: label ? 'Created snapshot "' + label + '".' : "Created new save snapshot.",
      detail: null,
    };
  } catch (rawErr) {
    const err = normalizeError(rawErr);
    state.notices.saveSnapshots = {
      tone: "err",
      title: "Could not create snapshot (" + err.code + ")",
      text: err.message,
      detail: err.detail,
    };
    if (state.activeView === "system") {
      revealNoticeSlot(dom.saveSnapshotsNotice);
    }
  } finally {
    state.busy.saveSnapshot = false;
    emitChange();
    restoreFocusIfLost(
      state.activeView === "play" ? dom.btnPlayBackupNow : dom.btnCreateSaveSnapshot
    );
  }
}

export async function handleRestoreSaveSnapshot(
  snapshot: SaveSnapshotInfo,
  triggerEl: HTMLElement | null
): Promise<void> {
  if (hasAnyBusyOperation(state) || isEnvFailed(state) || !snapshot) {
    return;
  }

  const dom = getDom();
  const snapName = snapshot.label || snapshot.id;
  const confirmed = await openConfirmDialog({
    title: "Restore save snapshot?",
    description:
      'Restoring "' +
      snapName +
      '" replaces the current files in your live WRC 4 save folder. Close WRC 4 before restoring.',
    confirmLabel: "Restore snapshot",
    danger: true,
    returnFocusTo: triggerEl,
  });
  if (!confirmed) {
    return;
  }

  state.busy.saveSnapshot = true;
  state.notices.saveSnapshots = null;
  emitChange();

  try {
    state.saveSnapshots = await api.restoreSaveSnapshot(snapshot.id);
    state.errors.saveSnapshots = null;
    state.notices.saveSnapshots = {
      tone: "ok",
      title: "Save snapshot restored",
      text: 'Restored "' + snapName + '" to the live save folder.',
      detail: null,
    };
  } catch (rawErr) {
    const err = normalizeError(rawErr);
    state.notices.saveSnapshots = {
      tone: "err",
      title: "Could not restore snapshot (" + err.code + ")",
      text: err.message,
      detail: err.detail,
    };
    revealNoticeSlot(dom.saveSnapshotsNotice);
  } finally {
    state.busy.saveSnapshot = false;
    emitChange();
    restoreFocusIfLost(dom.btnCreateSaveSnapshot);
  }
}

export async function handleDeleteSaveSnapshot(
  snapshot: SaveSnapshotInfo,
  triggerEl: HTMLElement | null
): Promise<void> {
  if (hasAnyBusyOperation(state) || isEnvFailed(state) || !snapshot) {
    return;
  }

  const dom = getDom();
  const snapName = snapshot.label || snapshot.id;
  const confirmed = await openConfirmDialog({
    title: "Delete save snapshot?",
    description:
      'Permanently delete snapshot "' +
      snapName +
      '"? This cannot be undone and does not modify your live save folder.',
    confirmLabel: "Delete snapshot",
    danger: true,
    returnFocusTo: triggerEl,
  });
  if (!confirmed) {
    return;
  }

  state.busy.saveSnapshot = true;
  state.notices.saveSnapshots = null;
  emitChange();

  try {
    state.saveSnapshots = await api.deleteSaveSnapshot(snapshot.id);
    state.errors.saveSnapshots = null;
    state.notices.saveSnapshots = {
      tone: "ok",
      title: "Save snapshot deleted",
      text: 'Deleted snapshot "' + snapName + '".',
      detail: null,
    };
  } catch (rawErr) {
    const err = normalizeError(rawErr);
    state.notices.saveSnapshots = {
      tone: "err",
      title: "Could not delete snapshot (" + err.code + ")",
      text: err.message,
      detail: err.detail,
    };
    revealNoticeSlot(dom.saveSnapshotsNotice);
  } finally {
    state.busy.saveSnapshot = false;
    emitChange();
    restoreFocusIfLost(dom.btnCreateSaveSnapshot);
  }
}

export async function handleLaunchWrc4(): Promise<void> {
  if (hasAnyBusyOperation(state) || !state.env || !state.env.gameDir) {
    return;
  }

  state.busy.launch = true;
  state.launchResult = null;
  state.notices.launch = null;
  emitChange();

  let launchSucceeded = false;
  try {
    const result = await api.launchWrc4(state.affinityMode);
    state.launchResult = result;
    if (state.env) {
      state.env.steamRunning = true;
    }
    launchSucceeded = true;
  } catch (rawErr) {
    const err = normalizeError(rawErr);
    state.launchResult = null;
    state.notices.launch = {
      code: err.code,
      text:
        err.code === "STEAM_NOT_RUNNING"
          ? "Start Steam and sign in before launching WRC 4."
          : err.message,
      detail: err.detail,
    };
  } finally {
    state.busy.launch = false;
    emitChange();
  }

  if (launchSucceeded && state.postLaunchBehavior !== "KeepOpen") {
    try {
      await api.applyPostLaunchBehavior();
    } catch (rawErr) {
      const err = normalizeError(rawErr);
      state.notices.postLaunch = {
        tone: "warn",
        title: "Post-launch window action failed (" + err.code + ")",
        text: err.message,
        detail: err.detail,
      };
      if (state.activeView !== "system") {
        const pidPrefix = state.launchResult ? "Launched PID " + state.launchResult.pid + ". " : "";
        state.notices.launch = {
          tone: "warn",
          code: err.code,
          text: pidPrefix + "Post-launch window action failed (" + err.code + "): " + err.message,
          detail: err.detail,
        };
      }
      emitChange();
    }
  }
}
