#!/bin/bash
# Regresi PEMULIHAN & KETAHANAN DChat — kategori J & N di plugins/DChat/docs/skenario-uji-dchat.yml.
# Saudara ketiga dari dchat-transport-e2e.sh (byte menyeberang?) dan dchat-lifecycle-e2e.sh
# (percakapan selamat?). Skrip ini menanyakan yang paling tidak enak: apa yang terjadi ketika
# mesinnya sendiri yang bermasalah — disk habis, proses dibunuh di tengah tulis, layanan luar
# mati, dan lawan bicaranya menjalankan versi lain atau mengirim sampah.
#
# KELAS CACAT YANG DIBURU: bukan crash. Crash itu jujur — ia berhenti, dan orang tahu. Yang
# diburu di sini adalah `{"ok":true}` yang dijawab untuk tulisan yang tak pernah mendarat di
# disk: sukses palsu yang baru ketahuan setelah restart, saat percakapannya sudah hilang dan
# sebabnya sudah tak bisa dilacak.
#
# APA YANG SKRIP INI TIDAK UJI:
#   · UI. Sama seperti dua saudaranya — tak ada browser di sini.
#   · Disk host yang benar-benar penuh. Yang dipakai berkas ext4 8 MB di VPS yang di-mount
#     loop lalu di-bind ke /data: ENOSPC-nya sama dan ia SELAMAT lintas `docker restart`
#     (tmpfs tidak — itu memori, dan percobaan pertama bagian ini memakainya lalu melaporkan
#     "riwayat lama hilang" untuk produk yang sebenarnya benar). Tetap tak meniru macOS/APFS
#     yang kehabisan ruang karena proses LAIN ikut menulis.
#   · Tumpang tindih yang diakui: `payload-rusak` menyentuh wilayah yang sama dengan
#     `--only=tahan` di dchat-transport-e2e.sh. Bagian di sini menambah yang TIDAK ada di sana
#     (kunci raksasa, value bersarang dalam, byte nol, unicode rusak) dan menegaskan ulang
#     syarat "daemon tak restart diam-diam". Kalau keduanya merah bersamaan, cukup perbaiki
#     sekali.
#
# Pakai:
#   bash plugins/DChat/harness/dchat-recovery-e2e.sh                    # semua (~15 menit)
#   bash plugins/DChat/harness/dchat-recovery-e2e.sh --only=crash-atomic
#     bagian: crash-atomic | storage-penuh | presence-mati | skew-versi | payload-rusak
#
# MEMBUKTIKAN UJINYA MENGUJI SESUATU:
#     PALSU=crash-atomic  bash ... --only=crash-atomic  → MERAH (docs dihapus sesudah crash)
#     PALSU=storage-penuh bash ... --only=storage-penuh → MERAH (disknya tak diisi, jadi
#                                                         "penuh"-nya tak pernah terjadi)
#     PALSU=presence-mati bash ... --only=presence-mati → MERAH (peer dipisah jaringan, jadi
#                                                         chat memang mati — bukan cuma presence)
#     PALSU=skew-versi    bash ... --only=skew-versi    → MERAH (peer lama tak disambungkan)
#     PALSU=payload-rusak bash ... --only=payload-rusak → MERAH (daemon dimatikan di tengah,
#                                                         jadi "tetap sehat" jadi tak benar)
#
# Prasyarat:
#   docker --context p2ptest build -t p2pd:lv -f daemons/p2p/Dockerfile daemons/p2p
#   bagian skew-versi butuh image kedua berversi lama (default p2pd:pre-sentinel — sudah ada
#   di VPS; kalau tidak, lihat cara membuatnya di header dchat-transport-e2e.sh).
# Port & nama container sengaja berbeda dari dua skrip lain (13161+, rcpeer-*).
set -uo pipefail

DK="docker --context p2ptest"
HOST=root@72.62.122.22
IMG="${IMG:-p2pd:lv}"
IMG_OLD="${IMG_OLD:-p2pd:pre-sentinel}"
NET=rcdiag
CA=rcpeer-a; CB=rcpeer-b
A=http://127.0.0.1:13161
B=http://127.0.0.1:13162
ONLY="${1:---only=semua}"; ONLY="${ONLY#--only=}"
PALSU="${PALSU:-}"
LULUS=0; GAGAL=0

