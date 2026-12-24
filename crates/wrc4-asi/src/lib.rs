pub mod pe;
#[cfg(target_arch = "x86")]
pub mod proxy;

#[cfg(any(target_arch = "x86", test))]
fn is_valid_hook_target(orig: usize, hook_addr: usize) -> bool {
    orig != 0 && orig != hook_addr
}

#[cfg(target_arch = "x86")]
mod hook {
    use core::ffi::c_void;
    use core::sync::atomic::{AtomicUsize, Ordering};

    const DLL_PROCESS_ATTACH: u32 = 1;
    const PAGE_READWRITE: u32 = 0x04;

    static ORIG_SHOW_CONFIG_DIALOG: AtomicUsize = AtomicUsize::new(0);

    unsafe extern "system" {
        fn GetModuleFileNameW(h_module: *mut c_void, lp_filename: *mut u16, n_size: u32) -> u32;
        fn GetEnvironmentVariableW(lp_name: *const u16, lp_buffer: *mut u16, n_size: u32) -> u32;
        fn GetModuleHandleW(lp_module_name: *const u16) -> *mut c_void;
        fn VirtualProtect(
            lp_address: *mut c_void,
            dw_size: usize,
            fl_new_protect: u32,
            lpfl_old_protect: *mut u32,
        ) -> i32;
    }

    struct VirtualProtectGuard {
        addr: *mut c_void,
        size: usize,
        old_protect: u32,
    }

    impl VirtualProtectGuard {
        unsafe fn new(addr: *mut c_void, size: usize, new_protect: u32) -> Option<Self> {
            let mut old_protect = 0u32;
            // SAFETY: Caller guarantees `addr..addr+size` is a valid virtual memory region.
            let ok = unsafe { VirtualProtect(addr, size, new_protect, &mut old_protect) };
            if ok == 0 {
                None
            } else {
                Some(Self {
                    addr,
                    size,
                    old_protect,
                })
            }
        }
    }

    impl Drop for VirtualProtectGuard {
        fn drop(&mut self) {
            let mut unused = 0u32;
            // SAFETY: Restores the exact protection saved when `VirtualProtectGuard` was created.
            unsafe {
                VirtualProtect(self.addr, self.size, self.old_protect, &mut unused);
            }
        }
    }

    unsafe extern "C" fn hook_show_configuration_dialog(_b_skip: u32, p_arg2: *mut c_void) -> i32 {
        let orig = ORIG_SHOW_CONFIG_DIALOG.load(Ordering::Acquire);
        let hook_addr = hook_show_configuration_dialog as *const () as usize;
        if !crate::is_valid_hook_target(orig, hook_addr) {
            return 0;
        }
        // SAFETY: `orig` was captured from the IAT slot for `ShowConfigurationDialog`,
        // which takes a 32-bit BOOL-widened `b_skip` on x86 cdecl (`extern "C" fn(u32, *mut c_void) -> i32`).
        let orig_fn: unsafe extern "C" fn(u32, *mut c_void) -> i32 =
            unsafe { core::mem::transmute(orig) };
        // SAFETY: Invoking the original function with `b_skip = 1` skips the stock dialog.
        unsafe { orig_fn(1u32, p_arg2) }
    }

    fn read_exe_path(buf: &mut [u16; 512]) -> Option<&[u16]> {
        // SAFETY: `buf` is a writable 512-unit UTF-16 buffer; null module queries the current exe.
        let len = unsafe {
            GetModuleFileNameW(core::ptr::null_mut(), buf.as_mut_ptr(), buf.len() as u32)
        };
        if len == 0 || len as usize >= buf.len() {
            return None;
        }
        Some(&buf[..len as usize])
    }

    fn read_skip_env(buf: &mut [u16; 64]) -> Option<&[u16]> {
        // UTF-16 "WRC4_LAUNCHER_SKIP_DIALOG\0"
        const VAR_NAME: [u16; 26] = [
            b'W' as u16,
            b'R' as u16,
            b'C' as u16,
            b'4' as u16,
            b'_' as u16,
            b'L' as u16,
            b'A' as u16,
            b'U' as u16,
            b'N' as u16,
            b'C' as u16,
            b'H' as u16,
            b'E' as u16,
            b'R' as u16,
            b'_' as u16,
            b'S' as u16,
            b'K' as u16,
            b'I' as u16,
            b'P' as u16,
            b'_' as u16,
            b'D' as u16,
            b'I' as u16,
            b'A' as u16,
            b'L' as u16,
            b'O' as u16,
            b'G' as u16,
            0,
        ];
        // SAFETY: `VAR_NAME` is null-terminated UTF-16 and `buf` has capacity 64.
        let len = unsafe {
            GetEnvironmentVariableW(VAR_NAME.as_ptr(), buf.as_mut_ptr(), buf.len() as u32)
        };
        if len == 0 || len as usize >= buf.len() {
            return None;
        }
        Some(&buf[..len as usize])
    }

    #[unsafe(no_mangle)]
    /// # Safety
    ///
    /// Standard Windows `DllMain` entry point invoked by the OS loader.
    pub unsafe extern "system" fn DllMain(
        _hinst_dll: *mut c_void,
        fdw_reason: u32,
        _lpv_reserved: *mut c_void,
    ) -> i32 {
        if fdw_reason == DLL_PROCESS_ATTACH {
            let mut exe_buf = [0u16; 512];
            if let Some(exe_path) = read_exe_path(&mut exe_buf) {
                let mut env_buf = [0u16; 64];
                let skip_env = read_skip_env(&mut env_buf);
                if crate::pe::should_hook_dialog(exe_path, skip_env) {
                    // SAFETY: Null module name returns the base address of the main executable.
                    let main_mod = unsafe { GetModuleHandleW(core::ptr::null()) };
                    // SAFETY: `main_mod` is the main executable PE32 image in memory.
                    if let Some(slot_addr) = unsafe {
                        crate::pe::find_iat_slot_live(
                            main_mod as usize,
                            Some("LauncherDialogDLL.dll"),
                            "ShowConfigurationDialog",
                        )
                    } {
                        let slot_ptr = slot_addr as *mut usize;
                        // SAFETY: `slot_ptr` points to a single pointer-sized IAT slot in the main image.
                        if let Some(_guard) = unsafe {
                            VirtualProtectGuard::new(
                                slot_ptr.cast::<c_void>(),
                                core::mem::size_of::<usize>(),
                                PAGE_READWRITE,
                            )
                        } {
                            // SAFETY: `slot_ptr` is valid and readable/writable under `VirtualProtectGuard`.
                            let orig = unsafe { slot_ptr.read() };
                            let hook_addr = hook_show_configuration_dialog as *const () as usize;
                            if crate::is_valid_hook_target(orig, hook_addr) {
                                ORIG_SHOW_CONFIG_DIALOG.store(orig, Ordering::Release);
                                // SAFETY: `slot_ptr` is writable under `VirtualProtectGuard`.
                                unsafe { slot_ptr.write(hook_addr) };
                            }
                        }
                    }
                }
            }
        }
        1
    }
}

#[cfg(test)]
mod tests {
    use super::is_valid_hook_target;

    #[test]
    fn hook_target_guard_rejects_null_and_self_hook() {
        let hook_addr = 0x1000_1234usize;
        assert!(!is_valid_hook_target(0, hook_addr));
        assert!(!is_valid_hook_target(hook_addr, hook_addr));
        assert!(is_valid_hook_target(0x2000_5678usize, hook_addr));
    }
}
