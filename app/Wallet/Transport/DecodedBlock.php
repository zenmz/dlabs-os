<?php

namespace App\Wallet\Transport;

use App\Wallet\Ledger\PoolBlock;

/**
 * Hasil decode satu amplop block: header yang sudah jadi objek + signature
 * issuer-nya.
 *
 * Signature dipisah dari `PoolBlock` karena memang bukan bagian dari yang
 * ditandatangani ({@see PoolBlock::payload()} tak memuatnya). Menyatukannya di
 * satu objek akan menggoda orang menyimpannya di payload, dan saat itu terjadi
 * `block_hash` berubah setiap kali block ditandatangani ulang.
 */
final readonly class DecodedBlock
{
    public function __construct(
        public PoolBlock $block,
        public string $issuerSignature,
    ) {}
}
