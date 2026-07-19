FROM rust:1-bookworm AS builder
WORKDIR /app
RUN apt-get update && apt-get install -y pkg-config libssl-dev && rm -rf /var/lib/apt/lists/*
COPY Cargo.toml Cargo.lock ./
COPY src ./src
# Cache-friendly dummy build if lock drifts; real sources already copied.
RUN cargo build --release

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y ca-certificates curl && rm -rf /var/lib/apt/lists/*
WORKDIR /app
COPY --from=builder /app/target/release/nudge-agent /usr/local/bin/nudge-agent
COPY static ./static
ENV NUDGE_STATIC_DIR=/app/static
ENV NUDGE_DB_PATH=/data/nudge.db
ENV NUDGE_BIND=0.0.0.0:8080
EXPOSE 8080
VOLUME ["/data"]
CMD ["nudge-agent"]
