# Sesi 2026-08-27 (02) — `m_user_reference.id`, kontrak `id_user`, dan fondasi K1

Lanjutan dari [`20260827-01`](20260827-01-mur-penghalang-alat-dan-nik.md). Dua utas
berjalan bersamaan: **rancangan kaitan layanan→pengguna** (selesai & tereksekusi di
produksi) dan **kemampuan K1 DMigrasi** (fondasinya jalan, sisanya belum).

Rencana penuh: `~/.claude/plans/mossy-dancing-muffin.md`.

---

## SUDAH DIEKSEKUSI DI PRODUKSI — `dhuta.m_user_reference` dibangun ulang

Malam ini, jendela ±10 menit, daemon dihentikan lalu dinyalakan lagi. **Semua verifikasi
hijau.**

Bentuk barunya: 17 kolom, `id` di posisi 1, nama Inggris berkonvensi Laravel, dan tail
`_old` untuk nilai yang diangkut dari MySQL.

```
1 id(bigint)  2 service  3 id_old  4 user_id  5 source_system
6 username_old  7 username_norm_old  8 email_old  9 nik_old  10 password_old
11 hash_algo  12 is_hash_forbidden  13 claim_status  14 claimed_at
15 created_at  16 updated_at  17 deleted_at
```

Verifikasi sesudahnya, semua sama persis dengan baseline: **223.651 baris · 223.651 entri
`_dm_owned_keys` · 0 `id` NULL · 223.651 `id` distinct · 0 DLQ**, dan jumlah per layanan
identik untuk kesembilannya. Daemon `healthz: ok`, 10 pipeline, **nol alert**.

Skrip + runbook: `daemons/dmigrasi/skrip/rapikan-user-reference/`.

### Empat hal yang harus diketahui sebelum menyentuh tabel ini lagi

**`id` = `DEFAULT nextval`, BUKAN `GENERATED AS IDENTITY`.** Kolom identity melaporkan
`column_default` NULL, `mapping/katalog.go:210` mengisi `PunyaBawan` dari situ, dan
`mapping/validasi.go:845-853` menjadikan kolom NOT NULL tak dipetakan yang tak berbawaan
sebagai **galat keras** — kesembilan pipeline ditolak. Tanda bahwa bentuknya benar:
`mapping validate` menjawab **0 galat, 3 peringatan** (`id`, `claim_status`, `created_at`).

**PK tetap `(service, id_old)`**, `id` cuma UNIQUE. Menjadikan `id` sebagai PK memutus
223.651 entri `_dm_owned_keys` — `target_key` dirangkai dari kolom PK, dan gerbang
kepemilikan lalu berhenti mengenali barisnya sendiri **tanpa galat**.

**`updated_at` dijaga TRIGGER `trg_m_user_reference_updated_at`**, bukan DEFAULT. DMigrasi
hanya menulis kolom yang dipetakan, jadi DEFAULT `now()` akan membeku sesudah INSERT
pertama. ⚠️ **Trigger-nya BELUM terbukti bekerja** — yang membuktikannya bukan
keberadaannya: ubah satu password di sumber, jalankan step2, lalu **baca `updated_at`
baris itu**.

**Kosakata `claim_status` ikut jadi Inggris** — `'belum'`→`'unclaimed'`,
`'diklaim'`→`'claimed'`. Aman karena terukur: seluruh 223.651 baris bernilai `'belum'` dan
`'diklaim'` belum pernah muncul.

---

## Kontrak untuk tim BE — ada rapatnya

`.dlabs/dmigrasi/ahu/40-kontrak-id-user.md`. Bagian "Lembar kontrak" bisa dikirim apa
adanya.

Modelnya: `m_users` **hanya untuk login SSO**; `m_user_reference` memegang `id` (baru) dan
`id_old` (lama); tiap layanan menyediakan `id_user` + penanda `is_user_id_new`. Baris hasil
**migrasi** menulis `id_old`, baris dari **aplikasi** menulis `id`.

