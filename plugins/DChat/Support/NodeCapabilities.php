<?php

namespace App\Plugins\DChat\Support;

use App\Support\PluginLifecycle;
use App\Support\Runner;

/** What THIS machine can do with a package sent to it; reported at adoption so senders can refuse certain failures. */
final class NodeCapabilities
{
    /** @return array{kernel_version: string, frontend_build: bool, daemon_runner: bool, os: string} */
    public static function current(): array
    {
        return [
            'kernel_version' => (string) config('workspace.kernel_version'),
            'frontend_build' => self::hasExecutable('npm'),
            'daemon_runner' => self::daemonRunnerAvailable(),
            'os' => PHP_OS_FAMILY,
        ];
    }

    /** Package daemons only run if drunnerd or launchd runs them; Docker images have neither (Supervisor runs daemons there). */
    private static function daemonRunnerAvailable(): bool
    {
        return Runner::installed() || self::hasExecutable('launchctl');
    }

    /**
     * Search `$binary` on the same PATH as `PluginLifecycle::rebuild()`.
     *
     * Not `command -v`: `command` is a shell builtin and `Process::run([...])` uses no shell, so Debian
     * would always answer false. The PATH must be PluginLifecycle's, since launchd workers lack nvm.
     */
    private static function hasExecutable(string $binary): bool
    {
        // A name containing a path separator is not "a binary on PATH"; rejecting it prevents searching outside PATH dirs.
        if ($binary === '' || str_contains($binary, '/')) {
            return false;
        }

        foreach (explode(PATH_SEPARATOR, app(PluginLifecycle::class)->buildPath()) as $dir) {
            if ($dir !== '' && @is_executable(rtrim($dir, '/').'/'.$binary)) {
                return true;
            }
        }

        return false;
    }
}
