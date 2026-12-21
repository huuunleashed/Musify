//! Where the server is.
//!
//! A debug build talks to the local server (`npm run dev:server`, port 4000) so nothing in
//! development reaches the live deployment; a release build talks to Railway. `MUSIFY_SERVER`
//! overrides both, for testing a release build locally or a debug build against a staging copy.

const LOCAL: &str = "http://localhost:4000";
pub const LIVE: &str = "https://musify-production-2d2d094d.up.railway.app";

pub fn server_origin() -> String {
    pick(
        std::env::var("MUSIFY_SERVER").ok().as_deref(),
        cfg!(debug_assertions),
    )
}

fn pick(env: Option<&str>, debug: bool) -> String {
    match env.map(|v| v.trim().trim_end_matches('/')) {
        Some(v) if v.starts_with("http://") || v.starts_with("https://") => v.to_owned(),
        _ if debug => LOCAL.to_owned(),
        _ => LIVE.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::pick;

    #[test]
    fn debug_builds_stay_local_and_release_builds_go_live() {
        assert_eq!(pick(None, true), "http://localhost:4000");
        assert_eq!(
            pick(None, false),
            "https://musify-production-2d2d094d.up.railway.app"
        );
    }

    #[test]
    fn the_variable_wins_when_it_is_an_address() {
        assert_eq!(
            pick(Some(" http://127.0.0.1:4000/ "), false),
            "http://127.0.0.1:4000"
        );
        assert_eq!(pick(Some("not a url"), true), "http://localhost:4000");
        assert_eq!(
            pick(Some(""), false),
            "https://musify-production-2d2d094d.up.railway.app"
        );
    }
}
