# Mockup — Adjudikasi Suksesi (Jalur B)

> Bagian dari klaster [`../../README.md`](../../README.md). State machine:
> [`../../00-shared/00-flow-map.md`](../../00-shared/00-flow-map.md#suksesi-member-meninggaltidak-dapat-bertindak).
> Rujukan: [`../../../55-governance-recovery-operations.md`](../../../55-governance-recovery-operations.md#member-meninggaltidak-dapat-bertindak).

Saat member meninggal/tak dapat bertindak **tanpa** beneficiary terdaftar
(`SuccessionDirective`), saldonya `frozen` — tidak hangus, tidak diambil
pool/DLabs. Klaim ahli waris ditempuh lewat **pool succession policy** yang
wajib dipublikasikan tiap pool: governance root **mengadjudikasi** klaim
berdasarkan bukti hukum off-protocol (akta waris, penetapan pengadilan) plus
pengetahuan komunitas, dengan **review period** dan **transparansi directory**.
Hasilnya `recovery_adjustment` ke member ahli waris — **bukan mint/redeem baru**,
dan **tidak ada escheat otomatis**. Layar ini adalah jalur B; jalur A
(beneficiary terdaftar) dikonfirmasi di sisi penerima di
[`../../10-member/30-beneficiary/00-succession-claim.md`](../../10-member/30-beneficiary/00-succession-claim.md).

## State — Klaim masuk (saldo frozen)

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Governance — Adjudikasi Suksesi            │
├──────────────────────────────────────────────────────────┤
│  Almarhum : Pak Hartono (member sejak 2021)                 │
│  Wallet   : w_ht_01   ·   saldo 1,204,000 mg  🔒 frozen      │
│                                                            │
│  ⓘ Tidak ada SuccessionDirective terdaftar → jalur B.       │
│    Saldo dibekukan, TIDAK hangus, TIDAK diambil pool/DLabs. │
│                                                            │
│  Klaim ahli waris masuk:                                    │
│    · Sri Hartono (istri)  — mengklaim seluruh saldo         │
│                                                            │
│  Basis adjudikasi: pool succession policy (dipublikasikan)  │
│                                                            │
│                          [ Buka Berkas Klaim → ]           │
╰──────────────────────────────────────────────────────────╯
```

## State — Tinjau bukti + review period

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Governance — Adjudikasi Suksesi            │
├──────────────────────────────────────────────────────────┤
│  Klaim: Sri Hartono → w_ht_01 (1,204,000 mg)               │
│                                                            │
│  ┌─ Bukti hukum off-protocol (diverifikasi manusia) ────┐ │
│  │  ✓ Akta kematian (hash disimpan, dokumen off-ledger)  │ │
│  │  ✓ Surat penetapan waris pengadilan                   │ │
│  │  ✓ KTP pemohon                                        │ │
│  └────────────────────────────────────────────────────┘  │
│                                                            │
│  ┌─ Korroborasi komunitas ──────────────────────────────┐ │
│  │  ✓ 2 introducer almarhum mengonfirmasi hubungan waris │ │
│  │  ✓ Ketua RT komunitas mengonfirmasi                   │ │
│  └────────────────────────────────────────────────────┘  │
│                                                            │
│  ┌─ Review period (jendela sanggahan) ──────────────────┐ │
│  │  ⧗  Sisa 9 hari — 📢 notice ke seluruh member.        │ │
│  │  Klaim tandingan bisa diajukan sampai countdown habis. │ │
│  └────────────────────────────────────────────────────┘  │
│                                                            │
│                    [ Tandai Perlu Bukti Tambahan ]         │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: bukti hukum bersifat off-protocol — ledger cuma menyimpan hash-nya;
verifikasi keabsahan tetap dilakukan manusia (pool identity-known). Review
period + notice memberi ruang sanggahan sebelum saldo bergerak, mirip cooling-off
recovery biasa tapi lebih panjang karena ini warisan.

## State — Putusan kuorum (recovery_adjustment)

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Governance — Adjudikasi Suksesi            │
├──────────────────────────────────────────────────────────┤
│  Review period selesai · tidak ada klaim tandingan          │
│                                                            │
│  Putusan: alihkan binding & saldo w_ht_01 ke Sri Hartono    │
│  Mekanisme: recovery_adjustment (BUKAN mint/redeem baru)    │
│                                                            │
│  ⓘ Sri Hartono wajib sudah/segera jadi member aktif —       │
│    tidak ada pewarisan ke identity anonim.                  │
│                                                            │
│  Tanda tangan kuorum: ●●●○○  (3/5 diperlukan)               │
│  ✓ Rani  ✓ Dedi  ✓ Budi  ⋯ Eko  ⋯ Siti                     │
│                                                            │
│                    [ Batal ]  [ Sign — Adjudikasi ]        │
╰──────────────────────────────────────────────────────────╯
```

## State — Selesai + transparansi directory

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Governance — Adjudikasi Suksesi            │
├──────────────────────────────────────────────────────────┤
│  ✅ recovery_adjustment ditandatangani (3/5)                 │
│                                                            │
│  Saldo 1,204,000 mg → binding baru milik Sri Hartono        │
│  Tercatat sebagai RECOVERY EVENT (bukan transfer biasa) —    │
│  asal-usul tak disamarkan.                                  │
│                                                            │
│  📢 Directory notice: adjudikasi suksesi w_ht_01,            │
│     berikut hash bukti + tanda tangan kuorum.              │
│                                                            │
│  ⓘ Tidak ada escheat otomatis. Kalau tak ada ahli waris     │
│    yang mengklaim, saldo tetap frozen sesuai pool policy —   │
│    DWallet tidak pernah menyita default.                    │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: hasil di-*frame* eksplisit sebagai `recovery_adjustment` lewat
recovery certificate — bukan transfer biasa maupun mint — supaya tak bisa
dipakai menutup selisih dan selalu terbaca sebagai recovery event di histori.
