# DWallet — Overview, TrustNet, dan Scope

> Bagian dari klaster [`README.md`](README.md).

## DWallet itu apa

DWallet adalah ledger kepemilikan logam fisik dalam network pool yang:

- reserve-nya diidentifikasi sebagai lot fisik dan dialokasikan ke issuer;
- seluruh wallet terikat ke member yang dikenal komunitas;
- pengeluaran saldo diotorisasi signing key holder;
- transaksi diurutkan issuer lalu direplikasi lewat mesh P2P;
- fee DLabs default di-credit gram-native (`fine_mg`) atomic di block yang
  sama, bukan billing fiat terpisah — fiat cuma tampilan atau mode opsional
  (lihat [`40-network-and-issuer-fees.md`](40-network-and-issuer-fees.md));
- aset dapat diredeem sesuai prosedur pool/custodian.

## TrustNet sebagai dasar

Network pool bukan kumpulan alamat anonim. Ia adalah trust network:

```text
member dikenal -> member di-endorse -> issuer menerbitkan MembershipCert
-> wallet dibuat -> WalletBindingCert diterbitkan
-> seluruh pool dapat resolve account_id menjadi member
```

Kepercayaan tidak berasal dari nama pubkey, tetapi dari directory signed, jejak
introducer, issuer, reserve, dan transaksi yang dapat diaudit member pool.

## Yang DWallet bukan

- Bukan cryptocurrency permissionless/mining/validator anonim.
- Bukan wallet anonim atau pseudonim di dalam pool.
- Bukan token sintetis tanpa reserve.
- Bukan satu pool global — boleh ada banyak pool berdampingan, tetapi seluruhnya
  disahkan satu Root CA (DLabs) yang sama supaya bisa saling settlement, lihat
  [`20-trust-architecture.md`](20-trust-architecture.md#dlabs-sebagai-root-ca--pengesah-tunggal-pool).
- Bukan offline-spend; offline hanya queue intent.
- Bukan cross-asset marketplace gold↔silver/fiat dalam v1.
- Bukan fractional reserve, credit, lending, yield, atau leverage.

## Scope v1

**Masuk:**

- TrustDirectory per pool;
- pembuatan wallet dan binding ke member;
- gold/silver sebagai asset spec terpisah;
- transfer intra-pool;
- exchange same-spec antar-pool compatible;
- fee DLabs/issuer dalam fine mass (gram-native default), fee custodian/assayer
  fiat off-ledger;
- mode fiat fee opsional (quote, accrual, invoice, payment receipt DLabs) kalau
  pool memilihnya;
- physical/fiat redemption;
- reserve/liability checkpoint;
- recovery member/key/issuer.

**Keluar:**

- anonymous wallet;
- cross-asset trading;
- cross-custodian exchange tanpa handover fisik;
- smart contract umum;
- permissionless issuer;
- lending/yield/leverage.

## Peta komponen

```mermaid
flowchart TB
    Member[Member TrustNet]
    Directory[TrustDirectory]
    Wallet[WalletAccount + WalletBindingCert]
    Issuer[PoolLedger Issuer]
    Reserve[ReserveLot + ReserveAllocation]
    DlabsWallet[Wallet DLabs -- asset_network_fee]
    Settlement[SettlementStore]
    FiatBilling[DLabs Fiat Fee Billing -- mode opsional]

    Member --> Directory --> Wallet
    Wallet -->|signed intent| Issuer
    Reserve --> Issuer
    Issuer -->|fee gram-native atomic default| DlabsWallet
    Issuer <-->|cross-pool| Settlement
    Issuer -.->|fee fiat accrual/invoice bila mode opsional| FiatBilling
```

Jalur fee default (garis penuh) adalah credit `fine_mg` ke wallet DLabs di
block yang sama; jalur billing fiat (garis putus-putus) cuma muncul kalau pool
memilih mode `fiat_issuer_batch`/`fiat_direct`.

## Properti

| Properti | Jaminan desain |
|---|---|
| Pemilik wallet diketahui pool | Binding wallet→member wajib dan directory direplikasi. |
| Spend tak sah ditolak | Holder signature + member/binding status + issuer sequencing. |
| Reserve sama tidak double-mint | Global allocation registry + reconciliation. |
| Fee DLabs default gram-native | Credit `fine_mg` (`role: asset_network_fee`) atomic dalam block, tunduk konservasi logam biasa. |
| Fee fiat (mode opsional) terpisah dari saldo logam | `FeeBillingLedger` paralel; accrual/invoice/receipt tidak mengubah fine-mg balance. |
| Operasi tanpa issuer online | Tidak; hanya baca/queue yang tetap tersedia. |
| Pool baru diakui network | Genesis wajib disahkan Root CA (DLabs); tanpa itu pool terisolasi dari settlement. |
