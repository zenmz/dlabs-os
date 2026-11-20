<?php

namespace App\AgentMesh;

use InvalidArgumentException;

/** Project identity on the mesh; `creator` is part of it, so the same provider uid under another creator is another project. */
final readonly class ProjectRef
{
    private const ENDPOINT_PATTERN = '/^[0-9a-f]{64}$/';

    public function __construct(
        public string $provider,
        public string $uid,
        public string $creator,
    ) {
        if ($provider === '' || $uid === '' || strlen($provider) > 64 || strlen($uid) > 128
            || ! mb_check_encoding($provider.$uid, 'UTF-8') || preg_match('/[\x00-\x1F\x7F]/', $provider.$uid)) {
            throw new InvalidArgumentException('project_ref needs a printable provider and uid.');
        }
        if (! preg_match(self::ENDPOINT_PATTERN, $creator)) {
            throw new InvalidArgumentException('project_ref.creator must be an endpoint id.');
        }
    }

    /** @throws InvalidArgumentException */
    public static function fromArray(mixed $data): self
    {
        if (! is_array($data)) {
            throw new InvalidArgumentException('project_ref must be an object.');
        }

        $provider = $data['provider'] ?? null;
        $uid = $data['uid'] ?? null;
        $creator = $data['creator'] ?? null;
        if (! is_string($provider) || ! is_string($uid) || ! is_string($creator)) {
            throw new InvalidArgumentException('project_ref fields must be strings.');
        }

        return new self($provider, $uid, $creator);
    }

    public static function tryFrom(mixed $data): ?self
    {
        try {
            return self::fromArray($data);
        } catch (InvalidArgumentException) {
            return null;
        }
    }

    public function key(): string
    {
        return hash('sha256', json_encode([$this->provider, $this->uid, $this->creator], JSON_UNESCAPED_UNICODE | JSON_UNESCAPED_SLASHES | JSON_THROW_ON_ERROR));
    }

    /** @return array{provider: string, uid: string, creator: string} */
    public function toArray(): array
    {
        return ['provider' => $this->provider, 'uid' => $this->uid, 'creator' => $this->creator];
    }

    public function equals(self $other): bool
    {
        return $this->key() === $other->key();
    }

    public static function isEndpointId(string $value): bool
    {
        return (bool) preg_match(self::ENDPOINT_PATTERN, $value);
    }
}
