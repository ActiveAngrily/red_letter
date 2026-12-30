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
COPY backend/contracts ./contracts
COPY backend/feeds.staging.json ./feeds.staging.json
COPY backend/feeds.json ./feeds.json
COPY backend/migrations ./migrations
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/build/target \
    cargo build --locked --release && cp target/release/red-letter /red-letter

FROM build AS test
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/build/target \
    cargo test --locked --release

FROM debian:bookworm-slim
COPY --from=toolchain /etc/ssl/certs/ca-certificates.crt /etc/ssl/certs/
COPY --from=build /red-letter /usr/local/bin/red-letter
RUN mkdir -p /var/lib/red-letter/media && chown 65534:65534 /var/lib/red-letter/media
USER 65534
ENTRYPOINT ["red-letter"]
