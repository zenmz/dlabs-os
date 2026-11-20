# Analisa optimasi dan fitur DChat

Tanggal: 20-11-2026.

Status per 20-11-2026: O1, O2, O4, O6, F3, dan N3 sudah dikerjakan (belum di-commit, belum
diuji di browser). Sisanya masih analisa. Rinciannya ada di §6.

Sumber: baca kode `frontend/stores/conversations.svelte.js`, `frontend/service.js`,
`frontend/stores/presence.svelte.js`, `frontend/stores/view.svelte.js`, dan registri temuan
`20261119-temuan-awal-dchat.yml`. Belum ada pengukuran baru di browser; beban di bawah
diperkirakan dari bentuk kodenya.

## 1. Yang masih terbuka dari sesi sebelumnya

| Urusan | Keadaan |
|---|---|
| Call Mac → Windows tertahan "Menghubungkan…" | Fix kandidat ICE terlambat sudah masuk (`9ca2d8c`). Perlu uji dua arah. TURN ditahan sampai ada review. |
| Scroll otomatis saat pesan baru masuk | Sudah di-fix, belum diuji dengan peer sungguhan. |
| Preview dokumen (pdf/docx/xlsx/teks) | Sudah di-fix, belum diuji dengan dokumen sungguhan. |
| Teks status jam pesan antre | Usulan: "Tersimpan, akan dikirim saat X online". Belum dijawab. |

## 2. Optimasi

Riwayat penuh tiap percakapan disimpan di memori, dan tiap event mengubah array itu.
Render sudah dibatasi 60 pesan (`lib/window.js`). Yang belum dibatasi adalah kerja per event,
yang sebanding dengan panjang riwayat.

### O1. Tiap pesan masuk mengurutkan ulang dan menyalin seluruh riwayat — prioritas tinggi

`applyMsg()` mencari pesan lama dengan `list.find` (linear), lalu `list.push` + `list.sort`
seluruh array, lalu `bump()` menyalin array ke `messages = [...list]`. Reaksi, receipt, dan
status juga memanggil `bump()`.

Di keadaan normal ini tidak terasa. Yang berat adalah **catch-up sync**: begitu peer kembali
online, ratusan event `msg:`/`react:`/`receipt:` datang beruntun. Untuk thread 2.000 pesan,
tiap event = satu sort + satu salinan 2.000 elemen, dan tiap salinan membuat `threadRows()`
dihitung ulang. Totalnya kuadratik terhadap jumlah event.

Arah perbaikan:
- Index `Map` per topic dengan kunci `author:ts`, jadi cari pesan cukup O(1).
- Sisipkan pesan di posisi yang benar (binary search), bukan push + sort. Kasus paling umum
  (pesan terbaru) cukup append.
- Satukan `bump()` dalam satu microtask: banyak event di satu tick jadi satu salinan.

### O2. `onResync()` membandingkan tiap pesan dengan seluruh daftar

Per pesan riwayat ada `list.some(...)` ke seluruh daftar, jadi O(n×m) per topic, dan semua
topic diproses berurutan. Index dari O1 langsung menyelesaikan ini.

### O3. Boot memuat seluruh riwayat semua percakapan sekaligus

`joinAllKnown()` menjalankan `crdtHistory()` untuk **semua** percakapan lewat `Promise.all`
tanpa batas paralel. Tiap panggilan mengambil seluruh entri doc lalu mem-fold-nya, padahal
sidebar cuma butuh pesan terakhir dan jumlah belum dibaca. `surfaceOfflineDocs()` juga
mengambil riwayat penuh tiap doc yang belum dikenal, hanya untuk tahu siapa penulisnya.

Arah perbaikan, dari yang paling murah:
1. Batasi paralel (mis. 4 sekaligus), dahulukan percakapan teratas sidebar.
2. Join tetap semua (supaya pesan masuk), tapi riwayat penuh baru dimuat saat percakapan
   dibuka. Sidebar memakai ringkasan.
3. Ringkasan per topic butuh dukungan kernel yang tetap buta-domain, misalnya
   `entries({prefix})` atau ambil kunci saja tanpa value. Perlu dibahas dengan pemilik kernel.

### O4. `touchMeta()` menyalin seluruh `convMeta` tiap pesan

Tiap pesan masuk membuat objek `convMeta` baru, lalu `convList` di-derive dan diurutkan
ulang. Saat catch-up, sidebar dihitung ulang ratusan kali. Ikut beres dengan batching O1.

### O5. Receipt `delivered` dikirim satu per pesan

Tiap pesan dari orang lain yang tidak sedang dilihat memicu `svc.markDelivered()` sendiri.
Catch-up 300 pesan berarti 300 request ke daemon dan 300 key `receipt:` di doc. `read` sudah
kumulatif (satu per penulis), `delivered` belum.

Kontrak wire menetapkan `delivered` cocok per `server_ts` persis, jadi mengubahnya jadi
kumulatif menyentuh peer lain. Pilihan aman: tetap per pesan, tapi dikirim berkelompok di FE.
Perlu dicek dulu apakah daemon bisa menulis beberapa key sekaligus.

