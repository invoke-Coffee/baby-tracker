# Baby Tracker — UX Design Doc

## Overview

A self-hosted web app for one household to track a newborn's daily care, growth, and medical history, with a strong focus on trend graphing. It runs in Docker with a TypeScript React frontend, a Rust backend, and Postgres. It's used on Android and iOS as an installable web app, reached remotely over a VPN. Everything runs server side. There's no offline mode, but quick-log taps made while the server can't be reached are queued on the phone and sent when it's back (see "Frontend: data flow").

*Revised 2026-11-23 after a design review. The changes are listed in "Revision history" at the end.*

## Release scope

The app ships in three releases, each usable on its own. Later releases add tables, endpoints and screens; they don't change v1's tables.

| Release | Contents |
| --- | --- |
| **v1: daily care** | Password login, one child, feeds, sleep, diapers, pumping (without the stash), timeline with undo and restore, home screen, live sync between phones, the offline quick-log queue, and the trends charts for sleep, feeds, intake and diapers. |
| **v2: health** | Medications and temperature, growth with WHO percentiles, appointments, test results, documents, the milk stash, export and the visit summary, OpenID Connect login. |
| **v3: extras** | Passkeys, milestones. |

## Scope and accounts

- One household, with multiple user logins (no shared login).
- Built for one child, but every record carries a child ID so more children can be added later.
- Every entry records which user logged it.
- A household settings table holds feature toggles and preferences.

## Home screen

1. **Status strip** at the top: time since the last feed started (with the side or amount), whether the baby is asleep or awake and for how long, time since the last diaper, and, when medications are on, when the next dose is allowed.
2. **Live timer banner** under the status strip while any timer is running. If more than one is running (for example sleep and pump), they stack, one row each, each with its own Stop button.
3. **Quick-log buttons** at the bottom of the screen, above the tab bar, in thumb reach: Feed, Sleep, Diaper, Pump (and Meds when that feature is on).
4. **Connection banner** when the server can't be reached, with the number of quick-log entries waiting to be sent.

Timers are stored on the server as a start time, so every caregiver's phone sees the same running timer and closing the tab never breaks it.

- **Two caregivers, one timer.** If someone taps Start while a timer of that type is already running, the app doesn't show an error. It opens the running timer ("Feed started by Alex 3 min ago") and lets them carry on with it.
- **Forgotten timers.** A timer running longer than a limit (household setting; defaults: feed 90 min, pump 60 min, nap 6 h, night 14 h) shows "Still going?" in the banner. Stopping it then asks for the real end time, with quick picks (now, 10, 20, 30 min ago).
- **Started a while ago.** Starting any timer offers quick picks for the start time (now, 5, 10, 15 min ago).

## Feeding

- **Breast:** Left and Right timer buttons with a one-tap switch, and a Pause button (for burping or a break). Time is tracked per side. The app suggests the side to start on next: by default the side the last feed didn't start on. A household setting switches the rule to "the side the last feed ended on".
- **Bottle:** the amount prepared, with presets based on recent feeds, a breast milk or formula toggle, and a "when" field that defaults to now. An optional "left over" amount records what wasn't drunk. Intake charts count what was drunk; the milk stash subtracts what was prepared.
- **Time since the last feed** is measured from the start of one feed to the start of the next, the way feeding intervals are usually given ("every 2 to 3 hours").
- Every feed type can be logged after the fact, with a start and end time.
- Amounts are stored in millilitres and converted for display.

## Pumping and milk stash

- Pumping gets its own quick-log with a timer and left and right amounts, or a single total for pumps that collect into one bottle.
- Pumping belongs to the household, not to a child: pump sessions and the stash have no child ID, and each session records who pumped.
- **Milk stash** (feature toggle, on by default, v2): pumped milk adds to the inventory, and breast milk bottles subtract the amount prepared. Milk thrown out is a manual adjustment. It can be turned off in settings.

## Diapers

- One tap: Wet, Dirty, or Both.
- Optional details (colour, consistency, note) sit behind an "add details" link. Colour is a set of swatches. Pale, white or clay-coloured stool shows a notice to tell the baby's doctor, as on the infant stool colour card.

## Sleep

- One toggle: tap to start, tap again on waking, with quick picks for "started" or "woke" a few minutes ago. Start and end times can be edited afterward. A past sleep is added from "Add past sleep" in the sleep banner's menu and on the timeline, not by a long press.
- Nap versus night is set automatically by time of day. The night window is a household setting (default 7 p.m. to 7 a.m., so it crosses midnight), and a sleep counts as night if it starts inside the window. The tag can be changed on any entry.
- **Days in charts.** A sleep that crosses midnight counts toward each day's total for the minutes that fall in that day (in the household time zone). The longest stretch is counted on the day the sleep started, so "last night" belongs to the evening it began.

## Growth

- Weight, length, and head circumference.
- Each measurement is tagged by source: **doctor** or **home**. Measurements logged from an appointment link to it automatically.
- Measurements can be edited at any time.
- Charted against the WHO percentile curves, with doctor values as solid points and home values as hollow points.
- The child record holds the birth time (not only the date) and the gestational age at birth. For a baby born before 37 weeks, percentiles use corrected age (age minus the weeks born early) until 24 months, and the chart says so. The WHO curves are for babies born at term; preterm charts (Fenton) are out of scope.
- Birth weight, length and head circumference are logged as the first measurements, with source `doctor`.

## Medications and temperature (v2)

- **Medications** (feature toggle, on by default): a list of medicines per child, each with a name, a default dose and unit, an optional minimum gap between doses and an optional most doses per 24 hours. Vitamin D drops are added when the child is created.
- Logging a dose is one tap from the Meds quick-log. The status strip and the medicine show the last dose and when the next is allowed. The app only applies the limits the parents entered; it never suggests doses.
- A daily medicine (such as vitamin D) shows as done or not done for today.
- **Temperature:** value, method (rectal, armpit, ear, forehead) and time. Shown on the timeline and charted under Health.

## Appointments

- Mainly a log filled in after a visit. Reminders are handled outside the app with calendar invites.
- Each visit page is a hub: date, provider, reason, notes, and the measurements, test results, and documents from that visit.

## Test results

- A test types table, seeded with common newborn tests (for example bilirubin, hemoglobin, newborn screening). Each type has a name and one or more readings, each with a unit and an optional normal range (see "Schema: medical").
- You can add custom test types later.
- Results are mostly numeric so they can be charted, and the normal range is shaded on the chart when the type has one.
- Bilirubin has no fixed normal range: the level that needs treatment depends on the baby's age in hours, gestational age and risk factors. Its chart shows each value with the baby's age in hours at the time of the test, with no shaded band, and a note to read it with the doctor.
- A result can have an uploaded PDF or scan, or a link to a document, and can link to an appointment.

## Trends and graphs

- Total sleep per day and the longest stretch.
- Time between feeds (start to start) and feed times across the day.
- Daily intake volume (what was drunk), split into breast milk and formula.
- Diaper counts per day.
- Growth percentiles and test result trends.
- All timestamps are stored in UTC and shown in local time.

## Stretch goal: milestones

- A reference table of age-based developmental milestones (for example based on the CDC checklists).
- Parents mark when each milestone happens, and the app shows what's typical for the baby's current age (corrected age for a baby born early). A mark can be removed.

## Out of scope

- Offline support.
- Built-in reminders and notifications.
- Multiple households.
- Solid foods (planned for after six months).
- Preterm growth charts (Fenton).

## API conventions

