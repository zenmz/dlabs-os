<?php

namespace App\Plugins\DChat\Models;

use Illuminate\Database\Eloquent\Model;

// Group keys are random and only travel in invites, so unlike 1:1 keys they cannot be re-derived.
class ChatGroup extends Model
{
    public const MAX_KEYS = 64;

    protected $table = 'dchat_groups';

    protected $fillable = [
        'owner_endpoint_id', 'topic', 'gid', 'title', 'members', 'admins', 'avatar', 'keys', 'key_rotated_ms', 'created_ms', 'updated_ms',
    ];

    protected function casts(): array
    {
        return [
            'members' => 'array',
            'admins' => 'array',
            'keys' => 'encrypted:array',
            'key_rotated_ms' => 'integer',
            'created_ms' => 'integer',
            'updated_ms' => 'integer',
        ];
    }

    // Newest epoch first and capped like the kernel's MAX_TOPIC_KEYS, which only keeps that many.
    public static function mergeKeys(array ...$lists): array
    {
        $byHex = [];
        foreach ($lists as $list) {
            foreach ($list as $k) {
                $hex = $k['hex'] ?? null;
                if (! is_string($hex) || isset($byHex[$hex])) {
                    continue;
                }
                $byHex[$hex] = ['hex' => $hex, 'epoch' => (int) ($k['epoch'] ?? 0)];
            }
        }
        $keys = array_values($byHex);
        usort($keys, fn ($a, $b) => $b['epoch'] <=> $a['epoch']);

        return array_slice($keys, 0, self::MAX_KEYS);
    }

    public function toClient(): array
    {
        $keys = $this->keys ?? [];

        return [
            'id' => $this->gid,
            'title' => $this->title,
            'members' => array_values($this->members ?? []),
            'admins' => array_values($this->admins ?? []),
            'avatar' => $this->avatar,
            'keyRotatedAt' => $this->key_rotated_ms,
            'topic' => $this->topic,
            'keys' => $keys,
            'keyHex' => $keys[0]['hex'] ?? null,
            'epoch' => $keys[0]['epoch'] ?? 0,
            'createdAt' => $this->created_ms,
            'updatedAt' => $this->updated_ms,
        ];
    }
}
