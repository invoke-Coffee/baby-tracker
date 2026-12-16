//! Export everything recorded for a child: JSON, or CSV files in a zip. The
//! CSV is written by Postgres (`COPY ... CSV HEADER`), times in the household's
//! zone as `YYYY-MM-DD HH:MM ±HH:MM`.

use axum::{
    Extension,
    body::Body,
    extract::{Path, Query, State},
    http::{HeaderValue, header},
    response::Response,
};
use futures_util::TryStreamExt;
use serde::Deserialize;
use uuid::Uuid;

use super::children::get_child;
use crate::{
    AppState,
    auth::CurrentUser,
    db,
    domain::zip,
    error::{AppError, ErrorBody},
    extract::ClientIp,
};

#[derive(Deserialize, Clone, Copy, PartialEq, Eq, utoipa::ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    Json,
    Csv,
}

#[derive(Deserialize, utoipa::IntoParams)]
pub struct ExportQuery {
    #[param(inline)]
    pub format: Format,
}

/// A column: its header, its SQL, and whether it's a time.
type Col = (&'static str, &'static str, bool);

/// One exported table: a file name, its rows' FROM and WHERE (with `$CHILD`), the order, and its columns.
struct Table {
    name: &'static str,
    from: &'static str,
    order: &'static str,
    cols: &'static [Col],
}

const T: bool = true;
const F: bool = false;

