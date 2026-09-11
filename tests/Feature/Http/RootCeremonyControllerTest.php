<?php

namespace Tests\Feature\Http;

use App\Licensing\Canonical;
use App\Licensing\Governance\AuthorityEvent;
use App\Licensing\Store\Models\StoredAuthorityEvent;
use App\Licensing\Store\RootPolicyResolver;
use App\Licensing\Store\StaticRootPolicyResolver;
use App\Models\Setting;
use App\Services\P2pService;
use DLabs\DMarketLicensingKit\Issuance\AuthorityEventBuilder;
use DLabs\DMarketLicensingKit\Issuance\Models\JournalEntry;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Mockery;
use Tests\Feature\Licensing\Concerns\BuildsLicenseFixtures;
use Tests\TestCase;

/**
 * Endpoint orkestrasi root ceremony (app/Plugins/DMarketAdmin/Http/Controllers/
 * RootCeremonyController.php) — draft/list/impor-signature/apply/cancel.
 * Signing SENDIRI tak diuji lewat HTTP (memang tak pernah ada endpoint utk
 * itu) — signature disiapkan test persis seperti operator via CLI
 * governance:root:sign-share (Canonical::sign atas signingBytes unsigned
 * event), lalu diimpor lewat endpoint sama seperti UI.
 */
class RootCeremonyControllerTest extends TestCase
{
    use BuildsLicenseFixtures;
    use RefreshDatabase;

    private const int ROOT_EPOCH = 1;

    private const array ROOT_SEEDS = [1, 2, 3];

    protected function setUp(): void
    {
        parent::setUp();

        $policy = $this->rootPolicy(self::ROOT_EPOCH, self::ROOT_SEEDS, threshold: 2);

        // RootCeremonyController inject RootPolicyStore (konkret, DB-backed)
        // langsung — seed Setting row supaya ->current() balikin fixture ini.
        Setting::updateOrCreate(['key' => 'licensing_root_policy'], ['value' => [
            'epoch' => self::ROOT_EPOCH,
            'root_keys' => $policy->rootKeys,
            'threshold' => $policy->threshold,
            'valid_from' => $policy->validFrom,
            'valid_until' => $policy->validUntil,
        ]]);

        // Service package (RootCeremonyDraft/Publisher dst) tetap lewat DI
        // interface RootPolicyResolver — rebind terpisah dari Setting di atas.
        $this->app->forgetInstance(RootPolicyResolver::class);
        $this->app->singleton(RootPolicyResolver::class, fn () => new StaticRootPolicyResolver([self::ROOT_EPOCH => $policy]));

        $p2pOk = Mockery::mock(P2pService::class);
        $p2pOk->shouldReceive('feedSubscribe')->andReturn(['ok' => true]);
        $p2pOk->shouldReceive('feedAppend')->andReturn(['ok' => true, 'event_id' => 'x', 'seq' => 1]);
        $this->app->instance(P2pService::class, $p2pOk);
    }

    private function draftCertRevoke(): array
    {
        return $this->postJson('/api/plugins/dmarket-governance/root/proposals', [
            'action' => AuthorityEvent::ACTION_CERT_REVOKE,
            'payload' => ['cert_id' => '#OSC-05', 'reason' => 'compromise'],
        ])->assertCreated()->json();
    }

    private function signatureFor(string $requestId, int $seed): array
    {
        $entry = JournalEntry::query()->findOrFail($requestId);
        $signingBytes = AuthorityEventBuilder::fromUnsignedPayload($entry->unsigned_payload['event'])->signingBytes();

        return ['key_id' => "r{$seed}", 'signature' => Canonical::sign($signingBytes, $this->seedHex($seed))];
    }

