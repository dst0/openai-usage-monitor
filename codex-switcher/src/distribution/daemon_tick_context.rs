use super::automatic_distribution_backoff::AutomaticDistributionBackoff;
use super::daemon_audit_log::DaemonAuditLog;
use super::quota_refresh_throttle::QuotaRefreshThrottle;
use std::sync::Arc;

/// State the daemon loop keeps across ticks. One-shot ticks have none.
#[derive(Default)]
pub struct DaemonTickContext {
    pub backoff: Arc<AutomaticDistributionBackoff>,
    pub quota_throttle: QuotaRefreshThrottle,
    pub audit_log: DaemonAuditLog,
}
