import { getDom } from "./cache.ts";
import { state } from "../state/store.ts";
import type { NoticeBanner, PillTone } from "../ipc/types.ts";

export type FocusTarget =
  | HTMLElement
  | null
  | undefined
  | (() => HTMLElement | null | undefined);

export function el<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  className?: string | null,
  text?: string | number | null
): HTMLElementTagNameMap[K] {
  const node = document.createElement(tag);
  if (className) {
    node.className = className;
  }
  if (text !== undefined && text !== null) {
    node.textContent = String(text);
  }
  return node;
}

export function createPill(text: string, tone?: PillTone): HTMLSpanElement {
  return el("span", "pill pill-" + (tone || "muted"), text);
}

export function setPill(
  pillEl: HTMLElement | null | undefined,
  text: string,
  tone?: PillTone
): void {
  if (!pillEl) {
    return;
  }
  const nextClass = "pill pill-" + (tone || "muted");
  if (pillEl.className !== nextClass) {
    pillEl.className = nextClass;
  }
  if (pillEl.textContent !== text) {
    pillEl.textContent = text;
  }
}

export function setButtonText(buttonEl: HTMLElement | null | undefined, text: string): void {
  if (!buttonEl) {
    return;
  }
  const labelEl = buttonEl.querySelector(".btn-label, span");
  if (labelEl) {
    labelEl.textContent = text;
  } else {
    buttonEl.textContent = text;
  }
}

export function buildBannerElement(notice: NoticeBanner): HTMLDivElement {
  const banner = el("div", "banner banner-" + (notice.tone || "info"));
  const body = el("div", "banner-body");

  if (notice.title) {
    body.appendChild(el("div", "banner-title", notice.title));
  }
  if (notice.text) {
    body.appendChild(el("div", "banner-text", notice.text));
  }
  if (notice.detail) {
    body.appendChild(el("div", "banner-detail", notice.detail));
  }
  banner.appendChild(body);

  const actionList = Array.isArray(notice.actions)
    ? notice.actions.filter((item) => Boolean(item && item.label && typeof item.onClick === "function"))
    : [];
  if (actionList.length > 0) {
    const actions = el("div", "banner-actions");
    for (const item of actionList) {
      const btn = el(
        "button",
        item.variant === "danger" ? "btn btn-danger" : "btn btn-secondary",
        item.label
      );
      btn.type = "button";
      btn.disabled = Boolean(item.disabled);
      btn.addEventListener("click", item.onClick);
      actions.appendChild(btn);
    }
    banner.appendChild(actions);
  } else if (notice.actionLabel && typeof notice.onAction === "function") {
    const actions = el("div", "banner-actions");
    const btn = el("button", "btn btn-secondary", notice.actionLabel);
    btn.type = "button";
    btn.disabled = Boolean(notice.actionDisabled);
    btn.addEventListener("click", notice.onAction);
    actions.appendChild(btn);
    banner.appendChild(actions);
  }

  return banner;
}

export function renderNoticeSlot(
  slotEl: HTMLElement | null | undefined,
  notice: NoticeBanner | null | undefined
): void {
  if (!slotEl) {
    return;
  }
  if (!notice) {
    slotEl.replaceChildren();
    return;
  }
  slotEl.replaceChildren(buildBannerElement(notice));
}

export function setSelectValueWithFallback(
  selectEl: HTMLSelectElement,
  rawValue: string | number,
  formatCustomLabel?: (value: string) => string
): void {
  const value = String(rawValue);
  for (const staleOption of selectEl.querySelectorAll('option[data-custom="true"]')) {
    staleOption.remove();
  }
  const hasOption = Array.from(selectEl.options).some((opt) => opt.value === value);
  if (!hasOption) {
    const label =
      typeof formatCustomLabel === "function" ? formatCustomLabel(value) : "Custom (" + value + ")";
    const customOption = el("option", null, label);
    customOption.value = value;
    customOption.dataset.custom = "true";
    selectEl.appendChild(customOption);
  }
  selectEl.value = value;
}

export function prefersReducedMotion(): boolean {
  return (
    typeof window.matchMedia === "function" &&
    window.matchMedia("(prefers-reduced-motion: reduce)").matches
  );
}

export function revealNoticeSlot(slotEl: HTMLElement | null | undefined): void {
  if (!slotEl || slotEl.closest("[hidden]") || typeof slotEl.scrollIntoView !== "function") {
    return;
  }
  slotEl.scrollIntoView({
    behavior: prefersReducedMotion() ? "auto" : "smooth",
    block: "nearest",
  });
}

function isControlDisabled(node: Element): boolean {
  return "disabled" in node && Boolean(node.disabled);
}

export function openAncestorDetails(node: Element | null | undefined): void {
  let cursor: Element | null = node ?? null;
  while (cursor) {
    const details = cursor.closest("details");
    if (!(details instanceof HTMLDetailsElement)) {
      break;
    }
    details.open = true;
    cursor = details.parentElement;
  }
}

function isInsideClosedDetails(node: HTMLElement): boolean {
  let current: HTMLElement | null = node;
  while (current) {
    const parent: Element | null = current.parentElement;
    if (!parent) {
      return false;
    }
    const details: HTMLDetailsElement | null = parent.closest("details");
    if (!(details instanceof HTMLDetailsElement)) {
      return false;
    }
    if (!details.open) {
      const isDirectSummary =
        current.tagName === "SUMMARY" && current.parentElement === details;
      if (!isDirectSummary) {
        return true;
      }
    }
    current = details;
  }
  return false;
}

export function isElementFocusable(node: Element | null | undefined): node is HTMLElement {
  return Boolean(
    node instanceof HTMLElement &&
      node.isConnected &&
      !isControlDisabled(node) &&
      !node.hidden &&
      !node.closest("[hidden]") &&
      !isInsideClosedDetails(node)
  );
}

