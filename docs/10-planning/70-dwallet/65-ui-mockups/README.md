# DWallet — Mockup UI/UX (ASCII), Disusun per-Role

> Bagian dari klaster [`../README.md`](../README.md). **Status: eksplorasi
> konsep, bukan spec final.** Mockup ASCII di sini menuangkan alur yang sudah
> didesain di dokumen teknis klaster dwallet ke bentuk layar, supaya lebih mudah
> didiskusikan sebelum ada implementasi Svelte sungguhan.

## Cara folder ini disusun

Mockup dikelompokkan **berdasarkan role**, dengan folder yang **menggambarkan
organisasi** DWallet — tiga tingkat trust dari network ke individu:

```text
30-dlabs   (network operator)   Root CA · settlement · billing · renewal signer
    │  mengesahkan genesis, memfinalisasi exchange, menerima fee
    ▼
20-pool    (koperasi/komunitas)  governance · issuer · allocation · membership ·
    │                            custodian · assayer · auditor
    │  menjalankan ledger, reserve, dan keanggotaan pool
    ▼
10-member  (individu end-user)    holder · introducer · guardian · beneficiary
```

Satu organisasi boleh mengisi beberapa role saat bootstrap, tapi certificate,
key, dan audit log tetap dipisah (lihat
[`../20-trust-architecture.md`](../20-trust-architecture.md#role)) — karena itu
tiap role punya folder console/portal sendiri.

## Peta tier & role

| Tier | Folder | Role di dalamnya |
|---|---|---|
| Shared | [`00-shared/`](00-shared/README.md) | Komponen & referensi lintas-role (flow-map, toggle unit, banner incident) |
| Individu | [`10-member/`](10-member/README.md) | [holder](10-member/00-holder/README.md), [introducer](10-member/10-introducer/README.md), [guardian](10-member/20-guardian/README.md), [beneficiary](10-member/30-beneficiary/README.md) |
| Pool | [`20-pool/`](20-pool/README.md) | [governance-root](20-pool/00-governance-root/README.md), [issuer](20-pool/10-issuer/README.md), [allocation-authority](20-pool/20-allocation-authority/README.md), [membership-operator](20-pool/30-membership-operator/README.md), [custodian](20-pool/40-custodian/README.md), [assayer](20-pool/50-assayer/README.md), [auditor](20-pool/60-auditor/README.md) |
| Network | [`30-dlabs/`](30-dlabs/README.md) | [root-ca](30-dlabs/00-root-ca/README.md), [settlement-operator](30-dlabs/10-settlement-operator/README.md), [billing](30-dlabs/20-billing/README.md), [renewal-signer](30-dlabs/30-renewal-signer/README.md) |

## Konteks platform

Layar **holder** dibayangkan sebagai **window plugin DLabsOS** di personal
workspace (`/`), mengikuti kontrak window manager yang ada — frame ala macOS
(traffic-light dots, drag titlebar), dock di bawah. Layar **console
operator/issuer/governance** dan **portal custodian/assayer** dibayangkan sebagai
window terpisah dengan role elevated, bukan window holder biasa — dokumen belum
menspesifikasikan apakah tiap console itu plugin terpisah atau mode berbeda dari
plugin yang sama. Lihat
[`../../../00-reference/50-workspace/00-desktop-kernel.md`](../../../00-reference/50-workspace/00-desktop-kernel.md)
untuk kontrak `Window.svelte` yang sebenarnya. Judul window di mockup menandai
role: `DWallet — …` (holder), `DWallet Operator — …` (issuer/allocation/
membership/settlement/billing), `DWallet Custodian/Assayer — …` (portal fisik),
`DWallet Governance — …`, `DWallet Ops — …` (auditor/monitor), `DWallet Root
CA — …`.

## Cara membaca

- Mulai dari [`00-shared/00-flow-map.md`](00-shared/00-flow-map.md) sebagai peta
  state machine rujukan — tiap state ditautkan ke layar per-role yang
  merepresentasikannya.
- Untuk memahami "apa yang dilihat satu role", buka folder role-nya dan baca
  `README.md`-nya sebagai index.
- Komponen berulang (toggle gram↔fiat, banner incident) ada sekali di
  [`00-shared/`](00-shared/README.md) dan di-link dari layar yang memakainya —
  tidak diduplikasi.

## Yang sengaja belum dijawab di sini

- Detail visual (warna, spacing, komponen `@dlabsos/ui` spesifik) — itu kerja
  `ui-engineer`/`frontend-design` saat implementasi beneran dimulai.
- Apakah tiap console operator/portal adalah plugin terpisah atau role berbeda
  dari plugin holder yang sama — belum ada keputusan platform.
