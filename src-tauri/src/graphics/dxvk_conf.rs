use std::path::Path;

use crate::dto::{DxvkSettings, GraphicsPipelineLibraryMode};
use crate::error::{ErrorCode, LauncherError};
use crate::win32_raii;

#[derive(Debug, Clone, Copy)]
enum DxvkKey {
    MaxFrameRate,
    PresentInterval,
    DpiAware,
    AllowFse,
    EnableGraphicsPipelineLibrary,
    SamplerAnisotropy,
}

const MANAGED_KEYS: [(&str, DxvkKey); 6] = [
    ("d3d9.maxFrameRate", DxvkKey::MaxFrameRate),
    ("d3d9.presentInterval", DxvkKey::PresentInterval),
    ("d3d9.dpiAware", DxvkKey::DpiAware),
    ("dxvk.allowFse", DxvkKey::AllowFse),
    (
        "dxvk.enableGraphicsPipelineLibrary",
        DxvkKey::EnableGraphicsPipelineLibrary,
    ),
    ("d3d9.samplerAnisotropy", DxvkKey::SamplerAnisotropy),
];

fn format_value(settings: &DxvkSettings, key: DxvkKey) -> String {
    match key {
        DxvkKey::MaxFrameRate => settings.max_frame_rate.to_string(),
        DxvkKey::PresentInterval => settings.present_interval.to_string(),
        DxvkKey::DpiAware => if settings.dpi_aware { "True" } else { "False" }.to_string(),
        DxvkKey::AllowFse => if settings.allow_fse { "True" } else { "False" }.to_string(),
        DxvkKey::EnableGraphicsPipelineLibrary => match settings.enable_graphics_pipeline_library {
            GraphicsPipelineLibraryMode::Auto => "Auto",
            GraphicsPipelineLibraryMode::True => "True",
            GraphicsPipelineLibraryMode::False => "False",
        }
        .to_string(),
        DxvkKey::SamplerAnisotropy => settings.sampler_anisotropy.to_string(),
    }
}

fn apply_value(settings: &mut DxvkSettings, key: DxvkKey, val: &str) {
    match key {
        DxvkKey::MaxFrameRate => {
            if let Ok(parsed) = val.parse::<u32>() {
                settings.max_frame_rate = parsed;
            }
        }
        DxvkKey::PresentInterval => {
            if let Ok(parsed) = val.parse::<i32>() {
                settings.present_interval = parsed;
            }
        }
        DxvkKey::DpiAware => {
            if val.eq_ignore_ascii_case("true") {
                settings.dpi_aware = true;
            } else if val.eq_ignore_ascii_case("false") {
                settings.dpi_aware = false;
            }
        }
        DxvkKey::AllowFse => {
            if val.eq_ignore_ascii_case("true") {
                settings.allow_fse = true;
            } else if val.eq_ignore_ascii_case("false") {
                settings.allow_fse = false;
            }
        }
        DxvkKey::EnableGraphicsPipelineLibrary => {
            if val.eq_ignore_ascii_case("auto") {
                settings.enable_graphics_pipeline_library = GraphicsPipelineLibraryMode::Auto;
            } else if val.eq_ignore_ascii_case("true") {
                settings.enable_graphics_pipeline_library = GraphicsPipelineLibraryMode::True;
            } else if val.eq_ignore_ascii_case("false") {
                settings.enable_graphics_pipeline_library = GraphicsPipelineLibraryMode::False;
            }
        }
        DxvkKey::SamplerAnisotropy => {
            if let Ok(parsed) = val.parse::<i32>() {
                settings.sampler_anisotropy = parsed;
            }
        }
    }
}

pub fn validate_dxvk_settings(settings: &DxvkSettings) -> Result<(), LauncherError> {
    if settings.max_frame_rate != 0 && !(30..=240).contains(&settings.max_frame_rate) {
        return Err(LauncherError::new(
            ErrorCode::ConfigWriteFailed,
            "maxFrameRate must be 0 (uncapped) or between 30 and 240",
        ));
    }
    if !matches!(settings.present_interval, -1..=2) {
        return Err(LauncherError::new(
            ErrorCode::ConfigWriteFailed,
            "presentInterval must be -1, 0, 1, or 2",
        ));
    }
    if settings.sampler_anisotropy != -1 && !(0..=16).contains(&settings.sampler_anisotropy) {
        return Err(LauncherError::new(
            ErrorCode::ConfigWriteFailed,
            "samplerAnisotropy must be -1 (game default) or between 0 and 16",
        ));
    }
    Ok(())
}

