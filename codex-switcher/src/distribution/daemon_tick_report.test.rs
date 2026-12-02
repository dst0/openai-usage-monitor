use super::DaemonTickReport;
use crate::distribution::distribution_outcome::DistributionStatus;

#[test]
fn only_a_deferred_distribution_asks_for_a_retry() {
    let cases = [
        (None, false),
        (Some(DistributionStatus::Success), false),
        (Some(DistributionStatus::PartialSuccess), false),
        (Some(DistributionStatus::NoActionNeeded), false),
        (Some(DistributionStatus::Failed), false),
        (Some(DistributionStatus::DeferredCooldown), true),
        (Some(DistributionStatus::DeferredInFlight), true),
    ];
    for (status, retry) in cases {
        assert_eq!(
            DaemonTickReport::from_distribution(status.as_ref()).retry_requested,
            retry,
            "{status:?}"
        );
    }
}
