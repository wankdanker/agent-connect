# Runtime image: the console is embedded in the binary. Build from the repository root.
FROM node:24-bookworm-slim AS web
WORKDIR /src/ui
COPY ui/package*.json ui/.npmrc ./
RUN npm ci
COPY ui/ .
RUN npm run build

FROM rust:1-slim-bookworm AS rust
RUN apt-get update && apt-get install -y --no-install-recommends build-essential ca-certificates && rm -rf /var/lib/apt/lists/*
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates crates
COPY --from=web /src/ui/build ui/build
ENV AGENT_CONNECT_REQUIRE_UI=1
RUN cargo build --locked --release -p agent-connect

FROM debian:bookworm-slim
LABEL org.opencontainers.image.licenses="MIT"
RUN apt-get update && apt-get install -y --no-install-recommends curl ca-certificates && rm -rf /var/lib/apt/lists/*
WORKDIR /app
RUN mkdir /data && chown 10001:10001 /data
COPY --from=rust /src/target/release/agent-connect /usr/local/bin/
COPY --chmod=755 deploy/docker/docker-entrypoint.sh /usr/local/bin/agent-connect-entrypoint
USER 10001:10001
ENV DATABASE=/data/broker.db LISTEN=0.0.0.0:8080
EXPOSE 8080
ENTRYPOINT ["agent-connect-entrypoint"]
CMD ["serve"]
