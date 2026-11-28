# Musify server: the Rust front door, the Express half of the API, yt-dlp and
# the built web app, in one container. Deployed on Railway, but any host that runs
# a container and routes one port works: the server listens on $PORT (7860 if the
# host sets none) and keeps everything it writes under /data. Settings are
# environment variables; see docs/DEPLOY.md.

# --- Rust front door -------------------------------------------------------------
FROM rust:1-bookworm AS server
WORKDIR /build
COPY apps/server/Cargo.toml apps/server/Cargo.lock ./
COPY apps/server/src ./src
RUN cargo build --release --locked

# --- Web app (served by the front door at the Space's own address) ----------------
FROM node:22-bookworm-slim AS web
WORKDIR /build
COPY package.json package-lock.json ./
COPY apps/web/package.json apps/web/
COPY backend/package.json backend/
RUN npm ci --no-audit --no-fund
COPY apps/web apps/web
RUN npm run build --workspace=@musify/web

# --- Runtime -----------------------------------------------------------------------
FROM node:22-bookworm-slim
RUN apt-get update \
  && apt-get install -y --no-install-recommends ca-certificates curl unzip \
  && rm -rf /var/lib/apt/lists/*
# yt-dlp, and Deno for the JavaScript YouTube now asks players to run. Latest on
# purpose: YouTube changes often and yt-dlp follows it.
RUN curl -fsSL -o /usr/local/bin/yt-dlp https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_linux \
  && chmod +x /usr/local/bin/yt-dlp \
  && curl -fsSL -o /tmp/deno.zip https://github.com/denoland/deno/releases/latest/download/deno-x86_64-unknown-linux-gnu.zip \
  && unzip -q /tmp/deno.zip -d /usr/local/bin \
  && rm /tmp/deno.zip

WORKDIR /app
COPY package.json package-lock.json ./
COPY apps/web/package.json apps/web/
COPY backend/package.json backend/
RUN npm ci --workspace=@musify/express --omit=dev --no-audit --no-fund
COPY backend/src backend/src
COPY --from=server /build/target/release/musify-server /usr/local/bin/musify-server
COPY --from=web /build/apps/web/dist /app/web
COPY deploy/start.sh /usr/local/bin/musify-start
RUN chmod +x /usr/local/bin/musify-start && mkdir -p /data && chown -R 1000:1000 /data

ENV NODE_ENV=production \
    # Front door (deploy/start.sh gives it the public port) and Express behind it.
    MUSIFY_LEGACY_URL=http://127.0.0.1:4001 \
    MUSIFY_WEB_DIST=/app/web \
    MUSIFY_DATA_DIR=/data/server \
    AUDIO_CACHE_MAX_MB=1024 \
    # One hosting proxy in front of the front door; two in front of Express.
    MUSIFY_TRUSTED_PROXIES=1 \
    TRUST_PROXY=2 \
    # Express's data; Express itself listens only inside the container.
    ADMIN_DATA_DIR=/data/accounts \
    AVATARS_DIR=/data/avatars \
    YTDLP_PATH=/usr/local/bin/yt-dlp \
    XDG_CACHE_HOME=/data/cache \
    DENO_DIR=/data/deno \
    # The GitHub Pages site. Override with the host's own variables.
    CORS_ORIGIN=https://huuunleashed.github.io

USER 1000
EXPOSE 7860
CMD ["musify-start"]
