//! Test results: one row per test, one value per reading.

use serde::{Deserialize, Serialize};
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use super::{
    Ts,
    generic::{self, Created, Edit, Record},
    records::Op,
};
use crate::domain::lab::ValueOut;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct ResultValue {
    pub reading_key: String,
    pub numeric_value: Option<f64>,
    pub passed: Option<bool>,
}

#[derive(Clone, Debug, Serialize, FromRow, utoipa::ToSchema)]
pub struct TestResult {
    pub id: Uuid,
    pub child_id: Uuid,
    pub test_type_id: Uuid,
    pub taken_at: Ts,
    pub method: Option<String>,
    pub appointment_id: Option<Uuid>,
    pub note: Option<String>,
    /// One per reading, in the type's order.
    #[sqlx(json)]
    pub values: Vec<ResultValue>,
    /// The child's age in whole hours when it was taken (bilirubin is read against it).
    pub age_hours: i64,
    pub created_by: Uuid,
    pub created_at: Ts,
    pub updated_at: Ts,
    pub deleted_at: Option<Ts>,
}

impl Record for TestResult {
    const TABLE: &'static str = "test_results";
    const KIND: &'static str = "test_result";
    const COLS: &'static str = "id, child_id, test_type_id, taken_at, method, appointment_id, note,
      (SELECT coalesce(json_agg(json_build_object('reading_key', r.key, 'numeric_value', v.numeric_value::float8, 'passed', v.passed)
         ORDER BY r.sort_order, r.key), '[]')
       FROM test_result_values v JOIN test_type_readings r ON r.id = v.reading_id WHERE v.test_result_id = test_results.id) AS values,
      (SELECT floor(extract(epoch FROM test_results.taken_at - c.born_at) / 3600)::int8 FROM children c WHERE c.id = test_results.child_id) AS age_hours,
      created_by, created_at, updated_at, deleted_at";
    const AT: &'static str = "taken_at";
    const CHILD: Option<&'static str> = Some("child_id");
    fn id(&self) -> Uuid {
        self.id
    }
    fn child_id(&self) -> Option<Uuid> {
        Some(self.child_id)
    }
    fn at(&self) -> Ts {
        self.taken_at
    }
    fn deleted_at(&self) -> Option<Ts> {
        self.deleted_at
    }
    fn updated_at(&self) -> Ts {
        self.updated_at
    }
}

pub struct New {
    pub id: Uuid,
    pub child_id: Uuid,
    pub test_type_id: Uuid,
    pub taken_at: Ts,
    pub method: Option<String>,
    pub appointment_id: Option<Uuid>,
    pub note: Option<String>,
    pub values: Vec<ValueOut>,
}

async fn put_values(tx: &mut PgConnection, id: Uuid, values: &[ValueOut]) -> sqlx::Result<()> {
    sqlx::query("DELETE FROM test_result_values WHERE test_result_id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    for v in values {
        sqlx::query("INSERT INTO test_result_values (test_result_id, reading_id, numeric_value, passed) VALUES ($1, $2, $3, $4)")
            .bind(id)
            .bind(v.reading_id)
            .bind(v.numeric_value)
            .bind(v.passed)
            .execute(&mut *tx)
            .await?;
    }
    Ok(())
}

pub async fn create(tx: &mut PgConnection, by: Uuid, n: New) -> sqlx::Result<Created<TestResult>> {
    let inserted = sqlx::query(
        "INSERT INTO test_results (id, child_id, test_type_id, taken_at, method, appointment_id, note, created_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8) ON CONFLICT (id) DO NOTHING",
    )
    .bind(n.id)
    .bind(n.child_id)
    .bind(n.test_type_id)
    .bind(n.taken_at)
    .bind(&n.method)
    .bind(n.appointment_id)
    .bind(&n.note)
    .bind(by)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if inserted == 0 {
        return Ok(Created::Existing(
            generic::get(&mut *tx, n.id)
                .await?
                .expect("conflicting row exists"),
        ));
    }
    put_values(tx, n.id, &n.values).await?;
    let r: TestResult = generic::get(&mut *tx, n.id).await?.expect("just inserted");
    generic::log(tx, Op::Created, by, None, &r).await?;
    Ok(Created::New(r))
}

#[derive(Default)]
pub struct Changes {
    pub taken_at: Option<Ts>,
    pub method: Option<Option<String>>,
    pub appointment_id: Option<Option<Uuid>>,
    pub note: Option<Option<String>>,
    pub values: Option<Vec<ValueOut>>,
}

pub async fn update(
    tx: &mut PgConnection,
    by: Uuid,
    id: Uuid,
    seen: Ts,
    c: Changes,
) -> sqlx::Result<Edit<TestResult>> {
    let Some(before) = generic::lock_live::<TestResult>(tx, id).await? else {
        return Ok(Edit::NotFound);
    };
    if before.updated_at != seen {
        return Ok(Edit::Conflict(before));
    }
    if let Some(v) = &c.values {
        put_values(tx, id, v).await?;
    }
    sqlx::query(
        "UPDATE test_results SET taken_at = coalesce($2, taken_at),
           method = CASE WHEN $3 THEN $4 ELSE method END,
           appointment_id = CASE WHEN $5 THEN $6 ELSE appointment_id END,
           note = CASE WHEN $7 THEN $8 ELSE note END,
           updated_at = now()
         WHERE id = $1",
    )
    .bind(id)
    .bind(c.taken_at)
    .bind(c.method.is_some())
    .bind(c.method.flatten())
    .bind(c.appointment_id.is_some())
    .bind(c.appointment_id.flatten())
    .bind(c.note.is_some())
    .bind(c.note.flatten())
    .execute(&mut *tx)
    .await?;
    let after: TestResult = generic::get(&mut *tx, id).await?.expect("locked row");
    if generic::unchanged(
        &TestResult {
            updated_at: before.updated_at,
            ..after.clone()
        },
        &before,
    ) {
        // Nothing changed after all: put the old timestamp back so a no-op doesn't bump it.
        sqlx::query("UPDATE test_results SET updated_at = $2 WHERE id = $1")
            .bind(id)
            .bind(before.updated_at)
            .execute(&mut *tx)
            .await?;
        return Ok(Edit::Done(before));
    }
    generic::log(tx, Op::Updated, by, Some(&before), &after).await?;
    Ok(Edit::Done(after))
}
