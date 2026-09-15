#!/bin/bash
# Regresi transport DChat lintas-peer — dua p2pd POLOS (kernel saja, tanpa Laravel/browser)
# di VPS kemenpora-dev. Menjawab pertanyaan yang selama ini cuma bisa dijawab dengan menatap UI:
# apakah pesan/receipt/reaksi berbentuk DChat benar-benar merambat LIVE, apakah titipan 1:1
# selamat kalau salah satu daemon mati, dan apakah ghost kontak dipangkas lintas host.
#
# KENAPA KERNEL POLOS, BUKAN HARNESS APLIKASI: kalau diuji lewat DChat penuh lalu gagal, kita
# tak tahu apakah yang salah gossip, store, atau Svelte. Di sini tiap asersi menunjuk satu
# lapisan. Konsekuensinya juga harus jujur: skrip ini TIDAK menguji UI DChat sama sekali —
# ia menguji lantai yang UI itu berdiri di atasnya.
#
# Pakai:
#   bash plugins/DChat/harness/dchat-transport-e2e.sh            # semua bagian
#   bash plugins/DChat/harness/dchat-transport-e2e.sh --only=live
#     bagian: live | gemuk | penjaga | grup | sentinel | sentinel-tunda | sentinel-campur
#             | restart-doc | mailbox | inbox | tahan | ghost | custody | dorong-feed | kuota
#
#   sentinel-tunda   tarikan sesudah colekan yang GAGAL: dijadwalkan ulang dgn backoff, dan
#                    percobaan terakhir dialihkan ke peer LAIN. Penulis dibekukan `docker pause`
#                    (bukan `stop` — pause bikin dial menggantung sampai timeout, persis
#                    NAT/hole-punch gagal; stop menolak seketika, jalur galat yang lain).
#                      IMG=p2pd:tarik-lama ... --only=sentinel-tunda  → harus MERAH
#                      IMG=p2pd:lv         ... --only=sentinel-tunda  → harus HIJAU
#
#   sentinel-campur  DUA versi kernel dalam SATU swarm — peer lama ditaruh di TENGAH rantai,
#                    jadi peer di hilirnya cuma bisa menerima kalau peer lama tetap merelai
#                    colekan yang tak ia mengerti. Butuh image kedua (sekali):
#                      git archive 2f05bf4 daemons/p2p | tar -x -C /tmp/old-src
#                      docker --context kemenpora-dev build -t p2pd:pre-sentinel \
#                        -f /tmp/old-src/daemons/p2p/Dockerfile /tmp/old-src/daemons/p2p
#                      PEER_LAMA="3 5" bash ... --only=sentinel-campur
#
#   sentinel    muatan kebesaran merambat ke SELURUH swarm lewat colekan mungil + tarikan ALPN.
#               Topologinya RANTAI (peer i cuma kenal peer i-1), jadi peer ujung tak punya
#               jalur dial langsung ke penulis — kalau isinya sampai, colekannya benar-benar
#               merambat. Dgn members=semua-peer (gaya `grup`), asersinya kosong.
#                 IMG=p2pd:sentinel-lama ... --only=sentinel  → harus MERAH
#                 IMG=p2pd:lv            ... --only=sentinel  → harus HIJAU
#
#   inbox       titipan yang mendarat saat TAK ADA pelanggan SSE sama sekali. Bagian ini
#               sengaja tak pernah membuka `/events`: dulu pesan begitu hilang selamanya
#               (dipancarkan ke nol pendengar, lalu dedupe menolak kiriman ulangnya).
#                 IMG=p2pd:inbox-lama ... --only=inbox   → harus MERAH (route /mailbox/inbox 404)
#                 IMG=p2pd:lv         ... --only=inbox   → harus HIJAU
#               Uji jatah per-pengirim WAJIB menurunkan plafonnya, kalau tidak bagian itu
#               dilewati (dan lulus tanpa menguji apa pun). Amplop mailbox berhenti di 512KB
#               — ciphertext diserialisasi jadi ARRAY ANGKA JSON, jadi payload di atas ~120KB
#               tak pernah mendarat sama sekali; "kirim yang besar-besar" bukan tuas yang ada:
#                 P2P_MAILBOX_INBOX_PER_SENDER_BYTES=200000 bash ... --only=inbox
#
#   kuota       direktori blob berhenti tumbuh selamanya, tanpa memakan yang masih dirujuk.
#               WAJIB dijalankan dgn kuota kecil + tenggang/TTL dimatikan, kalau tidak plafon
#               8 GiB default tak pernah tersentuh dan bagian ini lulus tanpa menguji apa pun:
#                 P2P_BLOB_MAX_BYTES=6291456 P2P_BLOB_GRACE_MS=0 P2P_BLOB_TTL_SECS=0 \
#                 P2P_BLOB_TICK_SECS=20 bash ... --only=kuota
#               Bukti merah→hijau (terukur 2026-08-15): IMG=p2pd:blob-lama → 5 gagal, dan yang
#               menangkapnya KONTROL NEGATIF ("blob tertua memang tersapu") — lima asersi lain
#               lolos hijau untuk fitur yang belum ada. IMG=p2pd:lv → 10/10.
#
#   gemuk       tangga ukuran: sampai berapa besar broadcast gossip masih LIVE (~20 menit)
#   penjaga     versi ringkas utk bukti merah→hijau batas frame (~3 menit):
#                 IMG=p2pd:lv-lama ... --only=penjaga   → harus MERAH
#                 IMG=p2pd:lv-fix  ... --only=penjaga   → harus HIJAU
#   grup        fan-out satu penulis ke N-1 penerima; GRUP_N=8 (default) atau 5
#   restart-doc berapa lama MergeDoc live pulih sesudah salah satu peer restart
#
# ATURAN UKUR yang berlaku di semua bagian di atas: "live" HANYA dibaca dari delta
# `msgs_data_recv` di PENERIMA. Delta `msgs_data_sent` pengirim TIDAK sah — iroh-gossip
# menaikkannya sebelum byte menyentuh kabel, jadi ia tetap naik walau frame-nya ditolak.
# `/topics` pembukuan sendiri, `/docs/entries` tak bisa memisahkan live dari catch-up.
#
# Prasyarat (sekali):
#   docker --context kemenpora-dev build -t p2pd:lv -f daemons/p2p/Dockerfile daemons/p2p
# Skrip ini yang menyalakan/mematikan containernya sendiri + membuka tunnel SSH.
#
# CATATAN --allow-origin: JANGAN isi '*' — tower-http panic saat boot
# ("Wildcard origin cannot be passed to AllowOrigin::list"), daemon mati sebelum melayani apa pun.
set -uo pipefail

DK="docker --context kemenpora-dev"
HOST=root@72.62.122.22
# Nama image dijadikan variabel supaya bukti "merah dulu, hijau kemudian" bisa diulang:
#   IMG=p2pd:lv-lama bash ... --only=gemuk   → harus MERAH
#   IMG=p2pd:lv      bash ... --only=gemuk   → harus HIJAU
IMG="${IMG:-p2pd:lv}"
A=http://127.0.0.1:13141
B=http://127.0.0.1:13142
# Peer ketiga khusus bagian `custody`: titipan byte butuh TIGA pihak (pengirim, penitip,
# penerima) — dgn dua peer saja, "pengirim hilang selamanya" mustahil diperagakan.
C=http://127.0.0.1:13143
CA=lvpeer-a; CB=lvpeer-b; CC=lvpeer-c
ONLY="${1:---only=semua}"; ONLY="${ONLY#--only=}"
LULUS=0; GAGAL=0

ok()  { echo "  ✓ $1"; LULUS=$((LULUS+1)); }
bad() { echo "  ✗ $1"; GAGAL=$((GAGAL+1)); }
run() { case "$ONLY" in semua|"$1") return 0;; *) return 1;; esac; }

# Helper JSON: file .py terpisah, BUKAN python3 -c ber-f-string di dalam string bash.
# Pelajaran mahal 2026-08-15: kutipan f-string yang ter-escape gagal diam-diam, keluarannya
# string kosong, dan asersinya melaporkan GAGAL untuk produk yang sebenarnya benar.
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

