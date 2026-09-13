# LicenseChain — rantai, replikasi, delegasi reseller, dan lifecycle


## Forest hash-chain per issuer, bukan blockchain


### Kenapa bukan satu chain global

Satu urutan blok global:

```text
block:0, block:1, block:2, ...
```

mengandaikan tiap key hanya ditulis sekali oleh signer sah. Asumsi itu runtuh
begitu root/admin dan beberapa reseller boleh menerbitkan lisensi paralel:

1. reseller A dan reseller B sama-sama melihat head `block:41`;
2. keduanya offline satu sama lain lalu membuat `block:42` berbeda;
3. keduanya menulis scalar key **yang sama** `block:42`;
4. Automerge menyimpan konflik/LWW winner — satu blok valid dapat tak terlihat
   oleh materialized view;
5. tak ada konsensus untuk memilih canonical block global.

Menambahkan proof-of-work/leader election untuk menyelesaikan ini berlebihan.
Solusi yang cocok: **tiap issuer menulis chain-nya sendiri**.

### License forest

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
bagian "Lifecycle lisensi" di bawah.

### Pemisahan public event vs private payload

Seluruh mesh perlu melihat sequence, issue counter, fork, dan target revoke —
tetapi **tidak perlu** mengetahui buyer node key atau produk yang dibeli. Satu
entitlement dipecah menjadi:

1. `LicensePayload` privat, dikirim hanya ke buyer/admin lewat LicenseBundle.
2. `IssuerEvent` publik, menyimpan salted commitment payload di License Forest.

#### `LicensePayload` (privat)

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

#### `IssuerEvent` (publik)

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

### Aturan sequence dan counter

- Event pertama: `sequence=1`, `prev_event_hash=null`.
- Event berikut: `sequence=prev.sequence+1` dan `prev_event_hash=hash(prev)`.
- `action=issue`: `issue_counter=prev.issue_counter+1`.
- Action lain: `issue_counter=prev.issue_counter`.
- `issue_counter` DILARANG turun, lompat, atau naik pada action selain `issue`.
- `issue_counter <= effective_quota` yang dibuktikan oleh `authorization_refs`.

Dengan begitu validasi kuota tidak perlu menghitung seluruh histori issue setiap
kali, tetapi verifier tetap dapat rebuild dari genesis untuk audit.

### Lanjutan

Penyimpanan tervalidasi, replication, fork handling, authority forest, checkpoint,
dan algoritme verifikasi dipisah ke
bagian "Replikasi, fork, authority forest, dan verifikasi".

## Replikasi, fork, authority forest, dan verifikasi


### Dedicated `LicenseStore` — bukan raw DocStore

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

### Kenapa content-addressed aman

- Dua writer tidak pernah perlu menulis key yang sama kecuali bytes sama.
- Event tak pernah di-update; koreksi/revoke = event baru.
- Tidak ada LWW/tombstone.
- Kalau ada collision SHA-256, asumsi kriptografis sistem memang sudah runtuh.

### Fork detection dan policy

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

### Authority event (governance juga forest, bukan chain global)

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

#### Genesis dan sequence authority (paralel dengan IssuerEvent)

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
  policy lama ([`10-trust-chain.md`](10-trust-chain.md)) sekaligus membuka genesis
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

### Authorization refs dan top-up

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

### Checkpoint dan anti-rollback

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

### Verifikasi event publik masuk

1. Parse strict + canonical re-encode.
2. Cek network/schema/object/domain.
3. Recompute `event_hash`, verify signature.
4. Verify issuer cert chain dan capability action/time yang dapat dicek publik.
5. Resolve parent; cek sequence/prev/counter continuity.
6. Detect fork.
7. Resolve authorization refs dan quota.
8. Persist public event sebagai valid/quarantined/invalid.

### Verifikasi private payload / LicenseBundle

1. Recompute salted `license_commitment`; wajib sama dengan public event.
2. Cek product/kind/term terhadap issuer cert + ProductDefinition.
3. Cek `license_id`, node binding, expiry, dan `replaces_commitment`.
4. Jalankan state machine lifecycle lokal.
5. Emit status ke kernel/UI; hanya pasangan public-event + private-payload valid
   yang menghasilkan entitlement. Public revoke/cascade yang menarget commitment
   lokal tetap dapat menonaktifkan lisensi tanpa private payload revoke baru.

## Delegasi reseller — scope, kuota, top-up, revoke-cascade


### `ResellerCert`

```text
ResellerCert {
  schema_version,
  network_id,
  cert_id,
  reseller_pubkey,
  display_name_hash | null,
  product_scope: ["dlabsos-core", "plugin:*", "widget:{slug}", ...],
  allowed_kinds: ["lifetime", "subscription"],
  max_subscription_days: u32 | null,
  base_quota: u64,
  reseller_agreement_hash: hex,
  not_before,
  not_after,
  root_epoch,
  root_signatures: [Signature; threshold],
}
```

`display_name_hash` opsional hanya pengikat ke profile lokal/katalog; nama nyata
tidak wajib disiarkan di ledger.

### Makna kuota

Kuota = jumlah **entitlement baru** yang boleh diterbitkan cert tersebut:

