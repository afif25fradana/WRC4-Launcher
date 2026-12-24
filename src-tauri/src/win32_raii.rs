use sha2::{Digest, Sha256};
use std::ffi::OsStr;
use std::fmt::Write as _;
use std::fs::{File, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::MetadataExt;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use windows::Win32::Foundation::{
    CloseHandle, ERROR_NO_MORE_FILES, HANDLE, INVALID_HANDLE_VALUE, WIN32_ERROR,
};
use windows::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_NORMAL, FILE_ATTRIBUTE_READONLY, FILE_ATTRIBUTE_REPARSE_POINT,
    FILE_FLAGS_AND_ATTRIBUTES, GetFileAttributesW, INVALID_FILE_ATTRIBUTES,
    REPLACEFILE_IGNORE_MERGE_ERRORS, ReplaceFileW, SetFileAttributesW,
};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{PCWSTR, PWSTR, init_sta, w};

use crate::error::{ErrorCode, LauncherError};

#[derive(Debug)]
pub struct OwnedHandle(HANDLE);

impl OwnedHandle {
    pub fn new(handle: HANDLE) -> Option<Self> {
        if handle.0.is_null() || handle == INVALID_HANDLE_VALUE {
            None
        } else {
            Some(Self(handle))
        }
    }

    pub fn as_raw(&self) -> HANDLE {
        self.0
    }

    pub fn into_raw(self) -> HANDLE {
        let raw = self.0;
        std::mem::forget(self);
        raw
    }
}

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        if !self.0.0.is_null() && self.0 != INVALID_HANDLE_VALUE {
            // SAFETY: `OwnedHandle::new` guarantees a non-null, non-invalid handle owned solely by `self`.
            let _ = unsafe { CloseHandle(self.0) };
        }
    }
}

#[derive(Debug)]
pub struct CoTaskMemPwstr(pub PWSTR);

impl Drop for CoTaskMemPwstr {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: `self.0` was allocated by a Win32 Shell/COM allocator (`SHGetKnownFolderPath`) and is owned solely by `self`.
            unsafe { CoTaskMemFree(Some(self.0.as_ptr().cast())) };
        }
    }
}

pub(crate) fn to_wide_null(os: &OsStr) -> Result<Vec<u16>, LauncherError> {
    let mut wide = Vec::with_capacity(os.len() + 1);
    for unit in os.encode_wide() {
        if unit == 0 {
            return Err(LauncherError::new(
                ErrorCode::Win32ApiError,
                "Path contains interior NUL character",
            ));
        }
        wide.push(unit);
    }
    wide.push(0);
    Ok(wide)
}

pub fn get_file_attributes(path: &Path) -> Result<u32, LauncherError> {
    let wide = to_wide_null(path.as_os_str())?;
    // SAFETY: `wide` is NUL-terminated UTF-16 pointing to a valid buffer for the call duration.
    let attrs = unsafe { GetFileAttributesW(PCWSTR(wide.as_ptr())) };
    if attrs == INVALID_FILE_ATTRIBUTES {
        let err = std::io::Error::last_os_error();
        return Err(LauncherError::new(
            ErrorCode::Win32ApiError,
            "Failed to query file attributes",
        )
        .with_detail(format!("{}: {err}", path.display())));
    }
    Ok(attrs)
}

pub fn set_file_attributes(path: &Path, attrs: u32) -> Result<(), LauncherError> {
    let wide = to_wide_null(path.as_os_str())?;
    let effective = if attrs == 0 {
        FILE_ATTRIBUTE_NORMAL.0
    } else {
        attrs
    };
    // SAFETY: `wide` is NUL-terminated UTF-16 pointing to a valid buffer for the call duration.
    unsafe { SetFileAttributesW(PCWSTR(wide.as_ptr()), FILE_FLAGS_AND_ATTRIBUTES(effective)) }
        .map_err(|err| {
            LauncherError::new(ErrorCode::Win32ApiError, "Failed to set file attributes")
                .with_detail(format!("{}: {err}", path.display()))
        })
}

pub fn is_file_read_only(path: &Path) -> Result<bool, LauncherError> {
    let attrs = get_file_attributes(path)?;
    Ok((attrs & FILE_ATTRIBUTE_READONLY.0) != 0)
}

const HASH_BUFFER_SIZE: usize = 64 * 1024;

fn path_exists_non_reparse(path: &Path, error_code: ErrorCode) -> Result<bool, LauncherError> {
    match std::fs::symlink_metadata(path) {
        Ok(meta) => {
            if (meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0) != 0 {
                return Err(LauncherError::new(
                    error_code,
                    "Reparse points and symlinks are not allowed",
                )
                .with_detail(path.display().to_string()));
            }
            Ok(true)
        }
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(false),
        Err(err) => Err(
            LauncherError::new(error_code, "Failed to inspect path metadata")
                .with_detail(format!("{}: {err}", path.display())),
        ),
    }
}

pub(crate) fn format_sha256_hex(digest: &[u8]) -> String {
    let mut out = String::with_capacity(digest.len() * 2);
    for byte in digest {
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}

pub(crate) fn compute_file_sha256_hex(
    path: &Path,
    error_code: ErrorCode,
) -> Result<String, LauncherError> {
    reject_reparse_point(path, error_code)?;
    let mut file = File::open(path).map_err(|err| {
        LauncherError::new(error_code, "Failed to open file for SHA-256 verification")
            .with_detail(format!("{}: {err}", path.display()))
    })?;

    let mut hasher = Sha256::new();
    let mut buf = [0u8; HASH_BUFFER_SIZE];
    loop {
        match file.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => hasher.update(&buf[..n]),
            Err(err) if err.kind() == ErrorKind::Interrupted => continue,
            Err(err) => {
                return Err(LauncherError::new(
                    error_code,
                    "Failed while reading file for SHA-256 verification",
                )
                .with_detail(format!("{}: {err}", path.display())));
            }
        }
    }

    Ok(format_sha256_hex(&hasher.finalize()))
}

