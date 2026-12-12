//! Screenshot detection, template-driven filename generation, path-safe subfolder support,
//! per-app/per-site folder routing, cross-drive move, and collision-safe annotated copy naming.

use std::fs;
use std::path::{Component, Path, PathBuf};
use std::thread;
use std::time::Duration;

use crate::privacy::{resolve_folder_rule, FolderRule};
use crate::win32::{ActiveWindowInfo, LocalStamp};

const IMAGE_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "webp", "bmp"];
const MAX_COMPONENT_CHARS: usize = 72;

pub const DEFAULT_FILENAME_TEMPLATE: &str = "{site}_{date}";

pub const TEMPLATE_PRESETS: &[&str] = &[
    "{site}_{date}",
    "{site}_{date}_{time}",
    "{date}_{site}",
    "{app}__{title}",
];

pub const TEMPLATE_TOKENS: &[&str] = &[
    "{site}",
    "{date}",
    "{time}",
    "{datetime}",
    "{app}",
    "{title}",
    "{year}",
    "{month}",
    "{day}",
    "/",
];

/// Returns true if the file has a supported screenshot image extension.
pub fn is_supported_image(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|ext| IMAGE_EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

/// Returns true for generic OS/tool screenshot names that should be renamed.
pub fn is_generic_screenshot_name(file_name: &str) -> bool {
    let lower = file_name.trim().to_ascii_lowercase();
    let lower_unicode = file_name.trim().to_lowercase();

    lower.starts_with("screenshot")
        || lower.starts_with("screen shot")
        || lower.starts_with("snip")
        || lower.starts_with("image")
        || lower.starts_with("capture")
        || lower_unicode.starts_with("снимок экрана")
        || lower_unicode.starts_with("скриншот")
}

fn is_windows_reserved_name(name: &str) -> bool {
    let base = name.split('.').next().unwrap_or(name).to_ascii_uppercase();
    matches!(
        base.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    )
}

/// Sanitizes an arbitrary window title, domain, or process name into a safe Windows filename segment.
pub fn sanitize_component(raw: &str, fallback: &str) -> String {
    let mut out = String::with_capacity(raw.len().min(MAX_COMPONENT_CHARS));
    let mut prev_underscore = false;

    for ch in raw.trim().chars() {
        let invalid = matches!(ch, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*')
            || ch.is_control();
        let mapped = if invalid || ch.is_whitespace() {
            '_'
        } else {
            ch
        };

        if mapped == '_' {
            if !prev_underscore && !out.is_empty() {
                out.push('_');
                prev_underscore = true;
            }
        } else {
            out.push(mapped);
            prev_underscore = false;
        }

        if out.chars().count() >= MAX_COMPONENT_CHARS {
            break;
        }
    }

    let trimmed = out.trim_matches(|c| c == '_' || c == '.' || c == ' ');
    if trimmed.is_empty() || trimmed == "." || trimmed == ".." {
        fallback.to_string()
    } else if is_windows_reserved_name(trimmed) {
        format!("_{trimmed}")
    } else {
        trimmed.to_string()
    }
}

/// Sanitizes a single rendered template segment while preserving intentional `__` separators.
fn sanitize_template_segment(raw: &str, fallback: &str) -> String {
    let mut out = String::with_capacity(raw.len().min(MAX_COMPONENT_CHARS + 16));
    for ch in raw.trim().chars() {
        let invalid = matches!(ch, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*')
            || ch.is_control();
        let mapped = if invalid || ch.is_whitespace() {
            '_'
        } else {
            ch
        };
        out.push(mapped);
        if out.chars().count() >= MAX_COMPONENT_CHARS + 24 {
            break;
        }
    }
    let trimmed = out.trim_matches(|c| c == '.' || c == ' ');
    let trimmed = trimmed.trim_matches('_');
    if trimmed.is_empty() || trimmed == "." || trimmed == ".." {
        fallback.to_string()
    } else if is_windows_reserved_name(trimmed) {
        format!("_{trimmed}")
    } else {
        trimmed.to_string()
    }
}

/// Single-pass placeholder substitution so values containing `{date}` etc. are never re-expanded.
fn expand_template_single_pass(seg: &str, vars: &[(&str, &str)]) -> String {
    let mut out = String::with_capacity(seg.len() + 24);
    let mut rest = seg;
    while !rest.is_empty() {
        if rest.starts_with('{') {
            if let Some(&(key, val)) = vars.iter().find(|&&(k, _)| rest.starts_with(k)) {
                out.push_str(val);
                rest = &rest[key.len()..];
                continue;
            }
        }
        let mut chars = rest.chars();
        if let Some(ch) = chars.next() {
            out.push(ch);
            rest = chars.as_str();
        }
    }
    out
}

/// Expands template placeholders (`{site}`, `{date}`, `{time}`, `{datetime}`, `{year}`,
/// `{month}`, `{day}`, `{app}`, `{title}`) and splits optional `/` or `\` subfolder segments safely.
///
/// Returns `(subfolder_segments, filename_with_ext)`.
pub fn build_target_rel_path(
    template: &str,
    info: &ActiveWindowInfo,
    stamp: LocalStamp,
    original_ext: &str,
) -> (Vec<String>, String) {
    let tpl = if template.trim().is_empty() {
        DEFAULT_FILENAME_TEMPLATE
    } else {
        template.trim()
    };

    let proc_part = sanitize_component(&info.process_name, "app");
    let title_part = sanitize_component(&info.window_title, "window");
    let site_part = info
        .browser_domain()
        .map(|d| sanitize_component(&d, &proc_part))
        .unwrap_or_else(|| proc_part.clone());

    let year = format!("{:04}", stamp.year);
    let month = format!("{:02}", stamp.month);
    let day = format!("{:02}", stamp.day);
    let date = format!("{year}-{month}-{day}");
    let time = format!("{:02}-{:02}-{:02}", stamp.hour, stamp.minute, stamp.second);
    let datetime = format!("{date}_{time}");

    let vars: [(&str, &str); 10] = [
        ("{site}", &site_part),
        ("{domain}", &site_part),
        ("{date}", &date),
        ("{time}", &time),
        ("{datetime}", &datetime),
        ("{year}", &year),
        ("{month}", &month),
        ("{day}", &day),
        ("{app}", &proc_part),
        ("{title}", &title_part),
    ];

    let mut raw_segments: Vec<String> = Vec::new();
    for seg in tpl.split(['/', '\\']) {
        let trimmed = seg.trim();
        if trimmed.is_empty() || trimmed == "." || trimmed == ".." {
            continue;
        }
        let expanded = expand_template_single_pass(trimmed, &vars);
        let safe = sanitize_template_segment(&expanded, "");
        if !safe.is_empty() {
            raw_segments.push(safe);
        }
    }

    let ext = original_ext
        .trim()
        .trim_start_matches('.')
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect::<String>();
    let ext = if ext.is_empty() { "png".to_string() } else { ext };

    let file_stem = raw_segments
        .pop()
        .unwrap_or_else(|| format!("{site_part}_{date}"));

    // Cap subfolder depth at 4 levels to prevent runaway nested directories
    if raw_segments.len() > 4 {
        raw_segments.truncate(4);
    }

    (raw_segments, format!("{file_stem}.{ext}"))
}

/// Renders a live human-readable example path for the Settings UI preview.
pub fn preview_template(template: &str, sample: &ActiveWindowInfo, stamp: LocalStamp) -> String {
    let (subdirs, fname) = build_target_rel_path(template, sample, stamp, "png");
    if subdirs.is_empty() {
        fname
    } else {
        format!("{}\\{}", subdirs.join("\\"), fname)
    }
}

/// Legacy/convenience helper building the filename using the classic `{app}__{title}` template.
#[allow(dead_code)]
pub fn build_target_filename(info: &ActiveWindowInfo, original_ext: &str) -> String {
    let (_, name) = build_target_rel_path("{app}__{title}", info, LocalStamp::fallback(), original_ext);
    name
}

/// Joins optional validated subfolder segments onto `base_dir` and picks a unique collision-free path.
pub fn resolve_target_path(base_dir: &Path, subdirs: &[String], desired_filename: &str) -> PathBuf {
    let mut dir = base_dir.to_path_buf();
    for seg in subdirs {
        let mut comps = Path::new(seg).components();
        if let (Some(Component::Normal(c)), None) = (comps.next(), comps.next()) {
            dir.push(c);
        }
    }
    let safe_name = Path::new(desired_filename)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("screenshot.png");
    resolve_unique_path(&dir, safe_name)
}

/// Resolves a collision-free path inside `dir` by appending `_2`, `_3`, etc. when needed.
pub fn resolve_unique_path(dir: &Path, desired_filename: &str) -> PathBuf {
    let candidate = dir.join(desired_filename);
    if !candidate.exists() {
        return candidate;
    }

    let stem = Path::new(desired_filename)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("screenshot");
    let ext = Path::new(desired_filename)
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("png");

    for counter in 2..=999 {
        let next = dir.join(format!("{stem}_{counter}.{ext}"));
        if !next.exists() {
            return next;
        }
    }
    dir.join(format!("{stem}_extra.{ext}"))
}

/// Computes the collision-free path for the annotated copy placed right next to the original.
/// Example: `github.com_2026-12-08.png` -> `github.com_2026-12-08_annotated.png`.
pub fn build_annotated_path(original_path: &Path) -> PathBuf {
    let parent = original_path.parent().unwrap_or_else(|| Path::new("."));
    let stem = original_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("screenshot");
    let desired = format!("{stem}_annotated.png");
    resolve_unique_path(parent, &desired)
}

/// Moves a file across directories (retries sharing violations; cross-drive move via copy + verified remove).
fn move_file_safe(src: &Path, dst: &Path) -> Result<(), String> {
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create target dir {}: {e}", parent.display()))?;
    }
    for attempt in 0..4 {
        if fs::rename(src, dst).is_ok() {
            return Ok(());
        }
        if attempt < 3 {
            thread::sleep(Duration::from_millis(120));
        }
    }
    fs::copy(src, dst)
        .map_err(|e| format!("Failed to copy {} to {}: {e}", src.display(), dst.display()))?;
    for attempt in 0..4 {
        if fs::remove_file(src).is_ok() {
            return Ok(());
        }
        if attempt < 3 {
            thread::sleep(Duration::from_millis(120));
        }
    }
    let _ = fs::remove_file(dst);
    Err(format!("Failed to remove source file {} after copy", src.display()))
}

/// Picks the effective output base directory: first matching folder rule, else `output_dir`, else `fallback`.
pub fn pick_output_base_dir<'a>(
    folder_rules: &'a [FolderRule],
    output_dir: Option<&'a Path>,
    fallback: &'a Path,
    info: &ActiveWindowInfo,
) -> &'a Path {
    if let Some(routed) = resolve_folder_rule(folder_rules, info) {
        return routed;
    }
    match output_dir {
        Some(dir) if !dir.as_os_str().is_empty() => dir,
        _ => fallback,
    }
}

