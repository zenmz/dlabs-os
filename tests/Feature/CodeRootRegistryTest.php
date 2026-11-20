<?php

namespace Tests\Feature;

use App\Support\CodeRootRegistry;
use RuntimeException;
use Tests\TestCase;

class CodeRootRegistryTest extends TestCase
{
    public function test_aggregates_paths_from_several_sources_without_duplicates(): void
    {
        $registry = new CodeRootRegistry;

        $registry->register('a', fn () => ['/tmp/satu', '/tmp/dua']);
        $registry->register('b', fn () => ['/tmp/dua', '/tmp/tiga']);

        $this->assertSame(['/tmp/satu', '/tmp/dua', '/tmp/tiga'], $registry->paths());
    }

    /** A source that throws is skipped instead of dropping every other root. */
    public function test_throwing_source_is_skipped_not_dropping_the_rest(): void
    {
        $registry = new CodeRootRegistry;

        $registry->register('rusak', fn () => throw new RuntimeException('tabel belum ada'));
        $registry->register('sehat', fn () => ['/tmp/sehat']);

        $this->assertSame(['/tmp/sehat'], $registry->paths());
    }

    public function test_empty_path_is_ignored(): void
    {
        $registry = new CodeRootRegistry;

        $registry->register('a', fn () => ['', '/tmp/ada', '']);

        $this->assertSame(['/tmp/ada'], $registry->paths());
    }

    public function test_is_singleton_so_package_providers_fill_the_same_instance(): void
    {
        app(CodeRootRegistry::class)->register('uji', fn () => ['/tmp/uji-singleton']);

        $this->assertContains('/tmp/uji-singleton', app(CodeRootRegistry::class)->paths());
    }
}
