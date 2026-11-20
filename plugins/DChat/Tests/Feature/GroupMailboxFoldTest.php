<?php

namespace App\Plugins\DChat\Tests\Feature;

use App\Events\P2pInboundEvent;
use App\Plugins\DChat\Listeners\GroupMailboxFoldListener;
use App\Plugins\DChat\Models\ChatGroup;
use App\Plugins\DChat\Support\DChatMailbox;
use App\Services\P2pService;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Mockery;
use Tests\TestCase;

class GroupMailboxFoldTest extends TestCase
{
    use RefreshDatabase;

    private const ME = 'd5fec45e2297112ea7db2a104514463581055c511c9f137a70d801182424b49c';

    private const ANI = '00efff8fa6d092cc0cb9a2d6d066f1083549f115c429362cf0c3bfd518c4788e';

    private const ASING = '9999999999999999999999999999999999999999999999999999999999999999';

    private const TOPIC = '1111111111111111111111111111111111111111111111111111111111111111';

    private const K0 = 'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa';

    private const K1 = 'bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb';

    protected function setUp(): void
    {
        parent::setUp();

        ChatGroup::create([
            'owner_endpoint_id' => self::ME, 'topic' => self::TOPIC, 'gid' => 'g-1', 'title' => 'Tim',
            'members' => [self::ANI], 'keys' => [['hex' => self::K1, 'epoch' => 1], ['hex' => self::K0, 'epoch' => 0]],
        ]);
    }

    private function frame(array $payload, string $sender = self::ANI, string $type = DChatMailbox::TYPE_GROUP_MSG): P2pInboundEvent
    {
        return new P2pInboundEvent([
            'type' => 'mailbox',
            'app' => DChatMailbox::APP,
            'msg_type' => $type,
            'id' => 'x',
            'payload' => json_encode($payload),
            'sender' => $sender,
        ]);
    }

    private function p2p(): Mockery\MockInterface
    {
        $m = Mockery::mock(P2pService::class);
        $m->shouldReceive('endpointId')->andReturn(self::ME);

        return $m;
    }

    private function handle(P2pService $p2p, P2pInboundEvent $e): void
    {
        (new GroupMailboxFoldListener($p2p))->handle($e);
    }

    public function test_pesan_dari_anggota_ditulis_dengan_kunci_terbaru_terdaftar_terakhir(): void
    {
        $p2p = $this->p2p();
        $order = [];
        $p2p->shouldReceive('setDocKeyHex')->twice()->andReturnUsing(function ($t, $k) use (&$order) {
            $order[] = $k;
        });
        $p2p->shouldReceive('docPut')->once()->with(self::TOPIC, 'msg:'.self::ANI.':123', [
            'text' => 'halo', 'replyTo' => null, 'origin' => 'human',
        ]);

        $this->handle($p2p, $this->frame(['topic' => self::TOPIC, 'author' => self::ANI, 'ts' => 123, 'text' => 'halo']));

        $this->assertSame([self::K0, self::K1], $order);
    }

    public function test_pengirim_yang_bukan_penulis_ditolak(): void
    {
        $p2p = $this->p2p();
        $p2p->shouldNotReceive('docPut');

        $this->handle($p2p, $this->frame(['topic' => self::TOPIC, 'author' => self::ANI, 'ts' => 1, 'text' => 'palsu'], self::ASING));
    }

    public function test_bukan_anggota_ditolak(): void
    {
        $p2p = $this->p2p();
        $p2p->shouldNotReceive('docPut');

        $this->handle($p2p, $this->frame(['topic' => self::TOPIC, 'author' => self::ASING, 'ts' => 1, 'text' => 'x'], self::ASING));
    }

    public function test_grup_yang_tidak_dikenal_diabaikan(): void
    {
        $p2p = $this->p2p();
        $p2p->shouldNotReceive('docPut');

        $this->handle($p2p, $this->frame(['topic' => str_repeat('2', 64), 'author' => self::ANI, 'ts' => 1, 'text' => 'x']));
    }

    public function test_pesan_1_1_tidak_disentuh(): void
    {
        $p2p = $this->p2p();
        $p2p->shouldNotReceive('docPut');

        $this->handle($p2p, $this->frame(['topic' => self::TOPIC, 'author' => self::ANI, 'ts' => 1, 'text' => 'x'], self::ANI, 'msg'));
    }

    public function test_gagal_daftar_kunci_tidak_menulis_plaintext(): void
    {
        $p2p = $this->p2p();
        $p2p->shouldReceive('setDocKeyHex')->andThrow(new \RuntimeException('daemon mati'));
        $p2p->shouldNotReceive('docPut');

        $this->handle($p2p, $this->frame(['topic' => self::TOPIC, 'author' => self::ANI, 'ts' => 1, 'text' => 'x']));
    }

    public function test_pesan_sistem_dan_file_dibentuk_sama_dengan_pengirim(): void
    {
        $p2p = $this->p2p();
        $p2p->shouldReceive('setDocKeyHex');
        $p2p->shouldReceive('docPut')->once()->with(self::TOPIC, 'msg:'.self::ANI.':5', [
            'text' => '🚪 keluar dari grup', 'sys' => ['type' => 'leave', 'members' => []], 'origin' => 'human',
        ]);
        $this->handle($p2p, $this->frame(['topic' => self::TOPIC, 'author' => self::ANI, 'ts' => 5, 'text' => '🚪 keluar dari grup', 'sys' => ['type' => 'leave', 'members' => []]]));

        $p2p2 = $this->p2p();
        $p2p2->shouldReceive('setDocKeyHex');
        $file = ['id' => str_repeat('c', 64), 'name' => 'a.png', 'size' => 3];
        $p2p2->shouldReceive('docPut')->once()->with(self::TOPIC, 'msg:'.self::ANI.':6', ['file' => $file, 'origin' => 'human']);
        $p2p2->shouldReceive('blobHas')->andReturn(false);
        $p2p2->shouldReceive('blobPull')->once()->with(self::ANI, $file['id'])->andReturn(true);
        $this->handle($p2p2, $this->frame(['topic' => self::TOPIC, 'author' => self::ANI, 'ts' => 6, 'file' => $file]));
    }
}
