#!/bin/bash
# Regresi LIFECYCLE DChat — kategori B/C/D/E/G/H di plugins/DChat/docs/skenario-uji-dchat.yml.
# Saudara dari dchat-transport-e2e.sh: skrip itu menjawab "apakah byte-nya menyeberang", skrip
# ini menjawab "apakah percakapannya SELAMAT" ketika ada yang mati, putus, restart, atau
# mengirim dua kali lewat dua jalur.
#
# APA YANG SKRIP INI TIDAK UJI — sama tegasnya dengan yang diuji:
#   · UI DChat sama sekali tak disentuh. Tak ada Svelte, tak ada browser, tak ada render.
#     Yang dibuktikan di sini lantai tempat UI berdiri. Kalau bagian ini hijau tapi user
#     tetap melihat pesan dobel, cacatnya di fold/render — bukan di sini.
#   · Urutan TAMPILAN. Kernel tak punya opini soal urutan: `msg:{author}:{ts}` adalah kunci
#     buram baginya, dan ts berasal dari jam PENULIS. Yang bisa dibuktikan di sini cuma
#     "ts-nya sampai apa adanya, tak dipelintir". Pengurutannya milik `crdtHistory()` di
#     resources/js/plugins/dchat/service.js, dijaga `npm run test:js` — lihat bagian `skew`.
#   · Enkripsi. Value ditulis polos supaya asersinya bisa membaca isinya. Jalur terenkripsi
#     punya penjaganya sendiri (groupkeys.test.js + dchat-group-rotation-*.sh).
#
# Pakai:
#   bash plugins/DChat/harness/dchat-lifecycle-e2e.sh                 # semua bagian (~25 menit)
#   bash plugins/DChat/harness/dchat-lifecycle-e2e.sh --only=urutan
#     bagian: urutan | serempak | keduanya-mati | boot-tertunda | tutup-cepat
#             | flap | pulih | skew | dual-carry | dedupe | reaksi-cabut
#             | putmany | lupakan-topic
#
# MEMBUKTIKAN UJINYA MENGUJI SESUATU — wajib, bukan opsional:
#   Uji yang tak pernah bisa merah cuma menghasilkan rasa aman. Tiap bagian punya sabotase
#   yang mematikan PERSIS mekanisme yang sedang diuji:
#     PALSU=urutan        bash ... --only=urutan        → harus MERAH (10 pesan tak dikirim)
#     PALSU=serempak      bash ... --only=serempak      → harus MERAH (B tak menulis)
#     PALSU=keduanya-mati bash ... --only=keduanya-mati → harus MERAH (docs dihapus saat mati)
#     PALSU=boot-tertunda bash ... --only=boot-tertunda → harus MERAH (titipan tak dikirim)
#     PALSU=tutup-cepat   bash ... --only=tutup-cepat   → harus MERAH (outbox dihapus saat mati)
#   Khusus `tutup-cepat` ada bukti merah yang lebih baik dari sabotase, karena cacatnya NYATA
#   dan pernah hidup di kernel: jalankan dgn image sebelum perbaikan durabilitas outbox —
#     IMG=p2pd:outbox-lama bash ... --only=tutup-cepat  → MERAH (titipan hilang permanen)
#     IMG=p2pd:lv          bash ... --only=tutup-cepat  → HIJAU
#     PALSU=flap          bash ... --only=flap          → harus MERAH (tak pernah disambung lagi)
#     PALSU=pulih         bash ... --only=pulih         → sda
#     PALSU=skew          bash ... --only=skew          → harus MERAH (ts dipelintir saat tulis)
#     PALSU=dual-carry    bash ... --only=dual-carry    → harus MERAH (ts jalur kedua digeser,
#                                                        jadi idempotensinya patah → 2 kunci)
#     PALSU=dedupe        bash ... --only=dedupe        → harus MERAH (id dibedakan tiap kirim)
#     PALSU=reaksi-cabut  bash ... --only=reaksi-cabut  → harus MERAH (cabutan tak dikirim)
#     PALSU=putmany       bash ... --only=putmany       → harus MERAH (entries dikosongkan)
#     PALSU=lupakan-topic bash ... --only=lupakan-topic → harus MERAH (forget tak dipanggil)
#   TIDAK ADA bagian untuk balapan `forget` × `join` (R3-1, 2026-08-20), dan itu keputusan
#   sadar, bukan kelalaian — alasannya ditulis di sini supaya tak ada yang menambahkannya lagi
#   tanpa membaca. Bagian seperti itu SUDAH DICOBA dan DICABUT karena TAK BISA MEMBEDAKAN:
#   dijalankan pada kernel SEBELUM perbaikan ia LULUS 2/2, pada kernel SESUDAH perbaikan ia
#   GAGAL 1/2 — kebalikan dari yang seharusnya.
#   Sebabnya struktural. Cacatnya menuntut `forget` mendarat di jendela sempit antara
#   pencabutan gerbang dan penyisipan entri `topics` oleh `ensure_subscribed`. Kalau ia
#   mendarat SESUDAH penyisipan itu — yang jauh lebih mungkin, karena `catch_up_with` menahan
#   await paling lama — langganannya dicabut dan readernya dibatalkan, sehingga BAIK versi lama
#   MAUPUN versi baru sama-sama tak menerima pesan sampai tick resubscribe 5 menit. Dari luar,
#   "tergerbang" dan "tak tersubscribe" terlihat identik: pesan tak mendarat. Membedakannya
#   butuh kait uji di dalam kernel, bukan permintaan HTTP.
#   Jadi R3-1 bersandar pada review kode + penalaran, dan itu dinyatakan apa adanya di
#   sini alih-alih dibungkus jadi bagian uji hijau. Meninggalkan
#   bagian hijau yang tak membedakan apa pun jauh lebih buruk daripada tak punya bagian sama
#   sekali.
#   Dua bagian terakhir menguji endpoint yang BARU ada 2026-08-20, jadi bukti merah terbaiknya
#   bukan sabotase melainkan kernel sebelum endpointnya ada — keduanya menjawab 404:
#     IMG=p2pd:lama bash ... --only=putmany        → MERAH
#     IMG=p2pd:lama bash ... --only=lupakan-topic  → MERAH
#   Sabotase SELALU dicetak di kepala bagian, supaya keluaran merah tak pernah salah dibaca
#   sebagai regresi produk.
#
# Prasyarat (sekali):
#   docker --context kemenpora-dev build -t p2pd:lv -f daemons/p2p/Dockerfile daemons/p2p
# Skrip ini menyalakan/mematikan containernya sendiri + membuka tunnel SSH-nya sendiri.
# Port & nama container SENGAJA berbeda dari dchat-transport-e2e.sh (13151+ vs 13141+,
# lcpeer-* vs lvpeer-*) supaya keduanya bisa jalan berbarengan tanpa saling membunuh.
#
# CATATAN --allow-origin: JANGAN isi '*' — tower-http panic saat boot dan daemon mati
# sebelum melayani apa pun (pelajaran 2026-08-15).
set -uo pipefail

