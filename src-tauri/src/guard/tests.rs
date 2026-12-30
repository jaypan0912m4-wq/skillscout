use super::backup::{create_snapshot, list_snapshots, restore_snapshot};
use super::conflict::{inspect_mutation, MutationInspectRequest, MutationKind};
use super::fs_links::{copy_preserving_links, is_link, link_info};
use super::paths::{home_dir, sanitize_skill_name};
use super::protected::{
    glob_match, load_guard_settings, matches_protected_pattern, save_guard_settings, GuardSettings,
};
use std::fs;
use std::path::{Path, PathBuf};

fn temp_root(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "skillscout-guard-{label}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn write_skill(dir: &Path, name: &str, body: &str) {
    let skill = dir.join(name);
    fs::create_dir_all(&skill).unwrap();
    fs::write(skill.join("SKILL.md"), body).unwrap();
}

fn make_dir_link(target: &Path, link: &Path) {
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, link).unwrap();
    #[cfg(windows)]
    junction::create(target, link).unwrap();
}

fn inspect(home: &Path, kind: MutationKind, skill: &str) -> super::conflict::ConflictReport {
    inspect_mutation(
        home,
        &MutationInspectRequest {
            kind,
            skill_names: vec![skill.to_string()],
            scope: "global".to_string(),
            project_path: None,
            agent_skill_dirs: vec![home.join(".claude/skills").to_string_lossy().to_string()],
        },
        &GuardSettings::default(),
    )
    .unwrap()
}

#[test]
fn install_blocks_when_same_name_already_exists() {
    let home = temp_root("exists");
    write_skill(&home.join(".agents/skills"), "frontend-design", "# skill");

    let report = inspect(&home, MutationKind::Install, "frontend-design");
    assert!(report.has_conflicts());
    assert!(report.conflicts.iter().any(|item| {
        item.skill_name == "frontend-design"
            && item.reasons.iter().any(|reason| reason == "already-exists")
    }));
}

#[test]
fn update_of_plain_skill_is_not_a_conflict() {
    let home = temp_root("update-plain");
    write_skill(&home.join(".agents/skills"), "frontend-design", "# skill");

    let report = inspect(&home, MutationKind::Update, "frontend-design");
    assert!(!report.has_conflicts());
    assert!(!report.affected_paths.is_empty());
}

#[test]
fn skillshare_manifest_marks_conflict_and_protected() {
    let home = temp_root("skillshare");
    let canonical = home.join(".agents/skills");
    write_skill(&canonical, "shared-skill", "# skill");
    fs::write(
        canonical.join(".skillshare-manifest.json"),
        r#"{"managed":{"shared-skill":"symlink"},"updated_at":"2026-01-01T00:00:00Z"}"#,
    )
    .unwrap();

    let report = inspect(&home, MutationKind::Remove, "shared-skill");
    assert!(report.has_conflicts());
    assert!(report.requires_protected_override);
    assert!(report.conflicts[0].owner.contains("skillshare"));
}

#[test]
fn orca_skill_name_is_protected_on_update() {
    let home = temp_root("orca");
    write_skill(&home.join(".agents/skills"), "orca-cli", "# orca");

    let report = inspect(&home, MutationKind::Update, "orca-cli");
    assert!(report.has_conflicts());
    assert!(report.conflicts.iter().any(|item| item
        .reasons
        .iter()
        .any(|reason| reason == "managed-by-orca")));
}

#[test]
fn orca_digest_folder_marks_skill_as_orca_managed() {
    let home = temp_root("orca-digest");
    write_skill(&home.join(".agents/skills"), "custom-orca", "# skill");
    fs::create_dir_all(home.join(".agents/.orca-skill-digests/custom-orca/abc123")).unwrap();

    let report = inspect(&home, MutationKind::Remove, "custom-orca");
    assert!(report.has_conflicts());
    assert!(report.conflicts[0]
        .reasons
        .iter()
        .any(|reason| reason == "managed-by-orca"));
}

#[test]
fn claude_mem_pattern_is_protected() {
    assert!(matches_protected_pattern(
        "claude-mem-search",
        &GuardSettings::default().protected_patterns
    ));
    assert!(glob_match("claude-mem*", "claude-mem"));
    assert!(!glob_match("claude-mem*", "frontend-design"));
}

#[test]
fn foreign_symlink_is_a_conflict() {
    let home = temp_root("foreign-link");
    let outside = home.join("outside-store/linked-skill");
    fs::create_dir_all(&outside).unwrap();
    fs::write(outside.join("SKILL.md"), "# outside").unwrap();

    let claude_dir = home.join(".claude/skills");
    fs::create_dir_all(&claude_dir).unwrap();
    let link = claude_dir.join("linked-skill");
    make_dir_link(&outside, &link);

    let report = inspect(&home, MutationKind::Update, "linked-skill");
    assert!(report.has_conflicts());
    assert!(report
        .conflicts
        .iter()
        .any(|item| item.reasons.iter().any(|reason| reason == "foreign-link")));
}