The API is REST over JSON under `/api/v1`. An OpenAPI spec is generated from the Rust code (utoipa), and TypeScript types are generated from that spec.

- **Auth:** cookie sessions (HttpOnly, Secure, SameSite=Lax, `__Host-` prefix), plus an `Origin` check on every state-changing request. Lax rather than Strict, so the redirect back from the OpenID Connect provider arrives signed in. Every endpoint needs a session except login, the OIDC start and callback, passkey login, `GET /healthz`, and the static frontend (including the web app manifest and icons).
- **IDs:** UUIDs.
- **Times:** UTC in ISO 8601. The client sends and shows local time.
- **Units:** volume in ml, weight in grams, length in mm, temperature in tenths of a °C (375 is 37.5 °C), all integers. The client converts for display.
- **Every record** has `id`, `child_id`, `created_by` (user id), `created_at`, `updated_at`.
- **Lists** take `from`, `to`, `limit`, and `cursor`, and return `{ "items": [...], "next_cursor": "..." }`.
- **Creates** may carry a client-generated `id`. Repeating a create with the same `id` returns the existing record with `200` instead of making a duplicate, so the offline queue can retry safely.
- **Edits** use `PATCH` with only the changed fields, plus the `updated_at` the client last saw. If the record changed since, the server returns `409 edit_conflict` with the current record.
- **Deletes** are soft (`deleted_at`). `POST …/{id}/restore` brings a record back, and `GET /api/v1/trash` lists records deleted in the last 30 days. A nightly job removes them for good after 30 days.
- **Timers:** every `start` takes an optional `started_at` and every `stop` an optional `ended_at`, both defaulting to now, so "woke 10 minutes ago" needs no later edit. Starting a timer when one is already running returns `409 timer_already_running` with the running record in `error.details`.
- **Errors** return `{ "error": { "code": "timer_already_running", "message": "...", "details": { } } }` with a matching HTTP status.

## API: auth and users

| Method | Path | Purpose |
| --- | --- | --- |
| POST | /auth/login | Body `{ username, password }`. Sets the session cookie. |
| POST | /auth/logout | Ends the session. |
| GET | /auth/me | The current user. |
| GET | /users | All household users. |
| POST | /users | Add a user (admin only). Body `{ username, display_name, email?, password, is_admin }`. |
| PATCH | /users/{id} | Change name, email, password, or admin flag. Changing a password ends the user's other sessions. |
| GET | /auth/sessions | The current user's sessions (device, last used, IP). Admins can pass `user_id`. |
| DELETE | /auth/sessions/{id} | Log out one session. |
| POST | /auth/sessions/revoke-others | Log out everywhere else. |

User: `{ id, username, display_name, email, is_admin }`. `email` is optional and is used only to link an OpenID Connect identity.

## API: children

| Method | Path | Purpose |
| --- | --- | --- |
| GET | /children | List children. |
| POST | /children | Body `{ name, born_at, gestational_age_days?, sex }`. `born_at` is the birth time. A `gestational_age_days` under 259 (37 weeks) turns on corrected age. |
| GET, PATCH | /children/{id} | Read or edit. |
| GET | /children/{id}/status | The home status strip. |

Status response:

```json
{
  "last_feed": { "id": "...", "started_at": "...", "ended_at": "...", "kind": "breast", "first_side": "left", "last_side": "right", "suggested_side": "right" },
  "sleep": { "state": "asleep", "since": "..." },
  "last_diaper": { "id": "...", "at": "...", "kind": "wet" },
  "active_timers": [ { "type": "sleep", "id": "...", "started_at": "...", "started_by": "...", "overdue": false } ],
  "medications": [ { "id": "...", "name": "Vitamin D", "last_dose_at": "...", "next_allowed_at": null, "done_today": true } ],
  "milk_stash_ml": 840
}
```

`milk_stash_ml` and `medications` are left out when their feature is off. Time since the last feed is counted from `last_feed.started_at`.

## API: feeds

All under `/children/{id}`.

| Method | Path | Purpose |
| --- | --- | --- |
| GET | /feeds | List feeds. |
| POST | /feeds | Log a finished feed (bottle, or a backdated breast feed). |
| POST | /feeds/start | Start a breast feed timer. Body `{ side, started_at? }`. |
| POST | /feeds/{feed\_id}/switch | Switch sides. Closes the current side segment and opens the other. |
| POST | /feeds/{feed\_id}/pause | Close the current segment without opening another. |
| POST | /feeds/{feed\_id}/resume | Open a segment. Body `{ side }`. |
| POST | /feeds/{feed\_id}/stop | Stop the timer. Body `{ ended_at? }`. |
| PATCH, DELETE | /feeds/{feed\_id} | Edit or delete. |

Feed:

```json
{
  "id": "...", "kind": "breast",
  "started_at": "...", "ended_at": null,
  "segments": [ { "side": "left", "started_at": "...", "ended_at": "..." } ],
  "bottle": null,
  "note": null
}
```

For a bottle feed, `kind` is `bottle`, `segments` is empty, and `bottle` is `{ "amount_ml": 90, "leftover_ml": 15, "milk_type": "breast_milk" }` (or `formula`). `amount_ml` is what was prepared and `leftover_ml` (optional) what wasn't drunk. A bottle feed is always finished: if `ended_at` is left out, the server sets it to `started_at`. Starting a breast feed while one is running returns `409 timer_already_running`.

## API: pumping and milk stash

| Method | Path | Purpose |
| --- | --- | --- |
| GET | /pumps | List sessions. |
| POST | /pumps | Log a finished session. |
| POST | /pumps/start | Start a timer. Body `{ started_at? }`. |
| POST | /pumps/{pump\_id}/stop | Stop. Body `{ ended_at?, left_ml?, right_ml?, total_ml? }`: either the two sides or a total. |
| PATCH, DELETE | /pumps/{pump\_id} | Edit or delete. |
| GET | /milk-stash | Current total and recent changes. |
| POST | /milk-stash/adjust | Manual correction, such as milk thrown out. Body `{ delta_ml, reason }`. |

Pumps and the stash belong to the household, so these paths sit directly under `/api/v1`, not under a child. Pumped milk adds to the stash, and breast milk bottles subtract the amount prepared. The stash endpoints return `404 feature_disabled` when the feature is off. One pump timer can run per user.

## API: sleep

| Method | Path | Purpose |
| --- | --- | --- |
| GET | /sleeps | List sleeps. |
| POST | /sleeps | Log a finished or backdated sleep. |
| POST | /sleeps/start | Start the sleep timer. Body `{ started_at? }`. |
| POST | /sleeps/{sleep\_id}/stop | Stop it. Body `{ ended_at? }`. |
| PATCH, DELETE | /sleeps/{sleep\_id} | Edit times or the tag. |

Sleep: `{ id, started_at, ended_at, kind, kind_overridden, note }`. `kind` is `nap` or `night`. The server sets it from the night window unless `kind_overridden` is true.

## API: diapers

| Method | Path | Purpose |
| --- | --- | --- |
| GET | /diapers | List changes. |
| POST | /diapers | Body `{ at, kind, color?, consistency?, note? }`. `kind` is `wet`, `dirty`, or `both`. `at` defaults to now. |
| PATCH, DELETE | /diapers/{diaper\_id} | Edit or delete. |

## API: medications and temperature (v2)

All under `/children/{id}`.

