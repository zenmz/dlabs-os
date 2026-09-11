<?php

namespace App\Plugins\DMarketOps\Services;

use App\Plugins\DMarketOps\Models\SigningRequest;
use DLabs\DMarketLicensingKit\Issuance\SigningRequestConflictException;
use DLabs\DMarketLicensingKit\Issuance\SigningRequestDraft;
use DLabs\DMarketLicensingKit\Issuance\SigningRequestQueue;
use Illuminate\Support\Str;

/**
 * Implementasi antrean di atas tabel `dmarket_ops_signing_requests`.
 *
 * Satu-satunya pintu tulis ke antrean — form plugin ini sendiri maupun plugin
 * pemilik key (DMarketReseller, DMarketReleasePublishing) sama-sama lewat sini,
 * supaya aturan "satu cert_id cuma boleh punya satu request hidup" ditegakkan
 * di satu tempat, bukan diulang di tiap pemanggil.
 */
class EloquentSigningRequestQueue implements SigningRequestQueue
{
    public function enqueue(SigningRequestDraft $draft): array
    {
        $bentrok = SigningRequest::query()
            ->where('cert_id', $draft->certId)
            ->whereIn('status', [SigningRequest::STATUS_PENDING, SigningRequest::STATUS_ISSUED])
            ->first();

        if ($bentrok !== null) {
            throw new SigningRequestConflictException(
                "cert_id \"{$draft->certId}\" sudah punya request berstatus \"{$bentrok->status}\" di antrean — "
                .'batalkan dulu, atau pakai cert_id lain.'
            );
        }

        $request = SigningRequest::create([
            'request_id' => (string) Str::uuid(),
            'cert_type' => $draft->certType,
            'cert_id' => $draft->certId,
            'holder_pubkey' => $draft->holderPubkey,
            'product_scope' => $draft->productScope,
            'cert_fields' => $draft->certFields,
            'not_before' => $draft->notBefore,
            'not_after' => $draft->notAfter,
            'holder_label' => $draft->holderLabel,
            'source' => $draft->source,
            'status' => SigningRequest::STATUS_PENDING,
        ]);

        return [
            'request_id' => $request->request_id,
            'cert_type' => $request->cert_type,
            'cert_id' => $request->cert_id,
            'holder_pubkey' => $request->holder_pubkey,
            'status' => $request->status,
        ];
    }
}