ok()  { echo "  ✓ $1"; LULUS=$((LULUS+1)); }
bad() { echo "  ✗ $1"; GAGAL=$((GAGAL+1)); }
run() { case "$ONLY" in semua|"$1") return 0;; *) return 1;; esac; }
sabot() { [ "$PALSU" = "$1" ]; }
lapor_sabot() { sabot "$1" && echo "  ⚠ SABOTASE AKTIF (PALSU=$1) — bagian ini HARUS merah"; return 0; }

PYQ=$(mktemp); cat > "$PYQ" <<'PYA'
import sys, json
expr = sys.argv[1]
try:
    d = json.load(sys.stdin)
except Exception:
    print(""); sys.exit(0)
print(eval(expr))
PYA
q() { python3 "$PYQ" "$1"; }

# Body /docs/put disusun python — `value` bertipe STRING di API, dan menyusunnya lewat quoting
# bash pernah menghasilkan 400 yang tertelan diam-diam (lihat dchat-lifecycle-e2e.sh).
PYPUT=$(mktemp); cat > "$PYPUT" <<'PYB'
import sys, json
sys.stdout.write(json.dumps({"topic": sys.argv[1], "key": sys.argv[2], "value": sys.argv[3]}))
PYB
put_r() {  # $1=url $2=topic $3=key $4=value → cetak jawaban mentah daemon
  # Berkas body WAJIB unik per pemanggil: bagian `serempak` menjalankan dua penulis di
  # subshell paralel, dan versi pertama memakai satu nama tetap — keduanya menimpa berkas
  # yang sama, curl membaca file separuh, dan daemon menjawab "EOF while parsing". Yang
  # terlihat di keluaran: "tak konvergen 36 vs 80", seolah CRDT-nya yang kehilangan tulisan.
  # $BASHPID TAK ADA di bash 3.2 (bawaan macOS) — dengan `set -u` ia bukan cuma kosong,
  # melainkan membunuh fungsinya, jadi SETIAP put gagal dan keluarannya berbunyi
  # "tak konvergen A=0 B=0" seolah gossip yang mati total. mktemp aman di kedua versi.
  local bd; bd=$(mktemp "/tmp/drc_put.XXXXXX")
  python3 "$PYPUT" "$2" "$3" "$4" > "$bd"
  curl -s -XPOST "$1/docs/put" -H 'content-type: application/json' --data-binary @"$bd"
  rm -f "$bd"
}
put() { local r; r=$(put_r "$@"); case "$r" in *'"ok":true'*) return 0;; *) return 1;; esac; }
kunci_n() { curl -s "$1/docs/entries?topic=$2" | q 'sum(1 for k in d.get("entries",{}) if k.startswith("'$3'"))'; }
sehat() { [ "$(curl -s --max-time 10 "$1/healthz")" = "ok" ]; }
tunggu_sehat() { local i; for i in $(seq 1 "${2:-60}"); do sehat "$1" && return 0; sleep 1; done; return 1; }
eid() { curl -s --max-time 10 "$1/identity" | q 'd["endpoint_id"]'; }

cleanup() { rm -f "$PYQ" "$PYPUT" /tmp/drc_*; }
trap cleanup EXIT

