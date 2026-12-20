# EpicCMS server image (API + admin + worker binary). Non-root, secrets injected at runtime.
FROM rust:1-bookworm AS build
RUN rustup target add wasm32-unknown-unknown && cargo install trunk --locked \
 && apt-get update && apt-get install -y --no-install-recommends nodejs npm cmake && rm -rf /var/lib/apt/lists/*
WORKDIR /src
COPY package*.json ./
COPY packages/preview-bridge packages/preview-bridge
COPY examples/demo-site/render-core.js examples/demo-site/styles.css examples/demo-site/blocks.css examples/demo-site/theme.js examples/demo-site/theme.css examples/demo-site/
RUN npm ci && npm run build:bridge
COPY Cargo.toml Cargo.lock ./
COPY crates crates
RUN cd crates/admin && trunk build --release
COPY migrations migrations
COPY docs/api/openapi.yaml docs/api/openapi.yaml
RUN cargo build --locked --release -p epiccms-api

FROM debian:bookworm-slim
# Optional: Chromium for Epic's visual review (about 300 MB). Build with
# --build-arg REVIEW_BROWSER=true, then set EPICCMS_REVIEW_BROWSER=/usr/bin/chromium.
ARG REVIEW_BROWSER=false
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates curl \
 && if [ "$REVIEW_BROWSER" = "true" ]; then apt-get install -y --no-install-recommends chromium fonts-dejavu-core fonts-liberation; fi \
 && rm -rf /var/lib/apt/lists/* \
 && useradd --system --uid 10001 --home /app epiccms
WORKDIR /app
COPY --from=build /src/target/release/epiccms /usr/local/bin/epiccms
COPY --from=build /src/crates/admin/dist /app/admin
COPY --from=build /src/packages/preview-bridge/dist /app/sdk
ENV EPICCMS_ADMIN_DIR=/app/admin EPICCMS_BRIDGE_DIR=/app/sdk EPICCMS_BIND=0.0.0.0:8080 EPICCMS_LOG_FORMAT=json
USER epiccms
EXPOSE 8080
HEALTHCHECK --interval=10s --timeout=3s CMD curl -fsS http://127.0.0.1:8080/health/live || exit 1
ENTRYPOINT ["epiccms"]
CMD ["serve"]
