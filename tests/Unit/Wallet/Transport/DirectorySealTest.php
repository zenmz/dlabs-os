<?php

namespace Tests\Unit\Wallet\Transport;

use App\Support\Canonical;
use App\Wallet\DomainSeparation;
use App\Wallet\Transport\DirectorySeal;
use App\Wallet\Transport\MemberKeyEnvelope;
use App\Wallet\Transport\SealOpenFailed;
use App\Wallet\Transport\WalletTopic;
use PHPUnit\Framework\TestCase;

/**
 * Kerahasiaan payload directory — lapisan yang HARUS ada karena `FeedEvent`
 * kernel ditandatangani tapi **tidak** dienkripsi.
 *
 * Yang diperiksa di sini bukan "fungsi enkripsinya jalan" (itu libsodium, bukan
 * kita), melainkan hal-hal yang bisa kita rusak sendiri: amplop yang dipindah
 * ke feed lain, amplop yang diaku sebagai objek lain, dan amplop yang diberikan
 * kepada orang yang bukan penerimanya.
 */
class DirectorySealTest extends TestCase
{
    private const FEED = 'dwallet:pool:kencana:directory';

    public function test_isi_terbaca_kembali_oleh_pemegang_kunci_epoch(): void
    {
        $key = DirectorySeal::generateKeyHex();
        $payload = ['member_id' => 'member_budi', 'status' => 'active'];

        $sealed = DirectorySeal::seal($payload, $key, self::FEED, 3, DomainSeparation::OBJECT_MEMBERSHIP_CERT);

        $this->assertSame(
            $payload,
            DirectorySeal::open($sealed, $key, self::FEED, DomainSeparation::OBJECT_MEMBERSHIP_CERT),
        );
    }

    public function test_yang_lewat_kabel_tak_memuat_isi_dalam_bentuk_terbaca(): void
    {
        $key = DirectorySeal::generateKeyHex();

        $sealed = DirectorySeal::seal(
            ['member_id' => 'member_budi', 'display_name' => 'Budi Santoso', 'contact' => 'endpoint_rahasia'],
            $key,
            self::FEED,
            1,
            DomainSeparation::OBJECT_MEMBERSHIP_CERT,
        );

        // Diperiksa dari BYTE amplopnya, bukan dari membaca kode enkripsi:
        // pemeriksaan yang membaca kode akan tetap hijau di hari seseorang
        // menambahkan satu field "untuk memudahkan debugging" di luar segel.
        $wire = json_encode($sealed);

        foreach (['member_budi', 'Budi Santoso', 'endpoint_rahasia'] as $rahasia) {
            $this->assertStringNotContainsString($rahasia, (string) $wire);
        }
    }

    public function test_amplop_yang_dipindah_ke_feed_lain_gagal_dibuka(): void
    {
        $key = DirectorySeal::generateKeyHex();
        $sealed = DirectorySeal::seal(['x' => 1], $key, self::FEED, 2, DomainSeparation::OBJECT_MEMBERSHIP_CERT);

        $this->expectException(SealOpenFailed::class);

        DirectorySeal::open($sealed, $key, WalletTopic::directoryFeedId('pool_lain'), DomainSeparation::OBJECT_MEMBERSHIP_CERT);
    }

    public function test_amplop_yang_diaku_sebagai_objek_lain_gagal_dibuka(): void
    {
        $key = DirectorySeal::generateKeyHex();
        $sealed = DirectorySeal::seal(['x' => 1], $key, self::FEED, 2, DomainSeparation::OBJECT_MEMBERSHIP_CERT);

        // Ancaman yang lebih halus dari kunci salah: byte-nya sah, pengirimnya
        // sah, tapi penerima diarahkan menafsirkannya sebagai jenis objek lain.
        $this->expectException(SealOpenFailed::class);

        DirectorySeal::open($sealed, $key, self::FEED, DomainSeparation::OBJECT_WALLET_BINDING_CERT);
    }

    public function test_ciphertext_yang_diubah_satu_karakter_ditolak(): void
    {
        $key = DirectorySeal::generateKeyHex();
        $sealed = DirectorySeal::seal(['x' => 1], $key, self::FEED, 2, DomainSeparation::OBJECT_MEMBERSHIP_CERT);

        $raw = base64_decode($sealed['ciphertext'], true);
        $raw[0] = $raw[0] === "\x00" ? "\x01" : "\x00";
        $sealed['ciphertext'] = base64_encode($raw);

        $this->expectException(SealOpenFailed::class);

        DirectorySeal::open($sealed, $key, self::FEED, DomainSeparation::OBJECT_MEMBERSHIP_CERT);
    }

    public function test_amplop_kunci_epoch_hanya_terbuka_oleh_pemiliknya(): void
    {
        $key = DirectorySeal::generateKeyHex();

        $anggotaSeed = bin2hex(random_bytes(32));
        $orangLuarSeed = bin2hex(random_bytes(32));

        $amplop = MemberKeyEnvelope::sealFor($key, Canonical::keypairFromSeed($anggotaSeed)['public_hex']);

        $this->assertSame($key, MemberKeyEnvelope::open($amplop, $anggotaSeed));

        // Inilah bentuk konkret "bukan anggota pool": orang luar menerima byte
        // yang sama persis dan berhenti di sini.
        $this->expectException(SealOpenFailed::class);
        MemberKeyEnvelope::open($amplop, $orangLuarSeed);
    }

    public function test_alasan_gagal_dibedakan_bukan_disamakan(): void
    {
        $amplop = MemberKeyEnvelope::sealFor(
            DirectorySeal::generateKeyHex(),
            Canonical::keypairFromSeed(bin2hex(random_bytes(32)))['public_hex'],
        );

        try {
            MemberKeyEnvelope::open($amplop, bin2hex(random_bytes(32)));
            $this->fail('amplop orang lain seharusnya gagal dibuka');
        } catch (SealOpenFailed $e) {
            // "Bukan anggota" harus bisa dibedakan dari "byte-nya rusak":
            // yang pertama normal, yang kedua temuan. Menyamakannya membuat
            // serangan terlihat seperti keterlambatan jaringan.
            $this->assertSame(SealOpenFailed::REASON_NOT_A_MEMBER, $e->reason);
        }
    }
}
