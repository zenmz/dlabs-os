# Biaya DWallet — Gram-Native ke DLabs, Fiat Cuma Tampilan

> Bagian dari klaster [`README.md`](README.md).

## Keputusan utama

Network fee dan settlement fee DLabs **default di-credit dalam `fine_mg`**,
langsung ke wallet DLabs, atomic di block yang sama dengan transaksi itu
sendiri — bukan proses billing terpisah. Fiat **tidak pernah jadi jalur
nilai riil**; ia cuma representasi tampilan (lihat §Tampilan gram vs fiat)
atau, kalau pool memang memilihnya secara eksplisit, satu dari dua **mode
opsional** off-ledger (§2-3).

Ini membalik keputusan draf sebelumnya ("fiat default") — dikoreksi karena
satu-satunya kontrak yang benar-benar mengikat DWallet adalah gram
(`fine_mg`); memaksa fee lewat *payment rail* fiat pihak ketiga menambah
dependency eksternal yang tidak perlu untuk sesuatu yang bisa diselesaikan
di dalam ledger yang sudah ada.

## Kenapa DLabs benar-benar memegang gram meski fisik ada di custody pool

Ini pertanyaan yang wajar: kalau fee DLabs cuma `fine_mg` credit di
`PoolLedger`, sementara logam fisiknya duduk di custodian pool (bukan
brankas DLabs sendiri) — apa DLabs benar-benar "memegang" nilainya?

