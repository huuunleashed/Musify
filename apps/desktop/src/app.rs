//! The window's state, what changes it from outside (workers, the player, artwork), and the
//! actions views call. Views only read it; handlers change it between frames.

use std::time::Duration;

use rune::{Latest, TextEdit, Tx, Waker};

use crate::api::{Api, ApiError, AuthOptions, Chart, CollectionKind, SignedIn, Track, User};
use crate::art::{Art, Size};
use crate::aurora::Aurora;
use crate::browse::Browse;
use crate::catalog::{self, Catalog, SearchAt};
use crate::player::Playback;
use crate::theme::{RESTING_HUE, Theme, palette_from_rgba, resting_aurora, theme};
use crate::{config, session};

/// The pages that are built: the web app's nav destinations, and pages opened from them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Route {
    /// Trang chủ.
    Home,
    /// Tìm kiếm.
    Search,
    /// Xếp hạng.
    Charts,
    /// An artist, by channel id.
    Artist(String),
    /// An artist known only by the name a track credits: looked up, then replaced by `Artist`.
    ArtistNamed(String),
    /// A playlist or an album.
    Collection(CollectionKind, String),
    /// A mood or a genre.
    Genre(String),
    /// Thư viện, and a playlist open in it.
    Library,
    /// A mix Musify made from what the listener plays, by its id (`/mix/:id`).
    Mix(String),
    /// Tài khoản (`/account`).
    Account,
    /// Quản trị (`/admin/*`), for admins: one of its sections.
    Admin(crate::admin::Tab),
    /// Musify Conclude (`/conclude`): a period of listening as a story.
    Conclude(crate::conclude::At),
    /// Thông báo (`/notices`): the bell's list as a page.
    Notices,
}

/// A page left behind, to come back to, with what the search page was showing.
struct Visit {
    route: Route,
    search: Option<SearchAt>,
}

/// Pages kept to go back through.
const HISTORY: usize = 50;

/// Something fetched: not asked yet, on its way, here, or failed with a message to show.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Load<T> {
    #[default]
    Idle,
    Loading,
    Ready(T),
    Failed(String),
}

impl<T> Load<T> {
    pub fn ready(&self) -> Option<&T> {
        match self {
            Load::Ready(v) => Some(v),
            _ => None,
        }
    }
}

#[derive(Default)]
pub struct Account {
    pub user: Option<User>,
    pub cookie: Option<String>,
    pub options: AuthOptions,
    /// Still trading the saved cookie for a session at launch.
    pub restoring: bool,
    /// A session is saved on this device, and the server could not be asked whether it holds.
    pub offline: bool,
}

#[derive(Default)]
pub struct SignInForm {
    pub id: TextEdit,
    pub password: TextEdit,
    pub error: Option<String>,
    pub busy: bool,
}

/// The shape the aurora is drawn for; the view stretches it over the window as a cover does.
const AURORA_SHAPE: (f32, f32) = (1440.0, 900.0);

/// What launch found: the server's rules, a session if the saved cookie still works, and
/// whether a saved cookie could not be checked at all (the server out of reach).
type Restored = (Result<AuthOptions, ApiError>, Option<SignedIn>, bool);

pub struct State {
    pub theme: Theme,
    pub api: Api,
    pub art: Art,
    pub playback: Playback,
    pub route: Route,
    /// Search, artists, playlists, albums, genres (`catalog.rs`).
    pub catalog: Catalog,
    /// Pages to go back to, newest last.
    history: Vec<Visit>,
    pub chart: Load<Chart>,
    /// Home and charts pages: their loads and page state (see browse.rs).
    pub browse: Browse,
    pub account: Account,
    pub sign_in: Option<SignInForm>,
    /// The account popover under the nav capsule.
    pub account_menu: bool,
    pub aurora: Aurora,
    /// Whether the system asks for reduced motion, as the last view saw it (`Cx` knows it,
    /// `poll` does not): the aurora stays still then, as the web's does.
    pub motion_reduced: std::cell::Cell<bool>,
    /// Whether the window is the one in front (`window_focus`).
    pub window_active: bool,
    pub library: crate::library::Library,
    pub sync: crate::sync::Sync,
    pub now_playing: crate::now_playing::NowPlaying,
    /// Tài khoản: its forms, the account's parts, its toasts (`account.rs`).
    pub account_page: crate::account::AccountPage,
    /// Quản trị: what the admin page has fetched and typed (`admin.rs`).
    pub admin: crate::admin::Admin,
    /// Musify Conclude: its story, the card in front, the poster (`conclude.rs`).
    pub conclude: crate::conclude::Conclude,
    /// Thông báo: the unread notices and the maintenance banner (`notices.rs`).
    pub notices: crate::notices::Notices,
    /// The line of feedback after an action (`views::toast`).
    pub toast: crate::toast::Toasts,
    aurora_for: Option<String>,
    /// What to play once the listener has signed in.
    pending: Option<(Vec<Track>, usize)>,
    charter: Latest<Result<Chart, ApiError>>,
    restorer: Latest<Restored>,
    login: Latest<Result<SignedIn, ApiError>>,
}

