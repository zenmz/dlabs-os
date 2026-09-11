<?php

namespace Tests\Feature\Wallet;

use App\Support\Canonical;
use App\Wallet\Amount\FineMg;
use App\Wallet\Holder\ChallengeQrPayload;
use App\Wallet\Ledger\Action;
use App\Wallet\Ledger\Credit;
use App\Wallet\Ledger\CreditRole;
use App\Wallet\Ledger\Debit;
use App\Wallet\Ledger\LedgerTransaction;
use App\Wallet\Store\Models\DirectoryEventRecord;
use App\Wallet\Store\Models\WalletBindingRecord;
use DLabs\DWalletIssuerKit\Store\Models\IssuedBlock;
use DLabs\DWalletIssuerKit\Store\Models\IssuedTransaction;
use DLabs\DWalletIssuerKit\Store\Models\RegistrationJournalEntry;
use Illuminate\Foundation\Testing\RefreshDatabase;
use RecursiveDirectoryIterator;
use RecursiveIteratorIterator;
use Tests\Feature\Wallet\Concerns\BuildsIssuanceScenario;
use Tests\TestCase;

/**
 * **Private key tidak pernah meninggalkan device — diperiksa dari PAYLOAD,
 * bukan dari kode** (12-wallet-creation.md §2, gate G2).
 *
 * Perbedaan itu yang membuat test ini ada. Review kode membuktikan bahwa
 * penulisnya tidak bermaksud membocorkan; yang perlu dibuktikan adalah bahwa
 * byte-nya memang tidak ada di sana. Karena itu yang dicari bukan nama field
 * (`private_key`, `seed`) melainkan **nilai seed yang benar-benar dipakai
 * skenario ini**, sebagai substring — hex maupun base64, huruf besar maupun
 * kecil. Field bernama polos yang kebetulan berisi kunci akan tetap tertangkap.
 */
class NoPrivateKeyEgressTest extends TestCase
{
    use BuildsIssuanceScenario, RefreshDatabase;

    protected function setUp(): void
    {
        parent::setUp();
        $this->bootIssuance();
    }

    /** @return list<string> semua bentuk seed privat yang tak boleh muncul di mana pun */
    private function bentukRahasia(): array
    {
        $seeds = array_filter([
            $this->bundle->masterSeedHex,
            $this->bundle->spendSeedHex,
            $this->bundle->recoverySeedHex,
            $this->memberIdentitySeed,
            $this->issuerSeed,
        ]);

        $bentuk = [];

        foreach ($seeds as $seed) {
            $bentuk[] = $seed;
            $bentuk[] = strtoupper($seed);
            $bentuk[] = base64_encode(hex2bin($seed));
        }

        return $bentuk;
    }

    private function assertBersih(string $haystack, string $konteks): void
    {
        foreach ($this->bentukRahasia() as $rahasia) {
            $this->assertStringNotContainsString(
                $rahasia,
                $haystack,
                "materi privat bocor di {$konteks}",
            );
        }
    }

    public function test_penjaga_ini_benar_benar_bisa_merah(): void
    {
        // Tanpa ini, seluruh test di bawah bisa hijau karena pencariannya salah
        // tulis dan tak pernah cocok apa pun.
        $bocor = json_encode(['catatan' => 'kunci: '.$this->bundle->masterSeedHex]);
        $tertangkap = false;

        foreach ($this->bentukRahasia() as $rahasia) {
            if (str_contains($bocor, $rahasia)) {
                $tertangkap = true;
                break;
            }
        }

        $this->assertTrue($tertangkap, 'pencarian materi privat tidak mengenali kebocoran yang jelas-jelas ada');
    }

    public function test_registration_request_dan_signature_tidak_membawa_kunci_privat(): void
    {
        $request = $this->request();
        [$master, $member] = $this->signatures($request);

        $this->assertBersih(Canonical::encode($request->payload()), 'payload WalletRegistrationRequest');
        $this->assertBersih($master, 'master_signature');
        $this->assertBersih($member, 'member_signature');
    }

    public function test_seluruh_baris_yang_disimpan_issuer_tidak_membawa_kunci_privat(): void
    {
        $receipt = $this->registerHappyPath();

        $tabel = [
            'binding' => WalletBindingRecord::query()->get()->toJson(),
            'directory' => DirectoryEventRecord::query()->get()->toJson(),
            'jurnal' => RegistrationJournalEntry::query()->get()->toJson(),
            'block' => IssuedBlock::query()->get()->toJson(),
            'transaksi' => IssuedTransaction::query()->get()->toJson(),
            'receipt' => Canonical::encode($receipt->payload()),
        ];

        foreach ($tabel as $nama => $isi) {
            $this->assertBersih($isi, $nama);
        }
    }

