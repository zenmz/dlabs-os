<?php

namespace App\Plugins\DNode\Tests\Feature;

use App\Events\P2pInboundEvent;
use App\Plugins\DNode\Jobs\InstallPushedPackageJob;
use App\Plugins\DNode\Models\AutoSender;
use App\Plugins\DNode\Models\PushJob;
use App\Plugins\DNode\Support\DNodeMailbox;
use App\Plugins\DNode\Support\PackageOffer;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Illuminate\Support\Carbon;
use Illuminate\Support\Facades\Http;
use Illuminate\Support\Facades\Queue;
use Tests\TestCase;

/**
 * Gerbang pemasangan sesudah izin tahan lama dicabut: tak satu pun frame mailbox boleh
 * memasang apa pun. Yang paling jauh dilakukan `install-request` adalah melahirkan baris
 * `offered`; byte baru bergerak sesudah keputusan, dan pemasangan sesudah byte tiba.
 */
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
            'app' => DNodeMailbox::APP,
            'msg_type' => $type,
            'id' => $id,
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
        event($this->frame($sender, DNodeMailbox::TYPE_INSTALL_REQUEST, $this->body($jobId)));
    }

    public function test_tawaran_masuk_tidak_memasang_apa_pun(): void
    {
        $this->offer();

        $job = PushJob::firstWhere('job_id', 'JOB-1');

        $this->assertNotNull($job);
        $this->assertSame(PushJob::STATE_OFFERED, $job->state);
        $this->assertSame(PushJob::DIRECTION_INBOUND, $job->direction);
        Queue::assertNothingPushed();
    }

    /** Pengirim yang tak dikenal pun cuma bisa menawarkan — yang menahan adalah keputusannya. */
    public function test_pengirim_asing_tetap_hanya_bisa_menawarkan(): void
    {
        event($this->frame(self::ASING, DNodeMailbox::TYPE_INSTALL_REQUEST, $this->body('JOB-ASING')));

        $this->assertSame(PushJob::STATE_OFFERED, PushJob::firstWhere('job_id', 'JOB-ASING')->state);
        Queue::assertNothingPushed();
    }

    /** `install-ready` tanpa keputusan di mesin ini adalah jalan pintas — harus buntu. */
    public function test_install_ready_tanpa_keputusan_tidak_memasang(): void
    {
        $this->offer();

        event($this->frame(self::PEER, DNodeMailbox::TYPE_INSTALL_READY, ['job_id' => 'JOB-1']));

        Queue::assertNothingPushed();
        $this->assertSame(PushJob::STATE_OFFERED, PushJob::firstWhere('job_id', 'JOB-1')->state);
    }

    public function test_terima_lalu_install_ready_baru_mengantrekan_pemasangan(): void
    {
        $this->offer();

        $this->postJson('/api/plugins/dnode/jobs/JOB-1/accept')->assertOk();
        $this->assertSame(PushJob::STATE_ACCEPTED, PushJob::firstWhere('job_id', 'JOB-1')->state);
        Queue::assertNothingPushed();

        event($this->frame(self::PEER, DNodeMailbox::TYPE_INSTALL_READY, ['job_id' => 'JOB-1']));

        Queue::assertPushed(InstallPushedPackageJob::class);
    }

    /** `install-ready` dari endpoint lain tak boleh menggerakkan kiriman milik peer lain. */
    public function test_install_ready_dari_endpoint_lain_diabaikan(): void
    {
        $this->offer();
        $this->postJson('/api/plugins/dnode/jobs/JOB-1/accept')->assertOk();

        event($this->frame(self::ASING, DNodeMailbox::TYPE_INSTALL_READY, ['job_id' => 'JOB-1']));

        Queue::assertNothingPushed();
    }

    public function test_tolak_menandai_ditolak_dan_tak_bisa_diputuskan_lagi(): void
    {
        $this->offer();

        $this->postJson('/api/plugins/dnode/jobs/JOB-1/decline')->assertOk();
        $this->assertSame(PushJob::STATE_DECLINED, PushJob::firstWhere('job_id', 'JOB-1')->state);

        $this->postJson('/api/plugins/dnode/jobs/JOB-1/accept')
            ->assertStatus(422)
            ->assertJsonPath('key', 'dnode::errors.offer_not_pending');

        Queue::assertNothingPushed();
    }

    public function test_tawaran_kedaluwarsa_tak_bisa_diterima(): void
    {
        $this->offer();

        PushJob::firstWhere('job_id', 'JOB-1')
            ->forceFill(['offer_expires_at' => Carbon::now()->subDay()])->save();

        $this->postJson('/api/plugins/dnode/jobs/JOB-1/accept')
            ->assertStatus(422)
            ->assertJsonPath('key', 'dnode::errors.offer_expired');

        $this->assertSame(PushJob::STATE_EXPIRED, PushJob::firstWhere('job_id', 'JOB-1')->state);
    }

    public function test_plafon_tawaran_per_pengirim_ditolak_dengan_alasan(): void
    {
        for ($i = 0; $i <= PackageOffer::MAX_PENDING_PER_SENDER; $i++) {
            $this->offer(jobId: 'JOB-'.$i);
        }

        // Yang ke-(n+1) tak pernah jadi baris.
        $this->assertSame(
            PackageOffer::MAX_PENDING_PER_SENDER,
            PushJob::where('state', PushJob::STATE_OFFERED)->count(),
        );

        // Dan DIBALAS penolakan, bukan dibuang diam-diam: pengirim yang tak dikabari
        // akan menggantung di `offered` selamanya.
        Http::assertSent(fn ($request) => str_contains((string) $request->body(), 'install-decline'));
    }

    /** Pengirim tepercaya = satu-satunya jalan tanpa klik, dan hanya dari mesin ini. */
    public function test_pengirim_tepercaya_langsung_diterima(): void
    {
        AutoSender::create(['endpoint_id' => self::PEER, 'enabled_at' => now()]);

        $this->offer();

        $this->assertSame(PushJob::STATE_ACCEPTED, PushJob::firstWhere('job_id', 'JOB-1')->state);
    }

    public function test_frame_adopsi_lama_dibalas_penolakan_bukan_didiamkan(): void
    {
        event($this->frame(self::PEER, 'adopt-request', []));

        Http::assertSent(fn ($request) => str_contains((string) $request->body(), 'adopt-response'));
    }

    public function test_sha256_yang_bukan_hex_ditolak_sebelum_apa_pun_dicatat(): void
    {
        event($this->frame(self::PEER, DNodeMailbox::TYPE_INSTALL_REQUEST, [
            ...$this->body(),
            'sha256' => 'bukan-hex',
        ]));

        $this->assertSame(0, PushJob::count());
    }

    public function test_frame_app_lain_dilewatkan(): void
    {
        event(new P2pInboundEvent([
            'type' => 'mailbox',
            'app' => 'dchat',
            'msg_type' => DNodeMailbox::TYPE_INSTALL_REQUEST,
            'payload' => json_encode($this->body()),
            'sender' => self::PEER,
        ]));

        $this->assertSame(0, PushJob::count());
    }
}
