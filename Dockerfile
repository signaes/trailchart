# trailchartd, and the `tt` that mints its tokens, on a volume that outlives the
# container.
#
#   docker build -t trailchartd:0.1.0 .
#   docker compose up -d
#
# The database is never in the image: it lives at $TT_DB (/data/trailchart.db)
# on the /data volume, which is also what `docker compose run --rm server token
# add …` opens. Both binaries come from the same build, so the client and the
# server are the same version by construction.

# The build image is pinned to the same Debian release as the runtime below:
# `rust:1-slim` follows the current stable base (trixie), and a binary built
# against a newer glibc does not run on bookworm.
FROM rust:1-slim-bookworm AS build
WORKDIR /src

# The lockfile is copied with the manifests and `--locked` is passed, so the
# image builds the dependency set that was tested rather than whatever is newest.
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
RUN cargo build --release --locked --bin trailchartd --bin tt

FROM debian:bookworm-slim

# Nothing in this image needs root after the copy: the database directory is
# owned by the user the process runs as, and the token is a file in it.
RUN groupadd --system --gid 10001 trailchart \
    && useradd --system --uid 10001 --gid trailchart --home-dir /data \
        --shell /usr/sbin/nologin trailchart \
    && mkdir -p /data \
    && chown trailchart:trailchart /data

COPY --from=build /src/target/release/trailchartd /usr/local/bin/trailchartd
COPY --from=build /src/target/release/tt /usr/local/bin/tt
COPY docker-entrypoint.sh /usr/local/bin/docker-entrypoint.sh
RUN chmod 0755 /usr/local/bin/docker-entrypoint.sh

# `docker compose run --rm server token add <agent>` must mint against the same
# database the server will open; the entrypoint is what makes that work.
ENTRYPOINT ["/usr/local/bin/docker-entrypoint.sh"]
CMD ["trailchartd"]

USER trailchart

# The container has no choice about its bind address — 0.0.0.0 is the only one
# reachable from outside it. Publish the port on the host's loopback (see
# docker-compose.yml) and terminate TLS in front of that.
ENV TT_DB=/data/trailchart.db \
    TT_BIND=0.0.0.0:9180

VOLUME ["/data"]
EXPOSE 9180
