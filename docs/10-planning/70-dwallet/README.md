# DWallet — Ledger Kepemilikan Logam Fisik dalam TrustNet P2P — Index

> **Status: desain v1 lengkap; implementasi berjalan — Fase 0, 1, dan 2 (2026-08-22).**
> Yang sudah ada kodenya: canonical encoding + domain separation, tujuh belas
> struct signed, Merkle RFC 6962 + inclusion proof, state machine ledger,
> validasi node #1–#13, struktur reserve, vault kunci holder, dan siklus hidup
> wallet single-node (registrasi → binding + `account_open` atomic → aktivasi,
> rotasi, backup/restore, second factor, freeze) — di `plugins/DWallet/Wallet/` dan
> `plugins/DWalletIssuance/`, semuanya dengan vektor emas.
>
> **Yang masih desain**: jaringan/replikasi (F3), reserve fisik sungguhan (F4),
> transfer & fee (F5), aturan #14–#19 (pool ber-bond, suksesi), dan seluruh UI.
> Satu butir gate G2 juga masih terbuka — layar app-unlock, yang menunggu plugin
> holder. Lihat [`70-next-steps.md`](70-next-steps.md) untuk fase mana yang
> sedang berjalan.
>
> Setiap network pool adalah komunitas identity-known: seluruh member aktif
> dapat mengetahui siapa pemilik setiap wallet. Wallet anonim/pseudonim tidak
> diterima.
>
> Desain ini berfokus pada trust komunitas, reserve fisik, ledger, fee, dan
> operasi teknis.

- **Tanggal mulai/revisi**: 2026-07-24
- **Pemicu**: DLabsOS dibundel dengan wallet kepemilikan emas/perak fisik yang
  dapat dipindahkan, ditukar antar-pool compatible, dan diredeem.
- **Fondasi**: transport P2P, relay terenkripsi, CA komunitas, dan `DocStore` dari
  [`../../00-reference/50-workspace/70-p2p/20-contacts-directory.md`](../../00-reference/50-workspace/70-p2p/20-contacts-directory.md) serta
  [`../../00-reference/50-workspace/70-p2p/README.md`](../../00-reference/50-workspace/70-p2p/README.md).
- **Batas reuse**: `DocStore` adalah transport/replikasi, bukan konsensus atau
  penentu canonical ledger.

## Keputusan inti v1

1. Setiap wallet wajib terikat ke `member_id` melalui `WalletBindingCert`.
2. Seluruh member aktif dalam pool mereplikasi TrustDirectory dan mengenal
   pemilik semua wallet di pool tersebut.
3. Wallet dibuat lokal: master/spend/recovery key terpisah dari identity iroh.
4. Pengeluaran saldo wajib memakai signed intent holder; issuer tidak dapat
   memindahkan saldo sepihak.
5. Saldo selalu `(member_id, account_id, issuer_id, asset_spec_id)`, bukan satu emas global.
6. Unit protokol integer `fine_milligram`, bukan float, karat, rupiah, atau persen.
7. Mint hanya dari `ReserveAllocation` yang belum terpakai.
8. Finalisasi spend perlu issuer sequencer online; offline hanya queue.
9. Exchange v1 same-spec memakai satu global `SettlementCommit` authoritative.
10. Fee DLabs default di-credit gram-native (`asset_network_fee`, `fine_mg`)
    atomic dalam block transaksi; fiat cuma tampilan (`SpotPriceQuote`) atau
    mode off-ledger opsional (`fiat_issuer_batch`/`fiat_direct`).
11. Root, issuer, custodian, assayer, settlement, wallet, dan transport key
    selalu dipisahkan.
