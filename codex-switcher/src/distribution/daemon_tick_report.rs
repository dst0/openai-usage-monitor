use super::distribution_outcome::DistributionStatus;

/// What a successful daemon tick tells the loop.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct DaemonTickReport {
    /// The automatic distribution was deferred (cooldown or another
    /// operation in flight), so an unchanged depleted registry still merits
    /// a watchdog retry.
    pub retry_requested: bool,
}

impl DaemonTickReport {
    pub fn from_distribution(status: Option<&DistributionStatus>) -> Self {
        Self {
            retry_requested: matches!(
                status,
                Some(DistributionStatus::DeferredCooldown | DistributionStatus::DeferredInFlight)
            ),
        }
    }
}

#[cfg(test)]
#[path = "daemon_tick_report.test.rs"]
mod tests;