# Peer dinyalakan ulang per bagian: bagian `storage-penuh` butuh /data disk mungil dan
# `skew-versi` butuh image berbeda, jadi satu susunan container tak bisa melayani semuanya.
nyalakan() {  # $1=image A  $2=image B  $3=extra args A (opsional)
  $DK network create $NET >/dev/null 2>&1
  $DK rm -f $CA $CB >/dev/null 2>&1
  # shellcheck disable=SC2086
  $DK run -d --name $CA --network $NET -p 127.0.0.1:13161:3040 ${3:-} \
    -e RUST_LOG=info -e P2P_LIVENESS_TTL_MS=60000 -e P2P_LIVENESS_GRACE_MS=30000 \
    "$1" --addr 0.0.0.0:3040 --identity /data/identity.key \
    --allow-origin http://localhost:5758 >/dev/null
  $DK run -d --name $CB --network $NET -p 127.0.0.1:13162:3040 \
    -e RUST_LOG=info -e P2P_LIVENESS_TTL_MS=60000 -e P2P_LIVENESS_GRACE_MS=30000 \
    "$2" --addr 0.0.0.0:3040 --identity /data/identity.key \
    --allow-origin http://localhost:5758 >/dev/null
  pkill -f "13161:127.0.0.1:13161" 2>/dev/null; sleep 1
  ssh -f -N -o ExitOnForwardFailure=yes -L 13161:127.0.0.1:13161 -L 13162:127.0.0.1:13162 $HOST || exit 1
  tunggu_sehat $A 60 && tunggu_sehat $B 60 || { echo "daemon tak pernah sehat"; exit 1; }
  AID=$(eid $A); BID=$(eid $B)
  [ -n "$AID" ] && [ -n "$BID" ] || { echo "identity kosong"; exit 1; }
  TOPIC=$(python3 -c "
import hashlib; ids=sorted(['$AID','$BID'])
print(hashlib.sha256(':'.join(ids).encode()).hexdigest())")
  curl -s -XPOST $A/docs -H 'content-type: application/json' -d "{\"topic\":\"$TOPIC\",\"members\":[\"$BID\"]}" >/dev/null
  curl -s -XPOST $B/docs -H 'content-type: application/json' -d "{\"topic\":\"$TOPIC\",\"members\":[\"$AID\"]}" >/dev/null
  echo "  A=${AID:0:12}…  B=${BID:0:12}…"
}

# ---------------------------------------------------------------- crash-atomic
if run crash-atomic; then
echo
echo "== CRASH ATOMIC: dibunuh berulang di tengah tulis → state tak korup =="
lapor_sabot crash-atomic
# Skenario `recovery-daemon-crash-atomic`. SIGKILL saat penulisan sedang berlangsung adalah
# satu-satunya cara menguji apakah `store.save()` benar-benar atomik (tulis-temp lalu rename)
# atau menulis di tempat. Kalau ia menulis di tempat, file .automerge separuh tertulis, dan
# gejalanya BUKAN error saat crash melainkan riwayat yang gagal dimuat berhari-hari kemudian.
nyalakan "$IMG" "$IMG"; sleep 8
BASE=$(date +%s000); TERTULIS=0
for putaran in 1 2 3; do
  ( for n in $(seq 1 40); do put $A "$TOPIC" "msg:$AID:$((BASE + putaran * 1000 + n))" "{\"text\":\"p$putaran-$n\"}" >/dev/null 2>&1; done ) &
  PW=$!
  sleep 2
  $DK kill $CA >/dev/null 2>&1        # SIGKILL di TENGAH penulisan, bukan sesudahnya
  wait $PW 2>/dev/null
  # Sabotase: buang docs sesudah crash. Versi pertama menunjuk named volume `${CA}_data` yang
  # container ini TAK PERNAH pakai (nyalakan() tak memberi -v kecuali di bagian storage-penuh),
  # jadi ia no-op — dan bagian ini lolos HIJAU di bawah sabotase, yaitu kegagalan yang paling
  # mahal karena hasilnya rasa aman. Kini dihapus dari dalam container (hidupkan sebentar,
  # buang, bunuh lagi) dan hasilnya DIPERIKSA, bukan diasumsikan.
  if sabot crash-atomic; then
    $DK start $CA >/dev/null 2>&1; tunggu_sehat $A 60
    $DK exec $CA sh -c 'rm -rf /data/docs' >/dev/null 2>&1
    SISA_DOCS=$($DK exec $CA sh -c 'ls /data/docs 2>/dev/null | wc -l' 2>/dev/null || echo "?")
    echo "  ⚠ sabotase: /data/docs dibuang, sisa berkas=${SISA_DOCS}"
    [ "${SISA_DOCS:-1}" = "0" ] || bad "SABOTASE GAGAL MENYABOTASE (sisa=$SISA_DOCS) — hasil merah/hijau di bawah tak bermakna"
    $DK kill $CA >/dev/null 2>&1
  fi
  $DK start $CA >/dev/null 2>&1
  tunggu_sehat $A 90 || bad "A tak pernah sehat lagi sesudah SIGKILL putaran $putaran"
  N=$(kunci_n $A "$TOPIC" "msg:")
  echo "  · putaran $putaran: $N kunci terbaca sesudah bangun"
  [ "${N:-0}" -lt "${TERTULIS:-0}" ] 2>/dev/null \
    && bad "riwayat MENYUSUT sesudah crash ($TERTULIS → $N) — tulisan yang sudah diakui hilang"
  TERTULIS=${N:-0}
done
[ "$(eid $A)" = "$AID" ] && ok "identitas bertahan melintasi 3 SIGKILL di tengah tulis" \
  || bad "endpoint_id berubah — identity.key tak selamat"
[ "${TERTULIS:-0}" -gt 0 ] 2>/dev/null && ok "riwayat terbaca sesudah 3 crash ($TERTULIS kunci, tak pernah menyusut)" \
  || bad "tak ada satu pun kunci yang selamat (=$TERTULIS) — doc korup atau kosong"
# Yang paling penting: masih bisa MENULIS sesudahnya. Doc yang korup sering masih bisa dibaca
# sebagian, lalu menolak setiap tulisan baru — dan itu jauh lebih sulit dikenali user.
put $A "$TOPIC" "msg:$AID:$(date +%s000)" '{"text":"pasca-crash"}' \
  && ok "masih bisa menulis sesudah crash (doc tidak beku)" \
  || bad "tulisan baru DITOLAK sesudah crash — doc rusak sebagian"
fi

# ---------------------------------------------------------------- storage-penuh
if run storage-penuh; then
echo
echo "== STORAGE PENUH: disk habis → GAGAL yang terlihat, bukan sukses palsu =="
lapor_sabot storage-penuh
# Skenario `recovery-storage-penuh`. Yang dicari BUKAN "apakah tetap bisa menulis" (jelas
# tidak) melainkan apakah kegagalannya JUJUR. Mode gagal terburuk: daemon menjawab ok:true,
# pesan tampil terkirim di layar, lalu lenyap saat restart — user kehilangan percakapan tanpa
# pernah melihat satu pun tanda bahaya.
#
# Disk mungil SUNGGUHAN, bukan tmpfs: pertanyaan bagian ini ("apakah tulisannya sampai ke
# disk") cuma bisa dijawab lintas restart, dan tmpfs lenyap setiap kali container restart —
# jadi ia menjawab "hilang" untuk apa pun, termasuk produk yang benar.
DISK=/tmp/dchat-recovery-disk.img
MNT=/mnt/dchat-recovery
ssh $HOST "umount $MNT 2>/dev/null; rm -f $DISK; mkdir -p $MNT; \
  dd if=/dev/zero of=$DISK bs=1M count=8 status=none && mkfs.ext4 -q -F $DISK && \
  mount -o loop $DISK $MNT && chmod 777 $MNT" || { bad "gagal menyiapkan disk uji di VPS"; }
nyalakan "$IMG" "$IMG" "-v $MNT:/data"; sleep 8
BASE=$(date +%s000)
put $A "$TOPIC" "msg:$AID:$BASE" '{"text":"sebelum penuh"}' \
  && ok "tulisan normal berhasil sebelum disk diisi (kontrol pembanding)" \
  || bad "tulisan sudah gagal sebelum disk penuh — bagian ini tak menguji apa yang dimaksud"
# Isi disknya sampai mepet. `|| true`: dd MEMANG gagal saat penuh, dan itu tandanya berhasil.
sabot storage-penuh || $DK exec $CA sh -c 'dd if=/dev/zero of=/data/penuh bs=1k count=8192 2>/dev/null || true' >/dev/null 2>&1
SISA=$($DK exec $CA sh -c "df -k /data | tail -1 | awk '{print \$4}'")
echo "  · sisa ruang /data: ${SISA}KB"
JAWAB=$(put_r $A "$TOPIC" "msg:$AID:$((BASE + 1))" '{"text":"saat penuh"}')
echo "  · jawaban daemon saat penuh: $(echo "$JAWAB" | head -c 140)"
case "$JAWAB" in
  *'"ok":true'*) bad "daemon menjawab ok:true saat disk penuh — vonisnya menyusul sesudah restart" ;;
  *)             ok "daemon menolak tulisan secara terbuka saat disk penuh (bukan sukses palsu)" ;;
