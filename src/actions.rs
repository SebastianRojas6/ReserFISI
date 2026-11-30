use serde::Deserialize;
use topcoat::{
    Result,
    context::{Cx, app_context},
    router::{Body, content::Form, response::Response, route},
};
use uuid::Uuid;

use crate::{
    auth,
    db::{self, App, BookingForm},
    ui,
};

pub fn see_other(location: &str, cookie: Option<String>) -> Result<Response> {
    let mut response = Response::builder()
        .status(303)
        .header("location", location)
        .header("cache-control", "no-store");
    if let Some(cookie) = cookie {
        response = response.header("set-cookie", cookie);
    }
    Ok(response.body(Body::empty())?)
}

fn auth_url(mode: &str, notice: &str, code: &str, next: &str) -> String {
    let code: String = code
        .trim()
        .chars()
        .filter(char::is_ascii_digit)
        .take(12)
        .collect();
    let mut url = format!("/?auth={mode}&notice={notice}");
    if !code.is_empty() {
        url.push_str(&format!("&code={code}"));
    }
    if let Some(next) = auth::safe_next(next) {
        url.push_str(&format!("&next={}", auth::encode(next)));
    }
    url
}

fn after_login(next: &str) -> String {
    auth::with_notice(auth::safe_next(next).unwrap_or("/"), "welcome")
}

async fn replace_session(cx: &Cx, app: &App, student: Uuid) -> Result<String> {
    if let Some(old) = auth::session_token(cx) {
        sqlx::query("DELETE FROM sessions WHERE token_hash = $1")
            .bind(auth::token_hash(old))
            .execute(&app.pool)
            .await?;
    }
    auth::create_session(app, student).await
}

#[derive(Deserialize)]
pub struct AccessForm {
    student_code: String,
    #[serde(default)]
    email: String,
    #[serde(default)]
    next: String,
}

#[route(POST "/auth/access")]
pub async fn access(cx: &Cx, Form(form): Form<AccessForm>) -> Result<Response> {
    let app: &App = app_context(cx);
    let code = form.student_code.trim().to_string();
    let sent = auth_url("login", "sent", &code, &form.next);
    let typed = form.email.trim().to_lowercase();
    let retry = |notice: &str| {
        let mut url = auth_url("access", notice, &code, &form.next);
        if !typed.is_empty() {
            url.push_str(&format!("&email={}", auth::encode(&typed)));
        }
        url
    };
    let roster: Option<(String, Option<String>)> = sqlx::query_as(
        "SELECT full_name, email FROM student_roster WHERE student_code = $1 AND active",
    )
    .bind(&code)
    .fetch_optional(&app.pool)
    .await?;
    let Some((full_name, roster_email)) = roster else {
        return see_other(&sent, None);
    };
    let pending_email = match &roster_email {
        Some(email) if !typed.is_empty() && &typed != email => {
            return see_other(&retry("email_mismatch"), None);
        }
        Some(_) => None,
        None => {
            if !typed.ends_with(&format!("@{}", auth::EMAIL_DOMAIN)) {
                return see_other(&retry("email_domain"), None);
            }
            if !auth::email_matches_name(&typed, &full_name) {
                return see_other(&retry("email_name"), None);
            }
            let taken: bool =
                sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM student_roster WHERE email = $1)")
                    .bind(&typed)
                    .fetch_one(&app.pool)
                    .await?;
            if taken {
                return see_other(&retry("email_taken"), None);
            }
            Some(typed.clone())
        }
    };
    let email = roster_email.unwrap_or_else(|| typed.clone());
    let recent: Option<bool> = sqlx::query_scalar(
        "SELECT coalesce(last_email_at > now() - interval '2 minutes', false) FROM students WHERE student_code = $1",
    )
    .bind(&code)
    .fetch_optional(&app.pool)
    .await?;
    if recent == Some(true) {
        return see_other(&sent, None);
    }
    let password = auth::temporary_password();
    let hash = auth::hash_password(password.clone()).await?;
    sqlx::query("INSERT INTO students (id, student_code, temporary_hash, temporary_expires_at, last_email_at, pending_email) VALUES ($1, $2, $3, now() + interval '1 hour', now(), $4) ON CONFLICT (student_code) DO UPDATE SET temporary_hash = EXCLUDED.temporary_hash, temporary_expires_at = EXCLUDED.temporary_expires_at, last_email_at = EXCLUDED.last_email_at, pending_email = EXCLUDED.pending_email")
        .bind(Uuid::new_v4())
        .bind(&code)
        .bind(hash)
        .bind(&pending_email)
        .execute(&app.pool)
        .await?;
    let first_name = full_name.split_whitespace().next().unwrap_or("estudiante");
    let body = format!(
        "Hola, {first_name}:\n\nTu contraseña temporal para ingresar a ReserFISI es:\n\n    {password}\n\nIngresa con tu código de estudiante ({code}) y esta contraseña. Vence en 1 hora y solo sirve una vez: al ingresar, te pediremos crear tu propia contraseña.\n\nSi no la solicitaste, ignora este correo. Tu contraseña actual, si ya tienes una, sigue funcionando.\n\nReserFISI\nFacultad de Ingeniería de Sistemas e Informática · UNMSM\n"
    );
    if !app
        .mailer
        .send(
            &full_name,
            &email,
            "Tu contraseña temporal de ReserFISI",
            body,
        )
        .await
    {
        sqlx::query("UPDATE students SET temporary_hash = NULL, temporary_expires_at = NULL, last_email_at = NULL, pending_email = NULL WHERE student_code = $1")
            .bind(&code)
            .execute(&app.pool)
            .await?;
        return see_other(&auth_url("access", "mail", &code, &form.next), None);
    }
    see_other(&sent, None)
}