impl Default for State {
    fn default() -> Self {
        let theme = theme();
        Self {
            theme,
            api: Api::new(config::server_origin()),
            art: Art::default(),
            playback: Playback::default(),
            route: Route::Home,
            catalog: Catalog::default(),
            history: Vec::new(),
            chart: Load::Idle,
            browse: Browse::default(),
            account: Account {
                restoring: true,
                ..Account::default()
            },
            sign_in: None,
            account_menu: false,
            aurora: Aurora::new(theme.bg, resting_aurora()),
            motion_reduced: std::cell::Cell::new(false),
            window_active: true,
            library: Default::default(),
            sync: Default::default(),
            now_playing: Default::default(),
            account_page: Default::default(),
            admin: Default::default(),
            conclude: Default::default(),
            notices: Default::default(),
            toast: Default::default(),
            aurora_for: None,
            pending: None,
            charter: Latest::default(),
            restorer: Latest::default(),
            login: Latest::default(),
        }
    }
}

pub fn setup(s: &mut State, waker: Waker) {
    s.art.setup(waker.clone(), s.api.clone());
    s.playback.setup(waker.clone());
    s.browse.setup(waker.clone());
    s.catalog.setup(waker.clone());
    s.charter.set_waker(waker.clone());
    s.restorer.set_waker(waker.clone());
    s.sync.setup(waker.clone());
    s.now_playing.setup(waker.clone());
    s.library.setup(waker.clone());
    s.account_page.setup(waker.clone());
    s.admin.setup(waker.clone());
    s.conclude.setup(waker.clone());
    s.notices.setup(waker.clone());
    s.login.set_waker(waker);
}

/// After the first frame: sign back in and load what the first page shows.
pub fn start(s: &mut State) {
    crate::library::start(s);
    let api = s.api.clone();
    s.restorer.request(api, |api| {
        let options = api.auth_options();
        let mut unchecked = false;
        let restored = session::load(api.origin()).and_then(|cookie| match api.restore(&cookie) {
            Ok(Some(signed)) => Some(signed),
            Ok(None) => {
                session::forget(api.origin());
                None
            }
            Err(_) => {
                unchecked = true;
                None
            }
        });
        (options, restored, unchecked)
    });
    s.load_chart();
    s.browse.load_all(&s.api);
    s.catalog.start();
}

impl State {
    pub fn load_chart(&mut self) {
        self.chart = Load::Loading;
        let api = self.api.clone();
        self.charter.request(api, |api| api.chart("vn"));
    }

    /// A nav destination or a shortcut. The search one opens a fresh search, as the web's link
    /// to `/search` does; going back finds the earlier one again.
    pub fn go(&mut self, route: Route, tx: &mut Tx) {
        if route == Route::Library {
            // The nav's "Thư viện" opens on Yêu thích, as the web's link does.
            self.library.show_tab(crate::library::Tab::Favorites);
        }
        if route != Route::Search {
            return self.visit(route);
        }
        tx.focus_when_shown("search-field", false);
        if self.route == Route::Search && self.catalog.search.is_blank() {
            return;
        }
        self.leave();
        self.route = Route::Search;
        self.catalog.search.reset();
        catalog::arrive(self);
    }

    /// Moves to `route`, keeping this page to come back to.
    pub fn visit(&mut self, route: Route) {
        if route == self.route {
            return;
        }
        self.leave();
        self.route = route;
        catalog::arrive(self);
    }

    fn leave(&mut self) {
        let search = (self.route == Route::Search).then(|| self.catalog.search.at());
        self.history.push(Visit {
            route: self.route.clone(),
            search,
        });
        if self.history.len() > HISTORY {
            self.history.remove(0);
        }
        self.account_menu = false;
    }

    pub fn can_go_back(&self) -> bool {
        !self.history.is_empty() || self.library_playlist_open()
    }