esac
# Daemon yang SEDANG hidup tak boleh ikut tumbang cuma karena satu tulisan gagal.
sehat $A && ok "daemon tetap melayani sesudah tulisan ditolak (satu ENOSPC bukan kiamat)" \
  || bad "daemon tumbang saat disk penuh — satu tulisan gagal menjatuhkan seluruh proses"

# TEMUAN yang harus dicatat, bukan dilewati: dengan disk 100% penuh daemon TAK BISA BOOT.
# Diperiksa eksplisit supaya tercatat sebagai sifat yang diketahui, lalu ruangnya dilonggarkan.
$DK restart $CA >/dev/null 2>&1
if tunggu_sehat $A 45; then
  echo "  · catatan: daemon MASIH bisa boot walau /data 0KB — lebih tahan dari dugaan"
else
  echo "  · catatan: daemon TAK bisa boot selama /data 0KB (gagal keras & terlihat, bukan senyap)"
fi
$DK exec $CA sh -c 'rm -f /data/penuh' >/dev/null 2>&1 || \
  ssh $HOST "rm -f $MNT/penuh" >/dev/null 2>&1
$DK restart $CA >/dev/null 2>&1
tunggu_sehat $A 90 || bad "A tak pernah sehat lagi walau ruang sudah dilonggarkan"