const TABLES: &[Table] = &[
    Table {
        name: "diapers",
        from: "diapers d WHERE d.child_id = $CHILD AND d.deleted_at IS NULL",
        order: "d.at",
        cols: &[("time", "d.at", T), ("kind", "d.kind::text", F), ("color", "d.color", F), ("consistency", "d.consistency", F), ("note", "d.note", F)],
    },
    Table {
        name: "feeds",
        from: "feeds f WHERE f.child_id = $CHILD AND f.deleted_at IS NULL AND f.ended_at IS NOT NULL",
        order: "f.started_at",
        cols: &[
            ("start", "f.started_at", T),
            ("end", "f.ended_at", T),
            ("kind", "f.kind::text", F),
            ("breast_minutes", "CASE WHEN f.kind = 'breast' THEN (SELECT round(sum(extract(epoch FROM (s->>'ended_at')::timestamptz - (s->>'started_at')::timestamptz)) / 60)::int FROM jsonb_array_elements(f.segments) s) END", F),
            ("sides", "CASE WHEN f.kind = 'breast' THEN (SELECT string_agg(s->>'side', ' ' ORDER BY (s->>'started_at')::timestamptz) FROM jsonb_array_elements(f.segments) s) END", F),
            ("prepared_ml", "f.amount_ml", F),
            ("breast_milk_ml", "f.breast_milk_ml", F),
            ("formula_ml", "f.formula_ml", F),
            ("leftover_ml", "f.leftover_ml", F),
            ("drunk_ml", "f.amount_ml - coalesce(f.leftover_ml, 0)", F),
            ("milk", "f.milk_type::text", F),
            ("note", "f.note", F),
        ],
    },
    Table {
        name: "sleeps",
        from: "sleeps s WHERE s.child_id = $CHILD AND s.deleted_at IS NULL AND s.ended_at IS NOT NULL",
        order: "s.started_at",
        cols: &[
            ("start", "s.started_at", T),
            ("end", "s.ended_at", T),
            ("minutes", "round(extract(epoch FROM s.ended_at - s.started_at) / 60)::int", F),
            ("kind", "s.kind::text", F),
            ("note", "s.note", F),
        ],
    },
    Table {
        name: "pumps",
        from: "pumps p JOIN users u ON u.id = p.pumped_by WHERE p.deleted_at IS NULL AND p.ended_at IS NOT NULL",
        order: "p.started_at",
        cols: &[
            ("start", "p.started_at", T),
            ("end", "p.ended_at", T),
            ("left_ml", "p.left_ml", F),
            ("right_ml", "p.right_ml", F),
            ("total_ml", "coalesce(p.total_ml, p.left_ml + p.right_ml, p.left_ml, p.right_ml)", F),
            ("pumped_by", "u.display_name", F),
            ("note", "p.note", F),
        ],
    },
    Table {
        name: "milk_stash_adjustments",
        from: "milk_stash_adjustments a WHERE a.deleted_at IS NULL",
        order: "a.at",
        cols: &[("time", "a.at", T), ("change_ml", "a.delta_ml", F), ("reason", "a.reason", F)],
    },
    Table {
        name: "medications",
        from: "medications m WHERE m.child_id = $CHILD",
        order: "m.created_at",
        cols: &[
            ("name", "m.name", F),
            ("dose", "m.dose::float8", F),
            ("unit", "m.dose_unit", F),
            ("min_gap_minutes", "m.min_gap_minutes", F),
            ("max_per_day", "m.max_per_day", F),
            ("daily", "m.daily", F),
            ("archived", "m.archived_at", T),
        ],
    },
    Table {
        name: "doses",
        from: "medication_doses x JOIN medications m ON m.id = x.medication_id WHERE x.child_id = $CHILD AND x.deleted_at IS NULL",
        order: "x.given_at",
        cols: &[("time", "x.given_at", T), ("medication", "m.name", F), ("dose", "x.dose::float8", F), ("unit", "m.dose_unit", F), ("note", "x.note", F)],
    },
    Table {
        name: "temperatures",
        from: "temperatures x WHERE x.child_id = $CHILD AND x.deleted_at IS NULL",
        order: "x.taken_at",
        cols: &[
            ("time", "x.taken_at", T),
            ("celsius", "round(x.temp_cc / 100.0, 2)::float8", F),
            ("fahrenheit", "round(x.temp_cc / 100.0 * 9 / 5 + 32, 1)::float8", F),
            ("method", "x.method::text", F),
            ("note", "x.note", F),
        ],
    },
    Table {
        name: "baths",
        from: "baths x WHERE x.child_id = $CHILD AND x.deleted_at IS NULL",
        order: "x.bathed_at",
        cols: &[("time", "x.bathed_at", T), ("note", "x.note", F)],
    },
    Table {
        name: "measurements",
        from: "measurements x WHERE x.child_id = $CHILD AND x.deleted_at IS NULL",
        order: "x.measured_at",
        cols: &[
            ("time", "x.measured_at", T),
            ("type", "x.type::text", F),
            ("value", "x.value", F),
            ("unit", "CASE WHEN x.type = 'weight_g' THEN 'g' ELSE 'mm' END", F),
            ("source", "x.source::text", F),
            ("note", "x.note", F),
        ],
    },
    Table {
        name: "appointments",
        from: "appointments x WHERE x.child_id = $CHILD AND x.deleted_at IS NULL",
        order: "x.visited_at",
        cols: &[("time", "x.visited_at", T), ("provider", "x.provider", F), ("reason", "x.reason", F), ("notes", "x.notes", F)],
    },
    Table {
        name: "test_results",
        from: "test_results x JOIN test_types t ON t.id = x.test_type_id JOIN test_result_values v ON v.test_result_id = x.id
               JOIN test_type_readings r ON r.id = v.reading_id JOIN children c ON c.id = x.child_id
               WHERE x.child_id = $CHILD AND x.deleted_at IS NULL",
        order: "x.taken_at, x.id, r.sort_order",
        cols: &[
            ("time", "x.taken_at", T),
            ("age_hours", "floor(extract(epoch FROM x.taken_at - c.born_at) / 3600)::int", F),
            ("test", "t.name", F),
            ("reading", "r.label", F),
            ("value", "coalesce(v.numeric_value::text, CASE v.passed WHEN true THEN 'pass' WHEN false THEN 'not passed' END)", F),
            ("unit", "r.unit", F),
            ("normal_low", "r.normal_low::float8", F),
            ("normal_high", "r.normal_high::float8", F),
            ("method", "x.method", F),
            ("note", "x.note", F),
        ],
    },
    Table {
        name: "documents",
        from: "documents x WHERE x.child_id = $CHILD AND x.deleted_at IS NULL",
        order: "x.dated_at",
        cols: &[("date", "x.dated_at", T), ("title", "x.title", F), ("kind", "x.kind::text", F), ("link", "x.url", F), ("size_bytes", "x.size_bytes", F), ("note", "x.note", F)],
    },
    Table {
        name: "milestones",
        from: "child_milestones cm JOIN milestones m ON m.id = cm.milestone_id WHERE cm.child_id = $CHILD",
        order: "cm.achieved_on, m.typical_age_months, m.sort",
        cols: &[("date", "cm.achieved_on::text", F), ("checklist_months", "m.typical_age_months", F), ("category", "m.category::text", F), ("milestone", "m.description", F), ("note", "cm.note", F)],
    },
];

/// The household zone, safe to put in SQL (it came from a valid IANA name).
fn zone(name: &str) -> &str {
    if jiff::tz::TimeZone::get(name).is_ok()
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"/_+-".contains(&b))
    {
        name
    } else {
        "UTC"
    }
}

fn select(t: &Table, child: Uuid, csv: bool) -> String {
    let cols: Vec<String> = t
        .cols
        .iter()
        .map(|(h, sql, time)| match (time, csv) {
            // In the session's zone (the household's), with its offset, so
            // the hour repeated when the clocks go back isn't ambiguous.
            (true, true) => format!("to_char({sql}, 'YYYY-MM-DD HH24:MI TZH:TZM') AS \"{h}\""),
            // Text a spreadsheet would run as a formula gets a leading quote.
            (false, true) => format!("csv_safe(({sql})::text) AS \"{h}\""),
            _ => format!("{sql} AS \"{h}\""),
        })
        .collect();
    // The child id is a parsed Uuid: only hex digits and dashes.
    let from = t.from.replace("$CHILD", &format!("'{child}'::uuid"));
    format!(
        "SELECT {} FROM {from} ORDER BY {}",
        cols.join(", "),
        t.order
    )
}

