<?php

namespace Tests\Feature\Wallet;

use App\Support\Canonical;
use App\Wallet\Holder\HolderFreezeRequest;
use App\Wallet\Ledger\Fork\CanonicalView;
use App\Wallet\Ledger\LedgerTransaction;
use App\Wallet\Ledger\Validation\NodeValidator;
use App\Wallet\Store\BlockHydrator;
use App\Wallet\Store\Ingest\IngestOutcome;
use App\Wallet\Store\Ingest\LedgerIngestPipeline;
use App\Wallet\Store\Models\QuarantinedEventRecord;
use App\Wallet\Store\Models\ReplicaBlockRecord;
use App\Wallet\Store\Models\WalletAccountRecord;
use App\Wallet\Store\ReplicaBlockSource;
use App\Wallet\Store\StateRebuilder;
use App\Wallet\Store\Views\ConfiguredPolicyView;
use App\Wallet\Store\Views\SqliteTrustDirectoryView;
use App\Wallet\Store\Views\UnreceivedIntentRegistry;
use App\Wallet\Store\Views\UnreceivedReserveView;
use App\Wallet\Transport\WireCodec;
use DLabs\DWalletIssuerKit\Issuance\FreezeService;
use DLabs\DWalletIssuerKit\Store\Models\IssuedBlock;
use DLabs\DWalletIssuerKit\Store\Models\IssuedTransaction;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Illuminate\Support\Facades\DB;
use Tests\Feature\Wallet\Concerns\BuildsIssuanceScenario;
use Tests\TestCase;

/**
 * Sisi TERIMA replikasi: block yang datang lewat kabel diperiksa, dikarantina,
 * atau ditolak — dan state yang dibangun replika harus sama dengan milik
 * penerbitnya.
 *
 * **Batas test ini, dinyatakan di depan:** penerbit dan replika di sini berbagi
 * satu proses dan satu database (tabel berbeda, jalur kode berbeda). Yang
 * dibuktikan adalah logikanya; yang TIDAK dibuktikan adalah bahwa byte-nya
 * benar-benar sampai lewat mesh, bahwa peer yang bukan kontak tak menerima
 * apa-apa, dan bahwa catch-up bekerja setelah node mati. Ketiganya cuma bisa
 * dibuktikan di harness multi-node — dan memang di sanalah kelulusan F3
 * ditentukan, bukan di berkas ini.
 */
class LedgerReplicationTest extends TestCase
{
    use BuildsIssuanceScenario, RefreshDatabase;

    protected function setUp(): void
    {
        parent::setUp();
        $this->bootIssuance();
        $this->seedDirectoryRow();
    }

    public function test_block_yang_sah_diterima_dan_state_replika_sama_dengan_penerbitnya(): void
    {
        $receipt = $this->registerHappyPath();

        $hasil = $this->pipeline()->ingest($this->envelopeFor(0), time());

        $this->assertSame(IngestOutcome::Valid, $hasil->outcome, $hasil->reason ?? '');

        $penerbit = (new StateRebuilder)->rebuild('issuer_a');
        $replika = (new StateRebuilder(new ReplicaBlockSource))->rebuild('issuer_a');

        // Dibandingkan ROOT-nya, bukan jumlah barisnya: dua state bisa punya
        // jumlah account yang sama dan isi yang berbeda, dan justru perbedaan
        // itu yang berbahaya.
        $this->assertSame($penerbit->accountStateRoot(), $replika->accountStateRoot());
        $this->assertNotNull($replika->account($receipt->accountId));
    }

    public function test_body_yang_ditukar_ditolak_walau_header_masih_ditandatangani_issuer(): void
    {
        $this->registerHappyPath();

        $envelope = $this->envelopeFor(0);
        $envelope['body'][0]['subject_account_id'] = str_repeat('ff', 32);

        $hasil = $this->pipeline()->ingest($envelope, time());

        $this->assertSame(IngestOutcome::Invalid, $hasil->outcome);
        $this->assertStringContainsString('transactions_root', (string) $hasil->reason);
        $this->assertSame(0, ReplicaBlockRecord::query()->count());
    }

    public function test_signature_dari_kunci_lain_ditolak(): void
    {
        $this->registerHappyPath();

        $envelope = $this->envelopeFor(0);
        $blockLain = BlockHydrator::fromHeader($envelope['header'], []);
        $envelope['issuer_signature'] = $blockLain->signWith(bin2hex(random_bytes(32)));

        $hasil = $this->pipeline()->ingest($envelope, time());

        $this->assertSame(IngestOutcome::Invalid, $hasil->outcome);
        $this->assertStringContainsString('signature issuer', (string) $hasil->reason);
    }

