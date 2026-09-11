# Auditor/Monitor — Mockup Rekonsiliasi & Audit Fisik Independen

> Bagian dari klaster [`../../README.md`](../../README.md). **Status: eksplorasi
> konsep, bukan spec final.** Semua layar di folder ini dibayangkan sebagai satu
> **console operasional DWallet** (bukan wallet member biasa) di personal
> workspace DLabsOS — window terpisah dari layar holder, dengan kepadatan data
> lebih tinggi. State di luar happy path dirujuk ke
> [`../../00-shared/00-flow-map.md`](../../00-shared/00-flow-map.md) dan banner
> reusable [`../../00-shared/20-incident-banner.md`](../../00-shared/20-incident-banner.md).

Folder `60-auditor/` adalah sudut pandang **auditor/monitor** — pihak yang
memeriksa apakah pernyataan di ledger benar-benar didukung logam di vault, dan
apakah operasi pool berjalan sehat. Kunci peran ini: **independen**. Auditor
bukan custodian dan bukan assayer (tidak boleh entitas yang sama atau berelasi
finansial), punya **akses fisik langsung** ke vault untuk menghitung inventaris
sendiri, bekerja dengan **jadwal yang tidak sepenuhnya bisa ditebak**
(terjadwal + sewaktu-waktu), dan bisa **dipicu ad-hoc oleh quorum member**. Ini
menjembatani gap yang kriptografi sendiri tidak bisa tutup: kriptografi
membuktikan integritas *pernyataan*, bukan keberadaan logam. Karena itu console
auditor menonjolkan **rekonsiliasi angka lintas-sumber**, **audit fisik tangan
sendiri**, dan **temuan sebagai event baru** (bukan edit histori) — bukan
tombol operasional yang mengubah state pool.

Sebagian viewer di sini (mis. reserve monitoring) juga dibaca role lain (issuer,
holder) — cuplikannya muncul di dashboard mereka. Tapi kewenangan **memicu
audit fisik** dan **membuat attestation independen** hanya ada di role auditor.

## Daftar file (5 layar auditor)

| # | File | Isi |
|---|---|---|
| 1 | [`00-reserve-monitoring.md`](00-reserve-monitoring.md) | Viewer `ReserveLiabilityCheckpoint`: eligible reserve, liability, active locks, coverage ratio, cutoff sequence, exceptions; coverage <100% → auto-suspend mint/exchange; stale checkpoint. Diakses auditor & issuer, cuplikan coverage muncul di holder. |
| 2 | [`10-noc-dashboard.md`](10-noc-dashboard.md) | NOC agregat 9 sinyal monitoring dalam satu layar, drill-down satu sinyal (tandai aman / buka incident), audit export. |
| 3 | [`20-reconciliation.md`](20-reconciliation.md) | Rekonsiliasi migrasi vault (attest keluar vs hitung masuk, shortfall → incident tanpa edit histori) + korroborasi lintas-replika saat fork (auditor attestation → input `ForkResolution`). |
| 4 | [`30-physical-audit.md`](30-physical-audit.md) | Audit fisik langsung ke vault: inspeksi + hitung inventaris sendiri, jadwal terjadwal + sewaktu-waktu, hak member picu ad-hoc (quorum), hasil tak cocok → quarantine/incident. |
| 5 | [`40-disaster-recovery.md`](40-disaster-recovery.md) | Backup health (block/checkpoint/directory/settlement/allocation/certificate), 3 failure domain, RPO/RTO, restore drill (lulus/gagal). |

## Peta rujukan bersama

- Dokumen teknis proof-of-reserve: [`../../../25-physical-verification.md`](../../../25-physical-verification.md#proof-of-reserve-yang-jujur)
- Independensi & akses fisik auditor: [`../../../20-trust-architecture.md`](../../../20-trust-architecture.md#independensi-dan-akses-fisik-auditor)
- Monitoring, custodian incident, DR, seleksi checkpoint: [`../../../55-governance-recovery-operations.md`](../../../55-governance-recovery-operations.md)
- Role bersinggungan: custodian [`../40-custodian/10-custody-transfer.md`](../40-custodian/10-custody-transfer.md), governance [`../00-governance-root/30-fork-resolution.md`](../00-governance-root/30-fork-resolution.md)
