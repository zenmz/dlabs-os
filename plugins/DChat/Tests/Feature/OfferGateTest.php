<?php

namespace App\Plugins\DChat\Tests\Feature;

use App\Events\P2pInboundEvent;
use App\Plugins\DChat\Jobs\InstallPushedPackageJob;
use App\Plugins\DChat\Models\AutoSender;
use App\Plugins\DChat\Models\PackageJob;
use App\Plugins\DChat\Support\DChatMailbox;
use App\Plugins\DChat\Support\PackageOffer;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Illuminate\Support\Carbon;
use Illuminate\Support\Facades\Http;
use Illuminate\Support\Facades\Queue;
use Tests\TestCase;

/** After durable permissions were revoked, no mailbox frame may install anything; `install-request` only creates an `offered` row. */
class OfferGateTest extends TestCase
{
    use RefreshDatabase;

    private const PEER = 'd5fec45e2297112ea7db2a104514463581055c511c9f137a70d801182424b49c';

    private const ASING = '00efff8fa6d092cc0cb9a2d6d066f1083549f115c429362cf0c3bfd518c4788e';

    protected function setUp(): void
    {
        parent::setUp();

        Http::preventStrayRequests();
        Http::fake(['*' => Http::response(['ok' => true])]);
        Queue::fake();
    }

    private function frame(string $sender, string $type, array $body, string $id = 'x'): P2pInboundEvent
    {
        return new P2pInboundEvent([
            'type' => 'mailbox',
            'app' => DChatMailbox::APP,
            'msg_type' => $type,
            'id' => $id,
            'payload' => json_encode($body),
            'sender' => $sender,
        ]);
    }

    private function legacyFrame(string $sender, string $type, array $body): P2pInboundEvent
    {
        return new P2pInboundEvent([
            'type' => 'mailbox',
            'app' => DChatMailbox::LEGACY_APP,
            'msg_type' => $type,
            'id' => 'lama',
            'payload' => json_encode($body),
            'sender' => $sender,
        ]);
    }

    private function body(string $jobId = 'JOB-1'): array
    {
        return [
            'job_id' => $jobId,
            'slug' => 'dkit',
            'type' => 'plugin',
            'name' => 'DKit',
            'version' => '1.0.0',
            'sha256' => str_repeat('ab', 32),
            'size' => 2048,
        ];
    }

    private function offer(string $sender = self::PEER, string $jobId = 'JOB-1'): void
    {
        event($this->frame($sender, DChatMailbox::TYPE_INSTALL_REQUEST, $this->body($jobId)));
    }

    public function test_incoming_offer_installs_nothing(): void
    {
        $this->offer();

        $job = PackageJob::firstWhere('job_id', 'JOB-1');

        $this->assertNotNull($job);
        $this->assertSame(PackageJob::STATE_OFFERED, $job->state);
        $this->assertSame(PackageJob::DIRECTION_INBOUND, $job->direction);
        Queue::assertNothingPushed();
    }

    /** Even an unknown sender can only offer; the decision is what gates. */
    public function test_unknown_sender_can_still_only_offer(): void
    {
        event($this->frame(self::ASING, DChatMailbox::TYPE_INSTALL_REQUEST, $this->body('JOB-ASING')));

        $this->assertSame(PackageJob::STATE_OFFERED, PackageJob::firstWhere('job_id', 'JOB-ASING')->state);
        Queue::assertNothingPushed();
    }

    /** `install-ready` without a decision on this machine is a shortcut; it must dead-end. */
    public function test_install_ready_without_decision_does_not_install(): void
    {
        $this->offer();

        event($this->frame(self::PEER, DChatMailbox::TYPE_INSTALL_READY, ['job_id' => 'JOB-1']));

        Queue::assertNothingPushed();
        $this->assertSame(PackageJob::STATE_OFFERED, PackageJob::firstWhere('job_id', 'JOB-1')->state);
    }

    public function test_accept_then_install_ready_queues_install(): void
    {
        $this->offer();

        $this->postJson('/api/plugins/dchat/jobs/JOB-1/accept')->assertOk();
        $this->assertSame(PackageJob::STATE_ACCEPTED, PackageJob::firstWhere('job_id', 'JOB-1')->state);
        Queue::assertNothingPushed();

        event($this->frame(self::PEER, DChatMailbox::TYPE_INSTALL_READY, ['job_id' => 'JOB-1']));

        Queue::assertPushed(InstallPushedPackageJob::class);
    }

