# Wallet Account, Device Key, Recovery, dan Balance Proof

> Bagian dari klaster [`README.md`](README.md). Proses pembuatan lengkap:
> [`12-wallet-creation.md`](12-wallet-creation.md).

## Setelah wallet aktif

Wallet adalah account yang sudah memiliki:

- `MembershipCert` pemilik;
- `WalletBindingCert` active;
- master/spend/recovery public keys;
- `account_open` event;
- TrustDirectory + PoolLedger checkpoint;
- encrypted local key bundle.

Tanpa seluruh komponen itu, keypair lokal belum dianggap wallet network.

## Model account

```text
WalletAccount {
  pool_id,
  member_id,
  account_id,
  wallet_binding_ref,
  master_pubkey,
  active_spend_pubkey,
  recovery_policy_ref,
  transport_endpoint_ids[],
  wallet_label,
  key_version,
  status
}
```

Satu member boleh punya banyak wallet. UI selalu menampilkan member owner dan
label wallet, bukan pubkey saja.

## Key dan device

- Master key menetapkan account dan mengotorisasi rotasi.
- Spend key dipakai transaksi harian.
- Recovery key/guardian dipakai saat kehilangan device.
- Transport endpoint dapat berubah tanpa mengubah account.
- Device baru selalu menghasilkan spend key baru; copy spend key lama antar
  device bukan default.

## Recovery berbasis TrustNet

Jalur recovery:

1. master key sign `key_rotate`; atau
2. recovery key/guardian quorum; atau
3. minimal 2 guardian member aktif + issuer recovery quorum.

Jalur 3 bekerja karena pool mengenal pemilik wallet. Prosesnya:

1. member mengajukan recovery dari identity-nya di TrustDirectory;
2. guardian member mengonfirmasi pemilik;
3. account masuk `frozen_recovery_pending` selama cooling-off (varian suksesi
   memakai status turunan `frozen_succession` — syarat (a) aturan validasi #18,
   [`30-asset-chain-schema.md`](30-asset-chain-schema.md#validasi-minimum-node));
4. seluruh pool menerima notice directory;
5. issuer menerbitkan binding version baru dan retire spend key lama;
6. balance tidak berubah.

## RecoveryPolicy dan pendaftaran guardian

`recovery_policy_ref` yang dirujuk `WalletBindingCert`
([`12-wallet-creation.md`](12-wallet-creation.md)) menunjuk objek konkret ini —
bukan sekadar label:

```text
RecoveryPolicy {
  policy_id,
  pool_id,
  member_id,
  account_id,
  guardians: [{member_id, recovery_ack_pubkey}],  // known active members
  guardian_quorum,          // default 2
  require_issuer_quorum,     // default true
  cooling_off_hours,         // default 72
  recovery_key_enrolled,     // bool — apakah jalur 1/2 tersedia
  succession_ref?,           // SuccessionDirective — waris = akun baru milik ahli
                             // waris + pindah saldo, BUKAN oper account ini;
                             // lihat 55-governance-recovery-operations.md
  version,
  member_signature,
  issuer_signature
}
```

**Pendaftaran guardian** terjadi saat wallet creation atau lewat update
tersendiri:

1. member memilih guardian **dari TrustDirectory** — hanya member aktif yang
   dikenal pool yang boleh jadi guardian (guardian anonim mustahil, sama seperti
   invariant identity-known lain);
2. setiap calon guardian **menandatangani ack** (`recovery_ack_pubkey`)
   menyatakan bersedia — guardian tidak bisa didaftarkan sepihak tanpa
   persetujuannya;
3. issuer memverifikasi guardian aktif dan quorum memenuhi minimum pool, lalu
   menerbitkan `RecoveryPolicy` versi baru;
4. seluruh pool melihat siapa guardian sebuah wallet (transparan, seperti
   endorsement) — ini juga yang memungkinkan pool mendeteksi guardian yang
   berkolusi.

**Mengganti guardian/policy**: member sign `RecoveryPolicy` versi baru + issuer
approval + directory notice; versi lama tidak dihapus (histori tetap). Guardian
yang kemudian `exited`/`suspended` tidak otomatis membatalkan recovery yang
sedang berjalan, tapi wallet diberi notice untuk mengganti guardian agar quorum
tetap tersedia.

**`recovery_key` opsional, guardian tidak.** `recovery_private_key` bertanda
opsional di key bundle ([`12-wallet-creation.md`](12-wallet-creation.md#3-enkripsi-key-bundle)):
kalau member memilih **tidak** enroll recovery key (`recovery_key_enrolled:
false`), jalur recovery 1 (master) dan 2 (recovery key) mungkin tak tersedia,
sehingga jalur 3 (guardian quorum + issuer) menjadi **wajib ada** — sebuah
wallet tidak boleh aktif tanpa setidaknya satu jalur recovery yang bisa
dieksekusi. Issuer menolak binding yang tidak memenuhi ini di
[validasi issuer](12-wallet-creation.md#6-validasi-issuer).

### Self-service freeze (2026-07-27)

Binding status `active | frozen | retired`
([`10-identity-and-trust-net.md`](10-identity-and-trust-net.md),
[`20-trust-architecture.md`](20-trust-architecture.md)) selama ini cuma
bisa mencapai `frozen` lewat alur recovery/incident penuh. `HolderFreezeRequest`
membuka jalur self-service berdiri sendiri — seperti "membekukan kartu"
sementara, bukan menyerahkan kendali seperti recovery:

```text
HolderFreezeRequest {
  request_id,
  account_id,
  initiated_by,          // holder_spend_key | holder_recovery_key | guardian
  authorizing_signature,
  reason?,
  requested_at
}
```

**Tiga jalur trigger**, sengaja tidak cuma `spend_key`:

- **`spend_key` holder** — kondisi normal, device masih dipercaya.
- **`recovery_key` holder** — dipakai kalau device/`spend_key` **dicurigai**
  kompromi; jalur ini tidak bergantung pada key yang dicurigai bocor.
- **Guardian ack tunggal** (bukan quorum penuh seperti recovery) — dipakai
  kalau holder tidak bisa dihubungi tapi guardian curiga aktivitas
  mencurigakan. Freeze via guardian **hanya diizinkan kalau account punya
  `HolderNoticeChannel` terdaftar** — supaya kewajiban "beri tahu holder"
  tidak bersandar pada objek yang boleh tak eksis (kanal itu opt-in v1,
  [`12-wallet-creation.md`](12-wallet-creation.md#kanal-notifikasi-independen-2026-07-27)).
  Kalau holder belum mendaftarkan kanal, guardian tidak punya jalur freeze
  sepihak — mitigasinya jadi jalur `recovery_key` di atas (lebih berat,
  butuh recovery quorum) atau eskalasi off-protocol ke pool. Freeze via
  guardian ter-atribusi (`initiated_by`+`authorizing_signature`, tercatat
  directory) tapi tidak punya rate-limit — guardian yang salah
  duga/dendam bisa freeze berulang tiap kali holder unfreeze; ini
  griefing yang tidak menghilangkan dana (holder tetap bisa unfreeze), tapi
  worth dicatat sebagai batas mekanisme, bukan kesalahan protokol.

Efek: transaksi baru diblokir; `TransactionHold`
([`35-transaction-protocol.md`](35-transaction-protocol.md#anomaly-detection-dan-delay-window-2026-07-27))
yang sedang `HeldForReview` otomatis kena flag review ulang.

**Unfreeze**: signature `spend_key` atau `master_key` holder + konfirmasi
lewat `HolderNoticeChannel` (kalau terdaftar). Tidak butuh cooling-off
seperti recovery penuh karena tidak ada key rotation/transfer kendali — cuma
toggle status.

Ini adalah bentuk konkret dari "freeze" yang sejak dulu disebut sebagai
mitigasi di [`15-threat-model.md`](15-threat-model.md#ancaman-dan-mitigasi)
baris "Wallet key theft"/"Recovery abuse" tanpa detail mekanisme.

**Residual risk.** Freeze/unfreeze lewat `spend_key` tidak menambah
proteksi kalau `spend_key` itu sendiri yang dikompromikan — attacker yang
memegangnya bisa juga unfreeze. Jalur `recovery_key`/guardian di atas adalah
mitigasinya, tapi keduanya baru berguna kalau holder *sadar* device-nya
dicurigai atau guardian *sempat* mendeteksi sebelum kerugian terjadi.

## Balance

```text
available = total_credits - total_debits - active_locks
```

Balance selalu per `(member_id, account_id, issuer_id, asset_spec_id)`. UI
menampilkan:

- owner member;
- available/locked/pending;
- issuer/custodian;
- reserve coverage/checkpoint freshness;
- billing status fiat bila pool memilih mode fiat opsional dan
  member/issuer adalah billed party;

## Receipt

```text
TransactionReceipt {
  tx_id, intent_id,
  sender_member_id, sender_account_id,
  recipient_member_id, recipient_account_id,
  issuer_id, asset_spec_id,
  block_hash, block_sequence, checkpoint_ref,
  debits, credits, policy_bundle_hash,
  issuer_signature, inclusion_proof
}
```

Wallet hanya menampilkan `committed` setelah receipt tervalidasi. Network ack
atau pesan relay bukan bukti settlement.

## Wallet khusus

Pool minimal memiliki wallet terpisah:

- issuer distribution/treasury;
- issuer fee;
- DLabs network fee — wallet logam ini ada di **mode default `asset_credit`**
  (fee gram-native perlu tujuan credit). Kalau pool memilih mode fiat opsional,
  fee DLabs tidak pernah jadi `fine_mg` sehingga cukup `DlabsBillingCert` tanpa
  wallet logam (lihat
  [`20-trust-architecture.md`](20-trust-architecture.md#dlabs-sebagai-billing-identity));
- holder wallets.

**Custodian dan assayer TIDAK punya wallet secara default** — fee jasa
mereka murni fiat/off-ledger, di luar ledger (lihat
[`40-network-and-issuer-fees.md`](40-network-and-issuer-fees.md#custodian-dan-assayer--dokumen-digital-bukan-wallet)).
Mereka baru dapat wallet kalau memilih opt-in jadi member network seperti
DLabs — bukan bawaan dari role custodian/assayer.

Seluruh wallet yang ada punya member owner dan binding yang terlihat
TrustDirectory. Key operasional, treasury, dan fee tidak boleh disatukan.
