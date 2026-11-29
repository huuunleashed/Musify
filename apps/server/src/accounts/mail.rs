//! E-mail, for password reset codes.
//!
//! Sent through the SMTP server named by `SMTP_HOST`/`SMTP_USER`/`SMTP_PASS`
//! (a Gmail address with an app password works). Without them, password reset
//! is switched off and the app does not offer it. `MUSIFY_MAIL=log` writes
//! messages to the server log instead, for trying the flow locally without
//! sending anything anywhere.

use std::time::Duration;

use lettre::{
    AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor,
    message::{Mailbox, MultiPart},
    transport::smtp::authentication::Credentials,
};

pub struct Letter {
    pub to: String,
    pub subject: String,
    pub text: String,
    pub html: String,
}

pub enum Mailer {
    Off,
    Log,
    Smtp {
        transport: Box<AsyncSmtpTransport<Tokio1Executor>>,
        from: Mailbox,
    },
    #[cfg(test)]
    Memory(std::sync::Arc<std::sync::Mutex<Vec<Letter>>>),
}

impl std::fmt::Debug for Mailer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Off => "Mailer::Off",
            Self::Log => "Mailer::Log",
            Self::Smtp { .. } => "Mailer::Smtp",
            #[cfg(test)]
            Self::Memory(_) => "Mailer::Memory",
        })
    }
}

impl Mailer {
    pub fn from_lookup(get: impl Fn(&str) -> Option<String>) -> Result<Self, String> {
        let value = |key: &str| {
            get(key)
                .map(|v| v.trim().to_owned())
                .filter(|v| !v.is_empty())
        };
        if value("MUSIFY_MAIL").as_deref() == Some("log") {
            return Ok(Self::Log);
        }
        let (Some(user), Some(pass)) = (value("SMTP_USER"), value("SMTP_PASS")) else {
            return Ok(Self::Off);
        };
        let host = value("SMTP_HOST").unwrap_or_else(|| "smtp.gmail.com".into());
        let port: u16 = value("SMTP_PORT")
            .map(|raw| raw.parse())
            .transpose()
            .map_err(|_| "SMTP_PORT must be a port number".to_owned())?
            .unwrap_or(465);
        let implicit_tls = value("SMTP_SECURE").map_or(port == 465, |raw| raw == "true");
        let builder = if implicit_tls {
            AsyncSmtpTransport::<Tokio1Executor>::relay(&host)
        } else {
            AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(&host)
        }
        .map_err(|error| format!("SMTP_HOST: {error}"))?;
        let transport = builder
            .port(port)
            .credentials(Credentials::new(user.clone(), pass))
            .timeout(Some(Duration::from_secs(20)))
            .build();
        let from = value("SMTP_FROM")
            .unwrap_or_else(|| format!("Musify Music <{user}>"))
            .parse::<Mailbox>()
            .map_err(|error| format!("SMTP_FROM: {error}"))?;
        Ok(Self::Smtp {
            transport: Box::new(transport),
            from,
        })
    }

    pub fn is_on(&self) -> bool {
        !matches!(self, Self::Off)
    }

