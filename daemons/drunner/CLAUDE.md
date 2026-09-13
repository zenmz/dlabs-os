# Bekerja di `daemons/drunner/`

Berkas ini termuat otomatis saat kamu menyentuh folder ini. Arsitektur dan
kontrak unit ada di [`README.md`](README.md) dan
[`docs/00-reference/35-process-runner.md`](../../docs/00-reference/35-process-runner.md).
Isi berkas ini adalah **cara bekerja** di sini, dan hal-hal yang akan membuatmu
tersandung.

---

## Sifat paket ini

Runner mengawasi proses. Konsekuensinya, hampir semua yang salah di sini punya
bentuk yang sama: **sesuatu yang terlihat berjalan padahal tidak, atau berjalan
dua kali.** Nyaris tak ada yang berteriak.

Yang sudah terjadi di sini, semuanya lolos pembacaan kode dan ditemukan hanya
oleh uji atau skrip pembuktian:

| Cacat | Gejalanya |
|---|---|
| `batal` dipakai sebagai penanda "sedang jalan" | unit yang menyerah karena crashloop **tak bisa dihidupkan lagi** dengan tangan — `start` menjawab ok dan tak melakukan apa pun |
| pembaca log menebak rotasi dari ukuran berkas | berkas yang dipotong lalu tumbuh sampai kebetulan seukuran posisi baca lama terlihat seperti tak berubah; barisnya dilewati **tanpa satu galat pun** |
| slug cadangan diambil dari folder induk | tiap dropin rusak di `units.d/` bernama `units.d`, lalu dua di antaranya dilaporkan sebagai **bentrokan slug yang tak pernah ada** |
| satu kolom `unit_state` memikul dua pertanyaan | `stop` menyisipkan baris dengan `dikelola` bawaan 0, dan itu terbaca sebagai "sengaja dilepas operator": `start` sesudah `stop` menjawab ok, tak menjalankan apa pun, dan menyuruh operator mengurus launchd yang tak ada hubungannya |

Kalau kamu menulis kode di sini dan semuanya jalan mulus pada percobaan
pertama, kemungkinan besar kamu belum menguji hal yang benar.

## Kaidah yang sudah dibayar mahal

### 1. Tiap pembuktian butuh kontrol pembandingnya

"Anak ikut mati saat unit dihentikan" akan hijau juga kalau anaknya memang tak
pernah selamat dari kematian induknya — dan yang teruji lalu bukan penjaganya.
Karena itu `stop-group-proof.sh` **membuktikan dulu bahwa fixture-nya berbahaya**
(induk di-TERM sendirian → anaknya tetap hidup) sebelum membuktikan runner
membunuh seluruh grup.

Pola yang sama wajib untuk setiap penjaga baru:

- crashloop → pasangkan unit identik dengan ambang longgar yang **tidak** boleh
  masuk crashloop
- health → pasangkan unit identik dengan tenggang panjang yang **tidak** boleh
  direstart
- pemindai manifest → pasangkan "yang berubah dipasang" dengan "yang **tidak**
  berubah tetap ber-PID sama", dan "manifest rusak sesaat diabaikan" dengan
  "manifest rusak yang **dibiarkan** tetap dilaporkan rusak"
- adopsi → palsukan catatannya, dan tuntut runner **tidak** mengadopsi **dan
  tidak membunuh** prosesnya

### 2. Sabotase harus terpasang, dan runtime dir harus kosong

Dua cara skrip pembuktian di sini pernah berbohong:

- Sabotase yang polanya tak cocok tak mengubah apa pun, `go build` sukses, dan
  skripnya hijau — terbaca persis seperti "penjaganya tak diperlukan". Skrip
  sabotase harus **gagal keras** kalau polanya tak ditemukan.
- Runtime dir yang diwarisi putaran sebelumnya membuat ambang crash-loop
  tercapai pada percobaan pertama. Penghitungnya sengaja dibaca dari riwayat
  **persisten** (penghitung di memori mengulang dari nol tiap runner restart,
  sehingga unit rusak permanen tak pernah dinyatakan crashloop selama
  runner-nya juga gelisah). Panggil `siapkan_rt` di tiap skrip.

