mod rollback;

use std::collections::HashSet;
use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::Manager;

use crate::dto::{SaveSnapshotInfo, SaveSnapshotStatus};
use crate::error::{ErrorCode, LauncherError};
use crate::game_detect;
use crate::win32_raii::{self, TempFileGuard};

use rollback::{
    SaveRestoreRollback, TempDirGuard, prune_empty_saves_subdirs, remove_dir_all_clearing_readonly,
};

pub const SNAPSHOT_SCHEMA_VERSION: u32 = 1;
pub const MAX_SNAPSHOT_FILES: usize = 256;
pub const MAX_SNAPSHOT_FILE_BYTES: u64 = 64 * 1024 * 1024;
pub const MAX_SNAPSHOT_TOTAL_BYTES: u64 = 128 * 1024 * 1024;
pub const MAX_MANIFEST_BYTES: u64 = 256 * 1024;

pub(super) static STAGING_SEQ: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveSnapshotFileEntry {
    pub relative_path: String,
    pub size_bytes: u64,
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveSnapshotManifest {
    pub schema_version: u32,
    pub id: String,
    pub label: String,
    pub created_at_utc: String,
    pub files: Vec<SaveSnapshotFileEntry>,
}

pub fn default_live_save_dir() -> Result<PathBuf, LauncherError> {
    Ok(game_detect::default_roaming_appdata_dir()?
        .join("Milestone")
        .join("WRC4"))
}

pub fn default_snapshots_dir() -> Result<PathBuf, LauncherError> {
    Ok(game_detect::default_roaming_appdata_dir()?
        .join("WRC4-Launcher")
        .join("save_snapshots"))
}

pub(crate) fn validate_save_relative_path(raw: &str) -> Result<String, LauncherError> {
    if raw.is_empty()
        || raw.contains('\\')
        || raw.contains(':')
        || raw.starts_with('/')
        || raw.ends_with('/')
    {
        return Err(LauncherError::new(
            ErrorCode::SaveSnapshotInvalid,
            "Save relative path must use forward slashes without leading/trailing slashes or ':'",
        )
        .with_detail(raw.to_string()));
    }

    let rel_path = crate::validate_relative_path(raw).map_err(|err| {
        LauncherError::new(ErrorCode::SaveSnapshotInvalid, "Invalid save relative path")
            .with_detail(err.message)
    })?;

    let parts: Vec<&str> = raw.split('/').collect();
    if parts.is_empty()
        || parts.iter().any(|p| {
            p.is_empty() || *p == "." || *p == ".." || p.ends_with('.') || p.ends_with(' ')
        })
    {
        return Err(LauncherError::new(
            ErrorCode::SaveSnapshotInvalid,
            "Save relative path contains invalid segment",
        )
        .with_detail(raw.to_string()));
    }

    for part in &parts {
        if crate::is_reserved_dos_name(part) {
            return Err(LauncherError::new(
                ErrorCode::SaveSnapshotInvalid,
                "Save relative path contains reserved DOS device name",
            )
            .with_detail(raw.to_string()));
        }
    }

    if let Some(last) = parts.last() {
        let lower = last.to_ascii_lowercase();
        if lower.ends_with(".bak") || lower.ends_with(".tmp") {
            return Err(LauncherError::new(
                ErrorCode::SaveSnapshotInvalid,
                "Backup and temporary files are excluded from save snapshots",
            )
            .with_detail(raw.to_string()));
        }
    }

    let _ = rel_path;
    if parts.len() == 1 && parts[0].eq_ignore_ascii_case("Settings.dat") {
        return Ok(parts[0].to_string());
    }

    if (2..=4).contains(&parts.len()) && parts[0].eq_ignore_ascii_case("Saves") {
        return Ok(raw.to_string());
    }

    Err(LauncherError::new(
        ErrorCode::SaveSnapshotInvalid,
        "Path is outside the WRC 4 save allowlist (Settings.dat or Saves/**)",
    )
    .with_detail(raw.to_string()))
}

pub(crate) fn validate_snapshot_id(snapshot_id: &str) -> Result<(), LauncherError> {
    let bytes = snapshot_id.as_bytes();
    if bytes.is_empty() || bytes.len() > 64 {
        return Err(LauncherError::new(
            ErrorCode::SaveSnapshotInvalid,
            "Snapshot ID must be between 1 and 64 characters",
        ));
    }
    if !bytes[0].is_ascii_alphanumeric()
        || !bytes
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || *b == b'_' || *b == b'-')
    {
        return Err(LauncherError::new(
            ErrorCode::SaveSnapshotInvalid,
            "Snapshot ID contains invalid characters",
        )
        .with_detail(snapshot_id.to_string()));
    }
    Ok(())
}

pub(super) fn join_relative_path(base: &Path, rel: &str) -> Result<PathBuf, LauncherError> {
    let validated = validate_save_relative_path(rel)?;
    let mut out = base.to_path_buf();
    for part in validated.split('/') {
        let p = Path::new(part);
        let mut comps = p.components();
        match (comps.next(), comps.next()) {
            (Some(Component::Normal(seg)), None) => out.push(seg),
            _ => {
                return Err(LauncherError::new(
                    ErrorCode::SaveSnapshotInvalid,
                    "Invalid relative path component",
                ));
            }
        }
    }
    Ok(out)
}

fn format_utc_now() -> (String, String) {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    format_utc_from_unix_secs(secs)
}

fn format_utc_from_unix_secs(unix_secs: u64) -> (String, String) {
    let days = (unix_secs / 86_400) as i64;
    let rem = unix_secs % 86_400;
    let hour = rem / 3_600;
    let minute = (rem % 3_600) / 60;
    let second = rem % 60;

    // Howard Hinnant civil-from-days algorithm (UTC).
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + if m <= 2 { 1 } else { 0 };

    let compact = format!("{year:04}{m:02}{d:02}-{hour:02}{minute:02}{second:02}");
    let iso = format!("{year:04}-{m:02}-{d:02}T{hour:02}:{minute:02}:{second:02}Z");
    (compact, iso)
}

fn slugify_label(label: &str) -> String {
    let mut slug = String::new();
    let mut prev_dash = false;
    for ch in label.chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if !prev_dash && !slug.is_empty() {
            slug.push('-');
            prev_dash = true;
        }
        if slug.len() >= 24 {
            break;
        }
    }
    let trimmed = slug.trim_matches('-').to_string();
    if trimmed.is_empty() {
        "snapshot".to_string()
    } else {
        trimmed
    }
}

fn allocate_snapshot_id(
    snapshots_dir: &Path,
    compact_ts: &str,
    label: &str,
) -> Result<String, LauncherError> {
    let slug = slugify_label(label);
    let base = format!("{compact_ts}-{slug}");
    let base_trimmed = if base.len() > 58 {
        base[..58].trim_end_matches('-').to_string()
    } else {
        base
    };

    if !snapshots_dir.join(&base_trimmed).exists() {
        validate_snapshot_id(&base_trimmed)?;
        return Ok(base_trimmed);
    }

    for suffix in 2..=999 {
        let candidate = format!("{base_trimmed}-{suffix}");
        if !snapshots_dir.join(&candidate).exists() {
            validate_snapshot_id(&candidate)?;
            return Ok(candidate);
        }
    }

    Err(LauncherError::new(
        ErrorCode::SaveSnapshotIoFailed,
        "Exhausted snapshot ID collision suffixes",
    ))
}

