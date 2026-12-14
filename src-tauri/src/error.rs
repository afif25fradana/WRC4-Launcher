use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ErrorCode {
    GameNotFound,
    InvalidGameDir,
    ConfigNotFound,
    ConfigParseFailed,
    ConfigWriteFailed,
    NetworkFailed,
    HashMismatch,
    ArchiveInvalid,
    WrapperConflict,
    VulkanUnavailable,
    VulkanProbeFailed,
    FirewallAccessDenied,
    FirewallElevationCancelled,
    FirewallUpdateFailed,
    SteamNotRunning,
    StagingVanillaMismatch,
    StagingConflict,
    StagingIoFailed,
    GameRunning,
    Win32ApiError,
    NotFound,
    AsiConflict,
    AsiUnavailable,
    SaveSnapshotInvalid,
    SaveSnapshotIoFailed,
    MixPatchFailed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ErrorPayload {
    pub code: ErrorCode,
    pub message: String,
    pub detail: Option<String>,
    pub recoverable: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("{message}")]
pub struct LauncherError {
    pub code: ErrorCode,
    pub message: String,
    pub detail: Option<String>,
    pub recoverable: bool,
}

impl LauncherError {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            detail: None,
            recoverable: true,
        }
    }

    pub fn with_detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    pub fn with_recoverable(mut self, recoverable: bool) -> Self {
        self.recoverable = recoverable;
        self
    }

    pub fn to_payload(&self) -> ErrorPayload {
        ErrorPayload {
            code: self.code,
            message: self.message.clone(),
            detail: self.detail.clone(),
            recoverable: self.recoverable,
        }
    }
}

impl Serialize for LauncherError {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        self.to_payload().serialize(serializer)
    }
}

#[cfg(test)]
mod tests {
    use super::{ErrorCode, LauncherError};
    use serde_json::json;

    #[test]
    fn all_error_codes_serialize_screaming_snake_case() {
        let cases = [
            (ErrorCode::GameNotFound, "GAME_NOT_FOUND"),
            (ErrorCode::InvalidGameDir, "INVALID_GAME_DIR"),
            (ErrorCode::ConfigNotFound, "CONFIG_NOT_FOUND"),
            (ErrorCode::ConfigParseFailed, "CONFIG_PARSE_FAILED"),
            (ErrorCode::ConfigWriteFailed, "CONFIG_WRITE_FAILED"),
            (ErrorCode::NetworkFailed, "NETWORK_FAILED"),
            (ErrorCode::HashMismatch, "HASH_MISMATCH"),
            (ErrorCode::ArchiveInvalid, "ARCHIVE_INVALID"),
            (ErrorCode::WrapperConflict, "WRAPPER_CONFLICT"),
            (ErrorCode::VulkanUnavailable, "VULKAN_UNAVAILABLE"),
            (ErrorCode::VulkanProbeFailed, "VULKAN_PROBE_FAILED"),
            (ErrorCode::FirewallAccessDenied, "FIREWALL_ACCESS_DENIED"),
            (
                ErrorCode::FirewallElevationCancelled,
                "FIREWALL_ELEVATION_CANCELLED",
            ),
            (ErrorCode::FirewallUpdateFailed, "FIREWALL_UPDATE_FAILED"),
            (ErrorCode::SteamNotRunning, "STEAM_NOT_RUNNING"),
            (
                ErrorCode::StagingVanillaMismatch,
                "STAGING_VANILLA_MISMATCH",
            ),
            (ErrorCode::StagingConflict, "STAGING_CONFLICT"),
            (ErrorCode::StagingIoFailed, "STAGING_IO_FAILED"),
            (ErrorCode::GameRunning, "GAME_RUNNING"),
            (ErrorCode::Win32ApiError, "WIN32_API_ERROR"),
            (ErrorCode::NotFound, "NOT_FOUND"),
            (ErrorCode::AsiConflict, "ASI_CONFLICT"),
            (ErrorCode::AsiUnavailable, "ASI_UNAVAILABLE"),
            (ErrorCode::SaveSnapshotInvalid, "SAVE_SNAPSHOT_INVALID"),
            (ErrorCode::SaveSnapshotIoFailed, "SAVE_SNAPSHOT_IO_FAILED"),
            (ErrorCode::MixPatchFailed, "MIX_PATCH_FAILED"),
        ];

        for (code, expected) in cases {
            let val = serde_json::to_value(code).expect("serialize ErrorCode");
            assert_eq!(val, json!(expected));
        }
    }

    #[test]
    fn launcher_error_serializes_to_camel_case_error_payload() {
        let err = LauncherError::new(ErrorCode::VulkanUnavailable, "No Vulkan GPU detected")
            .with_detail("0 hardware physical devices")
            .with_recoverable(false);

        assert_eq!(err.to_string(), "No Vulkan GPU detected");
        let val = serde_json::to_value(&err).expect("serialize LauncherError");
        assert_eq!(
            val,
            json!({
                "code": "VULKAN_UNAVAILABLE",
                "message": "No Vulkan GPU detected",
                "detail": "0 hardware physical devices",
                "recoverable": false
            })
        );
    }

    #[test]
    fn launcher_error_without_detail_serializes_null_detail() {
        let err = LauncherError::new(ErrorCode::SteamNotRunning, "Start Steam first");
        let val = serde_json::to_value(&err).expect("serialize LauncherError");
        assert_eq!(
            val,
            json!({
                "code": "STEAM_NOT_RUNNING",
                "message": "Start Steam first",
                "detail": null,
                "recoverable": true
            })
        );
    }
}