    pub async fn send(&self, letter: Letter) -> Result<(), String> {
        match self {
            Self::Off => Err("mail is not configured".into()),
            Self::Log => {
                tracing::info!(to = %letter.to, subject = %letter.subject, body = %letter.text, "mail (not sent: MUSIFY_MAIL=log)");
                Ok(())
            }
            Self::Smtp { transport, from } => {
                let to: Mailbox = letter.to.parse().map_err(|e| format!("recipient: {e}"))?;
                let message = Message::builder()
                    .from(from.clone())
                    .to(to)
                    .subject(letter.subject)
                    .multipart(MultiPart::alternative_plain_html(letter.text, letter.html))
                    .map_err(|e| e.to_string())?;
                transport
                    .send(message)
                    .await
                    .map(|_| ())
                    .map_err(|e| e.to_string())
            }
            #[cfg(test)]
            Self::Memory(sent) => {
                sent.lock().expect("test mailbox").push(letter);
                Ok(())
            }
        }
    }
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// The password reset message, as Express sent it.
pub fn reset_letter(to: &str, name: &str, code: &str) -> Letter {
    let greeting = if name.is_empty() {
        "Xin chào,".to_owned()
    } else {
        format!("Xin chào {},", escape(name))
    };
    let html = format!(
        r#"<!doctype html>
<html lang="vi">
<head><meta charset="utf-8" /></head>
<body style="margin:0;padding:24px;background:#0b0b12;font-family:system-ui,-apple-system,Segoe UI,Roboto,sans-serif;color:#f3f4f6;">
  <div style="max-width:460px;margin:0 auto;background:#141422;border:1px solid rgba(255,255,255,0.1);border-radius:20px;padding:28px;">
    <p style="margin:0 0 6px;font-size:11px;font-weight:700;letter-spacing:0.25em;text-transform:uppercase;color:#22d3ee;">MUSIFY</p>
    <h1 style="margin:0 0 14px;font-size:22px;color:#ffffff;">Mã đặt lại mật khẩu</h1>
    <p style="margin:0 0 16px;font-size:14px;line-height:1.6;color:#cbd5e1;">
      {greeting}<br/>
      Bạn vừa yêu cầu đặt lại mật khẩu tài khoản <strong>Musify</strong>. Hãy nhập mã xác nhận 6 chữ số bên dưới:
    </p>
    <div style="margin:20px 0;padding:18px;text-align:center;background:rgba(34,211,238,0.08);border:1px solid rgba(34,211,238,0.3);border-radius:16px;">
      <span style="font-size:32px;font-weight:800;letter-spacing:0.35em;color:#22d3ee;font-family:ui-monospace,SFMono-Regular,Menlo,monospace;">{code}</span>
    </div>
    <p style="margin:0;font-size:12px;line-height:1.6;color:#94a3b8;">
      Mã có hiệu lực trong <strong>10 phút</strong>. Nếu bạn không yêu cầu đặt lại mật khẩu, hãy bỏ qua email này.
    </p>
  </div>
</body>
</html>"#
    );
    Letter {
        to: to.to_owned(),
        subject: format!("[Musify] Mã đặt lại mật khẩu: {code}"),
        text: format!(
            "Mã đặt lại mật khẩu Musify của bạn là: {code} (có hiệu lực trong 10 phút). Nếu bạn không yêu cầu, hãy bỏ qua email này."
        ),
        html,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lookup<'a>(pairs: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<String> + 'a {
        move |key| {
            pairs
                .iter()
                .find(|(k, _)| *k == key)
                .map(|(_, v)| (*v).to_owned())
        }
    }

    #[test]
    fn mail_is_off_without_credentials() {
        assert!(!Mailer::from_lookup(lookup(&[])).unwrap().is_on());
        assert!(
            !Mailer::from_lookup(lookup(&[("SMTP_USER", "a@b.vn")]))
                .unwrap()
                .is_on()
        );
        assert!(matches!(
            Mailer::from_lookup(lookup(&[("MUSIFY_MAIL", "log")])).unwrap(),
            Mailer::Log
        ));
    }

    #[test]
    fn smtp_settings_are_checked() {
        let on =
            Mailer::from_lookup(lookup(&[("SMTP_USER", "a@b.vn"), ("SMTP_PASS", "x")])).unwrap();
        assert!(matches!(on, Mailer::Smtp { .. }));
        assert!(
            Mailer::from_lookup(lookup(&[
                ("SMTP_USER", "a@b.vn"),
                ("SMTP_PASS", "x"),
                ("SMTP_PORT", "smtp")
            ]))
            .unwrap_err()
            .contains("SMTP_PORT")
        );
    }

    #[test]
    fn names_in_the_letter_are_escaped() {
        let letter = reset_letter("a@b.vn", "<b>Lan</b>", "123456");
        assert!(letter.html.contains("&lt;b&gt;Lan&lt;/b&gt;"));
        assert!(letter.text.contains("123456"));
    }
}
