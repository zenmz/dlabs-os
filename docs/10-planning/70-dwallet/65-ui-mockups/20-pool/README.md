# Tier Pool — Koperasi/Komunitas

> Bagian dari klaster mockup [`../README.md`](../README.md).

Tingkat menengah: **pool** yang menjalankan ledger, reserve fisik, dan
keanggotaan. Kebanyakan surface di tier ini adalah **console operator** (role
elevated), kecuali custodian & assayer yang berupa **portal off-ledger tanpa
wallet default**. Certificate/key tiap role dipisah (lihat
[`../../20-trust-architecture.md`](../../20-trust-architecture.md#role)).

| Role | Folder | Peran |
|---|---|---|
| Governance root | [`00-governance-root/`](00-governance-root/README.md) | Proposal/quorum, genesis prep, fork resolution, suspension, suksesi (M-of-N multisig). |
| Issuer | [`10-issuer/`](10-issuer/README.md) | Buka account/binding, sequence ledger, mint, finalize transfer/redemption, fee billing. |
| Allocation authority | [`20-allocation-authority/`](20-allocation-authority/README.md) | Alokasikan reserve lot ke issuer; cegah double-mint. |
| Membership operator | [`30-membership-operator/`](30-membership-operator/README.md) | Review endorsement + terbitkan `MembershipCert`. |
| Custodian | [`40-custodian/`](40-custodian/README.md) | Attestation lot, custody transfer, redemption fulfillment (portal off-ledger). |
| Assayer | [`50-assayer/`](50-assayer/README.md) | Attest mass/fineness (portal off-ledger). |
| Auditor/monitor | [`60-auditor/`](60-auditor/README.md) | Rekonsiliasi, NOC monitoring, audit fisik, disaster recovery. |
