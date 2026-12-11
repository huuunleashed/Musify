//! Quản trị (`apps/web/src/features/admin/`): the admin page's data and what its forms do.
//! Overview, registration requests, accounts, announcements, Musify Conclude and the server's
//! own figures and rules, for an account whose role is `admin`. The page itself is
//! `views/admin/`.
//!
//! The web keeps this data in TanStack Query: fetched when a tab opens, kept five minutes,
//! fetched again after any change, and the server's figures asked again every ten or fifteen
//! seconds. [`Query`] is that, one per answer. Work goes to the server on workers and comes
//! back through one inbox, taken in [`poll`]; each answer names the account it was asked for,
//! so a slow one never lands on the next account.

pub mod api;
pub mod model;

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use rune::time::LocalTime;
use rune::{TextEdit, Tx, Waker};

use crate::api::{Api, ApiError};
use crate::app::{Route, State};
use crate::browse::now_ms;
use api::{Draft, NewUser, NoticeChanges};
use model::{
    Announcement, Audio, Dashboard, Filter, Health, Level, ManagedUser, Recipient, Role, Status,
    UserFields,
};

/// Answers are kept this long before a tab opening asks again (`staleTime`).
const STALE: Duration = Duration::from_secs(5 * 60);
/// The server's host figures are asked again this often while the Server tab shows
/// (`HEALTH_EVERY_MS`), and the audio's (`AUDIO_EVERY_MS`).
const HEALTH_EVERY: Duration = Duration::from_secs(10);
const AUDIO_EVERY: Duration = Duration::from_secs(15);

// ---------------------------------------------------------------- the tabs

/// The admin page's sections (`TABS`); the web routes them as `/admin/<path>`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Tab {
    #[default]
    Overview,
    Requests,
    Users,
    Notices,
    Conclude,
    Server,
}

impl Tab {
    pub const ALL: [Tab; 6] = [
        Tab::Overview,
        Tab::Requests,
        Tab::Users,
        Tab::Notices,
        Tab::Conclude,
        Tab::Server,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Tab::Overview => "Tổng quan",
            Tab::Requests => "Duyệt đăng ký",
            Tab::Users => "Người dùng",
            Tab::Notices => "Thông báo",
            Tab::Conclude => "Conclude",
            Tab::Server => "Máy chủ",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Tab::Overview => "overview",
            Tab::Requests => "requests",
            Tab::Users => "users",
            Tab::Notices => "notices",
            Tab::Conclude => "conclude",
            Tab::Server => "server",
        }
    }

    /// What the tab shows, so what is fetched when it opens. The accounts are always among
    /// them: the Requests tab's badge counts the sign-ups that wait.
    fn wants(self) -> &'static [Dataset] {
        match self {
            Tab::Overview => &[Dataset::Users, Dataset::Dashboard],
            Tab::Requests | Tab::Users => &[Dataset::Users],
            Tab::Notices => &[Dataset::Users, Dataset::Announcements],
            Tab::Conclude => &[Dataset::Users, Dataset::Recipients],
            Tab::Server => &[
                Dataset::Users,
                Dataset::Settings,
                Dataset::Audio,
                Dataset::Health,
            ],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Dataset {
    Dashboard,
    Users,
    Announcements,
    Recipients,
    Health,
    Audio,
    Settings,
}

// ---------------------------------------------------------------- one answer, kept

/// An answer from the server, with what is known about asking for it again.
pub struct Query<T> {
    pub data: Option<T>,
    /// What went wrong the last time it was asked, in the server's words.
    pub error: Option<String>,
    fetching: bool,
    asked: Option<Instant>,
    stale: bool,
}

impl<T> Default for Query<T> {
    fn default() -> Self {
        Query {
            data: None,
            error: None,
            fetching: false,
            asked: None,
            stale: false,
        }
    }
}

impl<T> Query<T> {
    /// Nothing to show yet: not asked, or on its way for the first time.
    pub fn pending(&self) -> bool {
        self.data.is_none() && self.error.is_none()
    }

    fn begin(&mut self) {
        self.fetching = true;
        self.stale = false;
        self.asked = Some(Instant::now());
    }

    fn finish(&mut self, result: Result<T, ApiError>) {
        self.fetching = false;
        match result {
            Ok(data) => {
                self.data = Some(data);
                self.error = None;
            }
            Err(e) => self.error = Some(said(&e)),
        }
    }

    /// Whether to ask now. A tab that opens asks again for what failed or has gone stale; what
    /// an admin's own change made stale is asked at once.
    fn due(&self, opened: bool) -> bool {
        if self.fetching {
            return false;
        }
        let Some(asked) = self.asked else {
            return true;
        };
        self.stale || (opened && (self.error.is_some() || asked.elapsed() >= STALE))
    }

    /// Whether `every` has passed since it was asked: the server's own figures.
    fn tick(&self, every: Duration) -> Option<Duration> {
        if self.fetching {
            return None;
        }
        let asked = self.asked?;
        Some(every.saturating_sub(asked.elapsed()))
    }
}

/// The server's words for a failure; the page's own when it had none.
fn said(e: &ApiError) -> String {
    if e.message.is_empty() {
        "Không thực hiện được.".to_owned()
    } else {
        e.message.clone()
    }
}

// ---------------------------------------------------------------- the forms and dialogs

/// A registration request's card: the refusal's reason being written, and what is under way.
#[derive(Default)]
pub struct Card {
    pub reason: Option<TextEdit>,
    pub approving: bool,
    pub refusing: bool,
    pub error: Option<String>,
}

pub struct Composer {
    pub title: TextEdit,
    pub message: TextEdit,
    pub level: Level,
    /// `"all"` or an account's id.
    pub target: String,
    pub maintenance: bool,
    pub busy: bool,
    pub error: Option<String>,
}

impl Default for Composer {
    fn default() -> Self {
        Composer {
            title: TextEdit::default(),
            message: TextEdit::default(),
            level: Level::Info,
            target: "all".to_owned(),
            maintenance: false,
            busy: false,
            error: None,
        }
    }
}

impl Composer {
    /// Both fields are filled: the web's fields are `required`.
    pub fn ready(&self) -> bool {
        !self.title.text.trim().is_empty() && !self.message.text.trim().is_empty()
    }
}

pub struct ConcludeForm {
    pub year: i32,
    /// `"all"` or an account's id.
    pub target: String,
}

impl Default for ConcludeForm {
    fn default() -> Self {
        ConcludeForm {
            year: LocalTime::at(now_ms()).year,
            target: "all".to_owned(),
        }
    }
}

/// "Thêm tài khoản".
pub struct CreateUser {
    pub name: TextEdit,
    pub email: TextEdit,
    pub password: TextEdit,
    pub role: Role,
    pub busy: bool,
    pub error: Option<String>,
}

/// "Sửa …".
pub struct EditUser {
    pub user: ManagedUser,
    pub name: TextEdit,
    pub email: TextEdit,
    pub role: Role,
    pub status: Status,
    /// The owner keeps its access whatever is chosen, and nobody may lock themselves out: the
    /// server refuses both, so they are not offered.
    pub fixed: bool,
    pub busy: bool,
    pub error: Option<String>,
}

/// "Đặt mật khẩu mới".
pub struct SetPassword {
    pub user: ManagedUser,
    pub password: TextEdit,
    pub again: TextEdit,
    pub busy: bool,
    pub error: Option<String>,
}

pub struct DeleteUser {
    pub user: ManagedUser,
    pub busy: bool,
    pub error: Option<String>,
}

pub struct EditNotice {
    pub item: Announcement,
    pub title: TextEdit,
    pub message: TextEdit,
    pub level: Level,
    pub busy: bool,
    pub error: Option<String>,
}

pub struct DeleteNotice {
    pub item: Announcement,
    pub busy: bool,
    pub error: Option<String>,
}

/// "Gửi Musify Conclude tới … người?".
#[derive(Default)]
pub struct ConfirmConclude {
    pub busy: bool,
    pub error: Option<String>,
}

/// The one dialog over the page. The web's are native `<dialog>`s, one open at a time.
pub enum Dialog {
    Create(Box<CreateUser>),
    Edit(Box<EditUser>),
    Password(Box<SetPassword>),
    DeleteUser(DeleteUser),
    EditNotice(Box<EditNotice>),
    DeleteNotice(DeleteNotice),
    Conclude(ConfirmConclude),
}

/// A field of a dialog, for the views' bindings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Name,
    Email,
    Password,
    Again,
    Title,
    Message,
}

