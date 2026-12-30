use std::{
    env,
    path::{Path, PathBuf},
};

/// Well-known agent skill directories used when the official catalog is unavailable.
pub const FALLBACK_SKILL_DIRS: &[&str] = &[
    ".agents/skills",
    ".claude/skills",
    ".codex/skills",
    ".cursor/skills",
    ".gemini/skills",
    ".github/skills",
    ".windsurf/skills",
    ".continue/skills",
    ".opencode/skills",
    ".roo/skills",
    ".trae/skills",
    ".kiro/skills",
    ".factory/skills",
    ".agent/skills",
    ".copilot/skills",
    ".augment/skills",
    ".codeium/windsurf/skills",
];

pub fn home_dir() -> Option<PathBuf> {
    if cfg!(windows) {
        if let Some(profile) = env::var_os("USERPROFILE") {
            let path = PathBuf::from(profile);
            if !path.as_os_str().is_empty() {
                return Some(path);
            }
        }
        match (env::var_os("HOMEDRIVE"), env::var_os("HOMEPATH")) {
            (Some(drive), Some(path)) => {
                let mut combined = PathBuf::from(drive);
                combined.push(path);
                if !combined.as_os_str().is_empty() {
                    return Some(combined);
                }
            }
            _ => {}
        }
    }

    env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|path| !path.as_os_str().is_empty())
}

pub fn canonical_skills_dir(
    home: &Path,
    scope_global: bool,
    project_path: Option<&Path>,
) -> PathBuf {
    if scope_global {
        home.join(".agents").join("skills")
    } else {
        project_path.unwrap_or(home).join(".agents").join("skills")
    }
}

pub fn orca_digests_dir(home: &Path, scope_global: bool, project_path: Option<&Path>) -> PathBuf {
    if scope_global {
        home.join(".agents").join(".orca-skill-digests")
    } else {
        project_path
            .unwrap_or(home)
            .join(".agents")
            .join(".orca-skill-digests")
    }
}

pub fn skill_lock_path(home: &Path) -> PathBuf {
    home.join(".agents").join(".skill-lock.json")
}

pub fn expand_skill_dir(raw: &str, home: &Path, project_path: Option<&Path>) -> PathBuf {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return PathBuf::new();
    }

    let expanded = if trimmed == "~" {
        home.to_path_buf()
    } else if let Some(rest) = trimmed
        .strip_prefix("~/")
        .or_else(|| trimmed.strip_prefix("~\\"))
    {
        home.join(rest)
    } else {
        PathBuf::from(trimmed)
    };

    if expanded.is_absolute() {
        expanded
    } else if let Some(project) = project_path {
        project.join(expanded)
    } else {
        home.join(expanded)
    }
}

pub fn normalize_for_compare(path: &Path) -> String {
    let mut text = path.to_string_lossy().replace('/', "\\");
    while text.ends_with('\\') && text.len() > 3 {
        text.pop();
    }
    if cfg!(windows) {
        text.to_lowercase()
    } else {
        path.to_string_lossy().replace('\\', "/")
    }
}

pub fn paths_equal(left: &Path, right: &Path) -> bool {
    normalize_for_compare(left) == normalize_for_compare(right)
}

pub fn is_within(path: &Path, root: &Path) -> bool {
    let path_norm = normalize_for_compare(path);
    let root_norm = normalize_for_compare(root);
    if path_norm == root_norm {
        return true;
    }
    let separator = if cfg!(windows) { '\\' } else { '/' };
    path_norm.starts_with(&(root_norm + &separator.to_string()))
}

pub fn sanitize_skill_name(name: &str) -> Result<String, String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("Skill name is empty".to_string());
    }
    if trimmed.contains(['/', '\\']) || trimmed.contains("..") {
        return Err(format!(
            "Skill name is not a single path segment: {trimmed}"
        ));
    }
    Ok(trimmed.to_string())
}

pub fn collect_skill_parent_dirs(
    home: &Path,
    scope_global: bool,
    project_path: Option<&Path>,
    extra_dirs: &[String],
) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let root = if scope_global {
        home.to_path_buf()
    } else {
        project_path.unwrap_or(home).to_path_buf()
    };

    dirs.push(canonical_skills_dir(home, scope_global, project_path));

    for relative in FALLBACK_SKILL_DIRS {
        dirs.push(root.join(relative));
    }

    for extra in extra_dirs {
        let expanded = expand_skill_dir(extra, home, project_path);
        if !expanded.as_os_str().is_empty() {
            dirs.push(expanded);
        }
    }

    let mut unique: Vec<PathBuf> = Vec::new();
    for dir in dirs {
        if dir.as_os_str().is_empty() {
            continue;
        }
        if !unique.iter().any(|existing| paths_equal(existing, &dir)) {
            unique.push(dir);
        }
    }
    unique
}
