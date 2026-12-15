# syntax=docker/dockerfile:1
# Three stages, per "Deployment: Docker Compose": web -> server -> runtime.

FROM node:24.22.3-trixie-slim AS web
WORKDIR /web
COPY frontend/package.json frontend/package-lock.json ./
RUN npm ci --no-audit --no-fund
COPY frontend/ ./
RUN npm run build

FROM lukemathwalker/cargo-chef:0.1.78-rust-1.100.0-slim-trixie AS chef
# libheif (HEIC uploads) is linked from Debian, not built from source.
RUN apt-get update && apt-get install -y --no-install-recommends libheif-dev pkg-config \
    && rm -rf /var/lib/apt/lists/*
WORKDIR /src/backend

FROM chef AS planner
COPY backend/ ./
RUN cargo chef prepare --recipe-path recipe.json

# Dependencies are their own cached layer; only our code rebuilds per commit.
FROM chef AS server
COPY --from=planner /src/backend/recipe.json recipe.json
RUN cargo chef cook --release --recipe-path recipe.json
COPY backend/ ./
COPY migrations/ /src/migrations/
# The WHO growth tables are embedded in the binary. Same files and checksums as
# data/who/fetch.sh.
ARG WHO=https://raw.githubusercontent.com/WorldHealthOrganization/anthro/8b30b3581e93bc4efaab0ef3deaf40c1d993ea88/data-raw/growthstandards
ADD --checksum=sha256:bc15a6a623dd1d5beaeed1497666332aa54bc4ccd15ff9658c487d79694ab77b ${WHO}/weianthro.txt /src/data/who/
ADD --checksum=sha256:709f7a11881451daf7820f022d363d5bdb93746b5361d6bd9218af6ff838e0c2 ${WHO}/lenanthro.txt /src/data/who/
ADD --checksum=sha256:e794e46f06b91223ad2c6435148dc08794a1d75b67613a652c3151201a98bf7c ${WHO}/hcanthro.txt /src/data/who/
COPY data/tests.json /src/data/tests.json
COPY data/milestones.json /src/data/milestones.json
ARG GIT_SHA=dev
ENV GIT_SHA=${GIT_SHA} SQLX_OFFLINE=true
RUN cargo build --release --locked

FROM debian:trixie-20261104-slim AS runtime
# libheif and its HEVC decoder plugin, for HEIC photos from iPhones. Security fixes
# come with each new Debian base image.
RUN apt-get update && apt-get install -y --no-install-recommends libheif1 libheif-plugin-libde265 \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --uid 10001 --no-create-home app \
    && mkdir -p /data/uploads && chown 10001 /data/uploads
WORKDIR /app
COPY --from=server /src/backend/target/release/baby-tracker /app/baby-tracker
COPY --from=web /web/dist /app/web
COPY data/ /app/data/
USER 10001
EXPOSE 8080
ENV STATIC_DIR=/app/web RUST_LOG=info
ENTRYPOINT ["/app/baby-tracker"]
CMD ["serve"]
