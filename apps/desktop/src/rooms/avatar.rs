//! Which member pictures are shown (`apps/web/src/rooms/Avatar.tsx`). Only pictures this server
//! hosts: a member chooses their own avatar address, and loading whatever they name would hand
//! every listener's IP address to a host of that member's choosing.

/// `/^\/api\/avatars\/[\w.-]+(\?v=\d+)?$/`
fn is_hosted(path: &str) -> bool {
    let Some(rest) = path.strip_prefix("/api/avatars/") else {
        return false;
    };
    let (id, version) = match rest.split_once('?') {
        Some((id, query)) => (id, Some(query)),
        None => (rest, None),
    };
    let word = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-');
    !id.is_empty()
        && id.chars().all(word)
        && version.is_none_or(|q| {
            q.strip_prefix("v=")
                .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
        })
}

/// The address to fetch a member's picture from, or `None` when it is not one this server
/// hosts. The server's own address in front of the path is as good as the path (a member on
/// the web app sends it that way).
pub fn picture(origin: &str, url: Option<&str>) -> Option<String> {
    let url = url?;
    let path = url.strip_prefix(origin).unwrap_or(url);
    is_hosted(path).then(|| format!("{origin}{path}"))
}

/// What to tell the room about this listener's own picture: its path on the server.
pub fn path_of(origin: &str, url: Option<&str>) -> Option<String> {
    let path = url?.strip_prefix(origin).unwrap_or(url?);
    is_hosted(path).then(|| path.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    const ORIGIN: &str = "http://localhost:4000";

    #[test]
    fn only_the_servers_own_pictures_are_shown() {
        assert_eq!(
            picture(ORIGIN, Some("/api/avatars/u-1.x?v=3")).as_deref(),
            Some("http://localhost:4000/api/avatars/u-1.x?v=3")
        );
        assert_eq!(
            picture(ORIGIN, Some("/api/avatars/abc")).as_deref(),
            Some("http://localhost:4000/api/avatars/abc")
        );
        assert_eq!(
            picture(ORIGIN, Some("http://localhost:4000/api/avatars/abc?v=1")).as_deref(),
            Some("http://localhost:4000/api/avatars/abc?v=1")
        );
    }

    #[test]
    fn anything_else_is_a_set_of_initials() {
        for url in [
            "https://evil.example/a.png",
            "http://localhost:4000/other",
            "/api/avatars/",
            "/api/avatars/a/b",
            "/api/avatars/a?v=x",
            "/api/avatars/a?v=1&w=2",
            "/api/avatars/a?x=1",
            "//evil.example/api/avatars/a",
        ] {
            assert_eq!(picture(ORIGIN, Some(url)), None, "{url}");
        }
        assert_eq!(picture(ORIGIN, None), None);
        // Another server's address is not this server's picture, even under the same path.
        assert_eq!(
            picture(ORIGIN, Some("https://evil.example/api/avatars/a")),
            None
        );
    }

    #[test]
    fn the_room_is_told_the_path_never_the_address() {
        assert_eq!(
            path_of(ORIGIN, Some("http://localhost:4000/api/avatars/u1?v=2")).as_deref(),
            Some("/api/avatars/u1?v=2")
        );
        assert_eq!(path_of(ORIGIN, Some("https://x/y.png")), None);
        assert_eq!(path_of(ORIGIN, None), None);
    }
}
