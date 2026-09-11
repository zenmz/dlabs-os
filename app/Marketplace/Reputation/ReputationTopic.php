<?php

namespace App\Marketplace\Reputation;

/**
 * Jenis pesan mailbox reputasi. App-nya menumpang `OrderTopic::APP`
 * (`dmarket-order`) karena permintaan countersign selalu ditujukan ke lawan
 * transaksi order tertentu — bukan siaran, dan bukan hubungan baru.
 */
final class ReputationTopic
{
    /** Penyaksi mengirim receipt sepihak, meminta pengakuan. */
    public const string MSG_RECEIPT = 'trade-receipt';

    /** Pihak yang dinilai mengembalikannya dalam keadaan sudah ikut ditandatangani. */
    public const string MSG_RECEIPT_COUNTERSIGNED = 'trade-receipt-countersigned';
}
