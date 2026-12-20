//! Musify for Windows: a native music client on Rune, drawn on the GPU with real Liquid Glass,
//! with no browser engine inside. It talks to the same Rust server as the web app.

// A release build is a windowed app with no console behind it.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod account;
mod admin;
mod api;
mod app;
mod appearance;
mod art;
mod audio;
mod aurora;
mod backdrop;
mod browse;
mod catalog;
mod conclude;
mod config;
mod diary;
mod downloads;
mod equalizer;
mod glass;
mod importing;
mod library;
mod lyrics;
mod notices;
mod now_playing;
mod os;
mod player;
mod relax;
mod rooms;
mod session;
mod settings;
mod sleep;
mod stream;
mod sync;
mod theme;
mod toast;
mod ui;
mod update;
mod views;

use rune::{App, AppSpec};

/// Rune's headless tooling flags: a scripted render is not a launch, so it must work even
/// while the app itself is running (single-instance would otherwise swallow it).
fn tooling_run() -> bool {
    std::env::args().any(|a| {
        matches!(
            a.as_str(),
            "--snap" | "--tree" | "--script" | "--window-script" | "--realtime"
        )
    })
}

fn main() {
    // One instance only: a second launch brings this window forward and exits (Rune hands
    // the launch to the running process, whose default reopen brings the window up).
    if !tooling_run() && !rune::single_instance("Musify.Desktop") {
        return;
    }
    diary::start();
    // The window, taskbar and Alt+Tab icon come from the exe's own icon resource
    // (assets/musify.ico, embedded by build.rs), so nothing is decoded at launch.
    #[cfg(windows)]
    rune::set_app_icon_resource(1);
    let spec = AppSpec {
        min_size: Some((920.0, 620.0)),
        setup: Some(app::setup),
        poll: Some(app::poll),
        on_key: Some(views::on_key),
        // The web's fonts in place of Rune's Inter (`theme::FONTS`).
        fonts: theme::FONTS,
        families: theme::FAMILIES,
        ..AppSpec::new("Musify", (1280.0, 820.0), app::State::default, views::view)
    };
    // The app draws its own titlebar: the nav capsule sits in it, over the aurora, and Rune
    // keeps the caption buttons, resize edges and Aero Snap.
    let app = App::new(spec)
        // Smaller wgpu allocator blocks than Rune's 4-8 MiB default: measured ~8 MiB less
        // private memory at rest (see README, "Size and memory"), same picture. No frames
        // are drawn at rest, so the extra allocations under load cost nothing measurable.
        .gpu_memory_policy(rune::GpuMemoryPolicy::Manual {
            block_size: (256 * 1024)..(1024 * 1024),
        })
        .app_id("Musify.Desktop")
        .color_scheme(rune::ColorScheme::Dark)
        .titlebar(rune::Titlebar::new(views::TITLEBAR))
        .on_focus(app::window_focus)
        .on_quit(update::on_quit)
        .compositor(glass::Glass::default());
    let handle = app.handle();
    let smtc_handle = handle.clone();
    app.on_ready(move |_| {
        handle.update(|s, tx| {
            tx.instant();
            app::start(s);
        });
    })
    .on_window(move |window| {
        // The media overlay binds to the main window for the window's whole life.
        let hwnd = window.with_raw_handle(|h| match h.as_raw() {
            rune::raw_window_handle::RawWindowHandle::Win32(w) => w.hwnd.get(),
            _ => 0,
        });
        if let Ok(hwnd) = hwnd
            && hwnd != 0
        {
            crate::os::smtc::attach(hwnd, smtc_handle.clone());
            if cfg!(debug_assertions) {
                eprintln!(
                    "musify: system media controls attached: {}",
                    crate::os::smtc::is_attached()
                );
            }
        }
    })
    .run();
}