Dan urutannya: **commit dulu, baru sabotase.** `git checkout --` memulihkan ke
HEAD, bukan ke keadaan kerja.

### 2b. Pengaman berpintu dua tak bisa dibuktikan dengan mencabut satu

Sabotase pertama atas `Hentikan` mencabut pengiriman sinyal ke process group —
dan `stop-group-proof.sh` tetap **hijau**. Sebabnya bukan skripnya lemah: yang
membunuh anak di kasus itu ternyata **sapuan `SIGKILL` ke grup sesudah induk
mati**, pintu kedua yang tak ikut dicabut. Keduanya memang harus ada (yang
pertama memberi anak kesempatan berhenti rapi, yang kedua menyapu yang
membandel), tapi konsekuensinya: sabotase yang hanya mencabut salah satunya
membuktikan bahwa satunya lagi bekerja — bukan bahwa yang dicabut tak
diperlukan.

Sebelum menyimpulkan "penjaganya tak diperlukan" dari sabotase yang hijau,
telusuri dulu **jalur mana yang sebenarnya menyelamatkan** kasus itu.

Catatan serupa untuk `Ekor.Ulang()`: sabotase yang menjadikannya no-op
memerahkan `go test` tapi TIDAK memerahkan `log-proof.sh`. Itu benar dan bukan
lubang — di skenario skripnya, ukuran berkas kebetulan cukup berbeda sehingga
jaring kedua (perbandingan ukuran di `Baca`) menangkapnya. Yang mengunci
`Ulang()` adalah uji unitnya, bukan skripnya.

### 3. Jangan menyiasati sifat yang tak nyaman

| Merepotkan | Kenapa dipertahankan |
|---|---|
| jeda 15 detik sebelum runner kedua boleh menyala sesudah SIGKILL | proses yang mati mendadak memang tak melepas kunci. Menghapus kunci di uji berarti menguji jalur yang tak pernah dijalani produksi |
| unit yang masih punya plist launchd tidak dijalankan, walau bawaannya "jalan" | plist itulah bahayanya — ia dibaca launchd saat login, dan dua proses berebut satu port tak berteriak. Gerbangnya membaca KEBERADAAN BERKAS, bukan daftar yang diisi tangan: daftar bisa menyimpang dari keadaan berkas tanpa satu galat pun |
| runner berhenti rapi = unit ikut berhenti | keputusan sadar: alternatifnya meninggalkan daemon yatim yang tak terawasi. Harganya, build ulang runner memutus semuanya sesaat — jangan "perbaiki" ini tanpa membaca alasannya di README |
| runner tak pernah menulis plist | dua penulis atas satu berkas berarti tak ada yang berwenang. Pemulihan lewat `daemon:sync` |
| perubahan manifest baru dipasang sesudah bertahan dua pembacaan | editor dan `git checkout` menulis tak-atomik; memasang pembacaan pertama menghentikan daemon sehat karena sepersekian detik berkas yang belum selesai ditulis. Harganya latensi dua tick, dan itu disengaja |
| pemindai memakai polling, bukan fsnotify | yang harus terdeteksi termasuk DIREKTORI PAKET YANG BARU MUNCUL, dan itu menuntut menonton tiap direktori induk — satu fd kqueue per direktori demi menghemat lima glob |
| `drunner` tak punya blok `daemon` di manifestnya | runner yang mengawasi dirinya sendiri: menghentikannya berarti menghentikan yang menghentikan |

### 4. Batas dan pelewatan DILAPORKAN

Sudah ditegakkan, dan jangan dilemahkan: manifest rusak muncul sebagai unit
bertanda `broken` (di PHP ia lenyap diam-diam lalu plist-nya disapu sebagai
yatim); slug bentrok membuat **keduanya** ditahan beserta path kedua
manifestnya; catatan proses yang dibuang dicatat di log; `requires` yang
menunjuk unit tak dikenal dilaporkan; `setara-plist-proof.sh` menuntut HIMPUNAN
slug kedua pembaca sama (bukan cuma irisannya — slug yang hanya dilihat satu
pembaca berarti daemon yang menyala di satu mesin dan tidak di mesin lain), dan
GAGAL kalau nol slug diperiksa.

