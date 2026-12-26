use crate::models::{HistoryPoint, HistorySeries, NamedHistory, NetEvent};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

const KEEP_SECS: u64 = 30 * 24 * 3600;
const GAP_SECS: u64 = 120;
const MAX_POINTS: u64 = 720;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct LinkRate {
    name: String,
    download_mbps: Option<f64>,
    upload_mbps: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Sample {
    at: u64,
    download_mbps: Option<f64>,
    upload_mbps: Option<f64>,
    #[serde(default)]
    ssid: Vec<LinkRate>,
    #[serde(default)]
    lan: Vec<LinkRate>,
}

pub struct HistoryStore {
    dir: PathBuf,
    samples: Vec<Sample>,
    pub events: Vec<NetEvent>,
    pub ssid_prev: BTreeMap<u32, (u64, u64, u64)>,
    pub lan_prev: BTreeMap<u32, (u64, u64, u64)>,
    pub seen_macs: Vec<String>,
    pub wan_ip: Option<String>,
    pub wan_up: Option<bool>,
    pub uptime: Option<u64>,
    pub primed: bool,
}

impl HistoryStore {
    pub fn load(config_dir: &Path) -> Self {
        let dir = config_dir.join("history");
        let _ = fs::create_dir_all(&dir);
        let mut samples = Vec::new();
        if let Ok(entries) = fs::read_dir(&dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) != Some("json") {
                    continue;
                }
                if path.file_name().and_then(|n| n.to_str()) == Some("events.json") {
                    continue;
                }
                if let Ok(text) = fs::read_to_string(&path)
                    && let Ok(mut rows) = serde_json::from_str::<Vec<Sample>>(&text)
                {
                    samples.append(&mut rows);
                }
            }
        }
        samples.sort_by_key(|s| s.at);
        let events = fs::read_to_string(dir.join("events.json"))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        let mut store = Self {
            dir,
            samples,
            events,
            ssid_prev: BTreeMap::new(),
            lan_prev: BTreeMap::new(),
            seen_macs: Vec::new(),
            wan_ip: None,
            wan_up: None,
            uptime: None,
            primed: false,
        };
        store.prune(now_secs());
        store
    }

    pub fn push_sample(&mut self, at: u64, download_mbps: Option<f64>, upload_mbps: Option<f64>) {
        if self
            .samples
            .last()
            .is_some_and(|s| at.saturating_sub(s.at) < 2)
        {
            return;
        }
        self.samples.push(Sample {
            at,
            download_mbps,
            upload_mbps,
            ssid: Vec::new(),
            lan: Vec::new(),
        });
        self.prune(at);
        self.flush_hour(at);
    }

    pub fn attach_links(
        &mut self,
        at: u64,
        ssid: Vec<(String, Option<f64>, Option<f64>)>,
        lan: Vec<(String, Option<f64>, Option<f64>)>,
    ) {
        let ssid = ssid
            .into_iter()
            .map(|(name, download_mbps, upload_mbps)| LinkRate {
                name,
                download_mbps,
                upload_mbps,
            })
            .collect::<Vec<_>>();
        let lan = lan
            .into_iter()
            .map(|(name, download_mbps, upload_mbps)| LinkRate {
                name,
                download_mbps,
                upload_mbps,
            })
            .collect::<Vec<_>>();
        if let Some(last) = self.samples.last_mut()
            && at.saturating_sub(last.at) <= 20
        {
            last.ssid = ssid;
            last.lan = lan;
            let hour_at = last.at;
            self.flush_hour(hour_at);
            return;
        }
        self.samples.push(Sample {
            at,
            download_mbps: None,
            upload_mbps: None,
            ssid,
            lan,
        });
        self.prune(at);
        self.flush_hour(at);
    }

    pub fn push_event(&mut self, kind: &str, message: &str) {
        self.events.insert(
            0,
            NetEvent {
                at: now_secs().to_string(),
                kind: kind.into(),
                message: message.chars().take(180).collect(),
            },
        );
        self.events.truncate(200);
        if let Ok(json) = serde_json::to_string_pretty(&self.events) {
            let _ = fs::write(self.dir.join("events.json"), json);
        }
    }

    pub fn series(&self, hours: u32) -> HistorySeries {
        let hours = hours.clamp(1, 24 * 30);
        let start = now_secs().saturating_sub(u64::from(hours) * 3600);
        let mut points = Vec::new();
        let mut prev = None;
        for sample in self.samples.iter().filter(|s| s.at >= start) {
            if let Some(prev_at) = prev
                && sample.at.saturating_sub(prev_at) > GAP_SECS
            {
                points.push(HistoryPoint {
                    at: prev_at + 1,
                    download_mbps: None,
                    upload_mbps: None,
                    gap: true,
                });
            }
            points.push(HistoryPoint {
                at: sample.at,
                download_mbps: sample.download_mbps,
                upload_mbps: sample.upload_mbps,
                gap: false,
            });
            prev = Some(sample.at);
        }
        let bucket = (u64::from(hours) * 3600 / MAX_POINTS).max(1);
        let peak = |pick: fn(&HistoryPoint) -> Option<f64>| {
            points.iter().filter_map(pick).reduce(f64::max)
        };
        let thin_links = |rows: Vec<NamedHistory>| {
            rows.into_iter()
                .map(|r| NamedHistory {
                    points: thin(&r.points, bucket),
                    ..r
                })
                .collect::<Vec<_>>()
        };
        HistorySeries {
            hours,
            peak_download_mbps: peak(|p| p.download_mbps),
            peak_upload_mbps: peak(|p| p.upload_mbps),
            downloaded_bytes: total_bytes(&points, |p| p.download_mbps),
            uploaded_bytes: total_bytes(&points, |p| p.upload_mbps),
            note: if points.is_empty() {
                Some("Chưa có dữ liệu. Lịch sử chỉ được ghi khi app đang mở.".into())
            } else {
                None
            },
            points: thin(&points, bucket),
            ssid: thin_links(named_series(&self.samples, start, |s| &s.ssid)),
            lan: thin_links(named_series(&self.samples, start, |s| &s.lan)),
        }
    }

    fn prune(&mut self, now: u64) {
        let cut = now.saturating_sub(KEEP_SECS);
        self.samples.retain(|s| s.at >= cut);
        if let Ok(entries) = fs::read_dir(&self.dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                // Files are named by hour, so age is known without reading them.
                let stale = path
                    .file_stem()
                    .and_then(|n| n.to_str())
                    .and_then(|n| n.parse::<u64>().ok())
                    .is_some_and(|hour| (hour + 1) * 3600 <= cut);
                if stale {
                    let _ = fs::remove_file(path);
                }
            }
        }
    }

    fn flush_hour(&self, at: u64) {
        let hour = at / 3600;
        let rows: Vec<_> = self
            .samples
            .iter()
            .filter(|s| s.at / 3600 == hour)
            .cloned()
            .collect();
        if let Ok(json) = serde_json::to_string(&rows) {
            let _ = fs::write(self.dir.join(format!("{hour}.json")), json);
        }
    }
}

