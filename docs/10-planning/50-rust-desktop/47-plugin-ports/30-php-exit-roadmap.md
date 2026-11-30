# Roadmap: remove the last PHP

Order of work that takes DLabsOS from "core is Rust" to "no Laravel code left in any package we run". Tasks stay in their area files; this file owns only the sequence, the gates between waves and the exit check. Read it before picking the next PHP-to-Rust task.

## Exit check (definition of done)

The port is finished when all four commands print nothing, from the core root:

```bash
# 1. no PHP/Go/Python source in any package we run (test fixtures excepted)
for d in plugins/*/ widgets/*/; do git -C "$d" ls-files '*.php' '*.go' '*.py' 2>/dev/null | grep -v -E '^(Tests|tests)/(Fixtures|fixtures)/' | sed "s#^#$d#"; done
# 2. no manifest runs PHP (DWebEnv's php/php-fpm grants manage the user's web projects and are exempt)
grep -l -E 'artisan|"php"' plugins/*/manifest.json widgets/*/manifest.json | grep -v DWebEnv
# 3. folded and removed DMarket repos are gone from plugins/ (they are reference checkouts until W6)
ls -d plugins/DMarket{Issuance,Catalog,OrderApproval,ReleasePublishing,Reseller,ResellerAdmin} 2>/dev/null
# 4. no handler answers "not available in this build" for a feature upstream has
grep -rn 'not available in this build\|not ported' plugins/*/src
```

## Remaining PHP

| Where | What | Size | Owning tasks |
|---|---|---|---|
| `plugins/DMarket` (upstream core) | store operation phases A-H, storefront, submission, discovery, org and reseller modes | ~10.7k lines in `20e6192` plus S4.1-S4.16 | [40-dmarket](../46-upstream-sync/40-dmarket.md) |
| `DMarketGovernance` + Root half of `DMarketIssuance` | **ceremony ported as CLI** (root-keygen, seed-root-policy, cert-issue, cert-revoke); the UI is not ported | 1 977 + part of 4 874 lines | P2.1 |
| `DMarketOps` | **ported** to `plugins/DMarketOps` (review queue; see P2.2) | 1 060 lines | P2.2 |
| `DLicenseOrg` | **ported** to `plugins/DLicenseOrg` (all 17 routes; see P2.3) | 1 644 lines | P2.3 |
| `DMarketGoods` | **ported** to `plugins/DMarketGoods` (20 routes, search fan-out, orders, receipts; see P2.4) | 6 546 lines | P2.4 |
| Features ported packages still answer as missing | DCode task worker, Git page, Tasks redesign; DSpec fold, audits, DOCX; DProject shared-project proposals | see the area files | S5.x, S6.x, S7.x |

Line counts are non-test `*.php` in `../plugin-upstream/<Name>`.

## Decisions

- **The DMarket family follows upstream's consolidation target** (upstream `plugins/DMarket/docs/46-operator-package-consolidation.md`, copied into the Rust tree by S4.10): `DMarket` carries the seller engine, `DMarket Ops` reviews submissions, `DMarketGovernance` is the only package touching Root, `DMarketGoods` stays a separate vertical. Reason: upstream core `20e6192` already moved issuance, signing, store and release publishing into `plugins/DMarket`, so porting the old repos one-to-one would port the same logic twice.
- **Folded repos are not ported:** `DMarketCatalog`, `DMarketOrderApproval`, `DMarketReleasePublishing` and the store half of `DMarketIssuance` arrive through S4.11-S4.12 in `plugins/DMarket`. `DMarketReseller` and `DMarketResellerAdmin` are removed upstream until reseller delegation returns.
- **DMarketGoods is ported last**, after the app store runs end to end.
- **CLI wrappers are dropped, recovery commands stay:** an artisan command that wraps a workspace action is not ported; backup, restore, Root recovery export and the harness commands (`key:issue`, `catalog:catch-up`, `license:catch-up`) become `dlabs-server` subcommands or guest extensions.

## Waves

Each wave ends with something runnable in the dev app. A wave starts only when its gate holds.

| Wave | Tasks | Gate to start | Runnable at the end |
|---|---|---|---|
| W0 Platform | **Done:** manifest `jobs[]` with a second-tick scheduler and local-time cron; S7.4; S3.2-S3.6; P0.1 | - | met: DProject has no PHP, installing a package refreshes the running server, `dlabs-server p2p reload` reaches it |
| W1 DMarket foundation | **Done:** S4.1-S4.7, S4.6b (demo catalog), S4.11.A (store identity). **Blocked:** the two-node acceptance needs a *signed* catalog entry, and `CatalogPublishService` signs with an operational cert — so it needs P2.1 governance (ceremony + cert issue) and S4.11.B first. The acceptance therefore runs right after W3's P2.1 | S3.6 done, S4.11.A done | two dev nodes: publish a free offer, discover, order, approve, receive a license |
| W2 Store operation | **Done:** S4.11.A-G, S4.8 (buyer + seller storefront, org/reseller modes deferred to W4), S4.12, S4.13, S4.10's docs. **Left:** S4.11.H's residual items (delete folded store components — the copied tree has none; core gate prep is disabled until armed) | W1 | My store (Products, Orders, Keys), signed release publishing and license issuance inside DMarket |
| W3 Operator packages | **Done:** P2.1 (Root ceremony as CLI: root-keygen, seed-root-policy, cert-issue, cert-revoke) and P2.2 (`plugins/DMarketOps` review queue). The governance *UI* is not ported; upstream's is an insecure prototype behind a default-off flag | S4.11 | Root ceremony and a submission reviewed end to end |
| W4 Store modes | **Done:** S4.14 (directory, profile gate), S4.15 (member org client) with P2.3 (`plugins/DLicenseOrg`, all 17 routes), S4.16 (reseller: policy, counter-offer, dynamic quota, sales) | W2, W3 | store directory and profile gate; org member joins an org and gets a seat |
| W5 Proof and storefronts | **Done:** S4.9 (`harness/e2e.sh` + both composes, driven by `certs-export/import`), S4.10 (behavior docs + `90-e2e-harness.md`), S5.8, S9.1 (images in DCode/DSpec/DProject/DVault; the packer carries `public/`) | W4 | every package banner renders; the two-host harness run is still an owner action |
| W6 Goods | **Done:** P2.4 `plugins/DMarketGoods` (20 routes, eight tables, search fan-out, orders with the address only after `Accepted`, two-signature receipts and the local score) | W5 | listing, follow, order with encrypted address exchange between two nodes (pair test through the wasm host; a real two-node run rides on the W5 harness) |
| Exit | **Done:** Laravel sources removed from the ported repos (DMarketGoods `486eac5`, DMarketOps `d09d417`, DLicenseOrg `d905007`), folded reference checkouts deleted, all four checks print nothing (check 4 closed by the real fold gate in S6.3) | W6 | the four commands print nothing |

