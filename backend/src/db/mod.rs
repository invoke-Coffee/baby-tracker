//! Queries, one module per table, plus the shared record plumbing.

pub mod appointments;
pub mod audit;
pub mod baths;
pub mod children;
pub mod diapers;
pub mod documents;
pub mod feeds;
pub mod generic;
pub mod identities;
pub mod measurements;
pub mod medications;
pub mod milestones;
pub mod passkeys;
pub mod pumps;
pub mod records;
pub mod sessions;
pub mod settings;
pub mod sleeps;
pub mod stash;
pub mod stats;
pub mod temperatures;
pub mod test_results;
pub mod test_types;
pub mod throttle;
pub mod users;

use serde::{Deserialize, Serialize};
use sqlx::{
    Decode, Encode, Postgres, Type,
    encode::IsNull,
    error::BoxDynError,
    postgres::{PgArgumentBuffer, PgTypeInfo, PgValueRef},
};

/// A `timestamptz`: jiff in Rust, RFC 3339 in JSON. Always whole
/// microseconds, Postgres's precision, so a time read back from a column
/// equals one kept in JSON (feed segments) or in memory.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(transparent)]
pub struct Ts(pub jiff::Timestamp);

impl Ts {
    pub fn now() -> Self {
        Self::micros(jiff::Timestamp::now())
    }
    /// Truncate to whole microseconds.
    pub fn micros(t: jiff::Timestamp) -> Self {
        Ts(jiff::Timestamp::from_microsecond(t.as_microsecond()).expect("in range"))
    }
}

impl<'de> Deserialize<'de> for Ts {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        jiff::Timestamp::deserialize(d).map(Ts::micros)
    }
}

impl Type<Postgres> for Ts {
    fn type_info() -> PgTypeInfo {
        <jiff_sqlx::Timestamp as Type<Postgres>>::type_info()
    }
    fn compatible(ty: &PgTypeInfo) -> bool {
        <jiff_sqlx::Timestamp as Type<Postgres>>::compatible(ty)
    }
}

impl<'r> Decode<'r, Postgres> for Ts {
    fn decode(v: PgValueRef<'r>) -> Result<Self, BoxDynError> {
        Ok(Ts(
            <jiff_sqlx::Timestamp as Decode<Postgres>>::decode(v)?.to_jiff()
        ))
    }
}

impl Encode<'_, Postgres> for Ts {
    fn encode_by_ref(&self, buf: &mut PgArgumentBuffer) -> Result<IsNull, BoxDynError> {
        use jiff_sqlx::ToSqlx;
        <jiff_sqlx::Timestamp as Encode<Postgres>>::encode_by_ref(&self.0.to_sqlx(), buf)
    }
}

impl utoipa::PartialSchema for Ts {
    fn schema() -> utoipa::openapi::RefOr<utoipa::openapi::schema::Schema> {
        use utoipa::openapi::{KnownFormat, ObjectBuilder, SchemaFormat, schema::Type as T};
        ObjectBuilder::new()
            .schema_type(T::String)
            .format(Some(SchemaFormat::KnownFormat(KnownFormat::DateTime)))
            .into()
    }
}
impl utoipa::ToSchema for Ts {}

/// `Option<Option<T>>` from JSON: absent is `None`, `null` is `Some(None)`.
pub fn present<'de, D, T>(d: D) -> Result<Option<Option<T>>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(d).map(Some)
}
