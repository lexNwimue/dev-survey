# Nigerian Developer Survey — Lower-Level Technical Spec

## Table of contents

1. [Project structure](#1-project-structure)
2. [Database schema](#2-database-schema)
3. [Enum definitions](#3-enum-definitions)
4. [Shared application state](#4-shared-application-state)
5. [Error handling strategy](#5-error-handling-strategy)
6. [API contracts](#6-api-contracts)
7. [Request and response shapes](#7-request-and-response-shapes)
8. [Auth implementation](#8-auth-implementation)
9. [Profile dual-write logic](#9-profile-dual-write-logic)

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

There is no separate seed binary. On startup, `connect_db` builds the connection pool, runs all pending migrations, then calls `seed_db` (`src/db/seeders.rs`), which creates the current year's survey row if it doesn't exist. Section and question seeding from `src/seeds/` is planned.

**Layer responsibilities:**

`handlers/`: axum handler functions. Deserialise the request, call into `repository/`, serialise the response. No business logic beyond input validation.

`repository/`: all database interaction. Plain functions, no traits. SeaORM queries live here. Functions return domain types or `ApiError`. Transactions are managed here.

`entities/`: SeaORM entities (`Entity`, `Model`, `ActiveModel`, relations), one module per table. **Generated, never hand-edited**: custom logic goes in `repository/` or in separate `impl` blocks outside `entities/`. Not used as request/response bodies where the API shape diverges from the row (see section 7).

`models/`: domain types that aren't database rows, such as `QuestionKind` and `AnswerValue`. Built from entity `Model`s in the repository layer.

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

The schema is defined by the SeaORM migrations in `migration/src/`, which are the source of truth. The SQL below is the equivalent DDL, kept as a readable reference.

### Spec vs. current migrations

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
    first_name        TEXT NOT NULL,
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

`results_published` is independent of `status`. A survey can only have `results_published = true` when `status = 'closed'` — enforced at the application layer.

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

`order_index` is unique per survey. The constraint is `DEFERRABLE INITIALLY DEFERRED` so that reordering operations within a transaction do not trigger a constraint violation mid-flight — the uniqueness check is deferred to commit time.

---

### Table: `questions`

```sql
CREATE TABLE questions (
    id          UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    survey_id   UUID NOT NULL REFERENCES surveys (id) ON DELETE CASCADE,
    section_id  UUID NOT NULL REFERENCES sections (id) ON DELETE CASCADE,
    text        TEXT NOT NULL,
    type        TEXT NOT NULL
                    CHECK (type IN ('single_choice', 'multi_choice', 'text', 'scale')),
    options     JSONB,
    required    BOOLEAN NOT NULL DEFAULT TRUE,
    order_index INTEGER NOT NULL,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at  TIMESTAMPTZ NOT NULL DEFAULT NOW(),

    UNIQUE (survey_id, order_index) DEFERRABLE INITIALLY DEFERRED
);

CREATE INDEX idx_questions_survey_id ON questions (survey_id);
CREATE INDEX idx_questions_section_id ON questions (section_id);

CREATE TRIGGER questions_set_updated_at
BEFORE UPDATE ON questions
FOR EACH ROW EXECUTE FUNCTION set_updated_at();
```

`survey_id` is kept as a denormalisation for query convenience — fetching all questions for a survey without joining through sections. `order_index` is unique across the entire survey, not just within a section. The question with the highest `order_index` for a survey is implicitly the last question — when a response is submitted for it, the backend marks the UserSurvey as `complete` automatically.

**Options JSONB shapes:**

```json
// single_choice / multi_choice — each option carries a stable key and display label
[
  { "key": "BE", "label": "Backend Engineer" },
  { "key": "FE", "label": "Frontend Engineer" },
  { "key": "FS", "label": "Fullstack Engineer" }
]

// scale — min and max bounds only
{ "min": 1, "max": 5 }

// text — no options
null
```

Option keys are assigned in the section seed files in `src/seeds/` when questions are defined. Keys must be unique within a question's options array. Labels can be updated freely — responses store keys, never labels, so label changes do not affect existing response data.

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

`UNIQUE (user_id, survey_id)` enforces one participation record per user per survey edition. The application upserts on this pair. No `updated_at` on this table — `current_question_order`, `status`, and `completed_at` are updated directly and their change history is not needed.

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

`UNIQUE (user_id, question_id)` enforces one answer per user per question. All answer writes are upserts on this pair. `survey_id` is kept as a denormalisation — it makes aggregation queries significantly simpler without joining through questions.

**Answer JSONB shapes by question type:**

```json
// single_choice — the selected option key
"BE"

// multi_choice — array of selected option keys
["JS", "RU", "PY"]

// text — raw string, no key needed
"I think the ecosystem is growing fast but needs more senior mentors."

// scale — integer within the question's defined min/max bounds
4
```

Responses store option keys, never labels. The display label is always derived at read time from the question's options array. Labels can be corrected or rephrased without affecting the integrity of any stored response.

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

Direct enums derive SeaORM's `DeriveActiveEnum` with `rename_all` to ensure the stored string is always snake_case and independent of the Rust variant name. Renaming a variant in Rust does not change the value stored in the database, because the `rename_all` attribute is the authoritative mapping. `db_type = "Text"` matches the TEXT columns. No Postgres enum types are used.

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

## 4. Shared application state

Axum passes shared state to handlers via `axum::extract::State` with a single `AppState` struct.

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

## 5. Error handling strategy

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

## 6. API contracts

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
| GET | `/surveys/:slug` | Fetch active survey with sections and questions |
| POST | `/surveys/:slug/start` | Start or resume a survey — creates or looks up user |
| POST | `/surveys/:slug/responses` | Submit or update a single answer |
| GET | `/surveys/:slug/results` | Fetch public aggregate results (published surveys only) |

### Admin endpoints (`x-api-key` required)

| Method | Path | Description |
|---|---|---|
| GET | `/admin/surveys` | List all surveys |
| POST | `/admin/surveys` | Create a survey |
| GET | `/admin/surveys/:id` | Get a survey with sections and questions |
| PATCH | `/admin/surveys/:id` | Update survey metadata |
| PATCH | `/admin/surveys/:id/status` | Transition survey status |
| PATCH | `/admin/surveys/:id/publish-results` | Publish results publicly |
| DELETE | `/admin/surveys/:id` | Delete a draft survey |
| GET | `/admin/surveys/:id/results` | View aggregate results (any status) |
| GET | `/admin/surveys/:id/responses` | List raw responses, paginated |
| GET | `/admin/users` | List all users, paginated |
| GET | `/admin/users/:id` | Get a user with profile and survey participation |

---

## 7. Request and response shapes

This section covers cases where the Rust representation diverges from the database schema — create/update structs, computed fields, and flattened or nested shapes.

### `GET /surveys/:slug` — survey with sections and questions

Questions are nested under their sections. The `order_index` field is included on both sections and questions so the frontend can sort without assumptions.

### `POST /surveys/:slug/start` — start or resume

Returns the same shape whether the user is new or returning. `existing_responses` is an empty array on first start and populated on resume. `first_name` and `last_name` are required on first start — ignored on resume, original name is preserved.

### `POST /surveys/:slug/responses` — submit an answer

For `single_choice`, the answer is a string key. For `multi_choice`, an array of string keys. For `scale`, an integer. For `text`, a raw string. The response includes `survey_complete: true` when the answered question has the highest `order_index` in the survey — the frontend uses this to show the completion screen without a separate endpoint call.

### `GET /surveys/:slug/results` — public results

Results are nested by section then question. Each question's aggregation shape differs by type: choice questions return option counts and percentages; scale questions return mean, median, and value distribution; text questions return paginated raw responses. The optional `filter_key` and `filter_value` query params restrict aggregation to users matching a profile field value — see the high-level spec for the filtering rationale.

### `GET /admin/surveys` — survey list

Includes a computed `total_responses` field per survey — a `COUNT` over `user_surveys` where `status = 'complete'`. This is joined at query time, not stored on the `surveys` table.

### `GET /admin/users/:id` — user detail

Returns the full profile object with all enum fields, plus a `surveys` array showing participation status, start time, and completion time per survey edition the user has started.

### Question `options` in responses

`options` is always returned as a typed array of `{ key, label }` objects for choice types, or a `{ min, max }` object for scale types — never as raw JSONB. The repository layer deserialises before returning to the handler.

### Admin token response

There is no login endpoint or token response. The admin token is a static value set in `.env` and sent as `x-api-key` on every request.

---

## 8. Auth implementation

Admin authentication uses a single static API key stored in the environment. There are no login endpoints, no token expiry, and no database involvement in auth.

```
# .env
ADMIN_TOKEN=your_generated_token_here
```

Generate the token once:

```bash
openssl rand -hex 32
```

The auth middleware is a custom Axum extractor that implements `FromRequestParts`. It reads the `x-api-key` header and compares it to `config.admin_token` using a constant-time comparison to prevent timing attacks. The `SharedState: FromRef<S>` bound lets it read the app state from any router state type that contains it:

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

`constant_time_eq` comes from the `constant_time_eq` crate (not yet added to `Cargo.toml`). This prevents timing attacks where an attacker could infer the correct token by measuring how long comparisons take.

Handlers that require admin auth add `AdminAuth` as an extractor parameter. Its value is never used — it exists purely as a guard.

---

## 9. Profile dual-write logic

Certain questions map to profile fields on the `users` table. When a response is submitted for one of these questions, two writes happen in a single transaction: the `responses` row is upserted, and the corresponding `users` column is updated.

### The mapping

The mapping is a static `HashMap<Uuid, ProfileField>` defined in `repository/responses.rs`. The key is the question UUID — known at seed time and defined as a constant. The value is an enum identifying which profile column to update.

```rust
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
```

`Assumption →` Question UUIDs for profile-building questions are defined as constants in the codebase after the seed runs. A more flexible approach, a `profile_field` column on the `questions` table set from the seed files, is a future consideration (README2.md adopts it).

### The transaction

All writes for a single response submission happen in one transaction: the response upsert, the `current_question_order` update on `user_surveys`, the profile field update (if applicable), and the completion check. If any step fails, the entire operation rolls back.

```rust
// repository/responses.rs (pseudocode)

pub async fn upsert_response(
    db: &DatabaseConnection,
    payload: UpsertResponsePayload,
    profile_mapping: &HashMap<Uuid, ProfileField>,
) -> Result<UpsertResponseResult, ApiError> {
    let txn = db.begin().await?; // DatabaseTransaction: pass &txn to every query below

    // 1. Upsert the response row
    // 2. Update current_question_order on user_surveys
    // 3. If question maps to a profile field, update users
    // 4. Check if this is the last question in the survey
    // 5. If last, set user_surveys status = 'complete' and completed_at = NOW()

    txn.commit().await?; // dropping txn without commit rolls back

    Ok(UpsertResponseResult { survey_complete: is_last })
}
```