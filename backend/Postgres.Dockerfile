FROM postgres:17
COPY --chmod=0644 backend/init-db.sh /docker-entrypoint-initdb.d/10-red-letter.sh
