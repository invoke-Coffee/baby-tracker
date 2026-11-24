//! Test types and their readings, shared across children. Seeded types come
//! from `data/tests.json`; custom ones are added in the app.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::{FromRow, PgConnection, PgExecutor, PgPool};
use uuid::Uuid;

use super::Ts;
use crate::domain::lab::{ReadingRule, ResultKind};

#[derive(Clone, Debug, Serialize, Deserialize, utoipa::ToSchema)]
pub struct Reading {
    pub id: Uuid,
    pub key: String,
    pub label: String,
    pub result_kind: ResultKind,
    pub unit: Option<String>,
    pub normal_low: Option<f64>,
    pub normal_high: Option<f64>,
    /// `{"methods": [...]}` and/or `{"max": n}` for scores.
    #[schema(value_type = Option<Object>)]
    pub options: Option<Value>,
    pub sort_order: i32,
}

impl Reading {
    pub fn rule(&self) -> ReadingRule {
        ReadingRule {
            id: self.id,
            key: self.key.clone(),
            kind: self.result_kind,
            max: self
                .options
                .as_ref()
                .and_then(|o| o.get("max"))
                .and_then(Value::as_f64),
        }
    }
    pub fn methods(&self) -> Vec<String> {
        self.options
            .as_ref()
            .and_then(|o| o.get("methods"))
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|m| m.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default()
    }
}

#[derive(Clone, Debug, Serialize, FromRow, utoipa::ToSchema)]
pub struct TestType {
    pub id: Uuid,
    pub key: String,
    pub name: String,
    pub description: Option<String>,
    pub is_seeded: bool,
    pub seed_version: Option<i32>,
    pub archived_at: Option<Ts>,
    pub updated_at: Ts,
    #[sqlx(json)]
    pub readings: Vec<Reading>,
}

impl TestType {
    pub fn rules(&self) -> Vec<ReadingRule> {
        self.readings.iter().map(Reading::rule).collect()
    }
    /// Methods any reading offers (bilirubin: TcB or TSB).
    pub fn methods(&self) -> Vec<String> {
        self.readings.iter().flat_map(Reading::methods).collect()
    }
}

const COLS: &str = "t.id, t.key, t.name, t.description, t.is_seeded, t.seed_version, t.archived_at, t.updated_at,
  (SELECT coalesce(json_agg(json_build_object('id', r.id, 'key', r.key, 'label', r.label, 'result_kind', r.result_kind,
     'unit', r.unit, 'normal_low', r.normal_low::float8, 'normal_high', r.normal_high::float8, 'options', r.options,
     'sort_order', r.sort_order) ORDER BY r.sort_order, r.key), '[]')
   FROM test_type_readings r WHERE r.test_type_id = t.id) AS readings";

pub async fn list(db: impl PgExecutor<'_>, archived: bool) -> sqlx::Result<Vec<TestType>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {COLS} FROM test_types t WHERE (t.archived_at IS NOT NULL) = $1 ORDER BY t.name"
    )))
    .bind(archived)
    .fetch_all(db)
    .await
}

pub async fn get(db: impl PgExecutor<'_>, id: Uuid) -> sqlx::Result<Option<TestType>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {COLS} FROM test_types t WHERE t.id = $1"
    )))
    .bind(id)
    .fetch_optional(db)
    .await
}

async fn lock(tx: &mut PgConnection, id: Uuid) -> sqlx::Result<Option<TestType>> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {COLS} FROM test_types t WHERE t.id = $1 FOR UPDATE"
    )))
    .bind(id)
    .fetch_optional(&mut *tx)
    .await
}

/// A reading as given to create or edit a type (or in the seed file).
#[derive(Clone, Debug, Deserialize, utoipa::ToSchema)]
pub struct ReadingIn {
    pub key: String,
    pub label: String,
    pub result_kind: ResultKind,
    pub unit: Option<String>,
    pub normal_low: Option<f64>,
    pub normal_high: Option<f64>,
    #[schema(value_type = Option<Object>)]
    pub options: Option<Value>,
}

