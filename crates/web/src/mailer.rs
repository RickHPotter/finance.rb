use finance_db::SmtpConfig;
use lettre::message::{Mailbox, header::ContentType};
use lettre::transport::smtp::authentication::Credentials;
use lettre::{AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor};
use std::time::Duration;

#[must_use]
pub fn build_password_reset_url(app_host: Option<&str>, raw_token: &str) -> String {
    let base = match app_host.map(str::trim).filter(|s| !s.is_empty()) {
        Some(host) => {
            let trimmed = host.trim_end_matches('/');
            if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
                trimmed.to_owned()
            } else if trimmed.starts_with("localhost") || trimmed.starts_with("127.0.0.1") {
                format!("http://{trimmed}")
            } else {
                format!("https://{trimmed}")
            }
        }
        None => "http://localhost:3016".to_owned(),
    };
    format!("{base}/login?reset_token={raw_token}")
}

pub async fn send_password_reset_email(
    smtp: &SmtpConfig,
    to_email: &str,
    app_host: Option<&str>,
    raw_token: &str,
) -> Result<(), String> {
    let from_raw = if smtp.from.contains('<') {
        smtp.from.clone()
    } else {
        format!("30 Fev <{}>", smtp.from)
    };
    let from_mailbox: Mailbox = from_raw
        .parse()
        .map_err(|err| format!("invalid SMTP_FROM mailbox: {err}"))?;
    let to_mailbox: Mailbox = to_email
        .parse()
        .map_err(|err| format!("invalid recipient mailbox: {err}"))?;

    let reset_url = build_password_reset_url(app_host, raw_token);
    let body = format!(
        "You requested a password reset for your 30 Fev account.\n\n\
         Open this link to set a new password (valid for 6 hours):\n\
         {reset_url}\n\n\
         Or paste this reset token in the app:\n\
         {raw_token}\n\n\
         If you did not request this, you can safely ignore this email.\n\n\
         ---\n\n\
         Você solicitou a redefinição de senha da sua conta 30 Fev.\n\n\
         Abra este link para definir uma nova senha (válido por 6 horas):\n\
         {reset_url}\n\n\
         Ou cole este token no aplicativo:\n\
         {raw_token}\n\n\
         Se você não solicitou esta alteração, ignore este e-mail.\n"
    );

    let email = Message::builder()
        .from(from_mailbox)
        .to(to_mailbox)
        .subject("30 Fev — Password reset / Redefinição de senha")
        .header(ContentType::TEXT_PLAIN)
        .body(body)
        .map_err(|err| format!("failed to build reset email: {err}"))?;

    let transport = AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(&smtp.host)
        .map_err(|err| format!("failed to configure SMTP relay: {err}"))?
        .port(smtp.port)
        .credentials(Credentials::new(smtp.username.clone(), smtp.password.clone()))
        .timeout(Some(Duration::from_secs(30)))
        .build();

    transport
        .send(email)
        .await
        .map_err(|err| format!("failed to send SMTP email: {err}"))?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::build_password_reset_url;

    #[test]
    fn builds_reset_url_with_expected_scheme() {
        assert_eq!(
            build_password_reset_url(None, "abc"),
            "http://localhost:3016/login?reset_token=abc"
        );
        assert_eq!(
            build_password_reset_url(Some("rust.30fev.com"), "abc"),
            "https://rust.30fev.com/login?reset_token=abc"
        );
        assert_eq!(
            build_password_reset_url(Some("localhost:3016/"), "abc"),
            "http://localhost:3016/login?reset_token=abc"
        );
        assert_eq!(
            build_password_reset_url(Some("http://127.0.0.1:4000/"), "abc"),
            "http://127.0.0.1:4000/login?reset_token=abc"
        );
        assert_eq!(
            build_password_reset_url(Some("https://app.30fev.com/"), "abc"),
            "https://app.30fev.com/login?reset_token=abc"
        );
    }
}
