use argon2::{
    Argon2, PasswordHash, PasswordHasher, PasswordVerifier,
    password_hash::{
        SaltString,
        rand_core::{OsRng, RngCore},
    },
};
use chrono::{Duration, Utc};
use sha2::{Digest, Sha256};
use sqlx::FromRow;
use topcoat::{
    Result,
    context::{Cx, app_context},
    router::{error::forbidden, request::headers},
};
use uuid::Uuid;

use crate::db::App;

#[derive(FromRow)]
pub struct Student {
    pub id: Uuid,
    pub student_code: String,
    pub full_name: String,
    pub csrf_token: String,
    pub must_change_password: bool,
}

pub fn token_hash(token: &str) -> String {
    format!("{:x}", Sha256::digest(token.as_bytes()))
}

pub fn session_token(cx: &Cx) -> Option<&str> {
    headers(cx)
        .get("cookie")?
        .to_str()
        .ok()?
        .split(';')
        .find_map(|part| part.trim().strip_prefix("reserfisi_session="))
}

pub async fn current(cx: &Cx) -> Result<Option<Student>> {
    let Some(token) = session_token(cx) else {
        return Ok(None);
    };
    let app: &App = app_context(cx);
    Ok(sqlx::query_as("SELECT s.id, s.student_code, r.full_name, se.csrf_token, s.must_change_password FROM sessions se JOIN students s ON s.id = se.student_id JOIN student_roster r ON r.student_code = s.student_code WHERE se.token_hash = $1 AND se.expires_at > now() AND r.active")
        .bind(token_hash(token)).fetch_optional(&app.pool).await?)
}

pub async fn require_session(
    cx: &Cx,
    csrf: &str,
    next: &str,
) -> Result<std::result::Result<Student, String>> {
    let Some(student) = current(cx).await? else {
        return Ok(Err(format!(
            "/?auth=login&notice=session&next={}",
            encode(next)
        )));
    };
    if csrf != student.csrf_token {
        return Err(forbidden().into());
    }
    Ok(Ok(student))
}

pub async fn require(
    cx: &Cx,
    csrf: &str,
    next: &str,
) -> Result<std::result::Result<Student, String>> {
    Ok(match require_session(cx, csrf, next).await? {
        Ok(student) if student.must_change_password => Err(format!(
            "/?auth=password&notice=temporary&next={}",
            encode(next)
        )),
        other => other,
    })
}

pub fn temporary_password() -> String {
    const ALPHABET: &[u8] = b"ABCDEFGHJKMNPQRSTUVWXYZabcdefghjkmnpqrstuvwxyz23456789";
    let mut bytes = [0u8; 12];
    OsRng.fill_bytes(&mut bytes);
    bytes
        .chunks(4)
        .map(|chunk| {
            chunk
                .iter()
                .map(|byte| ALPHABET[*byte as usize % ALPHABET.len()] as char)
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("-")
}

pub fn encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

pub fn safe_next(next: &str) -> Option<&str> {
    let valid = next.starts_with('/')
        && !next.starts_with("//")
        && next.len() <= 2048
        && !next.chars().any(|c| c == '\\' || c.is_control());
    valid.then_some(next)
}

pub fn with_notice(target: &str, notice: &str) -> String {
    let (path, fragment) = match target.split_once('#') {
        Some((path, fragment)) => (path, format!("#{fragment}")),
        None => (target, String::new()),
    };
    let (base, query) = path.split_once('?').unwrap_or((path, ""));
    let mut params: Vec<&str> = query
        .split('&')
        .filter(|pair| !pair.is_empty() && !pair.starts_with("notice="))
        .collect();
    let notice = format!("notice={notice}");
    params.push(&notice);
    format!("{base}?{}{fragment}", params.join("&"))
}

pub async fn create_session(app: &App, student: Uuid) -> Result<String> {
    // Dos UUID aleatorios: 244 bits de entropía. Solo el hash llega a PostgreSQL.
    let token = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
    let csrf = Uuid::new_v4().to_string();
    sqlx::query("DELETE FROM sessions WHERE expires_at <= now()")
        .execute(&app.pool)
        .await?;
    sqlx::query("INSERT INTO sessions (token_hash, student_id, csrf_token, expires_at) VALUES ($1, $2, $3, $4)")
        .bind(token_hash(&token)).bind(student).bind(csrf).bind(Utc::now() + Duration::days(7)).execute(&app.pool).await?;
    Ok(cookie(app, &token, 7 * 24 * 3600))
}

pub fn cookie(app: &App, token: &str, max_age: u32) -> String {
    format!(
        "reserfisi_session={token}; Path=/; HttpOnly; SameSite=Lax; Max-Age={max_age}{}",
        if app.secure_cookies { "; Secure" } else { "" }
    )
}

pub async fn hash_password(password: String) -> Result<String> {
    Ok(tokio::task::spawn_blocking(move || {
        Argon2::default()
            .hash_password(password.as_bytes(), &SaltString::generate(&mut OsRng))
            .map(|hash| hash.to_string())
            .map_err(|error| std::io::Error::other(error.to_string()))
    })
    .await??)
}

pub async fn verify_password(password: String, hash: String) -> Result<bool> {
    Ok(tokio::task::spawn_blocking(move || {
        PasswordHash::new(&hash).is_ok_and(|hash| {
            Argon2::default()
                .verify_password(password.as_bytes(), &hash)
                .is_ok()
        })
    })
    .await?)
}

pub const EMAIL_DOMAIN: &str = "unmsm.edu.pe";

fn fold(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'ä' => 'a',
            'é' | 'è' | 'ë' => 'e',
            'í' | 'ì' | 'ï' => 'i',
            'ó' | 'ò' | 'ö' => 'o',
            'ú' | 'ù' | 'ü' => 'u',
            'ñ' => 'n',
            _ => c,
        })
        .filter(char::is_ascii_alphanumeric)
        .collect()
}

pub fn email_matches_name(email: &str, full_name: &str) -> bool {
    let Some((local, domain)) = email.split_once('@') else {
        return false;
    };
    if domain != EMAIL_DOMAIN {
        return false;
    }
    let local = local.trim_end_matches(|c: char| c.is_ascii_digit());
    let tokens: Vec<String> = full_name
        .split_whitespace()
        .map(fold)
        .filter(|token| !token.is_empty())
        .collect();
    let parts: Vec<&str> = local
        .split(['.', '_', '-'])
        .filter(|part| !part.is_empty())
        .collect();
    let known = |part: &str| {
        (0..tokens.len()).any(|i| (i + 1..=tokens.len()).any(|j| tokens[i..j].concat() == part))
    };
    parts.len() >= 2 && parts.iter().all(|part| known(part))
}
