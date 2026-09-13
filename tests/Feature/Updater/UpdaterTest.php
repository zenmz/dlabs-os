<?php

namespace Tests\Feature\Updater;

use App\Support\Updater\GitRepo;
use App\Support\Updater\RepoInventory;
use App\Support\Updater\UpdatePolicy;
use App\Support\Updater\Updater;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Illuminate\Support\Facades\Process;
use Tests\TestCase;

/**
 * Diuji terhadap git SUNGGUHAN di direktori sementara, bukan terhadap tiruan: yang
 * sedang dijaga justru keputusan git itu sendiri (apa yang bisa fast-forward, apa yang
 * dianggap menyimpang), dan tiruan cuma akan mengulang dugaan kita tentangnya.
 */
class UpdaterTest extends TestCase
{
    use RefreshDatabase;

    private string $root;

    protected function setUp(): void
    {
        parent::setUp();

        $this->root = sys_get_temp_dir().'/dlabsos-updater-'.getmypid().'-'.uniqid();
        mkdir($this->root, recursive: true);
    }

    protected function tearDown(): void
    {
        Process::run(['rm', '-rf', $this->root]);

        parent::tearDown();
    }

    /** Repo asal berisi satu commit, plus satu clone yang melacaknya. */
    private function repoDanClone(): array
    {
        $origin = $this->root.'/origin';
        $clone = $this->root.'/clone';

        $this->git($this->root, ['git', 'init', '--bare', '--initial-branch=main', 'origin']);

        $kerja = $this->root.'/kerja';
        $this->git($this->root, ['git', 'clone', $origin, 'kerja']);
        file_put_contents($kerja.'/README.md', "satu\n");
        $this->commit($kerja, 'satu');
        $this->git($kerja, ['git', 'push', 'origin', 'HEAD:main']);

        $this->git($this->root, ['git', 'clone', $origin, 'clone']);

        return [$kerja, $clone];
    }

    private function commit(string $dir, string $pesan): void
    {
        $this->git($dir, ['git', 'add', '-A']);
        $this->git($dir, ['git', '-c', 'user.email=t@t', '-c', 'user.name=T', 'commit', '-m', $pesan]);
    }

    private function git(string $dir, array $command): void
    {
        Process::path($dir)->run($command)->throw();
    }

    private function updater(string $repo): Updater
    {
        // Inventaris dibuat mandul: yang sedang diuji adalah keputusan per-repo, dan
        // memindai instalasi nyata akan menarik seluruh pohon kerja mesin ini ke dalam tes.
        return new Updater(new class($repo) extends RepoInventory
        {
            public function __construct(private readonly string $repo) {}

            public function all(): array
            {
                return ['uji' => $this->repo];
            }
        });
    }

    public function test_repo_bersih_yang_tertinggal_ditarik(): void
    {
        [$kerja, $clone] = $this->repoDanClone();

        file_put_contents($kerja.'/README.md', "dua\n");
        $this->commit($kerja, 'dua');
        $this->git($kerja, ['git', 'push', 'origin', 'HEAD:main']);

        $status = $this->updater($clone)->check()[0];
        $this->assertSame(Updater::STATE_BEHIND, $status['state']);
        $this->assertSame(1, $status['behind']);

        $hasil = $this->updater($clone)->apply(rebuild: false);

        $this->assertSame(['uji'], $hasil['changed']);
        $this->assertSame("dua\n", file_get_contents($clone.'/README.md'));
    }

    public function test_repo_yang_sudah_mutakhir_tidak_disentuh(): void
    {
        [, $clone] = $this->repoDanClone();

        $hasil = $this->updater($clone)->apply(rebuild: false);

        $this->assertSame([], $hasil['changed']);
        $this->assertSame(Updater::STATE_CURRENT, $hasil['repos'][0]['state']);
    }

    /**
     * Mesin pengembang: perubahan yang belum di-commit harus menahan tarikan, kalau tidak
     * pembaruan otomatis menghapus kerja pemiliknya dari sebuah cron.
     */
    public function test_perubahan_belum_di_commit_menahan_tarikan(): void
    {
        [$kerja, $clone] = $this->repoDanClone();

        file_put_contents($kerja.'/README.md', "dua\n");
        $this->commit($kerja, 'dua');
        $this->git($kerja, ['git', 'push', 'origin', 'HEAD:main']);

        file_put_contents($clone.'/README.md', "disunting di sini\n");

        $hasil = $this->updater($clone)->apply(rebuild: false);

        $this->assertSame([], $hasil['changed']);
        $this->assertSame(Updater::STATE_SKIPPED, $hasil['repos'][0]['state']);
        $this->assertSame('ada perubahan yang belum di-commit', $hasil['repos'][0]['reason']);
        $this->assertSame("disunting di sini\n", file_get_contents($clone.'/README.md'));
    }

