//! What the admin pages show and check, as plain functions (`apps/web/src/features/admin/
//! model.ts` and `api.ts`, with the notice helpers of `apps/web/src/account/notices.ts`): the
//! server's answers read defensively, the words and figures formatted as the web's `Intl` does,
//! the checks a form makes before asking the server. Shapes are in `docs/api-contract.md`.

use serde_json::Value;

use crate::account::model::{self, MIN_PASSWORD_LENGTH, format_count, parse_iso_ms};
use crate::browse::fold_text;

// ---------------------------------------------------------------- the words

/// An account's standing (`UserStatus`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Approved,
    Pending,
    Rejected,
    Suspended,
}

impl Status {
    /// The order the status select lists them in (`STATUS_LABEL`'s keys).
    pub const ALL: [Status; 4] = [
        Status::Approved,
        Status::Pending,
        Status::Rejected,
        Status::Suspended,
    ];

    pub fn wire(self) -> &'static str {
        match self {
            Status::Approved => "approved",
            Status::Pending => "pending",
            Status::Rejected => "rejected",
            Status::Suspended => "suspended",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Status::Approved => "Hoạt động",
            Status::Pending => "Chờ duyệt",
            Status::Rejected => "Đã từ chối",
            Status::Suspended => "Tạm khóa",
        }
    }

    /// What the server says; anything it does not know is a request still waiting.
    fn read(value: &Value) -> Status {
        Status::ALL
            .into_iter()
            .find(|s| value.as_str() == Some(s.wire()))
            .unwrap_or(Status::Pending)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Admin,
    User,
}

impl Role {
    pub const ALL: [Role; 2] = [Role::User, Role::Admin];

    pub fn wire(self) -> &'static str {
        match self {
            Role::Admin => "admin",
            Role::User => "user",
        }
    }

    /// The role select's words ("Người dùng", "Quản trị viên").
    pub fn label(self) -> &'static str {
        match self {
            Role::Admin => "Quản trị viên",
            Role::User => "Người dùng",
        }
    }
}

/// How much an announcement matters (`NoticeLevel`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Info,
    Update,
    Warning,
    Urgent,
}

impl Level {
    pub const ALL: [Level; 4] = [Level::Info, Level::Update, Level::Warning, Level::Urgent];

    pub fn wire(self) -> &'static str {
        match self {
            Level::Info => "info",
            Level::Update => "update",
            Level::Warning => "warning",
            Level::Urgent => "urgent",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Level::Info => "Thông tin",
            Level::Update => "Cập nhật",
            Level::Warning => "Lưu ý",
            Level::Urgent => "Khẩn",
        }
    }

    fn read(value: &Value) -> Level {
        Level::ALL
            .into_iter()
            .find(|l| value.as_str() == Some(l.wire()))
            .unwrap_or(Level::Info)
    }
}

// ---------------------------------------------------------------- what the server sends

