# dev-survey — context for Claude

## Why this project exists
I'm using this project to **learn Rust**. I come from Node/TypeScript. Building the
Nigerian Developer Survey backend is the vehicle; learning is the goal.

## How to help me
- **Explain, don't write.** I write the code myself. Explain concepts, point out what's
  wrong and why, and give small illustrative snippets. Don't hand me finished
  implementations or edit my source files unless I explicitly ask.
- **Keep answers short.** Lead with the answer, then the why.
- **Bridge from Node** when it helps (e.g. `nest` ≈ `app.use(prefix, router)`).
- **"Is this good?" / "Why this error?"** → run `cargo check` (or read the file) and
  answer from the real compiler output, not guesses. Point out the next error that's
  hiding behind the current one.
- **Teach idioms.** Tell me when something works but isn't idiomatic, and what the
  idiomatic form is.
- Verify library behaviour against the installed crate source in `~/.cargo/registry`
  when unsure. Versions matter (see below).

## Stack & conventions
- Rust edition 2024, Cargo workspace: root crate + `migration/`.
- **axum 0.8**, tower-http, tokio. Shared state is `SharedState = Arc<AppState>`;
  routers are `Router<SharedState>` until `.with_state` in `main.rs`. Routes are
  nested under `/api/v1`.
- **SeaORM 2.0** (not sqlx). Migration-first: write migration → run it →
  regenerate entities → use them.
  - Entities live in `src/entities/` + `src/entities.rs`. Generated in **dense** format
    with serde; never hand-edit them.
  - Regenerate: `sea-orm-cli generate entity -o src/entities --entity-format dense --with-serde serialize`,
    then delete the `src/entities/mod.rs` it recreates.
- **Modern module style:** `foo.rs` + `foo/` folder, never `mod.rs`.
- Errors: `ApiError` in `src/errors.rs` implements `IntoResponse`; `From<DbErr>` lets
  handlers use `?`.
- Seeding: `src/db/seeders.rs`, seed data in `src/seeds/`.
- Specs: `README.md` / `README2.md` (lower-level spec). The spec predates the switch
  to SeaORM, so its sqlx/SQL-file details are outdated; the code is the source of truth.
