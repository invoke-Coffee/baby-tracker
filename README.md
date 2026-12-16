# Baby Tracker

A self-hosted app for logging a newborn's feeds, sleep, diapers, pumping, medicines and
growth. It runs on your own server and installs on phones as a home-screen app, so the
whole household logs into one place.

<p>
  <img src="docs/screenshots/home.png" width="19%" alt="Home: last feed, sleep, diaper and pump, with quick-log buttons">
  <img src="docs/screenshots/feed.png" width="19%" alt="Logging a bottle of breast milk and formula">
  <img src="docs/screenshots/timeline.png" width="19%" alt="Timeline of the day's entries">
  <img src="docs/screenshots/trends.png" width="19%" alt="Trends: daily intake and diapers">
  <img src="docs/screenshots/health.png" width="19%" alt="Growth charts against WHO percentiles">
</p>

- One-tap logging: breast feeds with side timers, bottles (breast milk, formula or both),
  sleep, diapers, pumping, baths, medicines and temperature.
- Live sync between phones, and offline logging that sends when you're back online.
- Trends: sleep, feed times, intake against a weight-based guide, diapers and pumping.
- Health: WHO growth charts, visits, test results, documents and a printable visit summary.
- Several caregivers, passkeys, optional OpenID Connect sign-in, and CSV/JSON export.

## Install with Docker Compose

You need Docker with the Compose plugin, and a reverse proxy that serves HTTPS (Caddy,
Traefik, nginx…): sign-in cookies, passkeys and installing on a phone all need HTTPS.

```sh
git clone https://github.com/invoke-Coffee/baby-tracker.git
cd baby-tracker/deploy
cp .env.example .env
```

Edit `.env`:

| Variable | Set it to |
| --- | --- |
| `VERSION` | `latest`, or a release such as `0.23.0`. |
| `APP_ORIGIN` | The exact URL people open, e.g. `https://baby.example.com`. Changes from any other origin are refused. |
| `PORT` | The host port to publish (default `8080`). Point your proxy at it. |
| `TRUSTED_PROXIES` | Your proxy's IP or CIDR, so logs and rate limits see real client IPs. |
| `ADMIN_USERNAME`, `ADMIN_PASSWORD` | The first admin account. |
| `MIGRATION_DB_PASSWORD`, `APP_DB_PASSWORD` | Two different random passwords, e.g. from `openssl rand -hex 24`. |

Then start it:

```sh
docker compose up -d
docker compose logs -f app   # wait for "listening"
```

The database is in the `pgdata` volume and uploaded documents are in `uploads`; back up
both. To update, run `docker compose pull` and `docker compose up -d` again (or set
`VERSION` to a release to stay on it). Database migrations run on startup.

To build the image from source instead of pulling it, run
`docker compose -f compose.yaml -f compose.build.yaml up -d --build`.

To try it without a proxy, set `APP_ORIGIN=http://localhost:8080` and open that URL on
the same machine.

## First steps

1. Open your `APP_ORIGIN` and sign in as the admin from `.env`. The admin is created only
   on the first start, so you can delete `ADMIN_PASSWORD` from `.env` afterwards.
2. **Settings → Children**: add the baby (name, birth date and time, sex, and gestational
   age for the growth charts).
3. **Settings → Household settings**: time zone, night hours, units, and *What you
   track*, to switch off what you don't use (breastfeeding, bottles, pumping, sleep,
   diapers, baths, medicines, milk stash, milestones).
4. **Settings → Household → Add someone**: an account for each caregiver.
5. Optional: **Settings → Passkeys** on each phone, to sign in with Face ID or a
   fingerprint.

## Add it to your phone

Installed from the browser, the app gets a home-screen icon and opens full screen.

**iPhone and iPad (Safari)**
1. Open your `APP_ORIGIN` in Safari and sign in.
2. Tap **Share** (the square with an arrow), then **Add to Home Screen**, then **Add**.
3. From now on, open it from the new icon.

**Android (Chrome)**
1. Open your `APP_ORIGIN` in Chrome and sign in.
2. Tap **⋮**, then **Add to home screen** (or **Install app**), then **Install**.
3. From now on, open it from the new icon.

## Sign in with your identity provider (optional)

Add `OIDC_ISSUER_URL`, `OIDC_CLIENT_ID` and `OIDC_CLIENT_SECRET` to the `app` service's
environment, and register `<APP_ORIGIN>/api/v1/auth/oidc/callback` as the redirect URL
with your provider. `OIDC_DISPLAY_NAME`, `OIDC_ADMIN_GROUP`, `OIDC_AUTO_CREATE_USERS` and
`OIDC_DISABLE_PASSWORD` are optional; `backend/src/config.rs` describes each one.

## Development

Rust (axum, sqlx) serves a React PWA on Postgres 17. `just who` downloads the WHO growth
tables, `just db` starts a local database, `just dev` the server and `just web` the
frontend; `just lint test` runs the checks. The design is in `docs/design.md`.

## Licence

The code is under the [MIT licence](LICENSE). The growth charts use the WHO Child Growth
Standards, © World Health Organization, under
[CC BY-NC-SA 3.0 IGO](https://creativecommons.org/licenses/by-nc-sa/3.0/igo/)
(non-commercial use, with attribution). They're downloaded at build time and embedded in
the server and the published images; see [data/who](data/who/README.md).