#[derive(Clone, Debug, PartialEq)]
pub struct ManagedUser {
    pub id: String,
    /// Empty for the owner, who signs in with a name instead.
    pub email: String,
    pub username: String,
    /// The account named by `ADMIN_USERNAME`: cannot be deleted, demoted or suspended.
    pub is_owner: bool,
    pub full_name: String,
    pub role: Role,
    pub status: Status,
    /// What they wrote when asking for an account.
    pub note: String,
    pub reject_reason: String,
    pub created_at: Option<i64>,
    pub last_sign_in_at: Option<i64>,
    /// The picture's path on the server (`/api/avatars/<id>?v=…`), never another site's.
    pub avatar: Option<String>,
    pub total_plays: u64,
    pub distinct_songs: u64,
    pub total_hours: f64,
    pub last_played_at: Option<i64>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Summary {
    pub total_users: u64,
    pub approved_users: u64,
    pub pending_requests: u64,
    pub rejected_requests: u64,
    pub total_plays: u64,
    pub distinct_songs: u64,
    pub total_hours: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Dashboard {
    pub synced_at: Option<i64>,
    pub summary: Summary,
    /// Most plays first.
    pub listeners: Vec<ManagedUser>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Announcement {
    pub id: String,
    pub title: String,
    pub message: String,
    pub level: Level,
    /// `None` for everyone.
    pub target_user_id: Option<String>,
    pub is_active: bool,
    pub created_by: String,
    pub created_at: Option<i64>,
    pub read_count: u64,
}

/// An approved account an admin can send Conclude to (`ConcludeRecipient`).
#[derive(Clone, Debug, PartialEq)]
pub struct Recipient {
    pub id: String,
    pub full_name: String,
    pub email: String,
    pub total_plays: u64,
}

static NULL: Value = Value::Null;

fn field<'a>(value: &'a Value, key: &str) -> &'a Value {
    value.get(key).unwrap_or(&NULL)
}

fn text(value: &Value) -> String {
    value.as_str().unwrap_or("").to_owned()
}

/// A figure the server counts: finite and above zero, else zero (`count`).
fn count(value: &Value) -> f64 {
    value
        .as_f64()
        .filter(|n| n.is_finite() && *n > 0.0)
        .unwrap_or(0.0)
}

fn whole(value: &Value) -> u64 {
    count(value) as u64
}

fn time(value: &Value) -> Option<i64> {
    value.as_str().and_then(parse_iso_ms)
}

/// A picture path only when it is one the server serves (`pictureUrl`).
fn picture(value: &Value) -> Option<String> {
    value
        .as_str()
        .filter(|path| path.starts_with("/api/avatars/"))
        .map(str::to_owned)
}

/// A user row from `/admin/users`, or a per-user row from `/admin/dashboard` (which names the
/// user `userId`).
pub fn parse_user(raw: &Value) -> Option<ManagedUser> {
    let id = match text(field(raw, "id")) {
        id if !id.is_empty() => id,
        _ => text(field(raw, "userId")),
    };
    if id.is_empty() {
        return None;
    }
    Some(ManagedUser {
        id,
        email: text(field(raw, "email")),
        username: text(field(raw, "username")),
        is_owner: field(raw, "isOwner").as_bool() == Some(true),
        full_name: text(field(raw, "fullName")),
        role: if field(raw, "role").as_str() == Some("admin") {
            Role::Admin
        } else {
            Role::User
        },
        status: Status::read(field(raw, "status")),
        note: text(field(raw, "note")),
        reject_reason: text(field(raw, "rejectReason")),
        created_at: time(field(raw, "createdAt")),
        last_sign_in_at: time(field(raw, "lastSignInAt")),
        avatar: picture(field(raw, "avatarUrl")),
        total_plays: whole(field(raw, "totalPlays")),
        distinct_songs: whole(field(raw, "distinctSongs")),
        total_hours: count(field(raw, "totalHours")),
        last_played_at: time(field(raw, "lastPlayedAt")),
    })
}

pub fn parse_users(raw: &Value) -> Vec<ManagedUser> {
    list(raw, "users").filter_map(parse_user).collect()
}

fn list<'a>(raw: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
    field(raw, key).as_array().into_iter().flatten()
}

pub fn parse_dashboard(raw: &Value) -> Dashboard {
    let summary = field(raw, "summary");
    Dashboard {
        synced_at: time(field(raw, "syncedAt")),
        summary: Summary {
            total_users: whole(field(summary, "totalUsers")),
            approved_users: whole(field(summary, "approvedUsers")),
            pending_requests: whole(field(summary, "pendingRequests")),
            rejected_requests: whole(field(summary, "rejectedRequests")),
            total_plays: whole(field(summary, "totalPlays")),
            distinct_songs: whole(field(summary, "distinctSongs")),
            total_hours: count(field(summary, "totalHours")),
        },
        listeners: list(raw, "perUserStats").filter_map(parse_user).collect(),
    }
}

pub fn parse_announcement(raw: &Value) -> Option<Announcement> {
    let id = text(field(raw, "id"));
    if id.is_empty() {
        return None;
    }
    let target = text(field(raw, "targetUserId"));
    Some(Announcement {
        id,
        title: text(field(raw, "title")),
        message: text(field(raw, "message")),
        level: Level::read(field(raw, "level")),
        target_user_id: (!target.is_empty()).then_some(target),
        is_active: field(raw, "isActive").as_bool() != Some(false),
        created_by: text(field(raw, "createdBy")),
        created_at: time(field(raw, "createdAt")),
        read_count: whole(field(raw, "readCount")),
    })
}

pub fn parse_announcements(raw: &Value) -> Vec<Announcement> {
    list(raw, "announcements")
        .filter_map(parse_announcement)
        .collect()
}

/// `availableUsers` of the Conclude preview: whom a Conclude can go to.
pub fn parse_recipients(raw: &Value) -> Vec<Recipient> {
    list(raw, "availableUsers")
        .filter_map(parse_user)
        .map(|user| Recipient {
            id: user.id,
            full_name: user.full_name,
            email: user.email,
            total_plays: user.total_plays,
        })
        .collect()
}

// ---------------------------------------------------------------- the server's health

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Condition {
    Healthy,
    Warning,
    Critical,
}