    public function test_challenge_qr_tidak_membawa_kunci_privat(): void
    {
        $tx = new LedgerTransaction(
            intentRef: 'intent_0001',
            action: Action::Transfer,
            subjectAccountId: $this->bundle->accountId,
            subjectMemberId: $this->memberId,
            subjectBindingRef: 'binding_budi',
            accountSeq: 1,
            debits: [new Debit($this->memberId, $this->bundle->accountId, 'binding_budi', FineMg::of(1_000))],
            credits: [new Credit('member_rani', 'acct_rani', 'binding_rani', FineMg::of(1_000), CreditRole::Recipient)],
            policyBundleHash: str_repeat('b2', 32),
            acceptedAt: 1_767_400_300,
            issuerSequence: 5,
        );

        $qr = ChallengeQrPayload::forTransaction($tx, 'nonce-uji');

        $this->assertBersih(json_encode($qr->toArray()), 'ChallengeQrPayload');
        $this->assertBersih(Canonical::encode($tx->payload()), 'payload LedgerTransaction');
    }

    public function test_tak_ada_payload_di_app_wallet_yang_menyebut_materi_privat(): void
    {
        // Penjaga STRUKTURAL, melengkapi pemeriksaan nilai di atas: yang di atas
        // membuktikan skenario hari ini bersih, yang ini menjaga skenario yang
        // belum ditulis. Sebuah `payload()` yang suatu hari menyertakan seed
        // akan lolos semua test fungsional dan cuma ketahuan di sini.
        $temuan = [];
        $iterator = new RecursiveIteratorIterator(new RecursiveDirectoryIterator(dirname(__DIR__, 3).'/app/Wallet'));

        foreach ($iterator as $file) {
            if (! $file->isFile() || $file->getExtension() !== 'php') {
                continue;
            }

            $isi = file_get_contents($file->getPathname());

            foreach ($this->payloadBodies($isi) as $body) {
                foreach (['SeedHex', 'privateKey', 'private_key', 'secretKey', 'secret_key'] as $terlarang) {
                    if (str_contains($body, $terlarang)) {
                        $temuan[] = basename($file->getPathname()).' → '.$terlarang;
                    }
                }
            }
        }

        $this->assertSame([], $temuan, "payload() menyebut materi privat:\n".implode("\n", $temuan));
    }

    public function test_penjaga_struktural_ini_juga_bisa_merah(): void
    {
        // Penjaga di atas memindai isi METHOD, bukan seluruh berkas — batas itu
        // perlu (deklarasi `signWith(string $secretSeedHex)` di SignedStruct
        // bukan kebocoran), dan batas yang salah tarik membuat penjaganya buta.
        // Karena itu pemotongnya diuji sendiri.
        $contoh = <<<'PHP'
            public function payload(): array
            {
                return ['seed' => $this->masterSeedHex];
            }

            public function signWith(string $secretSeedHex): string
            {
                return '';
            }
        PHP;

        $bodies = $this->payloadBodies($contoh);

        $this->assertCount(1, $bodies, 'pemotong body payload() menangkap jumlah method yang salah');
        $this->assertStringContainsString('masterSeedHex', $bodies[0]);
        $this->assertStringNotContainsString('secretSeedHex', $bodies[0], 'pemotong ikut menyeret method di bawahnya');
    }

    /**
     * Isi tiap `payload(): array` yang PUNYA badan — deklarasi abstrak dilewati,
     * dan potongannya berhenti di penutup method, bukan di akhir berkas.
     *
     * @return list<string>
     */
    private function payloadBodies(string $source): array
    {
        $bodies = [];
        $offset = 0;

        while (($pos = strpos($source, 'public function payload(): array', $offset)) !== false) {
            $offset = $pos + 1;

            // Deklarasi abstrak tak punya badan — melewatkannya bukan
            // kelonggaran, ia memang tak berisi apa pun.
            if (str_contains(substr($source, max(0, $pos - 12), 12), 'abstract')) {
                continue;
            }

            $open = strpos($source, '{', $pos);

            if ($open === false) {
                continue;
            }

            $depth = 0;
            $len = strlen($source);

            for ($i = $open; $i < $len; $i++) {
                if ($source[$i] === '{') {
                    $depth++;
                } elseif ($source[$i] === '}') {
                    $depth--;

                    if ($depth === 0) {
                        $bodies[] = substr($source, $open, $i - $open + 1);
                        break;
                    }
                }
            }
        }

        return $bodies;
    }
}
