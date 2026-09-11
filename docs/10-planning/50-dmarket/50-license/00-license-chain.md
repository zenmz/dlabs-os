# LicenseChain — Forest Hash-Chain Per-Issuer, Bukan Blockchain

> Bagian dari klaster [`README.md`](../README.md). Ini koreksi terbesar dari draft
> tunggal lama.

## Masalah pada desain satu chain global

Draft awal menyimpan:

```text
block:0, block:1, block:2, ...
```

dan menganggap tiap key hanya ditulis sekali oleh signer sah. Asumsi itu salah
begitu root/admin dan beberapa reseller boleh menerbitkan lisensi paralel:

1. reseller A dan reseller B sama-sama melihat head `block:41`;
2. keduanya offline satu sama lain lalu membuat `block:42` berbeda;
3. keduanya menulis scalar key **yang sama** `block:42`;
4. Automerge menyimpan konflik/LWW winner — satu blok valid dapat tak terlihat
   oleh materialized view;
5. tak ada konsensus untuk memilih canonical block global.

Menambahkan proof-of-work/leader election untuk menyelesaikan ini berlebihan.
Solusi yang cocok: **tiap issuer menulis chain-nya sendiri**.

## Model final: License Forest

```mermaid
graph LR
    subgraph Ops["issuer: operational-admin"]
      O1["seq 1"] --> O2["seq 2"] --> O3["seq 3"]
    end
    subgraph R1["issuer: reseller-A"]
      A1["seq 1"] --> A2["seq 2"]
    end
    subgraph R2["issuer: reseller-B"]
      B1["seq 1"] --> B2["seq 2"] --> B3["seq 3"]
    end
```

Setiap chain single-writer secara normal (satu issuer key), sehingga tidak perlu
global ordering. State entitlement lokal adalah fold deterministik atas private
payload yang dimiliki node + public event valid yang commit/replace payload
tersebut, dengan aturan lifecycle di
[`30-license-lifecycle.md`](30-license-lifecycle.md).

## Pemisahan public event vs private payload

Seluruh mesh perlu melihat sequence, issue counter, fork, dan target revoke —
tetapi **tidak perlu** mengetahui buyer node key atau produk yang dibeli. Satu
entitlement dipecah menjadi:

1. `LicensePayload` privat, dikirim hanya ke buyer/admin lewat LicenseBundle.
2. `IssuerEvent` publik, menyimpan salted commitment payload di License Forest.

### `LicensePayload` (privat)

```text
LicensePayload {
  schema_version: 1,
  network_id,
  payload_type: "issue" | "renew" | "migrate" | "revoke",
  commitment_salt: [u8; 32],
  license_id: uuid,
  product_id: string,
  kind: "lifetime" | "subscription",
  node_pubkey: hex | null,
  issued_at: timestamp,
  effective_expiry: timestamp | null,
  terms_hash: hex,
  replaces_commitment: hex | null,
  order_ref_hash: hex | null,
  reason_code: string | null,
}
license_commitment =
  sha256("DLABSOS-LICENSE-PAYLOAD-V1\0" || canonical(LicensePayload))
```

Salt random mencegah peer menebak payload dari kandidat node/product. Product
scope/kind/term diverifikasi saat payload privat dipresentasikan. Event
out-of-scope mungkin tetap direplikasi sebagai bytes sah-signed, tetapi **tidak
pernah menghasilkan entitlement valid**.

### `IssuerEvent` (publik)

```text
IssuerEvent {
  schema_version: 1,
  network_id: "dlabsos-production-v1",
  object_type: "license-event",

  event_id: uuid,
  issuer_pubkey: hex,
  issuer_cert_id: uuid,
  sequence: u64,                // semua event issuer, mulai 1
  prev_event_hash: hex | null,
  issue_counter: u64,           // cumulative issue; hanya naik pada action=issue

  action: "issue" | "renew" | "migrate" | "revoke",
  license_commitment: hex,       // hash salted private payload
  replaces_commitment: hex | null,
  issued_at: timestamp,

  authorization_refs: [hash],   // cert + topup/capability grants yang dipakai
}
event_hash = sha256(canonical(IssuerEvent))
signature = ed25519_sign(domain || event_hash, issuer_secret)
```

`event_id` untuk idempotensi request/API; `event_hash` untuk integritas dan
alamat penyimpanan. Signature berada di envelope dan mengikat
`license_commitment`, sehingga private payload tidak dapat diganti.

## Aturan sequence dan counter

- Event pertama: `sequence=1`, `prev_event_hash=null`.
- Event berikut: `sequence=prev.sequence+1` dan `prev_event_hash=hash(prev)`.
- `action=issue`: `issue_counter=prev.issue_counter+1`.
- Action lain: `issue_counter=prev.issue_counter`.
- `issue_counter` DILARANG turun, lompat, atau naik pada action selain `issue`.
- `issue_counter <= effective_quota` yang dibuktikan oleh `authorization_refs`.

Dengan begitu validasi kuota tidak perlu menghitung seluruh histori issue setiap
kali, tetapi verifier tetap dapat rebuild dari genesis untuk audit.

## Lanjutan

Penyimpanan tervalidasi, replication, fork handling, authority forest, checkpoint,
dan algoritme verifikasi dipisah ke
[`10-replication-and-verification.md`](10-replication-and-verification.md).
