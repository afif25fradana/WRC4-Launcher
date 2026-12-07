use core::ffi::c_void;
use core::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

const LOAD_LIBRARY_SEARCH_SYSTEM32: u32 = 0x0000_0800;
const ERROR_PROC_NOT_FOUND: u32 = 127;

unsafe extern "system" {
    fn GetCurrentThreadId() -> u32;
    fn GetSystemDirectoryW(lp_buffer: *mut u16, u_size: u32) -> u32;
    fn LoadLibraryExW(
        lp_lib_file_name: *const u16,
        h_file: *mut c_void,
        dw_flags: u32,
    ) -> *mut c_void;
    fn GetProcAddress(h_module: *mut c_void, lp_proc_name: *const u8) -> *const c_void;
    fn SetLastError(dw_err_code: u32);
    fn OutputDebugStringW(lp_output_string: *const u16);
}

static INIT_STATE: AtomicUsize = AtomicUsize::new(0);
static INIT_THREAD_ID: AtomicU32 = AtomicU32::new(0);
static RESOLVED: [AtomicUsize; 15] = [const { AtomicUsize::new(0) }; 15];

const EXPORT_NAMES: [&[u8]; 15] = [
    b"GetFileVersionInfoA\0",
    b"GetFileVersionInfoByHandle\0",
    b"GetFileVersionInfoExA\0",
    b"GetFileVersionInfoExW\0",
    b"GetFileVersionInfoSizeA\0",
    b"GetFileVersionInfoSizeExA\0",
    b"GetFileVersionInfoSizeExW\0",
    b"GetFileVersionInfoSizeW\0",
    b"GetFileVersionInfoW\0",
    b"VerFindFileA\0",
    b"VerFindFileW\0",
    b"VerInstallFileA\0",
    b"VerInstallFileW\0",
    b"VerQueryValueA\0",
    b"VerQueryValueW\0",
];

// UTF-16 "wrc4-asi: failed to resolve real version.dll export\0"
const FALLBACK_MSG: [u16; 52] = [
    b'w' as u16,
    b'r' as u16,
    b'c' as u16,
    b'4' as u16,
    b'-' as u16,
    b'a' as u16,
    b's' as u16,
    b'i' as u16,
    b':' as u16,
    b' ' as u16,
    b'f' as u16,
    b'a' as u16,
    b'i' as u16,
    b'l' as u16,
    b'e' as u16,
    b'd' as u16,
    b' ' as u16,
    b't' as u16,
    b'o' as u16,
    b' ' as u16,
    b'r' as u16,
    b'e' as u16,
    b's' as u16,
    b'o' as u16,
    b'l' as u16,
    b'v' as u16,
    b'e' as u16,
    b' ' as u16,
    b'r' as u16,
    b'e' as u16,
    b'a' as u16,
    b'l' as u16,
    b' ' as u16,
    b'v' as u16,
    b'e' as u16,
    b'r' as u16,
    b's' as u16,
    b'i' as u16,
    b'o' as u16,
    b'n' as u16,
    b'.' as u16,
    b'd' as u16,
    b'l' as u16,
    b'l' as u16,
    b' ' as u16,
    b'e' as u16,
    b'x' as u16,
    b'p' as u16,
    b'o' as u16,
    b'r' as u16,
    b't' as u16,
    0,
];

fn init_real_version_dll() {
    // SAFETY: GetCurrentThreadId has no preconditions and returns the calling thread ID.
    let tid = unsafe { GetCurrentThreadId() };
    if INIT_STATE
        .compare_exchange(0, 1, Ordering::Acquire, Ordering::Relaxed)
        .is_err()
    {
        if tid != 0 && INIT_THREAD_ID.load(Ordering::Acquire) == tid {
            // Avoid loader-lock deadlock if LoadLibraryExW re-enters a forwarded export on this thread.
            return;
        }
        while INIT_STATE.load(Ordering::Acquire) != 2 {
            core::hint::spin_loop();
        }
        return;
    }

    INIT_THREAD_ID.store(tid, Ordering::Release);

    let mut path_buf = [0u16; 276];
    // SAFETY: `path_buf` has capacity 276 and we pass 260, leaving room for `\version.dll\0`.
    let sys_len = unsafe { GetSystemDirectoryW(path_buf.as_mut_ptr(), 260) } as usize;
    if sys_len > 0 && sys_len < 260 {
        let suffix: [u16; 13] = [
            b'\\' as u16,
            b'v' as u16,
            b'e' as u16,
            b'r' as u16,
            b's' as u16,
            b'i' as u16,
            b'o' as u16,
            b'n' as u16,
            b'.' as u16,
            b'd' as u16,
            b'l' as u16,
            b'l' as u16,
            0,
        ];
        let start = if path_buf[sys_len - 1] == b'\\' as u16 {
            sys_len - 1
        } else {
            sys_len
        };
        path_buf[start..start + suffix.len()].copy_from_slice(&suffix);

        // SAFETY: `path_buf` is null-terminated UTF-16 pointing to System32\version.dll.
        let hmod = unsafe {
            LoadLibraryExW(
                path_buf.as_ptr(),
                core::ptr::null_mut(),
                LOAD_LIBRARY_SEARCH_SYSTEM32,
            )
        };
        if !hmod.is_null() {
            for (i, name) in EXPORT_NAMES.iter().enumerate() {
                // SAFETY: `hmod` is a valid loaded module and `name` is null-terminated ASCII.
                let proc = unsafe { GetProcAddress(hmod, name.as_ptr()) };
                RESOLVED[i].store(proc as usize, Ordering::Relaxed);
            }
        }
    }

    INIT_THREAD_ID.store(0, Ordering::Release);
    INIT_STATE.store(2, Ordering::Release);
}

