# DMarket Governance

Panel Root Council (2-of-3): bootstrap `RootPolicy`, ceremony draft/sign/apply
(cert-issue/cert-revoke/cascade-revoke), daftar cert aktif. Dipecah dari
`DMarketAdmin` — alasannya ADR-337
([`docs/ADR.md`](../../docs/ADR.md)).

## Boundary keamanan

Root private key **tak pernah** masuk browser/server. Endpoint di sini hanya
mengorkestrasi (draft proposal, impor signature share, apply setelah
threshold) — signing sungguhan selalu lewat command CLI offline
(`governance:root:draft`, `governance:root:sign-share`,
`governance:root:aggregate-publish`, `governance:cert-issue`,
`governance:cert:sign-struct`, `governance:cert:aggregate-struct`).

## Struktur

```
plugins/DMarketGovernance/
├── manifest.json
├── README.md
├── routes.php
├── DMarketGovernanceServiceProvider.php
├── Http/Controllers/
│   ├── RootBootstrapController.php
│   └── RootCeremonyController.php
└── Console/Commands/
    ├── GovernanceRootDraftCommand.php
    ├── GovernanceRootSignShareCommand.php
    ├── GovernanceRootAggregatePublishCommand.php
    ├── GovernanceCertIssueCommand.php
    ├── GovernanceCertSignStructCommand.php
    └── GovernanceCertAggregateStructCommand.php

plugins/DMarketGovernance/frontend/
├── main.js
├── context.js
├── App.svelte
├── store/governance.svelte.js
└── components/
    ├── RootBootstrap.svelte
    ├── RootOperations.svelte
    ├── CeremonyDetail.svelte
    ├── ProposalForm.svelte
    └── ImportSignatureDialog.svelte
```

Tidak ada migration/model sendiri — semua tabel & mesin penerbitan generik
dipegang `packages/dmarket-licensing-kit` (dipasang lewat
`bootstrap/providers.php`, di luar `PluginManager`).
