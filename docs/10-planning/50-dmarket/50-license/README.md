# Vertikal Lisensi — Lisensi DLabsOS Offline-First — Index

> Sub-klaster dari [`../README.md`](../README.md). Ini vertikal DMarket yang
> **sudah sebagian besar terimplementasi** — beda dari
> [`../52-marketplace/`](../52-marketplace/README.md) yang masih murni desain.
>
> Status kode terkini (sumber kebenaran perilaku):
> [`../../../00-reference/60-licensing.md`](../../../00-reference/60-licensing.md).
> Urutan fase + exit criteria: [`../70-next-steps.md`](../70-next-steps.md).

## Apa yang dijual di vertikal ini

Lisensi DLabsOS core, plugin, dan widget. Penjualnya DLabs sendiri atau reseller
yang **memegang cert berantai ke root** — berbeda tegas dari marketplace yang
listing-nya self-signed. Di sinilah rantai trust
([`../10-trust-chain.md`](../10-trust-chain.md)) benar-benar mengikat: hak pakai
diterbitkan sebagai objek kriptografis dan menggerbangi runtime lewat
`ctx.license`.

Ujung transaksi: `IssuerEvent` + `LicenseBundle` → entitlement terikat
`node_pubkey` pembeli.

## Urutan baca

| # | File | Ringkasan |
|---|---|---|
| 1 | [`00-license-chain.md`](00-license-chain.md) | License Forest per-issuer, public commitment vs private payload, skema event, sequence/counter. |
| 2 | [`10-replication-and-verification.md`](10-replication-and-verification.md) | Validated `LicenseStore`, catch-up inventory, fork/authority/checkpoint/verifier. |
| 3 | [`20-reseller-delegation.md`](20-reseller-delegation.md) | `ResellerCert`, kuota struktural, top-up, `issue_counter`, deteksi fork, revoke-cascade. |
| 4 | [`30-license-lifecycle.md`](30-license-lifecycle.md) | Issue, subscription/renew, revoke, migrate (reinstall/transfer device). |
| 5 | [`40-package-delivery.md`](40-package-delivery.md) | Signed `PackageRelease`, release signer terpisah, artifact hash/mirror, batas supply chain. |
| 6 | [`50-runtime-enforcement.md`](50-runtime-enforcement.md) | `ctx.license`, gating plugin/widget/core, trial mode, batas clock-tamper. |

## Yang dipakai dari kernel commerce

Vertikal ini tidak mengulang fondasi bersama — semuanya di root klaster:
[`05-design-invariants.md`](../05-design-invariants.md),
[`10-trust-chain.md`](../10-trust-chain.md),
[`15-threat-model.md`](../15-threat-model.md),
[`32-market-catalog-and-discovery.md`](../32-market-catalog-and-discovery.md),
[`35-order-protocol.md`](../35-order-protocol.md),
[`45-key-protection.md`](../45-key-protection.md).
