//! The room's socket (`/ws/rooms`, `docs/api-contract.md`): one worker thread per connection,
//! which connects, speaks WebSocket and hands what arrives to the window through an inbox.
//! Reconnecting, and what to do with a frame, belong to the store (`rooms.rs`), as the web's
//! `store.ts` owns them.
//!
//! The session goes as a `Bearer` header on the handshake: a browser cannot set one and puts the
//! token in the address, which the server then has to keep out of its logs; this client can.
//!
//! One thread reads and writes. It waits on the socket for a short tick, then sends what the
//! window queued, so a message leaves within a tick of being made. TLS is `rustls` with the
//! roots `ureq` uses: the same stack as the rest of the client.

use std::io::{self, Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use rune::Waker;
use rustls::pki_types::ServerName;
use rustls::{ClientConfig, ClientConnection, RootCertStore, StreamOwned};
use tungstenite::client::IntoClientRequest;
use tungstenite::http::{HeaderValue, header::AUTHORIZATION};
use tungstenite::protocol::WebSocketConfig;
use tungstenite::{Error, Message, WebSocket};

use crate::api::encode;

/// How long the worker waits on the socket before it looks at what the window queued.
const TICK: Duration = Duration::from_millis(40);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(8);
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(15);
/// The biggest frame taken: a snapshot of 80 chat lines and 500 queued tracks is a few hundred
/// kilobytes.
const MAX_FRAME: usize = 4 * 1024 * 1024;

/// What the worker tells the window.
#[derive(Debug, PartialEq)]
pub enum Event {
    /// The handshake went through.
    Open,
    /// One text frame.
    Frame(String),
    /// The connection is over. `code` is the close code the server sent, if it sent one;
    /// `opened` says whether the handshake had gone through.
    Closed { code: Option<u16>, opened: bool },
}

#[derive(Debug)]
pub struct Delivery {
    /// Which connection it came from: an event from one that has been replaced is stale.
    pub link: u64,
    pub event: Event,
}

pub type Inbox = Arc<Mutex<Vec<Delivery>>>;

enum Out {
    Frame(String),
    Close,
}

/// The window's end of a connection. Dropping it closes the connection.
pub struct Socket {
    id: u64,
    out: Sender<Out>,
}

impl Socket {
    /// Starts connecting to `url` (`ws://` or `wss://`) with `token` as the session. Returns
    /// at once; `Event::Open` or `Event::Closed` follows in `inbox`.
    pub fn open(id: u64, url: String, token: String, inbox: Inbox, waker: Option<Waker>) -> Self {
        let (out, queue) = mpsc::channel();
        let tell = Arc::new(Tell { id, inbox, waker });
        let failed = tell.clone();
        if rune::task::spawn("musify-room-socket", move || {
            run(&url, &token, &queue, &tell)
        })
        .is_err()
        {
            failed.push(Event::Closed {
                code: None,
                opened: false,
            });
        }
        Self { id, out }
    }

    pub fn id(&self) -> u64 {
        self.id
    }

    /// Queues a frame. False when the worker is gone.
    pub fn send(&self, frame: String) -> bool {
        self.out.send(Out::Frame(frame)).is_ok()
    }

    /// Says goodbye (close code 1000) and lets the worker finish.
    pub fn close(&self) {
        let _ = self.out.send(Out::Close);
    }
}

struct Tell {
    id: u64,
    inbox: Inbox,
    waker: Option<Waker>,
}

impl Tell {
    fn push(&self, event: Event) {
        if let Ok(mut list) = self.inbox.lock() {
            list.push(Delivery {
                link: self.id,
                event,
            });
        }
        if let Some(wake) = &self.waker {
            wake();
        }
    }
}

/// The socket address of the server's rooms, from its origin (`http://…` becomes `ws://…`,
/// `https://…` `wss://…`) and the query the server reads: the room, and who this member is.
/// The name and picture are what other members see.
pub fn socket_url(origin: &str, code: &str, name: &str, avatar: Option<&str>) -> Option<String> {
    let rest = if let Some(rest) = origin.strip_prefix("https://") {
        format!("wss://{rest}")
    } else {
        format!("ws://{}", origin.strip_prefix("http://")?)
    };
    let mut url = format!(
        "{}/ws/rooms?code={}&name={}",
        rest.trim_end_matches('/'),
        encode(code),
        encode(name)
    );
    if let Some(avatar) = avatar {
        url.push_str("&avatar=");
        url.push_str(&encode(avatar));
    }
    Some(url)
}

// ---------------------------------------------------------------- the connection

/// A plain or a TLS stream, read and written alike.
enum Stream {
    Plain(TcpStream),
    Tls(Box<StreamOwned<ClientConnection, TcpStream>>),
}

impl Stream {
    fn tcp(&self) -> &TcpStream {
        match self {
            Stream::Plain(tcp) => tcp,
            Stream::Tls(tls) => &tls.sock,
        }
    }
}

impl Read for Stream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self {
            Stream::Plain(s) => s.read(buf),
            Stream::Tls(s) => s.read(buf),
        }
    }
}

