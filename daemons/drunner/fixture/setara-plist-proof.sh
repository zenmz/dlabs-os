#!/usr/bin/env bash
# Main comparison control: Go discovery must be FAITHFUL to the PHP DaemonManager.
#
# What is proven here is not "drunnerd can read manifests". That is too easy to get green:
# a reader that substitutes tokens wrongly, picks the wrong slug, or forgets to install
# the fixed runtime PATH would still produce a list that looks plausible. What is demanded
# is that its argv, cwd, and env MATCH EXACTLY what PHP would run for the same slug.
#
# Why that fidelity still matters although the runner runs the daemons on this machine:
# on a machine WITHOUT drunnerd — a fresh install, CI, a Docker image — the plist that PHP
# renders is what runs the daemon. Two readers of one manifest that diverge mean the same
# daemon runs differently depending on who started it, and nobody compares the two.
#
# The comparison is DaemonManager::rencana() — the same function renderPlist uses, not a
# four-line imitation of the substitution rewritten here. An imitation would stay green
# forever, including when renderPlist diverges from it.
#
# STATED LIMITS:
#   - This script is READ-ONLY. It runs no daemon, does not touch launchd, and writes
#     nothing outside $TMP.
#   - It compares the PLAN, not the processes. That the argv is the same does not mean
#     the program exists, can run, or will start successfully.
set -uo pipefail

ROOT="$(cd "$(dirname "$0")/../../.." && pwd)"
BIN="${BIN:-$ROOT/storage/daemons/drunner/drunnerd}"
TMP="${TMP:-/tmp/drunner-setara-proof}"

GAGAL=0
DIPERIKSA=0

cek() {
  if [ "$2" = "$3" ]; then echo "   ok    $1"
  else
    echo "   FAIL  $1"
    echo "         go : $2"
    echo "         php: $3"
    GAGAL=$((GAGAL + 1))
  fi
}

if [ ! -x "$BIN" ]; then
  echo "FAIL: binary not found at $BIN — build it first:"
  echo "  cd $ROOT/daemons/drunner && go build -o $BIN ."
  exit 1
fi

rm -rf "$TMP"; mkdir -p "$TMP"

echo "== Go discovery"
"$BIN" status --luring --json --root "$ROOT" > "$TMP/go.json" || {
  echo "FAIL: drunnerd status --luring could not run"; exit 1; }

echo "== PHP plan"
# Laravel is bootstrapped directly, not through an artisan command: this comparison must
# not demand a new API surface in the application just to be able to run.
php -d error_reporting=E_ALL -r '
$root = $argv[1];
require $root."/vendor/autoload.php";
$app = require $root."/bootstrap/app.php";
$app->make(Illuminate\Contracts\Console\Kernel::class)->bootstrap();
$m = $app->make(App\Support\DaemonManager::class);
$out = [];
foreach ($m->discover() as $slug => $config) {
    $out[$slug] = $m->rencana($slug, $config);
}
echo json_encode($out);
' "$ROOT" > "$TMP/php.json" 2> "$TMP/php.err" || {
  echo "FAIL: DaemonManager could not be called:"; cat "$TMP/php.err"; exit 1; }

JUMLAH_GO=$(python3 -c "import json;print(len(json.load(open('$TMP/go.json'))['unit']))")
JUMLAH_PHP=$(python3 -c "import json;print(len(json.load(open('$TMP/php.json'))))")
echo "   go: $JUMLAH_GO units · php: $JUMLAH_PHP daemons"
if [ "$JUMLAH_GO" -lt 1 ] || [ "$JUMLAH_PHP" -lt 1 ]; then
  echo "FAIL: one of the readers found zero — the comparison below would pass without testing anything"
  exit 1
fi

