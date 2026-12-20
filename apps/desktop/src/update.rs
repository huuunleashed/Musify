//! The installed app checks GitHub in the background. A verified installer waits for a
//! normal exit, so no update can pull a listener out of a track or a shared room.

mod release;

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use aws_lc_rs::digest::{Context, SHA256};
use rune::{El, Latest, Tx, Waker, col, text};
use ureq::Agent;

use crate::app::State;
use crate::theme::font;
use release::Package;

const VERSION: &str = env!("CARGO_PKG_VERSION");
const CHECK_INTERVAL: Duration = Duration::from_secs(6 * 3600);
const RETRY_INTERVAL: Duration = Duration::from_secs(30 * 60);

#[derive(Default)]
pub struct Updater {
    status: Status,
    worker: Latest<Result<Option<Installer>, &'static str>>,
    due: Option<Instant>,
    restart: bool,
}

#[derive(Default)]
enum Status {
    #[default]
    Off,
    Checking,
    Current,
    Retry,
    Ready(Installer),
}

/// The only way to construct one is to verify the downloaded bytes. No local manifest
/// authorizes execution on the next launch.
struct Installer {
    version: String,
    path: PathBuf,
    // Deny writes and deletion on Windows from before hashing through CreateProcess.
    _lock: File,
}

fn install_dir() -> Option<PathBuf> {
    if cfg!(any(debug_assertions, test, not(windows)))
        || std::env::var_os("MUSIFY_SERVER").is_some()
        || crate::tooling_run()
    {
        return None;
    }
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    dir.join("unins000.exe").is_file().then(|| dir.to_owned())
}

impl Updater {
    pub fn setup(&mut self, waker: Waker) {
        self.worker.set_waker(waker);
    }

    pub fn start(&mut self) {
        if !matches!(self.status, Status::Checking | Status::Ready(_)) && install_dir().is_some() {
            self.status = Status::Checking;
            self.due = None;
            self.worker.request((), |_| check());
        }
    }

    pub fn poll(&mut self, tx: &mut Tx) -> bool {
        let mut changed = false;
        if let Some(result) = self.worker.take() {
            changed = true;
            self.status = match result {
                Ok(Some(installer)) => {
                    crate::diary::note(&format!("update {} verified", installer.version));
                    Status::Ready(installer)
                }
                Ok(None) => {
                    crate::diary::note("update check: current");
                    self.due = Some(Instant::now() + CHECK_INTERVAL);
                    Status::Current
                }
                Err(reason) => {
                    crate::diary::note(reason);
                    self.due = Some(Instant::now() + RETRY_INTERVAL);
                    Status::Retry
                }
            };
        }
        if let Some(due) = self.due {
            let wait = due.saturating_duration_since(Instant::now());
            if wait.is_zero() {
                self.start();
                changed = true;
            } else {
                tx.wake_after(wait);
            }
        }
        changed
    }
}

fn agent(seconds: u64, redirects: u32) -> Agent {
    Agent::config_builder()
        .https_only(true)
        .max_redirects(redirects)
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_global(Some(Duration::from_secs(seconds)))
        .user_agent(concat!("MusifyDesktop/", env!("CARGO_PKG_VERSION")))
        .build()
        .into()
}

fn check() -> Result<Option<Installer>, &'static str> {
    let dir = rune::dirs::AppDirs::new("Musify")
        .ok_or("update: no local storage")?
        .state()
        .join("updates");
    let path = dir.join("Musify-Setup.exe");
    // A previous launch may have been interrupted, or already installed this file.
    let _ = fs::remove_file(&path);
    let mut response = agent(25, 0)
        .get("https://api.github.com/repos/huuunleashed/Musify/releases?per_page=20")
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(|_| "update: GitHub unavailable")?;
    if response.status() != 200 {
        return Err("update: unexpected release response");
    }
    let releases = response
        .body_mut()
        .with_config()
        .limit(2 << 20)
        .read_json()
        .map_err(|_| "update: unreadable release metadata")?;
    let Some(package) = release::select(releases, VERSION)? else {
        return Ok(None);
    };
    crate::diary::note(&format!("downloading update {}", package.version));
    fs::create_dir_all(&dir).map_err(|_| "update: cannot create staging folder")?;
    let installer =
        download(&package, &path).map_err(|_| "update: download or verification failed")?;
    Ok(Some(installer))
}