impl Dialog {
    pub fn busy(&self) -> bool {
        match self {
            Dialog::Create(d) => d.busy,
            Dialog::Edit(d) => d.busy,
            Dialog::Password(d) => d.busy,
            Dialog::DeleteUser(d) => d.busy,
            Dialog::EditNotice(d) => d.busy,
            Dialog::DeleteNotice(d) => d.busy,
            Dialog::Conclude(d) => d.busy,
        }
    }

    /// The server answered: the dialog can be used again, with what it said.
    fn settle(&mut self, error: Option<String>) {
        let (busy, slot) = match self {
            Dialog::Create(d) => (&mut d.busy, &mut d.error),
            Dialog::Edit(d) => (&mut d.busy, &mut d.error),
            Dialog::Password(d) => (&mut d.busy, &mut d.error),
            Dialog::DeleteUser(d) => (&mut d.busy, &mut d.error),
            Dialog::EditNotice(d) => (&mut d.busy, &mut d.error),
            Dialog::DeleteNotice(d) => (&mut d.busy, &mut d.error),
            Dialog::Conclude(d) => (&mut d.busy, &mut d.error),
        };
        *busy = false;
        *slot = error;
    }

    /// The text field a binding names, when this dialog has it.
    pub fn edit(&mut self, field: Field) -> Option<&mut TextEdit> {
        match (self, field) {
            (Dialog::Create(d), Field::Name) => Some(&mut d.name),
            (Dialog::Create(d), Field::Email) => Some(&mut d.email),
            (Dialog::Create(d), Field::Password) => Some(&mut d.password),
            (Dialog::Edit(d), Field::Name) => Some(&mut d.name),
            (Dialog::Edit(d), Field::Email) => Some(&mut d.email),
            (Dialog::Password(d), Field::Password) => Some(&mut d.password),
            (Dialog::Password(d), Field::Again) => Some(&mut d.again),
            (Dialog::EditNotice(d), Field::Title) => Some(&mut d.title),
            (Dialog::EditNotice(d), Field::Message) => Some(&mut d.message),
            _ => None,
        }
    }
}

/// The selects (`<select>` on the web): one list of choices drops down at a time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pick {
    CreateRole,
    EditRole,
    EditStatus,
    NoticeTarget,
    ConcludeYear,
    ConcludeTarget,
}

impl Pick {
    /// The element that opens it, and where its list hangs.
    pub fn key(self) -> &'static str {
        match self {
            Pick::CreateRole => "admin-select-create-role",
            Pick::EditRole => "admin-select-edit-role",
            Pick::EditStatus => "admin-select-edit-status",
            Pick::NoticeTarget => "admin-select-notice-target",
            Pick::ConcludeYear => "admin-select-conclude-year",
            Pick::ConcludeTarget => "admin-select-conclude-target",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Pick::CreateRole | Pick::EditRole => "Vai trò",
            Pick::EditStatus => "Trạng thái",
            Pick::NoticeTarget => "Gửi tới",
            Pick::ConcludeYear => "Năm",
            Pick::ConcludeTarget => "Người nhận",
        }
    }
}