echo
echo "== the slug set itself must be the same"
# This part must not be skipped: a PACKAGE slug seen by only ONE reader means a daemon
# that starts on one machine and not on another. Comparing only the intersection of the
# two would silently hide that.
#
# Only the `units.d` dropins (origin repo/runtime) are excluded: PHP never scanned them,
# and that is not a divergence but a definition — a dropin is a unit owned by the RUNNER,
# not by a package, so there is no plist to render for it. Demanding that PHP see it would
# mean demanding launchd run something that exists precisely because the runner runs it.
#
# Excluded, not hidden: their count & names are printed below. An invisible exclusion is
# how a guard stops guarding without anyone noticing.
SLUG_GO=$(python3 -c "
import json
BERSAMA = {'widget', 'plugin', 'core'}
print(' '.join(sorted(u['slug'] for u in json.load(open('$TMP/go.json'))['unit']
                      if u.get('asal') in BERSAMA)))")
SLUG_DROPIN=$(python3 -c "
import json
BERSAMA = {'widget', 'plugin', 'core'}
print(' '.join(sorted(u['slug'] for u in json.load(open('$TMP/go.json'))['unit']
                      if u.get('asal') not in BERSAMA)))")
SLUG_PHP=$(python3 -c "
import json
print(' '.join(sorted(json.load(open('$TMP/php.json')))))")

if [ -n "$SLUG_DROPIN" ]; then
  echo "   ignoring units.d dropins (seen only by the runner, never have a plist): $SLUG_DROPIN"
fi
if [ -z "$SLUG_GO" ]; then
  echo "FAIL: zero package units on the Go side — the comparison below would pass without testing anything"
  exit 1
fi
cek "slug set" "$SLUG_GO" "$SLUG_PHP"

echo
echo "== compare argv, cwd, and env per slug"
for slug in $SLUG_GO; do
  ADA_PHP=$(python3 -c "
import json;print('ya' if '$slug' in json.load(open('$TMP/php.json')) else 'tidak')")
  if [ "$ADA_PHP" != "ya" ]; then
    echo "   FAIL  $slug seen only by Go — PHP would never render its plist"
    GAGAL=$((GAGAL + 1))
    continue
  fi
  DIPERIKSA=$((DIPERIKSA + 1))

  for bagian in program cwd env; do
    GO_N=$(python3 -c "
import json
u=[x for x in json.load(open('$TMP/go.json'))['unit'] if x['slug']=='$slug'][0]
v=u['$bagian']
print(v if isinstance(v,str) else json.dumps(v, sort_keys=True))")
    PHP_N=$(python3 -c "
import json
v=json.load(open('$TMP/php.json'))['$slug']['$bagian']
print(v if isinstance(v,str) else json.dumps(v, sort_keys=True))")
    cek "$slug $bagian" "$GO_N" "$PHP_N"
  done
done

echo
echo "== slugs that are easy to get wrong"
# The slug of a single "daemon" block comes from manifest.slug, NOT daemon.name. If
# someone ever "fixes" this to read name, every artifact on this machine
# (storage/daemons/<slug>) becomes unfindable — and the symptom is not an error but a
# new unit named dmigrasid with an empty runtime dir.
punya() { python3 -c "
import json,sys
print('ya' if any(u['slug']=='$1' for u in json.load(open('$TMP/go.json'))['unit']) else 'tidak')"; }
cek "slug dmigrasi exists (not dmigrasid)" "$(punya dmigrasi)" "ya"
cek "slug dmigrasid does NOT exist"        "$(punya dmigrasid)" "tidak"
cek "slug dcode exists (not termd)"        "$(punya dcode)" "ya"
cek "slug termd does NOT exist"            "$(punya termd)" "tidak"
# The entries of the daemons[] array take their slug from their own name.
cek "slug dcode-agent exists (from daemons[].name)" "$(punya dcode-agent)" "ya"

echo
echo "==================================================================="
echo "checked   : $DIPERIKSA slug(s)"
if [ "$DIPERIKSA" -eq 0 ]; then
  echo "FAIL: zero slugs checked — this script tests nothing."
  exit 1
fi
if [ "$GAGAL" -eq 0 ]; then
  echo "RESULT: green"
  exit 0
fi
echo "RESULT: $GAGAL check(s) FAILED"
exit 1
