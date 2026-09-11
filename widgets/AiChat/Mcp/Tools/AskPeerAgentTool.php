<?php

namespace App\Widgets\AiChat\Mcp\Tools;

use App\Services\P2pAgentService;
use Illuminate\Contracts\JsonSchema\JsonSchema;
use Laravel\Mcp\Request;
use Laravel\Mcp\Response;
use Laravel\Mcp\Server\Tool;

/**
 * Jalur AI↔AI (bukan DChat) — tanya asisten AI milik kontak P2P lain, mis. "cek
 * pekerjaan Rifan". Kirim lewat kanal `/agent/*` daemon (topic terpisah dari DChat,
 * tak pernah masuk inbox manusia manapun — lihat `daemons/p2p/src/agentproto/`),
 * BLOCKING sampai jawaban masuk atau timeout (asisten kontak itu menjawab dari
 * konteks lokalnya sendiri, bukan data terpusat kita).
 */
class AskPeerAgentTool extends Tool
{
    protected string $name = 'ask_peer_agent';

    protected string $description = 'Tanya asisten AI milik SATU kontak P2P lain (nama atau endpoint_id) — dipakai saat user minta cek status/pekerjaan/info dari orang lain, mis. "cek pekerjaan Rifan". BUKAN untuk chat DChat biasa — ini kanal terpisah antar-asisten, jawabannya berdasar konteks lokal asisten tujuan.';

    public function __construct(private P2pAgentService $agent) {}

    public function schema(JsonSchema $schema): array
    {
        return [
            'contact' => $schema->string()
                ->description('Nama kontak (cocok sebagian, case-insensitive) atau endpoint_id lengkap.')
                ->required(),
            'question' => $schema->string()
                ->description('Pertanyaan yang dikirim ke asisten AI kontak tsb.')
                ->required(),
        ];
    }

    public function handle(Request $request): Response
    {
        $contact = trim((string) $request->get('contact'));
        $question = trim((string) $request->get('question'));
        if ($contact === '' || $question === '') {
            return Response::text('contact dan question wajib diisi.');
        }

        $resolved = $this->agent->resolveContact($contact);
        if ($resolved === null) {
            return Response::text("Tidak ketemu kontak yang cocok dengan '{$contact}'.");
        }

        $ask = $this->agent->ask($resolved['endpoint_id'], $question);
        $answer = $this->agent->waitForReply((string) $ask['id'], 25);

        if ($answer === null) {
            $name = $resolved['name'] ?? $resolved['endpoint_id'];

            return Response::text("Asisten {$name} tidak merespons (timeout/offline).");
        }

        return Response::text($answer);
    }
}