### O6. Pesan sendiri dicocokkan lewat teks (bug kecil)

`applyMsg()` mencocokkan pesan optimistik dengan echo daemon berdasarkan **teks**. Kalau user
mengirim teks sama dua kali beruntun ("ok", "ok"), echo kedua bisa dipasangkan ke pesan yang
salah. Lebih aman dicocokkan dengan `server_ts` yang sudah dikembalikan `svc.send()`.

## 3. Fitur yang belum ada

"Ubah wire" berarti menyentuh kontrak doc yang dipakai peer lain, jadi butuh rancangan
kompatibilitas mundur.

| # | Fitur | Keadaan sekarang | Ubah wire? |
|---|---|---|---|
| F1 | Kirim file, foto, voice di **grup** | `sendFile`/`sendVoice` langsung berhenti kalau bukan 1:1. Grup cuma bisa teks. | Ringan: byte dikirim ke tiap anggota, metadata `file` di doc grup sudah bisa dipakai. |
| F2 | Hapus pesan untuk semua | `onChange` sengaja mengabaikan penghapusan `msg:`. | Ya: penanda `deleted` di value pesan; peer lama tetap menampilkan teks lama. |
| F3 | Draft per percakapan | Draft satu untuk semua, dikosongkan saat pindah percakapan. Ketikan yang belum terkirim hilang. | Tidak, cukup FE. |
| F4 | Teruskan (forward) pesan/file | Belum ada. | Tidak, kirim ulang sebagai pesan baru. |
| F5 | Cari lintas percakapan | Pencarian cuma di thread yang terbuka. | Tidak. Terkait O3. |
| F6 | Tambah kontak lewat QR | README mencatat belum ada. Endpoint_id 64-hex merepotkan diketik. | Tidak. |
| F7 | Foto profil | Ditunda di temuan 19-11; menyentuh direktori kontak di kernel. | Ya, di direktori kontak. |
| F8 | Indikator "sedang mengetik" | Belum ada. Tidak boleh lewat doc (jadi riwayat permanen). | Butuh kanal sinyal sementara; cek dulu yang tersedia di `ctx.p2p`. |
| F9 | Call grup | Call hanya 1:1, masih beta. | Ya. Tunggu call 1:1 stabil dan keputusan TURN. |

## 4. Catatan pemilik workspace (20-11-2026)

Enam usulan dari pemilik workspace, sudah dicocokkan ke kode yang ada.

| # | Usulan | Yang sudah ada di kode | Yang kurang |
|---|---|---|---|
| N1 | Widget chat AI terhubung ke DProject, supaya AI bisa membaca dan mengisi data DProject | Widget `AiChat` sudah memakai MCP. Tool yang tersedia: tool inti `app/Mcp/Tools/` (desktop, P2P, workflow, dan `Task*` untuk to-do workspace `WorkspaceTask`) plus tool widget sendiri (`AskPeerAgent`, `GetDesktopContext`, `Recall`). | DProject belum menyediakan satu pun tool MCP. Arah: DProject mendaftarkan tool-nya sendiri (mis. daftar project, buat/ubah task, isi progres) lewat registri, karena inti tidak boleh bergantung ke paket (ADR-003/016). Ini pekerjaan di repo DProject dan widget AiChat, bukan DChat. |
| N2 | Share screen dan video conference | Share screen 1:1 **sudah ada** (beta): `CallPanel` punya mode `screen` lewat `getDisplayMedia`. Video call 1:1 juga sudah ada. | Video conference (lebih dari dua orang) belum ada — sama dengan F9. WebRTC mesh cukup untuk 3–4 orang; lebih dari itu butuh server media (SFU), yang bertentangan dengan arah tanpa server. Perlu keputusan batas peserta. Bergantung pada call 1:1 stabil dan keputusan TURN. |
| N3 | Saat call atau VC, halaman chat tidak bisa dilihat | Terkonfirmasi dari kode: `CallPanel` dipasang `position: absolute; inset: 0` di atas area chat, jadi seluruh thread tertutup. PiP (`PipCall`) sudah ada, tapi hanya muncul saat window DChat kehilangan fokus. | Arah: tombol "perkecil" di panel call yang memindahkan video ke PiP (atau panel samping) selama window tetap aktif, supaya user bisa membaca dan membalas chat sambil call. Cukup FE, tanpa ubah wire. Paling murah di antara keenamnya. |
| N4 | AI asisten untuk membantu membalas chat | Sudah ada **delegate AI** ("balas saat aku away", `identity.delegateEnabled`, pesan bertanda `origin: ai_proxy`). Itu membalas otomatis atas nama user. | Belum ada mode **saran balasan**: AI menyusun draft di composer, user yang memutuskan kirim. Bisa memakai jalur AI yang sama dengan delegate. Perlu dicek dulu bagaimana delegate memanggil AI dan apakah isi percakapan terenkripsi boleh dikirim ke penyedia AI. |
| N5 | Jadwal meet: buat jadwal meeting dengan menyertakan … | Belum ada. | Catatan aslinya terpotong di "dengan menyertakan" — perlu dilengkapi. Bentuk yang masuk akal: kartu undangan meet (judul, waktu, peserta) dikirim sebagai pesan 1:1/grup — pola kartu (`lib/card.js`) dan undangan grup sudah ada, jadi tidak butuh protokol baru. Pengingat sebelum mulai, lalu tombol "Gabung" membuka call. |
| N6 | Remote desktop / remote DLabsOS | Belum ada. Share screen hanya satu arah (lihat saja). | Dua tingkat: (a) remote **desktop OS** — kirim input mouse/keyboard, butuh agen native di mesin tujuan karena browser tidak bisa mengendalikan OS; (b) remote **DLabsOS** — membuka desktop DLabsOS node lain lewat P2P, lebih dekat dengan arsitektur sekarang. Keduanya menyangkut izin dan keamanan, jadi perlu keputusan arsitektur (ADR) sebelum dirancang. |