fn file_name(child: &str, date: jiff::civil::Date, ext: &str) -> String {
    let safe: String = child
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(40)
        .collect();
    format!(
        "baby-tracker-{}-{date}.{ext}",
        if safe.is_empty() { "child" } else { &safe }
    )
}

/// Everything recorded for the child (deleted records left out), plus the
/// household's pumps and stash adjustments. CSV comes as a zip, one file per table.
/// Each export is written to the audit log.
#[utoipa::path(operation_id = "export_child", get, path = "/api/v1/children/{id}/export", params(("id" = Uuid, Path), ExportQuery), security(("session" = [])),
    responses((status = 200, description = "The export as a download", content(
        (serde_json::Value = "application/json"), (Vec<u8> = "application/zip"))), (status = 404, body = ErrorBody)))]
pub async fn export(
    State(state): State<AppState>,
    Extension(me): Extension<CurrentUser>,
    ClientIp(ip): ClientIp,
    Path(id): Path<Uuid>,
    Query(q): Query<ExportQuery>,
) -> Result<Response, AppError> {
    let child = get_child(&state, id).await?;
    let settings = db::settings::get(&state.pool).await?;
    let tz = settings.tz();
    let now = jiff::Timestamp::now().to_zoned_datetime(tz.clone());
    // One snapshot for every table.
    let mut tx = state.pool.begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
        .execute(&mut *tx)
        .await?;
    let (bytes, ctype, ext) = match q.format {
        Format::Json => {
            let mut out = String::from("{");
            let meta: String = sqlx::query_scalar(
                "SELECT json_build_object('exported_at', now(), 'time_zone', $2::text, 'app_version', $3::text,
                   'child', (SELECT json_build_object('name', name, 'born_at', born_at, 'sex', sex, 'gestational_age_days', gestational_age_days)
                             FROM children WHERE id = $1))::text",
            )
            .bind(child.id)
            .bind(&settings.time_zone)
            .bind(env!("CARGO_PKG_VERSION"))
            .fetch_one(&mut *tx)
            .await?;
            out.push_str(&format!("\"about\":{meta}"));
            for t in TABLES {
                let rows: String = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
                    "SELECT coalesce(json_agg(r), '[]')::text FROM ({}) r",
                    select(t, child.id, false)
                )))
                .fetch_one(&mut *tx)
                .await?;
                out.push_str(&format!(",\"{}\":{rows}", t.name));
            }
            out.push('}');
            (out.into_bytes(), "application/json", "json")
        }
        Format::Csv => {
            let tzname = zone(&settings.time_zone);
            // Safe to splice: zone() passes only valid IANA names.
            sqlx::query(sqlx::AssertSqlSafe(format!(
                "SET LOCAL TimeZone = '{tzname}'"
            )))
            .execute(&mut *tx)
            .await?;
            let mut files = Vec::new();
            for t in TABLES {
                let sql = format!(
                    "COPY ({}) TO STDOUT (FORMAT csv, HEADER)",
                    select(t, child.id, true)
                );
                // A byte-order mark, so Excel reads the file as UTF-8.
                let mut csv = vec![0xEF, 0xBB, 0xBF];
                let mut stream = tx.copy_out_raw(&sql).await?;
                while let Some(chunk) = stream.try_next().await? {
                    csv.extend_from_slice(&chunk);
                }
                drop(stream);
                files.push((format!("{}.csv", t.name), csv));
            }
            let readme = format!(
                "Baby tracker export for {} on {}.\r\nTimes are local ({}), as YYYY-MM-DD HH:MM with the UTC offset. Deleted records are left out.\r\nUploaded files aren't included: documents.csv lists them.\r\n",
                child.name,
                now.strftime("%Y-%m-%d %H:%M"),
                settings.time_zone
            );
            files.insert(0, ("README.txt".into(), readme.into_bytes()));
            (zip::zip(&files, now.datetime()), "application/zip", "zip")
        }
    };
    tx.commit().await?;
    db::audit::log(
        &state.pool,
        Some(me.user.id),
        Some(ip),
        "export",
        serde_json::json!({ "child_id": child.id, "format": ext, "bytes": bytes.len() }),
    )
    .await?;
    let mut r = Response::new(Body::from(bytes));
    let h = r.headers_mut();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_static(ctype));
    h.insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_str(&format!(
            "attachment; filename=\"{}\"",
            file_name(&child.name, now.date(), ext)
        ))
        .map_err(|e| AppError::Internal(e.to_string()))?,
    );
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    Ok(r)
}
