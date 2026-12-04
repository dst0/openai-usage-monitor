use super::rollout_storage_report::RolloutStorageReport;

/// `cxi sessions`: thin CLI coordination around the storage report.
pub struct SessionsCommandService;

impl SessionsCommandService {
    /// Prints how the Codex home's rollouts are stored. Read-only.
    pub fn status() -> Result<(), String> {
        for line in RolloutStorageReport::collect(&crate::storage::codex_home()).render() {
            println!("{line}");
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "sessions_command_service.test.rs"]
mod tests;
