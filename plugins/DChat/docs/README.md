# DChat manual QA

YAML artifacts of manual browser testing (not Pest results). Read to reuse the scenario checklist or record a finding.

| Kind | File | Nature |
|---|---|---|
| Scenario checklist | [`dchat-test-scenarios.yml`](dchat-test-scenarios.yml) | Evergreen, edited in place. Connectivity/lifecycle matrix (online, offline, browser closed, relay, group, edge) with `expected` + `must_not` |
| Findings | `YYYYMMDD-short-topic.yml` | Snapshot of bugs from one test session |

`known-gap` scenarios point to a finding `id`; findings may point back to a scenario `id`.

## Conventions

- One findings file per session, prefix `YYYYMMDD-`; a re-test on another day is a new file. Editable while the session runs, frozen after.
- Scenario schema: `id`, category, title, preconditions, steps, expected, must-not, `status` (`ok`/`known-gap`/`belum-diuji`), bug ref, notes. Key names in the file may still be Indonesian; check them before grepping.
- Finding entry:
  ```yaml
  bugs:
    - id: short-topic-01        # unique within file
      judul: "One-line summary"
      deskripsi: "Symptom"
      langkah_reproduksi: ["Step 1", "Step 2"]
      environment: "e.g. Peer-A local vs Peer-C VPS"
      severity: low | medium | high | critical
      status: open | fixed | wontfix | needs-triage
      catatan: "optional"
  ```
- To schedule a bug as work, move its summary to `.dlabs/handovers/pending-work.yml`; these files are notes, not a tracker.

## Analysis and design documents

- [`20261120-dchat-optimization-and-features.md`](20261120-dchat-optimization-and-features.md) — DChat optimizations and features in general, including the owner's notes N1–N6.
- [`20261120-dchat-group-chat-analysis.md`](20261120-dchat-group-chat-analysis.md) — group chat analysis and the WhatsApp-style status model.
- [`20261123-dchat-delete-for-everyone.md`](20261123-dchat-delete-for-everyone.md) — deleting a message for everyone (F2): built, not yet tested between nodes.
- [`20261123-dchat-search-all-conversations.md`](20261123-dchat-search-all-conversations.md) — searching messages across all conversations (F5): built.
- [`20261123-dchat-unread-after-reload.md`](20261123-dchat-unread-after-reload.md) — unread counts rebuilt from own read receipts after a reload.
- [`20261123-dchat-forward-message.md`](20261123-dchat-forward-message.md) — forwarding a message or file (F4): built, not yet tested between two nodes.
- [`20261123-dchat-new-message-notifications.md`](20261123-dchat-new-message-notifications.md) — OS notification and tone for new messages (phase 1, browser); phase 2 (no open tab) not started.
- [`20261120-group-design-phase-3-4.md`](20261120-group-design-phase-3-4.md) — design for groups on the node, admins, group mailbox, leaving, name and photo; §8 lists what was built and the combined test steps.
