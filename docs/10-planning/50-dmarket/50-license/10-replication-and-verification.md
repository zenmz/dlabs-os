# Replication, Fork, Authority Forest, dan Verifikasi Lisensi

> Bagian dari klaster [`README.md`](../README.md). Skema payload/event dan aturan
> sequence dasarnya ada di [`00-license-chain.md`](00-license-chain.md).

## Dedicated `LicenseStore` — bukan raw DocStore

Topic well-known:

```text
sha256("dlabsos-license-forest-v1:" || network_id)
```

Local append-only store (file/index atau SQLite; diputuskan saat prototype
berdasarkan benchmark, wire contract tetap sama):

```text
event:{event_hash}                       = {public_event, signature}
tip:{issuer_pubkey}:{event_hash}         = sequence
cert:{cert_hash}                         = signed cert envelope
authority:{event_hash}                   = signed authority event
checkpoint:{checkpoint_hash}             = signed checkpoint
```

**Kenapa bukan `ctx.p2p.doc()`:** implementasi generic doc sekarang melakukan
`persist_doc_put/delete` dan merge snapshot sebelum domain verifier dapat
menolak data. Tombstone juga legal di API generic. Untuk ledger append-only,
itu berarti peer asing dapat menghapus visibility event valid atau membuat
storage pollution permanen.

`LicenseStore` punya protocol handler khusus:

- **tidak ada delete wire operation**;
- size/schema/network/hash/signature/cert dicek sebelum persist;
- unknown-parent/ref masuk bounded quarantine terpisah, bukan authoritative index;
- duplicate hash idempoten;
- per-peer rate/storage cap + invalid-score;
- gossip live reuse iroh topic;
- catch-up ALPN bertukar inventory `(hash, parent, sequence)` lalu meminta object
  yang belum ada — bukan merge snapshot Automerge;
- object valid diteruskan/diiklankan; invalid tidak masuk catch-up inventory.

Tidak ada `head:{issuer}` mutable yang menentukan kebenaran. Head dihitung dari
graph event valid. Kalau ada dua head akibat fork, keduanya tetap terlihat.

## Kenapa content-addressed aman

- Dua writer tidak pernah perlu menulis key yang sama kecuali bytes sama.
- Event tak pernah di-update; koreksi/revoke = event baru.
- Tidak ada LWW/tombstone.
- Kalau ada collision SHA-256, asumsi kriptografis sistem memang sudah runtuh.

## Fork detection dan policy

Fork terjadi bila:

```text
same issuer_pubkey + same sequence + different event_hash
```

atau dua child berbeda menunjuk `prev_event_hash` yang sama.

Policy:

1. tandai issuer `forked`;
2. semua event pada kedua cabang mulai fork point menjadi **quarantined** untuk
   entitlement baru;
3. entitlement yang berasal dari prefix sebelum fork tetap valid;
4. admin/root melakukan revoke cert + audit;
5. v1 tidak mencoba memilih cabang otomatis berdasarkan timestamp, panjang,
   gossip arrival, atau LWW — semua itu mudah dimanipulasi.

Node yang baru melihat satu cabang belum dapat tahu ada fork; ini batas
eventual-consistency yang tak bisa dihapus tanpa sequencer pusat. Kuota membatasi
blast-radius, dan fork menjadi bukti kriptografis ketika cabang bertemu.

## Authority event (governance juga forest, bukan chain global)

Operasi cert/top-up/cascade/root-rotation bukan `IssuerEvent`. Ia memakai
`AuthorityEvent` domain terpisah dan **tetap per-authority chain**. Root council
adalah satu logical authority (event threshold-signed); tiap operational signer
adalah authority lain. Tidak ada `governance_sequence` global yang dapat
direbutkan dua writer.

```text
AuthorityEvent {
  action: "cert-issue" | "cert-revoke" | "quota-topup"
        | "quota-adjustment" | "cascade-revoke" | "root-rotate",
  authority_id,                  // root-policy epoch atau signer cert id
  authority_pubkey | null,       // null untuk logical root council
  authority_sequence,
  prev_authority_hash,
  payload,
  root_epoch,
}
```

Untuk operasi root, envelope membawa threshold root signatures. Untuk operasi
yang didelegasikan ke operational signer, envelope membawa signature signer +
cert capability. Semua authority event content-addressed dan fork-intolerant
per `authority_id`.

### Genesis dan sequence authority (paralel dengan IssuerEvent)

Agar deteksi fork governance bekerja, chain per-authority butuh titik awal yang
sama tegasnya dengan issuer chain:

