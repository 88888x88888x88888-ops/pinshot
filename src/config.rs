//! Persistent configuration stored in %APPDATA%\pinshot\config.ini
//! with atomic write and self-healing `config.ini.bak` recovery.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use crate::i18n::{detect_system_lang, Lang};
use crate::privacy::{add_unique_rule, FolderRule, PrivacyConfig};
use crate::renamer::DEFAULT_FILENAME_TEMPLATE;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppConfig {
    pub notify_seconds: u32,
    pub auto_open_editor: bool,
    pub output_dir: Option<PathBuf>,
    pub lang: Option<Lang>,
    pub default_stroke: u8, // 0 = S, 1 = M, 2 = L
    pub last_update_check_ts: u64,
    pub filename_template: String,
    pub overwrite_original: bool,
    pub privacy: PrivacyConfig,
    pub folder_rules: Vec<FolderRule>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            notify_seconds: 6,
            auto_open_editor: false,
            output_dir: None,
            lang: None,
            default_stroke: 1,
            last_update_check_ts: 0,
            filename_template: DEFAULT_FILENAME_TEMPLATE.to_string(),
            overwrite_original: false,
            privacy: PrivacyConfig::default(),
            folder_rules: Vec::new(),
        }
    }
}

impl AppConfig {
    pub fn effective_lang(&self) -> Lang {
        self.lang.unwrap_or_else(detect_system_lang)
    }
}

pub fn config_file_path() -> Option<PathBuf> {
    env::var("APPDATA")
        .ok()
        .map(|dir| PathBuf::from(dir).join("pinshot").join("config.ini"))
}

fn backup_path(path: &Path) -> PathBuf {
    let mut os = path.as_os_str().to_os_string();
    os.push(".bak");
    PathBuf::from(os)
}

fn sanitize_ini_value(raw: &str) -> String {
    raw.chars()
        .filter(|&c| !matches!(c, '\r' | '\n' | '\0'))
        .collect::<String>()
        .trim()
        .to_string()
}