pub(crate) fn next_temp_path(
    target: &Path,
    error_code: ErrorCode,
) -> Result<PathBuf, LauncherError> {
    let parent = target
        .parent()
        .ok_or_else(|| LauncherError::new(error_code, "Target path has no parent directory"))?;
    let seq = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let file_name = target
        .file_name()
        .and_then(OsStr::to_str)
        .unwrap_or("file.tmp");
    Ok(parent.join(format!("{file_name}.tmp.{}.{seq}", std::process::id())))
}

pub(crate) fn stream_copy_and_hash_bounded(
    src: &Path,
    dst_tmp: &Path,
    max_bytes: u64,
    error_code: ErrorCode,
) -> Result<(u64, String), LauncherError> {
    reject_reparse_point(src, error_code)?;
    let meta = std::fs::symlink_metadata(src).map_err(|err| {
        LauncherError::new(error_code, "Failed to inspect source file")
            .with_detail(format!("{}: {err}", src.display()))
    })?;
    if !meta.is_file() {
        return Err(
            LauncherError::new(error_code, "Source entry is not a regular file")
                .with_detail(src.display().to_string()),
        );
    }
    if meta.len() > max_bytes {
        return Err(LauncherError::new(
            error_code,
            format!("File exceeds maximum allowed size of {max_bytes} bytes"),
        )
        .with_detail(format!("{} ({} bytes)", src.display(), meta.len())));
    }

    let mut dst_guard = TempFileGuard::new(dst_tmp.to_path_buf());
    let mut src_file = File::open(src).map_err(|err| {
        LauncherError::new(error_code, "Failed to open source file")
            .with_detail(format!("{}: {err}", src.display()))
    })?;
    let mut dst_file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(dst_tmp)
        .map_err(|err| {
            LauncherError::new(error_code, "Failed to create temporary destination file")
                .with_detail(format!("{}: {err}", dst_tmp.display()))
        })?;

    let mut hasher = Sha256::new();
    let mut buf = [0u8; HASH_BUFFER_SIZE];
    let mut total: u64 = 0;

    loop {
        let n = match src_file.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(err) if err.kind() == ErrorKind::Interrupted => continue,
            Err(err) => {
                return Err(
                    LauncherError::new(error_code, "Failed while reading source file")
                        .with_detail(format!("{}: {err}", src.display())),
                );
            }
        };
        total = total.checked_add(n as u64).ok_or_else(|| {
            LauncherError::new(error_code, "File size overflow while copying")
                .with_detail(src.display().to_string())
        })?;
        if total > max_bytes {
            return Err(LauncherError::new(
                error_code,
                format!("File exceeded maximum allowed size of {max_bytes} bytes while copying"),
            )
            .with_detail(src.display().to_string()));
        }
        dst_file.write_all(&buf[..n]).map_err(|err| {
            LauncherError::new(
                error_code,
                "Failed while writing temporary destination file",
            )
            .with_detail(format!("{}: {err}", dst_tmp.display()))
        })?;
        hasher.update(&buf[..n]);
    }

    dst_file.sync_all().map_err(|err| {
        LauncherError::new(error_code, "Failed to sync temporary destination file")
            .with_detail(format!("{}: {err}", dst_tmp.display()))
    })?;

    dst_guard.disarm();
    Ok((total, format_sha256_hex(&hasher.finalize())))
}

pub fn replace_file_atomic_with_code(
    target: &Path,
    replacement: &Path,
    error_code: ErrorCode,
) -> Result<(), LauncherError> {
    reject_reparse_point(replacement, error_code)?;
    if !path_exists_non_reparse(target, error_code)? {
        return std::fs::rename(replacement, target).map_err(|err| {
            LauncherError::new(error_code, "Failed to move replacement file into place")
                .with_detail(format!(
                    "{} -> {}: {err}",
                    replacement.display(),
                    target.display()
                ))
        });
    }

    let target_w = to_wide_null(target.as_os_str())?;
    let replacement_w = to_wide_null(replacement.as_os_str())?;
    // SAFETY: `target_w` and `replacement_w` are valid NUL-terminated UTF-16 buffers; `lpbackupfilename` is null.
    unsafe {
        ReplaceFileW(
            PCWSTR(target_w.as_ptr()),
            PCWSTR(replacement_w.as_ptr()),
            PCWSTR::null(),
            REPLACEFILE_IGNORE_MERGE_ERRORS,
            None,
            None,
        )
    }
    .map_err(|err| {
        LauncherError::new(error_code, "Failed to atomically replace target file").with_detail(
            format!("{} -> {}: {err}", replacement.display(), target.display()),
        )
    })
}

pub fn replace_file_atomic(target: &Path, replacement: &Path) -> Result<(), LauncherError> {
    replace_file_atomic_with_code(target, replacement, ErrorCode::ConfigWriteFailed)
}

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

pub(crate) fn write_bytes_atomic(
    target: &Path,
    bytes: &[u8],
    error_code: ErrorCode,
) -> Result<(), LauncherError> {
    let parent = target
        .parent()
        .ok_or_else(|| LauncherError::new(error_code, "Target path has no parent directory"))?;
    std::fs::create_dir_all(parent).map_err(|err| {
        LauncherError::new(error_code, "Failed to create target directory")
            .with_detail(err.to_string())
    })?;

    let tmp_path = next_temp_path(target, error_code)?;
    let mut guard = TempFileGuard::new(tmp_path.clone());

    let write_res = (|| -> Result<(), std::io::Error> {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp_path)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        Ok(())
    })();

    if let Err(err) = write_res {
        return Err(
            LauncherError::new(error_code, "Failed to write temporary file")
                .with_detail(format!("{}: {err}", tmp_path.display())),
        );
    }

    let mut ro_guard = if path_exists_non_reparse(target, error_code)? {
        FileReadOnlyGuard::clear_if_readonly(target)?
    } else {
        None
    };

    replace_file_atomic_with_code(target, &tmp_path, error_code)?;
    guard.disarm();
    if let Some(ref mut ro) = ro_guard {
        ro.disarm();
    }
    Ok(())
}