    /// A playlist open in the library stands for the web's `/library/playlist/:id`, a page of
    /// its own: back closes it before leaving the library.
    fn library_playlist_open(&self) -> bool {
        self.route == Route::Library && self.library.page.playlist.is_some()
    }

    /// Back to the page before, as it was left. False when there is none.
    pub fn back(&mut self) -> bool {
        if self.library_playlist_open() {
            let tab = self.library.page.tab;
            self.library.show_tab(tab);
            return true;
        }
        let Some(visit) = self.history.pop() else {
            return false;
        };
        if let Some(at) = visit.search {
            self.catalog.search.restore(at);
        }
        self.route = visit.route;
        self.account_menu = false;
        catalog::arrive(self);
        true
    }

    fn list(&self, key: &str) -> Option<Vec<Track>> {
        match key {
            // The home page's trending shelf plays its first twenty, as on the web.
            "chart" => self
                .chart
                .ready()
                .map(|c| c.results.iter().take(20).cloned().collect()),
            _ => self
                .catalog
                .list(key, &self.route)
                .or_else(|| crate::browse::list_for(self, key))
                .or_else(|| self.library.list(key))
                .or_else(|| crate::account::list(self, key)),
        }
    }

    /// Plays `list` from `index`, or asks the listener to sign in first when the server needs it.
    pub fn play_from(&mut self, key: &str, index: usize) {
        let Some(tracks) = self.list(key) else { return };
        self.play_tracks(tracks, index);
    }

    /// Plays a list a view already holds (a shuffled chart, say) from `index`.
    pub fn play_tracks(&mut self, tracks: Vec<Track>, index: usize) {
        if index >= tracks.len() {
            return;
        }
        if self.needs_sign_in() {
            self.pending = Some((tracks, index));
            self.open_sign_in();
            return;
        }
        self.want_cover(&tracks[index]);
        self.playback.start(&self.api, tracks, index);
    }

    pub fn toggle(&mut self) {
        let api = self.api.clone();
        self.playback.toggle(&api);
    }

    pub fn next(&mut self) {
        let api = self.api.clone();
        self.playback.next(&api);
        self.after_track_change();
    }

    pub fn previous(&mut self) {
        let api = self.api.clone();
        self.playback.previous(&api);
        self.after_track_change();
    }

    fn after_track_change(&mut self) {
        if let Some(t) = self.playback.current().cloned() {
            self.want_cover(&t);
        }
    }

    fn want_cover(&mut self, t: &Track) {
        let api = self.api.clone();
        self.art.want(&api, t.thumbnail.as_deref(), Size::Cover);
        self.art.want(&api, t.thumbnail.as_deref(), Size::Thumb);
    }

    fn needs_sign_in(&self) -> bool {
        self.account.options.listen_requires_account && self.account.user.is_none()
    }

    pub fn open_sign_in(&mut self) {
        if self.sign_in.is_none() {
            self.sign_in = Some(SignInForm::default());
        }
    }

    pub fn close_sign_in(&mut self) {
        self.sign_in = None;
        self.pending = None;
        self.login.cancel();
    }

    pub fn submit_sign_in(&mut self) {
        let Some(form) = self.sign_in.as_mut() else {
            return;
        };
        let id = form.id.text.trim().to_owned();
        let password = form.password.text.clone();
        if id.is_empty() || password.is_empty() {
            form.error = Some("Nhập email (hoặc tên chủ máy chủ) và mật khẩu.".into());
            return;
        }
        form.error = None;
        form.busy = true;
        let api = self.api.clone();
        self.login
            .request((api, id, password), |(api, id, password)| {
                let signed = api.login(&id, &password)?;
                if let Some(c) = &signed.cookie {
                    session::save(api.origin(), c);
                }
                Ok(signed)
            });
    }

    pub fn sign_out(&mut self) {
        let api = self.api.clone();
        let cookie = self.account.cookie.take();
        let flush = crate::sync::before_sign_out(self);
        let _ = rune::task::spawn("musify-sign-out", move || {
            flush();
            let _ = api.logout(cookie.as_deref());
            session::forget(api.origin());
        });
        self.account.user = None;
        self.api.set_token(None);
    }

    pub fn signed_in(&mut self, signed: SignedIn) {
        self.api.set_token(Some(signed.token));
        self.account.user = Some(signed.user);
        self.account.cookie = signed.cookie;
    }
}

/// The window came to the front or went behind another (`App::on_focus`).
pub fn window_focus(s: &mut State, focused: bool, _: &mut Tx) {
    s.window_active = focused;
}

