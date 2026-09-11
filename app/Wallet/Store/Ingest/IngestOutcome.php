<?php

namespace App\Wallet\Store\Ingest;

/**
 * Empat nasib sebuah event yang masuk. Empat, bukan dua, karena "belum bisa
 * diproses" (quarantine) dan "sudah pernah" (duplicate) bukan kegagalan — dan
 * menyamakannya dengan `invalid` membuat catch-up yang sehat terlihat seperti
 * serangan.
 */
enum IngestOutcome: string
{
    case Valid = 'valid';
    case Quarantined = 'quarantined';
    case Duplicate = 'duplicate';
    case Invalid = 'invalid';
}