/// Averages samples that share a time bucket. Gap markers are kept.
fn thin(points: &[HistoryPoint], bucket: u64) -> Vec<HistoryPoint> {
    let mean = |rows: &[HistoryPoint], pick: fn(&HistoryPoint) -> Option<f64>| {
        let v: Vec<f64> = rows.iter().filter_map(pick).collect();
        (!v.is_empty()).then(|| v.iter().sum::<f64>() / v.len() as f64)
    };
    points
        .chunk_by(|a, b| !a.gap && !b.gap && a.at / bucket == b.at / bucket)
        .map(|rows| HistoryPoint {
            at: rows[rows.len() - 1].at,
            download_mbps: mean(rows, |p| p.download_mbps),
            upload_mbps: mean(rows, |p| p.upload_mbps),
            gap: rows[0].gap,
        })
        .collect()
}

/// Each rate covers the time since the previous sample. Time across a gap is not counted.
fn total_bytes(points: &[HistoryPoint], pick: fn(&HistoryPoint) -> Option<f64>) -> u64 {
    points
        .windows(2)
        .filter(|w| !w[0].gap && !w[1].gap)
        .filter_map(|w| pick(&w[1]).map(|r| r * (w[1].at - w[0].at) as f64 * 125_000.0))
        .sum::<f64>() as u64
}

