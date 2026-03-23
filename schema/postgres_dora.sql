-- DORA reference schema for PostgreSQL 13+
--
-- This schema supports computing the four DORA metrics:
-- 1) Deployment Frequency
-- 2) Lead Time for Changes
-- 3) Change Failure Rate
-- 4) Mean Time To Restore (MTTR)
--
-- Conventions
-- - All timestamps are timestamptz (store in UTC)
-- - Bigint surrogate keys for simplicity; external IDs can be stored alongside
-- - Nullable FKs where data may not be available
-- - Comments added to important entities

create schema if not exists dora;
set search_path = dora, public;

-- =========================
-- Enums
-- =========================
do $$ begin
  create type environment_type as enum ('production','staging','qa','dev','sandbox','other');
exception when duplicate_object then null; end $$;

do $$ begin
  create type deployment_status as enum ('succeeded','failed','cancelled','in_progress');
exception when duplicate_object then null; end $$;

do $$ begin
  create type incident_severity as enum ('sev0','sev1','sev2','sev3','sev4');
exception when duplicate_object then null; end $$;

do $$ begin
  create type incident_status as enum ('open','acknowledged','mitigated','resolved','cancelled');
exception when duplicate_object then null; end $$;

do $$ begin
  create type pr_state as enum ('open','merged','closed');
exception when duplicate_object then null; end $$;

do $$ begin
  create type pipeline_status as enum ('queued','running','passed','failed','cancelled');
exception when duplicate_object then null; end $$;

-- =========================
-- Organizations, teams, users
-- =========================
create table if not exists organizations (
  id            bigserial primary key,
  name          text not null unique,
  external_id   text,
  created_at    timestamptz not null default now()
);

create table if not exists teams (
  id            bigserial primary key,
  organization_id bigint references organizations(id) on delete cascade,
  name          text not null,
  unique (organization_id, name)
);

create table if not exists users (
  id            bigserial primary key,
  organization_id bigint references organizations(id) on delete cascade,
  username      text not null,
  display_name  text,
  email         text,
  unique (organization_id, username)
);

create table if not exists team_members (
  team_id       bigint not null references teams(id) on delete cascade,
  user_id       bigint not null references users(id) on delete cascade,
  role          text,
  primary key (team_id, user_id)
);

-- =========================
-- Services, repositories, environments
-- =========================
create table if not exists services (
  id            bigserial primary key,
  organization_id bigint references organizations(id) on delete cascade,
  name          text not null,
  description   text,
  owning_team_id bigint references teams(id),
  unique (organization_id, name)
);

create table if not exists repositories (
  id            bigserial primary key,
  organization_id bigint references organizations(id) on delete cascade,
  provider      text,          -- e.g., github, gitlab, azure_devops
  name          text not null, -- short name
  full_name     text,          -- org/name
  default_branch text,
  external_id   text,
  url           text,
  unique (organization_id, provider, full_name)
);

create table if not exists service_repositories (
  service_id    bigint not null references services(id) on delete cascade,
  repository_id bigint not null references repositories(id) on delete cascade,
  primary key (service_id, repository_id)
);

create table if not exists environments (
  id            bigserial primary key,
  organization_id bigint references organizations(id) on delete cascade,
  name          text not null,      -- e.g., production, staging-eu
  type          environment_type not null default 'other',
  unique (organization_id, name)
);

create table if not exists service_environments (
  service_id    bigint not null references services(id) on delete cascade,
  environment_id bigint not null references environments(id) on delete cascade,
  is_active     boolean not null default true,
  primary key (service_id, environment_id)
);

-- =========================
-- Source control: commits and PRs
-- =========================
create table if not exists commits (
  id            bigserial primary key,
  repository_id bigint not null references repositories(id) on delete cascade,
  sha           text not null,
  author_user_id bigint references users(id),
  author_name   text,
  author_email  text,
  committed_at  timestamptz not null,
  message       text,
  unique (repository_id, sha)
);

create table if not exists pull_requests (
  id            bigserial primary key,
  repository_id bigint not null references repositories(id) on delete cascade,
  number        bigint,
  title         text,
  state         pr_state not null,
  author_user_id bigint references users(id),
  created_at    timestamptz not null,
  merged_at     timestamptz,
  closed_at     timestamptz,
  unique (repository_id, number)
);

create table if not exists pr_commits (
  pull_request_id bigint not null references pull_requests(id) on delete cascade,
  commit_id     bigint not null references commits(id) on delete cascade,
  primary key (pull_request_id, commit_id)
);

