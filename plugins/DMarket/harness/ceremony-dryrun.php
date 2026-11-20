<?php

// Throwaway root-ceremony dry-run through production classes; P2P broadcast is stubbed (no p2pd in this image).

require __DIR__.'/../../vendor/autoload.php';

use App\Licensing\Cert\RootPolicy;
use App\Licensing\DomainSeparation;
use App\Licensing\Store\Models\StoredAuthorityEvent;
use App\Services\P2pService;
use DLabs\DMarketLicensingKit\Issuance\AuthorityEventBuilder;
use DLabs\DMarketLicensingKit\Issuance\RootCeremonyDraft;
use DLabs\DMarketLicensingKit\Issuance\RootCeremonyPublisher;
use DLabs\DMarketLicensingKit\KeyVault\RootCeremonyAggregator;
use DLabs\DMarketLicensingKit\KeyVault\RootShareEnvelope;
use DLabs\DMarketLicensingKit\KeyVault\Support\KeyVaultPaths;
use Illuminate\Contracts\Console\Kernel;

$app = require __DIR__.'/../../bootstrap/app.php';
$app->make(Kernel::class)->bootstrap();

function step(string $label): void
{
    fwrite(STDOUT, "\n== {$label} ==\n");
}

function ok(string $msg): void
{
    fwrite(STDOUT, "  [OK] {$msg}\n");
}

function fail(string $msg): never
{
    fwrite(STDERR, "  [FAIL] {$msg}\n");
    exit(1);
}

$app->instance(P2pService::class, new class extends P2pService
{
    public function feedAppend(string $feedId, string $app, array $payload, array $refs = []): array
    {
        return ['ok' => true, 'event_id' => 'dryrun', 'seq' => 1];
    }
});

step('1/6 Generate root share holder A/B/C (offline, threshold 2-of-3)');
$holders = ['A', 'B', 'C'];
$pubkeys = [];
$unlocked = [];
foreach ($holders as $h) {
    $passphrase = "dryrun-root-ceremony-holder-{$h}-2026";
    $recovery = bin2hex(random_bytes(32));
    $share = new RootShareEnvelope(DomainSeparation::NETWORK_ID, KeyVaultPaths::rootShare($h));
    $envelope = $share->generate($passphrase, $recovery);
    $pubkeys[$h] = $envelope->publicKeyHex;
    $unlocked[$h] = $share->open($passphrase, $recovery, time());
    ok("holder {$h} -> pubkey ".substr($pubkeys[$h], 0, 16).'…');
}

step('2/6 Build dry-run RootPolicy (runtime only — does NOT write config/licensing.php)');
$rootKeys = [];
foreach ($pubkeys as $h => $pubkey) {
    $rootKeys[] = ['key_id' => $h, 'pubkey' => $pubkey];
}
config(['licensing.root_policy' => [
    'epoch' => 1,
    'threshold' => 2,
    'valid_from' => 0,
    'valid_until' => null,
    'root_keys' => $rootKeys,
]]);
$cfg = config('licensing.root_policy');
$policy = new RootPolicy(
    networkId: DomainSeparation::NETWORK_ID,
    epoch: $cfg['epoch'],
    rootKeys: $cfg['root_keys'],
    threshold: $cfg['threshold'],
    validFrom: $cfg['valid_from'],
    validUntil: $cfg['valid_until'],
);
ok('epoch 1, threshold 2-of-3, root_keys = '.count($policy->rootKeys));

step('3/6 Draft AuthorityEvent cert-revoke root-authored (unsigned)');
$requestId = 'dryrun-'.bin2hex(random_bytes(6));
$entry = $app->make(RootCeremonyDraft::class)->draft(
    'cert-revoke',
    ['cert_id' => '#DRYRUN-01', 'reason' => 'dry-run ceremony smoke test'],
    $requestId,
);
ok("request_id={$entry->request_id} event_hash={$entry->event_hash}");

step('4/6 Sign via 2 independent holders (A, B) — each holder simulated offline');
$unsigned = AuthorityEventBuilder::fromUnsignedPayload($entry->unsigned_payload['event']);
$signingBytes = $unsigned->signingBytes();
$signatures = [];
foreach (['A', 'B'] as $h) {
    $signatures[] = ['key_id' => $h, 'signature' => $unlocked[$h]->sign($signingBytes)];
    ok("holder {$h} sign OK");
}

step('5/6 Aggregate + verify signature (RootCeremonyAggregator::aggregate)');
$aggregated = RootCeremonyAggregator::aggregate($signatures, $policy->rootKeys, $signingBytes);
if (count($aggregated) < $policy->threshold) {
    fail('signature valid ('.count($aggregated).') < threshold ('.$policy->threshold.') — check crypto/policy.');
}
ok(count($aggregated)." signature valid & unik (threshold {$policy->threshold})");

step('6/6 Publish — local ingest (AuthorityIngestPipeline) + broadcast p2p [stub]');
$event = $app->make(RootCeremonyPublisher::class)->publish($requestId, $aggregated, $policy);
ok("published — event_id={$event->eventId} event_hash={$event->eventHash()}");

$stored = StoredAuthorityEvent::query()->find($event->eventHash());
if ($stored === null || $stored->status !== StoredAuthorityEvent::STATUS_VALID) {
    fail('event not found or status not valid in local store after publish.');
}
ok('StoredAuthorityEvent status = '.$stored->status);

fwrite(STDOUT, "\n=== DRY RUN OK — generate share -> draft -> sign x2 -> aggregate -> publish -> local ingest, all via production code; throwaway key material dies with this container. ===\n");