impl Write for Stream {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        match self {
            Stream::Plain(s) => s.write(buf),
            Stream::Tls(s) => s.write(buf),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        match self {
            Stream::Plain(s) => s.flush(),
            Stream::Tls(s) => s.flush(),
        }
    }
}

fn tls_config() -> Arc<ClientConfig> {
    static CONFIG: OnceLock<Arc<ClientConfig>> = OnceLock::new();
    CONFIG
        .get_or_init(|| {
            let roots = RootCertStore {
                roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
            };
            let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
            let config = ClientConfig::builder_with_provider(provider)
                .with_safe_default_protocol_versions()
                .map(|b| b.with_root_certificates(roots).with_no_client_auth());
            // The provider is the one rustls was built with, so its versions are always set.
            Arc::new(config.expect("rustls protocol versions"))
        })
        .clone()
}

struct Target {
    tls: bool,
    host: String,
    port: u16,
}

fn target(url: &str) -> Option<Target> {
    let (tls, rest) = match url.split_once("://")? {
        ("wss", rest) => (true, rest),
        ("ws", rest) => (false, rest),
        _ => return None,
    };
    let authority = rest.split(['/', '?']).next()?;
    let (host, port) = match authority.rsplit_once(':') {
        Some((host, port)) => (host, port.parse().ok()?),
        None => (authority, if tls { 443 } else { 80 }),
    };
    (!host.is_empty()).then(|| Target {
        tls,
        host: host.to_owned(),
        port,
    })
}

/// The server's addresses, IPv4 first: the local server listens on IPv4 only, and Windows takes
/// two seconds to give up on `localhost`'s `::1` (`stream::open` and `Api::new` do the same).
fn addresses(host: &str, port: u16) -> io::Result<Vec<SocketAddr>> {
    let mut found: Vec<SocketAddr> = (host, port).to_socket_addrs()?.collect();
    found.sort_by_key(|a| a.is_ipv6());
    Ok(found)
}

type Ws = WebSocket<Stream>;

fn connect(url: &str, token: &str) -> Result<Ws, String> {
    let target = target(url).ok_or("not a socket address")?;
    let tcp = addresses(&target.host, target.port)
        .map_err(|e| format!("cannot find {}: {e}", target.host))?
        .into_iter()
        .find_map(|address| TcpStream::connect_timeout(&address, CONNECT_TIMEOUT).ok())
        .ok_or_else(|| format!("cannot reach {}:{}", target.host, target.port))?;
    let _ = tcp.set_nodelay(true);
    let _ = tcp.set_read_timeout(Some(HANDSHAKE_TIMEOUT));
    let _ = tcp.set_write_timeout(Some(HANDSHAKE_TIMEOUT));
    let stream = if target.tls {
        let name = ServerName::try_from(target.host.clone()).map_err(|e| e.to_string())?;
        let session = ClientConnection::new(tls_config(), name).map_err(|e| e.to_string())?;
        Stream::Tls(Box::new(StreamOwned::new(session, tcp)))
    } else {
        Stream::Plain(tcp)
    };
    let mut request = url.into_client_request().map_err(|e| e.to_string())?;
    let bearer = HeaderValue::from_str(&format!("Bearer {token}")).map_err(|e| e.to_string())?;
    request.headers_mut().insert(AUTHORIZATION, bearer);
    let config = WebSocketConfig::default()
        .max_message_size(Some(MAX_FRAME))
        .max_frame_size(Some(MAX_FRAME));
    let (ws, _) = tungstenite::client::client_with_config(request, stream, Some(config)).map_err(
        |e| match e {
            tungstenite::HandshakeError::Failure(Error::Http(response)) => {
                format!("the server answered {}", response.status())
            }
            other => other.to_string(),
        },
    )?;
    // From here the worker polls: a read gives up after a tick so queued frames go out.
    let _ = ws.get_ref().tcp().set_read_timeout(Some(TICK));
    Ok(ws)
}

