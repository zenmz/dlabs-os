#!/usr/bin/env bash
# Cross-host DMarket E2E harness: seller and buyer peers on a VPS, from root ceremony to artifact bytes at the buyer.
#
# Hot keys are bound to /etc/machine-id, so a recreated container invalidates every key and each run
# redoes the ceremony. `down -v` is required before testing changed code: named volumes keep the old
# p2pd and mask the new binary (`--fresh` does it). Passphrases below are throwaway test values.
#
# Usage:
#   plugins/DMarket/harness/f3-e2e.sh --fresh --scenario=retry
#   plugins/DMarket/harness/f3-e2e.sh --fresh --scenario=restart
#   plugins/DMarket/harness/f3-e2e.sh --scenario=besar
#   plugins/DMarket/harness/f3-e2e.sh --scenario=beban    # live gossip measured mid-flow
#   plugins/DMarket/harness/f3-e2e.sh --teardown

set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../../.." && pwd)"
cd "$ROOT_DIR"

CTX="${P2PTEST_CTX:-kemenpora-dev}"
PROJECT="dmarketf3"
COMPOSE_FILE="plugins/DMarket/harness/docker-compose.f3.yml"
SELLER="${PROJECT}-seller-1"
BUYER="${PROJECT}-buyer-1"

# Throwaway test values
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
        *) echo "unknown argument: $arg" >&2; exit 2 ;;
    esac
done

# Check a positive marker; success responses also contain `message`, so negative checks misreport.
expect() {
    local resp="$1" marker="$2" what="$3"
    echo "$resp" | grep -q "$marker" || die "$what failed: $resp"
}

log()  { printf '\n\033[1;36m[f3]\033[0m %s\n' "$1"; }
ok()   { printf '\033[1;32m  ✓\033[0m %s\n' "$1"; }
warn() { printf '\033[1;33m  !\033[0m %s\n' "$1"; }
die()  { printf '\033[1;31m  ✗\033[0m %s\n' "$1" >&2; exit 1; }

dc() { docker --context "$CTX" compose -p "$PROJECT" -f "$COMPOSE_FILE" "$@"; }
dx() { docker --context "$CTX" exec -i "$@"; }

# curl runs inside the container; the license gate requires X-Requested-With.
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

# Read a JSON value without requiring jq on the host.
jget() { python3 -c "import json,sys;d=json.load(sys.stdin);print(eval('d'+sys.argv[1]))" "$1"; }

artisan() { dx "$1" php artisan "${@:2}"; }

# The runtime image has no sqlite3; go through Laravel.
setting_get() { dx "$1" php artisan tinker --execute="echo json_encode(\\App\\Models\\Setting::where('key','$2')->value('value'));" | tail -1; }
setting_put() { dx "$1" php artisan tinker --execute="\\App\\Models\\Setting::updateOrCreate(['key'=>'$2'],['value'=>json_decode(base64_decode('$3'),true)]); echo 'ok';" | tail -1; }

if [ "$TEARDOWN" = 1 ]; then
    log "Tear down harness $PROJECT (volumes removed too)"
    dc down -v
    ok "Harness torn down. servertest-* peers untouched."
    exit 0
fi

if [ "$FRESH" = 1 ]; then
    log "down -v (old volumes mask the daemon binary — rebuilding the image is not enough)"
    dc down -v || true
fi

log "up -d"
PUBLIC_HOST="${PUBLIC_HOST:-72.62.122.22}" dc up -d
sleep 8

for c in "$SELLER" "$BUYER"; do
    dx "$c" sh -c 'command -v curl >/dev/null' || die "curl missing in $c — this script depends on it"
done
ok "both containers up, curl available"

log "Root bootstrap 2-of-2 on seller"
resp=$(api "$SELLER" POST /api/plugins/dmarket-governance/root/bootstrap \
    "{\"threshold\":2,\"holders\":[{\"key_id\":\"h1\",\"passphrase\":\"$ROOT_PASS_1\"},{\"key_id\":\"h2\",\"passphrase\":\"$ROOT_PASS_2\"}]}")
expect "$resp" '"pubkey"' "root bootstrap"
ok "root policy installed on seller"

