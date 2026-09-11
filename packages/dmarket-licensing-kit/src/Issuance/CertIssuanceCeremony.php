<?php

namespace DLabs\DMarketLicensingKit\Issuance;

use App\Licensing\Canonical;
use App\Licensing\DomainSeparation;
use App\Licensing\Governance\AuthorityEvent;
use App\Licensing\Store\CertResolver;
use App\Licensing\Store\Models\StoredAuthorityEvent;
use App\Licensing\Store\RootPolicyStore;
use DLabs\DMarketLicensingKit\KeyVault\MachineId\MachineIdResolver;
use DLabs\DMarketLicensingKit\KeyVault\RootCeremonyAggregator;
use DLabs\DMarketLicensingKit\KeyVault\RootShareEnvelope;
use DLabs\DMarketLicensingKit\KeyVault\Support\KeyVaultPaths;
use Illuminate\Support\Str;
use InvalidArgumentException;
use RuntimeException;
use Throwable;

/**
 * Ekstraksi badan asli controller pendaftaran key full-atomic (plugin
 * `DMarketKeyRegistration`, sudah dihapus) supaya caller lain
 * (`DMarketOps`, inbox signing-request) bisa memakai ulang 9-langkah
 * ceremony yang sama (unlock root share -> generate keypair holder baru ->
 * build struct cert -> sign-struct per holder -> aggregate-struct -> draft
 * AuthorityEvent -> sign wrapper per holder -> aggregate wrapper -> publish)
 * TANPA menulis ulang logic kripto. TETAP prototipe: key digenerate server,
 * root passphrase lewat parameter PHP biasa (bukan CLI offline) — caller
 * HTTP yang wajib menggerbangi `LICENSING_INSECURE_UI_BOOTSTRAP`.
 */
final class CertIssuanceCeremony
{
    public function __construct(
        private readonly RootCeremonyDraft $draft,
        private readonly RootCeremonyPublisher $publisher,
        private readonly RootPolicyStore $rootPolicyStore,
    ) {}

