<?php

namespace App\Support\Release;

class BundleInspectionReport
{
    public array $passedChecks = [];

    public array $failures = [];

    public array $warnings = [];

    public array $details = [];

    public readonly string $targetOs;

    public readonly string $targetArch;

    public function __construct(
        public readonly string $artifactPath,
        public readonly string $os,
        public readonly string $arch,
        public readonly int $sizeBytes,
    ) {
        $this->targetOs = $os;
        $this->targetArch = $arch;
    }

    public function addPass(string $label): void
    {
        $this->passedChecks[] = $label;
    }

    public function addFailure(string $check, string $message): void
    {
        $this->failures[] = [
            'check' => $check,
            'label' => $check,
            'message' => $message,
            'reason' => $message,
        ];
    }

    public function addWarning(string $check, string $message): void
    {
        $this->warnings[] = [
            'check' => $check,
            'label' => $check,
            'message' => $message,
            'reason' => $message,
        ];
    }

    public function setDetail(string $key, mixed $value): void
    {
        $this->details[$key] = $value;
    }

    public function getDetail(string $key, mixed $default = null): mixed
    {
        return $this->details[$key] ?? $default;
    }

    public function isOk(): bool
    {
        return empty($this->failures);
    }

    public function isPassed(): bool
    {
        return $this->isOk();
    }

    public function failures(): array
    {
        return $this->failures;
    }

    public function warnings(): array
    {
        return $this->warnings;
    }

    public function passedChecks(): array
    {
        return $this->passedChecks;
    }

    public function details(): array
    {
        return $this->details;
    }

    public function toArray(): array
    {
        return [
            'ok' => $this->isOk(),
            'is_passed' => $this->isPassed(),
            'artifact_path' => $this->artifactPath,
            'artifact_base' => basename($this->artifactPath),
            'os' => $this->os,
            'target_os' => $this->targetOs,
            'arch' => $this->arch,
            'target_arch' => $this->targetArch,
            'size_bytes' => $this->sizeBytes,
            'formatted_size' => round($this->sizeBytes / (1024 * 1024), 2).' MB',
            'passed_count' => count($this->passedChecks),
            'failures_count' => count($this->failures),
            'warnings_count' => count($this->warnings),
            'passed_checks' => $this->passedChecks,
            'failures' => $this->failures,
            'warnings' => $this->warnings,
            'details' => $this->details,
        ];
    }
}