#[derive(Deserialize)]
pub struct LoginForm {
    student_code: String,
    password: String,
    #[serde(default)]
    next: String,
}

#[route(POST "/auth/login")]
pub async fn login(cx: &Cx, Form(form): Form<LoginForm>) -> Result<Response> {
    let app: &App = app_context(cx);
    let failed = auth_url("login", "credentials", &form.student_code, &form.next);
    if form.password.len() > 512 {
        return see_other(&failed, None);
    }
    let student: Option<(Uuid, Option<String>, Option<String>)> = sqlx::query_as("SELECT s.id, s.password_hash, CASE WHEN s.temporary_expires_at > now() THEN s.temporary_hash END FROM students s JOIN student_roster r ON r.student_code = s.student_code WHERE s.student_code = $1 AND r.active")
        .bind(form.student_code.trim())
        .fetch_optional(&app.pool)
        .await?;
    let Some((id, password_hash, temporary_hash)) = student else {
        return see_other(&failed, None);
    };
    if let Some(hash) = password_hash
        && auth::verify_password(form.password.clone(), hash).await?
    {
        sqlx::query("UPDATE students SET must_change_password = false, temporary_hash = NULL, temporary_expires_at = NULL WHERE id = $1")
            .bind(id)
            .execute(&app.pool)
            .await?;
        return see_other(
            &after_login(&form.next),
            Some(replace_session(cx, app, id).await?),
        );
    }
    if let Some(hash) = temporary_hash
        && auth::verify_password(form.password.trim().to_string(), hash).await?
    {
        let verified = sqlx::query("UPDATE student_roster r SET email = s.pending_email FROM students s WHERE s.id = $1 AND s.pending_email IS NOT NULL AND r.student_code = s.student_code AND r.email IS NULL")
            .bind(id)
            .execute(&app.pool)
            .await;
        if let Err(error) = verified {
            tracing::warn!(%error, "No se pudo guardar el correo verificado");
        }
        sqlx::query("UPDATE students SET must_change_password = true, temporary_hash = NULL, temporary_expires_at = NULL, pending_email = NULL WHERE id = $1")
            .bind(id)
            .execute(&app.pool)
            .await?;
        let mut target = "/?auth=password&notice=temporary".to_string();
        if let Some(next) = auth::safe_next(&form.next) {
            target.push_str(&format!("&next={}", auth::encode(next)));
        }
        return see_other(&target, Some(replace_session(cx, app, id).await?));
    }
    see_other(&failed, None)
}

#[derive(Deserialize)]
pub struct PasswordForm {
    csrf: String,
    #[serde(default)]
    current: String,
    password: String,
    confirm: String,
    #[serde(default)]
    next: String,
}

