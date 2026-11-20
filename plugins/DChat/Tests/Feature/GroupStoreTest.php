<?php

namespace App\Plugins\DChat\Tests\Feature;

use App\Plugins\DChat\Models\ChatGroup;
use App\Services\P2pService;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Illuminate\Support\Facades\DB;
use RuntimeException;
use Tests\TestCase;

class GroupStoreTest extends TestCase
{
    use RefreshDatabase;

    private const ME = 'd5fec45e2297112ea7db2a104514463581055c511c9f137a70d801182424b49c';

    private const PEER = '00efff8fa6d092cc0cb9a2d6d066f1083549f115c429362cf0c3bfd518c4788e';

    private const TOPIC = '1111111111111111111111111111111111111111111111111111111111111111';

    private const K0 = 'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa';

    private const K1 = 'bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb';

    private function asNode(string $id = self::ME): void
    {
        $this->mock(P2pService::class, fn ($m) => $m->shouldReceive('endpointId')->andReturn($id));
    }

    private function payload(array $over = []): array
    {
        return array_merge([
            'id' => 'g-111111111111',
            'title' => 'Tim Rilis',
            'members' => [self::PEER],
            'keys' => [['hex' => self::K0, 'epoch' => 0]],
            'createdAt' => 1000,
            'updatedAt' => 2000,
        ], $over);
    }

    public function test_group_round_trips_through_store(): void
    {
        $this->asNode();

        $this->putJson('/api/plugins/dchat/groups/'.self::TOPIC, $this->payload())->assertOk();

        $this->getJson('/api/plugins/dchat/groups')->assertOk()
            ->assertJsonPath('groups.0.topic', self::TOPIC)
            ->assertJsonPath('groups.0.title', 'Tim Rilis')
            ->assertJsonPath('groups.0.members', [self::PEER])
            ->assertJsonPath('groups.0.keyHex', self::K0)
            ->assertJsonPath('groups.0.updatedAt', 2000);
    }

    public function test_key_is_not_stored_plain_in_database(): void
    {
        $this->asNode();
        $this->putJson('/api/plugins/dchat/groups/'.self::TOPIC, $this->payload())->assertOk();

        $raw = (string) DB::table('dchat_groups')->value('keys');

        $this->assertStringNotContainsString(self::K0, $raw);
    }

    public function test_keys_merge_and_stale_data_does_not_overwrite_newer(): void
    {
        $this->asNode();
        $this->putJson('/api/plugins/dchat/groups/'.self::TOPIC, $this->payload([
            'title' => 'Nama Baru',
            'keys' => [['hex' => self::K1, 'epoch' => 1]],
            'updatedAt' => 5000,
        ]))->assertOk();

        $this->putJson('/api/plugins/dchat/groups/'.self::TOPIC, $this->payload([
            'title' => 'Nama Lama',
            'updatedAt' => 3000,
        ]))->assertOk()
            ->assertJsonPath('group.title', 'Nama Baru')
            ->assertJsonPath('group.keyHex', self::K1)
            ->assertJsonPath('group.keys.1.hex', self::K0);
    }

    public function test_admin_list_is_stored(): void
    {
        $this->asNode();

        $this->putJson('/api/plugins/dchat/groups/'.self::TOPIC, $this->payload(['admins' => [self::ME]]))->assertOk();

        $this->getJson('/api/plugins/dchat/groups')->assertJsonPath('groups.0.admins', [self::ME]);
    }

    public function test_avatar_and_rotation_time_are_stored(): void
    {
        $this->asNode();
        $img = 'data:image/jpeg;base64,AAAA';

        $this->putJson('/api/plugins/dchat/groups/'.self::TOPIC, $this->payload(['avatar' => $img, 'keyRotatedAt' => 7000]))->assertOk();
        $this->putJson('/api/plugins/dchat/groups/'.self::TOPIC, $this->payload(['avatar' => $img, 'keyRotatedAt' => 10, 'updatedAt' => 2500]))->assertOk();

        $this->getJson('/api/plugins/dchat/groups')
            ->assertJsonPath('groups.0.avatar', $img)
            ->assertJsonPath('groups.0.keyRotatedAt', 7000);
    }

    public function test_non_image_avatar_is_rejected(): void
    {
        $this->asNode();

        $this->putJson('/api/plugins/dchat/groups/'.self::TOPIC, $this->payload(['avatar' => 'javascript:alert(1)']))->assertStatus(422);
    }

    public function test_self_is_not_stored_as_member(): void
    {
        $this->asNode();

        $this->putJson('/api/plugins/dchat/groups/'.self::TOPIC, $this->payload([
            'members' => [self::PEER, self::ME],
        ]))->assertOk()->assertJsonPath('group.members', [self::PEER]);
    }

    public function test_groups_of_other_identity_are_hidden(): void
    {
        ChatGroup::create([
            'owner_endpoint_id' => self::PEER, 'topic' => self::TOPIC, 'gid' => 'g-x', 'title' => 'Bukan milikku',
            'members' => [], 'keys' => [['hex' => self::K0, 'epoch' => 0]],
        ]);
        $this->asNode();

        $this->getJson('/api/plugins/dchat/groups')->assertOk()->assertJsonCount(0, 'groups');
    }

    public function test_delete_group(): void
    {
        $this->asNode();
        $this->putJson('/api/plugins/dchat/groups/'.self::TOPIC, $this->payload())->assertOk();

        $this->deleteJson('/api/plugins/dchat/groups/'.self::TOPIC)->assertOk();

        $this->assertSame(0, ChatGroup::count());
    }

    public function test_malformed_key_is_rejected(): void
    {
        $this->asNode();

        $this->putJson('/api/plugins/dchat/groups/'.self::TOPIC, $this->payload([
            'keys' => [['hex' => 'bukan-hex', 'epoch' => 0]],
        ]))->assertStatus(422);
    }

    public function test_daemon_down_answers_503(): void
    {
        $this->mock(P2pService::class, fn ($m) => $m->shouldReceive('endpointId')->andThrow(new RuntimeException('down')));

        $this->getJson('/api/plugins/dchat/groups')->assertStatus(503);
    }
}