/// Runs at the start of a frame: takes what workers finished, moves playback on.
/// Returns whether anything shown changed; at rest it returns false and nothing is drawn.
pub fn poll(s: &mut State, now: f64, tx: &mut Tx) -> bool {
    let mut changed = false;
    s.art.set_scale(tx.scale());

    if let Some((options, restored, unchecked)) = s.restorer.take() {
        s.account.restoring = false;
        s.account.offline = unchecked;
        if let Ok(o) = options {
            s.account.options = o;
        }
        if let Some(signed) = restored {
            s.signed_in(signed);
        }
        changed = true;
    }

    if let Some(result) = s.login.take() {
        match result {
            Ok(signed) => {
                s.signed_in(signed);
                s.sign_in = None;
                if let Some((tracks, index)) = s.pending.take() {
                    s.want_cover(&tracks[index]);
                    s.playback.start(&s.api, tracks, index);
                }
            }
            Err(e) => {
                if let Some(form) = s.sign_in.as_mut() {
                    form.busy = false;
                    form.error = Some(e.message);
                }
            }
        }
        changed = true;
    }

    changed |= catalog::poll(s, tx);

    if let Some(result) = s.charter.take() {
        s.chart = match result {
            Ok(chart) => {
                let api = s.api.clone();
                for (i, t) in chart.results.iter().enumerate() {
                    s.art.want(
                        &api,
                        t.thumbnail.as_deref(),
                        if i < 12 { Size::Tile } else { Size::Thumb },
                    );
                }
                Load::Ready(chart)
            }
            Err(e) => Load::Failed(e.message),
        };
        changed = true;
    }

    changed |= crate::browse::poll(s);

    changed |= s.art.poll();
    changed |= crate::library::poll(s);
    changed |= crate::sync::poll(s, tx);
    changed |= crate::account::poll(s, tx);
    changed |= crate::admin::poll(s, tx);
    changed |= crate::conclude::poll(s, now, tx);
    changed |= crate::notices::poll(s, tx);
    changed |= s.toast.poll(tx);

    let api = s.api.clone();
    let before = s.playback.current().map(|t| t.id.clone());
    let (bar_changed, busy) = s.playback.poll(&api);
    changed |= bar_changed;
    if s.playback.current().map(|t| t.id.clone()) != before {
        s.after_track_change();
    }
    if busy {
        tx.wake_after(Duration::from_millis(250));
    }

    // Publish what is playing to the Windows media overlay (no-op until a window exists).
    crate::os::smtc::sync(s);

    // The aurora follows the cover once it has been decoded, cross-fading as the web app does;
    // while nothing plays it follows the page's artwork (`AmbientPalette`), else it rests.
    let cover = s
        .playback
        .current()
        .and_then(|t| t.thumbnail.clone())
        .or_else(|| s.catalog.page_art(&s.route))
        .or_else(|| crate::browse::page_art(s));
    if cover.is_some()
        && cover != s.aurora_for
        && let Some(pixels) = s.art.get(cover.as_deref(), Size::Cover)
        && let Some((w, h, rgba)) = pixels.to_rgba()
    {
        // A grey cover lights nothing of its own: the field rests, as the web's does.
        match palette_from_rgba(w, h, &rgba) {
            Some(p) => s.aurora.set(p.lights, p.hue, now),
            None => s.aurora.set(resting_aurora(), RESTING_HUE, now),
        }
        s.aurora_for = cover;
    } else if cover.is_none() && s.aurora_for.is_some() {
        s.aurora.set(resting_aurora(), RESTING_HUE, now);
        s.aurora_for = None;
    }
    changed |= crate::now_playing::poll(s, now, tx);
    // The lights breathe while someone can see them: they hold while the window is in the
    // background or the sheet, opaque, covers them, and rest while motion is reduced.
    let breath = if s.motion_reduced.get() {
        crate::aurora::Breath::Rest
    } else if s.now_playing.open || !s.window_active {
        crate::aurora::Breath::Hold
    } else {
        crate::aurora::Breath::Run
    };
    // A new picture wakes the window and is drawn without building the view again: `changed`
    // here would rebuild the whole page ten times a second while the lights breathe.
    let (_, next) = s.aurora.step(now, AURORA_SHAPE, breath);
    // The accent takes the field's hue (`--accent-h: var(--aurora-hue)`), fading with it.
    let accent = crate::theme::accent(s.aurora.hue());
    if s.theme.accent != accent {
        s.theme.accent = accent;
        crate::glass::set_accent(accent);
        changed = true;
    }
    if let Some(after) = next {
        tx.wake_after(Duration::from_secs_f64(after));
    }

    changed
}
