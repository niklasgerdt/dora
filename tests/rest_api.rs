use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::Result;
use reqwest::StatusCode;
use serde_json::json;

use DORA::{db::Db, http};

struct TestServer {
    pub base_url: String,
    handle: tokio::task::JoinHandle<()>,
}

impl TestServer {
    async fn start(db: Db) -> Result<Self> {
        let state = http::AppState { db };
        let app = http::router(state);

        let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).await?;
        let addr = listener.local_addr()?;
        let base_url = format!("http://{}", addr);

        let handle = tokio::spawn(async move {
            // If the server errors, just let the task end; tests will fail on request side.
            let _ = axum::serve(listener, app).await;
        });

        Ok(Self { base_url, handle })
    }
}

impl Drop for TestServer {
    fn drop(&mut self) {
        self.handle.abort();
    }
}

async fn db_or_skip() -> Option<Db> {
    // Load .env if present
    let _ = dotenvy::dotenv();
    match Db::from_env().await {
        Ok(db) => Some(db),
        Err(e) => {
            eprintln!(
                "SKIP REST tests: DATABASE_URL not set or cannot connect: {}",
                e
            );
            None
        }
    }
}

#[tokio::test]
async fn healthz_ok() -> Result<()> {
    let Some(db) = db_or_skip().await else { return Ok(()); };
    let server = TestServer::start(db).await?;
    let url = format!("{}/healthz", server.base_url);
    let resp = reqwest::get(url).await?;
    assert_eq!(resp.status(), StatusCode::OK);
    let body = resp.text().await?;
    assert_eq!(body, "ok");
    Ok(())
}

#[tokio::test]
async fn metadata_endpoints() -> Result<()> {
    let Some(db) = db_or_skip().await else { return Ok(()); };
    let server = TestServer::start(db).await?;

    // List tables in dora schema
    let url_tables = format!("{}/api/_meta/dora/tables", server.base_url);
    let tables: serde_json::Value = reqwest::get(url_tables).await?.json().await?;
    assert!(tables.is_array());
    // Should contain organizations
    let has_org = tables
        .as_array()
        .unwrap()
        .iter()
        .any(|t| t.get("table").and_then(|v| v.as_str()) == Some("organizations"));
    assert!(has_org, "expected organizations table in dora schema");

    // List columns of organizations
    let url_cols = format!(
        "{}/api/_meta/dora/organizations/columns",
        server.base_url
    );
    let cols: serde_json::Value = reqwest::get(url_cols).await?.json().await?;
    assert!(cols.is_array());
    let names: Vec<_> = cols
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|c| c.get("name").and_then(|v| v.as_str()))
        .collect();
    assert!(names.contains(&"id"));
    assert!(names.contains(&"name"));
    Ok(())
}

#[tokio::test]
async fn crud_roundtrip_organizations() -> Result<()> {
    let Some(db) = db_or_skip().await else { return Ok(()); };
    let server = TestServer::start(db).await?;
    let client = reqwest::Client::new();

    // Unique org name to avoid unique constraint conflicts
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis();
    let org_name = format!("Acme-{}", nonce);

    // Create
    let create_url = format!("{}/api/dora/organizations", server.base_url);
    let resp = client
        .post(&create_url)
        .json(&json!({"name": org_name}))
        .send()
        .await?;
    assert_eq!(resp.status(), StatusCode::CREATED);
    let body: serde_json::Value = resp.json().await?;
    let id = body
        .get("id")
        .and_then(|v| v.as_i64())
        .expect("id present in create response");

    // Read
    let read_url = format!("{}/api/dora/organizations/{}", server.base_url, id);
    let resp = client.get(&read_url).send().await?;
    assert_eq!(resp.status(), StatusCode::OK);
    let obj: serde_json::Value = resp.json().await?;
    assert_eq!(obj.get("id").and_then(|v| v.as_i64()), Some(id));

    // Update
    let upd_url = read_url.clone();
    let resp = client
        .patch(&upd_url)
        .json(&json!({"external_id": "ext-xyz"}))
        .send()
        .await?;
    assert_eq!(resp.status(), StatusCode::NO_CONTENT);

    // Read again, optional check (may include external_id if returned by read_row)
    let resp = client.get(&read_url).send().await?;
    assert_eq!(resp.status(), StatusCode::OK);
    let obj2: serde_json::Value = resp.json().await?;
    assert_eq!(obj2.get("id").and_then(|v| v.as_i64()), Some(id));

    // Delete
    let resp = client.delete(&read_url).send().await?;
    assert_eq!(resp.status(), StatusCode::NO_CONTENT);

    // Read after delete -> 404
    let resp = client.get(&read_url).send().await?;
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);

    Ok(())
}
