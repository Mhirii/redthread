# The image of Redthread. Build it from the root of the repo:
#   docker build --file deploy/Dockerfile --tag redthread .
# Both stages are Debian 13. The binary needs the glibc it was built with, or a newer one.
FROM node:26.7.0-trixie-slim@sha256:5758d367d7b4f48b73a9bb3530e687e47efb289f3b43f9c0450a25225ae0db5d AS node

FROM rust:1-trixie@sha256:d8efef4176c256ac3b3a94cb964ce570e37906df5a818b4e8a0993a886b5932f AS build
# The front end is built here too, because its physics is Rust.
COPY --from=node /usr/local/bin/node /usr/local/bin/
COPY --from=node /usr/local/lib/node_modules /usr/local/lib/node_modules
RUN node /usr/local/lib/node_modules/npm/bin/npm-cli.js install --global pnpm@12.31.0
WORKDIR /source
COPY rust-toolchain.toml ./
RUN rustup toolchain install
COPY web/package.json web/pnpm-lock.yaml web/pnpm-workspace.yaml web/
RUN pnpm --dir web install --frozen-lockfile
COPY . .
RUN pnpm --dir web run build
# The server would build without the front end, and answer 404 to everyone.
RUN if [ ! -s web/dist/index.html ]; then \
    echo "web/dist is empty: the front end wasn't built." >&2; exit 1; fi
# The mounts keep what was compiled for the next build, and never reach a layer.
RUN --mount=type=cache,target=/usr/local/cargo/registry --mount=type=cache,target=/source/target \
    cargo build --release --locked --package redthread && \
    cp target/release/redthread /usr/local/bin/redthread

# Certificates, time zones and a writable /tmp. No shell, and not root.
FROM gcr.io/distroless/cc-debian13:nonroot@sha256:147226966a55b5d45e282d5c504872f2b0abcc2ef2a3a7eba44f8e175f872bdd
COPY --from=build /usr/local/bin/redthread /usr/local/bin/redthread
ENTRYPOINT ["redthread"]
CMD ["all"]