pub fn valid_key(k: &str) -> bool {
    !k.is_empty()
        && k.len() <= 50
        && k.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

/// Insert or update readings by key, in the given order.
async fn put_readings(tx: &mut PgConnection, type_id: Uuid, rs: &[ReadingIn]) -> sqlx::Result<()> {
    for (i, r) in rs.iter().enumerate() {
        sqlx::query(
            "INSERT INTO test_type_readings (test_type_id, key, label, result_kind, unit, normal_low, normal_high, options, sort_order)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
             ON CONFLICT (test_type_id, key) DO UPDATE SET label = EXCLUDED.label, result_kind = EXCLUDED.result_kind,
               unit = EXCLUDED.unit, normal_low = EXCLUDED.normal_low, normal_high = EXCLUDED.normal_high,
               options = EXCLUDED.options, sort_order = EXCLUDED.sort_order",
        )
        .bind(type_id)
        .bind(&r.key)
        .bind(&r.label)
        .bind(r.result_kind)
        .bind(&r.unit)
        .bind(r.normal_low)
        .bind(r.normal_high)
        .bind(&r.options)
        .bind(i as i32)
        .execute(&mut *tx)
        .await?;
    }
    Ok(())
}

async fn changed(tx: &mut PgConnection, id: Uuid) -> sqlx::Result<()> {
    sqlx::query("SELECT pg_notify('changes', $1)")
        .bind(serde_json::json!({ "type": "test_type.updated", "id": id }).to_string())
        .execute(&mut *tx)
        .await?;
    Ok(())
}

pub enum Created {
    New(TestType),
    KeyTaken,
}

pub async fn create(
    tx: &mut PgConnection,
    key: &str,
    name: &str,
    description: Option<&str>,
    readings: &[ReadingIn],
) -> sqlx::Result<Created> {
    let id: Option<Uuid> = sqlx::query_scalar(
        "INSERT INTO test_types (key, name, description) VALUES ($1, $2, $3) ON CONFLICT (key) DO NOTHING RETURNING id",
    )
    .bind(key)
    .bind(name)
    .bind(description)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(id) = id else {
        return Ok(Created::KeyTaken);
    };
    put_readings(tx, id, readings).await?;
    changed(tx, id).await?;
    Ok(Created::New(
        get(&mut *tx, id).await?.expect("just inserted"),
    ))
}

pub enum Edited {
    Done(TestType),
    NotFound,
    Conflict(TestType),
    /// A reading with results can't be removed or change kind.
    InUse(String),
}

pub struct Changes<'a> {
    pub name: Option<&'a str>,
    pub description: Option<Option<&'a str>>,
    pub archived: Option<bool>,
    /// The full new list of readings, when given.
    pub readings: Option<&'a [ReadingIn]>,
}

pub async fn update(
    tx: &mut PgConnection,
    id: Uuid,
    seen: Ts,
    c: Changes<'_>,
) -> sqlx::Result<Edited> {
    let Some(before) = lock(tx, id).await? else {
        return Ok(Edited::NotFound);
    };
    if before.updated_at != seen {
        return Ok(Edited::Conflict(before));
    }
    if let Some(rs) = c.readings {
        for old in &before.readings {
            let used: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM test_result_values WHERE reading_id = $1)",
            )
            .bind(old.id)
            .fetch_one(&mut *tx)
            .await?;
            match rs.iter().find(|r| r.key == old.key) {
                None if used => {
                    return Ok(Edited::InUse(format!(
                        "{}: has results, so it can't be removed",
                        old.key
                    )));
                }
                Some(r) if used && r.result_kind != old.result_kind => {
                    return Ok(Edited::InUse(format!(
                        "{}: has results, so its kind can't change",
                        old.key
                    )));
                }
                None => {
                    sqlx::query("DELETE FROM test_type_readings WHERE id = $1")
                        .bind(old.id)
                        .execute(&mut *tx)
                        .await?;
                }
                _ => {}
            }
        }
        put_readings(tx, id, rs).await?;
    }
    sqlx::query(
        "UPDATE test_types SET name = coalesce($2, name),
           description = CASE WHEN $3 THEN $4 ELSE description END,
           archived_at = CASE WHEN $5::bool IS NULL THEN archived_at WHEN $5 THEN coalesce(archived_at, now()) ELSE NULL END,
           updated_at = now()
         WHERE id = $1",
    )
    .bind(id)
    .bind(c.name)
    .bind(c.description.is_some())
    .bind(c.description.flatten())
    .bind(c.archived)
    .execute(&mut *tx)
    .await?;
    changed(tx, id).await?;
    Ok(Edited::Done(get(&mut *tx, id).await?.expect("locked row")))
}

