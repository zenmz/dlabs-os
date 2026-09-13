# Shortcut Docker multi-peer DLabsOS (.deploy/docker/, docker-compose.yml) — bukan
# dependency repo, sekadar pembungkus perintah docker compose. Lihat .deploy/docker/README.md.
# Menjalankan >1 instance DLabsOS sekaligus (peer-a/b/c/d): uji P2P/DChat lintas
# peer, uji alur install → wizard "Welcome" → lock screen, dan deploy nyata ke
# homelab/VPS (PUBLIC_HOST=<ip> docker --context <ctx> compose up -d).

.PHONY: toolchain build up down fresh logs shell push bundle bundler bundle-matriks

# Image base + builder — sekali, atau tiap versi PHP/Go/Rust berganti. Builder turun
# dari base, jadi urutannya wajib base dulu.
toolchain:
	docker build -t dlabsos-base:local    -f .deploy/docker/Dockerfile.base    .deploy/docker
	docker build -t dlabsos-builder:local -f .deploy/docker/Dockerfile.builder .deploy/docker

# Bangun image (peer-a saja perlu build: peer lain reuse tag dlabsos:latest).
build:
	docker compose build

# Jalankan semua peer (peer-a → http://localhost:15758, peer-b → :15759, dst).
up:
	docker compose up

# Hentikan & hapus container (volume tetap).
down:
	docker compose down

# Reset TOTAL semua peer: hapus container + volume (DB+identity P2P fresh) lalu
# jalankan lagi dari nol — WAJIB tiap ganti kode daemon (lihat .deploy/docker/README.md
# gotcha "rebuild image saja TAK cukup").
fresh:
	docker compose down -v
	docker compose up --build

# Ikuti log semua peer.
logs:
	docker compose logs -f

# Shell ke peer-a (ganti nama service kalau mau peer lain: docker compose exec peer-b bash).
shell:
	docker compose exec peer-a bash

# Dorong hasil build ke registry Gitea supaya mesin lain menarik, bukan membangun ulang.
push:
	.deploy/build-docker.sh --push

# Artefak rilis NATIVE untuk mesin ini (darwin-arm64 di Mac). Bukan image: jalur
# pemasangan tanpa container, lihat docs/00-reference/75-rilis-native.md. Tak ada
# runner Mac di CI, jadi artefak darwin diterbitkan dari sini; linux-amd64 dibangun
# .gitea/workflows/build-bundle.yml.
bundle:
	php artisan core:bundle

# Image bundler — berdiri sendiri, BUKAN turunan base/builder (ADR-048). Bullseye dipilih
# karena lantai glibc artefak ditentukan mesin yang membangunnya. Sekali saja, atau tiap
# versi toolchain di dalamnya berganti.
bundler:
	docker build -t dlabsos-bundler:local -f .deploy/docker/Dockerfile.bundler .deploy/docker

# Artefak rilis yang bisa dirakit dari Linux: native + dua sasaran lintas-arch. Sama dengan
# yang dijalankan CI pada tag. darwin TIDAK ada di sini — macOS tak punya jalur cross-compile
# yang sah, jadi ia diterbitkan `make bundle` dari mesin Mac (ADR-053).
#
# Staging di /tmp DALAM container: core:bundle menolak staging yang berada di dalam
# base_path(), dan /app adalah mount pohon kerja. Cache unduhan runtime di volume supaya
# rakitan berikutnya tak menarik ulang ratusan MB engine.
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