| Method | Path | Purpose |
| --- | --- | --- |
| GET, POST | /medications | List or add medicines. Body `{ name, dose, dose_unit, min_gap_minutes?, max_per_day?, daily? }`. |
| PATCH, DELETE | /medications/{med\_id} | Edit or archive. |
| GET, POST | /medication-doses | List or log doses. Body `{ medication_id, given_at?, dose?, note? }`. A dose inside the minimum gap or over the daily limit is still saved, and the response carries `warnings`. |
| PATCH, DELETE | /medication-doses/{dose\_id} | Edit or delete. |
| GET, POST | /temperatures | List or log. Body `{ taken_at?, temp_cc, method }`: hundredths of a degree Celsius, so every tenth of °F round-trips. `method` is `rectal`, `armpit`, `ear` or `forehead`. |
| PATCH, DELETE | /temperatures/{t\_id} | Edit or delete. |

## API: growth measurements

| Method | Path | Purpose |
| --- | --- | --- |
| GET | /measurements | List. Filter with `type`. |
| POST | /measurements | Body `{ measured_at, type, value, source, appointment_id? }`. |
| PATCH, DELETE | /measurements/{m\_id} | Edit or delete. |
| GET | /measurements/percentiles | Each value with its WHO percentile (by corrected age when it applies), plus the curve bands for charting. |

`type` is `weight_g`, `length_mm`, or `head_mm`. `source` is `doctor` or `home`. A measurement created from an appointment gets that `appointment_id` and `source: doctor` automatically.

## API: appointments

| Method | Path | Purpose |
| --- | --- | --- |
| GET | /appointments | List visits, newest first. |
| POST | /appointments | Body `{ visited_at, provider, reason, notes }`. |
| GET | /appointments/{a\_id} | The visit hub: the visit plus its measurements, test results, and documents. |
| PATCH, DELETE | /appointments/{a\_id} | Edit or delete. |

## API: test types and results

| Method | Path | Purpose |
| --- | --- | --- |
| GET | /api/v1/test-types | Seeded and custom types, each with its readings. |
| POST | /api/v1/test-types | Add a custom type. Body `{ key, name, description?, readings: [ { key, label, result_kind, unit?, normal_low?, normal_high?, options? } ] }`. |
| PATCH | /api/v1/test-types/{t\_id} | Edit a type or its readings. Seeded types can be edited and archived but not deleted. A reading that has results can be relabelled but not removed. |
| GET | /children/{id}/test-results | List. Filter with `test_type_id`. |
| POST | /children/{id}/test-results | Body `{ test_type_id, taken_at, method?, appointment_id?, note?, values: [ { reading_key, numeric_value?, passed? } ] }`. |
| PATCH, DELETE | /children/{id}/test-results/{r\_id} | Edit or delete. |

Test types are shared across children, so they sit outside the child path. A result has one value per reading: `numeric_value` for `number` and `score` readings, `passed` for `pass_fail` readings. The server checks each value against its reading's kind and rejects missing or extra readings. Each result in a response also carries `age_hours`, the child's age when it was taken.

## API: documents

| Method | Path | Purpose |
| --- | --- | --- |
| POST | /children/{id}/documents | Multipart upload of a PDF or image, or JSON `{ url, title }` for a link. Optional `appointment_id` or `test_result_id`. |
| GET | /children/{id}/documents | List. |
| GET | /documents/{d\_id}/file | The stored file. Images are shown inline; PDFs download. |
| PATCH | /documents/{d\_id} | Edit the title, date, note or links. |
| DELETE | /documents/{d\_id} | Delete (restorable for 30 days; the file goes when the record is purged). |

Files are stored on a Docker volume. Postgres holds only the metadata. Images (JPEG, PNG, HEIC) are re-encoded to JPEG on upload, which also removes location and camera metadata. PDFs are stored as uploaded.

## API: timeline

`GET /children/{id}/timeline?from=&to=` merges feeds, sleeps, diapers, pumps, medication doses, temperatures, measurements, test results and appointments into one list, newest first:

```json
{ "items": [ { "type": "feed", "at": "...", "data": { } } ], "next_cursor": "..." }
```

## API: stats for graphs

`GET /children/{id}/stats/{metric}?from=&to=&bucket=day`

| Metric | Returns per bucket |
| --- | --- |
| sleep-total | Total minutes, split into nap and night. A sleep that crosses midnight is split between the two days. |
| sleep-longest | Longest stretch in minutes, counted on the day it started. |
| feed-intervals | Average and longest gap between feeds, start to start. |
| feed-times | Start times of each feed, for a time-of-day chart. |
| intake | Bottle volume drunk in ml (prepared minus left over), split into breast milk and formula, plus breast-feed minutes. |
| diapers | Wet and dirty counts. |
| test/{test\_type\_id}/{reading\_key} | One reading's values over time, with its normal range if it has one. |
| temperature | Every reading, not bucketed. |

The server does the grouping in SQL, in the household time zone, so the frontend only draws. `bucket` can be `day` or `week`.

## API: settings

`GET /api/v1/settings` and `PATCH /api/v1/settings` read and change household settings:

```json
{
  "time_zone": "America/Toronto",
  "night_start": "19:00", "night_end": "07:00",
  "units": { "weight": "kg", "length": "cm", "volume": "ml", "temperature": "c" },
  "side_suggestion": "alternate_start",
  "timer_limits_minutes": { "feed": 90, "pump": 60, "nap": 360, "night": 840 },
  "features": { "milk_stash": true, "medications": true, "milestones": false }
}
```

Each quantity has its own unit, because households often mix them (weight in pounds and ounces, bottles in millilitres). Choices: weight `kg`, `g` or `lb_oz`; length `cm` or `in`; volume `ml` or `oz`; temperature `c` or `f`. `side_suggestion` is `alternate_start` or `last_ended`. Changing the night window re-tags past sleeps that haven't been tagged by hand.

## API: live updates

`GET /api/v1/events` is a server-sent events stream. When anyone creates, changes, or deletes a record, or starts or stops a timer, the server sends an event like `{ "type": "feed.updated", "child_id": "...", "id": "..." }`. The client then refetches that record and the status strip. Postgres `LISTEN/NOTIFY` connects the database to the stream.

Events sent while a phone's stream is closed (iOS closes it when the app is in the background) are lost, so the client refetches the status strip and the visible lists whenever the stream reconnects or the app comes back to the foreground.

## API: export and visit summary (v2)

- `GET /children/{id}/export?format=json|csv` returns every record for the child (CSV as a zip, one file per table). Each export is written to the audit log.
- `GET /children/{id}/summary?hours=48` returns what a doctor usually asks about for the last 24 to 72 hours: feeds, intake, wet and dirty diapers, sleep, medication doses and temperatures. The Health tab shows it as a printable page.

## API: milestones (stretch goal)

| Method | Path | Purpose |
| --- | --- | --- |
| GET | /api/v1/milestones | The reference list, with the typical age for each (the age by which most children reach it). |
| GET | /children/{id}/milestones | Each milestone with its status for this child, plus the ones expected at the current age. |
| PUT | /children/{id}/milestones/{m\_id} | Body `{ achieved_on, note }`. Marks a milestone reached. |
| DELETE | /children/{id}/milestones/{m\_id} | Removes the mark. |

## Resolved questions