    public function test_happy_path_draft_import_signature_apply(): void
    {
        $created = $this->draftCertRevoke();
        $requestId = $created['request_id'];
        $this->assertSame('pending', $created['status']);
        $this->assertSame(0, count($created['collected_signatures']));

        $res1 = $this->postJson("/api/plugins/dmarket-governance/root/proposals/{$requestId}/signatures", $this->signatureFor($requestId, 1))
            ->assertOk()->json();
        $this->assertTrue($res1['signature_accepted']);
        $this->assertCount(1, $res1['collected_signatures']);

        $res2 = $this->postJson("/api/plugins/dmarket-governance/root/proposals/{$requestId}/signatures", $this->signatureFor($requestId, 2))
            ->assertOk()->json();
        $this->assertTrue($res2['signature_accepted']);
        $this->assertCount(2, $res2['collected_signatures']);

        $applied = $this->postJson("/api/plugins/dmarket-governance/root/proposals/{$requestId}/apply")
            ->assertOk()->json();

        $this->assertSame('published', $applied['proposal']['status']);

        $stored = StoredAuthorityEvent::query()->find($applied['event_hash']);
        $this->assertNotNull($stored);
        $this->assertSame(StoredAuthorityEvent::STATUS_VALID, $stored->status);
    }

    public function test_signature_invalid_tidak_menaikkan_count(): void
    {
        $created = $this->draftCertRevoke();
        $requestId = $created['request_id'];

        $res = $this->postJson("/api/plugins/dmarket-governance/root/proposals/{$requestId}/signatures", [
            'key_id' => 'r1',
            'signature' => bin2hex(random_bytes(64)),
        ])->assertStatus(422)->json();

        $this->assertFalse($res['signature_accepted']);
        $this->assertCount(0, $res['collected_signatures']);
    }

    public function test_apply_sebelum_threshold_ditolak_422(): void
    {
        $created = $this->draftCertRevoke();
        $requestId = $created['request_id'];

        $this->postJson("/api/plugins/dmarket-governance/root/proposals/{$requestId}/signatures", $this->signatureFor($requestId, 1))
            ->assertOk();

        $this->postJson("/api/plugins/dmarket-governance/root/proposals/{$requestId}/apply")
            ->assertStatus(422);

        $this->assertSame(0, StoredAuthorityEvent::query()->count());
    }

    public function test_draft_root_rotate_ditolak_422(): void
    {
        $this->postJson('/api/plugins/dmarket-governance/root/proposals', [
            'action' => AuthorityEvent::ACTION_ROOT_ROTATE,
            'payload' => ['from_epoch' => 1, 'to_epoch' => 2],
        ])->assertStatus(422);
    }

    public function test_draft_cert_issue_tanpa_root_signatures_ditolak_422(): void
    {
        $this->postJson('/api/plugins/dmarket-governance/root/proposals', [
            'action' => AuthorityEvent::ACTION_CERT_ISSUE,
            'payload' => ['cert_type' => 'operational-signer', 'cert' => ['holder_pubkey' => 'x']],
        ])->assertStatus(422);
    }

    public function test_cancel_proposal_published_ditolak_409(): void
    {
        $created = $this->draftCertRevoke();
        $requestId = $created['request_id'];

        $this->postJson("/api/plugins/dmarket-governance/root/proposals/{$requestId}/signatures", $this->signatureFor($requestId, 1));
        $this->postJson("/api/plugins/dmarket-governance/root/proposals/{$requestId}/signatures", $this->signatureFor($requestId, 2));
        $this->postJson("/api/plugins/dmarket-governance/root/proposals/{$requestId}/apply")->assertOk();

        $this->deleteJson("/api/plugins/dmarket-governance/root/proposals/{$requestId}")
            ->assertStatus(409);
    }

    public function test_cancel_proposal_pending_berhasil(): void
    {
        $created = $this->draftCertRevoke();

        $this->deleteJson("/api/plugins/dmarket-governance/root/proposals/{$created['request_id']}")
            ->assertStatus(204);

        $this->getJson("/api/plugins/dmarket-governance/root/proposals/{$created['request_id']}")
            ->assertStatus(404);
    }

    public function test_index_list_proposal(): void
    {
        $this->draftCertRevoke();
        $this->draftCertRevoke();

        $this->getJson('/api/plugins/dmarket-governance/root/proposals')
            ->assertOk()
            ->assertJsonCount(2, 'proposals');
    }
}
