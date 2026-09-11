# Threat Model DWallet v1

> Bagian dari klaster [`README.md`](README.md).

## Aset yang dilindungi

- mapping member↔wallet dan integrity TrustDirectory;
- wallet private/recovery keys;
- canonical balance/liability;
- reserve lot/allocation/custody evidence;
- issuer/allocation/settlement keys;
- asset-credit fee DLabs (default) serta fiat fee accrual/invoice/payment
  receipt (mode opsional);
- receipt/checkpoint/audit archive;
- kemampuan redeem holder maupun DLabs.

## Trust boundary

```mermaid
flowchart LR
    Member[Known Member]
    Wallet[Wallet Service]
    P2P[P2P Transport]
    Issuer[Issuer Sequencer]
    Settlement[Settlement + Allocation]
    Custody[Custodian + Assayer]
    Directory[TrustDirectory]

    Member --> Directory --> Wallet
    Wallet -->|signed intent| P2P --> Issuer
    Issuer --> Settlement --> Custody
```

Transport boleh hostile. Replay, duplication, delay, reordering, atau relay yang
membaca metadata tidak boleh mengubah hasil finansial.

## Ancaman dan mitigasi

| Ancaman | Mitigasi | Risiko residu |
|---|---|---|
| Member membuat wallet palsu atas nama orang lain | proof-of-possession, member signature, introducer endorsement, issuer binding. | Introducer+issuer dapat berkolusi. |
| Banyak wallet untuk menyamarkan pelaku | Semua wallet terhubung ke member_id yang sama dan terlihat pool. | Member dapat memakai identity komunitas berbeda di pool berbeda. |
| Sybil member | Dua introducer aktif, issuer approval, founder genesis, directory transparan. | Komunitas besar tetap perlu review pola endorsement. |
| Holder double-spend/replay | account_seq, intent_id, issuer serialization, durable locks. | Issuer offline membuat transaksi tertunda. |
| Issuer debit sepihak | Signed exact holder intent; recovery event terpisah. | Issuer dapat menyensor/menunda — holder yang disensor dapat eskalasi ke governance root; sensor persisten memicu review/incident, tapi tetap trust point selama issuer tunggal per pool. |
| Issuer menyensor pakai alasan checkpoint "basi" (soft censorship) | `max_staleness_sequence` eksplisit ([`30-asset-chain-schema.md`](30-asset-chain-schema.md#transaction-intent-holder)) — refusal re-sign di luar ambang ini valid, di dalam ambang otomatis terhitung penyensoran (baris di atas). | Ambang tetap `policy parameter` per pool; issuer masih bisa menunda dalam batas ambang yang sah. |
| Issuer fork | Sequence/prev/checkpoint monitor, auto-suspend, recovery epoch; kalau issuer memakai `IssuerQuorumCert`, equivocation antar leader ditangkap sebagai fork evidence yang sama (lihat [`55-governance-recovery-operations.md`](55-governance-recovery-operations.md#issuer-leadership-transition-quorum-failover)). Kalau pool mengaktifkan `QuorumBond`, kerugian finansial fork dibatasi invariant `exposure_cap_fine_mg <= min(active bonded_fine_mg)` (**`min`, bukan `sum`** — satu equivocation hanya membuat satu bond slashable), ditegakkan node (validasi #14/#15/#16, `at_risk` gross termasuk `mint`/`redemption_lock`) — [`05-design-invariants.md`](05-design-invariants.md#10-exposure-cap-dan-bond-coverage). | Cabang contested perlu keputusan TrustNet governance. Tanpa bond (opsional), fork tetap terdeteksi & di-suspend tetapi tanpa kompensasi ekonomi. Distribusi bond diadjudikasi (baris di bawah), bukan pemulihan otomatis. |
| Fork di bawah `exchange_lock` yang sudah di-`SettlementCommit` → double-spend lintas-pool | `SettlementCommit` mensyaratkan `source_lock_tx` sudah **ter-checkpoint-final** (bukan sekadar ter-append) sebelum terbit ([`45-cross-pool-exchange.md`](45-cross-pool-exchange.md#finalitas-source-lock-2026-07-29)) — lock yang final tak lagi di zona yang bisa di-fork. | Menambah latency lock (menunggu satu checkpoint final); kompensasi bila insiden lintas-pool tetap terjadi via `SlashDistribution` adjudikasi. |
| Slash bond dibagi salah (kompensasi ganda / korban off-ledger terlewat) | Distribusi bukan otomatis: `SlashDistribution` adjudikasi governance dengan bukti reliance; pihak on-ledger yang sudah dipulihkan `ForkResolution` tidak berhak lagi (anti double-comp) — [`55-governance-recovery-operations.md`](55-governance-recovery-operations.md#quorum-bond-dan-slashing-2026-07-27). | Distribusi secepat adjudikasi governance, bukan instan; sengketa reliance off-ledger tetap judgment. |
| Reset-cap butuh finality-monitor → pool freeze saat monitor tak tersedia | Finality-monitor = quorum M-of-N high-availability (leader-lease/heartbeat, disjoint dari issuer); degradasi fail-closed **hanya** untuk spend intra-pool yang melewati cap. Settlement lintas-pool berhenti seluruhnya, tapi lock di-refund via `exchange_unlock` bukan terkunci ([`45-cross-pool-exchange.md`](45-cross-pool-exchange.md#finalitas-source-lock-2026-07-29)). | Liveness spend di atas cap & seluruh settlement lintas-pool bergantung ketersediaan quorum finality-monitor (trade-off keamanan vs liveness). |
| Anggota quorum leader-eligible tanpa bond mengosongkan coverage `min` | Validasi #15 mewajibkan **setiap** anggota leader-eligible (`IssuerQuorumCert`/`FinalityMonitorQuorumCert`) ber-`QuorumBond` active; node menolak cert quorum dengan anggota leader-eligible bondless ([`30-asset-chain-schema.md`](30-asset-chain-schema.md#validasi-minimum-node)). | Bond tetap opsional di level pool (kalau diaktifkan, wajib merata ke semua leader-eligible). |
| Finality-monitor equivocate (dua checkpoint-final konflik) tanpa penalti | Monitor kini ber-`bond_ref` wajib + `lease_seq`/`active_leader_id`; equivocation monitor = `fork_evidence` yang di-slash setara issuer, resolusi via `ForkResolution` penuh ([`30-asset-chain-schema.md`](30-asset-chain-schema.md#materialized-state-dan-checkpoint)). | Kolusi monitor+issuer satu beneficial owner tetap residu (sama kelas issuer quorum satu-entitas). |
| Governance root meng-capture bond yang di-slash (dalih "korban") | `SlashDistribution` mempublikasikan daftar klaim + hash bukti reliance dengan review/dispute window; penerima dibatasi member directory; member bisa menyanggah ([`55-governance-recovery-operations.md`](55-governance-recovery-operations.md#quorum-bond-dan-slashing-2026-07-27)). | Kolusi seluruh quorum governance root **tanpa** penyanggah tetap bisa menyimpang — sama kelas residu rewrite checkpoint oleh quorum. |
| Monitor berkolusi dengan issuer → checkpoint reset-cap palsu (pool ber-bond) | `MonitorCert` ber-`organization_ref` **disjoint** dari issuer quorum + `min_independent_monitors` distinct, ditegakkan governance root (penerbitan cert) dan node (validasi checkpoint reset-cap); `external_anchor_ref` jadi saksi eksternal yang tak dapat dipaksa berkolusi ([`20-trust-architecture.md`](20-trust-architecture.md#independensi-monitor-untuk-korroborasi-checkpoint)). | Kolusi monitor+issuer di bawah satu beneficial owner **plus** absennya anchor tetap dapat memalsukan reset-cap — sama residual dengan issuer quorum satu-entitas. |
| Governance/quorum pool retroaktif rewrite sejarah checkpoint lama | `ExternalAnchorCommitment` — checkpoint dibundel ke merkle root dan dipublikasikan ke chain publik immutable secara periodik ([`30-asset-chain-schema.md`](30-asset-chain-schema.md#materialized-state-dan-checkpoint)); `ForkResolution` yang mengklaim sejarah lebih lama dari checkpoint ter-anchor jadi terbantahkan siapa pun di luar network ([`55-governance-recovery-operations.md`](55-governance-recovery-operations.md#external-checkpoint-anchoring-2026-07-27)). | Window antar-anchor tetap rentan kolusi; anchoring cuma efektif untuk checkpoint yang sudah lewat publish. |
| Issuer dipaksa berhenti/tidak bisa sign (force majeure — disita, dipaksa otoritas hukum, jaringan diputus) | `IssuerQuorumCert` leader-lease + `LeaderTransition` M-of-N fast path, window turun dari unavailability window successor issuer (berjam-jam) ke orde menit ([`55-governance-recovery-operations.md`](55-governance-recovery-operations.md#issuer-leadership-transition-quorum-failover)). | Kalau seluruh anggota quorum satu entitas hukum yang sama, koersi hukum tetap menjangkau semuanya sekaligus — mekanisme ini cuma menahan kegagalan teknis dalam kasus itu. |
| Double-mint reserve | Global allocation registry + reserve/liability reconciliation oleh auditor independen dengan akses fisik langsung ke vault (bukan cuma review dokumen); rotasi auditor + boleh >1 auditor independen menaikkan biaya kolusi. | Custodian+allocation+auditor collusion masih mungkin. |
| Counterfeit/short-weight | Independent assay, serial evidence, calibrated equipment, re-assay. | Fisik tidak dapat dijamin signature saja. |
| Custodian theft/loss | Dual control, inventory, insurance, quarantine, coverage suspension, audit fisik terjadwal + sewaktu-waktu (unannounced) plus hak member memicu audit ad-hoc. | Shortfall fisik tetap dapat terjadi. |
| Asset-credit fee salah hitung/dialihkan (default) | Policy hash + konservasi fine mass biasa (sama seperti debit/credit lain) — bukan mekanisme terpisah untuk fee; `DlabsFeePolicy` wajib multisig + `max_delta_bps` + notice window sebelum efektif ([`40-network-and-issuer-fees.md`](40-network-and-issuer-fees.md#dlabsfeepolicy--publikasi-dan-wewenang)). | Compromised **quorum** policy signer (bukan cuma satu key) tetap perlu suspension; kolusi seluruh quorum signer masih risiko residu. |
| Fiat fee dialihkan/diubah (mode opsional) | DLabs-signed policy/quote, exact currency+minor amount, accrual root. | Compromised billing signer perlu suspension. |
| Receipt fiat dipakai ulang/palsu (mode opsional) | DLabs signature, receipt id, payer/action binding, atomic consume by tx id. | Payment service outage menunda direct mode. |
| Issuer tidak membayar batch invoice (mode opsional) | Accrual checkpoint, invoice aging, warning/suspension policy. | DLabs menanggung credit risk selama grace period. |
| Wallet key theft | Secure storage, passphrase, recovery quorum, notice, freeze; spending limit per spend-key + konfirmasi out-of-band untuk amount besar (opsional policy) — bentuk konkretnya `SecondFactorDevice` (2026-07-27): tanda tangan kedua dari device offline terpisah wajib untuk transaksi di atas threshold ([`12-wallet-creation.md`](12-wallet-creation.md#second-factor-device-untuk-transaksi-besar-2026-07-27)). Untuk transaksi di bawah threshold yang lolos tapi polanya mencurigakan, `TransactionHold` (2026-07-27) menunda finalitas ([`35-transaction-protocol.md`](35-transaction-protocol.md#anomaly-detection-dan-delay-window-2026-07-27)), dan holder/guardian bisa `HolderFreezeRequest` (2026-07-27) begitu curiga ([`32-wallet-mechanism.md`](32-wallet-mechanism.md#self-service-freeze-2026-07-27)). | Malware pada unlocked device masih dapat meminta signature di bawah limit; kalau kedua device (utama + second-factor) dicuri bersamaan dalam keadaan unlocked, second factor tidak menolong; attacker yang sabar tetap di bawah `vault_threshold` ("low and slow") tidak ter-trigger `TransactionHold`. |
| Device dipinjam/dicuri sebentar dalam keadaan tidak locked oleh OS (casual access, bukan malware/theft key) | App unlock (2026-07-27): PIN/biometric wajib sebelum masuk layar utama wallet + auto-lock timeout + lockout setelah gagal berulang ([`12-wallet-creation.md`](12-wallet-creation.md#app-unlock-2026-07-27)). | Tidak melindungi dari device yang sudah root/jailbreak, atau kalau OS lock screen itu sendiri sudah dibobol. |
| Recovery abuse | Known-member guardians, issuer quorum, delay, directory notice, dispute; `HolderFreezeRequest` (2026-07-27) jalur guardian tunggal jadi deteksi dini sebelum recovery penuh diperlukan ([`32-wallet-mechanism.md`](32-wallet-mechanism.md#self-service-freeze-2026-07-27)). | Recovery authority tetap trust point. |
| Plugin/app DWallet dimodifikasi diam-diam (file lokal dipatch, atau distribusi awal tercemar) | `PluginIntegrityManifest` (2026-07-27) — registry hash bundle resmi signed DLabs, issuer menolak intent dengan hash tak dikenal/mismatch sebelum masuk pipeline commit ([`12-wallet-creation.md`](12-wallet-creation.md#integritas-kode-plugin-2026-07-27)). | Tidak menutup OS-level automation yang tidak mengubah kode; kalau distribusi resmi sendiri tercemar (signing key DLabs bocor), verifikasi ini meloloskannya — sama seperti keterbatasan self-attested Root CA; reproducible build belum ada. |
| Directory tampering | Immutable signed events, checkpoint, full replication ke member pool. | Collusion issuer+governance signer dapat membuat identity palsu. |
| DoS/storage flood | Membership-gated access, quota, rate limit, size cap. | Targeted issuer outage menghentikan pool. |
| Schema downgrade | Canonical encoding, domain separation, minimum version, conformance tests. | Multi-language parser bug tetap mungkin. |

## Yang dapat menembus model

V1 tidak mengklaim aman jika:

- governance/recovery quorum berkolusi;
- custodian, allocation authority, dan auditor berkolusi;
- device holder dikuasai saat wallet unlocked;
- seluruh backup dan recovery signer hilang;
- mayoritas introducer/issuer sengaja membentuk member identity palsu;
- seluruh anggota `IssuerQuorumCert` (atau seluruh signer `DlabsFeePolicy`)
  berada di satu entitas hukum yang sama dan dipaksa otoritas hukum
  bersamaan;
- seluruh monitor reset-cap berkolusi dengan issuer di bawah satu beneficial
  owner **dan** checkpoint tidak ter-anchor ke chain publik (pool ber-bond).

Mitigasi utamanya adalah transparansi directory, organisasi terpisah, threshold,
exposure cap, audit, dan kemampuan pool menyuspend actor.

## Security acceptance

- property/fuzz test canonical encoding dan state machine;
- wallet creation/restore/replay tests;
- Sybil dan forged-binding tests;
- fiat fee accrual/invoice/receipt/replay tests dan asset-fee conservation tests;
- fork/partition/duplicate/timeout/restore/shortfall chaos tests;
- independent cryptographic/design review;
- tidak ada unresolved critical/high finding.
