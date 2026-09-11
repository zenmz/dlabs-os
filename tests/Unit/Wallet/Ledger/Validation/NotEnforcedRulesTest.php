<?php

namespace Tests\Unit\Wallet\Ledger\Validation;

use App\Wallet\Ledger\Action;
use App\Wallet\Ledger\State\LedgerState;
use App\Wallet\Ledger\Validation\Rule;
use App\Wallet\Ledger\Validation\RuleOutcome;
use PHPUnit\Framework\TestCase;
use Tests\Unit\Wallet\Concerns\BuildsValidationScenario;

/**
 * Himpunan aturan yang **belum ditegakkan** dikunci sebagai konstanta.
 *
 * Test ini memerah ke dua arah, dan itu seluruh gunanya: merah kalau seseorang
 * menambahkan aturan yang diam-diam tak ditegakkan, dan merah kalau seseorang
 * mematikan penegakan yang sudah ada. Tanpanya, `NotEnforced` cuma lubang yang
 * berpakaian seperti keputusan — dan lubang jenis ini tidak menimbulkan error
 * di sisi mana pun: node yang melewatinya dan node yang menegakkannya sama-sama
 * diam sampai salah satu menerima block yang ditolak yang lain.
 *
 * Konvensinya sendiri sudah dikunci di
 * `docs/ADR.md` ADR-441.
 */
class NotEnforcedRulesTest extends TestCase
{
    use BuildsValidationScenario;

    /** #2 menunggu rantai cert issuer (F7), #13 menunggu IssuerQuorumCert (F6). */
    private const array BELUM_DITEGAKKAN = [2, 13];

    protected function setUp(): void
    {
        parent::setUp();
        $this->bootScenario();
    }

    public function test_persis_dua_aturan_yang_belum_ditegakkan(): void
    {
        [$block, $sig] = $this->signedBlock(0, [$this->authorizedTx(Action::AccountOpen, 'budi', 0)]);

        $report = $this->validator()->validateBlock($block, null, LedgerState::empty(), $this->issuerPubkey(), $sig);

        $this->assertSame(
            self::BELUM_DITEGAKKAN,
            $report->notEnforcedNumbers(),
            'himpunan aturan yang belum ditegakkan berubah — kalau itu disengaja, ubah konstanta ini DAN catat di docs/ADR.md ADR-441',
        );
    }

    public function test_setiap_aturan_yang_belum_ditegakkan_menyebut_apa_yang_ditunggunya(): void
    {
        [$block, $sig] = $this->signedBlock(0, [$this->authorizedTx(Action::AccountOpen, 'budi', 0)]);
        $report = $this->validator()->validateBlock($block, null, LedgerState::empty(), $this->issuerPubkey(), $sig);

        foreach ($report->results as $result) {
            if ($result->outcome !== RuleOutcome::NotEnforced) {
                continue;
            }

            // "Belum ditegakkan" tanpa menyebut apa yang ditunggu tidak punya
            // tanggal jatuh tempo, dan yang begitu tidak pernah dikerjakan.
            $this->assertNotSame('', $result->detail, "aturan #{$result->rule->number()} tak menyebut apa yang ditunggunya");
            $this->assertMatchesRegularExpression('/F\d/', $result->detail, "aturan #{$result->rule->number()} tak menyebut fasenya");
        }
    }

    public function test_belum_ditegakkan_tidak_terhitung_sebagai_kegagalan(): void
    {
        [$block, $sig] = $this->signedBlock(0, [$this->authorizedTx(Action::AccountOpen, 'budi', 0)]);
        $report = $this->validator()->validateBlock($block, null, LedgerState::empty(), $this->issuerPubkey(), $sig);

        // Dua pertanyaan yang berbeda sengaja tidak dilebur jadi satu boolean:
        // "sah menurut yang bisa kuperiksa" dan "apa yang tak bisa kuperiksa".
        $this->assertTrue($report->isAcceptable());
        $this->assertSame([], $report->failedNumbers());
        $this->assertNotSame([], $report->notEnforcedNumbers());
    }

    public function test_seluruh_aturan_1_sampai_13_terwakili_di_laporan(): void
    {
        [$block, $sig] = $this->signedBlock(0, [$this->authorizedTx(Action::AccountOpen, 'budi', 0)]);
        $report = $this->validator()->validateBlock($block, null, LedgerState::empty(), $this->issuerPubkey(), $sig);

        // Aturan yang hilang dari laporan tak akan pernah muncul di daftar
        // manapun — bukan sebagai lulus, bukan pula sebagai celah.
        $dilaporkan = array_map(fn ($r) => $r->rule->number(), $report->results);
        sort($dilaporkan);

        $this->assertSame(range(1, 13), $dilaporkan);
        $this->assertCount(count(Rule::cases()), $report->results);
    }
}
