#!/bin/sh
(
set -eu
psql --username "$POSTGRES_USER" --dbname "$POSTGRES_DB" --set=ON_ERROR_STOP=1 <<'SQL'
\getenv owner_password DB_OWNER_PASSWORD
\getenv reader_password DB_READER_PASSWORD
\getenv publisher_password DB_PUBLISHER_PASSWORD
CREATE ROLE red_letter_owner LOGIN PASSWORD :'owner_password';
CREATE ROLE red_letter_reader LOGIN PASSWORD :'reader_password';
CREATE ROLE red_letter_publisher LOGIN PASSWORD :'publisher_password';
REVOKE CREATE ON SCHEMA public FROM PUBLIC;
GRANT USAGE, CREATE ON SCHEMA public TO red_letter_owner;
GRANT USAGE ON SCHEMA public TO red_letter_reader, red_letter_publisher;
SQL

)
