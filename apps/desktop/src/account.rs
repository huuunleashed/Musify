//! Tài khoản (`apps/web/src/features/account/`, with `apps/web/src/account/store.ts`): signing
//! in, registering and resetting a password from the page; the signed-in person's picture,
//! name, password, devices and leaving; and the short confirmations the web shows as toasts.
//! The page itself is `views/account.rs`.
//!
//! Work goes to the server on workers and comes back through one inbox, taken in `poll`. Each
//! answer names the account it was asked for, so a slow one never lands on the next account.

pub mod avatar;
pub mod listening;
pub mod model;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use rune::{FileDialogOptions, TextEdit, Tx, Waker};

use crate::api::{Api, ApiError, Me, Profile, SessionRow, SignedIn, Track};
use crate::app::{Load, Route, State};
use crate::art::Size;
use crate::session;

/// How long a toast shows (`VISIBLE_MS` in `design/toast.tsx`).
const TOAST_FOR: Duration = Duration::from_millis(2600);
/// "Nhấn lần nữa để xóa số liệu" waits this long for the second press.
const CONFIRM_FOR: Duration = Duration::from_secs(4);
/// While the server cannot be reached, ask again this often (the web's `retryOffline`).
const RETRY_OFFLINE: Duration = Duration::from_secs(60);
/// The key the top tracks play under (`State::play_from`).
pub const TOP_LIST: &str = "account-top";

/// Which signed-out form shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    SignIn,
    Register,
    /// "Quên mật khẩu?", reached from the sign-in form.
    Reset,
}

#[derive(Default)]
pub struct SignInFields {
    pub id: TextEdit,
    pub password: TextEdit,
    pub error: Option<String>,
    pub busy: bool,
}

#[derive(Default)]
pub struct RegisterFields {
    pub full_name: TextEdit,
    pub email: TextEdit,
    pub password: TextEdit,
    pub note: TextEdit,
    pub error: Option<String>,
    pub busy: bool,
    /// The server's note once the request went through.
    pub sent: Option<String>,
}

#[derive(Default)]
pub struct ResetFields {
    pub email: TextEdit,
    pub code: TextEdit,
    pub password: TextEdit,
    pub again: TextEdit,
    /// The server's note once a code was sent: the second step shows.
    pub sent: Option<String>,
    pub error: Option<String>,
    pub busy: bool,
}

#[derive(Default)]
pub struct PasswordFields {
    pub current: TextEdit,
    pub next: TextEdit,
    pub again: TextEdit,
    pub problem: Option<String>,
    pub busy: bool,
}

/// The display name being changed in place.
pub struct NameEdit {
    pub edit: TextEdit,
    pub busy: bool,
}

/// "Xóa tài khoản?": the password that confirms it.
#[derive(Default)]
pub struct DeleteDialog {
    pub password: TextEdit,
    pub error: Option<String>,
    pub busy: bool,
}

/// A device signed in to the account (`DeviceSession`).
#[derive(Clone, Debug, PartialEq)]
pub struct Device {
    pub id: String,
    pub label: String,
    pub created_at: Option<i64>,
    pub last_used_at: Option<i64>,
    pub current: bool,
}

impl Device {
    fn from_row(row: SessionRow) -> Device {
        Device {
            label: model::device_label(row.user_agent.as_deref().unwrap_or("")),
            created_at: row.created_at.as_deref().and_then(model::parse_iso_ms),
            last_used_at: row.last_used_at.as_deref().and_then(model::parse_iso_ms),
            current: row.current,
            id: row.id,
        }
    }
}

/// One line of feedback at a time; a newer one replaces it.
pub struct Toast {
    pub text: String,
    pub seq: u64,
    until: Instant,
}

/// What a worker hands back. `user` is the account it was asked for.
enum Outcome {
    SignedIn(Result<SignedIn, ApiError>),
    Registered(Result<Option<String>, ApiError>),
    CodeSent(Result<Option<String>, ApiError>),
    PasswordReset(Result<Option<String>, ApiError>),
    /// The saved session checked again while the server was out of reach.
    Restored(Result<Option<SignedIn>, ApiError>),
    Profile(String, Result<Me, ApiError>),
    Devices(String, Result<Vec<SessionRow>, ApiError>),
    /// The picture's path, as the server names it; nothing when it could not say.
    Avatar(String, Option<String>),
    AvatarSet(String, Result<Option<String>, String>),
    AvatarRemoved(String, Result<(), ApiError>),
    Renamed(String, Result<Me, ApiError>),
    PasswordChanged(String, Result<u64, ApiError>),
    DeviceEnded(String, Result<(), ApiError>),
    OthersEnded(String, Result<u64, ApiError>),
    Deleted(String, Result<(), ApiError>),
}