12. DLabs adalah Root CA tunggal yang mengesahkan genesis setiap pool; pool
    yang tidak disahkan tetap bisa berjalan teknis tapi terisolasi dari
    settlement network (lihat
    [`20-trust-architecture.md`](20-trust-architecture.md#dlabs-sebagai-root-ca--pengesah-tunggal-pool)).
13. Custodian dan assayer tidak punya wallet secara default — dokumen
    digital + fee fiat/off-ledger, kecuali opt-in jadi member network.
14. DLabs menarik fiat operasional dengan menjual saldo `fine_mg`-nya
    sendiri via transfer biasa ("topup provider"), bukan redemption rutin —
    lihat
    [`40-network-and-issuer-fees.md`](40-network-and-issuer-fees.md#dlabs-menarik-fiat--topup-provider-bukan-redemption-rutin).
15. Cert Root CA punya masa berlaku (default 12 bulan) dan auto-renewal
    otomatis berbasis threshold `asset_network_fee`, tanpa approval manual
    dan tanpa fee renewal terpisah; expired = hard cutoff kriptografis
    (bukan grace period), kendali pool tidak pernah pindah ke DLabs.
    Satu-satunya fee fiat yang wajib adalah genesis fee (one-time, karena
    ledger pool belum eksis saat itu) — lihat
    [`20-trust-architecture.md`](20-trust-architecture.md#masa-berlaku-dan-auto-renewal-cert)
    dan
    [`40-network-and-issuer-fees.md`](40-network-and-issuer-fees.md#genesis-fee--satu-satunya-fee-fiat-yang-wajib-bukan-opsional).
16. Dokumen bukti fisik (foto/assay report) dipegang **custodian** sebagai
    pemegang kanonis, bukan pool network atau DLabs — ledger cuma simpan
    hash-nya. Root CA DLabs dan governance root pool wajib **M-of-N
    multisig** (bukan single-key), dengan syarat backup+restore per
    anggota quorum, supaya kematian/device hilangnya satu orang tidak
    pernah jadi single point of failure — lihat
    [`25-physical-verification.md`](25-physical-verification.md#objek-reserve)
    dan
    [`55-governance-recovery-operations.md`](55-governance-recovery-operations.md#kontinuitas-root-ca-dan-governance-root).
17. DLabs tidak pernah sign transaksi intra-pool (transfer/mint/redemption
    cukup signature holder+issuer, DLabs cuma verifier pasif after-the-
    fact) — tapi **memang** sign `SettlementCommit` exchange lintas-pool
    sebagai `settlement_operator` (operational service disertifikasi Root
    CA, bukan Root CA dingin itu sendiri), karena itu satu-satunya pihak
    yang sudah dipercaya kedua pool sekaligus — lihat
    [`20-trust-architecture.md`](20-trust-architecture.md#dua-peran-dlabs-verifier-pasif-vs-settlement-operator-aktif).
18. Auditor/monitor wajib **independen** dari custodian/assayer dengan
    **akses fisik langsung** ke vault (bukan cuma review dokumen), jadwal
    audit terjadwal+sewaktu-waktu, dan hak member memicu audit ad-hoc —
    ini menjembatani gap "kriptografi tidak membuktikan keberadaan logam",
    mengurangi risiko kolusi tapi tidak menghilangkannya — lihat
    [`20-trust-architecture.md`](20-trust-architecture.md#independensi-dan-akses-fisik-auditor).
19. `AssetSpec` adalah **registry kanonik DLabs** (signed+versioned, pola
    sama dengan `DlabsFeePolicy`) — pool memilih/mengadopsi entri saat
    genesis, bukan mendefinisikan sendiri; ini yang membuat exchange
    lintas-pool bisa mensyaratkan `asset_spec_id` sama secara berarti
    (dua pool merujuk entri yang sama, bukan kebetulan) — lihat
    [`25-physical-verification.md`](25-physical-verification.md#assetspec--registry-kanonik-dlabs).
20. Recovery bukan sekadar label: `RecoveryPolicy` konkret (guardian
    terdaftar dari directory + ack sendiri, quorum, cooling-off) dan
    pewarisan konkret (`SuccessionDirective` beneficiary, atau pool
    succession policy) — semua lewat recovery event, tanpa penyitaan
    otomatis — lihat
    [`32-wallet-mechanism.md`](32-wallet-mechanism.md#recoverypolicy-dan-pendaftaran-guardian)
    dan
    [`55-governance-recovery-operations.md`](55-governance-recovery-operations.md#member-meninggaltidak-dapat-bertindak).
21. Perhitungan fee authoritative **sepenuhnya deterministik dari
    `fine_mg`** (`basis_points_of_amount`/`fixed_fine_mg`); harga spot tidak
    pernah masuk perhitungan fee, cuma tampilan — lihat
    [`40-network-and-issuer-fees.md`](40-network-and-issuer-fees.md#dlabsfeepolicy--publikasi-dan-wewenang).
22. Fork **intra-pool** diadjudikasi **governance root pool** (bukan Root CA
    DLabs) lewat `ForkResolution` (last uncontested sequence + korroborasi
    replika, signed M-of-N) — lihat
    [`55-governance-recovery-operations.md`](55-governance-recovery-operations.md#siapa-memilih-checkpoint-dan-bagaimana).
23. Issuer boleh diperkuat jadi **quorum M-of-N dengan leader lease**
    (`IssuerQuorumCert`) alih-alih single-key statis — operasi normal tetap
    solo-sign (latency tidak berubah), tapi missed-heartbeat memicu
    `LeaderTransition` fast path (M-of-N anggota quorum, orde menit) alih-alih
    menunggu unavailability window successor issuer (jam); fork evidence
    tetap lewat jalur fork existing. Efektif menahan koersi hukum hanya kalau
    anggota quorum independen secara legal — lihat
    [`55-governance-recovery-operations.md`](55-governance-recovery-operations.md#issuer-leadership-transition-quorum-failover).
24. `DlabsFeePolicy` tetap sepihak DLabs (bukan ratifikasi pool), tapi
    keynya wajib **M-of-N multisig** setingkat Root CA, dibatasi
    `max_delta_bps` per versi, dan wajib **notice window** sebelum efektif —
    menahan kompromi key dan penyalahgunaan sepihak tanpa mengubah wewenang
    nominal DLabs — lihat
    [`40-network-and-issuer-fees.md`](40-network-and-issuer-fees.md#dlabsfeepolicy--publikasi-dan-wewenang).
25. `account_id = sha256(domain ‖ wallet_master_pubkey)` adalah invariant yang
    **dicek selamanya**, tidak pernah dilonggarkan untuk recovery maupun
    warisan. Karena itu **pewarisan = akun baru milik ahli waris + pindah
    saldo**, bukan mengoper akun almarhum: satu `recovery_adjustment` ber-lima
    penjaga (validasi #18), akun sumber berakhir nol dan `retired`, dan
    `AccountSuccessionLink` menjaga riwayat tetap bisa ditelusuri lintas
    identitas — lihat
    [`55-governance-recovery-operations.md`](55-governance-recovery-operations.md#member-meninggaltidak-dapat-bertindak).
26. `QuorumBond` settlement operator didefinisikan **per custody network**
    (`SettlementOperatorBondRegistry` signed Root CA, dengan `host_pool_id`
    sebagai tempat pembukuan yang **bukan** pemilik) — memanfaatkan fakta bahwa
    exchange lintas-pool sudah mensyaratkan custody network yang sama, sehingga
    slash mengalir ke pool korban lewat reallocation intra-network biasa dan
    tidak butuh mekanisme baru — lihat
    [`30-asset-chain-schema.md`](30-asset-chain-schema.md#bond-settlement-operator--per-custody-network-bukan-per-operator-2026-08-21).

## Urutan baca

| # | File | Ringkasan |
|---|---|---|
| 1 | [`00-overview.md`](00-overview.md) | Positioning, scope, TrustNet, dan peta komponen. |
| 2 | [`05-design-invariants.md`](05-design-invariants.md) | Invariant reserve, identity, ledger, key, dan fee. |
| 3 | [`10-identity-and-trust-net.md`](10-identity-and-trust-net.md) | Member directory dan binding wallet yang dikenal seluruh pool. |
| 4 | [`12-wallet-creation.md`](12-wallet-creation.md) | Generate key sampai activation receipt secara teknis. |
| 5 | [`15-threat-model.md`](15-threat-model.md) | Ancaman dan mitigasi teknis/social trust. |
| 6 | [`20-trust-architecture.md`](20-trust-architecture.md) | Role, certificate, status, TrustNet governance, dan masa berlaku/auto-renewal cert Root CA. |
| 7 | [`25-physical-verification.md`](25-physical-verification.md) | Reserve lot, assay, allocation, checkpoint, migrasi vault. |
| 8 | [`28-pool-boundary.md`](28-pool-boundary.md) | Pool = identity + sequencing + liability domain. |
| 9 | [`30-asset-chain-schema.md`](30-asset-chain-schema.md) | Canonical event log, member binding, intent, block, checkpoint. |
| 10 | [`32-wallet-mechanism.md`](32-wallet-mechanism.md) | Account/device/recovery/balance proof setelah aktivasi. |
| 11 | [`35-transaction-protocol.md`](35-transaction-protocol.md) | Transfer, idempotensi, finality, dan directory validation. |
| 12 | [`40-network-and-issuer-fees.md`](40-network-and-issuer-fees.md) | Fee DLabs gram-native default, tampilan fiat via spot quote, mode fiat opsional (direct/batch billing), genesis fee, dan hardening `DlabsFeePolicy` (multisig, cap delta, notice window). |
| 13 | [`45-cross-pool-exchange.md`](45-cross-pool-exchange.md) | Settlement atomic same-spec + identity counterpart. |
| 14 | [`47-pool-exchange-store.md`](47-pool-exchange-store.md) | Penyimpanan settlement dan checkpoint. |
| 15 | [`48-rate-discovery.md`](48-rate-discovery.md) | Quote/haircut/fee eksplisit, bukan market-rate same-spec. |
| 16 | [`50-redemption.md`](50-redemption.md) | Redemption holder; DLabs pakai flow sama untuk ubah fee credit gram-native (mode default) jadi fisik. Di mode fiat opsional fee DLabs tidak pernah jadi logam. |
| 17 | [`55-governance-recovery-operations.md`](55-governance-recovery-operations.md) | Recovery berbasis TrustNet, incident, DR, monitoring, dan issuer leadership transition (quorum failover). |
| 18 | [`60-open-questions.md`](60-open-questions.md) | Decision register, default prototype, dan gate G1–G9 (tiap gate dipetakan ke fase). |
| 19 | [`62-arsitektur-implementasi.md`](62-arsitektur-implementasi.md) | **Kalau desain ini dikodekan, bentuknya apa** — peta paket core vs kit penerbit, plugin per-role, pemetaan objek ke pipa kernel P2P (`feed()`/`mailbox`) beserta konsekuensinya, append serial issuer, dan batas uji. |
| — | [`65-ui-mockups/`](65-ui-mockups/README.md) | Mockup ASCII layar DWallet (eksplorasi konsep), disusun per-role mengikuti organisasi: member / pool / dlabs + shared. |
| 20 | [`70-next-steps.md`](70-next-steps.md) | Roadmap berfase F0–F10 dengan exit criteria yang bisa dibuktikan. |

## Bahasa normatif

- **WAJIB / DILARANG** = invariant keselamatan/integritas.
- **Default v1** = parameter awal yang boleh diubah lewat policy version baru.
- **Gate** = pekerjaan operasional/security yang harus lulus sebelum fase lanjut.
