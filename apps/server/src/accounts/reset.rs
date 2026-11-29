//! Password reset by a six-digit code sent by e-mail.
//!
//! Unlike Express, the answer never says whether an address has an account:
//! every address asked about gets a row, the same reply and the same waiting
//! time, and the letter goes out in the background so the reply does not take
//! longer when there is one to send.

use hmac::{Hmac, KeyInit, Mac};
use serde_json::{Value, json};
use sha2::Sha256;
use subtle::ConstantTimeEq;

use super::{Accounts, clock, hash_new_password, mail, model, store, token};
use crate::error::{ApiError, ApiResult};

const CODE_TTL_MS: i64 = 10 * 60 * 1000;
const RESEND_AFTER_MS: i64 = 60 * 1000;
const MAX_ATTEMPTS: i64 = 5;

/// Six digits, every one of the 900 000 equally likely.
fn new_code() -> String {
    const SPAN: u32 = 900_000;
    let limit = u32::MAX - (u32::MAX % SPAN);
    loop {
        let value = u32::from_le_bytes(token::random_bytes::<4>());
        if value < limit {
            return (100_000 + value % SPAN).to_string();
        }
    }
}

impl Accounts {
    fn code_hash(&self, email: &str, code: &str) -> Vec<u8> {
        let mut mac = <Hmac<Sha256> as KeyInit>::new_from_slice(&self.key)
            .expect("HMAC takes any key length");
        mac.update(format!("reset:{email}:{code}").as_bytes());
        mac.finalize().into_bytes().to_vec()
    }

    pub async fn request_reset_code(&self, raw_email: &str) -> ApiResult<Value> {
        let Some(email) = model::clean_email(raw_email) else {
            return Err(ApiError::bad_request(
                "Vui lòng nhập địa chỉ e-mail hợp lệ.",
            ));
        };
        if !self.mailer.is_on() {
            return Err(ApiError::new(
                axum::http::StatusCode::SERVICE_UNAVAILABLE,
                "Máy chủ chưa cấu hình gửi e-mail nên chưa đặt lại mật khẩu được. Hãy liên hệ quản trị viên.",
            ));
        }
        let now = clock::now_ms();
        let code = new_code();
        let code_hash = self.code_hash(&email, &code);
        let lookup = email.clone();
        let outcome = self
            .db
            .run(move |c| {
                store::delete_stale_reset_codes(c, now)?;
                if let Some(previous) = store::reset_code(c, &lookup)?
                    && now - previous.sent_at < RESEND_AFTER_MS
                {
                    return Ok(Err(RESEND_AFTER_MS - (now - previous.sent_at)));
                }
                let user = store::user_by_email(c, &lookup)?;
                store::put_reset_code(
                    c,
                    &store::ResetCode {
                        email: lookup.clone(),
                        user_id: user.as_ref().map(|u| u.id.clone()),
                        code_hash: user.as_ref().map(|_| code_hash),
                        sent_at: now,
                        expires_at: now + CODE_TTL_MS,
                        attempts: 0,
                    },
                )?;
                Ok(Ok(user))
            })
            .await?;
        let user = match outcome {
            Ok(user) => user,
            Err(wait_ms) => {
                let seconds = (wait_ms + 999) / 1000;
                return Err(ApiError {
                    retry_after: Some(seconds.unsigned_abs()),
                    ..ApiError::new(
                        axum::http::StatusCode::TOO_MANY_REQUESTS,
                        format!("Vui lòng đợi {seconds} giây trước khi gửi lại mã."),
                    )
                });
            }
        };
        if let Some(user) = user {
            let letter = mail::reset_letter(&email, &user.display_name(), &code);
            let mailer = self.mailer.clone();
            tokio::spawn(async move {
                if let Err(error) = mailer.send(letter).await {
                    tracing::error!(%error, "could not send a password reset code");
                }
            });
        }
        Ok(json!({
            "ok": true,
            "email": email,
            "expiresInSec": CODE_TTL_MS / 1000,
            "cooldownSec": RESEND_AFTER_MS / 1000,
            "message": format!(
                "Nếu {email} có tài khoản Musify, mã xác nhận 6 số đã được gửi tới đó. Hãy kiểm tra hộp thư (kể cả mục Spam)."
            ),
        }))
    }

