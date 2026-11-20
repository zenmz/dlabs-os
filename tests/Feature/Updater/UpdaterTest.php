<?php

namespace Tests\Feature\Updater;

use App\Support\Updater\GitRepo;
use App\Support\Updater\RepoInventory;
use App\Support\Updater\UpdatePolicy;
use App\Support\Updater\Updater;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Illuminate\Support\Facades\Process;
use Tests\TestCase;

/** Tested against REAL git in a temp directory: the git decisions (fast-forward vs diverged) are what is guarded. */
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

    /** Origin repo with one commit, plus a clone tracking it. */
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
        // Inventory is neutered: per-repo decisions are under test, and scanning the real install would pull this machine's whole working tree into the test.
        return new Updater(new class($repo) extends RepoInventory
        {
            public function __construct(private readonly string $repo) {}

            public function all(): array
            {
                return ['uji' => $this->repo];
            }
        });
    }

    public function test_clean_lagging_repo_is_pulled(): void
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

    public function test_up_to_date_repo_is_not_touched(): void
    {
        [, $clone] = $this->repoDanClone();

        $hasil = $this->updater($clone)->apply(rebuild: false);

        $this->assertSame([], $hasil['changed']);
        $this->assertSame(Updater::STATE_CURRENT, $hasil['repos'][0]['state']);
    }

    // Developer machine: uncommitted changes must hold the pull, or auto-update would delete the owner's work from a cron.
    public function test_uncommitted_changes_hold_the_pull(): void
    {
        [$kerja, $clone] = $this->repoDanClone();

        file_put_contents($kerja.'/README.md', "dua\n");
        $this->commit($kerja, 'dua');
        $this->git($kerja, ['git', 'push', 'origin', 'HEAD:main']);

        file_put_contents($clone.'/README.md', "disunting di sini\n");

        $hasil = $this->updater($clone)->apply(rebuild: false);

        $this->assertSame([], $hasil['changed']);
        $this->assertSame(Updater::STATE_SKIPPED, $hasil['repos'][0]['state']);
        $this->assertSame('uncommitted changes', $hasil['repos'][0]['reason']);
        $this->assertSame("disunting di sini\n", file_get_contents($clone.'/README.md'));
    }

    public function test_unpushed_local_commit_holds_the_pull(): void
    {
        [$kerja, $clone] = $this->repoDanClone();

        file_put_contents($kerja.'/README.md', "dua\n");
        $this->commit($kerja, 'dua');
        $this->git($kerja, ['git', 'push', 'origin', 'HEAD:main']);

        file_put_contents($clone.'/lokal.md', "punya sendiri\n");
        $this->commit($clone, 'lokal');

        $hasil = $this->updater($clone)->apply(rebuild: false);

        $this->assertSame([], $hasil['changed']);
        $this->assertSame('unpushed commits', $hasil['repos'][0]['reason']);
    }

    /** Diverged history needs a human decision, not a merge from cron. */
    public function test_diverged_history_is_skipped_not_merged(): void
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
        $this->assertSame('history diverged: cannot fast-forward', $hasil['repos'][0]['reason']);
    }

    // Screen path: answers from refs already on disk without touching the network; a never-fetched commit is correctly not visible.
    public function test_offline_check_uses_already_fetched_refs(): void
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

    public function test_repo_without_upstream_is_skipped_with_reason(): void
    {
        [, $clone] = $this->repoDanClone();

        $this->git($clone, ['git', 'checkout', '-b', 'tanpa-remote']);

        $this->assertSame(
            'branch tracks no remote',
            $this->updater($clone)->check()[0]['reason'],
        );
    }

    public function test_single_repo_can_be_checked_alone(): void
    {
        [$kerja, $clone] = $this->repoDanClone();

        file_put_contents($kerja.'/README.md', "dua\n");
        $this->commit($kerja, 'dua');
        $this->git($kerja, ['git', 'push', 'origin', 'HEAD:main']);

        $status = $this->updater($clone)->checkOne('uji');

        $this->assertSame(Updater::STATE_BEHIND, $status['state']);
        $this->assertNull($this->updater($clone)->checkOne('entah'));
    }

    /** The screen skeleton must not touch git; that is why it is separate. */
    public function test_repo_list_does_not_touch_git(): void
    {
        [, $clone] = $this->repoDanClone();

        $this->assertSame([['name' => 'uji', 'path' => $clone]], $this->updater($clone)->repos());
    }

    public function test_auto_switch_defaults_to_on(): void
    {
        $this->assertTrue(app(UpdatePolicy::class)->autoEnabled());

        app(UpdatePolicy::class)->setAutoEnabled(false);

        $this->assertFalse(app(UpdatePolicy::class)->autoEnabled());
    }

    public function test_incoming_commits_are_listed(): void
    {
        [$kerja, $clone] = $this->repoDanClone();

        file_put_contents($kerja.'/README.md', "dua\n");
        $this->commit($kerja, 'pesan yang harus terlihat');
        $this->git($kerja, ['git', 'push', 'origin', 'HEAD:main']);

        (new GitRepo($clone))->fetch();

        $this->assertStringContainsString('pesan yang harus terlihat', implode("\n", (new GitRepo($clone))->incoming()));
    }
}
