use super::paths::sanitize_skill_name;
use serde::{Deserialize, Serialize};
use std::{fs, path::Path};

pub const DEFAULT_PROTECTED_PATTERNS: &[&str] = &[
    "claude-mem*",
    "orca-cli",
    "orca-computer-use",
    "orca-per-workspace-env",
    "orchestration",
];

pub const DEFAULT_ORCA_SKILL_NAMES: &[&str] = &[
    "orca-cli",
    "orca-computer-use",
    "orca-per-workspace-env",
    "orchestration",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuardSettings {
    #[serde(default = "default_protected_patterns")]
    pub protected_patterns: Vec<String>,
    #[serde(default = "default_retention")]
    pub backup_retention: usize,
}

impl Default for GuardSettings {
    fn default() -> Self {
        Self {
            protected_patterns: default_protected_patterns(),
            backup_retention: default_retention(),
        }
    }
}

fn default_protected_patterns() -> Vec<String> {
    DEFAULT_PROTECTED_PATTERNS
        .iter()
        .map(|pattern| (*pattern).to_string())
        .collect()
}

fn default_retention() -> usize {
    super::DEFAULT_BACKUP_RETENTION
}

pub fn load_guard_settings(path: &Path) -> GuardSettings {
    let Ok(content) = fs::read_to_string(path) else {
        return GuardSettings::default();
    };
    serde_json::from_str(&content).unwrap_or_else(|_| GuardSettings::default())
}

pub fn save_guard_settings(path: &Path, settings: &GuardSettings) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    let mut normalized = settings.clone();
    if normalized.backup_retention == 0 {
        normalized.backup_retention = default_retention();
    }
    normalized.protected_patterns = normalized
        .protected_patterns
        .into_iter()
        .map(|pattern| pattern.trim().to_string())
        .filter(|pattern| !pattern.is_empty())
        .collect();
    let payload = serde_json::to_string_pretty(&normalized).map_err(|error| error.to_string())?;
    fs::write(path, payload).map_err(|error| error.to_string())
}

pub fn matches_protected_pattern(skill_name: &str, patterns: &[String]) -> bool {
    let name = skill_name.trim();
    patterns.iter().any(|pattern| glob_match(pattern, name))
}

pub fn is_orca_skill_name(skill_name: &str) -> bool {
    DEFAULT_ORCA_SKILL_NAMES
        .iter()
        .any(|name| names_equal(name, skill_name))
}

pub fn names_equal(left: &str, right: &str) -> bool {
    if cfg!(windows) {
        left.eq_ignore_ascii_case(right)
    } else {
        left == right
    }
}

pub fn glob_match(pattern: &str, value: &str) -> bool {
    let pattern = pattern.trim();
    if pattern.is_empty() {
        return false;
    }
    glob_match_inner(&normalize_name(pattern), &normalize_name(value))
}

fn normalize_name(value: &str) -> String {
    if cfg!(windows) {
        value.to_ascii_lowercase()
    } else {
        value.to_string()
    }
}

fn glob_match_inner(pattern: &str, value: &str) -> bool {
    let pattern_chars: Vec<char> = pattern.chars().collect();
    let value_chars: Vec<char> = value.chars().collect();
    glob_match_chars(&pattern_chars, &value_chars)
}

fn glob_match_chars(pattern: &[char], value: &[char]) -> bool {
    match (pattern.first(), value.first()) {
        (None, None) => true,
        (Some('*'), _) => {
            glob_match_chars(&pattern[1..], value)
                || (!value.is_empty() && glob_match_chars(pattern, &value[1..]))
        }
        (Some('?'), Some(_)) => glob_match_chars(&pattern[1..], &value[1..]),
        (Some(expected), Some(actual)) if expected == actual => {
            glob_match_chars(&pattern[1..], &value[1..])
        }
        _ => false,
    }
}

pub fn validate_protected_patterns(patterns: &[String]) -> Result<(), String> {
    for pattern in patterns {
        let trimmed = pattern.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.contains(['/', '\\']) {
            return Err(format!(
                "Protected pattern cannot contain a path: {trimmed}"
            ));
        }
        let without_wildcards = trimmed.replace(['*', '?'], "x");
        sanitize_skill_name(&without_wildcards)?;
    }
    Ok(())
}
