# TOKSIM dedicated site server.
#
#   docker build -t toksim .
#   docker run -d -p 47031:47031 -v toksim-data:/data -e TOKSIM_SERVER_PASSWORD=... toksim
#
# Configuration: /data/toksim.toml if present, overridden by TOKSIM_<SECTION>_<KEY>
# variables. The site is saved to the /data volume on every autosave and on
# `docker stop` (SIGTERM).

# Base images; override to use a registry mirror, e.g.
#   --build-arg RUST_IMAGE=mirror.gcr.io/library/rust:1.97-bookworm
ARG RUST_IMAGE=rust:1.97-bookworm
ARG RUN_IMAGE=debian:bookworm-slim

# ---- build
FROM ${RUST_IMAGE} AS build
# use the image's compiler as is (the toolchain file would fetch extra targets)
ENV RUSTUP_TOOLCHAIN=1.97.0
RUN apt-get update && apt-get install -y --no-install-recommends libasound2-dev pkg-config && rm -rf /var/lib/apt/lists/*
WORKDIR /src
COPY . .
RUN cargo build --release --locked -p toksim && strip target/release/toksim

# ---- run
FROM ${RUN_IMAGE}
RUN apt-get update && apt-get install -y --no-install-recommends libasound2 ca-certificates && rm -rf /var/lib/apt/lists/* \
    && useradd --system --uid 10001 --home /data toksim && mkdir -p /data && chown toksim /data
COPY --from=build /src/target/release/toksim /usr/local/bin/toksim
USER toksim
ENV TOKSIM_DATA=/data \
    TOKSIM_SERVER_HEALTH_BIND=0.0.0.0
VOLUME ["/data"]
EXPOSE 47031 47032
STOPSIGNAL SIGTERM
HEALTHCHECK --interval=30s --timeout=5s --start-period=60s --retries=3 CMD ["toksim", "health", "127.0.0.1:47032"]
ENTRYPOINT ["toksim"]
CMD ["server"]
