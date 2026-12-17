FROM node:24-bookworm-slim AS web
WORKDIR /ui
COPY ui/package*.json ./
RUN npm ci
COPY ui/ .
RUN npm run build

FROM rust:1-slim-bookworm AS rust
RUN apt-get update && apt-get install -y --no-install-recommends build-essential ca-certificates && rm -rf /var/lib/apt/lists/*
WORKDIR /app
COPY Cargo.* ./
COPY build.rs ./
COPY vendor vendor
COPY src src
RUN cargo build --locked --release && strip target/release/agent-connect

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends curl ca-certificates && rm -rf /var/lib/apt/lists/*
WORKDIR /app
RUN mkdir /data && chown 10001:10001 /data
COPY --from=rust /app/target/release/agent-connect /usr/local/bin/
COPY --from=web /ui/build ui/build
RUN chmod -R a+rX ui/build && chmod 755 /usr/local/bin/agent-connect
COPY --chmod=755 packaging/docker-entrypoint.sh /usr/local/bin/agent-connect-entrypoint
USER 10001:10001
ENV DATABASE=/data/broker.db LISTEN=0.0.0.0:8080
EXPOSE 8080
ENTRYPOINT ["agent-connect-entrypoint"]
CMD ["serve"]