#[derive(Default)]
pub struct AccountPage {
    pub mode: Mode,
    pub sign_in: SignInFields,
    pub register: RegisterFields,
    pub reset: ResetFields,
    pub profile: Load<Profile>,
    pub devices: Load<Vec<Device>>,
    /// Where the signed-in person's picture is served, once the server has said there is one.
    pub avatar: Option<String>,
    pub avatar_busy: bool,
    /// The picture last asked of the artwork cache.
    avatar_asked: Option<String>,
    pub name: Option<NameEdit>,
    pub password: PasswordFields,
    /// A device being signed out, or all the others: the buttons wait.
    pub ending: bool,
    pub ending_others: bool,
    pub delete: Option<DeleteDialog>,
    /// "Xóa số liệu" waiting for its second press, until then.
    pub clearing: Option<Instant>,
    pub toast: Option<Toast>,
    /// The account the parts above belong to.
    user: Option<String>,
    /// Whether the page was open at the last poll, and showed the signed-in account.
    open: bool,
    shown: bool,
    /// When to check the saved session again while offline.
    retry_at: Option<Instant>,
    restoring: bool,
    toasts: u64,
    inbox: Arc<Mutex<Vec<Outcome>>>,
    waker: Option<Waker>,
}

impl AccountPage {
    pub fn setup(&mut self, waker: Waker) {
        self.waker = Some(waker);
    }

    /// Runs `work` on a worker; its outcome comes back through `poll`.
    fn run(&self, api: &Api, work: impl FnOnce(Api) -> Outcome + Send + 'static) {
        let (api, inbox, waker) = (api.clone(), self.inbox.clone(), self.waker.clone());
        let _ = rune::task::spawn("musify-account", move || {
            let outcome = work(api);
            if let Ok(mut list) = inbox.lock() {
                list.push(outcome);
            }
            if let Some(w) = &waker {
                w();
            }
        });
    }

    /// A short confirmation at the top of the window (`toast`).
    pub fn toast(&mut self, text: impl Into<String>) {
        self.toasts += 1;
        self.toast = Some(Toast {
            text: text.into(),
            seq: self.toasts,
            until: Instant::now() + TOAST_FOR,
        });
    }

    /// Whether "Xóa số liệu" is waiting for its second press.
    pub fn confirming_clear(&self) -> bool {
        self.clearing.is_some_and(|until| Instant::now() < until)
    }

    /// Forgets what belonged to the account that was signed in.
    fn forget_account(&mut self) {
        self.profile = Load::Idle;
        self.devices = Load::Idle;
        self.avatar = None;
        self.avatar_busy = false;
        self.name = None;
        self.password = PasswordFields::default();
        self.ending = false;
        self.ending_others = false;
        self.delete = None;
        self.shown = false;
    }

    fn mine(&self, user: &str) -> bool {
        self.user.as_deref() == Some(user)
    }
}

fn user_id(s: &State) -> Option<String> {
    s.account
        .user
        .as_ref()
        .map(|u| u.id.clone())
        .filter(|id| !id.is_empty())
}

/// The message of a failure, or `fallback` when the server gave none (`message` in `ui.tsx`).
fn message(e: &ApiError, fallback: &str) -> String {
    if e.message.is_empty() {
        fallback.to_owned()
    } else {
        e.message.clone()
    }
}

// ---------------------------------------------------------------- signed out

/// Switches the signed-out form. Each form starts empty, as the web's remounted forms do.
pub fn show_mode(s: &mut State, mode: Mode) {
    let page = &mut s.account_page;
    if page.mode == mode {
        return;
    }
    page.mode = mode;
    page.sign_in = SignInFields::default();
    page.register = RegisterFields::default();
    page.reset = ResetFields::default();
}

pub fn submit_sign_in(s: &mut State) {
    let form = &mut s.account_page.sign_in;
    if form.busy {
        return;
    }
    let id = form.id.text.trim().to_owned();
    let password = form.password.text.clone();
    if id.is_empty() || password.is_empty() {
        form.error = Some("Nhập email (hoặc tên chủ máy chủ) và mật khẩu.".into());
        return;
    }
    form.error = None;
    form.busy = true;
    s.account_page.run(&s.api, move |api| {
        Outcome::SignedIn(api.login(&id, &password).inspect(|signed| {
            if let Some(c) = &signed.cookie {
                session::save(api.origin(), c);
            }
        }))
    });
}

