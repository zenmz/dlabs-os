#!/usr/bin/env bash
# Harness E2E DMarket lintas-host — dua peer (penjual & pembeli) di VPS, rantai
# penuh dari root ceremony sampai byte artifact sampai ke pembeli.
#
# KENAPA ADA SKRIP INI. Hot-key di harness terikat `/etc/machine-id`, jadi
# container yang di-recreate mematikan SELURUH key — tiap uji lintas-host berarti
# mengulang ceremony dari nol. Sesi 2026-08-07 melakukannya manual berjam-jam,
# lalu harness-nya dibongkar, lalu enam bug ditemukan lewat review kode yang tak
# bisa lagi dibuktikan hidup. Skrip ini supaya ongkos itu dibayar sekali.
#
# WAJIB `down -v` sebelum uji ganti kode: named volume mem-persist p2pd lama dan
# MENUTUPI binary baru di image (rebuild image saja TIDAK cukup). `--fresh`
# melakukannya untukmu.
#
# Passphrase di bawah nilai UJI, hidup cuma di dalam container throwaway ini.
# Jangan pernah menaruh passphrase sungguhan di sini.
#
# Pakai:
#   plugins/DMarket/harness/f3-e2e.sh --fresh --scenario=retry
#   plugins/DMarket/harness/f3-e2e.sh --fresh --scenario=restart
#   plugins/DMarket/harness/f3-e2e.sh --scenario=besar
#   plugins/DMarket/harness/f3-e2e.sh --scenario=beban    # gossip live diukur di tengah alur penuh
#   plugins/DMarket/harness/f3-e2e.sh --teardown
#
# Empat peer `servertest-peer-*` di VPS yang sama TIDAK disentuh sama sekali
# (project name, port, volume, dan network compose semuanya terpisah).

set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../../.." && pwd)"
cd "$ROOT_DIR"

CTX="${P2PTEST_CTX:-kemenpora-dev}"
PROJECT="dmarketf3"
COMPOSE_FILE="plugins/DMarket/harness/docker-compose.f3.yml"
SELLER="${PROJECT}-seller-1"
BUYER="${PROJECT}-buyer-1"

# --- nilai uji (throwaway) ---------------------------------------------------
ROOT_PASS_1="uji-root-holder-satu"
ROOT_PASS_2="uji-root-holder-dua"
OPS_PASS="uji-operational-signer"
REL_PASS="uji-release-signer-2026"
BUYER_PASS="uji-buyer-key-2026"
OPS_CERT="ops-uji"
REL_CERT="rel-uji"
PRODUCT_ID="plugin:dhalo"
OFFER_ID="offer-dhalo-1"

SCENARIO="retry"
FRESH=0
TEARDOWN=0

for arg in "$@"; do
    case "$arg" in
        --scenario=*) SCENARIO="${arg#*=}" ;;
        --fresh) FRESH=1 ;;
        --teardown) TEARDOWN=1 ;;
        *) echo "argumen tak dikenal: $arg" >&2; exit 2 ;;
    esac
done

# Selalu periksa PENANDA POSITIF, jangan menebak kegagalan dari kata "message"/
# "error" — respons sukses ceremony pun memuat `message`, dan pemeriksaan
# negatif seperti itu membuat langkah yang berhasil dilaporkan gagal.
expect() {
    local resp="$1" marker="$2" what="$3"
    echo "$resp" | grep -q "$marker" || die "$what gagal: $resp"
}

log()  { printf '\n\033[1;36m[f3]\033[0m %s\n' "$1"; }
ok()   { printf '\033[1;32m  ✓\033[0m %s\n' "$1"; }
warn() { printf '\033[1;33m  !\033[0m %s\n' "$1"; }
die()  { printf '\033[1;31m  ✗\033[0m %s\n' "$1" >&2; exit 1; }

dc() { docker --context "$CTX" compose -p "$PROJECT" -f "$COMPOSE_FILE" "$@"; }
dx() { docker --context "$CTX" exec -i "$@"; }

# HTTP dijalankan DARI DALAM container: tak bergantung port host/firewall VPS,
# dan `X-Requested-With` disertakan karena gerbang lisensi menuntutnya.
api() {
    local container="$1" method="$2" path="$3" body="${4:-}"
    if [ -n "$body" ]; then
        dx "$container" curl -sS -X "$method" "http://localhost:5758${path}" \
            -H 'Content-Type: application/json' -H 'Accept: application/json' \
            -H 'X-Requested-With: XMLHttpRequest' -d "$body"
    else
        dx "$container" curl -sS -X "$method" "http://localhost:5758${path}" \
            -H 'Accept: application/json' -H 'X-Requested-With: XMLHttpRequest'
    fi
}

# Baca satu nilai dari JSON tanpa mengandalkan jq ada di host.
jget() { python3 -c "import json,sys;d=json.load(sys.stdin);print(eval('d'+sys.argv[1]))" "$1"; }

artisan() { dx "$1" php artisan "${@:2}"; }

# Image runtime TIDAK memuat sqlite3 — baca/tulis DB lewat Laravel sendiri.
setting_get() { dx "$1" php artisan tinker --execute="echo json_encode(\\App\\Models\\Setting::where('key','$2')->value('value'));" | tail -1; }
setting_put() { dx "$1" php artisan tinker --execute="\\App\\Models\\Setting::updateOrCreate(['key'=>'$2'],['value'=>json_decode(base64_decode('$3'),true)]); echo 'ok';" | tail -1; }