# Two phases: request writes the passphrase envelope to the vault and queues the signing request; issue collects Root Council signatures.
log "Request signing for operational signer ($OPS_CERT)"
resp=$(api "$SELLER" POST /api/plugins/dmarket-ops/requests \
    "{\"cert_type\":\"operational-signer\",\"cert_id\":\"$OPS_CERT\",\"not_before\":0,\"not_after\":9999999999,
      \"product_scope\":[\"*\"],\"capabilities\":[\"license.issue\",\"license.renew\",\"catalog.publish\"],
      \"quota\":null,\"passphrase\":\"$OPS_PASS\"}")
ops_req=$(echo "$resp" | jget "['request_id']") || die "ops signing request failed: $resp"
ops_pubkey=$(echo "$resp" | jget "['holder_pubkey']") || die "ops pubkey unreadable: $resp"
ok "ops request $ops_req ready (pubkey $ops_pubkey)"

log "Issue OperationalSignerCert ($OPS_CERT) — Root Council signs"
resp=$(api "$SELLER" POST "/api/plugins/dmarket-ops/requests/$ops_req/issue" \
    "{\"root_signers\":[{\"holder\":\"h1\",\"passphrase\":\"$ROOT_PASS_1\"},{\"holder\":\"h2\",\"passphrase\":\"$ROOT_PASS_2\"}]}")
expect "$resp" '"event_hash"' "cert operational"
ok "$OPS_CERT issued"

log "Request ReleaseSignerCert ($REL_CERT) — key prepared too"
resp=$(api "$SELLER" POST /api/plugins/dmarket-release-publishing/certs \
    "{\"cert_id\":\"$REL_CERT\",\"not_before\":0,\"not_after\":9999999999,
      \"product_scope\":[\"*\"],\"passphrase\":\"$REL_PASS\"}")
rel_req=$(echo "$resp" | jget "['request_id']") || die "release cert request failed: $resp"

log "Issue ReleaseSignerCert ($REL_CERT)"
resp=$(api "$SELLER" POST "/api/plugins/dmarket-ops/requests/$rel_req/issue" \
    "{\"root_signers\":[{\"holder\":\"h1\",\"passphrase\":\"$ROOT_PASS_1\"},{\"holder\":\"h2\",\"passphrase\":\"$ROOT_PASS_2\"}]}")
expect "$resp" '"event_hash"' "cert release"
ok "$REL_CERT issued"

# A fresh install needs the genesis RootPolicy to verify any cert; production bakes it in, here it is copied A->B.
log "Copy seller genesis RootPolicy -> buyer"
policy=$(setting_get "$SELLER" licensing_root_policy)
echo "$policy" | grep -q 'root_keys' || die "seller root policy empty/unreadable: $policy"
# base64 avoids layered escaping through shell -> tinker -> PHP.
policy_b64=$(printf '%s' "$policy" | base64 | tr -d '\n')
setting_put "$BUYER" licensing_root_policy "$policy_b64" >/dev/null
echo "$(setting_get "$BUYER" licensing_root_policy)" | grep -q 'root_keys' || die "genesis did not land on buyer"
ok "genesis copied"

