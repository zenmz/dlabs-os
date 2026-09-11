<?php

namespace Tests\Unit\Wallet\Transport;

use App\Wallet\Ledger\Action;
use App\Wallet\Ledger\LedgerTransaction;
use App\Wallet\Ledger\PoolBlock;
use App\Wallet\Transport\MalformedEnvelope;
use App\Wallet\Transport\WireCodec;
use PHPUnit\Framework\TestCase;

/**
 * Bentuk byte block di kabel: header signed + body terpisah.
 *
 * Pertanyaan yang dijawab test ini bukan "encode lalu decode menghasilkan objek
 * yang mirip", melainkan **apakah `block_hash`-nya sama persis** — kalau
 * berbeda satu byte, signature issuer tak akan pernah bisa diverifikasi
 * penerima, dan gejalanya "semua block ditolak" tanpa petunjuk kenapa.
 */
class WireCodecTest extends TestCase
{
    public function test_block_bolak_balik_menghasilkan_block_hash_yang_sama(): void
    {
        $block = $this->block();

        $decoded = WireCodec::decodeBlock(WireCodec::encodeBlock($block, 'sig-issuer'));

        $this->assertSame($block->blockHash(), $decoded->block->blockHash());
        $this->assertSame('sig-issuer', $decoded->issuerSignature);
        $this->assertTrue($decoded->block->bodyMatchesRoot());
    }

    public function test_body_yang_ditukar_ketahuan_dari_root_di_header(): void
    {
        $envelope = WireCodec::encodeBlock($this->block(), 'sig-issuer');

        // Header dibiarkan UTUH (jadi signature issuer-nya tetap sah); yang
        // ditukar cuma isinya. Ini bentuk serangan yang justru dimungkinkan oleh
        // pemisahan header/body, dan satu-satunya yang menahannya adalah
        // pemeriksaan root — bukan tanda tangan.
        $envelope['body'][0]['intent_ref'] = 'walletreg:penyusup';

        $decoded = WireCodec::decodeBlock($envelope);

        $this->assertSame($this->block()->blockHash(), $decoded->block->blockHash(), 'header tak boleh ikut berubah');
        $this->assertFalse($decoded->block->bodyMatchesRoot());
    }

    public function test_root_tidak_dihitung_ulang_dari_body_saat_decode(): void
    {
        $envelope = WireCodec::encodeBlock($this->block(), 'sig-issuer');
        $envelope['body'] = [];

        $decoded = WireCodec::decodeBlock($envelope);

        // Kalau `transactions_root` dihitung ulang dari body saat decode,
        // header dan body otomatis selalu cocok dan `bodyMatchesRoot()` berubah
        // jadi tautologi yang selalu benar — pemeriksaan yang paling ingin kita
        // punya justru yang pertama hilang.
        $this->assertFalse($decoded->block->bodyMatchesRoot());
    }

    public function test_amplop_yang_melewati_batas_append_kernel_ditolak_di_sini(): void
    {
        $transactions = [];

        for ($i = 0; $i < 2000; $i++) {
            $transactions[] = $this->transaction("walletreg:{$i}", $i);
        }

        $this->expectException(MalformedEnvelope::class);

        WireCodec::encodeBlock(
            PoolBlock::of('issuer_a', 'au-999-9', 1, 0, null, 1_767_400_000, 'tdcheckpoint_0', 'policy_v1', $transactions),
            'sig-issuer',
        );
    }

    public function test_block_satu_transaksi_pun_sudah_tak_muat_frame_siaran_gossip(): void
    {
        $envelope = WireCodec::encodeBlock($this->block(), 'sig-issuer');

        // Fakta yang lebih baik diketahui daripada diasumsikan: `FeedEvent.payload`
        // bertipe `Vec<u8>` dan disiarkan sebagai ARRAY ANGKA, jadi anggaran
        // frame 3584 byte tinggal ~770 byte payload — lebih kecil dari satu
        // transaksi. Block DWallet karena itu praktis SELALU lewat jalur ALPN
        // feed-sync. Test ini ada supaya kenyataan itu memerah kalau suatu saat
        // berubah, bukan supaya ia terlihat baik.
        $this->assertFalse(WireCodec::ridesLiveGossip($envelope));
        $this->assertGreaterThan(WireCodec::LIVE_GOSSIP_FRAME_BYTES, WireCodec::gossipFrameEstimate($envelope));
    }

    public function test_amplop_tanpa_field_wajib_melempar_bukan_diam(): void
    {
        $this->expectException(MalformedEnvelope::class);

        WireCodec::decodeBlock(['kind' => WireCodec::KIND_BLOCK, 'header' => ['issuer_id' => 'issuer_a'], 'body' => [], 'issuer_signature' => 'x']);
    }

    private function block(): PoolBlock
    {
        return PoolBlock::of(
            'issuer_a',
            'au-999-9',
            1,
            0,
            null,
            1_767_400_000,
            'tdcheckpoint_0',
            'policy_v1',
            [$this->transaction('walletreg:001', 0)],
        );
    }

    private function transaction(string $intentRef, int $sequence): LedgerTransaction
    {
        return new LedgerTransaction(
            intentRef: $intentRef,
            action: Action::AccountOpen,
            subjectAccountId: str_repeat('ab', 32),
            subjectMemberId: 'member_budi',
            subjectBindingRef: 'binding_001',
            accountSeq: 0,
            debits: [],
            credits: [],
            policyBundleHash: 'policy_v1',
            acceptedAt: 1_767_400_000,
            issuerSequence: $sequence,
        );
    }
}
