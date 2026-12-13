-- Runs once on first container init. Each data-owning service gets its own
-- database so their migrations stay independent.
CREATE DATABASE taskflow_users;
CREATE DATABASE taskflow_tasks;
