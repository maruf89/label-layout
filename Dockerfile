# The web version of Label Layout: the desktop app's screens and Rust code behind a password.
FROM node:22-slim AS web
WORKDIR /src
COPY package.json package-lock.json ./
RUN npm ci
COPY index.html tsconfig.json vite.config.ts ./
COPY src ./src
RUN npm run build:web

FROM rust:1-slim-bookworm AS server
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
RUN cargo build --release --locked -p web-server

FROM debian:bookworm-slim
RUN useradd --system --uid 10001 app && mkdir /data && chown app /data
COPY --from=server /src/target/release/label-web /usr/local/bin/
COPY --from=web /src/dist-web /app/web
USER app
# Public side (the screens) on 8090, private side (the backend API) on 8091. Publish only 8090, and only to the reverse proxy.
ENV DATA_DIR=/data STATIC_DIR=/app/web LISTEN=0.0.0.0:8090 PRIVATE_LISTEN=0.0.0.0:8091
VOLUME /data
EXPOSE 8090 8091
CMD ["label-web"]