fn sha256_file_bounded(path: &Path, max_bytes: u64) -> Result<(u64, String), LauncherError> {
    let meta = std::fs::symlink_metadata(path).map_err(|err| {
        LauncherError::new(
            ErrorCode::SaveSnapshotIoFailed,
            "Failed to inspect save file",
        )
        .with_detail(format!("{}: {err}", path.display()))
    })?;
    if !meta.is_file() {
        return Err(LauncherError::new(
            ErrorCode::SaveSnapshotInvalid,
            "Save entry is not a regular file",
        )
        .with_detail(path.display().to_string()));
    }
    if meta.len() > max_bytes {
        return Err(LauncherError::new(
            ErrorCode::SaveSnapshotInvalid,
            "Save file exceeds maximum allowed size",
        )
        .with_detail(format!("{} ({} bytes)", path.display(), meta.len())));
    }

    let mut file = File::open(path).map_err(|err| {
        LauncherError::new(ErrorCode::SaveSnapshotIoFailed, "Failed to open save file")
            .with_detail(format!("{}: {err}", path.display()))
    })?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    let mut total = 0u64;

    loop {
        let n = file.read(&mut buf).map_err(|err| {
            LauncherError::new(ErrorCode::SaveSnapshotIoFailed, "Failed to read save file")
                .with_detail(format!("{}: {err}", path.display()))
        })?;
        if n == 0 {
            break;
        }
        total = total.saturating_add(n as u64);
        if total > max_bytes {
            return Err(LauncherError::new(
                ErrorCode::SaveSnapshotInvalid,
                "Save file exceeded maximum allowed size while reading",
            )
            .with_detail(path.display().to_string()));
        }
        hasher.update(&buf[..n]);
    }

    Ok((total, win32_raii::format_sha256_hex(&hasher.finalize())))
}

pub(super) fn collect_live_save_files(
    live_dir: &Path,
) -> Result<Vec<(String, u64)>, LauncherError> {
    if !live_dir.exists() {
        return Ok(Vec::new());
    }
    win32_raii::reject_reparse_point(live_dir, ErrorCode::SaveSnapshotInvalid)?;
    if !live_dir.is_dir() {
        return Err(LauncherError::new(
            ErrorCode::SaveSnapshotInvalid,
            "Live save path is not a directory",
        )
        .with_detail(live_dir.display().to_string()));
    }

    let mut collected: Vec<(String, u64)> = Vec::new();
    let mut total_bytes: u64 = 0;

    let root_entries = std::fs::read_dir(live_dir).map_err(|err| {
        LauncherError::new(
            ErrorCode::SaveSnapshotIoFailed,
            "Failed to read live save directory",
        )
        .with_detail(format!("{}: {err}", live_dir.display()))
    })?;

    for entry in root_entries {
        let entry = entry.map_err(|err| {
            LauncherError::new(
                ErrorCode::SaveSnapshotIoFailed,
                "Failed to read live save directory entry",
            )
            .with_detail(err.to_string())
        })?;
        let path = entry.path();
        let name = entry.file_name();
        let name_str = name.to_string_lossy();

        if name_str.eq_ignore_ascii_case("Settings.dat") {
            win32_raii::reject_reparse_point(&path, ErrorCode::SaveSnapshotInvalid)?;
            let meta = std::fs::symlink_metadata(&path).map_err(|err| {
                LauncherError::new(
                    ErrorCode::SaveSnapshotIoFailed,
                    "Failed to inspect Settings.dat",
                )
                .with_detail(err.to_string())
            })?;
            if meta.is_file() {
                let rel = validate_save_relative_path(&name_str)?;
                record_collected_file(&mut collected, &mut total_bytes, rel, meta.len())?;
            }
        } else if name_str.eq_ignore_ascii_case("Saves") {
            win32_raii::reject_reparse_point(&path, ErrorCode::SaveSnapshotInvalid)?;
            let meta = std::fs::symlink_metadata(&path).map_err(|err| {
                LauncherError::new(
                    ErrorCode::SaveSnapshotIoFailed,
                    "Failed to inspect Saves directory",
                )
                .with_detail(err.to_string())
            })?;
            if meta.is_dir() {
                walk_saves_dir(&path, &name_str, 1, &mut collected, &mut total_bytes)?;
            }
        }
    }

    collected.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(collected)
}

fn walk_saves_dir(
    dir: &Path,
    rel_prefix: &str,
    depth: usize,
    collected: &mut Vec<(String, u64)>,
    total_bytes: &mut u64,
) -> Result<(), LauncherError> {
    if depth >= 4 {
        return Ok(());
    }

    let entries = std::fs::read_dir(dir).map_err(|err| {
        LauncherError::new(
            ErrorCode::SaveSnapshotIoFailed,
            "Failed to read Saves subdirectory",
        )
        .with_detail(format!("{}: {err}", dir.display()))
    })?;

    for entry in entries {
        let entry = entry.map_err(|err| {
            LauncherError::new(
                ErrorCode::SaveSnapshotIoFailed,
                "Failed to read Saves directory entry",
            )
            .with_detail(err.to_string())
        })?;
        let path = entry.path();
        win32_raii::reject_reparse_point(&path, ErrorCode::SaveSnapshotInvalid)?;
        let meta = std::fs::symlink_metadata(&path).map_err(|err| {
            LauncherError::new(
                ErrorCode::SaveSnapshotIoFailed,
                "Failed to inspect save entry",
            )
            .with_detail(format!("{}: {err}", path.display()))
        })?;
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        let rel = format!("{rel_prefix}/{name_str}");

        if meta.is_dir() {
            if depth < 3 {
                walk_saves_dir(&path, &rel, depth + 1, collected, total_bytes)?;
            }
        } else if meta.is_file() {
            let Ok(validated) = validate_save_relative_path(&rel) else {
                continue;
            };
            record_collected_file(collected, total_bytes, validated, meta.len())?;
        }
    }

    Ok(())
}

fn record_collected_file(
    collected: &mut Vec<(String, u64)>,
    total_bytes: &mut u64,
    rel: String,
    size: u64,
) -> Result<(), LauncherError> {
    if collected.len() >= MAX_SNAPSHOT_FILES {
        return Err(LauncherError::new(
            ErrorCode::SaveSnapshotInvalid,
            format!("Save tree exceeds maximum of {MAX_SNAPSHOT_FILES} files"),
        ));
    }
    if size > MAX_SNAPSHOT_FILE_BYTES {
        return Err(LauncherError::new(
            ErrorCode::SaveSnapshotInvalid,
            "Save file exceeds maximum allowed size",
        )
        .with_detail(format!("{rel} ({size} bytes)")));
    }
    *total_bytes = total_bytes.checked_add(size).ok_or_else(|| {
        LauncherError::new(
            ErrorCode::SaveSnapshotInvalid,
            "Save total byte size overflow",
        )
    })?;
    if *total_bytes > MAX_SNAPSHOT_TOTAL_BYTES {
        return Err(LauncherError::new(
            ErrorCode::SaveSnapshotInvalid,
            "Save tree exceeds maximum total snapshot size",
        ));
    }
    collected.push((rel, size));
    Ok(())
}

