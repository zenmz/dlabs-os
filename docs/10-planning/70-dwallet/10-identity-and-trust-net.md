# Identity dan TrustNet — Setiap Wallet Dikenal di Dalam NetworkPool

> Bagian dari klaster [`README.md`](README.md).

## Keputusan utama

DWallet tidak memakai wallet anonim atau pseudonim di dalam pool. Setiap
`account_id` wajib terikat ke satu `member_id`, dan seluruh anggota aktif dalam
network pool dapat menjawab:

- wallet ini milik siapa;
- siapa yang mengenalkan/menjamin member tersebut;
- status member dan wallet-nya;
- issuer/pool mana yang menerbitkan binding;
- device/spend key mana yang sedang aktif.

Alamat wallet tanpa binding aktif **tidak dapat menerima atau mengirim aset** di
pool.

## Tiga identity yang tetap dipisahkan

1. **Member identity** — identitas manusia/organisasi yang dikenal komunitas.
2. **Wallet identity** — account dan signing key untuk kepemilikan/transaksi.
3. **Transport identity** — endpoint iroh untuk dial, relay, dan sinkronisasi.

Pemisahan ini menjaga keamanan: ganti perangkat atau endpoint P2P tidak
mengganti pemilik wallet, dan satu member dapat memiliki beberapa wallet yang
semuanya tetap terlihat milik member yang sama.