pub fn submit_register(s: &mut State) {
    let form = &mut s.account_page.register;
    if form.busy {
        return;
    }
    let (name, email, password, note) = (
        form.full_name.text.trim().to_owned(),
        form.email.text.trim().to_owned(),
        form.password.text.clone(),
        form.note.text.trim().to_owned(),
    );
    if let Some(problem) = model::registration_problem(&name, &email, &password) {
        form.error = Some(problem);
        return;
    }
    form.error = None;
    form.busy = true;
    s.account_page.run(&s.api, move |api| {
        Outcome::Registered(api.register_request(&email, &name, &password, &note))
    });
}

/// "Gửi mã xác nhận": the first step of a reset.
pub fn ask_reset_code(s: &mut State) {
    let form = &mut s.account_page.reset;
    if form.busy {
        return;
    }
    let email = form.email.text.trim().to_owned();
    if !model::valid_email(&email) {
        form.error = Some("Nhập một địa chỉ e-mail hợp lệ.".into());
        return;
    }
    form.error = None;
    form.busy = true;
    s.account_page.run(&s.api, move |api| {
        Outcome::CodeSent(api.forgot_password(&email))
    });
}

/// "Đặt mật khẩu mới": the code and the new password.
pub fn confirm_reset(s: &mut State) {
    let form = &mut s.account_page.reset;
    if form.busy {
        return;
    }
    let (email, code, password) = (
        form.email.text.trim().to_owned(),
        form.code.text.trim().to_owned(),
        form.password.text.clone(),
    );
    if let Some(problem) = model::reset_problem(&code, &password, &form.again.text) {
        form.error = Some(problem);
        return;
    }
    form.error = None;
    form.busy = true;
    s.account_page.run(&s.api, move |api| {
        Outcome::PasswordReset(api.reset_password(&email, &code, &password))
    });
}

/// "Gửi lại mã hoặc dùng e-mail khác": back to the first step, the address kept.
pub fn reset_again(s: &mut State) {
    let form = &mut s.account_page.reset;
    form.sent = None;
    form.error = None;
}

/// Keeps a code field to its six digits as it is typed.
pub fn filter_code(s: &mut State) {
    let edit = &mut s.account_page.reset.code;
    let digits = model::code_digits(&edit.text);
    edit.amend_text(digits);
}

// ---------------------------------------------------------------- signed in

pub fn sign_out(s: &mut State, tx: &mut Tx) {
    // The button goes with the account; focus goes nowhere, as on the web.
    tx.blur();
    s.sign_out();
    s.account_page.toast("Đã đăng xuất");
}

/// "Đặt ảnh đại diện" / "Đổi ảnh": the system's Open dialog, then the upload.
pub fn choose_picture(s: &mut State, tx: &mut Tx) {
    if s.account_page.avatar_busy {
        return;
    }
    let options = FileDialogOptions {
        title: "Chọn ảnh đại diện".into(),
        ..FileDialogOptions::default()
    }
    .filter("Ảnh", &avatar::EXTENSIONS);
    tx.open_file(options, |s: &mut State, result, _: &mut Tx| match result {
        Ok(Some(path)) => upload_picture(s, path),
        Ok(None) => {}
        Err(e) => {
            eprintln!("musify: no file dialog: {e}");
            s.account_page.toast("Không mở được hộp chọn tệp.");
        }
    });
}

fn upload_picture(s: &mut State, path: PathBuf) {
    let Some(user) = user_id(s) else { return };
    s.account_page.avatar_busy = true;
    s.account_page.run(&s.api, move |api| {
        let result = avatar::prepare_file(&path).and_then(|data_url| {
            api.put_avatar(&data_url)
                .map_err(|e| message(&e, "Không cập nhật được ảnh đại diện."))
        });
        Outcome::AvatarSet(user, result)
    });
}

pub fn remove_picture(s: &mut State) {
    let Some(user) = user_id(s) else { return };
    if s.account_page.avatar_busy {
        return;
    }
    s.account_page.avatar_busy = true;
    s.account_page.run(&s.api, move |api| {
        Outcome::AvatarRemoved(user, api.delete_avatar())
    });
}

