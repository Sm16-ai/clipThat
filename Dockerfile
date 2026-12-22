# Stage 1: Build unified React + Tailwind frontend
FROM node:22-alpine AS web-builder
WORKDIR /web
COPY apps/web/package.json apps/web/package-lock.json ./
RUN npm ci
COPY apps/web/ ./
RUN npm run build

# Stage 2: Build Rust Axum server (server + shared only, zero Windows/Tauri deps)
FROM rust:1.86-bookworm AS server-builder
WORKDIR /build
COPY crates/shared ./crates/shared
COPY crates/server ./crates/server
RUN printf '[workspace]\nresolver = "2"\nmembers = ["crates/shared", "crates/server"]\n\n[workspace.package]\nversion = "0.1.0"\nedition = "2021"\n\n[workspace.dependencies]\nserde = { version = "1", features = ["derive"] }\nserde_json = "1"\nchrono = { version = "0.4", features = ["serde"] }\nuuid = { version = "1", features = ["v4", "serde"] }\ntokio = { version = "1", features = ["full"] }\nthiserror = "2"\ntracing = "0.1"\ntracing-subscriber = { version = "0.3", features = ["env-filter"] }\nshared = { path = "crates/shared" }\n' > Cargo.toml
RUN cargo build --release -p server

# Stage 3: Minimal runtime image
FROM debian:bookworm-slim AS runtime
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates sqlite3 \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /app
COPY --from=server-builder /build/target/release/clipthat-server /app/clipthat-server
COPY --from=web-builder /web/dist /app/web

RUN mkdir -p /data/thumbnails

ENV HOST=0.0.0.0 \
    PORT=8080 \
    DATA_DIR=/data \
    STATIC_DIR=/app/web \
    DATABASE_URL=sqlite:///data/clipthat.db?mode=rwc

VOLUME ["/data"]
EXPOSE 8080

CMD ["/app/clipthat-server"]
