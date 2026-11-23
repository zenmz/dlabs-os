# Docker multi-peer shortcuts (.deploy/docker/, docker-compose.yml): thin wrappers around
# `docker compose`. See .deploy/docker/README.md.
# Runs several DLabsOS instances (peer-a/b/c/d) for P2P/DChat tests, install -> welcome wizard
# -> lock screen tests, and real deploys (PUBLIC_HOST=<ip> docker --context <ctx> compose up -d).

.PHONY: toolchain build up down fresh logs shell push bundle bundler bundle-matriks rust-check rust-test sqlx-check

# Rust workspace verification and testsuite
rust-check:
	cargo fmt --all -- --check
	cargo clippy --workspace --all-targets -- -D warnings
	cargo deny check
	@$(MAKE) sqlx-check

sqlx-check:
	@if command -v cargo-sqlx >/dev/null 2>&1; then \
		echo "Checking sqlx offline query metadata..."; \
		cargo sqlx prepare --check --workspace || exit 1; \
	else \
		echo "Notice: cargo-sqlx not installed; skipping compile-time offline query check."; \
	fi

rust-test:
	cargo test --workspace


# Base + builder images: once, or when the PHP/Go/Rust version changes. Builder derives from base.
toolchain:
	docker build -t dlabsos-base:local    -f .deploy/docker/Dockerfile.base    .deploy/docker
	docker build -t dlabsos-builder:local -f .deploy/docker/Dockerfile.builder .deploy/docker

# Build the image (only peer-a builds; the others reuse the dlabsos:latest tag).
build:
	docker compose build

# Start all peers (peer-a -> http://localhost:15758, peer-b -> :15759, ...).
up:
	docker compose up

# Stop and remove containers (volumes kept).
down:
	docker compose down

# Full reset: remove containers + volumes (fresh DB + P2P identity), then start over.
# Required after any daemon code change (see the gotcha in .deploy/docker/README.md).
fresh:
	docker compose down -v
	docker compose up --build

# Follow all peer logs.
logs:
	docker compose logs -f

# Shell into peer-a (use another service name for other peers).
shell:
	docker compose exec peer-a bash

# Push the build to the Gitea registry so other machines pull instead of rebuilding.
push:
	.deploy/build-docker.sh --push

# NATIVE release artifact for this machine (darwin-arm64 on Mac), the container-free install
# path (docs/00-reference/75-native-release.md). CI has no Mac runner, so darwin is published
# from here; linux-amd64 is built by .gitea/workflows/build-bundle.yml.
bundle:
	php artisan core:bundle

# Bundler image: standalone, NOT derived from base/builder (docs/00-reference/75-native-release.md).
# Bullseye sets the glibc floor of the artifact. Once, or when its toolchain changes.
bundler:
	docker build -t dlabsos-bundler:local -f .deploy/docker/Dockerfile.bundler .deploy/docker

# Release artifacts buildable on Linux: native + cross-arch targets, same as CI on tags.
# darwin is not here: macOS has no valid cross-compile path, use `make bundle` on a Mac.
#
# Staging is /tmp INSIDE the container because core:bundle rejects staging under base_path()
# and /app is the working-tree mount. Runtime downloads are cached in volumes.
bundle-matriks: bundler
	mkdir -p storage/app/bundles
	docker run --rm \
	  -v "$(PWD):/app" \
	  -v dlabsos-bundle-cargo:/root/.cargo/registry \
	  -v dlabsos-bundle-go:/root/go/pkg/mod \
	  -v dlabsos-bundle-gobuild:/root/.cache/go-build \
	  -v dlabsos-bundle-npm:/root/.npm \
	  -v dlabsos-bundle-runtime:/cache \
	  -v dlabsos-bundle-target:/cache-target \
	  -w /app dlabsos-bundler:local \
	  php artisan core:bundle \
	    --target=linux-amd64 --target=linux-arm64 --target=windows-amd64 \
	    --out=/app/storage/app/bundles --staging=/tmp/bundle \
	    --cache=/cache --cache-daemon=/cache-target --no-interaction