/// The pencil: the name becomes a field holding it.
pub fn start_rename(s: &mut State, tx: &mut Tx) {
    let Some(user) = &s.account.user else { return };
    s.account_page.name = Some(NameEdit {
        edit: TextEdit::new(model::display_name(user)),
        busy: false,
    });
    tx.focus_when_shown("account-name-field", true);
}

pub fn cancel_rename(s: &mut State) {
    if s.account_page.name.as_ref().is_some_and(|n| !n.busy) {
        s.account_page.name = None;
    }
}

pub fn save_name(s: &mut State) {
    let Some(user) = user_id(s) else { return };
    let Some(edit) = s.account_page.name.as_mut() else {
        return;
    };
    if edit.busy {
        return;
    }
    let clean = edit.edit.text.trim().to_owned();
    if let Some(problem) = model::name_problem(&clean) {
        s.account_page.toast(problem);
        return;
    }
    edit.busy = true;
    s.account_page.run(&s.api, move |api| {
        Outcome::Renamed(user, api.rename(&clean))
    });
}

pub fn change_password(s: &mut State) {
    let Some(user) = user_id(s) else { return };
    let form = &mut s.account_page.password;
    if form.busy {
        return;
    }
    if let Some(problem) = model::new_password_problem(&form.next.text, &form.again.text) {
        form.problem = Some(problem);
        return;
    }
    form.problem = None;
    form.busy = true;
    let (current, next) = (form.current.text.clone(), form.next.text.clone());
    s.account_page.run(&s.api, move |api| {
        Outcome::PasswordChanged(user, api.change_password(&current, &next))
    });
}

fn load_devices(s: &mut State) {
    let Some(user) = user_id(s) else { return };
    // Devices come and go elsewhere: asked again every time, the list kept meanwhile.
    if !matches!(s.account_page.devices, Load::Ready(_)) {
        s.account_page.devices = Load::Loading;
    }
    s.account_page
        .run(&s.api, move |api| Outcome::Devices(user, api.sessions()));
}

pub fn end_device(s: &mut State, id: String) {
    let Some(user) = user_id(s) else { return };
    if s.account_page.ending {
        return;
    }
    s.account_page.ending = true;
    s.account_page.run(&s.api, move |api| {
        Outcome::DeviceEnded(user, api.end_session(&id))
    });
}

pub fn end_other_devices(s: &mut State) {
    let Some(user) = user_id(s) else { return };
    if s.account_page.ending_others {
        return;
    }
    s.account_page.ending_others = true;
    s.account_page.run(&s.api, move |api| {
        Outcome::OthersEnded(user, api.end_other_sessions())
    });
}

pub fn open_delete(s: &mut State, tx: &mut Tx) {
    s.account_page.delete = Some(DeleteDialog::default());
    tx.focus_when_shown("account-delete-password", true);
}

/// Escape, the backdrop, "Huỷ" and the close button: not while the account is being deleted.
pub fn close_delete(s: &mut State) {
    if s.account_page.delete.as_ref().is_some_and(|d| !d.busy) {
        s.account_page.delete = None;
    }
}

pub fn confirm_delete(s: &mut State) {
    let Some(user) = user_id(s) else { return };
    let Some(dialog) = s.account_page.delete.as_mut() else {
        return;
    };
    if dialog.busy || dialog.password.text.is_empty() {
        return;
    }
    dialog.busy = true;
    dialog.error = None;
    let password = dialog.password.text.clone();
    s.account_page.run(&s.api, move |api| {
        let result = api.delete_account(&password);
        if result.is_ok() {
            // The server ended every session with the account: nothing to restore next time.
            session::forget(api.origin());
        }
        Outcome::Deleted(user, result)
    });
}

/// "Xóa số liệu trên thiết bị này", pressed twice within four seconds.
pub fn clear_stats(s: &mut State) {
    if s.account_page.confirming_clear() {
        s.library.clear_stats();
        s.account_page.clearing = None;
    } else {
        s.account_page.clearing = Some(Instant::now() + CONFIRM_FOR);
    }
}

/// The lists the page plays from (`State::play_from`).
pub fn list(s: &State, key: &str) -> Option<Vec<Track>> {
    (key == TOP_LIST).then(|| {
        listening::top_tracks(&s.library.stats, listening::TOP_COUNT)
            .iter()
            .map(|stat| stat.track.to_track())
            .collect()
    })
}

// ---------------------------------------------------------------- poll

