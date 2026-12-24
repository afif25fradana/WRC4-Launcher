import type { ErrorPayload } from "../ipc/types.ts";

export function normalizeLegacyTabText(text: string): string {
  return String(text)
    .replace(/\bin Tab 03\./gi, "in Video & Audio.")
    .replace(/\bTab 03\b/gi, "Video & Audio")
    .replace(/\b04 Mod Staging\b/gi, "Mods")
    .replace(/\b05 Game Tweaks\b/gi, "Tweaks");
}

function isErrorLikeObject(value: unknown): value is {
  code: unknown;
  message: unknown;
  detail?: unknown;
  recoverable?: unknown;
} {
  return typeof value === "object" && value !== null && "code" in value && "message" in value;
}

export function normalizeError(err: unknown): ErrorPayload {
  if (isErrorLikeObject(err)) {
    return {
      code: String(err.code),
      message: normalizeLegacyTabText(String(err.message)),
      detail: err.detail ? normalizeLegacyTabText(String(err.detail)) : null,
      recoverable: err.recoverable !== false,
    };
  }
  if (typeof err === "string") {
    return {
      code: "IPC_ERROR",
      message: normalizeLegacyTabText(err),
      detail: null,
      recoverable: true,
    };
  }
  const message =
    typeof err === "object" && err !== null && "message" in err && err.message
      ? normalizeLegacyTabText(String(err.message))
      : "Unexpected error occurred.";
  return {
    code: "IPC_ERROR",
    message,
    detail: null,
    recoverable: true,
  };
}
