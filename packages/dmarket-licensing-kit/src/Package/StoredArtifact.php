<?php

namespace DLabs\DMarketLicensingKit\Package;

/** Hasil penyimpanan artifact content-addressed oleh `ArtifactStore`. */
final readonly class StoredArtifact
{
    public function __construct(
        public string $artifactHash,
        public int $artifactSize,
        public string $manifestHash,
        public string $path,
        public array $manifest,
    ) {}
}
