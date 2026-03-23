DORA schema for PostgreSQL

Important scope note
- This project models the DevOps Research & Assessment ("DORA") software delivery performance metrics (Deployment Frequency, Lead Time for Changes, Change Failure Rate, MTTR).
- It does NOT implement, model, or claim compliance coverage for the EU Digital Operational Resilience Act ("EU DORA"; Regulation (EU) 2022/2554; CELEX 32022R2554). The attached CELEX_32022R2554_EN_TXT.pdf concerns that regulation, which includes requirements around ICT risk management, incident reporting to competent authorities, digital operational resilience testing, ICT third‑party risk, information sharing, governance, etc. Those topics are out of scope for this database schema.
- If you need a database design for EU DORA compliance, you will require a different and substantially broader data model (e.g., entities for risk registers, control frameworks, incident classifications and regulatory reports, criticality assessments, third‑party contracts and SLAs, testing evidence, governance roles, policies and procedures, and audit trails). This repository focuses solely on engineering delivery metrics.

Overview
- This schema models the data you need to compute the four DORA metrics end-to-end:
  1) Deployment Frequency
  2) Lead Time for Changes
  3) Change Failure Rate
  4) Mean Time To Restore (MTTR)

Database
- Target: PostgreSQL 13+ (uses generated columns, enums, filtered indexes, window functions).

Files
- postgres_dora.sql — Full DDL with enums, tables, constraints, indexes, and views for the DORA metrics.

How to apply
- psql -h <host> -U <user> -d <db> -f schema/postgres_dora.sql

Local database via Docker (recommended for development)
- This repository includes docker-compose.yml to run a local PostgreSQL preloaded with the DORA schema.

Start the database
1) docker compose up -d
2) Wait for the container to become healthy (a few seconds). You can check with:
   - docker ps
   - docker logs -f dora-postgres

Connection details
- Host: localhost
- Port: 5432
- Database: dora
- User: dora
- Password: dora
- Example DATABASE_URL:
  postgres://dora:dora@localhost:5432/dora

Stop the database
- docker compose down

Re-initialize from scratch (drops data!)
- docker compose down -v
- docker compose up -d

Notes
- The schema SQL (schema/postgres_dora.sql) is mounted into /docker-entrypoint-initdb.d and automatically applied on the FIRST initialization of the data volume.
- If you modify the schema file after the database has already been created, re-apply manually using psql or recreate the volume using the re-initialize steps above.

Rust CRUD layer
- In addition to the SQL helpers, this repo includes a small Rust wrapper around them for application use.
- The Db type (in src/db.rs) provides async methods: create_row, read_row, update_row, delete_row.

Quick start (Rust)
1) Set DATABASE_URL (e.g., export DATABASE_URL=postgres://user:pass@localhost:5432/db)
2) Ensure you've applied schema/postgres_dora.sql to your database.
3) Example usage:

   use DORA::Db;
   use serde_json::json;

   #[tokio::main]
   async fn main() -> anyhow::Result<()> {
       let db = Db::from_env().await?;

       // Create organization
       let org_id = db.create_row("dora.organizations", &json!({"name": "Acme"})).await?;

       // Read it back
       let org = db.read_row("dora.organizations", org_id).await?;
       println!("org: {:?}", org);

       // Update
       let updated = db.update_row("dora.organizations", org_id, &json!({"external_id": "ext-1"})).await?;
       assert_eq!(updated, Some(org_id));

       // Delete
       let ok = db.delete_row("dora.organizations", org_id).await?;
       assert!(ok);
       Ok(())
   }

REST layer
- A minimal HTTP REST API is provided on top of the Rust CRUD layer.
- Endpoints (prefix: /api):
  - GET /healthz — returns "ok" if DB is reachable.
  - GET /api/_meta/{schema}/tables — list CRUD-eligible tables (PK bigint id) in the schema.
  - GET /api/_meta/{schema}/{table}/columns — list columns with type, nullability, default.
  - POST /api/{schema}/{table} — create a row. Body: JSON object with columns to set. Response: {"id": <number>}.
  - GET /api/{schema}/{table}/{id} — read a row by id. 200 with JSON row or 404 if not found.
  - PATCH /api/{schema}/{table}/{id} — partial update. Body: JSON object with columns to change. 204 on success, 404 if not found.
  - DELETE /api/{schema}/{table}/{id} — delete by id. 204 on success, 404 if not found.

How to run
1) Apply schema/postgres_dora.sql to your PostgreSQL database.
2) Set environment variables:
   - DATABASE_URL=postgres://user:pass@host:port/db
   - PORT=<optional, default 8080>
3) Build and run: cargo run
4) Example curl commands:
   - Discover tables in schema dora:
     curl -s http://localhost:8080/api/_meta/dora/tables | jq
   - Discover columns of dora.organizations:
     curl -s http://localhost:8080/api/_meta/dora/organizations/columns | jq
   - Create org:
     curl -s -X POST http://localhost:8080/api/dora/organizations \
       -H 'content-type: application/json' \
       -d '{"name":"Acme"}'
   - Read back (assuming id 1):
     curl -s http://localhost:8080/api/dora/organizations/1
   - Update:
     curl -s -X PATCH http://localhost:8080/api/dora/organizations/1 \
       -H 'content-type: application/json' \
       -d '{"external_id":"ext-1"}' -i
   - Delete:
     curl -s -X DELETE http://localhost:8080/api/dora/organizations/1 -i

Notes
- Path variables {schema} and {table} must be simple SQL identifiers (letters, digits, underscore), e.g., dora and organizations.
- Errors from constraint violations return 400; other unexpected errors return 500.

