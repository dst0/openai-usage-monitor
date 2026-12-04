use super::rollout_storage_report::RolloutStorageReport;
use std::path::Path;

/// `cxi sessions`: thin CLI coordination around the storage report.
pub struct SessionsCommandService;

impl SessionsCommandService {
    /// Prints how the Codex home's rollouts are stored. Read-only.
    pub fn status() -> Result<(), String> {
        for line in Self::lines(&crate::storage::codex_home()) {
            println!("{line}");
        }
        Ok(())
    }

    /// What `status` prints for `codex_home`.
    fn lines(codex_home: &Path) -> Vec<String> {
        RolloutStorageReport::collect(codex_home).render()
    }
}

#[cfg(test)]
#[path = "sessions_command_service.test.rs"]
mod tests;