### Parallel track (no dependency on DMarket)

Run alongside W1-W4 when the DMarket track is blocked; each item is in its area file.

| Order | Tasks | Gate |
|---|---|---|
| 1 | S5.11 zoom in the status bar, S5.10 Git page | - |
| 2 | S5.1 + S5.2 DCode task worker | - |
| 3 | S5.13 Tasks redesign (closes S5.5, S5.7) | S5.2 |
| 4 | **Done:** DSpec fold gate + catch-up (`src/fold.rs`, `src/audit.rs`), S6.0 stubs (templates, returned files, bundle signing) and S6.4 (guard, DOCX, dialogs, docs) | guest job schedule (W0) |
| 5 | S6.2, S6.4 | fold; owner decision D13 |
| 6 | S7.1 shared projects, S7.2 | project sharing in DProject |
| 7 | S1.15 Liquid Glass | - |

## W0 detail

| Item | Change | Verify |
|---|---|---|
| S3.2, S3.3 | installs refresh the in-process runtime; `reload_listener` in `apps/server/src/p2p_cli.rs` reaches the running server instead of printing | install a `.dlpkg` from the CLI while the app runs; its routes answer without restart |
| S3.4-S3.6 | typed signer throttle, UnlockSignerDialog, free license transition and counterparty gate in `dlabs-commerce` | the tests each task names |
| P0.1 | GitHub repos for `DMarketOps` and `DMarketGoods` (the other five refused repos are folded or removed) | `gh repo view zenmz/<Name>` |

## W0 progress

| Item | State |
|---|---|
| Guest job schedule | done. `jobs[]` → `SchedulerService` → `core_jobs`, one pending row per occurrence; `timezone: "local"` makes a cron mean wall-clock time. Tests: `crates/dlabs-http/tests/package_job_schedule_test.rs`, `crates/dlabs-jobs/tests/scheduler_test.rs`. Documented in [`05-sdk.md`](../../../00-reference/50-workspace/05-sdk.md#scheduled-guest-jobs). |
| S7.4 due reminders | done. `plugins/DProject/src/reminders.rs`, migration `0004_due_reminders_key.sql`; `php` dropped from `capabilities.process`, the daemon block removed. |
| S7.5 notification inbox | done. `plugins/DProject/src/notices.rs` stores the five mailbox kinds idempotently and `/p2p/notices` drains them; test `notices_from_the_mailbox_are_kept_listed_and_drained`. |
| S3.2 | done. An unowned mailbox frame is not acked; `AppState::package_refresh` wakes the drain after a load; `PluginChanged` is published by the callers after the backend loaded. Tests: `dmarket_plugin_test.rs` (two new). |
| S3.3 | done. `POST /api/packages/reload` + `dlabs-server p2p reload` posting to it; `package install`/`uninstall` and `update rebuild` call it. Tests: `package_reload_test.rs`, `core_commands_test.rs`. |
| S3.4 | done. Typed `KeyVaultError::Throttled`; the guest capability maps wrong passphrase to `None` and the throttle to `Err`. |
| S3.5 | done. Both hunks are already in the kernel components. |
| S3.6 | done for core and the DMarket mirror; the free-offer flow itself is S4.6/S4.7. |
| P0.1 | done. `gh repo create` cleared its rate limit: `zenmz/DMarketOps` and `zenmz/DMarketGoods` exist, both checkouts on `dev` with `origin` and `github`. |

## Per-task rule

Every task follows [46-upstream-sync rules](../46-upstream-sync/README.md#rules-for-the-executing-agent) and [50-porting-playbook](../50-porting-playbook.md): measure first, port with the upstream tests, verify in the dev app, one commit per task, status updated in the area file in the same commit, push to `github` only, no tag.

## Open questions

- **D13:** DSpec audits between Rust nodes need `dcode.audit_repo` back or another audit path ([70-decisions-and-risks](../70-decisions-and-risks.md)); blocks S6.2.
- **License-forest feed in core:** S4.5 connect subscribes the catalog feed only until core has it.
- **Upstream drift:** the folded repos still receive commits upstream (26-27 Nov). Before closing S4.12, diff each folded repo's features against DMarket and add a task for anything not covered.

## Rejected alternatives

- **Port all ten DMarket repos one-to-one:** about 26.8k PHP lines, much of it logic `20e6192` already placed in DMarket core; two copies of issuance and release publishing would drift.