-- =========================
-- CI/CD: pipelines, builds, artifacts
-- =========================
create table if not exists pipelines (
  id            bigserial primary key,
  service_id    bigint references services(id) on delete set null,
  repository_id bigint references repositories(id) on delete set null,
  external_id   text,
  name          text,
  url           text
);

create table if not exists pipeline_runs (
  id            bigserial primary key,
  pipeline_id   bigint not null references pipelines(id) on delete cascade,
  status        pipeline_status not null,
  triggered_by_user_id bigint references users(id),
  started_at    timestamptz not null,
  finished_at   timestamptz,
  commit_id     bigint references commits(id),
  url           text
);

create table if not exists artifacts (
  id            bigserial primary key,
  pipeline_run_id bigint references pipeline_runs(id) on delete set null,
  repository_id bigint references repositories(id) on delete set null,
  commit_id     bigint references commits(id) on delete set null,
  service_id    bigint references services(id) on delete set null,
  type          text,        -- e.g., docker-image, jar, helm-chart
  uri           text,        -- e.g., registry URL
  created_at    timestamptz not null default now()
);

-- =========================
-- Releases and Deployments
-- =========================
create table if not exists releases (
  id            bigserial primary key,
  service_id    bigint not null references services(id) on delete cascade,
  version       text not null,
  description   text,
  created_at    timestamptz not null default now(),
  unique (service_id, version)
);

create table if not exists deployments (
  id            bigserial primary key,
  service_id    bigint not null references services(id) on delete cascade,
  environment_id bigint not null references environments(id) on delete cascade,
  artifact_id   bigint references artifacts(id) on delete set null,
  release_id    bigint references releases(id) on delete set null,
  pipeline_run_id bigint references pipeline_runs(id) on delete set null,
  triggered_by_user_id bigint references users(id),
  status        deployment_status not null,
  started_at    timestamptz not null,
  completed_at  timestamptz,
  description   text
);

comment on table deployments is 'Each row represents a deployment attempt to an environment for a service.';

create index if not exists idx_deployments_service_env_time on deployments(service_id, environment_id, started_at);
create index if not exists idx_deployments_completed on deployments(completed_at) where completed_at is not null;

-- Associate commits that are included in a deployment (e.g., via build provenance)
create table if not exists deployment_commits (
  deployment_id bigint not null references deployments(id) on delete cascade,
  commit_id     bigint not null references commits(id) on delete cascade,
  primary key (deployment_id, commit_id)
);

create index if not exists idx_deployment_commits_commit on deployment_commits(commit_id);

-- =========================
-- Incidents and on-call
-- =========================
create table if not exists incidents (
  id            bigserial primary key,
  service_id    bigint references services(id) on delete set null,
  environment_id bigint references environments(id) on delete set null,
  deployment_id bigint references deployments(id) on delete set null,
  severity      incident_severity not null,
  status        incident_status not null,
  detected_at   timestamptz not null,
  created_at    timestamptz not null default now(),
  acknowledged_at timestamptz,
  mitigated_at  timestamptz,
  resolved_at   timestamptz,
  summary       text,
  root_cause    text
);

create index if not exists idx_incidents_service_env_time on incidents(service_id, environment_id, detected_at);

create table if not exists oncall_rotations (
  id            bigserial primary key,
  team_id       bigint references teams(id) on delete cascade,
  name          text not null
);

create table if not exists oncall_shifts (
  id            bigserial primary key,
  rotation_id   bigint not null references oncall_rotations(id) on delete cascade,
  user_id       bigint references users(id) on delete set null,
  starts_at     timestamptz not null,
  ends_at       timestamptz not null
);

-- =========================
-- Settings
-- =========================
create table if not exists settings (
  key   text primary key,
  value text not null
);

insert into settings(key, value)
  values ('failure_window_hours','24')
  on conflict (key) do nothing;

-- =========================
-- Helper views for metrics
-- =========================

-- Resolve production environment IDs
create or replace view v_production_environments as
select e.*
from environments e
where e.type = 'production';

-- Successful deployments (completed and succeeded)
create or replace view v_successful_deployments as
select d.*
from deployments d
where d.status = 'succeeded'
  and d.completed_at is not null;