impl Condition {
    pub fn label(self) -> &'static str {
        match self {
            Condition::Healthy => "Ổn định",
            Condition::Warning => "Cần để ý",
            Condition::Critical => "Quá tải",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Disk {
    pub mount: String,
    pub total_bytes: f64,
    pub used_bytes: f64,
    pub used_percent: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Rooms {
    pub total: u64,
    pub public: u64,
    pub listeners: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Health {
    pub status: Condition,
    pub warnings: Vec<String>,
    pub collected_at: Option<i64>,
    pub host_runtime: String,
    pub host_uptime_sec: f64,
    pub cpu_model: String,
    pub cpu_cores: u64,
    pub cpu_percent: f64,
    pub memory_total: f64,
    pub memory_used: f64,
    pub memory_percent: f64,
    pub disks: Vec<Disk>,
    pub temperature_c: Option<f64>,
    pub process_uptime_sec: f64,
    pub rss_bytes: f64,
    pub scheduler_lag_ms: f64,
    /// The last five minutes: CPU and memory in percent.
    pub history: Vec<(f64, f64)>,
    pub rooms: Option<Rooms>,
}

/// A number that may be anything or nothing: zero unless it is finite (`num`).
fn num(value: &Value) -> f64 {
    value.as_f64().filter(|n| n.is_finite()).unwrap_or(0.0)
}

pub fn parse_health(raw: &Value) -> Health {
    let (host, cpu, memory) = (field(raw, "host"), field(raw, "cpu"), field(raw, "memory"));
    let (thermals, process) = (field(raw, "thermals"), field(raw, "process"));
    let rooms = field(field(raw, "services"), "rooms");
    Health {
        status: match field(raw, "status").as_str() {
            Some("critical") => Condition::Critical,
            Some("warning") => Condition::Warning,
            _ => Condition::Healthy,
        },
        warnings: list(raw, "warnings")
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect(),
        collected_at: time(field(raw, "collectedAt")),
        host_runtime: text(field(host, "runtime")),
        host_uptime_sec: num(field(host, "uptimeSec")),
        cpu_model: text(field(cpu, "model")),
        cpu_cores: num(field(cpu, "cores")) as u64,
        cpu_percent: num(field(cpu, "usagePercent")),
        memory_total: num(field(memory, "totalBytes")),
        memory_used: num(field(memory, "usedBytes")),
        memory_percent: num(field(memory, "usedPercent")),
        disks: list(raw, "disks")
            .map(|disk| Disk {
                mount: text(field(disk, "mount")),
                total_bytes: num(field(disk, "totalBytes")),
                used_bytes: num(field(disk, "usedBytes")),
                used_percent: num(field(disk, "usedPercent")),
            })
            .collect(),
        temperature_c: (field(thermals, "available").as_bool() == Some(true))
            .then(|| {
                field(thermals, "primaryTempC")
                    .as_f64()
                    .filter(|t| t.is_finite())
            })
            .flatten(),
        process_uptime_sec: num(field(process, "uptimeSec")),
        rss_bytes: num(field(process, "rssBytes")),
        scheduler_lag_ms: num(field(process, "schedulerLagMs")),
        history: list(raw, "history")
            .map(|point| {
                (
                    num(field(point, "cpuPercent")),
                    num(field(point, "ramPercent")),
                )
            })
            .collect(),
        rooms: rooms.get("totalRooms").map(|_| Rooms {
            total: whole(field(rooms, "totalRooms")),
            public: whole(field(rooms, "publicRooms")),
            listeners: whole(field(rooms, "totalListeners")),
        }),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Audio {
    pub tracks: u64,
    pub bytes: f64,
    pub max_bytes: f64,
    pub downloading: u64,
    pub yt_dlp_found: bool,
    pub yt_dlp_path: Option<String>,
    pub yt_dlp_version: Option<String>,
    pub data_dir: String,
    pub uptime_seconds: f64,
}

pub fn parse_audio(raw: &Value) -> Audio {
    let (cache, yt_dlp) = (field(raw, "cache"), field(raw, "ytDlp"));
    let some = |value: &Value| Some(text(value)).filter(|s| !s.is_empty());
    Audio {
        tracks: num(field(cache, "tracks")) as u64,
        bytes: num(field(cache, "bytes")),
        max_bytes: num(field(cache, "maxBytes")),
        downloading: num(field(cache, "downloading")) as u64,
        yt_dlp_found: field(yt_dlp, "found").as_bool() == Some(true),
        yt_dlp_path: some(field(yt_dlp, "path")),
        yt_dlp_version: some(field(yt_dlp, "version")),
        data_dir: text(field(raw, "dataDir")),
        uptime_seconds: num(field(raw, "uptimeSeconds")),
    }
}

/// The rule an admin can change: audio only for signed-in listeners (`ServerSettings`).
pub fn parse_listen_requires_account(raw: &Value) -> bool {
    field(raw, "listenRequiresAccount").as_bool() != Some(false)
}

/// The line of a figure's last five minutes in a 240 × 48 box, and the area under it: the
/// points of `<polyline>`s as path data (`Trace`). Nothing to draw under two points.
pub fn trace_paths(values: &[f64]) -> Option<(String, String)> {
    const WIDTH: f64 = 240.0;
    const HEIGHT: f64 = 48.0;
    if values.len() < 2 {
        return None;
    }
    let step = WIDTH / (values.len() - 1) as f64;
    let points: Vec<String> = values
        .iter()
        .enumerate()
        .map(|(i, v)| {
            format!(
                "{:.1} {:.1}",
                i as f64 * step,
                HEIGHT - (v / 100.0) * HEIGHT
            )
        })
        .collect();
    let line = format!("M{}", points.join("L"));
    let area = format!("M0 {HEIGHT}L{}L{WIDTH} {HEIGHT}Z", points.join("L"));
    Some((line, area))
}

// ---------------------------------------------------------------- names and search

/// Name to show for an account: the full name, else the start of the e-mail address.
pub fn name_of(user: &ManagedUser) -> String {
    let full = user.full_name.trim();
    if !full.is_empty() {
        return full.to_owned();
    }
    match user.email.split('@').next() {
        Some(start) if !start.is_empty() => start.to_owned(),
        _ => "Chưa đặt tên".to_owned(),
    }
}

/// The line under the name: the address, or the sign-in name of the owner.
pub fn address_of(user: &ManagedUser) -> String {
    if !user.email.is_empty() {
        user.email.clone()
    } else if !user.username.is_empty() {
        format!("Đăng nhập bằng tên: {}", user.username)
    } else {
        String::new()
    }
}

/// Whether a user matches what was typed, ignoring case and accents ("huu" finds "Hữu").
pub fn matches_search(user: &ManagedUser, query: &str) -> bool {
    let wanted = fold_text(query.trim());
    if wanted.is_empty() {
        return true;
    }
    fold_text(&format!(
        "{} {} {}",
        user.full_name, user.email, user.username
    ))
    .contains(&wanted)
}

/// How many sign-ups wait, for the tab that deals with them.
pub fn pending_count(users: &[ManagedUser]) -> usize {
    users
        .iter()
        .filter(|user| user.status == Status::Pending)
        .count()
}

// ---------------------------------------------------------------- the requests' filter

/// Which requests the "Duyệt đăng ký" list shows (`Filter`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Filter {
    #[default]
    Pending,
    Rejected,
    Approved,
    All,
}

impl Filter {
    pub const EVERY: [Filter; 4] = [
        Filter::Pending,
        Filter::Rejected,
        Filter::Approved,
        Filter::All,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Filter::Pending => "Chờ duyệt",
            Filter::Rejected => "Đã từ chối",
            Filter::Approved => "Đã duyệt",
            Filter::All => "Tất cả",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Filter::Pending => "pending",
            Filter::Rejected => "rejected",
            Filter::Approved => "approved",
            Filter::All => "all",
        }
    }

    pub fn admits(self, status: Status) -> bool {
        match self {
            Filter::Pending => status == Status::Pending,
            Filter::Rejected => status == Status::Rejected,
            Filter::Approved => status == Status::Approved,
            Filter::All => true,
        }
    }

    pub fn count(self, users: &[ManagedUser]) -> usize {
        users.iter().filter(|u| self.admits(u.status)).count()
    }
}

// ---------------------------------------------------------------- editing an account

/// Only what differs, as the PATCH takes it: unset fields are not sent.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UserChanges {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub full_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<&'static str>,
}

/// The form's values, for comparing with the account as it is.
#[derive(Clone, Debug, PartialEq)]
pub struct UserFields {
    pub full_name: String,
    pub email: String,
    pub role: Role,
    pub status: Status,
}

impl UserFields {
    pub fn of(user: &ManagedUser) -> UserFields {
        UserFields {
            full_name: user.full_name.clone(),
            email: user.email.clone(),
            role: user.role,
            status: user.status,
        }
    }
}

/// What to send for an edit: the owner has no address to send back, and an account that is
/// the owner or the admin's own keeps its role and status whatever the form says (`EditDialog`).
pub fn user_changes(
    before: &UserFields,
    after: &UserFields,
    owner: bool,
    fixed_access: bool,
) -> UserChanges {
    let name = after.full_name.trim();
    let email = after.email.trim();
    UserChanges {
        full_name: (name != before.full_name).then(|| name.to_owned()),
        email: (!owner && email != before.email).then(|| email.to_owned()),
        role: (!fixed_access && after.role != before.role).then(|| after.role.wire()),
        status: (!fixed_access && after.status != before.status).then(|| after.status.wire()),
    }
}

/// First problem with the "Thêm tài khoản" form, in the order the fields appear.
pub fn create_problem(email: &str, password: &str) -> Option<String> {
    if !model::valid_email(email.trim()) {
        return Some("Nhập một địa chỉ e-mail hợp lệ.".into());
    }
    if password.chars().count() < MIN_PASSWORD_LENGTH {
        return Some(format!("Mật khẩu cần ít nhất {MIN_PASSWORD_LENGTH} ký tự."));
    }
    None
}

/// The "Đặt mật khẩu mới" checks.
pub fn password_problem(password: &str, again: &str) -> Option<String> {
    if password.chars().count() < MIN_PASSWORD_LENGTH {
        return Some(format!("Mật khẩu cần ít nhất {MIN_PASSWORD_LENGTH} ký tự."));
    }
    if password != again {
        return Some("Hai lần nhập không khớp nhau.".into());
    }
    None
}

// ---------------------------------------------------------------- announcements

pub const MAINTENANCE_TAG: &str = "[[maintenance]]";

/// Where a maintenance tag (`[[maintenance]]` or `[[maintenance:lock]]`, any case) starts in
/// `text`, and where it ends.
fn find_tag(text: &str, from: usize) -> Option<(usize, usize)> {
    // ASCII lower-casing keeps every byte offset.
    let lower = text.to_ascii_lowercase();
    let start = from + lower.get(from..)?.find("[[maintenance")?;
    let rest = &lower[start + "[[maintenance".len()..];
    let tail = if rest.starts_with(":lock]]") {
        ":lock]]".len()
    } else if rest.starts_with("]]") {
        "]]".len()
    } else {
        // Not a tag after all: look further on.
        return find_tag(text, start + 1);
    };
    Some((start, start + "[[maintenance".len() + tail))
}

pub fn is_maintenance(title: &str, message: &str) -> bool {
    find_tag(&format!("{title}\n{message}"), 0).is_some()
}

/// The text with every tag, and the spaces after it, taken out (`withoutTags`).
pub fn without_tags(text: &str) -> String {
    let mut out = String::new();
    let mut from = 0;
    while let Some((start, end)) = find_tag(text, from) {
        out.push_str(&text[from..start]);
        from = end + (text[end..].len() - text[end..].trim_start().len());
    }
    out.push_str(&text[from..]);
    out.trim().to_owned()
}

/// The title to show: tags removed, and a fallback for a maintenance notice without one.
pub fn notice_title(title: &str, message: &str) -> String {
    let shown = without_tags(title);
    if !shown.is_empty() {
        shown
    } else if is_maintenance(title, message) {
        "Hệ thống đang bảo trì".to_owned()
    } else {
        "Thông báo".to_owned()
    }
}

/// Marks a title as a maintenance notice (once, however often it is called).
pub fn mark_maintenance(title: &str) -> String {
    format!("{MAINTENANCE_TAG} {}", without_tags(title))
        .trim()
        .to_owned()
}

/// Who an announcement went to: everyone, or the account named, or "một người" once that
/// account is gone (`recipient` in `Announcements.tsx`).
pub fn recipient_label(item: &Announcement, name_of_target: Option<&str>) -> String {
    match &item.target_user_id {
        None => "Mọi người".to_owned(),
        Some(_) => format!("Gửi {}", name_of_target.unwrap_or("một người")),
    }
}

// ---------------------------------------------------------------- Conclude

/// From this year back to the first the server could have plays for (`yearChoices`).
pub fn year_choices(now: i32) -> Vec<i32> {
    (2024..=now).rev().collect()
}

// ---------------------------------------------------------------- figures

/// `Intl.NumberFormat('vi-VN', { maximumFractionDigits: 1 })`: "12,5", "1.234,5", "12".
pub fn format_decimal(value: f64) -> String {
    if !value.is_finite() {
        return "0".to_owned();
    }
    let tenths = (value.abs() * 10.0).round() as u64;
    let mut out = String::new();
    if value < 0.0 && tenths > 0 {
        out.push('-');
    }
    out.push_str(&format_count(tenths / 10));
    if !tenths.is_multiple_of(10) {
        out.push(',');
        out.push_str(&(tenths % 10).to_string());
    }
    out
}

/// "45 phút" under an hour, "12,5 giờ" above.
pub fn format_hours(hours: f64) -> String {
    if hours <= 0.0 || !hours.is_finite() {
        "0 phút".to_owned()
    } else if hours < 1.0 {
        format!("{} phút", ((hours * 60.0).round() as u64).max(1))
    } else {
        format!("{} giờ", format_decimal(hours))
    }
}

/// "512 MB", "1,8 GB". Binary units, as file managers show them.
pub fn format_bytes(bytes: f64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes.max(0.0);
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{} B", value as u64)
    } else {
        format!("{} {}", format_decimal(value), UNITS[unit])
    }
}

/// "3 ngày 4 giờ", "2 giờ 5 phút", "40 phút".
pub fn format_uptime(seconds: f64) -> String {
    let minutes = (seconds.max(0.0) / 60.0).floor() as u64;
    let (days, hours) = (minutes / 1440, (minutes % 1440) / 60);
    if days > 0 {
        if hours > 0 {
            format!("{days} ngày {hours} giờ")
        } else {
            format!("{days} ngày")
        }
    } else if hours > 0 {
        format!("{hours} giờ {} phút", minutes % 60)
    } else {
        format!("{minutes} phút")
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn user(name: &str, email: &str) -> ManagedUser {
        parse_user(&json!({ "id": "u", "fullName": name, "email": email })).unwrap()
    }

    #[test]
    fn an_edit_sends_only_what_changed() {
        let before = UserFields {
            full_name: "A".into(),
            email: "a@x.vn".into(),
            role: Role::User,
            status: Status::Approved,
        };
        let mut after = before.clone();
        after.full_name = " B ".into();
        let changes = user_changes(&before, &after, false, false);
        assert_eq!(changes.full_name.as_deref(), Some("B"));
        assert_eq!(
            changes,
            UserChanges {
                full_name: Some("B".into()),
                ..UserChanges::default()
            }
        );
        assert_eq!(
            serde_json::to_value(&changes).unwrap(),
            json!({ "fullName": "B" })
        );
        assert_eq!(
            user_changes(&before, &before, false, false),
            UserChanges::default()
        );
    }

    #[test]
    fn the_owner_and_your_own_account_keep_what_the_server_would_refuse_to_change() {
        let before = UserFields {
            full_name: "A".into(),
            email: "a@x.vn".into(),
            role: Role::User,
            status: Status::Approved,
        };
        let after = UserFields {
            full_name: "A".into(),
            email: "b@x.vn".into(),
            role: Role::Admin,
            status: Status::Suspended,
        };
        // The owner has no address to send; its access is fixed.
        let owner = user_changes(&before, &after, true, true);
        assert_eq!(owner, UserChanges::default());
        // Your own account: the address may change, the access may not.
        let own = user_changes(&before, &after, false, true);
        assert_eq!(own.email.as_deref(), Some("b@x.vn"));
        assert_eq!((own.role, own.status), (None, None));
        let other = user_changes(&before, &after, false, false);
        assert_eq!(other.role, Some("admin"));
        assert_eq!(other.status, Some("suspended"));
    }

    #[test]
    fn the_owner_is_shown_by_its_sign_in_name_and_others_by_address() {
        let mut owner = user("", "");
        owner.username = "admin".into();
        assert_eq!(address_of(&owner), "Đăng nhập bằng tên: admin");
        assert_eq!(address_of(&user("A", "a@x.vn")), "a@x.vn");
    }

    #[test]
    fn users_are_read_and_rows_without_an_id_dropped() {
        let users = parse_users(&json!({
            "users": [
                {
                    "id": "u1", "email": "huu@example.com", "fullName": "Hữu", "role": "admin",
                    "status": "suspended", "createdAt": "2026-11-01T00:00:00.000Z",
                    "totalPlays": 12, "totalHours": 0.5
                },
                { "email": "nobody@example.com" }
            ]
        }));
        assert_eq!(users.len(), 1);
        let first = &users[0];
        assert_eq!(first.id, "u1");
        assert_eq!(first.role, Role::Admin);
        assert_eq!(first.status, Status::Suspended);
        assert_eq!(first.total_plays, 12);
        assert_eq!(first.created_at, parse_iso_ms("2026-11-01T00:00:00.000Z"));
        assert_eq!(first.avatar, None);
    }

    #[test]
    fn the_dashboard_names_its_rows_by_user_id() {
        let dashboard = parse_dashboard(&json!({
            "syncedAt": "2026-11-28T09:00:00.000Z",
            "summary": { "totalUsers": 2, "pendingRequests": 1, "totalPlays": -3 },
            "perUserStats": [{ "userId": "u1", "fullName": "A", "status": "approved", "totalPlays": 4 }]
        }));
        assert_eq!(dashboard.summary.total_users, 2);
        assert_eq!(dashboard.summary.pending_requests, 1);
        assert_eq!(dashboard.summary.total_plays, 0);
        assert_eq!(dashboard.listeners[0].id, "u1");
        assert_eq!(
            dashboard.synced_at,
            parse_iso_ms("2026-11-28T09:00:00.000Z")
        );
    }

    #[test]
    fn the_owner_is_marked_and_only_the_servers_own_pictures_are_kept() {
        let users = parse_users(&json!({
            "users": [
                { "id": "o", "username": "admin", "isOwner": true, "avatarUrl": "/api/avatars/o?v=5" },
                { "id": "m", "email": "m@example.com", "avatarUrl": "https://evil.example/x.png" }
            ]
        }));
        assert!(users[0].is_owner);
        assert_eq!(users[0].username, "admin");
        assert_eq!(users[0].email, "");
        assert_eq!(users[0].avatar.as_deref(), Some("/api/avatars/o?v=5"));
        assert!(!users[1].is_owner);
        assert_eq!(users[1].avatar, None);
        // An unknown standing is a request still waiting.
        assert_eq!(users[1].status, Status::Pending);
    }

    #[test]
    fn announcements_read_with_a_missing_flag_meaning_active() {
        let items = parse_announcements(&json!({
            "announcements": [
                { "id": "a", "title": "T", "message": "M", "level": "nope", "readCount": 3 },
                { "id": "b", "isActive": false, "level": "urgent", "targetUserId": "u1" },
                { "title": "no id" }
            ]
        }));
        assert_eq!(items.len(), 2);
        assert_eq!(
            items[0],
            Announcement {
                id: "a".into(),
                title: "T".into(),
                message: "M".into(),
                level: Level::Info,
                target_user_id: None,
                is_active: true,
                created_by: String::new(),
                created_at: None,
                read_count: 3,
            }
        );
        assert!(!items[1].is_active);
        assert_eq!(items[1].level, Level::Urgent);
        assert_eq!(items[1].target_user_id.as_deref(), Some("u1"));
    }

    #[test]
    fn recipients_come_from_the_previews_available_users() {
        let recipients = parse_recipients(&json!({
            "report": { "ignored": true },
            "availableUsers": [
                { "id": "u1", "fullName": "An", "email": "an@x.vn", "totalPlays": 7 },
                { "fullName": "no id" }
            ]
        }));
        assert_eq!(recipients.len(), 1);
        assert_eq!(recipients[0].total_plays, 7);
    }

    #[test]
    fn search_ignores_case_and_accents() {
        let u = user("Huỳnh Quốc Hữu", "huu@example.com");
        assert!(matches_search(&u, "quoc huu"));
        assert!(matches_search(&u, "HUYNH"));
        assert!(!matches_search(&u, "đen"));
        assert!(matches_search(&user("Đen Vâu", ""), "den"));
        assert!(matches_search(&u, "   "));
        let mut owner = user("", "");
        owner.username = "admin".into();
        assert!(matches_search(&owner, "adm"));
    }

    #[test]
    fn a_nameless_account_falls_back_to_its_address() {
        assert_eq!(name_of(&user(" ", "minh@example.com")), "minh");
        assert_eq!(name_of(&user("", "")), "Chưa đặt tên");
        assert_eq!(name_of(&user(" An ", "x@y.z")), "An");
    }

    #[test]
    fn requests_filter_by_standing() {
        let mut waiting = user("A", "a@x.vn");
        waiting.status = Status::Pending;
        let mut done = user("B", "b@x.vn");
        done.status = Status::Approved;
        let all = [waiting, done];
        assert_eq!(Filter::Pending.count(&all), 1);
        assert_eq!(Filter::Approved.count(&all), 1);
        assert_eq!(Filter::Rejected.count(&all), 0);
        assert_eq!(Filter::All.count(&all), 2);
        assert_eq!(pending_count(&all), 1);
    }

    #[test]
    fn forms_check_what_the_web_checks() {
        assert_eq!(
            create_problem("nope", "longenough").as_deref(),
            Some("Nhập một địa chỉ e-mail hợp lệ.")
        );
        assert_eq!(
            create_problem("a@x.vn", "short").as_deref(),
            Some("Mật khẩu cần ít nhất 8 ký tự.")
        );
        assert_eq!(create_problem(" a@x.vn ", "longenough"), None);
        assert_eq!(
            password_problem("longenough", "different").as_deref(),
            Some("Hai lần nhập không khớp nhau.")
        );
        assert_eq!(password_problem("longenough", "longenough"), None);
        // Counted in characters, not bytes: eight Vietnamese letters are enough.
        assert_eq!(password_problem("ưởưởưởưở", "ưởưởưởưở"), None);
    }

    #[test]
    fn a_maintenance_tag_is_found_in_any_case_and_taken_out() {
        assert!(is_maintenance("[[Maintenance]] Bảo trì", ""));
        assert!(is_maintenance("x", "[[maintenance:lock]]"));
        assert!(!is_maintenance("[[maintenance", "maintenance]]"));
        assert_eq!(without_tags("[[maintenance]]   Tối nay"), "Tối nay");
        assert_eq!(without_tags("Tối [[MAINTENANCE:LOCK]] nay"), "Tối nay");
        assert_eq!(without_tags("Tối nay"), "Tối nay");
        assert_eq!(mark_maintenance("Tối nay"), "[[maintenance]] Tối nay");
        assert_eq!(
            mark_maintenance("[[maintenance]] Tối nay"),
            "[[maintenance]] Tối nay"
        );
        assert_eq!(mark_maintenance(""), "[[maintenance]]");
    }

    #[test]
    fn a_notice_without_a_title_still_has_one_to_show() {
        assert_eq!(notice_title("[[maintenance]]", ""), "Hệ thống đang bảo trì");
        assert_eq!(notice_title("", "Nội dung"), "Thông báo");
        assert_eq!(notice_title("Tin mới", ""), "Tin mới");
    }

    #[test]
    fn recipients_of_a_notice_are_named() {
        let mut item = parse_announcement(&json!({ "id": "a" })).unwrap();
        assert_eq!(recipient_label(&item, None), "Mọi người");
        item.target_user_id = Some("u".into());
        assert_eq!(recipient_label(&item, Some("An")), "Gửi An");
        assert_eq!(recipient_label(&item, None), "Gửi một người");
    }

    #[test]
    fn years_run_back_to_the_first_the_server_could_know() {
        assert_eq!(year_choices(2026), vec![2026, 2025, 2024]);
        assert_eq!(year_choices(2024), vec![2024]);
        assert!(year_choices(2023).is_empty());
    }

    #[test]
    fn hours_and_minutes_are_said_the_way_people_do() {
        assert_eq!(format_hours(0.0), "0 phút");
        assert_eq!(format_hours(0.25), "15 phút");
        assert_eq!(format_hours(0.001), "1 phút");
        assert_eq!(format_hours(12.46), "12,5 giờ");
        assert_eq!(format_hours(2.0), "2 giờ");
        assert_eq!(format_hours(1234.5), "1.234,5 giờ");
    }

    #[test]
    fn sizes_are_in_binary_units() {
        assert_eq!(format_bytes(512.0), "512 B");
        assert_eq!(format_bytes(1536.0), "1,5 KB");
        assert_eq!(format_bytes(2.0 * 1024.0 * 1024.0 * 1024.0), "2 GB");
        assert_eq!(format_bytes(-5.0), "0 B");
    }

    #[test]
    fn an_uptime_is_read_in_its_two_largest_units() {
        assert_eq!(format_uptime(59.0), "0 phút");
        assert_eq!(format_uptime(3.0 * 3600.0 + 120.0), "3 giờ 2 phút");
        assert_eq!(format_uptime(2.0 * 86400.0 + 3600.0), "2 ngày 1 giờ");
        assert_eq!(format_uptime(86400.0), "1 ngày");
    }

    #[test]
    fn health_is_read_as_far_as_the_server_says_it() {
        let health = parse_health(&json!({
            "status": "warning",
            "warnings": ["CPU đang tăng cao (76.3%)", 4],
            "collectedAt": "2026-11-29T08:50:12.000Z",
            "host": { "runtime": "musify-server 0.1.0", "uptimeSec": 49920 },
            "cpu": { "model": "X", "cores": 12, "usagePercent": 76.3 },
            "memory": { "totalBytes": 1000, "usedBytes": 800, "usedPercent": 80.0 },
            "disks": [{ "mount": "/data", "totalBytes": 10, "usedBytes": 5, "usedPercent": 50 }],
            "thermals": { "available": false, "primaryTempC": 40 },
            "process": { "uptimeSec": 240, "rssBytes": 79900672, "schedulerLagMs": 10 },
            "history": [{ "at": 1, "cpuPercent": 76.3, "ramPercent": 80.4 }],
            "services": { "rooms": { "totalRooms": 2, "publicRooms": 1, "totalListeners": 3 } }
        }));
        assert_eq!(health.status, Condition::Warning);
        assert_eq!(health.warnings, vec!["CPU đang tăng cao (76.3%)"]);
        assert_eq!(health.cpu_cores, 12);
        assert_eq!(health.disks[0].mount, "/data");
        // A temperature only counts when the host can read one.
        assert_eq!(health.temperature_c, None);
        assert_eq!(health.history, vec![(76.3, 80.4)]);
        assert_eq!(
            health.rooms,
            Some(Rooms {
                total: 2,
                public: 1,
                listeners: 3
            })
        );
        // Rooms are asked of another process and may not have answered.
        let alone = parse_health(&json!({ "services": { "rooms": null } }));
        assert_eq!(alone.rooms, None);
        assert_eq!(alone.status, Condition::Healthy);
        let hot = parse_health(&json!({ "thermals": { "available": true, "primaryTempC": 71.5 } }));
        assert_eq!(hot.temperature_c, Some(71.5));
    }

    #[test]
    fn audio_reads_the_cache_and_the_downloader() {
        let audio = parse_audio(&json!({
            "cache": { "tracks": 34, "bytes": 127598592, "maxBytes": 4294967296u64, "downloading": 1 },
            "ytDlp": { "found": true, "path": "C:\\yt-dlp.exe", "version": null },
            "dataDir": "C:\\Temp\\musify-server",
            "uptimeSeconds": 371
        }));
        assert_eq!(audio.tracks, 34);
        assert!(audio.yt_dlp_found);
        assert_eq!(audio.yt_dlp_version, None);
        assert_eq!(audio.yt_dlp_path.as_deref(), Some("C:\\yt-dlp.exe"));
    }

    #[test]
    fn the_listening_rule_is_on_unless_the_server_says_off() {
        assert!(parse_listen_requires_account(&json!({})));
        assert!(parse_listen_requires_account(
            &json!({ "listenRequiresAccount": true })
        ));
        assert!(!parse_listen_requires_account(
            &json!({ "listenRequiresAccount": false })
        ));
    }

    #[test]
    fn a_trace_needs_two_points_and_spans_its_box() {
        assert_eq!(trace_paths(&[10.0]), None);
        let (line, area) = trace_paths(&[0.0, 100.0, 50.0]).unwrap();
        assert_eq!(line, "M0.0 48.0L120.0 0.0L240.0 24.0");
        assert_eq!(area, "M0 48L0.0 48.0L120.0 0.0L240.0 24.0L240 48Z");
    }
}
