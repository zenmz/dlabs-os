<?php

namespace App\Http\Controllers\Workspace;

use App\Http\Controllers\Controller;
use App\Services\P2pAgentService;
use App\Services\P2pService;
use App\Support\ApiMessage;
use App\Widgets\AiChat\Services\DelegateService;
use Illuminate\Http\Request;

/** Core P2P API (/api/p2p/*): daemon+ICE info, contact CRUD (proxy to the daemon CRDT store), relay config; realtime messaging goes browser-to-daemon directly. */
class P2pController extends Controller
{
    public function __construct(private readonly P2pService $p2p) {}

    /** Daemon base + ICE servers so the SDK ctx.p2p knows where to connect. */
    public function info()
    {
        return response()->json([
            'daemon_base' => $this->p2p->publicDaemonBase(),
            'ice' => $this->p2p->iceServers(),
        ]);
    }

    public function contacts()
    {
        // Only caller that filters dead contacts (a display-layer concern); others see the full directory.
        $contacts = $this->p2p->listContacts(includeStale: false);
        // Sort by display name (local_name, nickname, endpoint_id), matching the frontend; the daemon never sends a 'name' field.
        usort($contacts, fn ($a, $b) => strcasecmp(self::displayName($a), self::displayName($b)));

        return response()->json($contacts);
    }

    /** Contact display name; the daemon never sends this field, the frontend resolves it the same way. */
    private static function displayName(array $contact): string
    {
        return $contact['local_name'] ?? $contact['nickname'] ?? $contact['endpoint_id'] ?? '';
    }

    public function addContact(Request $request)
    {
        // The official name still comes from the nickname the peer broadcasts via sync.
        $data = $request->validate([
            'endpoint_id' => ['required', 'string', 'size:64', 'regex:/^[0-9a-f]{64}$/'],
            // Only the mDNS-neighbor or verified QR nonce path may send true (see docs/00-reference/50-workspace/70-p2p/20-contacts-directory.md §3).
            'trusted' => ['nullable', 'boolean'],
            'qr_nonce' => ['nullable', 'string'],
        ]);

        $this->p2p->addContact($data['endpoint_id'], $data['trusted'] ?? false, $data['qr_nonce'] ?? null);

        return response()->json(['endpoint_id' => $data['endpoint_id']]);
    }

    /** Issue a QR trust-binding nonce, called by the side that shows the QR. */
    public function issueTrustQrNonce()
    {
        return response()->json($this->p2p->issueTrustQrNonce());
    }

    public function searchContacts(Request $request)
    {
        $data = $request->validate([
            'q' => ['nullable', 'string', 'max:100'],
            'limit' => ['nullable', 'integer', 'min:1', 'max:100'],
        ]);

        $contacts = $this->p2p->searchContacts($data['q'] ?? '', $data['limit'] ?? 20);
        // Same ordering as `contacts()` so side-by-side lists agree.
        usort($contacts, fn ($a, $b) => strcasecmp(self::displayName($a), self::displayName($b)));

        return response()->json($contacts);
    }

    public function setLocalName(Request $request, string $endpoint_id)
    {
        if (! preg_match('/^[0-9a-f]{64}$/', $endpoint_id)) {
            abort(422, 'endpoint_id invalid');
        }
        $data = $request->validate([
            'local_name' => ['nullable', 'string', 'max:120'],
        ]);

        $this->p2p->setLocalName($endpoint_id, $data['local_name'] ?? null);

        return response()->json(['ok' => true]);
    }

    public function removeContact(string $endpoint_id)
    {
        // Validate hex; the identifier is the CRDT endpoint_id.
        if (! preg_match('/^[0-9a-f]{64}$/', $endpoint_id)) {
            abort(422, 'endpoint_id invalid');
        }

        if ($endpoint_id === $this->ownEndpoint()) {
            return ApiMessage::error('p2p.contact_self_removal');
        }

        $this->p2p->removeContact($endpoint_id);

        return response()->json(['ok' => true]);
    }

    // Daemon unreachable: let removeContact fail itself; the daemon still refuses self-removal.
    private function ownEndpoint(): ?string
    {
        try {
            return $this->p2p->endpointId();
        } catch (\Throwable) {
            return null;
        }
    }

    public function pins()
    {
        return response()->json(['pinned' => $this->p2p->listPins()]);
    }

    public function setPin(Request $request, string $endpoint_id)
    {
        $data = $request->validate(['pinned' => ['required', 'boolean']]);
        $this->p2p->setPin($endpoint_id, $data['pinned']);

        return response()->json(['ok' => true]);
    }