# Identitas diperiksa DULU: kalau /data ternyata tak persist, "riwayat hilang" cuma gema dari
# itu — bukan temuan. (Percobaan pertama bagian ini memakai tmpfs dan tersandung persis di sini.)
[ "$(eid $A)" = "$AID" ] && ok "identitas selamat lintas restart (bukti /data memang persist)" \
  || bad "endpoint_id berubah sesudah restart — /data tak persist, vonis riwayat di bawah tak sah"
LAMA=$(curl -s "$A/docs/entries?topic=$TOPIC" | q 'int("msg:'$AID':'$BASE'" in d.get("entries",{}))')
[ "$LAMA" = "1" ] && ok "riwayat yang ditulis SEBELUM penuh selamat melewati kondisi disk penuh" \
  || bad "riwayat yang ditulis SEBELUM penuh ikut hilang (=$LAMA)"
# Dan tulisan yang DITOLAK tadi memang tak boleh muncul: jawaban galat yang ternyata tersimpan
# sama menyesatkannya dengan ok:true yang ternyata hilang.
ADA=$(curl -s "$A/docs/entries?topic=$TOPIC" | q 'int("msg:'$AID':'$((BASE + 1))'" in d.get("entries",{}))')
[ "$ADA" = "0" ] && ok "tulisan yang ditolak memang tak tersimpan (jawaban konsisten dgn kenyataan)" \
  || bad "tulisan yang dijawab GALAT ternyata tersimpan (=$ADA) — jawabannya berbohong arah sebaliknya"
ssh $HOST "umount $MNT 2>/dev/null; rm -f $DISK" >/dev/null 2>&1
fi

# ---------------------------------------------------------------- presence-mati
if run presence-mati; then
echo
echo "== PRESENCE MATI: layanan direktori luar mati → chat TETAP jalan =="
lapor_sabot presence-mati
# Skenario `ketahanan-presence-server-mati`. presence_url itu layanan LUAR (self-hosted,
# lihat memory presence-kv) dan ia memang pernah mati karena kuota habis. Pertanyaannya:
# apakah matinya menyeret chat ikut mati. Kalau iya, satu layanan bantu berubah jadi titik
# tunggal kegagalan untuk fitur yang sama sekali tak membutuhkannya.
nyalakan "$IMG" "$IMG"; sleep 8
# 127.0.0.1:9 = discard port, selalu menolak seketika di dalam container.
curl -s -XPOST $A/config -H 'content-type: application/json' \
  -d '{"presence_url":"http://127.0.0.1:9","presence_name":"uji-mati"}' >/dev/null
sleep 3
T0=$(date +%s)
HASIL=$(curl -s --max-time 30 "$A/presence/search?handle=siapa-pun" | head -c 160)
T1=$(date +%s)
echo "  · /presence/search menjawab dalam $((T1 - T0))s: $HASIL"
[ $((T1 - T0)) -lt 25 ] && ok "pencarian direktori menyerah cepat ($((T1 - T0))s), tidak menggantung" \
  || bad "pencarian menggantung $((T1 - T0))s — UI akan membeku menunggu layanan mati"
