use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

use crate::error::{ErrorCode, LauncherError};
use crate::win32_raii;

use super::{STAGING_SEQ, collect_live_save_files, join_relative_path};

pub(super) struct TempDirGuard {
    path: PathBuf,
    armed: bool,
}

impl TempDirGuard {
    pub(super) fn new(path: PathBuf) -> Self {
        Self { path, armed: true }
    }

    pub(super) fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        if self.armed
            && let Err(err) = remove_dir_all_clearing_readonly(&self.path)
        {
            eprintln!(
                "Failed to remove temporary snapshot dir '{}': {} ({})",
                self.path.display(),
                err.message,
                err.detail.as_deref().unwrap_or("no detail")
            );
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RollbackState {
    Staged,
    Armed,
    Disarmed,
}

pub(super) struct SaveRestoreRollback {
    live_dir: PathBuf,
    backup_dir: PathBuf,
    previous_files: Vec<String>,
    created_files: Vec<String>,
    created_dirs: Vec<String>,
    state: RollbackState,
}

impl SaveRestoreRollback {
    pub(super) fn stage(live_dir: &Path, snapshots_dir: &Path) -> Result<Self, LauncherError> {
        std::fs::create_dir_all(snapshots_dir).map_err(|err| {
            LauncherError::new(
                ErrorCode::SaveSnapshotIoFailed,
                "Failed to prepare snapshot directory for rollback",
            )
            .with_detail(err.to_string())
        })?;
        win32_raii::reject_reparse_point(snapshots_dir, ErrorCode::SaveSnapshotInvalid)?;
        let seq = STAGING_SEQ.fetch_add(1, Ordering::Relaxed);
        let backup_dir = snapshots_dir.join(format!(".tmp-rollback-{}-{seq}", std::process::id()));
        std::fs::create_dir_all(&backup_dir).map_err(|err| {
            LauncherError::new(
                ErrorCode::SaveSnapshotIoFailed,
                "Failed to create rollback staging directory",
            )
            .with_detail(err.to_string())
        })?;

        let mut guard = Self {
            live_dir: live_dir.to_path_buf(),
            backup_dir: backup_dir.clone(),
            previous_files: Vec::new(),
            created_files: Vec::new(),
            created_dirs: Vec::new(),
            state: RollbackState::Staged,
        };

        if live_dir.exists() {
            let live_entries = collect_live_save_files(live_dir)?;
            for (rel, _) in live_entries {
                win32_raii::reject_reparse_points_under(
                    live_dir,
                    Path::new(&rel),
                    ErrorCode::SaveSnapshotInvalid,
                )?;
                let src = join_relative_path(live_dir, &rel)?;
                let dst = join_relative_path(&backup_dir, &rel)?;
                win32_raii::copy_file_atomic_with_code(
                    &dst,
                    &src,
                    ErrorCode::SaveSnapshotIoFailed,
                )?;
                guard.previous_files.push(rel);
            }
        }

        Ok(guard)
    }

    pub(super) fn arm(&mut self) {
        if self.state == RollbackState::Staged {
            self.state = RollbackState::Armed;
        }
    }

    pub(super) fn record_target_dir_creation(&mut self, rel_file: &str) {
        let mut parts: Vec<&str> = rel_file.split('/').collect();
        if parts.len() <= 1 {
            return;
        }
        parts.pop();
        let mut current = String::new();
        for part in parts {
            if !current.is_empty() {
                current.push('/');
            }
            current.push_str(part);
            if !self
                .created_dirs
                .iter()
                .any(|d| d.eq_ignore_ascii_case(&current))
            {
                let candidate = self.live_dir.join(current.replace('/', "\\"));
                if !candidate.exists() {
                    self.created_dirs.push(current.clone());
                }
            }
        }
    }

    pub(super) fn record_written_file(&mut self, rel_file: &str) {
        if !self
            .previous_files
            .iter()
            .any(|p| p.eq_ignore_ascii_case(rel_file))
            && !self
                .created_files
                .iter()
                .any(|p| p.eq_ignore_ascii_case(rel_file))
        {
            self.created_files.push(rel_file.to_string());
        }
    }

    pub(super) fn disarm(&mut self) {
        self.state = RollbackState::Disarmed;
        if let Err(err) = remove_dir_all_clearing_readonly(&self.backup_dir) {
            eprintln!(
                "Failed to remove rollback backup dir '{}': {} ({})",
                self.backup_dir.display(),
                err.message,
                err.detail.as_deref().unwrap_or("no detail")
            );
        }
    }

    pub(super) fn rollback_with<W>(&mut self, mut restore_copy: W) -> bool
    where
        W: FnMut(&Path, &Path) -> Result<(), LauncherError>,
    {
        let mut any_failed = false;

        for rel in self.created_files.iter().rev() {
            match join_relative_path(&self.live_dir, rel) {
                Ok(path) => {
                    if let Err(err) = win32_raii::remove_file_if_exists_clearing_readonly(
                        &path,
                        ErrorCode::SaveSnapshotIoFailed,
                    ) {
                        any_failed = true;
                        eprintln!(
                            "Save restore rollback failed to remove created file '{}': {} ({})",
                            path.display(),
                            err.message,
                            err.detail.as_deref().unwrap_or("no detail")
                        );
                    }
                }
                Err(err) => {
                    any_failed = true;
                    eprintln!(
                        "Save restore rollback invalid created path '{rel}': {}",
                        err.message
                    );
                }
            }
        }

        for rel_dir in self.created_dirs.iter().rev() {
            let resolved_dir = if rel_dir.eq_ignore_ascii_case("Saves") {
                Ok(self.live_dir.join(rel_dir))
            } else {
                join_relative_path(&self.live_dir, rel_dir)
            };
            match resolved_dir {
                Ok(dir_path) => {
                    if let Err(err) =
                        win32_raii::reject_reparse_point(&dir_path, ErrorCode::SaveSnapshotInvalid)
                    {
                        any_failed = true;
                        eprintln!(
                            "Save restore rollback refused reparse dir '{}': {}",
                            dir_path.display(),
                            err.message
                        );
                        continue;
                    }
                    if let Err(err) = std::fs::remove_dir(&dir_path)
                        && err.kind() != ErrorKind::NotFound
                    {
                        any_failed = true;
                        eprintln!(
                            "Save restore rollback failed to remove created dir '{}': {err}",
                            dir_path.display()
                        );
                    }
                }
                Err(err) => {
                    any_failed = true;
                    eprintln!(
                        "Save restore rollback invalid created dir '{rel_dir}': {}",
                        err.message
                    );
                }
            }
        }

        for rel in &self.previous_files {
            let (src, dst) = match (
                join_relative_path(&self.backup_dir, rel),
                join_relative_path(&self.live_dir, rel),
            ) {
                (Ok(s), Ok(d)) => (s, d),
                (Err(err), _) | (_, Err(err)) => {
                    any_failed = true;
                    eprintln!(
                        "Save restore rollback invalid previous path '{rel}': {}",
                        err.message
                    );
                    continue;
                }
            };
            if let Err(err) = restore_copy(&dst, &src) {
                any_failed = true;
                eprintln!(
                    "Save restore rollback failed to restore '{}': {} ({})",
                    dst.display(),
                    err.message,
                    err.detail.as_deref().unwrap_or("no detail")
                );
            }
        }

        if any_failed {
            eprintln!(
                "Save restore rollback encountered errors; preserving backup dir '{}'",
                self.backup_dir.display()
            );
            return false;
        }

        if let Err(err) = remove_dir_all_clearing_readonly(&self.backup_dir) {
            eprintln!(
                "Failed to remove rollback backup dir '{}': {} ({})",
                self.backup_dir.display(),
                err.message,
                err.detail.as_deref().unwrap_or("no detail")
            );
            return false;
        }
        true
    }
}

impl Drop for SaveRestoreRollback {
    fn drop(&mut self) {
        match self.state {
            RollbackState::Disarmed => {}
            RollbackState::Staged => {
                if let Err(err) = remove_dir_all_clearing_readonly(&self.backup_dir) {
                    eprintln!(
                        "Failed to clean staged rollback backup dir '{}': {} ({})",
                        self.backup_dir.display(),
                        err.message,
                        err.detail.as_deref().unwrap_or("no detail")
                    );
                }
            }
            RollbackState::Armed => {
                let _ = self.rollback_with(|dst, src| {
                    win32_raii::copy_file_atomic_with_code(
                        dst,
                        src,
                        ErrorCode::SaveSnapshotIoFailed,
                    )
                });
            }
        }
    }
}

pub(super) fn remove_dir_all_clearing_readonly(dir: &Path) -> Result<(), LauncherError> {
    match std::fs::symlink_metadata(dir) {
        Ok(_) => {}
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(()),
        Err(err) => {
            return Err(LauncherError::new(
                ErrorCode::SaveSnapshotIoFailed,
                "Failed to inspect directory for removal",
            )
            .with_detail(format!("{}: {err}", dir.display())));
        }
    }
    win32_raii::reject_reparse_point(dir, ErrorCode::SaveSnapshotInvalid)?;

    let entries = std::fs::read_dir(dir).map_err(|err| {
        LauncherError::new(
            ErrorCode::SaveSnapshotIoFailed,
            "Failed to read directory for removal",
        )
        .with_detail(format!("{}: {err}", dir.display()))
    })?;
    for entry in entries {
        let entry = entry.map_err(|err| {
            LauncherError::new(
                ErrorCode::SaveSnapshotIoFailed,
                "Failed to read directory entry for removal",
            )
            .with_detail(err.to_string())
        })?;
        let path = entry.path();
        win32_raii::reject_reparse_point(&path, ErrorCode::SaveSnapshotInvalid)?;
        let meta = std::fs::symlink_metadata(&path).map_err(|err| {
            LauncherError::new(
                ErrorCode::SaveSnapshotIoFailed,
                "Failed to inspect entry for removal",
            )
            .with_detail(format!("{}: {err}", path.display()))
        })?;
        if meta.is_dir() {
            remove_dir_all_clearing_readonly(&path)?;
        } else {
            win32_raii::remove_file_if_exists_clearing_readonly(
                &path,
                ErrorCode::SaveSnapshotIoFailed,
            )?;
        }
    }
    std::fs::remove_dir(dir).map_err(|err| {
        LauncherError::new(
            ErrorCode::SaveSnapshotIoFailed,
            "Failed to remove directory",
        )
        .with_detail(format!("{}: {err}", dir.display()))
    })
}

pub(super) fn prune_empty_saves_subdirs(dir: &Path) -> Result<(), LauncherError> {
    let meta = match std::fs::symlink_metadata(dir) {
        Ok(m) => m,
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(()),
        Err(err) => {
            return Err(LauncherError::new(
                ErrorCode::SaveSnapshotIoFailed,
                "Failed to inspect Saves directory before pruning",
            )
            .with_detail(format!("{}: {err}", dir.display())));
        }
    };
    win32_raii::reject_reparse_point(dir, ErrorCode::SaveSnapshotInvalid)?;
    if !meta.is_dir() {
        return Ok(());
    }

    let entries = std::fs::read_dir(dir).map_err(|err| {
        LauncherError::new(
            ErrorCode::SaveSnapshotIoFailed,
            "Failed to read Saves directory before pruning",
        )
        .with_detail(format!("{}: {err}", dir.display()))
    })?;
    for entry in entries {
        let entry = entry.map_err(|err| {
            LauncherError::new(
                ErrorCode::SaveSnapshotIoFailed,
                "Failed to read Saves directory entry before pruning",
            )
            .with_detail(err.to_string())
        })?;
        let path = entry.path();
        win32_raii::reject_reparse_point(&path, ErrorCode::SaveSnapshotInvalid)?;
        let entry_meta = std::fs::symlink_metadata(&path).map_err(|err| {
            LauncherError::new(
                ErrorCode::SaveSnapshotIoFailed,
                "Failed to inspect Saves entry before pruning",
            )
            .with_detail(format!("{}: {err}", path.display()))
        })?;
        if entry_meta.is_dir() {
            prune_empty_saves_subdirs(&path)?;
            let _ = std::fs::remove_dir(&path);
        }
    }
    Ok(())
}
