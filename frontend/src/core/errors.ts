import type { ErrorPayload } from "../ipc/types.ts";

const FALLBACK_ERROR_MESSAGE = "Unexpected error occurred.";

function isErrorLikeObject(value: unknown): value is {
  code: string;
  message: string;
  detail?: unknown;
  recoverable?: unknown;
} {
  return (
    typeof value === "object" &&
    value !== null &&
    "code" in value &&
    "message" in value &&
    typeof value.code === "string" &&
    value.code.trim().length > 0 &&
    typeof value.message === "string"
  );
}

function normalizeDetail(detail: unknown): string | null {
  if (detail === undefined || detail === null) {
    return null;
  }
  const trimmed = String(detail).trim();
  return trimmed.length > 0 ? trimmed : null;
}

export function normalizeError(err: unknown): ErrorPayload {
  if (isErrorLikeObject(err)) {
    return {
      code: err.code.trim(),
      message: err.message.trim().length > 0 ? err.message : FALLBACK_ERROR_MESSAGE,
      detail: normalizeDetail(err.detail),
      recoverable: err.recoverable !== false,
    };
  }
  if (typeof err === "string") {
    return {
      code: "IPC_ERROR",
      message: err.trim().length > 0 ? err : FALLBACK_ERROR_MESSAGE,
      detail: null,
      recoverable: true,
    };
  }
  const rawMessage =
    typeof err === "object" && err !== null && "message" in err && err.message !== undefined && err.message !== null
      ? String(err.message)
      : "";
  const message = rawMessage.trim().length > 0 ? rawMessage : FALLBACK_ERROR_MESSAGE;
  return {
    code: "IPC_ERROR",
    message,
    detail: null,
    recoverable: true,
  };
}