Penandanya kolom tersendiri dan bukan rentang nilai, karena kedua ruang beririsan 99,3% —
disimulasikan atas data nyata, `id = X OR id_old = X` menunjuk **dua orang berbeda untuk
48.101 nilai**. Dengan penanda, `OR` tak dipakai sama sekali.

Yang harus dikerjakan tiap tim: KOPERASI/KURATOR/PARPOL tinggal menambah penanda (id
lamanya sudah terisi penuh); **NOTARIS** 0/33.121 → backfill lewat NIK; **PEMILIK_MANFAAT**
belum punya kolomnya → backfill lewat username; **FIDUSIA** 253/132.004.619 → DMigrasi.

⚠️ Kalimat yang harus dibaca lebih dulu: **`id` adalah id AKUN LAMA, bukan id ORANG.**
Satu manusia dengan akun di dua layanan punya dua `id`. Penyatuannya kelak lewat `user_id`,
yang hari ini terisi **0 dari 223.651**.

⚠️ **Fidusia pengecualian**: pelakunya notaris, dan akunnya bisa ber-layanan
FIDUSIA_PERORANGAN (67,00%) **atau** NOTARIS (15,82%). Query fidusia tak boleh dilingkupi
satu layanan — kalau dilingkupi FIDUSIA_PERORANGAN saja, 25.217.086 baris tak menemukan
penggunanya tanpa satu galat pun.

---

## K1 (keluarga tabel sumber) — fondasi jalan, sisanya belum

Empat commit, seluruh uji + `go vet` hijau, dan **sabotase dijalankan atas kode yang sudah
di-commit** tiap kali.

| commit | isi |
|---|---|
| `7959c2d` | `source_family` di skema + validator (jangkar `^…$` wajib, nol-anggota gagal keras, irisan pola dibuktikan dari daftar anggota nyata), `stage/keluarga.go` (`SatukanTipe` murni & simetris) |
| `2d754cf` | cermin gabungan: `_dm_member`, `idx_<cermin>_member`, katalog `_dm_anggota`, penyesuaian `Buang`/`BuangTabel` |
| `0fc9a45` | `plan: family` — satu chunk per anggota, `SusunChunkKeluarga` yang murni |
| `5f80234` | menutup lubang yang **ditemukan sabotase** |

Sabotase ronde `0fc9a45` menemukan penjaga yang tak menguji apa pun: menghapus catatan
"penyebut TAKSIRAN" lolos sempurna, sebab yang ada cuma `Pasti == false` — bendera yang
hanya dibaca kode, sementara yang dilihat manusia adalah `Catatan`.

**Yang belum dikerjakan** (urut): `backfill/run.go` cabang `bacaChunk` per anggota →
`sweep/keluarga.go` → migrasi PK `cp1` jadi `(pipeline, table, member)` di
`state/sqlite.go` → `cmd_hashcheck.go` per anggota → `fixture/keluarga-proof.sh`.

⚠️ **Jebakan terbesar ada di `backfill/run.go`.** Terukur: 334 anggota `tbl_transaksi_*`
punya himpunan NAMA kolom **identik** tapi **8 tanda tangan urutan berbeda** — 13 kolom
bergeser dari posisi 56. Pembacaan **by position** akan mengacak 13 kolom di 196 dari 334
anggota **tanpa satu galat pun**. Wajib by name, dan wajib punya uji sabotasenya sendiri.

Sudah diukur juga: `tbl_transaksi_*` **tak punya kolom penanda perubahan**, dan
`information_schema.TABLES.update_time` terisi untuk **2 dari 334** tabel → `sweep_only` +
`sweep.kind: checksum`, ekor dari periode-di-nama, dan sweep satu-satunya jaring nyata.