## 5. Rekomendasi urutan

1. **Tuntaskan uji yang tertunda** (call dua arah, scroll, preview). Murah, dan menentukan
   apakah TURN memang perlu.
2. **O1 + O2 + O4 + O6** dalam satu pekerjaan: semuanya di `conversations.svelte.js`, tanpa
   ubah wire, dan bisa ditutup unit test seperti `history.test.js`.
3. **N3 chat tetap terlihat saat call** dan **F3 draft per percakapan**: kecil, langsung
   terasa, tanpa ubah wire.
4. **F1 file di grup**: celah fitur paling besar dibanding aplikasi chat umumnya.
5. **N4 saran balasan AI** dan **N5 jadwal meet**: memakai pola yang sudah ada (delegate AI,
   kartu pesan).
6. **N1 AI ↔ DProject**: dikerjakan di repo DProject dan widget AiChat, terpisah dari DChat.
7. Butuh keputusan dulu: O3, O5, fitur yang ubah wire, **N2 video conference** (batas peserta,
   TURN), dan **N6 remote desktop** (ADR soal izin dan keamanan).

## 6. Yang sudah dikerjakan (20-11-2026)

Belum di-commit. Build bersih, seluruh unit test JS lulus. Uji di browser belum dijalankan.

### Optimasi pesan masuk (O1, O2, O4, O6)

Semua di `frontend/stores/conversations.svelte.js`, dengan fungsi murni baru di
`frontend/lib/thread.js` (ditutup `lib/__tests__/thread.test.js`). Kontrak wire tidak berubah.

- Tiap percakapan punya index `author:server_ts` → pesan. Pencarian pesan untuk edit, reaksi,
  receipt, ACK mailbox, dan resync tidak lagi menelusuri seluruh daftar.
- Pesan baru disisipkan langsung di posisinya. Urutan untuk timestamp yang sama tetap seperti
  sort lama.
- Salinan thread aktif dan `convMeta` digabung per tick. Ratusan event saat catch-up jadi satu
  render.
- Echo pesan sendiri dicocokkan dulu lewat `server_ts`. Teks hanya jadi cadangan, dan pesan
  gagal baru dipilih kalau tidak ada pesan hidup yang cocok. Kirim ulang teks yang sama tidak
  lagi menempel ke gelembung yang gagal.

### Draft per percakapan (F3)

`frontend/stores/view.svelte.js` + `frontend/lib/drafts.js` (ditutup `drafts.test.js`).
Ketikan dan mention yang belum terkirim disimpan per percakapan di localStorage
(`dchatv2.drafts.<endpoint_id>`). Pindah percakapan atau reload tidak menghapusnya. Selama
mode edit, isi composer tidak menimpa draft; sesudah edit selesai atau batal, draft kembali.

### Chat tetap terlihat saat call (N3)

Panel call punya tombol **Perkecil** saat panggilan aktif. Panel berubah jadi strip di atas
thread (nama, durasi, mikrofon, kamera, tutup), jadi chat bisa dibaca dan dibalas. Untuk video
dan share screen, video lawan muncul di PiP mengambang; klik PiP atau tombol **Perbesar** di
strip untuk kembali ke tampilan penuh. Elemen video tetap terpasang (hanya digeser keluar
layar), jadi audio tidak putus. Kalau panggilan gagal atau berakhir, panel penuh muncul lagi.

### Langkah uji yang dibutuhkan

1. Dua peer chat 1:1. Matikan satu peer, kirim ±50 pesan + reaksi dari peer lain, lalu nyalakan
   lagi. Pesan, urutan, reaksi, dan status harus sama seperti sebelum perubahan.
2. Kirim "ok" dua kali beruntun. Keduanya tampil sebagai dua gelembung dengan status masing-masing.
3. Ketik draft di percakapan A, pindah ke B, kembali ke A, lalu reload. Draft A masih ada.
   Edit pesan lalu batal: draft A kembali.
4. Video call, klik Perkecil. Chat terlihat, suara tetap jalan, video di PiP. Klik Perbesar.
   Ulangi dengan panggilan suara (tanpa PiP) dan share screen.