- `issue` mengonsumsi 1;
- `renew` entitlement subscription yang sama tidak mengonsumsi kuota baru;
- `migrate` device tidak mengonsumsi kuota baru;
- `revoke` tidak mengembalikan kuota (mencegah cycling issue→revoke→issue);
- lisensi gagal bayar yang belum pernah di-issue tidak mengonsumsi kuota.

Kuota melekat ke `cert_id`, bukan pubkey. Reseller dengan cert lama expired lalu
cert baru mulai counter baru; audit tetap bisa memisahkan dua periode delegasi.

### Top-up

```text
QuotaTopup {
  topup_id,
  reseller_cert_id,
  additional_quota,
  issued_at,
  reason_code: "prepaid-credit" | "correction" | "promotion",
  authority_id,
  authority_sequence,
  prev_authority_hash,
}
```

- Reseller tidak dapat top-up sendiri.
- Default v1: root council atau operational signer ber-capability
  `reseller.topup`.
- Top-up immutable dan idempoten berdasarkan `topup_id` + hash.
- Membatalkan top-up yang salah butuh governance event `quota-adjustment`
  negatif **hanya bila belum terpakai**; kalau sudah terpakai, gunakan revoke
  lisensi/cert, jangan membuat counter retroaktif invalid secara diam-diam.

### Enforcement struktural

Event `issue` membawa `issue_counter` dan `authorization_refs`.

```text
effective_quota = ResellerCert.base_quota
                + sum(unique valid topups referenced)
```

Syarat:

```text
issue_counter == previous_issue_counter + 1
issue_counter <= effective_quota
```

UI tak dapat bypass aturan ini karena verifier Rust menjalankannya sebelum event
dianggap valid.

### Scope produk dan masa subscription

Verifier mencocokkan:

1. `product_id` event terhadap pola `product_scope`;
2. `kind` terhadap `allowed_kinds`;
3. untuk subscription, `effective_expiry - issued_at <= max_subscription_days`;
4. event diterbitkan dalam validity window cert.

Reseller tidak boleh "mengakali" term dengan renew langsung setelah issue untuk
melewati `max_subscription_days`: setiap renew juga dibatasi maksimal per-term
dan total future horizon default 400 hari dari waktu renew.

### Deteksi key dipakai paralel

`sequence` berlaku untuk semua event; `issue_counter` khusus konsumsi kuota.
Kalau dua mesin memakai key yang sama tanpa sinkron:

```text
machine A: sequence=18, issue_counter=11, license=X
machine B: sequence=18, issue_counter=11, license=Y
```

dua event tersimpan dengan hash berbeda → fork evidence. Sistem tidak memilih
siapa yang "lebih dulu"; issuer disuspensi sampai incident direspons.

**Operational rule:** satu issuer private key hanya boleh aktif di satu device.
Device replacement menggunakan rotasi cert/key, bukan menyalin key ke dua mesin.

### Revoke reseller — keputusan final

Default **NON-CASCADE**: revoke `ResellerCert` menghentikan event baru, tetapi
lisensi end-user yang terbit valid sebelum cutoff tetap aktif. Buyer tidak
dirugikan hanya karena reseller kemudian bermasalah.

Root/admin dapat menerbitkan:

```text
CascadeRevoke {
  reseller_cert_id,
  mode: "none" | "from_issue_counter" | "all",
  from_issue_counter: u64 | null,
  product_scope: [string] | null,
  effective_at,
  reason_code,
}
```

Semantik:

- `none`: hanya cert issuer dicabut; descendants tetap valid.
- `from_issue_counter:N`: revoke issue dengan counter `>=N`, cocok untuk fork/
  compromise yang diketahui mulai titik tertentu.
- `all`: semua descendants cert itu dicabut; hanya untuk fraud masal/key
  compromise sejak awal.
- `product_scope` opsional mempersempit cascade ke produk terdampak.

Cascade wajib ditandatangani root threshold atau operational signer yang cert-nya
eksplisit punya `reseller.revoke.cascade`. Default operational cert **tidak**
punya capability cascade `all`; operasi ini root-council only.

### Monitoring yang wajib

- pemakaian kuota 70/90/100%;
- gap sequence atau head stale;
- fork evidence;
- issue velocity di atas baseline;
- issue di luar jam/negara hanya sebagai warning (bukan invariant);
- cert mendekati expiry;
- top-up besar/berulang.

## Lifecycle lisensi — issue, renew, revoke, migrasi device


### State materialized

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

### Issue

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

### Renew subscription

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

### Revoke individual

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

### Migrasi reinstall / ganti device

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

#### Anti-abuse migrasi

- default cooldown 24 jam antar-migrasi license yang sama;
- lebih dari 3 migrasi/90 hari membutuhkan admin, bukan reseller;
- reseller hanya boleh migrate lisensi yang ia terbitkan;
- admin dapat migrate semua setelah verifikasi manual;
- device lama yang online menerima warning/revocation state lewat gossip.

### Delivery vs ledger publication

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

### Backup dan recovery private LicensePayload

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

### Idempotensi dan partial failure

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

### Effective entitlement fold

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