fn read_and_validate_manifest(
    snapshot_dir: &Path,
    expected_id: &str,
) -> Result<SaveSnapshotManifest, LauncherError> {
    win32_raii::reject_reparse_point(snapshot_dir, ErrorCode::SaveSnapshotInvalid)?;
    let manifest_path = snapshot_dir.join("manifest.json");
    win32_raii::reject_reparse_point(&manifest_path, ErrorCode::SaveSnapshotInvalid)?;

    let bytes = win32_raii::read_file_bounded(
        &manifest_path,
        MAX_MANIFEST_BYTES,
        ErrorCode::SaveSnapshotInvalid,
    )?;
    let manifest: SaveSnapshotManifest = serde_json::from_slice(&bytes).map_err(|err| {
        LauncherError::new(
            ErrorCode::SaveSnapshotInvalid,
            "Failed to parse snapshot manifest.json",
        )
        .with_detail(err.to_string())
    })?;

    if manifest.schema_version != SNAPSHOT_SCHEMA_VERSION {
        return Err(LauncherError::new(
            ErrorCode::SaveSnapshotInvalid,
            format!(
                "Unsupported snapshot schemaVersion: {}",
                manifest.schema_version
            ),
        ));
    }
    if manifest.id != expected_id {
        return Err(LauncherError::new(
            ErrorCode::SaveSnapshotInvalid,
            "Snapshot manifest id does not match directory name",
        ));
    }
    validate_snapshot_id(&manifest.id)?;

    if manifest.files.is_empty() || manifest.files.len() > MAX_SNAPSHOT_FILES {
        return Err(LauncherError::new(
            ErrorCode::SaveSnapshotInvalid,
            "Snapshot manifest file count is out of bounds",
        ));
    }

    let mut seen = HashSet::new();
    let mut total_bytes: u64 = 0;
    for entry in &manifest.files {
        let normalized = validate_save_relative_path(&entry.relative_path)?;
        if normalized != entry.relative_path {
            return Err(LauncherError::new(
                ErrorCode::SaveSnapshotInvalid,
                "Snapshot manifest relativePath is not normalized",
            )
            .with_detail(entry.relative_path.clone()));
        }
        if !seen.insert(normalized.to_ascii_lowercase()) {
            return Err(LauncherError::new(
                ErrorCode::SaveSnapshotInvalid,
                "Snapshot manifest contains duplicate relativePath",
            )
            .with_detail(normalized));
        }
        if entry.size_bytes > MAX_SNAPSHOT_FILE_BYTES {
            return Err(LauncherError::new(
                ErrorCode::SaveSnapshotInvalid,
                "Snapshot entry exceeds maximum file size",
            ));
        }
        total_bytes = total_bytes
            .checked_add(entry.size_bytes)
            .ok_or_else(|| LauncherError::new(ErrorCode::SaveSnapshotInvalid, "Size overflow"))?;
        if total_bytes > MAX_SNAPSHOT_TOTAL_BYTES {
            return Err(LauncherError::new(
                ErrorCode::SaveSnapshotInvalid,
                "Snapshot manifest exceeds maximum total size",
            ));
        }
        if entry.sha256.len() != 64
            || !entry
                .sha256
                .bytes()
                .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
        {
            return Err(LauncherError::new(
                ErrorCode::SaveSnapshotInvalid,
                "Snapshot manifest contains invalid sha256 digest",
            )
            .with_detail(entry.relative_path.clone()));
        }
    }

    Ok(manifest)
}

pub(crate) fn list_save_snapshots_with(
    live_dir: &Path,
    snapshots_dir: &Path,
    steam_cloud_active: bool,
    steam_cloud_warning: Option<String>,
) -> Result<SaveSnapshotStatus, LauncherError> {
    let live_files = collect_live_save_files(live_dir)?;
    let live_file_count = live_files.len();
    let live_total_bytes = live_files.iter().map(|(_, s)| *s).sum();

    let mut snapshots: Vec<SaveSnapshotInfo> = Vec::new();
    if snapshots_dir.exists() {
        win32_raii::reject_reparse_point(snapshots_dir, ErrorCode::SaveSnapshotInvalid)?;
        let entries = std::fs::read_dir(snapshots_dir).map_err(|err| {
            LauncherError::new(
                ErrorCode::SaveSnapshotIoFailed,
                "Failed to read snapshots directory",
            )
            .with_detail(format!("{}: {err}", snapshots_dir.display()))
        })?;
        for entry in entries {
            let entry = entry.map_err(|err| {
                LauncherError::new(
                    ErrorCode::SaveSnapshotIoFailed,
                    "Failed to read snapshot entry",
                )
                .with_detail(err.to_string())
            })?;
            let path = entry.path();
            let meta = match std::fs::symlink_metadata(&path) {
                Ok(m) => m,
                Err(err) => {
                    eprintln!(
                        "Skipping unreadable save snapshot entry '{}': {err}",
                        path.display()
                    );
                    continue;
                }
            };
            if !meta.is_dir() {
                continue;
            }
            let name = entry.file_name();
            let name_str = name.to_string_lossy();
            if name_str.starts_with(".tmp-") {
                continue;
            }
            if validate_snapshot_id(&name_str).is_err() {
                continue;
            }
            let manifest = match read_and_validate_manifest(&path, &name_str) {
                Ok(m) => m,
                Err(err) => {
                    eprintln!(
                        "Skipping corrupt save snapshot '{name_str}': {} ({})",
                        err.message,
                        err.detail.as_deref().unwrap_or("no detail")
                    );
                    continue;
                }
            };
            let total_bytes = manifest.files.iter().map(|f| f.size_bytes).sum();
            snapshots.push(SaveSnapshotInfo {
                id: manifest.id,
                label: manifest.label,
                created_at_utc: manifest.created_at_utc,
                file_count: manifest.files.len(),
                total_bytes,
            });
        }
    }

    snapshots.sort_by(|a, b| {
        b.created_at_utc
            .cmp(&a.created_at_utc)
            .then_with(|| b.id.cmp(&a.id))
    });

    Ok(SaveSnapshotStatus {
        live_save_dir: live_dir.to_string_lossy().into_owned(),
        snapshots_dir: snapshots_dir.to_string_lossy().into_owned(),
        live_file_count,
        live_total_bytes,
        steam_cloud_active,
        steam_cloud_warning,
        snapshots,
    })
}