fn parse_bool(val: &str) -> bool {
    matches!(val.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes")
}

pub fn parse_config(raw: &str) -> AppConfig {
    let mut cfg = AppConfig::default();
    for line in raw.lines() {
        let trimmed = line.trim();
        if let Some(val) = trimmed.strip_prefix("notify_seconds=") {
            if let Ok(sec) = val.trim().parse::<u32>() {
                cfg.notify_seconds = sec.min(60);
            }
        } else if let Some(val) = trimmed.strip_prefix("auto_open_editor=") {
            cfg.auto_open_editor = parse_bool(val);
        } else if let Some(val) = trimmed.strip_prefix("output_dir=") {
            let p = val.trim();
            if !p.is_empty() {
                cfg.output_dir = Some(PathBuf::from(p));
            }
        } else if let Some(val) = trimmed.strip_prefix("lang=") {
            cfg.lang = Lang::from_config(val);
        } else if let Some(val) = trimmed.strip_prefix("default_stroke=") {
            if let Ok(s) = val.trim().parse::<u8>() {
                cfg.default_stroke = s.min(2);
            }
        } else if let Some(val) = trimmed.strip_prefix("last_update_check=") {
            if let Ok(ts) = val.trim().parse::<u64>() {
                cfg.last_update_check_ts = ts;
            }
        } else if let Some(val) = trimmed.strip_prefix("filename_template=") {
            let t = sanitize_ini_value(val);
            if !t.is_empty() {
                cfg.filename_template = t;
            }
        } else if let Some(val) = trimmed.strip_prefix("overwrite_original=") {
            cfg.overwrite_original = parse_bool(val);
        } else if let Some(val) = trimmed.strip_prefix("privacy_builtin_preset=") {
            cfg.privacy.builtin_preset = parse_bool(val);
        } else if let Some(val) = trimmed.strip_prefix("privacy_delete_os_snip=") {
            cfg.privacy.delete_os_snip = parse_bool(val);
        } else if let Some(val) = trimmed.strip_prefix("privacy_show_toast=") {
            cfg.privacy.show_toast = parse_bool(val);
        } else if let Some(val) = trimmed.strip_prefix("privacy_policy_decided=") {
            cfg.privacy.policy_decided = parse_bool(val);
        } else if let Some(val) = trimmed.strip_prefix("privacy_rule=") {
            cfg.privacy.custom_rules = add_unique_rule(&cfg.privacy.custom_rules, val);
        } else if let Some(val) = trimmed.strip_prefix("folder_rule=") {
            if let Some((pat, dir)) = val.split_once('|') {
                let pattern = sanitize_ini_value(pat);
                let folder = sanitize_ini_value(dir);
                if !pattern.is_empty() && !folder.is_empty() {
                    cfg.folder_rules.push(FolderRule {
                        pattern,
                        folder: PathBuf::from(folder),
                    });
                }
            }
        }
    }
    cfg
}

pub fn format_config(cfg: &AppConfig) -> String {
    let out_dir = cfg
        .output_dir
        .as_ref()
        .map(|p| sanitize_ini_value(&p.to_string_lossy()))
        .unwrap_or_default();
    let lang_str = cfg.lang.map(|l| l.as_str()).unwrap_or("auto");
    let tpl = sanitize_ini_value(&cfg.filename_template);
    let tpl = if tpl.is_empty() {
        DEFAULT_FILENAME_TEMPLATE
    } else {
        &tpl
    };

    let mut out = format!(
        "notify_seconds={}\nauto_open_editor={}\noutput_dir={}\nlang={}\ndefault_stroke={}\nlast_update_check={}\nfilename_template={}\noverwrite_original={}\nprivacy_builtin_preset={}\nprivacy_delete_os_snip={}\nprivacy_show_toast={}\nprivacy_policy_decided={}\n",
        cfg.notify_seconds,
        if cfg.auto_open_editor { 1 } else { 0 },
        out_dir,
        lang_str,
        cfg.default_stroke.min(2),
        cfg.last_update_check_ts,
        tpl,
        if cfg.overwrite_original { 1 } else { 0 },
        if cfg.privacy.builtin_preset { 1 } else { 0 },
        if cfg.privacy.delete_os_snip { 1 } else { 0 },
        if cfg.privacy.show_toast { 1 } else { 0 },
        if cfg.privacy.policy_decided { 1 } else { 0 },
    );

    for rule in &cfg.privacy.custom_rules {
        let clean = sanitize_ini_value(rule);
        if !clean.is_empty() {
            out.push_str("privacy_rule=");
            out.push_str(&clean);
            out.push('\n');
        }
    }
    for fr in &cfg.folder_rules {
        let pat = sanitize_ini_value(&fr.pattern).replace('|', "");
        let dir = sanitize_ini_value(&fr.folder.to_string_lossy());
        if !pat.is_empty() && !dir.is_empty() {
            out.push_str("folder_rule=");
            out.push_str(&pat);
            out.push('|');
            out.push_str(&dir);
            out.push('\n');
        }
    }
    out
}

fn is_plausible_config(raw: &str) -> bool {
    !raw.contains('\0')
        && raw.lines().any(|l| {
            let t = l.trim();
            t.contains('=') && !t.starts_with('#')
        })
}

/// Loads configuration from `path`, automatically recovering from `config.ini.bak` if corrupted or empty.
pub fn load_config_from(path: &Path) -> AppConfig {
    if let Ok(raw) = fs::read_to_string(path) {
        if is_plausible_config(&raw) {
            return parse_config(&raw);
        }
    }
    let bak = backup_path(path);
    if let Ok(raw) = fs::read_to_string(&bak) {
        if is_plausible_config(&raw) {
            let _ = fs::copy(&bak, path);
            return parse_config(&raw);
        }
    }
    AppConfig::default()
}

fn replace_file_safe(tmp: &Path, dst: &Path) -> bool {
    if fs::rename(tmp, dst).is_ok() {
        return true;
    }
    #[cfg(windows)]
    {
        if crate::win32::move_file_replace_existing(tmp, dst) {
            return true;
        }
    }
    let _ = fs::remove_file(tmp);
    false
}

/// Atomically writes configuration to `path` and maintains an atomically updated `config.ini.bak`.
pub fn save_config_to(path: &Path, cfg: &AppConfig) {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let content = format_config(cfg);
    let tmp = {
        let mut os = path.as_os_str().to_os_string();
        os.push(".tmp");
        PathBuf::from(os)
    };
    let bak = backup_path(path);
    let bak_tmp = {
        let mut os = bak.as_os_str().to_os_string();
        os.push(".tmp");
        PathBuf::from(os)
    };

    // Atomically refresh .bak from existing valid primary config before replacing primary
    if let Ok(prev) = fs::read_to_string(path) {
        if is_plausible_config(&prev) && fs::write(&bak_tmp, &prev).is_ok() {
            let _ = replace_file_safe(&bak_tmp, &bak);
        }
    }

    if fs::write(&tmp, &content).is_ok() {
        let _ = replace_file_safe(&tmp, path);
    }

    if !bak.is_file() && fs::write(&bak_tmp, &content).is_ok() {
        let _ = replace_file_safe(&bak_tmp, &bak);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_config_path(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir()
            .join(format!("pinshot_cfg_{tag}_{nanos}"))
            .join("config.ini")
    }

    #[test]
    fn roundtrips_all_config_fields_including_privacy_and_folder_rules() {
        let cfg = AppConfig {
            notify_seconds: 10,
            auto_open_editor: true,
            output_dir: Some(PathBuf::from(r"D:\My Screenshots")),
            lang: Some(Lang::Ru),
            default_stroke: 0,
            last_update_check_ts: 1_700_000_000,
            filename_template: "{app}/{site}_{date}_{time}".to_string(),
            overwrite_original: true,
            privacy: PrivacyConfig {
                builtin_preset: false,
                delete_os_snip: true,
                show_toast: false,
                policy_decided: true,
                custom_rules: vec!["online.sberbank.ru".to_string(), "proc:keepassxc".to_string()],
            },
            folder_rules: vec![
                FolderRule {
                    pattern: "site:github.com".to_string(),
                    folder: PathBuf::from(r"D:\Work\GitHub"),
                },
                FolderRule {
                    pattern: "code".to_string(),
                    folder: PathBuf::from(r"D:\Work\Code"),
                },
            ],
        };
        let raw = format_config(&cfg);
        let parsed = parse_config(&raw);
        assert_eq!(parsed, cfg);
    }

    #[test]
    fn clamps_notify_seconds_and_stroke_and_recovers_from_backup() {
        assert_eq!(parse_config("notify_seconds=999\n").notify_seconds, 60);
        assert_eq!(parse_config("notify_seconds=0\n").notify_seconds, 0);
        assert_eq!(parse_config("bad").notify_seconds, 6);
        assert_eq!(parse_config("default_stroke=9\n").default_stroke, 2);

        let path = temp_config_path("bak");
        let cfg = AppConfig {
            filename_template: "{date}_{site}".to_string(),
            overwrite_original: true,
            ..AppConfig::default()
        };
        save_config_to(&path, &cfg);
        // Corrupt primary config
        fs::write(&path, "").unwrap();
        let recovered = load_config_from(&path);
        assert_eq!(recovered.filename_template, "{date}_{site}");
        assert!(recovered.overwrite_original);

        if let Some(dir) = path.parent() {
            let _ = fs::remove_dir_all(dir);
        }
    }
}