fn named_series(
    samples: &[Sample],
    start: u64,
    pick: impl Fn(&Sample) -> &[LinkRate],
) -> Vec<NamedHistory> {
    let mut names = Vec::new();
    for sample in samples.iter().filter(|s| s.at >= start) {
        for row in pick(sample) {
            if !names.iter().any(|name| name == &row.name) {
                names.push(row.name.clone());
            }
        }
    }
    names
        .into_iter()
        .map(|name| {
            let mut points = Vec::new();
            let mut prev = None;
            for sample in samples.iter().filter(|s| s.at >= start) {
                let Some(row) = pick(sample).iter().find(|row| row.name == name) else {
                    continue;
                };
                if let Some(prev_at) = prev
                    && sample.at.saturating_sub(prev_at) > GAP_SECS
                {
                    points.push(HistoryPoint {
                        at: prev_at + 1,
                        download_mbps: None,
                        upload_mbps: None,
                        gap: true,
                    });
                }
                points.push(HistoryPoint {
                    at: sample.at,
                    download_mbps: row.download_mbps,
                    upload_mbps: row.upload_mbps,
                    gap: false,
                });
                prev = Some(sample.at);
            }
            NamedHistory { name, points }
        })
        .collect()
}

pub fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn mbps(prev: u64, next: u64, secs: f64) -> Option<f64> {
    if secs <= 0.0 || next < prev {
        return None;
    }
    Some(((next - prev) as f64 * 8.0) / secs / 1_000_000.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gap_is_marked_when_samples_are_far_apart() {
        let dir = std::env::temp_dir().join(format!("hnd-history-{}", now_secs()));
        let mut store = HistoryStore::load(&dir);
        let now = now_secs();
        store.push_sample(now - 400, Some(1.0), Some(0.2));
        store.push_sample(now, Some(2.0), Some(0.3));
        let series = store.series(24);
        assert!(series.points.iter().any(|p| p.gap));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn totals_skip_gaps_and_thinning_keeps_them() {
        let p = |at, rate: f64, gap: bool| HistoryPoint {
            at,
            download_mbps: (!gap).then_some(rate),
            upload_mbps: None,
            gap,
        };
        let rows = [
            p(100, 8.0, false),
            p(110, 8.0, false),
            p(111, 0.0, true),
            p(500, 80.0, false),
            p(510, 16.0, false),
        ];
        // 8 Mbps for 10 s + 16 Mbps for 10 s = 30 MB.
        assert_eq!(total_bytes(&rows, |p| p.download_mbps), 30_000_000);
        let thinned = thin(&rows, 100);
        assert_eq!(thinned.len(), 3);
        assert!(thinned[1].gap);
        assert_eq!(thinned[2].download_mbps, Some(48.0));
    }

    #[test]
    fn skips_a_second_sample_inside_two_seconds() {
        let dir = std::env::temp_dir().join(format!("hnd-history-skip-{}", now_secs()));
        let mut store = HistoryStore::load(&dir);
        let now = now_secs();
        store.push_sample(now, Some(1.0), Some(0.2));
        store.push_sample(now + 1, Some(9.0), Some(9.0));
        assert_eq!(store.series(24).points.len(), 1);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn attaches_ssid_rates_to_the_latest_wan_sample() {
        let dir = std::env::temp_dir().join(format!("hnd-history-link-{}", now_secs()));
        let mut store = HistoryStore::load(&dir);
        let now = now_secs();
        store.push_sample(now, Some(1.0), Some(0.2));
        store.attach_links(
            now + 1,
            vec![("Home".into(), Some(3.0), Some(0.4))],
            vec![("LAN1".into(), Some(1.5), Some(0.1))],
        );
        let series = store.series(24);
        assert_eq!(series.ssid[0].name, "Home");
        assert_eq!(series.ssid[0].points[0].download_mbps, Some(3.0));
        assert_eq!(series.lan[0].name, "LAN1");
        let _ = fs::remove_dir_all(dir);
    }
}
