<?php

namespace App\Wallet\Reserve;

use App\Wallet\Amount\FineMg;
use App\Wallet\DomainSeparation;
use App\Wallet\SignedStruct;

/**
 * Satu lot fisik yang sudah di-assay, beserta rantai custody-nya
 * (25-physical-verification.md §ReserveLotAttestation).
 *
 * `assay_report_hash` disimpan, dokumennya tidak: custodian adalah pemegang
 * kanonis foto/laporan assay, ledger cuma memegang hash-nya. Konsekuensi yang
 * ikut dikodekan di {@see self::evidenceResolvable()}: hash yang tidak bisa
 * diverifikasi terhadap dokumen apa pun diperlakukan sebagai **bukti yang
 * hilang**, bukan diasumsikan valid — kalau sebaliknya, sebuah lot bisa hidup
 * selamanya di ledger tanpa satu pun bukti fisik di baliknya.
 */
final readonly class ReserveLotAttestation extends SignedStruct
{
    /**
     * @param  list<string>  $barOrPackageSerials
     * @param  array{assayer: string, custodian: string, allocation_authority: string}  $signatures
     */
    public function __construct(
        public string $lotId,
        public string $assetSpecId,
        public array $barOrPackageSerials,
        public FineMg $grossMass,
        public int $finenessPpm,
        public FineMg $fineMilligram,
        public string $assayMethod,
        public string $assayReportHash,
        public string $assayerCertRef,
        public string $custodianId,
        public string $vaultLocationRef,
        public CustodyStatus $custodyStatus,
        public int $receivedAt,
        public array $signatures,
        public int $schemaVersion = DomainSeparation::SCHEMA_VERSION,
    ) {}

    public function objectType(): string
    {
        return DomainSeparation::OBJECT_RESERVE_LOT_ATTESTATION;
    }

    public function payload(): array
    {
        return [
            'schema_version' => $this->schemaVersion,
            'lot_id' => $this->lotId,
            'asset_spec_id' => $this->assetSpecId,
            'bar_or_package_serials' => $this->barOrPackageSerials,
            'gross_mass_mg' => $this->grossMass->toInt(),
            'fineness_ppm' => $this->finenessPpm,
            'fine_milligram' => $this->fineMilligram->toInt(),
            'assay_method' => $this->assayMethod,
            'assay_report_hash' => $this->assayReportHash,
            'assayer_cert_ref' => $this->assayerCertRef,
            'custodian_id' => $this->custodianId,
            'vault_location_ref' => $this->vaultLocationRef,
            'custody_status' => $this->custodyStatus->value,
            'received_at' => $this->receivedAt,
            // `signatures` ikut payload karena ia menyebut SIAPA yang
            // menandatangani (assayer/custodian/allocation authority), bukan
            // nilai signature-nya. Yang tidak boleh ikut cuma signature atas
            // payload ini sendiri.
            'signatures' => $this->signatures,
        ];
    }

    /**
     * `fine_milligram` harus konsisten dengan `gross_mass × fineness_ppm`.
     *
     * Dihitung dengan pembagian integer (dibulatkan ke bawah): logam yang
     * diklaim tidak boleh lebih banyak dari yang bisa dibuktikan assay, dan
     * pembulatan ke atas di sini berarti mencetak backing dari pembulatan.
     */
    public function fineMassConsistent(): bool
    {
        $expected = intdiv($this->grossMass->toInt() * $this->finenessPpm, 1_000_000);

        return $this->fineMilligram->toInt() === $expected;
    }

    /**
     * Bukti fisik dianggap ADA hanya kalau hash-nya bisa dicocokkan ke sebuah
     * dokumen. Pemanggil menyediakan jawabannya (custodian yang memegang
     * dokumennya, bukan ledger) — yang dikodekan di sini cuma arah gagalnya:
     * tidak dapat diverifikasi = hilang.
     */
    public function evidenceResolvable(?string $resolvedDocumentHash): bool
    {
        return $resolvedDocumentHash !== null && hash_equals($this->assayReportHash, $resolvedDocumentHash);
    }
}