pub(crate) fn copy_file_atomic_with_code(
    target: &Path,
    source: &Path,
    error_code: ErrorCode,
) -> Result<(), LauncherError> {
    reject_reparse_point(source, error_code)?;
    let parent = target
        .parent()
        .ok_or_else(|| LauncherError::new(error_code, "Target path has no parent directory"))?;
    std::fs::create_dir_all(parent).map_err(|err| {
        LauncherError::new(error_code, "Failed to create target directory")
            .with_detail(err.to_string())
    })?;

    let tmp_path = next_temp_path(target, error_code)?;
    let mut guard = TempFileGuard::new(tmp_path.clone());

    let copy_res = (|| -> Result<(), std::io::Error> {
        let mut src_file = File::open(source)?;
        let mut dst_file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp_path)?;
        std::io::copy(&mut src_file, &mut dst_file)?;
        dst_file.sync_all()?;
        Ok(())
    })();

    if let Err(err) = copy_res {
        return Err(
            LauncherError::new(error_code, "Failed to stage copied file").with_detail(format!(
                "{} -> {}: {err}",
                source.display(),
                tmp_path.display()
            )),
        );
    }

    let mut ro_guard = if path_exists_non_reparse(target, error_code)? {
        FileReadOnlyGuard::clear_if_readonly(target)?
    } else {
        None
    };

    replace_file_atomic_with_code(target, &tmp_path, error_code)?;
    guard.disarm();
    if let Some(ref mut ro) = ro_guard {
        ro.disarm();
    }
    Ok(())
}

pub(crate) fn reject_reparse_point(
    path: &Path,
    error_code: ErrorCode,
) -> Result<(), LauncherError> {
    path_exists_non_reparse(path, error_code).map(|_| ())
}

pub(crate) fn reject_reparse_points_under(
    base: &Path,
    rel: &Path,
    error_code: ErrorCode,
) -> Result<(), LauncherError> {
    reject_reparse_point(base, error_code)?;
    let mut current = base.to_path_buf();
    for component in rel.components() {
        match component {
            Component::Normal(seg) => {
                current.push(seg);
                reject_reparse_point(&current, error_code)?;
            }
            Component::CurDir
            | Component::ParentDir
            | Component::RootDir
            | Component::Prefix(_) => {
                return Err(LauncherError::new(
                    error_code,
                    "Relative path contains disallowed segment",
                )
                .with_detail(rel.display().to_string()));
            }
        }
    }
    Ok(())
}

pub(crate) fn remove_file_if_exists_clearing_readonly(
    path: &Path,
    error_code: ErrorCode,
) -> Result<bool, LauncherError> {
    if !path_exists_non_reparse(path, error_code)? {
        return Ok(false);
    }

    let mut ro_guard = FileReadOnlyGuard::clear_if_readonly(path)?;
    match std::fs::remove_file(path) {
        Ok(()) => {
            if let Some(ref mut guard) = ro_guard {
                guard.disarm();
            }
            Ok(true)
        }
        Err(err) if err.kind() == ErrorKind::NotFound => {
            if let Some(ref mut guard) = ro_guard {
                guard.disarm();
            }
            Ok(false)
        }
        Err(err) => Err(LauncherError::new(error_code, "Failed to remove file")
            .with_detail(format!("{}: {err}", path.display()))),
    }
}

pub(crate) fn read_file_bounded(
    path: &Path,
    max_bytes: u64,
    error_code: ErrorCode,
) -> Result<Vec<u8>, LauncherError> {
    reject_reparse_point(path, error_code)?;
    let file = File::open(path).map_err(|err| {
        LauncherError::new(error_code, "Failed to open file")
            .with_detail(format!("{}: {err}", path.display()))
    })?;
    let mut buf = Vec::new();
    file.take(max_bytes.saturating_add(1))
        .read_to_end(&mut buf)
        .map_err(|err| {
            LauncherError::new(error_code, "Failed to read file")
                .with_detail(format!("{}: {err}", path.display()))
        })?;
    if (buf.len() as u64) > max_bytes {
        return Err(LauncherError::new(
            error_code,
            format!("File exceeds maximum allowed size of {max_bytes} bytes"),
        )
        .with_detail(path.display().to_string()));
    }
    Ok(buf)
}

#[derive(Debug)]
pub struct FileReadOnlyGuard {
    path: PathBuf,
    original_attrs: u32,
    armed: bool,
}

impl FileReadOnlyGuard {
    pub fn clear_if_readonly(path: &Path) -> Result<Option<Self>, LauncherError> {
        reject_reparse_point(path, ErrorCode::Win32ApiError)?;
        let attrs = get_file_attributes(path)?;
        if (attrs & FILE_ATTRIBUTE_READONLY.0) == 0 {
            return Ok(None);
        }
        let writable_attrs = attrs & !FILE_ATTRIBUTE_READONLY.0;
        set_file_attributes(path, writable_attrs)?;
        Ok(Some(Self {
            path: path.to_path_buf(),
            original_attrs: attrs,
            armed: true,
        }))
    }

