<?php

namespace App\Support\Daemon;

/**
 * Sasaran perakitan satu daemon: OS + arsitektur yang binary-nya dituju.
 *
 * Ia memisahkan dua hal yang sebelumnya selalu sama dan karena itu tak pernah perlu
 * dibedakan: OS yang MENJALANKAN perintah build, dan OS yang binary-nya DITUJU. Sejak
 * artefak rilis dirakit lintas-arch (ADR-049), keduanya bisa berbeda — dan yang memilih
 * sintaks perintah tetap host, sementara yang memilih token & env adalah sasaran ini.
 */
class BuildTarget
{
    private function __construct(
        public readonly string $os,
        public readonly string $arch,
    ) {}

    public static function host(): self
    {
        return new self(
            match (PHP_OS_FAMILY) {
                'Darwin' => 'darwin',
                'Windows' => 'windows',
                default => 'linux',
            },
            match (php_uname('m')) {
                'arm64', 'aarch64' => 'arm64',
                'x86_64', 'AMD64' => 'amd64',
                default => php_uname('m'),
            },
        );
    }

    /** @throws \InvalidArgumentException untuk sasaran yang tak dikenal */
    public static function dari(string $spesifikasi): self
    {
        [$os, $arch] = array_pad(explode('-', strtolower(trim($spesifikasi)), 2), 2, '');

        if (! in_array($os, ['linux', 'darwin', 'windows'], true) || ! in_array($arch, ['amd64', 'arm64'], true)) {
            throw new \InvalidArgumentException("Sasaran tak dikenal: {$spesifikasi} (bentuknya {linux|darwin|windows}-{amd64|arm64})");
        }

        return new self($os, $arch);
    }

    public function sama(self $lain): bool
    {
        return $this->os === $lain->os && $this->arch === $lain->arch;
    }

    public function __toString(): string
    {
        return $this->os.'-'.$this->arch;
    }

    /** Akhiran berkas executable di sasaran ini — token `{EXE}`. */
    public function exe(): string
    {
        return $this->os === 'windows' ? '.exe' : '';
    }

    /**
     * Folder keluaran cargo — token `{CARGO_OUT}`.
     *
     * Cargo menaruh hasil di `target/release` saat membangun untuk dirinya sendiri, tapi di
     * `target/{triple}/release` begitu `--target` dipakai. Perintah salin di manifest tak
     * bisa menebak yang mana, dan menebak salah berarti langkah build "berhasil" lalu
     * artefaknya tak ada di tempat yang dicari `ready`.
     */
    public function cargoOut(?self $host = null): string
    {
        return $this->sama($host ?? self::host()) ? 'target/release' : 'target/'.$this->rustTriple().'/release';
    }

    /** Triple Rust. GNU (bukan MSVC) untuk Windows: hanya itu yang bisa dirakit tanpa toolchain Microsoft. */
    public function rustTriple(): string
    {
        return match ("{$this->os}-{$this->arch}") {
            'linux-amd64' => 'x86_64-unknown-linux-gnu',
            'linux-arm64' => 'aarch64-unknown-linux-gnu',
            'darwin-amd64' => 'x86_64-apple-darwin',
            'darwin-arm64' => 'aarch64-apple-darwin',
            'windows-amd64' => 'x86_64-pc-windows-gnu',
            default => throw new \RuntimeException("Tak ada triple Rust untuk {$this}"),
        };
    }

    /** Nama linker cross gcc. Null = sasaran ini dibangun native, tak perlu linker terpisah. */
    public function linkerCross(?self $host = null): ?string
    {
        if ($this->sama($host ?? self::host())) {
            return null;
        }

        return match ("{$this->os}-{$this->arch}") {
            'windows-amd64' => 'x86_64-w64-mingw32-gcc',
            'linux-amd64' => 'x86_64-linux-gnu-gcc',
            'linux-arm64' => 'aarch64-linux-gnu-gcc',
            default => null,
        };
    }

    /**
     * Env yang disuntikkan ke langkah build.
     *
     * Go membaca GOOS/GOARCH sendiri, jadi perintah `go build` di manifest cross-compile
     * TANPA satu huruf pun berubah. Cargo membaca CARGO_BUILD_TARGET dengan cara yang sama.
     *
     * @return array<string, string>
     */
    public function env(?self $host = null): array
    {
        $host ??= self::host();
        $env = ['GOOS' => $this->os, 'GOARCH' => $this->arch];

        if ($this->sama($host)) {
            return $env;
        }

        $env['CARGO_BUILD_TARGET'] = $this->rustTriple();

        if ($linker = $this->linkerCross($host)) {
            $env['CARGO_TARGET_'.strtoupper(str_replace('-', '_', $this->rustTriple())).'_LINKER'] = $linker;
        }

        return $env;
    }
}