/// Everything the page holds that is not an answer: typed text, filters, the open dialog. It
/// is forgotten when the tab changes or the page is left, as the web's component state is.
#[derive(Default)]
pub struct Forms {
    pub filter: Filter,
    pub cards: HashMap<String, Card>,
    pub search: TextEdit,
    /// The account whose menu is open.
    pub menu: Option<String>,
    pub composer: Composer,
    pub notice_errors: HashMap<String, String>,
    pub toggling: HashSet<String>,
    pub conclude: ConcludeForm,
    /// The rule being saved, shown at once.
    pub saving: Option<bool>,
    pub refreshing: bool,
    pub dialog: Option<Dialog>,
    pub select: Option<Pick>,
}

// ---------------------------------------------------------------- the page's state

/// What a worker hands back.
enum Outcome {
    Dashboard(Result<Dashboard, ApiError>),
    Users(Result<Vec<ManagedUser>, ApiError>),
    Announcements(Result<Vec<Announcement>, ApiError>),
    Recipients(Result<Vec<Recipient>, ApiError>),
    Health(Result<Health, ApiError>),
    Audio(Result<Audio, ApiError>),
    Settings(Result<bool, ApiError>),
    Created(String, Result<Option<ManagedUser>, ApiError>),
    Edited(Result<(), ApiError>),
    PasswordSet(String, Result<(), ApiError>),
    UserDeleted(String, Result<(), ApiError>),
    Approved(String, String, Result<(), ApiError>),
    Refused(String, String, Result<(), ApiError>),
    NoticeSent(bool, Result<(), ApiError>),
    NoticeSaved(Result<(), ApiError>),
    NoticeToggled(String, Result<(), ApiError>),
    NoticeDeleted(Result<(), ApiError>),
    ConcludeSent(Result<u64, ApiError>),
    RuleSaved(bool, Result<bool, ApiError>),
}

#[derive(Default)]
pub struct Admin {
    pub dashboard: Query<Dashboard>,
    pub users: Query<Vec<ManagedUser>>,
    pub announcements: Query<Vec<Announcement>>,
    pub recipients: Query<Vec<Recipient>>,
    pub health: Query<Health>,
    pub audio: Query<Audio>,
    /// Whether listening needs an account.
    pub settings: Query<bool>,
    pub forms: Forms,
    /// The admin these belong to.
    user: Option<String>,
    /// The tab on show at the last poll.
    shown: Option<Tab>,
    inbox: Arc<Mutex<Vec<(String, Outcome)>>>,
    waker: Option<Waker>,
}

impl Admin {
    pub fn setup(&mut self, waker: Waker) {
        self.waker = Some(waker);
    }

    /// Runs `work` on a worker; its outcome comes back through [`poll`].
    fn run(&self, api: &Api, work: impl FnOnce(Api) -> Outcome + Send + 'static) {
        let Some(who) = self.user.clone() else { return };
        let (api, inbox, waker) = (api.clone(), self.inbox.clone(), self.waker.clone());
        let _ = rune::task::spawn("musify-admin", move || {
            let outcome = work(api);
            if let Ok(mut list) = inbox.lock() {
                list.push((who, outcome));
            }
            if let Some(w) = &waker {
                w();
            }
        });
    }

    /// Everything the accounts' answers made known is old now: asked again, where it shows.
    fn invalidate(&mut self) {
        self.dashboard.stale = true;
        self.users.stale = true;
        self.announcements.stale = true;
        self.recipients.stale = true;
        self.health.stale = true;
        self.audio.stale = true;
        self.settings.stale = true;
    }

    /// The accounts, for names, without asking.
    pub fn users(&self) -> &[ManagedUser] {
        self.users.data.as_deref().unwrap_or(&[])
    }

    pub fn recipients(&self) -> &[Recipient] {
        self.recipients.data.as_deref().unwrap_or(&[])
    }

    /// The accounts an announcement or a Conclude can go to.
    pub fn approved(&self) -> impl Iterator<Item = &ManagedUser> {
        self.users().iter().filter(|u| u.status == Status::Approved)
    }
}

/// The signed-in admin's id, or `None` for anyone else.
fn admin_id(s: &State) -> Option<String> {
    s.account
        .user
        .as_ref()
        .filter(|u| u.role.as_deref() == Some("admin") && !u.id.is_empty())
        .map(|u| u.id.clone())
}

/// Whether the signed-in account is an admin: the only ones who see any of this.
pub fn is_admin(s: &State) -> bool {
    admin_id(s).is_some()
}

// ---------------------------------------------------------------- asking

fn fetch(s: &mut State, which: Dataset) {
    let api = s.api.clone();
    let a = &mut s.admin;
    match which {
        Dataset::Dashboard => a.dashboard.begin(),
        Dataset::Users => a.users.begin(),
        Dataset::Announcements => a.announcements.begin(),
        Dataset::Recipients => a.recipients.begin(),
        Dataset::Health => a.health.begin(),
        Dataset::Audio => a.audio.begin(),
        Dataset::Settings => a.settings.begin(),
    }
    // The recipients do not depend on the year chosen: the web asks for this year's.
    let year = LocalTime::at(now_ms()).year;
    a.run(&api, move |api| match which {
        Dataset::Dashboard => Outcome::Dashboard(api.admin_dashboard()),
        Dataset::Users => Outcome::Users(api.admin_users()),
        Dataset::Announcements => Outcome::Announcements(api.admin_announcements()),
        Dataset::Recipients => Outcome::Recipients(api.admin_conclude_recipients(year)),
        Dataset::Health => Outcome::Health(api.admin_health()),
        Dataset::Audio => Outcome::Audio(api.admin_audio()),
        Dataset::Settings => Outcome::Settings(api.admin_settings()),
    });
}

