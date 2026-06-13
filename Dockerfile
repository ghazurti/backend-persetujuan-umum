FROM rust:1.78-bookworm AS builder
WORKDIR /app

RUN apt-get update && apt-get install -y --no-install-recommends \
    pkg-config \
    libssl-dev \
    default-libmysqlclient-dev \
    ca-certificates \
  && rm -rf /var/lib/apt/lists/*

COPY Cargo.toml Cargo.lock* ./
COPY src ./src

RUN cargo build --release

FROM debian:bookworm-slim
WORKDIR /app

RUN apt-get update && apt-get install -y --no-install-recommends \
    ca-certificates \
    libssl3 \
    libmariadb3 \
  && rm -rf /var/lib/apt/lists/*

ENV BIND_ADDR=0.0.0.0:8080 \
    UPLOAD_DIR=/data/upload

RUN useradd -r -u 10001 appuser \
  && mkdir -p /data/upload \
  && chown -R appuser:appuser /data

COPY --from=builder /app/target/release/khanza-persetujuan-rust /app/backend

USER appuser
EXPOSE 8080
CMD ["/app/backend"]
