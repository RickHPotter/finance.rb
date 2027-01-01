use chrono::{Duration, NaiveDate, NaiveDateTime, Utc};
use finance_db::{AppConfig, SmtpConfig};
use lettre::message::{Mailbox, MultiPart};
use lettre::transport::smtp::authentication::Credentials;
use lettre::{AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor};
use sqlx::{FromRow, PgPool};
use std::fmt::Write as _;
use std::time::Duration as StdDuration;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DuePaymentsDispatchStats {
    pub users_checked: usize,
    pub users_with_due: usize,
    pub emails_sent: usize,
    pub emails_failed: usize,
}

#[derive(Debug, Clone, FromRow)]
struct UserRecipientRow {
    id: i64,
    email: String,
    locale: String,
    first_name: Option<String>,
    main_context_id: i64,
}

#[derive(Debug, Clone, FromRow)]
pub(crate) struct DueDigestItem {
    pub description: String,
    pub price: i32,
    pub due_date: NaiveDateTime,
    pub number: i32,
    pub installments_count: i32,
    pub user_bank_account_name: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct DueDigestBuckets {
    pub overdue: Vec<DueDigestItem>,
    pub due_today: Vec<DueDigestItem>,
    pub due_tomorrow: Vec<DueDigestItem>,
}

impl DueDigestBuckets {
    fn should_notify(&self) -> bool {
        !self.overdue.is_empty() || !self.due_today.is_empty()
    }

    fn total_count(&self) -> usize {
        self.overdue.len() + self.due_today.len() + self.due_tomorrow.len()
    }

    fn total_cents(&self) -> i64 {
        self.overdue
            .iter()
            .chain(&self.due_today)
            .chain(&self.due_tomorrow)
            .map(|i| i64::from(i.price))
            .sum()
    }
}

#[must_use]
pub fn sao_paulo_today() -> NaiveDate {
    (Utc::now() - Duration::hours(3)).date_naive()
}

#[must_use]
pub(crate) fn format_brl_cents(cents: i64) -> String {
    let neg = cents < 0;
    let abs = cents.unsigned_abs();
    let reais = abs / 100;
    let rem = abs % 100;

    let digits = reais.to_string();
    let mut grouped = String::with_capacity(digits.len() + digits.len() / 3);
    for (idx, ch) in digits.chars().enumerate() {
        if idx > 0 && (digits.len() - idx).is_multiple_of(3) {
            grouped.push('.');
        }
        grouped.push(ch);
    }

    if neg {
        format!("R$ -{grouped},{rem:02}")
    } else {
        format!("R$ {grouped},{rem:02}")
    }
}

fn escape_html(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

fn format_date_for_locale(date: NaiveDate, is_pt: bool) -> String {
    if is_pt {
        date.format("%d/%m/%Y").to_string()
    } else {
        date.format("%Y-%m-%d").to_string()
    }
}

struct DigestCopy<'a> {
    subject: String,
    preview_title: &'a str,
    kicker: &'a str,
    heading: String,
    summary: String,
    installment_label: &'a str,
    empty_section: &'a str,
    footer_note: &'a str,
    overdue_title: &'a str,
    overdue_subtitle: &'a str,
    due_today_title: &'a str,
    due_today_subtitle: &'a str,
    due_tomorrow_title: &'a str,
    due_tomorrow_subtitle: &'a str,
}

fn build_copy(
    is_pt: bool,
    today: NaiveDate,
    first_name: &str,
    total_count: usize,
    total_amount: &str,
) -> DigestCopy<'static> {
    let date_str = format_date_for_locale(today, is_pt);
    if is_pt {
        let summary = if total_count == 1 {
            format!("Existe 1 parcela em aberto entre atrasadas, hoje e amanha, totalizando {total_amount}.")
        } else {
            format!("Existem {total_count} parcelas em aberto entre atrasadas, hoje e amanha, totalizando {total_amount}.")
        };
        DigestCopy {
            subject: format!("Lembrete de pagamentos 30Fev - {date_str}"),
            preview_title: "Seu lembrete de pagamentos do 30Fev",
            kicker: "Controle de pagamentos",
            heading: format!("{first_name}, estas parcelas precisam de atencao"),
            summary,
            installment_label: "Parcela",
            empty_section: "Nada por aqui.",
            footer_note: "Este lembrete foi gerado automaticamente pelo 30Fev para ajudar voce a manter seus pagamentos sob controle.",
            overdue_title: "Alerta alto: atrasadas",
            overdue_subtitle: "Parcelas em aberto antes de hoje. Revise estas primeiro.",
            due_today_title: "Aviso: vencem hoje",
            due_today_subtitle: "Parcelas programadas para hoje.",
            due_tomorrow_title: "Aviso: vencem amanha",
            due_tomorrow_subtitle: "Parcelas que estao chegando, para voce se preparar antes de atrasarem.",
        }
    } else {
        let summary = if total_count == 1 {
            format!("There is 1 unpaid installment across overdue, today, and tomorrow, totaling {total_amount}.")
        } else {
            format!("There are {total_count} unpaid installments across overdue, today, and tomorrow, totaling {total_amount}.")
        };
        DigestCopy {
            subject: format!("30Fev payment reminder - {date_str}"),
            preview_title: "Your 30Fev payment reminder",
            kicker: "Payment control",
            heading: format!("{first_name}, these installments need attention"),
            summary,
            installment_label: "Installment",
            empty_section: "Nothing here.",
            footer_note: "This reminder was generated automatically by 30Fev to help you keep your payment schedule under control.",
            overdue_title: "High Alert: overdue",
            overdue_subtitle: "Unpaid installments before today. These should be reviewed first.",
            due_today_title: "Warning: due today",
            due_today_subtitle: "Installments scheduled for today.",
            due_tomorrow_title: "Warning: due tomorrow",
            due_tomorrow_subtitle: "Installments coming next, so you can prepare before they become overdue.",
        }
    }
}

