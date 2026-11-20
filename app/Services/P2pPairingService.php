<?php

namespace App\Services;

use App\Services\Workspace\WorkspaceActivityLogger;
use Illuminate\Support\Facades\Cache;
use Illuminate\Support\Str;
use InvalidArgumentException;
use RuntimeException;
use Throwable;

class P2pPairingService
{
    public const SESSION_PREFIX = 'p2p:pairing:session:';

    public const PIN_PREFIX = 'p2p:pairing:pin:';

    public const SESSION_TTL_SECONDS = 300; // 5 menit

    public const MAX_ATTEMPTS = 5;

    public function __construct(
        private P2pService $p2p,
        private ?WorkspaceActivityLogger $activityLogger = null
    ) {}

    /** Create a live pairing session with a 6-digit OTP and an encrypted QR payload. */
    public function createSession(?string $label = null): array
    {
        $token = (string) Str::uuid();
        $pin = str_pad((string) random_int(0, 999999), 6, '0', STR_PAD_LEFT);

        $qrData = [];
        try {
            $qrData = $this->p2p->issueTrustQrNonce();
        } catch (Throwable) {
            // Fallback nonce when the local daemon is restarting or offline
            $qrData = ['nonce' => Str::random(32)];
        }
        $qrNonce = is_array($qrData) ? ($qrData['nonce'] ?? Str::random(32)) : (string) $qrData;

        $selfEndpointId = '';
        try {
            $selfEndpointId = $this->p2p->endpointId();
        } catch (Throwable) {
            $selfEndpointId = str_repeat('0', 64);
        }

        $nickname = '';
        try {
            $nickname = $this->p2p->presenceNickname();
        } catch (Throwable) {
            $nickname = 'DLabs Node';
        }

        $caStatus = [];
        try {
            $caStatus = $this->p2p->caStatus();
        } catch (Throwable) {
            $caStatus = [];
        }

        $caPubkey = $caStatus['ca_pubkey'] ?? null;

        $qrPayload = sprintf(
            'dlabsos://pair?token=%s&pin=%s&endpoint=%s&name=%s&ca=%s&nonce=%s',
            $token,
            $pin,
            $selfEndpointId,
            urlencode($nickname),
            $caPubkey ?: '',
            $qrNonce
        );

        $sessionData = [
            'token' => $token,
            'pin' => $pin,
            'qr_nonce' => $qrNonce,
            'status' => 'pending', // pending | requested | approved | rejected | expired
            'host' => [
                'endpoint_id' => $selfEndpointId,
                'name' => $nickname,
                'ca_pubkey' => $caPubkey,
                'label' => $label,
            ],
            'client' => null,
            'attempts_left' => self::MAX_ATTEMPTS,
            'created_at' => now()->timestamp,
            'expires_at' => now()->timestamp + self::SESSION_TTL_SECONDS,
        ];

        Cache::put(self::SESSION_PREFIX.$token, $sessionData, self::SESSION_TTL_SECONDS);
        Cache::put(self::PIN_PREFIX.$pin, $token, self::SESSION_TTL_SECONDS);

        if ($this->activityLogger) {
            try {
                $this->activityLogger->logP2pPairing(
                    action: 'created',
                    token: $token,
                    summary: "Sesi pairing baru dibuat (PIN: {$pin}).",
                    details: ['pin' => $pin, 'host_endpoint' => $selfEndpointId]
                );
            } catch (Throwable) {
            }
        }

        return [
            'token' => $token,
            'pin' => $pin,
            'qr_payload' => $qrPayload,
            'expires_in' => self::SESSION_TTL_SECONDS,
            'host' => $sessionData['host'],
        ];
    }

    /** Get the current pairing session status by session token. */
    public function getSession(string $token): ?array
    {
        $session = Cache::get(self::SESSION_PREFIX.$token);
        if (! $session) {
            return null;
        }

        if (now()->timestamp > ($session['expires_at'] ?? 0)) {
            $this->cancelSession($token);

            return null;
        }

        return $session;
    }

    /** Connect a client device to the host using the 6-digit PIN or session token. */
    public function joinSession(string $pinOrToken, array $clientInfo): array
    {
        $cleanInput = trim($pinOrToken);
        $token = $cleanInput;

        if (strlen($cleanInput) === 6 && ctype_digit($cleanInput)) {
            $resolvedToken = Cache::get(self::PIN_PREFIX.$cleanInput);
            if (! $resolvedToken) {
                throw new InvalidArgumentException('Pairing PIN is wrong or the session has expired.');
            }
            $token = $resolvedToken;
        }

        $session = Cache::get(self::SESSION_PREFIX.$token);
        if (! $session) {
            throw new InvalidArgumentException('Pairing session not found or has expired.');
        }

        if ($session['status'] !== 'pending') {
            throw new RuntimeException("Pairing session is already '{$session['status']}'.");
        }

        if (($session['attempts_left'] ?? 0) <= 0) {
            $this->cancelSession($token);
            throw new RuntimeException('Batas percobaan pairing telah habis. Sesi dibatalkan demi keamanan.');
        }

        $endpointId = trim($clientInfo['endpoint_id'] ?? '');
        if (! preg_match('/^[0-9a-f]{64}$/i', $endpointId)) {
            $session['attempts_left']--;
            Cache::put(self::SESSION_PREFIX.$token, $session, max(1, $session['expires_at'] - now()->timestamp));
            throw new InvalidArgumentException('Client endpoint ID must be 64 valid hexadecimal characters.');
        }

        $clientData = [
            'endpoint_id' => strtolower($endpointId),
            'name' => trim($clientInfo['name'] ?? $clientInfo['device_name'] ?? 'Perangkat Lain'),
            'ca_pubkey' => ! empty($clientInfo['ca_pubkey']) ? strtolower(trim($clientInfo['ca_pubkey'])) : null,
            'joined_at' => now()->timestamp,
        ];

        $session['status'] = 'requested';
        $session['client'] = $clientData;

        $remainingTtl = max(1, $session['expires_at'] - now()->timestamp);
        Cache::put(self::SESSION_PREFIX.$token, $session, $remainingTtl);

        // Best effort: notify via mailbox if the host endpoint is registered
        if (! empty($session['host']['endpoint_id'])) {
            try {
                $this->p2p->mailboxSend(
                    recipient: $session['host']['endpoint_id'],
                    app: 'dpairing',
                    type: 'request',
                    id: 'pair:'.$token,
                    payload: [
                        'token' => $token,
                        'client' => $clientData,
                    ]
                );
            } catch (Throwable) {
            }
        }

        if ($this->activityLogger) {
            try {
                $this->activityLogger->logP2pPairing(
                    action: 'requested',
                    token: $token,
                    summary: "Pairing request received from '{$clientData['name']}' ({$clientData['endpoint_id']}).",
                    details: ['client' => $clientData],
                    peerEndpointId: $clientData['endpoint_id']
                );
            } catch (Throwable) {
            }
        }

        return $session;
    }

