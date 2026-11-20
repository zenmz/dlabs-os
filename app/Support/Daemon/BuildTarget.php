<?php

namespace App\Support\Daemon;

/** Build target of one daemon: the OS + arch the binary is aimed at, which can differ from the host running the build. */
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

    /** @throws \InvalidArgumentException for an unknown target */
    public static function fromSpec(string $spesifikasi): self
    {
        [$os, $arch] = array_pad(explode('-', strtolower(trim($spesifikasi)), 2), 2, '');

        if (! in_array($os, ['linux', 'darwin', 'windows'], true) || ! in_array($arch, ['amd64', 'arm64'], true)) {
            throw new \InvalidArgumentException("Unknown target: {$spesifikasi} (expected {linux|darwin|windows}-{amd64|arm64})");
        }

        return new self($os, $arch);
    }

    public function equals(self $lain): bool
    {
        return $this->os === $lain->os && $this->arch === $lain->arch;
    }

    public function __toString(): string
    {
        return $this->os.'-'.$this->arch;
    }

    /** Executable suffix for the `{EXE}` token. */
    public function exe(): string
    {
        return $this->os === 'windows' ? '.exe' : '';
    }

    /** Cargo output dir for `{CARGO_OUT}`: `target/release` natively, `target/{triple}/release` under --target. */
    public function cargoOut(?self $host = null): string
    {
        return $this->equals($host ?? self::host()) ? 'target/release' : 'target/'.$this->rustTriple().'/release';
    }

    /** Rust triple; GNU (not MSVC) on Windows because only that builds without the Microsoft toolchain. */
    public function rustTriple(): string
    {
        return match ("{$this->os}-{$this->arch}") {
            'linux-amd64' => 'x86_64-unknown-linux-gnu',
            'linux-arm64' => 'aarch64-unknown-linux-gnu',
            'darwin-amd64' => 'x86_64-apple-darwin',
            'darwin-arm64' => 'aarch64-apple-darwin',
            'windows-amd64' => 'x86_64-pc-windows-gnu',
            default => throw new \RuntimeException("No Rust triple for {$this}"),
        };
    }

    /** Cross gcc linker name; null when the target builds natively. */
    public function linkerCross(?self $host = null): ?string
    {
        if ($this->equals($host ?? self::host())) {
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
     * Env injected into build steps: Go reads GOOS/GOARCH and Cargo reads CARGO_BUILD_TARGET itself.
     *
     * @return array<string, string>
     */
    public function env(?self $host = null): array
    {
        $host ??= self::host();
        $env = ['GOOS' => $this->os, 'GOARCH' => $this->arch];

        if ($this->equals($host)) {
            return $env;
        }

        $env['CARGO_BUILD_TARGET'] = $this->rustTriple();

        if ($linker = $this->linkerCross($host)) {
            $env['CARGO_TARGET_'.strtoupper(str_replace('-', '_', $this->rustTriple())).'_LINKER'] = $linker;
        }

        return $env;
    }
}