log "Exchange contacts both ways"
seller_ep=$(dx "$SELLER" curl -sS http://localhost:3040/identity | jget "['endpoint_id']")
buyer_ep=$(dx "$BUYER" curl -sS http://localhost:3040/identity | jget "['endpoint_id']")
[ -n "$seller_ep" ] && [ -n "$buyer_ep" ] || die "endpoint_id unreadable from daemon"
api "$BUYER"  POST /api/p2p/contacts "{\"endpoint_id\":\"$seller_ep\",\"trusted\":true}" >/dev/null
api "$SELLER" POST /api/p2p/contacts "{\"endpoint_id\":\"$buyer_ep\",\"trusted\":true}"  >/dev/null
ok "seller=$seller_ep buyer=$buyer_ep"

echo "$seller_ep" > /tmp/f3-seller-ep
echo "$buyer_ep"  > /tmp/f3-buyer-ep

log "Issue ProductDefinition + VendorOffer"
resp=$(api "$SELLER" POST /api/plugins/dmarket-catalog/products \
    "{\"product_id\":\"$PRODUCT_ID\",\"display_name\":\"DHalo\",\"description\":\"Paket uji harness f3\",
      \"available_kinds\":[\"lifetime\"],\"terms_version\":\"v1\",\"terms_hash\":\"$(printf 'terms-uji' | shasum -a 256 | cut -d' ' -f1)\",
      \"status\":\"active\",\"cert_id\":\"$OPS_CERT\",\"passphrase\":\"$OPS_PASS\"}")
expect "$resp" '"product_id"' "publish product"
ok "product $PRODUCT_ID issued"

# `binding` only needs sequence; the controller resolves endpoint_id and encryption_pubkey from this device. It must not be empty (`required|array`).
resp=$(api "$SELLER" POST /api/plugins/dmarket-catalog/offers \
    "{\"offer_id\":\"$OFFER_ID\",\"product_id\":\"$PRODUCT_ID\",\"kind\":\"lifetime\",
      \"currency\":\"IDR\",\"amount_minor\":100000,\"cert_id\":\"$OPS_CERT\",
      \"passphrase\":\"$OPS_PASS\",\"binding\":{\"binding_sequence\":1}}")
expect "$resp" '"offer_hash"' "publish offer"
ok "offer $OFFER_ID issued"

# Large artifacts go through the service directly: PHP upload_max_filesize/post_max_size reject tens of MB over HTTP multipart.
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

buyer_catch_up() {
    # Two feeds: certs live in the governance feed, products/offers in the catalog feed; without license:catch-up
    # catalog objects stay quarantined (catalog_settling). Each runs twice: inventory pull, then quarantine reprocess.
    for _ in 1 2; do
        artisan "$BUYER" license:catch-up --peer="$1" >/dev/null 2>&1 || true
        sleep 2
    done
    for _ in 1 2; do
        artisan "$BUYER" catalog:catch-up --peer="$1" >/dev/null 2>&1 || true
        sleep 2
    done
}

# Stops right before approve, which triggers the byte pull; each scenario treats that moment differently.
prepare_order() {
    log "Buyer catches up on catalog"
    buyer_catch_up "$seller_ep"
    resp=$(api "$BUYER" GET /api/plugins/dmarket/catalog)
    echo "$resp" | grep -q "$OFFER_ID" || die "offer has not reached buyer: $resp"
    ok "offer verified at buyer"

    log "Create buyer key + submit order"
    artisan "$BUYER" key:issue buyer <<< "$BUYER_PASS
$BUYER_PASS" >/dev/null 2>&1 || true
    resp=$(api "$BUYER" POST /api/plugins/dmarket/orders \
        "{\"offer_id\":\"$OFFER_ID\",\"passphrase\":\"$BUYER_PASS\"}")
    ORDER_ID=$(echo "$resp" | jget "['order_id']") || die "order submit failed: $resp"
    ok "order $ORDER_ID submitted"

    sleep 5
    log "Seller accepts + buyer reports payment"
    api "$SELLER" POST "/api/plugins/dmarket-order-approval/orders/$ORDER_ID/accept" \
        "{\"amount_minor\":100000,\"currency\":\"IDR\",\"payment_instructions\":\"transfer uji\",
          \"cert_id\":\"$OPS_CERT\",\"passphrase\":\"$OPS_PASS\"}" >/dev/null
    sleep 4
    api "$BUYER" POST "/api/plugins/dmarket/orders/$ORDER_ID/report-payment" \
        "{\"transfer_reference\":\"UJI-1\",\"amount_claimed\":100000,\"passphrase\":\"$BUYER_PASS\"}" >/dev/null
    sleep 4
    ok "order ready to approve"
}

# Byte delivery state per the buyer's order record; the only pass/fail source.
delivery_state() {
    dx "$BUYER" php artisan tinker --execute="
        \$r = \\App\\Commerce\\Order\\Models\\OrderRecord::where('order_id','$ORDER_ID')->where('role','buyer')->first();
        echo json_encode(\$r?->fulfillment_json['package'] ?? null);
    " | tail -1
}

# Gossip state per the daemon: /topics is the only view into the in-memory subscription registry.
# -1 = unreadable (old p2pd binary or daemon not ready); non-fatal so red runs against old binaries still reach the real assert.
daemon() { dx "$1" curl -sS "http://localhost:3040$2" 2>/dev/null || true; }
feed_topics() { daemon "$1" /topics | python3 -c "import json,sys
try: print(sum(1 for t in json.load(sys.stdin)['topics'] if t['mode']=='append_feed'))
except Exception: print(-1)"; }
online_count() { daemon "$1" /presence/online | python3 -c "import json,sys
try: print(len(json.load(sys.stdin)['peers']))
except Exception: print(-1)"; }

# Live-gossip instrument: only the RECV column at the receiver is valid; msgs_data_sent increments before bytes hit the wire (even for TooLarge frames).
gsnap_f3() { daemon "$1" /gossip/stats | python3 -c "import json,sys
try:
    d = json.load(sys.stdin)
    print(' '.join(str(d[k]) for k in
        ('msgs_data_sent','msgs_data_recv','msgs_data_recv_size','neighbor_up','neighbor_down')))
except Exception: print('-1 -1 -1 -1 -1')"; }
recv_f3() { gsnap_f3 "$1" | cut -d' ' -f2; }

# Probe topic kept separate from any DMarket topic.
# Ephemeral mode, not MergeDoc: docs/put accumulates state, so one large probe would bloat the probe topic snapshot and make later small probes read red.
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

# One live probe; prints "label size recv_delta t=Ns".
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

# Smallest real plugin, packed with the production command so manifest_hash verification passes.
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

scenario_retry() {
    log "SCENARIO RETRY — seller offline at approve"

    zip=$(make_dummy_plugin 0)
    [ -n "$zip" ] || die "plugin:pack produced no zip"
    ok "dummy package: $zip"

    resp=$(publish_release "rel-dhalo-1" "$zip" "1.0.0")
    expect "$resp" '"artifact_hash"' "publish release"
    ARTIFACT_HASH=$(echo "$resp" | jget "['artifact_hash']")
    ok "release rel-dhalo-1 artifact=$ARTIFACT_HASH"

    prepare_order

    log "BASELINE before approve"
    before_blobs=$(blob_count)
    echo "    buyer blobs: $before_blobs | delivery: $(delivery_state)"
    [ "$before_blobs" = "0" ] || warn "buyer blob dir NOT empty at start ($before_blobs) — weak baseline"

    log "Seller approves, then is stopped IMMEDIATELY"
    api "$SELLER" POST "/api/plugins/dmarket-order-approval/orders/$ORDER_ID/approve" \
        "{\"cert_id\":\"$OPS_CERT\",\"passphrase\":\"$OPS_PASS\"}" >/dev/null
    docker --context "$CTX" stop "$SELLER" >/dev/null
    ok "seller down $(date -u +%H:%M:%S)"

    log "Wait for first attempt to fail (must be retryable, job back on the queue)"
    sleep 25
    state1=$(delivery_state)
    jobs1=$(jobs_pending)
    echo "    delivery: $state1"
    echo "    jobs rows: $jobs1 | blob: $(blob_count)"
    echo "$state1" | grep -q '"retryable":true' || warn "first attempt NOT marked retryable — check notes above"
    [ "$jobs1" -ge 1 ] || warn "no job left on the queue — release() may not have been called"

    log "Start seller again; after this NO command runs on the buyer side"
    docker --context "$CTX" start "$SELLER" >/dev/null
    ok "seller up $(date -u +%H:%M:%S)"

    log "Watch buyer blobs (max 8 min, buyer untouched)"
    for i in $(seq 1 48); do
        sleep 10
        st=$(delivery_state)
        if echo "$st" | grep -q '"state":"verified"'; then
            ok "bytes caught up WITHOUT manual command (t+$((i*10))s)"
            echo "    delivery: $st"
            echo "    blob dir:"; blob_list | sed 's/^/      /'
            echo "    jobs rows left: $(jobs_pending)"
            return 0
        fi
    done

    die "bytes did NOT catch up within 8 minutes. last delivery: $(delivery_state)"
}

# Regression: gossip feed subscriptions were not rehydrated after a peer restart; the check is that a release published AFTER restart reaches the buyer.
scenario_restart() {
    log "SCENARIO RESTART — gossip feed must recover by itself after the seller restarts"

    zip=$(make_dummy_plugin 0)
    [ -n "$zip" ] || die "plugin:pack produced no zip"
    resp=$(publish_release "rel-dhalo-1" "$zip" "1.0.0")
    expect "$resp" '"artifact_hash"' "publish initial release"
    ok "initial release issued"

    log "Buyer catches up on catalog (forms feed subscriptions on both sides)"
    buyer_catch_up "$seller_ep"
    resp=$(api "$BUYER" GET /api/plugins/dmarket/catalog)
    echo "$resp" | grep -q "$OFFER_ID" || die "initial offer has not reached buyer: $resp"
    ok "initial offer verified at buyer"

    log "Feed subscriptions BEFORE restart"
    base_feeds=$(feed_topics "$SELLER")
    echo "    seller: $base_feeds feeds | buyer: $(feed_topics "$BUYER") feed"
    if [ "$base_feeds" = "-1" ]; then
        warn "daemon has no GET /topics (old binary) — subscription assert skipped, judged purely on catalog propagation"
    elif [ "$base_feeds" -lt 1 ]; then
        die "seller has no feed subscription before restart — invalid baseline"
    fi

    log "Restart seller (stop+start, NOT recreate — hot key bound to /etc/machine-id)"
    docker --context "$CTX" stop "$SELLER" >/dev/null
    docker --context "$CTX" start "$SELLER" >/dev/null
    ok "seller up again $(date -u +%H:%M:%S), waiting for boot"
    sleep 25

    # Assert the root cause directly: without the fix this is 0 forever.
    seller_feeds=$(feed_topics "$SELLER")
    echo "    seller feed subscriptions after restart: $seller_feeds"
    if [ "$seller_feeds" = "-1" ]; then
        warn "GET /topics unavailable — cannot check subscriptions directly"
    elif [ "$seller_feeds" -lt 1 ]; then
        die "seller did NOT resubscribe any feed after restart (defect 20260809-01 is back)"
    else
        ok "feed subscriptions recovered from disk"
    fi

    log "Wait for swarm membership to reconnect (max 4 min)"
    for i in $(seq 1 24); do
        sleep 10
        s=$(online_count "$SELLER"); b=$(online_count "$BUYER")
        if [ "$s" -ge 1 ] && [ "$b" -ge 1 ]; then
            ok "presence recovered on both sides (t+$((i*10))s): seller=$s buyer=$b"
            break
        fi
        [ "$i" = 24 ] && warn "presence still empty after 4 minutes (seller=$s buyer=$b) — continuing, propagation below decides"
    done

    # The real test: a catalog object born after the restart.
    log "Issue a NEW offer on the seller (after restart)"
    resp=$(api "$SELLER" POST /api/plugins/dmarket-catalog/offers \
        "{\"offer_id\":\"offer-dhalo-2\",\"product_id\":\"$PRODUCT_ID\",\"kind\":\"lifetime\",
          \"currency\":\"IDR\",\"amount_minor\":250000,\"cert_id\":\"$OPS_CERT\",
          \"passphrase\":\"$OPS_PASS\",\"binding\":{\"binding_sequence\":1}}")
    expect "$resp" '"offer_hash"' "publish offer after restart"
    ok "offer-dhalo-2 issued on seller"

    log "Buyer catches up — WITHOUT merchant:follow --resubscribe or any recovery command"
    for i in 1 2 3; do
        buyer_catch_up "$seller_ep"
        resp=$(api "$BUYER" GET /api/plugins/dmarket/catalog)
        if echo "$resp" | grep -q 'offer-dhalo-2'; then
            ok "post-restart offer REACHED buyer (round $i)"
            echo "    feed subscriptions: seller=$(feed_topics "$SELLER") buyer=$(feed_topics "$BUYER")"
            echo "    presence: seller=$(online_count "$SELLER") buyer=$(online_count "$BUYER")"
            return 0
        fi
        sleep 10
    done

    die "offer issued AFTER restart never reached buyer — defect 20260809-01 still alive"
}

# Near-MAX_BLOB (64 MB) artifact via direct publish; both peers share a Docker bridge, so this proves size is not blocked, not PULL_READ_TIMEOUT on a slow network.
scenario_besar() {
    log "SCENARIO BESAR — artifact ~60 MB"

    zip=$(make_dummy_plugin 60)
    [ -n "$zip" ] || die "plugin:pack produced no zip"
    ok "large dummy package: $zip ($(dx "$SELLER" stat -c%s "$zip") bytes)"

    resp=$(publish_release "rel-dhalo-besar" "$zip" "2.0.0")
    expect "$resp" '"artifact_hash"' "publish large release"
    ok "large release issued"

    prepare_order

    log "Seller approves (stays up); watch bytes reach buyer (max 8 min)"
    api "$SELLER" POST "/api/plugins/dmarket-order-approval/orders/$ORDER_ID/approve" \
        "{\"cert_id\":\"$OPS_CERT\",\"passphrase\":\"$OPS_PASS\"}" >/dev/null
    for i in $(seq 1 48); do
        sleep 10
        st=$(delivery_state)
        if echo "$st" | grep -q '"state":"verified"'; then
            ok "large artifact arrived & verified (t+$((i*10))s)"
            echo "    delivery: $st"
            echo "    blob dir:"; blob_list | sed 's/^/      /'
            return 0
        fi
    done

    die "large artifact did NOT arrive within 8 minutes. last delivery: $(delivery_state)"
}

# Catch-up storm + repeated publishes + artifact transfer, all overlapping; sequential runs never form the condition.
scenario_beban() {
    log "SCENARIO BEBAN — live gossip measured mid full DMarket flow"
    probe_setup
    [ -n "$PROBE_TOPIC" ] || die "probe topic creation failed"

    log "P0 — baseline before load"
    probe_live "$SELLER" "$BUYER" 64 "P0-s2b" \
        || die "P0 RED: live gossip already dead before any load — stop, measurements would be meaningless"
    probe_live "$BUYER" "$SELLER" 64 "P0-b2s" || warn "P0 reverse direction red"
    # No large probe here: the size threshold is measured in dchat-transport-e2e.sh --only=gemuk.

    zip=$(make_dummy_plugin 0)
    [ -n "$zip" ] || die "plugin:pack produced no zip"

    log "Start load: 20 offers + 3 releases + catch-up storm, overlapping"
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
    log "P1 — mid offer publishing"
    probe_live "$SELLER" "$BUYER" 64 "P1-s2b" || warn "P1 MERAH"
    probe_live "$BUYER" "$SELLER" 64 "P1-b2s" || warn "P1 reverse direction RED"

    log "P2 — catch-up storm peak"
    probe_live "$SELLER" "$BUYER" 64 "P2-s2b" || warn "P2 MERAH"
    echo "    feed subscriptions: seller=$(feed_topics "$SELLER") buyer=$(feed_topics "$BUYER")"
    echo "    presence: seller=$(online_count "$SELLER") buyer=$(online_count "$BUYER")"

    # Large artifact runs concurrently with the remaining load.
    zipbig=$(make_dummy_plugin 5)
    ( publish_release "rel-beban-besar" "$zipbig" "1.9.0" >/dev/null 2>&1 || true ) & PID_BIG=$!
    sleep 8
    log "P3 — while 5 MB artifact is in flight"
    probe_live "$SELLER" "$BUYER" 64 "P3-s2b" || warn "P3 MERAH"

    wait $PID_OFFER $PID_REL $PID_CU $PID_BIG 2>/dev/null || true
    ok "load finished"

    log "P4 — 60 seconds after everything settles"
    sleep 60
    probe_live "$SELLER" "$BUYER" 64 "P4-s2b" || warn "P4 MERAH"
    probe_live "$BUYER" "$SELLER" 64 "P4-b2s" || warn "P4 reverse direction RED"
    echo "    average gossip message size that ACTUALLY reached the buyer:"
    gsnap_f3 "$BUYER" | python3 -c "
import sys
f = sys.stdin.read().split()
try:
    sent, recv, rsize = int(f[0]), int(f[1]), int(f[2])
    print('      recv=%d msg, %d byte → rata-rata %.0f byte/pesan (sent=%d)'
          % (recv, rsize, (rsize / recv) if recv else 0, sent))
except Exception: print('      unreadable')"

    # DMarket-level assertion using a cert already proven to arrive; a new cert would make failures ambiguous (catalog_settling).
    log "Final offer after quiet — WITHOUT any catch-up command"
    resp=$(api "$SELLER" POST /api/plugins/dmarket-catalog/offers \
        "{\"offer_id\":\"offer-beban-final\",\"product_id\":\"$PRODUCT_ID\",\"kind\":\"lifetime\",
          \"currency\":\"IDR\",\"amount_minor\":999000,\"cert_id\":\"$OPS_CERT\",
          \"passphrase\":\"$OPS_PASS\",\"binding\":{\"binding_sequence\":1}}")
    expect "$resp" '"offer_hash"' "publish final offer"
    for i in $(seq 1 9); do
        sleep 10
        if api "$BUYER" GET /api/plugins/dmarket/catalog | grep -q 'offer-beban-final'; then
            ok "final offer reached buyer WITHOUT catch-up (t+$((i * 10))s)"
            return 0
        fi
    done
    die "final offer never arrived within 90 seconds without catch-up — live propagation does NOT work after load"
}

case "$SCENARIO" in
    retry) scenario_retry ;;
    restart) scenario_restart ;;
    besar) scenario_besar ;;
    beban) scenario_beban ;;
    semua) scenario_retry; scenario_besar ;;
    *) die "unknown scenario: $SCENARIO (retry|restart|besar|beban|semua)" ;;
esac