- **Seed test types:** bilirubin (number, with method TcB or TSB, and no normal range; see "Test results"), blood glucose (number), pulse oximetry (right hand and foot readings, plus pass or fail), metabolic blood spot screen (pass or fail), hearing screen (pass or fail for each ear), and Apgar score (0 to 10, at 1 and 5 minutes).
- **Extending tests:** test types are data, not code. Each type has a name, unit, result kind (number, pass or fail, or score), optional sub-readings (such as left and right ear), and an optional normal range. New types are added in the app with no schema change. The seed list is a data file loaded at startup.
- **Growth percentiles:** the WHO growth standard tables are downloaded from the WHO at build time (`data/who/fetch.sh`, checked by SHA-256) and embedded in the server binary, which calculates percentiles from them. (Changed 2026-11-24 from loading them into Postgres: they never change and nothing queries them in SQL.)
- **Child's sex:** required, because the WHO curves differ by sex.
- **Birth time and gestational age:** stored on the child, because bilirubin is read against age in hours and a preterm baby's percentiles use corrected age.

## Schema: conventions

- Every table uses a `uuid` primary key (`gen_random_uuid()`).
- Child records carry `child_id`, `created_by`, `created_at`, `updated_at`, and `deleted_at` (soft delete). Household records (pumps, the stash ledger) carry the same columns without `child_id`.
- Every edit, delete and restore of a care or health record writes a row to `record_history` in the same transaction (see "Schema: audit").
- Times are `timestamptz`. Volumes are ml, weights grams, lengths mm, all as integers.
- A running timer is a row with `ended_at IS NULL`. A partial unique index allows one running timer per type per child (per user for pumps).

## Schema: core

```sql
CREATE TABLE users (
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  username text NOT NULL UNIQUE,
  display_name text NOT NULL,
  email text UNIQUE,                    -- optional; used only to link an OIDC identity
  password_hash text,                   -- argon2; null for OIDC-only users
  is_admin boolean NOT NULL DEFAULT false,
  created_at timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE sessions (
  id text PRIMARY KEY,                  -- random token, stored hashed
  user_id uuid NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  created_at timestamptz NOT NULL DEFAULT now(),
  last_used_at timestamptz NOT NULL DEFAULT now(),
  expires_at timestamptz NOT NULL,      -- sliding: pushed out on use, SESSION_DAYS after last use
  user_agent text,
  ip inet
);

CREATE TYPE sex AS ENUM ('female', 'male');

CREATE TABLE children (
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  name text NOT NULL,
  born_at timestamptz NOT NULL,
  gestational_age_days integer CHECK (gestational_age_days BETWEEN 154 AND 315),
  sex sex NOT NULL,
  created_at timestamptz NOT NULL DEFAULT now(),
  updated_at timestamptz NOT NULL DEFAULT now(),
  deleted_at timestamptz
);

CREATE TABLE household_settings (
  id boolean PRIMARY KEY DEFAULT true CHECK (id),   -- single row
  time_zone text NOT NULL DEFAULT 'America/Toronto',
  night_start time NOT NULL DEFAULT '19:00',
  night_end time NOT NULL DEFAULT '07:00',
  units jsonb NOT NULL DEFAULT '{"weight": "kg", "length": "cm", "volume": "ml", "temperature": "c"}',
  side_suggestion text NOT NULL DEFAULT 'alternate_start'
    CHECK (side_suggestion IN ('alternate_start', 'last_ended')),
  timer_limits_minutes jsonb NOT NULL DEFAULT '{"feed": 90, "pump": 60, "nap": 360, "night": 840}',
  features jsonb NOT NULL DEFAULT '{"milk_stash": true, "medications": true, "milestones": false}'
);
```

## Schema: daily care

```sql
CREATE TYPE feed_kind AS ENUM ('breast', 'bottle');
CREATE TYPE milk_type AS ENUM ('breast_milk', 'formula');
CREATE TYPE side AS ENUM ('left', 'right');

CREATE TABLE feeds (
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  child_id uuid NOT NULL REFERENCES children(id),
  kind feed_kind NOT NULL,
  started_at timestamptz NOT NULL,
  ended_at timestamptz,
  amount_ml integer,                    -- bottle only: prepared
  leftover_ml integer,                  -- bottle only: not drunk
  milk_type milk_type,                  -- bottle only
  note text,
  created_by uuid NOT NULL REFERENCES users(id),
  created_at timestamptz NOT NULL DEFAULT now(),
  updated_at timestamptz NOT NULL DEFAULT now(),
  deleted_at timestamptz,
  CHECK (
    (kind = 'breast' AND amount_ml IS NULL AND leftover_ml IS NULL AND milk_type IS NULL)
    OR (kind = 'bottle' AND amount_ml IS NOT NULL AND milk_type IS NOT NULL AND ended_at IS NOT NULL
        AND (leftover_ml IS NULL OR leftover_ml BETWEEN 0 AND amount_ml))
  ),
  CHECK (ended_at IS NULL OR ended_at >= started_at)
);
-- Bottle feeds always have ended_at, but the kind filter keeps the intent explicit.
CREATE UNIQUE INDEX one_running_feed ON feeds (child_id)
  WHERE kind = 'breast' AND ended_at IS NULL AND deleted_at IS NULL;

CREATE TABLE feed_segments (
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  feed_id uuid NOT NULL REFERENCES feeds(id) ON DELETE CASCADE,
  side side NOT NULL,
  started_at timestamptz NOT NULL,
  ended_at timestamptz
);
CREATE UNIQUE INDEX one_open_segment ON feed_segments (feed_id) WHERE ended_at IS NULL;

CREATE TYPE sleep_kind AS ENUM ('nap', 'night');

CREATE TABLE sleeps (
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  child_id uuid NOT NULL REFERENCES children(id),
  started_at timestamptz NOT NULL,
  ended_at timestamptz,
  kind sleep_kind NOT NULL,
  kind_overridden boolean NOT NULL DEFAULT false,
  note text,
  -- plus created_by, created_at, updated_at, deleted_at
);
CREATE UNIQUE INDEX one_running_sleep ON sleeps (child_id)
  WHERE ended_at IS NULL AND deleted_at IS NULL;

CREATE TYPE diaper_kind AS ENUM ('wet', 'dirty', 'both');

CREATE TABLE diapers (
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  child_id uuid NOT NULL REFERENCES children(id),
  at timestamptz NOT NULL,
  kind diaper_kind NOT NULL,
  color text,
  consistency text,
  note text
  -- plus created_by, created_at, updated_at, deleted_at
);

CREATE TABLE pumps (                    -- household record: no child_id
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  pumped_by uuid NOT NULL REFERENCES users(id),
  started_at timestamptz NOT NULL,
  ended_at timestamptz,
  left_ml integer,
  right_ml integer,
  total_ml integer,                     -- when the sides weren't measured separately
  note text,
  CHECK (total_ml IS NULL OR (left_ml IS NULL AND right_ml IS NULL))
  -- plus created_by, created_at, updated_at, deleted_at
);
CREATE UNIQUE INDEX one_running_pump ON pumps (pumped_by)
  WHERE ended_at IS NULL AND deleted_at IS NULL;

CREATE TABLE milk_stash_ledger (        -- household record: no child_id
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  at timestamptz NOT NULL,
  delta_ml integer NOT NULL,            -- + pumped, - fed or discarded
  pump_id uuid REFERENCES pumps(id),
  feed_id uuid REFERENCES feeds(id),
  reason text,                          -- for manual adjustments
  created_by uuid NOT NULL REFERENCES users(id)
);
```

The stash total is `SUM(delta_ml)`. Ledger rows are written in the same transaction as the pump or feed, and replaced when that record is edited or deleted. A bottle subtracts `amount_ml`, the amount prepared.

## Schema: medical