DK="docker --context kemenpora-dev"
HOST=root@72.62.122.22
IMG="${IMG:-p2pd:lv}"
NET=lcdiag
CA=lcpeer-a; CB=lcpeer-b
A=http://127.0.0.1:13151
B=http://127.0.0.1:13152
ONLY="${1:---only=semua}"; ONLY="${ONLY#--only=}"
PALSU="${PALSU:-}"
LULUS=0; GAGAL=0

ok()  { echo "  ✓ $1"; LULUS=$((LULUS+1)); }
bad() { echo "  ✗ $1"; GAGAL=$((GAGAL+1)); }
run() { case "$ONLY" in semua|"$1") return 0;; *) return 1;; esac; }
# Sabotase aktif untuk bagian ini? Dipakai sbg `sabot && <langkah-yang-dirusak>`.
sabot() { [ "$PALSU" = "$1" ]; }
lapor_sabot() { sabot "$1" && echo "  ⚠ SABOTASE AKTIF (PALSU=$1) — bagian ini HARUS merah"; return 0; }

# Helper JSON sebagai file .py terpisah, BUKAN `python3 -c` ber-f-string di dalam string bash:
# kutipan yang ter-escape gagal diam-diam, keluarannya string kosong, dan asersinya melaporkan
# GAGAL untuk produk yang benar (pelajaran mahal 2026-08-15).
PYQ=$(mktemp); cat > "$PYQ" <<'PY'
import sys, json
expr = sys.argv[1]
try:
    d = json.load(sys.stdin)
except Exception:
    print(""); sys.exit(0)
print(eval(expr))
PY
q() { python3 "$PYQ" "$1"; }

cleanup() { rm -f "$PYQ" "$PYPUT" /tmp/dlc_*; }
trap cleanup EXIT

# GOTCHA yang menggigit saat skrip ini pertama ditulis: field `value` di /docs/put bertipe
# STRING, bukan objek. Mengirim `"value":{"text":"halo"}` dijawab 400 "invalid type: map,
# expected a string" — dan karena keluaran curl-nya dibuang ke /dev/null, kegagalannya SENYAP:
# yang terlihat cuma "B punya 0 dari 60 pesan", seolah gossip yang rusak. Body-nya kini
# disusun python (nol quoting bash) dan galatnya tak pernah tertelan lagi.
PYPUT=$(mktemp); cat > "$PYPUT" <<'PYP'
import sys, json
topic, key, value = sys.argv[1], sys.argv[2], sys.argv[3]
sys.stdout.write(json.dumps({"topic": topic, "key": key, "value": value}))
PYP
put() {  # $1=url $2=topic $3=key $4=value (teks polos; di-JSON-kan di sini)
  local r
  # Berkas body WAJIB unik per pemanggil: bagian `serempak` menjalankan dua penulis di
  # subshell paralel, dan versi pertama memakai satu nama tetap — keduanya menimpa berkas
  # yang sama, curl membaca file separuh, dan daemon menjawab "EOF while parsing". Yang
  # terlihat di keluaran: "tak konvergen 36 vs 80", seolah CRDT-nya yang kehilangan tulisan.
  # $BASHPID TAK ADA di bash 3.2 (bawaan macOS) — dengan `set -u` ia bukan cuma kosong,
  # melainkan membunuh fungsinya, jadi SETIAP put gagal dan keluarannya berbunyi
  # "tak konvergen A=0 B=0" seolah gossip yang mati total. mktemp aman di kedua versi.
  local bd; bd=$(mktemp "/tmp/dlc_put.XXXXXX")
  python3 "$PYPUT" "$2" "$3" "$4" > "$bd"
  r=$(curl -s -XPOST "$1/docs/put" -H 'content-type: application/json' --data-binary @"$bd"); rm -f "$bd"
  case "$r" in *'"ok":true'*) return 0;; *) echo "  ! put gagal: $r" >&2; return 1;; esac
}
kunci_n() {  # $1=url $2=topic $3=prefix → berapa kunci berprefix itu
  curl -s "$1/docs/entries?topic=$2" | q 'sum(1 for k in d.get("entries",{}) if k.startswith("'$3'"))'
}
kunci_set() {  # $1=url $2=topic $3=prefix → daftar kunci terurut, satu per baris
  curl -s "$1/docs/entries?topic=$2" | q '"\n".join(sorted(k for k in d.get("entries",{}) if k.startswith("'$3'")))'
}
sehat() { [ "$(curl -s --max-time 10 "$1/healthz")" = "ok" ]; }
tunggu_sehat() { local i; for i in $(seq 1 "${2:-60}"); do sehat "$1" && return 0; sleep 1; done; return 1; }
# Identitas WAJIB dicek ulang sesudah tiap mati-hidup: kalau endpoint_id berubah, container
# yang hidup bukan container yang tadi diuji dan seluruh asersi sesudahnya tak sah.
sama_id() { [ "$(curl -s "$1/identity" | q 'd["endpoint_id"]')" = "$2" ]; }

echo "== Siapkan 2 peer di VPS (image $IMG) =="
$DK network create $NET >/dev/null 2>&1
$DK rm -f $CA $CB >/dev/null 2>&1
i=0
for c in $CA $CB; do
  $DK run -d --name "$c" --network $NET -p 127.0.0.1:$((13151 + i)):3040 \
    -e RUST_LOG="${RUST_LOG_P2PD:-info}" \
    -e P2P_LIVENESS_TTL_MS=60000 -e P2P_LIVENESS_GRACE_MS=30000 -e P2P_LIVENESS_FAIL_STREAK=2 \
    "$IMG" --addr 0.0.0.0:3040 --identity /data/identity.key \
    --allow-origin http://localhost:5758 >/dev/null
  i=$((i + 1))
done
# Tunnel lama wajib mati dulu — kalau tidak, ssh gagal bind dan seluruh skrip mati di sini.
pkill -f "13151:127.0.0.1:13151" 2>/dev/null; sleep 1
ssh -f -N -o ExitOnForwardFailure=yes -L 13151:127.0.0.1:13151 -L 13152:127.0.0.1:13152 $HOST || exit 1
sleep 8

AID=$(curl -s $A/identity | q 'd["endpoint_id"]')
BID=$(curl -s $B/identity | q 'd["endpoint_id"]')
[ -n "$AID" ] && [ -n "$BID" ] || { echo "daemon tak menjawab lewat tunnel"; exit 1; }
echo "  A=${AID:0:12}…  B=${BID:0:12}…"