pub fn render_dxvk_conf(settings: &DxvkSettings) -> Result<String, LauncherError> {
    validate_dxvk_settings(settings)?;
    let mut out = String::new();
    for (name, key) in MANAGED_KEYS {
        out.push_str(name);
        out.push_str(" = ");
        out.push_str(&format_value(settings, key));
        out.push_str("\r\n");
    }
    Ok(out)
}

pub(crate) fn update_dxvk_conf_preserving(
    conf_path: &Path,
    settings: &DxvkSettings,
) -> Result<String, LauncherError> {
    validate_dxvk_settings(settings)?;
    if !conf_path.is_file() {
        return render_dxvk_conf(settings);
    }

    let bytes =
        win32_raii::read_file_bounded(conf_path, 1024 * 1024, ErrorCode::ConfigParseFailed)?;
    let raw = String::from_utf8(bytes).map_err(|err| {
        LauncherError::new(ErrorCode::ConfigParseFailed, "dxvk.conf is not valid UTF-8")
            .with_detail(err.to_string())
    })?;
    let content = raw.strip_prefix('\u{FEFF}').unwrap_or(&raw);

    let lines: Vec<&str> = content.lines().collect();
    let mut last_idx: [Option<usize>; MANAGED_KEYS.len()] = [None; MANAGED_KEYS.len()];
    let mut line_managed_idx: Vec<Option<usize>> = vec![None; lines.len()];

    for (idx, line) in lines.iter().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with(';') {
            continue;
        }
        if let Some((k, _)) = trimmed.split_once('=') {
            let key = k.trim();
            if let Some(m_idx) = MANAGED_KEYS.iter().position(|(mk, _)| *mk == key) {
                last_idx[m_idx] = Some(idx);
                line_managed_idx[idx] = Some(m_idx);
            }
        }
    }

    let mut out_lines: Vec<String> = Vec::with_capacity(lines.len() + MANAGED_KEYS.len());
    for (idx, line) in lines.iter().enumerate() {
        if let Some(m_idx) = line_managed_idx[idx] {
            if last_idx[m_idx] == Some(idx) {
                let (name, key) = MANAGED_KEYS[m_idx];
                out_lines.push(format!("{name} = {}", format_value(settings, key)));
            }
        } else {
            out_lines.push((*line).to_string());
        }
    }

    for (m_idx, (name, key)) in MANAGED_KEYS.iter().enumerate() {
        if last_idx[m_idx].is_none() {
            out_lines.push(format!("{name} = {}", format_value(settings, *key)));
        }
    }

    let mut result = out_lines.join("\r\n");
    if !result.is_empty() {
        result.push_str("\r\n");
    }
    Ok(result)
}

pub(crate) fn parse_dxvk_conf(raw: &str) -> DxvkSettings {
    let raw = raw.strip_prefix('\u{FEFF}').unwrap_or(raw);
    let mut cfg = DxvkSettings::default();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with(';') {
            continue;
        }
        let Some((k, v)) = trimmed.split_once('=') else {
            continue;
        };
        let key_name = k.trim();
        let val = v.trim();
        if let Some((_, key)) = MANAGED_KEYS.iter().find(|(mk, _)| *mk == key_name) {
            apply_value(&mut cfg, *key, val);
        }
    }
    cfg
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn managed_keys_round_trip_and_preserve_unknown_keys() {
        let settings = DxvkSettings {
            max_frame_rate: 144,
            present_interval: 0,
            dpi_aware: false,
            allow_fse: true,
            enable_graphics_pipeline_library: GraphicsPipelineLibraryMode::True,
            sampler_anisotropy: 8,
        };
        let rendered = render_dxvk_conf(&settings).expect("render");
        assert_eq!(parse_dxvk_conf(&rendered), settings);

        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "wrc4_dxvk_conf_test_{}_{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).expect("mkdir");
        let path = dir.join("dxvk.conf");
        std::fs::write(
            &path,
            "# user comment\r\nd3d9.customKey = keep_me\r\nd3d9.maxFrameRate = 60\r\n",
        )
        .expect("write seed");

        let updated = update_dxvk_conf_preserving(&path, &settings).expect("update");
        assert!(updated.contains("# user comment\r\n"));
        assert!(updated.contains("d3d9.customKey = keep_me\r\n"));
        assert_eq!(parse_dxvk_conf(&updated), settings);

        let bom_parsed = parse_dxvk_conf("\u{FEFF}d3d9.maxFrameRate = 144\r\n");
        assert_eq!(bom_parsed.max_frame_rate, 144);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
