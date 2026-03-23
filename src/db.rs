use anyhow::{anyhow, Result};
use serde::Serialize;
use serde_json::Value as JsonValue;
use sqlx::{postgres::PgPoolOptions, Pool, Postgres, Row};

/// Lightweight DB facade that exposes CRUD helpers backed by the SQL functions
/// defined in schema/postgres_dora.sql (create_row/read_row/update_row/delete_row).
///
/// Safety: Table name is passed to Postgres as text and resolved via to_regclass
/// on the server side to avoid SQL injection into object identifiers.
pub struct Db {
    pool: Pool<Postgres>,
}

impl Clone for Db {
    fn clone(&self) -> Self {
        Self {
            pool: self.pool.clone(),
        }
    }
}

impl Db {
    /// Connect using a DATABASE_URL string.
    pub async fn connect(database_url: &str) -> Result<Self> {
        let pool = PgPoolOptions::new()
            .max_connections(5)
            .connect(database_url)
            .await?;
        Ok(Self { pool })
    }

    /// Load DATABASE_URL from env (supports .env via dotenvy) and connect.
    pub async fn from_env() -> Result<Self> {
        // Load .env if present; ignore if missing
        let _ = dotenvy::dotenv();
        let url = std::env::var("DATABASE_URL")
            .map_err(|_| anyhow!("DATABASE_URL not set in environment"))?;
        Self::connect(&url).await
    }

    /// Simple connectivity check
    pub async fn ping(&self) -> Result<()> {
        sqlx::query_scalar::<_, i64>("select 1 as one")
            .fetch_one(&self.pool)
            .await
            .map(|_| ())
            .map_err(Into::into)
    }

    /// Create: calls create_row(p_table regclass, p_data jsonb) -> bigint
    pub async fn create_row(&self, table: &str, data: &JsonValue) -> Result<i64> {
        // Resolve table name safely through to_regclass
        let rec = sqlx::query(
            r#"
            select create_row(to_regclass($1), $2::jsonb) as id
            "#,
        )
        .bind(table)
        .bind(data)
        .fetch_one(&self.pool)
        .await?;
        let id: i64 = rec.try_get("id")?;
        Ok(id)
    }

    /// Read: calls read_row(p_table regclass, p_id bigint) -> jsonb (nullable)
    pub async fn read_row(&self, table: &str, id: i64) -> Result<Option<JsonValue>> {
        let rec = sqlx::query(
            r#"
            select read_row(to_regclass($1), $2)::jsonb as obj
            "#,
        )
        .bind(table)
        .bind(id)
        .fetch_one(&self.pool)
        .await?;

        let obj: Option<JsonValue> = rec.try_get("obj").ok();
        Ok(obj)
    }

    /// Update: calls update_row(p_table regclass, p_id bigint, p_data jsonb) -> bigint (nullable)
    pub async fn update_row(&self, table: &str, id: i64, data: &JsonValue) -> Result<Option<i64>> {
        let rec = sqlx::query(
            r#"
            select update_row(to_regclass($1), $2, $3::jsonb) as id
            "#,
        )
        .bind(table)
        .bind(id)
        .bind(data)
        .fetch_one(&self.pool)
        .await?;

        let updated: Option<i64> = rec.try_get("id").ok();
        Ok(updated)
    }

    /// Delete: calls delete_row(p_table regclass, p_id bigint) -> boolean
    pub async fn delete_row(&self, table: &str, id: i64) -> Result<bool> {
        let rec = sqlx::query(
            r#"
            select delete_row(to_regclass($1), $2) as ok
            "#,
        )
        .bind(table)
        .bind(id)
        .fetch_one(&self.pool)
        .await?;
        let ok: bool = rec.try_get("ok")?;
        Ok(ok)
    }
}

// ---------- Introspection helpers for UI discoverability ----------

#[derive(Debug, Serialize)]
pub struct TableMeta {
    pub table: String,
}

#[derive(Debug, Serialize)]
pub struct ColumnMeta {
    pub name: String,
    pub data_type: String,
    pub nullable: bool,
    pub has_default: bool,
}

impl Db {
    /// List CRUD-eligible tables in a schema (tables whose primary key is a bigint column named 'id').
    pub async fn list_tables(&self, schema: &str) -> Result<Vec<TableMeta>> {
        let rows = sqlx::query(
            r#"
            select c.relname as table_name
            from pg_class c
            join pg_namespace n on n.oid = c.relnamespace
            join pg_index i on i.indrelid = c.oid and i.indisprimary
            join pg_attribute a on a.attrelid = c.oid and a.attnum = any(i.indkey)
            where n.nspname = $1
              and c.relkind = 'r'
              and a.attname = 'id'
              and a.atttypid = 'int8'::regtype -- bigint
            order by c.relname
            "#,
        )
        .bind(schema)
        .fetch_all(&self.pool)
        .await?;

        let mut out = Vec::with_capacity(rows.len());
        for r in rows {
            let t: String = r.try_get("table_name")?;
            out.push(TableMeta { table: t });
        }
        Ok(out)
    }

    /// List columns of a given table (name, data_type, nullable, has_default)
    pub async fn list_columns(&self, schema: &str, table: &str) -> Result<Vec<ColumnMeta>> {
        let rows = sqlx::query(
            r#"
            select
              c.column_name,
              case when c.data_type = 'USER-DEFINED' then c.udt_name else c.data_type end as data_type,
              (c.is_nullable = 'YES') as nullable,
              (c.column_default is not null) as has_default
            from information_schema.columns c
            where c.table_schema = $1 and c.table_name = $2
            order by c.ordinal_position
            "#,
        )
        .bind(schema)
        .bind(table)
        .fetch_all(&self.pool)
        .await?;

        let mut out = Vec::with_capacity(rows.len());
        for r in rows {
            out.push(ColumnMeta {
                name: r.try_get("column_name")?,
                data_type: r.try_get("data_type")?,
                nullable: r.try_get("nullable")?,
                has_default: r.try_get("has_default")?,
            });
        }
        Ok(out)
    }
}