# Pembangun JSON /docs/put — value sebesar apa pun tanpa menyentuh quoting bash sama sekali.
# Value-nya ACAK, bukan "xxxx…" berulang: Automerge mengompresi kolomnya, jadi value 256 KB
# berulang cuma jadi snapshot 396 byte dan ukuran value berhenti jadi tuas yang setia
# (terukur 2026-08-15). Dengan hex acak, SZ ≈ S + overhead.
PYPUT=$(mktemp); cat > "$PYPUT" <<'PY'
import sys, json, os
topic, key, n = sys.argv[1], sys.argv[2], int(sys.argv[3])
sys.stdout.write(json.dumps({"topic": topic, "key": key, "value": os.urandom((n + 1) // 2).hex()[:n]}))
PY

# ---------------------------------------------------------------- instrumen gossip
# ATURAN UKUR (20260815-01/-02): live vs catch-up HANYA bisa dipisah lewat metrik actor
# iroh-gossip. `/topics` itu pembukuan kita sendiri (source: presence-bookkeeping) dan
# `/docs/entries` tak bisa membedakan keduanya — catch-up ALPN membuat hasil akhirnya identik.
#
# Dan hanya kolom RECV di PENERIMA yang sah: `msgs_data_sent` dinaikkan saat OutEvent dibuat
# (iroh-gossip proto/state.rs:333), yaitu SEBELUM byte-nya menyentuh kabel — jadi delta
# pengirim tetap naik walau frame-nya ditolak `WriteError::TooLarge`. Ia informatif, bukan bukti.
gsnap() {   # → "sent recv sent_size recv_size neighbor_up neighbor_down"
  curl -s --max-time 10 "$1/gossip/stats" | q '" ".join(str(d[k]) for k in
    ("msgs_data_sent","msgs_data_recv","msgs_data_sent_size","msgs_data_recv_size",
     "neighbor_up","neighbor_down"))'
}
recv_of() { gsnap "$1" | cut -d' ' -f2; }
ndown_of() { gsnap "$1" | cut -d' ' -f6; }
# Ukuran snapshot yang BENAR-BENAR disiarkan: `write_and_broadcast` (doc.rs) menyiarkan
# `store.save_bytes()` — isi yang sama dengan yang baru ditulis `store.save()` ke file ini.
# runtime_dir = induk dari --identity (cli.rs), di container ini = /data.
docsize() { $DK exec "$1" stat -c%s "/data/docs/$2.automerge" 2>/dev/null || echo -1; }

# Tunggu sampai penerima benar-benar MENERIMA byte gossip. → "delta detik"
wait_recv() {  # $1=url penerima  $2=baseline recv  $3=batas detik
  local i now
  for i in $(seq 1 "$3"); do
    now=$(recv_of "$1")
    if [ "${now:-0}" -gt "${2:-0}" ] 2>/dev/null; then echo "$((now - $2)) $i"; return 0; fi
    sleep 1
  done
  echo "0 $3"; return 1
}

# Satu put + vonisnya. → "delta detik entry sz"
probe_put() {  # $1=url penulis $2=container penulis $3=url pengukur $4=topic $5=key $6=byte $7=batas
  local base rd
  base=$(recv_of "$3")
  python3 "$PYPUT" "$4" "$5" "$6" > /tmp/dte_put.json
  curl -s -XPOST "$1/docs/put" -H 'content-type: application/json' \
    --data-binary @/tmp/dte_put.json >/dev/null
  rd=$(wait_recv "$3" "$base" "$7")
  echo "$rd $(curl -s "$3/docs/entries?topic=$4" | q 'sum(1 for k in d.get("entries",{}) if k=="'$5'")') $(docsize "$2" "$4")"
}

# SP = PID pendengar SSE. WAJIB dipagari "kalau kosong" — `kill 0` bukan no-op, ia mengirim
# sinyal ke SELURUH process group, jadi skripnya membunuh dirinya sendiri (exit 144). Baru
# tersingkap saat bagian `gemuk` ditambahkan: ia tak pernah memasang pendengar SSE sama sekali.
SP=""
cleanup() { [ -n "$SP" ] && { kill "$SP"; wait "$SP"; } 2>/dev/null; rm -f "$PYQ" "$PYPUT"; }
trap cleanup EXIT

# Bagian `grup` butuh swarm yang lebih besar dari tiga. Peer tambahan HANYA dinyalakan saat
# bagian itu ikut dijalankan — menyalakan delapan container untuk uji `live` cuma memperlambat.
# GRUP_N=5 dipakai sebagai pembanding bersih: N=8 duduk persis di CATCH_UP_PEER_CAP/
# CATCH_UP_CONCURRENCY (fabric.rs), jadi hasil N=8 saja tak bisa memisahkan batas fan-out
# catch-up dari perilaku broadcast.
GRUP_N="${GRUP_N:-8}"
LETTERS=(a b c d e f g h)
NPEER=3
run grup && NPEER=$GRUP_N
run sentinel && NPEER=$GRUP_N
run sentinel-tunda && NPEER=$GRUP_N
run sentinel-campur && NPEER=$GRUP_N

# Bagian `sentinel-campur` menjalankan DUA versi kernel dalam SATU swarm. Indeks peer yang
# memakai image lama diberikan lewat PEER_LAMA (default 3 dan 5 — di tengah rantai, jadi peer
# di HILIR-nya hanya bisa menerima kalau peer lama tetap merelai colekan yang tak ia mengerti).
IMG_OLD="${IMG_OLD:-p2pd:pre-sentinel}"
PEER_LAMA="${PEER_LAMA:-3 5}"
run sentinel-campur || PEER_LAMA=""
img_utk() {  # $1 = indeks peer → nama image yang dipakai
  local i
  for i in $PEER_LAMA; do [ "$i" = "$1" ] && { echo "$IMG_OLD"; return; }; done
  echo "$IMG"
}
PEERS=(); FWD=()
for i in $(seq 0 $((NPEER - 1))); do
  PEERS+=("lvpeer-${LETTERS[$i]}:$((13141 + i))")
  FWD+=(-L "$((13141 + i)):127.0.0.1:$((13141 + i))")
done

echo "== Siapkan $NPEER peer di VPS (image $IMG${PEER_LAMA:+, lama=$IMG_OLD utk peer $PEER_LAMA}) =="
$DK network create lvdiag >/dev/null 2>&1
$DK rm -f "${LETTERS[@]/#/lvpeer-}" >/dev/null 2>&1
IDX=-1
for n in "${PEERS[@]}"; do
  c="${n%%:*}"; p="${n##*:}"; IDX=$((IDX + 1)); PIMG=$(img_utk "$IDX")
  [ "$PIMG" != "$IMG" ] && echo "  peer $IDX ($c) memakai image LAMA: $PIMG"
  $DK run -d --name "$c" --network lvdiag -p 127.0.0.1:$p:3040 \
    -e RUST_LOG="${RUST_LOG_P2PD:-info,iroh_gossip=debug}" \
    -e P2P_LIVENESS_TTL_MS=60000 -e P2P_LIVENESS_GRACE_MS=30000 \
    -e P2P_LIVENESS_FAIL_STREAK=2 \
    -e P2P_BLOB_MAX_BYTES="${P2P_BLOB_MAX_BYTES:-}" \
    -e P2P_BLOB_TTL_SECS="${P2P_BLOB_TTL_SECS:-}" \
    -e P2P_BLOB_GRACE_MS="${P2P_BLOB_GRACE_MS:-}" \
    -e P2P_BLOB_ADOPT_GRACE_MS="${P2P_BLOB_ADOPT_GRACE_MS:-}" \
    -e P2P_BLOB_TICK_SECS="${P2P_BLOB_TICK_SECS:-}" \
    -e P2P_MAILBOX_INBOX_MAX_BYTES="${P2P_MAILBOX_INBOX_MAX_BYTES:-}" \
    -e P2P_MAILBOX_INBOX_PER_SENDER_BYTES="${P2P_MAILBOX_INBOX_PER_SENDER_BYTES:-}" \
    "$PIMG" --addr 0.0.0.0:3040 --identity /data/identity.key \
    --allow-origin http://localhost:5758 >/dev/null
done
# Tunnel lama WAJIB mati dulu — kalau tidak, ssh gagal bind & seluruh skrip mati di sini.
# Pola pkill mengacu ke argumen FORWARD-nya, bukan urutan flag (yang bisa berbeda).
pkill -f "13141:127.0.0.1:13141" 2>/dev/null; sleep 1
ssh -f -N -o ExitOnForwardFailure=yes "${FWD[@]}" $HOST || exit 1
sleep 10

AID=$(curl -s $A/identity | q 'd["endpoint_id"]')
BID=$(curl -s $B/identity | q 'd["endpoint_id"]')
CID=$(curl -s $C/identity | q 'd["endpoint_id"]')
[ -n "$AID" ] && [ -n "$BID" ] && [ -n "$CID" ] || { echo "daemon tak menjawab lewat tunnel"; exit 1; }
echo "  A=${AID:0:12}…  B=${BID:0:12}…  C=${CID:0:12}…"
$DK logs $CA 2>&1 | grep -a "liveness policy" | tail -1 | sed 's/^/  /'
# Kebijakan blob ikut dicetak dgn alasan yang sama: tanpa jejak ini, "fix tak jalan" tak bisa
# dibedakan dari "binary lama masih jalan" — dan bagian `kuota` di bawah bergantung penuh pada
# env yang benar-benar sampai ke daemon.
$DK logs $CA 2>&1 | grep -a "blob quota policy" | tail -1 | sed 's/^/  /'

# URL + endpoint_id SEMUA peer yang menyala (bagian `grup` butuh lebih dari tiga).
URLS=(); EIDS=()
for i in $(seq 0 $((NPEER - 1))); do
  u="http://127.0.0.1:$((13141 + i))"
  URLS+=("$u"); EIDS+=("$(curl -s $u/identity | q 'd["endpoint_id"]')")
done

# Topic 1:1 ala DChat = sha256 pasangan endpoint_id TERURUT digabung ':' — persis `topicFor()`
# di resources/js/plugins/dchat/lib/topic.js. Pemisah ':' sempat HILANG di sini sampai
# 2026-08-20: hasilnya topic yang sah (uji tetap hijau, kedua sisi pakai rumus yang sama) tapi
# BUKAN topic yang dipakai DChat — sementara header skrip ini mengaku memakai "kunci doc yang
# persis dipakai DChat". Ketahuan saat membaca doc percakapan browser sungguhan lewat rumus
# lama: 0 entri untuk layar yang memuat lima pesan.
TOPIC=$(python3 -c "
import hashlib; ids=sorted(['$AID','$BID'])
print(hashlib.sha256(':'.join(ids).encode()).hexdigest())")

# ---------------------------------------------------------------- live
if run live; then
echo
echo "== LIVE: pesan/receipt/reaksi merambat seketika (bukan catch-up) =="
curl -s -XPOST $A/docs -H 'content-type: application/json' -d "{\"topic\":\"$TOPIC\",\"members\":[\"$BID\"]}" >/dev/null
curl -s -XPOST $B/docs -H 'content-type: application/json' -d "{\"topic\":\"$TOPIC\",\"members\":[\"$AID\"]}" >/dev/null
sleep 12   # catch-up subscribe selesai di sini; apa pun sesudah ini = push realtime

SSE=/tmp/dte_b.log; : > $SSE
curl -sN --max-time 45 $B/events > $SSE & SP=$!; sleep 3
M="m$(date +%s)"
curl -s -XPOST $A/docs/put -H 'content-type: application/json' \
  -d "{\"topic\":\"$TOPIC\",\"key\":\"msg:$M\",\"value\":\"{\\\"text\\\":\\\"halo\\\"}\"}" >/dev/null
for i in $(seq 1 20); do grep -q "$M" $SSE && break; sleep 1; done
{ kill ${SP:-0}; wait ${SP:-0}; } 2>/dev/null
grep -q "$M" $SSE && ok "B dapat frame SSE msg:$M (push realtime)" || bad "B tak dapat frame dalam 20s"
G=$(curl -s "$B/docs/entries?topic=$TOPIC" | q 'sum(1 for k in d.get("entries",{}) if "'$M'" in k)')
[ "$G" = "1" ] && ok "isi pesan tersimpan di store B" || bad "store B tak punya msg (=$G)"

SSE2=/tmp/dte_a.log; : > $SSE2
curl -sN --max-time 45 $A/events > $SSE2 & SP=$!; sleep 3
M2="r$(date +%s)"
curl -s -XPOST $B/docs/put -H 'content-type: application/json' \
  -d "{\"topic\":\"$TOPIC\",\"key\":\"msg:$M2\",\"value\":\"{\\\"text\\\":\\\"balas\\\"}\"}" >/dev/null
for i in $(seq 1 20); do grep -q "$M2" $SSE2 && break; sleep 1; done
{ kill ${SP:-0}; wait ${SP:-0}; } 2>/dev/null
grep -q "$M2" $SSE2 && ok "arah balik B→A juga live" || bad "arah balik tak sampai"

curl -s -XPOST $B/docs/put -H 'content-type: application/json' -d "{\"topic\":\"$TOPIC\",\"key\":\"receipt:$M:$BID\",\"value\":\"1\"}" >/dev/null
curl -s -XPOST $B/docs/put -H 'content-type: application/json' -d "{\"topic\":\"$TOPIC\",\"key\":\"react:$M:$BID\",\"value\":\"👍\"}" >/dev/null
sleep 8
R=$(curl -s "$A/docs/entries?topic=$TOPIC" | q 'sum(1 for k in d.get("entries",{}) if k.startswith(("receipt:","react:")))')
[ "${R:-0}" -ge 2 ] 2>/dev/null && ok "receipt+reaksi sampai di A (=$R)" || bad "receipt/reaksi tak sampai (=$R)"

# Satu orang satu reaksi: kunci sama → LWW menimpa, bukan menumpuk jadi dua baris.
curl -s -XPOST $B/docs/put -H 'content-type: application/json' -d "{\"topic\":\"$TOPIC\",\"key\":\"react:$M:$BID\",\"value\":\"🎉\"}" >/dev/null
sleep 8
V=$(curl -s "$A/docs/entries?topic=$TOPIC" | q 'd.get("entries",{}).get("react:'$M':'$BID'","")')
N=$(curl -s "$A/docs/entries?topic=$TOPIC" | q 'sum(1 for k in d.get("entries",{}) if k.startswith("react:'$M':"))')
[ "$V" = "🎉" ] && [ "$N" = "1" ] && ok "react-ulang MENIMPA (1 kunci)" || bad "react-ulang tak menimpa (v=$V n=$N)"

# Bukti kedua yang tak lewat pembukuan presence kita sendiri (lihat 20260815-01):
# metrik actor iroh-gossip, dihitung di dalam crate.
echo "  gossip A sent/recv = $(curl -s $A/gossip/stats | q 'str(d["msgs_data_sent"])+"/"+str(d["msgs_data_recv"])')"
echo "  gossip B sent/recv = $(curl -s $B/gossip/stats | q 'str(d["msgs_data_sent"])+"/"+str(d["msgs_data_recv"])')"
fi

# ---------------------------------------------------------------- gemuk
if run gemuk; then
echo
echo "== GEMUK: sampai ukuran berapa broadcast gossip masih LIVE? =="
# Pertanyaannya bukan "sampai atau tidak" — catch-up ALPN (MAX_SNAPSHOT 32MB) selalu
# menambal, jadi /docs/entries akan terlihat benar berapa pun ukurannya. Yang dicari:
# ambang di mana byte berhenti mengalir lewat gossip, dan APA yang rusak saat itu.
#
# doc.rs `write_and_broadcast` menyiarkan SNAPSHOT AUTOMERGE PENUH tiap put, jadi yang
# menentukan adalah ukuran snapshot (SZ), bukan ukuran value (S). S cuma tuasnya.
STAMP=$(date +%s)

# Kanal kontrol: menjawab "apakah kanal ke tetangga masih hidup" — WAJIB topik terpisah,
# karena topik yang barusan dikirimi pesan kebesaran snapshotnya sudah terlanjur gemuk.
#
# Modenya EPHEMERAL, bukan MergeDoc. Alasannya bukan selera: `docs/put` menumpuk state, jadi
# snapshot topik kontrolnya ikut tumbuh tiap pemeriksaan dan pada akhirnya melewati ambang
# yang sedang kita cari — kontrolnya meracuni dirinya sendiri, lalu melaporkan "kanal mati"
# untuk kanal yang sebenarnya sehat (terbukti 2026-08-15: empat anak tangga berturut
# dilewati karena ini). Ephemeral tak menyimpan apa pun: payloadnya mungil dan TETAP mungil.
CTRL=$(python3 -c "import hashlib;print(hashlib.sha256(b'gemuk-ctrl-$STAMP').hexdigest())")
curl -s -XPOST $A/topics/subscribe -H 'content-type: application/json' \
  -d "{\"topic\":\"$CTRL\",\"mode\":\"ephemeral\",\"members\":[\"$BID\"]}" >/dev/null
curl -s -XPOST $B/topics/subscribe -H 'content-type: application/json' \
  -d "{\"topic\":\"$CTRL\",\"mode\":\"ephemeral\",\"members\":[\"$AID\"]}" >/dev/null
sleep 12

ctrl_hidup() {  # → 0 (sukses) kalau kanal kontrol masih mengantar live
  local base r
  base=$(recv_of $B)
  curl -s -XPOST $A/topics/publish -H 'content-type: application/json' \
    -d "{\"topic\":\"$CTRL\",\"payload\":\"aGlkdXA=\"}" >/dev/null
  r=$(wait_recv $B "$base" 20)
  [ "$(echo "$r" | cut -d' ' -f1)" != "0" ]
}
GEMUK_SAH=1
ctrl_hidup && ok "kanal kontrol A→B hidup sebelum tangga dimulai" \
  || { bad "kanal kontrol tak pernah hidup — seluruh bagian gemuk TAK SAH"; GEMUK_SAH=0; }

# Biseksi berjalan di S (tuas yang kita kendalikan); SZ cuma DILAPORKAN, karena ia hasil
# kompresi Automerge dan tak bisa diminta langsung.
SLO=0; SHI=0        # S terbesar yang live / S terkecil yang gagal
LO=0; HI=0          # SZ padanannya
tangga() {    # $1 = ukuran value (byte)
  local S=$1 T r delta detik entry sz nd0 nd1 sisa tries=0
  # WAJIB: tunggu kanal pulih dulu. Satu put kebesaran memutus koneksi ke tetangga, jadi
  # anak tangga BERIKUTNYA akan terbaca "DROP" hanya karena kanalnya masih rusak — bukan
  # karena ukurannya. Tanpa pagar ini biseksinya mengukur sisa kerusakan (terbukti
  # 2026-08-15: S=4224 dilaporkan drop padahal S=4096 baru saja live).
  local t_mulai; t_mulai=$(date +%s)
  until ctrl_hidup; do
    tries=$((tries + 1))
    if [ $tries -ge 12 ]; then
      echo "  · S=$S DILEWATI — kanal kontrol tak pulih dalam $(( $(date +%s) - t_mulai ))s"; return 1
    fi
    sleep 10
  done
  [ $tries -gt 0 ] && echo "      (kanal pulih sesudah $(( $(date +%s) - t_mulai ))s)"
  T=$(python3 -c "import hashlib;print(hashlib.sha256(b'gemuk-$S-$STAMP').hexdigest())")
  curl -s -XPOST $A/docs -H 'content-type: application/json' -d "{\"topic\":\"$T\",\"members\":[\"$BID\"]}" >/dev/null
  curl -s -XPOST $B/docs -H 'content-type: application/json' -d "{\"topic\":\"$T\",\"members\":[\"$AID\"]}" >/dev/null
  sleep 12
  nd0=$(ndown_of $B)
  r=$(probe_put $A $CA $B "$T" "pad" "$S" 20)
  delta=$(echo "$r" | cut -d' ' -f1); detik=$(echo "$r" | cut -d' ' -f2)
  entry=$(echo "$r" | cut -d' ' -f3); sz=$(echo "$r" | cut -d' ' -f4)
  nd1=$(ndown_of $B)
  if [ "$delta" != "0" ]; then
    SLO=$S; LO=$sz
    printf "  · S=%-9s SZ=%-9s LIVE-OK (recv+%s dalam %ss)\n" "$S" "$sz" "$delta" "$detik"
  else
    SHI=$S; HI=$sz
    if ctrl_hidup; then sisa="kanal kontrol MASIH hidup → pesan besarnya yang dijatuhkan"
    else sisa="kanal kontrol IKUT MATI → koneksi ke tetangga yang putus"; fi
    printf "  · S=%-9s SZ=%-9s GOSSIP-DROP (entry=%s ndown %s→%s) %s\n" \
      "$S" "$sz" "$entry" "$nd0" "$nd1" "$sisa"
    [ "$entry" = "1" ] && echo "      ↳ isinya TETAP sampai — ditambal catch-up, bukan gossip"
    return 1
  fi
}

[ "$GEMUK_SAH" = "1" ] && for S in 512 1024 2048 4096 8192 65536; do tangga $S || break; done

if [ "$SHI" != "0" ] && [ "$SLO" != "0" ]; then
  echo "  · AMBANG terkurung: SZ $LO byte masih live, SZ $HI byte sudah drop"
  echo "    (DEFAULT_MAX_MESSAGE_SIZE iroh-gossip = 4096, ada di antara keduanya;"
  echo "     write_frame menolak frame yang panjangnya >= batas itu)"
  # SENGAJA TANPA BISEKSI. Ia mustahil di sini: satu put kebesaran membunuh koneksi ke
  # tetangga dan koneksi itu TAK PULIH (terukur 2026-08-15: empat pemeriksaan kontinu,
  # ~375 detik masing-masing, semuanya mati). Jadi anak tangga sesudah kegagalan pertama
  # mengukur sisa kerusakan, bukan ukuran — persis kesimpulan palsu yang nyaris kutulis.
  # Angka pastinya juga tak dibutuhkan: penjagaan di kernel memakai konstanta crate-nya
  # sendiri, bukan hasil ukur.
  bad "broadcast gossip berhenti live di SZ antara $LO dan $HI byte, dan koneksinya tak pulih"
elif [ "$SHI" = "0" ]; then
  ok "semua anak tangga sampai S=64KB tetap LIVE-OK — hipotesis batas 4096 GUGUR"
fi

echo "  · log pengirim (cari TooLarge / koneksi putus):"
$DK logs --since 300s $CA 2>&1 | grep -aiE "too large|toolarge|send loop|connection.*(clos|lost|err)" | tail -5 | sed 's/^/      /'
fi

# ---------------------------------------------------------------- penjaga
if run penjaga; then
echo
echo "== PENJAGA: satu tulisan kebesaran tak boleh membunuh kanal ke tetangga =="
# Uji merah→hijau yang ringkas (bagian `gemuk` butuh ~20 menit; ini ~3 menit):
#   IMG=p2pd:lv-lama  → MERAH: kanal kontrol mati, isi tak sampai
#   IMG=p2pd:lv-fix   → HIJAU: kanal kontrol hidup, isi tetap sampai lewat dorongan terarah
#
# Perhatikan `recv_delta` gossip SENGAJA bukan asersi di sini. Sesudah perbaikan, snapshot
# kebesaran memang TIDAK disiarkan — jadi delta 0 itu perilaku yang diinginkan, bukan cacat.
# Yang membedakan produk benar dari produk rusak ada di dua hal lain di bawah.
PSTAMP=$(date +%s)
PCTRL=$(python3 -c "import hashlib;print(hashlib.sha256(b'penjaga-ctrl-$PSTAMP').hexdigest())")
curl -s -XPOST $A/topics/subscribe -H 'content-type: application/json' \
  -d "{\"topic\":\"$PCTRL\",\"mode\":\"ephemeral\",\"members\":[\"$BID\"]}" >/dev/null
curl -s -XPOST $B/topics/subscribe -H 'content-type: application/json' \
  -d "{\"topic\":\"$PCTRL\",\"mode\":\"ephemeral\",\"members\":[\"$AID\"]}" >/dev/null
# Kontak dua arah: dorongan terarah menyapa peer lewat ALPN, jadi ia harus dikenal.
curl -s -XPOST $A/crdt/contacts -H 'content-type: application/json' -d "{\"endpoint_id\":\"$BID\"}" >/dev/null
curl -s -XPOST $B/crdt/contacts -H 'content-type: application/json' -d "{\"endpoint_id\":\"$AID\"}" >/dev/null
sleep 14

pctrl_hidup() {
  local base r
  base=$(recv_of $B)
  curl -s -XPOST $A/topics/publish -H 'content-type: application/json' \
    -d "{\"topic\":\"$PCTRL\",\"payload\":\"aGlkdXA=\"}" >/dev/null
  r=$(wait_recv $B "$base" 20)
  [ "$(echo "$r" | cut -d' ' -f1)" != "0" ]
}
pctrl_hidup && ok "prasyarat: kanal kontrol hidup sebelum tulisan kebesaran" \
  || bad "prasyarat gagal — hasil di bawah tak sah"

PT=$(python3 -c "import hashlib;print(hashlib.sha256(b'penjaga-$PSTAMP').hexdigest())")
curl -s -XPOST $A/docs -H 'content-type: application/json' -d "{\"topic\":\"$PT\",\"members\":[\"$BID\"]}" >/dev/null
curl -s -XPOST $B/docs -H 'content-type: application/json' -d "{\"topic\":\"$PT\",\"members\":[\"$AID\"]}" >/dev/null
sleep 12

R=$(probe_put $A $CA $B "$PT" "besar" 8192 20)
echo "  · tulisan 8KB → SZ=$(echo "$R" | cut -d' ' -f4) byte, recv_delta gossip=$(echo "$R" | cut -d' ' -f1) (informatif, bukan asersi)"

# ASERSI 1 — kerusakan sampingan. Inilah cacat sebenarnya: koneksi ke tetangga putus untuk
# SEMUA topic, termasuk topic yang tak bersalah, dan tak pulih (terukur ~25 menit).
if pctrl_hidup; then ok "kanal kontrol SELAMAT sesudah tulisan kebesaran"
else bad "kanal kontrol MATI — satu tulisan kebesaran memutus gossip ke tetangga"; fi

# ASERSI 2 — isinya tetap sampai. Sesudah perbaikan ini ditanggung dorongan terarah
# (merge-sync dua arah), bukan gossip. Sebelum perbaikan, tak ada yang mendorongnya.
GOT=0
for i in $(seq 1 20); do
  [ "$(curl -s "$B/docs/entries?topic=$PT" | q 'sum(1 for k in d.get("entries",{}) if k=="besar")')" = "1" ] \
    && { GOT=$i; break; }
  sleep 3
done
[ "$GOT" != "0" ] && ok "isi tulisan kebesaran SAMPAI di B (t+$((GOT * 3))s)" \
  || bad "isi tulisan kebesaran tak pernah sampai dalam 60s"
fi

# ---------------------------------------------------------------- dorong-feed
if run dorong-feed; then
echo
echo "== DORONG-FEED: event feed kebesaran sampai TANPA satu pun catch-up =="
# Uji yang paling mudah menipu di seluruh berkas ini. Di harness aplikasi, event feed yang
# "sampai" hampir selalu ditarik `catalog:catch-up` yang kebetulan jalan bersamaan — bukan
# didorong penerbitnya. Di sini TIDAK ADA catch-up sama sekali: satu append, lalu diam.
# Kalau ia sampai, dorongan terarahnya benar-benar bekerja.
FSTAMP=$(date +%s)
FEED=$(python3 -c "import hashlib;print(hashlib.sha256(b'dorong-$FSTAMP').hexdigest())")
curl -s -XPOST $A/crdt/contacts -H 'content-type: application/json' -d "{\"endpoint_id\":\"$BID\"}" >/dev/null
curl -s -XPOST $B/crdt/contacts -H 'content-type: application/json' -d "{\"endpoint_id\":\"$AID\"}" >/dev/null
sleep 6
curl -s -XPOST $A/feed/subscribe -H 'content-type: application/json' -d "{\"feed_id\":\"$FEED\",\"members\":[\"$BID\"]}" >/dev/null
curl -s -XPOST $B/feed/subscribe -H 'content-type: application/json' -d "{\"feed_id\":\"$FEED\",\"members\":[\"$AID\"]}" >/dev/null
sleep 14

fcount() { curl -s "$1/feed/inventory?feed_id=$FEED" | q 'len(d.get("inventory", d.get("events", [])))'; }
echo "  · inventory awal: A=$(fcount $A) B=$(fcount $B)"

# ~6KB > GOSSIP_PAYLOAD_LIMIT → wajib lewat dorongan terarah, bukan gossip.
python3 -c "
import base64,json,os,sys
sys.stdout.write(json.dumps({'feed_id':'$FEED','app':'uji','payload':base64.b64encode(os.urandom(6000)).decode()}))" \
  > /tmp/dte_feed.json
curl -s -XPOST $A/feed/append -H 'content-type: application/json' --data-binary @/tmp/dte_feed.json | head -c 200
echo
GOT=0
for i in $(seq 1 20); do
  [ "$(fcount $B)" != "0" ] && { GOT=$i; break; }
  sleep 3
done
[ "$GOT" != "0" ] && ok "event feed kebesaran sampai di B tanpa catch-up (t+$((GOT * 3))s)" \
  || bad "event feed kebesaran TAK PERNAH sampai dalam 60s — dorongan terarah feed tak bekerja"
fi

# ---------------------------------------------------------------- grup
if run grup; then
echo
echo "== GRUP: satu penulis, $((NPEER - 1)) penerima, satu topik =="
GSTAMP=$(date +%s)
G=$(python3 -c "import hashlib;print(hashlib.sha256(b'grup-$GSTAMP').hexdigest())")
for i in $(seq 0 $((NPEER - 1))); do
  MEM=$(python3 -c "
import json,sys
ids='''${EIDS[*]}'''.split()
print(json.dumps([x for j,x in enumerate(ids) if j!=$i]))")
  curl -s -XPOST "${URLS[$i]}/docs" -H 'content-type: application/json' \
    -d "{\"topic\":\"$G\",\"members\":$MEM}" >/dev/null
done
sleep 25

# Satu putaran fan-out. → "k/total detik-sampai-terakhir"
fanout() {  # $1 = ukuran value
  local S=$1 i base k=0 last=0 now
  local BASE=()
  for i in $(seq 1 $((NPEER - 1))); do BASE+=("$(recv_of "${URLS[$i]}")"); done
  python3 "$PYPUT" "$G" "g$S" "$S" > /tmp/dte_put.json
  curl -s -XPOST "${URLS[0]}/docs/put" -H 'content-type: application/json' \
    --data-binary @/tmp/dte_put.json >/dev/null
  local seen=""; local t
  for t in $(seq 1 30); do
    k=0
    for i in $(seq 1 $((NPEER - 1))); do
      now=$(recv_of "${URLS[$i]}")
      [ "${now:-0}" -gt "${BASE[$((i - 1))]:-0}" ] 2>/dev/null && k=$((k + 1))
    done
    last=$t
    [ $k -ge $((NPEER - 1)) ] && break
    sleep 1
  done
  echo "$k/$((NPEER - 1)) ${last}s"
}

R1=$(fanout 512)
echo "  · payload 512B (di bawah ambang): $R1"
[ "${R1%%/*}" = "$((NPEER - 1))" ] && ok "fan-out penuh ke semua penerima ($R1)" \
  || bad "fan-out tak lengkap ($R1)"

# Di ATAS ambang: dijalankan terakhir karena ia merusak koneksi, jadi hasil sesudahnya tak sah.
R2=$(fanout 8192)
echo "  · payload 8KB (di atas ambang) lewat gossip: $R2"
# Angka delta recv di baris atas TIDAK menentukan lulus-gagal. Sebelum colekan sentinel ada
# (2026-08-16) ia memang nol — muatan kebesaran melewati broadcast sepenuhnya. Sesudahnya ia
# naik lagi, tapi yang mengalir cuma colekan ~190 byte, bukan muatannya. Yang menentukan tetap
# sama: apakah ISINYA sampai (lewat tarikan sesudah colekan, atau dorongan terarah).
KE=0
for t in $(seq 1 20); do
  KE=0
  for i in $(seq 1 $((NPEER - 1))); do
    [ "$(curl -s "${URLS[$i]}/docs/entries?topic=$G" | q 'sum(1 for k in d.get("entries",{}) if k=="g8192")')" = "1" ] \
      && KE=$((KE + 1))
  done
  [ $KE -ge $((NPEER - 1)) ] && break
  sleep 3
done
[ "$KE" = "$((NPEER - 1))" ] && ok "isi payload 8KB tetap sampai ke $KE/$((NPEER - 1)) penerima (dorongan terarah)" \
  || bad "isi payload 8KB cuma sampai ke $KE/$((NPEER - 1)) penerima"
fi

# ---------------------------------------------------------------- sentinel
if run sentinel; then
echo
echo "== SENTINEL: muatan kebesaran merambat ke seluruh RANTAI $NPEER peer =="
# Kenapa RANTAI, bukan mesh: peer i cuma diberi members=[peer i-1]. Dengan begitu peer
# terakhir TAK PUNYA jalur dial langsung ke penulis (peer 0) — `catch_up_with` tak bisa jadi
# jalan pintas, dan dorongan terarah penulis (cap 8, hanya peer yang ia kenal) juga tidak.
# Kalau isinya sampai ke ujung rantai, itu karena colekan merambat lewat plumtree lalu tiap
# penerima menariknya sendiri. Dgn members=semua-peer (gaya bagian `grup`), asersi ini kosong.
SSTAMP=$(date +%s)
ST=$(python3 -c "import hashlib;print(hashlib.sha256(b'sentinel-$SSTAMP').hexdigest())")
LAST=$((NPEER - 1))
for i in $(seq 0 $LAST); do
  if [ $i -eq 0 ]; then MEM="[]"; else MEM="[\"${EIDS[$((i - 1))]}\"]"; fi
  curl -s -XPOST "${URLS[$i]}/docs" -H 'content-type: application/json' \
    -d "{\"topic\":\"$ST\",\"members\":$MEM}" >/dev/null
done
sleep 25

# Kanal kontrol EPHEMERAL berpayload mungil — JANGAN `docs/put`. Dua kali dalam sesi 2026-08-15
# probe berbasis docs/put menggemukkan topik probe-nya sendiri sampai melewati ambang, lalu
# melaporkan "kanal mati" untuk kanal yang sehat (lihat `peralatan` di 20260815-06).
SCTRL=$(python3 -c "import hashlib;print(hashlib.sha256(b'sctrl-$SSTAMP').hexdigest())")
for i in 0 $LAST; do
  curl -s -XPOST "${URLS[$i]}/topics/subscribe" -H 'content-type: application/json' \
    -d "{\"topic\":\"$SCTRL\",\"members\":[\"${EIDS[0]}\",\"${EIDS[$LAST]}\"]}" >/dev/null
done
sleep 8
sctrl_hidup() {
  local base after
  base=$(recv_of "${URLS[$LAST]}")
  curl -s -XPOST "${URLS[0]}/topics/publish" -H 'content-type: application/json' \
    -d "{\"topic\":\"$SCTRL\",\"payload\":\"aGFsbw==\"}" >/dev/null
  sleep 4
  after=$(recv_of "${URLS[$LAST]}")
  [ "${after:-0}" -gt "${base:-0}" ] 2>/dev/null
}

BASE_RECV=(); for i in $(seq 1 $LAST); do BASE_RECV+=("$(recv_of "${URLS[$i]}")"); done
python3 "$PYPUT" "$ST" "besar" 8000 > /tmp/dte_sent.json   # hex ACAK, bukan huruf berulang
curl -s -XPOST "${URLS[0]}/docs/put" -H 'content-type: application/json' \
  --data-binary @/tmp/dte_sent.json >/dev/null

# ASERSI 1 — perambatan sampai UJUNG rantai.
KE=0
for t in $(seq 1 20); do
  KE=0
  for i in $(seq 1 $LAST); do
    [ "$(curl -s "${URLS[$i]}/docs/entries?topic=$ST" | q 'sum(1 for k in d.get("entries",{}) if k=="besar")')" = "1" ] \
      && KE=$((KE + 1))
  done
  [ $KE -ge $LAST ] && break
  sleep 3
done
[ "$KE" = "$LAST" ] && ok "muatan kebesaran sampai ke $KE/$LAST penerima TERMASUK ujung rantai" \
  || bad "cuma sampai ke $KE/$LAST penerima — perambatan colekan tak menembus rantai"
UJUNG=$(curl -s "${URLS[$LAST]}/docs/entries?topic=$ST" | q 'sum(1 for k in d.get("entries",{}) if k=="besar")')
[ "$UJUNG" = "1" ] && ok "peer ujung (tanpa jalur dial langsung ke penulis) menerimanya" \
  || bad "peer ujung tak menerima (=$UJUNG)"

# ASERSI 2 — kanalnya benar-benar gossip. Dgn binary lama, tulisan kebesaran melewati
# broadcast sama sekali, jadi delta recv di penerima tetap NOL. Hanya kolom RECV di PENERIMA.
NAIK=0
for i in $(seq 1 $LAST); do
  now=$(recv_of "${URLS[$i]}")
  [ "${now:-0}" -gt "${BASE_RECV[$((i - 1))]:-0}" ] 2>/dev/null && NAIK=$((NAIK + 1))
done
[ "$NAIK" -gt 0 ] && ok "byte gossip benar-benar mengalir saat tulisan kebesaran ($NAIK/$LAST penerima)" \
  || bad "nol byte gossip — tak ada colekan yang disiarkan"

# ASERSI 3 — kanal kontrol tetap hidup: colekan tak boleh memutus koneksi seperti muatan besar.
if sctrl_hidup; then ok "kanal kontrol ephemeral SELAMAT (colekan muat di frame)"
else bad "kanal kontrol MATI — colekan/muatan memutus gossip"; fi

# ASERSI 4 — amplifikasi terkendali. Lima tulisan beruntun tak boleh melahirkan 5×(N-1) dial
# ke penulis; debounce + dedupe generasi + rem sisi penulis yang menahannya.
DBASE=$($DK logs "lvpeer-${LETTERS[0]}" 2>&1 | grep -ac "merge-sync" || true)
for n in 1 2 3 4 5; do
  python3 "$PYPUT" "$ST" "b$n" 8000 > /tmp/dte_sent.json
  curl -s -XPOST "${URLS[0]}/docs/put" -H 'content-type: application/json' \
    --data-binary @/tmp/dte_sent.json >/dev/null
  sleep 0.5
done
sleep 25
DAFTER=$($DK logs "lvpeer-${LETTERS[0]}" 2>&1 | grep -ac "merge-sync" || true)
DELTA=$((DAFTER - DBASE))
BATAS=$((2 * LAST * 5))
[ "$DELTA" -le "$BATAS" ] && ok "amplifikasi terkendali (koneksi merge-sync di penulis +$DELTA ≤ $BATAS)" \
  || bad "amplifikasi lepas kendali (+$DELTA > $BATAS)"

# ASERSI 4b — dan angka amplifikasi di atas TIDAK BOLEH dibaca tanpa ini. "+5, bukan 5×7" juga
# konsisten dgn "sebagian besar peer cuma menarik sekali dan tak pernah dapat b4/b5". Yang
# menentukan: apakah tulisan TERAKHIR sebelum hening (b5) benar-benar sampai ke semua. Di sini
# rem sisi penulis (1 detik) dan debounce penerima (3 detik) keduanya diuji — burst 0,5 detik
# menabrak keduanya, dan sesudah burst tak ada tulisan lagi yang bisa menambal.
KB=0
for t in $(seq 1 25); do
  KB=0
  for i in $(seq 1 $LAST); do
    [ "$(curl -s "${URLS[$i]}/docs/entries?topic=$ST" | q 'sum(1 for k in d.get("entries",{}) if k=="b5")')" = "1" ] \
      && KB=$((KB + 1))
  done
  [ $KB -ge $LAST ] && break
  sleep 3
done
[ "$KB" = "$LAST" ] && ok "tulisan TERAKHIR sebelum hening (b5) sampai ke $KB/$LAST penerima" \
  || bad "b5 cuma sampai ke $KB/$LAST — colekan yang tertelan rem/debounce tak dijadwalkan ulang"

# ASERSI 5 — anti-bocor: colekan TAK BOLEH muncul sbg payload aplikasi, dan aplikasi tak boleh
# bisa memalsukannya.
SSE6=/tmp/dte_sent_sse.log; : > $SSE6
curl -sN --max-time 25 "${URLS[$LAST]}/events" > $SSE6 & SP=$!
sleep 3
python3 "$PYPUT" "$ST" "bocor" 8000 > /tmp/dte_sent.json
curl -s -XPOST "${URLS[0]}/docs/put" -H 'content-type: application/json' --data-binary @/tmp/dte_sent.json >/dev/null
sleep 20; { kill ${SP:-0}; wait ${SP:-0}; } 2>/dev/null
grep -q "DLSENT1" $SSE6 && bad "colekan BOCOR ke /events sbg payload aplikasi" \
  || ok "colekan tak pernah muncul di /events"
PALSU=$(curl -s -XPOST "${URLS[0]}/topics/publish" -H 'content-type: application/json' \
  -d "{\"topic\":\"$SCTRL\",\"payload\":\"RExTRU5UMQo=\"}" | q 'd.get("ok", d.get("error",""))')
[ "$PALSU" != "True" ] && ok "aplikasi tak bisa memalsukan colekan lewat /topics/publish" \
  || bad "payload bertanda sentinel diterima apa adanya"

# ASERSI 6 — jalur feed ikut merambat (bukan cuma doc).
SFEED=$(python3 -c "import hashlib;print(hashlib.sha256(b'sfeed-$SSTAMP').hexdigest())")
for i in $(seq 0 $LAST); do
  if [ $i -eq 0 ]; then MEM="[]"; else MEM="[\"${EIDS[$((i - 1))]}\"]"; fi
  curl -s -XPOST "${URLS[$i]}/feed/subscribe" -H 'content-type: application/json' \
    -d "{\"feed_id\":\"$SFEED\",\"members\":$MEM}" >/dev/null
done
sleep 20
python3 -c "
import base64,json,os,sys
sys.stdout.write(json.dumps({'feed_id':'$SFEED','app':'uji','payload':base64.b64encode(os.urandom(6000)).decode()}))" \
  > /tmp/dte_sfeed.json
curl -s -XPOST "${URLS[0]}/feed/append" -H 'content-type: application/json' --data-binary @/tmp/dte_sfeed.json >/dev/null
KF=0
for t in $(seq 1 20); do
  KF=0
  for i in $(seq 1 $LAST); do
    [ "$(curl -s "${URLS[$i]}/feed/inventory?feed_id=$SFEED" | q 'len(d.get("inventory", d.get("events", [])))')" != "0" ] \
      && KF=$((KF + 1))
  done
  [ $KF -ge $LAST ] && break
  sleep 3
done
[ "$KF" = "$LAST" ] && ok "event feed kebesaran merambat ke $KF/$LAST penerima" \
  || bad "event feed cuma sampai ke $KF/$LAST penerima"
fi

# ---------------------------------------------------------------- sentinel-tunda
if run sentinel-tunda; then
echo
echo "== SENTINEL-TUNDA: tarikan yang GAGAL dijadwalkan ulang, lalu dialihkan ke peer lain =="
# Yang diuji di sini bukan perambatan (itu bagian `sentinel`), melainkan apa yang terjadi saat
# tarikan sesudah colekan GAGAL. Sebelum perbaikan 2026-08-16, kegagalan cuma "melupakan
# penanda" dan berharap ada colekan susulan — padahal salinan kembar plumtree habis dalam
# hitungan MILIDETIK, jadi harapan itu fiksi dan yang hilang adalah tulisan TERAKHIR sebelum
# hening. Tak ada tick periodik yang menambalnya: `spawn_gossip_health` cuma resubscribe topic
# yang HILANG + rejoin topic tanpa tetangga.
#
#   IMG=p2pd:tarik-lama ... --only=sentinel-tunda  → harus MERAH (kedua asersi)
#   IMG=p2pd:lv         ... --only=sentinel-tunda  → harus HIJAU
#
# `docker pause` dipakai, BUKAN `stop`: pause membuat dial menggantung sampai timeout (persis
# NAT/hole-punch yang gagal), sedangkan stop menutup port dan dial-nya ditolak seketika —
# jalur galat yang berbeda dan jauh lebih ramah.
TSTAMP=$(date +%s)
TT=$(python3 -c "import hashlib;print(hashlib.sha256(b'stunda-$TSTAMP').hexdigest())")
LAST=$((NPEER - 1))
W="lvpeer-${LETTERS[0]}"
for i in $(seq 0 $LAST); do
  if [ $i -eq 0 ]; then MEM="[]"; else MEM="[\"${EIDS[$((i - 1))]}\"]"; fi
  curl -s -XPOST "${URLS[$i]}/docs" -H 'content-type: application/json' \
    -d "{\"topic\":\"$TT\",\"members\":$MEM}" >/dev/null
done
sleep 25

# Bukti MEKANISME, bukan bukti hasil. Ini yang membuat bagian ini bisa dipercaya: "isinya
# akhirnya sampai" TIDAK memisahkan rantai retry dari catch-up biasa — `NeighborUp` juga
# mengantar muatan, dan terukur ia sanggup menutup sisa 2 dari 7 dalam jendela uji (binary
# LAMA sempat lulus 5 → 7/7 karena itu). Yang tak bisa dipalsukan jalur lain: baris sukses
# tarik yang membawa nomor percobaan > 0. Binary lama tak pernah mencetaknya — ia tak punya
# percobaan kedua sama sekali.
# Kode warna ANSI WAJIB dilucuti dulu: tracing-subscriber menulis `percobaan\e[0m\e[2m=\e[0m2`,
# jadi pola polos `percobaan=2` TIDAK PERNAH cocok — dan bagian ini sempat melapor merah untuk
# binary yang mekanismenya terbukti jalan di log.
peer_dgn_percobaan() {  # $1 = regex nomor percobaan → berapa peer yang mencetaknya
  local i n=0
  for i in $(seq 0 $LAST); do
    $DK logs "lvpeer-${LETTERS[$i]}" 2>&1 \
      | sed $'s/\033\[[0-9;]*m//g' \
      | grep -a "tarik muatan sesudah colekan sentinel" \
      | grep -qaE "percobaan=$1" && n=$((n + 1))
  done
  echo $n
}

hitung_kunci() {  # $1=key → berapa penerima (1..LAST) yang sudah punya
  local i n=0
  for i in $(seq 1 $LAST); do
    [ "$(curl -s "${URLS[$i]}/docs/entries?topic=$TT" | q 'sum(1 for k in d.get("entries",{}) if k=="'"$1"'")')" = "1" ] \
      && n=$((n + 1))
  done
  echo $n
}

# --- Bagian 1: penulis menghilang TEPAT sesudah menulis, lalu kembali di tengah backoff.
#
# WAKTUNYA KRITIS, dan versi pertama skrip ini SALAH karena mengabaikannya: jitter tarikan cuma
# 0–1,5 detik (`PULL_JITTER_MS`), sedangkan satu `docker pause` lewat konteks remote makan
# 0,3–0,9 detik. Dengan `sleep 1` sebelum membekukan, SEMUA tarikan sudah selesai dan bagian ini
# lulus hijau memakai binary lama — menguji fitur yang belum ada. Jadi: koneksi docker dipanaskan
# dulu, `pause` dilepas BERBARENGAN dengan put (bukan sesudahnya), dan hasilnya diperiksa apakah
# benar-benar sempat membekukan sebagian penerima. Kalau tidak, bagian ini melapor TAK TERUJI —
# bukan lulus.
$DK ps -q >/dev/null 2>&1   # panaskan koneksi; pause pertama selalu paling lambat
python3 "$PYPUT" "$TT" "tunda1" 8000 > /tmp/dte_tunda.json
( $DK pause "$W" >/dev/null 2>&1 ) &
PAUSER=$!
curl -s -XPOST "${URLS[0]}/docs/put" -H 'content-type: application/json' \
  --data-binary @/tmp/dte_tunda.json >/dev/null
wait $PAUSER
A0=$(hitung_kunci tunda1)
echo "  penulis dibekukan; saat itu isinya baru sampai ke $A0/$LAST"
sleep 24          # percobaan 1 (15s) + backoff 2s + percobaan 2 (5s) sudah lewat
$DK unpause "$W" >/dev/null 2>&1 && echo "  penulis dicairkan — percobaan berikutnya harus berhasil"

K1=$A0
for t in $(seq 1 30); do
  K1=$(hitung_kunci tunda1)
  [ "$K1" -ge "$LAST" ] && break
  sleep 4
done
ULANG1=$(peer_dgn_percobaan '[1-9]')
if [ "$A0" -ge "$LAST" ] 2>/dev/null; then
  echo "  ⚠ pembekuan kalah cepat dari tarikan — bagian ini TAK TERUJI (ulangi, atau perbesar GRUP_N)"
else
  [ "$ULANG1" -gt 0 ] \
    && ok "tarikan yang gagal DIJADWALKAN ulang — $ULANG1 peer sukses di percobaan ke-2/3 (isi: $A0 → $K1 dari $LAST)" \
    || bad "nol peer yang sukses di percobaan ulang — tarikan yang gagal tak pernah dicoba lagi (isi: $A0 → $K1 dari $LAST)"
fi

# --- Bagian 2: penulis TAK PERNAH kembali. Isinya cuma bisa sampai kalau percobaan terakhir
# dialihkan ke peer LAIN yang sudah memegangnya. Jeda 12 detik sebelum membekukan penulis
# memberi peer terdekat kesempatan menarik lebih dulu — tanpa itu tak ada satu pun peer yang
# punya muatannya dan asersi ini menguji hal yang mustahil, bukan produknya.
# Topic BARU, bukan lanjutan bagian 1. Sesudah bagian 1, `topic_members` penulis untuk topic
# itu sudah memuat SELURUH swarm (tiap tarikan mendaftarkan penariknya), jadi dorongan terarah
# menjangkau semua orang sebelum pembekuan mendarat dan bagian ini tak pernah teruji. Di topic
# baru berbentuk rantai, penulis hanya kenal peer 1.
TT2=$(python3 -c "import hashlib;print(hashlib.sha256(b'stunda2-$TSTAMP').hexdigest())")
for i in $(seq 0 $LAST); do
  if [ $i -eq 0 ]; then MEM="[]"; else MEM="[\"${EIDS[$((i - 1))]}\"]"; fi
  curl -s -XPOST "${URLS[$i]}/docs" -H 'content-type: application/json' \
    -d "{\"topic\":\"$TT2\",\"members\":$MEM}" >/dev/null
done
sleep 25
hitung_kunci2() {
  local i n=0
  for i in $(seq 1 $LAST); do
    [ "$(curl -s "${URLS[$i]}/docs/entries?topic=$TT2" | q 'sum(1 for k in d.get("entries",{}) if k=="'"$1"'")')" = "1" ] \
      && n=$((n + 1))
  done
  echo $n
}
# Hitungan `percobaan=` dibaca dari log SEJAK container hidup, jadi bagian 1 bisa sudah
# mengisinya. Ambil garis dasar dulu dan tuntut PERTAMBAHAN, bukan angka mutlak.
ALIH_BASE=$(peer_dgn_percobaan '3')
python3 "$PYPUT" "$TT2" "tunda2" 8000 > /tmp/dte_tunda.json
( $DK pause "$W" >/dev/null 2>&1 ) &
PAUSER=$!
curl -s -XPOST "${URLS[0]}/docs/put" -H 'content-type: application/json' \
  --data-binary @/tmp/dte_tunda.json >/dev/null
wait $PAUSER
# Pembekuan berbarengan (alasan sama dgn bagian 1). Yang dibutuhkan di sini justru pembekuan
# SEPARUH JADI: harus ada peer yang sudah memegang muatannya (calon sumber pengalihan) DAN
# peer yang belum. Kalau A=0 atau A=LAST, bagian ini tak menguji apa pun dan melapor begitu.
AWAL2=$(hitung_kunci2 tunda2)
echo "  penulis dibekukan permanen (sudah sampai ke $AWAL2/$LAST)"
K2=$AWAL2
for t in $(seq 1 40); do
  K2=$(hitung_kunci2 tunda2)
  [ "$K2" -ge "$LAST" ] && break
  sleep 4
done
$DK unpause "$W" >/dev/null 2>&1
# Alasan sama dgn bagian 1: yang dibaca nomor percobaan, bukan sekadar "isinya sampai".
# Percobaan ke-4 (`percobaan=3`) ADALAH yang dialihkan ke peer lain — tak ada jalur lain di
# kernel yang mencetak baris itu.
ALIH=$(peer_dgn_percobaan '3')
if [ "$AWAL2" -ge "$LAST" ] 2>/dev/null || [ "$AWAL2" -eq 0 ] 2>/dev/null; then
  echo "  ⚠ pembekuan tak separuh-jadi (A=$AWAL2 dari $LAST) — asersi peer-lain TAK TERUJI, ulangi"
else
  [ "$ALIH" -gt "$ALIH_BASE" ] \
    && ok "percobaan terakhir dialihkan ke peer lain — peer ber-percobaan-ke-4 $ALIH_BASE → $ALIH (isi: $AWAL2 → $K2 dari $LAST)" \
    || bad "nol pertambahan peer di percobaan ke-4 ($ALIH_BASE → $ALIH) — pengalihan tak jalan (isi: $AWAL2 → $K2 dari $LAST)"
fi

# --- Kontrol negatif: rantai retry tak boleh melaparkan jalur dial lain. Kanal EPHEMERAL
# berpayload mungil harus tetap hidup di tengah semua kegagalan di atas.
TCTRL=$(python3 -c "import hashlib;print(hashlib.sha256(b'tctrl-$TSTAMP').hexdigest())")
for i in 0 $LAST; do
  curl -s -XPOST "${URLS[$i]}/topics/subscribe" -H 'content-type: application/json' \
    -d "{\"topic\":\"$TCTRL\",\"members\":[\"${EIDS[0]}\",\"${EIDS[$LAST]}\"]}" >/dev/null
done
sleep 10
TBASE=$(recv_of "${URLS[$LAST]}")
curl -s -XPOST "${URLS[0]}/topics/publish" -H 'content-type: application/json' \
  -d "{\"topic\":\"$TCTRL\",\"payload\":\"aGFsbw==\"}" >/dev/null
sleep 5
TAFTER=$(recv_of "${URLS[$LAST]}")
[ "${TAFTER:-0}" -gt "${TBASE:-0}" ] 2>/dev/null \
  && ok "kanal kontrol tetap hidup — rantai retry tak melaparkan jalur lain" \
  || bad "kanal kontrol MATI sesudah rantai retry — jatah dial kelaparan"
fi

# ---------------------------------------------------------------- sentinel-campur
if run sentinel-campur; then
echo
echo "== SENTINEL-CAMPUR: dua versi kernel dalam SATU swarm =="
# Klaim "peer lama menjatuhkan colekan dengan bersih" selama ini cuma bersandar pada unit test
# (`sentinel::tests::peer_lama_menjatuhkannya_dengan_bersih`). Yang belum pernah diamati hidup:
# apakah peer lama tetap MERELAI colekan yang tak ia mengerti. Itu pertanyaan interop yang
# sesungguhnya — iroh-gossip meneruskan byte di lapisan plumtree, DI BAWAH lapisan aplikasi,
# jadi secara teori peer lama tetap jadi jembatan. Rantai ini menaruh peer lama TEPAT di
# tengah supaya jawabannya tak bisa disamarkan.
#
# Prasyarat (sekali) — binary lama dari commit tepat SEBELUM sentinel:
#   git archive 2f05bf4 daemons/p2p | tar -x -C /tmp/old-src
#   docker --context kemenpora-dev build -t p2pd:pre-sentinel \
#     -f /tmp/old-src/daemons/p2p/Dockerfile /tmp/old-src/daemons/p2p
#   PEER_LAMA="3 5" bash plugins/DChat/harness/dchat-transport-e2e.sh --only=sentinel-campur
CSTAMP=$(date +%s)
CT=$(python3 -c "import hashlib;print(hashlib.sha256(b'scampur-$CSTAMP').hexdigest())")
LAST=$((NPEER - 1))
# Peer LAMA diberi penulis sbg anggota tambahan, dan itu BUKAN kelonggaran melainkan syarat
# supaya yang diuji adalah klaim yang benar-benar dijanjikan desain. Penulis hanya mengenal peer
# yang MEMBUKA koneksi merge-sync kepadanya (`merge_sync.rs` → `remember_topic_members`); di
# rantai murni, peer lama menarik dari tetangga hulunya dan tak pernah dari penulis, jadi
# dorongan terarah tak punya rute ke mereka sama sekali. Tanpa baris ini asersi "peer lama tetap
# menerima" jadi lemparan koin — terukur: lulus, gagal, lulus pada tiga jalanan berturut-turut,
# dan yang kadang menyelamatkannya cuma churn tetangga yang memicu catch-up mereka sendiri.
# Batas yang tetap berlaku dan sengaja TIDAK disembunyikan: peer lama yang TAK dikenal penulis
# memang tak dijamin menerima muatan kebesaran. Lihat plugins/DChat/docs/20260816-03.
for i in $(seq 0 $LAST); do
  if [ $i -eq 0 ]; then
    MEM="[]"
  else
    MEM="[\"${EIDS[$((i - 1))]}\"]"
    for l in $PEER_LAMA; do
      [ "$l" = "$i" ] && MEM="[\"${EIDS[$((i - 1))]}\",\"${EIDS[0]}\"]"
    done
  fi
  curl -s -XPOST "${URLS[$i]}/docs" -H 'content-type: application/json' \
    -d "{\"topic\":\"$CT\",\"members\":$MEM}" >/dev/null
done
sleep 25

python3 "$PYPUT" "$CT" "campur" 8000 > /tmp/dte_campur.json
curl -s -XPOST "${URLS[0]}/docs/put" -H 'content-type: application/json' \
  --data-binary @/tmp/dte_campur.json >/dev/null

KC=0
for t in $(seq 1 25); do
  KC=0
  for i in $(seq 1 $LAST); do
    [ "$(curl -s "${URLS[$i]}/docs/entries?topic=$CT" | q 'sum(1 for k in d.get("entries",{}) if k=="campur")')" = "1" ] \
      && KC=$((KC + 1))
  done
  [ $KC -ge $LAST ] && break
  sleep 3
done
[ "$KC" = "$LAST" ] && ok "isinya sampai ke $KC/$LAST penerima walau rantai dicampur dua versi" \
  || bad "cuma $KC/$LAST — peer versi lama memutus rantai perambatan"

# Peer HILIR dari peer lama adalah inti pertanyaannya: ia hanya bisa menerima kalau peer lama
# meneruskan colekan yang tak ia mengerti.
HILIR=$LAST
[ "$(curl -s "${URLS[$HILIR]}/docs/entries?topic=$CT" | q 'sum(1 for k in d.get("entries",{}) if k=="campur")')" = "1" ] \
  && ok "peer di HILIR peer-lama menerimanya — colekan tetap direlai lapisan plumtree" \
  || bad "peer hilir tak menerima — peer lama menelan colekan, bukan merelainya"

# Peer LAMA sendiri tetap harus dapat isinya lewat dorongan terarah yang DIPERTAHANKAN —
# dan itu HANYA berlaku karena penulis dibuat mengenalnya di atas. Jangan hapus anggota
# tambahan itu lalu heran asersi ini berkedip.
for i in $PEER_LAMA; do
  [ "$i" -le "$LAST" ] || continue
  [ "$(curl -s "${URLS[$i]}/docs/entries?topic=$CT" | q 'sum(1 for k in d.get("entries",{}) if k=="campur")')" = "1" ] \
    && ok "peer lama #$i tetap menerima isinya (dorongan terarah lama masih jalan)" \
    || bad "peer lama #$i tak menerima isinya"
done

# Dan yang paling penting: tak ada yang MATI. Colekan yang tak dimengerti harus jatuh sebagai
# `warn!`, bukan panic atau koneksi putus.
SEHAT=0; PANIK=0
for i in $(seq 0 $LAST); do
  [ "$(curl -s --max-time 5 "${URLS[$i]}/healthz")" = "ok" ] && SEHAT=$((SEHAT + 1))
  n=$($DK logs "lvpeer-${LETTERS[$i]}" 2>&1 | grep -ac "panicked" || true)
  PANIK=$((PANIK + n))
done
[ "$SEHAT" = "$NPEER" ] && ok "$SEHAT/$NPEER daemon masih sehat sesudah colekan lintas-versi" \
  || bad "cuma $SEHAT/$NPEER daemon sehat"
[ "$PANIK" = "0" ] && ok "nol panic di kedua versi" || bad "$PANIK panic tercatat"
fi

# ---------------------------------------------------------------- restart-doc
if run restart-doc; then
echo
echo "== RESTART-DOC: berapa lama MergeDoc live pulih sesudah salah satu peer restart? =="
# Yang diuji restart di 20260809-02 adalah FEED. Doc beda: `node.topics`, `node.docs`,
# `topic_keys`, dan `online_peers` semuanya hilang saat boot (boot.rs), dan cabang catch-up
# proaktif `join_doc` hanya menyapa peer yang ada di `online_peers` — yang kosong saat boot.
RSTAMP=$(date +%s)
RT=$(python3 -c "import hashlib;print(hashlib.sha256(b'restart-$RSTAMP').hexdigest())")

# Kontak dua arah WAJIB lebih dulu: `resubscribe_missing_topics` memakai known_contact_ids()
# sebagai bootstrap. Tanpa kontak, tak ada peer untuk di-dial dan kita akan menyalahkan
# kernel atas kelalaian harness.
curl -s -XPOST $A/crdt/contacts -H 'content-type: application/json' -d "{\"endpoint_id\":\"$BID\"}" >/dev/null
curl -s -XPOST $B/crdt/contacts -H 'content-type: application/json' -d "{\"endpoint_id\":\"$AID\"}" >/dev/null
sleep 8

setkey() { curl -s -XPOST "$1/docs/key" -H 'content-type: application/json' \
  -d "{\"topic\":\"$RT\",\"peer\":\"$2\"}" >/dev/null; }
curl -s -XPOST $A/docs -H 'content-type: application/json' -d "{\"topic\":\"$RT\",\"members\":[\"$BID\"]}" >/dev/null
curl -s -XPOST $B/docs -H 'content-type: application/json' -d "{\"topic\":\"$RT\",\"members\":[\"$AID\"]}" >/dev/null
setkey $A "$BID"; setkey $B "$AID"
sleep 12

BASE0=$(probe_put $A $CA $B "$RT" "pra" 32 20)
[ "$(echo "$BASE0" | cut -d' ' -f1)" != "0" ] && ok "baseline: A→B live sebelum restart" \
  || { bad "baseline gagal — seluruh bagian restart-doc TAK SAH"; }

$DK restart $CB >/dev/null 2>&1
for i in $(seq 1 90); do [ "$(curl -s --max-time 3 $B/healthz)" = "ok" ] && break; sleep 1; done
T0=$(date +%s)
echo "  · B menjawab /healthz sesudah ${i}s"
# topic_keys TIDAK dipersist (boot.rs) — tanpa dipasang ulang, value yang masuk tetap
# ciphertext dan kita akan salah menyimpulkan "data rusak/hilang", bukan "live belum pulih".
setkey $B "$AID"

# Ukur A→B: sisi yang restart adalah sisi yang kehilangan langganan, jadi dua arah TIDAK simetris.
arah() {  # $1=url penulis $2=container penulis $3=url pengukur $4=label
  local i r delta t_live=0 t_entry=0 el
  for i in $(seq 1 24); do
    r=$(probe_put "$1" "$2" "$3" "$RT" "p$4$i" 32 12)
    delta=$(echo "$r" | cut -d' ' -f1); el=$(( $(date +%s) - T0 ))
    [ "$t_entry" = "0" ] && [ "$(echo "$r" | cut -d' ' -f3)" = "1" ] && t_entry=$el
    if [ "$delta" != "0" ]; then t_live=$el; break; fi
    sleep 3
  done
  echo "$t_live $t_entry"
}
AB=$(arah $A $CA $B "ab")
TL=$(echo "$AB" | cut -d' ' -f1); TE=$(echo "$AB" | cut -d' ' -f2)
echo "  · A→B  T_live=${TL}s  T_entry=${TE}s  (T_topics=$(curl -s $B/topics | q 'sum(1 for t in d.get("topics",[]) if t["topic"]=="'$RT'")') hadir, presence=$(curl -s $B/presence/online | q 'len(d.get("peers",d.get("online",[])))'))"
if [ "$TL" = "0" ]; then bad "A→B tak pernah live lagi dalam ~5 menit"
elif [ "$TL" -le 60 ]; then ok "A→B live pulih ${TL}s (≤60s)"
else bad "A→B live baru pulih ${TL}s — bukan pemulihan saat boot, melainkan tick gossip-health 5 menit"; fi

BA=$(arah $B $CB $A "ba")
TL2=$(echo "$BA" | cut -d' ' -f1)
echo "  · B→A  T_live=${TL2}s"
if [ "$TL2" = "0" ]; then bad "B→A tak pernah live lagi"
elif [ "$TL2" -le 60 ]; then ok "B→A live pulih ${TL2}s (≤60s)"
else bad "B→A live baru pulih ${TL2}s"; fi
fi

# ---------------------------------------------------------------- mailbox
if run mailbox; then
echo
echo "== MAILBOX: titipan 1:1 ke peer mati, menyusul saat ia hidup =="
curl -s -XPOST $A/crdt/contacts -H 'content-type: application/json' -d "{\"endpoint_id\":\"$BID\"}" >/dev/null
curl -s -XPOST $B/crdt/contacts -H 'content-type: application/json' -d "{\"endpoint_id\":\"$AID\"}" >/dev/null
K=""
for i in $(seq 1 15); do
  K=$(curl -s "$A/crdt/contacts?include_stale=1" | q 'next((c["enc_pubkey"] for c in d["contacts"] if c["endpoint_id"]=="'$BID'"), "")')
  [ -n "$K" ] && [ "$K" != "None" ] && break; sleep 4
done
[ -n "$K" ] && [ "$K" != "None" ] && ok "enc_pubkey B resolve di A (prasyarat kirim; tanpa ini UI wajib bilang 'belum bisa kirim')" \
  || bad "enc_pubkey B tak pernah resolve"

$DK stop $CB >/dev/null 2>&1; sleep 3
OID="off-$(date +%s)"
curl -s -XPOST $A/mailbox/send -H 'content-type: application/json' \
  -d "{\"recipient\":\"$BID\",\"app\":\"dchat\",\"type\":\"msg\",\"id\":\"$OID\",\"payload\":\"{}\"}" >/dev/null
sleep 5
P=$(curl -s $A/mailbox/status | q 'd.get("pending", d.get("count", -1))')
[ "$P" != "0" ] && [ "$P" != "-1" ] && ok "titipan tersimpan di outbox A (pending=$P)" || bad "outbox kosong (=$P)"

SSE3=/tmp/dte_mb.log; : > $SSE3
# Pendengar dipasang SEBELUM B hidup (curl gagal-lalu-ulang tiap detik sampai HTTP-nya
# menjawab). Dulu urutannya `start; sleep 10; curl` — dengan TIGA peer, proxy mengantar
# lebih cepat dari 10 detik itu, jadi event-nya lewat sebelum ada yang mendengarkan dan
# tes melaporkan GAGAL untuk titipan yang sebenarnya sampai (2026-08-15).
listen_b() { for i in $(seq 1 60); do curl -sN --max-time 130 $B/events >> $SSE3 && return; sleep 1; done; }
listen_b & SP=$!
$DK start $CB >/dev/null 2>&1
for i in $(seq 1 130); do grep -q "$OID" $SSE3 && break; sleep 1; done
{ kill ${SP:-0}; wait ${SP:-0}; } 2>/dev/null
# SSE tetap INFORMATIF — di `boot.rs` router ALPN menyala SEBELUM listener HTTP, jadi
# titipan bisa mendarat saat belum ada satu pun pelanggan, dan SSE memang tak punya replay.
grep -q "$OID" $SSE3 && echo "  · titipan terlihat juga di SSE" \
  || echo "  · titipan mendarat sebelum ada pelanggan SSE (wajar — inbox durable yang menangkapnya)"
# ASERSI KERAS yang menggantikannya: apa pun yang terjadi dengan SSE, titipan WAJIB mendarat
# durable di inbox penerima. Di harness ini tak ada `p2p:listen` yang meng-ack, jadi entrinya
# pasti masih ada. Dgn binary sebelum inbox, route ini 404 → merah.
IB=$(curl -s "$B/mailbox/inbox?app=dchat" | q 'any(i["id"]=="'$OID'" for i in d.get("items",[]))')
[ "$IB" = "True" ] && ok "titipan mendarat DURABLE di inbox penerima (tak bergantung pelanggan SSE)" \
  || bad "titipan tak ada di inbox penerima (=$IB)"
# Asersi SEBENARNYA: outbox pengirim & proxy hanya kosong kalau penerima benar-benar meng-ack.
# Dipoll, bukan disleep sekejap: pembersihan outbox terjadi di tick maintenance (60 detik),
# jadi pesan yang SUDAH sampai lewat proxy tetap tercatat di outbox pengirim sampai tick
# berikutnya. Menuntutnya kosong dalam 5 detik = tes merah untuk produk yang benar.
OA=-1; OC=-1
for i in $(seq 1 18); do
  OA=$(curl -s $A/mailbox/status | q 'd.get("count",-1)')
  OC=$(curl -s $C/mailbox/status | q 'd.get("count",-1)')
  [ "$OA" = "0" ] && [ "$OC" = "0" ] && break
  sleep 10
done
[ "$OA" = "0" ] && [ "$OC" = "0" ] && ok "outbox pengirim & proxy kosong (bukti ack, bukan bukti waktu)" \
  || bad "titipan masih tersangkut (A=$OA C=$OC)"
fi

# ---------------------------------------------------------------- inbox
if run inbox; then
echo
echo "== INBOX: titipan yang mendarat TANPA satu pun pelanggan SSE =="
# Inti cacatnya: SSE adalah bus broadcast tanpa ingatan. Pesan yang mendarat saat tak ada
# pelanggan dipancarkan ke NOL pendengar, `SeenSet` terlanjur menandainya terlihat, dan
# pengirim terlanjur diberi `ok:true` → kiriman ulang ditolak sbg duplikat, pesan hilang bagi
# lapisan aplikasi. Bagian ini SENGAJA tak pernah membuka `/events` sama sekali.
curl -s -XPOST $A/crdt/contacts -H 'content-type: application/json' -d "{\"endpoint_id\":\"$BID\"}" >/dev/null
curl -s -XPOST $B/crdt/contacts -H 'content-type: application/json' -d "{\"endpoint_id\":\"$AID\"}" >/dev/null
K=""
for i in $(seq 1 15); do
  K=$(curl -s "$A/crdt/contacts?include_stale=1" | q 'next((c["enc_pubkey"] for c in d["contacts"] if c["endpoint_id"]=="'$BID'"), "")')
  [ -n "$K" ] && [ "$K" != "None" ] && break; sleep 4
done
[ -n "$K" ] && [ "$K" != "None" ] || bad "enc_pubkey B tak resolve — sisa bagian INBOX tak sah"

NID="ibx-$(date +%s)"
curl -s -XPOST $A/mailbox/send -H 'content-type: application/json' \
  -d "{\"recipient\":\"$BID\",\"app\":\"dmarket\",\"type\":\"order\",\"id\":\"$NID\",\"payload\":\"{\\\"n\\\":1}\"}" >/dev/null
for i in $(seq 1 30); do
  HIT=$(curl -s "$B/mailbox/inbox?app=dmarket" | q 'any(i["id"]=="'$NID'" for i in d.get("items",[]))')
  [ "$HIT" = "True" ] && break; sleep 2
done
[ "$HIT" = "True" ] && ok "titipan tertahan di inbox walau NOL pelanggan SSE seumur hidupnya" \
  || bad "titipan hilang tanpa pelanggan SSE (=$HIT)"

# Muatannya utuh — inbox menyimpan plaintext, bukan amplop yang masih perlu didekripsi.
PL=$(curl -s "$B/mailbox/inbox?app=dmarket" | q 'next((i["payload"] for i in d.get("items",[]) if i["id"]=="'$NID'"), "")')
[ "$PL" = '{"n":1}' ] && ok "payload utuh di inbox ($PL)" || bad "payload rusak/kosong (=$PL)"

# Filter app harus benar-benar menyaring — kalau tidak, pengurasan per-app memutar ulang
# pesan app lain dan kontrak `(app,id)` bocor lintas plugin.
OTHER=$(curl -s "$B/mailbox/inbox?app=app-yang-tak-ada" | q 'len(d.get("items",[]))')
[ "$OTHER" = "0" ] && ok "filter ?app= menyaring" || bad "filter app bocor (=$OTHER)"

curl -s -XPOST $B/mailbox/ack -H 'content-type: application/json' \
  -d "{\"items\":[{\"app\":\"dmarket\",\"id\":\"$NID\"}]}" >/dev/null
GONE=$(curl -s "$B/mailbox/inbox?app=dmarket" | q 'any(i["id"]=="'$NID'" for i in d.get("items",[]))')
[ "$GONE" = "False" ] && ok "ack membuang entri dari inbox" || bad "entri masih ada sesudah ack (=$GONE)"

# Dan ack BUKAN pintu belakang: dedupe (app,id) tetap berlaku, jadi kiriman ulang dgn id sama
# tak boleh menghidupkan lagi entri yang sudah diakui.
curl -s -XPOST $A/mailbox/send -H 'content-type: application/json' \
  -d "{\"recipient\":\"$BID\",\"app\":\"dmarket\",\"type\":\"order\",\"id\":\"$NID\",\"payload\":\"{\\\"n\\\":2}\"}" >/dev/null
sleep 8
BACK=$(curl -s "$B/mailbox/inbox?app=dmarket" | q 'any(i["id"]=="'$NID'" for i in d.get("items",[]))')
[ "$BACK" = "False" ] && ok "kiriman ulang sesudah ack tetap ditolak dedupe (ack bukan pintu replay)" \
  || bad "entri yang sudah diakui hidup lagi (=$BACK)"

# Kontrol negatif: kalau angka ini nol untuk SEMUA kasus, asersi di atas tak menguji apa pun.
NEG=$(curl -s "$B/mailbox/status" | q 'd.get("inbox_pending",-1)')
[ "$NEG" != "-1" ] && ok "status melaporkan inbox_pending (=$NEG)" || bad "status tak mengenal inbox_pending"

# Payload TERBESAR yang diiklankan (`MAX_PAYLOAD_BYTES` 400KB) harus benar-benar bisa
# mendarat. Sampai 2026-08-16 ia TIDAK: `ciphertext` diserialisasi jadi array angka JSON
# (~4 byte kabel per byte muatan), amplopnya menabrak plafon baca, penerima menutup koneksi
# tanpa balasan, dan pengirim menyangka dial gagal lalu menitipkannya ke proxy yang menolak
# dgn alasan sama. Nol jejak di sisi penerima — jadi asersinya WAJIB di penerima.
BID_BIG="big-$(date +%s)"
python3 -c "
import json,sys
sys.stdout.write(json.dumps({'recipient':'$BID','app':'besar','type':'x','id':'$BID_BIG',
  'payload':'q'*409600}))" > /tmp/dte_big.json
curl -s -XPOST $A/mailbox/send -H 'content-type: application/json' --data-binary @/tmp/dte_big.json >/dev/null
BIGHIT=""
for i in $(seq 1 30); do
  BIGHIT=$(curl -s "$B/mailbox/inbox?app=besar" | q 'any(i["id"]=="'$BID_BIG'" for i in d.get("items",[]))')
  [ "$BIGHIT" = "True" ] && break; sleep 2
done
[ "$BIGHIT" = "True" ] && ok "payload 400KB (batas yang diiklankan) benar-benar mendarat" \
  || bad "payload 400KB tak pernah mendarat (=$BIGHIT)"
BIGLEN=$(curl -s "$B/mailbox/inbox?app=besar" | q 'next((len(i["payload"]) for i in d.get("items",[]) if i["id"]=="'$BID_BIG'"), 0)')
[ "$BIGLEN" = "409600" ] && ok "muatannya utuh 409600 byte" || bad "muatan tak utuh (=$BIGLEN)"

# Jatah per-pengirim: satu peer tak boleh bisa memenuhi inbox orang lain, dan yang sudah
# mendarat tak boleh digusur. Bagian ini HANYA sah kalau plafonnya diturunkan lewat env —
# muatan sebesar apa pun berhenti di 400KB, jadi "kirim yang besar-besar" tak cukup jadi tuas:
#   P2P_MAILBOX_INBOX_PER_SENDER_BYTES=200000 bash ... --only=inbox
if [ -n "${P2P_MAILBOX_INBOX_PER_SENDER_BYTES:-}" ]; then
  MID=$(python3 -c 'print("z"*50000)')
  for n in $(seq 1 8); do
    curl -s -XPOST $A/mailbox/send -H 'content-type: application/json' \
      -d "{\"recipient\":\"$BID\",\"app\":\"flood\",\"type\":\"x\",\"id\":\"f-$n\",\"payload\":\"$MID\"}" >/dev/null
    sleep 1
  done
  sleep 10
  FN=$(curl -s "$B/mailbox/inbox?app=flood&limit=500" | q 'len(d.get("items",[]))')
  [ -n "$FN" ] && [ "$FN" -gt 0 ] && [ "$FN" -lt 8 ] \
    && ok "jatah per-pengirim mengikat: sebagian mendarat, sisanya DITOLAK (mendarat $FN dari 8)" \
    || bad "jatah per-pengirim tak mengikat / tak ada yang mendarat (=$FN)"
  # Yang sudah mendarat tak boleh digusur oleh banjir itu — inti kenapa kuota MENOLAK, bukan
  # menggusur: kalau menggusur, siapa pun bisa membuang order sah orang lain dgn kirim sampah.
  ST=$(curl -s "$B/mailbox/inbox?app=dmarket" | q 'len(d.get("items",[]))')
  [ "$ST" = "0" ] && ok "entri lama tetap utuh sesudah banjir (yang ini memang sudah di-ack)" \
    || bad "keadaan inbox dmarket tak terduga (=$ST)"
else
  echo "  · lewati uji jatah per-pengirim (set P2P_MAILBOX_INBOX_PER_SENDER_BYTES utk mengujinya)"
fi
fi

# ---------------------------------------------------------------- tahan
if run tahan; then
echo
echo "== TAHAN: pengirim yang mati, dedupe, payload rusak =="
$DK stop $CB >/dev/null 2>&1; sleep 2
RID="rst-$(date +%s)"
curl -s -XPOST $A/mailbox/send -H 'content-type: application/json' \
  -d "{\"recipient\":\"$BID\",\"app\":\"dchat\",\"type\":\"msg\",\"id\":\"$RID\",\"payload\":\"{}\"}" >/dev/null
sleep 4
$DK restart $CA >/dev/null 2>&1; sleep 12    # yang dibunuh PENGIRIMnya
P=$(curl -s $A/mailbox/status | q 'd.get("pending", d.get("count", -1))')
[ "$P" != "0" ] && [ "$P" != "-1" ] && ok "outbox selamat lintas restart PENGIRIM (pending=$P)" || bad "outbox hilang (=$P)"
SSE4=/tmp/dte_rs.log; : > $SSE4
# Sama seperti di bagian mailbox: pasang pendengar dulu, baru hidupkan B.
listen_b4() { for i in $(seq 1 60); do curl -sN --max-time 130 $B/events >> $SSE4 && return; sleep 1; done; }
listen_b4 & SP=$!
$DK start $CB >/dev/null 2>&1
for i in $(seq 1 130); do grep -q "$RID" $SSE4 && break; sleep 1; done
{ kill ${SP:-0}; wait ${SP:-0}; } 2>/dev/null
grep -q "$RID" $SSE4 && ok "titipan tetap sampai walau pengirim sempat mati" || bad "titipan hilang"

SSE5=/tmp/dte_dup.log; : > $SSE5
curl -sN --max-time 60 $B/events > $SSE5 & SP=$!; sleep 3
DID="dup-$(date +%s)"
for n in 1 2 3; do
  curl -s -XPOST $A/mailbox/send -H 'content-type: application/json' \
    -d "{\"recipient\":\"$BID\",\"app\":\"dchat\",\"type\":\"msg\",\"id\":\"$DID\",\"payload\":\"{\\\"n\\\":$n}\"}" >/dev/null
  sleep 2
done
sleep 20; { kill ${SP:-0}; wait ${SP:-0}; } 2>/dev/null
# Namanya BUKAN `C` — itu URL peer ketiga (baris 30). Tabrakan nama ini pernah membuat
# seluruh bagian custody merah dgn http=000 padahal byte-nya sampai (2026-08-15).
DUPN=$(grep -c "$DID" $SSE5)
[ "$DUPN" = "1" ] && ok "3× kirim (app,id) sama → penerima melihat SEKALI" || bad "dedupe bocor (=$DUPN)"

curl -s -XPOST $B/mailbox/send -H 'content-type: application/json' -d '{bukan json' >/dev/null 2>&1
curl -s -XPOST $B/docs/put -H 'content-type: application/json' -d '{"topic":"bukan-hex","key":"k","value":"v"}' >/dev/null 2>&1
curl -s -XPOST $B/crdt/contacts -H 'content-type: application/json' -d '{"endpoint_id":"pendek"}' >/dev/null 2>&1
curl -s -XPOST $B/mailbox/send -H 'content-type: application/json' \
  -d "{\"recipient\":\"$AID\",\"app\":\"dchat\",\"type\":\"msg\",\"id\":\"x\",\"payload\":\"$(python3 -c 'print("B"*500000)')\"}" >/dev/null 2>&1
sleep 3
[ "$(curl -s --max-time 8 $B/healthz)" = "ok" ] && ok "daemon hidup sesudah permintaan rusak/kelewat besar" || bad "daemon B tak sehat"
[ "$(curl -s --max-time 8 $B/identity | q 'd["endpoint_id"]')" = "$BID" ] && ok "identitas B utuh (tak restart diam-diam)" || bad "B restart/identitas beda"
fi

# ---------------------------------------------------------------- ghost
if run ghost; then
echo
echo "== GHOST: pruning liveness lintas host =="
GH=$(python3 -c "import os;print(os.urandom(32).hex())")
curl -s -XPOST $A/crdt/contacts -H 'content-type: application/json' -d "{\"endpoint_id\":\"$GH\"}" >/dev/null
ST=""
for i in $(seq 1 14); do
  ST=$(curl -s "$A/crdt/contacts?include_stale=1" | q 'next((c["stale"] for c in d["contacts"] if c["endpoint_id"]=="'$GH'"), "")')
  [ "$ST" = "True" ] && break; sleep 20
done
[ "$ST" = "True" ] && ok "ghost divonis mati" || bad "ghost tak pernah divonis (=$ST)"
[ "$(curl -s $A/crdt/contacts | q 'any(c["endpoint_id"]=="'$GH'" for c in d["contacts"])')" = "False" ] \
  && ok "ghost hilang dari daftar tampil" || bad "ghost masih tampil"
# Kontrol negatif — tanpa ini, "fix bekerja" tak terbedakan dari "semuanya disembunyikan".
BS=$(curl -s "$A/crdt/contacts?include_stale=1" | q 'next((c["stale"] for c in d["contacts"] if c["endpoint_id"]=="'$BID'"), "")')
BF=$(curl -s "$A/crdt/contacts?include_stale=1" | q 'next((c["fail_streak"] for c in d["contacts"] if c["endpoint_id"]=="'$BID'"), -1)')
[ "$BS" = "False" ] && [ "$BF" = "0" ] && ok "peer HIDUP B tetap tampil (stale=False fail=0)" || bad "peer hidup tercemar (stale=$BS fail=$BF)"
fi

# ---------------------------------------------------------------- custody
if run custody; then
echo
echo "== CUSTODY: byte sampai walau PENGIRIM tak pernah online lagi =="
# Inilah satu-satunya bagian yang menguji alasan fitur custody ada. Bedanya dari bagian
# `tahan`: di sana pengirim cuma restart (dan tetap jadi sumber byte); di sini pengirim
# DIMATIKAN dan tak pernah dinyalakan lagi sebelum asersinya jatuh tempo.
for pair in "$A:$BID" "$A:$CID" "$B:$AID" "$B:$CID" "$C:$AID" "$C:$BID"; do
  curl -s -XPOST "${pair%%:*}/crdt/contacts" -H 'content-type: application/json' \
    -d "{\"endpoint_id\":\"${pair##*:}\"}" >/dev/null
done
K=""
for i in $(seq 1 15); do
  K=$(curl -s "$A/crdt/contacts?include_stale=1" | q 'next((c["enc_pubkey"] for c in d["contacts"] if c["endpoint_id"]=="'$CID'"), "")')
  [ -n "$K" ] && [ "$K" != "None" ] && break; sleep 4
done
[ -n "$K" ] && [ "$K" != "None" ] && ok "enc_pubkey C resolve di A (prasyarat enkripsi titipan)" \
  || bad "enc_pubkey C tak resolve — titipan tak mungkin dienkripsi"

# ~2MB = multi-chunk (CHUNK 256KB) tapi masih cepat lewat tunnel SSH. 64MB diuji manual.
F=$(mktemp); head -c 2097152 /dev/urandom > "$F"
SUM=$(shasum -a 256 "$F" | cut -d' ' -f1)

$DK stop $CC >/dev/null 2>&1; sleep 3
RESP=$(curl -s -XPOST "$A/blobs?peer=$CID&name=uji.bin&mime=application/octet-stream" \
  --data-binary @"$F" -H 'content-type: application/octet-stream')
QD=$(echo "$RESP" | q 'str(d.get("queued"))')
BID_BLOB=$(echo "$RESP" | q 'd.get("id","")')
[ "$QD" = "True" ] && [ "$BID_BLOB" = "$SUM" ] \
  && ok "kirim ke C (mati) → queued + id = sha256 isi file" || bad "balasan kirim tak sesuai ($RESP)"

# Replikasi di-spawn saat balasan queued; beri waktu enkripsi 2MB + tiga dial.
CNT=0
for i in $(seq 1 20); do
  CNT=$(curl -s $B/custody/status | q 'd.get("count",0)')
  [ "${CNT:-0}" != "0" ] && break; sleep 3
done
[ "${CNT:-0}" != "0" ] && ok "B memegang titipan (count=$CNT)" || bad "B tak menerima titipan apa pun"
# Penitip TAK BOLEH bisa membaca isi file — byte di gudangnya wajib ciphertext.
# Path-nya /data, BUKAN /app/storage/... — runtime_dir p2pd = induk dari `--identity`
# (cli.rs), dan container ini dijalankan dgn `--identity /data/identity.key`. Path lama
# menunjuk direktori yang tak pernah ada di image ini, jadi hasilnya selalu kosong dan
# asersinya lulus tanpa memeriksa apa pun — kontrol negatif yang sama sekali tak menjaga.
PLAIN=$($DK exec $CB sh -c "grep -c . /data/incoming/$SUM 2>/dev/null" 2>/dev/null)
[ -z "$PLAIN" ] && ok "B tak memegang plaintext-nya (cuma ciphertext di custody/)" \
  || bad "B punya salinan plaintext di incoming/ — enkripsi custody bocor"

$DK stop $CA >/dev/null 2>&1          # pengirim hilang SELAMANYA
$DK start $CC >/dev/null 2>&1; sleep 12
GOT=""; CODE=""
for i in $(seq 1 40); do              # tick custody 90s → ≤2 tick + kelonggaran
  CODE=$(curl -s --max-time 60 -o /tmp/dte_cust.bin -w '%{http_code}' "$C/blobs/$SUM")
  [ "$CODE" = "200" ] && { GOT=$(shasum -a 256 /tmp/dte_cust.bin | cut -d' ' -f1); break; }
  sleep 10
done
[ "$GOT" = "$SUM" ] && ok "byte mendarat UTUH di C lewat penitip, pengirim tetap mati" \
  || bad "byte tak sampai / rusak (got=${GOT:-tak-ada} http=${CODE:-kosong} percobaan=$i)"
CT=$(curl -s -o /dev/null -w '%{content_type}' "$C/blobs/$SUM")
[ "$CT" = "application/octet-stream" ] && ok "content-type ikut terbawa (.mime ditulis)" \
  || bad "content-type hilang (=$CT) — gambar/video akan render rusak"

for i in $(seq 1 12); do
  CNT=$(curl -s $B/custody/status | q 'd.get("count",0)')
  [ "${CNT:-1}" = "0" ] && break; sleep 10
done
[ "${CNT:-1}" = "0" ] && ok "B membuang titipan sesudah tuntas diantar" || bad "titipan menumpuk di B (=$CNT)"
rm -f "$F"
$DK start $CA >/dev/null 2>&1
fi

# ---------------------------------------------------------------- kuota
if run kuota; then
echo
echo "== KUOTA: direktori blob berhenti tumbuh selamanya, tanpa memakan yang masih dirujuk =="
# Bagian ini mengukur DISK, bukan kanal — jadi ia sengaja tak menyentuh `docs/put` sama sekali.
# (Pelajaran 20260815-06: dua kali dalam satu sesi alat ukur berbasis `docs/put` meracuni
# topiknya sendiri dan hampir menghasilkan kesimpulan terbalik.)
#
# Dijalankan dengan kuota kecil + tenggang & TTL dimatikan supaya yang diuji betul-betul jalur
# kuota+LRU, bukan kebetulan umur:
#   P2P_BLOB_MAX_BYTES=6291456 P2P_BLOB_GRACE_MS=0 P2P_BLOB_TTL_SECS=0 P2P_BLOB_TICK_SECS=20 \
#     bash plugins/DChat/harness/dchat-transport-e2e.sh --only=kuota
# `sed` melucuti escape ANSI: tracing mewarnai nama field, jadi di log mentah "tick_secs=20"
# sebenarnya "tick_secs\e[0m\e[2m=\e[0m20" dan pencocokan literal apa pun meleset.
POL=$($DK logs $CB 2>&1 | grep -a "blob quota policy" | tail -1 | sed 's/\x1b\[[0-9;]*m//g')
[ -n "$POL" ] && ok "kebijakan blob terbaca di log B (binary memang yang baru)" \
  || bad "log 'blob quota policy' tak ada — kemungkinan besar binary LAMA yang jalan"
# Env yang tak sampai ke container adalah kegagalan DIAM: tick tetap 300 detik, loop tunggu di
# bawah kehabisan waktu, dan hasilnya terbaca sbg "kuota tak ditegakkan". Terjadi sekali
# (passthrough `-e` kelupaan), jadi sekarang dibaca balik dari log, bukan diasumsikan.
echo "$POL" | grep -q "tick_secs=${P2P_BLOB_TICK_SECS:-300}" \
  && ok "env kebijakan benar-benar sampai ke daemon (tick_secs=${P2P_BLOB_TICK_SECS:-300})" \
  || bad "env tak sampai ke container — hasil di bawah tak sah ($POL)"
CAP=$(curl -s $B/blobs/status | q 'd.get("cap",0)')
[ "${CAP:-0}" != "0" ] && echo "  · cap B = $CAP byte" \
  || bad "/blobs/status tak menjawab cap — fitur belum ada di binary ini"

for pair in "$A:$BID" "$B:$AID"; do
  curl -s -XPOST "${pair%%:*}/crdt/contacts" -H 'content-type: application/json' \
    -d "{\"endpoint_id\":\"${pair##*:}\"}" >/dev/null
done
sleep 5

# Enam berkas 2 MB → 12 MB, jauh di atas kuota uji 6 MB. Isi ACAK supaya tiap id berbeda
# (content-addressed: konten identik = satu blob saja, dan tangganya jadi tak ada).
IDS=()
KF=$(mktemp)
for i in $(seq 1 6); do
  head -c 2097152 /dev/urandom > "$KF"
  RID=$(curl -s -XPOST "$A/blobs?peer=$BID&name=k$i.bin&mime=application/octet-stream" \
    --data-binary @"$KF" -H 'content-type: application/octet-stream' | q 'd.get("id","")')
  IDS+=("$RID")
  sleep 1   # jarak waktu mendarat = urutan LRU yang bisa dibaca
done
rm -f "$KF"
[ "${#IDS[@]}" = "6" ] && [ -n "${IDS[0]}" ] && ok "enam blob 2MB mendarat di B" \
  || bad "pengiriman blob gagal (ids=${IDS[*]})"

# Sematkan yang KEDUA — kontrol positif. Ia lebih tua dari empat lainnya, jadi kalau pin tak
# dihormati ia termasuk yang pertama dibuang.
PINRES=$(curl -s -XPUT "$B/blobs/${IDS[1]}/pin" -H 'content-type: application/json' -d '{"pinned":true}')
[ "$(echo "$PINRES" | q 'str(d.get("ok"))')" = "True" ] && ok "pin dipasang di B" || bad "pin gagal ($PINRES)"

echo "  · sebelum sapu: $(curl -s $B/blobs/status | q '"count=%s bytes=%s pinned=%s" % (d.get("count"),d.get("bytes"),d.get("pinned"))')"

# Tunggu housekeeping. Default tick 300s; harness biasanya menjalankannya dgn TICK 20s.
BYTES=0; CNT=0
for i in $(seq 1 40); do
  ST=$(curl -s $B/blobs/status)
  BYTES=$(echo "$ST" | q 'd.get("bytes",0)'); CNT=$(echo "$ST" | q 'd.get("count",0)')
  [ "${BYTES:-0}" -le "${CAP:-0}" ] 2>/dev/null && [ "${CNT:-0}" != "0" ] && break
  sleep 15
done
echo "  · sesudah sapu: count=$CNT bytes=$BYTES cap=$CAP"
# DUA syarat, bukan satu: `count == 0` juga memenuhi `bytes <= cap` — hijau yang berbohong,
# kesalahan yang sudah dibayar sekali di `custody_status`.
{ [ "${BYTES:-0}" -le "${CAP:-1}" ] && [ "${CNT:-0}" != "0" ]; } 2>/dev/null \
  && ok "direktori B turun ke bawah kuota TANPA jadi kosong" \
  || bad "kuota tak ditegakkan atau menyapu habis (count=$CNT bytes=$BYTES cap=$CAP)"

# Kontrol POSITIF & NEGATIF berpasangan. Tanpa yang negatif, "tak ada yang tersapu" lolos hijau.
C2=$(curl -s -o /dev/null -w '%{http_code}' "$B/blobs/${IDS[1]}")
[ "$C2" = "200" ] && ok "blob TERPIN selamat walau paling tua kedua" || bad "blob terpin ikut tersapu (http=$C2)"
C1=$(curl -s -o /dev/null -w '%{http_code}' "$B/blobs/${IDS[0]}")
[ "$C1" = "404" ] && ok "blob tertua tak-terpin memang tersapu" \
  || bad "tak ada yang tersapu sama sekali (tertua http=$C1) — kuota cuma dilaporkan, tak ditegakkan"

# A memegang salinan asal-LOKAL dari keenamnya (12 MB, dua kali lipat kuota) — dan justru itu
# yang tak boleh disapu: A satu-satunya sumber pull bagi penerima yang belum menarik.
LA=$(curl -s -o /dev/null -w '%{http_code}' "$A/blobs/${IDS[0]}")
[ "$LA" = "200" ] && ok "salinan asal-lokal di A kebal walau A melewati kuota" \
  || bad "salinan lokal pengirim ikut tersapu (http=$LA) — sumber pemulihan hilang"
echo "  · A: $(curl -s $A/blobs/status | q '"count=%s bytes=%s local_bytes=%s" % (d.get("count"),d.get("bytes"),d.get("local_bytes"))')"

# Sidecar tak boleh jadi yatim: `.mime` tanpa blob = content-type salah / berkas sampah.
NB=$($DK exec $CB sh -c 'ls /data/incoming 2>/dev/null | grep -c "^[0-9a-f]\{64\}$"')
NM=$($DK exec $CB sh -c 'ls /data/incoming 2>/dev/null | grep -c "\.mime$"')
[ "${NB:-0}" = "${NM:-1}" ] && ok "nol sidecar .mime yatim (blob=$NB mime=$NM)" \
  || bad "sidecar yatim tertinggal (blob=$NB mime=$NM)"

# Daemon tak boleh restart diam-diam di tengah semua ini — kalau ia restart, "tersapu" bisa
# saja berarti "container baru dgn direktori kosong".
[ "$(curl -s $B/healthz)" = "ok" ] && [ "$(curl -s $B/identity | q 'd["endpoint_id"]')" = "$BID" ] \
  && ok "B tetap daemon yang sama (tak restart diam-diam)" || bad "identitas B berubah — hasil di atas tak sah"
fi

echo
echo "== RINGKAS: $LULUS lulus, $GAGAL gagal =="
echo "Bersih-bersih: $DK rm -f $CA $CB $CC && $DK network rm lvdiag"
exit $([ $GAGAL -eq 0 ] && echo 0 || echo 1)
