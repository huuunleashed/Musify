//! Musify for Windows: a native music client on Rune, drawn on the GPU with real Liquid Glass,
//! with no browser engine inside. It talks to the same Rust server as the web app.

// A release build is a windowed app with no console behind it.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod api;
mod app;
mod art;
mod aurora;
mod browse;
mod catalog;
mod config;
mod glass;
mod library;
mod lyrics;
mod now_playing;
mod player;
mod session;
mod sleep;
mod stream;
mod sync;
mod theme;
mod ui;
mod views;

use rune::{App, AppSpec};

fn main() {
    let spec = AppSpec {
        min_size: Some((920.0, 620.0)),
        setup: Some(app::setup),
        poll: Some(app::poll),
        on_key: Some(views::on_key),
        ..AppSpec::new("Musify", (1280.0, 820.0), app::State::default, views::view)
    };
    // The app draws its own titlebar: the nav capsule sits in it, over the aurora, and Rune
    // keeps the caption buttons, resize edges and Aero Snap.
    let app = App::new(spec)
        .app_id("Musify.Desktop")
        .color_scheme(rune::ColorScheme::Dark)
        .titlebar(rune::Titlebar::new(views::TITLEBAR))
        .compositor(glass::Glass::default());
    let handle = app.handle();
    app.on_ready(move |_| {
        handle.update(|s, tx| {
            tx.instant();
            app::start(s);
        });
    })
    .run();
}
