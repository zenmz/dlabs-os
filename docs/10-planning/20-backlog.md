# Backlog & Catatan Arah Jangka Panjang

Item mentah yang belum jadi rencana detail (belum ada file `*-plan.md` sendiri). Kalau salah satu poin mulai serius dikerjakan, pecah jadi file plan sendiri di folder ini dan hapus barisnya dari sini.

- [ ] Reshaping produk: project ini berkembang dari "server manager" jadi personal workspace/desktop dashboard. Keputusan arsitektur awal sudah dicatat di [`../00-reference/50-workspace/README.md`](../00-reference/50-workspace/README.md).
- [ ] Modul task dashboard & event calendar — belum ada plugin/fitur konkret, kemungkinan jadi plugin baru di `plugins/` mengikuti pola DTabula.
- [ ] Audit stub yang belum standar (system, settings) — belum di-scope, perlu didaftar dulu stub mana saja yang dimaksud sebelum jadi rencana.
- [ ] Optimasi proses yang berat — belum diidentifikasi proses spesifik mana (kandidat: scan project di dashboard, probe service `brew services`).
- [ ] Konsep "planner.test" digabung ke server.test — belum jelas scope-nya, kemungkinan besar jadi plugin baru juga di arsitektur workspace, bukan project Laravel terpisah.
- [ ] Konsep "MCP manager" — belum ada detail, catat dulu kebutuhannya sebelum dieksekusi.
- [ ] P2P sebagai mesh fabric generik — reposisi lapisan P2P jadi substrate kernel (bukan chat-specific) untuk menopang DCode & team-working AI. Sudah jadi rencana north-star sendiri: [`30-p2p-mesh-fabric.md`](30-p2p-mesh-fabric.md).
- [ ] Indikator "titipan tersimpan/terkirim" di DChat + form kelola trusted CA pubkey — sengaja ditunda (plan CA/relay menandainya opsional sejak awal).
- [ ] Sync incremental / compaction `RelayOutboxStore` kalau volume titipan jadi besar — v1 cukup scan-direktori, memadai untuk skala personal-desktop.
- [ ] Revocation CA + UX multi-komunitas yang manusiawi (bukan list pubkey mentah).