sehat $A && ok "daemon tetap sehat walau presence_url menolak koneksi" \
  || bad "daemon ikut tumbang saat presence mati"
# Yang paling penting: kirim-terima antar peer TIDAK lewat presence sama sekali.
sabot presence-mati && $DK network disconnect $NET $CB >/dev/null 2>&1
TSM=$(date +%s000)
put $A "$TOPIC" "msg:$AID:$TSM" '{"text":"presence mati, chat hidup"}' >/dev/null
SAMPAI=0
for i in $(seq 1 40); do
  SAMPAI=$(curl -s "$B/docs/entries?topic=$TOPIC" | q 'int("msg:'$AID':'$TSM'" in d.get("entries",{}))')
  [ "$SAMPAI" = "1" ] && break; sleep 2
done
[ "$SAMPAI" = "1" ] && ok "pesan tetap menyeberang dgn presence mati (chat tak bergantung padanya)" \
  || bad "pesan tak sampai saat presence mati — presence jadi titik tunggal kegagalan"
sabot presence-mati && $DK network connect $NET $CB >/dev/null 2>&1
fi

# ---------------------------------------------------------------- skew-versi
if run skew-versi; then
echo
echo "== SKEW VERSI: peer versi LAMA × versi BARU → degradasi anggun, bukan senyap =="
lapor_sabot skew-versi
# Skenario `ketahanan-skew-versi-protokol`. Ini bukan hipotesis: instalasi nyata tak pernah
# ter-update serentak. Yang harus dijaga — pesan biasa TETAP menyeberang dua arah walau salah
# satu sisi tak mengenal kemampuan baru. Kegagalan senyap yang ditakuti: kernel baru memakai
# jalur yang tak dimengerti kernel lama, lalu berhenti memakai jalur lama juga, dan chat
# antar-versi mati tanpa satu pun pesan galat.
$DK image inspect "$IMG_OLD" >/dev/null 2>&1 || {
  bad "image lama $IMG_OLD tak ada — bagian ini DILEWATI, dan itu dihitung GAGAL (lihat header)"
  echo "  · buat dulu sesuai petunjuk di header dchat-transport-e2e.sh"
}
if $DK image inspect "$IMG_OLD" >/dev/null 2>&1; then
  nyalakan "$IMG" "$IMG_OLD"; sleep 10
  echo "  · A=$IMG (baru)  B=$IMG_OLD (lama)"
  sabot skew-versi && $DK network disconnect $NET $CB >/dev/null 2>&1
  TSM=$(date +%s000)
  put $A "$TOPIC" "msg:$AID:$TSM" '{"text":"baru ke lama"}' >/dev/null
  S1=0; for i in $(seq 1 45); do
    S1=$(curl -s "$B/docs/entries?topic=$TOPIC" | q 'int("msg:'$AID':'$TSM'" in d.get("entries",{}))')
    [ "$S1" = "1" ] && break; sleep 2; done
  [ "$S1" = "1" ] && ok "pesan dari kernel BARU sampai di kernel LAMA" \
    || bad "kernel lama tak menerima pesan dari kernel baru"
  TSM2=$(date +%s000)
  put $B "$TOPIC" "msg:$BID:$TSM2" '{"text":"lama ke baru"}' >/dev/null
  S2=0; for i in $(seq 1 45); do
    S2=$(curl -s "$A/docs/entries?topic=$TOPIC" | q 'int("msg:'$BID':'$TSM2'" in d.get("entries",{}))')
    [ "$S2" = "1" ] && break; sleep 2; done
  [ "$S2" = "1" ] && ok "pesan dari kernel LAMA sampai di kernel BARU (arah balik juga)" \
    || bad "kernel baru tak menerima pesan dari kernel lama"
  sehat $A && sehat $B && ok "kedua kernel tetap sehat berdampingan" \
    || bad "salah satu kernel tumbang saat bicara dgn versi lain"
  sabot skew-versi && $DK network connect $NET $CB >/dev/null 2>&1