fn render_text_section(out: &mut String, title: &str, items: &[DueDigestItem], is_pt: bool) {
    let _ = writeln!(out, "{title}");
    for item in items {
        let date_str = format_date_for_locale(item.due_date.date(), is_pt);
        let amount = format_brl_cents(i64::from(item.price).abs());
        let _ = writeln!(
            out,
            "- {} | {date_str} | {amount} | {}/{}",
            item.description, item.number, item.installments_count
        );
    }
    out.push('\n');
}

struct HtmlSection<'a> {
    title: &'a str,
    subtitle: &'a str,
    items: &'a [DueDigestItem],
    is_pt: bool,
    installment_label: &'a str,
    empty_section: &'a str,
    badge_bg: &'a str,
    badge_text: &'a str,
}

fn render_html_section(out: &mut String, section: &HtmlSection<'_>) {
    let _ = write!(
        out,
        "<div style=\"margin-top:22px;\">\
         <h2 style=\"margin:0;color:#0f172a;font-size:18px;font-weight:800;\">{}</h2>\
         <p style=\"margin:4px 0 12px;color:#64748b;font-size:13px;\">{}</p>",
        escape_html(section.title),
        escape_html(section.subtitle)
    );

    if section.items.is_empty() {
        let _ = write!(
            out,
            "<div style=\"border:1px dashed #cbd5e1;border-radius:16px;background:#ffffff;padding:14px;color:#64748b;font-size:13px;\">{}</div>",
            escape_html(section.empty_section)
        );
    } else {
        out.push_str("<table role=\"presentation\" width=\"100%\" cellspacing=\"0\" cellpadding=\"0\" border=\"0\" style=\"border-collapse:separate;border-spacing:0 8px;\">");
        for item in section.items {
            let date_str = format_date_for_locale(item.due_date.date(), section.is_pt);
            let amount = format_brl_cents(i64::from(item.price));
            let bank = item
                .user_bank_account_name
                .as_deref()
                .map_or_default(|b| format!(" · {}", escape_html(b)));
            let _ = write!(
                out,
                "<tr><td style=\"border:1px solid #e2e8f0;border-radius:16px;background:#ffffff;padding:14px 16px;\">\
                 <table role=\"presentation\" width=\"100%\" cellspacing=\"0\" cellpadding=\"0\" border=\"0\"><tr>\
                 <td style=\"vertical-align:top;\">\
                 <div style=\"color:#0f172a;font-size:15px;font-weight:800;\">{}</div>\
                 <div style=\"margin-top:4px;color:#475569;font-size:13px;\">{date_str} · {} {}/{}{bank}</div>\
                 </td>\
                 <td width=\"140\" style=\"width:140px;vertical-align:top;text-align:right;\">\
                 <span style=\"display:inline-block;white-space:nowrap;border-radius:999px;background:{};padding:6px 12px;color:{};font-size:13px;font-weight:900;\">{amount}</span>\
                 </td></tr></table></td></tr>",
                escape_html(&item.description),
                section.installment_label,
                item.number,
                item.installments_count,
                section.badge_bg,
                section.badge_text
            );
        }
        out.push_str("</table>");
    }

    out.push_str("</div>");
}