### 5. Yang mengubah proses masuk sidik; yang tidak, tidak

`Unit.Sidik()` hanya memuat argv, cwd, env. Kebijakan restart, health, dan
rotasi log sengaja di luar — mengubahnya berlaku pada putaran berikutnya tanpa
memutus proses yang sedang sehat. Kalau kamu menambah field yang **menuntut**
proses dijalankan ulang, ia harus masuk sidik; kalau tidak, perubahannya tak
akan pernah berlaku sampai ada yang merestart dengan tangan.

Dan sidiknya harus tak goyah oleh urutan iterasi peta Go — kalau tidak, setiap
`reload` merestart segalanya.

Sebaliknya untuk `temu.Cap`, yang dipakai pemindai: ia HARUS memuat kebijakan
juga. Field yang di luar sidik tetap harus terpasang saat berubah, dan cap yang
buta terhadapnya membuat pemindai tak pernah memuatnya — nilai barunya lalu tak
berlaku sampai ada yang merestart runner dengan tangan. Cap yang goyah punya
gejala kebalikannya: tiap tick terlihat seperti perubahan.

## Loop kerja

```bash
cd daemons/drunner
gofmt -w . && go vet ./... && go test ./... -count=1
go build -o ../../storage/daemons/drunner/drunnerd .

fixture/setara-plist-proof.sh          # read-only, jalankan lebih dulu (butuh PHP)
for s in stop-group adopsi reload pindai crashloop sehat lompat otomatis log urutan doctor; do
  fixture/$s-proof.sh || echo "MERAH: $s"
done
```

Skrip dijalankan **sesudah** build yang exit code-nya diperiksa. Skrip yang
menjalankan binary lama karena build-nya gagal melapor hijau, dan itu terbaca
persis seperti "penjaganya tak diperlukan".

`go test` menyimpan hasil menurut berkas sumber; uji yang membaca berkas lain
butuh `-count=1`.

## Jebakan yang sudah menggigit

| Jebakan | Gejala |
|---|---|
| `grep -q "$pola"` tanpa `-F --` | pola seperti `->` dibaca sebagai opsi grep; skripnya MERAH atas kode yang benar |
| flag sesudah argumen posisional | `flag` Go berhenti pada argumen non-flag: `ambil-alih tidur --root X` mengabaikan `--root` |
| `BASH_SOURCE` di zsh | skrip fixture harus dijalankan dengan `bash`, bukan di-`source` dari shell interaktif |
| `kill -TERM -$PGID` dari skrip uji | di shell non-interaktif, job latar berbagi process group dengan skripnya — kamu membunuh skripmu sendiri |
| menghentikan runner dengan rapi lalu menyabotase catatan proses | penghentian rapi ikut menghapus catatannya; sabotasenya tak pernah terpasang |
| menyangka `kill -STOP` setara sleep mesin | ia membekukan proses tapi TIDAK jam monotonik; sleep macOS membekukan keduanya. Penjaga yang bersandar pada divergensi dinding−monotonik **tak bisa dibuktikan skrip mana pun di sini** — ia merah atas kode yang benar |

## Batas paket ini

Ditulis di README juga, diulang di sini karena mudah dilupakan saat menambah
fitur: `requires` bukan jaminan kesiapan, rotasi copy-truncate bisa kehilangan
baris, proses yang diadopsi dideteksi dengan polling, health cuma membuktikan
pintunya dibuka, pemindai melihat deklarasi dan bukan kode sumber, `doctor` tak
menjalankan apa pun dan tak menilai apakah sebuah jadwal masuk akal, tick jadwal
yang tertinggal dikompres jadi satu run, pergantian DST belum ditangani, dan
belum ada padanan systemd.

Kalau kamu menambah jaminan baru, tambahkan juga batasnya di kedua tempat.
