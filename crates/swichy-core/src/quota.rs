use crate::error::CoreError;
use crate::models::{ProviderId, QuotaSnapshot, QuotaSource, QuotaState};
use crate::storage::Storage;
use chrono::{DateTime, NaiveDate, TimeZone, Utc};
use chrono_tz::America::Los_Angeles;
use chrono_tz::Tz;

pub fn pacific_date(utc: DateTime<Utc>) -> NaiveDate {
    utc.with_timezone(&Los_Angeles).date_naive()
}

/// Compute the exact UTC timestamp of the next midnight on the US Pacific calendar.
pub fn next_pacific_midnight(now_utc: DateTime<Utc>) -> DateTime<Utc> {
    let pacific_now = now_utc.with_timezone(&Los_Angeles);
    let next_day = pacific_now
        .date_naive()
        .succ_opt()
        .expect("valid next calendar day");
    let naive_midnight = next_day.and_hms_opt(0, 0, 0).expect("valid midnight");

    // Midnight in America/Los_Angeles is unambiguous (DST transitions happen at 02:00 / 01:00).
    Los_Angeles
        .from_local_datetime(&naive_midnight)
        .earliest()
        .expect("midnight exists in Los_Angeles")
        .with_timezone(&Utc)
}

pub fn format_reset_hhmm(reset_utc: DateTime<Utc>, local_tz: Tz) -> String {
    reset_utc.with_timezone(&local_tz).format("%H:%M").to_string()
}

pub fn format_reset_hhmm_system_local(reset_utc: DateTime<Utc>) -> String {
    reset_utc
        .with_timezone(&chrono::Local)
        .format("%H:%M")
        .to_string()
}

#[derive(Clone)]
pub struct QuotaService {
    storage: Storage,
}

impl QuotaService {
    pub fn new(storage: Storage) -> Self {
        Self { storage }
    }

    pub fn record_gemini_request_sent(
        &self,
        project_label: &str,
        model: &str,
        outcome: &str,
        input_chars: usize,
        error_code: Option<&str>,
    ) -> Result<(), CoreError> {
        let now = Utc::now().to_rfc3339();
        self.storage.insert_usage_event(
            &now,
            ProviderId::Gemini,
            project_label,
            model,
            outcome,
            1,
            input_chars,
            error_code,
        )
    }

    pub fn record_edge_generation(
        &self,
        input_chars: usize,
        outcome: &str,
    ) -> Result<(), CoreError> {
        let now = Utc::now().to_rfc3339();
        self.storage.insert_usage_event(
            &now,
            ProviderId::Edge,
            "edge",
            "edge-tts",
            outcome,
            1,
            input_chars,
            None,
        )
    }

    pub fn set_user_daily_limit(
        &self,
        project_label: &str,
        model: &str,
        limit: u32,
    ) -> Result<(), CoreError> {
        self.storage
            .set_quota_limit(project_label, model, limit, QuotaSource::UserSet)
    }

    pub fn record_daily_limit_429(
        &self,
        project_label: &str,
        model: &str,
        learned_limit: Option<u32>,
        now_utc: DateTime<Utc>,
    ) -> Result<(), CoreError> {
        if let Some(lim) = learned_limit {
            self.storage
                .set_quota_limit(project_label, model, lim, QuotaSource::LearnedFromError)?;
        }
        let snap = self.snapshot_at(project_label, model, now_utc, None)?;
        if let Some(limit) = snap.daily_limit {
            if snap.used_today < limit {
                let delta = (limit - snap.used_today) as i64;
                self.storage.insert_usage_event(
                    &now_utc.to_rfc3339(),
                    ProviderId::Gemini,
                    project_label,
                    model,
                    "rate_limited",
                    delta,
                    0,
                    Some("429_daily_sync"),
                )?;
            }
        }
        Ok(())
    }

    pub fn set_manual_used_count(
        &self,
        project_label: &str,
        model: &str,
        target_used: u32,
        now_utc: DateTime<Utc>,
    ) -> Result<(), CoreError> {
        let snap = self.snapshot_at(project_label, model, now_utc, None)?;
        let delta = target_used as i64 - snap.used_today as i64;
        if delta != 0 {
            self.storage.insert_usage_event(
                &now_utc.to_rfc3339(),
                ProviderId::Gemini,
                project_label,
                model,
                "manual_adjustment",
                delta,
                0,
                None,
            )?;
        }
        Ok(())
    }

    pub fn snapshot(
        &self,
        project_label: &str,
        model: &str,
        cooldown_seconds: Option<u64>,
    ) -> Result<QuotaSnapshot, CoreError> {
        self.snapshot_at(project_label, model, Utc::now(), cooldown_seconds)
    }

