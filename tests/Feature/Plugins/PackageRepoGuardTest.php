<?php

namespace Tests\Feature\Plugins;

use App\Support\PackageRepoGuard;
use Illuminate\Support\Facades\Process;
use Tests\TestCase;

class PackageRepoGuardTest extends TestCase
{
    private string $root;

    protected function setUp(): void
    {
        parent::setUp();

        $this->root = sys_get_temp_dir().'/repo-guard-'.uniqid();
        mkdir($this->root, 0755, true);
    }

    protected function tearDown(): void
    {
        Process::path(sys_get_temp_dir())->run(['rm', '-rf', $this->root]);

        parent::tearDown();
    }

    /** @param  array<int, string>  $args */
    private function git(string $dir, array $args): void
    {
        Process::path($dir)->run(array_merge(['git'], $args))->throw();
    }

    private function makeRepo(string $name): string
    {
        $dir = $this->root.'/'.$name;
        mkdir($dir, 0755, true);
        file_put_contents($dir.'/manifest.json', '{"slug":"foo"}');

        $this->git($dir, ['init', '-b', 'main']);
        $this->git($dir, ['config', 'user.email', 'uji@contoh.test']);
        $this->git($dir, ['config', 'user.name', 'Uji']);

        return $dir;
    }

    public function test_folder_biasa_tak_ditahan(): void
    {
        $dir = $this->root.'/Polos';
        mkdir($dir, 0755, true);
        file_put_contents($dir.'/manifest.json', '{"slug":"foo"}');

        $this->assertNull(PackageRepoGuard::pendingWork($dir));
    }

    public function test_perubahan_belum_commit_ditahan(): void
    {
        $dir = $this->makeRepo('BelumCommit');

        $this->assertSame('ada perubahan yang belum di-commit', PackageRepoGuard::pendingWork($dir));
    }

    public function test_commit_tanpa_remote_ditahan(): void
    {
        $dir = $this->makeRepo('TanpaRemote');
        $this->git($dir, ['add', '-A']);
        $this->git($dir, ['commit', '-m', 'awal']);

        $this->assertSame('ada commit yang belum di-push', PackageRepoGuard::pendingWork($dir));
    }

    public function test_repo_bersih_dan_sudah_di_push_tak_ditahan(): void
    {
        $bare = $this->root.'/asal.git';
        Process::path($this->root)->run(['git', 'init', '--bare', $bare])->throw();

        $dir = $this->makeRepo('Bersih');
        $this->git($dir, ['add', '-A']);
        $this->git($dir, ['commit', '-m', 'awal']);
        $this->git($dir, ['remote', 'add', 'origin', $bare]);
        $this->git($dir, ['push', '-u', 'origin', 'main']);

        $this->assertNull(PackageRepoGuard::pendingWork($dir));
    }
}
