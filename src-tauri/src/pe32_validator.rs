pub const REQUIRED_VERSION_EXPORTS: [&str; 17] = [
    "GetFileVersionInfoA",
    "GetFileVersionInfoByHandle",
    "GetFileVersionInfoExA",
    "GetFileVersionInfoExW",
    "GetFileVersionInfoSizeA",
    "GetFileVersionInfoSizeExA",
    "GetFileVersionInfoSizeExW",
    "GetFileVersionInfoSizeW",
    "GetFileVersionInfoW",
    "VerFindFileA",
    "VerFindFileW",
    "VerInstallFileA",
    "VerInstallFileW",
    "VerLanguageNameA",
    "VerLanguageNameW",
    "VerQueryValueA",
    "VerQueryValueW",
];

const IMAGE_FILE_MACHINE_I386: u16 = 0x014C;
const IMAGE_FILE_DLL: u16 = 0x2000;
const IMAGE_NT_OPTIONAL_HDR32_MAGIC: u16 = 0x010B;
const SECTION_HEADER_SIZE: usize = 40;
const EXPORT_DIR_SIZE: u32 = 40;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pe32Layout {
    pub opt_size: usize,
    pub section_table_off: usize,
    pub num_sections: usize,
    pub num_rvas: u32,
    pub data_dir_off: usize,
}

fn read_u16_le(bytes: &[u8], off: usize) -> Option<u16> {
    let slice: [u8; 2] = bytes.get(off..off.checked_add(2)?)?.try_into().ok()?;
    Some(u16::from_le_bytes(slice))
}

fn read_u32_le(bytes: &[u8], off: usize) -> Option<u32> {
    let slice: [u8; 4] = bytes.get(off..off.checked_add(4)?)?.try_into().ok()?;
    Some(u32::from_le_bytes(slice))
}

pub fn validate_pe32_i386_header(bytes: &[u8], require_dll: bool) -> Result<Pe32Layout, String> {
    if read_u16_le(bytes, 0) != Some(0x5A4D) {
        return Err("missing MZ header".to_string());
    }
    let e_lfanew = read_u32_le(bytes, 0x3C).ok_or("missing e_lfanew")? as usize;
    let pe_end = e_lfanew.checked_add(4).ok_or("PE header offset overflow")?;
    if e_lfanew < 0x40 || bytes.get(e_lfanew..pe_end) != Some(b"PE\0\0") {
        return Err("missing PE signature".to_string());
    }

    let machine_off = e_lfanew
        .checked_add(4)
        .ok_or("COFF machine offset overflow")?;
    let machine = read_u16_le(bytes, machine_off).ok_or("missing COFF machine")?;
    if machine != IMAGE_FILE_MACHINE_I386 {
        return Err(format!(
            "expected PE32 x86 machine 0x{IMAGE_FILE_MACHINE_I386:04X}, got 0x{machine:04X}"
        ));
    }

    let num_sections_off = e_lfanew
        .checked_add(6)
        .ok_or("NumberOfSections offset overflow")?;
    let num_sections =
        read_u16_le(bytes, num_sections_off).ok_or("missing NumberOfSections")? as usize;

    let opt_size_off = e_lfanew
        .checked_add(20)
        .ok_or("SizeOfOptionalHeader offset overflow")?;
    let opt_size = read_u16_le(bytes, opt_size_off).ok_or("missing SizeOfOptionalHeader")? as usize;

    let characteristics_off = e_lfanew
        .checked_add(22)
        .ok_or("COFF characteristics offset overflow")?;
    let characteristics =
        read_u16_le(bytes, characteristics_off).ok_or("missing COFF characteristics")?;
    if require_dll && (characteristics & IMAGE_FILE_DLL) == 0 {
        return Err("expected IMAGE_FILE_DLL characteristic (0x2000)".to_string());
    }

    let opt_off = e_lfanew
        .checked_add(24)
        .ok_or("optional header offset overflow")?;
    let section_table_off = opt_off
        .checked_add(opt_size)
        .ok_or("optional header end overflow")?;
    if opt_size < 96 || section_table_off > bytes.len() {
        return Err("truncated PE32 optional header".to_string());
    }

    let opt_magic = read_u16_le(bytes, opt_off).ok_or("missing optional header magic")?;
    if opt_magic != IMAGE_NT_OPTIONAL_HDR32_MAGIC {
        return Err(format!(
            "expected PE32 optional magic 0x{IMAGE_NT_OPTIONAL_HDR32_MAGIC:04X}, got 0x{opt_magic:04X}"
        ));
    }

    let num_rvas_off = opt_off
        .checked_add(92)
        .ok_or("NumberOfRvaAndSizes offset overflow")?;
    let num_rvas = read_u32_le(bytes, num_rvas_off).ok_or("missing NumberOfRvaAndSizes")?;
    let data_dir_off = opt_off
        .checked_add(96)
        .ok_or("data directory offset overflow")?;

    let section_table_bytes = num_sections
        .checked_mul(SECTION_HEADER_SIZE)
        .ok_or("section table size overflow")?;
    let section_table_end = section_table_off
        .checked_add(section_table_bytes)
        .ok_or("section table end overflow")?;
    if section_table_end > bytes.len() {
        return Err("truncated PE32 section table".to_string());
    }

    Ok(Pe32Layout {
        opt_size,
        section_table_off,
        num_sections,
        num_rvas,
        data_dir_off,
    })
}