fn download(package: &Package, path: &Path) -> io::Result<Installer> {
    // GitHub redirects the release URL to a short-lived HTTPS asset address.
    let mut response = agent(300, 4)
        .get(&package.url)
        .call()
        .map_err(io::Error::other)?;
    if response.status() != 200 {
        return Err(io::Error::other("installer unavailable"));
    }
    let mut reader = response
        .body_mut()
        .with_config()
        .limit(package.size + 1)
        .reader();
    let mut file = File::create_new(path)?;
    io::copy(&mut reader, &mut file)?;
    file.sync_all()?;
    drop(file);
    verify(package, path)
}

fn verify(package: &Package, path: &Path) -> io::Result<Installer> {
    let mut open = OpenOptions::new();
    open.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        open.share_mode(1); // FILE_SHARE_READ
    }
    let mut file = open.open(path)?;
    if file.metadata()?.len() != package.size {
        return Err(io::Error::other("incorrect installer size"));
    }
    let mut hash = Context::new(&SHA256);
    let mut buffer = [0u8; 32 * 1024];
    loop {
        let count = file.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        hash.update(&buffer[..count]);
    }
    if hash.finish().as_ref() != package.digest {
        return Err(io::Error::other("incorrect installer digest"));
    }
    Ok(Installer {
        version: package.version.clone(),
        path: path.to_owned(),
        _lock: file,
    })
}

/// Rune fast-exits after this hook. Nothing after App::run executes on a normal exit.
pub fn on_quit(s: &mut State, _: &mut Tx) {
    if rune::quit_reason() != Some(rune::QuitReason::User) {
        return;
    }
    let Status::Ready(installer) = &s.updater.status else {
        return;
    };
    let Some(dir) = install_dir() else { return };
    let mut command = Command::new(&installer.path);
    command
        .current_dir(&dir)
        .args([
            "/VERYSILENT",
            "/SUPPRESSMSGBOXES",
            "/NORESTART",
            "/NOCLOSEAPPLICATIONS",
            "/NORESTARTAPPLICATIONS",
            "/SP-",
        ])
        .arg(format!("/DIR={}", dir.display()));
    if s.updater.restart {
        command.arg("/MUSIFYRESTART=1");
    }
    if command.spawn().is_err() {
        crate::diary::note("update: could not launch installer");
    }
}

fn can_restart(s: &State) -> bool {
    !s.playback.is_playing()
        && !s.playback.is_loading()
        && !s.rooms.in_room()
        && s.rooms.connection == crate::rooms::Connection::Idle
        && !s.downloads.busy()
        && !s.importer.open
        && !matches!(s.sync.status(), crate::sync::Status::Syncing)
}

pub fn panel(s: &State) -> El {
    let t = &s.theme;
    let heading = format!("Musify cho Windows {VERSION}");
    let mut panel = col()
        .key("settings-update")
        .w_full()
        .gap(8.0)
        .child(text(heading).font(font::small()).color(t.text2));
    let (message, action) = match &s.updater.status {
        Status::Off => return panel,
        Status::Checking => ("Đang kiểm tra và tải bản cập nhật nếu có…".to_owned(), None),
        Status::Current => (
            "Bạn đang dùng phiên bản mới nhất.".to_owned(),
            Some("Kiểm tra cập nhật"),
        ),
        Status::Retry => (
            "Chưa thể cập nhật. Musify sẽ tự thử lại sau.".to_owned(),
            Some("Thử lại"),
        ),
        Status::Ready(installer) => (
            format!(
                "Phiên bản {} sẽ tự cài khi bạn đóng Musify.",
                installer.version
            ),
            can_restart(s).then_some("Cài đặt và khởi động lại"),
        ),
    };
    panel = panel.child(
        text(message)
            .font(font::body())
            .color(t.text2)
            .wrap()
            .w_full(),
    );
    if let Some(label) = action {
        panel = panel.child(
            crate::ui::text_button("update-action", label, false, t)
                .self_start()
                .on_press(|s: &mut State, tx: &mut Tx| {
                    if matches!(s.updater.status, Status::Ready(_)) {
                        if can_restart(s) {
                            s.updater.restart = true;
                            tx.quit();
                        }
                    } else {
                        s.updater.start();
                    }
                }),
        );
    }
    panel
}
