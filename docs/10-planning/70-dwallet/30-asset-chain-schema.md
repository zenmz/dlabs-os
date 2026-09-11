# PoolLedger — Canonical Event Log, Block, dan Checkpoint

> Bagian dari klaster [`README.md`](README.md).

## Keputusan storage

Pola signed append-only chain tetap dipakai, tetapi tidak “replika persis
LicenseChain”. Ledger aset membutuhkan holder authorization, supply accounting,
checkpoint, recovery, dan canonicality lebih kuat.

- Block immutable, content-addressed: `block:{block_hash}`.
- Urutan dari field signed `issuer_id`, `ledger_epoch`, `sequence`,
  `prev_block_hash`.
- `head` di DocStore hanya hint/cache. LWW/CRDT conflict tidak memilih chain sah.
- Fork pada sequence/prev yang sama memicu issuer suspension.
- Body dapat direplikasi ke operator/auditor; checkpoint/proof dapat disebar lebih
  luas.

## Block

```text
PoolBlock {
  // ---- HEADER: inilah yang ditandatangani, dan hanya ini ----
  schema_version,
  issuer_id,
  asset_spec_id,
  ledger_epoch,
  sequence,
  prev_block_hash,
  created_at,
  trust_directory_checkpoint_ref,
  policy_bundle_hash,
  transactions_root,          // Merkle root, mengunci seluruh isi body

  // ---- di luar himpunan signed ----
  block_hash,                 // = hash(header); turunan, bukan field bebas
  issuer_signature,
  transactions[]              // BODY, dijamin transactions_root
}
```

**Kenapa `transactions[]` berada di luar header (2026-08-21).** Semula transaksi
ikut inline di dalam objek yang di-hash. Itu membatalkan janji
`TransactionInclusionProof` di §Canonical transaction di bawah: kalau
`block_hash` dihitung dari payload yang memuat seluruh transaksi, maka untuk
sampai ke `transactions_root` seorang light-client tetap harus diberi **semua**
transaksi — persis yang ingin dihindari, sekaligus membocorkan transaksi orang
lain kepada pihak yang cuma ingin membuktikan satu transaksinya sendiri. Dengan
pemisahan ini header cukup ratusan byte, dapat diverifikasi sendiri, dan body
tetap terjamin karena root mengunci isinya. Konsekuensi yang **wajib**
ditegakkan node: body yang dipegang harus dicek terhadap `transactions_root`
**sebelum** dipakai menghitung state — tanpa itu, pemisahan header/body justru
jadi lubang (header sah, isi ditukar).

`transactions_root` adalah **Merkle tree RFC 6962**, bukan hash agregat atas
daftar hash terurut, dan daun ganjil **tidak** digenapkan dengan menyalin daun
terakhir — trik itu membuat `[a,b,c]` dan `[a,b,c,c]` beroot sama (kelas
CVE-2012-2459), yakni dua himpunan transaksi berbeda mengklaim komitmen yang
sama.

`ledger_epoch` berubah hanya lewat recovery/rotation certificate. Sequence
kembali dari nol per epoch dan genesis epoch baru menunjuk final checkpoint epoch
lama.

## Issuer quorum dan leader lease