#[derive(Deserialize)]
struct SeedFile {
    types: Vec<SeedType>,
}

#[derive(Deserialize)]
struct SeedType {
    key: String,
    version: i32,
    name: String,
    description: Option<String>,
    readings: Vec<ReadingIn>,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct SeedReport {
    pub inserted: usize,
    pub updated: usize,
    pub kept: usize,
}

/// Upsert the seeded test types by `key`. A type the household has (whose
/// `seed_version` is at least the file's) is left alone, so local edits stay;
/// a higher version in the file replaces its name, description and readings
/// (readings with results keep their kind; the seed never removes readings).
/// A custom type that happens to use a seeded key is never touched.
pub async fn seed(
    pool: &PgPool,
    json: &str,
) -> Result<SeedReport, Box<dyn std::error::Error + Send + Sync>> {
    let file: SeedFile = serde_json::from_str(json)?;
    let mut report = SeedReport::default();
    let mut tx = pool.begin().await?;
    // One seeder at a time (two app processes starting together).
    sqlx::query("SELECT pg_advisory_xact_lock(hashtext('seed:test_types'))")
        .execute(&mut *tx)
        .await?;
    for t in &file.types {
        let row: Option<(Uuid, bool, Option<i32>)> = sqlx::query_as(
            "SELECT id, is_seeded, seed_version FROM test_types WHERE key = $1 FOR UPDATE",
        )
        .bind(&t.key)
        .fetch_optional(&mut *tx)
        .await?;
        match row {
            None => {
                let id: Uuid = sqlx::query_scalar(
                    "INSERT INTO test_types (key, name, description, is_seeded, seed_version) VALUES ($1, $2, $3, true, $4) RETURNING id",
                )
                .bind(&t.key)
                .bind(&t.name)
                .bind(&t.description)
                .bind(t.version)
                .fetch_one(&mut *tx)
                .await?;
                put_readings(&mut tx, id, &t.readings).await?;
                report.inserted += 1;
            }
            Some((id, true, v)) if v.is_none_or(|v| v < t.version) => {
                let kinds: Vec<(String, ResultKind, bool)> = sqlx::query_as(
                    "SELECT r.key, r.result_kind, EXISTS (SELECT 1 FROM test_result_values v WHERE v.reading_id = r.id)
                     FROM test_type_readings r WHERE r.test_type_id = $1",
                )
                .bind(id)
                .fetch_all(&mut *tx)
                .await?;
                let readings: Vec<ReadingIn> = t
                    .readings
                    .iter()
                    .map(|r| {
                        let mut r = r.clone();
                        if let Some((_, k, true)) = kinds.iter().find(|(key, ..)| *key == r.key) {
                            r.result_kind = *k;
                        }
                        r
                    })
                    .collect();
                put_readings(&mut tx, id, &readings).await?;
                sqlx::query("UPDATE test_types SET name = $2, description = $3, seed_version = $4, updated_at = now() WHERE id = $1")
                    .bind(id)
                    .bind(&t.name)
                    .bind(&t.description)
                    .bind(t.version)
                    .execute(&mut *tx)
                    .await?;
                report.updated += 1;
            }
            Some(_) => report.kept += 1,
        }
    }
    tx.commit().await?;
    Ok(report)
}
