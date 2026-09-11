# Custodian — Mockup Portal Custody Fisik

> Bagian dari klaster [`../../README.md`](../../README.md). **Status: eksplorasi
> konsep, bukan spec final.** Rujukan:
> [`../../../25-physical-verification.md`](../../../25-physical-verification.md).

Custodian adalah **pemegang logam fisik dan dokumen kanonis** — brankas, bar,
foto, assay report. Ia meng-attest lot masuk, memindahkan custody antar vault,
merespons audit fisik, dan menyerahkan logam saat redemption. Yang khas: custodian
**tidak punya wallet default** — sign attestation tidak menciptakan `fine_mg`,
dan fee jasanya fiat/off-ledger. Karena itu interface-nya **portal off-ledger**,
bukan window holder/console operator yang berpusat pada saldo. Ledger cuma
menyimpan **hash** dokumen; custodian pemegang file aslinya, dan kemampuan
memproduksi file yang cocok saat audit **tidak opsional** — gagal produksi =
lot quarantine + incident. Kriptografi tidak membuktikan keberadaan logam;
custodian + assayer + auditor yang menjembatani gap itu.

| File | Isi |
|---|---|
| [`00-lot-attestation.md`](00-lot-attestation.md) | Attest lot masuk: gross mass/fineness/fine_mg, assay method, serial + foto + hash assay report, sign custodian. |
| [`10-custody-transfer.md`](10-custody-transfer.md) | Migrasi custody antar vault: lot `in_transfer` (mint/redeem beku), attest keluar + attest masuk/re-assay, dual-sign `CustodyTransferCertificate`. |
| [`20-inventory-audit-response.md`](20-inventory-audit-response.md) | Inventory vault + merespons audit fisik ad-hoc auditor: produksi bukti fisik saat diminta; gagal → quarantine/incident. |
| [`30-redemption-fulfillment.md`](30-redemption-fulfillment.md) | Handover fisik / fabrikasi bar, `FulfillmentReceipt`; klaim pecahan fungible → bar diskrit. |
