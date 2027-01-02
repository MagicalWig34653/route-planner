# syntax=docker/dockerfile:1

# 1) Routing engine for the browser (the same for every platform)
FROM --platform=$BUILDPLATFORM rust:1-trixie AS router
ARG BUILDARCH
ARG WASM_BINDGEN_VERSION=0.2.131
RUN set -eu; rustup target add wasm32-unknown-unknown; \
    case "$BUILDARCH" in amd64) t=x86_64-unknown-linux-musl ;; arm64) t=aarch64-unknown-linux-gnu ;; esac; \
    n="wasm-bindgen-$WASM_BINDGEN_VERSION-$t"; \
    curl -fsSL "https://github.com/wasm-bindgen/wasm-bindgen/releases/download/$WASM_BINDGEN_VERSION/$n.tar.gz" | tar -xz -C /tmp; \
    install "/tmp/$n/wasm-bindgen" /usr/local/bin/
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
# Every build step has its own registry: cargo's lock lies outside of it, two steps at once would unpack over each other.
# The build cache compares file times. Older sources would pass for already built, hence `touch`.
RUN --mount=type=cache,target=/usr/local/cargo/registry,id=route-planner-wasm-registry --mount=type=cache,target=/usr/local/cargo/git,id=route-planner-wasm-git \
    --mount=type=cache,target=/src/target,id=route-planner-wasm \
    find crates -type f -exec touch {} + && \
    cargo build --release --locked -p router-wasm --target wasm32-unknown-unknown && \
    wasm-bindgen --target web --out-dir /pkg target/wasm32-unknown-unknown/release/router_wasm.wasm

# 2) The app
FROM --platform=$BUILDPLATFORM node:24-bookworm-slim AS app
WORKDIR /src/app
COPY app/package.json app/package-lock.json ./
RUN npm ci --no-audit --no-fund
COPY app/ ./
COPY --from=router /pkg ./src/workers/router/pkg
# The same flags as crates/router-wasm/build.sh
RUN f=src/workers/router/pkg/router_wasm_bg.wasm && node_modules/.bin/wasm-opt -O3 --enable-bulk-memory \
      --enable-nontrapping-float-to-int --enable-sign-ext --enable-mutable-globals --enable-reference-types \
      --enable-multivalue -o "$f" "$f" && npm run build

# 3) List of countries by address: DB-IP Country Lite, CC BY 4.0. A new edition comes every month.
FROM --platform=$BUILDPLATFORM rust:1-bookworm AS countries
ARG COUNTRIES_EDITION=
RUN set -u; mkdir /out; \
    for m in $COUNTRIES_EDITION $(date +%Y-%m) $(date -d "$(date +%Y-%m-15) -1 month" +%Y-%m); do \
      curl -fsSL --retry 3 "https://download.db-ip.com/free/dbip-country-lite-$m.mmdb.gz" | gunzip > /out/countries.mmdb && break; \
    done; \
    [ -s /out/countries.mmdb ] || { rm -f /out/countries.mmdb; echo "WARNING: no list of countries, sign-ins from abroad will not be noticed" >&2; }

# 4) One page with the license texts of everything in the image. Fails when a package comes without one.
FROM --platform=$BUILDPLATFORM rust:1-bookworm AS licenses
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
COPY tools/licenses ./tools/licenses
COPY app/package-lock.json ./app/
COPY app/public/fonts/OFL.txt ./app/public/fonts/
COPY --from=app /src/app/node_modules ./app/node_modules
COPY --from=app /src/app/bundled-packages.json ./app/
RUN --mount=type=cache,target=/usr/local/cargo/registry,id=route-planner-licenses-registry --mount=type=cache,target=/usr/local/cargo/git,id=route-planner-licenses-git \
    python3 tools/licenses/collect.py /out

# All files the service serves. Built once for both platforms: the routing engine is not byte identical across build
# machines, so CI exports this stage and hands it to the build of each platform (--build-context web=DIR).
FROM scratch AS web
COPY --from=app /src/app/dist /
COPY --from=licenses /out/ /

# 5) The service: always built on the build platform, cross compiled for the other one
FROM --platform=$BUILDPLATFORM rust:1-bookworm AS build
ARG TARGETPLATFORM
ARG BUILDPLATFORM
ENV CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER=x86_64-linux-gnu-gcc \
    CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=aarch64-linux-gnu-gcc \
    CC_x86_64_unknown_linux_gnu=x86_64-linux-gnu-gcc \
    CC_aarch64_unknown_linux_gnu=aarch64-linux-gnu-gcc
RUN set -eu; \
    case "$TARGETPLATFORM" in \
      linux/amd64) t=x86_64-unknown-linux-gnu; packages="gcc-x86-64-linux-gnu libc6-dev-amd64-cross" ;; \
      linux/arm64) t=aarch64-unknown-linux-gnu; packages="gcc-aarch64-linux-gnu libc6-dev-arm64-cross" ;; \
      *) echo "unsupported platform $TARGETPLATFORM" >&2; exit 1 ;; \
    esac; \
    [ "$TARGETPLATFORM" != "$BUILDPLATFORM" ] || packages=""; \
    apt-get update; apt-get install -y --no-install-recommends cmake $packages; rm -rf /var/lib/apt/lists/*; \
    rustup target add "$t"; echo "$t" > /rust-target; mkdir /empty
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
RUN --mount=type=cache,target=/usr/local/cargo/registry,id=route-planner-$TARGETPLATFORM-registry --mount=type=cache,target=/usr/local/cargo/git,id=route-planner-$TARGETPLATFORM-git \
    --mount=type=cache,target=/src/target,id=route-planner-$TARGETPLATFORM \
    find crates -type f -exec touch {} + && \
    t=$(cat /rust-target) && cargo build --profile server --locked -p route-planner --target "$t" && \
    cp "target/$t/server/route-planner" /route-planner

# 6) Small image without a shell and without root
FROM gcr.io/distroless/cc-debian12:nonroot
ARG REVISION=local
LABEL org.opencontainers.image.source="https://github.com/MagicalWig34653/route-planner" \
      org.opencontainers.image.licenses="AGPL-3.0-only" \
      org.opencontainers.image.revision="$REVISION"
COPY --from=build /route-planner /usr/local/bin/route-planner
COPY --from=web / /usr/share/route-planner/app/
COPY --from=countries /out/ /usr/share/route-planner/
COPY LICENSE /usr/share/route-planner/
# The cache is the only place the service writes to.
COPY --from=build --chown=nonroot:nonroot /empty /cache
ENV ROUTE_PLANNER_LISTEN=0.0.0.0:8080
EXPOSE 8080
VOLUME /cache
HEALTHCHECK --interval=30s --timeout=10s --start-period=30s --retries=3 \
  CMD ["/usr/local/bin/route-planner", "healthcheck"]
USER nonroot:nonroot
ENTRYPOINT ["/usr/local/bin/route-planner"]