    pub fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for FileReadOnlyGuard {
    fn drop(&mut self) {
        if self.armed {
            let _ = set_file_attributes(&self.path, self.original_attrs);
        }
    }
}

#[derive(Debug)]
pub struct TempFileGuard {
    path: PathBuf,
    armed: bool,
}

impl TempFileGuard {
    pub fn new(path: PathBuf) -> Self {
        Self { path, armed: true }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        if self.armed {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

#[derive(Debug)]
pub struct SuspendedProcessGuard {
    process: OwnedHandle,
    thread: OwnedHandle,
    armed: bool,
}

impl SuspendedProcessGuard {
    pub fn new(process: OwnedHandle, thread: OwnedHandle) -> Self {
        Self {
            process,
            thread,
            armed: true,
        }
    }

    pub fn process_handle(&self) -> HANDLE {
        self.process.as_raw()
    }

    pub fn resume(mut self) -> Result<(), LauncherError> {
        // SAFETY: `self.thread` is a valid suspended thread handle owned by `self`.
        let prev_suspend_count =
            unsafe { windows::Win32::System::Threading::ResumeThread(self.thread.as_raw()) };
        if prev_suspend_count == u32::MAX {
            let err = std::io::Error::last_os_error();
            return Err(LauncherError::new(
                ErrorCode::Win32ApiError,
                "Failed to resume launched process thread",
            )
            .with_detail(err.to_string()));
        }
        self.armed = false;
        Ok(())
    }
}

impl Drop for SuspendedProcessGuard {
    fn drop(&mut self) {
        if self.armed {
            // SAFETY: `self.process` is a valid live process handle owned by `self`.
            let _ = unsafe {
                windows::Win32::System::Threading::TerminateProcess(self.process.as_raw(), 1)
            };
        }
    }
}

pub(crate) fn is_wrc4_process_running() -> Result<bool, LauncherError> {
    const WRC4_PROCESS_NAME: &str = "WRC4.exe";
    // SAFETY: `TH32CS_SNAPPROCESS` with PID `0` captures a read-only system process snapshot.
    let raw_snapshot =
        unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }.map_err(|err| {
            LauncherError::new(
                ErrorCode::Win32ApiError,
                "Failed to snapshot running Windows processes",
            )
            .with_detail(err.to_string())
        })?;

    let snapshot = OwnedHandle::new(raw_snapshot).ok_or_else(|| {
        LauncherError::new(
            ErrorCode::Win32ApiError,
            "Process snapshot returned an invalid handle",
        )
    })?;

    let mut entry = PROCESSENTRY32W {
        dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };

    // SAFETY: `snapshot` is a valid `TH32CS_SNAPPROCESS` handle and `entry.dwSize` is initialized.
    if let Err(err) = unsafe { Process32FirstW(snapshot.as_raw(), &mut entry) } {
        if WIN32_ERROR::from_error(&err) == Some(ERROR_NO_MORE_FILES) {
            return Ok(false);
        }
        return Err(LauncherError::new(
            ErrorCode::Win32ApiError,
            "Failed to enumerate running Windows processes",
        )
        .with_detail(err.to_string()));
    }

    loop {
        let nul_pos = entry
            .szExeFile
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(entry.szExeFile.len());
        let exe_name = String::from_utf16_lossy(&entry.szExeFile[..nul_pos]);
        if exe_name.eq_ignore_ascii_case(WRC4_PROCESS_NAME) {
            return Ok(true);
        }

        // SAFETY: `snapshot` and `entry` remain valid across `Process32NextW` iterations.
        if let Err(err) = unsafe { Process32NextW(snapshot.as_raw(), &mut entry) } {
            if WIN32_ERROR::from_error(&err) == Some(ERROR_NO_MORE_FILES) {
                return Ok(false);
            }
            return Err(LauncherError::new(
                ErrorCode::Win32ApiError,
                "Failed to advance Windows process enumeration",
            )
            .with_detail(err.to_string()));
        }
    }
}

pub(crate) fn run_on_sta_thread<T, F>(f: F) -> Result<T, LauncherError>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, LauncherError> + Send + 'static,
{
    let handle = std::thread::spawn(move || {
        let _sta = init_sta().map_err(|err| {
            LauncherError::new(ErrorCode::Win32ApiError, "Failed to initialize COM STA")
                .with_detail(err.to_string())
        })?;
        // Scope all COM/Shell objects inside `f()` so they drop before `_sta`.
        f()
    });

    handle.join().map_err(|_| {
        LauncherError::new(ErrorCode::Win32ApiError, "COM STA worker thread panicked")
    })?
}

pub(crate) fn open_path_in_shell(path: &Path) -> Result<(), LauncherError> {
    if path.to_string_lossy().chars().any(char::is_control) {
        return Err(LauncherError::new(
            ErrorCode::InvalidGameDir,
            "Path must not contain control characters",
        ));
    }
    let cleaned = crate::strip_verbatim_drive_prefix(path);
    crate::reject_unc_path(&cleaned)?;
    let wide = to_wide_null(cleaned.as_os_str())?;

    run_on_sta_thread(move || {
        // SAFETY: COM STA is initialized; `wide` is a valid NUL-terminated UTF-16 path and `w!("open")` is a static wide literal.
        let hinst = unsafe {
            ShellExecuteW(
                None,
                w!("open"),
                PCWSTR(wide.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            )
        };
        let code = hinst.0 as isize;
        if code <= 32 {
            return Err(LauncherError::new(
                ErrorCode::Win32ApiError,
                "Failed to open target in Windows Explorer",
            )
            .with_detail(format!("ShellExecuteW returned {code}")));
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::OwnedHandle;
    use windows::Win32::Foundation::{HANDLE, INVALID_HANDLE_VALUE};
    use windows::Win32::System::Threading::{CreateEventW, SetEvent};

    #[test]
    fn rejects_null_handle() {
        assert!(OwnedHandle::new(HANDLE::default()).is_none());
    }

    #[test]
    fn rejects_invalid_handle_value() {
        assert!(OwnedHandle::new(INVALID_HANDLE_VALUE).is_none());
    }

    #[test]
    fn wraps_valid_event_handle_and_closes_on_drop() {
        // SAFETY: Passing null security attributes and unnamed manual-reset event.
        let raw = unsafe { CreateEventW(None, true, false, None) }.expect("CreateEventW");
        let owned = OwnedHandle::new(raw).expect("valid event handle");
        assert_eq!(owned.as_raw(), raw);

        // SAFETY: `raw` is a live event handle owned by `owned`.
        assert!(unsafe { SetEvent(raw) }.is_ok());

        drop(owned);

        // SAFETY: Checking that `Drop` closed `raw` via `CloseHandle`.
        assert!(unsafe { SetEvent(raw) }.is_err());
    }

    #[test]
    fn into_raw_transfers_ownership_without_closing() {
        // SAFETY: Passing null security attributes and unnamed manual-reset event.
        let raw = unsafe { CreateEventW(None, true, false, None) }.expect("CreateEventW");
        let owned = OwnedHandle::new(raw).expect("valid event handle");
        let transferred = owned.into_raw();
        assert_eq!(transferred, raw);

        // SAFETY: `transferred` must still be open because ownership was transferred.
        assert!(unsafe { SetEvent(transferred) }.is_ok());

        let cleanup = OwnedHandle::new(transferred).expect("re-wrap transferred handle");
        drop(cleanup);
    }

    #[test]
    fn readonly_guard_restores_attribute_on_drop_and_skips_when_disarmed() {
        use super::{
            FileReadOnlyGuard, get_file_attributes, is_file_read_only, set_file_attributes,
        };
        use std::time::{SystemTime, UNIX_EPOCH};
        use windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_READONLY;

        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "wrc4_win32_ro_guard_{}_{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        let file = dir.join("sample.ini");
        std::fs::write(&file, b"ok").expect("write sample");

        let initial_attrs = get_file_attributes(&file).expect("get attrs");
        set_file_attributes(&file, initial_attrs | FILE_ATTRIBUTE_READONLY.0)
            .expect("set readonly");
        assert!(is_file_read_only(&file).expect("readonly true"));

        {
            let guard = FileReadOnlyGuard::clear_if_readonly(&file)
                .expect("clear readonly")
                .expect("guard created");
            assert!(!is_file_read_only(&file).expect("readonly cleared"));
            drop(guard);
        }
        assert!(is_file_read_only(&file).expect("readonly restored on drop"));

        {
            let mut guard = FileReadOnlyGuard::clear_if_readonly(&file)
                .expect("clear readonly 2")
                .expect("guard created 2");
            guard.disarm();
        }
        assert!(!is_file_read_only(&file).expect("remains writable when disarmed"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn temp_file_guard_deletes_on_drop_unless_disarmed() {
        use super::TempFileGuard;
        use std::time::{SystemTime, UNIX_EPOCH};

        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "wrc4_win32_tmp_guard_{}_{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).expect("create temp dir");

        let p1 = dir.join("a.tmp");
        std::fs::write(&p1, b"tmp1").expect("write p1");
        {
            let guard = TempFileGuard::new(p1.clone());
            assert_eq!(guard.path(), p1.as_path());
        }
        assert!(!p1.exists(), "temp file must be deleted on drop");

        let p2 = dir.join("b.tmp");
        std::fs::write(&p2, b"tmp2").expect("write p2");
        {
            let mut guard = TempFileGuard::new(p2.clone());
            guard.disarm();
        }
        assert!(p2.exists(), "disarmed temp file must remain");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn replace_file_atomic_with_code_uses_specified_error_code_on_failure_and_replaces_on_success()
    {
        use super::replace_file_atomic_with_code;
        use crate::error::ErrorCode;
        use std::time::{SystemTime, UNIX_EPOCH};

        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "wrc4_win32_replace_code_{}_{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).expect("create temp dir");

        let target = dir.join("target.bin");
        let missing_replacement = dir.join("missing.tmp");
        let err = replace_file_atomic_with_code(
            &target,
            &missing_replacement,
            ErrorCode::StagingIoFailed,
        )
        .expect_err("missing replacement must fail");
        assert_eq!(err.code, ErrorCode::StagingIoFailed);

        std::fs::write(&target, b"old").expect("write target");
        let replacement = dir.join("new.tmp");
        std::fs::write(&replacement, b"new").expect("write replacement");
        replace_file_atomic_with_code(&target, &replacement, ErrorCode::StagingIoFailed)
            .expect("replace existing target");
        assert_eq!(std::fs::read(&target).expect("read target"), b"new");
        assert!(!replacement.exists());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn suspended_process_guard_terminates_on_drop_and_resumes_cleanly() {
        use super::{OwnedHandle, SuspendedProcessGuard, to_wide_null};
        use std::ffi::OsStr;
        use windows::Win32::Foundation::{
            DUPLICATE_SAME_ACCESS, DuplicateHandle, HANDLE, STILL_ACTIVE, WAIT_OBJECT_0,
        };
        use windows::Win32::System::Threading::{
            CREATE_NO_WINDOW, CREATE_SUSPENDED, CreateProcessW, GetCurrentProcess,
            GetExitCodeProcess, PROCESS_INFORMATION, STARTUPINFOW, TerminateProcess,
            WaitForSingleObject,
        };
        use windows::core::{PCWSTR, PWSTR};

        struct ProcessCleanup(HANDLE);
        impl Drop for ProcessCleanup {
            fn drop(&mut self) {
                // SAFETY: Best-effort test cleanup handle.
                unsafe {
                    let _ = TerminateProcess(self.0, 1);
                }
            }
        }

        let spawn_suspended = || -> (SuspendedProcessGuard, OwnedHandle) {
            let comspec = std::env::var_os("COMSPEC")
                .unwrap_or_else(|| std::ffi::OsString::from(r"C:\Windows\System32\cmd.exe"));
            let app_w = to_wide_null(&comspec).expect("comspec wide");
            let mut cmd_w = to_wide_null(OsStr::new("cmd.exe /c exit 0")).expect("cmd wide");
            let si = STARTUPINFOW {
                cb: std::mem::size_of::<STARTUPINFOW>() as u32,
                ..Default::default()
            };
            let mut pi = PROCESS_INFORMATION::default();
            // SAFETY: Valid NUL-terminated application and mutable command line buffers.
            unsafe {
                CreateProcessW(
                    PCWSTR(app_w.as_ptr()),
                    Some(PWSTR(cmd_w.as_mut_ptr())),
                    None,
                    None,
                    false,
                    CREATE_SUSPENDED | CREATE_NO_WINDOW,
                    None,
                    None,
                    &si,
                    &mut pi,
                )
            }
            .expect("CreateProcessW suspended");

            let process = OwnedHandle::new(pi.hProcess).expect("process handle");
            let thread = OwnedHandle::new(pi.hThread).expect("thread handle");
            let mut dup_raw = HANDLE::default();
            // SAFETY: Duplicating live process handle within current process.
            unsafe {
                let current = GetCurrentProcess();
                DuplicateHandle(
                    current,
                    process.as_raw(),
                    current,
                    &mut dup_raw,
                    0,
                    false,
                    DUPLICATE_SAME_ACCESS,
                )
            }
            .expect("DuplicateHandle");
            let dup = OwnedHandle::new(dup_raw).expect("dup handle");
            (SuspendedProcessGuard::new(process, thread), dup)
        };

        // 1. Drop while armed must terminate and exit non-STILL_ACTIVE.
        let (guard, dup) = spawn_suspended();
        let _cleanup = ProcessCleanup(dup.as_raw());
        drop(guard);
        // SAFETY: Waiting on valid duplicated process handle.
        let wait = unsafe { WaitForSingleObject(dup.as_raw(), 5000) };
        assert_eq!(wait, WAIT_OBJECT_0, "process must terminate on guard drop");
        let mut exit_code: u32 = 0;
        // SAFETY: Querying exit code on terminated process handle.
        unsafe { GetExitCodeProcess(dup.as_raw(), &mut exit_code) }.expect("GetExitCodeProcess");
        assert_ne!(exit_code, STILL_ACTIVE.0 as u32);

        // 2. resume() must allow process to run to completion with exit code 0.
        let (guard2, dup2) = spawn_suspended();
        let _cleanup2 = ProcessCleanup(dup2.as_raw());
        guard2.resume().expect("resume suspended process");
        // SAFETY: Waiting on valid duplicated process handle.
        let wait2 = unsafe { WaitForSingleObject(dup2.as_raw(), 5000) };
        assert_eq!(wait2, WAIT_OBJECT_0, "resumed process must exit");
        let mut exit_code2: u32 = 1;
        // SAFETY: Querying exit code on exited process handle.
        unsafe { GetExitCodeProcess(dup2.as_raw(), &mut exit_code2) }.expect("GetExitCodeProcess");
        assert_eq!(exit_code2, 0);
    }

    #[test]
    fn to_wide_null_rejects_interior_nul() {
        use super::to_wide_null;
        use crate::error::ErrorCode;
        use std::ffi::OsStr;

        let err = to_wide_null(OsStr::new("foo\0bar")).expect_err("interior NUL must fail");
        assert_eq!(err.code, ErrorCode::Win32ApiError);
    }

    #[test]
    fn file_attribute_helpers_handle_missing_writable_and_zero_attrs() {
        use super::{
            FileReadOnlyGuard, get_file_attributes, is_file_read_only, set_file_attributes,
        };
        use crate::error::ErrorCode;
        use std::time::{SystemTime, UNIX_EPOCH};
        use windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_READONLY;

        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "wrc4_win32_attrs_neg_{}_{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        let missing = dir.join("missing.txt");

        assert_eq!(
            get_file_attributes(&missing)
                .expect_err("missing attrs")
                .code,
            ErrorCode::Win32ApiError
        );
        assert_eq!(
            is_file_read_only(&missing)
                .expect_err("missing ro check")
                .code,
            ErrorCode::Win32ApiError
        );
        assert_eq!(
            FileReadOnlyGuard::clear_if_readonly(&missing)
                .expect_err("missing clear_if_readonly")
                .code,
            ErrorCode::Win32ApiError
        );

        let writable = dir.join("writable.txt");
        std::fs::write(&writable, b"ok").expect("write writable");
        assert!(
            FileReadOnlyGuard::clear_if_readonly(&writable)
                .expect("writable clear_if_readonly")
                .is_none()
        );

        let attrs = get_file_attributes(&writable).expect("attrs");
        set_file_attributes(&writable, attrs | FILE_ATTRIBUTE_READONLY.0).expect("set ro");
        assert!(is_file_read_only(&writable).expect("is ro"));
        set_file_attributes(&writable, 0).expect("set 0 maps to normal");
        assert!(!is_file_read_only(&writable).expect("ro cleared"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn write_bytes_atomic_handles_missing_parent_readonly_target_and_directory_error() {
        use super::{
            get_file_attributes, is_file_read_only, set_file_attributes, write_bytes_atomic,
        };
        use crate::error::ErrorCode;
        use std::time::{SystemTime, UNIX_EPOCH};
        use windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_READONLY;

        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "wrc4_win32_write_atomic_{}_{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).expect("create temp dir");

        let nested = dir.join("a").join("b").join("out.bin");
        write_bytes_atomic(&nested, b"v1", ErrorCode::ConfigWriteFailed)
            .expect("creates missing parent and writes");
        assert_eq!(std::fs::read(&nested).expect("read v1"), b"v1");

        let attrs = get_file_attributes(&nested).expect("attrs");
        set_file_attributes(&nested, attrs | FILE_ATTRIBUTE_READONLY.0).expect("set ro");
        write_bytes_atomic(&nested, b"v2", ErrorCode::ConfigWriteFailed)
            .expect("overwrites readonly target");
        assert_eq!(std::fs::read(&nested).expect("read v2"), b"v2");
        assert!(!is_file_read_only(&nested).expect("target writable after replace"));

        let as_dir = dir.join("subdir");
        std::fs::create_dir_all(&as_dir).expect("create subdir");
        let err = write_bytes_atomic(&as_dir, b"fail", ErrorCode::StagingIoFailed)
            .expect_err("directory target must fail");
        assert_eq!(err.code, ErrorCode::StagingIoFailed);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn remove_file_if_exists_clearing_readonly_and_read_file_bounded_handle_boundaries() {
        use super::{
            get_file_attributes, read_file_bounded, remove_file_if_exists_clearing_readonly,
            set_file_attributes,
        };
        use crate::error::ErrorCode;
        use std::time::{SystemTime, UNIX_EPOCH};
        use windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_READONLY;

        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "wrc4_win32_rem_read_{}_{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).expect("create temp dir");

        let missing = dir.join("nope.bin");
        assert!(
            !remove_file_if_exists_clearing_readonly(&missing, ErrorCode::StagingIoFailed)
                .expect("missing returns Ok(false)")
        );

        let ro_file = dir.join("ro.bin");
        std::fs::write(&ro_file, b"12345").expect("write ro_file");
        let attrs = get_file_attributes(&ro_file).expect("attrs");
        set_file_attributes(&ro_file, attrs | FILE_ATTRIBUTE_READONLY.0).expect("set ro");
        assert!(
            remove_file_if_exists_clearing_readonly(&ro_file, ErrorCode::StagingIoFailed)
                .expect("removes readonly file")
        );
        assert!(!ro_file.exists());

        let subdir = dir.join("subdir");
        std::fs::create_dir_all(&subdir).expect("create subdir");
        let rem_dir_err =
            remove_file_if_exists_clearing_readonly(&subdir, ErrorCode::StagingIoFailed)
                .expect_err("removing directory must fail");
        assert_eq!(rem_dir_err.code, ErrorCode::StagingIoFailed);

        let bounded = dir.join("bounded.bin");
        std::fs::write(&bounded, b"12345").expect("write bounded");
        assert_eq!(
            read_file_bounded(&bounded, 5, ErrorCode::ConfigParseFailed)
                .expect("exact limit succeeds"),
            b"12345"
        );
        let over_err = read_file_bounded(&bounded, 4, ErrorCode::ConfigParseFailed)
            .expect_err("limit + 1 must fail");
        assert_eq!(over_err.code, ErrorCode::ConfigParseFailed);
        let missing_err = read_file_bounded(&missing, 5, ErrorCode::ConfigParseFailed)
            .expect_err("missing file must fail");
        assert_eq!(missing_err.code, ErrorCode::ConfigParseFailed);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn open_path_in_shell_rejects_control_characters() {
        use super::open_path_in_shell;
        use crate::error::ErrorCode;
        use std::path::Path;

        for bad in [
            "C:\\Games\\WRC4\n",
            "C:\\Games\\WRC4\r",
            "C:\\Games\\WRC4\0",
            "C:\\Games\\WRC4\x1b",
        ] {
            let err = open_path_in_shell(Path::new(bad))
                .expect_err("control characters in path must fail");
            assert_eq!(err.code, ErrorCode::InvalidGameDir);
        }
    }

    #[test]
    fn copy_file_atomic_with_code_preserves_source_and_handles_missing_parent_and_readonly() {
        use super::{copy_file_atomic_with_code, set_file_attributes};
        use crate::error::ErrorCode;
        use windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_READONLY;

        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("time")
            .as_nanos();
        let dir =
            std::env::temp_dir().join(format!("wrc4_copy_atomic_{}_{nanos}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        let src = dir.join("snapshot_payload.bin");
        std::fs::write(&src, b"save-payload-v1").expect("write source");

        let nested_target = dir.join("Saves").join("PartyRally").join("SaveData.dat");
        copy_file_atomic_with_code(&nested_target, &src, ErrorCode::SaveSnapshotIoFailed)
            .expect("copy into missing parent dir succeeds");
        assert_eq!(
            std::fs::read(&nested_target).expect("read target"),
            b"save-payload-v1"
        );
        assert!(src.is_file(), "source snapshot payload must remain intact");

        set_file_attributes(&nested_target, FILE_ATTRIBUTE_READONLY.0).expect("set readonly");
        std::fs::write(&src, b"save-payload-v2").expect("update source");
        copy_file_atomic_with_code(&nested_target, &src, ErrorCode::SaveSnapshotIoFailed)
            .expect("overwrite readonly target succeeds");
        assert_eq!(
            std::fs::read(&nested_target).expect("read updated target"),
            b"save-payload-v2"
        );

        let _ = super::remove_file_if_exists_clearing_readonly(
            &nested_target,
            ErrorCode::SaveSnapshotIoFailed,
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn remove_file_if_exists_clearing_readonly_rejects_junction_without_touching_target() {
        use super::remove_file_if_exists_clearing_readonly;
        use crate::error::ErrorCode;

        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("time")
            .as_nanos();
        let root =
            std::env::temp_dir().join(format!("wrc4_raii_junction_{}_{nanos}", std::process::id()));
        let target = root.join("target");
        let link = root.join("link");
        std::fs::create_dir_all(&target).expect("mkdir target");
        let sentinel = target.join("keep.txt");
        std::fs::write(&sentinel, b"keep").expect("write sentinel");

        let status = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(&link)
            .arg(&target)
            .status()
            .expect("invoke mklink /J");
        assert!(status.success(), "mklink /J must succeed");

        let err = remove_file_if_exists_clearing_readonly(&link, ErrorCode::SaveSnapshotInvalid)
            .expect_err("junction must be rejected as reparse point");
        assert_eq!(err.code, ErrorCode::SaveSnapshotInvalid);
        assert!(
            err.message.to_ascii_lowercase().contains("reparse"),
            "expected reparse-point rejection, got: {}",
            err.message
        );
        assert!(sentinel.is_file(), "junction target must remain untouched");

        let _ = std::fs::remove_dir(&link);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn reject_reparse_points_under_rejects_intermediate_junction_and_traversal() {
        use super::{
            copy_file_atomic_with_code, reject_reparse_points_under, replace_file_atomic_with_code,
            write_bytes_atomic,
        };
        use crate::error::ErrorCode;
        use std::path::Path;

        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("time")
            .as_nanos();
        let root =
            std::env::temp_dir().join(format!("wrc4_raii_under_{}_{nanos}", std::process::id()));
        let base = root.join("base");
        let outside = root.join("outside");
        std::fs::create_dir_all(&base).expect("mkdir base");
        std::fs::create_dir_all(&outside).expect("mkdir outside");
        std::fs::write(outside.join("secret.dat"), b"secret").expect("write secret");

        let link = base.join("Saves");
        let status = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(&link)
            .arg(&outside)
            .status()
            .expect("invoke mklink /J");
        assert!(status.success(), "mklink /J must succeed");

        let err = reject_reparse_points_under(
            &base,
            Path::new("Saves/secret.dat"),
            ErrorCode::SaveSnapshotInvalid,
        )
        .expect_err("intermediate junction must be rejected");
        assert_eq!(err.code, ErrorCode::SaveSnapshotInvalid);

        let trav = reject_reparse_points_under(
            &base,
            Path::new("../outside/secret.dat"),
            ErrorCode::SaveSnapshotInvalid,
        )
        .expect_err("parent traversal must be rejected");
        assert_eq!(trav.code, ErrorCode::SaveSnapshotInvalid);

        assert_eq!(
            write_bytes_atomic(&link, b"x", ErrorCode::SaveSnapshotInvalid)
                .expect_err("write_bytes_atomic must reject junction")
                .code,
            ErrorCode::SaveSnapshotInvalid
        );
        let src = root.join("src.bin");
        std::fs::write(&src, b"abc").expect("write src");
        assert_eq!(
            copy_file_atomic_with_code(&link, &src, ErrorCode::SaveSnapshotInvalid)
                .expect_err("copy_file_atomic must reject junction target")
                .code,
            ErrorCode::SaveSnapshotInvalid
        );
        assert_eq!(
            replace_file_atomic_with_code(&link, &src, ErrorCode::SaveSnapshotInvalid)
                .expect_err("replace_file_atomic must reject junction target")
                .code,
            ErrorCode::SaveSnapshotInvalid
        );
        let read_err = super::read_file_bounded(&link, 1024, ErrorCode::SaveSnapshotInvalid)
            .expect_err("read_file_bounded must reject junction");
        assert_eq!(read_err.code, ErrorCode::SaveSnapshotInvalid);
        assert!(
            read_err.message.contains("Reparse points"),
            "unexpected read_file_bounded error: {}",
            read_err.message
        );
        let ro_err = super::FileReadOnlyGuard::clear_if_readonly(&link)
            .expect_err("clear_if_readonly must reject junction");
        assert_eq!(ro_err.code, ErrorCode::Win32ApiError);
        assert!(
            ro_err.message.contains("Reparse points"),
            "unexpected clear_if_readonly error: {}",
            ro_err.message
        );
        assert_eq!(
            std::fs::read(outside.join("secret.dat")).expect("secret intact"),
            b"secret"
        );

        let _ = std::fs::remove_dir(&link);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn stream_copy_and_hash_bounded_matches_sha256_and_cleans_up_on_limit() {
        use super::{compute_file_sha256_hex, stream_copy_and_hash_bounded};
        use crate::error::ErrorCode;

        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("time")
            .as_nanos();
        let root =
            std::env::temp_dir().join(format!("wrc4_raii_stream_{}_{nanos}", std::process::id()));
        std::fs::create_dir_all(&root).expect("mkdir root");
        let src = root.join("payload.bin");
        let dst = root.join("payload.tmp");
        let data = vec![0x5Au8; 100_000];
        std::fs::write(&src, &data).expect("write src");

        let (size, digest) =
            stream_copy_and_hash_bounded(&src, &dst, 100_000, ErrorCode::SaveSnapshotIoFailed)
                .expect("stream copy at exact bound");
        assert_eq!(size, 100_000);
        assert_eq!(std::fs::read(&dst).expect("read dst"), data);
        assert_eq!(
            digest,
            compute_file_sha256_hex(&src, ErrorCode::SaveSnapshotIoFailed).expect("sha256")
        );

        let over_dst = root.join("over.tmp");
        let err =
            stream_copy_and_hash_bounded(&src, &over_dst, 99_999, ErrorCode::SaveSnapshotIoFailed)
                .expect_err("oversized file must fail");
        assert_eq!(err.code, ErrorCode::SaveSnapshotIoFailed);
        assert!(!over_dst.exists(), "temp file must be cleaned up on error");

        let _ = std::fs::remove_dir_all(&root);
    }
}
