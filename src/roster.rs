use sqlx::PgPool;

struct Columns {
    code: usize,
    names: Vec<usize>,
    email: Option<usize>,
}

pub fn title_case(name: &str) -> String {
    name.split_whitespace()
        .enumerate()
        .map(|(index, word)| {
            let lower = word.to_lowercase();
            if index > 0 && matches!(lower.as_str(), "de" | "del" | "la" | "las" | "los" | "y") {
                return lower;
            }
            let mut chars = lower.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().chain(chars).collect(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn normalize(header: &str) -> String {
    header
        .trim()
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'á' => 'a',
            'é' => 'e',
            'í' => 'i',
            'ó' => 'o',
            'ú' => 'u',
            _ => c,
        })
        .collect()
}

fn split(line: &str, delimiter: char) -> Vec<String> {
    let mut fields = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                field.push('"');
                chars.next();
            }
            '"' => quoted = !quoted,
            c if c == delimiter && !quoted => fields.push(std::mem::take(&mut field)),
            c => field.push(c),
        }
    }
    fields.push(field);
    fields.into_iter().map(|f| f.trim().to_string()).collect()
}

fn detect(header: &[String]) -> Option<Columns> {
    let find = |names: &[&str]| {
        header
            .iter()
            .position(|h| names.iter().any(|n| normalize(h).contains(n)))
    };
    let code = find(&["codigo", "code"])?;
    let email = find(&["correo", "email", "mail"]);
    let names: Vec<usize> = (0..header.len())
        .filter(|&i| {
            let h = normalize(&header[i]);
            i != code
                && Some(i) != email
                && ["nombre", "name", "apellido"].iter().any(|n| h.contains(n))
        })
        .collect();
    if names.is_empty() {
        return None;
    }
    Some(Columns { code, names, email })
}

fn decode(bytes: &[u8]) -> String {
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    match std::str::from_utf8(bytes) {
        Ok(text) => text.to_string(),
        Err(_) => bytes.iter().map(|&b| b as char).collect(),
    }
}

pub async fn import(pool: &PgPool, path: &str, deactivate_missing: bool) -> Result<(), String> {
    let bytes = std::fs::read(path).map_err(|error| format!("No se pudo leer {path}: {error}"))?;
    let text = decode(&bytes);
    let mut lines = text
        .lines()
        .enumerate()
        .filter(|(_, l)| !l.trim().is_empty());
    let Some((_, first)) = lines.next() else {
        return Err("El archivo está vacío.".into());
    };
    let delimiter = if first.contains('\t') {
        '\t'
    } else if first.matches(';').count() > first.matches(',').count() {
        ';'
    } else {
        ','
    };
    let header = split(first, delimiter);
    let (columns, rows): (Columns, Vec<(usize, &str)>) = match detect(&header) {
        Some(columns) => (columns, lines.collect()),
        None => {
            let email = header.iter().position(|field| field.contains('@'));
            (
                Columns {
                    code: 0,
                    names: (1..header.len()).filter(|&i| Some(i) != email).collect(),
                    email,
                },
                std::iter::once((0, first)).chain(lines).collect(),
            )
        }
    };
    let mut imported = Vec::new();
    let mut errors = Vec::new();
    for (index, line) in rows {
        let fields = split(line, delimiter);
        let field = |i: usize| fields.get(i).map(String::as_str).unwrap_or("");
        let code: String = field(columns.code)
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect();
        let raw_name = columns
            .names
            .iter()
            .map(|&i| field(i))
            .collect::<Vec<_>>()
            .join(" ");
        let name = if raw_name.chars().any(char::is_lowercase) {
            raw_name.split_whitespace().collect::<Vec<_>>().join(" ")
        } else {
            title_case(&raw_name)
        };
        let email = columns.email.map(field).unwrap_or("").to_lowercase();
        let line_number = index + 1;
        if !(6..=12).contains(&code.len()) || !code.chars().all(|c| c.is_ascii_digit()) {
            errors.push(format!("línea {line_number}: código inválido «{code}»"));
            continue;
        }
        if !(3..=120).contains(&name.chars().count()) {
            errors.push(format!("línea {line_number}: nombre inválido"));
            continue;
        }
        if !email.is_empty() && (!email.contains('@') || email.contains(char::is_whitespace)) {
            errors.push(format!("línea {line_number}: correo inválido «{email}»"));
            continue;
        }
        let email = (!email.is_empty()).then_some(email);
        let result = sqlx::query("INSERT INTO student_roster (student_code, full_name, email, active) VALUES ($1, $2, $3, true) ON CONFLICT (student_code) DO UPDATE SET full_name = EXCLUDED.full_name, email = coalesce(EXCLUDED.email, student_roster.email), active = true")
            .bind(&code)
            .bind(&name)
            .bind(&email)
            .execute(pool)
            .await;
        match result {
            Ok(_) => imported.push(code),
            Err(sqlx::Error::Database(error)) if error.is_unique_violation() => {
                errors.push(format!(
                    "línea {line_number}: el correo {} ya pertenece a otro código",
                    email.unwrap_or_default()
                ));
            }
            Err(error) => errors.push(format!("línea {line_number}: {error}")),
        }
    }
    let deactivated = if deactivate_missing && !imported.is_empty() {
        sqlx::query("UPDATE student_roster SET active = false WHERE active AND NOT (student_code = ANY($1))")
            .bind(&imported)
            .execute(pool)
            .await
            .map_err(|error| error.to_string())?
            .rows_affected()
    } else {
        0
    };
    println!(
        "Padrón importado: {} estudiantes activos o actualizados.",
        imported.len()
    );
    if deactivate_missing {
        println!("Desactivados por no figurar en el archivo: {deactivated}.");
    }
    if !errors.is_empty() {
        println!("Filas omitidas ({}):", errors.len());
        for error in &errors {
            println!("  - {error}");
        }
    }
    Ok(())
}
