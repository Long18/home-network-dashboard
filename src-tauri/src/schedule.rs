//! Blocks a device for part of the day. It only lifts a block that it made itself.

use crate::error::AppError;
use crate::history::now_secs;
use crate::models::Snapshot;
use crate::{AppState, Backend, map_err, persist, snapshot};
use chrono::{Datelike, Local, Timelike};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use tauri::{Manager, State};

/// A refusing modem is not asked again sooner than this.
const RETRY_SECS: u64 = 300;
const DAY_MINUTES: u16 = 24 * 60;

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Hold {
    #[default]
    Idle,
    /// This schedule blocked the device, so it also has to unblock it.
    Blocked,
    /// The owner had blocked it before the hour came. Leave it alone until the hour is over.
    Skip,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Schedule {
    /// Bit 0 is Monday. A night belongs to the day it starts on.
    pub days: u8,
    /// Minutes after midnight.
    pub from: u16,
    pub to: u16,
    #[serde(default)]
    pub hold: Hold,
}

#[derive(Debug, PartialEq)]
enum Step {
    Block,
    Unblock,
    Reset,
}

impl Schedule {
    fn valid(&self) -> bool {
        self.days & 0x7f != 0
            && self.from < DAY_MINUTES
            && self.to < DAY_MINUTES
            && self.from != self.to
    }

    fn active(&self, weekday: u8, minute: u16) -> bool {
        let on = |day: u8| self.days & (1 << day) != 0;
        if self.from < self.to {
            on(weekday) && (self.from..self.to).contains(&minute)
        } else {
            (on(weekday) && minute >= self.from) || (on((weekday + 6) % 7) && minute < self.to)
        }
    }

    fn step(&self, weekday: u8, minute: u16) -> Option<Step> {
        match (self.active(weekday, minute), self.hold) {
            (true, Hold::Idle) => Some(Step::Block),
            (false, Hold::Blocked) => Some(Step::Unblock),
            (false, Hold::Skip) => Some(Step::Reset),
            _ => None,
        }
    }
}

fn clock() -> (u8, u16) {
    let now = Local::now();
    (
        now.weekday().num_days_from_monday() as u8,
        (now.hour() * 60 + now.minute()) as u16,
    )
}

async fn set_hold(state: &AppState, mac: &str, hold: Hold) {
    let mut inner = state.inner.lock().await;
    if let Some(s) = inner.store.schedules.get_mut(mac) {
        s.hold = hold;
        persist(&inner);
    }
}

/// Runs twice a minute. Holding `retry` keeps it apart from a save by the owner.
pub async fn run_due(state: State<'_, AppState>) {
    let mut retry = state.schedule_retry.lock().await;
    let (weekday, minute) = clock();
    let due: Vec<(String, Step)> = {
        let inner = state.inner.lock().await;
        // The demo must not use up the real schedules.
        if matches!(inner.backend, Backend::Mock(_) | Backend::None) {
            return;
        }
        inner
            .store
            .schedules
            .iter()
            .filter(|(mac, _)| retry.get(*mac).is_none_or(|at| now_secs() >= *at))
            .filter_map(|(mac, s)| Some((mac.clone(), s.step(weekday, minute)?)))
            .collect()
    };
    if due.is_empty() || !snapshot(&state).await.authenticated {
        return;
    }
    for (mac, step) in due {
        let result = match step {
            Step::Reset => Ok(Hold::Idle),
            Step::Unblock => crate::set_block(state.clone(), mac.clone(), false)
                .await
                .map(|_| Hold::Idle),
            Step::Block => block(&state, &mac).await,
        };
        match result {
            Ok(hold) => {
                retry.remove(&mac);
                set_hold(&state, &mac, hold).await;
            }
            Err(error) => {
                // Said once. The same trouble five minutes later is not news.
                if retry.insert(mac.clone(), now_secs() + RETRY_SECS).is_none() {
                    tell(&state, &mac, step == Step::Unblock, &error).await;
                }
            }
        }
    }
}

async fn block(state: &State<'_, AppState>, mac: &str) -> Result<Hold, String> {
    let filter = crate::get_mac_filter(state.clone()).await?;
    if crate::parse::filter_marks_blocked(&filter, mac) {
        return Ok(Hold::Skip);
    }
    crate::set_block(state.clone(), mac.into(), true)
        .await
        .map(|_| Hold::Blocked)
}

async fn tell(state: &AppState, mac: &str, unblock: bool, error: &str) {
    let (name, en) = {
        let inner = state.inner.lock().await;
        let name = inner.store.nicknames.get(mac).cloned();
        (
            name.unwrap_or_else(|| mac.into()),
            inner.store.language == "en",
        )
    };
    let title = match (unblock, en) {
        (false, false) => format!("Chưa chặn được {name}"),
        (false, true) => format!("Could not block {name}"),
        (true, false) => format!("Chưa bỏ chặn được {name}"),
        (true, true) => format!("Could not unblock {name}"),
    };
    let reason = serde_json::from_str::<AppError>(error).map_or(error.to_string(), |e| e.message);
    crate::watch::notify(state, &title, &reason);
}

/// `None` removes it. A block made by the old hours is lifted first when the new ones do not cover now.
#[tauri::command]
pub async fn save_schedule(
    state: State<'_, AppState>,
    mac: String,
    schedule: Option<Schedule>,
) -> Result<Snapshot, String> {
    let mac = crate::parse::norm_mac(&mac);
    let mut retry = state.schedule_retry.lock().await;
    if schedule.as_ref().is_some_and(|s| !s.valid()) {
        return Err(map_err(AppError::new(
            "VALIDATION_ERROR",
            "Chọn ít nhất một ngày, và giờ bắt đầu khác giờ kết thúc.",
        )));
    }
    let (held, protected) = {
        let inner = state.inner.lock().await;
        (
            inner
                .store
                .schedules
                .get(&mac)
                .is_some_and(|s| s.hold == Hold::Blocked),
            crate::protected_macs(&inner).contains(&mac),
        )
    };
    if schedule.is_some() && protected {
        return Err(map_err(AppError::new(
            "DEVICE_PROTECTED",
            "Máy được bảo vệ không thể bị chặn.",
        )));
    }
    let (weekday, minute) = clock();
    let covers_now = schedule.as_ref().is_some_and(|s| s.active(weekday, minute));
    if held && !covers_now {
        crate::set_block(state.clone(), mac.clone(), false).await?;
    }
    retry.remove(&mac);
    let mut inner = state.inner.lock().await;
    match schedule {
        Some(mut s) => {
            s.hold = if held && covers_now {
                Hold::Blocked
            } else {
                Hold::Idle
            };
            inner.store.schedules.insert(mac, s);
        }
        None => {
            inner.store.schedules.remove(&mac);
        }
    }
    persist(&inner);
    drop(inner);
    Ok(snapshot(&state).await)
}

pub type Retry = BTreeMap<String, u64>;

pub fn start(app: &tauri::AppHandle) {
    let handle = app.clone();
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(30)).await;
            run_due(handle.state::<AppState>()).await;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const MON: u8 = 0;
    const TUE: u8 = 1;
    const SUN: u8 = 6;

    fn at(days: u8, from: u16, to: u16) -> Schedule {
        Schedule {
            days,
            from,
            to,
            hold: Hold::Idle,
        }
    }

    #[test]
    fn a_night_belongs_to_the_day_it_starts_on() {
        let s = at(1 << MON, 22 * 60, 6 * 60);
        assert!(!s.active(MON, 5 * 60));
        assert!(!s.active(MON, 22 * 60 - 1));
        assert!(s.active(MON, 22 * 60));
        assert!(s.active(TUE, 6 * 60 - 1));
        assert!(!s.active(TUE, 6 * 60));
        assert!(!s.active(TUE, 23 * 60));
        // Sunday night runs into Monday.
        assert!(at(1 << SUN, 22 * 60, 6 * 60).active(MON, 60));
    }

    #[test]
    fn a_day_schedule_ends_on_time() {
        let s = at(0x7f, 8 * 60, 11 * 60);
        assert!(s.active(TUE, 8 * 60) && !s.active(TUE, 11 * 60) && !s.active(TUE, 0));
    }

    #[test]
    fn only_lifts_its_own_block() {
        let mut s = at(0x7f, 60, 120);
        assert_eq!(s.step(MON, 60), Some(Step::Block));
        assert_eq!(s.step(MON, 0), None);
        s.hold = Hold::Blocked;
        assert_eq!(s.step(MON, 90), None);
        assert_eq!(s.step(MON, 120), Some(Step::Unblock));
        s.hold = Hold::Skip;
        assert_eq!(s.step(MON, 90), None);
        assert_eq!(s.step(MON, 120), Some(Step::Reset));
    }

    #[test]
    fn refuses_hours_that_mean_nothing() {
        assert!(at(1, 0, 60).valid());
        assert!(!at(0, 0, 60).valid());
        assert!(!at(1, 60, 60).valid());
        assert!(!at(1, 60, 1440).valid());
    }
}
