import { DEFAULT_WRC4_CONFIG } from "../core/constants.ts";
import {
  hasAnyBusyOperation,
  isEnvFailed,
  validateConfigValues,
  type ConfigValidationResult,
} from "../core/domain.ts";
import { normalizeError } from "../core/errors.ts";
import { getDom } from "../dom/cache.ts";
import {
  buildBannerElement,
  renderNoticeSlot,
  revealNoticeSlot,
  setButtonText,
  setPill,
  setSelectValueWithFallback,
} from "../dom/helpers.ts";
import { api } from "../ipc/client.ts";
import { emitChange, state } from "../state/store.ts";
import { switchView } from "../views/shell.ts";

export type ConfigFormField =
  | "readOnly"
  | "width"
  | "height"
  | "refreshRate"
  | "videoDeviceId"
  | "multisampleQuality"
  | "languageId"
  | "wideScreen"
  | "windowed"
  | "tripleMonitor"
  | "vSync"
  | "audioDeviceId"
  | "voices"
  | "speakers"
  | "mute";

export function syncConfigFormFromDraft(fields?: readonly ConfigFormField[]): void {
  const dom = getDom();
  const d = state.configDraft;
  const shouldSync = (name: ConfigFormField): boolean => !fields || fields.includes(name);
  if (shouldSync("readOnly")) dom.cfgReadOnly.checked = Boolean(state.configReadOnlyDraft);
  if (shouldSync("width")) dom.cfgWidth.value = String(d.width);
  if (shouldSync("height")) dom.cfgHeight.value = String(d.height);
  if (shouldSync("refreshRate")) dom.cfgRefreshRate.value = String(d.refreshRate);
  if (shouldSync("videoDeviceId")) dom.cfgVideoDevice.value = String(d.videoDeviceId);
  if (shouldSync("multisampleQuality")) {
    setSelectValueWithFallback(dom.cfgMultisample, d.multisampleQuality, (v) => "Custom (" + v + ")");
  }
  if (shouldSync("languageId")) {
    setSelectValueWithFallback(dom.cfgLanguageId, d.languageId, (v) => "Custom (ID " + v + ")");
  }
  if (shouldSync("wideScreen")) dom.cfgWideScreen.checked = Boolean(d.wideScreen);
  if (shouldSync("windowed")) dom.cfgWindowed.checked = Boolean(d.windowed);
  if (shouldSync("tripleMonitor")) dom.cfgTripleMonitor.checked = Boolean(d.tripleMonitor);
  if (shouldSync("vSync")) dom.cfgVSync.checked = Boolean(d.vSync);
  if (shouldSync("audioDeviceId")) dom.cfgAudioDevice.value = String(d.audioDeviceId);
  if (shouldSync("voices")) {
    setSelectValueWithFallback(dom.cfgVoices, d.voices, (v) => "Custom (" + v + ")");
  }
  if (shouldSync("speakers")) {
    setSelectValueWithFallback(dom.cfgSpeakers, d.speakers, (v) => "Custom (" + v + ")");
  }
  if (shouldSync("mute")) dom.cfgMute.checked = Boolean(d.mute);
}

export function renderConfigTuningAdvisory(): void {
  const dom = getDom();
  const msaa = Number(state.configDraft.multisampleQuality);
  const voices = Number(state.configDraft.voices);
  const reasons: string[] = [];

  if (Number.isFinite(msaa) && msaa >= 2) {
    reasons.push("MSAA (" + msaa + "x) can reduce frame pacing under DXVK compared to Off (0).");
  }
  if (Number.isFinite(voices) && voices < 32) {
    reasons.push("Voices below 32 (" + voices + ") may drop engine or co-driver audio channels.");
  }

  if (reasons.length > 0) {
    dom.configTuningAdvisory.hidden = false;
    dom.configTuningAdvisory.replaceChildren(
      buildBannerElement({
        tone: "warn",
        title: "Config.ini tuning advisory",
        text: reasons.join(" "),
      })
    );
  } else {
    dom.configTuningAdvisory.hidden = true;
    dom.configTuningAdvisory.replaceChildren();
  }
}