-- Map commits to first time they reach production for a service
create or replace view v_commit_first_prod_deploy as
with prod as (
  select id as env_id from v_production_environments
)
select
  c.id as commit_id,
  s.id as service_id,
  min(d.completed_at) as first_prod_deployed_at
from deployment_commits dc
join deployments d on d.id = dc.deployment_id
join services s on s.id = d.service_id
join prod p on p.env_id = d.environment_id
join v_successful_deployments sd on sd.id = d.id
join commits c on c.id = dc.commit_id
group by c.id, s.id;

-- Lead time in hours from commit to first production deployment
create or replace view v_commit_lead_time_hours as
select
  c.id as commit_id,
  c.repository_id,
  c.committed_at,
  v.service_id,
  v.first_prod_deployed_at,
  extract(epoch from (v.first_prod_deployed_at - c.committed_at))/3600.0 as lead_time_hours
from v_commit_first_prod_deploy v
join commits c on c.id = v.commit_id
where v.first_prod_deployed_at is not null;

-- =========================
-- DORA Metric Views
-- =========================

-- 1) Deployment Frequency (daily) per service and environment
create or replace view v_deployment_frequency_daily as
select
  d.completed_at::date as day,
  s.id as service_id,
  s.name as service_name,
  e.id as environment_id,
  e.name as environment,
  count(*) as deployments_succeeded
from v_successful_deployments d
join services s on s.id = d.service_id
join environments e on e.id = d.environment_id
group by 1,2,3,4,5;

-- 2) Lead Time for Changes: daily percentiles based on first prod deploy date
create or replace view v_lead_time_for_changes_days as
select
  v.first_prod_deployed_at::date as day,
  s.id as service_id,
  s.name as service_name,
  percentile_cont(0.50) within group (order by lead_time_hours) as p50_hours,
  percentile_cont(0.85) within group (order by lead_time_hours) as p85_hours,
  percentile_cont(0.95) within group (order by lead_time_hours) as p95_hours,
  avg(lead_time_hours) as avg_hours,
  count(*) as commits_count
from v_commit_lead_time_hours v
join services s on s.id = v.service_id
group by 1,2,3;

-- 3) Change Failure Rate (daily, production)
-- A deployment is considered failed if:
--  - its status = failed; OR
--  - a production incident is detected within N hours after deployment started
create or replace view v_change_failure_rate_daily as
with cfg as (
  select coalesce((select value::int from settings where key='failure_window_hours'), 24) as hours
), prod as (
  select id as env_id from v_production_environments
), base as (
  select d.id, d.service_id, d.started_at, d.completed_at, d.status
  from deployments d
  join prod p on p.env_id = d.environment_id
)
select
  b.completed_at::date as day,
  s.id as service_id,
  s.name as service_name,
  count(*) filter (where b.status = 'succeeded') as total_deployments,
  count(*) filter (
    where (
      b.status = 'failed'
      or exists (
        select 1 from incidents i, cfg
        where i.deployment_id = b.id
           or (
             i.service_id = b.service_id
             and i.environment_id in (select env_id from prod)
             and i.detected_at >= b.started_at
             and i.detected_at <= b.started_at + make_interval(hours => cfg.hours)
           )
      )
    )
  ) as failed_deployments,
  case when count(*) filter (where b.status = 'succeeded') = 0 then null
       else (count(*) filter (
              where (
                b.status = 'failed'
                or exists (
                  select 1 from incidents i, cfg
                  where i.deployment_id = b.id
                     or (
                       i.service_id = b.service_id
                       and i.environment_id in (select env_id from prod)
                       and i.detected_at >= b.started_at
                       and i.detected_at <= b.started_at + make_interval(hours => cfg.hours)
                     )
                )
              )
            )::decimal
            / nullif(count(*) filter (where b.status = 'succeeded'),0)::decimal)
  end as change_failure_rate
from base b
join services s on s.id = b.service_id
where b.completed_at is not null
group by 1,2,3;

-- 4) MTTR (daily) based on resolved incidents in production
create or replace view v_mttr_daily as
with prod as (
  select id as env_id from v_production_environments
)
select
  i.resolved_at::date as day,
  s.id as service_id,
  s.name as service_name,
  avg(extract(epoch from (i.resolved_at - i.detected_at))/3600.0) as mttr_hours,
  count(*) as incidents_resolved
from incidents i
join services s on s.id = i.service_id
where i.resolved_at is not null
  and i.environment_id in (select env_id from prod)
group by 1,2,3;