/// "Thử lại" on a failed load.
pub fn retry(s: &mut State, tab: Tab) {
    for which in tab.wants() {
        let failed = match which {
            Dataset::Dashboard => s.admin.dashboard.error.is_some(),
            Dataset::Users => s.admin.users.error.is_some(),
            Dataset::Announcements => s.admin.announcements.error.is_some(),
            Dataset::Recipients => s.admin.recipients.error.is_some(),
            Dataset::Health => s.admin.health.error.is_some(),
            Dataset::Audio => s.admin.audio.error.is_some(),
            Dataset::Settings => s.admin.settings.error.is_some(),
        };
        if failed {
            fetch(s, *which);
        }
    }
}

/// "Tải lại": the overview's figures and the accounts, again.
pub fn refresh(s: &mut State) {
    if s.admin.forms.refreshing {
        return;
    }
    s.admin.forms.refreshing = true;
    s.admin.dashboard.stale = true;
    s.admin.users.stale = true;
}

fn ask_what_is_due(s: &mut State, tab: Tab, opened: bool) {
    for which in tab.wants() {
        let due = match which {
            Dataset::Dashboard => s.admin.dashboard.due(opened),
            Dataset::Users => s.admin.users.due(opened),
            Dataset::Announcements => s.admin.announcements.due(opened),
            Dataset::Recipients => s.admin.recipients.due(opened),
            Dataset::Health => s.admin.health.due(opened),
            Dataset::Audio => s.admin.audio.due(opened),
            Dataset::Settings => s.admin.settings.due(opened),
        };
        if due {
            fetch(s, *which);
        }
    }
}

// ---------------------------------------------------------------- the tabs and their parts

pub fn open_tab(s: &mut State, tab: Tab) {
    s.visit(Route::Admin(tab));
}

pub fn set_filter(s: &mut State, filter: Filter) {
    s.admin.forms.filter = filter;
}

pub fn close_dialog(s: &mut State) {
    if s.admin.forms.dialog.as_ref().is_some_and(|d| !d.busy()) {
        s.admin.forms.dialog = None;
    }
}

/// Opens a list of choices, or shuts it when it is the one open.
pub fn toggle_select(s: &mut State, pick: Pick) {
    let forms = &mut s.admin.forms;
    forms.select = (forms.select != Some(pick)).then_some(pick);
}

pub fn close_select(s: &mut State) {
    s.admin.forms.select = None;
}

/// The choices of a select: what is sent, and what is said.
pub fn select_options(s: &State, pick: Pick) -> Vec<(String, String)> {
    let one = |value: &str, label: &str| (value.to_owned(), label.to_owned());
    match pick {
        Pick::CreateRole | Pick::EditRole => {
            Role::ALL.iter().map(|r| one(r.wire(), r.label())).collect()
        }
        Pick::EditStatus => Status::ALL
            .iter()
            .map(|st| one(st.wire(), st.label()))
            .collect(),
        Pick::NoticeTarget => std::iter::once(one("all", "Mọi người"))
            .chain(
                s.admin
                    .approved()
                    .map(|u| (u.id.clone(), format!("{} · {}", model::name_of(u), u.email))),
            )
            .collect(),
        Pick::ConcludeYear => model::year_choices(LocalTime::at(now_ms()).year)
            .into_iter()
            .map(|y| (y.to_string(), format!("Năm {y}")))
            .collect(),
        Pick::ConcludeTarget => std::iter::once((
            "all".to_owned(),
            format!(
                "Mọi tài khoản đã duyệt ({})",
                crate::account::model::format_count(s.admin.recipients().len() as u64)
            ),
        ))
        .chain(s.admin.recipients().iter().map(|r| {
            let name = if r.full_name.is_empty() {
                &r.email
            } else {
                &r.full_name
            };
            (
                r.id.clone(),
                format!(
                    "{name} · {} lượt",
                    crate::account::model::format_count(r.total_plays)
                ),
            )
        }))
        .collect(),
    }
}

/// The value a select holds now.
pub fn select_value(s: &State, pick: Pick) -> String {
    let forms = &s.admin.forms;
    match pick {
        Pick::CreateRole => match &forms.dialog {
            Some(Dialog::Create(d)) => d.role.wire().to_owned(),
            _ => String::new(),
        },
        Pick::EditRole => match &forms.dialog {
            Some(Dialog::Edit(d)) => d.role.wire().to_owned(),
            _ => String::new(),
        },
        Pick::EditStatus => match &forms.dialog {
            Some(Dialog::Edit(d)) => d.status.wire().to_owned(),
            _ => String::new(),
        },
        Pick::NoticeTarget => forms.composer.target.clone(),
        Pick::ConcludeYear => forms.conclude.year.to_string(),
        Pick::ConcludeTarget => forms.conclude.target.clone(),
    }
}

/// A choice was made.
pub fn pick_value(s: &mut State, pick: Pick, value: &str) {
    let forms = &mut s.admin.forms;
    forms.select = None;
    let role = Role::ALL.into_iter().find(|r| r.wire() == value);
    match pick {
        Pick::CreateRole => {
            if let (Some(Dialog::Create(d)), Some(role)) = (&mut forms.dialog, role) {
                d.role = role;
            }
        }
        Pick::EditRole => {
            if let (Some(Dialog::Edit(d)), Some(role)) = (&mut forms.dialog, role) {
                d.role = role;
            }
        }
        Pick::EditStatus => {
            if let (Some(Dialog::Edit(d)), Some(status)) = (
                &mut forms.dialog,
                Status::ALL.into_iter().find(|st| st.wire() == value),
            ) {
                d.status = status;
            }
        }
        Pick::NoticeTarget => forms.composer.target = value.to_owned(),
        Pick::ConcludeYear => {
            if let Ok(year) = value.parse() {
                forms.conclude.year = year;
            }
        }
        Pick::ConcludeTarget => forms.conclude.target = value.to_owned(),
    }
}

