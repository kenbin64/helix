FROM rust:1-bookworm AS builder
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY src ./src
RUN cargo build --release --locked

FROM debian:bookworm-slim
RUN useradd --system --uid 10001 --home-dir /nonexistent --shell /usr/sbin/nologin mesh-lab \
    && mkdir -p /data \
    && chown 10001:10001 /data
COPY --from=builder /src/target/release/helix-mesh-lab /usr/local/bin/helix-mesh-lab
USER 10001:10001
WORKDIR /data
ENTRYPOINT ["/usr/local/bin/helix-mesh-lab"]
CMD ["bench", "/config/mesh-lab.conf", "/data/results.csv"]
