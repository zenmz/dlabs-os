<?php

namespace App\Plugins\DMarket\Package;

use App\Licensing\Canonical;
use App\Licensing\DomainSeparation;
use App\Models\Setting;
use App\Services\P2pService;
use Throwable;

/** Opt-in availability adverts `(artifact_hash, size)` on a generic CRDT doc; bytes stay untrusted until `ArtifactVerifier` passes. */
final class MirrorDirectory
{
    private const SETTING_KEY = 'dmarket_mirror_enabled';

    public function __construct(private readonly P2pService $p2p) {}

    public static function topic(): string
    {
        return Canonical::sha256Hex('dlabsos-dmarket-mirror-v1:'.DomainSeparation::NETWORK_ID);
    }

    public function isEnabled(): bool
    {
        return (bool) (Setting::query()->where('key', self::SETTING_KEY)->value('value')['enabled'] ?? false);
    }

    public function setEnabled(bool $enabled): void
    {
        Setting::updateOrCreate(['key' => self::SETTING_KEY], ['value' => ['enabled' => $enabled]]);
    }

    /** Best-effort: daemon failures must not fail the caller. */
    public function advertise(string $artifactHash, int $size): void
    {
        if (! $this->isEnabled()) {
            return;
        }

        try {
            $peer = $this->p2p->endpointId();
            if ($peer === '') {
                return;
            }

            // pin before advertising, otherwise pullers land on a 404 after a sweep
            $this->p2p->blobPin($artifactHash);

            // the key carries the writer endpoint: the doc is a flat LWW map, so a bare key would overwrite other mirrors
            $this->p2p->docPut(self::topic(), self::keyFor($artifactHash, $peer), [
                'artifact_hash' => $artifactHash,
                'size' => $size,
                'peer' => $peer,
            ]);
        } catch (Throwable) {
            // mirroring is optional
        }
    }

    public static function keyFor(string $artifactHash, string $peer): string
    {
        return "artifact:{$artifactHash}:{$peer}";
    }

    private function selfEndpointId(): string
    {
        try {
            return $this->p2p->endpointId();
        } catch (Throwable) {
            return '';
        }
    }

    /**
     * @return string[] endpoint_id of peers claiming the bytes; unordered, all untrusted
     */
    public function peersFor(string $artifactHash): array
    {
        try {
            $entries = $this->p2p->docEntries(self::topic());
        } catch (Throwable) {
            return [];
        }

        $prefix = "artifact:{$artifactHash}:";
        $self = $this->selfEndpointId();
        $peers = [];

        foreach ($entries as $key => $value) {
            if (! str_starts_with((string) $key, $prefix)) {
                continue;
            }

            // taken from the key, not the self-written value, which may lie
            $peer = substr((string) $key, strlen($prefix));

            if ($peer !== '' && $peer !== $self) {
                $peers[] = $peer;
            }
        }

        return array_values(array_unique($peers));
    }
}
