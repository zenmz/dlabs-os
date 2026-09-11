# Exchange Lintas-pool — Single Authoritative Settlement

> Bagian dari klaster [`README.md`](README.md). Baca
> [`28-pool-boundary.md`](28-pool-boundary.md) dan
> [`48-rate-discovery.md`](48-rate-discovery.md).

## Koreksi atomisitas draf awal

Kontrak 4-signature yang kemudian dirujuk oleh dua chain **belum otomatis
atomic**: satu issuer masih dapat append sementara issuer lain gagal append.
V1 mengubah sumber kebenaran: satu `SettlementCommit` global langsung menjadi
event authoritative yang mengurangi balance pool asal, menambah balance pool
tujuan, dan merealokasi reserve. Mirror entry per-pool hanya index/cache.

## Batas v1

Exchange hanya valid bila:

- `asset_spec_id` sama — bukan kebetulan, tapi karena kedua pool merujuk
  entri registry kanonik DLabs yang sama (lihat
  [`25-physical-verification.md`](25-physical-verification.md#assetspec--registry-kanonik-dlabs));
- fine mass basis sama;
- `custody_network_id` sama sehingga reallocation cukup memindah backing tanpa
  perpindahan fisik langsung (cross-network belum didukung v1, lihat
  [`28-pool-boundary.md`](28-pool-boundary.md#lintas-pool));
- source/destination issuer aktif;
- allocation coverage cukup;
- membership dan route rule kedua pool lulus;
- sender dan recipient memiliki active wallet binding;
- kedua issuer dapat resolve identity counterpart;
- **kedua pool disahkan Root CA (DLabs) yang sama** — lihat
  [`20-trust-architecture.md`](20-trust-architecture.md#dlabs-sebagai-root-ca--pengesah-tunggal-pool);
- **(custody network ber-bond settlement)** `SettlementOperatorBondRegistry`
  untuk `custody_network_id` itu menyatakan `required: true` **dan** bond-nya
  `active` — settlement operator tanpa bond aktif tidak boleh menerbitkan
  `SettlementCommit` di network yang mensyaratkannya, sejajar aturan validasi
  #15 untuk issuer ([`30-asset-chain-schema.md`](30-asset-chain-schema.md#bond-settlement-operator--per-custody-network-bukan-per-operator-2026-08-21)).

Gold↔silver, beda fineness/spec, dan cross-custodian physical settlement tidak
masuk flow ini.

## Exchange lintas Root CA

`SettlementCommit` hanya berlaku selama source dan destination pool
sama-sama disahkan Root CA DLabs yang sama. Kalau salah satu pool ada di luar
Root CA itu (governance root berbeda, tidak pernah mendapat pengesahan
genesis dari DLabs), protokol settlement digital ini **tidak berlaku sama
sekali** — tidak ada allocation authority/settlement operator bersama yang
bisa memverifikasi kedua sisi.

```mermaid
flowchart TB
    subgraph SameCA["Same Root CA — jalur normal"]
        direction LR
        A1[Pool A] -->|SettlementCommit\nsigned: sender, source_issuer,\ndestination_issuer, allocation_authority,\nsettlement_operator| B1[Pool B]
    end

    subgraph CrossCA["Beda Root CA — jalur satu-satunya"]
        direction LR
        A2[Pool A\ndi bawah Root CA DLabs] -->|1. redeem fisik\nliability turun, logam keluar custody| Phys[Logam fisik\nberpindah custodian]
        Phys -->|2. assay ulang + mint baru\ndari nol, liability naik lagi| X2[Pool X\ndi luar Root CA DLabs]
    end
```

Jalur cross-CA bukan variasi `PoolExchangeContract` — ia dua transaksi
independen yang dihubungkan lewat perpindahan fisik:

1. Source pool menjalankan [`50-redemption.md`](50-redemption.md) biasa:
   liability turun, logam keluar dari custody network Root CA asal.
2. Logam fisik itu diverifikasi dari nol di sisi tujuan mengikuti pipeline
   deposit [`25-physical-verification.md`](25-physical-verification.md)
   (assay ulang, `ReserveLotAttestation`, `ReserveAllocation`, `mint` baru).

Karena redemption dan mint ulang sama-sama membawa biaya assay/custody penuh
(bukan sekadar fee network), jalur ini **mahal dan by design jarang
terjadi** — bukan alternatif rutin untuk exchange antar-CA, hanya jalan keluar
saat memang dibutuhkan.

## State machine

```mermaid
stateDiagram-v2
    [*] --> Quoted
    Quoted --> SourceLocked: sender + source issuer
    SourceLocked --> Approved: destination issuer + allocation authority
    Approved --> Committed: settlement operator signs
    Quoted --> Expired
    SourceLocked --> Aborted: timeout/reject -> unlock
    Approved --> Aborted: pre-commit failure -> unlock
    Committed --> [*]
    Aborted --> [*]
    Expired --> [*]
```

## Alur

1. Source/destination bertukar `CounterpartyMemberCard` agar kedua pool mengenal
   siapa pemilik wallet.
2. Destination issuer memberi signed quote: same-spec 1:1 base quantity,
   destination fee/haircut, DLabs settlement fee (gram-native default via
   `asset_fee_credits`, atau fiat kalau pool memilih mode opsional), policy
   hash, expiry.
3. Kalau pool memilih mode opsional `fiat_direct`, sender membayar dan
   memperoleh signed fee receipt. Default `asset_credit` melewati langkah ini
   — fee sudah termasuk dalam exact metal debit/credit langkah 4.
4. Sender menandatangani exact metal debit/credit (termasuk fee gram-native
   default) serta fiat fee refs kalau mode opsional dipakai.
5. Source issuer append `exchange_lock` ke pool ledger. Lock durable, bukan state
   memory lokal.
6. Destination issuer menyetujui recipient/member dan menandatangani exact
   destination effects. Persetujuan issuer ini sekaligus gerbang anti-transfer
   tak-diinginkan (anti-dust): **default (2026-07-27), consent recipient
   wajib** — recipient harus punya binding aktif **dan** flag "terima
   transfer tak-diminta" eksplisit (default `false`) sebelum issuer approve.
   Ini membalik default sebelumnya (dulu opsional per policy) karena consent
   gate yang opt-in membuat pool yang tidak sempat mengaktifkannya rentan
   dijadikan target dusting/deanonymization — kredit kecil tak diminta
   dipakai melacak/menghubungkan wallet member lewat directory transparan
   intra-pool. Pool boleh **opt-out** eksplisit lewat governance proposal
   ([`55-governance-recovery-operations.md`](55-governance-recovery-operations.md#governance-pool))
   untuk mode auto-accept kalau memang menghendakinya — tapi itu keputusan
   sadar pool, bukan default diam-diam. Baik default maupun opt-out, kredit
   lintas-pool tidak pernah bisa dipaksakan ke wallet yang eksplisit menolak.
7. Allocation authority menandatangani reallocation backing source→destination.
8. Settlement operator — **operational service DLabs**, disertifikasi Root
   CA (lihat
   [`20-trust-architecture.md`](20-trust-architecture.md#dua-peran-dlabs-verifier-pasif-vs-settlement-operator-aktif))
   — memverifikasi seluruh bukti dan menerbitkan satu `SettlementCommit`.
   DLabs jadi satu-satunya pihak yang sudah dipercaya kedua pool sekaligus,
   karena exchange cuma valid kalau keduanya disahkan Root CA yang sama.
   **Prasyarat finalitas (2026-07-29):** settlement operator menolak
   menerbitkan commit sebelum `source_lock_tx` berada di zona
   **ter-checkpoint-final** pool A (lihat §Finalitas source lock di bawah),
   bukan sekadar ter-append.
9. Default `asset_credit`: fee DLabs sudah ikut commit di langkah 8, tidak
   ada langkah tambahan. Mode opsional: issuer-batch membuat
   `DlabsFeeAccrual`; direct mode mengonsumsi receipt.
10. Semua balance engine menerapkan commit yang sama: source lock consumed,
   destination credits muncul, reserve allocation berpindah.
11. Pool ledger boleh append mirror reference; ketiadaannya tidak membuat commit
   setengah jadi.

## `PoolExchangeContract`

**`settlement_id` wajib content-addressed (2026-07-27)**, bukan string bebas
pilih sender/issuer: `settlement_id = hash(domain_separator, from_issuer_id,
to_issuer_id, sender_account_id, recipient_account_id, source_lock_tx_ref,
created_at, quote_id)`. Alasannya menutup vektor DoS — sebelum ini, ID bebas
pilih membuka kemungkinan pihak jahat sengaja menebak/reuse `settlement_id`
milik exchange lain untuk memicu "duplicate id, payload beda" yang menurut
[`47-pool-exchange-store.md`](47-pool-exchange-store.md#model-data-immutable)
berstatus conflict/incident dan berujung settlement key suspension
network-wide (lihat §Failure semantics di bawah). Begitu ID adalah fungsi
dari isi kontrak, "duplicate id dengan payload berbeda" jadi nyaris mustahil
kecuali memang ada percobaan equivocation asli — bukan lagi bisa dipicu
sepihak oleh pihak yang sekadar menebak string ID. Pola ini konsisten dengan
content-addressing yang sudah dipakai untuk `block_hash`
([`30-asset-chain-schema.md`](30-asset-chain-schema.md#block)) dan seluruh
object `SettlementStore`.

```text
PoolExchangeContract {
  settlement_id,  // derived hash, lihat paragraf di atas — bukan field bebas
  schema_version,
  from_issuer_id,
  to_issuer_id,
  asset_spec_id,
  sender_account_id,
  sender_member_id,
  recipient_account_id,
  recipient_member_id,
  sender_binding_ref,
  recipient_binding_ref,
  source_lock_tx_ref,
  gross_source_fine_mg,
  recipient_credit_fine_mg,
  asset_fee_credits: [{account_id, pool_id, role, fine_mg}],
  dlabs_fiat_fee?: {
    currency,
    amount_minor,
    policy_ref,
    settlement_mode,
    payment_receipt_ref?
  },
  source_allocation_refs,
  destination_allocation_effect,
  quote_policy_hash,
  created_at,
  commit_deadline,
  signatures: {
    sender,
    source_issuer,
    destination_issuer,
    allocation_authority,
    settlement_operator
  }
}
```

Equation wajib:

```text
gross_source_fine_mg
  = recipient_credit_fine_mg + sum(asset_fee_credits.fine_mg)
```

**`pool_id` per fee-credit menentukan reallocation (2026-07-29).** Reserve
`gross_source_fine_mg` direalokasi source→destination penuh
(§Reallocation reserve di bawah/`28-pool-boundary.md`); tanpa `pool_id`
eksplisit per entri `asset_fee_credits`, tidak jelas fee DLabs mendarat di
pool asal atau tujuan — padahal itu menentukan pool mana yang
`eligible_reserve`/`total_liability`-nya naik (invariant #2). Default: fee
DLabs (`role: asset_network_fee`) dicatat `pool_id = from_issuer_id`
(dipotong dari gross **sebelum** menyeberang, backing-nya tetap di pool
sumber), fee issuer tujuan (kalau ada) dicatat `pool_id = to_issuer_id`.
`ReserveAllocation`/reallocation lintas-pool mengikuti pemisahan ini —
bukan memindah `gross_source_fine_mg` penuh lalu berasumsi fee "ikut saja".

**Mutual-exclusion fee gram vs fiat (2026-07-29).** `asset_fee_credits`
(role `asset_network_fee`) dan `dlabs_fiat_fee` **tidak boleh** hadir
sekaligus untuk fee DLabs yang sama — validasi #11
([`30-asset-chain-schema.md`](30-asset-chain-schema.md#validasi-minimum-node))
sebelumnya hanya mensyaratkan yang hadir cocok policy ("atau"), tanpa
menegaskan "bukan keduanya", membuka celah double-charge. Aturan sekarang:
kanal fee DLabs terkunci `settlement_mode` kontrak — `asset_network_fee`
credit **hanya boleh** hadir bila `settlement_mode = asset_credit`; ref
`dlabs_fiat_fee` **hanya boleh** hadir bila `settlement_mode` salah satu
mode fiat. Kontrak yang memuat keduanya untuk fee DLabs yang sama ditolak
node, bukan diteruskan sebagai kombinasi sah.

## Expiry dan unlock

- `commit_deadline` hanya membatasi penerbitan commit.
- Commit yang dibuat sebelum deadline tetap valid selamanya sesudah deadline.
- Lewat deadline tidak otomatis mengubah balance; source issuer append
  `exchange_unlock` idempotent.
- Jika source issuer gagal, recovery operator dapat unlock berdasarkan expired
  contract + recovery certificate.

## Finalitas source lock (2026-07-29)

`SettlementCommit` adalah event global authoritative yang **final selamanya**
(§Expiry) dan mengkredit pool B tak-terbatalkan. Tapi `exchange_lock` di pool A
hanyalah entri intra-pool yang, sebelum masuk checkpoint final, **masih berada
di zona terekspos yang bisa di-fork issuer A**. Kalau A fork **di bawah** lock
setelah commit terbit:

- cabang canonical A menghapus `source_lock_tx` → holder A mendapatkan saldonya
  **kembali**;
- `SettlementCommit` sudah mengkredit pool B dan tak bisa dibatalkan;
- hasilnya **double-spend lintas-batas**: nilai ada di dua tempat, dan kerugian
  terealisasi di pool B padahal bond & `at_risk` ada di pool A (bond intra-pool
  A tidak menutup exposure yang direalisasi di B).

Karena itu **prasyarat penerbitan `SettlementCommit`**: `source_lock_tx` wajib
sudah berada di zona **ter-checkpoint-final** pool A — checkpoint ber-
`finality_cert` valid ([`30-asset-chain-schema.md`](30-asset-chain-schema.md#materialized-state-dan-checkpoint);
bukan sekadar issuer-signed, bukan `monitor_signature` tunggal, bukan sekadar
ter-append). Ini mengunci finalitas cross-pool ke finalitas checkpoint intra-pool
yang sama, sehingga fork-under-committed-lock tak mungkin: begitu lock ter-final,
ia tak lagi di zona yang bisa di-fork. Konsekuensinya lock harus "matang"
(menunggu satu checkpoint final) sebelum settlement — latency tambahan yang
sepadan dengan menutup double-spend lintas-batas. Distribusi kompensasi bila
insiden lintas-pool tetap terjadi mengikuti jalur adjudikasi `SlashDistribution`
yang sama ([`55-governance-recovery-operations.md`](55-governance-recovery-operations.md#quorum-bond-dan-slashing-2026-07-27)).

**Interaksi dengan degradasi finality-monitor — seluruh settlement lintas-pool
beku, tapi dana tidak terkunci permanen (2026-07-29).** Karena prasyarat ini
menuntut checkpoint **final** apa pun ukuran exchange, saat quorum
finality-monitor pool A degradasi (§Mode degradasi,
[`30-asset-chain-schema.md`](30-asset-chain-schema.md#materialized-state-dan-checkpoint))
**seluruh** exchange lintas-pool dari pool A berhenti — termasuk yang kecil, bukan
hanya over-cap. Ini konsekuensi jujur yang harus dinyatakan, bukan disembunyikan
di balik klaim "bukan freeze total" (yang cuma berlaku intra-pool). Supaya dana
sender tidak terkunci menunggu monitor pulih tanpa batas: `exchange_lock` yang
**tidak mencapai checkpoint-final dalam window** di-refund lewat `exchange_unlock`
idempotent (jalur recovery yang sudah ada di §Expiry dan unlock) — sender
mendapatkan saldonya kembali intra-pool, dan exchange dapat diulang setelah
monitor pulih. Yang beku adalah *penyelesaian* lintas-pool, bukan *dana* sender.

## Fee

Exchange v1 mengenakan `settlement_network_fee` DLabs kepada sender,
**default gram-native** — masuk `asset_fee_credits` sebagai entri
`role: asset_network_fee`, atomic dalam `SettlementCommit` yang sama, tunduk
persamaan konservasi fine mass biasa. Mode fiat
(`fiat_issuer_batch`/`fiat_direct`) tetap tersedia sebagai pilihan opsional
route, memakai `dlabs_fiat_fee` yang berjalan di `FeeBillingLedger`
terpisah (lihat [`40-network-and-issuer-fees.md`](40-network-and-issuer-fees.md)).
Destination issuer fee boleh fiat atau fine-mg dan ditampilkan terpisah.

## Failure semantics

- Gagal sebelum commit → tidak ada perpindahan final, lock dilepas.
- Commit terbit → kedua sisi berubah secara logical sekaligus.
- Replika terlambat melihat commit → state lokal stale, bukan settlement pincang.
- Conflicting commit untuk `settlement_id` sama → security incident dan
  settlement key suspension (key operational milik DLabs, bukan Root CA
  cold key — lihat
  [§Kontinuitas Root CA dan governance root](55-governance-recovery-operations.md#kontinuitas-root-ca-dan-governance-root)).
  **Kalau custody network itu ber-bond settlement**, conflicting commit dari
  `leader_id` berbeda pada `lease_seq` sama adalah `fork_evidence` yang men-slash
  bond settlement: `bond_slash` di `host_pool_id`, kompensasi dialokasikan ke
  issuer pool korban, dan efek dua-pool-nya dibawa **satu `SettlementCommit`**
  ber-`slash_distribution_ref` yang ditandatangani leader **penerus** (setelah
  `SettlementLeaderTransition`/suspension) — bukan konstruksi baru, melainkan
  mekanisme "satu event global authoritative" yang sama dengan exchange biasa
  ([`30-asset-chain-schema.md`](30-asset-chain-schema.md#bond-settlement-operator--per-custody-network-bukan-per-operator-2026-08-21),
  [`55-governance-recovery-operations.md`](55-governance-recovery-operations.md#quorum-bond-dan-slashing-2026-07-27)).
