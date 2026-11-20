<?php

namespace App\Support;

use Illuminate\Support\Facades\Process;

/**
 * A package folder on a dev machine is a clone of its own repo, so deleting it can destroy commits that went nowhere.
 * Guards unsaved work (uncommitted changes or unpushed commits), not the mere presence of `.git`.
 */
class PackageRepoGuard
{
    /** Reason to block deletion, or null when nothing can be lost. */
    public static function pendingWork(string $packageDir): ?string
    {
        // A submodule leaves `.git` as a pointer FILE, so is_dir() would silently stop protecting it
        if (! file_exists($packageDir.'/.git')) {
            return null;
        }

        $belumCommit = self::gitOutput($packageDir, ['status', '--porcelain']);

        if ($belumCommit === null) {
            return 'git cannot inspect its contents';
        }

        if ($belumCommit !== '') {
            return 'uncommitted changes';
        }

        $belumPush = self::gitOutput($packageDir, ['log', '--branches', '--not', '--remotes', '--oneline']);

        return match (true) {
            $belumPush === null => 'git cannot inspect its contents',
            $belumPush !== '' => 'unpushed commits',
            default => null,
        };
    }

    public static function reason(string $slug, string $packageDir, string $pending): string
    {
        return "Package folder \"{$slug}\" is a git repo with {$pending} — deleting it would "
            ."lose that work for good.\n"
            ."  Check with `git -C {$packageDir} status`, push, then retry.\n"
            .'  To discard it anyway: add --discard-repo.';
    }

    /** Trimmed git output, or null when the command fails. */
    private static function gitOutput(string $dir, array $args): ?string
    {
        $result = Process::path($dir)->run(array_merge(['git'], $args));

        return $result->successful() ? trim($result->output()) : null;
    }
}
