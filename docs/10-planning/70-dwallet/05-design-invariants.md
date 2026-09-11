# Invariant Desain DWallet v1

> Bagian dari klaster [`README.md`](README.md).

## 1. Identity dan TrustNet

- Setiap active `account_id` wajib memiliki `WalletBindingCert` active.
- Setiap binding menunjuk tepat satu `member_id` active dalam pool.
- Seluruh member pool dapat resolve account→member dari TrustDirectory.
- Wallet tanpa binding, binding `frozen`/`retired`, member `suspended`, atau
  member `exited` tidak dapat membuat transaksi baru — dua sumbu status
  (binding vs member,
  [`10-identity-and-trust-net.md`](10-identity-and-trust-net.md#keluarsuspension))
  fail-closed dengan cara yang sama.
- Satu member boleh memiliki banyak wallet, tetapi seluruhnya tetap terhubung
  dan terlihat di directory.

## 2. Reserve dan liability

```text
total_liability_fine_mg
  = available_balances_fine_mg + active_locks_fine_mg

eligible_reserve_fine_mg
  >= allocated_to_issuers_fine_mg
  >= total_liability_fine_mg
```

- Satu kuantitas reserve tidak boleh aktif di dua allocation.
- Reserve yang dikunci sebagai `QuorumBond.custody_ref` **dikecualikan** dari
  `eligible_reserve_fine_mg` — ia menopang bond, bukan backing liability holder;
  memasukkannya sekaligus lalu men-slash-nya jadi saldo korban akan membuat satu
  lot menopang dua klaim. Efek `bond_slash`/`bond_release` dimodelkan sebagai
  action ber-`reserve_effect` yang menjaga persamaan konservasi (#5), bukan
  kredit tanpa sumber ([`30-asset-chain-schema.md`](30-asset-chain-schema.md#action-v1)).
- Mint tidak boleh melebihi allocation remainder.
- Lock hanya memindah available→locked; tidak menambah liability.
- Fee logam opsional tetap liability fully-backed; fee fiat tidak menjadi
  liability logam.
- Redemption commit menurunkan liability sebesar fine mass yang benar-benar
  keluar dari custody.

## 3. Otorisasi

- Setiap debit holder wajib merujuk signed `TransactionIntent` active spend key.
- Intent wajib memuat member/binding reference yang aktif.
- Issuer tidak boleh memindahkan saldo holder sepihak.
- Recovery privileged memakai event/reason/quorum terpisah dari transfer normal.

## 4. Canonicality dan finality

- CRDT merge/LWW tidak menentukan transaksi canonical.
- Pool event ditentukan issuer/epoch/sequence/prev hash/signature.
- Cross-pool event ditentukan satu `SettlementCommit` global.
- Fork memicu suspension dan recovery, bukan dipilih last-write-wins.
- Expiry hanya deadline pre-commit; commit historis tidak menjadi invalid.

## 5. Konservasi transaksi dan fee

```text
sum(metal debits) = sum(metal credits)
```

- Fee DLabs **default** adalah credit `fine-mg` biasa (role
  `asset_network_fee`) ke wallet DLabs, atomic dalam block yang sama —
  tunduk penuh pada persamaan konservasi logam, tidak ada pengecualian.
- Mode fiat (`fiat_issuer_batch`/`fiat_direct`) tetap tersedia sebagai
  pilihan **opsional** pool, berjalan di `FeeBillingLedger` terpisah dari
  `PoolLedger`: wajib currency, integer minor amount, policy,
  accrual/invoice, dan signed payment receipt; direct payment receipt hanya
  boleh dikonsumsi satu transaction id; issuer batch accrual harus dapat
  direkonsiliasi ke PoolLedger sequence/root.
- Nilai tampilan fiat (`SpotPriceQuote`, konversi harga spot untuk UI) tidak
  pernah masuk signed object apa pun dan tidak pernah menentukan hasil
  settlement — beda dari `FiatFeeQuote` mode opsional yang authoritative.

## 6. Unit dan encoding

- Saldo = unsigned integer `fine_milligram`.
- Reserve menyimpan `gross_mass_mg`, `fineness_ppm`, dan `fine_milligram`.
- Float, karat, persen, dan fiat tidak menjadi unit saldo — fiat cuma boleh
  tampil sebagai konversi tampilan (`SpotPriceQuote`) di atas saldo
  `fine_milligram` yang tetap sumber kebenaran, atau sebagai unit
  `FeeBillingLedger` kalau pool memilih mode fiat opsional.
- Formula persen harus menghasilkan integer final dengan rounding rule tunggal.
- Signed object memakai canonical serialization, domain separation,
  `schema_version`, dan `algorithm_id`.

## 7. Key separation

Key Root CA, governance pool, membership, allocation, settlement, issuer
ledger, custodian, assayer, wallet master/spend/recovery, dan iroh transport
tidak boleh sama. Root CA (DLabs) dan governance pool secara khusus wajib
key terpisah — Root CA hanya mengesahkan genesis, bukan operator harian pool
(lihat [`20-trust-architecture.md`](20-trust-architecture.md#dlabs-sebagai-root-ca--pengesah-tunggal-pool)).

## 8. Directory dan data pool

- Nama/member profile dan wallet mapping direplikasi ke seluruh member pool.
- Data directory tidak perlu dipublikasikan ke internet di luar pool.
- Histori mapping tidak boleh dihapus; status/version baru menggantikannya.
- Cross-pool membagikan identity counterpart yang diperlukan settlement.

## 9. Fail-safe dan audit

- Node stale wajib fail-closed untuk spend.
- Queue/relay tidak boleh ditampilkan sebagai committed.
- Setiap policy/key/member/binding/allocation/settlement/redemption change punya
  unique id, actor cert, reason, sequence, timestamp evidence, dan signature.

## 10. Exposure cap dan bond coverage

Berlaku hanya kalau pool mengaktifkan `QuorumBond` (opsional, lihat
[`30-asset-chain-schema.md`](30-asset-chain-schema.md#issuer-quorum-dan-leader-lease)).
Tujuannya menutup gap "nilai transaksi melebihi jaminan bond": bond **tidak**
diukur ke nilai transaksi individual, melainkan ke kerugian maksimum satu fork.

- **Fork hanya dapat menyerang zona belum-di-checkpoint.** Sejarah yang sudah
  masuk `PoolCheckpoint` **final** — yaitu yang membawa `finality_cert` quorum
  M-of-N finality-monitor, dan idealnya juga `external_anchor_ref` sebagai saksi
  di luar network — tidak dapat ditulis ulang tanpa memalsukan korroborasi
  eksternal. `monitor_signature` tunggal tetap korroborasi opsional, bukan
  penentu finalitas. Karena itu kerugian maksimum satu fork
  dibatasi total nilai di zona terekspos, bukan seluruh histori pool.
- **Exposure cap membatasi isi zona terekspos.** `at_risk_fine_mg` — nilai(tx)
  **gross** (wajib termasuk `mint` dan `redemption_lock`, tak pernah di-net;
  lihat [`30-asset-chain-schema.md`](30-asset-chain-schema.md#materialized-state-dan-checkpoint))
  sejak checkpoint **final** terakhir — dijaga tidak melewati
  `exposure_cap_fine_mg`; sebelum ambang terlampaui, issuer wajib memicu
  `PoolCheckpoint`. Transaksi tidak pernah ditolak karena besarnya — yang
  dirapatkan adalah frekuensi checkpoint saat trafik nilai tinggi.
- **Invariant coverage — `min` atas leader-eligible, bukan `sum`:**

  ```text
  exposure_cap_fine_mg <= min over anggota leader-eligible (bonded_fine_mg)
  ∧ setiap anggota leader-eligible punya QuorumBond active
  ```

  Operasi normal solo-sign, dan satu `fork_evidence` hanya membuat **satu** bond
  (milik leader yang equivocate) slashable — bukan seluruh N bond. Batas atas
  yang benar adalah bond tunggal terkecil yang dijamin slashable. Diambil atas
  **anggota leader-eligible** (bukan "bond yang kebetulan active"): kalau ada
  anggota leader-eligible **tanpa** bond, dialah yang jadi celah — equivocation
  olehnya membuat 0 yang slashable meski anggota lain bond besar. Karena itu di
  pool ber-bond setiap anggota leader-eligible (`IssuerQuorumCert` &
  `FinalityMonitorQuorumCert`) **wajib** ber-bond active. Selama relasi ini
  berlaku, kerugian maksimum satu fork tidak pernah melebihi bond yang bisa
  di-slash. **Catatan jujur:** satu transaksi yang `nilai(tx)` gross-nya sendiri
  > cap (mis. `mint` lot besar) **tidak** otomatis lolos — ia butuh jalur
  high-value **aturan validasi #17** (isi tunggal zona + checkpoint-final seketika
  + `bond_lock` ≥ `nilai(tx)` dari issuer-leader **dan** finality-monitor-leader,
  karena hanya keduanya yang bisa mem-fork zona isi-tunggal itu), atau ditahan
  pending coverage; jadi "tak pernah ditolak karena besar" hanya berlaku untuk
  *aliran* transaksi, bukan transaksi tunggal > cap (lihat
  [`30-asset-chain-schema.md`](30-asset-chain-schema.md#validasi-minimum-node)).
- **Cap ≤ bond ditegakkan node, bukan sekadar policy.** Selain menolak block
  over-cap (`at_risk` melewati cap — validasi poin 14), node menolak: cert quorum
  yang punya anggota leader-eligible tanpa bond dan block dengan
  `cap > min(bond leader-eligible)` (poin 15); serta `bond_release`/penurunan bond
  yang tidak atomik dengan penurunan cap atau terjadi saat `at_risk > 0` (poin 16)
  — [`30-asset-chain-schema.md`](30-asset-chain-schema.md#validasi-minimum-node).
  Tanpa poin 15/16, cap dan bond yang sama-sama policy parameter bisa di-set
  kolusif (cap besar/bond kecil), bond ditarik tepat sebelum fork, atau anggota
  bondless mengosongkan coverage — dan invariant runtuh diam-diam. Perubahan cap↔
  bond bersifat atomik; `min` atas himpunan bond kosong = keluar mode ber-bond
  terkendali, bukan `cap = 0` freeze. Penegakan tidak bergantung pada issuer
  men-checkpoint dirinya sendiri; penahanan `TransactionIntent` oleh member
  hanyalah back-pressure jalur jujur.
- **Reset cap butuh checkpoint final dari quorum finality-monitor yang ber-bond.**
  `at_risk_fine_mg` hanya di-reset oleh `PoolCheckpoint` yang dikorroborasi
  quorum M-of-N `FinalityMonitorQuorumCert` — `organization_ref` disjoint dari
  issuer, high-availability (leader-lease/heartbeat seperti issuer quorum), dan
  **setiap anggota leader-eligible ber-bond**: monitor yang equivocate (dua
  checkpoint-final konflik) di-slash setara issuer, bukan otoritas finalitas
  tanpa taruhan. Checkpoint issuer-signed semata tidak mereset cap. Saat quorum
  tak tercapai, pool degradasi ke fail-closed **hanya** untuk spend intra-pool
  yang menaikkan `at_risk` melewati cap; settlement lintas-pool berhenti seluruhnya
  (dana di-refund via `exchange_unlock`, bukan terkunci) — lihat
  [`30-asset-chain-schema.md`](30-asset-chain-schema.md#materialized-state-dan-checkpoint).
- **Slash: trigger deterministik, distribusi diadjudikasi.** `fork_evidence`
  memicu slash secara deterministik, tetapi *ke mana* bond mengalir bukan fungsi
  ledger (korban riil sering off-ledger) — distribusi lewat `SlashDistribution`
  governance, bukan kredit on-ledger otomatis. Invariant ini menjamin bond
  **cukup besar** untuk menutup kerugian, bukan bahwa distribusinya otomatis
  (lihat [`55-governance-recovery-operations.md`](55-governance-recovery-operations.md#quorum-bond-dan-slashing-2026-07-27)).
- `exposure_cap_fine_mg`, minimum `bonded_fine_mg`, dan cadence checkpoint
  tetap `policy parameter` (lihat tabel B di
  [`60-open-questions.md`](60-open-questions.md#b-default-prototype)); yang
  dikunci di sini adalah **relasinya** (cap ≤ bond), bukan angkanya. Pool yang
  tidak mengaktifkan bond tidak terikat invariant ini — deteksi/suspensi fork
  tetap berlaku, hanya tanpa kompensasi ekonomi (lihat
  [`15-threat-model.md`](15-threat-model.md#yang-dapat-menembus-model)).
- **Kepemilikan parameter: pool, bukan DLabs.** Nilai `exposure_cap_fine_mg`
  dan minimum `bonded_fine_mg` ditentukan **kesepakatan governance pool**
  (di-attach sebagai parameter pool, bagian dari `PoolGenesis`/governance
  proposal), bukan diatur DLabs/Root CA — konsisten dengan "kendali pool tidak
  pernah pindah ke DLabs"
  ([`20-trust-architecture.md`](20-trust-architecture.md#masa-berlaku-dan-auto-renewal-cert))
  dan dengan `slashing_authority` bond issuer yang memang governance root pool
  ([`30-asset-chain-schema.md`](30-asset-chain-schema.md#issuer-quorum-dan-leader-lease)).
  Yang di-lock protokol hanya **relasi** cap ≤ bond; berapa besar keduanya
  adalah pilihan risiko masing-masing pool. (Untuk
  `SettlementOperatorQuorumCert` yang melayani lintas-pool, bond-nya di ranah
  Root CA karena tak ada satu pool pun yang berwenang atasnya — beda dari cap
  intra-pool ini.)
