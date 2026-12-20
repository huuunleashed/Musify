# Musify server: the Rust server (music, audio, accounts, admin), Express for
# Listen Together rooms, yt-dlp and the built web app, in one container. Deployed
# on Railway, but any host that runs a container and routes one port works: the
# server listens on $PORT (7860 if the
# host sets none) and keeps everything it writes under /data. Settings are
# environment variables; see docs/DEPLOY.md.

# --- Rust front door -------------------------------------------------------------
FROM rust:1-bookworm AS server
WORKDIR /build
COPY apps/server/Cargo.toml apps/server/Cargo.lock ./
COPY apps/server/src ./src
RUN cargo build --release --locked

# --- Web app (also served by the front door at the server's own address) ---------
FROM node:22-bookworm-slim AS web
WORKDIR /build
COPY package.json package-lock.json ./
COPY apps/web/package.json apps/web/
COPY backend/package.json backend/
RUN npm ci --no-audit --no-fund
COPY apps/web apps/web
RUN npm run build --workspace=@musify/web

# --- Proof-of-origin tokens (bgutil) --------------------------------------------------
# Signed in, YouTube hands whole-file addresses only to players that show a
# proof-of-origin token; bgutil makes one the way a browser does. Built as its own
# project builds it (server/Dockerfile upstream). Pinned and checked.
FROM node:22-bookworm-slim AS pot
ARG POT_VERSION=2.0.2
ARG POT_SOURCE_SHA256=1f2ae9ec39405b8e80397dfc2551f58deed09d8dff4b2b8fbc314df8e091c0a1
RUN apt-get update   && apt-get install -y --no-install-recommends ca-certificates curl   && rm -rf /var/lib/apt/lists/*
WORKDIR /pot
RUN curl -fsSL -o /tmp/pot.tar.gz "https://github.com/Brainicism/bgutil-ytdlp-pot-provider/archive/refs/tags/${POT_VERSION}.tar.gz"   && echo "${POT_SOURCE_SHA256}  /tmp/pot.tar.gz" | sha256sum -c -   && tar -xzf /tmp/pot.tar.gz --strip-components=2 "bgutil-ytdlp-pot-provider-${POT_VERSION}/server"   && rm /tmp/pot.tar.gz   && npm ci --no-audit --no-fund   && npx tsc   && npm prune --omit=dev --no-audit --no-fund

# --- Runtime -----------------------------------------------------------------------
FROM node:22-bookworm-slim
RUN apt-get update \
  && apt-get install -y --no-install-recommends ca-certificates curl unzip ffmpeg \
  && rm -rf /var/lib/apt/lists/*
# yt-dlp, and Deno for the JavaScript YouTube now asks players to run. Latest on
# purpose: YouTube changes often and yt-dlp follows it. The unpacked build (a
# folder, not one file) starts in half the time, about 0.4 s instead of 0.8, and
# every play that is not cached waits for one start.
RUN curl -fsSL -o /tmp/yt-dlp.zip https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_linux.zip \
  && mkdir -p /opt/yt-dlp \
  && unzip -q /tmp/yt-dlp.zip -d /opt/yt-dlp \
  && rm /tmp/yt-dlp.zip \
  && chmod +x /opt/yt-dlp/yt-dlp_linux \
  && ln -s /opt/yt-dlp/yt-dlp_linux /usr/local/bin/yt-dlp \
  && curl -fsSL -o /tmp/deno.zip https://github.com/denoland/deno/releases/latest/download/deno-x86_64-unknown-linux-gnu.zip \
  && unzip -q /tmp/deno.zip -d /usr/local/bin \
  && rm /tmp/deno.zip
# Cloudflare WARP as a local proxy, for hosts whose own address YouTube refuses
# (MUSIFY_WARP=1, see deploy/start.sh). wgcf registers an anonymous WARP device;
# wireproxy runs WireGuard in user space, so the container needs no privileges.
# Pinned and checked: these handle all of the server's outbound traffic.
ARG WGCF_VERSION=2.3.1
ARG WGCF_SHA256=4fb7a136aa470ece11d17949c7db07b040ec9c604742dc8680bcf1889f85d0c8
ARG WIREPROXY_VERSION=1.1.3
ARG WIREPROXY_SHA256=e88c1d090740373fc606c1bafd81d9a5eadc642cce5667616e20e9d7a444f51c
RUN curl -fsSL -o /usr/local/bin/wgcf "https://github.com/ViRb3/wgcf/releases/download/v${WGCF_VERSION}/wgcf_${WGCF_VERSION}_linux_amd64" \
  && echo "${WGCF_SHA256}  /usr/local/bin/wgcf" | sha256sum -c - \
  && chmod +x /usr/local/bin/wgcf \
  && curl -fsSL -o /tmp/wireproxy.tar.gz "https://github.com/pufferffish/wireproxy/releases/download/v${WIREPROXY_VERSION}/wireproxy_linux_amd64.tar.gz" \
  && echo "${WIREPROXY_SHA256}  /tmp/wireproxy.tar.gz" | sha256sum -c - \
  && tar -xzf /tmp/wireproxy.tar.gz -C /usr/local/bin wireproxy \
  && rm /tmp/wireproxy.tar.gz

# The provider (started by deploy/start.sh on the loopback) and the yt-dlp plugin
# that asks it, from the same release.
ARG POT_VERSION=2.0.2
ARG POT_PLUGIN_SHA256=a26b980bf6d8e8400d8f21445daa4d8381bf6183d20f0be309391f86b31e27ef
RUN mkdir -p /etc/yt-dlp/plugins   && curl -fsSL -o /etc/yt-dlp/plugins/bgutil-ytdlp-pot-provider.zip "https://github.com/Brainicism/bgutil-ytdlp-pot-provider/releases/download/${POT_VERSION}/bgutil-ytdlp-pot-provider.zip"   && echo "${POT_PLUGIN_SHA256}  /etc/yt-dlp/plugins/bgutil-ytdlp-pot-provider.zip" | sha256sum -c -
COPY --from=pot /pot /opt/pot

WORKDIR /app
COPY package.json package-lock.json ./
COPY apps/web/package.json apps/web/
COPY backend/package.json backend/
RUN npm ci --workspace=@musify/express --omit=dev --no-audit --no-fund
COPY backend/src backend/src
COPY --from=server /build/target/release/musify-server /usr/local/bin/musify-server
COPY --from=web /build/apps/web/dist /app/web
COPY deploy/start.sh /usr/local/bin/musify-start
# A Windows checkout can hand the script over with CRLF endings, which bash rejects.
RUN sed -i 's/\r$//' /usr/local/bin/musify-start \
  && chmod +x /usr/local/bin/musify-start && mkdir -p /data && chown -R 1000:1000 /data

ENV NODE_ENV=production \
    # Front door (deploy/start.sh gives it the public port) and Express behind it.
    MUSIFY_LEGACY_URL=http://127.0.0.1:4001 \
    MUSIFY_WEB_DIST=/app/web \
    MUSIFY_DATA_DIR=/data/server \
    # Most of the 4.6 GB volume: a track played again starts from disk.
    AUDIO_CACHE_MAX_MB=3000 \
    # One hosting proxy in front of the front door; two in front of Express.
    MUSIFY_TRUSTED_PROXIES=1 \
    TRUST_PROXY=2 \
    # The database, on the volume. Without this it would land inside the image
    # and be lost on every deploy.
    MUSIFY_DB_PATH=/data/musify.db \
    # Express's old account store, imported into the database once.
    ADMIN_DATA_DIR=/data/accounts \
    AVATARS_DIR=/data/avatars \
    YTDLP_PATH=/usr/local/bin/yt-dlp \
    # With Deno present yt-dlp prefers the TV client, whose addresses refuse about
    # half of all requests past the start of a file; visionOS ones do not.
    YTDLP_PLAYER_CLIENTS=visionos \
    XDG_CACHE_HOME=/data/cache \
    DENO_DIR=/data/deno \
    # The GitHub Pages site. Override with the host's own variables.
    CORS_ORIGIN=https://huuunleashed.github.io

USER 1000
EXPOSE 7860
CMD ["musify-start"]