pub(crate) fn create_save_snapshot_with<F>(
    live_dir: &Path,
    snapshots_dir: &Path,
    label: Option<String>,
    game_running_check: F,
    steam_cloud_active: bool,
    steam_cloud_warning: Option<String>,
) -> Result<SaveSnapshotStatus, LauncherError>
where
    F: FnOnce() -> Result<bool, LauncherError>,
{
    if game_running_check()? {
        return Err(LauncherError::new(
            ErrorCode::GameRunning,
            "Close WRC 4 before creating a save snapshot",
        ));
    }

    let live_files = collect_live_save_files(live_dir)?;
    if live_files.is_empty() {
        return Err(LauncherError::new(
            ErrorCode::NotFound,
            "No WRC 4 save files found to snapshot",
        ));
    }

    std::fs::create_dir_all(snapshots_dir).map_err(|err| {
        LauncherError::new(
            ErrorCode::SaveSnapshotIoFailed,
            "Failed to create snapshots directory",
        )
        .with_detail(err.to_string())
    })?;
    win32_raii::reject_reparse_point(snapshots_dir, ErrorCode::SaveSnapshotInvalid)?;

    let clean_label = label
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Manual backup")
        .chars()
        .take(80)
        .collect::<String>();

    let (compact_ts, created_at_utc) = format_utc_now();
    let snapshot_id = allocate_snapshot_id(snapshots_dir, &compact_ts, &clean_label)?;

    let seq = STAGING_SEQ.fetch_add(1, Ordering::Relaxed);
    let staging_dir =
        snapshots_dir.join(format!(".tmp-{snapshot_id}-{}-{seq}", std::process::id()));
    let payload_dir = staging_dir.join("payload");
    std::fs::create_dir_all(&payload_dir).map_err(|err| {
        LauncherError::new(
            ErrorCode::SaveSnapshotIoFailed,
            "Failed to create snapshot staging directory",
        )
        .with_detail(err.to_string())
    })?;
    let mut staging_guard = TempDirGuard::new(staging_dir.clone());

    let mut manifest_entries = Vec::with_capacity(live_files.len());
    let mut total_streamed: u64 = 0;
    for (rel, _) in &live_files {
        win32_raii::reject_reparse_points_under(
            live_dir,
            Path::new(rel),
            ErrorCode::SaveSnapshotInvalid,
        )?;
        let src = join_relative_path(live_dir, rel)?;
        let dst = join_relative_path(&payload_dir, rel)?;
        if let Some(parent) = dst.parent() {
            std::fs::create_dir_all(parent).map_err(|err| {
                LauncherError::new(
                    ErrorCode::SaveSnapshotIoFailed,
                    "Failed to create snapshot payload directory",
                )
                .with_detail(err.to_string())
            })?;
        }
        let dst_tmp = win32_raii::next_temp_path(&dst, ErrorCode::SaveSnapshotIoFailed)?;
        let mut tmp_guard = TempFileGuard::new(dst_tmp.clone());
        let (size_bytes, sha256) = win32_raii::stream_copy_and_hash_bounded(
            &src,
            &dst_tmp,
            MAX_SNAPSHOT_FILE_BYTES,
            ErrorCode::SaveSnapshotIoFailed,
        )?;
        total_streamed = total_streamed.checked_add(size_bytes).ok_or_else(|| {
            LauncherError::new(
                ErrorCode::SaveSnapshotInvalid,
                "Save total byte size overflow",
            )
        })?;
        if total_streamed > MAX_SNAPSHOT_TOTAL_BYTES {
            return Err(LauncherError::new(
                ErrorCode::SaveSnapshotInvalid,
                "Save tree exceeds maximum total snapshot size",
            ));
        }
        win32_raii::replace_file_atomic_with_code(&dst, &dst_tmp, ErrorCode::SaveSnapshotIoFailed)?;
        tmp_guard.disarm();
        manifest_entries.push(SaveSnapshotFileEntry {
            relative_path: rel.clone(),
            size_bytes,
            sha256,
        });
    }

    let manifest = SaveSnapshotManifest {
        schema_version: SNAPSHOT_SCHEMA_VERSION,
        id: snapshot_id.clone(),
        label: clean_label,
        created_at_utc,
        files: manifest_entries,
    };

    let manifest_bytes = serde_json::to_vec_pretty(&manifest).map_err(|err| {
        LauncherError::new(
            ErrorCode::SaveSnapshotIoFailed,
            "Failed to serialize snapshot manifest",
        )
        .with_detail(err.to_string())
    })?;
    if manifest_bytes.len() as u64 > MAX_MANIFEST_BYTES {
        return Err(LauncherError::new(
            ErrorCode::SaveSnapshotInvalid,
            "Serialized snapshot manifest exceeds maximum size",
        ));
    }

    let manifest_path = staging_dir.join("manifest.json");
    let write_res = (|| -> Result<(), std::io::Error> {
        let mut f = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&manifest_path)?;
        f.write_all(&manifest_bytes)?;
        f.sync_all()?;
        Ok(())
    })();
    if let Err(err) = write_res {
        return Err(LauncherError::new(
            ErrorCode::SaveSnapshotIoFailed,
            "Failed to write snapshot manifest.json",
        )
        .with_detail(err.to_string()));
    }

    let final_dir = snapshots_dir.join(&snapshot_id);
    std::fs::rename(&staging_dir, &final_dir).map_err(|err| {
        LauncherError::new(
            ErrorCode::SaveSnapshotIoFailed,
            "Failed to commit save snapshot directory",
        )
        .with_detail(err.to_string())
    })?;
    staging_guard.disarm();

    list_save_snapshots_with(
        live_dir,
        snapshots_dir,
        steam_cloud_active,
        steam_cloud_warning,
    )
}

pub(crate) fn restore_save_snapshot_with_ops<F, W>(
    live_dir: &Path,
    snapshots_dir: &Path,
    snapshot_id: &str,
    game_running_check: F,
    mut file_writer: W,
    steam_cloud_active: bool,
    steam_cloud_warning: Option<String>,
) -> Result<SaveSnapshotStatus, LauncherError>
where
    F: FnOnce() -> Result<bool, LauncherError>,
    W: FnMut(&Path, &Path) -> Result<(), LauncherError>,
{
    if game_running_check()? {
        return Err(LauncherError::new(
            ErrorCode::GameRunning,
            "Close WRC 4 before restoring a save snapshot",
        ));
    }

    validate_snapshot_id(snapshot_id)?;
    let snapshot_dir = snapshots_dir.join(snapshot_id);
    if !snapshot_dir.is_dir() {
        return Err(
            LauncherError::new(ErrorCode::NotFound, "Save snapshot not found")
                .with_detail(snapshot_id.to_string()),
        );
    }

    let manifest = read_and_validate_manifest(&snapshot_dir, snapshot_id)?;
    let payload_root = snapshot_dir.join("payload");
    win32_raii::reject_reparse_point(&payload_root, ErrorCode::SaveSnapshotInvalid)?;

    // Verify all payload files, reparse-point safety, and SHA-256 digests before mutating live_dir.
    let mut verified_pairs: Vec<(String, PathBuf, PathBuf)> =
        Vec::with_capacity(manifest.files.len());
    for entry in &manifest.files {
        let rel_path = Path::new(&entry.relative_path);
        win32_raii::reject_reparse_points_under(
            &payload_root,
            rel_path,
            ErrorCode::SaveSnapshotInvalid,
        )?;
        let src = join_relative_path(&payload_root, &entry.relative_path)?;
        let (actual_size, actual_hash) = sha256_file_bounded(&src, MAX_SNAPSHOT_FILE_BYTES)?;
        if actual_size != entry.size_bytes || actual_hash != entry.sha256 {
            return Err(LauncherError::new(
                ErrorCode::HashMismatch,
                "Snapshot payload failed SHA-256 integrity verification",
            )
            .with_detail(entry.relative_path.clone()));
        }
        win32_raii::reject_reparse_points_under(
            live_dir,
            rel_path,
            ErrorCode::SaveSnapshotInvalid,
        )?;
        let dst = join_relative_path(live_dir, &entry.relative_path)?;
        verified_pairs.push((entry.relative_path.clone(), src, dst));
    }

    // Create automatic pre-restore safety snapshot if >= 1 live save file exists.
    let existing_live = collect_live_save_files(live_dir)?;
    if !existing_live.is_empty() {
        let _ = create_save_snapshot_with(
            live_dir,
            snapshots_dir,
            Some("Auto pre-restore backup".to_string()),
            || Ok(false),
            steam_cloud_active,
            steam_cloud_warning.clone(),
        )?;
    }

    std::fs::create_dir_all(live_dir).map_err(|err| {
        LauncherError::new(
            ErrorCode::SaveSnapshotIoFailed,
            "Failed to create live save directory",
        )
        .with_detail(err.to_string())
    })?;
    win32_raii::reject_reparse_point(live_dir, ErrorCode::SaveSnapshotInvalid)?;

    let mut rollback = SaveRestoreRollback::stage(live_dir, snapshots_dir)?;
    rollback.arm();

    for (rel, src, dst) in &verified_pairs {
        rollback.record_target_dir_creation(rel);
        file_writer(dst, src)?;
        rollback.record_written_file(rel);
    }

    let manifest_rels: HashSet<String> = manifest
        .files
        .iter()
        .map(|f| f.relative_path.to_ascii_lowercase())
        .collect();
    for (live_rel, _) in &existing_live {
        if !manifest_rels.contains(&live_rel.to_ascii_lowercase()) {
            win32_raii::reject_reparse_points_under(
                live_dir,
                Path::new(live_rel),
                ErrorCode::SaveSnapshotInvalid,
            )?;
            let target = join_relative_path(live_dir, live_rel)?;
            win32_raii::remove_file_if_exists_clearing_readonly(
                &target,
                ErrorCode::SaveSnapshotIoFailed,
            )?;
        }
    }
    prune_empty_saves_subdirs(&live_dir.join("Saves"))?;

    rollback.disarm();

    list_save_snapshots_with(
        live_dir,
        snapshots_dir,
        steam_cloud_active,
        steam_cloud_warning,
    )
}