/// Runs at the start of a frame: follows the account, loads what the page shows when it
/// opens, takes what workers finished, and lets toasts go. True when something shown changed.
pub fn poll(s: &mut State, tx: &mut Tx) -> bool {
    let mut changed = false;
    let now = Instant::now();

    let user = user_id(s);
    if user != s.account_page.user {
        s.account_page.forget_account();
        s.account_page.user = user.clone();
        if let Some(id) = user {
            // The picture is asked for at once: the nav's account button shows it too.
            s.account_page.run(&s.api, move |api| {
                let path = api.avatar_path(&id).ok().flatten();
                Outcome::Avatar(id, path)
            });
        }
        changed = true;
    }

    let open = s.route == Route::Account;
    let opened = open && !s.account_page.open;
    s.account_page.open = open;
    let shown = open && s.account_page.user.is_some();
    if shown && !s.account_page.shown {
        if let Some(user) = user_id(s) {
            s.account_page
                .run(&s.api, move |api| Outcome::Profile(user, api.me()));
        }
        load_devices(s);
    }
    s.account_page.shown = shown;

    retry_offline(s, now, opened, tx);

    let arrived: Vec<Outcome> = s
        .account_page
        .inbox
        .lock()
        .map(|mut l| std::mem::take(&mut *l))
        .unwrap_or_default();
    for outcome in arrived {
        take(s, outcome, tx);
        changed = true;
    }

    // Fetched as soon as it is known: the page and the nav button show it at once.
    if s.account_page.avatar != s.account_page.avatar_asked {
        s.account_page.avatar_asked = s.account_page.avatar.clone();
        if let Some(url) = s.account_page.avatar.clone() {
            s.art.see(&url, Size::Tile);
        }
    }

    let page = &mut s.account_page;
    if let Some(toast) = &page.toast {
        if now >= toast.until {
            page.toast = None;
            changed = true;
        } else {
            tx.wake_after(toast.until - now);
        }
    }
    if let Some(until) = page.clearing {
        if now >= until {
            page.clearing = None;
            changed = true;
        } else {
            tx.wake_after(until - now);
        }
    }
    changed
}

/// While a saved session could not be checked, ask again once a minute, and at once when the
/// account page opens.
fn retry_offline(s: &mut State, now: Instant, opened: bool, tx: &mut Tx) {
    if !s.account.offline || s.account_page.restoring {
        s.account_page.retry_at = None;
        return;
    }
    let due = *s.account_page.retry_at.get_or_insert(now + RETRY_OFFLINE);
    if now < due && !opened {
        tx.wake_after(due - now);
        return;
    }
    s.account_page.restoring = true;
    s.account_page.retry_at = None;
    s.account_page.run(&s.api, |api| {
        let Some(cookie) = session::load(api.origin()) else {
            return Outcome::Restored(Ok(None));
        };
        let result = api.restore(&cookie);
        if matches!(result, Ok(None)) {
            session::forget(api.origin());
        }
        Outcome::Restored(result)
    });
}