fi
fi

# ---------------------------------------------------------------- payload-rusak
if run payload-rusak; then
echo
echo "== PAYLOAD RUSAK: kiriman sampah dari peer → ditolak, daemon tetap berdiri =="
lapor_sabot payload-rusak
# Skenario `ketahanan-payload-rusak-tak-crash`. Data dari peer = data dari orang asing.
# Bagian `tahan` di dchat-transport-e2e.sh sudah menguji JSON rusak, topic bukan-hex, dan
# value 500KB; di sini ditambahkan bentuk yang belum pernah dicoba: kunci raksasa, struktur
# bersarang dalam, byte nol di tengah teks, dan unicode yang tak valid.
nyalakan "$IMG" "$IMG"; sleep 8
ID0=$(eid $A)
KIRIM=(
  '{"topic":"bukan-hex-sama-sekali","key":"msg:x:1","value":"halo"}'
  '{"topic":"'"$TOPIC"'","key":"","value":"kunci kosong"}'
  '{"topic":"'"$TOPIC"'"}'
  'bukan json sama sekali {{{'
  '[]'
  'null'
)
for body in "${KIRIM[@]}"; do
  curl -s --max-time 15 -XPOST $A/docs/put -H 'content-type: application/json' --data-binary "$body" >/dev/null 2>&1
done
# Kunci raksasa (64 KB) dan struktur bersarang 2000 tingkat — dua bentuk yang biasanya
# menemukan batas parser, bukan batas aplikasi.
python3 -c "
import json,sys
sys.stdout.write(json.dumps({'topic':'$TOPIC','key':'msg:'+'k'*65536+':1','value':'x'}))" > /tmp/drc_big.json
curl -s --max-time 20 -XPOST $A/docs/put -H 'content-type: application/json' --data-binary @/tmp/drc_big.json >/dev/null 2>&1
python3 -c "
import json,sys
v='['*2000+']'*2000
sys.stdout.write(json.dumps({'topic':'$TOPIC','key':'msg:sarang:1','value':v}))" > /tmp/drc_deep.json
curl -s --max-time 20 -XPOST $A/docs/put -H 'content-type: application/json' --data-binary @/tmp/drc_deep.json >/dev/null 2>&1
# Byte nol & unicode rusak di dalam value — kalau ini lolos ke store, ia akan meledak jauh
# kemudian, di penerima, saat dirender.
python3 -c "
import json,sys
sys.stdout.write(json.dumps({'topic':'$TOPIC','key':'msg:nol:1','value':'a b\ud800c'}))" > /tmp/drc_nul.json
curl -s --max-time 20 -XPOST $A/docs/put -H 'content-type: application/json' --data-binary @/tmp/drc_nul.json >/dev/null 2>&1

sabot payload-rusak && { $DK kill $CA >/dev/null 2>&1; sleep 2; }
sehat $A && ok "daemon tetap menjawab sesudah 10 bentuk kiriman rusak" \
  || bad "daemon tumbang oleh kiriman rusak"
[ "$(eid $A)" = "$ID0" ] && ok "endpoint_id tak berubah (tak restart diam-diam menutupi crash)" \
  || bad "identitas berubah — daemon restart diam-diam, 'tetap sehat' di atas tak sah"
# Dan sesudah semua itu, jalur normalnya masih harus bekerja.
TSM=$(date +%s000)
put $A "$TOPIC" "msg:$AID:$TSM" '{"text":"masih waras"}' \
  && ok "tulisan normal masih diterima sesudah rentetan sampah" \
  || bad "jalur normal ikut rusak sesudah kiriman sampah"
fi

echo
echo "== RINGKAS: $LULUS lulus, $GAGAL gagal =="
[ -n "$PALSU" ] && echo "   (PALSU=$PALSU aktif — hasil MERAH di atas adalah yang diharapkan)"
[ "$LULUS" = "0" ] && [ "$GAGAL" = "0" ] && { echo "   NOL asersi dijalankan — itu KEGAGALAN, bukan kelulusan"; exit 1; }
echo "Bersih-bersih: $DK rm -f $CA $CB && $DK network rm $NET"
exit $([ $GAGAL -eq 0 ] && echo 0 || echo 1)