```sql
CREATE TABLE appointments (
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  child_id uuid NOT NULL REFERENCES children(id),
  visited_at timestamptz NOT NULL,
  provider text,
  reason text,
  notes text
  -- plus created_by, created_at, updated_at, deleted_at
);

CREATE TYPE measurement_type AS ENUM ('weight_g', 'length_mm', 'head_mm');
CREATE TYPE measurement_source AS ENUM ('doctor', 'home');

CREATE TABLE measurements (
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  child_id uuid NOT NULL REFERENCES children(id),
  measured_at timestamptz NOT NULL,
  type measurement_type NOT NULL,
  value integer NOT NULL,
  source measurement_source NOT NULL,
  appointment_id uuid REFERENCES appointments(id),
  note text
  -- plus created_by, created_at, updated_at, deleted_at
);

CREATE TYPE result_kind AS ENUM ('number', 'pass_fail', 'score');

CREATE TABLE test_types (
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  key text NOT NULL UNIQUE,             -- e.g. 'bilirubin'; seed file matches on this
  name text NOT NULL,
  description text,
  is_seeded boolean NOT NULL DEFAULT false,
  seed_version integer,                 -- seed file version last applied to this row
  archived_at timestamptz
);

CREATE TABLE test_type_readings (
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  test_type_id uuid NOT NULL REFERENCES test_types(id),
  key text NOT NULL,                    -- e.g. 'value', 'left_ear', 'hand'
  label text NOT NULL,
  result_kind result_kind NOT NULL,
  unit text,
  normal_low numeric,
  normal_high numeric,
  options jsonb,                        -- e.g. methods ['TcB', 'TSB']
  sort_order integer NOT NULL DEFAULT 0,
  UNIQUE (test_type_id, key)
);

CREATE TABLE test_results (
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  child_id uuid NOT NULL REFERENCES children(id),
  test_type_id uuid NOT NULL REFERENCES test_types(id),
  taken_at timestamptz NOT NULL,
  method text,
  appointment_id uuid REFERENCES appointments(id),
  note text
  -- plus created_by, created_at, updated_at, deleted_at
);

CREATE TABLE test_result_values (
  test_result_id uuid NOT NULL REFERENCES test_results(id) ON DELETE CASCADE,
  reading_id uuid NOT NULL REFERENCES test_type_readings(id),
  numeric_value numeric,                -- number and score
  passed boolean,                       -- pass_fail
  PRIMARY KEY (test_result_id, reading_id)
);

CREATE TABLE medications (
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  child_id uuid NOT NULL REFERENCES children(id),
  name text NOT NULL,
  dose numeric NOT NULL,
  dose_unit text NOT NULL,              -- e.g. 'ml', 'drop', 'mg'
  min_gap_minutes integer,
  max_per_day integer,
  daily boolean NOT NULL DEFAULT false, -- shows done / not done for today
  archived_at timestamptz
  -- plus created_by, created_at, updated_at
);

CREATE TABLE medication_doses (
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  child_id uuid NOT NULL REFERENCES children(id),
  medication_id uuid NOT NULL REFERENCES medications(id),
  given_at timestamptz NOT NULL,
  dose numeric NOT NULL,
  note text
  -- plus created_by, created_at, updated_at, deleted_at
);

CREATE TYPE temp_method AS ENUM ('rectal', 'armpit', 'ear', 'forehead');

CREATE TABLE temperatures (
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  child_id uuid NOT NULL REFERENCES children(id),
  taken_at timestamptz NOT NULL,
  temp_cc integer NOT NULL CHECK (temp_cc BETWEEN 3000 AND 4500),  -- hundredths of a degree C
  method temp_method NOT NULL,
  note text
  -- plus created_by, created_at, updated_at, deleted_at
);

CREATE TABLE documents (
  id uuid PRIMARY KEY,
  child_id uuid NOT NULL REFERENCES children(id),
  title text NOT NULL,
  kind document_kind NOT NULL,          -- pdf, image (stored as JPEG) or link
  file_name text,                       -- random name in UPLOAD_DIR
  mime_type text,
  size_bytes bigint,
  url text,                             -- for a linked document
  appointment_id uuid REFERENCES appointments(id) ON DELETE SET NULL,
  test_result_id uuid REFERENCES test_results(id) ON DELETE SET NULL,
  dated_at timestamptz NOT NULL,        -- the report's date; defaults to the upload
  note text
  -- plus created_by, created_at, updated_at, deleted_at; a file or a link, never both
);
```

A test is one `test_types` row plus one or more `test_type_readings`. Bilirubin has one number reading. Hearing has two pass or fail readings, one per ear. Pulse oximetry has two number readings and one pass or fail. Adding a test means adding rows, never a migration. The seed file upserts by `key` and records its version in `seed_version`, so edits to seeded types are not overwritten unless the file's version is higher.

## Schema: reference and milestones

```sql
-- The WHO growth tables (L, M, S by day, sex and indicator) are embedded in the
-- server binary from data/who/*.txt, not stored here.

CREATE TABLE milestones (
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  key text NOT NULL UNIQUE,
  category text NOT NULL,               -- social, language, movement, cognitive
  description text NOT NULL,
  typical_age_months integer NOT NULL,  -- most children reach it by this age
  source text
);

CREATE TABLE child_milestones (
  child_id uuid NOT NULL REFERENCES children(id),
  milestone_id uuid NOT NULL REFERENCES milestones(id),
  achieved_on date NOT NULL,
  note text,
  created_by uuid NOT NULL REFERENCES users(id),
  PRIMARY KEY (child_id, milestone_id)
);
```

The WHO tables (embedded in the server, see above) give L, M, and S values for each day of age. The server turns a measurement into a z-score and percentile with the LMS formula, and draws curve bands from the same table.

## Schema: audit

```sql
CREATE TABLE audit_log (
  id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  at timestamptz NOT NULL DEFAULT now(),
  user_id uuid REFERENCES users(id),
  ip inet,
  action text NOT NULL,                 -- login, login_failed, user_changed, settings_changed, export, restore, ...
  details jsonb
);

CREATE TABLE record_history (
  id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  at timestamptz NOT NULL DEFAULT now(),
  changed_by uuid NOT NULL REFERENCES users(id),
  table_name text NOT NULL,
  record_id uuid NOT NULL,
  operation text NOT NULL CHECK (operation IN ('update', 'delete', 'restore')),
  before jsonb NOT NULL,
  after jsonb
);
CREATE INDEX ON record_history (table_name, record_id, at);
```

Every edit, delete and restore of a care or health record writes its before and after values to `record_history` in the same transaction, so a silent change can be seen and undone. The app's database role can insert into both tables but not update or delete them.

## Schema: indexes

- `(child_id, started_at DESC)` on feeds and sleeps; `(started_at DESC)` on pumps; `(child_id, at DESC)` on diapers; `(child_id, given_at DESC)` on medication doses; `(child_id, taken_at DESC)` on temperatures; `(child_id, measured_at)` on measurements; `(child_id, test_type_id, taken_at)` on test results. These cover the timeline, status strip, and stats queries.

## Backend: crates

The backend is a single Rust crate (binary) organized by modules.

