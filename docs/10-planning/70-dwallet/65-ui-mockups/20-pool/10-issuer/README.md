# Issuer / Sequencer — Console Operator Pool

> Bagian dari klaster [`../../README.md`](../../README.md). **Status: eksplorasi
> konsep, bukan spec final.** Semua layar di folder ini dibayangkan sebagai
> **console operator elevated** (bukan window holder biasa), state machine
> lengkap dirujuk ke [`../../00-shared/00-flow-map.md`](../../00-shared/00-flow-map.md).

Issuer/sequencer adalah **operator pool** — bukan pemilik wallet. Ia yang
menerbitkan binding wallet baru, menjaga gerbang mint dual-signature,
mengurutkan (sequencing) block di `PoolLedger`, memfinalisasi transfer, dan
memvalidasi redemption. Kuncinya: issuer **tidak pernah bisa memindahkan saldo
member sepihak** — tiap perubahan saldo butuh signed intent holder; issuer cuma
memvalidasi, menyekuensi, dan menandatangani receipt. Kalau issuer offline,
transaksi baru cuma **queue**, tidak hilang dan tidak final tanpa dia.

| # | File | Isi |
|---|---|---|
| 1 | [`00-account-binding-open.md`](00-account-binding-open.md) | Buka account: verifikasi `MembershipCert` + pubkey master/spend/recovery + recovery policy, terbitkan `WalletBindingCert` + `account_open` (`pending_issuer`→`active_zero_balance`). |
| 2 | [`10-mint-authorization.md`](10-mint-authorization.md) | Pipeline deposit stepper, gerbang `MintAuthorization` dual-signature (allocation authority + issuer), coverage check 100%, auto-freeze kalau stale/kurang. |
| 3 | [`20-ledger-sequencer.md`](20-ledger-sequencer.md) | Viewer `PoolLedger`: block/sequence terbaru, append block, idempotensi `intent_id`, checkpoint cutoff. Issuer wajib online untuk finalisasi. |
| 4 | [`30-transfer-finalize.md`](30-transfer-finalize.md) | Sisi issuer alur transfer: validasi intent → `Committed` (sequence block) atau `Rejected` (alasan). |
| 5 | [`40-redemption-validate.md`](40-redemption-validate.md) | Sisi issuer redemption: validasi member+balance → `Locked` → `Approved` → burn liability setelah bukti fulfillment custodian. |
| 6 | [`50-fee-billing-console.md`](50-fee-billing-console.md) | Default gram-native (tanpa billing cycle, cuma log fee credit) + mode opsional `fiat_issuer_batch` (accrual, invoice, overdue→grace→suspend). |
| 7 | [`60-issuer-winddown.md`](60-issuer-winddown.md) | Beda outage sementara (queue, bukan insiden) vs berhenti permanen (unavailability window / `wind_down` → successor via recovery cert dipicu governance). |

## Peta rujukan bersama

- State machine lengkap: [`../../00-shared/00-flow-map.md`](../../00-shared/00-flow-map.md)
- Banner incident/suspension reusable: [`../../00-shared/20-incident-banner.md`](../../00-shared/20-incident-banner.md)
- Role tetangga yang menyuplai input console ini: allocation authority
  [`../20-allocation-authority/00-reserve-allocation.md`](../../20-pool/20-allocation-authority/00-reserve-allocation.md),
  custodian [`../40-custodian/00-lot-attestation.md`](../../20-pool/40-custodian/00-lot-attestation.md)
  + [`../40-custodian/30-redemption-fulfillment.md`](../../20-pool/40-custodian/30-redemption-fulfillment.md),
  auditor [`../60-auditor/00-reserve-monitoring.md`](../../20-pool/60-auditor/00-reserve-monitoring.md).
