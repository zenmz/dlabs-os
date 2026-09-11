# Flow Map — Peta State Machine Lintas Semua Mockup

> Bagian dari klaster [`../README.md`](../README.md). File ini **bukan** desain
> baru — semua state di bawah sudah didefinisikan di dokumen teknis, cuma
> dikumpulkan di satu tempat dan dipetakan ke layar (per role) yang
> merepresentasikannya. Layar mockup lain (happy path) cukup link balik ke sini
> untuk state lain — tidak ada gambar ulang tiap varian di tiap file.

Kolom "Direpresentasikan di" menunjuk file per-role di struktur baru (member /
pool / dlabs). Karena tiap state kini punya rumah eksplisit, tidak ada lagi
baris `belum di-mockup`.

## Transfer intra-pool

```mermaid
stateDiagram-v2
    [*] --> Draft
    Draft --> Signed: member signs exact intent
    Signed --> Queued: issuer unreachable
    Signed --> Validating: delivered to issuer
    Queued --> Validating: retry same intent_id
    Validating --> Rejected
    Validating --> Committed: issuer sequences block
    Committed --> Checkpointed
    Rejected --> [*]
    Checkpointed --> [*]
```

Sumber: [`../../35-transaction-protocol.md`](../../35-transaction-protocol.md#state-machine).

| State | Direpresentasikan di | Catatan |
|---|---|---|
| `Draft`/`Signed` (happy path) | holder [`60-transfer-compose`](../10-member/00-holder/60-transfer-compose.md) + [`65-transfer-fee-sign`](../10-member/00-holder/65-transfer-fee-sign.md) | — |
| `Queued` (issuer offline) | holder [`70-transfer-states`](../10-member/00-holder/70-transfer-states.md) | banner "menunggu issuer online", offline hanya queue |
| `Validating`/`Committed`/`Rejected` (sisi issuer) | issuer [`30-transfer-finalize`](../20-pool/10-issuer/30-transfer-finalize.md) | sequencing, validasi, alasan reject |
| `Rejected` (sisi holder) | holder [`70-transfer-states`](../10-member/00-holder/70-transfer-states.md) | banner alasan reject (balance/signature/policy) |
| `Committed`/`Checkpointed` | holder [`75-transaction-receipt`](../10-member/00-holder/75-transaction-receipt.md) | receipt + inclusion proof |

## Exchange lintas pool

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

Sumber: [`../../45-cross-pool-exchange.md`](../../45-cross-pool-exchange.md#state-machine).

| State | Direpresentasikan di | Catatan |
|---|---|---|
| `Quoted` (happy path) | holder [`80-exchange`](../10-member/00-holder/80-exchange.md) | quote 30 menit |
| `SourceLocked`/`Approved` (operator side) | dlabs [`00-settlement-console`](../30-dlabs/10-settlement-operator/00-settlement-console.md) | daftar contract per state |
| `Committed` | holder [`75-transaction-receipt`](../10-member/00-holder/75-transaction-receipt.md) | — |
| `Expired`/`Aborted` (sisi holder) | holder [`85-exchange-states`](../10-member/00-holder/85-exchange-states.md) | quote lewat `commit_deadline`; banner timeout/reject, `exchange_unlock` |

## Redemption

```mermaid
stateDiagram-v2
    [*] --> Requested
    Requested --> Locked: issuer validates member + balance
    Locked --> Approved: quote/form ready
    Approved --> Fulfilled: custodian/payment evidence
    Fulfilled --> Committed: burn liability
    Locked --> Aborted: reject/timeout -> unlock
    Approved --> Aborted: cancel before fulfillment
    Committed --> [*]
    Aborted --> [*]
```

Sumber: [`../../50-redemption.md`](../../50-redemption.md#state-machine).

| State | Direpresentasikan di | Catatan |
|---|---|---|
| Sisi holder (semua state) | holder [`90-redemption`](../10-member/00-holder/90-redemption.md) | physical & fiat, termasuk `Aborted` |
| `Locked`/`Approved` (validasi + burn) | issuer [`40-redemption-validate`](../20-pool/10-issuer/40-redemption-validate.md) | — |
| `Fulfilled` (handover fisik) | custodian [`30-redemption-fulfillment`](../20-pool/40-custodian/30-redemption-fulfillment.md) | bukti custodian |

## Wallet activation

```mermaid
stateDiagram-v2
    [*] --> local_only
    local_only --> pending_trust: registration terkirim
    pending_trust --> pending_issuer: endorsement cukup
    pending_issuer --> active_zero_balance: binding + account_open
```

Sumber: [`../../12-wallet-creation.md`](../../12-wallet-creation.md#8-aktivasi-lokal).

| State | Direpresentasikan di | Catatan |
|---|---|---|
| `local_only`→`pending_issuer` | holder [`10-wallet-creation`](../10-member/00-holder/10-wallet-creation.md) langkah 3 | — |
| `pending_issuer`→`active_zero_balance` (sisi issuer) | issuer [`00-account-binding-open`](../20-pool/10-issuer/00-account-binding-open.md) | terbitkan `WalletBindingCert` + `account_open` |
| `active_zero_balance` | holder [`10-wallet-creation`](../10-member/00-holder/10-wallet-creation.md) langkah 4 | saldo awal 0, mint terpisah |

## Membership (join sebelum wallet)

```mermaid
flowchart LR
    A[MembershipRequest dibuat] --> B[Menunggu introducer 0/2]
    B --> C[1/2 introducer sign]
    C --> D[2/2 introducer sign]
    D --> E[Membership operator review]
    E -->|approve| F[MembershipCert terbit -> active]
    E -->|reject| G[Ditolak]
```

Sumber: [`../../10-identity-and-trust-net.md`](../../10-identity-and-trust-net.md#membentuk-member-sebelum-membuat-wallet)
(7 langkah).

| State | Direpresentasikan di | Catatan |
|---|---|---|
| Sisi pemohon | holder [`00-membership-join`](../10-member/00-holder/00-membership-join.md) | — |
| Sisi introducer (sign endorsement) | introducer [`00-endorse-member`](../10-member/10-introducer/00-endorse-member.md) | — |
| Sisi operator (review + issue cert) | membership operator [`00-membership-review-issue`](../20-pool/30-membership-operator/00-membership-review-issue.md) | — |

## Mint (pipeline deposit + authorization)

```mermaid
flowchart LR
    Receive --> Authenticate --> Assay --> Quarantine --> Lot["Lot (ReserveLotAttestation)"]
    Lot --> Allocate["Allocate (ReserveAllocation)"]
    Allocate --> Gate{MintAuthorization\ndual-signature}
    Gate -->|coverage OK| Mint["Mint -> credit fine_mg"]
    Gate -->|coverage < 100% / stale| Suspend[Auto-suspend]
```

Sumber: [`../../25-physical-verification.md`](../../25-physical-verification.md#pipeline-deposit)
+ [`../../25-physical-verification.md`](../../25-physical-verification.md#mint-authorization).

| State | Direpresentasikan di | Catatan |
|---|---|---|
| Assay (attest mass/fineness) | assayer [`00-assay-report`](../20-pool/50-assayer/00-assay-report.md) | — |
| Lot attestation (custody + evidence) | custodian [`00-lot-attestation`](../20-pool/40-custodian/00-lot-attestation.md) | — |
| Allocate (reserve→issuer) | allocation authority [`00-reserve-allocation`](../20-pool/20-allocation-authority/00-reserve-allocation.md) | global registry, cegah double-mint |
| Mint gate (dual-signature) | issuer [`10-mint-authorization`](../20-pool/10-issuer/10-mint-authorization.md) | coverage check + gating |
| Kredit diterima (holder) | holder [`20-dashboard`](../10-member/00-holder/20-dashboard.md) | entri riwayat "mint diterima" |

## Recovery (device/spend key hilang)

```mermaid
flowchart LR
    A[Member ajukan recovery] --> B[2 guardian member konfirmasi]
    B --> C["Account frozen_recovery_pending\n(cooling-off 72 jam default)"]
    C --> D[Pool notice ke seluruh member]
    D --> E[Issuer terbitkan binding version baru]
    E --> F[Spend key lama retired, saldo tidak berubah]
```

Sumber: [`../../32-wallet-mechanism.md`](../../32-wallet-mechanism.md#recovery-berbasis-trustnet).

| State | Direpresentasikan di | Catatan |
|---|---|---|
| Sisi pemohon (ajukan→frozen→selesai) | holder [`100-recovery-request`](../10-member/00-holder/100-recovery-request.md) | cooling-off default 72 jam |
| Sisi guardian (konfirmasi/tolak) | guardian [`00-approve-recovery`](../10-member/20-guardian/00-approve-recovery.md) | — |

## Suksesi (member meninggal/tidak dapat bertindak)

```mermaid
flowchart LR
    A[Trigger death/incapacity diklaim] --> B{Beneficiary terdaftar?}
    B -->|Jalur A: SuccessionDirective| C[Guardian quorum + governance konfirmasi]
    B -->|Jalur B: tanpa beneficiary| D[Saldo frozen -> pool succession policy]
    C --> E[recovery_adjustment ke beneficiary]
    D --> F[Governance adjudikasi klaim ahli waris] --> E
```

Sumber: [`../../55-governance-recovery-operations.md`](../../55-governance-recovery-operations.md#member-meninggaltidak-dapat-bertindak).

| State | Direpresentasikan di | Catatan |
|---|---|---|
| Sisi penerima warisan | beneficiary [`00-succession-claim`](../10-member/30-beneficiary/00-succession-claim.md) | konfirmasi `recovery_adjustment` |
| Adjudikasi jalur B | governance [`50-succession-adjudication`](../20-pool/00-governance-root/50-succession-adjudication.md) | review period + transparansi |

## Fee DLabs — gram-native (default) vs mode fiat (opsional)

```mermaid
flowchart LR
    A[Transaksi dibentuk] --> B["Fee masuk exact metal credit\n(role: asset_network_fee)"]
    B --> C[Holder sign sekali]
    C --> D["Issuer append block\n-> fee + transaksi commit atomic"]
    D --> E[Selesai — tidak ada billing cycle]
```

Sumber: [`../../40-network-and-issuer-fees.md`](../../40-network-and-issuer-fees.md#1-asset_credit--default).

```mermaid
flowchart LR
    A2["Transaksi committed\n(fee TIDAK ikut credit fine_mg)"] --> B2[DlabsFeeAccrual dibuat]
    B2 --> C2[FeeBillingCheckpoint]
    C2 --> D2[DlabsFeeInvoice terbit]
    D2 --> E2{Dibayar sebelum grace period?}
    E2 -->|ya| F2[FiatFeeSettlementReceipt]
    E2 -->|tidak| G2[Warning -> suspend mint/exchange baru]
```

Sumber (mode opsional `fiat_issuer_batch`):
[`../../40-network-and-issuer-fees.md`](../../40-network-and-issuer-fees.md#2-fiat_issuer_batch--opsional).

| State | Direpresentasikan di | Catatan |
|---|---|---|
| Gram-native (sisi issuer, tanpa billing) | issuer [`50-fee-billing-console`](../20-pool/10-issuer/50-fee-billing-console.md) §Default gram-native | tidak ada invoice/accrual |
| Gram-native (sisi DLabs, income) | dlabs [`10-fee-income`](../30-dlabs/20-billing/10-fee-income.md) | credit fine_mg per pool |
| Toggle tampilan fiat | shared [`10-unit-display-toggle`](10-unit-display-toggle.md) | murni display, `SpotPriceQuote` |
| Mode `fiat_issuer_batch` (sisi issuer bayar) | issuer [`50-fee-billing-console`](../20-pool/10-issuer/50-fee-billing-console.md) §Mode opsional | — |
| Mode `fiat_issuer_batch` (sisi DLabs tagih) | dlabs [`20-fiat-invoice`](../30-dlabs/20-billing/20-fiat-invoice.md) | invoice/receipt |
| Mode `fiat_direct` (opsional) | holder [`110-direct-fee-payment`](../10-member/00-holder/110-direct-fee-payment.md) | flow berbeda, bukan varian dari batch |

## Governance proposal

```mermaid
flowchart LR
    A[Proposal diajukan] --> B["Review period\n(countdown)"]
    B --> C["Approval quorum\n(progress tanda tangan)"]
    C --> D[Effective sequence ditetapkan]
    D --> E[Signed directory notice ke seluruh pool]
```

Sumber: [`../../55-governance-recovery-operations.md`](../../55-governance-recovery-operations.md#governance-pool).

| State | Direpresentasikan di | Catatan |
|---|---|---|
| Ajukan proposal | governance [`00-proposal-create`](../20-pool/00-governance-root/00-proposal-create.md) | — |
| Review→quorum→effective | governance [`10-proposal-review-quorum`](../20-pool/00-governance-root/10-proposal-review-quorum.md) | — |

## Root CA cert lifecycle (masa berlaku + auto-renewal)

```mermaid
stateDiagram-v2
    [*] --> active
    active --> renewal_window: mendekati not_after (trailing window)
    renewal_window --> active: threshold fee + invariant terpenuhi\n-> reissue otomatis
    renewal_window --> expired_isolated: not_after lewat tanpa reissue
    expired_isolated --> active: reissue manual diminta & disetujui
```

Sumber: [`../../20-trust-architecture.md`](../../20-trust-architecture.md#masa-berlaku-dan-auto-renewal-cert).
Catatan penting: `renewal_window --> expired_isolated` **bukan** transisi
bertahap dengan grace — begitu `not_after` lewat, pool lain menolak rantai cert
seketika (verifikasi kriptografis binary). `expired_isolated` cuma memutus
`SettlementCommit` lintas pool; operasi internal pool (transfer, mint,
membership) tidak masuk state machine ini sama sekali — tetap jalan di bawah
governance root pool.

| State | Direpresentasikan di | Catatan |
|---|---|---|
| `active` (viewer holder) | holder [`50-pool-detail-root-ca`](../10-member/00-holder/50-pool-detail-root-ca.md) | badge "Berlaku sampai" |
| `renewal_window` (monitoring) | dlabs [`00-renewal-dashboard`](../30-dlabs/30-renewal-signer/00-renewal-dashboard.md) | threshold lolos vs belum |
| `expired_isolated` + reissue manual | governance [`60-reissue-request`](../20-pool/00-governance-root/60-reissue-request.md); dlabs [`10-cert-lifecycle`](../30-dlabs/00-root-ca/10-cert-lifecycle.md) | tombol reissue manual + approve |
| Genesis (titik masuk sebelum `active`) | governance [`20-genesis-prep-submit`](../20-pool/00-governance-root/20-genesis-prep-submit.md); dlabs [`00-genesis-signing`](../30-dlabs/00-root-ca/00-genesis-signing.md) | one-time genesis fee fiat |

## Vault/custodian migration

```mermaid
flowchart LR
    A["Lot -> in_transfer\n(mint/redeem baru dibekukan)"] --> B[Custodian lama attest keluar]
    B --> C["Custodian baru terima + hitung\n(re-assay bila perlu)"]
    C --> D["Dual signature\nCustodyTransferCertificate"]
    D --> E[Auditor rekonsiliasi]
    E -->|cocok| F[Status kembali eligible]
    E -->|shortfall| G[Incident flow]
```

Sumber: [`../../25-physical-verification.md`](../../25-physical-verification.md#migrasi-custodianvault).

| State | Direpresentasikan di | Catatan |
|---|---|---|
| Attest keluar/masuk + dual-sign | custodian [`10-custody-transfer`](../20-pool/40-custodian/10-custody-transfer.md) | — |
| Rekonsiliasi + shortfall | auditor [`20-reconciliation`](../20-pool/60-auditor/20-reconciliation.md) | shortfall → incident |
```
