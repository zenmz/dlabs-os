<?php

namespace App\Plugins\DNode\Http\Controllers;

use App\Plugins\DNode\Models\PushJob;
use App\Plugins\DNode\Support\DNodeException;
use App\Plugins\DNode\Support\PackageCatalog;
use App\Plugins\DNode\Support\PackageOffer;
use App\Plugins\DNode\Support\PackagePush;
use App\Support\ApiMessage;
use Illuminate\Http\JsonResponse;
use Illuminate\Http\Request;
use Illuminate\Routing\Controller;
use Throwable;

class PushController extends Controller
{
    public function packages(PackageCatalog $catalog): JsonResponse
    {
        return response()->json([
            'packages' => array_map(fn (array $item) => [
                'type' => $item['type'],
                'slug' => $item['slug'],
                'name' => $item['name'],
                'version' => $item['version'],
                'has_daemon' => $item['has_daemon'],
                'has_frontend' => is_dir($item['dir'].'/frontend'),
                // Paket bawaan OS tak bisa dikirim: penerima menolaknya, jadi
                // menawarkannya di UI cuma menjanjikan yang pasti gagal.
                'sendable' => ! $item['protected'],
            ], $catalog->all()),
        ]);
    }

    /** Tawarkan paket — belum mengirim byte apa pun. */
    public function offer(Request $request, PackagePush $push): JsonResponse
    {
        $data = $request->validate([
            'endpoint_id' => ['required', 'string', 'size:64', 'regex:/^[0-9a-f]{64}$/'],
            'type' => ['required', 'in:plugin,widget'],
            'slug' => ['required', 'string', 'max:120'],
        ]);

        try {
            $job = $push->offer($data['endpoint_id'], $data['type'], $data['slug']);
        } catch (DNodeException $e) {
            return ApiMessage::error($e->key, $e->params);
        } catch (Throwable $e) {
            return ApiMessage::error('dnode::errors.push_failed', ['error' => $e->getMessage()], 502);
        }

        return response()->json(['ok' => true, 'job_id' => $job->job_id]);
    }

    /** Satu kiriman — sumber isi kartu di percakapan. */
    public function job(string $jobId, PackageCatalog $catalog, PackageOffer $offers): JsonResponse
    {
        $offers->expireStale();

        $job = PushJob::firstWhere('job_id', $jobId);

        if (! $job) {
            return ApiMessage::error('dnode::errors.job_not_found', [], 404);
        }

        return response()->json(['job' => $this->present($job, $catalog)]);
    }

    public function accept(string $jobId, PackageOffer $offers, PackageCatalog $catalog): JsonResponse
    {
        return $this->decide($jobId, $catalog, fn (PushJob $job) => $offers->accept($job));
    }

    public function decline(Request $request, string $jobId, PackageOffer $offers, PackageCatalog $catalog): JsonResponse
    {
        $reason = $request->validate(['reason' => ['nullable', 'string', 'max:200']])['reason'] ?? null;

        return $this->decide($jobId, $catalog, fn (PushJob $job) => $offers->decline($job, $reason));
    }

    public function jobs(Request $request, PackageCatalog $catalog): JsonResponse
    {
        $jobs = PushJob::query()
            ->when($request->string('direction')->isNotEmpty(), fn ($q) => $q->where('direction', $request->string('direction')))
            ->when($request->string('peer')->isNotEmpty(), fn ($q) => $q->where('peer_endpoint_id', $request->string('peer')))
            ->orderByDesc('id')
            ->limit(50)
            ->get();

        return response()->json([
            'jobs' => $jobs->map(fn (PushJob $j) => $this->present($j, $catalog))->all(),
        ]);
    }

    private function decide(string $jobId, PackageCatalog $catalog, callable $action): JsonResponse
    {
        $job = PushJob::firstWhere('job_id', $jobId);

        if (! $job || $job->direction !== PushJob::DIRECTION_INBOUND) {
            return ApiMessage::error('dnode::errors.job_not_found', [], 404);
        }

        try {
            $action($job);
        } catch (DNodeException $e) {
            return ApiMessage::error($e->key, $e->params);
        } catch (Throwable $e) {
            return ApiMessage::error('dnode::errors.decide_failed', ['error' => $e->getMessage()], 502);
        }

        return response()->json(['job' => $this->present($job->refresh(), $catalog)]);
    }

    /**
     * Yang ditampilkan kartu. `installed` disertakan karena menimpa paket terpasang
     * adalah operasi yang berbeda dari memasang paket baru — tanpa angkanya, keduanya
     * terlihat sama persis di layar.
     *
     * @return array<string, mixed>
     */
    private function present(PushJob $job, PackageCatalog $catalog): array
    {
        $installed = $catalog->find($job->type, (string) $job->slug);

        return [
            'job_id' => $job->job_id,
            'direction' => $job->direction,
            'peer_endpoint_id' => $job->peer_endpoint_id,
            'type' => $job->type,
            'slug' => $job->slug,
            'name' => $job->name,
            'version' => $job->version,
            'size' => (int) $job->size,
            'state' => $job->state,
            'reason' => $job->reason,
            'installed_version' => $installed['version'] ?? null,
            'installed_protected' => (bool) ($installed['protected'] ?? false),
            'offer_expires_at' => $job->offer_expires_at?->toIso8601String(),
            'updated_at' => $job->updated_at?->toIso8601String(),
        ];
    }
}
