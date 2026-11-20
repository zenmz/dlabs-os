<?php

namespace App\Widgets\AiChat\Services;

/**
 * Last line of defence for the assistant's own files: if a turn left the chat holding member data and MEMORY.md or
 * PERSONA.md changed during it, the pre-turn content is restored and the attempted version waits for the owner.
 * Review copies live outside the assistant workspace, so no later chat can read them with its tools.
 */
class PeerReview
{
    public const FILES = ['MEMORY.md', 'PERSONA.md'];

    /** @return array<string, string|null> file name => content before the turn (null when absent) */
    public function snapshot(): array
    {
        $out = [];
        foreach (self::FILES as $file) {
            $path = AiChatService::workspacePath($file);
            $out[$file] = is_file($path) ? (string) file_get_contents($path) : null;
        }

        return $out;
    }

    /** @param  array<string, string|null>  $before */
    public function guard(array $before): void
    {
        foreach (self::FILES as $file) {
            $path = AiChatService::workspacePath($file);
            $now = is_file($path) ? (string) file_get_contents($path) : null;
            if ($now === $before[$file]) {
                continue;
            }
            if ($now !== null) {
                $this->ensureDir();
                file_put_contents(self::reviewPath($file), $now);
            }
            $before[$file] === null ? @unlink($path) : file_put_contents($path, $before[$file]);
        }
    }

    /** @return list<array{file: string, proposed: string, current: string}> */
    public function pending(): array
    {
        $out = [];
        foreach (self::FILES as $file) {
            if (is_file(self::reviewPath($file))) {
                $current = AiChatService::workspacePath($file);
                $out[] = ['file' => $file, 'proposed' => (string) file_get_contents(self::reviewPath($file)), 'current' => is_file($current) ? (string) file_get_contents($current) : ''];
            }
        }

        return $out;
    }

    public function accept(string $file): bool
    {
        if (! in_array($file, self::FILES, true) || ! is_file(self::reviewPath($file))) {
            return false;
        }
        $dir = AiChatService::workspacePath();
        if (! is_dir($dir)) {
            mkdir($dir, 0775, true);
        }
        file_put_contents(AiChatService::workspacePath($file), (string) file_get_contents(self::reviewPath($file)));
        unlink(self::reviewPath($file));

        return true;
    }

    public function discard(string $file): bool
    {
        if (! in_array($file, self::FILES, true) || ! is_file(self::reviewPath($file))) {
            return false;
        }
        unlink(self::reviewPath($file));

        return true;
    }

    public static function reviewPath(string $file): string
    {
        return storage_path('app/ai-chat/peer-review/'.$file);
    }

    private function ensureDir(): void
    {
        $dir = dirname(self::reviewPath('x'));
        if (! is_dir($dir)) {
            mkdir($dir, 0775, true);
        }
    }
}
