-- Runs as the schema owner (MIGRATION_DATABASE_URL). Creates no tables yet; it
-- gives the app role (created by deploy/initdb) row access to everything the
-- owner creates from here on, and nothing else: no CREATE, no DDL.
REVOKE ALL ON SCHEMA public FROM PUBLIC;
GRANT USAGE ON SCHEMA public TO baby_app;
ALTER DEFAULT PRIVILEGES IN SCHEMA public
    GRANT SELECT, INSERT, UPDATE, DELETE ON TABLES TO baby_app;
ALTER DEFAULT PRIVILEGES IN SCHEMA public
    GRANT USAGE, SELECT ON SEQUENCES TO baby_app;
