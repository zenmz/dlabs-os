<?php

namespace App\Widgets\AiChat\Services;

/**
 * Last line of defence for the assistant's own files: if a turn left the chat holding member data and MEMORY.md or
 * PERSONA.md changed during it, the pre-turn content is restored and the attempted version waits for the owner.
 * Each attempt is kept under its own timestamped id, outside the assistant workspace, so no later chat can read it.
 * A restore also reverts what a concurrent chat wrote to the same file during that turn; its edit stays in review.
 */
class PeerReview
{
    public const FILES = ['MEMORY.md', 'PERSONA.md'];

    private const ID = '/^(\d{8}-\d{6}-\d{6})-(MEMORY|PERSONA)\.md$/';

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
                self::atomicWrite(self::reviewDir().'/'.now()->format('Ymd-His-u').'-'.$file, $now);
            }
            $before[$file] === null ? @unlink($path) : self::atomicWrite($path, $before[$file]);
        }
    }

    /** @return list<array{id: string, file: string, proposed: string, current: string, at: string}> */
    public function pending(): array
    {
        $out = [];
        foreach (is_dir(self::reviewDir()) ? scandir(self::reviewDir()) : [] as $name) {
            if (! preg_match(self::ID, $name, $m)) {
                continue;
            }
            $file = $m[2].'.md';
            $current = AiChatService::workspacePath($file);
            $out[] = [
                'id' => $name,
                'file' => $file,
                'proposed' => (string) file_get_contents(self::reviewDir().'/'.$name),
                'current' => is_file($current) ? (string) file_get_contents($current) : '',
                'at' => $m[1],
            ];
        }

        return $out;
    }

    public function accept(string $id): bool
    {
        if (! preg_match(self::ID, $id, $m) || ! is_file(self::reviewDir().'/'.$id)) {
            return false;
        }
        $dir = AiChatService::workspacePath();
        if (! is_dir($dir)) {
            mkdir($dir, 0775, true);
        }
        self::atomicWrite(AiChatService::workspacePath($m[2].'.md'), (string) file_get_contents(self::reviewDir().'/'.$id));
        unlink(self::reviewDir().'/'.$id);

        return true;
    }

    public function discard(string $id): bool
    {
        if (! preg_match(self::ID, $id) || ! is_file(self::reviewDir().'/'.$id)) {
            return false;
        }
        unlink(self::reviewDir().'/'.$id);

        return true;
    }

    public static function reviewDir(): string
    {
        return storage_path('app/ai-chat/peer-review');
    }

    /** Write to a temp file in the same folder, then rename, so a reader never sees a half-written file. */
    private static function atomicWrite(string $path, string $content): void
    {
        $dir = dirname($path);
        if (! is_dir($dir)) {
            mkdir($dir, 0775, true);
        }
        $tmp = $path.'.'.bin2hex(random_bytes(4)).'.tmp';
        file_put_contents($tmp, $content);
        rename($tmp, $path);
    }
}
