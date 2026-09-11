<?php

namespace Tests\Feature\DMarketLicensingKit\Issuance;

use App\Licensing\Governance\AuthorityEvent;
use DLabs\DMarketLicensingKit\Issuance\IssuanceJournal;
use Illuminate\Foundation\Testing\RefreshDatabase;
use RuntimeException;
use Tests\TestCase;

/**
 * Method IssuanceJournal (all/addSignatures/cancel) — dipakai
 * RootCeremonyController (orkestrasi HTTP root ceremony).
 * remember()/find()/markPublished() sudah teruji tak langsung
 * (dipakai RootCeremonyDraft/Publisher di RootCeremonyIssuanceTest).
 */
class IssuanceJournalTest extends TestCase
{
    use RefreshDatabase;

    public function test_all_mengembalikan_semua_entry(): void
    {
        $journal = new IssuanceJournal;
        $journal->remember('req-1', 'authority-event', AuthorityEvent::ACTION_CERT_REVOKE, ['event' => ['x' => 1]], str_repeat('aa', 32));
        $journal->remember('req-2', 'authority-event', AuthorityEvent::ACTION_CASCADE_REVOKE, ['event' => ['x' => 2]], str_repeat('bb', 32));

        $all = $journal->all();

        $this->assertCount(2, $all);
        $this->assertSame(['req-1', 'req-2'], $all->pluck('request_id')->sort()->values()->all());
    }

    public function test_add_signatures_replace_dan_persist(): void
    {
        $journal = new IssuanceJournal;
        $journal->remember('req-1', 'authority-event', AuthorityEvent::ACTION_CERT_REVOKE, ['event' => ['x' => 1]], str_repeat('aa', 32));

        $entry = $journal->addSignatures('req-1', [['key_id' => 'r1', 'signature' => 'sig1']]);
        $this->assertSame([['key_id' => 'r1', 'signature' => 'sig1']], $entry->collected_signatures);

        $entry = $journal->addSignatures('req-1', [
            ['key_id' => 'r1', 'signature' => 'sig1'],
            ['key_id' => 'r2', 'signature' => 'sig2'],
        ]);
        $this->assertCount(2, $journal->find('req-1')->collected_signatures);
        $this->assertCount(2, $entry->collected_signatures);
    }

    public function test_add_signatures_journal_tak_ditemukan_throws(): void
    {
        $journal = new IssuanceJournal;

        $this->expectException(RuntimeException::class);
        $journal->addSignatures('tak-ada', [['key_id' => 'r1', 'signature' => 'sig1']]);
    }

    public function test_cancel_menghapus_entry_pending(): void
    {
        $journal = new IssuanceJournal;
        $journal->remember('req-1', 'authority-event', AuthorityEvent::ACTION_CERT_REVOKE, ['event' => ['x' => 1]], str_repeat('aa', 32));

        $journal->cancel('req-1');

        $this->assertNull($journal->find('req-1'));
    }

    public function test_cancel_entry_published_ditolak(): void
    {
        $journal = new IssuanceJournal;
        $journal->remember('req-1', 'authority-event', AuthorityEvent::ACTION_CERT_REVOKE, ['event' => ['x' => 1]], str_repeat('aa', 32));
        $journal->markPublished('req-1');

        $this->expectException(RuntimeException::class);
        $this->expectExceptionMessage('sudah published');
        $journal->cancel('req-1');
    }

    public function test_cancel_journal_tak_ditemukan_throws(): void
    {
        $journal = new IssuanceJournal;

        $this->expectException(RuntimeException::class);
        $journal->cancel('tak-ada');
    }
}