`issuer_signature` di `PoolBlock` bukan berarti issuer selalu single-key.
Issuer boleh berupa **quorum M-of-N dengan satu leader aktif** — mekanisme
failover-nya ada di
[`55-governance-recovery-operations.md`](55-governance-recovery-operations.md#issuer-leadership-transition-quorum-failover);
di sini cuma didefinisikan objek datanya:

```text
IssuerQuorumCert {
  pool_id,
  quorum_members: [{signer_id, pubkey, organization_ref}],
  threshold_m,
  active_leader_id,
  lease_seq,
  lease_expires_at_sequence,
  heartbeat_interval_sequence,
  version,
  supersedes_cert_ref | null,
  governance_root_signatures[]
}

LeaderLivenessBeacon {
  pool_id,
  leader_id,
  lease_seq,
  observed_sequence,
  issued_at,
  leader_signature
}

LeaderTransition {
  pool_id,
  quorum_cert_ref,
  previous_leader_id,
  new_leader_id,
  reason: missed_heartbeat | fork_evidence | voluntary_handover | wind_down,
  last_confirmed_sequence,
  evidence_refs[],
  new_lease_seq,
  quorum_signatures[],
  created_at
}
```

**Minimum distinct-entity wajib, ditegakkan Root CA (2026-07-27).**
`quorum_members.organization_ref` sebelumnya cuma anjuran ("idealnya")
badan hukum/yurisdiksi berbeda antar anggota — celahnya, cek itu tidak
pernah benar-benar ditegakkan siapa pun, jadi bisa dilanggar diam-diam
tanpa konsekuensi. Sekarang jadi syarat **wajib**: jumlah distinct
`organization_ref` di antara `quorum_members` harus lebih besar dari
`N - threshold_m` (mis. quorum 3-of-5 butuh minimal 3 entitas berbeda) —
kalau tidak, satu entitas hukum saja sudah cukup menguasai `threshold_m`
sendirian, meniadakan gunanya quorum untuk menahan koersi hukum. Ambang
konkret adalah `policy parameter`, lihat tabel B di
[`60-open-questions.md`](60-open-questions.md#b-default-prototype).
**Root CA menegakkannya saat mensertifikasi**: Root CA menolak
menandatangani `IssuerQuorumCert`/`SettlementOperatorQuorumCert` baru yang
gagal cek ini — titik enforcement konkret, bukan cuma imbauan desain,
karena Root CA memang sudah jadi pengesah wajib kedua objek ini. Batasnya
tetap jujur: Root CA cuma memverifikasi `organization_ref` yang diklaim
submitter, bukan membuktikan independensi hukum riil (dua entitas
berbeda nama bisa saja under satu *beneficial owner* yang sama) — lihat
[§Syarat independensi legal](55-governance-recovery-operations.md#issuer-leadership-transition-quorum-failover)
untuk residual risk lengkap.

`evidence_refs[]` wajib diisi kalau `reason: fork_evidence`; untuk
`missed_heartbeat` cukup kosong karena dasarnya ketiadaan beacon, bukan bukti
positif. `quorum_signatures[]` adalah M-of-N dari `quorum_members`
`IssuerQuorumCert` yang berlaku — **bukan** `governance_root_signatures`,
supaya failover tetap cepat tanpa menunggu proses governance root penuh.

**Quorum bond dan slashing (2026-07-27).** Tiap `quorum_members` boleh
disertai `bond_ref` yang menunjuk kolateral terkunci milik anggota itu
sendiri:

```text
QuorumBond {
  bond_id,
  signer_id,
  bonded_fine_mg,
  custody_ref,           // reserve lot terpisah; DIKECUALIKAN dari eligible_reserve
                         // (menopang bond, bukan backing liability — lihat invariant #2)
  custody_network_id,    // WAJIB sama dengan custody_network_id pool yang dicover
  slashing_authority,    // governance root (issuer) atau Root CA (settlement)
  status                 // active | slashed | released
}
```

**`custody_ref` wajib co-network dengan pool (2026-07-29).** `bond_slash`
(§Action v1) memindahkan lot ex-bond kembali ke `eligible_reserve` **dan**
mengalokasikannya via `ReserveAllocation` ke issuer pool yang dirugikan dalam
satu langkah atomik — itu sendiri adalah reallocation reserve dalam satu
custody network
([`28-pool-boundary.md`](28-pool-boundary.md#lintas-pool); reallocation
lintas-network belum didukung v1). Kalau `custody_ref` bond berada di
custody network berbeda dari pool yang dicover, `bond_slash` tidak dapat
dieksekusi seperti dispesifikasikan. Node **menolak** `QuorumBond` (dan
`IssuerQuorumCert`/`FinalityMonitorQuorumCert` yang merujuknya) yang
`custody_network_id`-nya berbeda dari `custody_network_id` pool.

**Bonded reserve dikecualikan dari `eligible_reserve_fine_mg`.** `custody_ref`
menunjuk lot terpisah yang menopang bond, bukan liability holder — memasukkannya
ke `eligible_reserve` lalu men-slash-nya jadi saldo korban akan membuat satu lot
menopang dua klaim (langgar invariant #2,
[`05-design-invariants.md`](05-design-invariants.md#2-reserve-dan-liability)).
Efek slash/release pada ledger dimodelkan lewat action `bond_slash`/`bond_release`
(§Action v1) yang menjaga konservasi (#5), bukan kredit tanpa sumber.

**Bond terkunci selama ada eksposur terbuka.** `release` (penurunan/penarikan
`bonded_fine_mg`) **dilarang** selama `at_risk_fine_mg > 0` pada pool ber-bond —
kalau tidak, anggota bisa menarik jaminan tepat sebelum fork di zona yang masih
terekspos, mengosongkan coverage. `bonded_fine_mg` yang dihitung untuk invariant
`cap ≤ min(bond)` adalah snapshot yang diangkut di `policy_bundle_hash` dan
diverifikasi node (§Validasi minimum node poin 15).

Anggota quorum saat ini cuma bertaruh reputasi — kalau berkolusi
melakukan equivocation, konsekuensinya baru datang lewat proses
hukum/reputasi belakangan, bukan biaya langsung. Bond membuat
equivocation punya biaya ekonomi seketika. **Trigger slash deterministik,
distribusi tidak** (2026-07-29): `fork_evidence` yang terkonfirmasi (dua block
valid `leader_id` berbeda pada `lease_seq` sama) memicu slash bond anggota yang
terbukti equivocate secara otomatis — tapi *ke mana* bond mengalir adalah
adjudikasi governance, bukan fungsi deterministik dari ledger (korban riil sering
di off-ledger; detail di
[§Quorum bond dan slashing](55-governance-recovery-operations.md#quorum-bond-dan-slashing-2026-07-27)).
Slash memicu **bukan** missed-heartbeat semata, supaya downtime jujur (mati
listrik, partisi jaringan) tidak dihukum sama seperti kompromi aktif, konsisten
dengan
pemisahan silence-vs-equivocation yang sudah ada di
[§Issuer leadership transition](55-governance-recovery-operations.md#issuer-leadership-transition-quorum-failover).
Detail prosedur slashing dan residual risk-nya ada di
[§Quorum bond dan slashing](55-governance-recovery-operations.md#quorum-bond-dan-slashing-2026-07-27).
Bond bersifat **opsional** per pool/network — menaikkan biaya kolusi
tapi juga menaikkan barrier finansial untuk jadi anggota quorum, jadi
keputusan mengaktifkannya adalah trade-off governance, bukan invariant
protokol wajib.

Struktur objek yang identik (`SettlementOperatorQuorumCert`,
`SettlementLeaderLivenessBeacon`, `SettlementLeaderTransition`) berlaku
untuk role settlement operator lintas-pool — cuma disertifikasi Root CA,
bukan `governance_root_signatures` pool tertentu, karena settlement operator
melayani semua pool di bawah Root CA yang sama. Lihat
[§Settlement operator leadership transition (quorum failover)](55-governance-recovery-operations.md#settlement-operator-leadership-transition-quorum-failover)
untuk skema lengkap dan alasannya.

### Bond settlement operator — per custody network, bukan per operator (2026-08-21)

`QuorumBond` di atas punya `custody_ref` yang wajib co-network dengan pool yang
dicover, dan `bond_slash` mengalokasikan lot ex-bond ke issuer pool yang
dirugikan. Untuk bond **settlement operator** dua hal itu awalnya menggantung:
operator bukan anggota pool mana pun, dan korbannya ada di pool lain.

Yang membuat masalahnya bisa ditutup tanpa mekanisme baru: exchange lintas-pool
**sudah** mensyaratkan `custody_network_id` sama
([`28-pool-boundary.md`](28-pool-boundary.md#lintas-pool)). Artinya korban
selalu berada di custody network yang sama dengan sumber, dan reallocation di
dalam satu custody network memang sudah didukung. Bond settlement karena itu
didefinisikan **per custody network**, dengan satu pool di dalamnya sebagai
tempat action-nya di-sequence:

```text
SettlementOperatorBondRegistry {
  registry_id,
  custody_network_id,
  bond_ref,               // QuorumBond; custody_ref WAJIB di custody network ini
  host_pool_id,           // pool yang men-sequence bond_lock/release/slash bond ini
  required,               // bool — apakah network ini mensyaratkan bond settlement
  version,
  supersedes_registry_ref | null,
  root_ca_signatures[]
}
```

- **`host_pool_id` cuma tempat pembukuan, bukan pemilik.** Pool tuan rumah
  men-sequence action bond-nya (sehingga bond punya jejak ledger yang bisa
  diaudit) tetapi tidak punya wewenang atasnya — `slashing_authority` bond ini
  tetap **Root CA**, bukan governance root pool tuan rumah.
- **Gerbang penerbitan commit:** kalau `required: true`, settlement operator
  tidak boleh menerbitkan `SettlementCommit` untuk custody network itu selama
  `bond_ref`-nya tidak `active` — sejajar #15 untuk issuer, lihat
  [`45-cross-pool-exchange.md`](45-cross-pool-exchange.md#batas-v1).
- **Slash memakai jalur yang sudah ada.** `bond_slash` di `host_pool_id`
  mengembalikan lot ke `eligible_reserve` lalu merealokasinya ke issuer pool
  **korban** — reallocation di dalam satu custody network, persis yang sudah
  didukung. Efek dua-pool-sekaligus dibawa **satu `SettlementCommit`**
  ber-`slash_distribution_ref` (mekanisme "satu event global authoritative"
  yang memang sudah ada untuk exchange), ditandatangani leader settlement
  **penerus** — bukan leader yang equivocate.
- Registry direplikasi di topic `custody_network_id` yang sama dengan
  `SettlementStore` ([`47-pool-exchange-store.md`](47-pool-exchange-store.md#docstore-sebagai-transport)),
  jadi tiap issuer dapat memverifikasi gerbang di atas sendiri.

## Transaction intent holder

```text
TransactionIntent {
  intent_id,
  action,
  member_id,
  account_id,
  wallet_binding_ref,
  account_seq,
  issuer_id,
  asset_spec_id,
  valid_until,
  expected_ledger_checkpoint,
  policy_bundle_hash,
  payload,
  holder_spend_pubkey,
  holder_signature,
  plugin_integrity_ref     // (2026-07-27) manifest_id + hash bundle plugin klien
}
```

- `account_seq` mencegah replay dan memberi urutan deterministic per account.
- `wallet_binding_ref` mengikat signature ke member identity yang dikenal pool.
- `intent_id` memberi idempotensi network retry.
- `plugin_integrity_ref` (2026-07-27) — referensi ke
  [`PluginIntegrityManifest`](12-wallet-creation.md#integritas-kode-plugin-2026-07-27)
  yang dipublikasikan DLabs; issuer menolak intent kalau hash yang diklaim
  tidak cocok manifest resmi versi yang berlaku (lihat
  [`35-transaction-protocol.md`](35-transaction-protocol.md#validasi-issuer)).
- `expected_ledger_checkpoint` mencegah signing terhadap state/policy yang terlalu
  basi; issuer dapat meminta re-sign jika head telah bergerak material.
- `valid_until` hanya berlaku sebelum issuer menerima intent.

**Definisi "material" eksplisit (2026-07-27).** "Bergerak material" di atas
awalnya tidak berangka — celahnya, issuer nakal bisa berulang kali mengklaim
checkpoint holder tertentu "sudah terlalu basi" untuk menunda transaksinya
secara selektif tanpa pernah menyentuh ambang eskalasi formal untuk
penyensoran eksplisit (lihat
[`15-threat-model.md`](15-threat-model.md#ancaman-dan-mitigasi)), soft
censorship yang plausible-deniable. Definisi sekarang murni angka policy
parameter, sama pola dengan `min_fine_mg`/`max_fine_mg`/`max_delta_bps` yang
sudah dipakai di tempat lain di dokumen ini:

```text
is_material_staleness =
  current_sequence - expected_ledger_checkpoint.sequence > max_staleness_sequence
```

Request re-sign di luar ambang ini valid; refusal issuer terhadap intent
yang **belum** melewati `max_staleness_sequence` otomatis terhitung sebagai
penyensoran dalam metrik yang sudah ada
([§Issuer debit sepihak](15-threat-model.md#ancaman-dan-mitigasi)) — tidak
ada lagi ruang abu-abu "issuer yang menilai sendiri". `max_staleness_sequence`
adalah `policy parameter`, lihat tabel B di
[`60-open-questions.md`](60-open-questions.md#b-default-prototype).

## Canonical transaction

```text
LedgerTransaction {
  tx_id,                    // turunan = hash(payload), bukan field bebas pilih
  intent_ref,
  action,
  subject_account_id,       // cermin intent (2026-08-21)
  subject_member_id,
  subject_binding_ref,
  account_seq,
  debits: [{member_id, account_id, binding_ref, fine_mg}],
  credits: [{member_id, account_id, binding_ref, fine_mg, role}],
  reserve_effect: {...} | null,
  settlement_ref: id | null,
  redemption_ref: id | null,
  pool_rule_ref: id | null,
  fiat_fee_refs: [{policy_ref, accrual_ref?, payment_receipt_ref?}],
  policy_bundle_hash,
  accepted_at,
  issuer_sequence,
  issuer_signature
}
```

**Empat field cermin intent (2026-08-21).** `subject_*` + `account_seq`
menyalin `account_id`/`member_id`/`wallet_binding_ref`/`account_seq` dari intent
yang dirujuk. Tanpa mereka, action yang tidak menyentuh nilai sama sekali
(`account_open`, `key_rotate`, `account_freeze`) tidak menyebut account mana pun
— padahal aturan #8 menuntut `account_seq` kontinu **per account**, sehingga
urutannya tak dapat ditegakkan tanpa membuka intent dan replay `key_rotate` jadi
tak terdeteksi. Account subjek **wajib benar-benar terlibat** di baris nilai
transaksi: kalau ia boleh menunjuk pihak ketiga, `account_seq` orang yang tak
terlibat ikut maju, intent sahnya berikutnya jadi gap dan ditolak — penyensoran
yang tidak meninggalkan jejak sebagai penyensoran. `tx_id` sendiri **turunan**
dari isi (content-addressed), sama alasannya dengan `settlement_id`: ID yang
bebas dipilih membuat penyerang bisa menabrakkan ID milik orang lain.

`role` credit logam: `recipient`, `issuer_fee`, `custodian_fee`,
`asset_network_fee`, `rounding_residual`. `asset_network_fee` adalah **role
default** untuk fee DLabs (lihat
[`40-network-and-issuer-fees.md`](40-network-and-issuer-fees.md)) — masuk
`credits` seperti role lain, tunduk persamaan konservasi logam biasa.
`fiat_fee_refs` cuma diisi kalau pool memilih mode fiat opsional
(`fiat_issuer_batch`/`fiat_direct`); default-nya kosong.

**Transaction inclusion proof — verifikasi light-client (2026-07-27).**
`PoolBlock.transactions_root` (lihat §Block di atas) sudah cukup untuk
mendukung inclusion proof per-transaksi, bukan cuma agregat:

```text
TransactionInclusionProof {
  block_hash,
  tx_id,
  merkle_path[]
}
```

Siapa pun yang punya `block_hash` — sudah luas direplikasi ke
operator/auditor per §Keputusan storage di atas, tidak perlu akses
khusus — bisa memverifikasi satu `LedgerTransaction` spesifik benar
terjadi tanpa perlu akses seluruh isi ledger atau mempercayai laporan
issuer/tampilan UI. Ini beda dari `monitor_signature` (korroborasi pihak
ketiga atas keseluruhan checkpoint): inclusion proof adalah bukti
matematis yang bisa diverifikasi siapa pun secara independen untuk satu
klaim spesifik. Mekanisme yang sama berlaku untuk `SettlementCommit`
lintas-pool — lihat
[`47-pool-exchange-store.md`](47-pool-exchange-store.md#scope-replikasi).
Residual risk: inclusion proof cuma membuktikan transaksi tercatat di
block tertentu — tidak membuktikan block itu sendiri bagian dari chain
canonical (itu tetap butuh cek sequence/prev/signature biasa di
§Validasi minimum node di bawah).

## Action v1

- `account_open`
- `mint`
- `transfer`
- `exchange_lock`
- `exchange_unlock`
- `redemption_lock` — (pool ber-bond) **wajib** membooking `nilai(tx)` ke
  `at_risk_fine_mg` proyeksian pada saat lock, bukan menunggu
  `redemption_commit` — supaya validasi #14/#17 dievaluasi **sebelum**
  fulfillment fisik (yang ireversibel, lihat
  [`50-redemption.md`](50-redemption.md#physical-redemption-holder)) dieksekusi,
  bukan sesudahnya. Kalau lock gagal booking (cap tak cukup), redemption
  ditahan di `redemption_lock` — fulfillment fisik tidak boleh berjalan
  sebelum lock diterima.
- `redemption_unlock`
- `redemption_commit` — hanya melepas booking exposure dari `redemption_lock`
  jadi final; tidak menambah eksposur baru (sudah dibooking saat lock).
- `key_rotate`
- `account_freeze` / `account_unfreeze`
- `recovery_adjustment` — hanya via recovery certificate, tidak boleh untuk
  menutup selisih biasa. **Varian suksesi (2026-08-21)** membawa
  `succession_ref` (`SuccessionDirective` atau keputusan adjudikasi Jalur B,
  [`55-governance-recovery-operations.md`](55-governance-recovery-operations.md#member-meninggaltidak-dapat-bertindak))
  dan tunduk lima penjaga di aturan validasi **#18** — sumber
  `frozen_succession`, tujuan persis `beneficiary_account_id`, seluruh saldo,
  sekali pakai per `directive_id`, atomik dengan retire binding sumber +
  `AccountSuccessionLink`. Tanpa penjaga itu, `recovery_adjustment` adalah
  jalur pemindahan saldo tanpa tanda tangan holder — persis bentuk yang
  dilarang invariant #3 ([`05-design-invariants.md`](05-design-invariants.md#3-otorisasi)).
  `account_id` sumber **tidak pernah** berpindah pemilik; relasi
  `account_id = sha256(domain ‖ wallet_master_pubkey)` tetap berlaku selamanya
  untuk kedua account.
- `bond_lock` — mengunci `bonded_fine_mg` di `custody_ref`; memindahkan lot ke
  status bonded (dikecualikan dari `eligible_reserve`), tidak menambah/mengurangi
  liability holder.
- `bond_release` — melepas bond kembali ke pemilik; hanya sah saat
  `at_risk_fine_mg = 0` (validasi #16).
- `bond_slash` — hanya via `fork_evidence` terkonfirmasi + keputusan
  `slashing_authority`; memindahkan lot bonded jadi backing kredit kompensasi
  yang dialokasikan `SlashDistribution` (adjudikasi governance, bukan otomatis —
  lihat [`55-governance-recovery-operations.md`](55-governance-recovery-operations.md#quorum-bond-dan-slashing-2026-07-27)).
  `reserve_effect` bersifat **atomik**: dalam satu action lot ex-bond (a) masuk
  kembali ke `eligible_reserve_fine_mg` **dan** (b) dialokasikan lewat
  `ReserveAllocation` ke issuer terkait sebesar kredit kompensasi — supaya rantai
  invariant #2 (`eligible_reserve ≥ allocated ≥ total_liability`) tetap terjaga
  saat liability kompensasi naik; menaikkan liability tanpa langkah (a)+(b) akan
  membuat `allocated < liability`. Konservasi (#5) terjaga: logam sudah ada di
  lot, slash memindah kepemilikan, bukan mencetak kredit tanpa sumber.

Exchange committed tidak perlu dua entry authoritative di dua pool. Efeknya
berasal dari satu global `SettlementCommit`; pool boleh menyimpan mirror/index.

## Materialized state dan checkpoint

Balance tetap derived dari event, tetapi implementasi tidak replay genesis pada
setiap request. Issuer memelihara materialized state deterministik dan membuat:

```text
PoolCheckpoint {
  issuer_id, asset_spec_id, ledger_epoch, up_to_sequence,
  block_hash, account_state_root, circulating_supply_fine_mg,
  locks_total_fine_mg, allocation_refs_root,
  trust_directory_checkpoint_ref,
  settlement_checkpoint_refs,
  created_at, issuer_signature, monitor_signature?,
  finality_cert?
}
```

**`finality_cert` — representasi konkret "checkpoint final" (2026-07-29).**
`monitor_signature?` di atas tetap korroborasi opsional non-otoritatif
(§Public checkpoint anchoring di bawah). Itu **bukan** objek yang sama dengan
"checkpoint final ber-quorum finality-monitor" yang disyaratkan wajib di
§Checkpoint reset-cap dan §Validasi minimum node poin 14/17 — keduanya sempat
tercampur dalam satu field opsional-singular yang tak bisa memuat tanda
tangan quorum M-of-N maupun metadata lease. `finality_cert` memisahkannya:

```text
finality_cert {
  finality_monitor_quorum_cert_ref,
  monitor_leader_id,
  lease_seq,
  up_to_sequence,          // sama dengan PoolCheckpoint.up_to_sequence
  monitor_leader_signature,
  monitor_quorum_signatures[]   // M-of-N dari FinalityMonitorQuorumCert.quorum_members
}
```

`PoolCheckpoint` **final** ≡ `PoolCheckpoint` yang membawa `finality_cert`
valid (leader dan lease berlaku pada `FinalityMonitorQuorumCert` yang
disebut, threshold M-of-N terpenuhi). Reset `at_risk_fine_mg` (§Trigger
checkpoint berbasis exposure) dan guard #17(b) merujuk checkpoint ber-
`finality_cert`, bukan sekadar checkpoint ber-`monitor_signature`. Monitor
equivocation (§Monitor punya akuntabilitas ekonomi) sekarang punya bukti
konkret: dua `finality_cert` untuk `up_to_sequence` sama dengan
`monitor_leader_id` berbeda pada `lease_seq` sama.

Cache/materialized DB boleh dibangun ulang dari block + settlement commit. Holder
receipt memuat proof terhadap checkpoint. Snapshot tidak menjadi sumber kebenaran
independen.

**Trigger checkpoint berbasis exposure (2026-07-29).** Selain cadence waktu/
sequence biasa, pool yang mengaktifkan `QuorumBond`
([§Quorum bond dan slashing](#issuer-quorum-dan-leader-lease)) wajib memicu
`PoolCheckpoint` **paksa** sebelum nilai kumulatif yang mengalir sejak
checkpoint **final** terakhir melewati `exposure_cap_fine_mg`.

**Definisi `at_risk_fine_mg` (gross, over-approximation).** Metriknya adalah
batas atas konservatif atas nilai yang bisa dirugikan satu fork, dijumlah
**gross per transaksi — tidak pernah di-net** (debit dan kredit tidak saling
menghapus), dihitung sejak `up_to_sequence` checkpoint **final** terakhir
(bukan checkpoint issuer-signed semata):

```text
nilai(tx) per action:
  transfer            → sum(debits.fine_mg)                 (gross)
  mint                → jumlah fine_mg yang di-mint          (WAJIB dihitung)
  redemption_lock     → gross_debit_fine_mg proyeksian       (WAJIB dihitung;
                         2026-07-29, dipindah dari redemption_commit supaya
                         cap dievaluasi SEBELUM handover fisik ireversibel,
                         lihat §Action v1 `redemption_lock`)
  redemption_commit   → 0 (sudah dibooking saat redemption_lock, lihat di atas)
  exchange_lock       → fine_mg yang dikunci                 (gross)
  recovery_adjustment → sum(debits.fine_mg)                  (gross; suksesi =
                         SELURUH saldo account, jadi warisan besar memang bisa
                         menyentuh cap dan menempuh #17 — bukan dikecualikan)
  lainnya             → sum(debits.fine_mg)

at_risk_fine_mg   = Σ nilai(tx) sejak checkpoint final terakhir
trigger_checkpoint = (at_risk_fine_mg + nilai(tx berikutnya)) > exposure_cap_fine_mg
```

`mint` dan `redemption_lock` **wajib** masuk karena justru merekalah operasi
paling berbahaya di bawah fork — `mint` memungkinkan double-mint dari allocation
remainder yang sama di dua cabang, `redemption_lock` memproyeksikan logam fisik
yang akan keluar (fisiknya sendiri keluar sesudah lock diterima, lihat
[`50-redemption.md`](50-redemption.md#physical-redemption-holder)). Kalau keduanya
diukur dari debit holder (yang nol untuk mint) atau di-net, issuer bisa
menumpuk nilai berbahaya tanpa memicu cap — lubang yang menutup seluruh guna
cap. Karena dihitung gross-flow, `at_risk` adalah over-approximation
(A→B→C atas 100mg stok terhitung 300mg): sengaja konservatif ke sisi aman.

Fork hanya dapat menyerang zona yang belum masuk checkpoint final (§Validasi
minimum node — sejarah ter-checkpoint-final + ter-anchor tak dapat ditulis ulang),
sehingga kerugian maksimum satu fork dibatasi `exposure_cap_fine_mg`. Dengan
menjaga `exposure_cap_fine_mg <= min(bonded_fine_mg atas anggota leader-eligible)`
(dan setiap anggota leader-eligible ber-bond, validasi #15)
([`05-design-invariants.md`](05-design-invariants.md#10-exposure-cap-dan-bond-coverage))
— **`min`, bukan `sum`**, karena operasi normal solo-sign dan satu equivocation
hanya membuat **satu** bond slashable — kerugian itu selalu tertutup bond yang
bisa di-slash. Untuk *aliran banyak transaksi*, yang dirapatkan hanya frekuensi
checkpoint saat trafik tinggi, bukan penolakan.

**Batas jujur — transaksi tunggal gross > cap (2026-07-29).** Satu transaksi
yang `nilai(tx)`-nya sendiri melebihi `exposure_cap_fine_mg` **tidak** bisa
sekadar "dipisah ke checkpoint berikutnya" (zona baru tetap mulai dari 0, tx
tetap > cap) — jadi klaim "tak pernah ditolak karena besarnya" **tidak berlaku
mutlak**. Kasus nyata: `mint` satu lot besar (nilai gross wajib dihitung, T4)
saat cap kecil. Jalurnya diatur oleh **aturan validasi #17** (bukan sekadar
prosa — tanpa rule, #14 menolaknya tanpa pengecualian): transaksi high-value jadi
**isi tunggal zona** yang **di-checkpoint-final seketika di block yang sama**,
sehingga satu-satunya pihak yang bisa mem-fork zona itu adalah **issuer-leader
dan finality-monitor-leader yang menandatanganinya** — bukan seluruh anggota
quorum. Karena itu coverage cukup dari **kedua leader itu** (bond mereka, boleh
`bond_lock` top-up ad-hoc, masing-masing ≥ `nilai(tx)`), dan #15 `min`-over-
**semua**-anggota tidak berlaku untuk zona isi-tunggal ini — inilah alasan
prinsipilnya kenapa tidak perlu menaikkan bond seluruh anggota. Tanpa keempat
guard #17 terpenuhi, transaksi **ditahan** (bukan diterima tanpa jaminan, bukan
pula ditolak permanen selama coverage bisa diatur). `exposure_cap_fine_mg` adalah
`policy parameter`, lihat tabel B di [`60-open-questions.md`](60-open-questions.md#b-default-prototype).

**Penegakan cap ada di sisi node, bukan niat baik issuer.** Cap tidak boleh
bergantung pada issuer men-checkpoint dirinya sendiri — issuer nakal justru
akan menolak checkpoint dan menumpuk nilai jauh melewati cap sebelum fork.
Karena itu penegaknya adalah **aturan validasi block** (§Validasi minimum node
poin 14 di bawah): setiap replika menolak block yang membuat `at_risk_fine_mg`
melewati `exposure_cap_fine_mg`. Block over-cap tak pernah jadi canonical,
sehingga exposure issuer tak bisa melewati cap apa pun niatnya. Sisi klien/
member menahan pengiriman `TransactionIntent` bernilai baru saat cap tersentuh
(back-pressure jalur jujur, memuluskan liveness), tetapi keamanannya bertumpu
pada penolakan block over-cap oleh node — bukan pada anggota jujur berhenti
submit (penyerangnya issuer, bukan anggota).

**Checkpoint yang mereset cap wajib final secara independen (pool ber-bond).**
Reset `at_risk_fine_mg` hanya sah lewat `PoolCheckpoint` yang membawa
**`finality_cert` valid** (§`finality_cert` di atas) — bukan checkpoint
issuer-signed semata, yang masih bisa di-fork issuer yang sama, dan **bukan**
`monitor_signature` tunggal, yang tetap korroborasi opsional non-otoritatif.
Untuk pool ber-bond `finality_cert` menjadi **syarat**; tanpa itu "zona settled"
tidak benar-benar beku terhadap issuer dan invariant `cap ≤ bond` kehilangan
dasarnya.

**Finality-monitor adalah quorum high-availability, bukan auditor periodik
(2026-07-29).** Menjadikan reset-cap bergantung pada satu monitor
ad-hoc menciptakan single-point-of-freeze: satu monitor offline/dikoersi
membekukan seluruh jalur tulis bernilai tinggi pool, menghukum holder jujur
sementara issuer nakal tak peduli halt. Karena itu peran "menandatangani
checkpoint reset-cap" dipisah dari "audit fisik periodik" dan dijalankan
sebagai **quorum M-of-N finality-monitor** — memakai pola failover identik
`IssuerQuorumCert` (leader-lease, heartbeat, `LeaderTransition`,
[§Issuer quorum dan leader lease](#issuer-quorum-dan-leader-lease)) sehingga
satu monitor tumbang tidak membekukan pool:

```text
FinalityMonitorQuorumCert {
  pool_id,
  quorum_members: [{monitor_id, pubkey, organization_ref, bond_ref}],  // disjoint dari issuer
  threshold_m,
  active_leader_id,
  lease_seq,
  lease_expires_at_sequence,
  heartbeat_interval_sequence,
  supersedes_cert_ref | null,
  governance_root_signatures[]
}
```

`organization_ref` finality-monitor **wajib disjoint** dari seluruh
`organization_ref` `IssuerQuorumCert` berlaku, dan distinct antar-monitor
memenuhi `min_independent_monitors` (§Independensi monitor,
[`20-trust-architecture.md`](20-trust-architecture.md#independensi-monitor-untuk-korroborasi-checkpoint)).

**Monitor punya akuntabilitas ekonomi setara issuer (2026-07-29).** Karena
finality-monitor kini penentu reset-cap **dan** finalitas source-lock lintas-pool
([`45-cross-pool-exchange.md`](45-cross-pool-exchange.md#finalitas-source-lock-2026-07-29)),
ia load-bearing setara issuer — maka tunduk perlakuan yang sama, bukan otoritas
tanpa taruhan:

- **`lease_seq`/`active_leader_id`/`lease_expires_at_sequence`** membuat aturan
  fork issuer berlaku identik ke monitor: dua `PoolCheckpoint.finality_cert`
  (§Materialized state) konflik untuk `up_to_sequence` sama dengan
  `monitor_leader_id` berbeda pada `lease_seq` sama = **monitor equivocation**,
  ditangani `ForkResolution` penuh (bukan fast path), paralel fork issuer.
- **Failover monitor punya objek konkret sendiri**, bukan cuma "pola identik"
  `IssuerQuorumCert` yang disebut prosa di atas — `FinalityMonitorLivenessBeacon`
  dan `FinalityMonitorLeaderTransition` di bawah, sequence yang dilacak adalah
  sequence finalisasi checkpoint (`up_to_sequence`), bukan sequence block biasa:

```text
FinalityMonitorLivenessBeacon {
  pool_id,
  monitor_leader_id,
  lease_seq,
  observed_finalized_sequence,   // up_to_sequence checkpoint final terakhir
  issued_at,
  leader_signature
}

FinalityMonitorLeaderTransition {
  pool_id,
  quorum_cert_ref,               // FinalityMonitorQuorumCert
  previous_leader_id,
  new_leader_id,
  reason: missed_heartbeat | fork_evidence | voluntary_handover | wind_down,
  last_finalized_sequence,
  evidence_refs[],
  new_lease_seq,
  quorum_signatures[],
  created_at
}
```

Fast-path/fork-evidence-nya mengikuti aturan yang sama dengan
[§Issuer leadership transition](55-governance-recovery-operations.md#issuer-leadership-transition-quorum-failover).
- **`bond_ref` per monitor wajib** di pool ber-bond: monitor yang equivocate
  (memberkati dua checkpoint-final konflik) di-slash lewat `bond_slash` yang sama,
  `slashing_authority` = governance root (atau Root CA untuk finality-monitor
  settlement). Tanpa ini, monitor-leader yang kolusi dengan issuer bisa
  menandatangani checkpoint "final" atas cabang ter-fork tanpa biaya ekonomi apa
  pun. `min(bond)` monitor tunduk relasi coverage yang sama dengan issuer bond.
- Node menolak checkpoint-final yang leader monitornya sudah melewati
  `lease_expires_at_sequence` atau bukan `active_leader_id` berlaku — sejajar
  validasi #13 untuk issuer.

**Mode degradasi saat quorum finality-monitor tak tercapai.** Kalau checkpoint
final tak dapat diterbitkan (quorum monitor tak tercapai melampaui window
heartbeat), pool **tidak** membeku total: ia turun ke **fail-closed hanya untuk
spend yang menaikkan `at_risk` melewati cap** — transaksi yang menjaga
`at_risk` tetap ≤ cap (termasuk seluruh transaksi di pool yang belum menyentuh
cap) tetap jalan. Yang tertahan hanya lonjakan nilai baru di atas batas yang
sudah dijamin bond, konsisten dengan invariant fail-safe #9 (stale fail-closed
untuk spend). `external_anchor_ref` tetap saksi eksternal untuk sejarah, tetapi
**bukan** jalur reset real-time (anchoring batched/periodik) — jadi bukan
pengganti quorum finality-monitor. Residual jujur: liveness spend di atas cap
tetap bergantung ketersediaan quorum finality-monitor (trade-off keamanan vs
liveness), tetapi tidak ada satu monitor pun yang jadi titik sensor tunggal.

**Pengecualian penting — settlement lintas-pool membeku seluruhnya saat
degradasi.** Klaim "hanya spend over-cap tertahan" berlaku untuk transaksi
**intra-pool**. Untuk **lintas-pool**, `SettlementCommit` mensyaratkan
`source_lock` mencapai checkpoint **final** apa pun ukurannya
([`45-cross-pool-exchange.md`](45-cross-pool-exchange.md#finalitas-source-lock-2026-07-29)),
jadi saat quorum finality-monitor turun, **seluruh** exchange lintas-pool
berhenti (termasuk yang kecil) dan `exchange_lock` yang sudah ter-append
menggantung. Supaya dana sender tidak terkunci permanen, lock yang tak mencapai
final dalam window di-refund lewat `exchange_unlock` (jalur recovery yang sudah
ada, lihat [`45-cross-pool-exchange.md`](45-cross-pool-exchange.md#finalitas-source-lock-2026-07-29))
— bukan menunggu monitor pulih tanpa batas.

`monitor_signature` yang dihitung untuk reset-cap harus lolos syarat
independensi ([`20-trust-architecture.md`](20-trust-architecture.md#independensi-monitor-untuk-korroborasi-checkpoint)):
berasal dari `MonitorCert` ber-`organization_ref` yang **disjoint** dari seluruh
`organization_ref` di `IssuerQuorumCert` berlaku, dan bila pool mensyaratkan
lebih dari satu, jumlah `organization_ref` distinct memenuhi
`min_independent_monitors`. **Node menegakkan** ini saat memvalidasi checkpoint —
checkpoint reset-cap yang tanda tangan monitornya berbagi entitas dengan issuer
atau kurang dari ambang distinct ditolak, sama kerasnya dengan block over-cap di
poin 14. Monitor internal tetap dapat berkolusi di bawah satu beneficial owner
(residual jujur, sama seperti issuer quorum); `external_anchor_ref` adalah saksi
yang tak dapat dipaksa berkolusi dan menjadi penutup terakhir untuk pool bernilai
tinggi.

`monitor_signature?` bersifat **opsional** — korroborasi tambahan dari node
auditor/monitor (role `Auditor/monitor`,
[`20-trust-architecture.md`](20-trust-architecture.md#role)) yang mereplikasi
chain dan menandatangani bahwa checkpoint cocok dengan salinannya. Ia
**bukan syarat validitas** checkpoint (issuer signature yang mengesahkannya),
tapi kehadirannya menaikkan kepercayaan dan menjadi bahan korroborasi saat
fork (lihat
[`55-governance-recovery-operations.md`](55-governance-recovery-operations.md#siapa-memilih-checkpoint-dan-bagaimana)).

**Public checkpoint anchoring (2026-07-27).** `monitor_signature?` di atas
tetap korroborasi *internal* network (auditor yang sudah dikenal pool).
`PoolCheckpoint` boleh juga membawa `external_anchor_ref?` yang menunjuk:

```text
ExternalAnchorCommitment {
  anchor_batch_id,
  checkpoint_refs[],        // banyak pool checkpoint dalam satu batch
  anchor_merkle_root,
  external_chain,           // mis. bitcoin, atau timestamping service publik
  external_tx_ref,
  published_at,
  publisher_signature
}
```

Publisher (default DLabs, tapi siapa pun boleh — termasuk pihak ketiga
yang sama sekali di luar network DWallet) membundel banyak checkpoint
pool jadi satu merkle root, lalu menaruh root itu di chain publik
immutable (atau timestamping service publik setara) secara periodik.
Bedanya dengan `monitor_signature`: korroborasi auditor tetap bisa
dinegosiasikan/dikompromikan kalau seluruh auditor network berkolusi
dengan quorum, sedangkan sekali sebuah checkpoint ter-anchor ke chain
publik, keberadaannya pada titik waktu itu bisa dibuktikan oleh **siapa
pun di luar network** — quorum internal, seberapa pun kompaknya, tidak
bisa lagi diam-diam mengklaim checkpoint itu tidak pernah ada atau
mengganti isinya secara retroaktif tanpa juga memalsukan chain publik
itu sendiri. Efeknya ke resolusi fork ada di
[§External checkpoint anchoring](55-governance-recovery-operations.md#external-checkpoint-anchoring-2026-07-27).
Anchoring **opsional per checkpoint** (tidak wajib tiap checkpoint,
lihat cadence di tabel B
[`60-open-questions.md`](60-open-questions.md#b-default-prototype)) —
menaikkan biaya rewrite sejarah, bukan mekanisme consensus baru yang
menggantikan `ForkResolution`.

**`external_anchor_ref` TIDAK PERNAH mereset `at_risk_fine_mg`.** Ini perlu
dinyatakan terpisah karena mudah tergelincir: anchoring bersifat batched/
periodik dan berlaku ke belakang (membuktikan sebuah checkpoint *pernah ada*),
sedangkan reset cap adalah keputusan real-time di jalur tulis. Satu-satunya
objek yang memfinalkan zona eksposur adalah `finality_cert` (§Checkpoint yang
mereset cap). Anchor adalah saksi sejarah; ia menutup rewrite retroaktif, bukan
menggantikan quorum finality-monitor — checkpoint ter-anchor tanpa
`finality_cert` **tetap** bukan checkpoint final untuk keperluan validasi
#14/#17.

## Validasi minimum node

1. schema/version didukung;
2. certificate dan status signer valid pada epoch;
3. sequence/prev kontinu;
4. block hash dan signature valid;
5. setiap debit punya valid holder intent atau recovery authority;
6. member dan wallet binding active pada sequence transaksi;
7. recipient account dapat di-resolve ke member yang dikenal;
8. account sequence kontinu;
9. debit = credit untuk transfer;
10. reserve effect valid untuk mint/redeem;
11. policy hash tersedia; fiat accrual/receipt **atau** asset-fee payee
    cocok — **exactly-one**, dikunci `settlement_mode` kontrak: keduanya
    hadir sekaligus untuk fee DLabs yang sama ditolak (mencegah double-charge,
    lihat [`45-cross-pool-exchange.md`](45-cross-pool-exchange.md#poolexchangecontract));
12. tidak ada duplicate `intent_id`/`tx_id`;
13. `issuer_signature` cocok `active_leader_id` pada `IssuerQuorumCert` yang
    berlaku, dan `lease_seq`-nya belum melewati `lease_expires_at_sequence`;
    dua block valid dengan `leader_id` berbeda pada `lease_seq` sama
    diperlakukan sebagai fork evidence, bukan diterima keduanya.
14. (pool ber-bond) block tidak membuat `at_risk_fine_mg` — akumulasi
    nilai(tx) gross (§Trigger checkpoint berbasis exposure, termasuk `mint`/
    `redemption_lock`) sejak `up_to_sequence` `PoolCheckpoint` **final**
    terakhir — melewati `exposure_cap_fine_mg`; block over-cap ditolak, memaksa
    issuer menerbitkan checkpoint final (**ber-`finality_cert` valid** — bukan
    `monitor_signature`, bukan `external_anchor_ref`) untuk mereset akumulasi
    sebelum block bernilai baru dapat diterima. **Satu-satunya pengecualian:
    jalur high-value #17** (transaksi tunggal langsung-final ber-coverage).
15. (pool ber-bond) `exposure_cap_fine_mg` yang berlaku (diangkut di
    `policy_bundle_hash`) tidak melebihi `min(bonded_fine_mg)` atas **setiap
    anggota leader-eligible** (`IssuerQuorumCert` dan `FinalityMonitorQuorumCert`),
    **dan** setiap anggota leader-eligible punya `QuorumBond` `active` (tidak
    boleh ada anggota tanpa bond) — kalau tidak, satu equivocation oleh anggota
    bondless membuat 0 yang slashable meski `min(active bond)` besar. Node
    menolak `IssuerQuorumCert`/`FinalityMonitorQuorumCert` yang memuat anggota
    leader-eligible tanpa bond active, dan block yang berlaku di bawah policy
    dengan `cap > min(bond leader-eligible)`.
16. (pool ber-bond) `bond_release`/penurunan `bonded_fine_mg` hanya sah **atomik**
    dalam block yang **sekaligus** menurunkan `cap` agar #15 tetap lolos, **dan**
    hanya saat `at_risk_fine_mg = 0` (eksposur tertutup) — mencegah penarikan
    jaminan pra-fork maupun `cap > min(bond)` transien. Menonaktifkan mode
    ber-bond adalah aksi governance eksplisit yang menurunkan `cap` ke "tak
    ber-cap" lebih dulu; `min` atas himpunan bond kosong berarti pool **keluar
    mode ber-bond terkendali** (fork tetap terdeteksi/di-suspend tanpa coverage
    ekonomi), **bukan** `cap = 0` yang membekukan pool. Bond awal dicatat sebagai
    keadaan awal di `PoolGenesis` — lot penopangnya hidup di custody network dan
    sudah ter-attestasi sebelum pool ada, jadi tidak ada deadlock bootstrap
    ([`20-trust-architecture.md`](20-trust-architecture.md#bond-genesis--kenapa-harus-di-sini-bukan-sesudah-block-pertama)).
    **Atomicity ini tidak mencakup keanggotaan quorum cert** (perubahan
    `IssuerQuorumCert.quorum_members`/`FinalityMonitorQuorumCert.quorum_members`
    disahkan `governance_root_signatures`, jalur berbeda dari action
    `bond_release` yang disequence issuer) — anggota yang keluar dari
    himpunan leader-eligible **wajib** dikeluarkan dari cert **sebelum atau
    atomik dengan** `bond_release`-nya; kalau cert masih memuatnya, #15 tetap
    menuntut bond active untuknya (block berikut ditolak — liveness, bukan
    hilangnya coverage). Idealnya versi cert yang berlaku ikut di-anchor pada
    `policy_bundle_hash` snapshot yang sama dengan bond yang diverifikasi.
17. (pool ber-bond, **jalur high-value** — satu-satunya pengecualian sah untuk
    #14) block yang membuat `at_risk` melewati `exposure_cap_fine_mg` diterima
    **hanya bila SELURUH** guard berikut terpenuhi; kurang satu → tetap ditolak
    per #14:
    - **(a)** block berisi **tepat satu** `LedgerTransaction`;
    - **(b)** block itu **juga membawa `PoolCheckpoint` final** (quorum
      finality-monitor sah, §Checkpoint reset-cap) yang mem-finalkan transaksi
      itu **seketika** — zona eksposurnya isi-tunggal dan langsung ditutup, tanpa
      akumulasi dan tanpa window leader-transition;
    - **(c)** ada `bond_lock` `active` ≥ `nilai(tx)` untuk **setiap** calon
      equivocator zona ini — yaitu **issuer-leader aktif DAN finality-monitor-
      leader aktif** (top-up ad-hoc diperbolehkan). Karena zona isi-tunggal
      langsung final, hanya kedua leader penandatangan itu yang dapat mem-fork-nya,
      sehingga #15 `min`-over-**semua**-anggota tidak berlaku di sini;
    - **(d)** cap efektif zona ini = `nilai(tx)`; setelah checkpoint final,
      `at_risk` kembali 0 dan cap normal berlaku lagi.

    Melonggarkan (mis. "terima over-cap asal ada `bond_lock` apa pun") = **bypass
    cap** — keempat guard wajib, ditegakkan node, bukan diserahkan ke implementasi.
18. **(suksesi)** `recovery_adjustment` ber-`succession_ref` diterima **hanya bila
    SELURUH** penjaga berikut terpenuhi — kurang satu → block ditolak. Ini satu-satunya
    jalur yang memindahkan seluruh saldo satu account tanpa tanda tangan holdernya,
    jadi penjaganya harus setara dengan #17, bukan kepercayaan pada issuer:
    - **(a)** account sumber berstatus `frozen_succession` pada sequence itu (status
      turunan `frozen_recovery_pending`, diset saat trigger diklaim) — account aktif
      **tidak pernah** boleh jadi sumber;
    - **(b)** account tujuan **persis** `beneficiary_account_id` yang tercantum di
      `succession_ref`, dan binding-nya `active` milik `beneficiary_member_id` yang
      sama — bukan account lain milik member yang sama, bukan account yang
      ditentukan issuer saat eksekusi;
    - **(c)** jumlahnya **seluruh** `available` sumber dan sumber berakhir bersaldo
      **nol**; suksesi sebagian ditolak (kalau tidak, `recovery_adjustment` jadi jalur
      transfer terselubung yang bisa dipakai berulang). Konsekuensinya
      `active_locks_fine_mg` sumber wajib **nol** lebih dulu: `exchange_lock`/
      `redemption_lock` yang menggantung diselesaikan atau di-unlock sebelum suksesi
      dieksekusi — kalau tidak, "seluruh saldo" dan "berakhir nol" saling
      bertentangan dan issuer terpaksa memilih sendiri, persis yang dicegah penjaga
      ini;
    - **(d)** sekali pakai per `directive_id` — `recovery_adjustment` kedua yang
      merujuk `succession_ref` yang sama ditolak (bukan sekadar idempoten by
      `intent_id`, yang cuma menangkap retry payload identik);
    - **(e)** atomik dalam block yang sama dengan `retire` binding sumber **dan**
      penerbitan `AccountSuccessionLink`; block yang memuat salah satunya saja
      ditolak, supaya tidak pernah ada account kosong tanpa jejak ke penerusnya
      maupun link tanpa perpindahan saldo.

    Account sumber **tidak** diregenerate dan tidak berpindah master key: relasi
    `account_id = sha256(domain ‖ wallet_master_pubkey)` tetap dicek untuk kedua
    account seperti biasa (poin 6/7).
19. **(bond settlement operator)** `bond_lock`/`bond_release`/`bond_slash` atas
    `QuorumBond` yang terdaftar di `SettlementOperatorBondRegistry` hanya sah
    di-sequence oleh pool yang `pool_id`-nya sama dengan `host_pool_id` di registry
    versi berlaku, dan `bond_slash`-nya wajib merujuk `SlashDistribution` yang
    `slashing_authority`-nya **Root CA** (bukan governance root pool tuan rumah —
    pool tuan rumah cuma tempat pembukuan, bukan pemilik bond). Node menolak
    ketiganya kalau di-sequence pool lain atau kalau `custody_ref` bond berada di
    luar `custody_network_id` registry.
