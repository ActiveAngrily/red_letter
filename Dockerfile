FROM rust:1.93-bookworm AS toolchain
WORKDIR /build

FROM toolchain AS resolve
COPY backend/Cargo.toml ./
RUN mkdir src && touch src/main.rs && cargo generate-lockfile

FROM scratch AS lockfile
COPY --from=resolve /build/Cargo.lock /Cargo.lock

FROM toolchain AS build
COPY backend/Cargo.toml backend/Cargo.lock ./
COPY backend/src ./src
COPY backend/prompts ./prompts
COPY backend/contracts ./contracts
COPY backend/config/feeds ./config/feeds
COPY backend/migrations ./migrations
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/build/target \
    cargo build --locked --release && cp target/release/red-letter /red-letter

FROM node:22-bookworm-slim AS web
WORKDIR /web
COPY frontend/package*.json ./
RUN npm ci
COPY frontend/ ./
RUN npm run build

FROM pgvector/pgvector:pg17
COPY backend/embeddings/ /opt/red-letter/embeddings/
RUN apt-get update && apt-get install -y --no-install-recommends python3 python3-venv libgomp1 passwd util-linux && \
    python3 -m venv /opt/red-letter/embeddings/venv && \
    /opt/red-letter/embeddings/venv/bin/pip install --no-cache-dir -r /opt/red-letter/embeddings/requirements.txt && \
    /opt/red-letter/embeddings/venv/bin/python /opt/red-letter/embeddings/prepare.py && \
    echo '["Two central banks hold interest rates","Tennis final ends in victory"]' | \
      /opt/red-letter/embeddings/venv/bin/python /opt/red-letter/embeddings/worker.py > /dev/null && \
    rm -rf /var/lib/apt/lists/*
COPY --from=web /usr/local/bin/node /usr/local/bin/node
COPY --from=web /web/.next/standalone /web
COPY --from=web /web/.next/static /web/.next/static
COPY --from=web /web/public /web/public
COPY --from=build /red-letter /usr/local/bin/red-letter
COPY --from=toolchain /etc/ssl/certs/ca-certificates.crt /etc/ssl/certs/
RUN mkdir -p /var/lib/red-letter/media /web/.next/cache && chown 65534:65534 /var/lib/red-letter/media /web/.next/cache
RUN groupadd --system redletter-model && groupadd --system redletter-media && \
    for user in reader publisher worker scheduler admin web; do \
      useradd --system --user-group --no-create-home --shell /usr/sbin/nologin "redletter-$user"; \
    done && \
    usermod -a -G redletter-model,redletter-media redletter-worker && \
    usermod -a -G redletter-model redletter-admin && \
    usermod -a -G redletter-media redletter-publisher && \
    chgrp redletter-media /var/lib/red-letter/media && chmod 2775 /var/lib/red-letter/media
COPY backend/container/service-env.sh /usr/local/lib/red-letter/service-env.sh
COPY backend/container/service.sh /usr/local/bin/red-letter-service
COPY backend/container/admin-entry.sh /usr/local/bin/red-letter-admin-entry
COPY backend/container/pg_hba.conf /usr/local/lib/red-letter/pg_hba.conf
RUN chmod 0755 /usr/local/bin/red-letter-service && chmod 0700 /usr/local/bin/red-letter-admin-entry
COPY backend/entrypoint.sh /entrypoint.sh
ENTRYPOINT ["bash","/entrypoint.sh"]
