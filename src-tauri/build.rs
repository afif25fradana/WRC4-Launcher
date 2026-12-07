use std::path::PathBuf;

fn read_u16_le(bytes: &[u8], off: usize) -> Option<u16> {
    let slice: [u8; 2] = bytes.get(off..off.checked_add(2)?)?.try_into().ok()?;
    Some(u16::from_le_bytes(slice))
}

fn read_u32_le(bytes: &[u8], off: usize) -> Option<u32> {
    let slice: [u8; 4] = bytes.get(off..off.checked_add(4)?)?.try_into().ok()?;
    Some(u32::from_le_bytes(slice))
}

fn validate_pe32_17_exports(bytes: &[u8]) -> Result<(), String> {
    if read_u16_le(bytes, 0) != Some(0x5A4D) {
        return Err("missing MZ header".to_string());
    }
    let e_lfanew = read_u32_le(bytes, 0x3C).ok_or("missing e_lfanew")? as usize;
    if e_lfanew < 0x40 || bytes.get(e_lfanew..e_lfanew + 4) != Some(b"PE\0\0") {
        return Err("missing PE signature".to_string());
    }
    let machine = read_u16_le(bytes, e_lfanew + 4).ok_or("missing COFF machine")?;
    if machine != 0x014C {
        return Err(format!(
            "expected PE32 x86 machine 0x014C, got 0x{machine:04X}"
        ));
    }
    let num_sections = read_u16_le(bytes, e_lfanew + 6).ok_or("missing NumberOfSections")? as usize;
    let opt_size =
        read_u16_le(bytes, e_lfanew + 20).ok_or("missing SizeOfOptionalHeader")? as usize;
    let opt_off = e_lfanew + 24;
    if opt_size < 104 || opt_off + opt_size > bytes.len() {
        return Err("truncated PE32 optional header".to_string());
    }
    let opt_magic = read_u16_le(bytes, opt_off).ok_or("missing optional header magic")?;
    if opt_magic != 0x010B {
        return Err(format!(
            "expected PE32 optional magic 0x010B, got 0x{opt_magic:04X}"
        ));
    }
    let num_rvas = read_u32_le(bytes, opt_off + 92).ok_or("missing NumberOfRvaAndSizes")?;
    if num_rvas < 1 {
        return Err("PE32 has no export data directory".to_string());
    }
    let export_rva = read_u32_le(bytes, opt_off + 96).ok_or("missing export RVA")?;
    let export_size = read_u32_le(bytes, opt_off + 100).ok_or("missing export size")?;
    if export_rva == 0 || export_size < 40 {
        return Err("empty or truncated export directory".to_string());
    }

    let sec_table_off = opt_off + opt_size;
    let mut export_file_off = None;
    for i in 0..num_sections {
        let sec_off = sec_table_off + i * 40;
        let virt_size = read_u32_le(bytes, sec_off + 8).ok_or("truncated section VirtualSize")?;
        let virt_addr =
            read_u32_le(bytes, sec_off + 12).ok_or("truncated section VirtualAddress")?;
        let raw_size = read_u32_le(bytes, sec_off + 16).ok_or("truncated section SizeOfRawData")?;
        let raw_ptr =
            read_u32_le(bytes, sec_off + 20).ok_or("truncated section PointerToRawData")?;
        let span = virt_size.max(raw_size);
        if export_rva >= virt_addr && export_rva < virt_addr.saturating_add(span) {
            let delta = export_rva - virt_addr;
            if delta.saturating_add(40) <= raw_size {
                export_file_off = Some((raw_ptr + delta) as usize);
                break;
            }
        }
    }

    let export_off = export_file_off.ok_or("failed to map export RVA to file offset")?;
    let num_functions =
        read_u32_le(bytes, export_off + 20).ok_or("truncated export NumberOfFunctions")?;
    let num_names = read_u32_le(bytes, export_off + 24).ok_or("truncated export NumberOfNames")?;
    if num_functions < 17 || num_names < 17 {
        return Err(format!(
            "expected at least 17 exports, got (NumberOfFunctions={num_functions}, NumberOfNames={num_names})"
        ));
    }

    let names_rva = read_u32_le(bytes, export_off + 32).ok_or("truncated export AddressOfNames")?;
    let mut names_file_off = None;
    for i in 0..num_sections {
        let sec_off = sec_table_off + i * 40;
        let virt_size = read_u32_le(bytes, sec_off + 8).unwrap_or(0);
        let virt_addr = read_u32_le(bytes, sec_off + 12).unwrap_or(0);
        let raw_size = read_u32_le(bytes, sec_off + 16).unwrap_or(0);
        let raw_ptr = read_u32_le(bytes, sec_off + 20).unwrap_or(0);
        let span = virt_size.max(raw_size);
        if names_rva >= virt_addr && names_rva < virt_addr.saturating_add(span) {
            let delta = names_rva - virt_addr;
            if delta.saturating_add(num_names * 4) <= raw_size {
                names_file_off = Some((raw_ptr + delta) as usize);
                break;
            }
        }
    }
    let names_off = names_file_off.ok_or("failed to map AddressOfNames RVA to file offset")?;
    let mut exported_names: Vec<&str> = Vec::with_capacity(num_names as usize);
    for idx in 0..num_names as usize {
        let nrva = read_u32_le(bytes, names_off + idx * 4).ok_or("truncated export name RVA")?;
        for i in 0..num_sections {
            let sec_off = sec_table_off + i * 40;
            let virt_size = read_u32_le(bytes, sec_off + 8).unwrap_or(0);
            let virt_addr = read_u32_le(bytes, sec_off + 12).unwrap_or(0);
            let raw_size = read_u32_le(bytes, sec_off + 16).unwrap_or(0);
            let raw_ptr = read_u32_le(bytes, sec_off + 20).unwrap_or(0);
            let span = virt_size.max(raw_size);
            if nrva >= virt_addr && nrva < virt_addr.saturating_add(span) {
                let start = (raw_ptr + (nrva - virt_addr)) as usize;
                if let Some(tail) = bytes.get(start..)
                    && let Some(nul) = tail.iter().position(|&b| b == 0)
                    && let Ok(name) = std::str::from_utf8(&tail[..nul])
                {
                    exported_names.push(name);
                }
                break;
            }
        }
    }

    const REQUIRED_VERSION_EXPORTS: [&str; 17] = [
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
    for req in REQUIRED_VERSION_EXPORTS {
        if !exported_names.contains(&req) {
            return Err(format!("missing required version.dll export: {req}"));
        }
    }

    Ok(())
}

fn main() {
    tauri_build::build();

    if std::env::var_os("CARGO_FEATURE_EMBED_ASI").is_some() {
        println!("cargo::rerun-if-env-changed=WRC4_ASI_EMBED_PATH");

        let manifest_dir = PathBuf::from(
            std::env::var_os("CARGO_MANIFEST_DIR")
                .unwrap_or_else(|| panic!("CARGO_MANIFEST_DIR must be set")),
        );
        let raw_path = std::env::var_os("WRC4_ASI_EMBED_PATH")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                manifest_dir.join("../target/i686-pc-windows-msvc/release/wrc4_asi.dll")
            });
        let candidate = if raw_path.is_absolute() {
            raw_path
        } else {
            manifest_dir.join(raw_path)
        };
        let resolved = std::fs::canonicalize(&candidate).unwrap_or_else(|err| {
            panic!(
                "embed-asi enabled, but failed to resolve wrc4_asi.dll at {}: {err}",
                candidate.display()
            )
        });

        println!("cargo::rerun-if-changed={}", resolved.display());

        let bytes = std::fs::read(&resolved).unwrap_or_else(|err| {
            panic!(
                "embed-asi enabled, but failed to read {}: {err}",
                resolved.display()
            )
        });
        if let Err(reason) = validate_pe32_17_exports(&bytes) {
            panic!(
                "embed-asi validation failed for {}: {reason}",
                resolved.display()
            );
        }

        println!(
            "cargo::rustc-env=WRC4_ASI_RESOLVED_PATH={}",
            resolved.display()
        );
    }
}