extern "fastcall" fn resolve_export(idx: usize) -> usize {
    if idx >= RESOLVED.len() {
        return 0;
    }
    if INIT_STATE.load(Ordering::Acquire) != 2 {
        init_real_version_dll();
    }
    RESOLVED[idx].load(Ordering::Relaxed)
}

fn fallback_common() -> u32 {
    // SAFETY: SetLastError and OutputDebugStringW with a static null-terminated UTF-16 slice are safe.
    unsafe {
        SetLastError(ERROR_PROC_NOT_FOUND);
        OutputDebugStringW(FALLBACK_MSG.as_ptr());
    }
    0
}

unsafe extern "stdcall" fn fallback_8(_a: usize, _b: usize) -> u32 {
    fallback_common()
}

unsafe extern "stdcall" fn fallback_12(_a: usize, _b: usize, _c: usize) -> u32 {
    fallback_common()
}

unsafe extern "stdcall" fn fallback_16(_a: usize, _b: usize, _c: usize, _d: usize) -> u32 {
    fallback_common()
}

unsafe extern "stdcall" fn fallback_20(
    _a: usize,
    _b: usize,
    _c: usize,
    _d: usize,
    _e: usize,
) -> u32 {
    fallback_common()
}

unsafe extern "stdcall" fn fallback_32(
    _a: usize,
    _b: usize,
    _c: usize,
    _d: usize,
    _e: usize,
    _f: usize,
    _g: usize,
    _h: usize,
) -> u32 {
    fallback_common()
}

macro_rules! proxy_thunk {
    ($name:ident, $idx:expr, $fallback:ident) => {
        #[unsafe(naked)]
        #[unsafe(no_mangle)]
        /// # Safety
        ///
        /// Must only be invoked via the Win32 `version.dll` ABI matching the forwarded export.
        pub unsafe extern "C" fn $name() {
            core::arch::naked_asm!(
                "mov ecx, {idx}",
                "call {resolve}",
                "test eax, eax",
                "jz {fallback}",
                "jmp eax",
                idx = const $idx,
                resolve = sym resolve_export,
                fallback = sym $fallback,
            );
        }
    };
}

proxy_thunk!(proxy_GetFileVersionInfoA, 0, fallback_16);
proxy_thunk!(proxy_GetFileVersionInfoByHandle, 1, fallback_16);
proxy_thunk!(proxy_GetFileVersionInfoExA, 2, fallback_20);
proxy_thunk!(proxy_GetFileVersionInfoExW, 3, fallback_20);
proxy_thunk!(proxy_GetFileVersionInfoSizeA, 4, fallback_8);
proxy_thunk!(proxy_GetFileVersionInfoSizeExA, 5, fallback_12);
proxy_thunk!(proxy_GetFileVersionInfoSizeExW, 6, fallback_12);
proxy_thunk!(proxy_GetFileVersionInfoSizeW, 7, fallback_8);
proxy_thunk!(proxy_GetFileVersionInfoW, 8, fallback_16);
proxy_thunk!(proxy_VerFindFileA, 9, fallback_32);
proxy_thunk!(proxy_VerFindFileW, 10, fallback_32);
proxy_thunk!(proxy_VerInstallFileA, 11, fallback_32);
proxy_thunk!(proxy_VerInstallFileW, 12, fallback_32);
proxy_thunk!(proxy_VerQueryValueA, 13, fallback_16);
proxy_thunk!(proxy_VerQueryValueW, 14, fallback_16);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reentrant_init_on_same_thread_returns_without_deadlock() {
        // SAFETY: `GetCurrentThreadId` has no preconditions and always returns the calling thread's ID.
        let tid = unsafe { GetCurrentThreadId() };
        assert_ne!(tid, 0);
        INIT_THREAD_ID.store(tid, Ordering::Release);
        INIT_STATE.store(1, Ordering::Release);

        let resolved = resolve_export(0);
        assert_eq!(resolved, 0);

        INIT_THREAD_ID.store(0, Ordering::Release);
        INIT_STATE.store(0, Ordering::Release);
    }
}
