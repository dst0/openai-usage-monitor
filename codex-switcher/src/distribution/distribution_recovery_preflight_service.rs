use super::{
    app_lifecycle::AppLifecycle, distribution_audit_logger::DistributionAuditLogger,
    distribution_checkpoint_service::DistributionCheckpointService,
    distribution_request::DistributionRequest,
};
use crate::recovery::{self, RecoveryManifestSnapshot};
use std::path::Path;

pub(super) struct DistributionRecoveryPreflightService<'a> {
    lifecycle: &'a dyn AppLifecycle,
    logger: &'a DistributionAuditLogger,
    dispatch: fn() -> Result<(), String>,
    window_tasks: fn() -> Result<(), String>,
}

impl<'a> DistributionRecoveryPreflightService<'a> {
    pub(super) fn new(
        lifecycle: &'a dyn AppLifecycle,
        logger: &'a DistributionAuditLogger,
    ) -> Self {
        Self {
            lifecycle,
            logger,
            dispatch: recovery::preflight_desktop_dispatch,
            window_tasks: recovery::preflight_window_task_restore,
        }
    }

    #[cfg(test)]
    pub(super) fn with_dispatch(
        lifecycle: &'a dyn AppLifecycle,
        logger: &'a DistributionAuditLogger,
        dispatch: fn() -> Result<(), String>,
    ) -> Self {
        Self::with_checks(lifecycle, logger, dispatch, dispatch)
    }

    #[cfg(test)]
    pub(super) fn with_checks(
        lifecycle: &'a dyn AppLifecycle,
        logger: &'a DistributionAuditLogger,
        dispatch: fn() -> Result<(), String>,
        window_tasks: fn() -> Result<(), String>,
    ) -> Self {
        Self {
            lifecycle,
            logger,
            dispatch,
            window_tasks,
        }
    }

    pub(super) fn run(
        &self,
        home: &Path,
        checkpoint: &RecoveryManifestSnapshot,
        running_threads: &[String],
        operation_id: &str,
        request: &DistributionRequest,
    ) -> Result<(), String> {
        let preflight = self
            .lifecycle
            .captured_window_task_count()
            .and_then(|count| {
                if !running_threads.is_empty() {
                    (self.dispatch)()
                } else if count > 0 {
                    // Only the window-task restore needs Desktop: it may go
                    // on without a router on a build that has none.
                    (self.window_tasks)()
                } else {
                    Ok(())
                }
            });
        let Err(error) = preflight else {
            return Ok(());
        };
        self.lifecycle.abort_recovery();
        self.logger.log_failure(
            operation_id,
            "RECOVERY_PREFLIGHT_FAILED",
            request.trigger.as_str(),
            &request.reason,
            "Desktop recovery or window-task channel was unavailable before shutdown",
        );
        let message = format!("Desktop IPC preflight failed: {error}");
        Err(DistributionCheckpointService::rollback_and_clear(
            home, checkpoint, message,
        ))
    }
}