pub(crate) fn render_digest_content(
    locale: &str,
    first_name: &str,
    today: NaiveDate,
    buckets: &DueDigestBuckets,
) -> (String, String, String) {
    let is_pt = locale.trim().to_ascii_lowercase().starts_with("pt");
    let total_count = buckets.total_count();
    let total_amount = format_brl_cents(buckets.total_cents());
    let copy = build_copy(is_pt, today, first_name, total_count, &total_amount);

    let mut text = String::new();
    let _ = writeln!(text, "{}\n", copy.preview_title);
    render_text_section(&mut text, copy.overdue_title, &buckets.overdue, is_pt);
    render_text_section(&mut text, copy.due_today_title, &buckets.due_today, is_pt);
    render_text_section(&mut text, copy.due_tomorrow_title, &buckets.due_tomorrow, is_pt);
    let _ = writeln!(text, "{}", copy.footer_note);

    let mut html = format!(
        "<!DOCTYPE html><html><body style=\"margin:0;padding:16px;background:#f8fafc;font-family:Arial,Helvetica,sans-serif;\">\
         <table role=\"presentation\" width=\"100%\" cellspacing=\"0\" cellpadding=\"0\" border=\"0\"><tr><td align=\"center\">\
         <table role=\"presentation\" width=\"680\" cellspacing=\"0\" cellpadding=\"0\" border=\"0\" style=\"max-width:680px;width:100%;overflow:hidden;border-radius:24px;background:#0f172a;color:#f8fafc;\">\
         <tr><td style=\"background:#0f172a;background-image:linear-gradient(135deg,#0f172a 0%,#1e293b 52%,#991b1b 100%);padding:30px 28px 24px;\">\
         <p style=\"margin:0 0 8px;color:#fecdd3;font-size:12px;font-weight:800;letter-spacing:0.16em;text-transform:uppercase;\">{}</p>\
         <h1 style=\"margin:0;color:#ffffff;font-size:28px;line-height:1.15;\">{}</h1>\
         <p style=\"margin:14px 0 0;color:#cbd5e1;font-size:15px;line-height:1.5;\">{}</p>\
         </td></tr>\
         <tr><td style=\"background:#111827;\"><table role=\"presentation\" width=\"100%\" cellspacing=\"0\" cellpadding=\"0\" border=\"0\"><tr>\
         <td width=\"33.33%\" style=\"padding:16px 10px;text-align:center;\"><div style=\"color:#fecaca;font-size:26px;font-weight:900;\">{}</div><div style=\"margin-top:6px;color:#cbd5e1;font-size:10px;font-weight:800;letter-spacing:0.12em;text-transform:uppercase;\">{}</div></td>\
         <td width=\"33.33%\" style=\"padding:16px 10px;text-align:center;\"><div style=\"color:#fde68a;font-size:26px;font-weight:900;\">{}</div><div style=\"margin-top:6px;color:#cbd5e1;font-size:10px;font-weight:800;letter-spacing:0.12em;text-transform:uppercase;\">{}</div></td>\
         <td width=\"33.33%\" style=\"padding:16px 10px;text-align:center;\"><div style=\"color:#bfdbfe;font-size:26px;font-weight:900;\">{}</div><div style=\"margin-top:6px;color:#cbd5e1;font-size:10px;font-weight:800;letter-spacing:0.12em;text-transform:uppercase;\">{}</div></td>\
         </tr></table></td></tr>\
         <tr><td style=\"background:#f8fafc;padding:24px;color:#0f172a;\">",
        escape_html(copy.kicker),
        escape_html(&copy.heading),
        escape_html(&copy.summary),
        buckets.overdue.len(),
        escape_html(copy.overdue_title),
        buckets.due_today.len(),
        escape_html(copy.due_today_title),
        buckets.due_tomorrow.len(),
        escape_html(copy.due_tomorrow_title),
    );

    render_html_section(
        &mut html,
        &HtmlSection {
            title: copy.overdue_title,
            subtitle: copy.overdue_subtitle,
            items: &buckets.overdue,
            is_pt,
            installment_label: copy.installment_label,
            empty_section: copy.empty_section,
            badge_bg: "#fee2e2",
            badge_text: "#991b1b",
        },
    );
    render_html_section(
        &mut html,
        &HtmlSection {
            title: copy.due_today_title,
            subtitle: copy.due_today_subtitle,
            items: &buckets.due_today,
            is_pt,
            installment_label: copy.installment_label,
            empty_section: copy.empty_section,
            badge_bg: "#fef3c7",
            badge_text: "#92400e",
        },
    );
    render_html_section(
        &mut html,
        &HtmlSection {
            title: copy.due_tomorrow_title,
            subtitle: copy.due_tomorrow_subtitle,
            items: &buckets.due_tomorrow,
            is_pt,
            installment_label: copy.installment_label,
            empty_section: copy.empty_section,
            badge_bg: "#dbeafe",
            badge_text: "#1e40af",
        },
    );

    let _ = write!(
        html,
        "<div style=\"margin-top:20px;border-radius:14px;background:#e2e8f0;padding:14px 16px;color:#475569;font-size:12px;line-height:1.5;\">{}</div>\
         </td></tr></table></td></tr></table></body></html>",
        escape_html(copy.footer_note)
    );

    (copy.subject, text, html)
}

