pub fn should_hook_dialog(exe_path: &[u16], skip_env: Option<&[u16]>) -> bool {
    const TARGET: [u8; 8] = *b"wrc4.exe";
    let file_name = exe_path
        .rsplit(|&c| c == b'\\' as u16 || c == b'/' as u16)
        .next()
        .unwrap_or(&[]);
    let exe_matches = file_name.len() == TARGET.len()
        && file_name
            .iter()
            .zip(TARGET.iter())
            .all(|(&a, &b)| a <= 0x7F && (a as u8).eq_ignore_ascii_case(&b));
    exe_matches && skip_env == Some(&[b'1' as u16])
}

trait PeRead {
    fn len(&self) -> usize;
    fn read_u8(&self, offset: usize) -> Option<u8>;
    fn read_u16(&self, offset: usize) -> Option<u16>;
    fn read_u32(&self, offset: usize) -> Option<u32>;
}

struct SlicePe<'a>(&'a [u8]);

impl PeRead for SlicePe<'_> {
    fn len(&self) -> usize {
        self.0.len()
    }

    fn read_u8(&self, offset: usize) -> Option<u8> {
        self.0.get(offset).copied()
    }

    fn read_u16(&self, offset: usize) -> Option<u16> {
        let bytes: [u8; 2] = self
            .0
            .get(offset..offset.checked_add(2)?)?
            .try_into()
            .ok()?;
        Some(u16::from_le_bytes(bytes))
    }

    fn read_u32(&self, offset: usize) -> Option<u32> {
        let bytes: [u8; 4] = self
            .0
            .get(offset..offset.checked_add(4)?)?
            .try_into()
            .ok()?;
        Some(u32::from_le_bytes(bytes))
    }
}

#[cfg(target_arch = "x86")]
struct LivePe {
    base: usize,
    size: usize,
}

#[cfg(target_arch = "x86")]
impl PeRead for LivePe {
    fn len(&self) -> usize {
        self.size
    }

    fn read_u8(&self, offset: usize) -> Option<u8> {
        if offset >= self.size {
            return None;
        }
        // SAFETY: offset < self.size, and caller guarantees `base..base+size` is a readable PE image.
        Some(unsafe { ((self.base + offset) as *const u8).read_unaligned() })
    }

    fn read_u16(&self, offset: usize) -> Option<u16> {
        if offset.checked_add(2)? > self.size {
            return None;
        }
        // SAFETY: offset..offset+2 is within `self.size` of the live PE image.
        Some(unsafe { ((self.base + offset) as *const u16).read_unaligned() })
    }

    fn read_u32(&self, offset: usize) -> Option<u32> {
        if offset.checked_add(4)? > self.size {
            return None;
        }
        // SAFETY: offset..offset+4 is within `self.size` of the live PE image.
        Some(unsafe { ((self.base + offset) as *const u32).read_unaligned() })
    }
}

fn cstr_eq_ascii(pe: &dyn PeRead, offset: usize, target: &str, ignore_case: bool) -> bool {
    let target_bytes = target.as_bytes();
    for (i, &expected) in target_bytes.iter().enumerate() {
        let Some(actual) = pe.read_u8(offset.saturating_add(i)) else {
            return false;
        };
        if actual == 0 {
            return false;
        }
        let matched = if ignore_case {
            actual.eq_ignore_ascii_case(&expected)
        } else {
            actual == expected
        };
        if !matched {
            return false;
        }
    }
    pe.read_u8(offset.saturating_add(target_bytes.len())) == Some(0)
}

fn find_iat_slot_impl(pe: &dyn PeRead, dll_name: Option<&str>, fn_name: &str) -> Option<usize> {
    if pe.read_u16(0)? != 0x5A4D {
        return None;
    }
    let e_lfanew = pe.read_u32(0x3C)? as usize;
    if e_lfanew < 0x40 || pe.read_u32(e_lfanew)? != 0x0000_4550 {
        return None;
    }

    let opt_off = e_lfanew.checked_add(24)?;
    // PE32 magic is 0x010B.
    if pe.read_u16(opt_off)? != 0x010B {
        return None;
    }

    let num_rvas = pe.read_u32(opt_off.checked_add(92)?)?;
    if num_rvas < 2 {
        return None;
    }

    let import_dir_off = opt_off.checked_add(96 + 8)?;
    let import_rva = pe.read_u32(import_dir_off)? as usize;
    let import_size = pe.read_u32(import_dir_off.checked_add(4)?)? as usize;
    if import_rva == 0 || import_size < 20 {
        return None;
    }

    let import_end = import_rva.checked_add(import_size)?.min(pe.len());
    let mut desc_off = import_rva;
    while desc_off.checked_add(20)? <= import_end {
        let oft = pe.read_u32(desc_off)? as usize;
        let name_rva = pe.read_u32(desc_off + 12)? as usize;
        let ft = pe.read_u32(desc_off + 16)? as usize;
        if oft == 0 && name_rva == 0 && ft == 0 {
            break;
        }

        let dll_matches = match dll_name {
            Some(target) => name_rva != 0 && cstr_eq_ascii(pe, name_rva, target, true),
            None => true,
        };

        if dll_matches && ft != 0 {
            let lookup_rva = if oft != 0 { oft } else { ft };
            let mut idx = 0usize;
            while let Some(thunk) = pe.read_u32(lookup_rva.checked_add(idx.checked_mul(4)?)?) {
                if thunk == 0 {
                    break;
                }
                if (thunk & 0x8000_0000) == 0 {
                    let hint_name_rva = thunk as usize;
                    if cstr_eq_ascii(pe, hint_name_rva.checked_add(2)?, fn_name, false) {
                        return ft.checked_add(idx.checked_mul(4)?);
                    }
                }
                idx += 1;
            }
        }

        desc_off += 20;
    }

    None
}

