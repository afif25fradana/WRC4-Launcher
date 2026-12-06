use std::ffi::OsStr;
use std::fs::OpenOptions;
use std::io::Write;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use windows::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
use windows::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_NORMAL, FILE_ATTRIBUTE_READONLY, FILE_FLAGS_AND_ATTRIBUTES, GetFileAttributesW,
    INVALID_FILE_ATTRIBUTES, REPLACEFILE_IGNORE_MERGE_ERRORS, ReplaceFileW, SetFileAttributesW,
};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::core::{PCWSTR, PWSTR};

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

pub fn replace_file_atomic_with_code(
    target: &Path,
    replacement: &Path,
    error_code: ErrorCode,
) -> Result<(), LauncherError> {
    if !target.exists() {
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

    let seq = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let file_name = target
        .file_name()
        .and_then(OsStr::to_str)
        .unwrap_or("file.tmp");
    let tmp_path = parent.join(format!("{file_name}.tmp.{}.{seq}", std::process::id()));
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

    replace_file_atomic_with_code(target, &tmp_path, error_code)?;
    guard.disarm();
    Ok(())
}

#[derive(Debug)]
pub struct FileReadOnlyGuard {
    path: PathBuf,
    original_attrs: u32,
    armed: bool,
}

impl FileReadOnlyGuard {
    pub fn clear_if_readonly(path: &Path) -> Result<Option<Self>, LauncherError> {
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
}