async fn send_digest_email(
    smtp: &SmtpConfig,
    to_email: &str,
    subject: String,
    text_body: String,
    html_body: String,
) -> Result<(), String> {
    let from_raw = if smtp.from.contains('<') {
        smtp.from.clone()
    } else {
        format!("30Fev <{}>", smtp.from)
    };
    let from_mailbox: Mailbox = from_raw
        .parse()
        .map_err(|err| format!("invalid SMTP_FROM mailbox: {err}"))?;
    let to_mailbox: Mailbox = to_email
        .parse()
        .map_err(|err| format!("invalid recipient mailbox: {err}"))?;

    let email = Message::builder()
        .from(from_mailbox)
        .to(to_mailbox)
        .subject(subject)
        .multipart(MultiPart::alternative_plain_html(text_body, html_body))
        .map_err(|err| format!("failed to build due payments digest email: {err}"))?;

    let transport = AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(&smtp.host)
        .map_err(|err| format!("failed to configure SMTP relay: {err}"))?
        .port(smtp.port)
        .credentials(Credentials::new(smtp.username.clone(), smtp.password.clone()))
        .timeout(Some(StdDuration::from_secs(30)))
        .build();

    transport
        .send(email)
        .await
        .map_err(|err| format!("failed to send due payments digest email: {err}"))?;

    Ok(())
}

async fn load_user_due_buckets(
    pool: &PgPool,
    user_id: i64,
    context_id: i64,
    today: NaiveDate,
) -> Result<DueDigestBuckets, sqlx::Error> {
    let today_start = today.and_hms_opt(0, 0, 0).unwrap_or_default();
    let tomorrow_start = (today + Duration::days(1))
        .and_hms_opt(0, 0, 0)
        .unwrap_or_default();
    let day_after_start = (today + Duration::days(2))
        .and_hms_opt(0, 0, 0)
        .unwrap_or_default();

    let rows = sqlx::query_as::<_, DueDigestItem>(
        "SELECT ct.description, i.price, i.date AS due_date, i.number, \
                COALESCE(ct.cash_installments_count, 1) AS installments_count, \
                uba.user_bank_account_name \
         FROM installments i \
         INNER JOIN cash_transactions ct ON ct.id = i.cash_transaction_id \
         LEFT JOIN user_bank_accounts uba ON uba.id = ct.user_bank_account_id \
         WHERE ct.user_id = $1 AND ct.context_id = $2 \
           AND i.installment_type = 'CashInstallment' \
           AND COALESCE(i.paid, false) = false \
           AND i.date < $3 \
         ORDER BY i.date ASC, i.id ASC",
    )
    .bind(user_id)
    .bind(context_id)
    .bind(day_after_start)
    .fetch_all(pool)
    .await?;

    let mut buckets = DueDigestBuckets::default();
    for item in rows {
        if item.due_date < today_start {
            buckets.overdue.push(item);
        } else if item.due_date < tomorrow_start {
            buckets.due_today.push(item);
        } else {
            buckets.due_tomorrow.push(item);
        }
    }

    Ok(buckets)
}