pub fn find_iat_slot_in_slice(
    image: &[u8],
    dll_name: Option<&str>,
    fn_name: &str,
) -> Option<usize> {
    let pe = SlicePe(image);
    find_iat_slot_impl(&pe, dll_name, fn_name)
}

#[cfg(target_arch = "x86")]
/// # Safety
///
/// `module_base` must be `0` or the base address of a valid loaded PE32 module
/// whose `SizeOfImage` bytes are readable in the current process.
pub unsafe fn find_iat_slot_live(
    module_base: usize,
    dll_name: Option<&str>,
    fn_name: &str,
) -> Option<usize> {
    if module_base == 0 {
        return None;
    }
    let header_probe = LivePe {
        base: module_base,
        size: 0x1000,
    };
    if header_probe.read_u16(0)? != 0x5A4D {
        return None;
    }
    let e_lfanew = header_probe.read_u32(0x3C)? as usize;
    let opt_off = e_lfanew.checked_add(24)?;
    let min_header_end = opt_off.checked_add(96 + 16)?;
    if min_header_end > 0x1000 {
        return None;
    }
    let size_of_image = header_probe.read_u32(opt_off.checked_add(56)?)? as usize;
    if size_of_image < min_header_end {
        return None;
    }

    let live = LivePe {
        base: module_base,
        size: size_of_image,
    };
    find_iat_slot_impl(&live, dll_name, fn_name).map(|rva| module_base + rva)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_u16(buf: &mut [u8], offset: usize, val: u16) {
        buf[offset..offset + 2].copy_from_slice(&val.to_le_bytes());
    }

    fn write_u32(buf: &mut [u8], offset: usize, val: u32) {
        buf[offset..offset + 4].copy_from_slice(&val.to_le_bytes());
    }

    fn build_synthetic_pe32(use_oft: bool) -> Vec<u8> {
        let mut buf = vec![0u8; 0x1000];
        // DOS header
        write_u16(&mut buf, 0x00, 0x5A4D); // MZ
        write_u32(&mut buf, 0x3C, 0x80); // e_lfanew

        // NT headers at 0x80
        buf[0x80..0x84].copy_from_slice(b"PE\0\0");
        // FileHeader (20 bytes at 0x84..0x98)
        write_u16(&mut buf, 0x84, 0x014C); // x86
        write_u16(&mut buf, 0x94, 0x00E0); // SizeOfOptionalHeader

        // OptionalHeader32 at 0x98
        write_u16(&mut buf, 0x98, 0x010B); // PE32
        write_u32(&mut buf, 0x98 + 56, 0x1000); // SizeOfImage
        write_u32(&mut buf, 0x98 + 92, 16); // NumberOfRvaAndSizes

        // DataDirectory[1] (Import Directory) at OptionalHeader + 96 + 8 = 0x100
        let import_dir_rva: u32 = 0x200;
        let import_dir_size: u32 = 60; // 2 descriptors + null terminator (3 * 20)
        write_u32(&mut buf, 0x100, import_dir_rva);
        write_u32(&mut buf, 0x104, import_dir_size);

        // Descriptor 0 at 0x200: KERNEL32.dll (no target)
        write_u32(&mut buf, 0x200, if use_oft { 0x300 } else { 0 });
        write_u32(&mut buf, 0x20C, 0x400); // Name RVA
        write_u32(&mut buf, 0x210, 0x320); // FirstThunk RVA
        buf[0x400..0x40D].copy_from_slice(b"KERNEL32.dll\0");
        write_u32(&mut buf, 0x300, 0x500);
        write_u32(&mut buf, 0x320, 0x500);
        write_u16(&mut buf, 0x500, 1);
        buf[0x502..0x50F].copy_from_slice(b"GetTickCount\0");

        // Descriptor 1 at 0x214: ConfigDialog.dll
        // ILT at 0x340, IAT at 0x360
        // Entry 0: ordinal import (0x8000_0005)
        // Entry 1: ShowConfigurationDialog at 0x520
        write_u32(&mut buf, 0x214, if use_oft { 0x340 } else { 0 });
        write_u32(&mut buf, 0x214 + 12, 0x420); // Name RVA
        write_u32(&mut buf, 0x214 + 16, 0x360); // FirstThunk RVA
        buf[0x420..0x431].copy_from_slice(b"ConfigDialog.dll\0");

        if use_oft {
            write_u32(&mut buf, 0x340, 0x8000_0005);
            write_u32(&mut buf, 0x344, 0x520);
        }
        write_u32(&mut buf, 0x360, 0x8000_0005);
        write_u32(&mut buf, 0x364, 0x520);

        write_u16(&mut buf, 0x520, 0);
        buf[0x522..0x53A].copy_from_slice(b"ShowConfigurationDialog\0");

        buf
    }

    fn utf16(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    #[test]
    fn should_hook_dialog_matches_wrc4_and_env_1() {
        let one = utf16("1");
        assert!(should_hook_dialog(&utf16("WRC4.exe"), Some(&one)));
        assert!(should_hook_dialog(
            &utf16(r"C:\Program Files (x86)\Steam\steamapps\common\WRC 4\wrc4.exe"),
            Some(&one)
        ));
        assert!(should_hook_dialog(&utf16("Wrc4.EXE"), Some(&one)));
    }

    #[test]
    fn should_hook_dialog_rejects_other_exes_and_env_values() {
        let one = utf16("1");
        assert!(!should_hook_dialog(&utf16("WRC4Launcher.exe"), Some(&one)));
        assert!(!should_hook_dialog(&utf16("notepad.exe"), Some(&one)));
        assert!(!should_hook_dialog(&[], Some(&one)));
        assert!(!should_hook_dialog(&utf16("WRC4.exe"), None));
        assert!(!should_hook_dialog(&utf16("WRC4.exe"), Some(&utf16("0"))));
        assert!(!should_hook_dialog(&utf16("WRC4.exe"), Some(&[])));
        assert!(!should_hook_dialog(
            &utf16("WRC4.exe"),
            Some(&utf16("true"))
        ));
        // Non-ASCII U+0177 ('ŷ', low byte 0x77 == 'w') must not match ASCII 'w'.
        let non_ascii_wrc4 = [
            0x0177,
            b'r' as u16,
            b'c' as u16,
            b'4' as u16,
            b'.' as u16,
            b'e' as u16,
            b'x' as u16,
            b'e' as u16,
        ];
        assert!(!should_hook_dialog(&non_ascii_wrc4, Some(&one)));
    }

    #[test]
    fn find_iat_slot_finds_target_in_pe32() {
        let pe = build_synthetic_pe32(true);
        assert_eq!(
            find_iat_slot_in_slice(&pe, Some("configdialog.dll"), "ShowConfigurationDialog"),
            Some(0x364)
        );
        assert_eq!(
            find_iat_slot_in_slice(&pe, None, "ShowConfigurationDialog"),
            Some(0x364)
        );
    }

    #[test]
    fn find_iat_slot_falls_back_when_oft_is_zero() {
        let pe = build_synthetic_pe32(false);
        assert_eq!(
            find_iat_slot_in_slice(&pe, Some("ConfigDialog.dll"), "ShowConfigurationDialog"),
            Some(0x364)
        );
    }

    #[test]
    fn find_iat_slot_rejects_malformed_and_missing() {
        assert_eq!(
            find_iat_slot_in_slice(&[], None, "ShowConfigurationDialog"),
            None
        );

        let mut bad_mz = build_synthetic_pe32(true);
        bad_mz[0] = 0;
        assert_eq!(
            find_iat_slot_in_slice(&bad_mz, None, "ShowConfigurationDialog"),
            None
        );

        let mut bad_lfanew = build_synthetic_pe32(true);
        write_u32(&mut bad_lfanew, 0x3C, 0xFFFF);
        assert_eq!(
            find_iat_slot_in_slice(&bad_lfanew, None, "ShowConfigurationDialog"),
            None
        );

        let mut pe32_plus = build_synthetic_pe32(true);
        write_u16(&mut pe32_plus, 0x98, 0x020B);
        assert_eq!(
            find_iat_slot_in_slice(&pe32_plus, None, "ShowConfigurationDialog"),
            None
        );

        let pe = build_synthetic_pe32(true);
        assert_eq!(
            find_iat_slot_in_slice(&pe, Some("Other.dll"), "ShowConfigurationDialog"),
            None
        );
        assert_eq!(
            find_iat_slot_in_slice(&pe, Some("ConfigDialog.dll"), "MissingFn"),
            None
        );
    }

    #[cfg(target_arch = "x86")]
    #[test]
    fn find_iat_slot_live_works_and_validates_bounds() {
        let pe = build_synthetic_pe32(true);
        let base = pe.as_ptr() as usize;
        // SAFETY: pe is a valid 0x1000-byte PE32 image with SizeOfImage = 0x1000.
        let found = unsafe {
            find_iat_slot_live(base, Some("ConfigDialog.dll"), "ShowConfigurationDialog")
        };
        assert_eq!(found, Some(base + 0x364));

        // SAFETY: 0 is handled safely as an explicit null guard.
        let null_res = unsafe { find_iat_slot_live(0, None, "ShowConfigurationDialog") };
        assert_eq!(null_res, None);
    }
}