export function renderConfigView(): void {
  const dom = getDom();
  const env = state.env;
  const envFailed = isEnvFailed(state);
  dom.configPathText.textContent = env ? env.configPath : envFailed ? "Unavailable" : "Detecting...";

  if (!env) {
    setPill(dom.configFileBadge, envFailed ? "Unavailable" : "Pending", envFailed ? "err" : "info");
  } else if (!env.configExists) {
    setPill(dom.configFileBadge, "Will create on save", "warn");
  } else if (env.configIsReadOnly) {
    setPill(dom.configFileBadge, "Read-Only", "warn");
  } else {
    setPill(dom.configFileBadge, "Writable", "ok");
  }

  renderNoticeSlot(dom.configNoticeSlot, state.notices.config);

  const showReadOnlyWarning =
    state.configReadOnlyDraft ||
    Boolean(env && env.configIsReadOnly) ||
    Boolean(state.lastConfigSave && state.lastConfigSave.readOnlyWarning);

  if (showReadOnlyWarning) {
    const asiBypassActive = Boolean(
      state.asi && state.asi.state === "InstalledManaged" && state.asi.skipStockDialog
    );
    const customMsg =
      state.lastConfigSave && state.lastConfigSave.readOnlyWarning
        ? state.lastConfigSave.readOnlyWarning
        : asiBypassActive
          ? "Read-Only active with Stock Dialog Bypass enabled: the launcher skips the stock WRC 4 setup dialog (avoiding CANNOTSAVECONFIG) while keeping Config.ini protected from game overwrites."
          : "Read-Only active: clicking Save or Play inside the stock WRC 4 setup dialog triggers CANNOTSAVECONFIG. Use this launcher to edit settings, enable Stock Dialog Bypass in System, or uncheck Read-Only.";
    dom.configReadonlyWarning.hidden = false;
    dom.configReadonlyWarning.replaceChildren(
      buildBannerElement({
        tone: "warn",
        title: "Read-Only protection notice (CANNOTSAVECONFIG)",
        text: customMsg,
      })
    );
  } else {
    dom.configReadonlyWarning.hidden = true;
    dom.configReadonlyWarning.replaceChildren();
  }

  const cloudMsg =
    (state.lastConfigSave && state.lastConfigSave.steamCloudWarning) ||
    (env && env.steamCloudWarning) ||
    (env && env.steamCloudActive
      ? "Steam Cloud (remotecache.vdf) is active for WRC 4 and may overwrite local Config.ini changes on launch or exit."
      : null);

  if (cloudMsg) {
    dom.configCloudWarning.hidden = false;
    dom.configCloudWarning.replaceChildren(
      buildBannerElement({
        tone: "warn",
        title: "Steam Cloud active",
        text: cloudMsg,
      })
    );
  } else {
    dom.configCloudWarning.hidden = true;
    dom.configCloudWarning.replaceChildren();
  }

  renderConfigTuningAdvisory();

  const anyBusy = hasAnyBusyOperation(state);
  for (const input of [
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
  ]) {
    input.disabled = anyBusy;
  }
  dom.btnSaveConfig.disabled = anyBusy;
  setButtonText(dom.btnSaveConfig, state.busy.configSave ? "Saving Config.ini..." : "Save Config.ini");
  dom.btnResetConfig.disabled = anyBusy;
}

export function readAndValidateConfigDraft(): ConfigValidationResult {
  const dom = getDom();
  return validateConfigValues({
    width: dom.cfgWidth.value,
    height: dom.cfgHeight.value,
    refreshRate: dom.cfgRefreshRate.value,
    videoDeviceId: dom.cfgVideoDevice.value,
    multisampleQuality: dom.cfgMultisample.value,
    languageId: dom.cfgLanguageId.value,
    wideScreen: dom.cfgWideScreen.checked,
    windowed: dom.cfgWindowed.checked,
    tripleMonitor: dom.cfgTripleMonitor.checked,
    vSync: dom.cfgVSync.checked,
    audioDeviceId: dom.cfgAudioDevice.value,
    voices: dom.cfgVoices.value,
    mute: dom.cfgMute.checked,
    speakers: dom.cfgSpeakers.value,
  });
}

export async function handleSaveConfig(event?: Event): Promise<void> {
  if (event && typeof event.preventDefault === "function") {
    event.preventDefault();
  }
  if (hasAnyBusyOperation(state)) {
    return;
  }

  const dom = getDom();
  const validation = readAndValidateConfigDraft();
  if (!validation.ok) {
    state.notices.config = {
      tone: "err",
      title: "Check Config.ini values",
      text: validation.error,
      detail: null,
    };
    renderConfigView();
    if (state.activeView !== "video") {
      switchView("video", { focusView: true, sectionId: "video-config-section" });
    }
    revealNoticeSlot(dom.configNoticeSlot);
    return;
  }

  const configToSave = structuredClone(validation.config);
  state.configDraft = structuredClone(configToSave);
  state.busy.configSave = true;
  emitChange();

  try {
    const result = await api.writeConfigIni(configToSave, state.configReadOnlyDraft);
    state.config = structuredClone(configToSave);
    state.lastConfigSave = result;
    state.errors.config = null;
    if (state.env) {
      state.env.configExists = true;
      state.env.configIsReadOnly = result.isReadOnly;
    }
    state.configReadOnlyDraft = result.isReadOnly;

    let backupNote = "No backup change needed.";
    if (result.baselineBackupCreated) {
      backupNote = "Created baseline %APPDATA%\\WRC4-Launcher\\backups\\Config.ini.bak.";
    } else if (result.backupCreated) {
      backupNote = "Updated backup before writing.";
    }

    state.notices.config = {
      tone: "ok",
      title: "Config.ini saved",
      text: backupNote + (result.isReadOnly ? " Read-Only attribute enabled." : " File is writable."),
      detail: null,
    };
  } catch (rawErr) {
    const err = normalizeError(rawErr);
    state.notices.config = {
      tone: "err",
      title: "Could not save Config.ini (" + err.code + ")",
      text: err.message,
      detail: err.detail,
    };
    if (state.activeView !== "video") {
      switchView("video", { focusView: true, sectionId: "video-config-section" });
    }
    revealNoticeSlot(dom.configNoticeSlot);
  } finally {
    state.busy.configSave = false;
    emitChange();
  }
}

export function handleDiscardConfig(): void {
  if (hasAnyBusyOperation(state)) {
    return;
  }
  state.configDraft = structuredClone(state.config || DEFAULT_WRC4_CONFIG);
  state.configReadOnlyDraft = Boolean(state.env && state.env.configIsReadOnly);
  state.notices.config = {
    tone: "info",
    title: "Unsaved changes discarded",
    text: state.config
      ? "Restored values from disk Config.ini."
      : "Restored default Config.ini template values.",
    detail: null,
  };
  syncConfigFormFromDraft();
  emitChange();
}