- `authority_id` = `signer_cert_id` untuk operational/reseller-topup signer, atau
  `root:epoch{N}` untuk logical root council pada RootPolicy epoch `N`.
- Event pertama tiap `authority_id`: `authority_sequence=1`,
  `prev_authority_hash=null`. Event berikut: `authority_sequence=prev+1`,
  `prev_authority_hash=hash(prev)`.
- **Anchor genesis root council**: event pertama `root:epoch{N}` sah hanya bila
  `root_epoch` cocok RootPolicy epoch aktif dan ditandatangani threshold epoch
  itu. `root-rotate` adalah event terminal chain epoch lama yang menunjuk hash
  policy lama (§[`10`](../10-trust-chain.md)) sekaligus membuka genesis
  `root:epoch{N+1}`; verifier menolak dua epoch aktif tanpa `root-rotate` yang
  menghubungkannya.
- **Anchor genesis signer authority**: event pertama `signer_cert_id` sah hanya
  setelah `cert-issue` cert tersebut terverifikasi; authority event dari cert
  yang belum/pernah tak terlihat masuk quarantine sampai cert-nya tiba.
- **Fork governance**: `same authority_id + same authority_sequence + different
  hash`, atau dua child menunjuk `prev_authority_hash` sama, = **governance fork
  evidence**. Sama seperti issuer fork, v1 **tidak** memilih cabang otomatis;
  cabang di-quarantine dan diselesaikan root council. Ini menutup jalur "dua
  mesin memakai operational/reseller signer key yang sama untuk menerbitkan
  cert/top-up paralel".

`cert-revoke` wajib membawa `last_valid_issuer_sequence` (dan optional
`last_valid_issue_counter`) yang diamati authority saat revoke. Setelah event
revoke diketahui, event cert tersebut dengan sequence di atas cutoff ditolak
meski attacker memalsukan `issued_at` lama. Cabang fork yang berada sebelum/
sejajar cutoff ditangani `cascade-revoke` bila perlu.

## Authorization refs dan top-up

Issue reseller tidak cukup berkata "quota saya 100"; ia menunjuk hash:

```text
authorization_refs = [
  hash(ResellerCert quota=50),
  hash(QuotaTopup +25),
  hash(QuotaTopup +25),
]
```

Verifier:

1. memastikan semua ref ada dan valid;
2. memastikan semuanya untuk `issuer_cert_id` yang sama;
3. menghitung effective quota = base + unique top-ups;
4. memastikan `issue_counter <= effective quota`.

Event boleh diterima out-of-order tetapi **quarantined** sampai seluruh parent,
cert, dan authorization ref tersedia.

## Checkpoint dan anti-rollback

Setiap node menyimpan lokal:

- highest verified `(issuer, sequence, event_hash)`;
- highest verified `(authority_id, sequence, event_hash)`;
- waktu event signed terbaru yang pernah dilihat;
- daftar fork evidence.

Checkpoint berkala hanya optimasi bootstrap/audit, bukan consensus root:

```text
LicenseCheckpoint {
  generated_at,
  authority_heads: [{authority_id, sequence, hash}],
  issuer_heads: [{issuer, sequence, hash}],
  merkle_root_of_events,
  signer_cert_id,
  signature,
}
```

Rollback ke snapshot lama memicu alarm bila head lokal turun. Checkpoint tidak
boleh menghapus kebutuhan memverifikasi chain dari checkpoint terpercaya ke head.

## Verifikasi event publik masuk

1. Parse strict + canonical re-encode.
2. Cek network/schema/object/domain.
3. Recompute `event_hash`, verify signature.
4. Verify issuer cert chain dan capability action/time yang dapat dicek publik.
5. Resolve parent; cek sequence/prev/counter continuity.
6. Detect fork.
7. Resolve authorization refs dan quota.
8. Persist public event sebagai valid/quarantined/invalid.

## Verifikasi private payload / LicenseBundle

1. Recompute salted `license_commitment`; wajib sama dengan public event.
2. Cek product/kind/term terhadap issuer cert + ProductDefinition.
3. Cek `license_id`, node binding, expiry, dan `replaces_commitment`.
4. Jalankan state machine lifecycle lokal.
5. Emit status ke kernel/UI; hanya pasangan public-event + private-payload valid
   yang menghasilkan entitlement. Public revoke/cascade yang menarget commitment
   lokal tetap dapat menonaktifkan lisensi tanpa private payload revoke baru.
