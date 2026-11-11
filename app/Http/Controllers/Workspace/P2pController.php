<?php

namespace App\Http\Controllers\Workspace;

use App\Http\Controllers\Controller;
use App\Services\P2pAgentService;
use App\Services\P2pService;
use App\Support\ApiMessage;
use App\Widgets\AiChat\Services\DelegateService;
use Illuminate\Http\Request;

/**
 * API core P2P (/api/p2p/*). Menyajikan info daemon+ICE, CRUD kontak (proxy ke store
 * CRDT daemon), dan config relay. Messaging realtime & riwayat percakapan TIDAK lewat
 * sini — browser bicara langsung ke daemon (SSE + store CRDT sebagai satu sumber riwayat).
 * Single-user/localhost → tanpa auth (sesuai arsitektur repo).
 */
class P2pController extends Controller
{
    public function __construct(private readonly P2pService $p2p) {}

    /** Base daemon + ICE server → SDK ctx.p2p tahu ke mana konek. */
    public function info()
    {
        return response()->json([
            'daemon_base' => $this->p2p->publicDaemonBase(),
            'ice' => $this->p2p->iceServers(),
        ]);
    }

    // --- kontak ----------------------------------------------------------

    public function contacts()
    {
        // Satu-satunya pemanggil yang MEMFILTER kontak mati — ini lapisan tampilan.
        // Semua pemanggil lain sengaja melihat direktori penuh (lihat P2pService::listContacts).
        $contacts = $this->p2p->listContacts(includeStale: false);
        // Daemon mengurut by endpoint_id; sajikan by nama tampilan (local_name →
        // nickname → endpoint_id) utk keterbacaan — samakan resolusi dgn FE
        // (chat.svelte.js:524), field 'name' sendiri tak pernah dikirim daemon.
        usort($contacts, fn ($a, $b) => strcasecmp(self::displayName($a), self::displayName($b)));

        return response()->json($contacts);
    }

    /** Nama tampilan kontak. Daemon tak pernah mengirim field ini — FE meresolusinya sama. */
    private static function displayName(array $contact): string
    {
        return $contact['local_name'] ?? $contact['nickname'] ?? $contact['endpoint_id'] ?? '';
    }

    public function addContact(Request $request)
    {
        // Nama RESMI tetap datang dari nickname yang di-broadcast peer itu sendiri
        // lewat sync, bukan diketik manual.
        $data = $request->validate([
            'endpoint_id' => ['required', 'string', 'size:64', 'regex:/^[0-9a-f]{64}$/'],
            // Cuma jalur mDNS-neighbor ATAU QR nonce terverifikasi yang boleh kirim
            // true — lihat docs/00-reference/50-workspace/70-p2p/20-contacts-directory.md §3.
            'trusted' => ['nullable', 'boolean'],
            'qr_nonce' => ['nullable', 'string'],
        ]);

        $this->p2p->addContact($data['endpoint_id'], $data['trusted'] ?? false, $data['qr_nonce'] ?? null);

        return response()->json(['endpoint_id' => $data['endpoint_id']]);
    }

    /** Terbitkan nonce QR trust-binding — dipanggil sisi yang NAMPILIN QR. */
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
        // Daemon mengurut by endpoint_id di sini juga — samakan dengan `contacts()` supaya
        // dua daftar yang tampil berdampingan tak punya dua urutan yang berbeda.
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
        // Validasi hex → identifier sekarang endpoint_id (CRDT), bukan lagi id integer.
        if (! preg_match('/^[0-9a-f]{64}$/', $endpoint_id)) {
            abort(422, 'endpoint_id invalid');
        }

        if ($endpoint_id === $this->ownEndpoint()) {
            return ApiMessage::error('p2p.contact_self_removal');
        }

        $this->p2p->removeContact($endpoint_id);

        return response()->json(['ok' => true]);
    }

    // Daemon tak terjangkau: biarkan removeContact sendiri yang gagal; daemon tetap menolak hapus diri.
    private function ownEndpoint(): ?string
    {
        try {
            return $this->p2p->endpointId();
        } catch (\Throwable) {
            return null;
        }
    }

    // --- kontak "auto-connect" (pin lokal, bukan CRDT) --------------------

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

    // --- config relay + presence ------------------------------------------

    public function config()
    {
        return response()->json([
            'relay_url' => $this->p2p->relayUrl(),
            'presence_url' => $this->p2p->presenceUrl(),
            // Handle yang di-broadcast ke presence cache/mDNS — settable, lihat updateConfig().
            'nickname' => $this->p2p->presenceNickname(),
        ]);
    }

    public function updateConfig(Request $request)
    {
        $data = $request->validate([
            // 'nullable' wajib di samping 'present': ConvertEmptyStringsToNull (middleware
            // global) mengubah "" jadi null SEBELUM validasi — relay_url="" itu valid
            // (artinya "pakai relay default n0"), tanpa nullable submit kosong akan gagal
            // validasi 'string' (bug laten, kesampak saat presence_url turut divalidasi).
            'relay_url' => ['present', 'nullable', 'string', 'max:255'],
            'presence_url' => ['nullable', 'string', 'max:255'],
            // Kosong/tidak dikirim = nickname tidak diubah (bukan reset ke default acak).
            'nickname' => ['nullable', 'string', 'min:1', 'max:60'],
        ]);
        $this->p2p->setRelayUrl($data['relay_url'] ?? '');
        $this->p2p->setPresence($data['presence_url'] ?? '');
        if (! empty($data['nickname'])) {
            $this->p2p->setPresenceNickname($data['nickname']);
        }

        return response()->json(['ok' => true, 'restart_required' => true]);
    }

    // --- proxy AI HUMAN→AI (toggle "biarkan asistenku menjawab saat aku away") ---
    // Flag-nya milik domain AiChat (DelegateService), bukan kernel P2P — endpoint ini
    // cuma tetap di sini demi kontrak FE `/p2p/delegate-config`. Resolusi lewat container
    // + guard supaya core tetap boot walau widget AiChat tak terpasang.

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

    // --- CA komunitas (Fase B/B0) ------------------------------------------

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
