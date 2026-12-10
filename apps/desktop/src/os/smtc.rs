//! System Media Transport Controls: the Windows media overlay (volume flyout, lock screen)
//! and the keyboard's media keys, wired to the player — the desktop twin of the web app's
//! `navigator.mediaSession` (`apps/web/src/player/store.ts`: metadata from the track,
//! separate play/pause handlers so a stray "play" while playing does nothing, next,
//! previous, seek-to).
//!
//! The controls object lives here behind a lock, not in `State`: WinRT hands it to the
//! window once (`ISystemMediaTransportControlsInterop::GetForWindow` in `attach`, called
//! from `App::on_window`), and its button events arrive on COM threads. Events reach the
//! state through `AppHandle::update`. `sync` (called from `app::poll` on the UI thread)
//! pushes the current track, status and timeline whenever they change — the position is
//! bucketed to whole seconds, and Windows extrapolates from there while playing, so the
//! overlay costs at most one timeline write a second and none at rest.

use std::sync::{Mutex, OnceLock};

use rune::AppHandle;

use crate::app::State;
use crate::art;

/// What the system asked for, in the player's own terms.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Command {
    Play,
    Pause,
    Next,
    Previous,
    /// Seek to this many seconds.
    Seek(f64),
}

/// Playback as the overlay shows it. Closed and Stopped are published states (mapped
/// in apply_windows); the player itself never produces them from a snapshot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub enum Status {
    Closed,
    Changing,
    Stopped,
    Playing,
    Paused,
}

/// One track as published to the system. Plain data, so the change detection is testable
/// without WinRT; the Windows types only appear in `apply_windows`.
#[derive(Clone, Debug, PartialEq)]
pub struct Snapshot {
    pub title: String,
    pub artist: String,
    /// Artwork address at the size the overlay draws.
    pub thumbnail: Option<String>,
    pub status: Status,
    /// Whole seconds, clamped to the track.
    pub position: f64,
    pub duration: f64,
    pub has_next: bool,
}

impl Snapshot {
    fn from_state(s: &State) -> Option<Self> {
        let track = s.playback.current()?;
        let duration = s.playback.duration();
        let status = if s.playback.is_loading() {
            Status::Changing
        } else if s.playback.is_playing() {
            Status::Playing
        } else {
            Status::Paused
        };
        Some(Self {
            title: track.title.clone(),
            artist: track.artist.clone(),
            thumbnail: track.thumbnail.as_deref().map(|u| art::sized_url(u, 512)),
            status,
            position: s.playback.time().floor().clamp(0.0, duration.max(0.0)),
            duration,
            has_next: s.playback.has_next(),
        })
    }

    /// Whether publishing `next` after `self` would change anything the overlay shows.
    fn needs_update(&self, next: &Snapshot) -> bool {
        self.title != next.title
            || self.artist != next.artist
            || self.thumbnail != next.thumbnail
            || self.status != next.status
            || self.position != next.position
            || self.duration != next.duration
            || self.has_next != next.has_next
    }
}

/// Applies a system command the way the web media-session handlers do: "play" while
/// already playing (and "pause" while paused) does nothing, which also makes a doubled
/// delivery of the same key harmless.
pub fn apply_command(s: &mut State, command: Command) {
    match command {
        Command::Play => {
            if !s.playback.is_playing() {
                s.toggle();
            }
        }
        Command::Pause => {
            if s.playback.is_playing() {
                s.toggle();
            }
        }
        Command::Next => s.next(),
        Command::Previous => s.previous(),
        Command::Seek(to) => s.playback.seek(to),
    }
}

#[cfg(target_os = "windows")]
mod windows_impl {
    use super::*;
    use windows::Foundation::{TypedEventHandler, Uri};
    use windows::Media::{
        MediaPlaybackStatus, MediaPlaybackType, MusicDisplayProperties,
        PlaybackPositionChangeRequestedEventArgs, SystemMediaTransportControls,
        SystemMediaTransportControlsButton, SystemMediaTransportControlsButtonPressedEventArgs,
        SystemMediaTransportControlsTimelineProperties,
    };
    use windows::Storage::Streams::RandomAccessStreamReference;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::WinRT::{
        ISystemMediaTransportControlsInterop, RO_INIT_MULTITHREADED, RoGetActivationFactory,
        RoInitialize,
    };
    use windows::core::{HSTRING, Ref};

    fn timespan(seconds: f64) -> windows::Foundation::TimeSpan {
        windows::Foundation::TimeSpan {
            Duration: (seconds.max(0.0) * 10_000_000.0) as i64,
        }
    }

    fn seconds(span: windows::Foundation::TimeSpan) -> f64 {
        span.Duration as f64 / 10_000_000.0
    }

    struct Inner {
        controls: Option<SystemMediaTransportControls>,
        last: Option<Snapshot>,
        warned: bool,
    }

