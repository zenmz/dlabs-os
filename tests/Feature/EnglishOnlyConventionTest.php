<?php

namespace Tests\Feature;

use Symfony\Component\Finder\Finder;
use Tests\TestCase;

class EnglishOnlyConventionTest extends TestCase
{
    private const STOPWORDS = '/\b(yang|untuk|dengan|tidak|tak|karena|kalau|jika|supaya|sudah|belum|tetapi|agar|dapat|harus|bisa|dan|atau)\b/u';

    private const COMMENT_OR_TEST_NAME = '/^\s*(\/\/|#(?!\[)|\*|\/\*|<!--)|\b(it|test|describe)\(\s*[\'"`]|function\s+test_|\bfn\s+\w*_|\bfunc\s+Test/';

    // Quoted literals and code spans may hold contract values (reason codes, fixture ids).
    private const LITERALS = '/`[^`]*`|"[^"]*"/u';

    public function test_code_comments_and_test_names_are_english(): void
    {
        $violations = [];

        foreach ($this->codeFiles() as $file) {
            foreach (explode("\n", $file->getContents()) as $i => $line) {
                if (preg_match(self::COMMENT_OR_TEST_NAME, $line) && preg_match(self::STOPWORDS, $this->prose($line))) {
                    $violations[] = $file->getRelativePathname().':'.($i + 1).' — '.trim($line);
                }
            }
        }

        $this->assertEmpty($violations, "Indonesian text in code comments or test names:\n".implode("\n", $violations));
    }

    public function test_docs_are_english(): void
    {
        $violations = [];

        foreach ($this->docFiles() as $path) {
            foreach (explode("\n", file_get_contents($path)) as $i => $line) {
                if (preg_match_all(self::STOPWORDS, $this->prose($line)) >= 2) {
                    $violations[] = str_replace(base_path().'/', '', $path).':'.($i + 1);
                }
            }
        }

        $this->assertEmpty($violations, "Indonesian prose in docs:\n".implode("\n", $violations));
    }

    private function prose(string $line): string
    {
        return str_replace('_', ' ', preg_replace(self::LITERALS, '', $line));
    }

    /** @return list<string> */
    private function corePackageDirs(): array
    {
        $dirs = [];

        foreach (glob(base_path('{plugins,widgets}/*/manifest.json'), GLOB_BRACE) as $manifest) {
            if ((json_decode(file_get_contents($manifest), true)['protected'] ?? false) === true) {
                $dirs[] = dirname($manifest);
            }
        }

        return $dirs;
    }

    private function codeFiles(): Finder
    {
        $roots = array_merge(
            array_map(base_path(...), ['app', 'bin', 'config', 'database', 'daemons', 'resources/js', 'routes', 'tests']),
            $this->corePackageDirs(),
        );

        return (new Finder)
            ->files()
            ->in(array_filter($roots, is_dir(...)))
            ->exclude(['node_modules', 'target', 'vendor', 'lang'])
            ->notPath('#(^|/)lang/id#')
            ->name(['*.php', '*.js', '*.svelte', '*.ts', '*.rs', '*.py', '*.go', '*.sh']);
    }

    /** @return list<string> */
    private function docFiles(): array
    {
        $finder = (new Finder)->files()->in(array_merge([base_path('docs')], $this->corePackageDirs()))
            ->exclude(['node_modules', 'target', 'vendor'])
            ->name('*.md');

        $paths = [base_path('CLAUDE.md')];
        foreach ($finder as $file) {
            $paths[] = $file->getRealPath();
        }

        return $paths;
    }
}
