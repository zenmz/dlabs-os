# Mockup — Account Binding & Open (Sisi Issuer)

> Bagian dari klaster [`../../README.md`](../../README.md). State machine:
> [`../../00-shared/00-flow-map.md`](../../00-shared/00-flow-map.md#wallet-activation).
> Rujukan: [`../../../12-wallet-creation.md`](../../../12-wallet-creation.md#6-validasi-issuer).

Ini **console operator**, bukan window holder. Sisi holder wallet creation ada
di [`../../10-member/00-holder/10-wallet-creation.md`](../../10-member/00-holder/10-wallet-creation.md)
langkah 3-4 — holder generate key lokal lalu kirim `WalletRegistrationRequest`;
di sinilah issuer memutuskan menerbitkan binding atau menolak. Transisi yang
console ini eksekusi: `pending_issuer` → `active_zero_balance`.

Prinsip penting yang console ini tegakkan: issuer **hanya** memverifikasi
mapping identity dan proof-of-possession — ia tidak pernah menyentuh private
key holder (key tidak pernah dikirim), dan account baru **selalu** lahir dengan
saldo 0 (mint terpisah, lihat [`10-mint-authorization.md`](10-mint-authorization.md)).

## Inbox — request binding masuk

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Operator — Registration Inbox              │
├──────────────────────────────────────────────────────────┤
│  Pool: koperasi-bandung.id      Pending: 3                 │
│                                                            │
│  ┌────────────────────────────────────────────────────┐  │
│  │ ● req_0091  Rani Kartika   wallet pertama   2 mnt   │  │
│  │ ○ req_0090  Budi Santoso   wallet tambahan  18 mnt  │  │
│  │ ○ req_0089  Siti Aminah    wallet pertama   1 jam   │  │
│  └────────────────────────────────────────────────────┘  │
│                                                            │
│  Wallet pertama butuh 2 endorsement; wallet tambahan       │
│  cukup member signature + approval ini.                     │
╰──────────────────────────────────────────────────────────╯
```

## Verifikasi request — checklist gate

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Operator — Verifikasi Binding (req_0091)   │
├──────────────────────────────────────────────────────────┤
│  Member:    Rani Kartika  (member_id: mbr_7c21)            │
│  Account:   acct_9f3a…  (wallet pertama, saldo akan 0)     │
│  Label:     "Utama · Rani"                                 │
│                                                            │
│  ┌─ Gate wajib ─────────────────────────────────────────┐ │
│  │ ✓ MembershipCert aktif (tidak suspended/revoked)      │ │
│  │ ✓ account_id = sha256(domain ‖ master_pubkey) cocok   │ │
│  │ ✓ master_signature valid (proof-of-possession)        │ │
│  │ ✓ member_signature valid (identity key member)        │ │
│  │ ✓ spend_pubkey belum dipakai account lain             │ │
│  │ ✓ label + transport endpoint valid                    │ │
│  │ ✓ endorsement 2/2 introducer aktif                    │ │
│  │ ✓ request_id belum pernah diproses (idempoten)        │ │
│  └────────────────────────────────────────────────────┘  │
│                                                            │
│  ┌─ Pubkey terdaftar ───────────────────────────────────┐ │
│  │ master   Md2f…a10   spend   Sp8e…33b   recovery Rk1c… │ │
│  └────────────────────────────────────────────────────┘  │
│                                                            │
│                       [ Tolak ]   [ Lanjut ke recovery ▾ ] │
╰──────────────────────────────────────────────────────────╯
```

## Recovery policy — minimal satu jalur (gate keras)

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Operator — Recovery Policy (req_0091)      │
├──────────────────────────────────────────────────────────┤
│  Minimum pool: ≥ 1 jalur recovery. Binding TANPA jalur     │
│  recovery ditolak — aset emas bersifat warisan, tidak      │
│  boleh ada account yang tak bisa dipulihkan.               │
│                                                            │
│  ┌─ RecoveryPolicy diusulkan holder ────────────────────┐ │
│  │ ✓ Guardian quorum   2-of-3 (guardian aktif pool)      │ │
│  │ ✓ Cooling-off       72 jam (default)                  │ │
│  │ ○ SuccessionDirective  belum didaftarkan (opsional)   │ │
│  └────────────────────────────────────────────────────┘  │
│                                                            │
│  ✓ Minimal 1 jalur recovery terpenuhi (guardian quorum).   │
│                                                            │
│                                    [ Kembali ]  [ Setujui ] │
╰──────────────────────────────────────────────────────────╯
```

### Banner block — recovery policy kosong (tolak)

```text
│  ⛔ RecoveryPolicy tidak punya jalur apa pun (guardian 0,   │
│    tidak ada succession). Binding DITOLAK — perbaiki policy │
│    di sisi holder sebelum resubmit request_id yang sama.    │
│                                          [ Kirim penolakan ]│
```

## Terbitkan binding + account_open (atomic)

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Operator — Terbitkan Binding (req_0091)    │
├──────────────────────────────────────────────────────────┤
│  Satu issuer transaction, tidak boleh partial write:       │
│                                                            │
│  1. ✓ Tandatangani WalletBindingCert                       │
│  2. ✓ Append account_open ke PoolLedger (account_seq: 0)   │
│  3. ✓ Tulis directory binding event                        │
│  4. ✓ Kembalikan WalletActivationReceipt                   │
│                                                            │
│  Status account:  pending_issuer  →  active_zero_balance    │
│  Saldo awal:      0 fine_mg  (mint terpisah)               │
│                                                            │
│  ✍ Signed sebagai issuer koperasi-bandung.id               │
│                                                            │
│  ✅ Binding diterbitkan — acct_9f3a… aktif, saldo 0.        │
╰──────────────────────────────────────────────────────────╯
```

## Catatan UX

- **Checklist adalah gate, bukan hiasan.** Tombol "Setujui" nonaktif sampai
  semua ✓; item yang gagal ditandai ⚠/⛔ dengan alasan, bukan diam-diam lolos.
- **Recovery policy dipisah jadi langkah sendiri** supaya operator tidak
  sekilas menyetujui binding tanpa jalur pemulihan — ini gate keras, konsekuensi
  jangka panjang (aset warisan), bukan sekadar validasi format.
- **Idempoten by request_id**: kalau request sama masuk dua kali (retry
  holder), console menampilkan receipt lama, tidak menerbitkan binding kedua.
- **Wallet tambahan** (member sudah aktif) melewati layar endorsement 2/2 —
  console cukup tampilkan "member signature + approval issuer" lalu langsung ke
  terbitkan binding.