| Concern | Crate |
| --- | --- |
| HTTP framework | axum, on tokio |
| Middleware | tower-http (compression, tracing, static files, request IDs) |
| Database and migrations | sqlx (Postgres, compile-time checked queries, `sqlx::migrate!` on startup) |
| OpenAPI spec | utoipa, utoipa-axum, utoipa-swagger-ui (dev only) |
| Passwords | argon2 |
| Sessions | own layer over the `sessions` table, using axum-extra cookies |
| Serialization | serde, serde\_json |
| Time | jiff (time zone-aware day bucketing) |
| Errors | thiserror |
| Logging | tracing, tracing-subscriber (JSON output) |
| Uploads | axum multipart, file type checked by content |
| Images | `image` for re-encoding, `libheif-rs` (libheif) to decode HEIC |
| Rate limiting | tower\_governor per IP, plus a per-account failure counter in Postgres |
| OpenID Connect (v2) | openidconnect |
| Passkeys (v3) | webauthn-rs |

## Backend: modules

```text
src/
  main.rs          startup: config, DB pool, migrations, seeding, router
  config.rs        reads environment variables
  error.rs         AppError -> JSON error body + HTTP status
  auth/            login, logout, session extractor, admin check
  routes/          one file per resource: children, feeds, pumps, sleeps,
                   diapers, measurements, appointments, tests, documents,
                   medications, temperatures, timeline, stats, settings,
                   events, export, trash, milestones
  domain/          sleep tagging, side suggestion, milk stash rules,
                   WHO LMS percentile math, unit handling
  db/              queries per table, transactions
  events.rs        LISTEN/NOTIFY listener + SSE broadcast
  jobs.rs          nightly purge of records deleted more than 30 days ago
  seed/            loads test types, WHO tables, milestones from data files
migrations/        numbered SQL files
data/              tests.json, who/*.csv, milestones.yaml
```

Rules for the implementer:

- Handlers stay thin: parse, call `domain` or `db`, return. Logic lives in `domain` so it can be unit tested without a database.
- Every write that changes two tables (a pump plus its stash ledger row, a feed plus its segments, any edit plus its `record_history` row) runs in one transaction.
- Every write sends `pg_notify('changes', ...)` inside the same transaction, so events fire only after commit.
- The OpenAPI spec is written to `openapi.json` in CI, and the frontend generates its types from it.

## Backend: startup

1. Read config and connect to Postgres, retrying until it's ready.
2. Run migrations through a separate connection as the schema owner (`MIGRATION_DATABASE_URL`), then close it. The app's pool uses `DATABASE_URL`, a role that can read and write rows but can't change the schema or rewrite the audit tables.
3. Seed or update test types, WHO tables, and milestones from `data/`, upserting by `key`.
4. If no users exist, create an admin from `ADMIN_USERNAME` and `ADMIN_PASSWORD`.
5. Start the server, serving `/api/v1`, `GET /healthz` (checks the database, needs no session) and the React build for everything else.

## Deployment: Docker Compose

The app ships as a `docker-compose.yml` with two services.

| Service | Image | Notes |
| --- | --- | --- |
| app | built by CI from the repo's Dockerfile and pulled by tag | Port 8080. Waits for the database health check. Health check on `/healthz`. Mounts the uploads volume at `/data/uploads` and a tmpfs at `/tmp`. |
| db | postgres:17 | Health check with `pg_isready`. Data on the `pgdata` volume. Not exposed outside the Compose network. An init script creates the two roles (schema owner and app) on first start. |

The Dockerfile has three stages:

1. **web:** a Node image runs the frontend build.
2. **server:** a Rust image builds the release binary, with `SQLX_OFFLINE=true` using the checked-in query cache.
3. **runtime:** a slim Debian image holds the binary, the React build, `data/` and libheif, and runs as a non-root user.

Environment variables, set in `.env`:

| Variable | Purpose |
| --- | --- |
| DATABASE\_URL | Postgres connection string for the app role |
| MIGRATION\_DATABASE\_URL | Connection string for the schema owner, used only for migrations |
| APP\_DB\_PASSWORD, MIGRATION\_DB\_PASSWORD | The two roles' passwords, read by the db init script |
| APP\_ORIGIN | The app's URL. Used for the `Origin` check, the passkey relying party ID and the OIDC redirect |
| POSTGRES\_PASSWORD | Database password, shared with the db service |
| ADMIN\_USERNAME, ADMIN\_PASSWORD | First admin, used only when no users exist |
| UPLOAD\_DIR | Defaults to `/data/uploads` |
| MAX\_UPLOAD\_MB | Defaults to 20 |
| SESSION\_DAYS | Days a session lasts without use, defaults to 30. Each use pushes the expiry out again |
| RUST\_LOG | Log level |

TLS is handled outside the app by a reverse proxy, on a real host name with a certificate the phones trust: installing to the home screen, passkeys and secure cookies all need it. Backups are an encrypted `pg_dump` of the database plus a copy of the uploads volume.

## Frontend: libraries

| Concern | Library |
| --- | --- |
| Build | Vite, TypeScript strict mode |
| Install to home screen | vite-plugin-pwa (manifest and icons only; no offline caching of data) |
| Routing | React Router |
| Server data | TanStack Query |
| API types and client | openapi-typescript + openapi-fetch, generated from `openapi.json` |
| Styling and components | Tailwind CSS, and shadcn/ui for form controls and cards. Bottom sheets and toasts are small in-house components on the native `dialog` element and the popover API (see "Modern web platform targets"), not shadcn's Radix-based Sheet and Toast |
| Offline quick-log queue | A small IndexedDB outbox (idb-keyval) |
| Charts | Recharts |
| Forms | react-hook-form + zod |

## Frontend: navigation

Five tabs along the bottom, sized for one thumb:

| Tab | Route | Holds |
| --- | --- | --- |
| Home | / | Status strip, timer banner, quick-log buttons |
| Timeline | /timeline | Every entry, newest first, grouped by day; tap to edit |
| Trends | /trends | Sleep, feeding, intake, and diaper charts |
| Health | /health | Medications, temperature, appointments, growth, test results, documents, visit summary, milestones |
| Settings | /settings | Household settings, feature toggles, users, children, sessions, recently deleted |

A child picker sits in the header and appears only when there's more than one child. The selected child is kept in the URL.

## Frontend: quick-log sheets

Each quick-log opens as a bottom sheet over Home and closes back to it.

- **Feed:** Breast or Bottle at the top. Breast shows Left and Right buttons, with the suggested side highlighted; tapping one starts the timer, with "started 5 / 10 / 15 min ago" chips. Bottle shows amount presets from the last five bottles, a breast milk or formula toggle, a "when" field and an optional "left over" amount. A "Log a past feed" link opens start and end times for a breast feed.
- **Sleep:** no sheet. One tap starts or stops the timer, and the toast then offers "started earlier?" or "woke earlier?" chips. "Add past sleep" sits in the sleep banner's menu and on the timeline.
- **Diaper:** three big buttons, Wet, Dirty, and Both, that save on tap. An "add details" link opens colour swatches, consistency, note and a "when" field.
- **Pump:** start and stop timer, or "Log a past pump". On stop, enter left and right amounts, or switch to a single total.
- **Meds (v2):** the household's medicines as big buttons, each showing when the next dose is allowed. A tap logs the default dose.

After each save, a toast confirms it with an Undo button for 5 seconds. Undo of a create deletes the record; anything older is restored from Settings → Recently deleted.

If a start returns `timer_already_running`, the sheet closes and the running timer opens instead (see "Home screen").

## Frontend: health screens

