use super::fs_links::{link_info, path_exists, resolve_link_target};
use super::paths::{
    canonical_skills_dir, collect_skill_parent_dirs, is_within, orca_digests_dir, paths_equal,
    sanitize_skill_name,
};
use super::protected::{is_orca_skill_name, matches_protected_pattern, names_equal, GuardSettings};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};

const SKILLSHARE_MANIFEST: &str = ".skillshare-manifest.json";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MutationKind {
    Install,
    Update,
    Remove,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MutationInspectRequest {
    pub kind: MutationKind,
    pub skill_names: Vec<String>,
    pub scope: String,
    pub project_path: Option<String>,
    #[serde(default)]
    pub agent_skill_dirs: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConflictItem {
    pub path: String,
    pub skill_name: String,
    pub owner: String,
    pub reasons: Vec<String>,
    pub protected: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConflictReport {
    pub conflicts: Vec<ConflictItem>,
    pub affected_paths: Vec<String>,
    pub requires_protected_override: bool,
}

impl ConflictReport {
    pub fn has_conflicts(&self) -> bool {
        !self.conflicts.is_empty()
    }
}

pub fn inspect_mutation(
    home: &Path,
    request: &MutationInspectRequest,
    settings: &GuardSettings,
) -> Result<ConflictReport, String> {
    let scope_global = request.scope != "project";
    let project_path = request
        .project_path
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from);

    if !scope_global && project_path.is_none() {
        return Err("Project-scope mutation requires a target project path.".to_string());
    }

    let mut skill_names = Vec::new();
    for name in &request.skill_names {
        skill_names.push(sanitize_skill_name(name)?);
    }
    if skill_names.is_empty() {
        return Err("At least one skill name is required.".to_string());
    }

    let parent_dirs = collect_skill_parent_dirs(
        home,
        scope_global,
        project_path.as_deref(),
        &request.agent_skill_dirs,
    );
    let canonical = canonical_skills_dir(home, scope_global, project_path.as_deref());
    let managed_roots = managed_roots(&canonical, &parent_dirs);

    let mut conflicts = Vec::new();
    let mut affected_paths = BTreeSet::new();

    for skill_name in &skill_names {
        for parent in &parent_dirs {
            let skill_path = parent.join(skill_name);
            if !path_exists(&skill_path) {
                continue;
            }
            affected_paths.insert(skill_path.to_string_lossy().to_string());
            if let Some(item) = classify_existing_skill(
                home,
                scope_global,
                project_path.as_deref(),
                request.kind,
                skill_name,
                &skill_path,
                parent,
                &canonical,
                &managed_roots,
                settings,
            ) {
                conflicts.push(item);
            }
        }
    }

    let requires_protected_override = conflicts.iter().any(|item| item.protected);
    Ok(ConflictReport {
        conflicts,
        affected_paths: affected_paths.into_iter().collect(),
        requires_protected_override,
    })
}

fn managed_roots(canonical: &Path, parent_dirs: &[PathBuf]) -> Vec<PathBuf> {
    let mut roots = vec![canonical.to_path_buf()];
    for dir in parent_dirs {
        if !roots.iter().any(|existing| paths_equal(existing, dir)) {
            roots.push(dir.clone());
        }
    }
    roots
}

fn classify_existing_skill(
    home: &Path,
    scope_global: bool,
    project_path: Option<&Path>,
    kind: MutationKind,
    skill_name: &str,
    skill_path: &Path,
    parent_dir: &Path,
    canonical: &Path,
    managed_roots: &[PathBuf],
    settings: &GuardSettings,
) -> Option<ConflictItem> {
    let mut reasons = Vec::new();
    let mut owners = Vec::new();
    let mut protected = false;

    let skillshare_owner = skillshare_owner(parent_dir, skill_name);
    if let Some(owner) = skillshare_owner.clone() {
        reasons.push("managed-by-skillshare".to_string());
        owners.push(owner);
        protected = true;
    }

    if is_orca_managed(home, scope_global, project_path, skill_name, skill_path) {
        reasons.push("managed-by-orca".to_string());
        owners.push("Orca".to_string());
        protected = true;
    }

    if matches_protected_pattern(skill_name, &settings.protected_patterns) {
        reasons.push("protected-list".to_string());
        owners.push("protected list".to_string());
        protected = true;
    }

    if let Ok(Some(info)) = link_info(skill_path) {
        let resolved = resolve_link_target(skill_path, &info.target);
        let resolved_real = fs::canonicalize(&resolved).unwrap_or(resolved.clone());
        let points_inside_managed = managed_roots
            .iter()
            .any(|root| is_within(&resolved, root) || is_within(&resolved_real, root))
            || is_within(&resolved, canonical)
            || is_within(&resolved_real, canonical);

        if !points_inside_managed {
            reasons.push("foreign-link".to_string());
            owners.push(format!(
                "symlink/junction -> {}",
                info.target.to_string_lossy()
            ));
        }
    }

    let exists_conflict = matches!(kind, MutationKind::Install);
    if exists_conflict {
        reasons.push("already-exists".to_string());
        if owners.is_empty() {
            owners.push("existing skill".to_string());
        }
    }

    let update_or_remove_conflict = !matches!(kind, MutationKind::Install)
        && reasons.iter().any(|reason| {
            reason == "managed-by-skillshare"
                || reason == "managed-by-orca"
                || reason == "protected-list"
                || reason == "foreign-link"
        });

    if !exists_conflict && !update_or_remove_conflict {
        return None;
    }

    if owners.is_empty() {
        owners.push("existing skill".to_string());
    }

    Some(ConflictItem {
        path: skill_path.to_string_lossy().to_string(),
        skill_name: skill_name.to_string(),
        owner: owners.join("; "),
        reasons,
        protected,
    })
}

fn skillshare_owner(parent_dir: &Path, skill_name: &str) -> Option<String> {
    let manifest_path = parent_dir.join(SKILLSHARE_MANIFEST);
    let content = fs::read_to_string(&manifest_path).ok()?;
    let value: Value = serde_json::from_str(&content).ok()?;
    let managed = value
        .get("managed")
        .or_else(|| value.get("Managed"))
        .and_then(Value::as_object)?;

    for key in managed.keys() {
        if names_equal(key, skill_name) {
            return Some(format!("skillshare ({})", manifest_path.to_string_lossy()));
        }
    }
    None
}

fn is_orca_managed(
    home: &Path,
    scope_global: bool,
    project_path: Option<&Path>,
    skill_name: &str,
    skill_path: &Path,
) -> bool {
    if is_orca_skill_name(skill_name) {
        return true;
    }

    let digest_dir = orca_digests_dir(home, scope_global, project_path).join(skill_name);
    if digest_dir.is_dir() {
        return true;
    }

    if let Ok(content) = fs::read_to_string(skill_path.join("SKILL.md")) {
        let lowered = content.to_ascii_lowercase();
        if lowered.contains("orca skills get") || lowered.contains("orca-cli") {
            return is_orca_skill_name(skill_name) || digest_dir.is_dir();
        }
    }
    false
}
