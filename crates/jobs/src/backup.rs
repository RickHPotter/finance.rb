use chrono::{Duration, Utc};
use finance_db::{AppConfig, SmtpConfig};
use flate2::Compression;
use flate2::write::GzEncoder;
use lettre::message::{Attachment, Mailbox, MultiPart, SinglePart, header::ContentType};
use lettre::transport::smtp::authentication::Credentials;
use lettre::{AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration as StdDuration;
use tokio::process::Command;

const DEFAULT_BACKUP_EMAIL_TO: &str = "luisfla55@gmail.com";
const DEFAULT_MAX_ATTACHMENT_BYTES: u64 = 18 * 1024 * 1024;

#[derive(Debug, Clone)]
pub struct BackupReport {
    pub sql_path: PathBuf,
    pub gz_path: PathBuf,
    pub gz_bytes: u64,
    pub email_sent: bool,
    pub attachment_skipped: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DbConnectionParams {
    pub host: String,
    pub port: u16,
    pub username: String,
    pub password: Option<String>,
    pub database: String,
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Ok(hex_str) = std::str::from_utf8(&bytes[i + 1..i + 3])
            && let Ok(val) = u8::from_str_radix(hex_str, 16)
        {
            out.push(val);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub(crate) fn parse_database_url(database_url: &str) -> Result<DbConnectionParams, String> {
    let rest = database_url
        .strip_prefix("postgres://")
        .or_else(|| database_url.strip_prefix("postgresql://"))
        .ok_or_else(|| "database URL must start with postgres:// or postgresql://".to_owned())?;

    let without_fragment = rest.split('#').next().unwrap_or(rest);
    let without_query = without_fragment.split('?').next().unwrap_or(without_fragment);

    let (auth_part, host_db_part) = without_query
        .rsplit_once('@')
        .ok_or_else(|| "database URL missing credentials separator '@'".to_owned())?;

    let (raw_user, raw_pass) = match auth_part.split_once(':') {
        Some((u, p)) => (u, Some(p)),
        None => (auth_part, None),
    };
    let username = percent_decode(raw_user);
    if username.is_empty() {
        return Err("database URL missing username".to_owned());
    }
    let password = raw_pass.map(percent_decode);

    let (host_port, raw_db) = host_db_part
        .split_once('/')
        .ok_or_else(|| "database URL missing database name".to_owned())?;
    let database = percent_decode(raw_db);
    if database.is_empty() {
        return Err("database URL missing database name".to_owned());
    }

    let (host, port) = if let Some(after_bracket) = host_port.strip_prefix('[') {
        let (ipv6, tail) = after_bracket
            .split_once(']')
            .ok_or_else(|| "database URL has unclosed IPv6 host bracket".to_owned())?;
        let port = if let Some(port_str) = tail.strip_prefix(':') {
            port_str
                .parse::<u16>()
                .map_err(|_| format!("invalid database port: {port_str}"))?
        } else {
            5432
        };
        (ipv6.to_owned(), port)
    } else if let Some((h, port_str)) = host_port.rsplit_once(':') {
        let port = port_str
            .parse::<u16>()
            .map_err(|_| format!("invalid database port: {port_str}"))?;
        (h.to_owned(), port)
    } else {
        (host_port.to_owned(), 5432)
    };

    if host.is_empty() {
        return Err("database URL missing host".to_owned());
    }

    Ok(DbConnectionParams {
        host,
        port,
        username,
        password,
        database,
    })
}

pub(crate) fn compress_bytes_to_gzip(data: &[u8]) -> Result<Vec<u8>, String> {
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    encoder
        .write_all(data)
        .map_err(|err| format!("failed to compress backup data: {err}"))?;
    encoder
        .finish()
        .map_err(|err| format!("failed to finalize gzip stream: {err}"))
}

fn human_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    #[allow(clippy::cast_precision_loss)]
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.2} MB", b / MB)
    } else if b >= KB {
        format!("{:.2} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

fn parse_mailbox(raw: &str, label: &str) -> Result<Mailbox, String> {
    let formatted = if raw.contains('<') {
        raw.to_owned()
    } else if label == "SMTP_FROM" {
        format!("30Fev <{raw}>")
    } else {
        raw.to_owned()
    };
    formatted
        .parse()
        .map_err(|err| format!("invalid {label} mailbox: {err}"))
}

pub(crate) fn build_backup_email(
    from_raw: &str,
    to_raw: &str,
    timestamp_display: &str,
    sql_path: &Path,
    gz_path: &Path,
    gz_bytes: &[u8],
    max_attachment_bytes: u64,
) -> Result<(Message, bool), String> {
    let from_mailbox = parse_mailbox(from_raw, "SMTP_FROM")?;
    let to_mailbox = parse_mailbox(to_raw, "DB_BACKUP_EMAIL_TO")?;
    let subject = format!("Database Backup - {timestamp_display}");
    let gz_len = u64::try_from(gz_bytes.len()).unwrap_or(u64::MAX);
    let attachment_skipped = gz_len > max_attachment_bytes;

    let email = if attachment_skipped {
        let body = format!(
            "The database backup was created, but the attachment was skipped.\n\n\
             Raw backup file on server: {}\n\
             Compressed backup file on server: {} ({})\n\
             Reason: Compressed backup exceeded the email attachment limit ({}).\n",
            sql_path.display(),
            gz_path.display(),
            human_size(gz_len),
            human_size(max_attachment_bytes)
        );
        Message::builder()
            .from(from_mailbox)
            .to(to_mailbox)
            .subject(subject)
            .header(ContentType::TEXT_PLAIN)
            .body(body)
            .map_err(|err| format!("failed to build backup email: {err}"))?
    } else {
        let filename = gz_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("backup.sql.gz")
            .to_owned();
        let body = format!(
            "Attached is the latest database backup.\n\n\
             Raw backup file on server: {}\n\
             Email attachment: {} ({})\n",
            sql_path.display(),
            gz_path.display(),
            human_size(gz_len)
        );
        let gzip_type = ContentType::parse("application/gzip")
            .map_err(|err| format!("invalid gzip content type: {err}"))?;
        let attachment = Attachment::new(filename).body(gz_bytes.to_vec(), gzip_type);
        let multipart = MultiPart::mixed()
            .singlepart(SinglePart::plain(body))
            .singlepart(attachment);

        Message::builder()
            .from(from_mailbox)
            .to(to_mailbox)
            .subject(subject)
            .multipart(multipart)
            .map_err(|err| format!("failed to build backup email: {err}"))?
    };

    Ok((email, attachment_skipped))
}

async fn send_smtp_email(smtp: &SmtpConfig, email: Message) -> Result<(), String> {
    let transport = AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(&smtp.host)
        .map_err(|err| format!("failed to configure SMTP relay: {err}"))?
        .port(smtp.port)
        .credentials(Credentials::new(smtp.username.clone(), smtp.password.clone()))
        .timeout(Some(StdDuration::from_secs(60)))
        .build();

    transport
        .send(email)
        .await
        .map_err(|err| format!("failed to send SMTP backup email: {err}"))?;

    Ok(())
}

pub async fn run_daily_backup(config: &AppConfig) -> Result<BackupReport, String> {
    let conn = parse_database_url(&config.database_url)?;

    let backup_dir = std::env::var("DB_BACKUP_DIR")
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .map_or_else(|| config.storage_root.join("backups"), PathBuf::from);
    std::fs::create_dir_all(&backup_dir)
        .map_err(|err| format!("failed to create backup directory {}: {err}", backup_dir.display()))?;

    let brt_now = Utc::now() - Duration::hours(3);
    let ts_file = brt_now.format("%Y%m%d_%H%M%S").to_string();
    let ts_display = brt_now.format("%Y-%m-%d %H:%M").to_string();
    let sql_path = backup_dir.join(format!("backup_{ts_file}.sql"));
    let gz_path = backup_dir.join(format!("backup_{ts_file}.sql.gz"));

    let mut cmd = Command::new("pg_dump");
    cmd.args([
        "--inserts",
        "--column-inserts",
        "-h",
        &conn.host,
        "-p",
        &conn.port.to_string(),
        "-U",
        &conn.username,
        &conn.database,
    ]);
    if let Some(ref password) = conn.password {
        cmd.env("PGPASSWORD", password);
    }

    let output = cmd
        .output()
        .await
        .map_err(|err| format!("failed to execute pg_dump: {err}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        let detail = if stderr.trim().is_empty() {
            stdout.trim()
        } else {
            stderr.trim()
        };
        return Err(format!("pg_dump failed ({}): {detail}", output.status));
    }

    std::fs::write(&sql_path, &output.stdout)
        .map_err(|err| format!("failed to write SQL backup {}: {err}", sql_path.display()))?;

    let gz_data = compress_bytes_to_gzip(&output.stdout)?;
    std::fs::write(&gz_path, &gz_data)
        .map_err(|err| format!("failed to write gzip backup {}: {err}", gz_path.display()))?;

    let gz_bytes = u64::try_from(gz_data.len()).unwrap_or(u64::MAX);
    tracing::info!(
        sql_path = %sql_path.display(),
        gz_path = %gz_path.display(),
        gz_bytes,
        "database backup saved"
    );

    let to_email = std::env::var("DB_BACKUP_EMAIL_TO")
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| DEFAULT_BACKUP_EMAIL_TO.to_owned());
    let max_attachment_bytes = std::env::var("DB_BACKUP_EMAIL_MAX_ATTACHMENT_BYTES")
        .ok()
        .and_then(|s| s.trim().parse::<u64>().ok())
        .unwrap_or(DEFAULT_MAX_ATTACHMENT_BYTES);

    let (email_sent, attachment_skipped) = if let Some(smtp) = config.smtp.as_ref() {
        let (email, skipped) = build_backup_email(
            &smtp.from,
            &to_email,
            &ts_display,
            &sql_path,
            &gz_path,
            &gz_data,
            max_attachment_bytes,
        )?;
        send_smtp_email(smtp, email).await?;
        tracing::info!(
            to = %to_email,
            attachment_skipped = skipped,
            "database backup email sent"
        );
        (true, skipped)
    } else {
        let skipped = gz_bytes > max_attachment_bytes;
        tracing::warn!(
            to = %to_email,
            "SMTP not configured; skipping database backup email"
        );
        (false, skipped)
    };

    Ok(BackupReport {
        sql_path,
        gz_path,
        gz_bytes,
        email_sent,
        attachment_skipped,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::read::GzDecoder;
    use std::io::Read;

    #[test]
    fn parses_database_urls() {
        let full = parse_database_url("postgres://alice:p%40ss%3A1@db.local:5434/finance?sslmode=disable")
            .expect("parse full url");
        assert_eq!(
            full,
            DbConnectionParams {
                host: "db.local".to_owned(),
                port: 5434,
                username: "alice".to_owned(),
                password: Some("p@ss:1".to_owned()),
                database: "finance".to_owned(),
            }
        );

        let no_port = parse_database_url("postgresql://postgres@financerb-db/finance_homolog")
            .expect("parse url without port or password");
        assert_eq!(
            no_port,
            DbConnectionParams {
                host: "financerb-db".to_owned(),
                port: 5432,
                username: "postgres".to_owned(),
                password: None,
                database: "finance_homolog".to_owned(),
            }
        );

        assert!(parse_database_url("mysql://root@localhost/db").is_err());
    }

    #[test]
    fn compresses_bytes_to_valid_gzip() {
        let raw = b"CREATE TABLE test (id integer);\nINSERT INTO test (id) VALUES (1);\n";
        let gz = compress_bytes_to_gzip(raw).expect("compress");
        let mut decoder = GzDecoder::new(&gz[..]);
        let mut plain = Vec::new();
        decoder.read_to_end(&mut plain).expect("decompress");
        assert_eq!(plain, raw);
    }

    #[test]
    fn builds_backup_email_with_and_without_attachment() {
        let sql_path = Path::new("/rails/storage/backups/backup_20261230_000000.sql");
        let gz_path = Path::new("/rails/storage/backups/backup_20261230_000000.sql.gz");
        let gz_bytes = b"gzip-payload-bytes";

        let (attached, skipped_false) = build_backup_email(
            "sender@example.com",
            "dest@example.com",
            "2026-12-30 00:00",
            sql_path,
            gz_path,
            gz_bytes,
            1024,
        )
        .expect("build attached email");
        assert!(!skipped_false);
        let attached_raw = String::from_utf8(attached.formatted()).expect("utf8");
        assert!(attached_raw.contains("Database Backup - 2026-12-30 00:00"));
        assert!(attached_raw.contains("backup_20261230_000000.sql.gz"));
        assert!(attached_raw.contains("application/gzip"));

        let (no_attach, skipped_true) = build_backup_email(
            "sender@example.com",
            "dest@example.com",
            "2026-12-30 00:00",
            sql_path,
            gz_path,
            gz_bytes,
            4,
        )
        .expect("build skipped-attachment email");
        assert!(skipped_true);
        let skipped_raw = String::from_utf8(no_attach.formatted()).expect("utf8");
        assert!(skipped_raw.contains("attachment was skipped"));
        assert!(!skipped_raw.contains("application/gzip"));
    }
}
