<?php

namespace App\Wallet\Store\Ingest;

use App\Wallet\Ledger\Fork\ForkChoice;
use App\Wallet\Ledger\LedgerFold;
use App\Wallet\Ledger\LedgerTransaction;
use App\Wallet\Ledger\PoolBlock;
use App\Wallet\Ledger\Validation\NodeValidator;
use App\Wallet\Store\BlockHydrator;
use App\Wallet\Store\Models\QuarantinedEventRecord;
use App\Wallet\Store\Models\ReplicaBlockRecord;
use App\Wallet\Store\Models\ReplicaTransactionRecord;
use App\Wallet\Store\ReplicaBlockSource;
use App\Wallet\Transport\MalformedEnvelope;
use App\Wallet\Transport\WalletTopic;
use App\Wallet\Transport\WireCodec;
use Illuminate\Support\Facades\DB;
use Throwable;

/**
 * Jalur masuk block dari feed ke store replika.
 *
 * Urutannya menirukan gerbang kernel (`50-feed.md`) satu lapis di atasnya, dan
 * tiap langkah menjawab pertanyaan yang berbeda:
 *
 * 1. **signature issuer** — "siapa yang mengatakan ini". Ditolak kalau bukan
 *    issuer pool yang kita kenal; header yang menyebut `issuer_id` apa pun
 *    tidak membuktikan apa-apa dengan sendirinya.
 * 2. **`bodyMatchesRoot()`** — "isinya masih yang itu". Tanpa langkah ini
 *    pemisahan header/body berubah dari fitur jadi lubang: header sah, isi
 *    ditukar di tengah jalan.
 * 3. **dedupe by `block_hash`** — content-addressed, jadi kiriman ulang tak
 *    pernah jadi block kedua.
 * 4. **induk belum ada → karantina**, bukan tolak. Di gossip, anak yang tiba
 *    duluan adalah keadaan normal.
 * 5. **`NodeValidator` terhadap leluhurnya sendiri**, bukan terhadap head
 *    canonical — kalau tidak, cabang kedua sebuah fork otomatis dinyatakan
 *    cacat oleh aturan #3 dan bukti equivocation-nya hilang justru saat ia
 *    paling dibutuhkan.
 * 6. simpan, lalu **reprocess karantina** yang menunggu block ini.
 */
final class LedgerIngestPipeline
{
    public function __construct(
        private readonly string $poolId,
        private readonly string $issuerPubkey,
        private readonly NodeValidator $validator,
        private readonly ReplicaBlockSource $source,
    ) {}

    /** @param  array<string, mixed>  $envelope */
    public function ingest(array $envelope, int $now): IngestResult
    {
        try {
            $decoded = WireCodec::decodeBlock($envelope);
        } catch (MalformedEnvelope|Throwable $e) {
            return IngestResult::invalid($e->getMessage());
        }

        $block = $decoded->block;
        $hash = $block->blockHash();

        if (! $block->signatureValidFor($decoded->issuerSignature, $this->issuerPubkey)) {
            return IngestResult::invalid('signature issuer tidak sah untuk block ini', $hash);
        }

        if (! $block->bodyMatchesRoot()) {
            return IngestResult::invalid('body tidak cocok dengan transactions_root di header', $hash);
        }

        if (ReplicaBlockRecord::query()->whereKey($hash)->exists()) {
            return IngestResult::duplicate($hash);
        }

        if ($block->prevBlockHash !== null && ! ReplicaBlockRecord::query()->whereKey($block->prevBlockHash)->exists()) {
            $this->quarantine($hash, $envelope, $block->prevBlockHash, $now);

            return IngestResult::quarantined($hash, "menunggu induk {$block->prevBlockHash}");
        }

        $ancestors = $this->ancestorsOf($block);
        $prev = $ancestors === [] ? null : $ancestors[count($ancestors) - 1];

        $report = $this->validator->validateBlock(
            $block,
            $prev,
            LedgerFold::foldBlocks($ancestors),
            $this->issuerPubkey,
            $decoded->issuerSignature,
        );

        if (! $report->isAcceptable()) {
            return IngestResult::invalid($report->summary(), $hash, $report->failedNumbers());
        }

        $this->store($block, $hash, $decoded->issuerSignature, $now);

        return IngestResult::valid($hash);
    }