    public function test_anak_yang_tiba_sebelum_induknya_dikarantina_lalu_terbuka_sendiri(): void
    {
        $this->registerHappyPath('walletreq_0001');
        $this->freezeAccountToMakeSecondBlock();

        $pipeline = $this->pipeline();

        // Block 1 duluan — di gossip ini keadaan normal, bukan pengecualian.
        $anak = $pipeline->ingest($this->envelopeFor(1), time());

        $this->assertSame(IngestOutcome::Quarantined, $anak->outcome);
        $this->assertSame(1, QuarantinedEventRecord::query()->count());
        $this->assertSame(0, ReplicaBlockRecord::query()->count(), 'yang dikarantina tak boleh ikut tersimpan');

        // Induknya menyusul, lalu karantina diputar ulang.
        $pipeline->ingest($this->envelopeFor(0), time());
        $terbuka = $pipeline->reprocessQuarantine(time());

        $this->assertSame(1, $terbuka);
        $this->assertSame(0, QuarantinedEventRecord::query()->count());
        $this->assertSame(2, ReplicaBlockRecord::query()->count());

        $view = (new ReplicaBlockSource)->canonicalView('issuer_a');
        $this->assertSame(CanonicalView::STOP_HEAD, $view->stopReason);
        $this->assertSame(1, $view->head()?->sequence);
    }

    public function test_kiriman_ulang_tidak_pernah_jadi_block_kedua(): void
    {
        $this->registerHappyPath();
        $pipeline = $this->pipeline();

        $pipeline->ingest($this->envelopeFor(0), time());
        $ulang = $pipeline->ingest($this->envelopeFor(0), time());

        $this->assertSame(IngestOutcome::Duplicate, $ulang->outcome);
        $this->assertSame(1, ReplicaBlockRecord::query()->count());
    }

    public function test_dua_block_untuk_sequence_sama_disimpan_keduanya_dan_tak_satu_pun_final(): void
    {
        $this->registerHappyPath();

        $pipeline = $this->pipeline();
        $pipeline->ingest($this->envelopeFor(0), time());

        // Kembaran: header sama kecuali `created_at`, body sama, ditandatangani
        // issuer yang sama — equivocation, bukan pemalsuan.
        $envelope = $this->envelopeFor(0);
        $envelope['header']['created_at'] = $envelope['header']['created_at'] + 1;
        $kembar = BlockHydrator::fromHeader($envelope['header'], $this->transactionsOf(0));
        $envelope['issuer_signature'] = $kembar->signWith($this->issuerSeed);

        $hasil = $pipeline->ingest($envelope, time());

        $this->assertSame(IngestOutcome::Valid, $hasil->outcome, 'cabang kedua harus TERSIMPAN — ia bukti equivocation');
        $this->assertSame(2, ReplicaBlockRecord::query()->count());

        $view = (new ReplicaBlockSource)->canonicalView('issuer_a');

        $this->assertTrue($view->isForked());
        $this->assertSame([], $view->blocks, 'fork di sequence 0 berarti tak ada satu pun block yang boleh final');
        $this->assertCount(2, $pipeline->forkedSlots('issuer_a')['1:0']);
    }

    /** Directory minimal supaya `NodeValidator` bisa menilai member/binding. */
    private function seedDirectoryRow(): void
    {
        DB::table('dwallet_memberships')->insert([
            'member_id' => $this->memberId,
            'pool_id' => $this->poolId,
            'member_identity_pubkey' => $this->views->memberships[$this->memberId]->memberIdentityPubkey,
            'member_profile_hash' => str_repeat('a1', 32),
            'endorsement_refs' => json_encode(['endorsement_rani', 'endorsement_dedi']),
            'status' => 'active',
            'valid_from' => 1_767_312_000,
            'effective_sequence' => 0,
            'issuer_id' => 'issuer_a',
            'payload' => json_encode($this->views->memberships[$this->memberId]->payload()),
            'issuer_signature' => 'sig',
            'recorded_at' => 1_767_312_000,
        ]);
    }

    private function freezeAccountToMakeSecondBlock(): void
    {
        $account = WalletAccountRecord::query()->firstOrFail();

        (new FreezeService(
            'issuer_a',
            $this->issuerSeed,
            'assetspec_gold_995_v1',
            str_repeat('b2', 32),
        ))->apply(
            new HolderFreezeRequest(
                requestId: 'freeze_001',
                accountId: $account->account_id,
                initiatedBy: HolderFreezeRequest::BY_SPEND_KEY,
                guardianMemberId: null,
                reason: 'uji replikasi',
                requestedAt: 1_767_400_300,
            ),
            'sig-holder',
            null,
            1_767_400_300,
        );
    }

    /** @return array<string, mixed> */
    private function envelopeFor(int $sequence): array
    {
        $row = IssuedBlock::query()->where('sequence', $sequence)->firstOrFail();

        return WireCodec::encodeBlock(
            BlockHydrator::fromHeader($row->header, $this->transactionsOf($sequence)),
            $row->issuer_signature,
        );
    }

    /** @return list<LedgerTransaction> */
    private function transactionsOf(int $sequence): array
    {
        $row = IssuedBlock::query()->where('sequence', $sequence)->firstOrFail();

        return IssuedTransaction::query()
            ->where('block_hash', $row->block_hash)
            ->orderBy('position')
            ->get()
            ->map(fn (IssuedTransaction $tx) => LedgerTransaction::fromPayload($tx->payload))
            ->all();
    }

    private function pipeline(): LedgerIngestPipeline
    {
        return new LedgerIngestPipeline(
            $this->poolId,
            Canonical::keypairFromSeed($this->issuerSeed)['public_hex'],
            new NodeValidator(
                new SqliteTrustDirectoryView,
                new UnreceivedIntentRegistry,
                new UnreceivedReserveView,
                new ConfiguredPolicyView(str_repeat('b2', 32)),
            ),
            new ReplicaBlockSource,
        );
    }
}
