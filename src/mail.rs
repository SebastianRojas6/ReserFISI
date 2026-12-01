use lettre::{
    AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor,
    message::{Mailbox, header::ContentType},
    transport::smtp::authentication::Credentials,
};

#[derive(Clone)]
pub struct Mailer {
    transport: Option<AsyncSmtpTransport<Tokio1Executor>>,
    from: Mailbox,
}

fn env(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

impl Mailer {
    pub fn from_env() -> Result<Self, String> {
        let from = env("MAIL_FROM")
            .unwrap_or_else(|| "ReserFISI <no-responder@reserfisi.local>".into())
            .parse::<Mailbox>()
            .map_err(|error| format!("MAIL_FROM no es una dirección válida: {error}"))?;
        let Some(host) = env("SMTP_HOST") else {
            tracing::warn!(
                "SMTP_HOST no está configurado: los correos se mostrarán en esta consola. Úsalo solo en desarrollo."
            );
            return Ok(Self {
                transport: None,
                from,
            });
        };
        let port: u16 = env("SMTP_PORT")
            .map(|port| {
                port.parse()
                    .map_err(|_| "SMTP_PORT debe ser un número".to_string())
            })
            .transpose()?
            .unwrap_or(587);
        let builder = if port == 465 {
            AsyncSmtpTransport::<Tokio1Executor>::relay(&host)
        } else {
            AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(&host)
        }
        .map_err(|error| format!("No se pudo preparar SMTP: {error}"))?
        .port(port)
        .timeout(Some(std::time::Duration::from_secs(15)));
        let builder = match (env("SMTP_USERNAME"), env("SMTP_PASSWORD")) {
            (Some(user), Some(password)) => builder.credentials(Credentials::new(user, password)),
            _ => builder,
        };
        tracing::info!(%host, port, "Correo configurado por SMTP");
        Ok(Self {
            transport: Some(builder.build()),
            from,
        })
    }

    pub async fn send(&self, to_name: &str, to_email: &str, subject: &str, body: String) -> bool {
        let Some(transport) = &self.transport else {
            tracing::info!(
                "\n----- Correo (modo desarrollo) -----\nPara: {to_name} <{to_email}>\nAsunto: {subject}\n\n{body}\n------------------------------------"
            );
            return true;
        };
        let to = match format!("{to_name} <{to_email}>").parse::<Mailbox>() {
            Ok(to) => to,
            Err(error) => {
                tracing::error!(%error, "Dirección de correo inválida en el padrón");
                return false;
            }
        };
        let message = match Message::builder()
            .from(self.from.clone())
            .to(to)
            .subject(subject)
            .header(ContentType::TEXT_PLAIN)
            .body(body)
        {
            Ok(message) => message,
            Err(error) => {
                tracing::error!(%error, "No se pudo armar el correo");
                return false;
            }
        };
        match transport.send(message).await {
            Ok(_) => true,
            Err(error) => {
                tracing::error!(%error, "No se pudo enviar el correo");
                false
            }
        }
    }
}