    /**
     * Putar ulang event yang menunggu block yang baru saja masuk. Berantai:
     * satu induk yang tiba bisa membuka anak, cucu, dan seterusnya — itu bentuk
     * normal catch-up, di mana urutan datang tidak pernah dijamin.
     */
    public function reprocessQuarantine(int $now): int
    {
        $released = 0;

        // Batas putaran, bukan `while (true)`: rantai yang saling menunggu
        // (mustahil kalau hash-nya jujur, mungkin kalau ada yang mengarang
        // `prev_block_hash`) tidak boleh menggantung proses ingest selamanya.
        for ($round = 0; $round < 64; $round++) {
            $ready = QuarantinedEventRecord::query()
                ->where('kind', WireCodec::KIND_BLOCK)
                ->whereIn('waiting_for', ReplicaBlockRecord::query()->select('block_hash'))
                ->get();

            if ($ready->isEmpty()) {
                return $released;
            }

            foreach ($ready as $entry) {
                $result = $this->ingest($entry->envelope, $now);

                // Dibuang dari karantina hanya kalau nasibnya sudah PASTI —
                // masih menunggu induk lain berarti ia tetap di sini, dengan
                // `waiting_for` yang diperbarui oleh `quarantine()`.
                if ($result->outcome !== IngestOutcome::Quarantined) {
                    QuarantinedEventRecord::query()->whereKey($entry->event_hash)->delete();
                    $released++;
                }
            }
        }

        return $released;
    }

    /** Slot yang punya lebih dari satu cabang — bukti equivocation yang tersimpan. */
    public function forkedSlots(string $issuerId): array
    {
        return ForkChoice::forkedSlots($this->source->heardBlocks($issuerId));
    }

    /** @return list<PoolBlock> leluhur block ini, terurut dari yang tertua */
    private function ancestorsOf(PoolBlock $block): array
    {
        $chain = [];
        $cursor = $block->prevBlockHash;

        while ($cursor !== null) {
            $record = ReplicaBlockRecord::query()->whereKey($cursor)->first();

            if ($record === null) {
                break;
            }

            $transactions = ReplicaTransactionRecord::query()
                ->where('block_hash', $record->block_hash)
                ->orderBy('position')
                ->get()
                ->map(fn (ReplicaTransactionRecord $tx) => LedgerTransaction::fromPayload($tx->payload))
                ->all();

            array_unshift($chain, BlockHydrator::fromHeader($record->header, $transactions));
            $cursor = $record->prev_block_hash;
        }

        return $chain;
    }

    private function store(PoolBlock $block, string $hash, string $signature, int $now): void
    {
        DB::transaction(function () use ($block, $hash, $signature, $now) {
            ReplicaBlockRecord::query()->create([
                'block_hash' => $hash,
                'pool_id' => $this->poolId,
                'issuer_id' => $block->issuerId,
                'ledger_epoch' => $block->ledgerEpoch,
                'sequence' => $block->sequence,
                'prev_block_hash' => $block->prevBlockHash,
                'header' => $block->payload(),
                'issuer_signature' => $signature,
                'received_at' => $now,
            ]);

            foreach ($block->transactions as $position => $tx) {
                ReplicaTransactionRecord::query()->create([
                    'block_hash' => $hash,
                    'tx_id' => $tx->txId(),
                    'position' => $position,
                    'payload' => $tx->payload(),
                ]);
            }
        });
    }

    /** @param  array<string, mixed>  $envelope */
    private function quarantine(string $hash, array $envelope, string $waitingFor, int $now): void
    {
        $existing = QuarantinedEventRecord::query()->whereKey($hash)->first();

        QuarantinedEventRecord::query()->updateOrCreate(
            ['event_hash' => $hash],
            [
                'feed_id' => WalletTopic::ledgerFeedId($this->poolId),
                'kind' => WireCodec::KIND_BLOCK,
                'waiting_for' => $waitingFor,
                'reason' => 'induk belum diterima',
                'envelope' => $envelope,
                'received_at' => $now,
                // Dihitung di PHP, bukan `attempts + 1` di SQL: ekspresi kolom
                // pada baris yang belum ada tidak punya nilai untuk dinaikkan.
                'attempts' => ($existing?->attempts ?? 0) + 1,
            ],
        );
    }
}
