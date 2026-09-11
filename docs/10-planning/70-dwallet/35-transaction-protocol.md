# Protokol Transaksi Intra-pool

> Bagian dari klaster [`README.md`](README.md).

## State machine

```mermaid
stateDiagram-v2
    [*] --> Draft
    Draft --> Signed: member signs exact intent
    Signed --> Queued: issuer unreachable
    Signed --> Validating: delivered to issuer
    Queued --> Validating: retry same intent_id
    Validating --> Rejected
    Validating --> Committed: issuer sequences block, tidak trigger hold
    Validating --> HeldForReview: trigger anomaly/vault threshold
    Validating --> HeldForCoverage: pool ber-bond, nilai(tx) > exposure_cap_fine_mg
    HeldForReview --> Committed: delay_hours lewat, tanpa cancel
    HeldForReview --> Cancelled: cancel_signature valid dalam window
    HeldForCoverage --> Committed: guard #17 lengkap, block isi-tunggal + checkpoint-final
    HeldForCoverage --> Expired: valid_until lewat sebelum guard lengkap
    Committed --> Checkpointed
    Rejected --> [*]
    Cancelled --> [*]
    Expired --> [*]
    Checkpointed --> [*]
```

`HeldForCoverage` **beda** dari `HeldForReview` (§Anomaly detection di
bawah): `HeldForReview` adalah jendela reaksi anti-fraud (delay_hours,
holder bisa cancel) untuk transaksi yang *lolos* validasi tapi mencurigakan.
`HeldForCoverage` adalah transaksi yang **belum bisa diterima node sama
sekali** karena `nilai(tx)` sendirian melebihi `exposure_cap_fine_mg` —
per §Batas jujur — transaksi tunggal gross > cap dan validasi #17
([`30-asset-chain-schema.md`](30-asset-chain-schema.md#validasi-minimum-node)),
ia **ditahan** sampai keempat guard #17 terpenuhi (bond_lock top-up kedua
leader + checkpoint-final quorum finality-monitor siap), bukan menunggu
waktu berlalu. Lihat §Jalur high-value (#17) di bawah untuk detail
koordinasinya.

## Transfer flow

1. Wallet sync TrustDirectory, issuer status, fee policy, account sequence, dan
   checkpoint.
2. Recipient dipilih dari directory; UI menampilkan nama member + wallet label.
3. Wallet membangun exact metal debit/credit termasuk fee DLabs gram-native
   (`role: asset_network_fee`, default). Kalau pool memilih mode fiat
   opsional, fee dilampirkan sebagai `fiat_fee_refs` (quote/receipt untuk
   direct, atau accrual untuk batch) alih-alih credit fine_mg.
4. Holder memeriksa identity recipient, gross debit, dan net credit lalu sign.
5. Intent dikirim ke issuer lewat kontrak kernel `ctx.p2p.mailbox` (SUDAH
   diimplementasikan, standar wajib — lihat
   [`30-p2p-mesh-fabric.md` §8](../30-p2p-mesh-fabric.md#8-lapisan-ketiga-ctxp2pmailbox--mailbox-generik-point-to-point-2026-07-25-diimplementasikan)
   dan [`50-dmarket/35-order-protocol.md`](../50-dmarket/35-order-protocol.md),
   DMarket adalah konsumen pertama kontrak yang sama):
   `ctx.p2p.mailbox("dwallet").send(issuer_endpoint_id, "transaction_intent",
   intent_id, payload)` — dial langsung kalau issuer online, fallback
   store-and-forward relay opaque (terenkripsi, TTL/kuota) kalau offline,
   idempoten by `intent_id` (dedupe `(app,id)` kernel, selaras `intent_id`
   tetap yang sudah jadi invariant domain di sini), delivery receipt event
   `delivered`. TIDAK pernah lewat broadcast DocStore/pesan DChat.
6. Issuer validasi dalam durable serial transaction.
7. Issuer append block dan mengembalikan signed receipt.
8. Wallet memverifikasi receipt lalu menampilkan committed.

Flow di atas adalah jalur normal (block multi-transaksi, solo-sign issuer).
Untuk `mint`/`redemption_lock`/`transfer` yang `nilai(tx)`-nya sendiri
melebihi `exposure_cap_fine_mg` pada pool ber-bond, lihat §Jalur high-value
(#17) di bawah — round-trip-nya berbeda.

## Jalur high-value (#17) — 2026-07-29

`mint` dan `redemption_lock` **wajib** dihitung gross ke `at_risk_fine_mg`
(§Trigger checkpoint berbasis exposure,
[`30-asset-chain-schema.md`](30-asset-chain-schema.md#materialized-state-dan-checkpoint))
karena keduanya operasi paling berbahaya di bawah fork — beda dari
`transfer` biasa, keduanya **tidak selalu masuk §Transfer flow di atas**.
(`redemption_commit` yang menyusul tidak menambah eksposur baru — sudah
dibooking saat `redemption_lock`, lihat
[`50-redemption.md`](50-redemption.md#physical-redemption-holder).)
Kalau `nilai(tx)` operasi ini sendirian melebihi `exposure_cap_fine_mg`,
block tak bisa diterima lewat jalur normal (§Validasi minimum node poin
14) — satu-satunya jalan adalah validasi #17, dan protokolnya berbeda dari
Transfer flow langkah 5-7:

1. Issuer mendeteksi `nilai(tx) > exposure_cap_fine_mg` saat validasi awal
   → intent masuk state `HeldForCoverage` (§State machine), **bukan**
   diproses seperti block multi-transaksi biasa.
2. Issuer-leader mengoordinasikan **top-up `bond_lock` ad-hoc** (kalau perlu)
   untuk dirinya sendiri **dan** meminta finality-monitor-leader melakukan
   hal sama, masing-masing sampai `bond_lock active ≥ nilai(tx)` (guard #17c).
3. Issuer-leader mengumpulkan tanda tangan quorum `FinalityMonitorQuorumCert`
   (M-of-N) untuk `finality_cert` yang akan menyertai block ini — round-trip
   sinkron ke finality-monitor-leader, berbeda dari `issuer_signature` solo
   yang cukup untuk block normal.
4. Issuer-leader menyusun **satu block berisi tepat satu `LedgerTransaction`**
   (guard #17a) yang **juga membawa `PoolCheckpoint` final** ber-`finality_cert`
   yang baru dikumpulkan (guard #17b), memfinalkan transaksi itu seketika di
   block yang sama.
5. Node memvalidasi keempat guard #17 sekaligus; kurang satu → block ditolak
   (fallback ke #14 biasa). Kalau `valid_until` intent lewat sebelum guard
   lengkap (mis. monitor quorum tak responsif) → `HeldForCoverage --> Expired`,
   holder perlu re-sign.
6. Setelah committed, `at_risk_fine_mg` kembali 0 untuk zona ini (guard #17d)
   dan cap normal berlaku lagi untuk transaksi berikutnya.

Klien/wallet tidak perlu tahu detail koordinasi quorum monitor — dari sisi
holder, transaksi ini cuma terlihat lebih lambat (menunggu `HeldForCoverage`)
sebelum committed atau expired.

## Validasi issuer

- sender member aktif;
- sender binding aktif dan spend key cocok;
- recipient member/binding aktif;
- sender/recipient dapat di-resolve dari TrustDirectory checkpoint;
- holder signature dan key version valid;
- signature issuer adalah signature `active_leader` sesuai `IssuerQuorumCert`
  terkini kalau issuer memakai skema quorum (lihat
  [`55-governance-recovery-operations.md`](55-governance-recovery-operations.md#issuer-leadership-transition-quorum-failover));
  tidak mengubah alur normal kalau issuer masih single-key;
- `account_seq` tepat berikutnya;
- `intent_id` idempotent;
- intent belum expired;
- fee policy hash cocok; asset-fee payee & fine_mg cocok (default), atau
  fiat fee accrual/receipt valid kalau mode opsional dipakai;
- available balance cukup setelah lock;
- debit=credit;
- (pool ber-bond) `nilai(tx)` tidak membuat `at_risk_fine_mg` melewati
  `exposure_cap_fine_mg` (validasi #14,
  [`30-asset-chain-schema.md`](30-asset-chain-schema.md#validasi-minimum-node))
  kecuali seluruh guard #17 terpenuhi (§Jalur high-value di atas);
  `mint`/`redemption_lock` dihitung gross dalam cek ini sama seperti
  `transfer`, bukan dikecualikan;
- `plugin_integrity_ref` (2026-07-27) cocok
  [`PluginIntegrityManifest`](12-wallet-creation.md#integritas-kode-plugin-2026-07-27)
  versi yang dipublikasikan dan belum dicabut — hash tidak dikenal/mismatch
  ditolak sebelum validasi lain diproses, sebelum sempat masuk pipeline
  commit normal (tidak sampai ke tahap second-factor/delay window);
- append block + materialized state atomic.

### Anomaly detection dan delay window (2026-07-27)

Ledger append-only ([`30-asset-chain-schema.md`](30-asset-chain-schema.md))
berarti begitu transaksi commit, tidak ada undo otomatis — attacker yang
berhasil lolos semua gerbang signature menang telak seketika. `TransactionHold`
menyisipkan jendela reaksi untuk transaksi yang polanya mencurigakan, meniru
pola "vault" di Bitcoin: bukan mencegah commit, tapi menunda finalitasnya.

```text
TransactionHold {
  hold_id,
  intent_ref,
  trigger,              // above_vault_threshold | anomaly_score
  delay_hours,
  created_at,
  notice_sent_at,
  cancel_signature?,     // spend_key, recovery_key, atau guardian ack
  status                 // pending | released | cancelled
}
```

**Trigger heuristik** — sengaja dinyatakan eksplisit sebagai heuristik
policy-parameter, **bukan** klaim "AI fraud detection" yang menangkap semua
pola:

- amount di atas `vault_threshold` (policy parameter, independen dari
  threshold `SecondFactorDevice` —
  [`12-wallet-creation.md`](12-wallet-creation.md#second-factor-device-untuk-transaksi-besar-2026-07-27) —
  pool boleh set beda); atau
- anomaly score: destination pertama kali dipakai sender, amount jauh
  melampaui rata-rata historis sender, atau velocity transaksi tak wajar
  dalam window pendek.

Begitu ter-trigger: intent masuk `HeldForReview`, `HolderNoticeChannel`
([`12-wallet-creation.md`](12-wallet-creation.md#kanal-notifikasi-independen-2026-07-27))
dikirim notice, lock debit tetap aktif. Setelah `delay_hours` tanpa cancel →
lanjut `Committed` seperti alur normal. Kalau `cancel_signature` valid
diterima dalam window (dari `spend_key`, `recovery_key`, atau guardian ack —
sengaja tidak cuma `spend_key`, supaya kalau `spend_key` itu sendiri yang
dicurigai bocor holder tetap punya jalur lain) → `Cancelled`, lock dilepas,
dana tidak pernah berpindah.

**Residual risk.** Heuristik ini bisa false-positive (menunda transfer besar
legit yang memang direncanakan holder) atau false-negative (attacker sabar
tetap di bawah `vault_threshold` per transaksi — "low and slow"; velocity
heuristic membantu tapi tidak menutup total). Delay window juga cuma
berlaku pada transaksi yang ter-trigger, bukan proteksi universal untuk
semua transaksi di bawah threshold.

## Identity mismatch

Transaksi ditolak jika:

- account id tidak cocok binding — termasuk cek `account_id = sha256(domain ‖
  wallet_master_pubkey)` yang berlaku selamanya, tanpa pengecualian untuk
  recovery/warisan ([`12-wallet-creation.md`](12-wallet-creation.md#pembentukan-identifier));
  account hasil suksesi adalah account **baru** milik ahli waris, dihubungkan ke
  account lama lewat `AccountSuccessionLink` di directory, bukan lewat pelonggaran
  cek ini;
- nama/profile directory berubah tetapi wallet memakai checkpoint terlalu lama;
- member/binding suspended;
- recipient hanya memberi pubkey tanpa binding;
- cross-pool tidak membawa CounterpartyMemberCard + settlement contract.

## Retry dan ambiguous result

Timeout tidak boleh membuat intent baru. Client query/retry `intent_id` sama
hingga menerima receipt atau rejection authoritative. Jika payload berbeda untuk
id sama, issuer menandai conflict.

## Offline

Wallet boleh membuat draft offline, tetapi:

- recipient directory/checkpoint harus masih dalam freshness window;
- status hanya `queued`;
- issuer dapat meminta re-sign jika member/policy/head berubah;
- tidak ada direct holder-to-holder finality tanpa issuer.

## Fork

Fork issuer memicu suspension, pengumpulan conflicting signed block, pemilihan
last uncontested checkpoint oleh TrustNet governance, dan epoch baru. Event di
cabang contested tidak dihapus diam-diam; seluruh member mendapat incident
notice.
