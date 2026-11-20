# Analisa chat grup DChat — optimasi dan fitur

Tanggal: 20-11-2026. Status: tahap 1–2 (lihat §6) serta R1–R3, G-F3, G-F5, dan G-F6 (menurut `20261120-rancangan-grup-tahap-3-4.md` §8) dikerjakan dan ter-push ke `main` di `0b1457f`. Belum diuji di browser. G-F8 menunggu keputusan TURN.

Sumber: baca kode `frontend/stores/groups.svelte.js`, `frontend/lib/groups.js`,
`frontend/stores/conversations.svelte.js`, `frontend/stores/view.svelte.js`,
`frontend/components/ThreadHeader.svelte`, `Composer.svelte`, dan `MessageBubble.svelte`.
Kelanjutan dari `20261120-analisa-optimasi-dan-fitur-dchat.md` (F1 dan F9 di sana dirinci di sini).

## 1. Cara grup bekerja sekarang

- Grup adalah konstruksi FE: daftar grup, anggota, dan kunci enkripsinya disimpan di
  **localStorage browser** (`dchatv2.groups.<endpoint_id>`).
- Pesan grup lewat doc CRDT topic grup saja. Grup tidak memakai mailbox, jadi tidak ada ACK
  transport; status "terkirim" di grup masih tebakan dari konektivitas.
- Undangan dan rotasi kunci dikirim sebagai pesan 1:1 ke tiap anggota.
- Daftar anggota disimpan **sendiri-sendiri** di tiap node; tidak ada sumber tunggal.

## 2. Risiko yang perlu diketahui dulu

### R1. Grup dan kuncinya hanya ada di localStorage — prioritas tinggi

Kalau data browser dihapus, profil browser diganti, atau DLabsOS dibuka dari browser lain, grup
hilang dari sidebar. Lebih parah: kunci grup ikut hilang, jadi riwayat grup di daemon tidak bisa
dibaca lagi walau doc-nya masih utuh. Kernel memegang kunci hanya di memori.

Arah: simpan daftar grup dan kuncinya di sisi node (backend paket DChat atau penyimpanan kunci
inti, `app/KeyVault/`), localStorage cukup jadi cache. Perlu keputusan arsitektur karena README
menyebut percakapan sengaja tanpa backend.

### R2. Pesan grup bisa tertahan kalau anggota tidak online bersamaan

Pesan grup hanya menyebar lewat sync doc antar anggota yang sedang online. Kalau pengirim offline
sebelum penerima online, dan tidak ada anggota ketiga yang online di waktu yang sama, pesannya
tertahan sampai keduanya bertemu. Pesan 1:1 tidak punya masalah ini karena memakai mailbox
(dititip ke proxy).

Arah: dual-carry seperti 1:1 — salinan pesan grup juga dikirim lewat mailbox ke tiap anggota.
Biayanya N kiriman per pesan. Bisa dibatasi untuk anggota yang sedang offline saja.

### R3. Siapa pun di grup bisa mengeluarkan siapa pun

Tidak ada konsep admin. Tombol "Keluarkan" muncul untuk semua anggota, dan penerima menerima
rotasi kunci dari anggota mana pun. Dua anggota bisa saling mengeluarkan dan daftar anggota
antar node jadi berbeda.

Arah: pembuat grup jadi admin awal; rotasi kunci dan perubahan anggota hanya diterima dari
admin. Ini mengubah aturan penerimaan kunci, jadi perlu dirancang kompatibel dengan peer lama.

## 3. Optimasi

| # | Temuan | Arah perbaikan |
|---|---|---|
| G-O1 | Tiap read receipt grup menelusuri **seluruh** pesan percakapan (`onRead`). Grup 10 orang = 9 kali penelusuran penuh tiap ada pesan baru dibaca semua. | Telusuri dari pesan terbaru ke belakang, berhenti di pesan yang sudah tercatat dibaca orang itu (receipt read bersifat kumulatif). |
| G-O2 | Receipt `delivered` ditulis per pesan **per anggota** ke doc grup. 100 pesan di grup 10 orang = ±900 key receipt tambahan, dan doc CRDT tidak pernah menyusut. | **Dipertahankan** — data ini dibutuhkan model status ala WhatsApp (G-F9). Usulan menghapusnya dibatalkan 20-11-2026. |
| G-O3 | Setiap kali grup dibuka, `registerKey` mengirim **semua** kunci riwayat (sampai 64) ke daemon satu per satu. | Daftarkan sekali per sesi per epoch; ulangi hanya kalau ada kunci baru. |
| G-O4 | Undangan dan rotasi kunci dikirim berurutan, satu anggota menunggu yang lain (`await` di dalam loop). | Kirim paralel dengan batas, mis. 4 sekaligus. |