# Topic 1:1 ala DChat = sha256 pasangan endpoint_id TERURUT, DIGABUNG DENGAN ':' — persis
# `topicFor()` di resources/js/plugins/dchat/lib/topic.js.
# Pemisah ':' itu bukan detail kosmetik: versi pertama skrip ini (dan dchat-transport-e2e.sh
# yang ia tiru) menggabung tanpa pemisah sambil MENGAKU memakai derivasi DChat. Hasilnya tetap
# topic yang sah dan ujinya tetap hijau — kedua sisi memakai rumus yang sama — tapi ia menguji
# topic yang TAK PERNAH dipakai DChat, jadi klaim "persis dipakai DChat" itu bohong. Ketahuan
# 2026-08-20 saat membaca doc percakapan browser sungguhan lewat topic hasil rumus ini:
# 0 entri, padahal layarnya memuat lima pesan.
TOPIC=$(python3 -c "
import hashlib; ids=sorted(['$AID','$BID'])
print(hashlib.sha256(':'.join(ids).encode()).hexdigest())")
gabung() {
  curl -s -XPOST $A/docs -H 'content-type: application/json' -d "{\"topic\":\"$1\",\"members\":[\"$BID\"]}" >/dev/null
  curl -s -XPOST $B/docs -H 'content-type: application/json' -d "{\"topic\":\"$1\",\"members\":[\"$AID\"]}" >/dev/null
}
# Tiap bagian memakai topic SENDIRI (turunan nama bagian). Kalau semua menumpang satu topic,
# entri bagian sebelumnya ikut terhitung dan asersi "tepat N kunci" jadi bohong — dan lebih
# buruk: snapshot Automerge-nya membesar terus, jadi bagian belakang diuji pada kondisi yang
# tak sama dengan bagian depan.
topic_bagian() { python3 -c "
import hashlib; print(hashlib.sha256(('$TOPIC-'+'$1').encode()).hexdigest())"; }

# ---------------------------------------------------------------- urutan
if run urutan; then
echo
echo "== URUTAN: kirim beruntun cepat → tak ada yang hilang, tak ada yang dobel =="
lapor_sabot urutan
# Skenario `online-kirim-cepat-berurutan`. Yang diburu bukan "sampai atau tidak" (catch-up
# selalu menambal) melainkan KEHILANGAN DI TENGAH: tiap put menyiarkan snapshot Automerge
# PENUH, jadi kiriman beruntun saling menimpa di kabel. Kalau merge-nya keliru, yang hilang
# justru pesan tengah — dan tak ada satu pun error yang muncul.
N="${N_BURST:-200}"
TU=$(topic_bagian urutan); gabung "$TU"; sleep 10
BASE=$(date +%s000)
LEBAR=$(( N / 10 )); [ "$LEBAR" -lt 1 ] && LEBAR=1
LUBANG=$(( N / 2 ))
sabot urutan && echo "  · lubang sabotase: pesan $LUBANG..$((LUBANG + LEBAR - 1)) dari $N tak dikirim"
KIRIM=0
for n in $(seq 1 "$N"); do
  # Sabotase: sepuluh pesan di TENGAH tak pernah dikirim. Bukan sepuluh terakhir — kehilangan
  # di ekor bisa tertutup "belum sempat sampai", kehilangan di tengah tak punya alasan itu.
  # Rentangnya RELATIF terhadap N. Versi pertama mematok 90..99 dan diam-diam tak menyentuh
  # apa pun saat N_BURST=60 — sabotasenya sendiri lolos hijau, persis cacat yang bagian ini
  # ada untuk menangkap.
  if sabot urutan && [ "$n" -ge "$LUBANG" ] && [ "$n" -lt "$((LUBANG + LEBAR))" ]; then continue; fi
  put $A "$TU" "msg:$AID:$((BASE + n))" "{\"text\":\"b$n\"}"
  KIRIM=$((KIRIM + 1))
done
echo "  · $KIRIM pesan terkirim tanpa jeda; menunggu konvergensi"
GOT=0
for i in $(seq 1 60); do
  GOT=$(kunci_n $B "$TU" "msg:")
  [ "${GOT:-0}" -ge "$N" ] 2>/dev/null && break
  sleep 2
done
[ "$GOT" = "$N" ] && ok "B punya tepat $N pesan (nol hilang, nol dobel)" \
  || bad "B punya $GOT dari $N pesan"
# Asersi kedua yang tak bisa dipalsukan hitungan: himpunan KUNCI-nya harus identik, bukan
# cuma jumlahnya. Jumlah sama dengan isi berbeda adalah mode gagal yang paling mungkin lolos.
kunci_set $A "$TU" "msg:" > /tmp/dlc_a.log
kunci_set $B "$TU" "msg:" > /tmp/dlc_b.log
# "Dua himpunan kosong itu identik" — dan pada percobaan pertama skrip ini asersi tsb LULUS
# untuk nol pesan yang benar-benar terkirim. Kekosongan wajib divonis gagal lebih dulu.
NKA=$(grep -c . /tmp/dlc_a.log)
if [ "$NKA" = "0" ]; then
  bad "A sendiri tak punya satu pun kunci — perbandingan himpunan tak menguji apa pun"
elif diff -q /tmp/dlc_a.log /tmp/dlc_b.log >/dev/null; then
  ok "himpunan kunci A dan B identik & tak kosong ($NKA kunci)"
else
  bad "kunci A dan B berbeda: $(diff /tmp/dlc_a.log /tmp/dlc_b.log | head -3 | tr '\n' ' ')"
fi
fi

# ---------------------------------------------------------------- serempak
if run serempak; then
echo
echo "== SEREMPAK: dua penulis bersamaan → konvergen, tak ada yang menang-menghapus =="
lapor_sabot serempak
# Skenario `online-dua-arah-serempak`. Bahaya khasnya: snapshot penuh yang saling menimpa.
# Kalau merge-nya sebenarnya "yang terakhir menang", tulisan salah satu pihak lenyap total —
# dan karena kedua pihak melihat tulisannya SENDIRI, tak ada yang merasa kehilangan.
M="${N_SEREMPAK:-100}"
TS=$(topic_bagian serempak); gabung "$TS"; sleep 10
BASE=$(date +%s000)
( for n in $(seq 1 "$M"); do put $A "$TS" "msg:$AID:$((BASE + n))" "{\"text\":\"a$n\"}"; done ) &
PA=$!
( sabot serempak || for n in $(seq 1 "$M"); do put $B "$TS" "msg:$BID:$((BASE + n))" "{\"text\":\"b$n\"}"; done ) &
PB=$!
wait $PA $PB
echo "  · kedua sisi selesai menulis; menunggu konvergensi"
for i in $(seq 1 60); do
  NA=$(kunci_n $A "$TS" "msg:"); NB=$(kunci_n $B "$TS" "msg:")
  [ "${NA:-0}" = "$((M * 2))" ] && [ "${NB:-0}" = "$((M * 2))" ] && break
  sleep 2
done
[ "${NA:-0}" = "$((M * 2))" ] && [ "${NB:-0}" = "$((M * 2))" ] \
  && ok "kedua sisi punya $((M * 2)) pesan (nol tulisan yang tertimpa)" \
  || bad "tak konvergen (A=$NA B=$NB, seharusnya $((M * 2)))"
kunci_set $A "$TS" "msg:" > /tmp/dlc_a.log
kunci_set $B "$TS" "msg:" > /tmp/dlc_b.log
NKA=$(grep -c . /tmp/dlc_a.log)
[ "$NKA" != "0" ] && diff -q /tmp/dlc_a.log /tmp/dlc_b.log >/dev/null \
  && ok "himpunan kunci kedua sisi identik & tak kosong ($NKA kunci)" \
  || bad "himpunan kunci berbeda/kosong ($(grep -c . /tmp/dlc_a.log) vs $(grep -c . /tmp/dlc_b.log))"
fi

# ---------------------------------------------------------------- keduanya-mati
if run keduanya-mati; then
echo
echo "== KEDUANYA MATI: dua peer mati lalu keduanya kembali → konvergen tanpa kehilangan =="
lapor_sabot keduanya-mati
# Skenario `offline-keduanya-mati`. Yang diuji: riwayat itu DISK, bukan memori, dan langganan
# topic ter-establish ulang sendiri sesudah boot. Kalau salah satunya cuma di memori, gejalanya
# baru muncul setelah restart — jauh dari sebabnya.
TM=$(topic_bagian mati); gabung "$TM"; sleep 10
BASE=$(date +%s000)
for n in 1 2 3; do put $A "$TM" "msg:$AID:$((BASE + n))" "{\"text\":\"pra$n\"}"; done
for n in 1 2 3; do put $B "$TM" "msg:$BID:$((BASE + n))" "{\"text\":\"prb$n\"}"; done
sleep 12
SEBELUM=$(kunci_n $A "$TM" "msg:")
$DK stop $CA $CB >/dev/null 2>&1
sabot keduanya-mati && { $DK start $CA >/dev/null 2>&1; sleep 5; $DK exec $CA sh -c 'rm -rf /data/docs' >/dev/null 2>&1; $DK stop $CA >/dev/null 2>&1; }
sleep 5
$DK start $CA $CB >/dev/null 2>&1
tunggu_sehat $A 90 && tunggu_sehat $B 90 || bad "salah satu peer tak pernah sehat lagi sesudah boot"
sama_id $A "$AID" && sama_id $B "$BID" \
  && ok "identitas kedua peer bertahan lintas restart (identity.key persist)" \
  || bad "endpoint_id berubah sesudah restart — asersi berikutnya tak sah"
SESUDAH=0
for i in $(seq 1 45); do
  SESUDAH=$(kunci_n $A "$TM" "msg:")
  [ "${SESUDAH:-0}" -ge "${SEBELUM:-0}" ] 2>/dev/null && [ "${SESUDAH:-0}" -gt 0 ] && break
  sleep 2
done
[ "${SESUDAH:-0}" = "${SEBELUM:-0}" ] && [ "${SEBELUM:-0}" = "6" ] \
  && ok "riwayat 6 pesan utuh sesudah kedua peer mati-hidup" \
  || bad "riwayat berubah (sebelum=$SEBELUM sesudah=$SESUDAH, seharusnya 6)"
# Dan yang lebih penting dari riwayat lama: apakah kanalnya HIDUP lagi, atau cuma datanya
# yang selamat sementara langganan topic-nya tak pernah tersambung ulang.
BASE2=$(date +%s000)
put $A "$TM" "msg:$AID:$BASE2" "{\"text\":\"pasca\"}"
PASCA=0
for i in $(seq 1 45); do
  PASCA=$(curl -s "$B/docs/entries?topic=$TM" | q 'int("msg:'$AID':'$BASE2'" in d.get("entries",{}))')
  [ "$PASCA" = "1" ] && break; sleep 2
done
[ "$PASCA" = "1" ] && ok "pesan BARU sesudah boot menyeberang (langganan ter-establish ulang)" \
  || bad "pesan baru tak menyeberang sesudah boot — data selamat tapi kanal mati"
fi

# ---------------------------------------------------------------- boot-tertunda
if run boot-tertunda; then
echo
echo "== BOOT TERTUNDA: penerima mati TOTAL saat dikirimi → mendarat saat ia boot =="
lapor_sabot boot-tertunda
# Skenario `tutup-daemon-mati-total-lalu-boot`. Beda dari bagian `mailbox` di
# dchat-transport-e2e.sh: di sana penerima cuma di-`stop` sebentar dgn outbox pengirim sudah
# hangat. Di sini penerima mati SEBELUM kontak pernah dibangun, jadi yang diuji juga apakah
# pengirim tetap menyimpan titipan untuk peer yang belum pernah ia sapa sejak boot.
curl -s -XPOST $A/crdt/contacts -H 'content-type: application/json' -d "{\"endpoint_id\":\"$BID\"}" >/dev/null
curl -s -XPOST $B/crdt/contacts -H 'content-type: application/json' -d "{\"endpoint_id\":\"$AID\"}" >/dev/null
K=""
for i in $(seq 1 15); do
  K=$(curl -s "$A/crdt/contacts?include_stale=1" | q 'next((c["enc_pubkey"] for c in d["contacts"] if c["endpoint_id"]=="'$BID'"), "")')
  [ -n "$K" ] && [ "$K" != "None" ] && break; sleep 4
done
[ -n "$K" ] && [ "$K" != "None" ] && ok "enc_pubkey B resolve di A (prasyarat kirim)" \
  || bad "enc_pubkey B tak pernah resolve — titipan di bawah tak sah diuji"
$DK stop $CB >/dev/null 2>&1; sleep 3
OID="boot-$(date +%s)"
sabot boot-tertunda || curl -s -XPOST $A/mailbox/send -H 'content-type: application/json' \
  -d "{\"recipient\":\"$BID\",\"app\":\"dchat\",\"type\":\"msg\",\"id\":\"$OID\",\"payload\":\"{}\"}" >/dev/null
sleep 5
$DK start $CB >/dev/null 2>&1
tunggu_sehat $B 90 || bad "B tak pernah sehat lagi"
IB=False
for i in $(seq 1 60); do
  IB=$(curl -s "$B/mailbox/inbox?app=dchat" | q 'any(i["id"]=="'$OID'" for i in d.get("items",[]))')
  [ "$IB" = "True" ] && break; sleep 2
done
[ "$IB" = "True" ] && ok "titipan mendarat durable di inbox B sesudah ia boot" \
  || bad "titipan tak pernah mendarat sesudah boot (=$IB)"
fi

# ---------------------------------------------------------------- tutup-cepat
if run tutup-cepat; then
echo
echo "== TUTUP CEPAT: pengirim DIBUNUH tepat sesudah kirim → titipan tetap menyusul =="
lapor_sabot tutup-cepat
# Skenario `tutup-pengirim-langsung-tutup`. `docker kill` (SIGKILL), bukan `stop`: stop memberi
# kesempatan flush, dan justru jalur flush itu yang tak pernah dijalani saat app benar-benar
# ditutup mendadak. Kalau outbox cuma di memori, pesan hilang tanpa jejak — pengirim melihat
# centangnya sudah terlanjur muncul.
$DK stop $CB >/dev/null 2>&1; sleep 2
OID="kill-$(date +%s)"
curl -s -XPOST $A/mailbox/send -H 'content-type: application/json' \
  -d "{\"recipient\":\"$BID\",\"app\":\"dchat\",\"type\":\"msg\",\"id\":\"$OID\",\"payload\":\"{}\"}" >/dev/null
$DK kill $CA >/dev/null 2>&1
sabot tutup-cepat && { $DK start $CA >/dev/null 2>&1; tunggu_sehat $A 90; $DK exec $CA sh -c 'rm -rf /data/outbox /data/mailbox' >/dev/null 2>&1; $DK kill $CA >/dev/null 2>&1; }
echo "  · A dibunuh SIGKILL tanpa kesempatan flush"
$DK start $CA >/dev/null 2>&1; $DK start $CB >/dev/null 2>&1
tunggu_sehat $A 90 && tunggu_sehat $B 90 || bad "peer tak pernah sehat lagi sesudah SIGKILL"
sama_id $A "$AID" && ok "A selamat dari SIGKILL dgn identitas sama (state tak korup)" \
  || bad "A tak kembali dgn identitas sama sesudah SIGKILL"
# 90 x 2 detik: retry-nya bersandar pada tick maintenance (60 detik), jadi jendela di bawah
# dua tick akan memerahkan produk yang sebenarnya benar — cuma lambat.
IB=False
for i in $(seq 1 90); do
  IB=$(curl -s "$B/mailbox/inbox?app=dchat" | q 'any(i["id"]=="'$OID'" for i in d.get("items",[]))')
  [ "$IB" = "True" ] && break; sleep 2
done
[ "$IB" = "True" ] && ok "titipan selamat dari SIGKILL pengirim & tetap mendarat" \
  || bad "titipan hilang saat pengirim dibunuh (=$IB) — outbox tak durable"
fi

# ---------------------------------------------------------------- flap
if run flap; then
echo
echo "== FLAP: jaringan putus-sambung berulang saat menulis → konvergen akhirnya =="
lapor_sabot flap
# Skenario `relay-flap-intermittent`. `network disconnect` memutus di lapisan yang benar:
# containernya tetap hidup dan tetap menulis, yang hilang cuma jalurnya — persis relay yang
# hidup-mati. Yang dicari bukan "tiba di jendela mana" melainkan apakah ada pesan yang
# ditulis SELAMA putus lalu tak pernah menyusul.
TF=$(topic_bagian flap); gabung "$TF"; sleep 10
BASE=$(date +%s000); TOT=0
for putaran in 1 2 3; do
  $DK network disconnect $NET $CB >/dev/null 2>&1
  for n in 1 2 3; do put $A "$TF" "msg:$AID:$((BASE + putaran * 100 + n))" "{\"text\":\"putus$putaran-$n\"}"; TOT=$((TOT + 1)); done
  sleep 4
  sabot flap || $DK network connect $NET $CB >/dev/null 2>&1
  for n in 4 5; do put $A "$TF" "msg:$AID:$((BASE + putaran * 100 + n))" "{\"text\":\"sambung$putaran-$n\"}"; TOT=$((TOT + 1)); done
  sleep 6
done
sabot flap || $DK network connect $NET $CB >/dev/null 2>&1
echo "  · $TOT pesan ditulis melintasi 3 putaran putus-sambung; menunggu konvergensi"
GOT=0
for i in $(seq 1 90); do
  GOT=$(kunci_n $B "$TF" "msg:")
  [ "${GOT:-0}" -ge "$TOT" ] 2>/dev/null && break
  sleep 2
done
[ "$GOT" = "$TOT" ] && ok "$TOT pesan lengkap di B — termasuk yang ditulis saat jalur putus" \
  || bad "B cuma punya $GOT dari $TOT — ada yang ditulis saat putus lalu tak pernah menyusul"
fi

# ---------------------------------------------------------------- pulih
if run pulih; then
echo
echo "== PULIH: putus lama lalu tersambung → antrean flush & kontak resolve lagi =="
lapor_sabot pulih
# Skenario `relay-pulih-flush`. Bedanya dari `flap`: putusnya CUKUP LAMA untuk melewati ambang
# liveness (TTL 60s), jadi B sempat divonis stale di A. Yang diuji: vonis itu bisa dicabut, dan
# pesan yang menumpuk selama putus tidak menunggu aksi manusia untuk mengalir.
TP=$(topic_bagian pulih); gabung "$TP"; sleep 10
$DK network disconnect $NET $CB >/dev/null 2>&1
BASE=$(date +%s000)
for n in $(seq 1 10); do put $A "$TP" "msg:$AID:$((BASE + n))" "{\"text\":\"antre$n\"}"; done
echo "  · 10 pesan ditulis saat B terputus; menahan putus 75 detik (melewati TTL liveness 60s)"
sleep 75
STALE=$(curl -s "$A/crdt/contacts?include_stale=1" | q 'next((str(c.get("stale", c.get("fail_streak"))) for c in d["contacts"] if c["endpoint_id"]=="'$BID'"), "?")')
echo "  · vonis A atas B selama putus: $STALE"
sabot pulih || $DK network connect $NET $CB >/dev/null 2>&1
GOT=0
for i in $(seq 1 90); do
  GOT=$(kunci_n $B "$TP" "msg:")
  [ "${GOT:-0}" -ge 10 ] 2>/dev/null && break
  sleep 2
done
[ "${GOT:-0}" = "10" ] && ok "10 pesan yang menumpuk mengalir sendiri saat jalur pulih" \
  || bad "cuma $GOT dari 10 yang menyusul sesudah pulih"
# Pemulihan yang tak menyentuh direktori kontak = nickname tetap hex mentah di UI walau
# pesannya jalan. Itu persis gejala yang dulu dilaporkan user sebagai "kok jadi angka semua".
HIDUP=?
for i in $(seq 1 30); do
  HIDUP=$(curl -s "$A/crdt/contacts" | q 'int(any(c["endpoint_id"]=="'$BID'" for c in d.get("contacts",[])))')
  [ "$HIDUP" = "1" ] && break; sleep 3
done
[ "$HIDUP" = "1" ] && ok "B kembali ke daftar kontak hidup A (vonis stale dicabut)" \
  || bad "B tetap dianggap mati sesudah jalur pulih (=$HIDUP)"
fi

# ---------------------------------------------------------------- skew
if run skew; then
echo
echo "== SKEW: ts penulis diteruskan APA ADANYA, kernel tak memelintirnya =="
lapor_sabot skew
# Skenario `edge-clock-skew-urutan`, dan bagian ini sengaja MENYEMPITKAN klaimnya. Urutan yang
# dilihat user ditentukan `crdtHistory()` yang mengurutkan `Number(key.split(':')[2])` —
# itu kode frontend, dijaga `npm run test:js`. Yang cuma bisa dibuktikan di sini: kernel tidak
# menyentuh ts sama sekali, termasuk ts yang MUNDUR jauh atau melompat ke depan. Kalau kernel
# diam-diam menormalkan atau menolaknya, pengurutan frontend yang benar pun tak menyelamatkan.
TK=$(topic_bagian skew); gabung "$TK"; sleep 10
NOW=$(date +%s000)
MUNDUR=$((NOW - 86400000))   # sehari ke belakang
MAJU=$((NOW + 86400000))     # sehari ke depan
GESER=0; sabot skew && GESER=7777
put $A "$TK" "msg:$AID:$((MUNDUR + GESER))" '{"text":"jam-mundur"}' 
put $A "$TK" "msg:$AID:$NOW" '{"text":"sekarang"}'
put $A "$TK" "msg:$AID:$((MAJU + GESER))" '{"text":"jam-maju"}'
sleep 12
for t in "$MUNDUR:jam mundur sehari" "$NOW:sekarang" "$MAJU:jam maju sehari"; do
  ts="${t%%:*}"; label="${t##*:}"
  ADA=$(curl -s "$B/docs/entries?topic=$TK" | q 'int("msg:'$AID':'$ts'" in d.get("entries",{}))')
  [ "$ADA" = "1" ] && ok "ts $label sampai persis apa adanya di B" \
    || bad "ts $label tak sampai / diubah kernel (=$ADA)"
done
echo "  · pengurutan tampilannya diuji terpisah: npm run test:js → service.crdtHistory"
fi

# ---------------------------------------------------------------- dual-carry
if run dual-carry; then
echo
echo "== DUAL-CARRY: satu pesan lewat DUA jalur (doc + mailbox) = SATU pesan =="
lapor_sabot dual-carry
# Skenario `fitur-dual-carry-idempoten`. DChat 1:1 sengaja mengirim dua kali lewat jalur
# berbeda supaya tahan salah satunya mati (service.js §DUAL-CARRY). Harganya: kalau kunci
# fold-nya tidak persis sama, user melihat SETIAP pesan dua kali. Yang membuat ini idempoten
# semata-mata `msg:{author}:{ts}` yang identik — jadi itu yang diuji, termasuk versi rusaknya.
TD=$(topic_bagian dual); gabung "$TD"; sleep 10
TSM=$(date +%s000)
TS2=$TSM; sabot dual-carry && TS2=$((TSM + 3))
put $A "$TD" "msg:$AID:$TSM" '{"text":"halo dua jalur"}'
sleep 3
# Jalur kedua: di produksi ini datang lewat mailbox lalu di-fold dgn kunci yang sama.
# Di sini jalur keduanya ditulis langsung ke doc — yang diuji memang KUNCI-nya, bukan
# angkutannya (angkutan mailbox sudah punya bagiannya sendiri di `boot-tertunda`).
put $A "$TD" "msg:$AID:$TS2" '{"text":"halo dua jalur"}'
sleep 12
N1=$(kunci_n $B "$TD" "msg:")
[ "$N1" = "1" ] && ok "dua jalur → tepat 1 kunci pesan di penerima (idempoten)" \
  || bad "$N1 kunci pesan untuk satu pesan — user akan melihatnya dobel"
fi

# ---------------------------------------------------------------- dedupe
if run dedupe; then
echo
echo "== DEDUPE: titipan yang diantar berulang tetap SATU di inbox =="
lapor_sabot dedupe
# Skenario `edge-dedupe-pesan-ganda`. Pengantaran ulang itu normal (reconnect, retry, tick
# maintenance). Yang tak boleh: tiap pengantaran menambah baris baru. Dedupe-nya bersandar
# pada `id` titipan, jadi versi rusaknya = id yang berbeda tiap kirim, persis yang terjadi
# kalau suatu saat ada yang menambahkan timestamp ke dalamnya.
OID="dup-$(date +%s)"
for n in 1 2 3; do
  ID="$OID"; sabot dedupe && ID="$OID-$n"
  curl -s -XPOST $A/mailbox/send -H 'content-type: application/json' \
    -d "{\"recipient\":\"$BID\",\"app\":\"dchat\",\"type\":\"msg\",\"id\":\"$ID\",\"payload\":\"{}\"}" >/dev/null
  sleep 2
done
sleep 15
CNT=$(curl -s "$B/mailbox/inbox?app=dchat" | q 'sum(1 for i in d.get("items",[]) if i["id"].startswith("'$OID'"))')
[ "$CNT" = "1" ] && ok "3x antar id sama → 1 item inbox" \
  || bad "$CNT item untuk satu titipan (seharusnya 1)"
# Lalu putus-sambung, yang memicu pengantaran ulang dari outbox. Ini jalur yang berbeda dari
# tiga kirim beruntun di atas: di sini yang mengulang bukan pemanggil, melainkan mesin retry.
$DK network disconnect $NET $CB >/dev/null 2>&1; sleep 5
$DK network connect $NET $CB >/dev/null 2>&1; sleep 25
CNT2=$(curl -s "$B/mailbox/inbox?app=dchat" | q 'sum(1 for i in d.get("items",[]) if i["id"].startswith("'$OID'"))')
[ "$CNT2" = "$CNT" ] && ok "reconnect tak menambah salinan (tetap $CNT2)" \
  || bad "reconnect menggandakan titipan ($CNT → $CNT2)"
fi

# ---------------------------------------------------------------- reaksi-cabut
if run reaksi-cabut; then
echo
echo "== REAKSI CABUT: cabutan menyeberang, dan menyusul kalau lawan sedang mati =="
lapor_sabot reaksi-cabut
# Sisa yang masih terbuka: react-ulang yang MENIMPA sudah terbukti, tapi CABUT (hapus kunci)
# dan backfill-nya saat penerima offline belum. Penghapusan adalah jenis perubahan yang paling mudah hilang di CRDT — ketiadaan
# tak punya bentuk di kabel, jadi "tak berubah" dan "dihapus" gampang tertukar.
TR=$(topic_bagian reaksi); gabung "$TR"; sleep 10
TSM=$(date +%s000)
put $A "$TR" "msg:$AID:$TSM" '{"text":"yang direaksi"}'
put $B "$TR" "react:$AID:$TSM:$BID" "👍" ; sleep 10
R1=$(curl -s "$A/docs/entries?topic=$TR" | q 'd.get("entries",{}).get("react:'$AID':'$TSM':'$BID'","")')
[ "$R1" = "👍" ] && ok "reaksi sampai di A" || bad "reaksi tak sampai (=$R1)"
# Cabut saat A HIDUP.
sabot reaksi-cabut || curl -s -XPOST $B/docs/delete -H 'content-type: application/json' \
  -d "{\"topic\":\"$TR\",\"key\":\"react:$AID:$TSM:$BID\"}" >/dev/null
sleep 12
R2=$(kunci_n $A "$TR" "react:")
[ "${R2:-1}" = "0" ] && ok "cabutan reaksi menyeberang (kunci benar-benar hilang di A)" \
  || bad "reaksi masih ada di A sesudah dicabut (=$R2) — cabutan tak terkirim"
# Cabut saat A MATI → harus menyusul sendiri saat A hidup, bukan menunggu reaksi berikutnya.
put $B "$TR" "react:$AID:$TSM:$BID" "🎉" ; sleep 10
$DK stop $CA >/dev/null 2>&1; sleep 3
sabot reaksi-cabut || curl -s -XPOST $B/docs/delete -H 'content-type: application/json' \
  -d "{\"topic\":\"$TR\",\"key\":\"react:$AID:$TSM:$BID\"}" >/dev/null
$DK start $CA >/dev/null 2>&1
tunggu_sehat $A 90 || bad "A tak pernah sehat lagi"
R3=1
for i in $(seq 1 45); do
  R3=$(kunci_n $A "$TR" "react:")
  [ "${R3:-1}" = "0" ] && break; sleep 2
done
[ "${R3:-1}" = "0" ] && ok "cabutan saat A mati tetap menyusul saat A hidup (backfill)" \
  || bad "reaksi hidup kembali sesudah A boot (=$R3) — penghapusan hilang di backfill"
fi

# ---------------------------------------------------------------- putmany
if run putmany; then
echo
echo "== PUTMANY: banyak kunci, SATU simpan + SATU broadcast =="
lapor_sabot putmany
# Kenapa ada: wire doc adalah snapshot Automerge PENUH per tulis, jadi menulis N kunci lewat
# N panggilan /docs/put berarti N serialisasi dokumen yang tiap kali makin besar — kuadratik
# terhadap N. Terukur 2026-08-20 di VPS: peer penuh menyentuh 116% CPU sementara container
# p2pd polos di host yang sama tinggal 0,1-0,3%.
#
# BATAS JUJUR: bagian ini TIDAK bisa membuktikan "cuma satu serialisasi" dari luar — daemon
# tak melaporkan jumlah serialisasi. Yang dibuktikan: (1) hasilnya identik dengan menulis satu
# per satu, (2) menyeberang ke peer, (3) waktu temboknya JAUH lebih kecil. Angka (3) dicetak
# apa adanya, bukan diasersikan pada ambang tetap — VPS ini dipakai bersama beban lain.
TPM=$(topic_bagian putmany); gabung "$TPM"; sleep 10
# 100 = MAX_PUT_MANY di kernel. Angka itu ditentukan kapasitas bus event (512), bukan biaya
# menulis — lihat docblock `MAX_PUT_MANY` di daemons/p2p/src/doc.rs.
NPM="${N_PUTMANY:-100}"
BASEPM=$(date +%s000)

# Jalur lama: satu per satu, diukur.
T0=$(date +%s)
for n in $(seq 1 "$NPM"); do
  put $A "$TPM" "satu:$AID:$((BASEPM + n))" "{\"text\":\"satuan $n\"}" >/dev/null || true
done
T1=$(date +%s)
SATUAN=$((T1 - T0))

# Jalur batch: seluruhnya dalam satu permintaan.
BDPM=$(mktemp "/tmp/dlc_pm.XXXXXX")
python3 - "$TPM" "$AID" "$BASEPM" "$NPM" > "$BDPM" <<'PYPM'
import sys, json
topic, aid, base, n = sys.argv[1], sys.argv[2], int(sys.argv[3]), int(sys.argv[4])
entries = [{"key": f"batch:{aid}:{base + i}", "value": json.dumps({"text": f"batch {i}"})}
           for i in range(1, n + 1)]
sys.stdout.write(json.dumps({"topic": topic, "entries": entries}))
PYPM
# Sabotase: kirim entries KOSONG. Daemon menolak, dan tiap asersi di bawah harus merah —
# kalau ada yang tetap hijau, asersi itu tak benar-benar membaca hasil batchnya.
sabot putmany && echo '{"topic":"'"$TPM"'","entries":[]}' > "$BDPM"
T2=$(date +%s)
RPM=$(curl -s -XPOST $A/docs/put_many -H 'content-type: application/json' --data-binary @"$BDPM")
T3=$(date +%s)
BATCH=$((T3 - T2)); rm -f "$BDPM"

echo "  · waktu tembok: $NPM satuan = ${SATUAN}s, $NPM batch = ${BATCH}s"
NB=$(echo "$RPM" | q 'd.get("written",0)')
[ "${NB:-0}" = "$NPM" ] && ok "put_many melaporkan $NPM kunci tertulis" \
  || bad "put_many melaporkan written=$NB (harusnya $NPM) — jawaban: $RPM"
KA=$(kunci_n $A "$TPM" "batch:")
[ "${KA:-0}" = "$NPM" ] && ok "A benar-benar menyimpan $NPM kunci batch" \
  || bad "A cuma punya ${KA:-0} dari $NPM kunci batch"
# Menyeberang ke B — batch tak boleh jadi jalur yang lupa menyiarkan.
KB=0
for i in $(seq 1 45); do
  KB=$(kunci_n $B "$TPM" "batch:")
  [ "${KB:-0}" = "$NPM" ] && break; sleep 2
done
[ "${KB:-0}" = "$NPM" ] && ok "B menerima $NPM kunci batch lewat gossip" \
  || bad "B cuma punya ${KB:-0} dari $NPM kunci batch — batch tak disiarkan"
# Isi kunci pertama harus utuh, bukan cuma jumlahnya yang cocok.
V1=$(curl -s "$A/docs/entries?topic=$TPM" | q 'json.loads(d["entries"]["batch:'$AID':'$((BASEPM + 1))'"])["text"]')
[ "$V1" = "batch 1" ] && ok "isi kunci batch utuh (bukan cuma jumlahnya yang cocok)" \
  || bad "isi kunci batch pertama = '$V1' (harusnya 'batch 1')"
fi

# ---------------------------------------------------------------- lupakan-topic
if run lupakan-topic; then
echo
echo "== LUPAKAN-TOPIC: hapus doc per-topic, dan ia TIDAK boleh lahir kembali =="
lapor_sabot lupakan-topic
# Skenario `kontak-rename-remove-pin` + `grup-hapus-lokal-tak-resurrect`. Cacat aslinya
# (terbukti di browser 2026-08-20): hapus kontak membuang kontaknya tapi meninggalkan doc
# percakapannya, jadi reload berikutnya membangun barisnya kembali dari daftar doc — kali ini
# dengan endpoint_id hex mentah karena aliasnya ikut terhapus.
#
# Yang diuji di sini justru tiga hal yang paling mungkin salah, dan semuanya senyap:
#   1. berkasnya benar-benar hilang (bukan cuma peta memori yang dibersihkan),
#   2. ia tetap hilang SESUDAH restart (langganan-dari-disk tak menghidupkannya lagi),
#   3. tetangga yang masih memegang salinannya tak mengisinya kembali.
TLU=$(topic_bagian lupakan); gabung "$TLU"; sleep 10
BASELU=$(date +%s000)
for n in 1 2 3 4 5; do put $A "$TLU" "msg:$AID:$((BASELU + n))" "{\"text\":\"riwayat $n\"}"; done
sleep 12
# B WAJIB ikut memegangnya — kalau tidak, uji "tetangga tak menghidupkannya lagi" tak menguji
# apa pun: tak ada yang bisa menghidupkan.
SEB=$(kunci_n $B "$TLU" "msg:")
[ "${SEB:-0}" = "5" ] && ok "prasyarat: B memegang 5 pesan (ada yang bisa menghidupkan lagi)" \
  || bad "prasyarat gagal — B cuma punya ${SEB:-0}/5, uji kebangkitan jadi hampa"
SEA=$(kunci_n $A "$TLU" "msg:")
[ "${SEA:-0}" = "5" ] || bad "prasyarat gagal — A cuma punya ${SEA:-0}/5 sebelum dilupakan"

sabot lupakan-topic || curl -s -XPOST $A/docs/forget -H 'content-type: application/json' \
  -d "{\"topic\":\"$TLU\"}" >/dev/null
sleep 3
SSD=$(curl -s "$A/docs" | q 'sum(1 for x in d.get("docs",[]) if x.get("topic")=="'$TLU'")')
[ "${SSD:-1}" = "0" ] && ok "topic hilang dari GET /docs sesudah forget" \
  || bad "topic masih terdaftar di GET /docs (=$SSD) — sidebar akan membangunnya kembali"
SKA=$(kunci_n $A "$TLU" "msg:")
[ "${SKA:-1}" = "0" ] && ok "riwayatnya kosong di A" || bad "A masih memegang ${SKA} pesan"

# Diamkan: kalau langganannya tak benar-benar dicabut, B akan mengisinya kembali dalam jendela ini.
sleep 25
SKA2=$(kunci_n $A "$TLU" "msg:")
[ "${SKA2:-1}" = "0" ] && ok "tetangga yang masih memegang salinan TIDAK menghidupkannya kembali" \
  || bad "riwayat terisi lagi dari B (=$SKA2) — langganan gossipnya tak tercabut"

# Restart: yang paling mungkin membangkitkannya adalah langganan-dari-disk saat boot.
$DK restart $CA >/dev/null 2>&1
tunggu_sehat $A 90 || bad "A tak pernah sehat lagi sesudah restart"
sama_id $A "$AID" && ok "identitas A tetap sesudah restart (asersi di bawah sah)" \
  || bad "endpoint_id A berubah — container ini bukan yang tadi diuji"
sleep 20
SKA3=$(kunci_n $A "$TLU" "msg:")
[ "${SKA3:-1}" = "0" ] && ok "tetap hilang sesudah restart daemon" \
  || bad "riwayat kembali sesudah restart (=$SKA3) — resubscribe-dari-disk menghidupkannya"

# Pesan BARU harus membangun percakapannya lagi. Ini bukan regresi — menghapus riwayat itu
# lokal, bukan memblokir orangnya.
#
# DAN DI SINILAH BATAS FITURNYA, dipakukan dengan sengaja. Docnya CRDT dan lawan bicara masih
# memegang salinan lengkapnya, jadi begitu topicnya di-join lagi, catch-up menariknya kembali:
# A berakhir dengan 5 pesan LAMA + 1 pesan baru, bukan 1. Penghapusannya benar-benar terjadi
# (dibuktikan tiga asersi di atas, termasuk lintas restart) tapi ia TIDAK tahan terhadap
# percakapan yang dilanjutkan. Angka 6 di bawah karena itu bukan "kebetulan lolos" melainkan
# kontrak yang ditulis apa adanya — dan kalau suatu saat tombstone persisten dibuat, asersi ini
# yang akan MERAH lebih dulu dan memaksa catatan ini ditinjau ulang.
gabung "$TLU"; sleep 8
BARU=$(date +%s000)
put $B "$TLU" "msg:$BID:$BARU" '{"text":"halo lagi"}'
SKA4=0
for i in $(seq 1 45); do
  SKA4=$(kunci_n $A "$TLU" "msg:")
  [ "${SKA4:-0}" != "0" ] && break; sleep 2
done
BARU_ADA=$(curl -s "$A/docs/entries?topic=$TLU" | q 'int("msg:'$BID':'$BARU'" in d.get("entries",{}))')
[ "${BARU_ADA:-0}" = "1" ] && ok "pesan BARU mendarat — percakapan yang dihapus bisa dimulai lagi" \
  || bad "pesan baru dari B tak pernah sampai di A sesudah forget — percakapannya mati permanen"
[ "${SKA4:-0}" = "6" ] && ok "BATAS TERPAKU: riwayat lama (5) ikut kembali dari salinan B + 1 pesan baru = 6 — penghapusan bertahan restart, TIDAK bertahan percakapan yang dilanjutkan" \
  || bad "jumlah pesan sesudah disapa lagi = ${SKA4} (kontrak saat ini: 6) — perilaku penghapusan berubah, tinjau ulang teks dialog hapus kontak"
fi

echo
echo "== RINGKAS: $LULUS lulus, $GAGAL gagal =="
[ -n "$PALSU" ] && echo "   (PALSU=$PALSU aktif — hasil MERAH di atas adalah yang diharapkan)"
[ "$LULUS" = "0" ] && [ "$GAGAL" = "0" ] && { echo "   NOL asersi dijalankan — itu KEGAGALAN, bukan kelulusan"; exit 1; }
echo "Bersih-bersih: $DK rm -f $CA $CB && $DK network rm $NET"
exit $([ $GAGAL -eq 0 ] && echo 0 || echo 1)