// ---------------------------------------------------------------- registration requests

fn card<'a>(s: &'a mut State, id: &str) -> &'a mut Card {
    s.admin.forms.cards.entry(id.to_owned()).or_default()
}

pub fn approve(s: &mut State, user: &ManagedUser) {
    let busy = {
        let c = card(s, &user.id);
        let busy = c.approving || c.refusing;
        if !busy {
            c.approving = true;
            c.error = None;
        }
        busy
    };
    if busy {
        return;
    }
    let (id, name) = (user.id.clone(), model::name_of(user));
    let api = s.api.clone();
    s.admin.run(&api, move |api| {
        let result = api.admin_approve(&id);
        Outcome::Approved(id, name, result)
    });
}

/// "Từ chối": the reason's field opens in place.
pub fn start_refusal(s: &mut State, id: &str, tx: &mut Tx) {
    card(s, id).reason = Some(TextEdit::default());
    tx.focus_when_shown(format!("admin-request-reason-{id}"), false);
}

pub fn cancel_refusal(s: &mut State, id: &str) {
    card(s, id).reason = None;
}

pub fn refuse(s: &mut State, user: &ManagedUser) {
    let reason = {
        let c = card(s, &user.id);
        if c.approving || c.refusing {
            return;
        }
        let Some(reason) = c.reason.as_ref().map(|r| r.text.trim().to_owned()) else {
            return;
        };
        c.refusing = true;
        c.error = None;
        reason
    };
    let (id, name) = (user.id.clone(), model::name_of(user));
    let api = s.api.clone();
    s.admin.run(&api, move |api| {
        let result = api.admin_reject(&id, &reason);
        Outcome::Refused(id, name, result)
    });
}

// ---------------------------------------------------------------- accounts

pub fn open_create(s: &mut State, tx: &mut Tx) {
    s.admin.forms.select = None;
    s.admin.forms.dialog = Some(Dialog::Create(Box::new(CreateUser {
        name: TextEdit::default(),
        email: TextEdit::default(),
        password: TextEdit::default(),
        role: Role::User,
        busy: false,
        error: None,
    })));
    tx.focus_when_shown("admin-create-name", false);
}

pub fn submit_create(s: &mut State) {
    let Some(Dialog::Create(d)) = s.admin.forms.dialog.as_mut() else {
        return;
    };
    if d.busy {
        return;
    }
    let new = NewUser {
        full_name: d.name.text.trim().to_owned(),
        email: d.email.text.trim().to_owned(),
        password: d.password.text.clone(),
        role: d.role,
    };
    if let Some(problem) = model::create_problem(&new.email, &new.password) {
        d.error = Some(problem);
        return;
    }
    d.error = None;
    d.busy = true;
    let label = if new.full_name.is_empty() {
        new.email.clone()
    } else {
        new.full_name.clone()
    };
    let api = s.api.clone();
    s.admin.run(&api, move |api| {
        Outcome::Created(label, api.admin_create_user(&new))
    });
}

/// The menu on an account's row.
pub fn toggle_menu(s: &mut State, id: &str) {
    let forms = &mut s.admin.forms;
    forms.menu = (forms.menu.as_deref() != Some(id)).then(|| id.to_owned());
}

pub fn close_menu(s: &mut State) {
    s.admin.forms.menu = None;
}

pub fn open_edit(s: &mut State, user: &ManagedUser, tx: &mut Tx) {
    let me = s.account.user.as_ref().map(|u| u.id.as_str());
    let fixed = user.is_owner || me == Some(user.id.as_str());
    s.admin.forms.menu = None;
    s.admin.forms.dialog = Some(Dialog::Edit(Box::new(EditUser {
        user: user.clone(),
        name: TextEdit::new(user.full_name.clone()),
        email: TextEdit::new(user.email.clone()),
        role: user.role,
        status: user.status,
        fixed,
        busy: false,
        error: None,
    })));
    tx.focus_when_shown("admin-edit-name", false);
}

pub fn submit_edit(s: &mut State) {
    let Some(Dialog::Edit(d)) = s.admin.forms.dialog.as_mut() else {
        return;
    };
    if d.busy {
        return;
    }
    let after = UserFields {
        full_name: d.name.text.clone(),
        email: d.email.text.clone(),
        role: d.role,
        status: d.status,
    };
    // The address is required, as the field is on the web (`type="email" required`).
    if !d.user.is_owner && !crate::account::model::valid_email(after.email.trim()) {
        d.error = Some("Nhập một địa chỉ e-mail hợp lệ.".into());
        return;
    }
    let changes = model::user_changes(&UserFields::of(&d.user), &after, d.user.is_owner, d.fixed);
    d.error = None;
    d.busy = true;
    let id = d.user.id.clone();
    let api = s.api.clone();
    s.admin.run(&api, move |api| {
        Outcome::Edited(api.admin_update_user(&id, &changes))
    });
}

pub fn open_password(s: &mut State, user: &ManagedUser, tx: &mut Tx) {
    s.admin.forms.menu = None;
    s.admin.forms.dialog = Some(Dialog::Password(Box::new(SetPassword {
        user: user.clone(),
        password: TextEdit::default(),
        again: TextEdit::default(),
        busy: false,
        error: None,
    })));
    tx.focus_when_shown("admin-password-new", false);
}

pub fn submit_password(s: &mut State) {
    let Some(Dialog::Password(d)) = s.admin.forms.dialog.as_mut() else {
        return;
    };
    if d.busy {
        return;
    }
    if let Some(problem) = model::password_problem(&d.password.text, &d.again.text) {
        d.error = Some(problem);
        return;
    }
    d.error = None;
    d.busy = true;
    let (id, password, name) = (
        d.user.id.clone(),
        d.password.text.clone(),
        model::name_of(&d.user),
    );
    let api = s.api.clone();
    s.admin.run(&api, move |api| {
        Outcome::PasswordSet(name, api.admin_set_password(&id, &password))
    });
}