pub async fn run_due_payments_notifications(
    pool: &PgPool,
    config: &AppConfig,
    today: NaiveDate,
) -> Result<DuePaymentsDispatchStats, sqlx::Error> {
    let users = sqlx::query_as::<_, UserRecipientRow>(
        "SELECT u.id, u.email, COALESCE(p.locale, 'pt-BR') AS locale, \
                p.first_name, ctx.id AS main_context_id \
         FROM users u \
         INNER JOIN contexts ctx ON ctx.user_id = u.id AND ctx.main = true \
         LEFT JOIN user_profiles p ON p.user_id = u.id \
         ORDER BY u.id ASC",
    )
    .fetch_all(pool)
    .await?;

    let mut stats = DuePaymentsDispatchStats {
        users_checked: users.len(),
        ..DuePaymentsDispatchStats::default()
    };

    if config.smtp.is_none() {
        tracing::warn!("SMTP not configured; due-payments digest emails will not be sent");
    }

    for user in users {
        let buckets = load_user_due_buckets(pool, user.id, user.main_context_id, today).await?;
        if !buckets.should_notify() {
            continue;
        }
        stats.users_with_due += 1;

        let Some(smtp) = config.smtp.as_ref() else {
            continue;
        };

        let first_name = user
            .first_name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| user.email.split('@').next().unwrap_or(&user.email));
        let (subject, text_body, html_body) =
            render_digest_content(&user.locale, first_name, today, &buckets);

        match send_digest_email(smtp, &user.email, subject, text_body, html_body).await {
            Ok(()) => {
                stats.emails_sent += 1;
                tracing::info!(
                    user_id = user.id,
                    email = %user.email,
                    overdue = buckets.overdue.len(),
                    due_today = buckets.due_today.len(),
                    due_tomorrow = buckets.due_tomorrow.len(),
                    "due payments digest email sent"
                );
            }
            Err(err) => {
                stats.emails_failed += 1;
                tracing::error!(
                    user_id = user.id,
                    email = %user.email,
                    error = %err,
                    "failed to send due payments digest email"
                );
            }
        }
    }

    Ok(stats)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_brl_cents() {
        assert_eq!(format_brl_cents(0), "R$ 0,00");
        assert_eq!(format_brl_cents(50), "R$ 0,50");
        assert_eq!(format_brl_cents(123_456), "R$ 1.234,56");
        assert_eq!(format_brl_cents(-123_456), "R$ -1.234,56");
        assert_eq!(format_brl_cents(-12_345_678), "R$ -123.456,78");
    }

    #[test]
    fn renders_localized_en_and_pt_br_digests() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 30).unwrap();
        let buckets = DueDigestBuckets {
            overdue: vec![DueDigestItem {
                description: "Internet & Cable".to_owned(),
                price: -9900,
                due_date: NaiveDate::from_ymd_opt(2026, 12, 28)
                    .unwrap()
                    .and_hms_opt(9, 0, 0)
                    .unwrap(),
                number: 1,
                installments_count: 1,
                user_bank_account_name: Some("99PAY".to_owned()),
            }],
            due_today: vec![DueDigestItem {
                description: "Rent".to_owned(),
                price: -250_000,
                due_date: today.and_hms_opt(9, 0, 0).unwrap(),
                number: 2,
                installments_count: 12,
                user_bank_account_name: None,
            }],
            due_tomorrow: vec![],
        };

        let (en_subj, en_text, en_html) = render_digest_content("en", "Alice", today, &buckets);
        assert_eq!(en_subj, "30Fev payment reminder - 2026-12-30");
        assert!(en_text.contains("High Alert: overdue"));
        assert!(en_text.contains("Internet & Cable"));
        assert!(en_text.contains("R$ 99,00"));
        assert!(en_html.contains("Alice, these installments need attention"));
        assert!(en_html.contains("Internet &amp; Cable"));
        assert!(en_html.contains("99PAY"));
        assert!(en_html.contains("30Fev"));

        let (pt_subj, pt_text, pt_html) = render_digest_content("pt-BR", "Luis", today, &buckets);
        assert_eq!(pt_subj, "Lembrete de pagamentos 30Fev - 30/12/2026");
        assert!(pt_text.contains("Alerta alto: atrasadas"));
        assert!(pt_text.contains("Aviso: vencem hoje"));
        assert!(pt_html.contains("Luis, estas parcelas precisam de atencao"));
        assert!(pt_html.contains("Nada por aqui."));
    }
}
