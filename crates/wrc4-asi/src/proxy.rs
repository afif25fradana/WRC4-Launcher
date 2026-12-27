use core::ffi::c_void;
use core::sync::atomic::{AtomicUsize, Ordering};

const LOAD_LIBRARY_SEARCH_SYSTEM32: u32 = 0x0000_0800;
const ERROR_PROC_NOT_FOUND: u32 = 127;
// Windows SDK 10.0.26100.0 `um/verrsrc.h` terminal failure flags (avoids buffer-growth retry loops).
const VFF_FILEINUSE: u32 = 0x0002;
const VIF_CANNOTREADSRC: u32 = 0x0001_0000;

unsafe extern "system" {
    fn GetSystemDirectoryW(lp_buffer: *mut u16, u_size: u32) -> u32;
    fn LoadLibraryExW(
        lp_lib_file_name: *const u16,
        h_file: *mut c_void,
        dw_flags: u32,
    ) -> *mut c_void;
    fn FreeLibrary(h_lib_module: *mut c_void) -> i32;
    fn GetProcAddress(h_module: *mut c_void, lp_proc_name: *const u8) -> *const c_void;
    fn SetLastError(dw_err_code: u32);
    fn OutputDebugStringW(lp_output_string: *const u16);
}

static REAL_VERSION_DLL: AtomicUsize = AtomicUsize::new(0);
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

fn load_real_version_dll() -> *mut c_void {
    let cached = REAL_VERSION_DLL.load(Ordering::Acquire);
    if cached != 0 {
        return cached as *mut c_void;
    }

    let mut path_buf = [0u16; 276];
    // SAFETY: `path_buf` has capacity 276 and we pass 260, leaving room for `\version.dll\0`.
    let sys_len = unsafe { GetSystemDirectoryW(path_buf.as_mut_ptr(), 260) } as usize;
    if sys_len == 0 || sys_len >= 260 {
        return core::ptr::null_mut();
    }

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
    if hmod.is_null() {
        return core::ptr::null_mut();
    }

    match REAL_VERSION_DLL.compare_exchange(0, hmod as usize, Ordering::AcqRel, Ordering::Acquire) {
        Ok(_) => hmod,
        Err(winner) => {
            // SAFETY: Another thread stored the canonical handle first; drop this duplicate ref.
            unsafe {
                FreeLibrary(hmod);
            }
            winner as *mut c_void
        }
    }
}

extern "fastcall" fn resolve_export(idx: usize) -> usize {
    if idx >= RESOLVED.len() {
        return 0;
    }
    let cached = RESOLVED[idx].load(Ordering::Acquire);
    if cached != 0 {
        return cached;
    }
    let hmod = load_real_version_dll();
    if hmod.is_null() {
        return 0;
    }
    // SAFETY: `hmod` is a valid loaded module and `EXPORT_NAMES[idx]` is null-terminated ASCII.
    let proc = unsafe { GetProcAddress(hmod, EXPORT_NAMES[idx].as_ptr()) } as usize;
    if proc != 0 {
        RESOLVED[idx].store(proc, Ordering::Release);
    }
    proc
}

fn fallback_common_with(ret: u32) -> u32 {
    // SAFETY: FALLBACK_MSG is static null-terminated UTF-16; set last error
    // after OutputDebugStringW so it cannot clobber the error code.
    unsafe {
        OutputDebugStringW(FALLBACK_MSG.as_ptr());
        SetLastError(ERROR_PROC_NOT_FOUND);
    }
    ret
}

fn fallback_common() -> u32 {
    fallback_common_with(0)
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

unsafe extern "stdcall" fn fallback_32_vff(
    _a: usize,
    _b: usize,
    _c: usize,
    _d: usize,
    _e: usize,
    _f: usize,
    _g: usize,
    _h: usize,
) -> u32 {
    fallback_common_with(VFF_FILEINUSE)
}

unsafe extern "stdcall" fn fallback_32_vif(
    _a: usize,
    _b: usize,
    _c: usize,
    _d: usize,
    _e: usize,
    _f: usize,
    _g: usize,
    _h: usize,
) -> u32 {
    fallback_common_with(VIF_CANNOTREADSRC)
}

macro_rules! proxy_thunk {
    ($name:ident, $idx:expr, $fallback:ident) => {
        #[unsafe(naked)]
        #[unsafe(no_mangle)]
        /// # Safety
        ///
        /// Must only be invoked via the Win32 `version.dll` ABI matching the forwarded export.
        pub unsafe extern "system" fn $name() {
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
proxy_thunk!(proxy_VerFindFileA, 9, fallback_32_vff);
proxy_thunk!(proxy_VerFindFileW, 10, fallback_32_vff);
proxy_thunk!(proxy_VerInstallFileA, 11, fallback_32_vif);
proxy_thunk!(proxy_VerInstallFileW, 12, fallback_32_vif);
proxy_thunk!(proxy_VerQueryValueA, 13, fallback_16);
proxy_thunk!(proxy_VerQueryValueW, 14, fallback_16);

#[cfg(test)]
mod tests {
    use super::*;

    unsafe extern "system" {
        fn GetLastError() -> u32;
    }

    #[test]
    fn resolve_export_out_of_range_returns_zero() {
        assert_eq!(resolve_export(EXPORT_NAMES.len()), 0);
    }

    #[test]
    fn fallback_32_vff_and_vif_return_winver_error_masks_and_set_last_error() {
        // SAFETY: Both fallback functions ignore all arguments and set last error to ERROR_PROC_NOT_FOUND.
        let vff = unsafe { fallback_32_vff(0, 0, 0, 0, 0, 0, 0, 0) };
        // SAFETY: Reads the calling thread's Win32 last-error code set immediately above.
        let vff_err = unsafe { GetLastError() };
        assert_eq!(vff, VFF_FILEINUSE);
        assert_ne!(vff, 0);
        assert_eq!(vff_err, ERROR_PROC_NOT_FOUND);

        // SAFETY: Both fallback functions ignore all arguments and set last error to ERROR_PROC_NOT_FOUND.
        let vif = unsafe { fallback_32_vif(0, 0, 0, 0, 0, 0, 0, 0) };
        // SAFETY: Reads the calling thread's Win32 last-error code set immediately above.
        let vif_err = unsafe { GetLastError() };
        assert_eq!(vif, VIF_CANNOTREADSRC);
        assert_ne!(vif, 0);
        assert_eq!(vif_err, ERROR_PROC_NOT_FOUND);
    }
}
