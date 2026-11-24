#!/bin/sh
# First start of the db container only (docker-entrypoint-initdb.d).
# POSTGRES_USER (baby_owner) owns the database and runs migrations.
# baby_app is the app's least-privilege role; 0001_grants.sql gives it row access.
set -eu
: "${APP_DB_PASSWORD:?APP_DB_PASSWORD must be set}"
psql -v ON_ERROR_STOP=1 -v app_pw="$APP_DB_PASSWORD" \
     --username "$POSTGRES_USER" --dbname "$POSTGRES_DB" <<'SQL'
CREATE ROLE baby_app LOGIN PASSWORD :'app_pw';
SELECT format('GRANT CONNECT ON DATABASE %I TO baby_app', current_database()) \gexec
SQL
