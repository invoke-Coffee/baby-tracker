# baby-tracker

Self-hosted baby tracker: Rust (axum, sqlx) serving a React PWA, on Postgres 17.
The design is `docs/design.md`; the iteration plan, with findings, is `docs/plan.md`.

## Layout

- `backend/`: one Rust crate. `lib.rs` builds the router; `main.rs` is startup and the
  `serve`, `healthcheck` and `openapi` subcommands. Integration tests in `backend/tests/`.
- `frontend/`: Vite + React + TS. `src/api-types.ts` is generated from `openapi.json`.
- `migrations/`: forward-only SQL, run at startup as the schema owner.
- `deploy/initdb/`: first-start script that creates the app role.
- `.forgejo/workflows/`: `ci.yml` (every push), `image.yml` (main and `v*` tags).

## Rules

- `main` is protected. Work on a branch and open a PR; the user merges.
- Run `just lint test` before pushing. After changing an endpoint, run `just openapi` and
  commit both `openapi.json` and `frontend/src/api-types.ts`; CI fails on drift.
- The app connects as `baby_app`, which can't change the schema. Schema changes go in a
  new migration, never in app code.
- Keep the CSP strict: no inline scripts, no third-party origins. Anything that loads a
  script URL goes through the Trusted Types `default` policy in `src/trusted-types.ts`.
- Logs never contain passwords, tokens or health details.
- Deploys happen from the deployment repository, never by hand on the host.