## 4. Fitur yang belum ada

| # | Fitur | Keadaan sekarang | Catatan |
|---|---|---|---|
| G-F1 | Kirim file, foto, voice di grup | Tombol lampiran dan mic hanya muncul di 1:1. | Byte dikirim ke tiap anggota lewat jalur 1:1 yang sudah ada (offline + titipan sudah ditangani); info file dicatat sekali di doc grup. Sama dengan F1 dokumen sebelumnya. |
| G-F2 | Tambah anggota ke grup yang sudah ada | Hanya bisa memilih anggota saat membuat grup. Tombol "Undang ulang" cuma mengirim ulang ke anggota lama. | Butuh juga kabar ke anggota lama supaya daftar anggota mereka ikut bertambah. |
| G-F3 | Keluar dari grup | "Hapus grup" hanya menghapus di perangkat sendiri. Anggota lain masih menganggap kamu anggota, dan kunci tidak dirotasi. | Kirim kabar keluar ke anggota lain; salah satu (admin, lihat R3) merotasi kunci. |
| G-F4 | Pesan sistem di thread | Tambah/keluar/dikeluarkan anggota tidak tampil di percakapan. | Tampilkan baris "X ditambahkan oleh Y" dll. Bisa diturunkan dari pesan undangan/rotasi yang sudah ada. |
| G-F5 | Ganti nama dan foto grup | Nama ditetapkan saat dibuat, tidak bisa diubah. | Nama grup disimpan di doc grup supaya ikut sinkron ke semua anggota. |
| G-F6 | Admin grup | Tidak ada. | Lihat R3. |
| G-F7 | Mention `@semua` | Mention hanya per orang. | Murni konvensi teks seperti mention biasa, tidak ubah wire. |
| G-F8 | Call / video conference grup | Call hanya 1:1. | Sama dengan F9/N2: menunggu call 1:1 stabil dan keputusan TURN. |
| G-F9 | Status pesan dan "Info pesan" ala WhatsApp | Centang dua abu-abu sudah muncul begitu **satu** anggota menerima. Daftar "siapa sudah baca" sudah ada lewat "Dibaca N/M"; daftar "siapa sudah menerima" belum ada. | Lihat §4a. |

### 4a. Model status pesan grup (G-F9)

Disepakati 20-11-2026: status pesan grup mengikuti model WhatsApp.

| Tanda | Arti |
|---|---|
| Centang satu | Pesan sudah keluar dari perangkat pengirim. |
| Centang dua abu-abu | **Semua** anggota lain sudah menerima. |
| Centang biru | **Semua** anggota lain sudah membaca. |

Tiap pesan milik sendiri punya menu **Info pesan** yang berisi dua daftar: **Dibaca oleh** dan
**Terkirim ke**. Anggota yang sudah membaca otomatis dihitung sudah menerima, jadi hanya tampil di
daftar "Dibaca oleh".

Yang sudah ada di kode:
- Receipt `delivered` per pesan per anggota sudah ditulis ke doc grup, dan `crdtHistory()` sudah
  mengumpulkannya per pesan (`receipts[...].delivered`). Data itu hanya belum disimpan ke pesan.
- Aturan centang biru sudah benar (semua anggota lain, `onRead`).
- Popover "Dibaca N/M" (`readerRows`) sudah menampilkan siapa sudah dan belum membaca.

Yang perlu diubah, semuanya di FE dan tanpa ubah wire:
1. Simpan `deliveredBy` per pesan, dari riwayat (`crdtHistory`) maupun event receipt yang datang
   langsung (`onReceiptChange`).
2. Aturan centang dua abu-abu di grup: naik ke `delivered` hanya kalau `deliveredBy ∪ readBy`
   mencakup semua anggota lain. Chat 1:1 tidak berubah (anggota lainnya cuma satu).
