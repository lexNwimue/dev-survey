# Nigerian Developer Survey — Lower-Level Technical Spec

## Table of contents

1. [Project structure](#1-project-structure)
2. [Database schema](#2-database-schema)
3. [Enum definitions](#3-enum-definitions)
4. [Question and answer types](#4-question-and-answer-types)
5. [Shared application state](#5-shared-application-state)
6. [Error handling strategy](#6-error-handling-strategy)
7. [API contracts](#7-api-contracts)
8. [Request and response shapes](#8-request-and-response-shapes)
9. [Auth implementation](#9-auth-implementation)
10. [Profile dual-write logic](#10-profile-dual-write-logic)
11. [Skip logic](#11-skip-logic)
12. [Seed structure](#12-seed-structure)

---

## 1. Project structure

**Stack:** Rust (edition 2024), axum 0.8, tower-http, tokio, SeaORM 2.0 on PostgreSQL, tracing.

The backend is a Cargo workspace with two members: the application crate (root) and the `migration` crate. No microservices. Module organisation follows the modern Rust convention: named files instead of `mod.rs`, with a sibling `foo.rs` declaring the submodules in `foo/`.

Files marked *(planned)* are part of the design but not written yet.

```
dev-survey/
├── Cargo.toml                      # Workspace root + application crate
├── Cargo.lock
├── Makefile                        # dev / test / build / db-* shortcuts
├── .env                            # DATABASE_URL, PORT, ADMIN_TOKEN (not committed)
├── migration/                      # SeaORM migration crate (workspace member)
│   ├── Cargo.toml
│   └── src/
│       ├── lib.rs                  # Migrator: ordered list of all migrations
│       ├── main.rs                 # Migration CLI entry point
│       ├── helpers.rs              # add_updated_at_trigger() helper
│       ├── m20261024_234908_create_survey_table.rs
│       ├── m20261025_004250_add_updated_at_trigger.rs
│       ├── m20261025_010000_create_users_table.rs
│       ├── m20261025_010100_create_sections_table.rs
│       ├── m20261025_010200_create_questions_table.rs
│       ├── m20261025_010300_create_user_surveys_table.rs
│       ├── m20261025_010400_create_responses_table.rs
│       └── m20261115_035124_survey_year.rs
└── src/
    ├── main.rs                     # Entry point: tracing, env, DB, router, serve
    ├── lib.rs                      # Declares the crate's top-level modules
    ├── env_config.rs               # EnvConfig: loads environment variables
    ├── state.rs                    # AppState + SharedState (Arc<AppState>)
    ├── errors.rs                   # ApiError and its IntoResponse mapping
    ├── db.rs                       # Declares db submodules
    ├── db/
    │   ├── config.rs               # connect_db(): pool, then migrations, then seed
    │   ├── migration.rs            # run_migrations(): Migrator::up on startup
    │   └── seeders.rs              # seed_db(): survey structure seeding
    ├── seeds/                      # Seed data (JSON)
    │   ├── survey_seed.json
    │   ├── section_1_questions_seed.json
    │   └── section_2_questions_seed.json
    ├── entities.rs                 # Declares entity modules (generated)
    ├── entities/                   # SeaORM entities, generated from the DB (dense format)
    │   ├── prelude.rs
    │   ├── surveys.rs
    │   ├── sections.rs
    │   ├── questions.rs
    │   ├── responses.rs
    │   ├── user_surveys.rs
    │   └── users.rs
    ├── enums/                      # Enum definitions (in progress)
    ├── handlers.rs                 # all_routes(): router assembly, /api/v1 nesting, fallbacks, layers
    ├── handlers/
    │   ├── survey.rs               # Public survey endpoints
    │   ├── meta.rs                 # GET /meta/enums (planned)
    │   ├── responses.rs            # Answer submission and skip endpoints (planned)
    │   ├── results.rs              # Public results endpoint (planned)
    │   ├── admin.rs                # Declares admin handler submodules (planned)
    │   └── admin/                  # surveys.rs, results.rs, users.rs (planned)
    ├── models.rs                   # (planned)
    ├── models/                     # Domain types: QuestionKind, AnswerValue (planned)
    ├── middleware.rs               # (planned)
    ├── middleware/
    │   └── auth.rs                 # x-api-key extractor for admin routes (planned)
    ├── repository.rs               # (planned)
    └── repository/                 # (planned)
        ├── users.rs                # User queries
        ├── surveys.rs              # Survey queries
        ├── sections.rs             # Section queries (read-only)
        ├── questions.rs            # Question queries (read-only)
        ├── responses.rs            # Response upsert + dual-write
        ├── user_surveys.rs         # UserSurvey queries
        └── results.rs              # Aggregation queries
```

There is no separate seed binary. On startup, `connect_db` builds the connection pool, runs all pending migrations, then calls `seed_db`. See [section 12](#12-seed-structure).

**Layer responsibilities:**

`handlers/`: axum handler functions. Deserialise the request, call into `repository/`, serialise the response. No business logic beyond input validation.

`repository/`: all database interaction. Plain functions, no traits. SeaORM queries live here. Functions return domain types or `ApiError`. Transactions are managed here.

`entities/`: SeaORM entities (`Entity`, `Model`, `ActiveModel`, relations), one module per table. **Generated, never hand-edited**: custom logic goes in `repository/` or in separate `impl` blocks outside `entities/`. Not used as request/response bodies where the API shape diverges from the row (see section 8).

`models/`: domain types that aren't database rows, such as `QuestionKind` and `AnswerValue` (section 4). Built from entity `Model`s in the repository layer.

`enums/`: all enum definitions. Single source of truth. Consumed by `/meta/enums` and by the repository layer for profile field mapping.

`errors.rs`: the single `ApiError` type. All error paths in the application funnel through here.

### Development workflow

The schema is migration-first:

1. Write a migration in `migration/src/` and register it in `migration/src/lib.rs`. Never edit a migration that has already been applied; add a new one.
2. Apply it: `make db-migrate`, or start the server, which runs pending migrations on boot.
3. Regenerate entities: `make db-generate`, which runs `sea-orm-cli generate entity -o ./src/entities --entity-format dense --with-serde both`. The CLI recreates `src/entities/mod.rs`; delete it, because `src/entities.rs` already declares the modules.
4. Use the entities in repository and handler code.

Other `make` targets: `dev` (cargo watch + run), `test`, `build`, `db-migrate-down`.

---

## 2. Database schema

The schema is defined by the SeaORM migrations in `migration/src/`, which are the source of truth. The SQL below is the equivalent DDL, kept as a readable reference for the target design.

### Spec vs. current migrations

The migrations do not yet fully match this spec. Outstanding differences:

- `surveys`: no `published_at`, `welcome_message`, `thank_you_message`, or `estimated_minutes` columns yet.
- `questions`: has `required` instead of `is_required`, and no `description` or `profile_field` columns yet.
- `updated_at` triggers: only `surveys` has one. The `add_updated_at_trigger()` helper in `migration/src/helpers.rs` exists for the other tables but is not called yet.

### Conventions

- All primary keys are `UUID` generated by PostgreSQL using `DEFAULT gen_random_uuid()`. SeaORM's `ActiveModel::insert` leaves `id` as `NotSet`, lets the database generate it, and returns the full `Model` (Postgres `RETURNING`), so there is no extra round-trip.
- All timestamps are `TIMESTAMPTZ` (timezone-aware). The application always works in UTC.
- Snake_case for all table and column names.
- Foreign keys have explicit `ON DELETE` rules on every constraint.
- Status fields use `TEXT` with a `CHECK` constraint rather than PostgreSQL enum types. This avoids a migration every time a status value changes. The Rust enum handles type safety; the DB constraint handles integrity.
- `updated_at` is maintained by a shared PostgreSQL trigger function, not by the application layer. This guarantees the column is always accurate regardless of how the row is updated — application code, migrations, or direct DB access.

---

### Trigger function

The trigger function is defined once in `m20261025_004250_add_updated_at_trigger` (raw SQL via `execute_unprepared`, because the query builder can't express functions or triggers) and reused across all tables that carry `updated_at`:

```sql
CREATE OR REPLACE FUNCTION set_updated_at()
RETURNS TRIGGER AS $$
BEGIN
    NEW.updated_at = NOW();
    RETURN NEW;
END;
$$ LANGUAGE plpgsql;
```

Each table with `updated_at` gets its own trigger pointing to this function, named `<table>_set_updated_at`. Migrations create it with the `add_updated_at_trigger(manager, "<table>")` helper in `migration/src/helpers.rs`:

```sql
CREATE TRIGGER <table>_set_updated_at
BEFORE UPDATE ON <table>
FOR EACH ROW EXECUTE FUNCTION set_updated_at();
```

---

### Table: `users`

```sql
CREATE TABLE users (
    id               UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    email            TEXT NOT NULL UNIQUE,
    first_name       TEXT NOT NULL,
    last_name        TEXT NOT NULL,

    -- Profile fields (keyed enums — short code stored)
    job_role         TEXT,
    state            TEXT,
    primary_language TEXT,

    -- Profile fields (direct enums — snake_case value stored)
    age_range        TEXT,
    experience_range TEXT,
    gender           TEXT,
    education_level  TEXT,
    employment_type  TEXT,
    work_arrangement TEXT,
    nysc_status      TEXT,
    earning_currency TEXT,

    created_at       TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at       TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TRIGGER users_set_updated_at
BEFORE UPDATE ON users
FOR EACH ROW EXECUTE FUNCTION set_updated_at();
```

All profile fields are nullable. They are populated progressively as the user answers profile-building questions. A user record is created on first survey start, before any profile questions are answered.

---

### Table: `surveys`

```sql
CREATE TABLE surveys (
    id                UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    title             TEXT NOT NULL,
    slug              TEXT NOT NULL UNIQUE,
    status            TEXT NOT NULL DEFAULT 'draft'
                          CHECK (status IN ('draft', 'active', 'closed')),
    results_published BOOLEAN NOT NULL DEFAULT FALSE,
    year              INTEGER NOT NULL,
    published_at      TIMESTAMPTZ,
    opens_at          TIMESTAMPTZ,
    closes_at         TIMESTAMPTZ,
    created_at        TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at        TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX idx_surveys_slug ON surveys (slug);
CREATE INDEX idx_surveys_status ON surveys (status);
CREATE UNIQUE INDEX idx_surveys_year ON surveys (year);

CREATE TRIGGER surveys_set_updated_at
BEFORE UPDATE ON surveys
FOR EACH ROW EXECUTE FUNCTION set_updated_at();
```

`results_published` is independent of `status`. A survey can only have `results_published = true` when `status = 'closed'` — enforced at the application layer. `published_at` is set in the same operation that flips `results_published` to `true`.

---

### Table: `sections`

```sql
CREATE TABLE sections (
    id          UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    survey_id   UUID NOT NULL REFERENCES surveys (id) ON DELETE CASCADE,
    title       TEXT NOT NULL,
    description TEXT,
    order_index INTEGER NOT NULL,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at  TIMESTAMPTZ NOT NULL DEFAULT NOW(),

    UNIQUE (survey_id, order_index) DEFERRABLE INITIALLY DEFERRED
);

CREATE INDEX idx_sections_survey_id ON sections (survey_id);

CREATE TRIGGER sections_set_updated_at
BEFORE UPDATE ON sections
FOR EACH ROW EXECUTE FUNCTION set_updated_at();
```

`order_index` is unique per survey. The constraint is `DEFERRABLE INITIALLY DEFERRED` so that reordering operations within a transaction do not trigger a constraint violation mid-flight.

---

### Table: `questions`

```sql
CREATE TABLE questions (
    id            UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    survey_id     UUID NOT NULL REFERENCES surveys (id) ON DELETE CASCADE,
    section_id    UUID NOT NULL REFERENCES sections (id) ON DELETE CASCADE,
    text          TEXT NOT NULL,
    description   TEXT,
    type          TEXT NOT NULL
                      CHECK (type IN ('single_choice', 'multi_choice', 'text', 'scale')),
    options       JSONB,
    is_required   BOOLEAN NOT NULL DEFAULT TRUE,
    order_index   INTEGER NOT NULL,
    profile_field TEXT,
    created_at    TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at    TIMESTAMPTZ NOT NULL DEFAULT NOW(),

    UNIQUE (survey_id, order_index) DEFERRABLE INITIALLY DEFERRED
);

CREATE INDEX idx_questions_survey_id ON questions (survey_id);
CREATE INDEX idx_questions_section_id ON questions (section_id);

CREATE TRIGGER questions_set_updated_at
BEFORE UPDATE ON questions
FOR EACH ROW EXECUTE FUNCTION set_updated_at();
```

`description` is optional helper text displayed below the question text in the frontend. `is_required` replaces the previous `required` column — naming is consistent with the skip mechanic. `profile_field` is a nullable TEXT column populated from the section seed files in `src/seeds/`. When non-null, it identifies which column on the `users` table to update in the dual-write transaction. `survey_id` is a denormalisation for query convenience. `order_index` is unique across the entire survey.

**Options JSONB shapes:**

```json
// single_choice
[
  { "key": "BE", "label": "Backend Engineer" },
  { "key": "FE", "label": "Frontend Engineer" }
]

// multi_choice — includes selection constraints
{
  "options": [
    { "key": "JS", "label": "JavaScript / TypeScript" },
    { "key": "PY", "label": "Python" }
  ],
  "min_selections": 1,
  "max_selections": 3
}

// scale
{
  "min": 1,
  "max": 10,
  "min_label": "Not at all likely",
  "max_label": "Extremely likely"
}

// text
{ "max_length": 500 }
```

`max_selections` is nullable — absence means unlimited. `min_label` and `max_label` on scale are nullable — absence means no end labels are shown. `max_length` on text is nullable — absence means no character limit.

---

### Table: `user_surveys`

```sql
CREATE TABLE user_surveys (
    id                     UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id                UUID NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    survey_id              UUID NOT NULL REFERENCES surveys (id) ON DELETE CASCADE,
    status                 TEXT NOT NULL DEFAULT 'in_progress'
                               CHECK (status IN ('in_progress', 'complete')),
    current_question_order INTEGER NOT NULL DEFAULT 1,
    started_at             TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    completed_at           TIMESTAMPTZ,

    UNIQUE (user_id, survey_id)
);

CREATE INDEX idx_user_surveys_user_id ON user_surveys (user_id);
CREATE INDEX idx_user_surveys_survey_id ON user_surveys (survey_id);
```

`UNIQUE (user_id, survey_id)` enforces one participation record per user per survey edition. The application upserts on this pair. `current_question_order` always points to the next unanswered question — advanced on both answer submission and skips. No `updated_at` on this table — field changes are direct and their history is not needed.

---

### Table: `responses`

```sql
CREATE TABLE responses (
    id          UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id     UUID NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    survey_id   UUID NOT NULL REFERENCES surveys (id) ON DELETE CASCADE,
    question_id UUID NOT NULL REFERENCES questions (id) ON DELETE CASCADE,
    answer      JSONB NOT NULL,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at  TIMESTAMPTZ NOT NULL DEFAULT NOW(),

    UNIQUE (user_id, question_id)
);

CREATE INDEX idx_responses_survey_id ON responses (survey_id);
CREATE INDEX idx_responses_question_id ON responses (question_id);
CREATE INDEX idx_responses_user_id ON responses (user_id);

CREATE TRIGGER responses_set_updated_at
BEFORE UPDATE ON responses
FOR EACH ROW EXECUTE FUNCTION set_updated_at();
```

`UNIQUE (user_id, question_id)` enforces one answer per user per question. All answer writes are upserts on this pair. `survey_id` is a denormalisation for aggregation query convenience. Skipped questions produce no row.

**Answer JSONB shapes by question type:**

```json
// single_choice — the selected option key
"BE"

// multi_choice — array of selected option keys
["JS", "RU", "PY"]

// text — raw string
"I think the ecosystem is growing fast but needs more senior mentors."

// scale — integer within the question's min/max bounds
7
```

---

### JSONB handling in SeaORM

The generated entities map JSONB columns to `Json` (an alias for `serde_json::Value`), not to typed structs. The pattern used throughout this project:

- Entities keep JSONB fields as `Json`. They are generated and never hand-edited.
- The repository function immediately deserialises the `Value` into a typed struct using `serde_json::from_value`.
- On write, the typed struct is serialised to `serde_json::Value` using `serde_json::to_value` and set on the `ActiveModel`.

This keeps the query layer simple and puts type safety in Rust where it belongs.

---

## 3. Enum definitions

Full enum definitions with all keys and display names are in the companion file `enums.md`. This section covers how enums are implemented in Rust and how they are served to the frontend.

### Keyed enums

Keyed enums implement a consistent interface: a `code()` method returning the short string stored in the DB, a `display_name()` method returning the full label, and `FromStr` for parsing a code back into the enum variant.

```rust
// enums/keyed.rs

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum NigerianState {
    La,
    Rv,
    Fct,
    // ... all 36 states + FCT
}

impl NigerianState {
    pub fn code(&self) -> &'static str {
        match self {
            Self::La  => "LA",
            Self::Rv  => "RV",
            Self::Fct => "FCT",
        }
    }

    pub fn display_name(&self) -> &'static str {
        match self {
            Self::La  => "Lagos",
            Self::Rv  => "Rivers",
            Self::Fct => "Abuja",
        }
    }

    pub fn all() -> &'static [NigerianState] {
        // returns a static slice of all variants — used by /meta/enums
    }
}

impl FromStr for NigerianState {
    type Err = ApiError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "LA"  => Ok(Self::La),
            "RV"  => Ok(Self::Rv),
            "FCT" => Ok(Self::Fct),
            _     => Err(ApiError::UnprocessableEntity { message: format!("Invalid enum value: {s}") }),
        }
    }
}
```

The same pattern applies to `JobRole` and `PrimaryLanguage`.

### Direct enums

Direct enums derive SeaORM's `DeriveActiveEnum` with `rename_all` to ensure the stored string is always snake_case and independent of the Rust variant name. Renaming a variant in Rust does not change the stored value, because the `rename_all` attribute is the authoritative mapping. `db_type = "Text"` matches the TEXT columns. No Postgres enum types are used.

```rust
// enums/direct.rs

#[derive(Debug, Clone, PartialEq, Eq, EnumIter, DeriveActiveEnum, Serialize, Deserialize)]
#[sea_orm(rs_type = "String", db_type = "Text", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum Gender {
    Male,
    Female,
    NonBinary,
    PreferNotToSay,
}
```

### The `/meta/enums` response shape

```json
{
  "nigerian_states": [
    { "code": "LA", "label": "Lagos" },
    { "code": "RV", "label": "Rivers" }
  ],
  "job_roles": [
    { "code": "BE", "label": "Backend Engineer" },
    { "code": "FE", "label": "Frontend Engineer" }
  ],
  "primary_languages": [
    { "code": "JS", "label": "JavaScript / TypeScript" },
    { "code": "PY", "label": "Python" }
  ],
  "genders": [
    { "value": "male", "label": "Male" },
    { "value": "non_binary", "label": "Non-binary" }
  ],
  "age_ranges": [
    { "value": "18_24", "label": "18–24" },
    { "value": "25_34", "label": "25–34" }
  ],
  "experience_ranges": [
    { "value": "0_1", "label": "0–1 years" },
    { "value": "1_3", "label": "1–3 years" }
  ],
  "education_levels": [
    { "value": "bsc", "label": "B.Sc / B.Eng" },
    { "value": "hnd", "label": "HND" }
  ],
  "employment_types": [
    { "value": "full_time", "label": "Employed full-time" },
    { "value": "freelance", "label": "Freelance / Contract" }
  ],
  "work_arrangements": [
    { "value": "remote", "label": "Remote" },
    { "value": "hybrid", "label": "Hybrid" }
  ],
  "nysc_statuses": [
    { "value": "completed", "label": "Completed" },
    { "value": "in_progress", "label": "In progress" }
  ],
  "earning_currencies": [
    { "value": "naira_only", "label": "Naira only" },
    { "value": "foreign_only", "label": "Foreign currency only" }
  ]
}
```

---

## 4. Question and answer types

Questions and answers are modelled as Rust enums with typed variants. This is the equivalent of TypeScript's union types — each variant carries its own data and the compiler enforces exhaustive handling.

### `QuestionKind`

```rust
// models/question.rs

pub struct QuestionOption {
    pub key:   String,
    pub label: String,
}

pub enum QuestionKind {
    SingleChoice {
        options: Vec<QuestionOption>,
    },
    MultiChoice {
        options:        Vec<QuestionOption>,
        min_selections: u32,            // default 1
        max_selections: Option<u32>,    // None means unlimited
    },
    Scale {
        min:       i32,
        max:       i32,
        min_label: Option<String>,
        max_label: Option<String>,
    },
    Text {
        max_length: Option<u32>,        // Default limit: 1000
    },
}
```

`QuestionKind` is reconstructed from the `type` TEXT column and `options` JSONB column when a question row is read from the database. The repository function `build_question_kind` handles this:

```rust
// repository/questions.rs

fn build_question_kind(
    type_str: &str,
    options_json: Option<serde_json::Value>,
) -> Result<QuestionKind, ApiError> {
    match type_str {
        "single_choice" => { /* deserialise options into Vec<QuestionOption> */ }
        "multi_choice"  => { /* deserialise options + min/max_selections */ }
        "scale"         => { /* deserialise min, max, min_label, max_label */ }
        "text"          => { /* deserialise max_length */ }
        _ => Err(ApiError::InternalServerError { message: format!("Unknown question type: {type_str}") })
    }
}
```

### `AnswerValue`

```rust
// models/response.rs

pub enum AnswerValue {
    SingleChoice { key: String },
    MultiChoice  { keys: Vec<String> },
    Scale        { value: i32 },
    Text         { value: String },
}
```

### Validation

Answer validation pairs the question kind with the answer value. The compiler forces exhaustive handling of every combination:

```rust
pub fn validate_answer(
    kind: &QuestionKind,
    answer: &AnswerValue,
) -> Result<(), ApiError> {
    match (kind, answer) {
        (QuestionKind::SingleChoice { options }, AnswerValue::SingleChoice { key }) => {
            if !options.iter().any(|o| &o.key == key) {
                return Err(ApiError::UnprocessableEntity { message: "Key does not exist in options".into() });
            }
            Ok(())
        }

        (QuestionKind::MultiChoice { options, min_selections, max_selections },
         AnswerValue::MultiChoice { keys }) => {
            if keys.len() < *min_selections as usize {
                return Err(ApiError::UnprocessableEntity {
                    message: format!("Must select at least {} option(s)", min_selections),
                });
            }
            if let Some(max) = max_selections {
                if keys.len() > *max as usize {
                    return Err(ApiError::UnprocessableEntity {
                        message: format!("Cannot select more than {} options", max),
                    });
                }
            }
            let has_duplicate = {
                let mut seen = std::collections::HashSet::new();
                keys.iter().any(|k| !seen.insert(k))
            };
            if has_duplicate {
                return Err(ApiError::UnprocessableEntity { message: "Duplicate keys in answer".into() });
            }
            for key in keys {
                if !options.iter().any(|o| &o.key == key) {
                    return Err(ApiError::UnprocessableEntity {
                        message: format!("Invalid key: {}", key),
                    });
                }
            }
            Ok(())
        }

        (QuestionKind::Scale { min, max, .. }, AnswerValue::Scale { value }) => {
            if value < min || value > max {
                return Err(ApiError::UnprocessableEntity {
                    message: format!("Value must be between {} and {}", min, max),
                });
            }
            Ok(())
        }

        (QuestionKind::Text { max_length }, AnswerValue::Text { value }) => {
            if value.is_empty() {
                return Err(ApiError::UnprocessableEntity { message: "Answer cannot be empty".into() });
            }
            if let Some(max) = max_length {
                if value.len() > *max as usize {
                    return Err(ApiError::UnprocessableEntity {
                        message: format!("Answer exceeds {} character limit", max),
                    });
                }
            }
            Ok(())
        }

        // Mismatched kind and answer — should never happen if the frontend is correct
        _ => Err(ApiError::UnprocessableEntity { message: "Answer type does not match question type".into() }),
    }
}
```

---

## 5. Shared application state

```rust
// state.rs

pub struct AppState {
    pub db:     DatabaseConnection,
    pub config: EnvConfig,
}

pub type SharedState = Arc<AppState>;
```

```rust
// env_config.rs

pub struct EnvConfig {
    pub database_url: String, // DATABASE_URL (required)
    pub port:         u16,    // PORT (defaults to 4000)
    pub admin_token:  String, // ADMIN_TOKEN (required)
}

impl EnvConfig {
    pub fn parse() -> Self {
        // reads env vars (loaded from .env by dotenvy in main.rs); panics on missing/invalid values
    }
}
```

`AppState` is constructed once in `main.rs`, wrapped in an `Arc` (`SharedState`), and attached with `.with_state(state)`. Until then, every router is typed `Router<SharedState>`. Handlers extract it with `State(state): State<SharedState>`. Cloning the `Arc` per request is cheap: it copies a pointer, not the data. `DatabaseConnection` is SeaORM's connection pool. `connect_db` in `db/config.rs` configures it (20 max / 2 min connections, 5s connect and acquire timeouts).

---

## 6. Error handling strategy

All errors funnel through a single `ApiError` type in `errors.rs`. Every handler returns `Result<T, ApiError>` where `T: IntoResponse` (e.g. `Json<...>`). The `?` operator propagates errors to the handler boundary.

```rust
// errors.rs

pub enum ApiError {
    Ok { message: String },
    Created { message: String },
    BadRequest { message: String },
    Unauthorized { message: String },
    Forbidden { message: String },
    NotFound { message: String },
    NotAllowed { message: Option<String> },
    Conflict { message: String },
    UnprocessableEntity { message: String },
    TooManyRequests { message: String },
    InternalServerError { message: String },
}

impl IntoResponse for ApiError { /* variant -> (StatusCode, message) */ }

impl From<sea_orm::DbErr> for ApiError { /* lets `?` convert DB errors */ }
```

Each variant maps to an HTTP status code:

| Variant | Status | Used for |
|---|---|---|
| `BadRequest` | 400 | Malformed requests |
| `Unauthorized` | 401 | Missing or wrong `x-api-key` |
| `Forbidden` | 403 | |
| `NotFound` | 404 | Unknown resource; also the router's fallback for unknown paths |
| `NotAllowed` | 405 | The router's method-not-allowed fallback |
| `Conflict` | 409 | |
| `UnprocessableEntity` | 422 | Answer validation, invalid enum values, invalid status transitions |
| `TooManyRequests` | 429 | |
| `InternalServerError` | 500 | Unexpected failures. Logged with `tracing::error!`; detail hidden from the response |
| `Ok` / `Created` | 200 / 201 | |

`DbErr` converts to `ApiError` through `From<DbErr>`, so handlers can use `?` directly on SeaORM calls. Unexpected database errors should be logged and returned as a 500 with a generic message, never with the raw database error. Database errors that represent expected failure cases, such as unique constraint violations or not-found, are caught in the repository layer and converted to the appropriate variant (`Conflict`, `NotFound`). The handler never sees a raw `DbErr` for expected failures.

**Error response shape:** currently the plain-text `message` with the variant's status code. Target shape:

```json
{ "error": "Human-readable error message" }
```

---

## 7. API contracts

### Conventions

- All request bodies are JSON. `Content-Type: application/json` required on all `POST`, `PUT`, and `PATCH` requests.
- All responses are JSON.
- `201 Created` for successful resource creation. `200 OK` for everything else with a body. `204 No Content` for successful deletions.
- Timestamps in responses are ISO 8601 strings in UTC.
- UUIDs are strings in standard hyphenated format.
- Admin endpoints require an `x-api-key` header on every request.
- All paths below are relative to the `/api/v1` prefix. `handlers::all_routes()` nests every route group under it (e.g. `GET /api/v1/surveys/:slug`). Route modules define paths without the prefix. Paths are written as `:slug` here; in axum 0.8 route definitions the syntax is `/surveys/{slug}`.
- Unknown paths return `404` and wrong methods return `405`, via the router's fallbacks.

---

### Public endpoints

| Method | Path | Description |
|---|---|---|
| GET | `/meta/enums` | Return all enum definitions for frontend use |
| GET | `/surveys/:slug` | Fetch active survey with sections, questions, and metadata |
| POST | `/surveys/:slug/start` | Start or resume a survey — upserts user and UserSurvey |
| POST | `/surveys/:slug/responses` | Submit or update a single answer |
| POST | `/surveys/:slug/skip` | Skip a non-required question |
| GET | `/surveys/:slug/results` | Fetch public aggregate results (published surveys only) |

### Admin endpoints (`x-api-key` required)

| Method | Path | Description |
|---|---|---|
| GET | `/admin/surveys` | List all surveys |
| POST | `/admin/surveys` | Create a survey |
| GET | `/admin/surveys/:id` | Get a survey with sections and questions |
| PATCH | `/admin/surveys/:id` | Update survey metadata |
| PATCH | `/admin/surveys/:id/status` | Transition survey status |
| PATCH | `/admin/surveys/:id/publish-results` | Publish results and record published_at |
| DELETE | `/admin/surveys/:id` | Delete a draft survey |
| GET | `/admin/surveys/:id/results` | View aggregate results (any status) |
| GET | `/admin/surveys/:id/responses` | List raw responses, paginated |
| GET | `/admin/users` | List all users, paginated |
| GET | `/admin/users/:id` | Get a user with profile and survey participation |

---

## 8. Request and response shapes

### `GET /surveys/:slug`

Returns survey metadata including `welcome_message`, `thank_you_message`, `estimated_minutes`, and `total_questions` (computed from the question count). Questions are nested under their sections. Both sections and questions include `order_index` for reliable frontend sorting. Each question includes its `description`, `is_required`, and the fully typed `options` shape for its kind.

### `POST /surveys/:slug/start`

Returns the same shape whether the user is new or returning. `existing_responses` is an empty array on first start and populated with all previously submitted answers on resume. `first_name` and `last_name` are required only when creating a new user — on resume they are ignored and the original name is preserved. Returns `current_question_order` pointing to the next unanswered question.

### `POST /surveys/:slug/responses`

Answer shape by question type: `single_choice` takes a string key, `multi_choice` takes an array of string keys, `scale` takes an integer, `text` takes a raw string. Response includes `survey_complete: true` when the answered question has the highest `order_index` — the frontend uses this to show the `thank_you_message` screen.

### `POST /surveys/:slug/skip`

Request carries `user_id` and `question_id`. Response includes `survey_complete: true` if the skipped question was the last. No `Response` row is created.

### `GET /surveys/:slug/results`

Results nested by section then question. Aggregation shape per type: choice questions return option counts and percentages keyed to option labels (derived from the question's options array at read time); scale questions return mean, median, and value distribution; text questions return paginated raw responses. Supports optional `filter_key` and `filter_value` query params to restrict aggregation to users matching a profile field value.

### `GET /admin/surveys`

Includes a computed `total_responses` field per survey — a `COUNT` over `user_surveys` where `status = 'complete'`. Joined at query time, not stored.

### `GET /admin/users/:id`

Returns the full profile object with all enum fields resolved to their display labels, plus a `surveys` array showing participation status, start time, and completion time per survey the user has started.

### Question options in all responses

`options` is always returned as a fully typed structure — never raw JSONB. The repository layer deserialises before returning to the handler.

---

## 9. Auth implementation

Admin authentication uses a single static API key stored in the environment. No login endpoints, no token expiry, no database involvement.

```
# .env
ADMIN_TOKEN=your_generated_token_here
```

Generate once:

```bash
openssl rand -hex 32
```

The auth middleware is a custom Axum extractor implementing `FromRequestParts`. It reads the `x-api-key` header and compares it to `config.admin_token` using constant-time comparison to prevent timing attacks. The `SharedState: FromRef<S>` bound lets it read the app state from any router state type that contains it:

```rust
// middleware/auth.rs

pub struct AdminAuth;

impl<S> FromRequestParts<S> for AdminAuth
where
    SharedState: FromRef<S>,
    S: Send + Sync,
{
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &S,
    ) -> Result<Self, Self::Rejection> {
        let app_state = SharedState::from_ref(state);

        let provided = parts
            .headers
            .get("x-api-key")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");

        if !constant_time_eq(provided.as_bytes(), app_state.config.admin_token.as_bytes()) {
            return Err(ApiError::Unauthorized {
                message: String::from("Invalid or missing API key"),
            });
        }

        Ok(AdminAuth)
    }
}
```

Handlers that require admin auth add `AdminAuth` as an extractor parameter. Its value is never used — it exists purely as a guard.

---

## 10. Profile dual-write logic

Certain questions map to profile fields on the `users` table. The mapping is driven by the `profile_field` column on the `questions` table — populated from the section seed files in `src/seeds/`, read at runtime by the repository. No hardcoded UUIDs.

### `ProfileField` enum

```rust
// repository/responses.rs

pub enum ProfileField {
    JobRole,
    State,
    PrimaryLanguage,
    AgeRange,
    ExperienceRange,
    Gender,
    EducationLevel,
    EmploymentType,
    WorkArrangement,
    NyscStatus,
    EarningCurrency,
}

impl FromStr for ProfileField {
    type Err = ApiError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "job_role"         => Ok(Self::JobRole),
            "state"            => Ok(Self::State),
            "primary_language" => Ok(Self::PrimaryLanguage),
            "age_range"        => Ok(Self::AgeRange),
            "experience_range" => Ok(Self::ExperienceRange),
            "gender"           => Ok(Self::Gender),
            "education_level"  => Ok(Self::EducationLevel),
            "employment_type"  => Ok(Self::EmploymentType),
            "work_arrangement" => Ok(Self::WorkArrangement),
            "nysc_status"      => Ok(Self::NyscStatus),
            "earning_currency" => Ok(Self::EarningCurrency),
            _ => Err(ApiError::InternalServerError { message: format!("Unknown profile field: {s}") }),
        }
    }
}
```

### The transaction

All writes for a single response submission happen in one transaction. If any step fails, the entire operation rolls back:

```rust
// repository/responses.rs (pseudocode)

pub async fn upsert_response(
    db: &DatabaseConnection,
    payload: UpsertResponsePayload,
) -> Result<UpsertResponseResult, ApiError> {
    let txn = db.begin().await?; // DatabaseTransaction: pass &txn to every query below

    // 1. Fetch the question to get type, options, and profile_field
    // 2. Validate the answer against the question kind
    // 3. Upsert the response row
    // 4. If profile_field is Some, update the matching column on users
    // 5. Advance current_question_order on user_surveys
    // 6. Check if this is the last question (highest order_index for the survey)
    // 7. If last, set user_surveys status = 'complete' and completed_at = NOW()

    txn.commit().await?; // dropping txn without commit rolls back

    Ok(UpsertResponseResult { survey_complete: is_last })
}
```

---

## 11. Skip logic

Skipping is handled by a dedicated endpoint — `POST /surveys/:slug/skip`. It does not create a `Response` row. It only advances `current_question_order` and, if the skipped question is the last, marks the `UserSurvey` as complete.

```rust
// repository/user_surveys.rs (pseudocode)

pub async fn skip_question(
    db: &DatabaseConnection,
    payload: SkipQuestionPayload,
) -> Result<SkipResult, ApiError> {
    let txn = db.begin().await?; // DatabaseTransaction: pass &txn to every query below

    // 1. Fetch the question — verify it belongs to this survey and is_required = false
    // 2. Advance current_question_order on user_surveys
    // 3. Check if this is the last question
    // 4. If last, set user_surveys status = 'complete' and completed_at = NOW()

    txn.commit().await?; // dropping txn without commit rolls back

    Ok(SkipResult { survey_complete: is_last })
}
```

**Resume behaviour after a skip:** `current_question_order` is advanced by the skip. If the user stops after skipping but before answering the next question, `current_question_order` points to the question after the skipped one. The skipped question therefore does not reappear on resume — the user left it behind intentionally. If they want to revise a skipped answer, the frontend can allow backwards navigation using the `existing_responses` data returned by the start endpoint, but this is a frontend concern not a backend one.

---

## 12. Seed structure

Seeding runs automatically on server startup. `connect_db` (`src/db/config.rs`) runs pending migrations and then calls `seed_db` (`src/db/seeders.rs`). There is no separate seed binary.

**Current behaviour:** `seed_db` looks up the survey for the current year with `Survey::find_by_year`, a finder that the dense entity format generates for the unique `year` column. If none exists, it inserts one with slug `nds-{year}`, title `Nigeria Developer Survey {year}`, `opens_at` 30 days from now, and `closes_at` 90 days from now. If the survey already exists, nothing happens.

**Planned behaviour (sections and questions):** on every run, delete all sections and questions for the current survey (cascade handles child records), then re-insert them from the JSON files in `src/seeds/`. The survey-row check must not gate this step, or edits to the seed files would never be applied. Users and responses are never touched.

**Seed order:** Survey → Sections → Questions. Each step depends on the previous.

### Seed files

Seed data lives in `src/seeds/`, split into one survey file plus one file per section:

| File | Contents |
|---|---|
| `survey_seed.json` | Survey-level fields and the ordered list of section files. Not read yet; the survey row is currently built in code. |
| `section_N_questions_seed.json` | One section (`title`, `description`, `order_index`) and its `questions`. |

`survey_seed.json`:

```json
{
  "slug": "nds-2026",
  "title": "Nigeria Developer Survey 2026",
  "status": "draft",
  "opens_at": null,
  "closes_at": null,
  "welcome_message": "Welcome! This survey takes about 10 minutes and helps map the Nigerian developer ecosystem.",
  "thank_you_message": "Thank you for participating. Results will be published later this year.",
  "estimated_minutes": 10,
  "sections": [
    "section_1_questions_seed.json",
    "section_2_questions_seed.json"
  ]
}
```

`section_2_questions_seed.json` is currently a placeholder copy of section 1 (same title and `order_index`). Give it its own content and `order_index: 2` before section seeding is implemented, or the `(survey_id, order_index)` unique constraint will reject it.

### Section file shape

```json
{
  "title": "About You",
  "description": "Tell us about yourself and your background.",
  "order_index": 1,
  "questions": [
    {
      "text": "What is your primary job role?",
      "description": "Select the role that best describes your main day-to-day work.",
      "type": "single_choice",
      "is_required": true,
      "order_index": 1,
      "profile_field": "job_role",
      "options": [
        { "key": "BE", "label": "Backend Engineer" },
        { "key": "FE", "label": "Frontend Engineer" },
        { "key": "FS", "label": "Fullstack Engineer" }
      ]
    },
    {
      "text": "Which state are you based in?",
      "description": null,
      "type": "single_choice",
      "is_required": true,
      "order_index": 2,
      "profile_field": "state",
      "options": [
        { "key": "LA", "label": "Lagos" },
        { "key": "FCT", "label": "Abuja" },
        { "key": "RV", "label": "Rivers" }
      ]
    },
    {
      "text": "How would you rate your satisfaction with the Nigerian developer ecosystem?",
      "description": "1 = Very unsatisfied, 10 = Very satisfied",
      "type": "scale",
      "is_required": false,
      "order_index": 3,
      "profile_field": null,
      "options": {
        "min": 1,
        "max": 10,
        "min_label": "Very unsatisfied",
        "max_label": "Very satisfied"
      }
    },
    {
      "text": "What is one thing you wish more people knew about being a developer in Nigeria?",
      "description": null,
      "type": "text",
      "is_required": false,
      "order_index": 4,
      "profile_field": null,
      "options": {
        "max_length": 500
      }
    }
  ]
}
```

`profile_field` is `null` for questions that do not update the user profile. The seeder will write it directly to the `profile_field` column on the `questions` table, once that column exists (see "Spec vs. current migrations" in section 2).