pub(crate) fn restore_save_snapshot_with(
    live_dir: &Path,
    snapshots_dir: &Path,
    snapshot_id: &str,
    game_running_check: impl FnOnce() -> Result<bool, LauncherError>,
    steam_cloud_active: bool,
    steam_cloud_warning: Option<String>,
) -> Result<SaveSnapshotStatus, LauncherError> {
    restore_save_snapshot_with_ops(
        live_dir,
        snapshots_dir,
        snapshot_id,
        game_running_check,
        |dst, src| {
            win32_raii::copy_file_atomic_with_code(dst, src, ErrorCode::SaveSnapshotIoFailed)
        },
        steam_cloud_active,
        steam_cloud_warning,
    )
}

pub(crate) fn delete_save_snapshot_with(
    live_dir: &Path,
    snapshots_dir: &Path,
    snapshot_id: &str,
    steam_cloud_active: bool,
    steam_cloud_warning: Option<String>,
) -> Result<SaveSnapshotStatus, LauncherError> {
    validate_snapshot_id(snapshot_id)?;
    let snapshot_dir = snapshots_dir.join(snapshot_id);
    if !snapshot_dir.is_dir() {
        return Err(
            LauncherError::new(ErrorCode::NotFound, "Save snapshot not found")
                .with_detail(snapshot_id.to_string()),
        );
    }
    win32_raii::reject_reparse_point(&snapshot_dir, ErrorCode::SaveSnapshotInvalid)?;
    remove_dir_all_clearing_readonly(&snapshot_dir)?;

    list_save_snapshots_with(
        live_dir,
        snapshots_dir,
        steam_cloud_active,
        steam_cloud_warning,
    )
}

fn current_steam_cloud_status() -> (bool, Option<String>) {
    let steam_root = game_detect::read_steam_root_from_registry();
    let active_user = game_detect::read_active_steam_user_from_registry();
    game_detect::steam_cloud_snapshot_status(steam_root.as_deref(), active_user)
}

#[tauri::command]
pub async fn list_save_snapshots() -> Result<SaveSnapshotStatus, LauncherError> {
    crate::run_blocking(|| {
        let live_dir = default_live_save_dir()?;
        let snapshots_dir = default_snapshots_dir()?;
        let (steam_cloud_active, steam_cloud_warning) = current_steam_cloud_status();
        list_save_snapshots_with(
            &live_dir,
            &snapshots_dir,
            steam_cloud_active,
            steam_cloud_warning,
        )
    })
    .await
}

#[tauri::command]
pub async fn create_save_snapshot(
    app: tauri::AppHandle,
    label: Option<String>,
) -> Result<SaveSnapshotStatus, LauncherError> {
    crate::run_blocking(move || {
        let state = app.state::<crate::AppState>();
        let _op = state.try_begin_op()?;
        let live_dir = default_live_save_dir()?;
        let snapshots_dir = default_snapshots_dir()?;
        let (steam_cloud_active, steam_cloud_warning) = current_steam_cloud_status();
        create_save_snapshot_with(
            &live_dir,
            &snapshots_dir,
            label,
            win32_raii::is_wrc4_process_running,
            steam_cloud_active,
            steam_cloud_warning,
        )
    })
    .await
}

#[tauri::command]
pub async fn restore_save_snapshot(
    app: tauri::AppHandle,
    snapshot_id: String,
) -> Result<SaveSnapshotStatus, LauncherError> {
    crate::run_blocking(move || {
        let state = app.state::<crate::AppState>();
        let _op = state.try_begin_op()?;
        let live_dir = default_live_save_dir()?;
        let snapshots_dir = default_snapshots_dir()?;
        let (steam_cloud_active, steam_cloud_warning) = current_steam_cloud_status();
        restore_save_snapshot_with(
            &live_dir,
            &snapshots_dir,
            &snapshot_id,
            win32_raii::is_wrc4_process_running,
            steam_cloud_active,
            steam_cloud_warning,
        )
    })
    .await
}