fn take(s: &mut State, outcome: Outcome, tx: &mut Tx) {
    let origin = s.api.origin().to_owned();
    let page = &mut s.account_page;
    match outcome {
        Outcome::SignedIn(result) => {
            page.sign_in.busy = false;
            match result {
                Ok(signed) => {
                    page.sign_in = SignInFields::default();
                    page.toast("Đã đăng nhập");
                    // The form goes; focus must not land on whatever comes first after it.
                    tx.blur();
                    s.account.offline = false;
                    s.signed_in(signed);
                }
                Err(e) => page.sign_in.error = Some(message(&e, "Đăng nhập thất bại.")),
            }
        }
        Outcome::Registered(result) => {
            page.register.busy = false;
            match result {
                Ok(note) => {
                    page.register.sent = Some(note.unwrap_or_else(|| {
                        "Yêu cầu đăng ký đã được gửi. Bạn có thể đăng nhập sau khi được duyệt."
                            .into()
                    }))
                }
                Err(e) => {
                    page.register.error = Some(message(&e, "Không gửi được yêu cầu đăng ký."))
                }
            }
        }
        Outcome::CodeSent(result) => {
            page.reset.busy = false;
            match result {
                Ok(note) => {
                    page.reset.sent = Some(note.unwrap_or_else(|| "Đã gửi mã xác nhận.".into()))
                }
                Err(e) => page.reset.error = Some(message(&e, "Không gửi được mã xác nhận.")),
            }
        }
        Outcome::PasswordReset(result) => {
            page.reset.busy = false;
            match result {
                Ok(note) => {
                    page.toast(note.unwrap_or_else(|| "Đã đặt lại mật khẩu.".into()));
                    show_mode(s, Mode::SignIn);
                }
                Err(e) => page.reset.error = Some(message(&e, "Không đặt lại được mật khẩu.")),
            }
        }
        Outcome::Restored(result) => {
            page.restoring = false;
            match result {
                Ok(Some(signed)) => {
                    s.account.offline = false;
                    s.signed_in(signed);
                }
                Ok(None) => s.account.offline = false,
                Err(_) => {}
            }
        }
        Outcome::Profile(user, result) if page.mine(&user) => {
            page.profile = match result {
                Ok(me) => {
                    if let Some(path) = me.profile.as_ref().map(|p| p.avatar_url.as_deref()) {
                        page.avatar = model::picture_url(&origin, path);
                    }
                    Load::Ready(me.profile.unwrap_or_default())
                }
                Err(e) => Load::Failed(e.message),
            };
        }
        Outcome::Devices(user, result) if page.mine(&user) => {
            page.devices = match result {
                Ok(rows) => Load::Ready(rows.into_iter().map(Device::from_row).collect()),
                Err(e) => Load::Failed(message(&e, "Không tải được danh sách thiết bị.")),
            };
        }
        Outcome::Avatar(user, path) if page.mine(&user) => {
            page.avatar = model::picture_url(&origin, path.as_deref());
        }
        Outcome::AvatarSet(user, result) if page.mine(&user) => {
            page.avatar_busy = false;
            match result {
                Ok(path) => {
                    page.avatar = model::picture_url(&origin, path.as_deref());
                    page.toast("Đã đổi ảnh đại diện");
                }
                Err(problem) => page.toast(problem),
            }
        }
        Outcome::AvatarRemoved(user, result) if page.mine(&user) => {
            page.avatar_busy = false;
            match result {
                Ok(()) => {
                    page.avatar = None;
                    page.toast("Đã xóa ảnh đại diện");
                }
                Err(e) => page.toast(message(&e, "Không cập nhật được ảnh đại diện.")),
            }
        }
        Outcome::Renamed(user, result) if page.mine(&user) => match result {
            Ok(me) => {
                page.name = None;
                page.toast("Đã đổi tên hiển thị");
                if let Some(renamed) = me.user.filter(|u| u.id == user) {
                    s.account.user = Some(renamed);
                }
            }
            Err(e) => {
                if let Some(edit) = page.name.as_mut() {
                    edit.busy = false;
                }
                page.toast(message(&e, "Không đổi được tên."));
            }
        },
        Outcome::PasswordChanged(user, result) if page.mine(&user) => {
            page.password.busy = false;
            match result {
                Ok(ended) => {
                    page.password = PasswordFields::default();
                    page.toast(if ended > 0 {
                        format!("Đã đổi mật khẩu và đăng xuất {ended} thiết bị khác")
                    } else {
                        "Đã đổi mật khẩu".to_owned()
                    });
                    load_devices(s);
                }
                Err(e) => page.password.problem = Some(message(&e, "Không đổi được mật khẩu.")),
            }
        }
        Outcome::DeviceEnded(user, result) if page.mine(&user) => {
            page.ending = false;
            match result {
                Ok(()) => {
                    page.toast("Đã đăng xuất thiết bị đó");
                    load_devices(s);
                }
                Err(e) => page.toast(message(&e, "Không đăng xuất được thiết bị đó.")),
            }
        }
        Outcome::OthersEnded(user, result) if page.mine(&user) => {
            page.ending_others = false;
            match result {
                Ok(ended) => {
                    page.toast(if ended > 0 {
                        format!("Đã đăng xuất {ended} thiết bị khác")
                    } else {
                        "Không có thiết bị nào khác".to_owned()
                    });
                    load_devices(s);
                }
                Err(e) => page.toast(message(&e, "Không đăng xuất được các thiết bị khác.")),
            }
        }
        Outcome::Deleted(user, result) if page.mine(&user) => match result {
            Ok(()) => {
                page.delete = None;
                page.toast("Đã xóa tài khoản");
                s.account.user = None;
                s.account.cookie = None;
                s.api.set_token(None);
            }
            Err(e) => {
                if let Some(dialog) = page.delete.as_mut() {
                    dialog.busy = false;
                    dialog.error = Some(message(&e, "Không xóa được tài khoản."));
                }
            }
        },
        // An answer for an account that is no longer signed in here.
        _ => {}
    }
}