-- =========================
-- Generic CRUD helper functions (for tables with bigint primary key named 'id')
-- =========================

-- Create: inserts a row into the given table using keys present in p_data (jsonb).
-- Only provided keys are inserted so that column defaults are preserved.
-- Returns the generated id.
create or replace function create_row(p_table regclass, p_data jsonb)
returns bigint
language plpgsql
as $$
declare
  cols text[];
  cols_csv text;
  sql text;
  new_id bigint;
begin
  -- Collect valid column names that are present in p_data (exclude primary key 'id')
  select coalesce(array_agg(quote_ident(a.attname) order by a.attnum), '{}')
    into cols
  from pg_attribute a
  where a.attrelid = p_table
    and a.attnum > 0 and not a.attisdropped
    and a.attname <> 'id'
    and (p_data ? a.attname);

  if array_length(cols, 1) is null then
    -- No columns provided; insert default row
    sql := format('insert into %s default values returning id', p_table);
    execute sql into new_id;
    return new_id;
  end if;

  cols_csv := array_to_string(cols, ',');

  sql := format(
    'insert into %s (%s) \n'
    || 'select %s from jsonb_populate_record(NULL::%s, $1) returning id',
    p_table, cols_csv, cols_csv, p_table
  );

  execute sql using p_data into new_id;
  return new_id;
end;
$$;

-- Read: returns a JSONB object for the row with the given id
create or replace function read_row(p_table regclass, p_id bigint)
returns jsonb
language plpgsql
as $$
declare
  sql text;
  obj jsonb;
begin
  sql := format('select to_jsonb(t) from %s t where t.id = $1', p_table);
  execute sql using p_id into obj;
  return obj;
end;
$$;

-- Update: applies partial update using keys present in p_data (jsonb), preserving other columns
-- Returns the id if a row was updated, otherwise null
create or replace function update_row(p_table regclass, p_id bigint, p_data jsonb)
returns bigint
language plpgsql
as $$
declare
  cols text[];
  cols_csv text;
  set_cols_csv text;
  sql text;
  upd_id bigint;
begin
  -- Determine which columns to update (intersection of table columns and p_data keys)
  select coalesce(array_agg(quote_ident(a.attname) order by a.attnum), '{}')
    into cols
  from pg_attribute a
  where a.attrelid = p_table
    and a.attnum > 0 and not a.attisdropped
    and a.attname <> 'id'
    and (p_data ? a.attname);

  if array_length(cols, 1) is null then
    -- Nothing to update
    return null;
  end if;

  cols_csv := array_to_string(cols, ',');

  sql := format(
    'update %s t \n'
    || 'set (%s) = (select %s from jsonb_populate_record(NULL::%s, $1)) \n'
    || 'where t.id = $2 \n'
    || 'returning t.id',
    p_table, cols_csv, cols_csv, p_table
  );

  execute sql using p_data, p_id into upd_id;
  return upd_id;
end;
$$;

-- Delete: deletes a row by id, returns true if a row was deleted
create or replace function delete_row(p_table regclass, p_id bigint)
returns boolean
language plpgsql
as $$
declare
  sql text;
  cnt bigint;
begin
  sql := format('delete from %s where id = $1', p_table);
  execute sql using p_id;
  GET DIAGNOSTICS cnt = ROW_COUNT;
  return cnt > 0;
end;
$$;

-- =========================
-- Indexes to support joins and time filtering
-- =========================
create index if not exists idx_commits_repo_time on commits(repository_id, committed_at);
create index if not exists idx_pr_repo_state on pull_requests(repository_id, state);
create index if not exists idx_pipeline_runs_pipeline_time on pipeline_runs(pipeline_id, started_at);
create index if not exists idx_incidents_time on incidents(detected_at);

-- =========================
-- Comments for documentation
-- =========================
comment on table commits is 'Git commits with author and commit time (used as start of lead time).';
comment on table deployment_commits is 'Mapping of which commits are included in a deployment; used to derive first production deploy per commit.';
comment on table incidents is 'Production incidents used for CFR and MTTR; link to deployment if attributed.';
comment on view v_deployment_frequency_daily is 'Daily count of successful deployments by service and environment.';
comment on view v_lead_time_for_changes_days is 'Daily lead time percentiles in hours from commit to first production deployment.';
comment on view v_change_failure_rate_daily is 'Daily change failure rate in production per service.';
comment on view v_mttr_daily is 'Daily mean time to restore (hours) for resolved production incidents per service.';
