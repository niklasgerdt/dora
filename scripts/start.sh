#!/usr/bin/env bash
set -euo pipefail

# DORA startup script
# - Starts local PostgreSQL via docker-compose (if not already running)
# - Waits for DB health
# - Exports default DATABASE_URL if not set
# - Optionally builds the Rust WASM UI
# - Runs the backend (Axum server)

usage() {
  cat <<'EOF'
Usage: scripts/start.sh [options]

Options:
  --build-ui      Build the Rust WASM UI with Trunk before starting the server (if web/dist missing, it's built automatically)
  --no-ui         Skip UI build even if web/dist missing
  --only-db       Only start the database and wait for readiness; do not start the server
  --port PORT     Override PORT for the backend (default 8080)
  -h, --help      Show this help

Environment:
  DATABASE_URL    Postgres connection string (defaults to postgres://dora:dora@localhost:5432/dora)

Prerequisites:
  - Docker + docker compose (v2) or docker-compose (v1)
  - Rust toolchain (cargo)
  - Trunk + wasm32-unknown-unknown (only if building the UI)
EOF
}

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")"/.. && pwd)"
cd "$ROOT_DIR"

BUILD_UI="auto"   # auto | yes | no
ONLY_DB="no"
PORT_ENV="${PORT:-}"

while [[ $# -gt 0 ]]; do
  case "$1" in
    --build-ui) BUILD_UI="yes"; shift ;;
    --no-ui)    BUILD_UI="no"; shift ;;
    --only-db)  ONLY_DB="yes"; shift ;;
    --port)     PORT_ENV="$2"; shift 2 ;;
    -h|--help)  usage; exit 0 ;;
    *) echo "Unknown option: $1"; usage; exit 1 ;;
  esac
done

# Pick docker compose command
if command -v docker >/dev/null 2>&1 && docker compose version >/dev/null 2>&1; then
  COMPOSE=(docker compose)
elif command -v docker-compose >/dev/null 2>&1; then
  COMPOSE=(docker-compose)
else
  echo "Error: docker compose is required. Install Docker Desktop or docker-compose."
  exit 1
fi

echo "[1/4] Starting PostgreSQL via docker compose..."
"${COMPOSE[@]}" up -d

echo "[2/4] Waiting for database to be healthy (container: dora-postgres)..."
set +e
for i in {1..60}; do
  status=$(docker inspect -f '{{.State.Health.Status}}' dora-postgres 2>/dev/null)
  if [[ "$status" == "healthy" ]]; then
    echo "Database is healthy."
    break
  fi
  if [[ "$status" == "unhealthy" ]]; then
    echo "Database reported unhealthy status. Check 'docker logs -f dora-postgres'."
    exit 1
  fi
  printf '.'
  sleep 1
done
set -e

if [[ "$status" != "healthy" ]]; then
  echo "\nTimed out waiting for database to become healthy."
  exit 1
fi

if [[ "$ONLY_DB" == "yes" ]]; then
  echo "Database is up and healthy. Exiting due to --only-db."
  exit 0
fi

# Default DATABASE_URL if not provided
export DATABASE_URL="${DATABASE_URL:-postgres://dora:dora@localhost:5432/dora}"
echo "[3/4] Using DATABASE_URL=$DATABASE_URL"

# Decide whether to build UI
maybe_build_ui() {
  if [[ "$BUILD_UI" == "no" ]]; then
    return 0
  fi
  if [[ "$BUILD_UI" == "yes" || ! -d "web/dist" || -z "$(ls -A web/dist 2>/dev/null)" ]]; then
    if ! command -v trunk >/dev/null 2>&1; then
      echo "Trunk not found; skipping UI build. Install with: cargo install trunk"
      return 0
    fi
    echo "Building Web UI (Rust WASM) with Trunk..."
    (cd web && trunk build --dist ../web/dist)
  fi
}

maybe_build_ui

if [[ -n "$PORT_ENV" ]]; then
  export PORT="$PORT_ENV"
fi

echo "[4/4] Starting backend server (cargo run) ..."
echo "Hint: Press Ctrl+C to stop."
cargo run