fn run(url: &str, token: &str, queue: &Receiver<Out>, tell: &Tell) {
    let mut ws = match connect(url, token) {
        Ok(ws) => ws,
        Err(why) => {
            eprintln!("musify: room socket: {why}");
            tell.push(Event::Closed {
                code: None,
                opened: false,
            });
            return;
        }
    };
    tell.push(Event::Open);
    let closed = |code| Event::Closed { code, opened: true };
    loop {
        loop {
            match queue.try_recv() {
                Ok(Out::Frame(text)) => {
                    if let Err(e) = ws.send(Message::text(text)) {
                        eprintln!("musify: room socket write: {e}");
                        tell.push(closed(None));
                        return;
                    }
                }
                // Asked to leave, or the window let go of it: say goodbye and stop.
                Ok(Out::Close) | Err(TryRecvError::Disconnected) => {
                    let _ = ws.close(None);
                    let _ = ws.flush();
                    return;
                }
                Err(TryRecvError::Empty) => break,
            }
        }
        match ws.read() {
            Ok(Message::Text(text)) => tell.push(Event::Frame(text.as_str().to_owned())),
            Ok(Message::Close(frame)) => {
                let _ = ws.flush();
                tell.push(closed(frame.map(|f| u16::from(f.code))));
                return;
            }
            Ok(_) => {}
            Err(Error::Io(e))
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) => {}
            Err(Error::ConnectionClosed | Error::AlreadyClosed) => {
                tell.push(closed(None));
                return;
            }
            Err(e) => {
                eprintln!("musify: room socket read: {e}");
                tell.push(closed(None));
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_socket_address_follows_the_servers_origin() {
        assert_eq!(
            socket_url("http://localhost:4000", "AUR-123", "Hữu", None).as_deref(),
            Some("ws://localhost:4000/ws/rooms?code=AUR-123&name=H%E1%BB%AFu")
        );
        assert_eq!(
            socket_url(
                "https://musify.up.railway.app/",
                "AUR-123",
                "An Bình",
                Some("/api/avatars/u1?v=2")
            )
            .as_deref(),
            Some(
                "wss://musify.up.railway.app/ws/rooms?code=AUR-123&name=An%20B%C3%ACnh&avatar=%2Fapi%2Favatars%2Fu1%3Fv%3D2"
            )
        );
        assert_eq!(socket_url("ftp://x", "AUR-123", "a", None), None);
    }

    #[test]
    fn the_target_is_read_from_the_address() {
        let t = target("ws://localhost:4000/ws/rooms?code=A").unwrap();
        assert_eq!((t.tls, t.host.as_str(), t.port), (false, "localhost", 4000));
        let t = target("wss://musify.up.railway.app/ws/rooms").unwrap();
        assert_eq!(
            (t.tls, t.host.as_str(), t.port),
            (true, "musify.up.railway.app", 443)
        );
        assert!(target("https://x/").is_none());
        assert!(target("ws://:80/").is_none());
    }

    #[test]
    fn a_connection_nobody_answers_closes_before_it_opened() {
        // Port 9 on the loopback is not listening: the worker says so and ends.
        let inbox: Inbox = Arc::default();
        let _socket = Socket::open(
            7,
            "ws://127.0.0.1:9/ws/rooms?code=A".into(),
            "t".into(),
            inbox.clone(),
            None,
        );
        for _ in 0..100 {
            if !inbox.lock().unwrap().is_empty() {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let got = inbox.lock().unwrap().pop().expect("an answer");
        assert_eq!(got.link, 7);
        assert_eq!(
            got.event,
            Event::Closed {
                code: None,
                opened: false
            }
        );
    }
}
