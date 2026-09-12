# Shortcut Docker multi-peer DLabsOS (.deploy/docker/, docker-compose.yml) — bukan
# dependency repo, sekadar pembungkus perintah docker compose. Lihat .deploy/docker/README.md.
# Menjalankan >1 instance DLabsOS sekaligus (peer-a/b/c/d): uji P2P/DChat lintas
# peer, uji alur install → wizard "Welcome" → lock screen, dan deploy nyata ke
# homelab/VPS (PUBLIC_HOST=<ip> docker --context <ctx> compose up -d).

.PHONY: build up down fresh logs shell

# Bangun image (peer-a saja perlu build: peer lain reuse tag dlabsos-desktop:local).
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
