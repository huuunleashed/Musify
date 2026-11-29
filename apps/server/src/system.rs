//! The host the server runs on, for the admin Server tab: processor, memory,
//! disk, temperature where the host exposes one, and the last five minutes.
//!
//! A background task samples every ten seconds; a request reads the latest
//! sample rather than waiting for one. In a container, memory is the
//! container's limit and use, not the whole machine's.

use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use serde::Serialize;
use sysinfo::{
    Components, CpuRefreshKind, Disks, MemoryRefreshKind, ProcessesToUpdate, RefreshKind, System,
};

use crate::accounts::clock;

const SAMPLE_EVERY: Duration = Duration::from_secs(10);
const HISTORY_POINTS: usize = 30;
const LAG_PROBE: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, Copy, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Point {
    pub at: i64,
    pub cpu_percent: f64,
    pub ram_percent: f64,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DiskUse {
    pub mount: String,
    pub total_bytes: u64,
    pub used_bytes: u64,
    pub used_percent: f64,
}

#[derive(Debug, Clone, Default)]
struct Sample {
    cpu_model: String,
    cores: usize,
    cpu_percent: f64,
    memory_total: u64,
    memory_used: u64,
    rss: u64,
    temperature: Option<f64>,
}

struct State {
    latest: Sample,
    history: VecDeque<Point>,
    lag_ms: f64,
}

#[derive(Clone)]
pub struct Monitor {
    state: Arc<Mutex<State>>,
    started: Instant,
    disk_paths: Vec<PathBuf>,
}

fn round1(value: f64) -> f64 {
    (value * 10.0).round() / 10.0
}

pub fn percent(part: u64, whole: u64) -> f64 {
    if whole == 0 {
        0.0
    } else {
        round1(part as f64 / whole as f64 * 100.0)
    }
}

/// The reading that best stands for the machine: a processor package if the
/// host names one, otherwise the hottest sensor.
fn primary_temperature(readings: &[(String, f32)]) -> Option<f64> {
    let preferred = ["package", "tctl", "cpu", "core", "soc"];
    readings
        .iter()
        .find(|(label, _)| {
            let label = label.to_lowercase();
            preferred.iter().any(|word| label.contains(word))
        })
        .or_else(|| readings.iter().max_by(|a, b| a.1.total_cmp(&b.1)))
        .map(|(_, celsius)| round1(f64::from(*celsius)))
}

fn sample(system: &mut System, pid: Option<sysinfo::Pid>) -> Sample {
    system.refresh_cpu_usage();
    system.refresh_memory();
    let (memory_total, memory_used) = match system.cgroup_limits() {
        Some(limits) if limits.total_memory > 0 => (
            limits.total_memory,
            limits.total_memory.saturating_sub(limits.free_memory),
        ),
        _ => (system.total_memory(), system.used_memory()),
    };
    let rss = pid
        .and_then(|pid| {
            system.refresh_processes(ProcessesToUpdate::Some(&[pid]), true);
            system.process(pid).map(sysinfo::Process::memory)
        })
        .unwrap_or(0);
    let readings: Vec<(String, f32)> = Components::new_with_refreshed_list()
        .map(|components| {
            components
                .iter()
                .filter_map(|c| c.temperature().map(|t| (c.label().to_owned(), t)))
                .filter(|(_, t)| t.is_finite() && *t > 0.0)
                .collect()
        })
        .unwrap_or_default();
    Sample {
        cpu_model: system
            .cpus()
            .first()
            .map(|cpu| cpu.brand().trim().to_owned())
            .unwrap_or_default(),
        cores: system.cpus().len(),
        cpu_percent: round1(f64::from(system.global_cpu_usage())),
        memory_total,
        memory_used,
        rss,
        temperature: primary_temperature(&readings),
    }
}

/// The disk holding each path, once each.
fn disks_for(paths: &[PathBuf]) -> Vec<DiskUse> {
    let Ok(disks) = Disks::new_with_refreshed_list() else {
        return Vec::new();
    };
    let mut found: Vec<DiskUse> = Vec::new();
    for path in paths {
        let path = std::fs::canonicalize(path).unwrap_or_else(|_| path.clone());
        let best = disks
            .iter()
            .filter(|disk| holds(disk.mount_point(), &path))
            .max_by_key(|disk| disk.mount_point().as_os_str().len());
        if let Some(disk) = best {
            let mount = disk.mount_point().display().to_string();
            if found.iter().any(|known| known.mount == mount) {
                continue;
            }
            let total = disk.total_space();
            let used = total.saturating_sub(disk.available_space());
            found.push(DiskUse {
                mount,
                total_bytes: total,
                used_bytes: used,
                used_percent: percent(used, total),
            });
        }
    }
    found
}

/// Whether `path` is on the disk mounted at `mount`. Windows paths from
/// `canonicalize` carry a `\\?\` prefix the mount points do not.
fn holds(mount: &Path, path: &Path) -> bool {
    let plain = |p: &Path| {
        p.display()
            .to_string()
            .trim_start_matches(r"\\?\")
            .to_lowercase()
    };
    plain(path).starts_with(&plain(mount))
}

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Healthy,
    Warning,
    Critical,
}

/// How the host is doing and why, by the thresholds Express used.
pub fn assess(
    cpu_percent: f64,
    ram_percent: f64,
    disk_percent: Option<f64>,
    temperature: Option<f64>,
) -> (Level, Vec<String>) {
    let mut level = Level::Healthy;
    let mut warnings = Vec::new();
    let mut raise = |to: Level, warning: String| {
        if to == Level::Critical || level == Level::Healthy {
            level = to;
        }
        warnings.push(warning);
    };
    if cpu_percent >= 90.0 {
        raise(
            Level::Critical,
            format!("CPU đang tải cao ({cpu_percent}%)"),
        );
    } else if cpu_percent >= 75.0 {
        raise(
            Level::Warning,
            format!("CPU đang tăng cao ({cpu_percent}%)"),
        );
    }
    if ram_percent >= 92.0 {
        raise(Level::Critical, format!("RAM sắp đầy ({ram_percent}%)"));
    } else if ram_percent >= 82.0 {
        raise(
            Level::Warning,
            format!("RAM đang dùng cao ({ram_percent}%)"),
        );
    }
    if let Some(disk) = disk_percent {
        if disk >= 92.0 {
            raise(Level::Critical, format!("Ổ cứng sắp đầy ({disk}%)"));
        } else if disk >= 85.0 {
            raise(
                Level::Warning,
                format!("Ổ cứng còn ít dung lượng trống ({disk}%)"),
            );
        }
    }
    if let Some(celsius) = temperature {
        if celsius >= 85.0 {
            raise(
                Level::Critical,
                format!("Nhiệt độ thiết bị cao ({celsius}°C)"),
            );
        } else if celsius >= 75.0 {
            raise(Level::Warning, format!("Nhiệt độ đang ấm ({celsius}°C)"));
        }
    }
    (level, warnings)
}

impl Monitor {
    /// Starts sampling. `disk_paths` are the folders whose disks are reported.
    pub fn start(disk_paths: Vec<PathBuf>) -> Self {
        let monitor = Self {
            state: Arc::new(Mutex::new(State {
                latest: Sample::default(),
                history: VecDeque::with_capacity(HISTORY_POINTS),
                lag_ms: 0.0,
            })),
            started: Instant::now(),
            disk_paths,
        };

        let state = monitor.state.clone();
        tokio::task::spawn_blocking(move || {
            let refreshes = RefreshKind::nothing()
                .with_cpu(CpuRefreshKind::everything())
                .with_memory(MemoryRefreshKind::everything());
            let Ok(mut system) = System::new_with_specifics(refreshes) else {
                tracing::warn!("host figures are unavailable on this system");
                return;
            };
            let pid = sysinfo::get_current_pid().ok();
            // Processor use is a difference between two readings.
            std::thread::sleep(
                sysinfo::MINIMUM_CPU_UPDATE_INTERVAL.max(Duration::from_millis(500)),
            );
            loop {
                let reading = sample(&mut system, pid);
                {
                    let mut state = state.lock().unwrap_or_else(|p| p.into_inner());
                    if state.history.len() == HISTORY_POINTS {
                        state.history.pop_front();
                    }
                    state.history.push_back(Point {
                        at: clock::now_ms(),
                        cpu_percent: reading.cpu_percent,
                        ram_percent: percent(reading.memory_used, reading.memory_total),
                    });
                    state.latest = reading;
                }
                // Stops with the process; nothing else waits on this thread.
                std::thread::sleep(SAMPLE_EVERY);
            }
        });

        // How late the runtime wakes a timer: a busy or starved server shows here.
        let state = monitor.state.clone();
        tokio::spawn(async move {
            loop {
                let asked = Instant::now();
                tokio::time::sleep(LAG_PROBE).await;
                let late = asked.elapsed().saturating_sub(LAG_PROBE);
                state.lock().unwrap_or_else(|p| p.into_inner()).lag_ms =
                    round1(late.as_secs_f64() * 1000.0);
            }
        });
        monitor
    }

    /// The Server tab's figures. `rooms` comes from the rooms server, if it answered.
    pub fn report(&self, rooms: Option<serde_json::Value>) -> serde_json::Value {
        let (latest, history, lag_ms) = {
            let state = self.state.lock().unwrap_or_else(|p| p.into_inner());
            (
                state.latest.clone(),
                state.history.iter().copied().collect::<Vec<_>>(),
                state.lag_ms,
            )
        };
        let disks = disks_for(&self.disk_paths);
        let ram_percent = percent(latest.memory_used, latest.memory_total);
        let (status, warnings) = assess(
            latest.cpu_percent,
            ram_percent,
            disks.first().map(|disk| disk.used_percent),
            latest.temperature,
        );
        serde_json::json!({
            "ok": true,
            "collectedAt": clock::iso(clock::now_ms()),
            "status": status,
            "warnings": warnings,
            "host": {
                "platform": std::env::consts::OS,
                "arch": std::env::consts::ARCH,
                "release": System::long_os_version().unwrap_or_default(),
                "runtime": concat!("musify-server ", env!("CARGO_PKG_VERSION")),
                "uptimeSec": System::uptime().unwrap_or(0),
            },
            "cpu": {
                "model": latest.cpu_model,
                "cores": latest.cores,
                "usagePercent": latest.cpu_percent,
            },
            "memory": {
                "totalBytes": latest.memory_total,
                "usedBytes": latest.memory_used,
                "usedPercent": ram_percent,
            },
            "disks": disks,
            "thermals": {
                "available": latest.temperature.is_some(),
                "primaryTempC": latest.temperature,
            },
            "process": {
                "uptimeSec": self.started.elapsed().as_secs(),
                "rssBytes": latest.rss,
                "schedulerLagMs": lag_ms,
            },
            "history": history,
            "services": { "rooms": rooms },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_worst_reading_sets_the_level() {
        assert_eq!(
            assess(10.0, 10.0, Some(10.0), None),
            (Level::Healthy, vec![])
        );
        let (level, warnings) = assess(80.0, 95.0, None, None);
        assert_eq!(level, Level::Critical);
        assert_eq!(warnings.len(), 2);
        // A later warning does not soften an earlier critical reading.
        let (level, _) = assess(95.0, 85.0, Some(86.0), Some(76.0));
        assert_eq!(level, Level::Critical);
        assert_eq!(assess(76.0, 10.0, None, None).0, Level::Warning);
    }

    #[test]
    fn package_sensors_win_over_hotter_ones() {
        let readings = vec![
            ("nvme Composite".to_owned(), 70.0),
            ("CPU Package".to_owned(), 55.5),
        ];
        assert_eq!(primary_temperature(&readings), Some(55.5));
        assert_eq!(
            primary_temperature(&[("acpitz".to_owned(), 40.0), ("nvme".to_owned(), 61.0)]),
            Some(61.0)
        );
        assert_eq!(primary_temperature(&[]), None);
    }

    #[test]
    fn percentages_are_rounded_and_safe_on_zero() {
        assert!((percent(1, 3) - 33.3).abs() < 1e-9);
        assert!(percent(5, 0).abs() < f64::EPSILON);
    }

    #[test]
    fn windows_paths_match_their_drive() {
        assert!(holds(Path::new("E:\\"), Path::new(r"\\?\E:\IT\Aurora")));
        assert!(!holds(Path::new("C:\\"), Path::new(r"\\?\E:\IT")));
        assert!(holds(Path::new("/"), Path::new("/data/musify.db")));
    }
}