Web UI (Rust WASM)
- A minimal Rust+WASM admin UI is included under the web/ directory. It allows you to:
  - Select a schema (defaults to dora)
  - Discover tables via /api/_meta/{schema}/tables
  - Inspect columns of a table
  - Perform basic CRUD: Create (POST), Read (GET by id), Update (PATCH), Delete (DELETE)

Prerequisites
- Install Trunk (Rust WASM bundler): cargo install trunk
- Add the wasm32-unknown-unknown target: rustup target add wasm32-unknown-unknown

Build the UI
1) cd web
2) trunk build --dist ../web/dist

Serve and use
- Start the backend server (from repo root):
  - Ensure DATABASE_URL is set and DB is running
  - cargo run
- Open the UI in your browser at: http://localhost:8080/ui/

Notes
- The UI is served as static files from web/dist by the backend at the /ui path.
- Same-origin calls are used (no CORS needed) as long as you access the UI from the backend host/port.
- If you prefer live reload during development, run from web/: trunk serve --open --proxy-backend http://localhost:8080 and visit http://127.0.0.1:8080 (Trunk will proxy API calls to the backend via --proxy-backend).

UI discoverability
- Use the metadata endpoints to drive dynamic forms in the UI:
  - First, GET /api/_meta/dora/tables to present a list of available entities.
  - Then, GET /api/_meta/dora/{table}/columns to build a create/update form (skip id; respect nullable/has_default).
  - For enum types, data_type will be the enum name from the database (e.g., deployment_status).

CRUD helpers
- The schema includes generic PostgreSQL functions to perform basic CRUD on any table that has a bigint primary key column named id.
- These helpers are meant to simplify ingestion or quick prototyping without creating dedicated stored procedures per table.

Available functions
- create_row(p_table regclass, p_data jsonb) -> bigint
  - Inserts a row into the specified table using only the keys provided in p_data.
  - Preserves column defaults by not touching unspecified columns.
  - Returns the generated id.

- read_row(p_table regclass, p_id bigint) -> jsonb
  - Returns the row as a JSONB object for the given primary key.

- update_row(p_table regclass, p_id bigint, p_data jsonb) -> bigint
  - Partially updates only the columns present in p_data.
  - Returns the id if a row was updated, otherwise null.

- delete_row(p_table regclass, p_id bigint) -> boolean
  - Deletes the row by id and returns true if a row was deleted.

Usage examples
- Create an organization:
  SELECT create_row('dora.organizations', '{"name":"Acme","external_id":"ext-1"}'::jsonb);

- Read a service with id 42:
  SELECT read_row('dora.services', 42);

- Update a repository name:
  SELECT update_row('dora.repositories', 7, '{"name":"new-name"}'::jsonb);

- Delete an incident:
  SELECT delete_row('dora.incidents', 10);

Notes and limitations
- These helpers assume the table has a bigint primary key column named id.
- Foreign key constraints, NOT NULL constraints, and data types are enforced by PostgreSQL; errors from violations will surface to the caller.
- For columns with enum types (e.g., deployment_status), provide valid enum literals as text in p_data.
- Timestamps should be provided as RFC3339/ISO8601 strings or values castable to timestamptz.
- If no keys are provided to create_row, a row is inserted with all-default values (useful when many defaults exist).

Key modeling notes
- Environments are explicit (e.g., production, staging). DORA metrics typically evaluate production.
- Deployments are the primary unit for Deployment Frequency, Change Failure Rate.
- Lead Time for Changes is computed from the first commit that eventually ships to the time of its first production deployment. We model a many-to-many mapping via deployment_commits.
- Incidents can optionally reference a deployment. If they do not, they can still be counted for MTTR but are not attributed to a specific deployment.
- Change Failure Rate counts a deployment as failed when either its status is failed OR a production incident is created within the failure_window_hours after the deployment started.

Views provided
- v_deployment_frequency_daily: Daily deployment counts by service and environment.
- v_lead_time_for_changes_days: Daily P50/P85/P95 lead time in hours for production.
- v_change_failure_rate_daily: Daily CFR by service for production.
- v_mttr_daily: Daily MTTR by service (based on resolved incidents tagged to production).

Time zones
- All timestamps are stored with time zone (timestamptz). Insert data in UTC to avoid ambiguity.

Example queries
- Last 30 days of production deployment frequency per service:
  SELECT * FROM v_deployment_frequency_daily WHERE environment = 'production' AND day >= now()::date - 30 ORDER BY day, service_name;

- Lead time percentiles for the last 30 days (production):
  SELECT * FROM v_lead_time_for_changes_days WHERE day >= now()::date - 30 ORDER BY day, service_name;

- Change failure rate last 30 days (production):
  SELECT * FROM v_change_failure_rate_daily WHERE day >= now()::date - 30 ORDER BY day, service_name;

- MTTR last 30 days (production):
  SELECT * FROM v_mttr_daily WHERE day >= now()::date - 30 ORDER BY day, service_name;

Data ingestion tips
- Create deployments for every delivery to an environment. Record success/failure.
- Associate commits to deployments via deployment_commits when the commit is first present in a production deployment artifact.
- Link incidents to a deployment if known; otherwise at least tag service and environment.
- If you use PRs, set merged_at and link commits to the PR via pr_commits.

Notes
- The schema intentionally avoids circular FKs and uses nullable FKs where practical for flexible ingestion.
- Add more indexes on high-volume join keys as your dataset grows.
