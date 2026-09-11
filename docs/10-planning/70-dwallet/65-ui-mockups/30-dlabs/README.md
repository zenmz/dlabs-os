# Tier DLabs — Network Operator

> Bagian dari klaster mockup [`../README.md`](../README.md).

Tingkat paling atas: **DLabs** sebagai operator network — pengesah tunggal dan
pihak yang dipercaya lintas-pool. Semua role di sini berupa **console operator**
dengan key terpisah; Root CA idealnya cold multisig, sementara settlement,
billing, dan renewal signer adalah operational service yang disertifikasi Root
CA (lihat
[`../../20-trust-architecture.md`](../../20-trust-architecture.md#dua-peran-dlabs-verifier-pasif-vs-settlement-operator-aktif)).

| Role | Folder | Peran |
|---|---|---|
| Root CA | [`00-root-ca/`](00-root-ca/README.md) | Mengesahkan genesis pool + kelola lifecycle/reissue cert (signing ceremony M-of-N, cold). |
| Settlement operator | [`10-settlement-operator/`](10-settlement-operator/README.md) | Memfinalisasi `SettlementCommit` exchange lintas-pool. |
| Billing | [`20-billing/`](20-billing/README.md) | Fee policy, income gram-native, invoice fiat (mode opsional), topup provider. |
| Renewal signer | [`30-renewal-signer/`](30-renewal-signer/README.md) | Cek threshold cost-recovery + auto-reissue cert Root CA. |
