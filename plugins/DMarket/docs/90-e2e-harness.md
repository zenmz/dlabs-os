# Multi-node E2E harness

One signer on a Linux Docker host, buyer and publisher on the local host. The harness drives the Rust API and
the operator CLI, never PHP: [`../harness/e2e.sh`](../harness/e2e.sh),
[`docker-compose.e2e-vps.yml`](../harness/docker-compose.e2e-vps.yml),
[`docker-compose.e2e-local.yml`](../harness/docker-compose.e2e-local.yml).

## What it proves

```mermaid
flowchart LR
    A["signer: root-keygen + cert-issue<br/>DMarket + DMarket Ops"] -->|"certs-export"| B["buyer/publisher<br/>seed + certs-import"]
    A -->|"signed product, offer, release"| C["catalog feed"]
    C --> D["buyer: discovery/connect"]
    D --> E["order → accept → report-payment → approve"]
    E --> F["LicenseBundle on the buyer"]
    G["publisher: submission zip"] -->|"dmarket-ops mailbox"| H["Ops: review"]
    H -->|"published / changes_requested"| G
```

- **Step 0 (mDNS):** the buyer sees the publisher in `discovery/nearby` with `transport: lan_mdns`. On Docker Desktop macOS
  two containers share one NAT, so a miss is recorded in `$STATE/mdns.txt`; the authoritative run is on a Linux host.
- **Step 1 (ceremony):** `license root-keygen` (2-of-3) → `seed-root-policy` → `key issue operational` and
  `key issue release-signer` → `license cert-issue` for both. Only public material leaves the signer:
  the genesis file and `certs-export`.
- **Step 2 (publish):** signed product, four payment channels, a signed release and a bundle, all under the store's
  operational key; the release under the release-signer key.
- **Step 3 (discovery):** `discovery/connect` to the signer; the buyer's catalog shows `plugin:dspec` verified.
- **Step 4 (orders):** buyer order with the offer hash → seller accept → buyer reports payment → seller approves →
  the buyer holds a `plugin:dspec` license. Approval is local to the seller; the bundle is the mailbox answer.
- **Step 5 (packages):** fetch, verify and install the release on the buyer; then the S9.1 check — the installed
  package serves `public/images/preview.svg`.
- **Step 6 (submission):** the publisher packs DCode with `dlabs-server package pack`, submits the zip to the signer,
  DMarket Ops reviews it (`published`, then `changes_requested` for a second zip) and the publisher sees every answer.
- **Step 7 (versions):** a free offer is approved without payment; a second version of `offer-dspec-annual` replaces
  the old price; an already-expired version withdraws `offer-dspec-free` everywhere.

## Trust across nodes

`license certs-export --out certs.json` writes every accepted authority event; `license certs-import --file certs.json`
feeds them through `AuthorityIngestPipeline`, so chain continuity and Root signatures are re-checked locally. A node
without the genesis refuses the file (exit non-zero) — the harness asserts that. Automatic catch-up over P2P (the
license-forest feed) is still missing; until it lands, the file is the replication path, and `crates/dlabs-licensing`
(`export_events`/`import_events`) is what a feed would call.

## Running it

```bash
plugins/DMarket/harness/e2e.sh build            # dlabsos-server:e2e on both hosts, shipped to the VPS
plugins/DMarket/harness/e2e.sh up --fresh       # signer + ceremony + local nodes
plugins/DMarket/harness/e2e.sh run              # steps 0-7
plugins/DMarket/harness/e2e.sh step orders      # one step
plugins/DMarket/harness/e2e.sh teardown         # down -v on both hosts
```

Contexts come from `E2E_VPS_CTX`, `E2E_LOCAL_CTX`, `E2E_BUILD_CTX`; state and packs live in `/tmp/dm-e2e-state`.
Throwaway passphrases sit at the top of the script. `teardown` discards the volume, and with it every key: a container
machine-id lives on that volume, so a recreated node cannot unlock old envelopes.

## Not in the shell harness

- **Signed `assets` blobs.** The seller form takes product fields as JSON; it cannot attach a package zip, so images
  are not published in a run. Product `assets`, the blob pull and the sandboxed image route are covered by
  `crates/dlabs-http/tests/dmarket_plugin_test.rs`.
- **Root-share recovery.** Share export/import is a dry-run script (`harness/ceremony-dryrun.sh`), not a product path.
