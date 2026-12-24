-- Runs once, on first init of an empty data volume (docker-entrypoint-initdb.d).
-- One database per data-owning service so each owns its schema and migrations, as in RDS on AWS.
-- Used by user-service.
CREATE DATABASE taskflow_users;
-- Used by task-service.
CREATE DATABASE taskflow_tasks;
