<?php

namespace App\Plugins\DMarket\Order;

use App\Commerce\Order\Models\OrderRecord;
use App\Commerce\Order\OrderVertical;
use App\Plugins\DMarket\Catalog\Models\StoredVendorOffer;
use Illuminate\Database\Eloquent\Builder;

/**
 * Menjawab satu pertanyaan: order ini ditujukan ke cert penjual yang mana?
 *
 * Jawabannya SELALU diturunkan lokal — dari kolom `seller_cert_id` yang diisi
 * saat order masuk, atau (untuk baris lama/hasil restore) dari `offer_hash` di
 * `request_json` yang ditelusuri ke katalog terverifikasi. Tak pernah dari
 * field yang dikirim lawan bicara: pengirim tak boleh bisa mengklaim dirinya
 * cert lain.
 *
 * Dipakai dua arah: memfilter inbox tiap panel penjual, dan menggerbangi
 * `LicenseOrderApproval::approve()` supaya lisensi tak pernah terbit atas nama
 * cert yang bukan pemilik offer.
 */
final class OrderSellerResolver
{
    public function sellerCertIdOf(OrderRecord $record): ?string
    {
        $stored = $record->seller_cert_id;
        if ($stored !== null && $stored !== '') {
            return $stored;
        }

        return self::certIdFromOfferHash(($record->request_json ?? [])['offer_hash'] ?? null);
    }

    public static function certIdFromOfferHash(?string $offerHash): ?string
    {
        if ($offerHash === null || $offerHash === '') {
            return null;
        }

        return StoredVendorOffer::query()->whereKey($offerHash)->value('seller_cert_id');
    }

    /**
     * Inbox order lisensi milik cert-cert ini.
     *
     * Satu subquery, bukan lookup per baris — dan `whereNull` di cabang kedua
     * memastikan JSON-path hanya menyentuh baris lama yang kolomnya belum
     * terisi.
     *
     * @param  string[]  $certIds
     */
    public static function licenseInboxFor(array $certIds): Builder
    {
        return OrderRecord::query()
            ->where('role', 'seller')
            ->where('vertical', OrderVertical::License->value)
            ->where(fn (Builder $q) => $q
                ->whereIn('seller_cert_id', $certIds)
                ->orWhere(fn (Builder $inner) => $inner
                    ->whereNull('seller_cert_id')
                    ->whereIn('request_json->offer_hash', StoredVendorOffer::query()
                        ->whereIn('seller_cert_id', $certIds)
                        ->select('content_hash'))))
            ->latest();
    }

    /**
     * Order lisensi yang penjualnya TAK BISA ditentukan di mesin ini — kolomnya
     * kosong dan offer-nya tak ada di katalog lokal.
     *
     * Ditampilkan terpisah, bukan disembunyikan: bug yang sedang ditutup ini
     * justru bug visibilitas, dan menggantinya dengan kelas order yang lenyap
     * diam-diam adalah tukar-guling yang buruk.
     */
    public static function licenseInboxUnknown(): Builder
    {
        return OrderRecord::query()
            ->where('role', 'seller')
            ->where('vertical', OrderVertical::License->value)
            ->whereNull('seller_cert_id')
            ->whereNotIn('request_json->offer_hash', StoredVendorOffer::query()->select('content_hash'))
            ->latest();
    }
}