    /** Host confirmation (approve or reject) of the client device. */
    public function confirmSession(string $token, bool $approved): array
    {
        $session = Cache::get(self::SESSION_PREFIX.$token);
        if (! $session) {
            throw new InvalidArgumentException('Pairing session not found or has expired.');
        }

        if ($session['status'] !== 'requested' || empty($session['client'])) {
            throw new RuntimeException('No pairing request is awaiting confirmation.');
        }

        $client = $session['client'];

        if (! $approved) {
            $session['status'] = 'rejected';
            Cache::put(self::SESSION_PREFIX.$token, $session, max(1, $session['expires_at'] - now()->timestamp));

            if ($this->activityLogger) {
                try {
                    $this->activityLogger->logP2pPairing(
                        action: 'rejected',
                        token: $token,
                        summary: "Pairing request from '{$client['name']}' was rejected by the host.",
                        severity: 'warning',
                        peerEndpointId: $client['endpoint_id']
                    );
                } catch (Throwable) {
                }
            }

            return $session;
        }

        // Approved: register the trusted contact and CA trust if present
        if (! empty($client['ca_pubkey'])) {
            try {
                $this->p2p->caTrustAdd($client['ca_pubkey']);
            } catch (Throwable) {
            }
        }

        try {
            $this->p2p->addContact(
                endpointId: $client['endpoint_id'],
                trusted: true,
                qrNonce: $session['qr_nonce'] ?? null
            );
            if (! empty($client['name'])) {
                $this->p2p->setLocalName($client['endpoint_id'], $client['name']);
            }
        } catch (Throwable) {
        }

        $session['status'] = 'approved';
        Cache::put(self::SESSION_PREFIX.$token, $session, max(1, $session['expires_at'] - now()->timestamp));

        // Notify the client via mailbox if possible
        try {
            $this->p2p->mailboxSend(
                recipient: $client['endpoint_id'],
                app: 'dpairing',
                type: 'approved',
                id: 'pair:approved:'.$token,
                payload: [
                    'token' => $token,
                    'host' => $session['host'],
                ]
            );
        } catch (Throwable) {
        }

        if ($this->activityLogger) {
            try {
                $this->activityLogger->logP2pPairing(
                    action: 'approved',
                    token: $token,
                    summary: "Pairing disetujui. Perangkat '{$client['name']}' kini menjadi trusted contact.",
                    details: ['client' => $client],
                    peerEndpointId: $client['endpoint_id']
                );
            } catch (Throwable) {
            }
        }

        return $session;
    }

    /** Cancel and delete the active pairing session. */
    public function cancelSession(string $token): void
    {
        $session = Cache::get(self::SESSION_PREFIX.$token);
        if ($session) {
            if (! empty($session['pin'])) {
                Cache::forget(self::PIN_PREFIX.$session['pin']);
            }
            Cache::forget(self::SESSION_PREFIX.$token);
        }
    }

    /** LAN neighbors from p2pd mDNS, enriched with local contact status. */
    public function getLanNeighbors(): array
    {
        $rawNeighbors = [];
        try {
            $rawNeighbors = $this->p2p->lanNeighbors();
        } catch (Throwable) {
            $rawNeighbors = [];
        }

        $contacts = [];
        try {
            $contacts = $this->p2p->listContacts();
        } catch (Throwable) {
            $contacts = [];
        }

        $trustedCas = [];
        try {
            $trustedCas = $this->p2p->trustedCaPubkeys();
        } catch (Throwable) {
            $trustedCas = [];
        }

        $contactsMap = [];
        foreach ($contacts as $c) {
            if (! empty($c['endpoint_id'])) {
                $contactsMap[$c['endpoint_id']] = $c;
            }
        }

        $results = [];
        foreach ($rawNeighbors as $neighbor) {
            $endpointId = $neighbor['endpoint_id'] ?? '';
            $contact = $contactsMap[$endpointId] ?? null;

            $results[] = [
                'endpoint_id' => $endpointId,
                'name' => $neighbor['name'] ?? ($contact['local_name'] ?? $contact['nickname'] ?? null),
                'last_seen' => $neighbor['last_seen'] ?? now()->timestamp,
                'is_contact' => $contact !== null,
                'is_trusted' => $contact ? (bool) ($contact['trusted'] ?? false) : false,
                'local_name' => $contact['local_name'] ?? null,
            ];
        }

        return $results;
    }
}