# --- teardown ---------------------------------------------------------------
if [ "$TEARDOWN" = 1 ]; then
    log "Bongkar harness $PROJECT (volume ikut dibuang)"
    dc down -v
    ok "Harness dibongkar. Peer servertest-* tak disentuh."
    exit 0
fi

# --- fase 1: harness hidup ---------------------------------------------------
if [ "$FRESH" = 1 ]; then
    log "down -v (volume lama menutupi binary daemon — rebuild image saja tak cukup)"
    dc down -v || true
fi

log "up -d"
PUBLIC_HOST="${PUBLIC_HOST:-72.62.122.22}" dc up -d
sleep 8

for c in "$SELLER" "$BUYER"; do
    dx "$c" sh -c 'command -v curl >/dev/null' || die "curl tak ada di $c — skrip ini bergantung padanya"
done
ok "dua container hidup, curl tersedia"

# --- fase 2: ceremony penjual ------------------------------------------------
log "Root bootstrap 2-of-2 di penjual"
resp=$(api "$SELLER" POST /api/plugins/dmarket-governance/root/bootstrap \
    "{\"threshold\":2,\"holders\":[{\"key_id\":\"h1\",\"passphrase\":\"$ROOT_PASS_1\"},{\"key_id\":\"h2\",\"passphrase\":\"$ROOT_PASS_2\"}]}")
expect "$resp" '"pubkey"' "root bootstrap"
ok "root policy terpasang di penjual"

# DUA FASE: "ajukan" menulis envelope ber-passphrase ke vault + mengantre
# pengajuannya, "terbitkan" mengumpulkan tanda tangan Root Council. Keduanya
# lewat DMarketOps (plugin pendaftaran key full-atomic dihapus 2026-08-11).
# Server yang menjamin urutannya: key selalu ada sebelum cert-nya diminta, jadi
# tak ada lagi jalur "cert sah tapi tak ada envelope yang bisa dibuka".
log "Ajukan signing request operational signer ($OPS_CERT)"
resp=$(api "$SELLER" POST /api/plugins/dmarket-ops/requests \
    "{\"cert_type\":\"operational-signer\",\"cert_id\":\"$OPS_CERT\",\"not_before\":0,\"not_after\":9999999999,
      \"product_scope\":[\"*\"],\"capabilities\":[\"license.issue\",\"license.renew\",\"catalog.publish\"],
      \"quota\":null,\"passphrase\":\"$OPS_PASS\"}")
ops_req=$(echo "$resp" | jget "['request_id']") || die "signing request ops gagal: $resp"
ops_pubkey=$(echo "$resp" | jget "['holder_pubkey']") || die "pubkey ops tak terbaca: $resp"
ok "request ops $ops_req siap (pubkey $ops_pubkey)"

log "Terbitkan OperationalSignerCert ($OPS_CERT) — Root Council menandatangani"
resp=$(api "$SELLER" POST "/api/plugins/dmarket-ops/requests/$ops_req/issue" \
    "{\"root_signers\":[{\"holder\":\"h1\",\"passphrase\":\"$ROOT_PASS_1\"},{\"holder\":\"h2\",\"passphrase\":\"$ROOT_PASS_2\"}]}")
expect "$resp" '"event_hash"' "cert operational"
ok "$OPS_CERT terbit"

log "Ajukan ReleaseSignerCert ($REL_CERT) — key disiapkan sekalian"
resp=$(api "$SELLER" POST /api/plugins/dmarket-release-publishing/certs \
    "{\"cert_id\":\"$REL_CERT\",\"not_before\":0,\"not_after\":9999999999,
      \"product_scope\":[\"*\"],\"passphrase\":\"$REL_PASS\"}")
rel_req=$(echo "$resp" | jget "['request_id']") || die "ajukan cert release gagal: $resp"

log "Terbitkan ReleaseSignerCert ($REL_CERT)"
resp=$(api "$SELLER" POST "/api/plugins/dmarket-ops/requests/$rel_req/issue" \
    "{\"root_signers\":[{\"holder\":\"h1\",\"passphrase\":\"$ROOT_PASS_1\"},{\"holder\":\"h2\",\"passphrase\":\"$ROOT_PASS_2\"}]}")
expect "$resp" '"event_hash"' "cert release"
ok "$REL_CERT terbit"

# --- fase 3: RootPolicy genesis ke pembeli -----------------------------------
# Instalasi baru WAJIB memegang RootPolicy genesis untuk bisa memverifikasi cert
# apa pun. Di produksi itu "baked into build"; di uji disalin A→B.
log "Salin RootPolicy genesis penjual → pembeli"
policy=$(setting_get "$SELLER" licensing_root_policy)
echo "$policy" | grep -q 'root_keys' || die "root policy penjual kosong/tak terbaca: $policy"
# base64 supaya isi JSON tak perlu di-escape berlapis lewat shell → tinker → PHP.
policy_b64=$(printf '%s' "$policy" | base64 | tr -d '\n')
setting_put "$BUYER" licensing_root_policy "$policy_b64" >/dev/null
echo "$(setting_get "$BUYER" licensing_root_policy)" | grep -q 'root_keys' || die "genesis tak mendarat di pembeli"
ok "genesis tersalin"

