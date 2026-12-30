pub mod backup;
pub mod conflict;
pub mod fs_links;
pub mod paths;
pub mod protected;

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub use backup::{
    create_snapshot, enforce_retention, list_snapshots, restore_snapshot, BackupRecord,
    DEFAULT_BACKUP_RETENTION,
};
pub use conflict::{inspect_mutation, ConflictReport, MutationInspectRequest, MutationKind};
pub use protected::{load_guard_settings, save_guard_settings, GuardSettings};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuardContext {
    pub home_dir: PathBuf,
    pub app_data_dir: PathBuf,
}

impl GuardContext {
    pub fn backups_dir(&self) -> PathBuf {
        self.app_data_dir.join("skill-backups")
    }

    pub fn settings_path(&self) -> PathBuf {
        self.app_data_dir.join("guard-settings.json")
    }
}

pub fn home_dir() -> Option<PathBuf> {
    paths::home_dir()
}

#[cfg(test)]
mod tests;
