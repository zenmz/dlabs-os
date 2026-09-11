<?php

namespace App\Wallet\Amount;

use InvalidArgumentException;
use JsonSerializable;

/**
 * Kuantitas logam dalam `fine_milligram` — **unsigned integer**, satu-satunya
 * unit nilai yang sah di DWallet (05-design-invariants.md §6: "float, karat,
 * persen, dan fiat tidak menjadi unit saldo").
 *
 * Kenapa value object, bukan `int` telanjang: kriteria kelulusan F0 menuntut
 * "nol float di seluruh jalur nilai". Itu butuh **satu titik penegakan** yang
 * menolak float/negatif/overflow, bukan disiplin tiap penulis kode — dan titik
 * itu adalah kelas ini.
 *
 * Soal overflow: PHP tidak me-wrap integer 64-bit, ia mempromosikannya jadi
 * float diam-diam. Itu justru berbahaya di sini (nilai jadi tidak eksak tanpa
 * satu pun error), jadi hasil penjumlahan yang bukan `int` lagi diperlakukan
 * sebagai overflow dan ditolak keras. Bandingkan cacat sejenis di daemon Rust
 * (rilis tanpa overflow-checks membungkus u64::MAX jadi angka kecil dan
 * meloloskan kuota) — kelas cacatnya sama: aritmetika yang gagal diam-diam.
 */
final readonly class FineMg implements JsonSerializable
{
    private function __construct(public int $value) {}

    /**
     * @param  int  $value  WAJIB integer PHP. Float — termasuk float yang
     *                      "kebetulan bulat" seperti 1.0 — ditolak oleh tipe
     *                      parameter di mode strict maupun oleh cek eksplisit
     *                      di {@see self::from()}.
     */
    public static function of(int $value): self
    {
        if ($value < 0) {
            throw new InvalidArgumentException("fine_mg tidak boleh negatif: {$value}");
        }

        return new self($value);
    }

    public static function zero(): self
    {
        return new self(0);
    }

    /**
     * Pintu masuk untuk nilai yang datangnya dari luar (JSON wire, DB, input
     * user) dan tipenya belum dijamin. Sengaja ketat: float, string desimal,
     * string berspasi, `true`, dan `null` semuanya ditolak — bukan di-cast.
     */
    public static function from(mixed $value): self
    {
        if (is_int($value)) {
            return self::of($value);
        }

        if (is_string($value) && $value !== '' && ctype_digit($value)) {
            // String digit murni yang melebihi PHP_INT_MAX akan jadi float saat
            // di-cast — tangkap di sini, jangan biarkan lolos sebagai nilai
            // yang tidak eksak.
            $asInt = (int) $value;

            if ((string) $asInt !== $value) {
                throw new InvalidArgumentException("fine_mg melewati batas integer 64-bit: {$value}");
            }

            return self::of($asInt);
        }

        throw new InvalidArgumentException(
            'fine_mg wajib integer (atau string digit murni), bukan '.get_debug_type($value)
        );
    }

    public function plus(self $other): self
    {
        $sum = $this->value + $other->value;

        if (! is_int($sum)) {
            throw new InvalidArgumentException('Penjumlahan fine_mg melewati batas integer 64-bit.');
        }

        return new self($sum);
    }

    public function minus(self $other): self
    {
        if ($other->value > $this->value) {
            throw new InvalidArgumentException(
                "Pengurangan fine_mg menghasilkan nilai negatif: {$this->value} - {$other->value}"
            );
        }

        return new self($this->value - $other->value);
    }

    /** @param  iterable<self>  $amounts */
    public static function sum(iterable $amounts): self
    {
        $total = self::zero();

        foreach ($amounts as $amount) {
            $total = $total->plus($amount);
        }

        return $total;
    }

    public function equals(self $other): bool
    {
        return $this->value === $other->value;
    }

    public function isZero(): bool
    {
        return $this->value === 0;
    }

    public function greaterThan(self $other): bool
    {
        return $this->value > $other->value;
    }

    public function atLeast(self $other): bool
    {
        return $this->value >= $other->value;
    }

    public function toInt(): int
    {
        return $this->value;
    }

    public function jsonSerialize(): int
    {
        return $this->value;
    }

    public function __toString(): string
    {
        return (string) $this->value;
    }
}