    pub async fn reset_password(
        &self,
        raw_email: &str,
        code: &str,
        new_password: &str,
    ) -> ApiResult<Value> {
        let email = model::clean_email(raw_email);
        let code = code.trim();
        let Some(email) = email.filter(|_| !code.is_empty()) else {
            return Err(ApiError::bad_request(
                "Vui lòng nhập đầy đủ email và mã xác nhận 6 số.",
            ));
        };
        if code.len() != 6 || !code.bytes().all(|b| b.is_ascii_digit()) {
            return Err(ApiError::bad_request("Mã xác nhận phải gồm đúng 6 chữ số."));
        }
        if let Some(problem) = super::password::problem(new_password) {
            return Err(ApiError::bad_request(problem));
        }
        let offered = self.code_hash(&email, code);
        let now = clock::now_ms();
        // The code is checked and used up in one step, so it cannot be used twice.
        let user_id = self
            .db
            .run(move |c| {
                let expired = || {
                    ApiError::bad_request(
                        "Mã xác nhận đã hết hạn hoặc không tồn tại. Vui lòng gửi lại mã mới.",
                    )
                };
                let Some(record) = store::reset_code(c, &email)? else {
                    return Ok(Err(expired()));
                };
                if record.expires_at <= now {
                    store::delete_reset_code(c, &email)?;
                    return Ok(Err(expired()));
                }
                let matches = record
                    .code_hash
                    .as_deref()
                    .is_some_and(|stored| bool::from(stored.ct_eq(offered.as_slice())));
                let Some(user_id) = record.user_id.filter(|_| matches) else {
                    let attempts = record.attempts + 1;
                    if attempts >= MAX_ATTEMPTS {
                        store::delete_reset_code(c, &email)?;
                        return Ok(Err(ApiError::bad_request(
                            "Bạn đã nhập sai mã quá 5 lần. Vui lòng yêu cầu gửi lại mã mới.",
                        )));
                    }
                    store::count_reset_attempt(c, &email)?;
                    return Ok(Err(ApiError::bad_request(format!(
                        "Mã xác nhận không đúng (còn {} lần thử).",
                        MAX_ATTEMPTS - attempts
                    ))));
                };
                store::delete_reset_code(c, &email)?;
                Ok(Ok(user_id))
            })
            .await??;
        let fresh_hash = hash_new_password(new_password).await?;
        self.db
            .run(move |c| {
                store::set_password_hash(c, &user_id, &fresh_hash)?;
                // Whoever knew the old password is signed out everywhere.
                store::delete_sessions(c, &user_id, None)?;
                Ok(())
            })
            .await?;
        Ok(json!({
            "ok": true,
            "message": "Đặt lại mật khẩu thành công! Bạn có thể đăng nhập bằng mật khẩu mới.",
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::accounts::{model::Status, password, store::tests::member};
    use std::sync::{Arc, Mutex};

    async fn setup() -> (Accounts, Arc<Mutex<Vec<mail::Letter>>>) {
        let mut accounts = Accounts::for_tests(None);
        let sent = Arc::new(Mutex::new(Vec::new()));
        accounts.mailer = std::sync::Arc::new(mail::Mailer::Memory(sent.clone()));
        let mut user = member(
            "0b9f7c1e-5a2d-4c3b-9e8f-1a2b3c4d5e6f",
            "lan@example.vn",
            Status::Approved,
        );
        user.password_hash = Some(password::hash("mật khẩu cũ").unwrap());
        accounts
            .db
            .run(move |c| Ok(store::insert_user(c, &user)?))
            .await
            .unwrap();
        (accounts, sent)
    }

    async fn sent_code(sent: &Arc<Mutex<Vec<mail::Letter>>>) -> String {
        for _ in 0..50 {
            if let Some(letter) = sent.lock().unwrap().last() {
                return letter.subject.rsplit(' ').next().unwrap().to_owned();
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        panic!("no letter was sent");
    }

    #[tokio::test]
    async fn a_code_resets_the_password_and_signs_out_everywhere() {
        let (accounts, sent) = setup().await;
        let signed = accounts
            .sign_in_member("lan@example.vn", "mật khẩu cũ", String::new())
            .await
            .unwrap();
        accounts.request_reset_code("Lan@Example.vn").await.unwrap();
        let code = sent_code(&sent).await;
        accounts
            .reset_password("lan@example.vn", &code, "mật khẩu mới")
            .await
            .unwrap();
        assert!(accounts.caller(&signed.token).await.unwrap().is_none());
        assert!(
            accounts
                .sign_in_member("lan@example.vn", "mật khẩu mới", String::new())
                .await
                .is_ok()
        );
        // A code works once.
        assert!(
            accounts
                .reset_password("lan@example.vn", &code, "lần nữa đây")
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn unknown_addresses_get_the_same_reply_and_no_letter() {
        let (accounts, sent) = setup().await;
        let known = accounts.request_reset_code("lan@example.vn").await.unwrap();
        let unknown = accounts.request_reset_code("ai@example.vn").await.unwrap();
        assert_eq!(known["ok"], unknown["ok"]);
        assert_eq!(known["cooldownSec"], unknown["cooldownSec"]);
        // Both are now waiting out the same delay.
        assert_eq!(
            accounts
                .request_reset_code("ai@example.vn")
                .await
                .unwrap_err()
                .status,
            axum::http::StatusCode::TOO_MANY_REQUESTS
        );
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        assert_eq!(sent.lock().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn five_wrong_codes_end_the_attempt() {
        let (accounts, sent) = setup().await;
        accounts.request_reset_code("lan@example.vn").await.unwrap();
        let code = sent_code(&sent).await;
        let wrong = if code == "111111" { "222222" } else { "111111" };
        for left in (1..5).rev() {
            let error = accounts
                .reset_password("lan@example.vn", wrong, "mật khẩu mới")
                .await
                .unwrap_err();
            assert!(
                error.message.contains(&format!("còn {left} lần")),
                "{}",
                error.message
            );
        }
        accounts
            .reset_password("lan@example.vn", wrong, "mật khẩu mới")
            .await
            .unwrap_err();
        assert!(
            accounts
                .reset_password("lan@example.vn", &code, "mật khẩu mới")
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn reset_is_unavailable_without_mail() {
        let accounts = Accounts::for_tests(None);
        assert_eq!(
            accounts
                .request_reset_code("lan@example.vn")
                .await
                .unwrap_err()
                .status,
            axum::http::StatusCode::SERVICE_UNAVAILABLE
        );
    }

    #[test]
    fn codes_have_six_digits() {
        for _ in 0..200 {
            let code = new_code();
            assert_eq!(code.len(), 6);
            assert!(code.bytes().all(|b| b.is_ascii_digit()));
        }
    }
}