#[tauri::command]
pub async fn delete_save_snapshot(
    app: tauri::AppHandle,
    snapshot_id: String,
) -> Result<SaveSnapshotStatus, LauncherError> {
    crate::run_blocking(move || {
        let state = app.state::<crate::AppState>();
        let _op = state.try_begin_op()?;
        let live_dir = default_live_save_dir()?;
        let snapshots_dir = default_snapshots_dir()?;
        let (steam_cloud_active, steam_cloud_warning) = current_steam_cloud_status();
        delete_save_snapshot_with(
            &live_dir,
            &snapshots_dir,
            &snapshot_id,
            steam_cloud_active,
            steam_cloud_warning,
        )
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unique_temp_dir(name: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("time")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "wrc4_save_snapshots_{name}_{}_{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[test]
    fn partial_tree_capture_excludes_config_and_autocloud_and_allows_single_file() {
        let root = unique_temp_dir("partial_capture");
        let live = root.join("live");
        let snaps = root.join("snaps");
        std::fs::create_dir_all(live.join("Saves")).expect("mkdir Saves");
        std::fs::write(live.join("Saves").join("Career"), b"career-v1").expect("write Career");
        std::fs::write(live.join("Config.ini"), b"[Language]\r\nLanguageID=1\r\n")
            .expect("write Config.ini");
        std::fs::write(live.join("Config.ini.bak"), b"bak").expect("write Config.ini.bak");
        std::fs::write(live.join("steam_autocloud.vdf"), b"vdf").expect("write autocloud");

        let status = create_save_snapshot_with(
            &live,
            &snaps,
            Some("Fresh profile".to_string()),
            || Ok(false),
            false,
            None,
        )
        .expect("partial tree with 1 save file should succeed");
        assert_eq!(status.live_file_count, 1);
        assert_eq!(status.snapshots.len(), 1);
        assert_eq!(status.snapshots[0].file_count, 1);
        assert_eq!(status.snapshots[0].label, "Fresh profile");

        let snap_dir = snaps.join(&status.snapshots[0].id);
        let manifest =
            read_and_validate_manifest(&snap_dir, &status.snapshots[0].id).expect("manifest valid");
        assert_eq!(manifest.files.len(), 1);
        assert_eq!(manifest.files[0].relative_path, "Saves/Career");
        let (_, actual_hash) = sha256_file_bounded(
            &snap_dir.join("payload").join("Saves").join("Career"),
            MAX_SNAPSHOT_FILE_BYTES,
        )
        .expect("hash payload");
        assert_eq!(manifest.files[0].sha256, actual_hash);
        assert!(!snap_dir.join("payload").join("Config.ini").exists());
        assert!(!snap_dir.join("payload").join("Config.ini.bak").exists());
        assert!(
            !snap_dir
                .join("payload")
                .join("steam_autocloud.vdf")
                .exists()
        );

        let empty_live = root.join("empty_live");
        std::fs::create_dir_all(&empty_live).expect("mkdir empty_live");
        std::fs::write(empty_live.join("Config.ini"), b"only-config").expect("write Config.ini");
        let empty_err =
            create_save_snapshot_with(&empty_live, &snaps, None, || Ok(false), false, None)
                .expect_err("zero save files must fail NotFound");
        assert_eq!(empty_err.code, ErrorCode::NotFound);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn h10_create_snapshot_blocks_when_game_running() {
        let root = unique_temp_dir("h10_running");
        let live = root.join("live");
        let snaps = root.join("snaps");
        std::fs::create_dir_all(live.join("Saves")).expect("mkdir Saves");
        std::fs::write(live.join("Saves").join("Career"), b"career").expect("write Career");

        let err = create_save_snapshot_with(&live, &snaps, None, || Ok(true), false, None)
            .expect_err("running game must block snapshot creation");
        assert_eq!(err.code, ErrorCode::GameRunning);
        assert!(!snaps.exists(), "snapshots dir must not be created");

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn restore_prunes_extra_save_files_preserves_config_and_creates_pre_restore_backup() {
        let root = unique_temp_dir("restore_prune");
        let live = root.join("live");
        let snaps = root.join("snaps");
        std::fs::create_dir_all(live.join("Saves").join("PartyRally")).expect("mkdir");
        std::fs::write(live.join("Settings.dat"), b"settings-t1").expect("write Settings.dat");
        std::fs::write(live.join("Saves").join("Career"), b"career-t1").expect("write Career");
        std::fs::write(live.join("Config.ini"), b"config-keep").expect("write Config.ini");

        let s1 = create_save_snapshot_with(
            &live,
            &snaps,
            Some("T1".to_string()),
            || Ok(false),
            false,
            None,
        )
        .expect("create T1");
        let t1_id = s1.snapshots[0].id.clone();

        std::fs::write(live.join("Saves").join("Career"), b"career-t2").expect("update Career");
        std::fs::write(
            live.join("Saves").join("PartyRally").join("Extra.dat"),
            b"extra-t2",
        )
        .expect("write Extra.dat");

        let after_restore =
            restore_save_snapshot_with(&live, &snaps, &t1_id, || Ok(false), false, None)
                .expect("restore T1");

        assert_eq!(
            std::fs::read(live.join("Settings.dat")).expect("read Settings.dat"),
            b"settings-t1"
        );
        assert_eq!(
            std::fs::read(live.join("Saves").join("Career")).expect("read Career"),
            b"career-t1"
        );
        assert!(
            !live
                .join("Saves")
                .join("PartyRally")
                .join("Extra.dat")
                .exists(),
            "extra T2 file must be pruned"
        );
        assert!(
            !live.join("Saves").join("PartyRally").exists(),
            "empty pruned subdir must be removed"
        );
        assert_eq!(
            std::fs::read(live.join("Config.ini")).expect("Config.ini preserved"),
            b"config-keep"
        );
        assert!(
            after_restore
                .snapshots
                .iter()
                .any(|s| s.label == "Auto pre-restore backup"),
            "automatic pre-restore backup must be created"
        );

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn restore_rejects_game_running_and_tampered_sha256_before_mutating_live() {
        let root = unique_temp_dir("restore_guards");
        let live = root.join("live");
        let snaps = root.join("snaps");
        std::fs::create_dir_all(live.join("Saves")).expect("mkdir");
        std::fs::write(live.join("Saves").join("Career"), b"live-v1").expect("write");

        let created = create_save_snapshot_with(
            &live,
            &snaps,
            Some("V1".to_string()),
            || Ok(false),
            false,
            None,
        )
        .expect("create");
        let snap_id = created.snapshots[0].id.clone();

        std::fs::write(live.join("Saves").join("Career"), b"live-v2").expect("update live");

        let running_err =
            restore_save_snapshot_with(&live, &snaps, &snap_id, || Ok(true), false, None)
                .expect_err("running game must block restore");
        assert_eq!(running_err.code, ErrorCode::GameRunning);
        assert_eq!(
            std::fs::read(live.join("Saves").join("Career")).expect("live untouched"),
            b"live-v2"
        );

        let payload_file = snaps
            .join(&snap_id)
            .join("payload")
            .join("Saves")
            .join("Career");
        std::fs::write(&payload_file, b"tampered!").expect("tamper payload");

        let tamper_err =
            restore_save_snapshot_with(&live, &snaps, &snap_id, || Ok(false), false, None)
                .expect_err("tampered sha256 must fail HashMismatch");
        assert_eq!(tamper_err.code, ErrorCode::HashMismatch);
        assert_eq!(
            std::fs::read(live.join("Saves").join("Career")).expect("live untouched after tamper"),
            b"live-v2"
        );

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn mid_restore_failure_rolls_back_previous_files_and_deletes_newly_created_files_and_dirs() {
        let root = unique_temp_dir("rollback_new_files");
        let live = root.join("live");
        let snaps = root.join("snaps");
        std::fs::create_dir_all(live.join("Saves").join("PartyRally")).expect("mkdir");
        std::fs::write(live.join("Saves").join("Career"), b"career-snap").expect("write Career");
        std::fs::write(
            live.join("Saves").join("PartyRally").join("NewFile.dat"),
            b"newfile-snap",
        )
        .expect("write NewFile.dat");
        std::fs::write(live.join("Settings.dat"), b"settings-snap").expect("write Settings.dat");

        let created = create_save_snapshot_with(
            &live,
            &snaps,
            Some("Full".to_string()),
            || Ok(false),
            false,
            None,
        )
        .expect("create");
        let snap_id = created.snapshots[0].id.clone();

        std::fs::write(live.join("Saves").join("Career"), b"career-live-before")
            .expect("overwrite Career");
        std::fs::remove_dir_all(live.join("Saves").join("PartyRally")).expect("remove PartyRally");
        std::fs::remove_file(live.join("Settings.dat")).expect("remove Settings.dat");

        let mut write_calls = 0usize;
        let err = restore_save_snapshot_with_ops(
            &live,
            &snaps,
            &snap_id,
            || Ok(false),
            |dst, src| {
                write_calls += 1;
                if write_calls == 3 {
                    return Err(LauncherError::new(
                        ErrorCode::SaveSnapshotIoFailed,
                        "Simulated mid-restore write failure",
                    ));
                }
                win32_raii::copy_file_atomic_with_code(dst, src, ErrorCode::SaveSnapshotIoFailed)
            },
            false,
            None,
        )
        .expect_err("simulated mid-restore failure must error");
        assert_eq!(err.code, ErrorCode::SaveSnapshotIoFailed);

        assert_eq!(
            std::fs::read(live.join("Saves").join("Career")).expect("Career rolled back"),
            b"career-live-before"
        );
        assert!(
            !live
                .join("Saves")
                .join("PartyRally")
                .join("NewFile.dat")
                .exists(),
            "newly created file must be deleted on rollback"
        );
        assert!(
            !live.join("Saves").join("PartyRally").exists(),
            "newly created empty subdir under Saves/ must be deleted on rollback"
        );
        assert!(
            !live.join("Settings.dat").exists(),
            "newly created Settings.dat must be deleted on rollback"
        );

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn mid_restore_failure_removes_newly_created_saves_root_and_cleans_backup_dir() {
        let root = unique_temp_dir("rollback_new_saves_root");
        let live = root.join("live");
        let snaps = root.join("snaps");
        std::fs::create_dir_all(live.join("Saves").join("PartyRally")).expect("mkdir");
        std::fs::write(live.join("Saves").join("Career"), b"career-snap").expect("write Career");
        std::fs::write(
            live.join("Saves").join("PartyRally").join("NewFile.dat"),
            b"newfile-snap",
        )
        .expect("write NewFile.dat");

        let created = create_save_snapshot_with(
            &live,
            &snaps,
            Some("SavesOnly".to_string()),
            || Ok(false),
            false,
            None,
        )
        .expect("create");
        let snap_id = created.snapshots[0].id.clone();

        // Remove live/Saves completely so the restore creates it fresh.
        std::fs::remove_dir_all(live.join("Saves")).expect("remove Saves root");

        let mut write_calls = 0usize;
        let err = restore_save_snapshot_with_ops(
            &live,
            &snaps,
            &snap_id,
            || Ok(false),
            |dst, src| {
                write_calls += 1;
                if write_calls == 2 {
                    return Err(LauncherError::new(
                        ErrorCode::SaveSnapshotIoFailed,
                        "Simulated 2nd write failure",
                    ));
                }
                win32_raii::copy_file_atomic_with_code(dst, src, ErrorCode::SaveSnapshotIoFailed)
            },
            false,
            None,
        )
        .expect_err("simulated 2nd write failure must error");
        assert_eq!(err.code, ErrorCode::SaveSnapshotIoFailed);
        assert!(
            !live.join("Saves").exists(),
            "newly created Saves root dir must be removed on rollback"
        );
        let leftover_rollbacks: Vec<_> = std::fs::read_dir(&snaps)
            .expect("read snaps")
            .filter_map(|e| e.ok())
            .filter(|e| {
                e.file_name()
                    .to_string_lossy()
                    .starts_with(".tmp-rollback-")
            })
            .collect();
        assert!(
            leftover_rollbacks.is_empty(),
            "rollback backup dir must be cleaned up, found: {leftover_rollbacks:?}"
        );

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn h12_staged_rollback_drop_skips_live_restore_and_failure_preserves_backup_dir() {
        let root = unique_temp_dir("h12_rollback");
        let live = root.join("live");
        let snaps = root.join("snaps");
        std::fs::create_dir_all(live.join("Saves")).expect("mkdir Saves");
        std::fs::write(live.join("Saves").join("Career"), b"live-orig").expect("write Career");

        // Unarmed (staged) drop must leave live file untouched and remove backup dir.
        let staged = SaveRestoreRollback::stage(&live, &snaps).expect("stage");
        std::fs::write(live.join("Saves").join("Career"), b"external-change").expect("modify");
        drop(staged);
        assert_eq!(
            std::fs::read(live.join("Saves").join("Career")).expect("read Career"),
            b"external-change",
            "unarmed rollback drop must not overwrite live files"
        );
        let remaining_tmps: Vec<_> = std::fs::read_dir(&snaps)
            .expect("read snaps")
            .filter_map(|e| e.ok())
            .collect();
        assert!(remaining_tmps.is_empty(), "staged backup dir cleaned up");

        // Armed rollback failure must preserve backup_dir with original payload.
        let mut armed = SaveRestoreRollback::stage(&live, &snaps).expect("stage 2");
        armed.arm();
        let ok = armed.rollback_with(|_, _| {
            Err(LauncherError::new(
                ErrorCode::SaveSnapshotIoFailed,
                "simulated restore copy failure",
            ))
        });
        assert!(!ok, "failed restore copy must report false");
        let preserved_backups: Vec<_> = std::fs::read_dir(&snaps)
            .expect("read snaps")
            .filter_map(|e| e.ok())
            .collect();
        assert_eq!(
            preserved_backups.len(),
            1,
            "backup_dir must be preserved on rollback failure"
        );
        let preserved_career = preserved_backups[0].path().join("Saves").join("Career");
        assert_eq!(
            std::fs::read(preserved_career).expect("read preserved backup"),
            b"external-change"
        );
        armed.disarm();

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn rejects_traversal_reserved_ids_and_deletes_snapshots() {
        assert_eq!(
            validate_snapshot_id("../escape")
                .expect_err("traversal")
                .code,
            ErrorCode::SaveSnapshotInvalid
        );
        assert_eq!(
            validate_snapshot_id("").expect_err("empty").code,
            ErrorCode::SaveSnapshotInvalid
        );
        assert_eq!(
            validate_save_relative_path("Saves/CON")
                .expect_err("DOS CON")
                .code,
            ErrorCode::SaveSnapshotInvalid
        );
        assert_eq!(
            validate_save_relative_path("Config.ini")
                .expect_err("Config.ini")
                .code,
            ErrorCode::SaveSnapshotInvalid
        );

        let root = unique_temp_dir("delete_snap");
        let live = root.join("live");
        let snaps = root.join("snaps");
        std::fs::create_dir_all(live.join("Saves")).expect("mkdir");
        std::fs::write(live.join("Saves").join("Career"), b"data").expect("write");

        let created = create_save_snapshot_with(&live, &snaps, None, || Ok(false), false, None)
            .expect("create");
        let id = created.snapshots[0].id.clone();

        let after_del = delete_save_snapshot_with(&live, &snaps, &id, false, None).expect("delete");
        assert!(after_del.snapshots.is_empty());
        assert!(!snaps.join(&id).exists());

        let missing_del = delete_save_snapshot_with(&live, &snaps, &id, false, None)
            .expect_err("deleting missing snapshot fails NotFound");
        assert_eq!(missing_del.code, ErrorCode::NotFound);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn list_skips_stray_and_corrupt_snapshot_subdirs() {
        let root = unique_temp_dir("list_resilient");
        let live = root.join("live");
        let snaps = root.join("snaps");
        std::fs::create_dir_all(live.join("Saves")).expect("mkdir");
        std::fs::write(live.join("Saves").join("Career"), b"data").expect("write");

        let created = create_save_snapshot_with(
            &live,
            &snaps,
            Some("Valid".to_string()),
            || Ok(false),
            false,
            None,
        )
        .expect("create valid");
        let valid_id = created.snapshots[0].id.clone();

        std::fs::create_dir_all(snaps.join(".stray-hidden")).expect("mkdir stray");
        let corrupt_dir = snaps.join("20261207-000000-corrupt");
        std::fs::create_dir_all(&corrupt_dir).expect("mkdir corrupt");
        std::fs::write(corrupt_dir.join("manifest.json"), b"{not json").expect("write corrupt");

        let listed = list_save_snapshots_with(&live, &snaps, false, None)
            .expect("listing must skip stray/corrupt dirs");
        assert_eq!(listed.snapshots.len(), 1);
        assert_eq!(listed.snapshots[0].id, valid_id);

        let restore_corrupt = restore_save_snapshot_with(
            &live,
            &snaps,
            "20261207-000000-corrupt",
            || Ok(false),
            false,
            None,
        )
        .expect_err("restore corrupt must fail loud");
        assert_eq!(restore_corrupt.code, ErrorCode::SaveSnapshotInvalid);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn restore_treats_mixed_case_ntfs_paths_as_same_file_and_rolls_back_safely() {
        let root = unique_temp_dir("mixed_case_restore");
        let live = root.join("live");
        let snaps = root.join("snaps");
        std::fs::create_dir_all(live.join("Saves")).expect("mkdir");
        std::fs::write(live.join("Settings.dat"), b"old-settings").expect("write Settings.dat");
        std::fs::write(live.join("Saves").join("Career"), b"old-career").expect("write Career");

        let created = create_save_snapshot_with(
            &live,
            &snaps,
            Some("Snap".to_string()),
            || Ok(false),
            false,
            None,
        )
        .expect("create");
        let snap_id = created.snapshots[0].id.clone();

        let manifest_path = snaps.join(&snap_id).join("manifest.json");
        let manifest_raw = std::fs::read_to_string(&manifest_path).expect("read manifest");
        let lower_manifest = manifest_raw.replace("Settings.dat", "settings.dat");
        std::fs::write(&manifest_path, lower_manifest).expect("write lower manifest");

        std::fs::write(live.join("Saves").join("StaleFile"), b"stale").expect("write stale");

        let err = restore_save_snapshot_with_ops(
            &live,
            &snaps,
            &snap_id,
            || Ok(false),
            |dst, src| {
                if dst.file_name().and_then(|n| n.to_str()) == Some("Career") {
                    return Err(LauncherError::new(
                        ErrorCode::SaveSnapshotIoFailed,
                        "simulated failure",
                    ));
                }
                win32_raii::copy_file_atomic_with_code(dst, src, ErrorCode::SaveSnapshotIoFailed)
            },
            false,
            None,
        )
        .expect_err("simulated failure");
        assert_eq!(err.code, ErrorCode::SaveSnapshotIoFailed);
        assert!(
            live.join("Settings.dat").is_file() || live.join("settings.dat").is_file(),
            "Settings.dat must not be deleted by rollback when case differs"
        );
        assert_eq!(
            std::fs::read(live.join("Settings.dat")).expect("read rolled back"),
            b"old-settings"
        );

        restore_save_snapshot_with(&live, &snaps, &snap_id, || Ok(false), false, None)
            .expect("restore");
        assert!(
            live.join("settings.dat").is_file() || live.join("Settings.dat").is_file(),
            "settings.dat must not be removed as stale"
        );
        assert!(
            !live.join("Saves").join("StaleFile").exists(),
            "StaleFile must be removed"
        );

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn m13_rejects_ads_trailing_dots_spaces_reserved_dos_and_case_dup_manifest() {
        for bad in [
            "Saves/foo:stream",
            "Saves/foo.bak ",
            "Saves/foo.",
            "Saves/CON .txt",
            "Saves/CONIN$",
            "Saves/CONOUT$",
            "Saves/CLOCK$",
        ] {
            let err = validate_save_relative_path(bad)
                .expect_err(&format!("expected rejection for {bad:?}"));
            assert_eq!(err.code, ErrorCode::SaveSnapshotInvalid, "path={bad:?}");
        }

        let root = unique_temp_dir("m13_case_dup");
        let snap_id = "20261207-000000-dup";
        let snap_dir = root.join(snap_id);
        std::fs::create_dir_all(&snap_dir).expect("mkdir snap");
        let zero_sha = "0".repeat(64);
        let manifest_json = serde_json::json!({
            "schemaVersion": 1,
            "id": snap_id,
            "label": "Dup",
            "createdAtUtc": "2026-12-07T00:00:00Z",
            "files": [
                { "relativePath": "Saves/Career", "sizeBytes": 1, "sha256": zero_sha },
                { "relativePath": "Saves/career", "sizeBytes": 1, "sha256": zero_sha }
            ]
        });
        std::fs::write(
            snap_dir.join("manifest.json"),
            serde_json::to_vec(&manifest_json).expect("json"),
        )
        .expect("write manifest");

        let err = read_and_validate_manifest(&snap_dir, snap_id)
            .expect_err("case-insensitive duplicate manifest entries must be rejected");
        assert_eq!(err.code, ErrorCode::SaveSnapshotInvalid);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn h5_prune_and_remove_dir_do_not_traverse_junctions() {
        let root = unique_temp_dir("h5_junction");
        let target = root.join("outside_target");
        let nested_empty = target.join("empty_sub");
        std::fs::create_dir_all(&nested_empty).expect("mkdir target empty_sub");

        let saves_dir = root.join("live").join("Saves");
        std::fs::create_dir_all(&saves_dir).expect("mkdir Saves");
        let link = saves_dir.join("Linked");
        let status = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(&link)
            .arg(&target)
            .status()
            .expect("invoke mklink /J");
        assert!(status.success(), "mklink /J must succeed");

        let prune_err = prune_empty_saves_subdirs(&saves_dir)
            .expect_err("prune_empty_saves_subdirs must reject junction");
        assert_eq!(prune_err.code, ErrorCode::SaveSnapshotInvalid);
        assert!(
            nested_empty.exists(),
            "prune_empty_saves_subdirs must not delete directories inside a junction target"
        );

        let rem_err = remove_dir_all_clearing_readonly(&saves_dir)
            .expect_err("remove_dir_all_clearing_readonly must reject junction");
        assert_eq!(rem_err.code, ErrorCode::SaveSnapshotInvalid);
        assert!(nested_empty.exists(), "junction target must stay intact");

        let _ = std::fs::remove_dir(&link);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn h6_restore_rejects_intermediate_junction_under_payload_and_live() {
        let root = unique_temp_dir("h6_junction");
        let live = root.join("live");
        let snaps = root.join("snaps");
        let outside = root.join("outside");
        std::fs::create_dir_all(live.join("Saves").join("Sub")).expect("mkdir live Sub");
        std::fs::create_dir_all(&outside).expect("mkdir outside");
        std::fs::write(outside.join("Career"), b"outside-secret").expect("write secret");
        std::fs::write(live.join("Saves").join("Sub").join("Career"), b"snap-data")
            .expect("write Career");

        let created = create_save_snapshot_with(&live, &snaps, None, || Ok(false), false, None)
            .expect("create");
        let snap_id = created.snapshots[0].id.clone();

        // Replace live/Saves/Sub with a junction to outside.
        let live_sub = live.join("Saves").join("Sub");
        std::fs::remove_dir_all(&live_sub).expect("remove real Sub");
        let status = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(&live_sub)
            .arg(&outside)
            .status()
            .expect("mklink /J live");
        assert!(status.success());

        let live_err =
            restore_save_snapshot_with(&live, &snaps, &snap_id, || Ok(false), false, None)
                .expect_err("restore into junction under live_dir must fail");
        assert_eq!(live_err.code, ErrorCode::SaveSnapshotInvalid);
        assert_eq!(
            std::fs::read(outside.join("Career")).expect("outside untouched"),
            b"outside-secret"
        );
        std::fs::remove_dir(&live_sub).expect("unlink live junction");

        // Now replace payload/Saves/Sub with a junction to outside.
        let payload_sub = snaps
            .join(&snap_id)
            .join("payload")
            .join("Saves")
            .join("Sub");
        std::fs::remove_dir_all(&payload_sub).expect("remove real payload Sub");
        let status2 = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(&payload_sub)
            .arg(&outside)
            .status()
            .expect("mklink /J payload");
        assert!(status2.success());

        let payload_err =
            restore_save_snapshot_with(&live, &snaps, &snap_id, || Ok(false), false, None)
                .expect_err("restore from junction under payload_root must fail");
        assert_eq!(payload_err.code, ErrorCode::SaveSnapshotInvalid);

        let _ = std::fs::remove_dir(&payload_sub);
        let _ = std::fs::remove_dir_all(&root);
    }
}