Empat keluarga sumber lain (`tbl_pemberi_*`, `tbl_penerima_*`, `tbl_transaksi_roya_*`,
`__all_sk_print_*`) bentuk kolomnya sudah diukur: hanya `tbl_transaksi_roya_*` yang
berbeda isi — satu tabel anomali (`202311_1`) punya kolom ekstra `total_edit`.

---

## Tiga koreksi yang membatalkan premis lama

1. **sync-core BUKAN mesin fidusia** — ia melayani **20 domain, 492 mapping, 239 aktif**;
   fidusia 9 dari 239. **`launchctl bootout` DICORET** dari rencana cutover: ia akan
   mematikan 19 domain lain. Pematian fidusia hanya boleh menurunkan 9 mapping-nya ke
   `status: draft`.
2. **`tr_fds_pendaftaran` sudah selesai backfill** (`state=cdc_active`). 53 partisi kosong
   itu **bulan masa depan** (202609–203012), bukan pekerjaan tertinggal.
3. **APOSTILE/KEWARGANEGARAAN/PEWARGANEGARAAN sudah dipetakan** di sync-core (25/44/21
   berkas) dengan **nol aktif**. Kosongnya karena belum dinyalakan.

**Angka "8% tak terjangkau" ditarik**, diganti pengukuran atas 132.004.619 baris:
`id_user` langsung terisi **82,42%** (FIDUSIA 66,60 + NOTARIS 15,82), tak terpetakan
**13,90%**. Registrinya **`AHU_NOTARIAT.ahu_notaris`**, bukan `tbl_data_notaris` — ia
menggantikan sepenuhnya (86,10% lawan 82,42%; menggabungkan keduanya cuma +13 baris).
Sisa 13,90% **struktural**: 5.997 kode notaris historis yang barisnya sudah dihapus, satu
di antaranya (`23471`) memikul 1.219.919 baris.

---

## Yang sengaja TIDAK disentuh

- **Rencana fidusia→DMigrasi (Fase 2–4)** belum dimulai. Ia menunggu K1–K4.
- **K2/K3/K4** belum ada sama sekali. Tercatat di `90-roadmap.md` Fase 6b.
- Pekerjaan sesi lain di `resources/js/plugins/dmigrasi/` — sudah mereka commit sendiri
  (`4eb9524`).

## Jebakan lingkungan yang menghabiskan waktu

**Rute ke `192.168.72.x` lepas berulang.** Bukan VPN mati: VPN kedua memasang
`192.168.0/17` yang lebih spesifik daripada `192.168.0/16` milik VPN AHU, jadi trafiknya
berbelok ke terowongan yang tak mengenalnya. Terjadi tiap VPN kedua reconnect.

```
sudo route -n add -net 192.168.72.0/24 10.15.16.25
```

**`git add` dengan path eksplisit TIDAK cukup** saat sesi lain jalan bersamaan — commit
pertama sesi ini ikut menelan penghapusan `TabelArea.svelte` yang sudah ter-*stage* sesi
lain. Sejak itu: **`git commit -- <path>`**, yang mengabaikan index untuk path lain. Tapi
ia tak berlaku untuk berkas yang belum di-track — itu tetap butuh `git add` lebih dulu.

**zsh tak memecah kata pada ekspansi tanpa kutip**, jadi `set -- $row` di dalam loop diam
saja alih-alih gagal. Dua kali menghabiskan waktu; pakai `while IFS='|' read`.

## Langkah berikutnya yang disarankan

1. **Buktikan trigger `updated_at`** — ubah satu password di sumber, step2, baca kolomnya.
2. Kirim `40-kontrak-id-user.md` ke tim BE.
3. Lanjutkan K1 di `backfill/run.go`, dengan uji sabotase by-name/by-position.
4. Perbarui dokumen yang menyebut nama kolom lama: `ahuarchitecture/docs/layanan/userman/`
   `11-relasi…md`, `13-relasi-visual.html`, `12-isi-nik…md`, `06-ddl…sql`, dan
   `storage/dmigrasi/mur/README.md`.
