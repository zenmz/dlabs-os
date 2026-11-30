#!/usr/bin/env bash
# DMarket multi-node E2E on Rust nodes: signer on a Linux Docker host, buyer + publisher on the local host.
# Covers Root ceremony (CLI) -> authority chain replicated by certs-export/import -> signed catalog ->
# discovery/connect -> orders (accept, payment report, approve) -> license -> package fetch/install ->
# publisher submission reviewed by DMarket Ops -> free offer, offer version, withdrawal.
#
# Usage (from the repo root):
#   plugins/DMarket/harness/e2e.sh build            # build dlabsos-server:e2e on both hosts, ship it to the VPS
#   plugins/DMarket/harness/e2e.sh up --fresh       # signer + ceremony + local buyer/publisher
#   plugins/DMarket/harness/e2e.sh run              # steps 0-7 against running nodes
#   plugins/DMarket/harness/e2e.sh step <name>      # one step: mdns publish discovery orders packages submission versions
#   plugins/DMarket/harness/e2e.sh sync             # dev loop: push this tree's packages into running nodes
#   plugins/DMarket/harness/e2e.sh teardown         # down -v on both hosts
#
# Passphrases below are throwaway test values for throwaway containers. Hot keys are bound to the
# container machine-id kept on its volume, so `teardown` (down -v) also discards every key.

set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../../.." && pwd)"
cd "$ROOT_DIR"

VPS_CTX="${E2E_VPS_CTX:-docker-pool}"
LOCAL_CTX="${E2E_LOCAL_CTX:-desktop-linux}"
BUILD_CTX="${E2E_BUILD_CTX:-homelab-pub}"
BUILD_SSH="${E2E_BUILD_SSH:--p 2227 root@vpn.dlabs.id}"
VPS_LAN_HOST="${E2E_VPS_LAN_HOST:-root@192.168.112.104}"
PROJECT="dmarkete2e"
VPS_COMPOSE="plugins/DMarket/harness/docker-compose.e2e-vps.yml"
LOCAL_COMPOSE="plugins/DMarket/harness/docker-compose.e2e-local.yml"
SIGNER="${PROJECT}-signer-1"
BUYER="${PROJECT}-buyer-1"
PUBLISHER="${PROJECT}-publisher-1"
STATE="${E2E_STATE:-/tmp/dm-e2e-state}"
PACKS="$STATE/packs"
SIGNER_WORKSPACE=/app

ROOT_PASS="uji-root-holder-e2e"
OPS_PASS="uji-operational-signer-e2e"
REL_PASS="uji-release-signer-e2e-2026"
BUYER_PASS="uji-buyer-key-e2e-2026"
OPS_CERT="ops-e2e"
REL_CERT="rel-e2e"

mkdir -p "$STATE" "$PACKS"

log()  { printf '\n\033[1;36m[e2e]\033[0m %s\n' "$1"; }
ok()   { printf '\033[1;32m  ✓\033[0m %s\n' "$1"; }
warn() { printf '\033[1;33m  !\033[0m %s\n' "$1"; }
die()  { printf '\033[1;31m  ✗\033[0m %s\n' "$1" >&2; exit 1; }

ctx_of() { case "$1" in "$SIGNER") echo "$VPS_CTX" ;; *) echo "$LOCAL_CTX" ;; esac; }
dx() { local c="$1"; shift; docker --context "$(ctx_of "$c")" exec -i "$c" "$@"; }
dcp() { docker --context "$(ctx_of "$2")" cp "$1" "$2:$3"; }
dcp_out() { docker --context "$(ctx_of "$2")" cp "$2:$1" "$3"; }
vps() { docker --context "$VPS_CTX" compose -p "$PROJECT" -f "$VPS_COMPOSE" "$@"; }
lan() { docker --context "$LOCAL_CTX" compose -p "$PROJECT" -f "$LOCAL_COMPOSE" "$@"; }

# curl runs inside the node; X-Requested-With is the non-browser marker VerifyBrowserOrigin accepts.
api() {
    local c="$1" method="$2" path="$3" body="${4:-}"
    if [ -n "$body" ]; then
        dx "$c" curl -sS -X "$method" "http://localhost:5758${path}" -H 'Content-Type: application/json' \
            -H 'Accept: application/json' -H 'X-Requested-With: XMLHttpRequest' -d "$body"
    else
        dx "$c" curl -sS -X "$method" "http://localhost:5758${path}" -H 'Accept: application/json' \
            -H 'X-Requested-With: XMLHttpRequest'
    fi
}
form() { local c="$1" path="$2"; shift 2; dx "$c" curl -sS -X POST "http://localhost:5758${path}" -H 'Accept: application/json' -H 'X-Requested-With: XMLHttpRequest' "$@"; }

