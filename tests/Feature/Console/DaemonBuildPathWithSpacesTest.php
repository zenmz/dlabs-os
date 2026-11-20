<?php

namespace Tests\Feature\Console;

use App\Support\DaemonManager;
use Tests\TestCase;

/** Build commands run through the shell with unquoted path tokens, so a project path with spaces must not split them. */
class DaemonBuildPathWithSpacesTest extends TestCase
{
    private string $akar;

    protected function setUp(): void
    {
        parent::setUp();
        $this->akar = sys_get_temp_dir().DIRECTORY_SEPARATOR.'uji daemon '.uniqid().DIRECTORY_SEPARATOR.'core';
    }

    protected function tearDown(): void
    {
        deleteTestDirectory(dirname($this->akar));
        parent::tearDown();
    }

    public function test_build_runs_when_project_path_has_spaces(): void
    {
        $source = $this->akar.DIRECTORY_SEPARATOR.implode(DIRECTORY_SEPARATOR, ['plugins', 'Paket', 'daemon', 'x']);
        mkdir($source, 0755, true);
        file_put_contents($source.DIRECTORY_SEPARATOR.'tulis.php', '<?php is_dir($argv[1]) || exit(1); file_put_contents($argv[1]."/hasil.txt", "ok");');
        $this->app->useStoragePath($this->akar.DIRECTORY_SEPARATOR.'storage');

        $m = $this->createPartialMock(DaemonManager::class, ['sourceDir']);
        $m->method('sourceDir')->willReturn($source);

        $dibangun = $m->build('x', ['build' => ['php tulis.php {RUNTIME}']], true);

        $this->assertTrue($dibangun);
        $this->assertFileExists(storage_path('daemons/x/hasil.txt'));
    }

    public function test_build_tokens_are_relative_but_run_tokens_stay_absolute(): void
    {
        $source = $this->akar.DIRECTORY_SEPARATOR.implode(DIRECTORY_SEPARATOR, ['plugins', 'Paket', 'daemon', 'x']);
        $this->app->useStoragePath($this->akar.DIRECTORY_SEPARATOR.'storage');

        $m = $this->createPartialMock(DaemonManager::class, ['sourceDir']);
        $m->method('sourceDir')->willReturn($source);

        $relatif = implode(DIRECTORY_SEPARATOR, ['..', '..', '..', '..', 'storage', 'daemons', 'x']);
        $this->assertSame($relatif, $m->buildTokens('x')['{RUNTIME}']);
        $this->assertSame('.', $m->buildTokens('x')['{SOURCE}']);
        $this->assertSame(storage_path('daemons/x'), $m->tokens('x')['{RUNTIME}']);
    }

    public function test_path_on_another_drive_stays_absolute(): void
    {
        if (PHP_OS_FAMILY !== 'Windows') {
            $this->assertSame('../../c', DaemonManager::relativePath('/a/b', '/c'));

            return;
        }

        $this->assertSame('E:\\data\\x', DaemonManager::relativePath('D:\\proyek\\core', 'E:\\data\\x'));
        $this->assertSame('..\\storage', DaemonManager::relativePath('D:\\Proyek\\core', 'd:\\proyek\\storage'));
    }
}