#[test]
fn canonical_agent_symlink_is_not_foreign() {
    let home = temp_root("canonical-link");
    write_skill(&home.join(".agents/skills"), "frontend-design", "# skill");
    let claude_dir = home.join(".claude/skills");
    fs::create_dir_all(&claude_dir).unwrap();
    make_dir_link(
        &home.join(".agents/skills/frontend-design"),
        &claude_dir.join("frontend-design"),
    );

    let report = inspect(&home, MutationKind::Update, "frontend-design");
    assert!(!report.has_conflicts());
}

#[test]
fn backup_preserves_symlink_and_restore_recreates_it() {
    let home = temp_root("backup-link");
    write_skill(
        &home.join(".agents/skills"),
        "frontend-design",
        "# original",
    );
    let claude_dir = home.join(".claude/skills");
    fs::create_dir_all(&claude_dir).unwrap();
    let link = claude_dir.join("frontend-design");
    make_dir_link(&home.join(".agents/skills/frontend-design"), &link);

    let backups = home.join("backups");
    let record = create_snapshot(
        &backups,
        &home,
        "update",
        &["frontend-design".to_string()],
        &[
            home.join(".agents/skills/frontend-design")
                .to_string_lossy()
                .to_string(),
            link.to_string_lossy().to_string(),
        ],
        20,
    )
    .unwrap();

    fs::write(
        home.join(".agents/skills/frontend-design/SKILL.md"),
        "# changed",
    )
    .unwrap();
    super::fs_links::remove_path(&link).unwrap();
    fs::create_dir_all(&link).unwrap();
    fs::write(link.join("SKILL.md"), "# copied").unwrap();

    restore_snapshot(&backups, &record.id).unwrap();

    assert_eq!(
        fs::read_to_string(home.join(".agents/skills/frontend-design/SKILL.md")).unwrap(),
        "# original"
    );
    assert!(is_link(&link));
    let info = link_info(&link).unwrap().unwrap();
    assert!(info.target.ends_with("frontend-design"));
}

#[test]
fn remove_path_deletes_directory_links_without_touching_the_target() {
    let home = temp_root("remove-link");
    write_skill(&home.join("store"), "frontend-design", "# skill");
    let link = home.join("agent-link");
    make_dir_link(&home.join("store/frontend-design"), &link);

    super::fs_links::remove_path(&link).unwrap();

    assert!(!super::fs_links::path_exists(&link));
    assert_eq!(
        fs::read_to_string(home.join("store/frontend-design/SKILL.md")).unwrap(),
        "# skill"
    );
}

#[test]
fn backup_copy_does_not_dereference_links() {
    let home = temp_root("copy-link");
    write_skill(&home.join("store"), "frontend-design", "# skill");
    let link = home.join("agent-link");
    make_dir_link(&home.join("store/frontend-design"), &link);

    let copied = home.join("copied-link");
    copy_preserving_links(&link, &copied).unwrap();
    assert!(is_link(&copied));
}

#[test]
fn retention_keeps_only_the_newest_snapshots() {
    let home = temp_root("retention");
    write_skill(&home.join(".agents/skills"), "frontend-design", "# skill");
    let backups = home.join("backups");
    let path = home
        .join(".agents/skills/frontend-design")
        .to_string_lossy()
        .to_string();

    for index in 0..5 {
        create_snapshot(
            &backups,
            &home,
            &format!("install{index}"),
            &["frontend-design".to_string()],
            &[path.clone()],
            3,
        )
        .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }

    let listed = list_snapshots(&backups).unwrap();
    assert_eq!(listed.len(), 3);
}

#[test]
fn restore_removes_paths_that_did_not_exist_in_the_snapshot() {
    let home = temp_root("restore-missing");
    let skill = home.join(".agents/skills/new-skill");
    let backups = home.join("backups");
    let record = create_snapshot(
        &backups,
        &home,
        "install",
        &["new-skill".to_string()],
        &[skill.to_string_lossy().to_string()],
        20,
    )
    .unwrap();

    write_skill(&home.join(".agents/skills"), "new-skill", "# installed");
    restore_snapshot(&backups, &record.id).unwrap();
    assert!(!skill.exists());
}

#[test]
fn protected_settings_round_trip() {
    let home = temp_root("settings");
    let path = home.join("guard-settings.json");
    let settings = GuardSettings {
        protected_patterns: vec!["claude-mem*".to_string(), "keep-me".to_string()],
        backup_retention: 7,
    };
    save_guard_settings(&path, &settings).unwrap();
    let loaded = load_guard_settings(&path);
    assert_eq!(loaded.backup_retention, 7);
    assert!(loaded
        .protected_patterns
        .iter()
        .any(|pattern| pattern == "keep-me"));
}

#[test]
fn skill_name_rejects_path_segments() {
    assert!(sanitize_skill_name("../escape").is_err());
    assert!(sanitize_skill_name("ok-name").is_ok());
}

#[test]
fn home_dir_prefers_userprofile_on_windows_and_home_elsewhere() {
    let detected = home_dir();
    if cfg!(windows) {
        assert!(std::env::var_os("USERPROFILE").is_some() || detected.is_some());
    } else {
        assert_eq!(detected, std::env::var_os("HOME").map(PathBuf::from));
    }
}