Jawabannya: DLabs memegangnya **persis seperti holder mana pun**, bukan lewat
mekanisme khusus. Model kepemilikan v1 sudah *pooled/unallocated* — klaim
atas pecahan lot bersama, bukan bar serial tertentu per pemilik (lihat
[`25-physical-verification.md`](25-physical-verification.md#model-kepemilikan-fisik)).
DLabs punya `WalletBindingCert` di tiap pool seperti member lain
(`20-trust-architecture.md` §DLabs sebagai billing identity). Begitu fee
ter-credit ke wallet itu:

1. Saldo itu otomatis masuk `total_liability_fine_mg` pool.
2. Invariant reserve yang sama berlaku untuk semua orang tetap menjaminnya:
   `eligible_reserve_fine_mg >= total_liability_fine_mg`
   ([`05-design-invariants.md`](05-design-invariants.md#2-reserve-dan-liability)).
3. Klaim ini **kriptografis provable** dan direkonsiliasi tiap
   `ReserveLiabilityCheckpoint` — sama kualitas jaminan yang dipunya setiap
   holder, tidak lebih lemah.

Kalau DLabs mau fisiknya sungguhan (jual, lebur, apa pun), DLabs redeem
lewat flow **persis sama** dengan holder biasa di
[`50-redemption.md`](50-redemption.md). Titik redemption itulah klaim
berubah jadi kepemilikan fisik aktual — sebelum itu, "memegang" berarti
memegang klaim yang dijamin sama seperti klaim siapa pun di pool, bukan
kepemilikan fisik tersegregasi.

## Tampilan gram vs fiat (unit display)

Setiap angka `fine_mg` di seluruh UI — bukan cuma fee — boleh ditampilkan
sebagai gram atau setara fiat lewat konversi harga spot:

```text
SpotPriceQuote {
  asset_spec_id,
  currency,
  price_per_gram_minor,
  source,
  as_of
}
```

Aturan keras: `SpotPriceQuote` **murni tampilan**. Ia:

- tidak pernah masuk signed object apa pun (`TransactionIntent`,
  `LedgerTransaction`, `MintAuthorization`, dst);
- tidak pernah menentukan hasil settlement;
- boleh basi/berbeda antar client tanpa mengubah kebenaran ledger, karena
  ledger tetap `fine_mg`.

Ini **beda** dari `FiatFeeQuote` di §3 — `FiatFeeQuote` itu authoritative
(signed DLabs, dipakai untuk membentuk kewajiban bayar riil) dan **hanya**
relevan kalau pool memang mengaktifkan mode `fiat_direct`. Jangan
tercampur: toggle tampilan selalu tersedia di semua pool; `FiatFeeQuote`
cuma ada kalau mode opsional itu aktif.

## Tiga mode settlement fee

```text
fee_settlement_mode:
  asset_credit | fiat_issuer_batch | fiat_direct
```

### 1. `asset_credit` — default

Fee di-credit sebagai `fine_mg` langsung ke wallet DLabs (role
`asset_network_fee` di `LedgerTransaction.credits`, lihat
[`30-asset-chain-schema.md`](30-asset-chain-schema.md)), dalam block yang
sama dengan transaksi itu:

1. transaksi (mint/transfer/exchange) dibentuk dengan exact metal
   debit/credit termasuk fee;
2. holder sign sekali — fee bukan langkah terpisah;
3. issuer append block; fee credit dan transaksi utama commit atomic;
4. fee mengikuti persamaan konservasi fine mass biasa
   (`sum(metal debits) = sum(metal credits)`), tidak ada pengecualian.

Tidak ada invoice, accrual checkpoint, atau payment rail eksternal — fee
sudah "lunas" begitu block commit. UI menampilkan nominalnya dalam gram,
dengan estimasi fiat opsional lewat `SpotPriceQuote` (§Tampilan gram vs
fiat).

### 2. `fiat_issuer_batch` — opsional

Issuer menjadi pihak billing ke DLabs lewat jalur off-ledger, kalau memang
disepakati (mis. issuer punya alasan pembukuan sendiri untuk tidak memakai
`asset_credit`):

1. transaksi committed (fee **tidak** ikut credit fine_mg di block ini);
2. issuer membuat `DlabsFeeAccrual` fiat;
3. accrual masuk `FeeBillingCheckpoint`;
4. DLabs menerbitkan invoice harian/mingguan/threshold;
5. issuer membayar fiat ke DLabs;
6. DLabs menerbitkan `FiatFeeSettlementReceipt`;
7. invoice ditandai settled.

Issuer bebas menentukan apakah fee tersebut ditagihkan ke member, dipotong
dari saldo fiat/prepaid member, atau disubsidi issuer.

### 3. `fiat_direct` — opsional

Member membayar langsung ke DLabs lewat payment rail eksternal, kalau pool
mengaktifkan mode ini:

1. wallet meminta signed `FiatFeeQuote` (authoritative, beda dari
   `SpotPriceQuote` tampilan);
2. member membayar lewat payment rail;
3. DLabs menerbitkan `FiatFeePaymentReceipt`;
4. wallet memasukkan receipt ref ke transaction intent;
5. issuer memverifikasi signature, amount, currency, payer, action, expiry,
   dan receipt belum pernah dipakai;
6. transaksi baru boleh committed.

Mode ini membutuhkan fee/payment service DLabs tersedia sebelum transaksi —
trade-off yang sengaja dihindari default `asset_credit`.

**Receipt belum-consumed boleh dipakai ulang; refund untuk yang tak
terpakai (2026-07-29).** `FiatFeePaymentReceipt` yang belum di-consume
(`used_by_tx_id: null`) — mis. transaksi terkait Aborted sebelum commit —
**boleh** dilampirkan ke retry action yang sama selama belum `expired`,
sehingga abort transien (network retry, validasi ulang) tidak memaksa
member bayar dua kali. Kalau member tidak retry dan receipt sampai
`expired` tanpa pernah dipakai, DLabs menerbitkan `FiatFeeRefundReceipt`
atas permintaan member — jalur ini belum terpakai secara default (idle),
bukan hangus otomatis.

## Unit fiat (kalau mode opsional dipakai)

Fiat selalu disimpan sebagai integer minor unit — berlaku untuk
`FiatFeeQuote`/accrual/invoice/receipt di mode opsional, **bukan** untuk
`SpotPriceQuote` tampilan (yang boleh berupa harga indikatif, bukan
kewajiban bayar):

```text
FiatAmount {
  currency: "IDR",
  amount_minor: 2500
}
```

Untuk IDR, `amount_minor` adalah rupiah integer. Float dilarang.

## Komponen biaya default

| Action | Fee DLabs | Fee pool lain | Billing default |
|---|---|---|---|
| Buat wallet | 0 | Membership/account fee opsional | — |
| `mint` | `mint_network_fee` (gram) | Assay/custody fee **fiat, off-ledger** (kesepakatan komunitas); issuer fee gram | Asset credit (DLabs) / off-ledger (assay-custody) |
| `transfer` | `transfer_network_fee` (gram) | Issuer processing fee | Asset credit |
| `exchange` | `settlement_network_fee` (gram) | Destination issuer fee | Asset credit |
| `redemption` | 0 default | Fabrication/packing/shipping/custodian fee **fiat, off-ledger** | Holder ke issuer/custodian, off-ledger |
| key rotation/freeze/recovery | 0 default | Opsional | — |

Fee assay/custody **default fiat dan off-ledger** — kesepakatan komunitas
langsung dengan vendor custodian/assayer mereka, sama sekali di luar
`FeeBillingLedger` atau ledger apa pun di DWallet. Lihat
[§Custodian dan assayer — dokumen digital, bukan wallet](#custodian-dan-assayer--dokumen-digital-bukan-wallet).

## `DlabsFeePolicy` — publikasi dan wewenang

`DlabsFeePolicy` **bukan** Root CA cert — beda objek, beda scope. Root CA
cert (lihat
[`20-trust-architecture.md`](20-trust-architecture.md#dlabs-sebagai-root-ca--pengesah-tunggal-pool))
cuma mengesahkan genesis pool; `DlabsFeePolicy` adalah rate card DLabs,
signed dan versioned sendiri (mirip struktur cert — ada signature,
version, chain — tapi bukan sertifikat kepercayaan network).

**`effective_from_sequence` dievaluasi per-pool, bukan skalar global
(2026-07-29).** `DlabsFeePolicy` adalah objek network-wide (satu per
`action`, direplikasi ke semua pool), tapi sequence ledger berjalan
independen tiap pool dengan throughput berbeda-beda — satu angka absolut
tidak bermakna sama di pool ber-throughput tinggi vs rendah (bisa langsung
lewat di satu pool, nyaris tak pernah tercapai di pool lain). Gate sequence
**bukan** "sequence global N", melainkan "sequence pool masing-masing
mencapai N block sejak `published_at`" — dievaluasi per-pool independen.
Cutover tetap koheren karena `effective_not_before` (wall-clock, lihat
§Notice window di bawah) berlaku sama untuk semua pool; gate sequence
cuma mencegah versi baru berlaku sebelum ada minimal N block berlalu
sejak publikasi di pool yang bersangkutan.

**Nominal/formula fee ditetapkan sepihak oleh DLabs**, tidak butuh
ratifikasi pool — sama seperti provider mana pun menetapkan tarifnya
sendiri. Publikasi versi baru: DLabs sign `DlabsFeePolicy` baru,
`supersedes_policy_ref` merantai ke versi lama, `effective_from_sequence`
jadi titik cutover (nomor sequence ledger pool, bukan tanggal kalender —
deterministik terhadap urutan block). Objek ini kecil, direplikasi lewat
DocStore, jalur yang sama dengan cert lain — `active_fee_policy_refs` di
`DlabsBillingCert` (`20-trust-architecture.md` §DLabs sebagai billing
identity) menunjuk ke versi aktif.

**Yang jadi wewenang pool** hanya **pilihan mode settlement**
(`asset_credit` vs `fiat_issuer_batch`/`fiat_direct`) — itu keputusan
governance proposal pool sendiri (lihat
[`55-governance-recovery-operations.md`](55-governance-recovery-operations.md#governance-pool)),
bukan nominal fee-nya.

```text
DlabsFeePolicy {
  policy_id,
  version,
  action,
  formula: fixed_fine_mg | basis_points_of_amount,
  value,
  min_fine_mg,
  max_fine_mg,
  max_delta_bps,
  rounding: fine_mg_ceil | fine_mg_floor | fine_mg_nearest,
  payer: issuer | sender | depositor,
  settlement_mode,
  dlabs_wallet_ref,
  published_at,
  effective_not_before,
  effective_from_sequence,
  supersedes_policy_ref,
  DLabs_signatures[]
}
```

**Multisig wajib.** `DLabs_signatures[]` menggantikan single signature —
key penandatangan `DlabsFeePolicy` diperlakukan setingkat Root CA/governance
pool (§Kontinuitas Root CA dan governance root,
[`55-governance-recovery-operations.md`](55-governance-recovery-operations.md#kontinuitas-root-ca-dan-governance-root)),
bukan key operasional tunggal. Ini murni menahan kompromi satu key —
blast radius kompromi `DlabsFeePolicy` network-wide (semua pool sekaligus),
lebih luas dari kompromi issuer manapun yang cuma kena satu pool. Syarat
minimum distinct-entity antar penandatangan (2026-07-27) yang sekarang
wajib untuk `IssuerQuorumCert`/`SettlementOperatorQuorumCert`
([`30-asset-chain-schema.md`](30-asset-chain-schema.md#issuer-quorum-dan-leader-lease))
idealnya berlaku sama di sini — tapi sama seperti Root CA sendiri
([§Kontinuitas Root CA dan governance root](55-governance-recovery-operations.md#kontinuitas-root-ca-dan-governance-root)),
tidak ada otoritas eksternal di atas DLabs untuk menegakkannya; kepatuhan
tetap self-attested.

**Cap delta per versi.** `max_delta_bps` membatasi kenaikan maksimum
`value` versi baru terhadap versi yang ditunjuk `supersedes_policy_ref`,
untuk `action`/`formula` yang sama. Verifier mana pun menolak versi baru
yang melanggar batas ini secara deterministik — pola yang sama dengan
`min_fine_mg`/`max_fine_mg` yang sudah ada. Ini membatasi kerusakan
maksimum per insiden baik dari key yang dibobol maupun dari DLabs sendiri
yang berubah pikiran secara sepihak.

**Ganti `formula` tidak boleh melewati cap delta (2026-07-29).** Guard di
atas ("untuk `action`/`formula` yang sama") awalnya berarti versi baru yang
mengganti `formula` (mis. `fixed_fine_mg` → `basis_points_of_amount`) lolos
tanpa cek delta sama sekali — `value` mentah antara dua formula berbeda
tidak terbanding, jadi kenaikan efektif bisa lipat ratusan kali dan tetap
"sah" karena `max_delta_bps` tidak pernah dievaluasi. Verifier **wajib**
menghitung delta pada **realized fee** di beberapa titik `nilai(tx)` acuan
(policy parameter — mis. persentil kecil/menengah/besar dari distribusi
transaksi historis pool, lihat tabel B di
[`60-open-questions.md`](60-open-questions.md#b-default-prototype)),
membandingkan fee versi lama vs baru di titik acuan yang sama terlepas dari
`formula`-nya, dan menolak versi baru yang rasio kenaikannya di titik mana
pun melebihi `max_delta_bps` — bukan membandingkan `value` mentah. Ini
menutup jalur bypass sambil tetap mengizinkan DLabs mengganti struktur
formula secara legitimate (asal besaran efektifnya tetap dalam batas delta).

**Notice window.** Issuer wajib menolak memperlakukan versi baru sebagai
aktif sebelum `effective_not_before` (wall-clock) terlampaui, **walau**
`effective_from_sequence` sudah tercapai lebih dulu — dua syarat, bukan
salah satu. `published_at` menjadi titik rujukan window itu diukur. Ini
menghapus elemen kejutan instan, memberi member waktu bereaksi (redeem,
pindah pool, eskalasi publik) sebelum fee baru benar-benar memotong saldo.

**Korroborasi independen wajib, bukan klaim wall-clock issuer sendiri
(2026-07-27).** Cek `effective_not_before` di atas rentan kalau cuma
mengandalkan wall-clock lokal issuer — node issuer yang kompromi (atau
sekadar clock-nya salah/di-skew) bisa mengklaim waktu sudah lewat lebih
cepat dari sebenarnya dan menerapkan tarif baru sebelum member sempat
bereaksi, membalikkan tujuan notice window itu sendiri. Ini sama kelasnya
dengan alasan `SpotPriceQuote` dilarang masuk perhitungan fee (§Spot price
tidak pernah masuk perhitungan fee authoritative di bawah) — satu sumber
non-deterministik yang bisa dimanipulasi tidak boleh jadi dasar keputusan
finansial. Karena itu, block pertama yang menerapkan `DlabsFeePolicy` versi
baru wajib dikorroborasi minimal satu `monitor_signature` independen —
korroborasi auditor tunggal opsional di `PoolCheckpoint`
([`30-asset-chain-schema.md`](30-asset-chain-schema.md#materialized-state-dan-checkpoint)),
**bukan** `finality_cert` quorum M-of-N finality-monitor yang jadi syarat
finalitas reset-cap di pool ber-bond — dua konstruk berbeda yang kebetulan
sama-sama disebut "korroborasi checkpoint"; di sini dijadikan **syarat**
(satu tanda tangan auditor independen sudah cukup), bukan opsional. Tanpa
korroborasi itu, verifier lain memperlakukan penerapan versi baru sebagai
belum sah dan menolaknya sampai korroborasi tersedia. Penerapan dini tanpa
korroborasi yang sah masuk kategori fee incident
([`55-governance-recovery-operations.md`](55-governance-recovery-operations.md#fee-incident)).

**Yang sengaja tidak diambil**: ratifikasi pool atas nominal fee (wewenang
pool tetap hanya pada pemilihan mode settlement, bukan nominalnya — lihat
paragraf di atas). Mengembalikan wewenang nominal ke governance proposal
tiap pool adalah perubahan filosofi yang lebih besar, menambah kompleksitas
koordinasi persis yang dihindari desain ini di tempat lain (issuer tidak
quorum-per-transaksi, DLabs tidak sign transaksi intra-pool) — kalau nanti
memang diinginkan, itu keputusan terpisah yang perlu dipertimbangkan ulang.

Default paling sederhana memakai `fixed_fine_mg` per action. Formula
berbasis persentase (`basis_points_of_amount`) dihitung dari **`fine_mg`
transaksi itu sendiri** — bukan dari nilai fiat spot — lalu dibulatkan ke
integer memakai `rounding` yang eksplisit di policy, dengan `min_fine_mg`/
`max_fine_mg` sebagai batas.

**Tie-break `fine_mg_nearest` dikunci round-half-up (2026-08-21).** Nilai yang
jatuh tepat di tengah dibulatkan **ke atas**, dihitung dari sisa pembagian
integer — tanpa satu pun operasi floating point. Ini bukan `policy parameter`:
kalau dibiarkan "terserah implementasi", dua node menghitung fee berbeda untuk
transaksi yang sama lalu saling menolak block-nya, dan gejalanya akan terlihat
seperti fork padahal cuma beda pembulatan satu mg. Karena input dan output sama-sama `fine_mg`,
perhitungan fee **sepenuhnya deterministik**: dua verifier mana pun dapat
angka yang sama dari data ledger + `policy_hash`, tanpa perlu spot price.

**Spot price tidak pernah masuk perhitungan fee authoritative.** Ini yang
menjaga aturan keras "`SpotPriceQuote` murni tampilan" (§Tampilan gram vs
fiat) tetap konsisten — tidak ada jalur di mana harga spot yang bisa
basi/berbeda antar client memengaruhi nominal `fine_mg` yang benar-benar
masuk block. (Draf sebelumnya sempat memakai `basis_points_of_spot_estimate`
yang menghitung fee dari estimasi fiat; itu ditinggalkan justru karena
membuat fee bergantung sumber spot non-deterministik.)

## `LedgerTransaction` — fee gram-native (default)

Lihat skema penuh di
[`30-asset-chain-schema.md`](30-asset-chain-schema.md#canonical-transaction).
Fee masuk `credits` dengan `role: asset_network_fee`, sebaris dengan
`recipient`/`issuer_fee` — bukan objek terpisah:

```text
credits: [
  {member_id, account_id: recipient_account, fine_mg: 1_000_000, role: recipient},
  {member_id, account_id: issuer_fee_account, fine_mg: 5_000, role: issuer_fee},
  {member_id: dlabs_member_id, account_id: dlabs_wallet, fine_mg: 3_500, role: asset_network_fee}
]
```

## Contoh transfer — asset credit (default)

Budi mengirim 1.000.000 fine mg kepada Rani. Fee DLabs 3.500 fine mg dan
issuer fee 5.000 fine mg, atomic dalam satu block:

```text
PoolLedger logam:
  debit Budi               1,008,500 fine mg
  credit Rani              1,000,000 fine mg
  credit issuer fee            5,000 fine mg
  credit DLabs (asset_network_fee) 3,500 fine mg
```

Tampilan UI (opsional, lewat `SpotPriceQuote`): "Fee jaringan DLabs 3.500 mg
(≈ Rp 2.500)" — angka Rupiah itu murni estimasi, tidak pernah masuk block
di atas.

## Contoh mode opsional — issuer batch

Kalau pool memilih `fiat_issuer_batch`, fee TIDAK ikut credit fine_mg di
block transaksi; jalannya terpisah:

```text
PoolLedger logam:
  debit Budi               1,005,000 fine mg
  credit Rani              1,000,000 fine mg
  credit issuer fee            5,000 fine mg

FeeBillingLedger fiat (terpisah, cuma ada kalau mode ini aktif):
  accrue DLabs fee              IDR 2,500
  billed party                  Issuer A
  source tx                     tx_...
```

```text
DlabsFeeAccrual {
  accrual_id, pool_id, issuer_id, source_tx_id, action,
  payer_member_id?, billed_party: issuer_id,
  currency, amount_minor, fee_policy_ref, occurred_at, issuer_signature
}

FeeBillingCheckpoint {
  pool_id, issuer_id, currency, up_to_pool_sequence,
  accrual_root, accrued_minor, invoiced_minor, paid_minor,
  outstanding_minor, issuer_signature, DLabs_signature?
}

DlabsFeeInvoice {
  invoice_id, issuer_id, currency, accrual_refs_root,
  gross_minor, adjustments_minor, net_due_minor, due_at, DLabs_signature
}

FiatFeeSettlementReceipt {
  receipt_id, invoice_id, issuer_id, currency,
  paid_minor, payment_reference_hash, paid_at, DLabs_signature
}
```

Accrual fiat bukan credit/debit `PoolLedger` logam — persamaan logam tetap
`sum(metal_debits_fine_mg) = sum(metal_credits_fine_mg)`, mode ini cuma
menambah satu ledger fiat paralel di luar itu.

## Contoh mode opsional — direct fiat

```text
FiatFeeQuote {
  quote_id, action: transfer, payer_member_id, source_account_id,
  currency: IDR, amount_minor: 2500, valid_until, DLabs_signature
}

FiatFeePaymentReceipt {
  receipt_id, quote_id, payer_member_id, currency: IDR,
  paid_minor: 2500, payment_reference_hash, used_by_tx_id: null,
  DLabs_signature
}
```

Issuer menandai receipt consumed secara idempotent saat transaksi committed.
Receipt yang sama tidak dapat dipakai dua kali.

## Overdue dan dispute (mode fiat opsional saja)

Kalau invoice issuer (mode `fiat_issuer_batch`) overdue:

1. status billing `warning`;
2. setelah grace period, mint/exchange baru dapat disuspend;
3. transfer/redemption holder dapat tetap berjalan sesuai pool policy agar
   member tidak terkunci karena masalah billing issuer;
4. adjustment wajib signed DLabs dan issuer;
5. invoice/receipt tidak boleh dihapus atau diedit diam-diam.

Default `asset_credit` tidak punya konsep overdue — fee sudah lunas begitu
block commit.

## Fee issuer dan custodian

Fee issuer memakai `fine_mg` (bagian ledger, konsisten dengan default
gram-native). Fee custodian/assayer **default fiat, off-ledger** — lihat
section berikut. Kalau ada campuran mode, tetap wajib explicit di quote dan
intent, dan UI dilarang menggabungkan fee fiat dan logam menjadi satu angka
tanpa breakdown.

## Custodian dan assayer — dokumen digital, bukan wallet

Custodian dan assayer **tidak punya wallet secara default**. Yang mereka
pegang untuk network adalah dokumen digital — sertifikat/attestation
(`ReserveLotAttestation.assay_report_hash`, `CustodyTransferCertificate`,
dst, lihat [`25-physical-verification.md`](25-physical-verification.md)) —
bukan klaim `fine_mg`.

Fee jasa mereka (assay, penyimpanan, handling) **murni fiat dan off-ledger**
— kesepakatan komunitas/pool langsung dengan vendor custodian/assayer,
sepenuhnya di luar `FeeBillingLedger` maupun `PoolLedger`. DWallet tidak
mencatatnya sama sekali; ini kontrak jasa biasa di luar protokol.

**Pengecualian**: kalau custodian atau assayer memang memilih **jadi bagian
network** — opt-in menjadi member seperti DLabs (`MemberRecord` +
`WalletBindingCert` sendiri) — barulah mereka bisa menerima fee dalam
`fine_mg`. Ini bukan privilese otomatis dari role custodian/assayer, sama
persis proses join member biasa
([`10-identity-and-trust-net.md`](10-identity-and-trust-net.md)).

## Genesis fee — satu-satunya fee fiat yang wajib (bukan opsional)

Semua fee di atas gram-native atau opsional-fiat-atas-pilihan. Ada satu
pengecualian yang **memang harus** fiat, bukan soal preferensi: **genesis
fee**, biaya penerbitan sertifikat Root CA saat pool baru pertama kali
disahkan DLabs (lihat
[`20-trust-architecture.md`](20-trust-architecture.md#dlabs-sebagai-root-ca--pengesah-tunggal-pool)).

Alasannya murni teknis: saat ceremony genesis berlangsung, `PoolLedger`
pool itu **belum eksis** — belum ada wallet issuer, belum ada
`WalletBindingCert` DLabs di pool tersebut, belum ada `fine_mg` apa pun
untuk dipindahkan. Tidak ada jalur gram-native yang mungkin dipakai untuk
membayar DLabs di titik ini — beda dari fee lain yang selalu punya ledger
aktif untuk dijadikan tempat credit.

Genesis fee karena itu **one-time, fiat, off-ledger** — dibayar
sebelum/selama ceremony genesis, sama sekali di luar `PoolLedger` maupun
`FeeBillingLedger`. Polanya identik dengan fee custodian/assayer
(§Custodian dan assayer): kesepakatan komunitas-DLabs langsung, tidak
punya schema ledger karena memang tidak perlu — DWallet tidak mencatatnya
sebagai transaksi apa pun.

**Renewal cert (lihat §Masa berlaku dan auto-renewal di
`20-trust-architecture.md`) TIDAK punya fee terpisah dari ini.** Begitu
pool sudah genesis dan punya ledger aktif, `asset_network_fee` gram-native
yang sudah mengalir terus-menerus dari transaksi pool itu sendiri jadi
syarat sekaligus "pembayaran" auto-renewal — tidak ada invoice, tidak ada
transfer fiat kedua. Genesis fee cuma berlaku **satu kali**, di titik
sebelum ledger ada.

## Jika suatu pool memilih mode fiat opsional

Mode `fiat_issuer_batch`/`fiat_direct` tetap valid pilihan pool, tapi bukan
default dan tidak menggantikan ledger gram — fee-nya berjalan di
`FeeBillingLedger` paralel, terpisah total dari `PoolLedger` fine_mg. Tidak
ada kewajiban memakai mode ini.

## DLabs menarik fiat — topup provider, bukan redemption rutin

DLabs beroperasi nyata (gaji, infrastruktur) dan butuh fiat, tapi redemption
fisik (`50-redemption.md`) sengaja mahal dan jarang — assay ulang, custody
handling, logistik. Memakainya rutin untuk kebutuhan cash operasional akan
memicu churn mint/redeem yang justru ingin dihindari desain ini.

**Mekanisme yang direkomendasikan: DLabs menjual sebagian saldo `fine_mg`
miliknya ke member yang memang ingin menambah kepemilikan emas ("topup"),
lewat transfer intra-pool biasa — bukan mint, bukan redemption:**

```text
DlabsTopupQuote {
  quote_id,
  pool_id,
  fine_mg_offered,
  price_per_gram_minor,
  currency,
  valid_until,
  DLabs_signature
}
```

1. DLabs menerbitkan `DlabsTopupQuote` (harga referensi dari
   `SpotPriceQuote`, bukan dipatok sepihak tanpa dasar);
2. member yang berminat bayar fiat ke DLabs off-ledger (bank/QRIS), sama
   pola dengan `FiatFeeQuote`/`FiatFeePaymentReceipt` di §3;
3. setelah pembayaran dikonfirmasi, DLabs sign **transfer biasa** —
   `fine_mg` berpindah dari wallet DLabs ke wallet member;
4. **tidak ada mint** (tidak ada allocation/reserve baru), **tidak ada
   redemption** (logam fisik tidak pernah keluar custody) — cuma label
   kepemilikan di ledger yang pindah.

Efeknya: gold tetap di dalam pool, permintaan member yang mau menambah
saldo gram sebagian terpenuhi dari saldo DLabs alih-alih selalu memicu
deposit fisik baru — **mengurangi** churn mint di network, bukan menambah.
DLabs dapat fiat langsung dari pembeli, bukan dari redemption.

Ini **bukan mekanisme protokol wajib** — pilihan bisnis DLabs, kesepakatan
DLabs↔komunitas per pool lewat governance proposal
([`55-governance-recovery-operations.md`](55-governance-recovery-operations.md#governance-pool)),
bukan invariant DWallet. Alternatif penetapan harga lewat lelang (bukan
quote harga tetap) dipertimbangkan tapi ditunda — menambah kompleksitas
timing/bid tanpa manfaat jelas dibanding quote near-spot untuk v1.