    public function config()
    {
        return response()->json([
            'relay_url' => $this->p2p->relayUrl(),
            'presence_url' => $this->p2p->presenceUrl(),
            // Handle broadcast to presence cache/mDNS; settable, see updateConfig().
            'nickname' => $this->p2p->presenceNickname(),
        ]);
    }

    public function updateConfig(Request $request)
    {
        $data = $request->validate([
            // 'nullable' is needed with 'present': ConvertEmptyStringsToNull turns "" into null before validation, and relay_url="" (use the default n0 relay) is valid.
            'relay_url' => ['present', 'nullable', 'string', 'max:255'],
            'presence_url' => ['nullable', 'string', 'max:255'],
            // Empty/not sent = nickname unchanged (not reset to a random default).
            'nickname' => ['nullable', 'string', 'min:1', 'max:60'],
        ]);
        $this->p2p->setRelayUrl($data['relay_url'] ?? '');
        $this->p2p->setPresence($data['presence_url'] ?? '');
        if (! empty($data['nickname'])) {
            $this->p2p->setPresenceNickname($data['nickname']);
        }

        return response()->json(['ok' => true, 'restart_required' => true]);
    }

    // AI proxy flag belongs to the AiChat domain (DelegateService); the endpoint stays for the frontend contract `/p2p/delegate-config`, resolved via container with a guard so core boots without the AiChat widget.

    private function delegate(): ?DelegateService
    {
        return class_exists(DelegateService::class)
            ? app(DelegateService::class)
            : null;
    }

    public function delegateConfig()
    {
        return response()->json(['enabled' => (bool) $this->delegate()?->enabled()]);
    }

    public function updateDelegateConfig(Request $request)
    {
        $data = $request->validate(['enabled' => ['required', 'boolean']]);
        $this->delegate()?->setEnabled($data['enabled']);

        return response()->json(['ok' => true, 'enabled' => $data['enabled']]);
    }

    public function caStatus()
    {
        return response()->json($this->p2p->caStatus());
    }

    public function caIssue(Request $request)
    {
        $data = $request->validate([
            'member_endpoint_id' => ['required', 'string', 'size:64', 'regex:/^[0-9a-f]{64}$/'],
        ]);

        return response()->json($this->p2p->caIssue($data['member_endpoint_id']));
    }

    public function caImportCert(Request $request)
    {
        $data = $request->validate([
            'cert' => ['required', 'array'],
            'cert.payload' => ['required', 'array'],
            'cert.payload.member_endpoint_id' => ['required', 'string'],
            'cert.signature' => ['required', 'string'],
            'cert.ca_pubkey' => ['required', 'string'],
        ]);
        $this->p2p->caImportCert($data['cert']);

        return response()->json(['ok' => true]);
    }

    public function caTrustList()
    {
        return response()->json(['trusted_ca_pubkeys' => $this->p2p->trustedCaPubkeys()]);
    }

    public function caTrustAdd(Request $request)
    {
        $data = $request->validate([
            'ca_pubkey' => ['required', 'string', 'size:64', 'regex:/^[0-9a-f]{64}$/'],
        ]);
        $this->p2p->addTrustedCaPubkey($data['ca_pubkey']);

        return response()->json(['ok' => true]);
    }

    public function caTrustRemove(string $ca_pubkey)
    {
        $this->p2p->removeTrustedCaPubkey($ca_pubkey);

        return response()->json(['ok' => true]);
    }

    public function agentProfile(P2pAgentService $agent)
    {
        return response()->json($agent->getLocalProfile());
    }

    public function updateAgentProfile(Request $request, P2pAgentService $agent)
    {
        $data = $request->validate([
            'name' => ['nullable', 'string', 'max:100'],
            'role' => ['nullable', 'string', 'max:50'],
            'capabilities' => ['nullable', 'array'],
            'capabilities.*' => ['string', 'max:50'],
            'bio' => ['nullable', 'string', 'max:255'],
        ]);

        return response()->json($agent->updateLocalProfile($data));
    }

    public function peerAgents(P2pAgentService $agent)
    {
        return response()->json($agent->listPeerAgents());
    }

    public function mailboxDiagnostics()
    {
        return response()->json($this->p2p->mailboxDiagnostics());
    }

    public function mailboxCompact(Request $request)
    {
        $data = $request->validate([
            'max_age_hours' => ['nullable', 'integer', 'min:1', 'max:720'],
            'dry_run' => ['nullable', 'boolean'],
        ]);

        return response()->json($this->p2p->mailboxCompact(
            $data['max_age_hours'] ?? 72,
            $data['dry_run'] ?? false
        ));
    }
}
