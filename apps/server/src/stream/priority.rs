//! Who waits when yt-dlp is busy.
//!
//! A whole-file lookup takes about five seconds and only a few run at once. Two
//! kinds of listener ask for one: someone who pressed play and hears nothing
//! until it is found, and the player fetching the next track or a download
//! filling up in the background. The second kind can wait, so it may hold only
//! some of the slots and the rest are always free for the first. A track that
//! was being fetched ahead and is then played is moved up at once.

use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use tokio::sync::{AcquireError, Notify, Semaphore, SemaphorePermit};

/// Why a track is being fetched.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Need {
    /// A listener is waiting to hear it.
    Now,
    /// The next track in a queue, or a download: nobody is waiting yet.
    Ahead,
}

/// How urgent one download is. It only ever rises, from ahead to now.
#[derive(Debug, Default)]
pub struct Urgency {
    now: AtomicBool,
    rose: Notify,
}

impl Urgency {
    pub fn new(need: Need) -> Arc<Self> {
        Arc::new(Self {
            now: AtomicBool::new(need == Need::Now),
            rose: Notify::new(),
        })
    }

    pub fn is_now(&self) -> bool {
        self.now.load(Ordering::SeqCst)
    }

    /// A listener is now waiting for this track.
    pub fn raise(&self) {
        if !self.now.swap(true, Ordering::SeqCst) {
            self.rose.notify_waiters();
        }
    }

    /// Returns once the track is wanted now.
    async fn risen(&self) {
        loop {
            // Registered before the check, so a raise in between is not missed.
            let rose = self.rose.notified();
            if self.is_now() {
                return;
            }
            rose.await;
        }
    }
}

/// The yt-dlp slots, and the share of them work ahead may hold.
pub struct Slots {
    all: Semaphore,
    ahead: Semaphore,
    size: usize,
}

/// A held slot. The lookup it was taken for runs while this lives.
pub struct Slot<'a> {
    _slot: SemaphorePermit<'a>,
    _ahead: Option<SemaphorePermit<'a>>,
}

impl Slots {
    /// `size` slots, of which work ahead may hold half (at least one).
    pub fn new(size: usize) -> Self {
        let size = size.max(1);
        Self {
            all: Semaphore::new(size),
            ahead: Semaphore::new((size / 2).max(1)),
            size,
        }
    }

    pub fn size(&self) -> usize {
        self.size
    }

    /// Waits for a slot. Work ahead first waits for its share, unless it is
    /// wanted now before that comes.
    pub async fn take(&self, urgency: &Urgency) -> Result<Slot<'_>, AcquireError> {
        let ahead = if urgency.is_now() {
            None
        } else {
            tokio::select! {
                permit = self.ahead.acquire() => Some(permit?),
                () = urgency.risen() => None,
            }
        };
        let slot = self.all.acquire().await?;
        Ok(Slot {
            _slot: slot,
            _ahead: ahead,
        })
    }
}

/// `YTDLP_CONCURRENCY`: how many yt-dlp processes may run at once. Each is a
/// Python interpreter of about 60 MB that spends most of its five seconds
/// waiting on YouTube.
pub fn concurrency(raw: Option<&str>) -> usize {
    raw.and_then(|raw| raw.trim().parse::<usize>().ok())
        .unwrap_or(DEFAULT_CONCURRENCY)
        .clamp(1, MAX_CONCURRENCY)
}

const DEFAULT_CONCURRENCY: usize = 4;
const MAX_CONCURRENCY: usize = 16;

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    /// Whether `take` gets a slot within a moment.
    async fn gets_one(slots: &Slots, urgency: &Urgency) -> bool {
        tokio::time::timeout(Duration::from_millis(50), slots.take(urgency))
            .await
            .is_ok()
    }

    #[tokio::test]
    async fn work_ahead_holds_at_most_half_the_slots() {
        let slots = Slots::new(4);
        let ahead = Urgency::new(Need::Ahead);
        let first = slots.take(&ahead).await.unwrap();
        let second = slots.take(&ahead).await.unwrap();
        assert!(!gets_one(&slots, &ahead).await);

        // The other half is still there for a listener who is waiting.
        let now = Urgency::new(Need::Now);
        let third = slots.take(&now).await.unwrap();
        let fourth = slots.take(&now).await.unwrap();
        assert!(!gets_one(&slots, &now).await);

        drop((third, fourth));
        drop(first);
        assert!(gets_one(&slots, &ahead).await);
        drop(second);
    }

    #[tokio::test]
    async fn a_track_played_while_it_waits_ahead_moves_up() {
        let slots = Arc::new(Slots::new(2));
        let held = Urgency::new(Need::Ahead);
        let _held = slots.take(&held).await.unwrap();

        let urgency = Urgency::new(Need::Ahead);
        let waiting = tokio::spawn({
            let (slots, urgency) = (slots.clone(), urgency.clone());
            async move { slots.take(&urgency).await.map(|_| ()) }
        });
        tokio::time::sleep(Duration::from_millis(30)).await;
        assert!(!waiting.is_finished(), "the share for work ahead is taken");

        urgency.raise();
        let done = tokio::time::timeout(Duration::from_millis(500), waiting).await;
        assert!(matches!(done, Ok(Ok(Ok(())))));
        assert!(urgency.is_now());
    }

    #[test]
    fn concurrency_has_a_default_and_bounds() {
        assert_eq!(concurrency(None), 4);
        assert_eq!(concurrency(Some(" 6 ")), 6);
        assert_eq!(concurrency(Some("0")), 1);
        assert_eq!(concurrency(Some("500")), 16);
        assert_eq!(concurrency(Some("many")), 4);
        assert_eq!(Slots::new(1).ahead.available_permits(), 1);
        assert_eq!(Slots::new(5).ahead.available_permits(), 2);
    }
}
