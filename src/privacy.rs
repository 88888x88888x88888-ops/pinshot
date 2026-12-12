//! Privacy exclusions (built-in banks / Gosuslugi / password managers / incognito + custom rules),
//! per-app / per-site folder routing rules, and recent-window history.

use std::path::{Path, PathBuf};

use crate::win32::ActiveWindowInfo;

pub const MAX_RECENT_WINDOWS: usize = 8;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrivacyConfig {
    /// Enable built-in preset (banks, Gosuslugi, password managers, incognito/InPrivate).
    pub builtin_preset: bool,
    /// When a private window is matched, also delete Windows Snipping Tool's auto-saved file.
    pub delete_os_snip: bool,
    /// Show a brief toast explaining the capture was kept only in clipboard (false = silent).
    pub show_toast: bool,
    /// Whether the user has already chosen privacy behavior (via first-use modal or Settings).
    pub policy_decided: bool,
    /// User-defined exclusion keywords / patterns (e.g. `sberbank.ru`, `proc:keepassxc`, `title:Secret`).
    pub custom_rules: Vec<String>,
}

impl Default for PrivacyConfig {
    fn default() -> Self {
        Self {
            builtin_preset: true,
            delete_os_snip: false,
            show_toast: true,
            policy_decided: false,
            custom_rules: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderRule {
    pub pattern: String,
    pub folder: PathBuf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrivacyCategory {
    Bank,
    Gov,
    PasswordManager,
    Incognito,
    Custom,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrivacyMatch {
    pub category: PrivacyCategory,
    /// Short human-readable trigger token (e.g. `online.sberbank.ru`, `KeePassXC`, or the custom rule).
    pub trigger: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecentWindowEntry {
    pub process_name: String,
    pub window_title: String,
    pub browser_domain: Option<String>,
}

impl RecentWindowEntry {
    pub fn from_active(info: &ActiveWindowInfo) -> Self {
        Self {
            process_name: info.process_name.clone(),
            window_title: info.window_title.clone(),
            browser_domain: info.browser_domain(),
        }
    }

    /// Best one-click rule suggestion for this window:
    /// browser domain if known, otherwise process name for desktop apps, otherwise window title.
    pub fn suggested_rule(&self) -> String {
        if let Some(ref dom) = self.browser_domain {
            if !dom.is_empty() {
                return dom.clone();
            }
        }
        let proc_clean = self.process_name.trim();
        if !proc_clean.is_empty()
            && !crate::browser_url::is_browser_process(proc_clean)
            && !proc_clean.eq_ignore_ascii_case("desktop")
            && !proc_clean.eq_ignore_ascii_case("app")
        {
            return proc_clean.to_string();
        }
        let title_clean = self.window_title.trim();
        if !title_clean.is_empty() {
            // Trim trailing " — Google Chrome" / " - Microsoft Edge" suffix for cleaner matching
            let short = strip_browser_title_suffix(title_clean);
            if !short.is_empty() {
                return short.chars().take(40).collect();
            }
        }
        proc_clean.to_string()
    }

    /// Short display label for the "From recent window" picker.
    pub fn display_label(&self) -> String {
        let rule = self.suggested_rule();
        let title_short: String = strip_browser_title_suffix(&self.window_title)
            .chars()
            .take(36)
            .collect();
        if title_short.is_empty() || title_short.eq_ignore_ascii_case(&rule) {
            format!("{}  ({})", rule, self.process_name)
        } else {
            format!("{}  —  {}", rule, title_short)
        }
    }
}

fn strip_browser_title_suffix(title: &str) -> &str {
    const SUFFIXES: &[&str] = &[
        " - Google Chrome",
        " — Google Chrome",
        " - Microsoft Edge",
        " — Microsoft Edge",
        " - Mozilla Firefox",
        " — Mozilla Firefox",
        " — Яндекс Браузер",
        " - Яндекс Браузер",
        " - Yandex Browser",
        " — Yandex Browser",
        " - Brave",
        " — Brave",
        " - Opera",
        " — Opera",
        " - Vivaldi",
        " — Vivaldi",
    ];
    let mut t = title.trim();
    for sfx in SUFFIXES {
        if let Some(stripped) = t.strip_suffix(sfx) {
            t = stripped.trim();
            break;
        }
    }
    t
}

/// Inserts or promotes a window at the front of the MRU list (capped at `MAX_RECENT_WINDOWS`).
pub fn push_recent_window(history: &mut Vec<RecentWindowEntry>, info: &ActiveWindowInfo) {
    if info.window_title.trim().is_empty() || info.process_name.trim().is_empty() {
        return;
    }
    let entry = RecentWindowEntry::from_active(info);
    let key = entry.suggested_rule().to_lowercase();
    if key.is_empty() {
        return;
    }
    history.retain(|item| item.suggested_rule().to_lowercase() != key);
    history.insert(0, entry);
    if history.len() > MAX_RECENT_WINDOWS {
        history.truncate(MAX_RECENT_WINDOWS);
    }
}

/// Normalizes a user rule string (trims whitespace, removes control characters and `|` config delimiter).
pub fn normalize_rule(raw: &str) -> Option<String> {
    let cleaned: String = raw
        .chars()
        .filter(|&c| !c.is_control() && c != '|')
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

/// Returns a new vector with `rule` appended if non-empty and not already present (case-insensitive).
pub fn add_unique_rule(rules: &[String], raw: &str) -> Vec<String> {
    let mut next = rules.to_vec();
    if let Some(norm) = normalize_rule(raw) {
        let low = norm.to_lowercase();
        if !next.iter().any(|r| r.to_lowercase() == low) {
            next.push(norm);
        }
    }
    next
}

/// Returns a new vector without the rule at `idx`.
pub fn remove_rule_at(rules: &[String], idx: usize) -> Vec<String> {
    rules
        .iter()
        .enumerate()
        .filter(|&(i, _)| i != idx)
        .map(|(_, r)| r.clone())
        .collect()
}

/// Matches a rule pattern against `ActiveWindowInfo`.
/// Supports optional prefixes:
/// - `proc:` / `app:` — process name only
/// - `site:` / `domain:` — browser domain or URL only
/// - `title:` — window title only
/// - plain text — matches process name, window title, OR browser URL/domain (Unicode case-insensitive)
pub fn match_pattern(pattern: &str, info: &ActiveWindowInfo) -> bool {
    let trimmed = pattern.trim();
    if trimmed.is_empty() {
        return false;
    }
    let low = trimmed.to_lowercase();

    if let Some(p) = low.strip_prefix("proc:").or_else(|| low.strip_prefix("app:")) {
        let trimmed_p = p.trim();
        let needle = trimmed_p.strip_suffix(".exe").unwrap_or(trimmed_p);
        return !needle.is_empty() && info.process_name.to_lowercase().contains(needle);
    }
    if let Some(d) = low.strip_prefix("site:").or_else(|| low.strip_prefix("domain:")) {
        let trimmed_d = d.trim();
        let needle = trimmed_d.strip_prefix("www.").unwrap_or(trimmed_d);
        if needle.is_empty() {
            return false;
        }
        return info
            .browser_domain()
            .map(|dom| dom.to_lowercase().contains(needle))
            .unwrap_or(false)
            || info
                .browser_url
                .as_deref()
                .map(|u| u.to_lowercase().contains(needle))
                .unwrap_or(false);
    }
    if let Some(t) = low.strip_prefix("title:") {
        let needle = t.trim();
        return !needle.is_empty() && info.window_title.to_lowercase().contains(needle);
    }

    let proc_needle = low.strip_suffix(".exe").unwrap_or(&low);
    if !proc_needle.is_empty() && info.process_name.to_lowercase().contains(proc_needle) {
        return true;
    }
    if info.window_title.to_lowercase().contains(&low) {
        return true;
    }
    let dom_needle = low.strip_prefix("www.").unwrap_or(&low);
    if !dom_needle.is_empty() {
        if let Some(dom) = info.browser_domain() {
            if dom.to_lowercase().contains(dom_needle) {
                return true;
            }
        }
    }
    if let Some(ref url) = info.browser_url {
        if url.to_lowercase().contains(&low) {
            return true;
        }
    }
    false
}

/// Checks whether `domain` equals `target` or is a subdomain of `target` (e.g. `online.sberbank.ru` matches `sberbank.ru`).
fn domain_matches(domain: &str, target: &str) -> bool {
    domain == target
        || (domain.len() > target.len()
            && domain.ends_with(target)
            && domain.as_bytes()[domain.len() - target.len() - 1] == b'.')
}

const PASSWORD_MANAGER_PROCS: &[&str] = &[
    "keepass",
    "keepassxc",
    "1password",
    "bitwarden",
    "enpass",
    "dashlane",
    "roboform",
    "lastpass",
    "protonpass",
    "nordpass",
    "passbolt",
    "vaultwarden",
];

const PASSWORD_MANAGER_TITLES: &[&str] = &[
    "keepass",
    "1password",
    "bitwarden",
    "lastpass",
    "proton pass",
    "vaultwarden",
    "enpass",
    "dashlane",
    "nordpass",
];

const INCOGNITO_TITLES: &[&str] = &[
    "инкогнито",
    "incognito",
    "inprivate",
    "private browsing",
    "приватный просмотр",
    "приватное окно",
    "tor browser",
];

const GOV_DOMAINS: &[&str] = &[
    "gosuslugi.ru",
    "nalog.gov.ru",
    "lkfl2.nalog.ru",
    "lknpd.nalog.ru",
    "login.mos.ru",
];

const GOV_TITLES: &[&str] = &[
    "госуслуги",
    "gosuslugi",
    "мой налог",
    "личный кабинет налогоплательщика",
];

const BANK_DOMAINS: &[&str] = &[
    "sberbank.ru",
    "sber.ru",
    "sberbank.com",
    "tbank.ru",
    "tinkoff.ru",
    "alfabank.ru",
    "alfabank.com",
    "vtb.ru",
    "finance.ozon.ru",
    "bank.ozon.ru",
    "bank.yandex.ru",
    "pay.yandex.ru",
    "raiffeisen.ru",
    "gazprombank.ru",
    "sovcombank.ru",
    "halvacard.ru",
    "psbank.ru",
    "rshb.ru",
    "pochtabank.ru",
    "mtsbank.ru",
    "open.ru",
    "tochka.com",
    "modulbank.ru",
    "uralsib.ru",
    "mkb.ru",
    "rosbank.ru",
    "otpbank.ru",
    "unicreditbank.ru",
    "home.bank",
    "yoomoney.ru",
    "paypal.com",
    "revolut.com",
    "wise.com",
    "chase.com",
    "bankofamerica.com",
    "wellsfargo.com",
    "citibank.com",
    "monobank.ua",
    "privat24.ua",
    "kaspi.kz",
];

const BANK_TITLES: &[&str] = &[
    "сбербанк",
    "сбер онлайн",
    "сберонлайн",
    "sberbank",
    "т-банк",
    "тинькофф",
    "t-bank",
    "tinkoff",
    "альфа-банк",
    "альфабанк",
    "alfabank",
    "alfa-bank",
    "втб онлайн",
    "vtb online",
    "ozon банк",
    "ozon bank",
    "яндекс банк",
    "yandex bank",
    "яндекс пэй",
    "райффайзен",
    "raiffeisen",
    "газпромбанк",
    "gazprombank",
    "совкомбанк",
    "sovcombank",
    "почта банк",
    "мтс банк",
    "россельхозбанк",
    "псб онлайн",
    "интернет-банк",
    "онлайн-банк",
    "online banking",
    "mobile banking",
    "3-d secure",
    "securepayments",
    "юmoney",
    "yoomoney",
    "paypal",
    "revolut",
];

/// Evaluates built-in privacy categories (Password Managers, Incognito, Gov, Banks).
pub fn match_builtin_preset(info: &ActiveWindowInfo) -> Option<PrivacyMatch> {
    let proc_low = info.process_name.to_ascii_lowercase();
    let title_low = info.window_title.to_lowercase();
    let domain = info.browser_domain();

    // 1. Password managers (process or title/domain)
    if PASSWORD_MANAGER_PROCS.iter().any(|&p| proc_low == p || proc_low.starts_with(p)) {
        return Some(PrivacyMatch {
            category: PrivacyCategory::PasswordManager,
            trigger: info.process_name.clone(),
        });
    }
    if let Some(&kw) = PASSWORD_MANAGER_TITLES.iter().find(|&&kw| title_low.contains(kw)) {
        return Some(PrivacyMatch {
            category: PrivacyCategory::PasswordManager,
            trigger: kw.to_string(),
        });
    }
    if let Some(ref dom) = domain {
        for &pm in &["bitwarden.com", "1password.com", "lastpass.com", "pass.proton.me", "dashlane.com"] {
            if domain_matches(dom, pm) {
                return Some(PrivacyMatch {
                    category: PrivacyCategory::PasswordManager,
                    trigger: dom.clone(),
                });
            }
        }
    }

    // 2. Incognito / Private browser windows
    if proc_low == "tor" {
        return Some(PrivacyMatch {
            category: PrivacyCategory::Incognito,
            trigger: "Tor".to_string(),
        });
    }
    if let Some(&kw) = INCOGNITO_TITLES.iter().find(|&&kw| title_low.contains(kw)) {
        return Some(PrivacyMatch {
            category: PrivacyCategory::Incognito,
            trigger: kw.to_string(),
        });
    }

    // 3. Gosuslugi & tax portals
    if let Some(ref dom) = domain {
        if GOV_DOMAINS.iter().any(|&d| domain_matches(dom, d)) {
            return Some(PrivacyMatch {
                category: PrivacyCategory::Gov,
                trigger: dom.clone(),
            });
        }
    }
    if let Some(&kw) = GOV_TITLES.iter().find(|&&kw| title_low.contains(kw)) {
        return Some(PrivacyMatch {
            category: PrivacyCategory::Gov,
            trigger: kw.to_string(),
        });
    }

    // 4. Banks & payment portals (domain first for highest precision, then title keywords)
    if let Some(ref dom) = domain {
        if BANK_DOMAINS.iter().any(|&d| domain_matches(dom, d))
            || dom.contains("securepayments")
            || dom.contains("3dsecure")
            || dom.starts_with("3ds.")
            || dom.contains(".3ds.")
        {
            return Some(PrivacyMatch {
                category: PrivacyCategory::Bank,
                trigger: dom.clone(),
            });
        }
    }
    if let Some(&kw) = BANK_TITLES.iter().find(|&&kw| title_low.contains(kw)) {
        return Some(PrivacyMatch {
            category: PrivacyCategory::Bank,
            trigger: kw.to_string(),
        });
    }

    None
}

/// Checks whether a capture from `info` should be excluded from saving to disk.
pub fn check_privacy(cfg: &PrivacyConfig, info: &ActiveWindowInfo) -> Option<PrivacyMatch> {
    // Check user's custom rules first so user-defined matches report their exact rule
    for rule in &cfg.custom_rules {
        if match_pattern(rule, info) {
            return Some(PrivacyMatch {
                category: PrivacyCategory::Custom,
                trigger: rule.clone(),
            });
        }
    }
    if cfg.builtin_preset {
        return match_builtin_preset(info);
    }
    None
}

/// Returns the first matching per-app / per-site output folder for `info`, if any.
pub fn resolve_folder_rule<'a>(rules: &'a [FolderRule], info: &ActiveWindowInfo) -> Option<&'a Path> {
    rules
        .iter()
        .find(|r| !r.folder.as_os_str().is_empty() && match_pattern(&r.pattern, info))
        .map(|r| r.folder.as_path())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn win(proc_name: &str, title: &str, url: Option<&str>) -> ActiveWindowInfo {
        ActiveWindowInfo {
            process_name: proc_name.to_string(),
            window_title: title.to_string(),
            browser_url: url.map(|s| s.to_string()),
        }
    }

    #[test]
    fn matches_banks_by_domain_even_with_generic_title() {
        let cfg = PrivacyConfig::default();
        let w = win("chrome", "Личный кабинет — Google Chrome", Some("https://online.sberbank.ru/CSAFront/index.do"));
        let m = check_privacy(&cfg, &w).expect("should match sberbank domain");
        assert_eq!(m.category, PrivacyCategory::Bank);
        assert_eq!(m.trigger, "online.sberbank.ru");

        let w2 = win("msedge", "Оплата заказа — Edge", Some("https://id.tbank.ru/auth"));
        assert_eq!(check_privacy(&cfg, &w2).unwrap().category, PrivacyCategory::Bank);

        let w3 = win("browser", "Вход", Some("https://finance.ozon.ru/products"));
        assert_eq!(check_privacy(&cfg, &w3).unwrap().category, PrivacyCategory::Bank);
    }

    #[test]
    fn matches_banks_gov_passwords_and_incognito_by_title_or_process() {
        let cfg = PrivacyConfig::default();

        assert_eq!(
            check_privacy(&cfg, &win("chrome", "СберБанк Онлайн — Google Chrome", None))
                .unwrap()
                .category,
            PrivacyCategory::Bank
        );
        assert_eq!(
            check_privacy(&cfg, &win("chrome", "Альфа-Банк — Личный кабинет", None))
                .unwrap()
                .category,
            PrivacyCategory::Bank
        );
        assert_eq!(
            check_privacy(&cfg, &win("chrome", "Госуслуги — Вход", None))
                .unwrap()
                .category,
            PrivacyCategory::Gov
        );
        assert_eq!(
            check_privacy(&cfg, &win("KeePassXC", "Passwords.kdbx [Locked]", None))
                .unwrap()
                .category,
            PrivacyCategory::PasswordManager
        );
        assert_eq!(
            check_privacy(&cfg, &win("chrome", "Новая вкладка — Инкогнито", None))
                .unwrap()
                .category,
            PrivacyCategory::Incognito
        );
        assert_eq!(
            check_privacy(&cfg, &win("msedge", "News — InPrivate — Microsoft Edge", None))
                .unwrap()
                .category,
            PrivacyCategory::Incognito
        );
    }

    #[test]
    fn avoids_false_positives_on_regular_windows() {
        let cfg = PrivacyConfig::default();
        assert!(check_privacy(&cfg, &win("chrome", "Powerbank review — YouTube", Some("https://youtube.com/watch?v=1"))).is_none());
        assert!(check_privacy(&cfg, &win("code", "pinshot — Visual Studio Code", None)).is_none());
        assert!(check_privacy(&cfg, &win("chrome", "GitHub - pinshot", Some("https://github.com/88888x88888x88888-ops/pinshot"))).is_none());
        assert!(check_privacy(&cfg, &win("chrome", "ВТБ Арена — билеты", Some("https://vtb-arena.com"))).is_none());
        assert!(check_privacy(&cfg, &win("chrome", "3dsky Models", Some("https://3dsky.org/3dmodels"))).is_none());
        assert!(check_privacy(&cfg, &win("chrome", "3ds Max Docs", Some("https://3dsmax.autodesk.com"))).is_none());
        assert!(!match_pattern(".exe", &win("code", "main.rs", None)));
        assert!(!match_pattern("www.", &win("chrome", "GitHub", Some("https://github.com"))));
    }

    #[test]
    fn respects_disabled_builtin_preset_and_custom_rules() {
        let cfg = PrivacyConfig {
            builtin_preset: false,
            custom_rules: vec![
                "my-crm.local".to_string(),
                "proc:telegram".to_string(),
                "title:Договор".to_string(),
                "site:internal.corp".to_string(),
            ],
            ..PrivacyConfig::default()
        };

        // Built-in bank is ignored when builtin_preset=false
        assert!(check_privacy(&cfg, &win("chrome", "СберБанк Онлайн", Some("https://online.sberbank.ru"))).is_none());

        // Custom rules match accurately
        assert_eq!(
            check_privacy(&cfg, &win("chrome", "Dashboard", Some("https://my-crm.local/deals")))
                .unwrap()
                .category,
            PrivacyCategory::Custom
        );
        assert!(check_privacy(&cfg, &win("Telegram", "Saved Messages", None)).is_some());
        assert!(check_privacy(&cfg, &win("WINWORD", "Договор №42.docx", None)).is_some());
        assert!(check_privacy(&cfg, &win("chrome", "Wiki", Some("https://wiki.internal.corp/page"))).is_some());
        assert!(check_privacy(&cfg, &win("chrome", "internal.corp mention", Some("https://example.com"))).is_none());
    }

    #[test]
    fn routes_folders_by_app_or_site_in_order() {
        let rules = vec![
            FolderRule {
                pattern: "site:github.com".to_string(),
                folder: PathBuf::from(r"D:\Shots\GitHub"),
            },
            FolderRule {
                pattern: "proc:code".to_string(),
                folder: PathBuf::from(r"D:\Shots\Code"),
            },
        ];

        assert_eq!(
            resolve_folder_rule(&rules, &win("chrome", "PR #1", Some("https://github.com/org/repo"))),
            Some(Path::new(r"D:\Shots\GitHub"))
        );
        assert_eq!(
            resolve_folder_rule(&rules, &win("Code", "main.rs", None)),
            Some(Path::new(r"D:\Shots\Code"))
        );
        assert_eq!(
            resolve_folder_rule(&rules, &win("chrome", "News", Some("https://habr.com"))),
            None
        );
    }

    #[test]
    fn recent_window_history_deduplicates_and_suggests_clean_rules() {
        let mut hist = Vec::new();
        push_recent_window(&mut hist, &win("chrome", "PR — Google Chrome", Some("https://github.com/a/b")));
        push_recent_window(&mut hist, &win("Code", "main.rs — Visual Studio Code", None));
        push_recent_window(&mut hist, &win("chrome", "Issues — Google Chrome", Some("https://github.com/a/b/issues")));

        assert_eq!(hist.len(), 2);
        assert_eq!(hist[0].suggested_rule(), "github.com");
        assert_eq!(hist[1].suggested_rule(), "Code");
    }

    #[test]
    fn add_and_remove_rules_are_immutable_and_case_deduped() {
        let r0: Vec<String> = Vec::new();
        let r1 = add_unique_rule(&r0, "  Sberbank.ru \n");
        let r2 = add_unique_rule(&r1, "sberbank.ru");
        let r3 = add_unique_rule(&r2, "keepass");
        assert_eq!(r0.len(), 0);
        assert_eq!(r1, vec!["Sberbank.ru"]);
        assert_eq!(r2, vec!["Sberbank.ru"]);
        assert_eq!(r3, vec!["Sberbank.ru", "keepass"]);
        assert_eq!(remove_rule_at(&r3, 0), vec!["keepass"]);
    }
}