#[route(POST "/auth/password")]
pub async fn change_password(cx: &Cx, Form(form): Form<PasswordForm>) -> Result<Response> {
    let student = match auth::require_session(cx, &form.csrf, "/?auth=password").await? {
        Ok(student) => student,
        Err(location) => return see_other(&location, None),
    };
    let app: &App = app_context(cx);
    let retry = |notice: &str| auth_url("password", notice, "", &form.next);
    if !(10..=128).contains(&form.password.chars().count()) {
        return see_other(&retry("password"), None);
    }
    if form.password != form.confirm {
        return see_other(&retry("mismatch"), None);
    }
    if !student.must_change_password {
        let hash: Option<String> =
            sqlx::query_scalar("SELECT password_hash FROM students WHERE id = $1")
                .bind(student.id)
                .fetch_one(&app.pool)
                .await?;
        let valid = match hash {
            Some(hash) => auth::verify_password(form.current, hash).await?,
            None => false,
        };
        if !valid {
            return see_other(&retry("current"), None);
        }
    }
    let hash = auth::hash_password(form.password).await?;
    sqlx::query("UPDATE students SET password_hash = $1, must_change_password = false, temporary_hash = NULL, temporary_expires_at = NULL WHERE id = $2")
        .bind(hash)
        .bind(student.id)
        .execute(&app.pool)
        .await?;
    if let Some(token) = auth::session_token(cx) {
        sqlx::query("DELETE FROM sessions WHERE student_id = $1 AND token_hash <> $2")
            .bind(student.id)
            .bind(auth::token_hash(token))
            .execute(&app.pool)
            .await?;
    }
    see_other(
        &auth::with_notice(
            auth::safe_next(&form.next).unwrap_or("/"),
            "password_changed",
        ),
        None,
    )
}

#[derive(Deserialize)]
pub struct CsrfForm {
    csrf: String,
}

#[route(POST "/auth/logout")]
pub async fn logout(cx: &Cx, Form(form): Form<CsrfForm>) -> Result<Response> {
    if let Err(location) = auth::require_session(cx, &form.csrf, "/").await? {
        return see_other(&location, None);
    }
    let app: &App = app_context(cx);
    if let Some(token) = auth::session_token(cx) {
        sqlx::query("DELETE FROM sessions WHERE token_hash = $1")
            .bind(auth::token_hash(token))
            .execute(&app.pool)
            .await?;
    }
    see_other("/", Some(auth::cookie(app, "", 0)))
}

#[route(POST "/reservations")]
pub async fn reserve(cx: &Cx, Form(form): Form<BookingForm>) -> Result<Response> {
    let retry = ui::booking_href(
        form.date,
        form.space_id,
        Some(form.start),
        Some(form.end),
        &form.purpose,
        Some(form.attendees),
    );
    let student = match auth::require(cx, &form.csrf, &retry).await? {
        Ok(student) => student,
        Err(location) => return see_other(&location, None),
    };
    let app: &App = app_context(cx);
    match db::reserve(&app.pool, student.id, &form).await {
        Ok(id) => see_other(
            &format!("/?view=my&notice=reserved&id={id}#mis-reservas"),
            None,
        ),
        Err(message) => see_other(&auth::with_notice(&retry, message), None),
    }
}

#[derive(Deserialize)]
pub struct CancelForm {
    csrf: String,
    id: Uuid,
}

#[route(POST "/reservations/cancel")]
pub async fn cancel(cx: &Cx, Form(form): Form<CancelForm>) -> Result<Response> {
    let student = match auth::require(cx, &form.csrf, "/?view=my#mis-reservas").await? {
        Ok(student) => student,
        Err(location) => return see_other(&location, None),
    };
    let app: &App = app_context(cx);
    let result = sqlx::query("UPDATE reservations SET cancelled_at = now() WHERE id = $1 AND student_id = $2 AND cancelled_at IS NULL AND starts_at > now()")
        .bind(form.id).bind(student.id).execute(&app.pool).await?;
    see_other(
        if result.rows_affected() == 1 {
            "/?view=my&notice=cancelled#mis-reservas"
        } else {
            "/?view=my&notice=cannot_cancel#mis-reservas"
        },
        None,
    )
}
