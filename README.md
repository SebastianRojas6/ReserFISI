# ReserFISI ✳

Sistema web de reservas de espacios de la FISI – UNMSM, con acceso por correo institucional. Hecho en Rust con Topcoat y PostgreSQL.

Pasos para iniciarlo

~~~shell
podman start reserfisi-dev-db
~~~

Luego
~~~shell
cargo run
~~~

Si es la primera vez y aún no tienes el contenedor de la base de datos, sigue los pasos de [Preparar la demostración en otra laptop](#preparar-la-demostración-en-otra-laptop).

## Padrón de estudiantes

Solo pueden ingresar los estudiantes activos del padrón. Para cargarlo desde un CSV con las columnas `codigo`, `nombre` y `correo` (separado por comas o por punto y coma, como lo guarda Excel):

~~~shell
cargo run -- importar-padron padron.csv
~~~

Agrega `--desactivar-ausentes` para desactivar a quienes ya no figuren en el archivo. En `fixtures/padron-ejemplo.csv` hay un ejemplo.

También acepta la lista tal como se copia de un sistema académico: código, nombres y apellidos separados por tabulaciones, sin encabezado y sin correo. Guárdala como `padron-*.txt` o `padron-*.csv` en la raíz del proyecto: esos archivos están excluidos de git para no publicar datos personales.

## Acceso con correo

1. El estudiante escribe su código y su correo institucional, y pide una contraseña temporal.
2. ReserFISI la envía a ese correo. Si el padrón ya tiene un correo para el código, debe coincidir; si no lo tiene, debe ser `@unmsm.edu.pe` y corresponder al nombre del estudiante (por ejemplo, `braulio.saldana0@unmsm.edu.pe`). La contraseña temporal vence en 1 hora y sirve una sola vez.
3. Al ingresar con ella, el correo queda verificado en el padrón y el sistema le pide crear su propia contraseña.
4. Puede cambiarla cuando quiera desde su perfil.

Sin `SMTP_HOST` en `.env`, los correos se muestran en la consola (modo desarrollo). Para enviarlos de verdad, completa en `.env` las variables `SMTP_HOST`, `SMTP_PORT`, `SMTP_USERNAME`, `SMTP_PASSWORD` y `MAIL_FROM`. Con Gmail: `SMTP_HOST=smtp.gmail.com`, `SMTP_PORT=587` y una contraseña de aplicación.

## Preparar la demostración en otra laptop

El padrón, las cuentas y las reservas viven en la base de datos de cada laptop: no viajan con git. Para replicar la demo:

1. Trae los últimos cambios del repositorio con `git pull`.
2. Copia `.env.example` como `.env` (en CMD: `copy .env.example .env`).
3. Levanta la base de datos. La primera vez:
   ~~~shell
   podman run -d --name reserfisi-dev-db -e POSTGRES_USER=reserfisi -e POSTGRES_PASSWORD=reserfisi_local -e POSTGRES_DB=reserfisi -p 127.0.0.1:5432:5432 -v reserfisi_pg:/var/lib/postgresql docker.io/library/postgres:18-alpine
   ~~~
   Las siguientes veces: `podman start reserfisi-dev-db`.
4. Recibe `padron-base.txt` por un medio privado (no está en git porque tiene datos de estudiantes reales) y cópialo en la raíz del proyecto.
5. Importa el padrón y los datos de ejemplo:
   ~~~shell
   cargo run -- importar-padron padron-base.txt
   cargo run -- importar-padron fixtures/padron-ejemplo.csv
   ~~~
6. Inicia la app con `cargo run` y abre http://127.0.0.1:3000. Cada estudiante activa su cuenta en esa laptop con «Recibe una temporal»; sin SMTP configurado, la contraseña temporal aparece en la consola.
