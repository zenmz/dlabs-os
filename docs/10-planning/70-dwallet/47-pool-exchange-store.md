# SettlementStore Global — Penyimpanan dan Canonicality Exchange

> Bagian dari klaster [`README.md`](README.md).

## Scope replikasi

`SettlementStore` adalah store lintas-pool untuk operator DWallet, bukan gossip
publik semua desktop. Replika wajib:

- DLabs settlement/monitor nodes;
- source dan destination issuer;
- allocation authority/custodian terkait;
- auditor yang berwenang.

Holder menerima contract/commit receipt yang relevan; publik menerima aggregate
settlement checkpoint bila diperlukan.

Settlement menyimpan `CounterpartyMemberCard`/binding references agar kedua pool
dapat mengetahui siapa pemilik wallet tanpa mereplikasi seluruh TrustDirectory
pool lain.

**Payload identity dienkripsi, bukan cuma dipartisi (2026-07-27).** Partisi
topic per `custody_network_id` (lihat §DocStore sebagai transport di bawah)
menentukan siapa yang *menerima* object, tapi semua issuer di satu custody
network tetap menerima objek dari pasangan pool mana pun di network itu —
termasuk yang sama sekali tidak terlibat dalam suatu exchange tertentu.
Karena TrustDirectory tiap pool sengaja tidak dipublikasikan di luar pool
sendiri ([`05-design-invariants.md`](05-design-invariants.md#8-directory-dan-data-pool)),
partisi topic saja bukan kontrol akses yang cukup untuk data identity. Dua
lapisan dipisah:

- **Integritas/canonicality** (hash/commitment `proposal`/`lock-proof`/
  `approval`/`commit`/`abort`) tetap direplikasi luas ke seluruh topic
  `custody_network_id` — ini yang dibutuhkan supaya siapa pun di network bisa
  mendeteksi conflicting `settlement_id` dan mengonfirmasi canonicality tanpa
  perlu melihat isinya.
- **Isi berisi PII** (`CounterpartyMemberCard`, member/binding detail di
  dalam `proposal`/`approval`) dienkripsi ke public key pihak yang berwenang
  saja: kedua issuer terkait (source dan destination), allocation authority,
  auditor yang berwenang, dan settlement operator. Peer lain di topic yang
  sama tetap bisa memverifikasi hash/signature/canonicality tapi tidak bisa
  membaca identity di dalamnya.

Ini konsisten dengan asumsi dasar
[threat model](15-threat-model.md#trust-boundary) bahwa transport boleh
hostile — begitu payload sensitif ada di transport yang direplikasi luas
untuk keperluan availability/finality, ia tidak boleh bergantung pada
routing/partisi sebagai satu-satunya kontrol akses.

## Model data immutable

```text
proposal:{settlement_id}:{proposal_hash}
lock-proof:{settlement_id}:{lock_hash}
approval:{settlement_id}:{approval_hash}
commit:{settlement_id}:{commit_hash}
abort:{settlement_id}:{abort_hash}
```

- Setiap object immutable dan content-addressed.
- Status akhir diturunkan dari valid object graph, bukan field mutable `status`.
- Tepat satu `commit` valid atau satu `abort` valid per settlement.
- Duplicate id dengan payload berbeda adalah conflict/incident. **`settlement_id`
  sendiri wajib content-addressed** (lihat
  [`45-cross-pool-exchange.md`](45-cross-pool-exchange.md#poolexchangecontract))
  — ini membuat kondisi "duplicate id, payload beda" hampir mustahil kecuali
  memang ada equivocation asli, jadi jalur incident/suspension di atas tidak
  bisa dipicu sepihak dengan sekadar menebak/reuse ID pihak lain.

## DocStore sebagai transport

`DocStore`/Automerge boleh membawa immutable object antar-peer, tetapi verifier
menentukan canonicality dari signature, state transition, deadline, dan unique
settlement id. Last-write-wins tidak pernah menjadi aturan finansial.

Topic/version contoh:

```text
dlabsos-dwallet-settlement-v1:{custody_network_id}
```

Partition per custody network menghindari semua issuer mereplikasi kontrak yang
tidak relevan. Cross-network exchange belum didukung v1.

`SettlementOperatorBondRegistry` untuk `custody_network_id` itu ikut direplikasi
di topic yang sama (objek kecil, signed Root CA, versioned) — tanpa itu tiap
issuer tidak dapat memverifikasi sendiri gerbang "operator wajib ber-bond aktif"
sebelum menerima `SettlementCommit`
([`30-asset-chain-schema.md`](30-asset-chain-schema.md#bond-settlement-operator--per-custody-network-bukan-per-operator-2026-08-21)).
Registry tidak memuat PII, jadi ia masuk lapisan integritas/canonicality yang
direplikasi luas, bukan lapisan terenkripsi.

## Checkpoint dan retention

Settlement operator menerbitkan checkpoint:

```text
SettlementCheckpoint {
  custody_network_id,
  up_to_commit_sequence,
  previous_checkpoint_hash,
  settlement_root,
  allocation_effect_root,
  created_at,
  signatures[settlement_operator,allocation_authority]
}
```

Object committed/aborted tidak boleh dihapus. Profil member disimpan secukupnya
untuk resolve identity counterpart; detail directory lain tidak disalin.
Compaction hanya memindahkan body ke archive yang tetap content-addressed dan
dapat diaudit.

**Settlement inclusion proof (2026-07-27).** `settlement_root` di atas
mendukung mekanisme yang sama dengan
[`TransactionInclusionProof`](30-asset-chain-schema.md#canonical-transaction)
di `PoolLedger`: pihak luar (auditor pool lain, observer independen, atau
holder yang cuma menerima commit receipt-nya sendiri) bisa memverifikasi
satu `SettlementCommit` spesifik benar termasuk dalam
`SettlementCheckpoint` tertentu — via merkle path dari `commit_hash` ke
`settlement_root` — tanpa perlu akses penuh isi `SettlementStore` atau
mempercayai laporan settlement operator. Sama seperti versi `PoolLedger`,
proof ini cuma membuktikan inklusi dalam checkpoint yang dirujuk, bukan
bahwa checkpoint itu sendiri canonical (itu tetap ditentukan
`previous_checkpoint_hash`/signature quorum biasa).

## Recovery

Jika settlement operator key berotasi:

- certificate baru menunjuk checkpoint terakhir;
- in-flight settlement lama boleh diselesaikan oleh key baru hanya dengan
  re-approval atau recovery certificate;
- tidak ada rewrite commit lama;
- conflicting checkpoint menghentikan exchange otomatis.