    /**
     * @param  array  $certFields  Field spesifik cert DI LUAR network_id/schema_version/
     *                             root_epoch/root_signatures/holder_pubkey (semua otomatis diisi di sini) — mis.
     *                             operational-signer: cert_id, not_before, not_after, product_scope, capabilities,
     *                             quota.
     * @param  array<int, array{holder: string, passphrase: string}>  $rootSigners
     * @param  string|null  $existingHolderPubkey  Kalau diisi (mis. `DMarketOps` — pubkey sudah
     *                                             digenerate+dienkripsi passphrase lebih dulu via `HotKeyVault` saat "ajukan"), SKIP generate
     *                                             seed baru & pakai pubkey ini apa adanya — hasil `holder_secret_seed` jadi `null` (tak ada
     *                                             seed mentah utk dikembalikan, sudah aman di envelope). Default `null`: generate seed baru,
     *                                             `holder_secret_seed` terisi — tak ada pemanggil HTTP yang memakai jalur ini lagi.
     * @return array{cert_id: string, cert_type: string, holder_pubkey: string, holder_secret_seed: ?string, event_id: string, event_hash: string}
     *
     * @throws CertIssuanceConflictException root belum bootstrap / cert_id sudah dipakai cert aktif (409)
     * @throws InvalidArgumentException validasi domain lain gagal — holder duplikat, threshold kurang, share tak ada/gagal dibuka, signature tak cukup (422)
     * @throws RuntimeException publish ke ledger governance gagal (422)
     */
    public function issue(string $certType, array $certFields, array $rootSigners, ?string $existingHolderPubkey = null): array
    {
        $policy = $this->rootPolicyStore->current();
        if ($policy->rootKeys === []) {
            throw new CertIssuanceConflictException('Root belum di-bootstrap — pakai panel Bootstrap Root Policy dulu.');
        }

        $certId = $certFields['cert_id'];
        if ($this->activeCertIdExists($certId)) {
            throw new CertIssuanceConflictException("cert_id \"{$certId}\" sudah dipakai cert aktif — pilih cert_id lain.");
        }

        $holders = array_column($rootSigners, 'holder');
        if (count(array_unique($holders)) !== count($holders)) {
            throw new InvalidArgumentException('root_signers mengandung holder duplikat.');
        }
        if (count($holders) < $policy->threshold) {
            throw new InvalidArgumentException('root_signers cuma '.count($holders)." — threshold root {$policy->threshold} belum terpenuhi.");
        }

        $unlockedByHolder = [];
        foreach ($rootSigners as $signer) {
            $path = KeyVaultPaths::rootShare($signer['holder']);
            $share = new RootShareEnvelope(DomainSeparation::NETWORK_ID, $path, MachineIdResolver::detect());
            if (! $share->exists()) {
                throw new InvalidArgumentException("Root share holder \"{$signer['holder']}\" tidak ditemukan.");
            }

            try {
                $unlockedByHolder[$signer['holder']] = $share->open($signer['passphrase'], time());
            } catch (Throwable $e) {
                throw new InvalidArgumentException("Gagal buka root share holder \"{$signer['holder']}\": {$e->getMessage()}");
            }
        }

        $seedHex = $existingHolderPubkey === null ? bin2hex(random_bytes(32)) : null;
        $holderPubkey = $existingHolderPubkey ?? Canonical::keypairFromSeed($seedHex)['public_hex'];

        $fields = [
            'network_id' => DomainSeparation::NETWORK_ID,
            'schema_version' => DomainSeparation::SCHEMA_VERSION,
            'root_epoch' => $policy->epoch,
            'root_signatures' => [],
            ...$certFields,
            // Hanya ResellerCert yang menamai field pubkey-nya `reseller_pubkey`;
            // operational & release signer sama-sama `holder_pubkey`.
            $certType === CertResolver::TYPE_RESELLER ? 'reseller_pubkey' : 'holder_pubkey' => $holderPubkey,
        ];

        $struct = CertResolver::buildFromPayload($certType, $fields);

        $structSignatures = [];
        foreach ($unlockedByHolder as $holder => $unlocked) {
            $structSignatures[] = ['key_id' => $holder, 'signature' => $unlocked->sign($struct->signingBytes())];
        }
        $aggregatedStruct = RootCeremonyAggregator::aggregate($structSignatures, $policy->rootKeys, $struct->signingBytes());
        if (count($aggregatedStruct) < $policy->threshold) {
            throw new InvalidArgumentException('Signature struct cert tak cukup/valid — periksa passphrase & recovery secret tiap holder.');
        }

        $certPayload = [
            'cert_type' => $certType,
            'cert' => [...$struct->payload(), 'root_signatures' => $aggregatedStruct],
        ];

        $requestId = (string) Str::uuid();
        $entry = $this->draft->draft(AuthorityEvent::ACTION_CERT_ISSUE, $certPayload, $requestId);
        $unsigned = AuthorityEventBuilder::fromUnsignedPayload($entry->unsigned_payload['event']);

        $wrapperSignatures = [];
        foreach ($unlockedByHolder as $holder => $unlocked) {
            $wrapperSignatures[] = ['key_id' => $holder, 'signature' => $unlocked->sign($unsigned->signingBytes())];
        }
        $aggregatedWrapper = RootCeremonyAggregator::aggregate($wrapperSignatures, $policy->rootKeys, $unsigned->signingBytes());
        if (count($aggregatedWrapper) < $policy->threshold) {
            throw new InvalidArgumentException('Signature AuthorityEvent pembungkus tak cukup/valid.');
        }

        $event = $this->publisher->publish($requestId, $aggregatedWrapper, $policy);

        return [
            'cert_id' => $certId,
            'cert_type' => $certType,
            'holder_pubkey' => $holderPubkey,
            'holder_secret_seed' => $seedHex,
            'event_id' => $event->eventId,
            'event_hash' => $event->eventHash(),
        ];
    }

    private function activeCertIdExists(string $certId): bool
    {
        $revokedCertIds = StoredAuthorityEvent::query()
            ->where('action', AuthorityEvent::ACTION_CERT_REVOKE)
            ->where('status', StoredAuthorityEvent::STATUS_VALID)
            ->get()
            ->pluck('payload.cert_id')
            ->filter()
            ->all();

        return StoredAuthorityEvent::query()
            ->where('action', AuthorityEvent::ACTION_CERT_ISSUE)
            ->where('status', StoredAuthorityEvent::STATUS_VALID)
            ->get()
            ->contains(fn (StoredAuthorityEvent $row) => ($row->payload['cert']['cert_id'] ?? null) === $certId
                && ! in_array($certId, $revokedCertIds, true));
    }
}