- **Medications and temperature:** each medicine with its last dose and when the next is allowed; a temperature list and chart.
- **Visit summary:** the last 24, 48 or 72 hours on one printable page, to bring to an appointment.
- **Appointments:** a list of visits, newest first. A visit page shows its notes, measurements, test results, and documents, with Add buttons that prefill the appointment and set the source to doctor.
- **Growth:** one chart each for weight, length, and head, over the WHO percentile bands (3rd, 15th, 50th, 85th, 97th). Doctor values are solid points, home values hollow. For a baby born early, the x axis is corrected age, and the chart says so.
- **Tests:** a list by test type. Number tests open a chart with the normal range shaded when the type has one (bilirubin shows age in hours instead); pass or fail tests show a dated list.
- **Test entry:** the form is built from the test type's readings, so new test types need no frontend code.
- **Documents:** upload from the camera or files, or paste a link.

## Frontend: trends screen

A range picker (7 days, 30 days, all time) above stacked charts: sleep per day split into nap and night, longest sleep stretch, feed times across the day, time between feeds, daily intake split into breast milk and formula, and diapers per day. All data comes from the stats endpoints.

## Frontend: data flow

- Every request goes through the generated client, with cookies sent automatically.
- One `EventSource` on `/api/v1/events` is opened after login. Each event invalidates the matching TanStack Query keys plus the status strip, so changes on one phone show up on the others right away. When the stream reconnects, or the app returns to the foreground, the client invalidates the status strip and every visible query, because events sent while it was closed are lost.
- **Offline quick-log queue.** Quick-log actions (feed, bottle, diaper, sleep, pump, dose, and timer starts and stops) get a client-generated UUID and the time of the tap, and go into an IndexedDB outbox before they're sent. If the server can't be reached they stay there, the home screen shows the connection banner with the count, and they're sent in order when it's back. The idempotent create makes retries safe. Edits, deletes and the health screens need a connection.
- Timer durations are counted on the client from the server's `started_at`, so they stay correct after the tab is closed.
- A 401 sends the user to the login screen.

## Frontend: accessibility and night use

- Dark theme by default. During the night window the app switches to a dimmer, warmer palette, and toasts and banners avoid bright white.
- Tap targets at least 48 px.
- Units shown according to the household setting.

## Modern web platform targets

The app targets only current iOS Safari, Android Chrome, and Firefox. There is no support for older browsers, so the frontend uses modern platform features directly, with no polyfills or legacy fallbacks. Implementers should follow Google Chrome's [Modern Web Guidance](https://developer.chrome.com/docs/modern-web-guidance), and coding agents can load it as a skill from the [GitHub repo](https://github.com/googlechrome/modern-web-guidance). Check each feature's support in all three target browsers before relying on it.