fn rva_to_file_offset(
    bytes: &[u8],
    layout: &Pe32Layout,
    rva: u32,
    len: u32,
) -> Result<usize, String> {
    for i in 0..layout.num_sections {
        let rel = i
            .checked_mul(SECTION_HEADER_SIZE)
            .ok_or("section index overflow")?;
        let sec_off = layout
            .section_table_off
            .checked_add(rel)
            .ok_or("section offset overflow")?;
        let virt_size = read_u32_le(bytes, sec_off + 8).ok_or("truncated section VirtualSize")?;
        let virt_addr =
            read_u32_le(bytes, sec_off + 12).ok_or("truncated section VirtualAddress")?;
        let raw_size = read_u32_le(bytes, sec_off + 16).ok_or("truncated section SizeOfRawData")?;
        let raw_ptr =
            read_u32_le(bytes, sec_off + 20).ok_or("truncated section PointerToRawData")?;
        let span = virt_size.max(raw_size);
        let virt_end = virt_addr.saturating_add(span);
        if rva >= virt_addr && rva < virt_end {
            let delta = rva
                .checked_sub(virt_addr)
                .ok_or("RVA section delta underflow")?;
            let end_in_sec = delta.checked_add(len).ok_or("RVA section range overflow")?;
            if end_in_sec > raw_size {
                return Err("RVA range exceeds section raw size".to_string());
            }
            let file_off_u32 = raw_ptr
                .checked_add(delta)
                .ok_or("PE32 file offset overflow")?;
            let file_off =
                usize::try_from(file_off_u32).map_err(|_| "PE32 file offset exceeds usize")?;
            let len_usize = usize::try_from(len).map_err(|_| "PE32 range length exceeds usize")?;
            let file_end = file_off
                .checked_add(len_usize)
                .ok_or("PE32 file range end overflow")?;
            if file_end > bytes.len() {
                return Err("PE32 mapped range exceeds file length".to_string());
            }
            return Ok(file_off);
        }
    }
    Err(format!("failed to map RVA 0x{rva:08X} to file offset"))
}

pub fn validate_pe32_17_exports(bytes: &[u8]) -> Result<(), String> {
    let layout = validate_pe32_i386_header(bytes, true)?;
    if layout.opt_size < 104 || layout.num_rvas < 1 {
        return Err("PE32 has no export data directory".to_string());
    }
    let export_rva = read_u32_le(bytes, layout.data_dir_off).ok_or("missing export RVA")?;
    let export_size_off = layout
        .data_dir_off
        .checked_add(4)
        .ok_or("export size offset overflow")?;
    let export_size = read_u32_le(bytes, export_size_off).ok_or("missing export size")?;
    if export_rva == 0 || export_size < EXPORT_DIR_SIZE {
        return Err("empty or truncated export directory".to_string());
    }

    let export_off = rva_to_file_offset(bytes, &layout, export_rva, EXPORT_DIR_SIZE)?;
    let num_functions =
        read_u32_le(bytes, export_off + 20).ok_or("truncated export NumberOfFunctions")?;
    let num_names = read_u32_le(bytes, export_off + 24).ok_or("truncated export NumberOfNames")?;
    if num_functions < REQUIRED_VERSION_EXPORTS.len() as u32
        || num_names < REQUIRED_VERSION_EXPORTS.len() as u32
    {
        return Err(format!(
            "expected at least 17 exports, got (NumberOfFunctions={num_functions}, NumberOfNames={num_names})"
        ));
    }

    let names_rva = read_u32_le(bytes, export_off + 32).ok_or("truncated export AddressOfNames")?;
    let names_table_len = num_names
        .checked_mul(4)
        .ok_or("export AddressOfNames length overflow")?;
    let names_off = rva_to_file_offset(bytes, &layout, names_rva, names_table_len)?;

    let mut matched = [false; 17];
    for idx in 0..num_names as usize {
        let entry_rel = idx.checked_mul(4).ok_or("export name index overflow")?;
        let entry_off = names_off
            .checked_add(entry_rel)
            .ok_or("export name entry offset overflow")?;
        let nrva = read_u32_le(bytes, entry_off).ok_or("truncated export name RVA")?;
        let start = rva_to_file_offset(bytes, &layout, nrva, 1)?;
        let tail = bytes.get(start..).ok_or("export name out of bounds")?;
        let nul = tail
            .iter()
            .position(|&b| b == 0)
            .ok_or("unterminated export name")?;
        if let Ok(name) = std::str::from_utf8(&tail[..nul]) {
            for (slot, req) in matched.iter_mut().zip(REQUIRED_VERSION_EXPORTS) {
                if name == req {
                    *slot = true;
                    break;
                }
            }
        }
    }

    for (found, req) in matched.into_iter().zip(REQUIRED_VERSION_EXPORTS) {
        if !found {
            return Err(format!("missing required version.dll export: {req}"));
        }
    }

    Ok(())
}
