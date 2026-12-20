//! Track-level normalization. Only completed cache files are decoded, one at a
//! time, on a separate process. Playback never waits for a measurement.

use std::{
    collections::HashSet,
    path::Path,
    process::Stdio,
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use rusqlite::OptionalExtension;
use tokio::{process::Command, sync::Semaphore, time::timeout};

use super::cache::Handle;
use crate::{
    cache::TtlCache,
    db::{Db, DbError},
};

#[derive(Debug, Copy, Clone, PartialEq)]
struct Measurement {
    integrated: f64,
    true_peak: f64,
}

impl Measurement {
    fn gain(self) -> f64 {
        (-14.0 - self.integrated)
            .min(-1.0 - self.true_peak)
            .clamp(-24.0, 0.0)
    }

    fn parse(log: &str) -> Option<Self> {
        let (_, summary) = log.rsplit_once("Summary:")?;
        let read = |label| {
            summary.lines().find_map(|line| {
                let value = line
                    .trim()
                    .strip_prefix(label)?
                    .split_whitespace()
                    .next()?
                    .parse::<f64>()
                    .ok()?;
                value.is_finite().then_some(value)
            })
        };
        Some(Self {
            integrated: read("I:")?,
            true_peak: read("Peak:")?,
        })
    }
}

async fn measure(path: &Path) -> Option<Measurement> {
    let mut cmd = Command::new("ffmpeg");
    cmd.kill_on_drop(true)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .args([
            "-nostdin",
            "-hide_banner",
            "-nostats",
            "-loglevel",
            "info",
            "-xerror",
            "-threads",
            "1",
            "-filter_threads",
            "1",
            "-protocol_whitelist",
            "file",
            "-format_whitelist",
            "mov,matroska,webm",
            "-i",
        ])
        .arg(path)
        .args([
            "-map",
            "0:a:0",
            "-af",
            "ebur128=peak=true:framelog=verbose",
            "-f",
            "null",
            "-",
        ]);
    let output = timeout(Duration::from_secs(90), cmd.output())
        .await
        .ok()?
        .ok()?;
    if !output.status.success() {
        return None;
    }
    Measurement::parse(&String::from_utf8_lossy(&output.stderr))
}

pub struct Loudness {
    db: Db,
    pending: Mutex<HashSet<String>>,
    worker: Semaphore,
    // A seek may cause many identical Range requests, including when FFmpeg is unavailable.
    recent: TtlCache<String, ()>,
}

impl Loudness {
    pub fn new(db: Db) -> Self {
        Self {
            db,
            pending: Mutex::default(),
            worker: Semaphore::new(1),
            recent: TtlCache::new(Duration::from_secs(300), 4096),
        }
    }

    pub async fn gain(&self, id: &str) -> Option<f64> {
        let id = id.to_owned();
        self.db
            .run(move |db| {
                Ok(db
                    .query_row(
                        "SELECT integrated, true_peak FROM track_loudness WHERE video_id=?1",
                        [id],
                        |row| {
                            Ok(Measurement {
                                integrated: row.get(0)?,
                                true_peak: row.get(1)?,
                            })
                        },
                    )
                    .optional()?)
            })
            .await
            .ok()
            .flatten()
            .map(Measurement::gain)
    }

    async fn save(&self, id: String, level: Measurement) -> Result<(), DbError> {
        self.db.run(move |db| {
            db.execute("INSERT OR IGNORE INTO track_loudness(video_id, integrated, true_peak) VALUES (?1,?2,?3)",
                (id, level.integrated, level.true_peak))?;
            Ok(())
        }).await
    }

    pub fn schedule(self: &Arc<Self>, id: &str, handle: &Handle) {
        let id = id.to_owned();
        let mut pending = self.pending.lock().unwrap_or_else(PoisonError::into_inner);
        if pending.len() >= 64 || self.recent.get(&id).is_some() || !pending.insert(id.clone()) {
            return;
        }
        let service = self.clone();
        let handle = handle.clone();
        tokio::spawn(async move {
            service.scan(&id, handle).await;
            service
                .pending
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .remove(&id);
        });
    }

    async fn scan(&self, id: &str, handle: Handle) {
        if self.gain(id).await.is_some() {
            self.recent.insert(id.to_owned(), ());
            return;
        }
        // A failed join is immediately retried with a different file. Do not
        // suppress that file just because the opening failed.
        let Ok(Some(path)) = timeout(Duration::from_secs(300), handle.complete_path()).await else {
            return;
        };
        let Ok(_permit) = self.worker.acquire().await else {
            return;
        };
        self.recent.insert(id.to_owned(), ());
        match measure(&path).await {
            Some(level) => {
                if let Err(error) = self.save(id.to_owned(), level).await {
                    tracing::warn!(id, %error, "could not save track loudness");
                }
            }
            None => tracing::warn!(
                id,
                "loudness unavailable; check FFmpeg and the cached audio"
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_only_the_final_summary_and_rejects_silence_or_missing_peaks() {
        assert_eq!(
            Measurement::parse("I: -5 LUFS\nSummary:\n I: -10.0 LUFS\n Peak: -1.2 dBFS\n"),
            Some(Measurement {
                integrated: -10.0,
                true_peak: -1.2
            })
        );
        for log in [
            "Summary:\n I: -9 LUFS",
            "Summary:\n I: -70 LUFS\n Peak: -inf dBFS",
            "I: -9\nPeak: 1",
        ] {
            assert_eq!(Measurement::parse(log), None);
        }
    }

    #[test]
    fn quiet_tracks_are_never_boosted_and_peaks_have_headroom() {
        let gain = |integrated, true_peak| {
            Measurement {
                integrated,
                true_peak,
            }
            .gain()
        };
        assert_eq!(gain(-19.0, -3.0), 0.0);
        assert_eq!(gain(-8.0, 0.0), -6.0);
        assert_eq!(gain(-14.0, 0.5), -1.5);
        assert_eq!(gain(20.0, 2.0), -24.0);
    }

    #[tokio::test]
    async fn a_measurement_is_shared_by_all_copies_of_the_track() {
        let db = Db::in_memory();
        let levels = Loudness::new(db.clone());
        assert_eq!(levels.gain("track").await, None);
        for integrated in [-8.0, -10.0] {
            levels
                .save(
                    "track".into(),
                    Measurement {
                        integrated,
                        true_peak: -1.0,
                    },
                )
                .await
                .unwrap();
        }
        assert_eq!(Loudness::new(db).gain("track").await, Some(-6.0));
    }
}
