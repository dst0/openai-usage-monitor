use super::automatic_distribution_backoff::AutomaticDistributionBackoff;
use super::automatic_distribution_service::AutomaticDistributionService;
use super::automatic_distribution_source::AutomaticDistributionSource;
use super::cli_auth_file_identity_service::CliAuthFileIdentityService;
use super::daemon_account_sync_service::DaemonAccountSyncService;
use super::daemon_audit_log::DaemonAuditLog;
use super::daemon_quota_cache_service::DaemonQuotaCacheService;
use super::daemon_status_file_builder::DaemonStatusFileBuilder;
use super::daemon_tick_context::DaemonTickContext;
use super::daemon_tick_report::DaemonTickReport;
use super::desktop_external_binding_service::DesktopExternalBindingService;
use super::distribution_coordinator::DistributionCoordinator;
use super::distribution_executor::DistributionExecutor;
use super::distribution_outcome::DistributionOutcome;
use super::distribution_outcome::DistributionStatus;
use super::log_redaction_service::LogRedactionService;
use crate::models::{AccountsFile, StatusFile};
use crate::storage::{load_accounts, write_status_file};
use std::sync::Arc;
use std::time::Instant;

pub struct DaemonTickService;

impl DaemonTickService {
    /// One-shot tick (`refresh_quotas_and_status` and the tick command).
    pub fn run(auto_switch: bool) -> Result<(), String> {
        Self::run_with(auto_switch, None, Instant::now()).map(|_| ())
    }

    /// The daemon loop passes the state it keeps across ticks: the
    /// automatic-distribution backoff, the per-account quota refresh floor,
    /// and the audit-line deduplication.
    pub fn run_in_loop(
        context: &mut DaemonTickContext,
        now: Instant,
    ) -> Result<DaemonTickReport, String> {
        Self::run_with(true, Some(context), now)
    }

    fn run_with(
        auto_switch: bool,
        mut context: Option<&mut DaemonTickContext>,
        now: Instant,
    ) -> Result<DaemonTickReport, String> {
        let mut accounts_file = load_accounts()?;
        let active_sync = DaemonAccountSyncService::sync_active_tokens(&mut accounts_file);
        if DesktopExternalBindingService::refresh_if_needed().is_err() {
            crate::logger::log(
                "WARN",
                "APP_BINDING",
                "External Desktop account binding check failed",
            );
        }
        if accounts_file.accounts.is_empty() {
            return Err("No accounts configured to monitor".to_string());
        }

        let current_active_id = accounts_file
            .active_account_id
            .clone()
            .unwrap_or_else(|| accounts_file.accounts[0].id.clone());
        accounts_file.active_account_id = Some(current_active_id.clone());
        let refreshed = DaemonQuotaCacheService::refresh(
            &mut accounts_file,
            context
                .as_deref_mut()
                .map(|context| &mut context.quota_throttle),
            now,
        );
        DaemonAccountSyncService::cross_pollinate_organization_names(&mut accounts_file.accounts);

        let fresh =
            DaemonQuotaCacheService::persist_with_hook(&mut accounts_file, &refreshed, || Ok(()))?;
        accounts_file.settings = fresh.settings;

        let registry_active = accounts_file
            .accounts
            .iter()
            .find(|account| account.id == current_active_id);
        let cli_auth_file_id = registry_active.and_then(CliAuthFileIdentityService::verified_id);
        let active = registry_active.filter(|_| cli_auth_file_id.is_some());
        let mut status = DaemonStatusFileBuilder::build(
            &accounts_file,
            registry_active,
            &current_active_id,
            cli_auth_file_id,
        );
        write_status_file(&status)?;

        if !auto_switch {
            return Ok(DaemonTickReport::default());
        }
        active_sync?;
        DaemonAccountSyncService::verify_live_active_binding(&accounts_file)?;
        if let Some(account) = active {
            log_active_audit(
                account,
                context.as_deref_mut().map(|context| &mut context.audit_log),
                now,
            );
        }

        let weekly_reset_suppressed =
            handle_weekly_reset(auto_switch, &accounts_file, active, &mut status)?;
        let backoff = context.map(|context| &context.backoff);
        let distribution =
            coordinate_automatic_distribution(&accounts_file, weekly_reset_suppressed, backoff)?;
        Ok(DaemonTickReport::from_distribution(distribution.as_ref()))
    }
}

