//! Who is calling, for the routes Express still serves (Listen Together).
//!
//! Express no longer knows about accounts or tokens. Before a request is
//! forwarded, the token it carries (the `Authorization` header, or `token` in
//! the query of a room socket, which cannot send headers) is checked here and
//! the account is passed on in `x-musify-user`: base64url JSON with `id`,
//! `name` and `email`. Whatever a client sent in that header is dropped first.
//! Express listens on the loopback address only, so nothing else can set it.

use axum::{
    extract::Request,
    http::{HeaderName, HeaderValue},
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use serde_json::json;

use crate::accounts::{Accounts, bearer};

pub const HEADER: HeaderName = HeaderName::from_static("x-musify-user");

/// The `token` parameter of a query string. Tokens are base64url and a dot,
/// so they never need decoding.
fn query_token(query: &str) -> Option<&str> {
    query
        .split('&')
        .find_map(|pair| pair.strip_prefix("token="))
        .filter(|token| !token.is_empty())
}

pub async fn attach(accounts: &Accounts, request: &mut Request) {
    request.headers_mut().remove(&HEADER);
    let from_query = request
        .uri()
        .path()
        .starts_with("/ws/")
        .then(|| request.uri().query().and_then(query_token))
        .flatten();
    let Some(token) = bearer(request.headers()).or(from_query).map(str::to_owned) else {
        return;
    };
    let caller = match accounts.caller(&token).await {
        Ok(Some(caller)) => caller,
        Ok(None) => return,
        Err(error) => {
            tracing::warn!(?error, "could not check a token for Express");
            return;
        }
    };
    let identity = json!({
        "id": caller.user.id,
        "name": caller.user.display_name(),
        "email": caller.user.email,
    });
    if let Ok(value) = HeaderValue::from_str(&URL_SAFE_NO_PAD.encode(identity.to_string())) {
        request.headers_mut().insert(HEADER, value);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::accounts::{model::Status, password, store};
    use axum::body::Body;

    #[test]
    fn the_token_is_found_among_other_parameters() {
        assert_eq!(query_token("code=ABC&token=x.y&name=Lan"), Some("x.y"));
        assert_eq!(query_token("code=ABC"), None);
        assert_eq!(query_token("xtoken=a"), None);
        assert_eq!(query_token("token="), None);
    }

    #[tokio::test]
    async fn a_forged_identity_is_dropped_and_a_real_one_attached() {
        let accounts = Accounts::for_tests(None);
        let mut user = store::tests::member(
            "0b9f7c1e-5a2d-4c3b-9e8f-1a2b3c4d5e6f",
            "lan@example.vn",
            Status::Approved,
        );
        user.password_hash = Some(password::hash("mật khẩu dài").unwrap());
        accounts
            .db
            .run(move |c| Ok(store::insert_user(c, &user)?))
            .await
            .unwrap();
        let signed = accounts
            .sign_in_member("lan@example.vn", "mật khẩu dài", String::new())
            .await
            .unwrap();

        let mut forged = Request::builder()
            .uri("/api/rooms")
            .header("x-musify-user", "eyJpZCI6ImFkbWluIn0")
            .body(Body::empty())
            .unwrap();
        attach(&accounts, &mut forged).await;
        assert!(forged.headers().get(&HEADER).is_none());

        let mut socket = Request::builder()
            .uri(format!("/ws/rooms?code=ABC&token={}", signed.token))
            .body(Body::empty())
            .unwrap();
        attach(&accounts, &mut socket).await;
        let value = socket.headers().get(&HEADER).unwrap().to_str().unwrap();
        let identity: serde_json::Value =
            serde_json::from_slice(&URL_SAFE_NO_PAD.decode(value).unwrap()).unwrap();
        assert_eq!(identity["email"], "lan@example.vn");
    }
}