pub fn open_delete_user(s: &mut State, user: &ManagedUser) {
    s.admin.forms.menu = None;
    s.admin.forms.dialog = Some(Dialog::DeleteUser(DeleteUser {
        user: user.clone(),
        busy: false,
        error: None,
    }));
}

pub fn confirm_delete_user(s: &mut State) {
    let Some(Dialog::DeleteUser(d)) = s.admin.forms.dialog.as_mut() else {
        return;
    };
    if d.busy {
        return;
    }
    d.error = None;
    d.busy = true;
    let (id, name) = (d.user.id.clone(), model::name_of(&d.user));
    let api = s.api.clone();
    s.admin.run(&api, move |api| {
        Outcome::UserDeleted(name, api.admin_delete_user(&id))
    });
}

// ---------------------------------------------------------------- announcements

pub fn set_level(s: &mut State, level: Level) {
    match s.admin.forms.dialog.as_mut() {
        Some(Dialog::EditNotice(d)) => d.level = level,
        _ => s.admin.forms.composer.level = level,
    }
}

pub fn set_maintenance(s: &mut State, on: bool) {
    s.admin.forms.composer.maintenance = on;
}

pub fn send_notice(s: &mut State) {
    let c = &mut s.admin.forms.composer;
    if c.busy || !c.ready() {
        return;
    }
    let everyone = c.target == "all";
    let draft = Draft {
        title: if c.maintenance && everyone {
            model::mark_maintenance(&c.title.text)
        } else {
            c.title.text.trim().to_owned()
        },
        message: c.message.text.trim().to_owned(),
        level: c.level,
        target: (!everyone).then(|| c.target.clone()),
    };
    c.busy = true;
    c.error = None;
    let api = s.api.clone();
    s.admin.run(&api, move |api| {
        Outcome::NoticeSent(everyone, api.admin_create_announcement(&draft))
    });
}

pub fn toggle_notice(s: &mut State, id: &str, active: bool) {
    if !s.admin.forms.toggling.insert(id.to_owned()) {
        return;
    }
    s.admin.forms.notice_errors.remove(id);
    let id = id.to_owned();
    let api = s.api.clone();
    s.admin.run(&api, move |api| {
        let changes = NoticeChanges {
            is_active: Some(active),
            ..NoticeChanges::default()
        };
        let result = api.admin_update_announcement(&id, &changes);
        Outcome::NoticeToggled(id, result)
    });
}

pub fn open_edit_notice(s: &mut State, item: &Announcement, tx: &mut Tx) {
    s.admin.forms.dialog = Some(Dialog::EditNotice(Box::new(EditNotice {
        item: item.clone(),
        title: TextEdit::new(model::without_tags(&item.title)),
        message: TextEdit::new(item.message.clone()),
        level: item.level,
        busy: false,
        error: None,
    })));
    tx.focus_when_shown("admin-notice-edit-title", false);
}

pub fn submit_edit_notice(s: &mut State) {
    let Some(Dialog::EditNotice(d)) = s.admin.forms.dialog.as_mut() else {
        return;
    };
    if d.busy || d.title.text.trim().is_empty() || d.message.text.trim().is_empty() {
        return;
    }
    d.error = None;
    d.busy = true;
    // The tag stays: editing the words must not end a maintenance notice.
    let title = if model::is_maintenance(&d.item.title, &d.item.message) {
        model::mark_maintenance(&d.title.text)
    } else {
        d.title.text.trim().to_owned()
    };
    let changes = NoticeChanges {
        title: Some(title),
        message: Some(d.message.text.trim().to_owned()),
        level: Some(d.level),
        is_active: None,
    };
    let id = d.item.id.clone();
    let api = s.api.clone();
    s.admin.run(&api, move |api| {
        Outcome::NoticeSaved(api.admin_update_announcement(&id, &changes))
    });
}

pub fn open_delete_notice(s: &mut State, item: &Announcement) {
    s.admin.forms.dialog = Some(Dialog::DeleteNotice(DeleteNotice {
        item: item.clone(),
        busy: false,
        error: None,
    }));
}

pub fn confirm_delete_notice(s: &mut State) {
    let Some(Dialog::DeleteNotice(d)) = s.admin.forms.dialog.as_mut() else {
        return;
    };
    if d.busy {
        return;
    }
    d.error = None;
    d.busy = true;
    let id = d.item.id.clone();
    let api = s.api.clone();
    s.admin.run(&api, move |api| {
        Outcome::NoticeDeleted(api.admin_delete_announcement(&id))
    });
}

// ---------------------------------------------------------------- Conclude

/// How many accounts a send goes to: everyone approved, or the one chosen.
pub fn conclude_count(s: &State) -> usize {
    if s.admin.forms.conclude.target == "all" {
        s.admin.recipients().len()
    } else {
        1
    }
}

pub fn open_conclude(s: &mut State) {
    s.admin.forms.select = None;
    s.admin.forms.dialog = Some(Dialog::Conclude(ConfirmConclude::default()));
}

pub fn send_conclude(s: &mut State) {
    let Some(Dialog::Conclude(d)) = s.admin.forms.dialog.as_mut() else {
        return;
    };
    if d.busy {
        return;
    }
    d.error = None;
    d.busy = true;
    let (year, target) = (
        s.admin.forms.conclude.year,
        s.admin.forms.conclude.target.clone(),
    );
    let api = s.api.clone();
    s.admin.run(&api, move |api| {
        Outcome::ConcludeSent(api.admin_send_conclude(year, &target))
    });
}

// ---------------------------------------------------------------- the server's rule