/// Written when its content changes and hourly in the loop; every time in a
/// one-shot tick.
fn log_active_audit(
    account: &crate::models::AccountConfig,
    audit_log: Option<&mut DaemonAuditLog>,
    now: Instant,
) {
    // The registry stores capacity (window percent times the plan multiplier);
    // the line reports each window's percent and the multiplier apart.
    let multiplier = account.effective_multiplier();
    let sprint = account.last_primary_percentage / multiplier;
    let weekly = account
        .last_weekly_percentage
        .map_or(100.0, |weekly| weekly / multiplier);
    let credits = account.last_credits.unwrap_or(0);
    let key = format!(
        "{}|{sprint:.1}|{weekly:.1}|{multiplier}|{credits}",
        account.id
    );
    if audit_log.is_some_and(|audit_log| !audit_log.should_write(key, now)) {
        return;
    }
    crate::logger::log(
        "INFO",
        "AUDIT",
        &format!(
            "Active sprint={sprint:.1}% weekly={weekly:.1}% multiplier={multiplier} \
             credits={credits} account_ref={}",
            LogRedactionService::sanitize_field("account_id", &account.id),
        ),
    );
}

fn handle_weekly_reset(
    auto_switch: bool,
    accounts_file: &AccountsFile,
    active: Option<&crate::models::AccountConfig>,
    status: &mut StatusFile,
) -> Result<bool, String> {
    if !auto_switch || !accounts_file.settings.auto_reset_weekly_enabled {
        return Ok(false);
    }
    let Some(active) = active else {
        return Ok(false);
    };
    let report = crate::auto_reset::maybe_consume_weekly_reset(&accounts_file.settings, active)
        .unwrap_or_else(|error| crate::auto_reset::AutoResetReport {
            status: crate::auto_reset::AutoResetStatus {
                state: "journal_error".into(),
                reason: Some(error),
                last_event_at: None,
            },
            suppress_auto_switch: true,
        });
    status.auto_reset_state = report.status.state;
    status.auto_reset_reason = report.status.reason;
    status.auto_reset_last_event_at = report.status.last_event_at;
    write_status_file(status)?;
    Ok(report.suppress_auto_switch)
}

fn coordinate_automatic_distribution(
    accounts_file: &AccountsFile,
    suppressed: bool,
    backoff: Option<&Arc<AutomaticDistributionBackoff>>,
) -> Result<Option<DistributionStatus>, String> {
    let mut coordinator = DistributionCoordinator::new();
    if let Some(backoff) = backoff {
        coordinator = coordinator.with_automatic_backoff(backoff.clone());
    }
    let outcome = coordinate_automatic_distribution_with(&coordinator, accounts_file, suppressed)?;
    if let Some(outcome) = &outcome {
        match outcome.status {
            DistributionStatus::Success => {
                LogRedactionService::print_background("✅ Automatic account distribution completed")
            }
            DistributionStatus::PartialSuccess => LogRedactionService::eprint_background(
                "⚠️ Automatic account distribution completed with incomplete recovery",
            ),
            DistributionStatus::DeferredCooldown | DistributionStatus::DeferredInFlight => {
                LogRedactionService::print_background("ℹ️ Automatic account distribution deferred")
            }
            DistributionStatus::NoActionNeeded => {}
            DistributionStatus::Failed => {
                LogRedactionService::eprint_background("❌ Automatic account distribution failed")
            }
        }
    }
    Ok(outcome.map(|outcome| outcome.status))
}

pub(crate) fn coordinate_automatic_distribution_with<E: DistributionExecutor>(
    executor: &E,
    accounts_file: &AccountsFile,
    suppressed: bool,
) -> Result<Option<DistributionOutcome>, String> {
    AutomaticDistributionService::new(executor).execute(
        AutomaticDistributionSource::Daemon,
        accounts_file,
        suppressed,
    )
}

#[cfg(test)]
#[path = "daemon_tick_service.test.rs"]
mod tests;