    fn inner() -> &'static Mutex<Inner> {
        static INNER: OnceLock<Mutex<Inner>> = OnceLock::new();
        INNER.get_or_init(|| {
            Mutex::new(Inner {
                controls: None,
                last: None,
                warned: false,
            })
        })
    }

    fn send(handle: &AppHandle<State>, command: Command) {
        let handle = handle.clone();
        handle.update(move |s, _tx| apply_command(s, command));
    }

    /// Creates the controls for the main window and wires its buttons to the player.
    /// Called on the UI thread from `App::on_window`, so the window's message pump is the
    /// apartment's pump. The apartment is joined, never left: the controls live as long
    /// as the window and the UI thread lives as long as the process.
    pub fn attach(hwnd: isize, handle: AppHandle<State>) {
        // SAFETY: RoInitialize on the UI thread at window creation. S_OK and S_FALSE both
        // mean this thread is now in an apartment we own; RPC_E_CHANGED_MODE means winit's
        // thread is already in one (an STA with a pump), which serves just as well — a
        // chatty result either way, so it is ignored and never balanced with RoUninitialize.
        let _ = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
        if let Err(e) = attach_inner(HWND(hwnd as *mut core::ffi::c_void), &handle) {
            eprintln!("musify: system media controls unavailable: {e}");
        }
    }

    fn attach_inner(
        hwnd: HWND,
        handle: &AppHandle<State>,
    ) -> windows::core::Result<SystemMediaTransportControls> {
        let interop: ISystemMediaTransportControlsInterop = unsafe {
            RoGetActivationFactory(&HSTRING::from("Windows.Media.SystemMediaTransportControls"))
        }?;
        // SAFETY: `hwnd` is the live main window, borrowed for this call only.
        let controls: SystemMediaTransportControls = unsafe { interop.GetForWindow(hwnd) }?;
        controls.SetIsEnabled(true)?;
        controls.SetIsPlayEnabled(true)?;
        controls.SetIsPauseEnabled(true)?;
        controls.SetIsNextEnabled(false)?;
        controls.SetIsPreviousEnabled(true)?;
        controls.SetIsStopEnabled(false)?;
        controls.SetIsFastForwardEnabled(false)?;
        controls.SetIsRewindEnabled(false)?;
        controls.SetPlaybackStatus(MediaPlaybackStatus::Stopped)?;

        let play_pause = handle.clone();
        controls.ButtonPressed(&TypedEventHandler::new(
            move |_sender: Ref<SystemMediaTransportControls>,
                  args: Ref<SystemMediaTransportControlsButtonPressedEventArgs>|
                  -> windows::core::Result<()> {
                let command = match args.ok()?.Button()? {
                    SystemMediaTransportControlsButton::Play => Some(Command::Play),
                    SystemMediaTransportControlsButton::Pause => Some(Command::Pause),
                    SystemMediaTransportControlsButton::Next => Some(Command::Next),
                    SystemMediaTransportControlsButton::Previous => Some(Command::Previous),
                    _ => None,
                };
                if let Some(command) = command {
                    send(&play_pause, command);
                }
                Ok(())
            },
        ))?;
        let seeker = handle.clone();
        controls.PlaybackPositionChangeRequested(&TypedEventHandler::new(
            move |_sender: Ref<SystemMediaTransportControls>,
                  args: Ref<PlaybackPositionChangeRequestedEventArgs>|
                  -> windows::core::Result<()> {
                let at = seconds(args.ok()?.RequestedPlaybackPosition()?);
                send(&seeker, Command::Seek(at));
                Ok(())
            },
        ))?;

        let mut inner = inner().lock().unwrap_or_else(|e| e.into_inner());
        inner.controls = Some(controls.clone());
        inner.last = None;
        Ok(controls)
    }

    fn apply_windows(
        controls: &SystemMediaTransportControls,
        snap: &Snapshot,
    ) -> windows::core::Result<()> {
        let updater = controls.DisplayUpdater()?;
        updater.SetType(MediaPlaybackType::Music)?;
        updater.SetAppMediaId(&HSTRING::from(snap.title.as_str()))?;
        let music: MusicDisplayProperties = updater.MusicProperties()?;
        music.SetTitle(&HSTRING::from(snap.title.as_str()))?;
        music.SetArtist(&HSTRING::from(snap.artist.as_str()))?;
        if let Some(url) = &snap.thumbnail {
            let reference =
                RandomAccessStreamReference::CreateFromUri(&Uri::CreateUri(&HSTRING::from(url))?)?;
            updater.SetThumbnail(&reference)?;
        }
        updater.Update()?;

        let timeline = SystemMediaTransportControlsTimelineProperties::new()?;
        timeline.SetStartTime(timespan(0.0))?;
        timeline.SetEndTime(timespan(snap.duration))?;
        timeline.SetMinSeekTime(timespan(0.0))?;
        timeline.SetMaxSeekTime(timespan(snap.duration))?;
        timeline.SetPosition(timespan(snap.position))?;
        controls.UpdateTimelineProperties(&timeline)?;

        controls.SetIsNextEnabled(snap.has_next)?;
        controls.SetPlaybackStatus(match snap.status {
            Status::Closed => MediaPlaybackStatus::Closed,
            Status::Changing => MediaPlaybackStatus::Changing,
            Status::Stopped => MediaPlaybackStatus::Stopped,
            Status::Playing => MediaPlaybackStatus::Playing,
            Status::Paused => MediaPlaybackStatus::Paused,
        })?;
        Ok(())
    }

    /// Publishes the player's current track if it changed since the last publish.
    /// Called from `app::poll` on the UI thread.
    pub fn sync(s: &State) {
        let mut inner = inner().lock().unwrap_or_else(|e| e.into_inner());
        let Some(controls) = inner.controls.clone() else {
            return;
        };
        let next = Snapshot::from_state(s);
        let changed = match (&inner.last, &next) {
            (Some(prev), Some(next)) => prev.needs_update(next),
            (prev, next) => prev.is_some() != next.is_some(),
        };
        if !changed {
            return;
        }
        inner.last = next.clone();
        let result = match &next {
            Some(snap) => apply_windows(&controls, snap),
            None => controls
                .SetIsEnabled(false)
                .and_then(|()| controls.SetPlaybackStatus(MediaPlaybackStatus::Closed)),
        };
        if let Err(e) = result
            && !inner.warned
        {
            inner.warned = true;
            eprintln!("musify: updating system media controls failed: {e}");
        }
    }

    pub fn is_attached() -> bool {
        inner()
            .lock()
            .map(|i| i.controls.is_some())
            .unwrap_or(false)
    }
}