/// The switch "Cần đăng nhập để nghe nhạc": shown as chosen at once, saved on the server.
pub fn save_rule(s: &mut State, on: bool) {
    s.admin.forms.saving = Some(on);
    let api = s.api.clone();
    s.admin.run(&api, move |api| {
        Outcome::RuleSaved(on, api.admin_save_settings(on))
    });
}

// ---------------------------------------------------------------- poll

/// Runs at the start of a frame: follows the account and the tab, asks for what the tab
/// shows, takes what workers finished. True when something shown changed.
pub fn poll(s: &mut State, tx: &mut Tx) -> bool {
    let mut changed = false;

    let who = admin_id(s);
    if who != s.admin.user {
        let (inbox, waker) = (s.admin.inbox.clone(), s.admin.waker.take());
        s.admin = Admin {
            user: who,
            inbox,
            waker,
            ..Admin::default()
        };
        changed = true;
    }

    let arrived: Vec<(String, Outcome)> = s
        .admin
        .inbox
        .lock()
        .map(|mut list| std::mem::take(&mut *list))
        .unwrap_or_default();
    for (from, outcome) in arrived {
        // An answer for an account that is no longer signed in here.
        if s.admin.user.as_deref() == Some(from.as_str()) {
            take(s, outcome);
            changed = true;
        }
    }

    let tab = match (&s.route, &s.admin.user) {
        (Route::Admin(tab), Some(_)) => Some(*tab),
        _ => None,
    };
    let opened = tab != s.admin.shown;
    if opened {
        // The page's own state goes with the tab, as a component's does; the answers stay.
        s.admin.forms = Forms::default();
        s.admin.shown = tab;
        changed = true;
    }
    if let Some(tab) = tab {
        ask_what_is_due(s, tab, opened);
        if s.admin.forms.refreshing && !s.admin.dashboard.fetching && !s.admin.users.fetching {
            s.admin.forms.refreshing = false;
            changed = true;
        }
        if tab == Tab::Server && s.window_active {
            keep_figures_current(s, tx);
        }
    }
    changed
}

/// The server's host and audio figures, asked again every few seconds while they show.
fn keep_figures_current(s: &mut State, tx: &mut Tx) {
    let mut next: Option<Duration> = None;
    for (which, every) in [
        (Dataset::Health, HEALTH_EVERY),
        (Dataset::Audio, AUDIO_EVERY),
    ] {
        let wait = match which {
            Dataset::Health => s.admin.health.tick(every),
            _ => s.admin.audio.tick(every),
        };
        // Nothing to wait for while it is on its way: its answer wakes the page.
        let Some(left) = wait else { continue };
        let left = if left.is_zero() {
            fetch(s, which);
            every
        } else {
            left
        };
        next = Some(next.map_or(left, |n| n.min(left)));
    }
    if let Some(left) = next {
        tx.wake_after(left);
    }
}

fn take(s: &mut State, outcome: Outcome) {
    match outcome {
        Outcome::Dashboard(r) => s.admin.dashboard.finish(r),
        Outcome::Users(r) => s.admin.users.finish(r),
        Outcome::Announcements(r) => s.admin.announcements.finish(r),
        Outcome::Recipients(r) => s.admin.recipients.finish(r),
        Outcome::Health(r) => s.admin.health.finish(r),
        Outcome::Audio(r) => s.admin.audio.finish(r),
        Outcome::Settings(r) => s.admin.settings.finish(r),
        Outcome::Created(label, result) => match result {
            Ok(_) => {
                s.admin.invalidate();
                s.admin.forms.dialog = None;
                s.toast.show(format!("Đã tạo tài khoản {label}"));
            }
            Err(e) => settle(s, Some(said(&e))),
        },
        Outcome::Edited(result) => match result {
            Ok(()) => {
                s.admin.invalidate();
                s.admin.forms.dialog = None;
                s.toast.show("Đã lưu thay đổi");
            }
            Err(e) => settle(s, Some(said(&e))),
        },
        Outcome::PasswordSet(name, result) => match result {
            Ok(()) => {
                s.admin.forms.dialog = None;
                s.toast.show(format!("Đã đặt mật khẩu mới cho {name}"));
            }
            Err(e) => settle(s, Some(said(&e))),
        },
        Outcome::UserDeleted(name, result) => match result {
            Ok(()) => {
                s.admin.invalidate();
                s.admin.forms.dialog = None;
                s.toast.show(format!("Đã xóa {name}"));
            }
            Err(e) => settle(s, Some(said(&e))),
        },
        Outcome::Approved(id, name, result) => {
            card(s, &id).approving = false;
            match result {
                Ok(()) => {
                    s.admin.invalidate();
                    s.toast.show(format!("Đã duyệt {name}"));
                }
                Err(e) => card(s, &id).error = Some(said(&e)),
            }
        }
        Outcome::Refused(id, name, result) => {
            card(s, &id).refusing = false;
            match result {
                Ok(()) => {
                    card(s, &id).reason = None;
                    s.admin.invalidate();
                    s.toast.show(format!("Đã từ chối {name}"));
                }
                Err(e) => card(s, &id).error = Some(said(&e)),
            }
        }
        Outcome::NoticeSent(everyone, result) => {
            let c = &mut s.admin.forms.composer;
            c.busy = false;
            match result {
                Ok(()) => {
                    c.title = TextEdit::default();
                    c.message = TextEdit::default();
                    c.level = Level::Info;
                    c.maintenance = false;
                    s.admin.announcements.stale = true;
                    s.toast.show(if everyone {
                        "Đã gửi thông báo tới mọi người"
                    } else {
                        "Đã gửi thông báo"
                    });
                }
                Err(e) => c.error = Some(said(&e)),
            }
        }
        Outcome::NoticeSaved(result) => match result {
            Ok(()) => {
                s.admin.announcements.stale = true;
                s.admin.forms.dialog = None;
                s.toast.show("Đã lưu thông báo");
            }
            Err(e) => settle(s, Some(said(&e))),
        },
        Outcome::NoticeToggled(id, result) => {
            s.admin.forms.toggling.remove(&id);
            match result {
                Ok(()) => s.admin.announcements.stale = true,
                Err(e) => {
                    s.admin.forms.notice_errors.insert(id, said(&e));
                }
            }
        }
        Outcome::NoticeDeleted(result) => match result {
            Ok(()) => {
                s.admin.announcements.stale = true;
                s.admin.forms.dialog = None;
                s.toast.show("Đã xóa thông báo");
            }
            Err(e) => settle(s, Some(said(&e))),
        },
        Outcome::ConcludeSent(result) => match result {
            Ok(sent) => {
                s.admin.forms.dialog = None;
                s.admin.announcements.stale = true;
                s.toast.show(format!(
                    "Đã gửi Musify Conclude tới {} người",
                    crate::account::model::format_count(sent)
                ));
            }
            Err(e) => settle(s, Some(said(&e))),
        },
        Outcome::RuleSaved(wanted, result) => {
            if s.admin.forms.saving == Some(wanted) {
                s.admin.forms.saving = None;
            }
            match result {
                Ok(saved) => {
                    s.admin.settings.data = Some(saved);
                    s.admin.settings.error = None;
                    s.account.options.listen_requires_account = saved;
                    s.toast.show(if saved {
                        "Từ giờ cần đăng nhập để nghe nhạc"
                    } else {
                        "Ai cũng nghe được, không cần đăng nhập"
                    });
                }
                Err(_) => s.toast.show("Không lưu được thay đổi"),
            }
        }
    }
}