# --- fase 4: saling kenal ----------------------------------------------------
log "Tukar kontak dua arah"
seller_ep=$(dx "$SELLER" curl -sS http://localhost:3040/identity | jget "['endpoint_id']")
buyer_ep=$(dx "$BUYER" curl -sS http://localhost:3040/identity | jget "['endpoint_id']")
[ -n "$seller_ep" ] && [ -n "$buyer_ep" ] || die "endpoint_id tak terbaca dari daemon"
api "$BUYER"  POST /api/p2p/contacts "{\"endpoint_id\":\"$seller_ep\",\"trusted\":true}" >/dev/null
api "$SELLER" POST /api/p2p/contacts "{\"endpoint_id\":\"$buyer_ep\",\"trusted\":true}"  >/dev/null
ok "penjual=$seller_ep pembeli=$buyer_ep"

echo "$seller_ep" > /tmp/f3-seller-ep
echo "$buyer_ep"  > /tmp/f3-buyer-ep

# --- fase 5: katalog ---------------------------------------------------------
log "Terbitkan ProductDefinition + VendorOffer"
resp=$(api "$SELLER" POST /api/plugins/dmarket-catalog/products \
    "{\"product_id\":\"$PRODUCT_ID\",\"display_name\":\"DHalo\",\"description\":\"Paket uji harness f3\",
      \"available_kinds\":[\"lifetime\"],\"terms_version\":\"v1\",\"terms_hash\":\"$(printf 'terms-uji' | shasum -a 256 | cut -d' ' -f1)\",
      \"status\":\"active\",\"cert_id\":\"$OPS_CERT\",\"passphrase\":\"$OPS_PASS\"}")
expect "$resp" '"product_id"' "publish product"
ok "produk $PRODUCT_ID terbit"

# `binding` cuma diisi sequence: endpoint_id & encryption_pubkey di-resolve
# controller dari identitas device ini sendiri, jadi tak ada peluang salah ketik.
# Tak boleh dikirim benar-benar kosong — validasi `required|array` menolak [].
resp=$(api "$SELLER" POST /api/plugins/dmarket-catalog/offers \
    "{\"offer_id\":\"$OFFER_ID\",\"product_id\":\"$PRODUCT_ID\",\"kind\":\"lifetime\",
      \"currency\":\"IDR\",\"amount_minor\":100000,\"cert_id\":\"$OPS_CERT\",
      \"passphrase\":\"$OPS_PASS\",\"binding\":{\"binding_sequence\":1}}")
expect "$resp" '"offer_hash"' "publish offer"
ok "offer $OFFER_ID terbit"

# --- fase 6: paket + release -------------------------------------------------
# Ukuran artifact menentukan JALUR publish: yang kecil lewat HTTP multipart, yang
# besar lewat service langsung — PHP default `upload_max_filesize` 2M / `post_max_size`
# 8M akan menolak berkas puluhan MB, dan menaikkannya berarti membangun ulang image.
publish_release() {
    local release_id="$1" zip_path="$2" version="$3"
    local size
    size=$(dx "$SELLER" stat -c%s "$zip_path")

    if [ "$size" -lt 2000000 ]; then
        api_multipart_release "$release_id" "$zip_path" "$version"
    else
        publish_release_direct "$release_id" "$zip_path" "$version"
    fi
}

api_multipart_release() {
    dx "$SELLER" curl -sS -X POST http://localhost:5758/api/plugins/dmarket-release-publishing/releases \
        -H 'Accept: application/json' -H 'X-Requested-With: XMLHttpRequest' \
        -F "release_id=$1" -F "product_id=$PRODUCT_ID" -F "version=$3" \
        -F "artifact=@$2;type=application/zip" \
        -F 'artifact_format=dlabsos-plugin-zip' -F 'platform=any' -F 'source_protection=none' \
        -F "cert_id=$REL_CERT" -F "passphrase=$REL_PASS"
}

publish_release_direct() {
    local release_id="$1" zip_path="$2" version="$3"
    dx "$SELLER" php artisan tinker --execute="
        \$vault = new \\DLabs\\DMarketLicensingKit\\KeyVault\\HotKeyVault(
            'release-signer/$REL_CERT', \\App\\Licensing\\DomainSeparation::NETWORK_ID,
            \\DLabs\\DMarketLicensingKit\\KeyVault\\Support\\KeyVaultPaths::envelope('release-signer/$REL_CERT'),
            \\DLabs\\DMarketLicensingKit\\KeyVault\\MachineId\\MachineIdResolver::detect(),
            new \\DLabs\\DMarketLicensingKit\\KeyVault\\FailedAttemptTracker(
                \\DLabs\\DMarketLicensingKit\\KeyVault\\Support\\KeyVaultPaths::attempts('release-signer/$REL_CERT')));
        \$key = \$vault->unlock('$REL_PASS', time());
        \$r = app(\\DLabs\\DMarketLicensingKit\\Package\\ReleasePublishService::class)->publish(
            '$release_id', '$PRODUCT_ID', '$version', '$zip_path', 'dlabsos-plugin-zip', 'any',
            '1.0.0', null, 'none', '$REL_CERT', \$key, time());
        echo json_encode(['release_id'=>\$r->releaseId,'artifact_hash'=>\$r->artifactHash,'artifact_size'=>\$r->artifactSize]);
    " | tail -1
}

# --- fase 7: pembeli menyusul katalog ----------------------------------------
buyer_catch_up() {
    # DUA feed, bukan satu. Cert hidup di feed GOVERNANCE/lisensi sedangkan
    # produk & offer di feed KATALOG; tanpa `license:catch-up` objek katalog
    # nyangkut di karantina selamanya ("catalog_settling: true") karena cert
    # penandatangannya tak pernah sampai.
    #
    # Masing-masing dua kali: putaran pertama menarik inventory, putaran kedua
    # memproses ulang karantina setelah rujukannya mendarat.
    for _ in 1 2; do
        artisan "$BUYER" license:catch-up --peer="$1" >/dev/null 2>&1 || true
        sleep 2
    done
    for _ in 1 2; do
        artisan "$BUYER" catalog:catch-up --peer="$1" >/dev/null 2>&1 || true
        sleep 2
    done
}

# --- fase 8: order sampai siap approve ---------------------------------------
# Berhenti TEPAT sebelum approve: approve-lah pemicu penarikan byte, dan tiap
# skenario memperlakukan momen itu berbeda.
prepare_order() {
    log "Pembeli menyusul katalog"
    buyer_catch_up "$seller_ep"
    resp=$(api "$BUYER" GET /api/plugins/dmarket/catalog)
    echo "$resp" | grep -q "$OFFER_ID" || die "offer belum sampai ke pembeli: $resp"
    ok "offer terverifikasi di pembeli"

    log "Buat key buyer + ajukan order"
    artisan "$BUYER" key:issue buyer <<< "$BUYER_PASS
$BUYER_PASS" >/dev/null 2>&1 || true
    resp=$(api "$BUYER" POST /api/plugins/dmarket/orders \
        "{\"offer_id\":\"$OFFER_ID\",\"passphrase\":\"$BUYER_PASS\"}")
    ORDER_ID=$(echo "$resp" | jget "['order_id']") || die "submit order gagal: $resp"
    ok "order $ORDER_ID diajukan"

    sleep 5
    log "Penjual terima + pembeli lapor bayar"
    api "$SELLER" POST "/api/plugins/dmarket-order-approval/orders/$ORDER_ID/accept" \
        "{\"amount_minor\":100000,\"currency\":\"IDR\",\"payment_instructions\":\"transfer uji\",
          \"cert_id\":\"$OPS_CERT\",\"passphrase\":\"$OPS_PASS\"}" >/dev/null
    sleep 4
    api "$BUYER" POST "/api/plugins/dmarket/orders/$ORDER_ID/report-payment" \
        "{\"transfer_reference\":\"UJI-1\",\"amount_claimed\":100000,\"passphrase\":\"$BUYER_PASS\"}" >/dev/null
    sleep 4
    ok "order siap di-approve"
}

# Keadaan pengiriman byte menurut catatan order pembeli — satu-satunya sumber
# yang dipakai menilai lulus/tidak.
delivery_state() {
    dx "$BUYER" php artisan tinker --execute="
        \$r = \\App\\Commerce\\Order\\Models\\OrderRecord::where('order_id','$ORDER_ID')->where('role','buyer')->first();
        echo json_encode(\$r?->fulfillment_json['package'] ?? null);
    " | tail -1
}

# Keadaan gossip menurut daemon sendiri. `/topics` adalah SATU-SATUNYA jendela ke
# registry langganan in-memory `node.topics`; tanpanya "feed tak ter-subscribe sesudah
# restart" cuma bisa ditebak dari akibatnya (dan itulah yang bikin cacatnya lolos lama).
#
# `-1` = tak terbaca (mis. binary p2pd LAMA yang belum punya `/topics`, atau daemon
# belum siap). Sengaja tidak fatal: uji-merah terhadap binary lama harus tetap sampai
# ke assert hasil sebenarnya (objek katalog sampai/tidak), bukan mati di alat ukurnya.
daemon() { dx "$1" curl -sS "http://localhost:3040$2" 2>/dev/null || true; }
feed_topics() { daemon "$1" /topics | python3 -c "import json,sys
try: print(sum(1 for t in json.load(sys.stdin)['topics'] if t['mode']=='append_feed'))
except Exception: print(-1)"; }
online_count() { daemon "$1" /presence/online | python3 -c "import json,sys
try: print(len(json.load(sys.stdin)['peers']))
except Exception: print(-1)"; }

# --- instrumen gossip live ----------------------------------------------------
# `/topics` (di atas) menjawab "apakah langganannya ada". Ia TIDAK bisa menjawab "apakah
# byte-nya benar-benar mengalir lewat gossip" — itu pembukuan kita sendiri
# (source: presence-bookkeeping), dan `/docs/entries` juga tak bisa karena catch-up ALPN
# membuat hasil akhirnya identik. Yang memisahkan live dari catch-up cuma metrik actor
# iroh-gossip di /gossip/stats.
#
# Dan hanya kolom RECV di PENERIMA yang sah: msgs_data_sent dinaikkan saat OutEvent dibuat,
# SEBELUM byte-nya menyentuh kabel — jadi ia tetap naik walau frame-nya ditolak TooLarge.
gsnap_f3() { daemon "$1" /gossip/stats | python3 -c "import json,sys
try:
    d = json.load(sys.stdin)
    print(' '.join(str(d[k]) for k in
        ('msgs_data_sent','msgs_data_recv','msgs_data_recv_size','neighbor_up','neighbor_down')))
except Exception: print('-1 -1 -1 -1 -1')"; }
recv_f3() { gsnap_f3 "$1" | cut -d' ' -f2; }

# Topik khusus alat ukur — SENGAJA terpisah dari topik DMarket mana pun, supaya probe-nya
# tak ikut terseret semantik katalog/lisensi.
#
# Modenya EPHEMERAL, bukan MergeDoc. Ini bukan selera: `docs/put` menumpuk state, jadi satu
# probe besar menggemukkan snapshot topik probe SELAMANYA dan semua probe kecil sesudahnya
# ikut melewati batas frame — lalu terbaca "merah" padahal kanalnya sehat. Persis itu yang
# terjadi pada percobaan pertama 2026-08-15: P0-8KB meracuni topiknya, dan P1/P2/P3 melaporkan
# gossip mati untuk sistem yang justru bekerja. Ephemeral: ukuran payload persis yang kita
# minta, tak ada yang menumpuk.
PROBE_TOPIC=""
probe_setup() {
    PROBE_TOPIC=$(python3 -c "import hashlib;print(hashlib.sha256(b'probe-beban').hexdigest())")
    local sid bid
    sid=$(daemon "$SELLER" /identity | jget "['endpoint_id']")
    bid=$(daemon "$BUYER" /identity | jget "['endpoint_id']")
    dx "$SELLER" curl -sS -XPOST http://localhost:3040/topics/subscribe -H 'content-type: application/json' \
        -d "{\"topic\":\"$PROBE_TOPIC\",\"mode\":\"ephemeral\",\"members\":[\"$bid\"]}" >/dev/null 2>&1 || true
    dx "$BUYER" curl -sS -XPOST http://localhost:3040/topics/subscribe -H 'content-type: application/json' \
        -d "{\"topic\":\"$PROBE_TOPIC\",\"mode\":\"ephemeral\",\"members\":[\"$sid\"]}" >/dev/null 2>&1 || true
    sleep 14
}

# Satu probe live. → mencetak "label ukuran recv_delta t=Ns"
probe_live() {  # $1=container penulis $2=container pengukur $3=byte $4=label
    local base now i rd=0
    base=$(recv_f3 "$2")
    python3 -c "
import base64,json,os,sys
sys.stdout.write(json.dumps({'topic':'$PROBE_TOPIC','payload':base64.b64encode(os.urandom($3)).decode()}))" \
        > /tmp/f3_probe.json
    dx "$1" sh -c "cat > /tmp/p.json" < /tmp/f3_probe.json
    dx "$1" curl -sS -XPOST http://localhost:3040/topics/publish -H 'content-type: application/json' \
        --data-binary @/tmp/p.json >/dev/null 2>&1 || true
    for i in $(seq 1 20); do
        now=$(recv_f3 "$2")
        if [ "${now:-0}" -gt "${base:-0}" ] 2>/dev/null; then rd=$((now - base)); break; fi
        sleep 1
    done
    printf '    probe %-22s %6sB  recv_delta=%s  t=%ss\n' "$4" "$3" "$rd" "$i"
    [ "$rd" != "0" ]
}

blob_count() { dx "$BUYER" sh -c 'ls -1 /app/storage/daemons/p2p/incoming 2>/dev/null | wc -l' | tr -d ' '; }
blob_list()  { dx "$BUYER" sh -c 'ls -l /app/storage/daemons/p2p/incoming 2>/dev/null'; }
jobs_pending() { dx "$BUYER" php artisan tinker --execute="echo \\Illuminate\\Support\\Facades\\DB::table('jobs')->count();" | tail -1; }

# --- paket dummy -------------------------------------------------------------
# Plugin sungguhan sekecil mungkin: `plugin:pack` menuntut manifest yang sah,
# jadi dibuat apa adanya lalu di-pack pakai command produksi — bukan zip palsu
# yang tak akan pernah lolos verifikasi manifest_hash.
make_dummy_plugin() {
    local padding_mb="${1:-0}"
    dx "$SELLER" sh -c "
        set -e
        rm -rf /app/app/Plugins/DHalo /app/resources/js/plugins/dhalo
        mkdir -p /app/app/Plugins/DHalo /app/resources/js/plugins/dhalo
        cat > /app/app/Plugins/DHalo/manifest.json <<'EOF'
{\"slug\":\"dhalo\",\"name\":\"DHalo\",\"description\":\"Paket uji harness f3\",\"icon\":\"box\",\"width\":640,\"height\":480}
EOF
        echo '# DHalo' > /app/app/Plugins/DHalo/README.md
        cp /app/app/Plugins/DHalo/manifest.json /app/resources/js/plugins/dhalo/manifest.json
        echo 'export function mount(){} export function unmount(){}' > /app/resources/js/plugins/dhalo/index.js
        if [ '$padding_mb' -gt 0 ]; then
            head -c $(( $padding_mb * 1024 * 1024 )) /dev/urandom > /app/resources/js/plugins/dhalo/padding.bin
        fi
        rm -f /tmp/dhalo.zip
        php artisan plugin:pack dhalo --output=/tmp/dhalo.zip >/dev/null
        echo /tmp/dhalo.zip
    " | tail -1
}

# --- SKENARIO: retry ---------------------------------------------------------
scenario_retry() {
    log "SKENARIO RETRY — penjual offline saat approve"

    zip=$(make_dummy_plugin 0)
    [ -n "$zip" ] || die "plugin:pack tak menghasilkan zip"
    ok "paket dummy: $zip"

    resp=$(publish_release "rel-dhalo-1" "$zip" "1.0.0")
    expect "$resp" '"artifact_hash"' "publish release"
    ARTIFACT_HASH=$(echo "$resp" | jget "['artifact_hash']")
    ok "release rel-dhalo-1 artifact=$ARTIFACT_HASH"

    prepare_order

    log "BASELINE sebelum approve"
    before_blobs=$(blob_count)
    echo "    blob pembeli: $before_blobs | delivery: $(delivery_state)"
    [ "$before_blobs" = "0" ] || warn "blob dir pembeli TIDAK kosong sejak awal ($before_blobs) — baseline lemah"

    log "Penjual approve, lalu LANGSUNG dimatikan"
    api "$SELLER" POST "/api/plugins/dmarket-order-approval/orders/$ORDER_ID/approve" \
        "{\"cert_id\":\"$OPS_CERT\",\"passphrase\":\"$OPS_PASS\"}" >/dev/null
    docker --context "$CTX" stop "$SELLER" >/dev/null
    ok "penjual mati $(date -u +%H:%M:%S)"

    log "Tunggu percobaan pertama gagal (harus retryable, job kembali ke antrean)"
    sleep 25
    state1=$(delivery_state)
    jobs1=$(jobs_pending)
    echo "    delivery: $state1"
    echo "    baris jobs: $jobs1 | blob: $(blob_count)"
    echo "$state1" | grep -q '"retryable":true' || warn "percobaan pertama TIDAK ditandai retryable — periksa catatan di atas"
    [ "$jobs1" -ge 1 ] || warn "tak ada job tersisa di antrean — release() mungkin tak terpanggil"

    log "Hidupkan penjual lagi; sesudah ini TIDAK ada perintah apa pun di sisi pembeli"
    docker --context "$CTX" start "$SELLER" >/dev/null
    ok "penjual hidup $(date -u +%H:%M:%S)"

    log "Pantau blob pembeli (maks 8 menit, tanpa menyentuh pembeli)"
    for i in $(seq 1 48); do
        sleep 10
        st=$(delivery_state)
        if echo "$st" | grep -q '"state":"verified"'; then
            ok "byte menyusul TANPA perintah manual (t+$((i*10))s)"
            echo "    delivery: $st"
            echo "    blob dir:"; blob_list | sed 's/^/      /'
            echo "    baris jobs tersisa: $(jobs_pending)"
            return 0
        fi
    done

    die "byte TIDAK menyusul dalam 8 menit. delivery terakhir: $(delivery_state)"
}

# --- SKENARIO: restart -------------------------------------------------------
# REGRESI untuk cacat "gossip feed tak pulih sesudah peer restart" (2026-08-09).
# Registry langganan gossip hidup di memori daemon; sebelum perbaikan, hanya topic
# doc yang direhidrasi dari disk saat boot — feed tidak. Akibatnya penjual yang
# di-restart berhenti mem-broadcast append-nya DAN menolak melayani catch-up, tapi
# mailbox tetap lancar sehingga semuanya terlihat sehat. Yang diuji di sini persis
# akibat praktisnya: **release yang diterbitkan SESUDAH restart harus sampai ke pembeli**.
scenario_restart() {
    log "SKENARIO RESTART — gossip feed harus pulih sendiri sesudah penjual di-restart"

    zip=$(make_dummy_plugin 0)
    [ -n "$zip" ] || die "plugin:pack tak menghasilkan zip"
    resp=$(publish_release "rel-dhalo-1" "$zip" "1.0.0")
    expect "$resp" '"artifact_hash"' "publish release awal"
    ok "release awal terbit"

    log "Pembeli menyusul katalog (membentuk langganan feed di kedua sisi)"
    buyer_catch_up "$seller_ep"
    resp=$(api "$BUYER" GET /api/plugins/dmarket/catalog)
    echo "$resp" | grep -q "$OFFER_ID" || die "offer awal belum sampai ke pembeli: $resp"
    ok "offer awal terverifikasi di pembeli"

    log "Langganan feed SEBELUM restart"
    base_feeds=$(feed_topics "$SELLER")
    echo "    penjual: $base_feeds feed | pembeli: $(feed_topics "$BUYER") feed"
    if [ "$base_feeds" = "-1" ]; then
        warn "daemon tak punya GET /topics (binary lama) — assert langganan dilewati, penilaian murni dari propagasi katalog"
    elif [ "$base_feeds" -lt 1 ]; then
        die "penjual tak punya langganan feed sama sekali sebelum restart — baseline tak sah"
    fi

    log "Restart penjual (stop+start, BUKAN recreate — hot-key terikat /etc/machine-id)"
    docker --context "$CTX" stop "$SELLER" >/dev/null
    docker --context "$CTX" start "$SELLER" >/dev/null
    ok "penjual hidup lagi $(date -u +%H:%M:%S), tunggu boot"
    sleep 25

    # Assert LANGSUNG ke akar cacat: tanpa perbaikan, angka ini 0 selamanya.
    seller_feeds=$(feed_topics "$SELLER")
    echo "    langganan feed penjual sesudah restart: $seller_feeds"
    if [ "$seller_feeds" = "-1" ]; then
        warn "GET /topics tak tersedia — tak bisa memeriksa langganan langsung"
    elif [ "$seller_feeds" -lt 1 ]; then
        die "penjual TIDAK me-resubscribe feed apa pun sesudah restart (cacat 20260809-01 kambuh)"
    else
        ok "langganan feed pulih sendiri dari disk"
    fi

    log "Tunggu keanggotaan swarm tersambung lagi (maks 4 menit)"
    for i in $(seq 1 24); do
        sleep 10
        s=$(online_count "$SELLER"); b=$(online_count "$BUYER")
        if [ "$s" -ge 1 ] && [ "$b" -ge 1 ]; then
            ok "presence pulih di kedua sisi (t+$((i*10))s): penjual=$s pembeli=$b"
            break
        fi
        [ "$i" = 24 ] && warn "presence masih kosong sesudah 4 menit (penjual=$s pembeli=$b) — lanjut, propagasi di bawah yang menentukan"
    done

    # UJI SEBENARNYA: objek katalog yang lahir SESUDAH restart.
    log "Terbitkan offer BARU di penjual (sesudah restart)"
    resp=$(api "$SELLER" POST /api/plugins/dmarket-catalog/offers \
        "{\"offer_id\":\"offer-dhalo-2\",\"product_id\":\"$PRODUCT_ID\",\"kind\":\"lifetime\",
          \"currency\":\"IDR\",\"amount_minor\":250000,\"cert_id\":\"$OPS_CERT\",
          \"passphrase\":\"$OPS_PASS\",\"binding\":{\"binding_sequence\":1}}")
    expect "$resp" '"offer_hash"' "publish offer sesudah restart"
    ok "offer-dhalo-2 terbit di penjual"

    log "Pembeli menyusul — TANPA merchant:follow --resubscribe atau perintah pemulihan apa pun"
    for i in 1 2 3; do
        buyer_catch_up "$seller_ep"
        resp=$(api "$BUYER" GET /api/plugins/dmarket/catalog)
        if echo "$resp" | grep -q 'offer-dhalo-2'; then
            ok "offer pasca-restart SAMPAI ke pembeli (putaran $i)"
            echo "    langganan feed: penjual=$(feed_topics "$SELLER") pembeli=$(feed_topics "$BUYER")"
            echo "    presence: penjual=$(online_count "$SELLER") pembeli=$(online_count "$BUYER")"
            return 0
        fi
        sleep 10
    done

    die "offer yang diterbitkan SESUDAH restart tak pernah sampai ke pembeli — cacat 20260809-01 masih hidup"
}

# --- SKENARIO: besar ---------------------------------------------------------
# Artifact mendekati batas MAX_BLOB 64 MB lewat jalur publish langsung (multipart
# HTTP menabrak `upload_max_filesize` PHP jauh sebelum itu).
# CATATAN JUJUR: kedua peer duduk di bridge Docker yang sama, jadi ini membuktikan
# UKURAN-nya tak terhalang — bukan perilaku `PULL_READ_TIMEOUT` di jaringan lambat.
scenario_besar() {
    log "SKENARIO BESAR — artifact ~60 MB"

    zip=$(make_dummy_plugin 60)
    [ -n "$zip" ] || die "plugin:pack tak menghasilkan zip"
    ok "paket dummy besar: $zip ($(dx "$SELLER" stat -c%s "$zip") byte)"

    resp=$(publish_release "rel-dhalo-besar" "$zip" "2.0.0")
    expect "$resp" '"artifact_hash"' "publish release besar"
    ok "release besar terbit"

    prepare_order

    log "Penjual approve (tetap hidup); pantau byte sampai ke pembeli (maks 8 menit)"
    api "$SELLER" POST "/api/plugins/dmarket-order-approval/orders/$ORDER_ID/approve" \
        "{\"cert_id\":\"$OPS_CERT\",\"passphrase\":\"$OPS_PASS\"}" >/dev/null
    for i in $(seq 1 48); do
        sleep 10
        st=$(delivery_state)
        if echo "$st" | grep -q '"state":"verified"'; then
            ok "artifact besar sampai & terverifikasi (t+$((i*10))s)"
            echo "    delivery: $st"
            echo "    blob dir:"; blob_list | sed 's/^/      /'
            return 0
        fi
    done

    die "artifact besar TIDAK sampai dalam 8 menit. delivery terakhir: $(delivery_state)"
}

# --- SKENARIO: beban ---------------------------------------------------------
# Meniru kondisi 2026-08-09 yang melahirkan laporan "broadcast gossip live tak menyeberang":
# catch-up storm + publikasi berulang + transfer artifact, SEMUANYA bersamaan. Triage
# 2026-08-15 memvonis tak-reproduksi di lima konfigurasi, tapi mencatat eksplisit bahwa
# beban penuh itu belum bisa ditiru (20260815-01 → sisa_kecurigaan). Ini yang menirunya.
#
# Bebannya WAJIB tumpang tindih (& + wait). Kalau dijalankan berurutan, kondisi yang dicari
# tak pernah terbentuk dan "lulus" tak berarti apa-apa.
scenario_beban() {
    log "SKENARIO BEBAN — gossip live diukur di tengah alur DMarket penuh"
    probe_setup
    [ -n "$PROBE_TOPIC" ] || die "topik probe gagal dibuat"

    log "P0 — baseline sebelum beban"
    probe_live "$SELLER" "$BUYER" 64 "P0-s2b" \
        || die "P0 MERAH: gossip live sudah mati sebelum beban apa pun — jangan lanjut, ukurannya tak akan berarti"
    probe_live "$BUYER" "$SELLER" 64 "P0-b2s" || warn "P0 arah balik merah"
    # SENGAJA tak ada probe besar di sini. Ambang ukuran sudah diukur di
    # `dchat-transport-e2e.sh --only=gemuk`; mengulanginya di sini cuma akan mematikan
    # kanal ukur sendiri dan membuat P1..P4 tak bisa dibaca.

    zip=$(make_dummy_plugin 0)
    [ -n "$zip" ] || die "plugin:pack tak menghasilkan zip"

    log "Nyalakan beban: 20 offer + 3 release + catch-up storm, tumpang tindih"
    (
        for i in $(seq 1 20); do
            api "$SELLER" POST /api/plugins/dmarket-catalog/offers \
                "{\"offer_id\":\"offer-beban-$i\",\"product_id\":\"$PRODUCT_ID\",\"kind\":\"lifetime\",
                  \"currency\":\"IDR\",\"amount_minor\":$((100000 + i)),\"cert_id\":\"$OPS_CERT\",
                  \"passphrase\":\"$OPS_PASS\",\"binding\":{\"binding_sequence\":1}}" >/dev/null 2>&1 || true
        done
    ) & PID_OFFER=$!
    (
        for v in 3 4 5; do
            publish_release "rel-beban-$v" "$zip" "1.$v.0" >/dev/null 2>&1 || true
        done
    ) & PID_REL=$!
    ( for _ in 1 2 3; do buyer_catch_up "$seller_ep"; done ) & PID_CU=$!

    sleep 15
    log "P1 — di tengah publikasi offer"
    probe_live "$SELLER" "$BUYER" 64 "P1-s2b" || warn "P1 MERAH"
    probe_live "$BUYER" "$SELLER" 64 "P1-b2s" || warn "P1 arah balik MERAH"

    log "P2 — puncak catch-up storm"
    probe_live "$SELLER" "$BUYER" 64 "P2-s2b" || warn "P2 MERAH"
    echo "    langganan feed: penjual=$(feed_topics "$SELLER") pembeli=$(feed_topics "$BUYER")"
    echo "    presence: penjual=$(online_count "$SELLER") pembeli=$(online_count "$BUYER")"

    # Artifact besar berjalan BERSAMAAN dengan sisa beban yang belum selesai.
    zipbig=$(make_dummy_plugin 5)
    ( publish_release "rel-beban-besar" "$zipbig" "1.9.0" >/dev/null 2>&1 || true ) & PID_BIG=$!
    sleep 8
    log "P3 — saat artifact 5 MB berjalan"
    probe_live "$SELLER" "$BUYER" 64 "P3-s2b" || warn "P3 MERAH"

    wait $PID_OFFER $PID_REL $PID_CU $PID_BIG 2>/dev/null || true
    ok "beban selesai"

    log "P4 — 60 detik sesudah semuanya reda"
    sleep 60
    probe_live "$SELLER" "$BUYER" 64 "P4-s2b" || warn "P4 MERAH"
    probe_live "$BUYER" "$SELLER" 64 "P4-b2s" || warn "P4 arah balik MERAH"
    echo "    ukuran pesan gossip rata-rata yang BENAR-BENAR sampai di pembeli:"
    gsnap_f3 "$BUYER" | python3 -c "
import sys
f = sys.stdin.read().split()
try:
    sent, recv, rsize = int(f[0]), int(f[1]), int(f[2])
    print('      recv=%d msg, %d byte → rata-rata %.0f byte/pesan (sent=%d)'
          % (recv, rsize, (rsize / recv) if recv else 0, sent))
except Exception: print('      tak terbaca')"

    # ASERSI TINGKAT-DMARKET: paling dekat dengan laporan asli 2026-08-09. Memakai cert yang
    # sudah TERBUKTI sampai di fase awal — cert baru bikin kegagalan ambigu (catalog_settling).
    log "Offer final sesudah hening — TANPA satu pun perintah catch-up"
    resp=$(api "$SELLER" POST /api/plugins/dmarket-catalog/offers \
        "{\"offer_id\":\"offer-beban-final\",\"product_id\":\"$PRODUCT_ID\",\"kind\":\"lifetime\",
          \"currency\":\"IDR\",\"amount_minor\":999000,\"cert_id\":\"$OPS_CERT\",
          \"passphrase\":\"$OPS_PASS\",\"binding\":{\"binding_sequence\":1}}")
    expect "$resp" '"offer_hash"' "publish offer final"
    for i in $(seq 1 9); do
        sleep 10
        if api "$BUYER" GET /api/plugins/dmarket/catalog | grep -q 'offer-beban-final'; then
            ok "offer final sampai ke pembeli TANPA catch-up (t+$((i * 10))s)"
            return 0
        fi
    done
    die "offer final tak pernah sampai dalam 90 detik tanpa catch-up — propagasi live TIDAK bekerja sesudah beban"
}

case "$SCENARIO" in
    retry) scenario_retry ;;
    restart) scenario_restart ;;
    besar) scenario_besar ;;
    beban) scenario_beban ;;
    semua) scenario_retry; scenario_besar ;;
    *) die "skenario tak dikenal: $SCENARIO (retry|restart|besar|beban|semua)" ;;
esac
