<?php

namespace App\Mcp\Tools;

use App\Services\P2pTaskHandoverService;
use Illuminate\Contracts\JsonSchema\JsonSchema;
use Laravel\Mcp\Request;
use Laravel\Mcp\Response;
use Laravel\Mcp\Server\Tool;
use Throwable;

class TaskDelegateTool extends Tool
{
    protected string $name = 'task.delegate_to_peer';

    protected string $description = 'Mendelegasikan tugas workspace lokal ke asisten agen atau person di node peer P2P via mailbox kernel. Membutuhkan ID tugas dan nama atau endpoint_id peer.';

    public function __construct(private P2pTaskHandoverService $handover) {}

    public function schema(JsonSchema $schema): array
    {
        return [
            'id' => $schema->integer()->description('ID tugas workspace lokal yang ingin didelegasikan (wajib)'),
            'peer' => $schema->string()->description('Nama kontak peer (cocok sebagian) atau endpoint_id lengkap 64-hex (wajib)'),
            'instructions' => $schema->string()->description('Instruksi tambahan khusus untuk agen di node tujuan (opsional)'),
        ];
    }

    public function handle(Request $request): Response
    {
        $id = (int) $request->get('id');
        $peer = trim((string) $request->get('peer'));
        $instructions = $request->get('instructions');

        if (! $id || $peer === '') {
            return Response::error('Field "id" tugas dan "peer" wajib diisi.');
        }

        try {
            $result = $this->handover->delegateTask($id, $peer, $instructions);

            return Response::json([
                'ok' => true,
                'message' => "Tugas ID #{$id} berhasil didelegasikan ke peer {$result['recipient_endpoint_id']}.",
                'handover_id' => $result['handover_id'],
                'recipient_endpoint_id' => $result['recipient_endpoint_id'],
            ]);
        } catch (Throwable $e) {
            return Response::error($e->getMessage());
        }
    }
}
