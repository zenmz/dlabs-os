<?php

namespace App\Widgets\AiChat\Http\Controllers;

use App\Http\Controllers\Controller;
use App\Widgets\AiChat\Services\AiChatService;
use Illuminate\Http\Request;
use Illuminate\Support\Facades\Cache;
use Illuminate\Support\Facades\RateLimiter;
use Illuminate\Validation\Rule;
use Illuminate\Validation\ValidationException;
use Throwable;

class AiChatController extends Controller
{
    public function models()
    {
        return response()->json([
            'models' => AiChatService::MODELS,
            'efforts' => AiChatService::EFFORT_LEVELS,
        ]);
    }

    public function commands(AiChatService $aiChat)
    {
        return response()->json(['commands' => $aiChat->listCommands()]);
    }

    /** Baca MEMORY.md (fakta durable yang dipelihara asisten) untuk ditampilkan/diedit user. */
    public function memory(AiChatService $aiChat)
    {
        return response()->json(['content' => $aiChat->readMemory()]);
    }

    /** Simpan editan manual user ke MEMORY.md. */
    public function updateMemory(Request $request, AiChatService $aiChat)
    {
        // 'nullable': middleware ConvertEmptyStringsToNull mengubah content="" (mis. user
        // mengosongkan MEMORY.md lalu Simpan) jadi null sebelum sampai ke sini — tanpa ini,
        // rule 'string' menolaknya (422 "must be a string"), Simpan gagal diam-diam di UI.
        $validated = $request->validate([
            'content' => ['nullable', 'string', 'max:100000'],
        ]);

        $aiChat->writeMemory((string) ($validated['content'] ?? ''));

        return response()->json(['content' => $aiChat->readMemory()]);
    }

    /** Baca PERSONA.md (identitas/gaya bicara custom asisten) untuk ditampilkan/diedit user. */
    public function persona(AiChatService $aiChat)
    {
        return response()->json(['content' => $aiChat->readPersona()]);
    }

    /** Simpan editan manual user ke PERSONA.md. */
    public function updatePersona(Request $request, AiChatService $aiChat)
    {
        // 'nullable': sama alasan seperti updateMemory() — ConvertEmptyStringsToNull
        // mengubah content="" jadi null sebelum validasi.
        $validated = $request->validate([
            'content' => ['nullable', 'string', 'max:8000'],
        ]);

        $aiChat->writePersona((string) ($validated['content'] ?? ''));

        return response()->json(['content' => $aiChat->readPersona()]);
    }

    public function sendMessage(Request $request, string $session, AiChatService $aiChat)
    {
        // Sesi `p2p-*` milik jalur kontak terisolasi; menyambungnya dari sini memberinya tool + memori.
        if (str_starts_with($session, 'p2p-')) {
            return response()->json(['message' => 'Sesi ini milik jalur kontak P2P dan tak bisa dibuka dari AI Chat.'], 422);
        }

        $validated = $request->validate([
            'text' => ['required', 'string', 'max:8000'],
            'model' => ['nullable', 'string', Rule::in(array_column(AiChatService::MODELS, 'id'))],
            'effort' => ['nullable', 'string', Rule::in(AiChatService::EFFORT_LEVELS)],
        ]);

        // Guard anti-spam per sesi (single-user — cegah flooding tak sengaja,
        // bukan kontrol multi-tenant). Default dari config/ai-chat.php, bisa
        // dioverride user lewat panel Pengaturan (lihat AiChatSettingsController).
        $guard = $aiChat->guardConfig();
        $perMinute = (int) $guard['rate_per_minute'];
        if ($perMinute > 0 && RateLimiter::tooManyAttempts("ai-chat:{$session}", $perMinute)) {
            $seconds = RateLimiter::availableIn("ai-chat:{$session}");

            return response()->json([
                'message' => "Terlalu banyak pesan — tunggu {$seconds} detik lalu coba lagi.",
            ], 429);
        }

        // Cost cap harian: sekali akumulasi biaya CLI hari ini mencapai cap,
        // pesan baru ditolak sampai ganti hari. Biaya diakumulasi di
        // AiChatService setelah tiap balasan sukses.
        $costCap = (float) $guard['daily_cost_cap'];
        if ($costCap > 0) {
            $spentToday = (float) Cache::get(AiChatService::dailyCostCacheKey(), 0);
            if ($spentToday >= $costCap) {
                return response()->json([
                    'message' => 'Batas biaya AI harian ($'.number_format($costCap, 2).') tercapai — coba lagi besok.',
                ], 429);
            }
        }

        if ($perMinute > 0) {
            RateLimiter::hit("ai-chat:{$session}", 60);
        }

        // Catch manual + format {'message': ...} SENGAJA dipertahankan (bukan andalkan
        // auto-render exception Laravel) — route ini di luar middleware `web`, dan
        // fetch() di frontend tidak selalu mengirim header Accept: application/json.
        try {
            $result = $aiChat->sendMessage($session, $validated['text'], $validated['model'] ?? null, $validated['effort'] ?? null);

            return response()->json($result);
        } catch (ValidationException $exception) {
            return response()->json([
                'message' => collect($exception->errors())->flatten()->first(),
            ], 422);
        } catch (Throwable $exception) {
            report($exception);

            return response()->json(['message' => 'Terjadi kesalahan tak terduga.'], 500);
        }
    }
}