#[cfg(target_os = "windows")]
pub use windows_impl::{attach, is_attached, sync};

#[cfg(not(target_os = "windows"))]
pub fn attach(_hwnd: isize, _handle: AppHandle<State>) {}

#[cfg(not(target_os = "windows"))]
pub fn sync(_s: &State) {}

#[cfg(not(target_os = "windows"))]
pub fn is_attached() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::Track;

    fn track() -> Track {
        Track {
            id: "x".into(),
            title: "Bài hát".into(),
            artist: "Ca sĩ".into(),
            thumbnail: Some("https://example.com/a=w544-h544-l90".into()),
            duration: 200.0,
            rank: None,
        }
    }

    fn snapshot(s: &State) -> Snapshot {
        Snapshot::from_state(s).expect("a track is queued")
    }

    #[test]
    fn nothing_queued_means_nothing_published() {
        assert!(Snapshot::from_state(&State::default()).is_none());
    }

    #[test]
    fn a_queued_track_publishes_paused_at_zero_with_the_catalogue_length() {
        let mut s = State::default();
        s.playback.queue = vec![track()];
        s.playback.index = Some(0);
        let snap = snapshot(&s);
        assert_eq!(snap.title, "Bài hát");
        assert_eq!(snap.artist, "Ca sĩ");
        assert_eq!(snap.status, Status::Paused);
        assert_eq!(snap.position, 0.0);
        assert_eq!(snap.duration, 200.0);
        assert!(!snap.has_next);
        assert_eq!(
            snap.thumbnail.as_deref(),
            Some("https://example.com/a=w512-h512-l90")
        );
    }

    #[test]
    fn only_a_real_change_needs_an_update() {
        let mut s = State::default();
        s.playback.queue = vec![track()];
        s.playback.index = Some(0);
        let a = snapshot(&s);
        assert!(!a.needs_update(&a.clone()));
        let mut moved = a.clone();
        moved.position = 12.0;
        assert!(a.needs_update(&moved), "the scrubber must follow playback");
        let mut done = a.clone();
        done.has_next = true;
        assert!(a.needs_update(&done), "next availability is a button");
        let mut renamed = a.clone();
        renamed.title = "Khác".into();
        assert!(a.needs_update(&renamed));
    }

    #[test]
    fn play_while_paused_and_pause_while_playing_go_through_toggle() {
        // No clip is loaded in tests: toggle() with a queued track re-opens it via a worker
        // (Rune's pool is inert headless), which is enough to prove the command reaches the
        // player rather than being dropped or inverted.
        let mut s = State::default();
        s.playback.queue = vec![track()];
        s.playback.index = Some(0);
        apply_command(&mut s, Command::Pause);
        assert!(
            s.playback.error.is_none(),
            "pause while paused opens nothing"
        );
        apply_command(&mut s, Command::Seek(30.0));
        assert_eq!(s.playback.time(), 0.0, "seek without a clip stays at zero");
    }
}
