# Arsitektur TrustNet, Role, Certificate, dan Key Separation

> Bagian dari klaster [`README.md`](README.md).

## Trust dibentuk bertingkat

```mermaid
graph TD
    CA[DLabs Root CA]
    Root[Pool Governance Root]
    Founder[Founder Members]
    Member[MembershipCert]
    Binding[WalletBindingCert]
    Intent[Signed TransactionIntent]

    CA -->|mengesahkan genesis| Root
    Root --> Founder
    Founder -->|endorsement| Member
    Root -->|issuer approval| Member
    Member --> Binding
    Binding --> Intent
```

Tidak ada wallet “liar”. Kepercayaan transaksi berjalan mundur:

```text
TransactionIntent -> WalletBindingCert -> MembershipCert
-> introducer/issuer -> PoolGenesis governance key -> DLabs Root CA
```

Detail pengesahan Root CA ada di
[§DLabs sebagai Root CA](#dlabs-sebagai-root-ca--pengesah-tunggal-pool) di
bawah.

## Role

| Role | Wewenang |
|---|---|
| DLabs Root CA | Mengesahkan genesis pool baru; satu-satunya pengesah agar pool diakui network. |
| Pool governance root | Menerbitkan/mencabut role certificate dan pool policy. |
| Founder/member introducer | Mengenalkan member baru dan menandatangani endorsement. |
| Membership operator | Menilai endorsement dan menerbitkan MembershipCert. |
| Issuer | Membuka account, menerbitkan WalletBindingCert, sequence PoolLedger. Boleh berupa quorum M-of-N dengan satu leader aktif dan failover cepat, bukan cuma single-key — lihat [`55-governance-recovery-operations.md`](55-governance-recovery-operations.md#issuer-leadership-transition-quorum-failover). |
| Allocation authority | Mengalokasikan reserve ke issuer. |
| Settlement operator | Memfinalisasi exchange lintas-pool — dioperasikan DLabs (operational service, disertifikasi Root CA), lihat [§Dua peran DLabs](#dua-peran-dlabs-verifier-pasif-vs-settlement-operator-aktif) di bawah. |
| Custodian | Menyimpan lot dan attest handover fisik. Tidak punya wallet default — fee jasanya fiat/off-ledger, kecuali opt-in jadi member network. |
| Assayer | Attest mass/fineness. Tidak punya wallet default — sama seperti custodian. |
| Auditor/monitor | Reconcile reserve, liability, directory, fee, fork; independen dari custodian/assayer, punya akses fisik langsung ke vault (bukan cuma review dokumen) — lihat [§Independensi dan akses fisik auditor](#independensi-dan-akses-fisik-auditor) di bawah. |
| Holder/member | Mengendalikan wallet dan sign debit intent. |
| DLabs billing identity | Identity/certificate tujuan invoice dan verifikasi fee receipt. |

Satu organisasi boleh mengisi beberapa role saat bootstrap, tetapi certificate,
key, approval, dan audit log tetap dipisahkan.

Key Root CA, governance pool, membership operator, member identity, allocation,
settlement, issuer ledger, custodian, assayer, wallet master/spend/recovery,
`DlabsFeePolicy` signing, dan iroh transport tidak boleh sama.

**Key `DlabsFeePolicy` wajib M-of-N multisig**, disamakan perlakuannya
dengan Root CA dan governance pool (§Kontinuitas Root CA dan governance root
di
[`55-governance-recovery-operations.md`](55-governance-recovery-operations.md#kontinuitas-root-ca-dan-governance-root)),
bukan lagi key operasional tunggal — lihat
[`40-network-and-issuer-fees.md`](40-network-and-issuer-fees.md#dlabsfeepolicy--publikasi-dan-wewenang)
untuk detail cap delta dan notice window yang menyertainya.

## Independensi dan akses fisik auditor

Kriptografi cuma membuktikan integritas *klaim* di ledger, bukan keberadaan
logam fisik (lihat
[`25-physical-verification.md`](25-physical-verification.md#proof-of-reserve-yang-jujur)).
Kalau auditor cuma mencocokkan dokumen yang sama-sama ditandatangani
custodian+assayer, itu tidak menambah kepercayaan independen — cuma
verifikasi konsistensi klaim mereka sendiri. Empat syarat berikut
menjembatani gap itu:

1. **Independensi struktural** — auditor bukan entitas yang sama atau
   berelasi finansial dengan custodian/assayer yang diauditnya.
2. **Akses fisik nyata** — auditor (atau perwakilan yang ditunjuk) berhak
   inspeksi langsung ke vault dan hitung inventaris sendiri, bukan cuma
   menerima laporan tertulis custodian.
3. **Jadwal tidak sepenuhnya bisa ditebak** — kombinasi audit terjadwal
   rutin dan kunjungan sewaktu-waktu (unannounced), supaya tidak bisa
   "dipersiapkan" custodian sebelumnya.
4. **Hak member memicu audit ad-hoc** — bukan cuma inisiatif auditor;
   quorum member tertentu bisa memaksa audit tambahan di luar jadwal kalau
   ada kecurigaan.

Ini mengurangi probabilitas kolusi, **bukan menghilangkannya** — kolusi
custodian+allocation authority+auditor tetap risiko residu yang diakui
jujur di [`15-threat-model.md`](15-threat-model.md#yang-dapat-menembus-model).

## Independensi monitor untuk korroborasi checkpoint

Section di atas menjamin auditor independen dari **custodian/assayer** (yang
diaudit fisik). Ada fungsi kedua yang independensinya terhadap pihak berbeda:
`monitor_signature` pada `PoolCheckpoint`. Di pool ber-bond, tanda tangan itu
bukan lagi korroborasi opsional melainkan **penentu finalitas** yang mereset
`exposure_cap_fine_mg`
([`30-asset-chain-schema.md`](30-asset-chain-schema.md#materialized-state-dan-checkpoint)).
Kalau monitor yang menandatangani checkpoint adalah entitas yang sama atau
berelasi dengan **issuer**, "checkpoint final" bisa dipalsukan berpasangan
dengan issuer dan invariant `cap ≤ bond` runtuh — persis pola kegagalan yang
ditutup aturan `organization_ref` distinct pada issuer quorum
([`30-asset-chain-schema.md`](30-asset-chain-schema.md#issuer-quorum-dan-leader-lease)).

Karena itu monitor yang mengkorroborasi checkpoint reset-cap tunduk syarat
paralel:

1. **MonitorCert ber-`organization_ref`.** Governance root menerbitkan
   `MonitorCert` untuk tiap monitor, membawa `organization_ref` sama seperti
   anggota issuer quorum.
2. **Disjoint dari issuer.** `organization_ref` monitor yang tanda tangannya
   dihitung untuk reset-cap **tidak boleh** sama dengan `organization_ref` mana
   pun di `IssuerQuorumCert` pool yang berlaku. Monitor yang berbagi entitas
   dengan issuer tidak menambah kesaksian independen.
3. **Distinct antar-monitor.** Kalau pool mensyaratkan lebih dari satu
   `monitor_signature`, jumlah `organization_ref` distinct di antara penandatangan
   harus memenuhi ambang `min_independent_monitors` (policy parameter) — supaya
   satu entitas tak bisa mengisi seluruh kuota monitor sendirian.
4. **Ditegakkan dua titik.** Governance root menolak menerbitkan `MonitorCert`
   yang melanggar, dan **node** menolak checkpoint reset-cap yang tanda tangan
   monitornya gagal cek disjoint/distinct saat validasi (paralel aturan validasi
   poin 14, [`30-asset-chain-schema.md`](30-asset-chain-schema.md#validasi-minimum-node)).

**Backstop yang tak bisa berkolusi: external anchor.** Monitor internal, sebanyak
apa pun dan seindependen apa pun klaimnya, secara prinsip masih bisa berkolusi
di bawah satu *beneficial owner* yang sama — sama seperti residual issuer quorum,
governance root/Root CA cuma memverifikasi `organization_ref` yang **diklaim**,
bukan membuktikan independensi hukum riil. Satu-satunya saksi yang tak bisa
dipaksa berkolusi adalah `external_anchor_ref` ke chain publik
([`30-asset-chain-schema.md`](30-asset-chain-schema.md#materialized-state-dan-checkpoint)):
begitu checkpoint ter-anchor, keberadaannya bisa dibuktikan siapa pun di luar
network. Karena itu untuk pool bernilai tinggi yang pasokan monitor independennya
tipis, **anchoring adalah penutup terakhir** — bukan pengganti monitor, tapi
lapisan yang bertahan bahkan saat seluruh monitor internal berkolusi. Residual
akhirnya jujur: kolusi monitor+issuer di bawah satu beneficial owner **plus**
absennya anchor tetap dapat menembus model (lihat
[`15-threat-model.md`](15-threat-model.md#yang-dapat-menembus-model)).

## Certificate graph

```mermaid
graph TD
    CA[DLabs Root CA Cert]
    Root[PoolGovernanceCert]
    CA -->|mengesahkan genesis| Root
    Root --> Membership[MembershipSigningCert]
    Root --> Issuer[IssuerCert]
    Root --> Allocation[AllocationSigningCert]
    Root --> Settlement[SettlementSigningCert]
    Root --> Custodian[CustodianCert]
    Root --> Assayer[AssayerCert]
    Root --> Monitor[MonitorCert]
    Membership --> Member[MembershipCert]
    Issuer --> Wallet[WalletBindingCert]
```

## Status

- Member: `pending`, `active`, `suspended`, `exited`.
- Wallet binding: `active`, `frozen`, `retired`.
- Issuer/role cert: `active`, `suspended`, `wind_down`, `revoked`.

Status baru tidak menghapus histori. Transaksi lama tetap menampilkan member dan
binding yang berlaku pada sequence saat itu.

## DLabs sebagai billing identity

Setiap pool yang bergabung wajib membuat:

```text
MemberRecord: DLabs
DlabsBillingCert {
  dlabs_member_id,
  billing_pubkey,
  supported_currencies,
  billing_endpoint,
  active_fee_policy_refs
}
```

Seluruh anggota pool tahu identity pihak yang menagih fee dan dapat memverifikasi
policy, invoice, quote, serta receipt DLabs. Jika pool memilih mode
`asset_credit` (default), barulah dibuat `WalletBindingCert` khusus fee logam
DLabs — di mode fiat opsional cukup `DlabsBillingCert` tanpa wallet logam.

**DLabs tidak masuk lewat flow member biasa (2 introducer + issuer approval).**
DLabs adalah role level-network yang disertifikasi Root CA, bukan peer komunitas
yang perlu di-endorse. `MemberRecord`/`DlabsBillingCert` DLabs dibuat oleh
**governance root pool sebagai tindakan governance**: di pool baru ia bagian
`PoolGenesis` (§Bootstrap); untuk pool yang sudah berjalan lalu bergabung ke
network belakangan (mendapat pengesahan Root CA setelah genesis), governance
root menerbitkannya lewat governance proposal biasa (lihat
[`55-governance-recovery-operations.md`](55-governance-recovery-operations.md#governance-pool))
saat mengadopsi hubungan billing — bukan lewat endorsement introducer. Aturan
2 introducer tetap khusus untuk member komunitas manusia/organisasi biasa.

## Bootstrap

Pool genesis memuat:

- governance pubkey;
- founder member list;
- issuer/custodian/assayer cert;
- DLabs member + billing certificate;
- minimum introducer count;
- **asset spec** (dipilih dari registry kanonik DLabs, bukan didefinisikan
  pool sendiri — lihat
  [`25-physical-verification.md`](25-physical-verification.md#assetspec--registry-kanonik-dlabs))
  dan fee policy awal;
- TrustDirectory genesis checkpoint;
- **(pool ber-bond saja)** `IssuerQuorumCert` awal,
  `FinalityMonitorQuorumCert` awal, dan `QuorumBond` `active` untuk **setiap**
  anggota leader-eligible di kedua cert itu — lihat §Bond genesis di bawah.

### Bond genesis — kenapa harus di sini, bukan sesudah block pertama

Pool yang mengaktifkan `QuorumBond` tunduk aturan validasi #15 sejak **block
pertama**: `exposure_cap_fine_mg` tidak boleh melebihi `min(bonded_fine_mg)`
atas seluruh anggota leader-eligible, dan tidak boleh ada anggota
leader-eligible tanpa bond active
([`30-asset-chain-schema.md`](30-asset-chain-schema.md#validasi-minimum-node)).
Kalau bond baru bisa dipasang lewat action `bond_lock` **di dalam** ledger,
block pertama mustahil lolos — bond butuh block, block butuh bond.

Jalan keluarnya bukan pengecualian, melainkan urutan: **lot penopang bond hidup
di custody network, bukan di ledger pool.** `ReserveLotAttestation` +
`custody_status` ditandatangani custodian/assayer/allocation authority sebelum
pool ada ([`25-physical-verification.md`](25-physical-verification.md#objek-reserve)),
jadi `custody_ref` tiap `QuorumBond` sudah dapat dirujuk saat ceremony genesis.
`PoolGenesis` mencatat bond-bond itu sebagai keadaan awal (lot bersangkutan
sudah `bonded`, karena itu di luar `eligible_reserve_fine_mg` sejak awal —
invariant #2), dan `exposure_cap_fine_mg` awal ditetapkan ≤ `min` di antaranya.
Perubahan sesudahnya baru lewat `bond_lock`/`bond_release` biasa dengan penjaga
atomik #16. Bond genesis wajib memenuhi `custody_network_id` yang sama dengan
pool — syarat yang sama dengan bond mana pun sesudahnya.

Pool yang **tidak** ber-bond tidak memuat blok ini sama sekali; ia berjalan tanpa
`exposure_cap_fine_mg` (fork tetap terdeteksi & di-suspend, hanya tanpa
kompensasi ekonomi).

Setelah genesis, semua member/wallet baru mengikuti endorsement dan binding flow,
bukan ditambahkan langsung melalui edit database.

## DLabs sebagai Root CA — pengesah tunggal pool

`governance pubkey` di atas bukan kunci yang independen dibuat pool itu sendiri.
Siapa pun secara teknis boleh menjalankan software pool, tetapi pool baru
**tidak otomatis jadi bagian network DWallet**. Genesis hanya sah bila
ditandatangani DLabs sebagai **Root CA tunggal**: DLabs menerbitkan sertifikat
root yang mengesahkan governance pubkey pool tersebut, sehingga pool itu
dikenal dan dipercaya seluruh network DWallet lain.

```mermaid
graph TD
    Root[DLabs Root CA]

    Root -->|mengesahkan genesis| PoolA[Pool A — governance root sendiri]
    Root -->|mengesahkan genesis| PoolB[Pool B — governance root sendiri]

    PoolX[Pool X — governance root sendiri]

    PoolA <-->|SettlementCommit| PoolB

    style PoolX stroke-dasharray: 5 5
    PoolX -.->|tidak disahkan Root CA -> terisolasi, tidak ada settlement| Root
```

Pool A dan Pool B tetap federated satu sama lain — masing-masing punya
governance root, issuer sequencer, TrustDirectory sendiri (lihat
[`28-pool-boundary.md`](28-pool-boundary.md)) — tetapi keduanya bisa saling
exchange (lihat [`45-cross-pool-exchange.md`](45-cross-pool-exchange.md))
justru karena **sama-sama disahkan Root CA yang sama**. Pool X yang genesis-nya
tidak disahkan DLabs tetap bisa berjalan secara teknis, tetapi terisolasi dari
network: tidak ada `SettlementCommit` yang menghubungkannya ke pool mana pun di
bawah Root CA DLabs. Satu-satunya jalur pemindahan nilai ke/dari pool semacam
itu adalah redeem fisik dan mint ulang dari nol — lihat
[`45-cross-pool-exchange.md`](45-cross-pool-exchange.md#exchange-lintas-root-ca).

DLabs sebagai Root CA tidak menggantikan governance root pool: DLabs tidak ikut
menandatangani `MembershipCert`, `IssuerCert`, atau `WalletBindingCert`
(itu tetap wewenang governance root masing-masing pool, lihat tabel Role di
atas). Peran Root CA hanya satu titik: mengesahkan bahwa governance pubkey
pool itu sah untuk diakui network — setara certificate authority yang
menandatangani sertifikat pool, bukan operator harian pool.

## Masa berlaku dan auto-renewal cert

Cert Root CA (genesis signature di atas) **punya masa berlaku**, bukan sah
selamanya — default 12 bulan (`policy parameter`, lihat tabel B di
[`60-open-questions.md`](60-open-questions.md)). Ini bukan basa-basi
administratif: masa berlaku memberi titik rutin untuk rotasi key dan cek
ulang compliance (reserve coverage, insiden terbuka) tanpa perlu proses
darurat.

**Tidak ada grace period pasca-expired.** Cert kriptografis bersifat binary
— setiap pool lain yang memverifikasi `SettlementCommit` mengecek
`not_before`/`not_after` secara keras. Begitu melewati `not_after` tanpa
reissue, rantai sertifikat pool itu **wajib** ditolak seketika oleh seluruh
pool lain — tidak ada status antara "masih dipercaya tapi warning". Pool
yang cert-nya expired jatuh ke status **identik** dengan Pool X yang tak
pernah disahkan sejak awal (lihat diagram di atas): terisolasi dari
`SettlementCommit`, tapi tetap berjalan teknis.

Cek `not_after` dievaluasi terhadap **posisi `SettlementCommit` itu di
`SettlementCheckpoint`** — `up_to_commit_sequence` yang memuatnya
([`47-pool-exchange-store.md`](47-pool-exchange-store.md#checkpoint-dan-retention)) —
bukan wall-clock saat replika lain kebetulan memverifikasinya kembali, **dan
bukan `created_at` di dalam commit itu sendiri**. Alasannya: `created_at`
dilaporkan sendiri oleh settlement operator, sehingga operator yang cert
pool-nya sudah expired dapat mem-backdate commit baru dan tetap lolos cek —
sequence checkpoint tidak bisa dibackdate tanpa memalsukan rantai checkpoint
yang sudah direplikasi. Karena itu `not_after` cert dipetakan ke sequence
checkpoint pada saat penerbitan cert, dan itulah angka yang dibandingkan. `SettlementCommit` yang sah dibuat selagi cert masih berlaku tetap
sah selamanya sesudah cert expired — konsisten dengan finality di
[`05-design-invariants.md`](05-design-invariants.md#4-canonicality-dan-finality)
("commit historis tidak menjadi invalid") dan
[`45-cross-pool-exchange.md`](45-cross-pool-exchange.md#expiry-dan-unlock).
Yang ditolak seketika adalah `SettlementCommit` **baru** yang dibuat setelah
`not_after` — bukan pembatalan retroaktif commit lama. Ini beda dari
suspension/revocation aktif karena insiden, yang memang menandai cert tidak
sah sejak titik tertentu; expiry natural cuma menghentikan penerbitan commit
baru ke depan.

Sebagai gantinya, renewal terjadi lewat **renewal window sebelum expired**,
bukan grace sesudahnya — supaya rantai cert tidak pernah benar-benar putus
untuk pool yang lolos syarat.

**Auto-renewal berbasis threshold, bukan approval manual.** DLabs sudah
menerima `asset_network_fee` gram-native terus-menerus dari aktivitas pool
(lihat [`40-network-and-issuer-fees.md`](40-network-and-issuer-fees.md)) —
sinyal itu dipakai langsung sebagai dasar renewal, tanpa proses judgment
manusia dan tanpa fee renewal terpisah:

- Dicek dalam **trailing window** menjelang `not_after` (default 90 hari,
  bukan seluruh periode 12 bulan) — supaya pool yang aktif di awal lalu
  dorman di akhir tidak lolos gratis.
- Syarat lolos: (a) kumulatif `asset_network_fee` yang sudah dikreditkan ke
  DLabs dari pool itu dalam window ≥ threshold minimum kebijakan; (b)
  invariant kesehatan yang sudah ada tetap terjaga — reserve coverage 100%,
  tidak ada suspension/incident terbuka; (c) jumlah distinct counterparty
  pair (`member_id` pengirim ≠ `member_id` penerima) yang menyumbang fee itu
  dalam window ≥ minimum kebijakan (lihat §Anti-wash-trading threshold di
  bawah).
- Lolos ketiga syarat → reissue **otomatis**, cert baru menyambung sebelum
  cert lama expired. Tidak ada transaksi fee tambahan — network fee yang
  sudah mengalir itu sendiri yang jadi "pembayaran" renewal.
- Tidak lolos → cert dibiarkan expired natural, pool jatuh isolated seperti
  di atas. Pool tetap bisa **minta reissue manual kapan saja** untuk resume
  — tidak pernah ditolak permanen, cuma tidak otomatis.

**Anti-wash-trading threshold (2026-07-27).** Metrik (a) di atas rentan
digaming: governance root/operator pool bisa membuat beberapa wallet milik
diri sendiri lalu saling transfer bolak-balik untuk mengumpulkan
`asset_network_fee` murah tanpa aktivitas ekonomi riil, karena satu member
boleh punya banyak wallet ([`05-design-invariants.md`](05-design-invariants.md#1-identity-dan-trustnet)).
Dua penahan, bukan satu:

1. **Wajib** — transfer yang sender dan recipient resolve ke `member_id`
   yang sama (self-transfer) dikeluarkan dari cumulative `asset_network_fee`
   yang dihitung untuk threshold (a). Deteksi ini gratis: `wallet_binding_ref`
   di tiap `LedgerTransaction` sudah menunjuk `member_id` pemilik.
2. **Tambahan** — syarat (c) di atas: threshold kedua berbasis jumlah
   *distinct counterparty pair* (pasangan `member_id` berbeda yang benar-benar
   bertransaksi), bukan cuma volume fee. Ini menaikkan biaya serangan versi
   Sybil (banyak member_id berbeda dikendalikan operator sama) karena tiap
   member baru tetap harus lolos gate Sybil yang sudah ada (2 introducer aktif
   + issuer approval, [`15-threat-model.md`](15-threat-model.md#ancaman-dan-mitigasi)) —
   memanfaatkan friksi yang sudah didesain untuk masalah lain, bukan mekanisme
   baru dari nol.

Kedua syarat tetap murni cek angka deterministik dari data ledger yang sudah
ada — tidak menambah judgment call, konsisten dengan prinsip "siapa pun bisa
mengaudit sendiri kenapa suatu pool auto-renew atau tidak" di atas.

**Prinsip threshold: cost-recovery, bukan profit-gate.** Nilai threshold
`asset_network_fee` bukan angka arbitrer — ia didefinisikan sebagai **floor
pemulihan biaya**: kumulatif fee gram-native dari pool itu dalam trailing
window minimal harus menutup biaya marginal DLabs melayani pool tersebut
(infrastruktur verifikasi, ketersediaan settlement operator, dan amortisasi
operasi Root CA). Pool yang aktivitasnya membiayai layanannya sendiri
otomatis lolos; pool yang benar-benar dorman (nyaris tanpa transaksi setahun)
tidak membebani DLabs untuk terus disertifikasi gratis. Threshold **tidak
pernah** dinaikkan menjadi alat memaksa volume atau menekan pool — itu akan
melanggar prinsip "kendali pool tidak pernah pindah ke DLabs" di bawah.
Angka konkret tetap `policy parameter` yang dipublikasikan di `DlabsFeePolicy`
(atau renewal-policy turunannya) sehingga bisa diaudit dan bukan keputusan
tertutup — yang di-lock di sini adalah **maknanya** (cost-recovery),
bukan digit-nya (lihat tabel B di
[`60-open-questions.md`](60-open-questions.md#b-default-prototype)).

Karena keputusannya murni hasil cek angka (fee terkumpul vs floor cost-recovery
yang dipublikasikan) dan invariant yang sudah ada (reserve, incident), siapa
pun bisa mengaudit sendiri kenapa suatu pool auto-renew atau tidak — tidak ada
keputusan tertutup DLabs.

**Kendali pool tidak pernah pindah ke DLabs.** Baik selama cert masih
berlaku, mendekati expired, maupun setelah jatuh isolated, governance root
pool tetap kendali penuh atas operasi internal: menandatangani
`MembershipCert`/`WalletBindingCert` baru, issuer tetap sequence ledger dan
mint dari reserve, member tetap kendali wallet masing-masing. Yang hilang
saat isolated **hanya** kemampuan `SettlementCommit` lintas pool — DLabs
tidak pernah berwenang membekukan, menyita, atau memindahkan aset pool
lewat mekanisme renewal ini. Situasi darurat internal pool (governance root
hilang/kompromi) tetap ditangani lewat jalur recovery/suspension yang sudah
ada di [`55-governance-recovery-operations.md`](55-governance-recovery-operations.md),
sepenuhnya independen dari renewal cert.

Cek threshold + reissue otomatis di atas dijalankan oleh **operational
renewal signer** — key/service yang disertifikasi Root CA, bukan Root CA
itu sendiri. Root CA (multisig, idealnya offline/cold) tidak perlu online
terus-menerus; lihat
[§Kontinuitas Root CA dan governance root](55-governance-recovery-operations.md#kontinuitas-root-ca-dan-governance-root)
untuk model multisig dan pemisahan ini.

## Dua peran DLabs: verifier pasif vs settlement operator aktif

Penting dibedakan tegas supaya tidak tercampur:

**Transaksi intra-pool (transfer, mint, redemption) — DLabs tidak pernah
sign.** `TransactionIntent`/`PoolBlock` cuma butuh signature holder + issuer
(lihat [`35-transaction-protocol.md`](35-transaction-protocol.md)); DLabs
cuma penerima kredit fee (`role: asset_network_fee`) di baris yang sama,
bukan penanda tangan. DLabs tetap bisa **verifikasi pasif, after-the-fact**
tanpa perlu sign apa pun: DLabs punya `WalletBindingCert`/`MemberRecord` di
tiap pool (§DLabs sebagai billing identity di atas) sehingga ikut
mereplikasi `PoolLedger` seperti member lain; kebenaran fee dicek
deterministik terhadap `DlabsFeePolicy` yang sudah ditandatangani duluan
(`policy_hash`); dan `ReserveLiabilityCheckpoint` jadi titik rekonsiliasi
resmi (penyimpangan masuk fee incident, lihat
[`55-governance-recovery-operations.md`](55-governance-recovery-operations.md#fee-incident)).
Kalau DLabs harus sign tiap transaksi harian di semua pool, DLabs jadi
bottleneck operasional tunggal yang harus online untuk setiap transaksi di
seluruh network — itu sendiri bahaya yang lebih besar (centralization
risk), makanya sengaja dihindari.

**Exchange lintas-pool — DLabs *memang* sign, sebagai `settlement
operator`.** `PoolExchangeContract` butuh 5 signature termasuk
`settlement_operator` (lihat
[`45-cross-pool-exchange.md`](45-cross-pool-exchange.md#poolexchangecontract)).
Ini beda dari transaksi intra-pool karena butuh **satu otoritas tunggal**
yang dipercaya **kedua** pool sekaligus, supaya tidak ada dua
`SettlementCommit` konflik untuk `settlement_id` yang sama — issuer pool A
tidak berwenang atas pool B dan sebaliknya, jadi satu-satunya pihak yang
sudah dipercaya keduanya adalah DLabs (karena exchange cuma valid kalau
kedua pool disahkan Root CA yang sama). Peran ini dijalankan sebagai
**operational service** yang disertifikasi Root CA — pola yang sama dengan
operational renewal signer di atas, bukan Root CA "dingin" itu sendiri.
Karena exchange lintas-pool jauh lebih jarang dari transfer harian, ini
tidak menciptakan bottleneck seperti kalau DLabs harus sign transaksi
intra-pool.

**Settlement operator diperkuat jadi quorum, bukan single-key (2026-07-27).**
`IssuerQuorumCert` ([§Issuer quorum dan leader lease](30-asset-chain-schema.md#issuer-quorum-dan-leader-lease))
sengaja dibangun supaya satu issuer yang dipaksa berhenti (disita, dipaksa
otoritas hukum) tidak membekukan pool-nya berjam-jam — window turun ke orde
menit lewat `LeaderTransition` fast path
([`55-governance-recovery-operations.md`](55-governance-recovery-operations.md#issuer-leadership-transition-quorum-failover)).
Settlement operator, sebagai satu-satunya pihak yang dipercaya **seluruh**
pool sekaligus untuk **semua** exchange lintas-pool network-wide, punya
blast radius kompromi/koersi yang lebih besar dari issuer manapun — tapi
sebelum ini tidak punya mekanisme fast-failover setara. Settlement operator
karena itu diperkuat dengan pola yang identik: quorum M-of-N dengan satu
leader aktif, `quorum_members.organization_ref` idealnya beda entitas hukum
antar anggota (persis independensi issuer quorum), missed-heartbeat memicu
`LeaderTransition` cepat oleh anggota quorum lain, fork/equivocation (dua
`SettlementCommit` valid untuk `settlement_id` sama dari leader berbeda)
tetap eskalasi penuh — bukan fast path. Detail objek dan alur ada di
[§Settlement operator leadership transition (quorum failover)](55-governance-recovery-operations.md#settlement-operator-leadership-transition-quorum-failover).
Residual risk sama seperti issuer quorum: kalau seluruh anggota quorum satu
entitas hukum yang sama, mekanisme ini menahan kegagalan teknis tapi tidak
menahan koersi hukum yang menjangkau entitas itu sekaligus.