    public function test_commit_lokal_yang_belum_di_push_menahan_tarikan(): void
    {
        [$kerja, $clone] = $this->repoDanClone();

        file_put_contents($kerja.'/README.md', "dua\n");
        $this->commit($kerja, 'dua');
        $this->git($kerja, ['git', 'push', 'origin', 'HEAD:main']);

        file_put_contents($clone.'/lokal.md', "punya sendiri\n");
        $this->commit($clone, 'lokal');

        $hasil = $this->updater($clone)->apply(rebuild: false);

        $this->assertSame([], $hasil['changed']);
        $this->assertSame('ada commit yang belum di-push', $hasil['repos'][0]['reason']);
    }

    /** Riwayat yang menyimpang menuntut keputusan orang, bukan merge dari cron. */
    public function test_riwayat_menyimpang_dilewati_bukan_di_merge(): void
    {
        [$kerja, $clone] = $this->repoDanClone();

        file_put_contents($kerja.'/README.md', "dua\n");
        $this->commit($kerja, 'dua');
        $this->git($kerja, ['git', 'push', 'origin', 'HEAD:main']);

        file_put_contents($clone.'/README.md', "cabang sendiri\n");
        $this->commit($clone, 'menyimpang');
        $this->git($clone, ['git', 'push', 'origin', 'HEAD:cabang-lain']);

        $hasil = $this->updater($clone)->apply(rebuild: false);

        $this->assertSame([], $hasil['changed']);
        $this->assertSame('riwayatnya menyimpang — tak bisa fast-forward', $hasil['repos'][0]['reason']);
    }

    /**
     * Jalur layar: menjawab dari ref yang sudah ada di disk, tanpa menyentuh jaringan.
     * Yang dijaga di sini bukan kecepatannya, melainkan bahwa jawabannya tetap benar —
     * termasuk bahwa commit yang belum pernah di-`fetch` memang belum terlihat.
     */
    public function test_periksa_tanpa_jaringan_memakai_ref_yang_sudah_ditarik(): void
    {
        [$kerja, $clone] = $this->repoDanClone();

        file_put_contents($kerja.'/README.md', "dua\n");
        $this->commit($kerja, 'dua');
        $this->git($kerja, ['git', 'push', 'origin', 'HEAD:main']);

        $sebelumFetch = $this->updater($clone)->check(fetch: false)[0];
        $this->assertSame(Updater::STATE_CURRENT, $sebelumFetch['state']);
        $this->assertFalse($sebelumFetch['fetched']);

        (new GitRepo($clone))->fetch();

        $this->assertSame(Updater::STATE_BEHIND, $this->updater($clone)->check(fetch: false)[0]['state']);
    }

    public function test_repo_tanpa_upstream_dilewati_dengan_alasannya(): void
    {
        [, $clone] = $this->repoDanClone();

        $this->git($clone, ['git', 'checkout', '-b', 'tanpa-remote']);

        $this->assertSame(
            'cabang ini tak melacak remote mana pun',
            $this->updater($clone)->check()[0]['reason'],
        );
    }

    public function test_satu_repo_bisa_diperiksa_sendiri(): void
    {
        [$kerja, $clone] = $this->repoDanClone();

        file_put_contents($kerja.'/README.md', "dua\n");
        $this->commit($kerja, 'dua');
        $this->git($kerja, ['git', 'push', 'origin', 'HEAD:main']);

        $status = $this->updater($clone)->checkOne('uji');

        $this->assertSame(Updater::STATE_BEHIND, $status['state']);
        $this->assertNull($this->updater($clone)->checkOne('entah'));
    }

    /** Kerangka layar tak boleh menyentuh git — itu seluruh sebab ia dipisah. */
    public function test_daftar_repo_tak_menyentuh_git(): void
    {
        [, $clone] = $this->repoDanClone();

        $this->assertSame([['name' => 'uji', 'path' => $clone]], $this->updater($clone)->repos());
    }

    public function test_saklar_otomatis_bawaannya_menyala(): void
    {
        $this->assertTrue(app(UpdatePolicy::class)->autoEnabled());

        app(UpdatePolicy::class)->setAutoEnabled(false);

        $this->assertFalse(app(UpdatePolicy::class)->autoEnabled());
    }

    public function test_commit_yang_akan_masuk_disebutkan(): void
    {
        [$kerja, $clone] = $this->repoDanClone();

        file_put_contents($kerja.'/README.md', "dua\n");
        $this->commit($kerja, 'pesan yang harus terlihat');
        $this->git($kerja, ['git', 'push', 'origin', 'HEAD:main']);

        (new GitRepo($clone))->fetch();

        $this->assertStringContainsString('pesan yang harus terlihat', implode("\n", (new GitRepo($clone))->incoming()));
    }
}