jq_py() { python3 -c "import json,sys
d=json.load(sys.stdin)
r=eval(sys.argv[1])
print(r if isinstance(r,str) else json.dumps(r))" "$1"; }
expect() { echo "$1" | grep -q "$2" || die "$3: $1"; }
save() { printf '%s' "$2" > "$STATE/$1"; }
load() { cat "$STATE/$1" 2>/dev/null || die "state $1 missing; run the earlier step first"; }

wait_for() {
    local what="$1" timeout="$2"; shift 2
    local start out
    start=$(date +%s)
    while :; do
        out=$("$@" 2>/dev/null || true)
        if [ -n "$out" ] && [ "$out" != "False" ] && [ "$out" != "null" ] && [ "$out" != "[]" ]; then
            echo "$out"; return 0
        fi
        [ $(( $(date +%s) - start )) -ge "$timeout" ] && { warn "timeout after ${timeout}s waiting for $what"; return 1; }
        sleep 5
    done
}

wait_http() {
    local c="$1"
    wait_for "$c HTTP" 300 sh -c "docker --context $(ctx_of "$c") exec $c curl -s -o /dev/null -w '%{http_code}' http://localhost:5758/api/plugins/dmarket/catalog -H 'X-Requested-With: XMLHttpRequest' | grep -x 200" >/dev/null \
        || die "$c never answered HTTP 200"
}

# The image ships the binary only; packages are copied in and loaded from the workspace root.
install_packages() {
    local c="$1" pkg
    for pkg in DMarket DMarketOps; do
        COPYFILE_DISABLE=1 tar --no-mac-metadata --no-xattrs -C plugins -cf - --exclude .git --exclude Tests \
            --exclude node_modules "$pkg" | docker --context "$(ctx_of "$c")" exec -i "$c" sh -c "mkdir -p /app/plugins && tar -C /app/plugins -xf -"
    done
    ok "$c packages in /app/plugins"
}

node_endpoint() { dx "$1" curl -sS "http://localhost:5758/api/plugins/dmarket/catalog" -H 'X-Requested-With: XMLHttpRequest' >/dev/null && api "$1" GET /api/p2p/identity | jq_py "d['endpoint_id']"; }

# ---------------------------------------------------------------- build

cmd_build() {
    log "Build dlabsos-server:e2e on $BUILD_CTX (amd64) and $LOCAL_CTX (local arch)"
    docker --context "$BUILD_CTX" build -f Dockerfile.server -t dlabsos-server:e2e . >"$STATE/build-remote.log" 2>&1 \
        || die "remote build failed, see $STATE/build-remote.log"
    ok "remote image built"
    docker --context "$LOCAL_CTX" build -f Dockerfile.server -t dlabsos-server:e2e . >"$STATE/build-local.log" 2>&1 \
        || die "local build failed, see $STATE/build-local.log"
    ok "local image built"

    log "Ship image build host → VPS over their LAN (agent-forwarded key, nothing installed remotely)"
    # shellcheck disable=SC2086
    ssh -A -o BatchMode=yes $BUILD_SSH "docker save dlabsos-server:e2e | ssh -o BatchMode=yes $VPS_LAN_HOST docker load" | tail -1
    ok "image loaded on $VPS_CTX"
}

# ---------------------------------------------------------------- up

cmd_up() {
    local fresh="${1:-}"
    if [ "$fresh" = "--fresh" ]; then
        log "down -v on both hosts (volumes keep old keys and chains)"
        vps down -v >/dev/null 2>&1 || true
        lan down -v >/dev/null 2>&1 || true
        rm -f "$STATE"/*.txt "$STATE"/*.json "$STATE"/*.id
    fi

    log "Signer up on $VPS_CTX"
    vps up -d
    install_packages "$SIGNER"
    vps restart >/dev/null
    wait_http "$SIGNER"
    ok "signer answers"

    cmd_ceremony

    log "Local buyer + publisher up on $LOCAL_CTX with the signer's genesis and authority chain"
    lan up -d
    for c in "$BUYER" "$PUBLISHER"; do
        install_packages "$c"
    done
    lan restart >/dev/null
    for c in "$BUYER" "$PUBLISHER"; do
        wait_http "$c"
        dcp "$STATE/genesis.json" "$c" /tmp/genesis.json
        dcp "$STATE/certs.json" "$c" /tmp/certs.json
        dx "$c" dlabs-server license seed-root-policy --file /tmp/genesis.json --force >/dev/null \
            || die "$c refused the genesis"
        dx "$c" dlabs-server license certs-import --file /tmp/certs.json >/dev/null \
            || die "$c refused the authority chain"
        api "$c" GET /api/plugins/dmarket/catalog | grep -q '"products"' || die "$c catalog unreadable"
    done
    ok "local nodes trust the signer's chain"

    save signer.id "$(node_endpoint "$SIGNER")"
    save buyer.id "$(node_endpoint "$BUYER")"
    save publisher.id "$(node_endpoint "$PUBLISHER")"
    ok "signer=$(load signer.id)"
    ok "buyer=$(load buyer.id)"
    ok "publisher=$(load publisher.id)"
}

cmd_ceremony() {
    log "Step 1 — Root ceremony and signer certs, all through the CLI"
    dx "$SIGNER" dlabs-server license root-keygen --out /tmp/genesis.json >/dev/null \
        || die "root-keygen failed"
    dx "$SIGNER" dlabs-server license seed-root-policy --file /tmp/genesis.json --force >/dev/null \
        || die "seed-root-policy failed"
    ok "2-of-3 Root policy seeded on the signer"

    # The operational key signs catalog objects; the release-signer key only signs artifacts.
    local ops_pub rel_pub
    ops_pub=$(printf '%s' "$OPS_PASS" | dx "$SIGNER" dlabs-server key issue operational | awk '/Public key:/{print $3}')
    rel_pub=$(printf '%s' "$REL_PASS" | dx "$SIGNER" dlabs-server key issue release-signer | awk '/Public key:/{print $3}')
    [ -n "$ops_pub" ] && [ -n "$rel_pub" ] || die "key issue printed no public key"

    dx "$SIGNER" dlabs-server license cert-issue --type operational --cert-id "$OPS_CERT" --holder "$ops_pub" \
        --capability catalog.publish --capability license.issue >/dev/null || die "operational cert failed"
    dx "$SIGNER" dlabs-server license cert-issue --type release-signer --cert-id "$REL_CERT" --holder "$rel_pub" >/dev/null \
        || die "release cert failed"
    ok "$OPS_CERT and $REL_CERT issued"

    dcp_out /tmp/genesis.json "$SIGNER" "$STATE/genesis.json"
    dx "$SIGNER" dlabs-server license certs-export --out /tmp/certs.json >/dev/null || die "certs-export failed"
    dcp_out /tmp/certs.json "$SIGNER" "$STATE/certs.json"
    ok "genesis + $(jq_py "len(d['events'])" <"$STATE/certs.json") authority events exported"
}

# ---------------------------------------------------------------- steps

nearby_has() { api "$BUYER" GET /api/plugins/dmarket/discovery/nearby | jq_py "next((p['endpoint_id'] for p in d['nearby_peers'] if p['endpoint_id']=='$1' and p['transport']=='lan_mdns'), '')"; }

step_mdns() {
    log "Step 0 — LAN mDNS gate: buyer sees the publisher under 'Nearby on the P2P network'"
    local pub
    pub=$(load publisher.id) || exit 1
    if wait_for "publisher in nearby_peers" 120 nearby_has "$pub" >/dev/null; then
        ok "publisher found via lan_mdns"
        save mdns.txt pass
    else
        warn "publisher NOT discovered via mDNS on $LOCAL_CTX — record this; rerun the local pair on a Linux host"
        save mdns.txt fail
    fi
}

step_publish() {
    log "Step 2 — the store publishes DSpec, four payment channels, a signed release, and the Pro Suite bundle"
    local resp dspec channels terms
    dspec=$(pack dspec)
    dcp "$dspec" "$SIGNER" /tmp/dspec.zip
    terms=$(python3 -c "import hashlib;print(hashlib.sha256(b'dmarket-terms:v1').hexdigest())")
    save terms.hash "$terms"

    resp=$(api "$SIGNER" POST /api/plugins/dmarket/seller/products "{\"product_id\":\"plugin:dspec\",\"display_name\":\"DSpec\",
        \"description\":\"Spesifikasi & ERD proyek\",\"available_kinds\":[\"subscription\"],\"allowed_terms_days\":[365],
        \"terms_version\":\"v1\",\"terms_hash\":\"$terms\",\"status\":\"active\",\"category\":\"development\",
        \"tagline\":\"Rancang arsitektur & ERD lebih cepat\",\"icon\":\"file-text\",\"cert_id\":\"$OPS_CERT\",\"passphrase\":\"$OPS_PASS\"}")
    expect "$resp" '"product_id":"plugin:dspec"' "publish DSpec product"
    ok "product plugin:dspec signed with $OPS_CERT"

    channels=$(python3 -c 'import json; print(json.dumps([
        {"kind":"bank_transfer","label":"BCA","account_name":"PT DLabs Uji","account_number":"1234567890"},
        {"kind":"qris","label":"QRIS","account_name":"DLabs Uji","account_number":"000000000000"},
        {"kind":"ovo","label":"OVO","account_name":"DLabs Uji","account_number":"081200000001"},
        {"kind":"gopay","label":"GoPay","account_name":"DLabs Uji","account_number":"081200000002"}]))')
    save channels.json "$channels"
    resp=$(api "$SIGNER" POST /api/plugins/dmarket/seller/offers "{\"offer_id\":\"offer-dspec-annual\",\"product_id\":\"plugin:dspec\",
        \"kind\":\"subscription\",\"term_days\":365,\"currency\":\"idr\",\"amount_minor\":250000,\"original_amount_minor\":400000,
        \"payment_channels\":$channels,\"cert_id\":\"$OPS_CERT\",\"passphrase\":\"$OPS_PASS\"}")
    expect "$resp" '"offer_hash"' "publish DSpec offer"
    ok "offer-dspec-annual with 4 channels"

    resp=$(form "$SIGNER" /api/plugins/dmarket/seller/releases \
        -F product_id=plugin:dspec -F version=0.1.0 -F "artifact=@/tmp/dspec.zip;type=application/zip" \
        -F platform=any -F source_protection=none -F "cert_id=$REL_CERT" -F "passphrase=$REL_PASS")
    expect "$resp" '"release"' "publish DSpec release"
    ok "release rel-dspec-e2e signed"

    resp=$(api "$SIGNER" POST /api/plugins/dmarket/seller/products "{\"product_id\":\"bundle:dlabs-pro-suite\",
        \"display_name\":\"DLabs Pro Suite\",\"description\":\"DSpec + DProject + DCode\",\"available_kinds\":[\"subscription\"],
        \"allowed_terms_days\":[365],\"terms_version\":\"v1\",\"terms_hash\":\"$terms\",\"status\":\"active\",\"category\":\"bundles\",
        \"bundle_items\":[\"plugin:dspec\",\"plugin:dproject\",\"plugin:dcode\"],\"cert_id\":\"$OPS_CERT\",\"passphrase\":\"$OPS_PASS\"}")
    expect "$resp" '"bundle_items"' "publish bundle"
    resp=$(api "$SIGNER" POST /api/plugins/dmarket/seller/offers "{\"offer_id\":\"offer-pro-suite\",\"product_id\":\"bundle:dlabs-pro-suite\",
        \"kind\":\"subscription\",\"term_days\":365,\"currency\":\"idr\",\"amount_minor\":1000000,\"original_amount_minor\":2500000,
        \"payment_channels\":$channels,\"cert_id\":\"$OPS_CERT\",\"passphrase\":\"$OPS_PASS\"}")
    expect "$resp" '"offer_hash"' "publish bundle offer"
    ok "bundle:dlabs-pro-suite + offer"
}

step_discovery() {
    log "Step 3 — discovery: signer as contact, 'Connect & sync', verified catalog reaches the buyer"
    local signer resp
    signer=$(load signer.id)
    resp=$(api "$BUYER" POST /api/plugins/dmarket/discovery/connect "{\"endpoint_id\":\"$signer\"}")
    expect "$resp" '"connected":true' "discovery connect"
    ok "connect accepted (contact + both feeds + queued catch-up)"

    if wait_for "plugin:dspec verified at buyer" 300 sh -c "docker --context $LOCAL_CTX exec $BUYER curl -s http://localhost:5758/api/plugins/dmarket/catalog -H 'X-Requested-With: XMLHttpRequest' | python3 -c \"import json,sys;d=json.load(sys.stdin);print(any(e['product']['product_id']=='plugin:dspec' for e in d['products']))\"" \
        | grep -q True; then
        ok "plugin:dspec verified at the buyer through the button path"
    else
        die "catalog never verified at the buyer through discovery/connect"
    fi

    resp=$(api "$BUYER" GET /api/plugins/dmarket/discovery/nearby)
    if echo "$resp" | grep -q "$signer"; then ok "signer listed under contacts on the P2P network"; else warn "signer not listed as an online contact yet: $resp"; fi

    # The chain was imported before boot; the same product signed by a foreign cert would quarantine.
    resp=$(api "$BUYER" GET /api/plugins/dmarket/stores)
    expect "$resp" '"stores"' "stores directory"
    ok "stores directory answers on the buyer"
}

step_orders() {
    log "Step 4 — order, accept, payment report, seller approves, license survives on the buyer"
    local resp order offer_hash term
    resp=$(api "$BUYER" GET /api/plugins/dmarket/buyer-key)
    if echo "$resp" | grep -q '"exists":false'; then
        expect "$(api "$BUYER" POST /api/plugins/dmarket/buyer-key "{\"passphrase\":\"$BUYER_PASS\"}")" '"exists":true' "create buyer key"
        ok "buyer key created"
    fi

    offer_hash=$(api "$BUYER" GET /api/plugins/dmarket/catalog | jq_py "next((o['offer_hash'] for e in d['products'] if e['product']['product_id']=='plugin:dspec' for o in e['offers'] if o['offer_id']=='offer-dspec-annual'), '')")
    [ -n "$offer_hash" ] || die "offer-dspec-annual not in the buyer's catalog"
    term=$(api "$BUYER" GET /api/plugins/dmarket/catalog | jq_py "[o['term_days'] for e in d['products'] for o in e['offers'] if o['offer_id']=='offer-dspec-annual'][0]")
    resp=$(api "$BUYER" POST /api/plugins/dmarket/orders "{\"offer_id\":\"offer-dspec-annual\",\"offer_hash\":\"$offer_hash\",\"requested_term_days\":$term,\"passphrase\":\"$BUYER_PASS\"}")
    order=$(echo "$resp" | jq_py "d['order_id']") || die "order submit: $resp"
    ok "order $order submitted"

    wait_for "order $order at signer" 120 sh -c "docker --context $VPS_CTX exec $SIGNER curl -s http://localhost:5758/api/plugins/dmarket/seller/orders -H 'X-Requested-With: XMLHttpRequest' | grep -o '$order' | head -1" >/dev/null \
        || die "order $order never reached the signer"

    resp=$(api "$SIGNER" POST "/api/plugins/dmarket/seller/orders/$order/accept" "{\"payment_instructions\":\"Bayar lewat kanal pada offer\",\"passphrase\":\"$OPS_PASS\"}")
    expect "$resp" '"status":"accepted"' "accept $order"
    ok "order accepted with payment instructions"

    wait_for "buyer sees accepted" 120 sh -c "docker --context $LOCAL_CTX exec $BUYER curl -s http://localhost:5758/api/plugins/dmarket/orders -H 'X-Requested-With: XMLHttpRequest' | python3 -c \"import json,sys;print(any(o['order_id']=='$order' and o['status']=='accepted' for o in json.load(sys.stdin)['orders']))\" | grep True" >/dev/null \
        || die "acceptance of $order never reached the buyer"

    resp=$(api "$BUYER" POST "/api/plugins/dmarket/orders/$order/report-payment" "{\"transfer_reference\":\"E2E-bank-$(date +%s)\",\"amount_claimed\":250000,
        \"payment_channel\":{\"kind\":\"bank_transfer\",\"label\":\"BCA\"},\"passphrase\":\"$BUYER_PASS\"}")
    expect "$resp" '"payment_reported"' "report payment $order"
    ok "payment reported on the buyer's side"

    wait_for "signer sees payment_reported" 120 sh -c "docker --context $VPS_CTX exec $SIGNER curl -s http://localhost:5758/api/plugins/dmarket/seller/orders -H 'X-Requested-With: XMLHttpRequest' | python3 -c \"import json,sys;print(any(o['order_id']=='$order' and o['status']=='payment_reported' for o in json.load(sys.stdin)['orders']))\" | grep True" >/dev/null \
        || die "payment report of $order never reached the signer"

    resp=$(api "$SIGNER" POST "/api/plugins/dmarket/seller/orders/$order/approve" "{\"cert_id\":\"$OPS_CERT\",\"passphrase\":\"$OPS_PASS\"}")
    expect "$resp" '"status":"approved"' "approve $order"
    ok "seller approved; license bundle sent"

    wait_for "license for $order at buyer" 180 sh -c "docker --context $LOCAL_CTX exec $BUYER curl -s http://localhost:5758/api/plugins/dmarket/orders -H 'X-Requested-With: XMLHttpRequest' | python3 -c \"import json,sys;print(any(o['order_id']=='$order' and o['status'] in ('approved','delivered') for o in json.load(sys.stdin)['orders']))\" | grep True" >/dev/null \
        || die "approval of $order never reached the buyer"
    api "$BUYER" GET /api/plugins/dmarket/licenses | grep -q 'plugin:dspec' || die "no DSpec license on the buyer"
    ok "DSpec license active on the buyer"
}

step_packages() {
    log "Step 5 — package fetch + install on the buyer, then a storefront image from the installed package"
    local resp release
    release=$(wait_for "DSpec release byte-ready" 300 sh -c "docker --context $LOCAL_CTX exec $BUYER curl -s http://localhost:5758/api/plugins/dmarket/packages -H 'X-Requested-With: XMLHttpRequest' | python3 -c \"import json,sys;print(next((p['release']['release_id'] for p in json.load(sys.stdin)['packages'] if p.get('product_id')=='plugin:dspec' and p.get('has_release')),''))\"") \
        || die "no DSpec release visible in Packages"
    resp=$(api "$BUYER" POST "/api/plugins/dmarket/packages/$release/fetch")
    expect "$resp" '"state":"verified"' "fetch $release"
    resp=$(api "$BUYER" POST "/api/plugins/dmarket/packages/$release/install")
    expect "$resp" '"ok":true' "install $release"
    wait_for "DSpec installed" 300 dx "$BUYER" sh -c 'test -f /app/plugins/DSpec/manifest.json && echo yes' >/dev/null || die "DSpec never landed in plugins/"
    ok "DSpec installed on the buyer"

    # S9.1: the .dlpkg carries public/ so the storefront image is served from the installed package.
    resp=$(api "$BUYER" GET /api/plugins/dspec/public/images/preview.svg)
    expect "$resp" '<svg' "storefront image from the installed package"
    ok "public/images/preview.svg served from the buyer's install"
}

step_submission() {
    log "Step 6 — publisher submits over P2P, DMarket Ops reviews, the buyer sees the product"
    local signer resp dcode sub_id row
    signer=$(load signer.id)
    dcode=$(pack dcode)
    dcp "$dcode" "$PUBLISHER" /tmp/dcode.zip
    resp=$(form "$PUBLISHER" /api/plugins/dmarket/submissions \
        -F 'publisher_name=Studio E2E' -F product_id=plugin:dcode -F display_name=DCode -F category=development \
        -F 'tagline=Code workbench & multi-terminal PTY' -F 'description=Git graph, explorer, terminal persisten.' \
        -F price_annual_idr=300000 -F price_lifetime_idr=900000 -F "target_signer_endpoint_id=$signer" \
        -F "artifact=@/tmp/dcode.zip;type=application/zip")
    expect "$resp" '"delivery":"sent"' "submission delivery"
    sub_id=$(echo "$resp" | jq_py "d['submission_id']")
    ok "submission $sub_id sent"

    row=$(wait_for "submission at the signer" 300 sh -c "docker --context $VPS_CTX exec $SIGNER curl -s http://localhost:5758/api/plugins/dmarket-ops/submissions -H 'X-Requested-With: XMLHttpRequest' | python3 -c \"import json,sys;print(next((str(s['id']) for s in json.load(sys.stdin)['submissions'] if s['submission_id']=='$sub_id'),''))\"") \
        || die "submission never arrived at DMarket Ops"
    ok "Ops queued it (row $row)"

    resp=$(api "$SIGNER" POST "/api/plugins/dmarket-ops/submissions/$row/review" \
        "{\"action\":\"published\",\"reviewer_note\":\"Lolos review E2E\"}")
    expect "$resp" '"status":"published"' "approve submission"
    ok "reviewed and published"

    wait_for "publisher sees published" 180 sh -c "docker --context $LOCAL_CTX exec $PUBLISHER curl -s http://localhost:5758/api/plugins/dmarket/submissions -H 'X-Requested-With: XMLHttpRequest' | python3 -c \"import json,sys;print(any(s['submission_id']=='$sub_id' and s['status']=='published' for s in json.load(sys.stdin)['submissions']))\" | grep True" >/dev/null \
        || die "publisher never got the published status"
    ok "publisher status: published"

    log "Negative — a second submission is sent back for changes"
    resp=$(form "$PUBLISHER" /api/plugins/dmarket/submissions \
        -F 'publisher_name=Studio E2E' -F product_id=plugin:dcode -F display_name='DCode 1.2' -F category=development \
        -F 'tagline=Update' -F 'description=Update build.' -F price_annual_idr=300000 -F "target_signer_endpoint_id=$signer" \
        -F "artifact=@/tmp/dcode.zip;type=application/zip")
    sub_id=$(echo "$resp" | jq_py "d['submission_id']") || die "submission: $resp"
    row=$(wait_for "update at the signer" 300 sh -c "docker --context $VPS_CTX exec $SIGNER curl -s http://localhost:5758/api/plugins/dmarket-ops/submissions -H 'X-Requested-With: XMLHttpRequest' | python3 -c \"import json,sys;print(next((str(s['id']) for s in json.load(sys.stdin)['submissions'] if s['submission_id']=='$sub_id'),''))\"") || die "update never arrived"
    expect "$(api "$SIGNER" POST "/api/plugins/dmarket-ops/submissions/$row/review" '{"action":"changes_requested","reviewer_note":"Tambahkan screenshot"}')" '"status":"changes_requested"' "request changes"
    wait_for "publisher sees changes_requested" 180 sh -c "docker --context $LOCAL_CTX exec $PUBLISHER curl -s http://localhost:5758/api/plugins/dmarket/submissions -H 'X-Requested-With: XMLHttpRequest' | python3 -c \"import json,sys;print(any(s['submission_id']=='$sub_id' and s['status']=='changes_requested' for s in json.load(sys.stdin)['submissions']))\" | grep True" >/dev/null || die "publisher never got changes_requested"
    ok "changes requested; nothing published"
}

buyer_offer() { api "$BUYER" GET /api/plugins/dmarket/catalog | jq_py "(lambda os: f\"{len(os)}:{os[0]['amount_minor'] if os else ''}\")([o for e in d['products'] for o in e['offers'] if o['offer_id']=='$1'])"; }
buyer_offer_is() { [ "$(buyer_offer "$1")" = "$2" ] && echo yes; }
buyer_has_offer_hash() { api "$BUYER" GET /api/plugins/dmarket/catalog | jq_py "str(any(o.get('offer_hash')=='$1' for e in d['products'] for o in e['offers']))" | grep -x True; }

step_versions() {
    log "Step 7 — free offer issues without payment, a new version replaces the old price, an expired version withdraws"
    local resp order
    resp=$(api "$SIGNER" POST /api/plugins/dmarket/seller/offers "{\"offer_id\":\"offer-dspec-free\",\"product_id\":\"plugin:dspec\",
        \"kind\":\"subscription\",\"term_days\":365,\"currency\":\"idr\",\"amount_minor\":0,
        \"cert_id\":\"$OPS_CERT\",\"passphrase\":\"$OPS_PASS\"}")
    expect "$resp" '"offer_hash"' "publish free offer"
    wait_for "free offer at buyer" 180 buyer_has_offer_hash "$(echo "$resp" | jq_py "d['offer_hash']")" >/dev/null \
        || die "free offer never reached the buyer"

    resp=$(api "$BUYER" POST /api/plugins/dmarket/orders "{\"offer_id\":\"offer-dspec-free\",\"passphrase\":\"$BUYER_PASS\"}")
    order=$(echo "$resp" | jq_py "d['order_id']") || die "free order submit: $resp"
    wait_for "free order at signer" 120 sh -c "docker --context $VPS_CTX exec $SIGNER curl -s http://localhost:5758/api/plugins/dmarket/seller/orders -H 'X-Requested-With: XMLHttpRequest' | grep -o '$order' | head -1" >/dev/null \
        || die "free order $order never reached the signer"
    resp=$(api "$SIGNER" POST "/api/plugins/dmarket/seller/orders/$order/approve" "{\"cert_id\":\"$OPS_CERT\",\"passphrase\":\"$OPS_PASS\"}")
    expect "$resp" '"status":"approved"' "issue free $order"
    wait_for "free license at buyer" 180 sh -c "docker --context $LOCAL_CTX exec $BUYER curl -s http://localhost:5758/api/plugins/dmarket/orders -H 'X-Requested-With: XMLHttpRequest' | python3 -c \"import json,sys;print(any(o['order_id']=='$order' and o['status'] in ('approved','delivered') for o in json.load(sys.stdin)['orders']))\" | grep True" >/dev/null \
        || die "free approval of $order never reached the buyer"
    ok "free order $order: submitted → approved without accept or payment"

    resp=$(api "$SIGNER" POST /api/plugins/dmarket/seller/offers "{\"offer_id\":\"offer-dspec-annual\",\"product_id\":\"plugin:dspec\",
        \"kind\":\"subscription\",\"term_days\":365,\"currency\":\"idr\",\"amount_minor\":300000,\"original_amount_minor\":400000,
        \"payment_channels\":$(load channels.json),\"cert_id\":\"$OPS_CERT\",\"passphrase\":\"$OPS_PASS\"}")
    expect "$resp" '"offer_hash"' "publish new version of offer-dspec-annual"
    wait_for "new version at buyer" 180 buyer_offer_is offer-dspec-annual '1:300000' >/dev/null \
        || die "buyer never switched to the new version of offer-dspec-annual: $(buyer_offer offer-dspec-annual)"
    ok "offer-dspec-annual shows once, at the new price"

    # Withdrawal is a version that is already expired: it still verifies and hides every older version.
    resp=$(api "$SIGNER" POST /api/plugins/dmarket/seller/offers "{\"offer_id\":\"offer-dspec-free\",\"product_id\":\"plugin:dspec\",
        \"kind\":\"subscription\",\"term_days\":365,\"currency\":\"idr\",\"amount_minor\":0,
        \"valid_from\":$(( $(date +%s) - 7200 )),\"valid_until\":$(( $(date +%s) - 3600 )),
        \"cert_id\":\"$OPS_CERT\",\"passphrase\":\"$OPS_PASS\"}")
    expect "$resp" '"offer_hash"' "withdraw offer-dspec-free"
    wait_for "withdrawal at buyer" 180 buyer_offer_is offer-dspec-free '0:' >/dev/null \
        || die "withdrawn offer still on sale at the buyer: $(buyer_offer offer-dspec-free)"
    ok "offer-dspec-free withdrawn everywhere"
}

# ---------------------------------------------------------------- dev loop

cmd_sync() {
    local c pkg
    log "Sync this tree's DMarket packages into the running nodes"
    for c in "$SIGNER" "$BUYER" "$PUBLISHER"; do
        install_packages "$c"
        docker --context "$(ctx_of "$c")" restart "$c" >/dev/null
        wait_http "$c"
        ok "$c synced and restarted"
    done
}

cmd_run() {
    step_mdns
    step_publish
    step_discovery
    step_orders
    step_packages
    step_submission
    step_versions
    log "All steps passed (mDNS gate: $(load mdns.txt))"
}

# Host-side pack from this tree, so the zip carries the code under test.
pack() {
    local slug="$1" dir
    dir=$(ls -d plugins/*/ | awk -v want="$slug" '{ d=tolower($0); sub(/\/$/, "", d); n=split(d, p, "/"); if (p[n] == want) print $0 }' | head -1)
    [ -n "$dir" ] || die "no package directory for $slug"
    dlabs-server package pack "$dir" --out "$PACKS" 2>/dev/null \
        || cargo run -q -p dlabs-server -- package pack "$dir" --out "$PACKS" >/dev/null \
        || die "pack $slug failed"
    local file
    file=$(ls "$PACKS"/${slug}*.dlpkg 2>/dev/null | head -1)
    [ -n "$file" ] || die "pack $slug produced no .dlpkg"
    echo "$file"
}

case "${1:-}" in
    build) cmd_build ;;
    sync) cmd_sync ;;
    up) cmd_up "${2:-}" ;;
    run) cmd_run ;;
    step) "step_${2:?step name}" ;;
    teardown)
        vps down -v || true
        lan down -v || true
        ok "both hosts torn down" ;;
    *) sed -n '2,18p' "$0"; exit 2 ;;
esac