| Area | Goal | Guide |
| --- | --- | --- |
| Install | Installable from the home screen, standalone display, themed browser UI | [Installing web applications](https://developer.chrome.com/docs/modern-web-guidance/guides/pwa/install-web-app), [Theming browser-generated UI](https://developer.chrome.com/docs/modern-web-guidance/guides/visual-design/browser-ui-theming) |
| Dark theme | Follow the system light or dark setting, with dark as the default; native controls and scrollbars match | [Dark mode](https://developer.chrome.com/docs/modern-web-guidance/guides/visual-design/dark-mode), [Color](https://developer.chrome.com/docs/modern-web-guidance/guides/visual-design/color) |
| Bottom sheets | Quick-log sheets are native `dialog` elements that close with a tap outside or the system back gesture, and lock the page behind them | [Dialog](https://developer.chrome.com/docs/modern-web-guidance/guides/ui-components/dialog), [Light-dismiss a dialog](https://developer.chrome.com/docs/modern-web-guidance/guides/ui-behaviors/light-dismiss-a-dialog), [Platform controls dismiss dialog](https://developer.chrome.com/docs/modern-web-guidance/guides/ui-behaviors/platform-controls-dismiss-dialog), [Prevent page scroll under modal](https://developer.chrome.com/docs/modern-web-guidance/guides/ui-behaviors/prevent-page-scroll-under-modal-dialog) |
| Undo toast | Saved-entry toasts sit in the top layer above sheets and are announced to screen readers | [Toast notifications](https://developer.chrome.com/docs/modern-web-guidance/guides/ui-components/persistent-toast-notifications), [Persistent top layer UI](https://developer.chrome.com/docs/modern-web-guidance/guides/ui-behaviors/persistent-top-layer-ui) |
| Timeline edits | Swipe an entry to reveal Edit and Delete | [Swipe to reveal](https://developer.chrome.com/docs/modern-web-guidance/guides/ui-behaviors/swipe-to-reveal) |
| Transitions | Smooth tab and sheet changes, and list items that animate when added or removed; respect reduced motion | [Same document transitions](https://developer.chrome.com/docs/modern-web-guidance/guides/ui-behaviors/same-document-transitions), [Group element transitions](https://developer.chrome.com/docs/modern-web-guidance/guides/ui-behaviors/group-element-transitions), [Motion](https://developer.chrome.com/docs/modern-web-guidance/guides/ui-behaviors/motion) |
| Layout | Works one-handed on phones and well on tablets; components adapt to their container size | [Adapt to the form factor](https://developer.chrome.com/docs/modern-web-guidance/guides/user-experience/form-factor-adaptation), [Size aware styling](https://developer.chrome.com/docs/modern-web-guidance/guides/css/size-aware-styling) |
| Text size | Follows the phone's text size setting | [Respect OS text scale](https://developer.chrome.com/docs/modern-web-guidance/guides/accessibility/respect-os-text-scale), [Typography](https://developer.chrome.com/docs/modern-web-guidance/guides/visual-design/typography) |
| Times and durations | Use the Temporal API for time zones, durations, and "time since" display, matching the server's day buckets | [Event differentials with Temporal](https://developer.chrome.com/docs/modern-web-guidance/guides/js/calculate-event-differentials) |
| Forms | Validate after the user interacts, announce errors accessibly | [Validate input after interaction](https://developer.chrome.com/docs/modern-web-guidance/guides/forms/validate-input-after-interaction), [Accessible error announcement](https://developer.chrome.com/docs/modern-web-guidance/guides/accessibility/accessible-error-announcement) |
| Sign-in | Login form works with password manager autofill; passkeys as an optional sign-in method | [Sign-in form best practice](https://developer.chrome.com/docs/modern-web-guidance/guides/forms/autofill-sign-in-form), [Passkeys](https://developer.chrome.com/docs/modern-web-guidance/guides/security/passkeys) |
| Security | Strict Content Security Policy with Trusted Types; no third-party scripts or fonts | [Web security](https://developer.chrome.com/docs/modern-web-guidance/guides/security/security), [Trusted Types](https://developer.chrome.com/docs/modern-web-guidance/guides/security/trusted-types) |
| Responsiveness | Every tap responds instantly; charts render without blocking input | [Identify causes of poor INP](https://developer.chrome.com/docs/modern-web-guidance/guides/performance/identify-inp-causes), [Break up long tasks](https://developer.chrome.com/docs/modern-web-guidance/guides/performance/break-up-long-tasks) |
| Accessibility | Semantic HTML, focus management, keyboard support | [Accessibility coding guidelines](https://developer.chrome.com/docs/modern-web-guidance/guides/accessibility/accessibility) |

## Authentication methods

Password login is always available. Passkeys and OpenID Connect are optional and turned on in settings or the environment. All three end in the same cookie session.

| Method | Status | Notes |
| --- | --- | --- |
| Username and password | Required | Argon2 hashes. Login form supports password manager autofill. Rate limiting on failed attempts (see "Security requirements"). |
| Passkeys (v3) | Optional | Users register passkeys after signing in, from Settings. Needs the app on a real host name over HTTPS; the relying party ID is the host in `APP_ORIGIN`. |
| OpenID Connect (v2) | Optional | Sign in through a self-hosted identity provider. Authorization code flow with PKCE. |

OpenID Connect requirements:

- Configured with `OIDC_ISSUER_URL`, `OIDC_CLIENT_ID`, `OIDC_CLIENT_SECRET`, and `OIDC_REDIRECT_URL`. When `OIDC_ISSUER_URL` is unset, the option is hidden.
- The login screen shows a "Sign in with …" button, labelled by `OIDC_DISPLAY_NAME`.
- An OIDC identity is linked to a user in one of two ways: the signed-in user links it from Settings, or, at the first OIDC sign-in, `preferred_username` matches a username, or `email` matches a user's email and the provider marks it `email_verified`. `OIDC_AUTO_CREATE_USERS` (default false) controls whether unknown identities get a new account.
- The OIDC `state`, `nonce` and PKCE verifier are kept in a short-lived signed cookie with SameSite=Lax, so it comes back on the provider's redirect.
- An optional `OIDC_ADMIN_GROUP` claim value grants admin.
- `OIDC_DISABLE_PASSWORD` can hide password login once OIDC is working, but the first admin can always use a password as a recovery path.

Added endpoints: `GET /auth/oidc/start`, `GET /auth/oidc/callback`, `POST /auth/passkeys/register/start`, `POST /auth/passkeys/register/finish`, `POST /auth/passkeys/login/start`, `POST /auth/passkeys/login/finish`, `GET /auth/passkeys`, `DELETE /auth/passkeys/{id}`.

Added tables: `user_identities (user_id, issuer, subject, email, linked_at)` with a unique `(issuer, subject)`, and `passkeys (id, user_id, credential_id, public_key, sign_count, name, created_at, last_used_at)`.

### Login options under consideration

These will be researched separately. The app only depends on standard OpenID Connect, so the spec doesn't pick one.

- **Identity providers:** Authelia (lightweight, configured in YAML), Authentik (full web admin UI, heavier), Pocket ID (lightweight, passkey-only), Keycloak (powerful, likely overkill).
- **Trusted proxy headers:** a reverse proxy signs users in and passes the username in a header. Not in scope for now.
- **Email magic links:** a one-time sign-in link sent through the home mail server. Not in scope for now.

## Threat model

The main asset is the child's health record: measurements, test results, appointment notes, and uploaded medical documents. Losing it, leaking it, or having it silently changed are all serious.

| Threat | Example | Main mitigations |
| --- | --- | --- |
| Someone else on the network or VPN | A guest device or a compromised home lab service | VPN or internal access only, TLS, network isolation, required login on every endpoint |
| Stolen device or login | A lost phone with an active session | Rate limiting, session list with log out everywhere, session rotation |
| Malicious file | A crafted PDF or image upload | Content type checks, size limits, isolated storage, download-only serving |
| Cross-site attacks | A malicious page making requests with the user's cookie | SameSite cookies, Origin checks, strict CSP, Trusted Types |
| Compromised dependency or image | A poisoned npm or crates package | Audits, pinned versions, automated updates, minimal container |
| Stolen backups or disks | A backup copied off a NAS | Encrypted backups, host disk encryption |
| Accidental or malicious data loss | A deleted record or a bad edit | Soft deletes with restore, record history, tested restores |

## Security requirements

**Network**

- The app is never exposed directly to the internet; access is over the VPN or internal network only.
- TLS is terminated at a reverse proxy inside the lab, with HSTS.
- Postgres sits on an internal Compose network with no published port.
- The app runs on its own VLAN or firewall zone where practical.

**Authentication and sessions**

- Failed logins are rate-limited per IP, and per account with a growing delay (1 s, 2 s, 4 s, up to 5 minutes) rather than a lockout, so a parent who mistypes at 3 a.m. isn't locked out and nobody can lock them out on purpose. Every failure goes to the audit log.
- Session tokens are random, at least 256 bits, and stored hashed. A new session ID is issued at every login. Sessions expire after `SESSION_DAYS` without use.
- Settings shows each user's active sessions, with Log out and Log out everywhere.
- Changing a password ends all other sessions.
- Every state-changing request checks the `Origin` header, in addition to SameSite cookies.
- OpenID Connect validates `state`, `nonce`, issuer, audience, and PKCE.

**Uploads and links**

- File type is detected from content; only PDF, JPEG, PNG, and HEIC are accepted, up to `MAX_UPLOAD_MB`.
- Files are stored under random names outside the web root, never under the uploaded filename.
- Images are decoded and re-encoded to JPEG on upload, which removes location and camera metadata and anything that isn't image data. They're served inline. PDFs are served with `Content-Disposition: attachment`. Every file is served with `X-Content-Type-Options: nosniff` and `Content-Security-Policy: sandbox`.
- Linked documents allow only `http` and `https` URLs, open with `rel="noopener noreferrer"`, and are never fetched by the server.

**Authorization and audit**

- Every request checks the session and, for admin actions, the admin flag. No endpoint is public except login.
- An `audit_log` table records logins, failed logins, user and settings changes, restores and exports, with user, time, and IP. `record_history` keeps the before and after of every edit and delete of a care or health record (see "Schema: audit").

**Data**

- The app connects with a least-privilege Postgres role (`DATABASE_URL`) that can't change the schema or update and delete audit rows. Migrations run at startup through a separate connection as the schema owner (`MIGRATION_DATABASE_URL`).
- Backups are encrypted, and a restore is tested.
- Host disk encryption is recommended.
- Logs never contain passwords, tokens, or health details.

**Frontend**

- Strict Content Security Policy with Trusted Types, no inline scripts, and no third-party scripts, fonts, or analytics. Inline `style` attributes are allowed (`style-src 'self' 'unsafe-inline'`) because the chart and component libraries set them; scripts stay strict.
- Security headers: `Referrer-Policy: no-referrer`, `Permissions-Policy` allowing only the camera for uploads, and `frame-ancestors 'none'`.

**Supply chain and containers**

- `cargo audit` and `npm audit` run in CI and block known critical issues.
- Base images and dependencies are pinned and kept current with automated updates such as Renovate.
- The container runs as a non-root user with a read-only root filesystem, all capabilities dropped, and `no-new-privileges`. Only the uploads volume and a tmpfs at `/tmp` are writable.

## Revision history

**2026-11-23**, after a design review:

- **Contradictions fixed.** The test results API matches the readings schema. Bottle feeds can't look like a running timer. Migrations use their own database role. Users have an email for OIDC linking. The session cookie is SameSite=Lax so the OIDC redirect works. Sheets and toasts are native `dialog` and popover, not shadcn's. Temperature, export, restore, the health check and un-marking a milestone now exist where the doc referred to them. Edits are kept in `record_history`.
- **The 3 a.m. flows.** Start and end times on every timer, "a few minutes ago" quick picks, forgotten-timer prompts, joining a timer another caregiver started, past entries for every type, a breastfeeding pause, start-to-start feed intervals, a rule for sleeps across midnight, the offline quick-log queue, refetch on reconnect, quick-log buttons in thumb reach, growing login delays instead of lockout, sliding sessions, edit conflicts and idempotent creates.
- **Medical details.** Medications and temperature, birth time and gestational age with corrected age, bilirubin shown by age in hours with no normal band, units per quantity, amount drunk versus prepared, stool colour swatches with a warning, pump totals, and pumping and the stash at household level.
- **Release scope** (v1, v2, v3).

The original is saved next to this file as `Baby Tracker — UX Design Doc.orig-2026-11-23.md`.