/// The open dialog got its answer.
fn settle(s: &mut State, error: Option<String>) {
    if let Some(dialog) = s.admin.forms.dialog.as_mut() {
        dialog.settle(error);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn failure() -> ApiError {
        ApiError {
            status: 500,
            message: "Máy chủ đang gặp sự cố.".into(),
            code: None,
        }
    }

    #[test]
    fn an_answer_is_asked_for_once_then_kept() {
        let mut q = Query::<u32>::default();
        assert!(q.pending());
        assert!(q.due(false));
        q.begin();
        // On its way: not asked again, not even by a tab that opens.
        assert!(!q.due(false) && !q.due(true));
        q.finish(Ok(7));
        assert!(!q.pending());
        assert_eq!(q.data, Some(7));
        assert!(!q.due(false) && !q.due(true));
    }

    #[test]
    fn a_change_makes_it_stale_and_it_is_asked_again_at_once() {
        let mut q = Query::<u32>::default();
        q.begin();
        q.finish(Ok(1));
        q.stale = true;
        assert!(q.due(false));
        q.begin();
        assert!(!q.stale);
    }

    #[test]
    fn a_failure_is_asked_again_only_when_the_tab_opens() {
        let mut q = Query::<u32>::default();
        q.begin();
        q.finish(Err(failure()));
        assert!(!q.pending());
        assert_eq!(q.error.as_deref(), Some("Máy chủ đang gặp sự cố."));
        // Staying on the page does not ask again and again.
        assert!(!q.due(false));
        assert!(q.due(true));
        q.begin();
        q.finish(Ok(3));
        assert_eq!(q.error, None);
    }

    #[test]
    fn an_old_answer_is_asked_again_when_a_tab_opens_not_while_it_stays() {
        let mut q = Query::<u32>::default();
        q.begin();
        q.finish(Ok(1));
        if let Some(long_ago) = Instant::now().checked_sub(STALE + Duration::from_secs(1)) {
            q.asked = Some(long_ago);
            assert!(!q.due(false));
            assert!(q.due(true));
        }
    }

    #[test]
    fn the_servers_figures_wait_out_their_interval() {
        let mut q = Query::<u32>::default();
        assert_eq!(q.tick(HEALTH_EVERY), None);
        q.begin();
        assert_eq!(q.tick(HEALTH_EVERY), None);
        q.finish(Ok(1));
        let left = q.tick(HEALTH_EVERY).unwrap();
        assert!(left > Duration::from_secs(9) && left <= HEALTH_EVERY);
        if let Some(long_ago) = Instant::now().checked_sub(HEALTH_EVERY) {
            q.asked = Some(long_ago);
            assert_eq!(q.tick(HEALTH_EVERY), Some(Duration::ZERO));
        }
    }

    #[test]
    fn every_tab_counts_the_waiting_sign_ups_so_it_asks_for_the_accounts() {
        for tab in Tab::ALL {
            assert!(tab.wants().contains(&Dataset::Users), "{tab:?}");
        }
        assert!(Tab::Server.wants().contains(&Dataset::Health));
        assert!(Tab::Overview.wants().contains(&Dataset::Dashboard));
    }

    #[test]
    fn a_busy_dialog_is_settled_by_its_answer() {
        let mut dialog = Dialog::Conclude(ConfirmConclude {
            busy: true,
            error: None,
        });
        assert!(dialog.busy());
        dialog.settle(Some("Không gửi được.".into()));
        assert!(!dialog.busy());
        let Dialog::Conclude(d) = &dialog else {
            unreachable!()
        };
        assert_eq!(d.error.as_deref(), Some("Không gửi được."));
        assert!(dialog.edit(Field::Name).is_none());
    }

    #[test]
    fn a_dialog_hands_out_only_the_fields_it_has() {
        let mut password = Dialog::Password(Box::new(SetPassword {
            user: model::parse_user(&serde_json::json!({ "id": "u" })).unwrap(),
            password: TextEdit::default(),
            again: TextEdit::default(),
            busy: false,
            error: None,
        }));
        assert!(password.edit(Field::Password).is_some());
        assert!(password.edit(Field::Again).is_some());
        assert!(password.edit(Field::Email).is_none());
    }
}
