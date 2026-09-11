# Roadmap — Urutan Implementasi dengan Exit Criteria

> Bagian dari klaster [`README.md`](README.md). Arsitektur implementasi (di mana
> kodenya hidup, pipa apa yang dipakai):
> [`62-arsitektur-implementasi.md`](62-arsitektur-implementasi.md). Gate
> operasional: [`60-open-questions.md`](60-open-questions.md#c-gate-yang-harus-lulus).

Berfase dengan **exit criteria yang bisa dibuktikan**. Aturannya sama dengan
klaster DMigrasi: fase tidak dinyatakan selesai karena kodenya sudah ditulis,
tapi karena kriterianya **terbukti** — dan untuk ledger kepemilikan logam,
"terbukti" berarti *replika lain menolak block yang curang*, bukan *test suite
hijau di mesin yang menulis block itu*.

Jangan mulai dari UI saldo. Mulai dari identity, siklus hidup wallet, invariant,
dan akuntansi — kalau angkanya salah, tampilan tercantik pun cuma menyembunyikan
kesalahan itu lebih lama.

```
F0 spec + vektor uji ─► F1 ledger murni ─► F2 wallet lifecycle ─► F3 transport
                                                                       │
F7 Root CA & renewal ◄── F6 cap/bond/finality ◄── F5 transfer+fee ◄── F4 reserve
        │
        ▼
F8 exchange lintas-pool ─► F9 redemption & suksesi ─► F10 ops readiness + pilot
```

**Dua urutan yang sengaja dipilih, jangan dibalik lagi:**

- **Replikasi P2P ada di F3, bukan setelah closed-loop.** G1 menuntut "semua peer
  pool resolve wallet owner konsisten" — itu **pernyataan tentang replikasi**,
  jadi mustahil dibuktikan di fase yang belum punya replikasi. Pool satu-node
  juga tidak pernah menemukan kelas cacat yang paling mahal di sini (fork,
  catch-up, stale).
- **Auto-renewal cert ada di F7, bukan di gate pertama.** Syaratnya akumulasi
  `asset_network_fee` dalam trailing window — fee itu baru ada setelah transaksi
  jalan (F5). Menaruhnya di gate pertama membuat gate pertama tak pernah bisa
  lulus.

---

## Yang tertinggal dari fase yang sudah lulus

- [ ] **Node yang belum jadi kontak tidak menerima event** (kriteria F3/G1).
      Bukan karena mekanismenya belum ada — gerbang trust itu milik kernel — tapi
      karena **tak bisa dibuktikan di harness sekarang**: mDNS menjadikan setiap
      daemon di satu Docker host kontak bagi yang lain dalam hitungan detik, dan
      p2pd tak punya sakelar untuk mematikannya. Menutupnya butuh dua host di LAN
      berbeda (mis. VPS + homelab). Keterbatasan lingkungan, **bukan** lulus.
- [ ] **Utang A3 — `SecondFactorPolicy` punya nol pemanggil di jalur eksekusi**
      (hanya test). Mekanisme second factor ada, penegaknya tidak: transaksi besar
      tak pernah benar-benar diwajibkan. **Ditutup di F5**, saat jalur commit
      transaksi lahir. Pola yang melahirkannya layak diingat setiap kali menambah
      mekanisme: setelan yang sudah ditulis dan sudah punya ujinya sendiri masih
      bisa tak punya satu pun pembaca di jalur yang berjalan — cari pembacanya di
      commit yang sama.
- **Batas yang diakui pada gerbang stale.** Penegakan spend yang sesungguhnya
  lahir di F5 bersama jalur commit; yang ada sekarang gerbang di jalur BACA
  (`spendable` + `spend_blocked_reason` di endpoint saldo). Tidak diklaim lebih
  dari itu.

## Fase 4 — Reserve & mint (lot sintetis)

**Isi:** pipeline deposit, `ReserveLotAttestation`, `custody_status` termasuk
`bonded`, `ReserveAllocation` global, `MintAuthorization`,
`ReserveLiabilityCheckpoint`, `ReserveInclusionProof`, migrasi custodian.

**Exit criteria:**
- [ ] Satu kuantitas reserve tidak dapat aktif di dua allocation — dicoba dari
      dua issuer sekaligus, satu **ditolak**.
- [ ] Coverage turun di bawah 100% → mint & exchange **otomatis tersuspend**.
- [ ] Holder memverifikasi `ReserveInclusionProof` saldonya sendiri **tanpa**
      mempercayai laporan siapa pun (merkle path → root ter-tanda-tangan).
- [ ] Lot `bonded` **tidak pernah** ikut `eligible_reserve_fine_mg` dan tidak
      pernah terpilih untuk fulfillment redemption.
- [ ] `bonded_reserve_fine_mg` + `bond_lot_refs_root` ikut direkonsiliasi di
      checkpoint (bukan luput karena "di luar eligible").
- [ ] Migrasi custodian: shortfall kuantitas masuk incident flow, **tidak** ada
      jalur edit/hapus histori.
- [ ] G3 lulus (drill dengan lot uji, bukan logam sungguhan).

## Fase 5 — Transfer intra-pool + fee gram-native

**Isi:** alur transfer end-to-end lewat mailbox, validasi issuer lengkap, receipt,
`DlabsFeePolicy` + `asset_network_fee`, `SpotPriceQuote` display,
`TransactionHold`, `PluginIntegrityManifest`.

**Exit criteria:**
- [ ] Transfer end-to-end antar-member di node berbeda; receipt terverifikasi di
      sisi penerima sebelum status `committed` ditampilkan.
- [ ] Fee DLabs ter-credit **atomic di block yang sama**; block yang fee-nya tak
      cocok `policy_bundle_hash` **ditolak replika lain**.
- [ ] **Nol nilai fiat di dalam objek signed mana pun** — dibuktikan dengan
      memeriksa byte objek, bukan dengan membaca UI.
- [ ] `DlabsFeePolicy` versi baru yang melanggar `max_delta_bps` ditolak
      deterministik — **termasuk** versi yang mengganti `formula`, diuji pada
      titik `nilai(tx)` acuan.
- [ ] Versi baru yang diterapkan sebelum `effective_not_before` tanpa
      `monitor_signature` independen **ditolak** verifier lain.
- [ ] Intent dengan `plugin_integrity_ref` tak dikenal ditolak **sebelum**
      validasi lain diproses.
- [ ] `TransactionHold` menahan transaksi ber-trigger; `cancel_signature` dari
      `recovery_key`/guardian membatalkannya dan lock dilepas.
- [ ] G4 lulus (mode default gram-native; mode fiat opsional = fase opsional).

## Fase 6 — Exposure cap, bond, dan finalitas

Mesin yang paling mahal dan paling belum pernah punya fase. Seluruhnya **hanya
berlaku untuk pool yang mengaktifkan bond**, tapi kalau salah, ia salah dengan
cara yang senyap.

**Isi:** `at_risk_fine_mg`, validasi #14–#19, `QuorumBond`, `IssuerQuorumCert` +
leader lease, `FinalityMonitorQuorumCert` + `finality_cert`, mode degradasi,
`fork_evidence` → `bond_slash` → `SlashDistribution`, jalur high-value #17,
`ExternalAnchorCommitment`.

**Exit criteria:**
- [ ] **Block over-cap ditolak replika lain** walau issuer yang menerbitkannya
      menganggapnya sah — penegakannya di sisi node, diuji dengan issuer yang
      sengaja curang, bukan dengan issuer jujur yang menahan diri.
- [ ] `at_risk` dihitung **gross** termasuk `mint`, `redemption_lock`, dan
      `recovery_adjustment`; dibuktikan dengan urutan yang net-nya nol tapi
      gross-nya melewati cap → tetap memicu checkpoint.
- [ ] Checkpoint ber-`monitor_signature` saja, atau ber-`external_anchor_ref`
      saja, **tidak** mereset `at_risk`; hanya `finality_cert` yang mereset.
- [ ] `IssuerQuorumCert`/`FinalityMonitorQuorumCert` dengan satu anggota
      leader-eligible tanpa bond active → **ditolak**.
- [ ] `bond_release` saat `at_risk > 0` → **ditolak**; penurunan bond tanpa
      penurunan cap atomik → ditolak.
- [ ] Monitor-leader menandatangani dua `finality_cert` konflik → terdeteksi
      sebagai equivocation dan bond-nya **slashable** setara issuer.
- [ ] Quorum monitor sengaja dijatuhkan → transaksi di bawah cap **tetap jalan**,
      spend yang melewati cap tertahan, dan `exchange_lock` yang menggantung
      **di-refund** lewat `exchange_unlock` — bukan dana terkunci menunggu pulih.
- [ ] Mint tunggal > cap: dengan keempat guard #17 lengkap → committed di block
      isi-tunggal + checkpoint final seketika; kurang satu guard → tertahan
      (`HeldForCoverage`), **tidak pernah** diterima tanpa coverage.
- [ ] `SlashDistribution` mempublikasikan klaim + hash bukti dan menghormati
      `review_window`; pihak yang sudah dipulihkan `ForkResolution` tidak
      menerima bagian (anti kompensasi-ganda).
- [ ] G8 lulus.

## Fase 7 — Root CA, genesis, dan auto-renewal

**Isi:** ceremony Root CA M-of-N, `PoolGenesis` signing (termasuk bond genesis),
operational renewal signer, cek threshold `asset_network_fee` + anti-wash-trading,
`ExternalAnchorCommitment` publisher.

**Exit criteria:**
- [ ] Pool baru disahkan lewat ceremony penuh; pool yang **tidak** disahkan tetap
      berjalan teknis tapi nol `SettlementCommit` yang menerimanya.
- [ ] Cert lewat `not_after` → `SettlementCommit` **baru** ditolak seketika oleh
      pool lain, sementara commit lama tetap sah selamanya (finality tidak
      retroaktif).
- [ ] Cek `not_after` memakai `up_to_commit_sequence`, bukan `created_at` yang
      dilaporkan operator — dibuktikan dengan commit yang sengaja di-backdate.
- [ ] Auto-renewal: pool di atas threshold (dengan self-transfer **dikeluarkan**
      dan distinct counterparty pair terpenuhi) → reissue otomatis, nol approval
      manual; pool di bawah threshold → expired natural tanpa proses bertahap.
- [ ] Wash trading disimulasikan (satu member, banyak wallet, transfer bolak-balik)
      → **tidak** mengangkat pool melewati threshold.
- [ ] Root CA cold tidak pernah online untuk renewal rutin; operational signer
      mati = jeda renewal, bukan insiden Root CA.
- [ ] G7 lulus.

## Fase 8 — Exchange lintas-pool

**Isi:** `CounterpartyMemberCard`, `exchange_lock` durable, quote,
`PoolExchangeContract`, `SettlementCommit`, `SettlementStore` + checkpoint,
`SettlementOperatorQuorumCert` + failover, `SettlementOperatorBondRegistry`.

**Exit criteria:**
- [ ] Commit penuh **atau** abort+unlock — tidak pernah setengah jalan, diuji
      dengan fault injection di tiap titik (kill sebelum/sesudah tiap signature).
- [ ] `SettlementCommit` **tidak terbit** sebelum `source_lock_tx` masuk zona
      ter-checkpoint-final; fork-under-committed-lock disimulasikan dan
      **gagal** menghasilkan double-spend.
- [ ] `settlement_id` content-addressed: percobaan menebak/reuse id pihak lain
      tidak dapat memicu incident/suspension.
- [ ] `asset_fee_credits` dan `dlabs_fiat_fee` untuk fee DLabs yang sama →
      **ditolak** (mutual exclusion, anti double-charge).
- [ ] Consent recipient default aktif: kredit lintas-pool tak diminta **tidak**
      mendarat di wallet yang tidak menyatakan bersedia.
- [ ] Custody network ber-bond: operator tanpa bond `active` **tidak dapat**
      menerbitkan commit; dua commit konflik → `bond_slash` di `host_pool_id` dan
      kompensasi mendarat di pool korban lewat satu `SettlementCommit`.
- [ ] Leader settlement dimatikan mendadak → `SettlementLeaderTransition` M-of-N
      mengangkat penerus dalam orde menit, bukan jam.

## Fase 9 — Redemption, recovery, dan suksesi

**Isi:** redemption fisik & fiat, `FulfillmentReceipt`, fabrikasi/residual,
recovery guardian penuh, `SuccessionDirective` + `AccountSuccessionLink`,
prosedur exit member.

**Exit criteria:**
- [ ] `redemption_lock` ditolak karena cap → **fulfillment fisik tidak pernah
      berjalan**; urutan ini diuji, bukan diasumsikan dari urutan langkah di doc.
- [ ] Lot `bonded`/`quarantined`/`in_transfer` tidak pernah terpilih untuk
      fulfillment.
- [ ] `delivered_fine_mg` menurunkan liability & reserve **persis** sebesar yang
      keluar; residual tetap di wallet, nol pembulatan diam-diam.
- [ ] Double fulfillment untuk `redemption_id` sama mustahil (uji replay).
- [ ] Suksesi: seluruh saldo pindah ke account **baru** milik ahli waris, account
      almarhum berakhir nol dan `retired`, `AccountSuccessionLink` terbit — dan
      tiap satu dari lima penjaga #18 dilanggar satu per satu, **semuanya
      ditolak** (suksesi sebagian, tujuan lain, sumber belum `frozen_succession`,
      pakai dua kali, tanpa link).
- [ ] Recovery guardian: cooling-off berjalan, notice menyebar, saldo tidak
      berubah, spend key lama `retired`.

## Fase 10 — Kesiapan operasi + closed pilot

**Isi:** key ceremony & rotation drill, incident/restore tabletop, monitoring &
alert, runbook, pilot tertutup dengan reserve uji lalu reserve sungguhan.

**Exit criteria:**
- [ ] Restore drill: seluruh state dibangun ulang dari backup di tiga failure
      domain; root hasil rebuild **cocok**.
- [ ] Fork/partition/duplicate/timeout/shortfall chaos test → nol identity
      mismatch, nol double-spend, nol fee palsu.
- [ ] Review kriptografi/desain independen, nol temuan critical/high terbuka
      (G5).
- [ ] Rotasi anggota quorum privileged melewati dispute window dan re-cek
      distinct-entity — tidak bisa mengikis independensi diam-diam.
- [ ] Pilot: beberapa siklus penuh mint → transfer → redemption dengan member
      nyata; onboarding, beban endorsement, pemahaman fee, dan SLA redemption
      **diukur**, bukan diperkirakan (G6).
- [ ] **G9 (legal/regulatory) lulus sebelum logam sungguhan masuk** — lihat
      catatan gate di [`60-open-questions.md`](60-open-questions.md#g9--legalregulatory-sebelum-f10-menyentuh-logam-sungguhan).

---

## Fase opsional — mode fee fiat

Tidak wajib untuk v1 dan tidak menghalangi F10. Dikerjakan **hanya** kalau ada
pool yang benar-benar memilih `fiat_issuer_batch`/`fiat_direct`:
`DlabsFeeAccrual`, `FeeBillingCheckpoint`, invoice/adjustment,
`FiatFeeSettlementReceipt`, `FiatFeePaymentReceipt` + konsumsi idempoten,
overdue/grace/suspension.

**Exit:** bagian mode-opsional G4 lulus, dan **nol perubahan supply/balance
logam** akibat fee fiat.

---

## Ditunda sadar

| Item | Alasan |
|---|---|
| 7 layar mockup mesin keamanan holder (second-factor QR, `TransactionHold`, `HolderFreezeRequest`, app-unlock, `HeldForCoverage`, `SlashDistribution`+dispute, console finality-monitor) | mekanismenya sudah didesain; layarnya dibuat saat fase yang memakainya (F2/F6) supaya tidak jadi mockup yatim |
| Reproducible build `PluginIntegrityManifest` | proyek build-tooling tersendiri; sampai ada, verifikasi hash tetap self-attested DLabs |
| Cross-asset (gold↔silver), cross-custodian, anonymous wallet, permissionless issuer, lending/yield, order book, gateway fiat otomatis | keluar scope v1 sejak awal ([`00-overview.md`](00-overview.md#scope-v1)) |
| Skema tabel SQLite konkret & granularitas plugin console | menunggu F1/F2 memberi bentuk nyata ([`62-arsitektur-implementasi.md`](62-arsitektur-implementasi.md#8-yang-sengaja-belum-diputuskan-di-sini)) |
| Menaikkan `required: true` bond settlement di custody network | keputusan network, bukan protokol — default `false` |

## Ketergantungan antar fase

```
F0 ──► F1 ──► F2 ──► F3 ──┬──► F4 ──► F5 ──┬──► F6 ──► F7 ──► F8 ──► F9 ──► F10
                          │                │
                          └── G1 ──────────┘   (G2 di F2, G3 di F4, G4 di F5,
                                                G7 di F7, G8 di F6, G5/G6/G9 di F10)
```

F6 bisa dikerjakan paralel dengan F7 (keduanya butuh F5, tidak saling
bergantung). F8 menunggu F6 **dan** F7 karena settlement lintas-pool
mensyaratkan checkpoint final (F6) sekaligus rantai cert Root CA (F7).

**Yang menahan sekarang:** tidak ada blocker teknis. Yang belum diputuskan dan
akan menahan **F10**, bukan sebelumnya, adalah G9 (posisi hukum ledger kepemilikan logam) dan kesediaan mitra custodian/assayer
nyata untuk G3 tahap logam sungguhan.