    pub fn snapshot_at(
        &self,
        project_label: &str,
        model: &str,
        now_utc: DateTime<Utc>,
        cooldown_seconds: Option<u64>,
    ) -> Result<QuotaSnapshot, CoreError> {
        let target_pacific_date = pacific_date(now_utc);
        // Query a 48-hour window around now so we never miss events due to TZ offsets
        let since_utc = (now_utc - chrono::Duration::hours(48)).to_rfc3339();
        let events = self.storage.list_usage_events_since(&since_utc)?;

        let mut gemini_used: i64 = 0;
        let mut edge_used: i64 = 0;

        for (ts_str, prov, proj, ev_model, count) in events {
            let Ok(dt) = DateTime::parse_from_rfc3339(&ts_str) else {
                continue;
            };
            if pacific_date(dt.with_timezone(&Utc)) != target_pacific_date {
                continue;
            }
            if prov == "edge" {
                edge_used += count;
            } else if prov == "gemini" && proj == project_label && ev_model == model {
                gemini_used += count;
            }
        }

        let used_today = gemini_used.max(0) as u32;
        let edge_generated_today = edge_used.max(0) as u32;

        let limit_info = self.storage.get_quota_limit(project_label, model)?;
        let (daily_limit, source) = match limit_info {
            Some((lim, src)) => (Some(lim), src),
            None => (None, QuotaSource::Unknown),
        };

        let (state, is_low, remaining) = match daily_limit {
            None => (QuotaState::LimitNotSet, false, None),
            Some(lim) if used_today >= lim => (QuotaState::LimitReached, true, Some(0)),
            Some(lim) => {
                let rem = lim.saturating_sub(used_today);
                let low = lim > 0 && (used_today * 100 >= lim * 80);
                (QuotaState::UnderLimit, low, Some(rem))
            }
        };

        let reset_utc = next_pacific_midnight(now_utc);
        let reset_in_seconds = (reset_utc - now_utc).num_seconds().max(0);
        let reset_local_hhmm = format_reset_hhmm_system_local(reset_utc);

        Ok(QuotaSnapshot {
            project_label: project_label.to_string(),
            model: model.to_string(),
            used_today,
            daily_limit,
            source,
            state,
            is_low,
            remaining,
            reset_utc: reset_utc.to_rfc3339(),
            reset_in_seconds,
            reset_local_hhmm,
            edge_generated_today,
            cooldown_seconds,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono_tz::Asia::Phnom_Penh;
    use tempfile::tempdir;

    #[test]
    fn pacific_midnight_handles_winter_summer_and_both_dst_transitions() {
        // Winter (PST = UTC-8): Dec 2 2026 15:30+07:00 = Dec 2 08:30 UTC -> Pacific Dec 2 00:30
        // Next Pacific midnight = Dec 3 08:00 UTC = 15:00 Phnom Penh
        let winter = Utc.with_ymd_and_hms(2026, 12, 2, 8, 30, 0).unwrap();
        let next_winter = next_pacific_midnight(winter);
        assert_eq!(next_winter, Utc.with_ymd_and_hms(2026, 12, 3, 8, 0, 0).unwrap());
        assert_eq!(format_reset_hhmm(next_winter, Phnom_Penh), "15:00");

        // Summer (PDT = UTC-7): July 15 2026 10:00 UTC -> Next Pacific midnight = July 16 07:00 UTC = 14:00 Phnom Penh
        let summer = Utc.with_ymd_and_hms(2026, 7, 15, 10, 0, 0).unwrap();
        let next_summer = next_pacific_midnight(summer);
        assert_eq!(next_summer, Utc.with_ymd_and_hms(2026, 7, 16, 7, 0, 0).unwrap());
        assert_eq!(format_reset_hhmm(next_summer, Phnom_Penh), "14:00");

        // Spring-forward DST day in 2026 (March 8, 2026: 23-hour day in Pacific)
        // At 2026-03-08 08:00 UTC it is 00:00 PST; next midnight is 2026-03-09 07:00 UTC (23 hours later)
        let spring_start = Utc.with_ymd_and_hms(2026, 3, 8, 8, 0, 0).unwrap();
        let spring_next = next_pacific_midnight(spring_start);
        assert_eq!((spring_next - spring_start).num_hours(), 23);

        // Fall-back DST day in 2026 (November 1, 2026: 25-hour day in Pacific)
        // At 2026-11-01 07:00 UTC it is 00:00 PDT; next midnight is 2026-11-02 08:00 UTC (25 hours later)
        let fall_start = Utc.with_ymd_and_hms(2026, 11, 1, 7, 0, 0).unwrap();
        let fall_next = next_pacific_midnight(fall_start);
        assert_eq!((fall_next - fall_start).num_hours(), 25);
    }

    #[test]
    fn quota_counting_states_and_429_learning() {
        let dir = tempdir().unwrap();
        let store = Storage::open(dir.path()).unwrap();
        let qs = QuotaService::new(store);
        let t = Utc.with_ymd_and_hms(2026, 12, 2, 12, 0, 0).unwrap();

        // Starts unknown
        let s0 = qs.snapshot_at("proj-a", "gemini-3.8-flash-tts", t, None).unwrap();
        assert_eq!(s0.state, QuotaState::LimitNotSet);
        assert_eq!(s0.source, QuotaSource::Unknown);

        // Set user limit = 10, record 8 requests -> 80% triggers is_low
        qs.set_user_daily_limit("proj-a", "gemini-3.8-flash-tts", 10).unwrap();
        qs.set_manual_used_count("proj-a", "gemini-3.8-flash-tts", 8, t).unwrap();
        let s1 = qs.snapshot_at("proj-a", "gemini-3.8-flash-tts", t, None).unwrap();
        assert_eq!(s1.state, QuotaState::UnderLimit);
        assert!(s1.is_low);
        assert_eq!(s1.remaining, Some(2));

        // 429 daily error with learned limit 20 snaps used to 20 and marks LimitReached
        qs.record_daily_limit_429("proj-a", "gemini-3.8-flash-tts", Some(20), t)
            .unwrap();
        let s2 = qs.snapshot_at("proj-a", "gemini-3.8-flash-tts", t, None).unwrap();
        assert_eq!(s2.state, QuotaState::LimitReached);
        assert_eq!(s2.source, QuotaSource::LearnedFromError);
        assert_eq!(s2.used_today, 20);
        assert_eq!(s2.daily_limit, Some(20));
    }
}
