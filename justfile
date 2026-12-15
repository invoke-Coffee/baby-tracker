set dotenv-load := false

export DATABASE_URL := "postgres://baby_app:devapp@127.0.0.1:55432/baby"
export MIGRATION_DATABASE_URL := "postgres://baby_owner:devpass@127.0.0.1:55432/baby"
export TEST_DATABASE_URL := "postgres://baby_owner:devpass@127.0.0.1:55432/baby"
export APP_ORIGIN := "http://localhost:5173"
export BIND := "127.0.0.1:8080"
export STATIC_DIR := "frontend/dist"

# Download the WHO growth tables the backend embeds (once; checked by SHA-256).
who:
    sh data/who/fetch.sh

# Start the dev database.
db:
    docker compose -f compose.dev.yaml up -d --wait

# Server on :8080 (Vite on :5173 proxies /api to it: run `just web` too).
dev: who db
    cargo run --manifest-path backend/Cargo.toml -- serve

web:
    cd frontend && npm run dev

test: who db
    cargo test --manifest-path backend/Cargo.toml
    cd frontend && npx vitest run --passWithNoTests

lint: who
    cargo fmt --manifest-path backend/Cargo.toml --check
    cargo clippy --manifest-path backend/Cargo.toml --all-targets -- -D warnings
    cd frontend && npm run lint && npx tsc -b

# Regenerate openapi.json and the TS types. CI fails if they're stale.
openapi: who
    cargo run -q --manifest-path backend/Cargo.toml -- openapi > openapi.json
    cd frontend && npx openapi-typescript ../openapi.json -o src/api-types.ts

# Build the production image locally.
image:
    docker build --build-arg GIT_SHA=$(git rev-parse HEAD) -t baby-tracker:local .