export function resolvePlayRendererFocus(preferredEl?: Element | null): HTMLElement | null {
  if (isElementFocusable(preferredEl)) {
    return preferredEl;
  }
  if (state.activeView !== "play") {
    return null;
  }
  const dom = getDom();
  const stripBtn = dom.playRendererStrip.querySelector("button:not(:disabled)");
  if (isElementFocusable(stripBtn)) {
    return stripBtn;
  }
  const intent = state.playRendererIntent;
  const intentBtn =
    intent === "dxvk"
      ? dom.playSegDxvk
      : intent === "native"
        ? dom.playSegNative
        : intent === "dgvoodoo"
          ? dom.playSegDgVoodoo
          : null;
  if (isElementFocusable(intentBtn)) {
    return intentBtn;
  }
  return (
    dom.playRendererButtons.find(
      (btn) => btn.classList.contains("is-active") && isElementFocusable(btn)
    ) ??
    dom.playRendererButtons.find((btn) => isElementFocusable(btn)) ??
    null
  );
}

export function restoreFocusIfLost(triggerEl: FocusTarget): void {
  const dom = getDom();
  const active = document.activeElement;
  if (active === document.body || active === dom.viewTitle || !active || !active.isConnected) {
    const resolved = typeof triggerEl === "function" ? triggerEl() : triggerEl;
    if (isElementFocusable(resolved)) {
      resolved.focus();
    } else if (dom.viewTitle) {
      dom.viewTitle.focus();
    }
  }
}

export interface ConfirmDialogOptions {
  title?: string;
  description?: string;
  bullets?: readonly (string | null | undefined | false)[];
  cancelLabel?: string;
  confirmLabel?: string;
  danger?: boolean;
  returnFocusTo?: FocusTarget;
}

export function openConfirmDialog(options: ConfirmDialogOptions): Promise<boolean> {
  return new Promise((resolve) => {
    const dom = getDom();
    const dialog = dom.confirmDialog;
    const returnFocusTo: FocusTarget =
      options.returnFocusTo !== undefined
        ? options.returnFocusTo
        : document.activeElement instanceof HTMLElement
          ? document.activeElement
          : null;
    let settled = false;
    let backdropPointerDown = false;

    dom.dialogTitle.textContent = options.title || "Confirm action";
    dom.dialogDesc.textContent = options.description || "";

    const bullets = Array.isArray(options.bullets)
      ? options.bullets.filter((line): line is string => Boolean(line))
      : [];
    if (bullets.length > 0) {
      dom.dialogBullets.hidden = false;
      dom.dialogBullets.replaceChildren(...bullets.map((line) => el("li", "", line)));
    } else {
      dom.dialogBullets.hidden = true;
      dom.dialogBullets.replaceChildren();
    }
    dialog.setAttribute("aria-describedby", bullets.length > 0 ? "dialog-desc dialog-bullets" : "dialog-desc");

    setButtonText(dom.dialogCancelBtn, options.cancelLabel || "Cancel");
    setButtonText(dom.dialogConfirmBtn, options.confirmLabel || "Confirm");
    dom.dialogConfirmBtn.className = options.danger ? "btn btn-danger" : "btn btn-primary";

    function finish(result: boolean): void {
      if (settled) {
        return;
      }
      settled = true;
      dialog.removeEventListener("cancel", onCancel);
      dialog.removeEventListener("pointerdown", onPointerDown);
      dialog.removeEventListener("click", onBackdropClick);
      dom.dialogCancelBtn.removeEventListener("click", onCancelBtn);
      dom.dialogConfirmBtn.removeEventListener("click", onConfirmBtn);
      if (dialog.open) {
        dialog.close();
      }
      resolve(result);
      if (!result) {
        const resolvedFocus =
          typeof returnFocusTo === "function" ? returnFocusTo() : returnFocusTo;
        if (isElementFocusable(resolvedFocus)) {
          resolvedFocus.focus();
        }
      }
    }

    function onCancel(event: Event): void {
      event.preventDefault();
      finish(false);
    }

    function onPointerDown(event: PointerEvent): void {
      backdropPointerDown = event.target === dialog;
    }

    function onBackdropClick(event: MouseEvent): void {
      if (backdropPointerDown && event.target === dialog) {
        finish(false);
      }
      backdropPointerDown = false;
    }

    function onCancelBtn(): void {
      finish(false);
    }

    function onConfirmBtn(): void {
      finish(true);
    }

    dialog.addEventListener("cancel", onCancel);
    dialog.addEventListener("pointerdown", onPointerDown);
    dialog.addEventListener("click", onBackdropClick);
    dom.dialogCancelBtn.addEventListener("click", onCancelBtn);
    dom.dialogConfirmBtn.addEventListener("click", onConfirmBtn);

    dialog.showModal();
  });
}

export function openAsiConsentDialog(triggerEl?: FocusTarget): Promise<boolean> {
  return openConfirmDialog({
    title: "Set up stock dialog bypass (version.dll)?",
    description:
      "This installs an embedded version.dll proxy into your WRC 4 folder so the launcher can skip the stock setup popup when starting the game.",
    bullets: [
      "Embedded in this launcher build with no internet download required.",
      "Only injects WRC4_LAUNCHER_SKIP_DIALOG=1 when launched from WRC 4 Launcher.",
      "Windows Defender or antivirus software may occasionally flag unsigned proxy DLLs as false positives.",
      "You can disable or remove version.dll anytime from System.",
    ],
    confirmLabel: "Install & Enable",
    cancelLabel: "Cancel",
    danger: false,
    returnFocusTo: triggerEl,
  });
}
