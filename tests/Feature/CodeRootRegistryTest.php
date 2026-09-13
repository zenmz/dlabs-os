<?php

namespace Tests\Feature;

use App\Support\CodeRootRegistry;
use RuntimeException;
use Tests\TestCase;

class CodeRootRegistryTest extends TestCase
{
    public function test_mengagregasi_path_dari_beberapa_sumber_tanpa_duplikat(): void
    {
        $registry = new CodeRootRegistry;

        $registry->register('a', fn () => ['/tmp/satu', '/tmp/dua']);
        $registry->register('b', fn () => ['/tmp/dua', '/tmp/tiga']);

        $this->assertSame(['/tmp/satu', '/tmp/dua', '/tmp/tiga'], $registry->paths());
    }

    /**
     * Satu paket yang tabelnya belum ter-migrasi tak boleh membuat file explorer
     * kehilangan SELURUH root-nya — sumber yang melempar dilewati, bukan menular.
     */
    public function test_sumber_yang_melempar_dilewati_bukan_menjatuhkan_sisanya(): void
    {
        $registry = new CodeRootRegistry;

        $registry->register('rusak', fn () => throw new RuntimeException('tabel belum ada'));
        $registry->register('sehat', fn () => ['/tmp/sehat']);

        $this->assertSame(['/tmp/sehat'], $registry->paths());
    }

    public function test_path_kosong_diabaikan(): void
    {
        $registry = new CodeRootRegistry;

        $registry->register('a', fn () => ['', '/tmp/ada', '']);

        $this->assertSame(['/tmp/ada'], $registry->paths());
    }

    public function test_singleton_supaya_provider_paket_mengisi_instance_yang_sama(): void
    {
        app(CodeRootRegistry::class)->register('uji', fn () => ['/tmp/uji-singleton']);

        $this->assertContains('/tmp/uji-singleton', app(CodeRootRegistry::class)->paths());
    }
}
