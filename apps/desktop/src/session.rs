//! The device cookie, kept in Windows Credential Manager (per server address), so the app
//! signs itself in again at launch. The short-lived access token stays in memory only.
//! Every call blocks: run them on a worker.

use rune::credentials::Credentials;

const SERVICE: &str = "Musify Desktop";

pub fn load(origin: &str) -> Option<String> {
    let cred = Credentials::system().read_account(SERVICE, origin).ok()??;
    String::from_utf8(cred.secret().to_vec())
        .ok()
        .filter(|c| !c.is_empty())
}

pub fn save(origin: &str, cookie: &str) {
    if let Err(e) = Credentials::system().write_account(SERVICE, origin, cookie.as_bytes()) {
        eprintln!("musify: could not keep the session: {e:?}");
    }
}

pub fn forget(origin: &str) {
    let _ = Credentials::system().delete_account(SERVICE, origin);
}
