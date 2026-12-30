use super::fs_links::{
    copy_preserving_links, create_link, is_link, link_info, path_exists, remove_path, LinkKind,
};
use super::paths::skill_lock_path;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
};

pub const DEFAULT_BACKUP_RETENTION: usize = 20;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupEntry {
    pub original_path: String,
    pub stored_name: String,
    pub existed: bool,
    pub kind: String,
    pub link_target: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupRecord {
    pub id: String,
    pub created_at: String,
    pub operation: String,
    pub skill_names: Vec<String>,
    pub entries: Vec<BackupEntry>,
}

pub fn create_snapshot(
    backups_dir: &Path,
    home: &Path,
    operation: &str,
    skill_names: &[String],
    affected_paths: &[String],
    retention: usize,
) -> Result<BackupRecord, String> {
    fs::create_dir_all(backups_dir).map_err(|error| error.to_string())?;

    let created = chrono::Utc::now();
    let stamp = created.format("%Y%m%dT%H%M%S%.3fZ");
    let id = format!("{stamp}-{operation}");
    let snapshot_dir = backups_dir.join(&id);
    fs::create_dir_all(snapshot_dir.join("entries")).map_err(|error| error.to_string())?;

    let mut paths: Vec<PathBuf> = affected_paths.iter().map(PathBuf::from).collect();
    let lock_path = skill_lock_path(home);
    if path_exists(&lock_path) {
        paths.push(lock_path);
    }

    let mut entries = Vec::new();
    for (index, original) in paths.iter().enumerate() {
        let stored_name = format!("{index:03}");
        let stored_path = snapshot_dir.join("entries").join(&stored_name);
        let existed = path_exists(original);
        let mut kind = "missing".to_string();
        let mut link_target = None;

        if existed {
            if let Some(info) = link_info(original).map_err(|error| error.to_string())? {
                kind = match info.kind {
                    LinkKind::Junction => "junction".to_string(),
                    LinkKind::Symlink => "symlink".to_string(),
                };
                link_target = Some(info.target.to_string_lossy().to_string());
            } else if original.is_dir() {
                kind = "directory".to_string();
            } else {
                kind = "file".to_string();
            }
            copy_preserving_links(original, &stored_path).map_err(|error| {
                format!("Failed to back up {}: {error}", original.to_string_lossy())
            })?;
        }

        entries.push(BackupEntry {
            original_path: original.to_string_lossy().to_string(),
            stored_name,
            existed,
            kind,
            link_target,
        });
    }

    let record = BackupRecord {
        id: id.clone(),
        created_at: created.to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
        operation: operation.to_string(),
        skill_names: skill_names.to_vec(),
        entries,
    };
    let manifest = serde_json::to_string_pretty(&record).map_err(|error| error.to_string())?;
    fs::write(snapshot_dir.join("manifest.json"), manifest).map_err(|error| error.to_string())?;
    enforce_retention(backups_dir, retention)?;
    Ok(record)
}

pub fn list_snapshots(backups_dir: &Path) -> Result<Vec<BackupRecord>, String> {
    if !backups_dir.is_dir() {
        return Ok(Vec::new());
    }

    let mut records = Vec::new();
    for entry in fs::read_dir(backups_dir).map_err(|error| error.to_string())? {
        let entry = entry.map_err(|error| error.to_string())?;
        let manifest_path = entry.path().join("manifest.json");
        if !manifest_path.is_file() {
            continue;
        }
        let content = fs::read_to_string(&manifest_path).map_err(|error| error.to_string())?;
        if let Ok(record) = serde_json::from_str::<BackupRecord>(&content) {
            records.push(record);
        }
    }
    records.sort_by(|left, right| right.created_at.cmp(&left.created_at));
    Ok(records)
}

pub fn restore_snapshot(backups_dir: &Path, backup_id: &str) -> Result<BackupRecord, String> {
    if backup_id.contains(['/', '\\']) || backup_id.contains("..") {
        return Err("Invalid backup id".to_string());
    }
    let snapshot_dir = backups_dir.join(backup_id);
    let manifest_path = snapshot_dir.join("manifest.json");
    let content =
        fs::read_to_string(&manifest_path).map_err(|error| format!("Backup not found: {error}"))?;
    let record: BackupRecord = serde_json::from_str(&content)
        .map_err(|error| format!("Invalid backup manifest: {error}"))?;

    for entry in &record.entries {
        let original = PathBuf::from(&entry.original_path);
        if path_exists(&original) {
            remove_path(&original).map_err(|error| {
                format!(
                    "Failed to clear {} before restore: {error}",
                    original.to_string_lossy()
                )
            })?;
        }
        if !entry.existed {
            continue;
        }

        let stored = snapshot_dir.join("entries").join(&entry.stored_name);
        match entry.kind.as_str() {
            "symlink" | "junction" => {
                let target = entry
                    .link_target
                    .as_deref()
                    .ok_or_else(|| "Backup link is missing its target".to_string())?;
                let kind = if entry.kind == "junction" {
                    LinkKind::Junction
                } else {
                    LinkKind::Symlink
                };
                let target_path = PathBuf::from(target);
                let target_is_dir = target_path.is_dir() || kind == LinkKind::Junction;
                create_link(&original, Path::new(target), kind, target_is_dir).map_err(
                    |error| {
                        format!(
                            "Failed to restore link {}: {error}",
                            original.to_string_lossy()
                        )
                    },
                )?;
            }
            _ => {
                copy_preserving_links(&stored, &original).map_err(|error| {
                    format!("Failed to restore {}: {error}", original.to_string_lossy())
                })?;
            }
        }
        let _ = is_link(&original);
    }

    Ok(record)
}

pub fn enforce_retention(backups_dir: &Path, retention: usize) -> Result<(), String> {
    let keep = retention.max(1);
    let records = list_snapshots(backups_dir)?;
    if records.len() <= keep {
        return Ok(());
    }
    for record in records.into_iter().skip(keep) {
        let dir = backups_dir.join(&record.id);
        if dir.is_dir() {
            fs::remove_dir_all(&dir).map_err(|error| error.to_string())?;
        }
    }
    Ok(())
}