    /** `install-ready` from another endpoint must not move a different peer's transfer. */
    public function test_install_ready_from_other_endpoint_is_ignored(): void
    {
        $this->offer();
        $this->postJson('/api/plugins/dchat/jobs/JOB-1/accept')->assertOk();

        event($this->frame(self::ASING, DChatMailbox::TYPE_INSTALL_READY, ['job_id' => 'JOB-1']));

        Queue::assertNothingPushed();
    }

    public function test_decline_marks_declined_and_cannot_be_decided_again(): void
    {
        $this->offer();

        $this->postJson('/api/plugins/dchat/jobs/JOB-1/decline')->assertOk();
        $this->assertSame(PackageJob::STATE_DECLINED, PackageJob::firstWhere('job_id', 'JOB-1')->state);

        $this->postJson('/api/plugins/dchat/jobs/JOB-1/accept')
            ->assertStatus(422)
            ->assertJsonPath('key', 'dchat::errors.offer_not_pending');

        Queue::assertNothingPushed();
    }

    public function test_expired_offer_cannot_be_accepted(): void
    {
        $this->offer();

        PackageJob::firstWhere('job_id', 'JOB-1')
            ->forceFill(['offer_expires_at' => Carbon::now()->subDay()])->save();

        $this->postJson('/api/plugins/dchat/jobs/JOB-1/accept')
            ->assertStatus(422)
            ->assertJsonPath('key', 'dchat::errors.offer_expired');

        $this->assertSame(PackageJob::STATE_EXPIRED, PackageJob::firstWhere('job_id', 'JOB-1')->state);
    }

    public function test_per_sender_offer_cap_rejects_with_reason(): void
    {
        for ($i = 0; $i <= PackageOffer::MAX_PENDING_PER_SENDER; $i++) {
            $this->offer(jobId: 'JOB-'.$i);
        }

        // The (n+1)th never becomes a row.
        $this->assertSame(
            PackageOffer::MAX_PENDING_PER_SENDER,
            PackageJob::where('state', PackageJob::STATE_OFFERED)->count(),
        );

        // And REPLIED with a decline, not dropped: an unnotified sender hangs in `offered` forever.
        Http::assertSent(fn ($request) => str_contains((string) $request->body(), 'install-decline'));
    }

    /** Trusted sender = the only no-click path, and only from this machine. */
    public function test_trusted_sender_is_accepted_immediately(): void
    {
        AutoSender::create(['endpoint_id' => self::PEER, 'enabled_at' => now()]);

        $this->offer();

        $this->assertSame(PackageJob::STATE_ACCEPTED, PackageJob::firstWhere('job_id', 'JOB-1')->state);
    }

    public function test_old_adoption_frame_is_declined_not_ignored(): void
    {
        event($this->legacyFrame(self::PEER, 'adopt-request', []));

        Http::assertSent(fn ($request) => str_contains((string) $request->body(), 'adopt-response'));
    }

    /** A peer not yet updated still uses the old app; it must get a decline and no row, since that protocol is no longer served. */
    public function test_offer_on_old_app_is_declined_and_not_recorded(): void
    {
        event($this->legacyFrame(self::PEER, DChatMailbox::TYPE_INSTALL_REQUEST, $this->body()));

        $this->assertSame(0, PackageJob::count());
        Http::assertSent(fn ($request) => str_contains((string) $request->body(), 'install-decline'));
    }

    public function test_non_hex_sha256_is_rejected_before_anything_is_recorded(): void
    {
        event($this->frame(self::PEER, DChatMailbox::TYPE_INSTALL_REQUEST, [
            ...$this->body(),
            'sha256' => 'bukan-hex',
        ]));

        $this->assertSame(0, PackageJob::count());
    }

    public function test_other_app_frame_is_passed_through(): void
    {
        event(new P2pInboundEvent([
            'type' => 'mailbox',
            'app' => 'dmarket',
            'msg_type' => DChatMailbox::TYPE_INSTALL_REQUEST,
            'payload' => json_encode($this->body()),
            'sender' => self::PEER,
        ]));

        $this->assertSame(0, PackageJob::count());
    }
}
