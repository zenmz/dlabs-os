<?php

namespace Tests\Feature;

use Symfony\Component\Finder\Finder;
use Tests\TestCase;

/** Bans dated narrative-history comments; DMigrasi's daemon has its own convention. */
class CommentConventionTest extends TestCase
{
    public function test_no_dated_narrative_comments_outside_dmigrasi(): void
    {
        $triggerWords = implode('|', [
            'ditemukan', 'terbukti', 'ketahuan', 'terverifikasi', 'verified',
            'koreksi', 'bugfix', 'fixed:', 'dulu', 'sebelumnya', 'diperbaiki',
            'dipisah', 'dipecah', 'sejak', 'menggantikan', 'digantikan',
            'found that', 'turned out', 'previously', 'used to', 'was fixed', 'replaced',
        ]);

        $pattern = '/(?:(20\d{2}-\d{2}-\d{2})[^\n]{0,60}\b(?:'.$triggerWords.')\b'
            .'|\b(?:'.$triggerWords.')\b[^\n]{0,60}(20\d{2}-\d{2}-\d{2}))/iu';

        $finder = (new Finder)
            ->files()
            ->in([
                base_path('app'),
                base_path('plugins'),
                base_path('widgets'),
                base_path('resources/js'),
                base_path('config'),
                base_path('database'),
                base_path('routes'),
                base_path('tests'),
                base_path('daemons'),
            ])
            ->exclude(['dmigrasi'])
            ->name(['*.php', '*.js', '*.svelte', '*.ts', '*.go', '*.py', '*.rs']);

        $violations = [];

        foreach ($finder as $file) {
            $lines = explode("\n", $file->getContents());
            foreach ($lines as $i => $line) {
                if (preg_match($pattern, $line)) {
                    $violations[] = $file->getRelativePathname().':'.($i + 1).' — '.trim($line);
                }
            }
        }

        $this->assertEmpty(
            $violations,
            "Komentar naratif-histori ditemukan (lihat CLAUDE.md § Konvensi komentar kode):\n"
            .implode("\n", $violations)
            ."\n\nRiwayat perubahan tempatnya di git log/commit message, bukan di komentar kode. "
            .'Pangkas framing histori, pertahankan WHY teknis yang masih relevan.'
        );
    }
}