/// Renames `source_path` using `template` and moves it into the routed/target folder.
pub fn process_screenshot(
    source_path: &Path,
    output_dir: Option<&Path>,
    folder_rules: &[FolderRule],
    template: &str,
    info: &ActiveWindowInfo,
    stamp: LocalStamp,
    dry_run: bool,
) -> Result<Option<PathBuf>, String> {
    if !source_path.is_file() || !is_supported_image(source_path) {
        return Ok(None);
    }

    let file_name = match source_path.file_name().and_then(|n| n.to_str()) {
        Some(name) => name,
        None => return Ok(None),
    };

    if !is_generic_screenshot_name(file_name) {
        return Ok(None);
    }

    let fallback_parent = source_path
        .parent()
        .ok_or_else(|| "Missing parent directory".to_string())?;
    let base_dir = pick_output_base_dir(folder_rules, output_dir, fallback_parent, info);

    let ext = source_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("png");

    let (subdirs, desired) = build_target_rel_path(template, info, stamp, ext);
    let target_path = resolve_target_path(base_dir, &subdirs, &desired);

    if !dry_run {
        move_file_safe(source_path, &target_path)?;
    }

    Ok(Some(target_path))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(name: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("pinshot_test_{name}_{nanos}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn sample_stamp() -> LocalStamp {
        LocalStamp {
            year: 2026,
            month: 12,
            day: 8,
            hour: 9,
            minute: 15,
            second: 42,
        }
    }

    #[test]
    fn detects_generic_screenshot_names() {
        assert!(is_generic_screenshot_name("Screenshot 2026-12-04 100000.png"));
        assert!(is_generic_screenshot_name("Снимок экрана 2026-12-04.png"));
        assert!(is_generic_screenshot_name("image.png"));
        assert!(!is_generic_screenshot_name("chrome__GitHub.png"));
    }

    #[test]
    fn sanitizes_windows_forbidden_characters() {
        let cleaned = sanitize_component("GitHub: 88888x88888x88888-ops/pinshot | Chrome?", "window");
        assert_eq!(cleaned, "GitHub_88888x88888x88888-ops_pinshot_Chrome");
        assert_eq!(sanitize_component("   ...///   ", "window"), "window");
    }

    #[test]
    fn renders_all_template_presets_and_desktop_fallback() {
        let browser = ActiveWindowInfo {
            process_name: "chrome".to_string(),
            window_title: "PinShot Repo".to_string(),
            browser_url: Some("https://github.com/88888x88888x88888-ops/pinshot".to_string()),
        };
        let desktop = ActiveWindowInfo {
            process_name: "Telegram".to_string(),
            window_title: "Saved Messages".to_string(),
            browser_url: None,
        };
        let st = sample_stamp();

        assert_eq!(preview_template("{site}_{date}", &browser, st), "github.com_2026-12-08.png");
        assert_eq!(preview_template("{site}_{date}_{time}", &browser, st), "github.com_2026-12-08_09-15-42.png");
        assert_eq!(preview_template("{date}_{site}", &browser, st), "2026-12-08_github.com.png");
        assert_eq!(preview_template("{app}__{title}", &browser, st), "chrome__PinShot_Repo.png");
        // Non-browser falls back {site} -> {app}
        assert_eq!(preview_template("{site}_{date}", &desktop, st), "Telegram_2026-12-08.png");
    }

    #[test]
    fn supports_subfolders_and_blocks_path_traversal() {
        let info = ActiveWindowInfo {
            process_name: "chrome".to_string(),
            window_title: "Docs".to_string(),
            browser_url: Some("https://docs.rs/image".to_string()),
        };
        let (subs, fname) = build_target_rel_path("../../{app}/{year}-{month}/{site}_{date}", &info, sample_stamp(), "png");
        assert_eq!(subs, vec!["chrome".to_string(), "2026-12".to_string()]);
        assert_eq!(fname, "docs.rs_2026-12-08.png");

        // Reserved Windows names and single-pass substitution
        assert_eq!(sanitize_component("CON", "app"), "_CON");
        let tricky = ActiveWindowInfo {
            process_name: "app".to_string(),
            window_title: "{date}_literal".to_string(),
            browser_url: None,
        };
        assert_eq!(preview_template("{title}", &tricky, sample_stamp()), "{date}_literal.png");
    }

    #[test]
    fn routes_and_moves_to_folder_rule_and_builds_annotated_path() {
        let src_dir = temp_dir("src");
        let out_dir = temp_dir("out");
        let routed_dir = temp_dir("routed");
        let file = src_dir.join("Снимок экрана 2026-12-04.png");
        fs::write(&file, b"fake_png").unwrap();

        let info = ActiveWindowInfo {
            process_name: "chrome".to_string(),
            window_title: "Яндекс Почта".to_string(),
            browser_url: Some("https://mail.yandex.ru/".to_string()),
        };
        let rules = vec![FolderRule {
            pattern: "site:mail.yandex.ru".to_string(),
            folder: routed_dir.clone(),
        }];

        let moved = process_screenshot(
            &file,
            Some(&out_dir),
            &rules,
            "{site}_{date}",
            &info,
            sample_stamp(),
            false,
        )
        .unwrap()
        .unwrap();
        assert!(!file.exists());
        assert!(moved.exists());
        assert_eq!(moved.parent().unwrap(), routed_dir.as_path());
        assert_eq!(moved.file_name().unwrap(), "mail.yandex.ru_2026-12-08.png");

        let annotated = build_annotated_path(&moved);
        assert_eq!(
            annotated.file_name().unwrap(),
            "mail.yandex.ru_2026-12-08_annotated.png"
        );

        fs::remove_dir_all(&src_dir).unwrap();
        fs::remove_dir_all(&out_dir).unwrap();
        fs::remove_dir_all(&routed_dir).unwrap();
    }
}
