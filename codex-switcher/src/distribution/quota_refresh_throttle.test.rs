use super::{QuotaRefreshThrottle, MIN_QUOTA_REFRESH_INTERVAL};
use std::time::{Duration, Instant};

#[test]
fn each_account_is_admitted_once_per_interval() {
    let mut throttle = QuotaRefreshThrottle::default();
    let start = Instant::now();
    assert!(throttle.admit("a", start));
    assert!(throttle.admit("b", start), "accounts are independent");
    assert!(!throttle.admit("a", start + Duration::from_secs(3)));
    assert!(!throttle.admit(
        "a",
        start + MIN_QUOTA_REFRESH_INTERVAL - Duration::from_millis(1)
    ));
    assert!(throttle.admit("a", start + MIN_QUOTA_REFRESH_INTERVAL));
    // A refused attempt does not move the window.
    assert!(!throttle.admit("b", start + Duration::from_secs(29)));
    assert!(throttle.admit("b", start + Duration::from_secs(30)));
}

#[test]
fn removed_accounts_are_forgotten() {
    let mut throttle = QuotaRefreshThrottle::default();
    let start = Instant::now();
    throttle.admit("a", start);
    throttle.admit("b", start);
    throttle.retain_accounts(["b"].into_iter());
    assert_eq!(throttle.tracked(), 1);
    assert!(throttle.admit("a", start + Duration::from_secs(1)));
}
