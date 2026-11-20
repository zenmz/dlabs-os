<?php

namespace App\Plugins\DMarket\Package;

use App\Services\P2pService;
use Throwable;

/** Fetches artifact bytes from any source and verifies them via `ArtifactVerifier` before returning. */
final class ArtifactFetcher
{
    /** Source label for "bytes already on this node", read by `PackageDeliveryService`. */
    public const string SOURCE_LOCAL = 'lokal';

    // The daemon allows 30s per read for up to 64 MB; the default 30s HTTP client timeout would cut slow pulls short.
    private const int PULL_TIMEOUT_SECONDS = 900;

    public function __construct(
        private readonly P2pService $p2p,
        private readonly ArtifactVerifier $verifier,
        private readonly MirrorDirectory $mirrors,
    ) {}

    /**
     * @param  string[]  $peers  extra endpoint candidates (e.g. the order's seller), tried before mirrors
     * @param  string|null  $localFile  operator-supplied file, tried first
     */
    public function fetch(PackageRelease $release, array $peers = [], ?string $localFile = null): ArtifactFetchResult
    {
        $platform = PackagePlatform::current();
        $kernelVersion = (string) config('workspace.kernel_version');
        $attempts = [];

        if ($localFile !== null) {
            $result = $this->verifier->verify($release, $localFile, $platform, $kernelVersion);
            if ($result->valid) {
                return ArtifactFetchResult::verified($localFile, "file:{$localFile}", $attempts);
            }

            // the operator named this file; silently falling back to the network would hide that it is bad
            return ArtifactFetchResult::failed("The provided file failed verification: {$result->reason}", $attempts);
        }

        $localPath = $this->p2p->blobPath($release->artifactHash);

        if ($this->p2p->blobHas($release->artifactHash)) {
            $result = $this->verifier->verify($release, $localPath, $platform, $kernelVersion);
            if ($result->valid) {
                // no pin here: landed bytes are pinned on arrival or by `p2p:blob-pins:sync` at next boot
                return ArtifactFetchResult::verified($localPath, self::SOURCE_LOCAL, $attempts);
            }
            // not deleted (the kernel owns it) but not trusted either
            $attempts[] = "local: {$result->reason}";
        }

        $unreachable = false;

        foreach ($this->candidates($release->artifactHash, $peers) as $peer) {
            try {
                $pulled = $this->p2p->blobPull($peer, $release->artifactHash, self::PULL_TIMEOUT_SECONDS);
            } catch (Throwable $e) {
                $unreachable = true;
                $attempts[] = "{$peer}: unreachable ({$e->getMessage()})";

                continue;
            }

            if (! $pulled) {
                $attempts[] = "{$peer}: does not have these bytes";

                continue;
            }

            $result = $this->verifier->verify($release, $localPath, $platform, $kernelVersion);
            if ($result->valid) {
                $this->p2p->blobPin($release->artifactHash);
                // opt-in: only advertises when the operator enabled mirroring
                $this->mirrors->advertise($release->artifactHash, $release->artifactSize);

                return ArtifactFetchResult::verified($localPath, $peer, $attempts);
            }

            $attempts[] = "{$peer}: bytes arrived but failed verification ({$result->reason})";
        }

        return ArtifactFetchResult::failed(
            $attempts === []
                ? 'No source to try (no seller peer or known mirror).'
                : 'All sources failed.',
            $attempts,
            // no candidates is retryable too: the seller may not be a contact yet, mirrors may appear later
            unreachable: $unreachable || $attempts === [],
        );
    }

    /**
     * Explicit peers first (the seller must keep what it sells), then voluntary mirrors.
     *
     * @param  string[]  $peers
     * @return string[]
     */
    private function candidates(string $artifactHash, array $peers): array
    {
        return array_values(array_unique([...array_filter($peers), ...$this->mirrors->peersFor($artifactHash)]));
    }
}
