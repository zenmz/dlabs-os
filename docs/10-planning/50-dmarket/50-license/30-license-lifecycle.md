# Lifecycle Lisensi — Issue, Renew, Revoke, dan Migrasi Device

> Bagian dari klaster [`README.md`](../README.md).

## State materialized

```mermaid
stateDiagram-v2
    [*] --> Absent
    Absent --> Active: issue
    Active --> Active: renew
    Active --> Active: migrate
    Active --> Revoked: revoke / cascade
    Active --> Expired: local time > expiry
    Expired --> Active: renew
    Revoked --> Revoked: terminal v1
```

`Revoked` terminal di v1. Pemulihan salah revoke dilakukan dengan **license_id
baru** dan reason `replacement`, bukan `unrevoke` yang memperumit ordering.

## Issue

Private `LicensePayload`:

```text
payload_type: issue
license_id: new UUID
product_id
kind
node_pubkey: buyer current iroh identity
issued_at
effective_expiry: null (lifetime) | timestamp (subscription)
replaces_commitment: null
```

Public `IssuerEvent` hanya memuat `action:issue`, hash salted payload di atas,
sequence/counter, parent issuer, dan authorization refs.

Valid bila:

- belum ada `license_id` yang sama;
- product/kind/term dalam scope issuer;
- buyer node pubkey format valid;
- quota tersedia (jika reseller);
- event chain kontinu/tidak fork.

## Renew subscription

```text
payload_type: renew
license_id: existing
node_pubkey: same active binding
replaces_commitment: current effective license commitment
effective_expiry: max(current_expiry, issued_at) + purchased_term
```

Aturan:

- lifetime DILARANG di-renew;
- renew tidak mengonsumsi kuota baru;
- issuer renew harus pemegang cert yang masih punya scope produk tersebut;
- reseller berbeda boleh renew lisensi reseller lain **hanya** bila katalog
  product policy `cross_reseller_renewal=true` (default false);
- future horizon default maksimal 400 hari dari waktu renew;
- renew setelah expired diperbolehkan; gap tetap tercatat.

## Revoke individual

```text
payload_type: revoke
license_id
replaces_commitment: current effective license commitment
reason_code: "refund" | "fraud" | "duplicate" | "buyer-request"
           | "security" | "replacement"
node_pubkey: null
```

Issuer asal boleh revoke lisensi yang ia terbitkan. Operational admin dengan
capability `license.revoke.any` boleh revoke semua. Revoke tidak mengembalikan
kuota reseller.

## Migrasi reinstall / ganti device

Device binding memakai node identity P2P, sehingga reinstall membuat pubkey baru.
Flow:

1. Buyer di device baru membuat `MigrationRequest` berisi:
   - `license_id`;
   - `old_node_pubkey`;
   - `new_node_pubkey`;
   - nonce + timestamp;
   - bukti kontrol new key (signature new node);
   - signature old node bila device lama masih tersedia (opsional tapi mempercepat);
   - `order_ref`/informasi manual untuk operator.
2. Request dikirim ke issuer/admin lewat direct P2P + relay.
3. Operator verifikasi manual identitas/transaksi.
4. Issuer membuat private payload + public event `action:"migrate"`:

```text
license_id: existing
node_pubkey: new_node_pubkey
replaces_commitment: current effective license commitment
reason_code: "reinstall" | "device-replacement" | "key-loss"
```

5. Materialized state langsung menganggap binding lama superseded setelah event
   migrate valid diterima.

Migrate tidak mengonsumsi kuota baru karena entitlement ekonominya sama.

### Anti-abuse migrasi

- default cooldown 24 jam antar-migrasi license yang sama;
- lebih dari 3 migrasi/90 hari membutuhkan admin, bukan reseller;
- reseller hanya boleh migrate lisensi yang ia terbitkan;
- admin dapat migrate semua setelah verifikasi manual;
- device lama yang online menerima warning/revocation state lewat gossip.

## Delivery vs ledger publication

Issuer melakukan dua hal:

1. publish event ke License Forest;
2. kirim **LicenseBundle** ke buyer langsung/relay:

```text
LicenseBundle {
  event_envelope,
  private_license_payload,
  issuer_cert_chain,
  authorization_objects,
  relevant_governance_events,
  optional_checkpoint,
}
```

Buyer dapat aktif segera dari bundle yang lengkap tanpa menunggu seluruh global
forest selesai sync. Bundle tetap diverifikasi identik; ia bukan jalur trust lain.

## Backup dan recovery private LicensePayload

Karena public ledger hanya menyimpan salted commitment, private payload tidak
dapat direkonstruksi dari mesh. Setelah import sukses, DMarket WAJIB:

- menyimpan LicenseBundle terenkripsi di local license vault;
- menawarkan export `*.dlabs-license-backup` encrypted dengan recovery
  passphrase;
- menampilkan recovery code/order id yang bisa dicetak/disimpan terpisah;
- mengingatkan sampai minimal satu test-restore berhasil.

Issuer juga menyimpan encrypted approval journal + LicenseBundle yang diterbitkan.
Kalau buyer kehilangan device **dan** backup, migration masih mungkin lewat
verifikasi pembayaran/manual record issuer; admin dapat issue replacement
license id baru. Lisensi lama tetap terikat ke node yang hilang dan boleh
di-revoke bila commitment berhasil ditemukan dari journal.

## Idempotensi dan partial failure

Setiap operasi mutating (issue/renew/migrate/revoke) membawa **`request_id`
idempoten** yang dipetakan issuer journal → satu event:

- `issue`/`renew`/`revoke` dari order: `request_id = approval_id`.
- `migrate`: `request_id = hash(MigrationRequest)` (nonce+timestamp+license_id),
  bukan approval_id order — migrate bisa dipicu tanpa alur order.
- Journal menyimpan `request_id → (event_hash, sequence)` **sebelum** publish.

Aturan:

- Jika event sudah ditandatangani/publish tetapi delivery gagal, resend bundle
  yang sama; DILARANG membuat event kedua.
- Jika delivery sukses tetapi gossip publish belum terkonfirmasi, buyer tetap
  bisa verify bundle; issuer terus retry publish key content-addressed yang sama.
- Crash sebelum signature: operasi boleh diulang dengan `request_id` sama.
- Crash sesudah signature: journal WAJIB menemukan event existing berdasarkan
  `request_id`, bukan menambah sequence baru (mencegah double issue/renew/migrate
  yang membakar sequence/kuota dua kali).

## Effective entitlement fold

Untuk satu `license_id`, verifier:

1. ambil valid `issue`;
2. ikuti `replaces_commitment` secara linear;
3. bila ada dua successor berbeda:
   - governance cascade atau operational-admin `revoke` menang atas successor lain;
   - selain itu tandai `license-level-fork`, quarantine keduanya, lalu admin
     menerbitkan replacement license id setelah audit;
4. terapkan renew/migrate/revoke yang tersisa;
5. terapkan cascade revoke dari governance;
6. cek product/node/expiry terhadap runtime context.
