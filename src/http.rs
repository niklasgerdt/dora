use std::net::SocketAddr;

use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::IntoResponse,
    routing::{delete, get, patch, post},
    Json, Router,
};
use serde::Deserialize;
use serde_json::{json, Value as JsonValue};
use tower_http::services::{ServeDir, ServeFile};

use crate::Db;

#[derive(Clone)]
pub struct AppState {
    pub db: Db,
}

fn validate_ident(part: &str) -> bool {
    // Allow simple SQL identifiers: letters, digits, underscore, starting with letter or underscore
    let bytes = part.as_bytes();
    if bytes.is_empty() {
        return false;
    }
    let first = bytes[0];
    if !(first == b'_' || (first as char).is_ascii_alphabetic()) {
        return false;
    }
    bytes.iter().all(|b| *b == b'_' || (*b as char).is_ascii_alphanumeric())
}

fn join_table(schema: &str, table: &str) -> Result<String, (StatusCode, &'static str)> {
    if !validate_ident(schema) || !validate_ident(table) {
        return Err((StatusCode::BAD_REQUEST, "invalid schema or table name"));
    }
    Ok(format!("{}.{}", schema, table))
}

pub fn router(state: AppState) -> Router {
    let static_ui = ServeDir::new("web/dist").not_found_service(ServeFile::new("web/dist/index.html"));

    Router::new()
        .route("/healthz", get(healthz))
        // Metadata for discoverability
        .route("/api/_meta/:schema/tables", get(list_tables))
        .route(
            "/api/_meta/:schema/:table/columns",
            get(list_columns),
        )
        .route("/api/:schema/:table", post(create))
        .route("/api/:schema/:table/:id", get(read))
        .route("/api/:schema/:table/:id", patch(update))
        .route("/api/:schema/:table/:id", delete(delete_row))
        // Static UI built by Trunk (Rust WASM)
        .nest_service("/ui", static_ui)
        .with_state(state)
}

async fn healthz(State(state): State<AppState>) -> impl IntoResponse {
    match state.db.ping().await {
        Ok(_) => (StatusCode::OK, "ok").into_response(),
        Err(_) => (StatusCode::SERVICE_UNAVAILABLE, "db unavailable").into_response(),
    }
}

#[derive(Deserialize)]
struct RowIdPath {
    schema: String,
    table: String,
    id: i64,
}

#[derive(Deserialize)]
struct TablePath {
    schema: String,
    table: String,
}

async fn create(
    State(state): State<AppState>,
    Path(TablePath { schema, table }): Path<TablePath>,
    Json(body): Json<JsonValue>,
) -> impl IntoResponse {
    let table_fq = match join_table(&schema, &table) {
        Ok(t) => t,
        Err(e) => return e.into_response(),
    };
    match state.db.create_row(&table_fq, &body).await {
        Ok(id) => (StatusCode::CREATED, Json(json!({"id": id})) ).into_response(),
        Err(err) => {
            // Simplify: treat constraint errors as 400, others 500
            let msg = err.to_string();
            if msg.contains("violates") || msg.contains("invalid input") {
                (StatusCode::BAD_REQUEST, msg).into_response()
            } else {
                (StatusCode::INTERNAL_SERVER_ERROR, msg).into_response()
            }
        }
    }
}

async fn read(
    State(state): State<AppState>,
    Path(RowIdPath { schema, table, id }): Path<RowIdPath>,
) -> impl IntoResponse {
    let table_fq = match join_table(&schema, &table) {
        Ok(t) => t,
        Err(e) => return e.into_response(),
    };
    match state.db.read_row(&table_fq, id).await {
        Ok(Some(obj)) => (StatusCode::OK, Json(obj)).into_response(),
        Ok(None) => StatusCode::NOT_FOUND.into_response(),
        Err(err) => (StatusCode::INTERNAL_SERVER_ERROR, err.to_string()).into_response(),
    }
}

async fn update(
    State(state): State<AppState>,
    Path(RowIdPath { schema, table, id }): Path<RowIdPath>,
    Json(body): Json<JsonValue>,
) -> impl IntoResponse {
    let table_fq = match join_table(&schema, &table) {
        Ok(t) => t,
        Err(e) => return e.into_response(),
    };
    match state.db.update_row(&table_fq, id, &body).await {
        Ok(Some(_)) => StatusCode::NO_CONTENT.into_response(),
        Ok(None) => StatusCode::NOT_FOUND.into_response(),
        Err(err) => {
            let msg = err.to_string();
            if msg.contains("violates") || msg.contains("invalid input") {
                (StatusCode::BAD_REQUEST, msg).into_response()
            } else {
                (StatusCode::INTERNAL_SERVER_ERROR, msg).into_response()
            }
        }
    }
}

async fn delete_row(
    State(state): State<AppState>,
    Path(RowIdPath { schema, table, id }): Path<RowIdPath>,
) -> impl IntoResponse {
    let table_fq = match join_table(&schema, &table) {
        Ok(t) => t,
        Err(e) => return e.into_response(),
    };
    match state.db.delete_row(&table_fq, id).await {
        Ok(true) => StatusCode::NO_CONTENT.into_response(),
        Ok(false) => StatusCode::NOT_FOUND.into_response(),
        Err(err) => (StatusCode::INTERNAL_SERVER_ERROR, err.to_string()).into_response(),
    }
}

// -------- Metadata handlers --------

#[derive(Deserialize)]
struct SchemaPath {
    schema: String,
}

async fn list_tables(
    State(state): State<AppState>,
    Path(SchemaPath { schema }): Path<SchemaPath>,
) -> impl IntoResponse {
    if !validate_ident(&schema) {
        return (StatusCode::BAD_REQUEST, "invalid schema or table name").into_response();
    }
    match state.db.list_tables(&schema).await {
        Ok(items) => (StatusCode::OK, Json(items)).into_response(),
        Err(err) => (StatusCode::INTERNAL_SERVER_ERROR, err.to_string()).into_response(),
    }
}

async fn list_columns(
    State(state): State<AppState>,
    Path(TablePath { schema, table }): Path<TablePath>,
) -> impl IntoResponse {
    if !validate_ident(&schema) || !validate_ident(&table) {
        return (StatusCode::BAD_REQUEST, "invalid schema or table name").into_response();
    }
    match state.db.list_columns(&schema, &table).await {
        Ok(items) => (StatusCode::OK, Json(items)).into_response(),
        Err(err) => (StatusCode::INTERNAL_SERVER_ERROR, err.to_string()).into_response(),
    }
}

pub async fn serve(db: Db) -> anyhow::Result<()> {
    let state = AppState { db };
    let router = router(state);

    // Bind address
    let port: u16 = std::env::var("PORT")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(8080);
    let addr = SocketAddr::from(([0, 0, 0, 0], port));

    tracing::info!("listening on {}", addr);
    axum::serve(
        tokio::net::TcpListener::bind(addr).await?,
        router.into_make_service(),
    )
    .with_graceful_shutdown(shutdown_signal())
    .await?;
    Ok(())
}

async fn shutdown_signal() {
    let _ = tokio::signal::ctrl_c().await;
    tracing::info!("shutdown signal received");
}