**Aktor infrastruktur ber-bond — kelas identity terpisah (2026-07-29).**
Ketiga identity di atas semuanya wallet-facing (holder/member biasa).
`IssuerQuorumCert.quorum_members`/`FinalityMonitorQuorumCert.quorum_members`
([`30-asset-chain-schema.md`](30-asset-chain-schema.md#issuer-quorum-dan-leader-lease))
memperkenalkan aktor beda kelas: signer infrastruktur (issuer-leader,
finality-monitor) yang keynya wajib disjoint dari key wallet holder
manapun (invariant #7,
[`05-design-invariants.md`](05-design-invariants.md#7-key-separation)), dan
yang boleh mengunci `QuorumBond` (reserve lot fisik, bukan saldo wallet)
sebagai jaminan ekonomi. Mereka **tidak selalu** member biasa pool yang
sama — cukup `organization_ref` yang tercatat di cert quorum-nya, tidak
diwajibkan punya `WalletBindingCert`. Transparansi anti-kolusi yang sudah
diklaim di tempat lain (member bisa lihat siapa guardian, siapa penandatangan
`SlashDistribution`) mensyaratkan member juga bisa mengidentifikasi siapa
anggota quorum ber-bond ini — resolusinya lewat `IssuerQuorumCert`/
`FinalityMonitorQuorumCert` yang sudah direplikasi ke pool
(§Issuer quorum dan leader lease di `30-asset-chain-schema.md`), **bukan**
lewat `TrustDirectory` wallet biasa di bawah — dua directory berbeda untuk
dua kelas identity berbeda.

## `MemberRecord`

```text
MemberRecord {
  member_id,
  pool_id,
  display_name,
  member_identity_pubkey,
  profile_photo_hash?,
  contact_endpoint_ids[],
  introduced_by_member_ids[],
  joined_at,
  status: pending | active | suspended | exited,
  profile_version,
  member_signature,
  issuer_signature
}
```

`member_id` adalah identifier komunitas stabil, bukan hash wallet. Perubahan
nama/foto/contact membuat version baru; histori lama tidak ditimpa.

`member_identity_key` dipakai untuk menandatangani profile update dan wallet
registration. Key ini berbeda dari wallet spend key maupun iroh transport key.

## `MembershipCert`

Default pembentukan trust:

- calon member dikenalkan minimal **2 member aktif**;
- introducer menandatangani `MemberEndorsement`;
- issuer/community operator memeriksa bahwa orangnya memang dikenal;
- issuer menerbitkan `MembershipCert`;
- seluruh pool menerima event directory dan dapat melihat siapa introducernya.

```text
MembershipCert {
  member_id,
  pool_id,
  member_identity_pubkey,
  member_profile_hash,
  endorsement_refs[],
  valid_from,
  status,
  issuer_id,
  issuer_signature
}
```

Pool bootstrap memakai founder set yang ditetapkan di genesis pool. Setelah
jumlah member cukup, aturan 2 introducer berlaku untuk member baru.

**Endorsement adalah tindakan titik-waktu.** Kalau introducer kemudian
`suspended`/`exited`, `MembershipCert` yang sudah terbit **tetap sah** — member
tidak jatuh invalid retroaktif hanya karena penjaminnya keluar (kalau tidak,
keluarnya satu orang bisa meruntuhkan rantai trust banyak member). `endorsement_refs`
dan histori introducer tetap terlihat, jadi pola mencurigakan (mis. satu
introducer yang kemudian terbukti bermasalah menjamin banyak member) bisa
dideteksi dan memicu **review governance** terhadap member terkait — bukan
pembatalan otomatis. Pencabutan status member hanya lewat jalur suspension
governance dengan alasan tersendiri, bukan efek samping status introducer.

## Membentuk member sebelum membuat wallet

Jika user belum menjadi member:

1. client generate `member_identity_key` Ed25519 secara lokal;
2. user mengisi display name, foto/profile evidence, contact endpoint, dan
   memilih introducer;
3. client membuat:

```text
MembershipRequest {
  request_id,
  pool_id,
  display_name,
  member_identity_pubkey,
  profile_photo_hash?,
  contact_endpoint_ids[],
  created_at,
  proof_of_possession_signature
}
```

4. minimal 2 introducer active menandatangani request hash;
5. membership operator memeriksa endorsement dan menerbitkan
   `MembershipCert`;
6. member event masuk TrustDirectory;
7. setelah directory checkpoint memuat member active, user boleh menjalankan
   [`12-wallet-creation.md`](12-wallet-creation.md).

`member_identity_key` disimpan encrypted seperti key sensitif lain. Kehilangan
key ini dipulihkan lewat guardian/issuer dan profile version baru, bukan dengan
membuat member identity kedua diam-diam.

## `WalletBindingCert`

```text
WalletBindingCert {
  binding_id,
  pool_id,
  member_id,
  account_id,
  wallet_master_pubkey,
  active_spend_pubkey,
  transport_endpoint_ids[],
  wallet_label,
  key_version,
  recovery_policy_ref,
  status: active | frozen | retired,
  member_signature,
  issuer_signature
}
```

Satu member boleh memiliki beberapa account untuk kebutuhan berbeda, misalnya
`utama`, `usaha`, atau `fee`, tetapi directory selalu memperlihatkan semuanya di
bawah member yang sama.

## `TrustDirectory`

Directory direplikasi ke **semua anggota aktif dalam pool**:

```text
member:{member_id}:{version}
endorsement:{endorsement_id}
binding:{binding_id}:{version}
status:{member_id}:{sequence}
succession:{link_id}
```

`succession:{link_id}` memuat `AccountSuccessionLink`
([`55-governance-recovery-operations.md`](55-governance-recovery-operations.md#member-meninggaltidak-dapat-bertindak))
dan di-index dua arah (`predecessor_account_id` ↔ `successor_account_id`),
sehingga riwayat dapat ditelusuri melewati batas identitas tanpa melonggarkan
invariant `account_id`.

Object immutable dan signed. Materialized view boleh menampilkan versi terbaru,
tetapi verifier tetap dapat membaca histori.

## UX transaksi

Wallet tidak menampilkan pubkey mentah sebagai identitas utama. Sebelum holder
sign:

```text
Kirim kepada: Budi Santoso
Member ID: member_...
Wallet: Usaha
Pool: Issuer A / Komunitas A
Introduced by: Rani, Dedi
Amount: ...
Fee: ...
```

Jika binding tidak ditemukan, `frozen`/`retired`, member-nya `suspended`,
berbeda pool tanpa settlement, atau signature directory invalid, tombol
kirim dinonaktifkan — dua sumbu status: `WalletBindingCert.status`
(`active`/`frozen`/`retired`) dan `MemberRecord.status`
(`pending`/`active`/`suspended`/`exited`), lihat §`MemberRecord`/
§`WalletBindingCert` di atas. Keduanya fail-closed untuk spend dengan cara
yang sama; UI tidak perlu membedakan alasannya ke holder.

## Cross-pool

Pada exchange lintas-pool, source dan destination pool saling menerima
`CounterpartyMemberCard` untuk sender dan recipient. Seluruh anggota tidak harus
menyalin seluruh directory pool lain, tetapi peserta transaksi dan kedua issuer
mengetahui identity kedua wallet. Settlement anonim tidak didukung.

## Keluar/suspension

- `suspended` (status **member**, `MemberRecord`): wallet dibekukan untuk
  transaksi baru, histori tetap terlihat.
- `exited`: member tidak aktif lagi; balance harus diredeem/ditransfer melalui
  prosedur exit sebelum binding `retired`.

**Member yang jadi signer quorum ber-bond tak bisa exit sampai bond
dilepas (2026-07-29).** Prosedur exit di atas holder-sentris (soal
balance), tapi member yang sama bisa juga jadi anggota leader-eligible
(`IssuerQuorumCert`/`FinalityMonitorQuorumCert`) ber-`QuorumBond`
([`30-asset-chain-schema.md`](30-asset-chain-schema.md#issuer-quorum-dan-leader-lease)).
Validasi #16 melarang `bond_release` selama `at_risk_fine_mg > 0` — exit
tidak boleh melepas binding sekaligus melepas bond selagi eksposur pool
masih terbuka (langgar #16), dan tidak boleh melepas binding sementara
cert quorum masih memuatnya sebagai leader-eligible (langgar #15 — pool
menolak block berikutnya). Urutan wajib: (1) role leader di-handover via
`LeaderTransition`/`FinalityMonitorLeaderTransition`
(`reason: voluntary_handover`); (2) anggota dikeluarkan dari
`quorum_members` `IssuerQuorumCert`/`FinalityMonitorQuorumCert` lewat
governance proposal — langkah terpisah dari (1), karena handover leader
cuma memindah *active leader*, bukan mengeluarkan dari himpunan
*leader-eligible* (validasi #16 di
[`30-asset-chain-schema.md`](30-asset-chain-schema.md#validasi-minimum-node)
tetap menuntut bond active untuk **setiap** anggota `quorum_members`,
terlepas siapa leader aktifnya); (3) `bond_release` sah (`at_risk = 0`),
baru (4) binding member exit ditutup seperti alur holder biasa di atas.
- Directory event tidak dihapus agar anggota pool tetap tahu siapa pihak pada
  transaksi lama.
