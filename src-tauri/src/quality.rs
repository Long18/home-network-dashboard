//! A ping a minute to three places, to tell where a bad connection starts: inside the house,
//! on the line to the provider, or further out.

use crate::history::now_secs;
use crate::{AppState, Backend};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::LazyLock;

const OUTSIDE: &str = "1.1.1.1";
const TRIES: u32 = 5;
const DAY: u64 = 86_400;
const KEEP_DAYS: u64 = 30;
const MAX_POINTS: u64 = 360;
/// The provider's first router rarely changes, so it is looked up this seldom.
const LOOKUP_SECS: u64 = 1800;
/// One lost ping in five.
const BAD_LOSS: f64 = 20.0;
/// A sleepy laptop on Wi-Fi can average close to 100 ms without anything being wrong.
const SLOW_HOME_MS: f64 = 150.0;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Ping {
    pub ms: Option<f64>,
    pub jitter: Option<f64>,
    /// 0 to 100
    pub loss: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Probe {
    pub at: u64,
    pub home: Ping,
    /// Missing when the provider's router does not answer.
    pub line: Option<Ping>,
    pub outside: Ping,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Place {
    Home,
    Line,
    Outside,
}

impl Probe {
    /// Where it went wrong, or `None` for a good minute.
    fn trouble(&self) -> Option<Place> {
        if self.home.loss >= BAD_LOSS || self.home.ms.is_some_and(|ms| ms > SLOW_HOME_MS) {
            return Some(Place::Home);
        }
        if self.outside.loss < BAD_LOSS {
            return None;
        }
        // A provider may ignore pings to its own router, so that alone is not trouble.
        match self.line {
            Some(line) if line.loss >= BAD_LOSS => Some(Place::Line),
            _ => Some(Place::Outside),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Trouble {
    pub at: u64,
    pub place: Place,
    pub loss: f64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub points: Vec<Probe>,
    pub home: Option<Ping>,
    pub line: Option<Ping>,
    pub outside: Option<Ping>,
    pub minutes: usize,
    pub troubles: Vec<Trouble>,
    /// The usual place of trouble, when there was enough of it to matter.
    pub verdict: Option<Place>,
}

pub struct QualityStore {
    dir: PathBuf,
    probes: Vec<Probe>,
    provider: Option<String>,
    looked_up: u64,
}

impl QualityStore {
    pub fn load(config_dir: &Path) -> Self {
        let dir = config_dir.join("quality");
        let _ = fs::create_dir_all(&dir);
        let oldest = (now_secs() / DAY).saturating_sub(KEEP_DAYS);
        let mut probes: Vec<Probe> = Vec::new();
        for entry in fs::read_dir(&dir).into_iter().flatten().flatten() {
            let path = entry.path();
            let Some(day) = path
                .file_stem()
                .and_then(|s| s.to_str())
                .and_then(|s| s.parse::<u64>().ok())
            else {
                continue;
            };
            if day < oldest {
                let _ = fs::remove_file(path);
            } else if let Ok(text) = fs::read_to_string(path) {
                probes.extend(text.lines().filter_map(|l| serde_json::from_str(l).ok()));
            }
        }
        probes.sort_by_key(|p| p.at);
        Self {
            dir,
            probes,
            provider: None,
            looked_up: 0,
        }
    }

    fn push(&mut self, probe: Probe) {
        if let Ok(line) = serde_json::to_string(&probe)
            && let Ok(mut file) = fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(self.dir.join(format!("{}.jsonl", probe.at / DAY)))
        {
            let _ = writeln!(file, "{line}");
        }
        let oldest = probe.at.saturating_sub(KEEP_DAYS * DAY);
        self.probes.retain(|p| p.at >= oldest);
        self.probes.push(probe);
    }

    pub fn report(&self, hours: u32) -> Report {
        let hours = u64::from(hours.clamp(1, 24 * 30));
        let start = now_secs().saturating_sub(hours * 3600);
        report(
            &self.probes[self.probes.partition_point(|p| p.at < start)..],
            (hours * 3600 / MAX_POINTS).max(60),
        )
    }
}

fn mean(values: impl Iterator<Item = f64>) -> Option<f64> {
    let (sum, n) = values.fold((0.0, 0u32), |(s, n), v| (s + v, n + 1));
    (n > 0).then(|| (sum / f64::from(n) * 10.0).round() / 10.0)
}

fn average(pings: &[Ping]) -> Option<Ping> {
    Some(Ping {
        loss: mean(pings.iter().map(|p| p.loss))?,
        ms: mean(pings.iter().filter_map(|p| p.ms)),
        jitter: mean(pings.iter().filter_map(|p| p.jitter)),
    })
}

fn report(probes: &[Probe], bucket: u64) -> Report {
    let pick = |rows: &[Probe]| {
        (
            average(&rows.iter().map(|p| p.home).collect::<Vec<_>>()),
            average(&rows.iter().filter_map(|p| p.line).collect::<Vec<_>>()),
            average(&rows.iter().map(|p| p.outside).collect::<Vec<_>>()),
        )
    };
    let points = probes
        .chunk_by(|a, b| a.at / bucket == b.at / bucket)
        .filter_map(|rows| {
            let (home, line, outside) = pick(rows);
            Some(Probe {
                at: rows.first()?.at,
                home: home?,
                line,
                outside: outside?,
            })
        })
        .collect();
    let mut troubles: Vec<Trouble> = probes
        .iter()
        .filter_map(|p| {
            p.trouble().map(|place| Trouble {
                at: p.at,
                place,
                loss: if place == Place::Home {
                    p.home.loss
                } else {
                    p.outside.loss
                },
            })
        })
        .collect();
    // A lost packet now and then is normal. Two minutes in a hundred is not.
    let verdict = [Place::Home, Place::Line, Place::Outside]
        .into_iter()
        .map(|place| (troubles.iter().filter(|t| t.place == place).count(), place))
        .max_by_key(|(n, _)| *n)
        .filter(|_| troubles.len() >= 2 && troubles.len() * 50 >= probes.len())
        .map(|(_, place)| place);
    troubles.reverse();
    troubles.truncate(50);
    let (home, line, outside) = pick(probes);
    Report {
        points,
        home,
        line,
        outside,
        minutes: probes.len(),
        troubles,
        verdict,
    }
}

fn ping(args: &[&str]) -> String {
    let mut cmd = Command::new("ping");
    cmd.args(args);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    cmd.output()
        .map(|out| String::from_utf8_lossy(&out.stdout).into_owned())
        .unwrap_or_default()
}

fn measure(target: &str) -> Ping {
    let n = TRIES.to_string();
    let text = if cfg!(target_os = "windows") {
        ping(&["-n", &n, "-w", "1000", target])
    } else if cfg!(target_os = "macos") {
        ping(&["-c", &n, "-i", "0.3", "-W", "1000", target])
    } else {
        ping(&["-c", &n, "-i", "0.3", "-W", "1", target])
    };
    read_ping(&text, TRIES)
}

/// Windows translates its ping, but every real reply in every language carries `TTL=` and a time in ms.
fn read_ping(text: &str, tries: u32) -> Ping {
    static TIME: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"[=<]\s*(\d+(?:[.,]\d+)?)\s*ms").expect("static regex"));
    let times: Vec<f64> = text
        .lines()
        .filter(|l| l.to_ascii_lowercase().contains("ttl="))
        .filter_map(|l| TIME.captures(l)?[1].replace(',', ".").parse().ok())
        .collect();
    let got = (times.len() as u32).min(tries);
    Ping {
        ms: mean(times.iter().copied()),
        jitter: mean(times.windows(2).map(|w| (w[1] - w[0]).abs())),
        loss: f64::from(tries - got) / f64::from(tries) * 100.0,
    }
}

/// The first router outside the house answers that a packet with a short life has died there.
fn find_provider() -> Option<String> {
    (2..=4).find_map(|hops: u32| {
        let hops = hops.to_string();
        let text = if cfg!(target_os = "windows") {
            ping(&["-n", "1", "-w", "1000", "-i", &hops, OUTSIDE])
        } else if cfg!(target_os = "macos") {
            ping(&["-c", "1", "-W", "1000", "-m", &hops, OUTSIDE])
        } else {
            ping(&["-c", "1", "-W", "1", "-t", &hops, OUTSIDE])
        };
        first_outside(&text)
    })
}

fn first_outside(text: &str) -> Option<String> {
    static IP: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\d{1,3}(?:\.\d{1,3}){3}").expect("static regex"));
    IP.find_iter(text)
        .map(|m| m.as_str())
        .filter(|ip| *ip != OUTSIDE)
        .find(|ip| {
            ip.parse::<Ipv4Addr>()
                .is_ok_and(|a| !a.is_private() && !a.is_loopback() && !a.is_unspecified())
        })
        .map(Into::into)
}

pub async fn probe_once(state: &AppState) {
    let router = {
        let inner = state.inner.lock().await;
        if !inner.store.measure_quality || matches!(inner.backend, Backend::Mock(_)) {
            return;
        }
        url::Url::parse(&inner.store.router_url)
            .ok()
            .and_then(|u| u.host_str().map(String::from))
    };
    let Some(router) = router else { return };
    let (known, looked_up) = {
        let q = state.quality.lock().await;
        (q.provider.clone(), q.looked_up)
    };
    let stale = now_secs().saturating_sub(looked_up) > LOOKUP_SECS;
    let result = tauri::async_runtime::spawn_blocking(move || {
        let provider = if stale {
            find_provider().or(known)
        } else {
            known
        };
        let probe = std::thread::scope(|s| {
            let home = s.spawn(|| measure(&router));
            let line = provider.as_ref().map(|ip| s.spawn(move || measure(ip)));
            let outside = measure(OUTSIDE);
            Some(Probe {
                at: now_secs(),
                home: home.join().ok()?,
                line: line.and_then(|l| l.join().ok()),
                outside,
            })
        });
        (provider, probe)
    })
    .await;
    let Ok((provider, Some(probe))) = result else {
        return;
    };
    state.watch.lock().await.reached =
        (probe.home.loss < 100.0).then_some((probe.at, probe.outside.loss < 100.0));
    let mut store = state.quality.lock().await;
    store.provider = provider;
    if stale {
        store.looked_up = now_secs();
    }
    store.push(probe);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(loss: f64) -> Ping {
        Ping {
            ms: (loss < 100.0).then_some(5.0),
            jitter: None,
            loss,
        }
    }
    fn probe(at: u64, home: f64, line: Option<f64>, outside: f64) -> Probe {
        Probe {
            at,
            home: p(home),
            line: line.map(p),
            outside: p(outside),
        }
    }

    #[test]
    fn reads_ping_from_each_system() {
        let mac = "PING 1.1.1.1 (1.1.1.1): 56 data bytes\n64 bytes from 1.1.1.1: icmp_seq=0 ttl=57 time=6.0 ms\nRequest timeout for icmp_seq 1\n64 bytes from 1.1.1.1: icmp_seq=2 ttl=57 time=8.0 ms\n\n--- 1.1.1.1 ping statistics ---\nround-trip min/avg/max/stddev = 6.0/7.0/8.0/1.0 ms\n";
        assert_eq!(
            read_ping(mac, 5),
            Ping {
                ms: Some(7.0),
                jitter: Some(2.0),
                loss: 60.0
            }
        );
        let windows = "Antwort von 1.1.1.1: Bytes=32 Zeit=12ms TTL=57\r\nReply from 192.168.1.1: bytes=32 time<1ms TTL=64\r\nReply from 192.168.1.5: Destination host unreachable.\r\n";
        let w = read_ping(windows, 3);
        assert_eq!(w.ms, Some(6.5));
        assert!((w.loss - 33.3).abs() < 0.1);
        assert_eq!(read_ping("", 5).loss, 100.0);
    }

    #[test]
    fn finds_the_first_router_outside_the_house() {
        let mac = "PING 1.1.1.1 (1.1.1.1): 56 data bytes\n36 bytes from 203.0.113.1: Time to live exceeded\n 4  5  00 5400 0000   0 0000  01  01 0000 192.168.1.5  1.1.1.1\n";
        assert_eq!(first_outside(mac).as_deref(), Some("203.0.113.1"));
        assert_eq!(
            first_outside("Reply from 192.168.1.1: TTL expired in transit."),
            None
        );
        // Carrier NAT already belongs to the provider.
        assert_eq!(
            first_outside("36 bytes from 100.64.0.1: Time to live exceeded").as_deref(),
            Some("100.64.0.1")
        );
    }

    #[test]
    fn blames_the_nearest_broken_place() {
        assert_eq!(
            probe(0, 40.0, Some(40.0), 40.0).trouble(),
            Some(Place::Home)
        );
        assert_eq!(probe(0, 0.0, Some(60.0), 60.0).trouble(), Some(Place::Line));
        assert_eq!(
            probe(0, 0.0, Some(0.0), 60.0).trouble(),
            Some(Place::Outside)
        );
        assert_eq!(probe(0, 0.0, None, 60.0).trouble(), Some(Place::Outside));
        // The provider's router ignoring pings is not trouble while the internet works.
        assert_eq!(probe(0, 0.0, Some(100.0), 0.0).trouble(), None);
    }

    #[test]
    fn one_bad_minute_is_no_verdict() {
        let mut rows: Vec<Probe> = (0..100)
            .map(|i| probe(i * 60, 0.0, Some(0.0), 0.0))
            .collect();
        rows[10] = probe(600, 0.0, Some(60.0), 60.0);
        assert_eq!(report(&rows, 60).verdict, None);
        rows[11] = probe(660, 0.0, Some(60.0), 60.0);
        let r = report(&rows, 600);
        assert_eq!(r.verdict, Some(Place::Line));
        assert_eq!((r.minutes, r.points.len(), r.troubles.len()), (100, 10, 2));
        assert_eq!(r.troubles[0].at, 660);
        assert!(report(&[], 60).outside.is_none());
    }
}