3. Popover "Dibaca N/M" diganti menu **Info pesan** dengan dua daftar di atas.

Belum pasti: **jam** baca/terima per anggota. Receipt sekarang hanya menyimpan status
(`delivered`/`read`), bukan waktunya. Perlu dicek apakah daemon menyimpan waktu tulis entri doc;
kalau tidak, menambah waktu ke value receipt berarti mengubah wire dan harus kompatibel dengan peer
lama yang menulis string saja.

Konsekuensi: doc grup tetap tumbuh seiring jumlah pesan × anggota (G-O2). Itu harga dari
informasi "terkirim ke siapa", sama seperti di WhatsApp.

## 5. Rekomendasi urutan

1. **G-F1 file di grup** — paling terasa, memakai jalur yang sudah ada.
2. **G-F2 tambah anggota + G-F4 pesan sistem** — keduanya kecil dan saling melengkapi.
3. **G-O1, G-O3, G-O4, G-F7, G-F9** — optimasi FE murni, `@semua`, dan status pesan ala
   WhatsApp; semuanya tanpa ubah wire.
4. Butuh keputusan dulu: **R1** (penyimpanan grup di node), **R3/G-F6** (admin), **R2**
   (mailbox untuk grup), dan jam baca/terima di G-F9; lalu G-F3 dan G-F5 yang bergantung pada
   admin.

## 6. Yang sudah dikerjakan (20-11-2026)

Ter-push di `0b1457f`. Build bersih, seluruh unit test JS lulus. Uji di browser belum dijalankan.
README DChat sudah dimutakhirkan (kontrak pesan sistem, status ala WhatsApp, file di grup).

| # | Hasil |
|---|---|
| G-F1 | Tombol lampiran, mic, dan drag-drop aktif di grup. Byte dikirim ke tiap anggota lewat jalur 1:1 (maks. 3 paralel); toast menyebut berapa anggota yang menerima saat online atau gagal. |
| G-F2 | Tombol tambah anggota di header grup membuka dialog pilih kontak. "Kirim ulang undangan" pindah ke panel anggota. |
| G-F4 | Pesan sistem tampil di tengah thread ("Kamu menambahkan Ani", "Budi mengeluarkan Cici"), tanpa unread dan tanpa receipt. |
| G-F7 | `@semua` muncul di menu mention grup, disorot di gelembung, dan memicu badge mention di semua anggota. |
| G-F9 | Status ala WhatsApp + Info pesan. Riwayat kini mencatat penerima per pesan dan read kumulatif — sebelumnya pesan lama tidak dihitung dibaca sesudah reload, dan pesan grup jadi biru begitu satu orang membaca. |
| G-O1 | Read receipt berhenti di pesan pertama yang sudah dibaca orang itu. |
| G-O3 | Kunci grup didaftarkan sekali per sesi; cache dikosongkan tiap daemon kembali online karena kernel memegang kunci di memori. Satu kunci baru = daftar ulang semua kunci supaya urutan enkripsi tetap benar. |
| G-O4 | Undangan dan kunci rotasi dikirim paralel (maks. 4). |

Batas yang perlu diketahui:
- Byte file grup ke anggota yang **bukan kontak** pengirim bisa ditolak daemon (pull dan kirim
  blob hanya untuk kontak dikenal). Anggota grup yang tidak saling kontak perlu dicek saat uji.
- Pesan sistem diterima dari anggota mana pun — sama longgarnya dengan aturan keluarkan anggota
  sekarang. Pembatasan ke admin menunggu keputusan R3.

Langkah uji:
1. Grup 3 peer. Kirim foto, dokumen, dan voice; ketiganya tampil di dua peer lain, termasuk
   peer yang offline saat dikirim lalu online.
2. Tambah peer ke-4. Peer lama melihat baris "X menambahkan Y" dan nama Y muncul di panel
   anggota; Y menerima undangan dan bisa membaca riwayat.
3. Kirim pesan. Centang dua abu-abu baru muncul sesudah semua anggota menerima; biru sesudah
   semua membaca. Klik "N/M baca" untuk Info pesan. Reload, statusnya tetap sama.
4. Kirim `@semua`. Semua anggota mendapat badge mention.
5. Keluarkan satu anggota. Baris "X mengeluarkan Y" muncul di anggota yang tersisa.
