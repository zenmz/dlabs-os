# Shared — Komponen & Referensi Lintas-Role

> Bagian dari klaster [`../README.md`](../README.md).

Folder ini menampung artefak mockup yang **bukan milik satu role** — dipakai
ulang lintas layar. Sesuai prinsip "satu fakta satu rumah", isinya tidak
diduplikasi ke tiap folder role; layar role cukup me-link ke sini.

| File | Isi |
|---|---|
| [`00-flow-map.md`](00-flow-map.md) | Semua state machine (mermaid) + tabel pemetaan state→layar per-role. Titik rujukan tunggal untuk state selain happy path. |
| [`10-unit-display-toggle.md`](10-unit-display-toggle.md) | Komponen toggle tampilan gram↔fiat. Fiat murni display (`SpotPriceQuote`), tidak pernah jalur nilai riil. |
| [`20-incident-banner.md`](20-incident-banner.md) | Banner incident/suspension reusable (fork, custodian incident, directory tampering, velocity, suspension). |
