DORA metrics API and UI

Quickstart: run the app locally

Prereqs
- Docker (for local PostgreSQL)
- Rust toolchain (cargo)
- Optional for the Web UI: Trunk and wasm32 target
  - cargo install trunk
  - rustup target add wasm32-unknown-unknown

1) Start PostgreSQL via Docker
- docker compose up -d

Connection (defaults from docker-compose.yml)
- DATABASE_URL=postgres://dora:dora@localhost:5432/dora

2) Export DATABASE_URL for the backend
- export DATABASE_URL=postgres://dora:dora@localhost:5432/dora

3) (Optional) Build the Web UI (Rust WASM)
- cd web
- trunk build --dist ../web/dist
- cd ..

4) Run the backend (Axum server)
- Easiest: bash scripts/start.sh --build-ui
- Or manually: cargo run
- The server listens on http://localhost:8080 (override with PORT env var)

5) Try it out
- Health check: curl http://localhost:8080/healthz
- Discover tables: curl http://localhost:8080/api/_meta/dora/tables | jq
- Open the UI in browser: http://localhost:8080/ui/

More details
- See schema/README.md for full database schema docs, REST API reference, Web UI notes, and Docker tips.

Startup script
- scripts/start.sh provides a one-liner to bring everything up:
  - Starts PostgreSQL via docker compose and waits for readiness
  - Sets a default DATABASE_URL if not provided
  - Optionally builds the Web UI (use --build-ui; auto-builds if web/dist is empty)
  - Launches the backend (cargo run)
- Examples:
  - bash scripts/start.sh                # start DB, auto-build UI if needed, run server
  - bash scripts/start.sh --build-ui     # force building the UI before starting
  - bash scripts/start.sh --only-db      # only start the database
  - bash scripts/start.sh --port 9090    # run server on port 9090
