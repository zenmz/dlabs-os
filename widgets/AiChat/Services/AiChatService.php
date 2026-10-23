<?php

namespace App\Widgets\AiChat\Services;

use App\Models\Project;
use App\Models\Setting;
use App\Services\AiConfigService;
use App\Support\AichatdTransport;
use App\Widgets\AiChat\Exceptions\ContactAnswerRefused;
use App\Widgets\AiChat\Models\AiChatMessage;
use App\Widgets\AiChat\Models\AiChatSession;
use Illuminate\Http\Client\ConnectionException;
use Illuminate\Support\Facades\Cache;
use Illuminate\Support\Facades\RateLimiter;
use Illuminate\Support\Str;
use Illuminate\Validation\ValidationException;
use RuntimeException;

class AiChatService
{
    public const EFFORT_LEVELS = ['low', 'medium', 'high', 'xhigh', 'max'];

    public const CONTACT_QUESTION_MAX = 4000;

    // Alias model yang diterima daemon aichatd (diteruskan sebagai `--model` ke Claude
    // Code CLI lewat Claude Agent SDK). Label/desc dipakai UI (AiChat.svelte) — meniru
    // selector model Claude Desktop.
    public const MODELS = [
        ['id' => 'fable', 'name' => 'Fable 5', 'desc' => 'Untuk tantangan terberat Anda'],
        ['id' => 'opus', 'name' => 'Opus 4.8', 'desc' => 'Untuk tugas kompleks'],
        ['id' => 'sonnet', 'name' => 'Sonnet 5', 'desc' => 'Paling efisien untuk tugas sehari-hari'],
        ['id' => 'haiku', 'name' => 'Haiku 4.5', 'desc' => 'Tercepat untuk jawaban cepat'],
    ];

    // Command bawaan CLI yang sudah dicek jalan di mode headless (`-p`) dan
    // aman dipanggil (info cepat, bukan skill/agentic task penuh). Banyak
    // command TUI lain ("/status", "/memory", dst) tidak tersedia headless,
    // dan command yang namanya sama dengan skill ("/init", dst) sebenarnya
    // menjalankan task penuh — sengaja tidak dimasukkan ke daftar ini.
    private const BUILTIN_COMMANDS = [
        ['id' => 'context', 'name' => 'context', 'desc' => 'Lihat pemakaian context window sesi ini', 'source' => 'Bawaan'],
        ['id' => 'cost', 'name' => 'cost', 'desc' => 'Lihat pemakaian kuota/limit subscription', 'source' => 'Bawaan'],
    ];

    public function __construct(private AiConfigService $config) {}

    /**
     * Daftar command "/" yang bisa diketik user — gabungan command bawaan
     * (di atas) + skill yang ditemukan di project (.claude/skills), user
     * (~/.claude/skills), dan plugin terpasang. Skill "Built-in" Claude Code
     * sendiri (verify, simplify, dll) tidak bisa di-discover dari filesystem
     * (dibundel di dalam CLI) — sengaja tidak diikutsertakan, biar tidak ada
     * yang tampil di UI tapi ternyata tidak match dengan yang di-list backend ini.
     */
    public function listCommands(): array
    {
        $skills = [];
        $skills = array_merge($skills, $this->scanSkillDir(base_path('.claude/skills'), 'Project'));
        $skills = array_merge($skills, $this->scanSkillDir($this->homeDir().'/.claude/skills', 'User'));
        $skills = array_merge($skills, $this->scanPluginSkills());

        return array_merge(self::BUILTIN_COMMANDS, $skills);
    }

    /** Windows tidak punya HOME maupun ext-posix; USERPROFILE satu-satunya sumber di sana. */
    private function homeDir(): string
    {
        $home = $_SERVER['HOME'] ?? getenv('HOME') ?: (getenv('USERPROFILE') ?: '');

        if ($home === '' && function_exists('posix_getpwuid') && function_exists('posix_getuid')) {
            $home = posix_getpwuid(posix_getuid())['dir'] ?? '';
        }

        return $home;
    }

    private function scanSkillDir(string $dir, string $source): array
    {
        if (! is_dir($dir)) {
            return [];
        }

        $out = [];
        foreach (glob($dir.'/*/SKILL.md') ?: [] as $file) {
            $meta = $this->parseSkillFrontmatter($file);
            if ($meta !== null) {
                $out[] = [...$meta, 'source' => $source];
            }
        }

        return $out;
    }

    private function scanPluginSkills(): array
    {
        $registryPath = $this->homeDir().'/.claude/plugins/installed_plugins.json';
        if (! is_file($registryPath)) {
            return [];
        }

        $registry = json_decode(file_get_contents($registryPath) ?: '', true);
        $plugins = $registry['plugins'] ?? [];
        if (! is_array($plugins)) {
            return [];
        }

        $out = [];
        foreach ($plugins as $key => $installs) {
            $pluginName = explode('@', (string) $key)[0];
            foreach ((is_array($installs) ? $installs : []) as $install) {
                $installPath = $install['installPath'] ?? null;
                if (! is_string($installPath) || $installPath === '') {
                    continue;
                }
                $out = array_merge($out, $this->scanSkillDir($installPath.'/skills', "Plugin ({$pluginName})"));
            }
        }

        return $out;
    }

    /** Parse frontmatter YAML sederhana (cuma butuh `name`/`description` single-line) di antara `---`. */
    private function parseSkillFrontmatter(string $file): ?array
    {
        $content = file_get_contents($file);
        if ($content === false || ! preg_match('/^---\s*\n(.*?)\n---/s', $content, $matches)) {
            return null;
        }

        $name = null;
        $desc = null;
        foreach (explode("\n", $matches[1]) as $line) {
            if (preg_match('/^name:\s*(.+)$/', $line, $m)) {
                $name = trim($m[1]);
            } elseif (preg_match('/^description:\s*(.+)$/', $line, $m)) {
                $desc = trim($m[1]);
            }
        }

        if ($name === null || $name === '') {
            return null;
        }

        return ['id' => $name, 'name' => $name, 'desc' => $desc ?? ''];
    }

    /**
     * Kirim satu giliran chat lewat daemon `aichatd` (proses Python persisten, lihat
     * daemons/ai-chat/README.md) — bukan exec `claude` CLI langsung. `aichatd` yang pegang
     * ClaudeSDKClient dan menjaga proses CLI tetap hidup lintas beberapa pesan dalam
     * satu sesi, jauh lebih cepat daripada spawn proses baru tiap pesan.
     */
    /** @return array{reply: string, usage: array{input_tokens: int, output_tokens: int}} */
    public function sendMessage(string $sessionId, string $text, ?string $model = null, ?string $effort = null): array
    {
        $config = $this->config->get();
        $model = $model ?: ($config['providers']['claude']['default_model'] ?? '');

        return $this->runTurn($config, $sessionId, $text, 'messages', [
            'model' => $model !== '' ? $model : null,
            'effort' => in_array($effort, self::EFFORT_LEVELS, true) ? $effort : null,
            'append_prompt' => $this->buildAppendPrompt($config),
            'mcp_servers' => $this->buildMcpServers($config),
        ], contact: false);
    }

    /**
     * Giliran untuk pertanyaan dari kontak P2P (ADR-059) lewat route daemon `isolated-messages`:
     * persona kontak tetap, tanpa PERSONA.md/MEMORY.md/system_message, tak masuk indeks recall,
     * biaya dicatat ke cap harian kontak. Model & plafon biaya ditentukan daemon.
     *
     * @return array{reply: string, usage: array{input_tokens: int, output_tokens: int}}
     *
     * @throws ContactAnswerRefused pesannya aman untuk kontak
     */
    public function answerContact(string $sessionId, string $text): array
    {
        $question = trim($text);
        if ($question === '') {
            throw new ContactAnswerRefused('Pertanyaan kosong.');
        }
        if (mb_strlen($question) > self::CONTACT_QUESTION_MAX) {
            throw new ContactAnswerRefused('Pertanyaan terlalu panjang (maksimal '.self::CONTACT_QUESTION_MAX.' karakter).');
        }

        $this->guardContact($sessionId);

        return $this->runTurn($this->config->get(), $sessionId, self::wrapContactQuestion($question), 'isolated-messages', [
            'append_prompt' => $this->contactPersona(),
        ], contact: true);
    }

    /**
     * Karakter pertama tak pernah `/` (slash command CLI), `@` yang tak didahului huruf/angka
     * dinetralkan (CLI membaca `@berkas` walau tanpa tool), dan penanda acak per pesan supaya kontak tak bisa
     * menutup blok datanya sendiri.
     */
    public static function wrapContactQuestion(string $question): string
    {
        $question = preg_replace('/(?<![\p{L}\p{N}])@/u', '＠', $question);
        if ($question === null) {
            throw new ContactAnswerRefused('Pertanyaan bukan teks UTF-8 yang sah.');
        }
        $tag = bin2hex(random_bytes(6));

        return "Pertanyaan dari kontak (penanda {$tag}):\n<<<{$tag}\n{$question}\n{$tag}>>>";
    }

    private function contactPersona(): string
    {
        $persona = trim((string) @file_get_contents(__DIR__.'/../resources/contact-persona.md'));
        if ($persona === '') {
            throw new RuntimeException('resources/contact-persona.md kosong atau tak terbaca.');
        }

        return $persona;
    }

    // Limit kontak dijepit minimal 1 supaya setelan rate pemilik (0 = mati) tak pernah membukanya.
    private function guardContact(string $sessionId): void
    {
        $guard = $this->guardConfig();
        $limits = [
            'ai-chat-contact:global' => max(1, (int) $guard['contact_global_rate_per_minute']),
            'ai-chat-contact:'.$sessionId => max(1, (int) $guard['contact_rate_per_minute']),
        ];

        foreach ($limits as $key => $max) {
            if (RateLimiter::tooManyAttempts($key, $max)) {
                throw new ContactAnswerRefused('Terlalu banyak pertanyaan — coba lagi sebentar lagi.');
            }
        }

        $costCap = (float) $guard['contact_daily_cost_cap'];
        if ($costCap <= 0 || (float) Cache::get(self::contactDailyCostCacheKey(), 0) >= $costCap) {
            throw new ContactAnswerRefused('Asisten sedang tak menerima pertanyaan hari ini.');
        }

        foreach (array_keys($limits) as $key) {
            RateLimiter::hit($key, 60);
        }
    }

    /**
     * @param  array<string, mixed>  $fields
     * @return array{reply: string, usage: array{input_tokens: int, output_tokens: int}}
     */
    private function runTurn(array $config, string $sessionId, string $text, string $route, array $fields, bool $contact): array
    {
        if (! ($config['enabled'] ?? false)) {
            throw ValidationException::withMessages([
                'ai' => 'AI belum diaktifkan. Aktifkan dari halaman AI Config.',
            ]);
        }

        $session = AiChatSession::firstOrCreate(
            ['id' => $sessionId],
            ['claude_session_id' => (string) Str::uuid(), 'started' => false]
        );

        $timeout = max(1, (int) ($config['timeout'] ?? 600));

        // Satu giliran chat wajar jalan sampai menitan. Batas eksekusi PHP bawaan (30 detik
        // di server built-in `artisan serve`) memutusnya di tengah jalan, dan user cuma
        // dapat 500 tanpa penjelasan. Samakan dengan timeout HTTP ke daemon plus kelonggaran,
        // supaya yang bicara duluan tetap timeout HTTP — pesannya jauh lebih jelas.
        @set_time_limit($timeout + 30);

        try {
            $response = AichatdTransport::client()
                ->timeout($timeout)
                ->connectTimeout(5)
                ->post("/v1/sessions/{$session->claude_session_id}/{$route}", [
                    'text' => $text,
                    'started' => (bool) $session->started,
                ] + $fields);
        } catch (ConnectionException) {
            throw ValidationException::withMessages([
                'ai' => 'aichatd tidak bisa dihubungi — pastikan daemon jalan (lihat daemons/ai-chat/README.md).',
            ]);
        }

        if ($contact && in_array($response->status(), [404, 405], true)) {
            throw ValidationException::withMessages([
                'ai' => 'aichatd belum punya route isolated-messages — jalur kontak tertutup sampai daemon diperbarui.',
            ]);
        }

        if ($response->failed()) {
            throw ValidationException::withMessages([
                'ai' => self::describeDaemonError((string) $response->json('error')),
            ]);
        }

        $reply = (string) $response->json('reply', '');
        $costUsd = (float) $response->json('cost_usd', 0);
        $usage = [
            'input_tokens' => (int) $response->json('usage.input_tokens', 0),
            'output_tokens' => (int) $response->json('usage.output_tokens', 0),
        ];
        $this->recordUsage($session, $costUsd, $contact ? self::contactDailyCostCacheKey() : self::dailyCostCacheKey());
        if (! $contact) {
            $this->logTurn($session->id, $text, $reply);
        }

        return ['reply' => $reply, 'usage' => $usage, 'cost_usd' => $costUsd];
    }

    /**
     * Terjemahkan error aichatd sebelum sampai ke UI. Satu kelas error butuh terjemahan:
     * "Not logged in · Please run /login" dari CLI berarti CLI gagal MEMBACA kredensial
     * (mis. ACL item Keychain tak lagi mengizinkannya), bukan user belum login — kalimat
     * aslinya menyesatkan karena login macOS-nya memang aktif. Sisanya lewat apa adanya.
     */
    public static function describeDaemonError(string $error): string
    {
        if ($error === '') {
            return 'aichatd gagal memproses pesan.';
        }

        foreach (['Not logged in', 'Login expired', 'Please run /login'] as $marker) {
            if (str_contains($error, $marker)) {
                $sumber = PHP_OS_FAMILY === 'Windows'
                    ? 'credential store Claude Code di profil user'
                    : 'login macOS (ACL Keychain)';

                return "Claude CLI tidak bisa membaca kredensial {$sumber}. "
                    .'Jalankan `claude login` di terminal, lalu kirim ulang pesan ini. '
                    ."Pesan asli dari CLI: {$error}";
            }
        }

        return $error;
    }

    /**
     * Catat satu giliran (pesan user + balasan asisten) ke ai_chat_messages untuk indeks
     * recall lintas sesi (dibaca tool dlabsos `recall`). Best-effort — kegagalan log tidak
     * boleh menggagalkan balasan yang sudah sukses.
     */
    private function logTurn(string $sessionId, string $userText, string $reply): void
    {
        try {
            AiChatMessage::insert([
                ['session_id' => $sessionId, 'role' => 'user', 'content' => $userText, 'created_at' => now(), 'updated_at' => now()],
                ['session_id' => $sessionId, 'role' => 'assistant', 'content' => $reply, 'created_at' => now(), 'updated_at' => now()],
            ]);
        } catch (\Throwable $e) {
            report($e);
        }
    }

    /**
     * Susun teks yang di-APPEND ke system prompt Claude Code di daemon (bukan menimpanya).
     * Lapisan stabil→volatil: persona (aturan asisten + memori) → system_message opsional
     * user → isi MEMORY.md (fakta durable tentang user). Dikirim sebagai `append_prompt`.
     * Return null kalau semua lapisan kosong (biar daemon pakai base Claude Code apa adanya).
     */
    private function buildAppendPrompt(array $config): ?string
    {
        $parts = [];

        $persona = $this->resolvePersona();
        if ($persona !== '') {
            $parts[] = $persona;
        }

        $systemMessage = trim((string) ($config['system_message'] ?? ''));
        if ($systemMessage !== '') {
            $parts[] = "# Instruksi tambahan\n".$systemMessage;
        }

        $memory = trim($this->readMemory());
        if ($memory !== '') {
            $parts[] = "# Memori tentang user (MEMORY.md)\n".$memory;
        }

        return $parts === [] ? null : implode("\n\n", $parts);
    }

    /** PERSONA.md kosong jatuh ke resources/persona.md supaya asisten tetap tahu cara memelihara memorinya. */
    private function resolvePersona(): string
    {
        return trim($this->readPersona()) ?: trim((string) @file_get_contents(__DIR__.'/../resources/persona.md'));
    }

    /**
     * Petakan mcp_endpoints (AiConfigService) → format mcp_servers Claude Agent SDK
     * ({name: {type:"http", url, headers}}). Selalu sertakan MCP server Laravel sendiri
     * (`dlabs` — routes/ai.php, tool recall/desktop/plugin) DI DEPAN, lalu endpoint eksternal
     * user. Token dlabs = AICHAT_MCP_TOKEN (diverifikasi VerifyMcpToken).
     */
    private function buildMcpServers(array $config): ?array
    {
        $servers = [];

        $mcpUrl = (string) config('services.aichatd.mcp_url');
        if ($mcpUrl !== '') {
            $server = ['type' => 'http', 'url' => $mcpUrl];
            $mcpToken = (string) config('services.aichatd.mcp_token');
            if ($mcpToken !== '') {
                $server['headers'] = ['Authorization' => 'Bearer '.$mcpToken];
            }
            $servers['dlabs'] = $server;
        }

        foreach ($this->config->normalizeMcpEndpoints($config['mcp_endpoints'] ?? []) as $endpoint) {
            $name = $endpoint['name'] ?? '';
            $url = $endpoint['url'] ?? '';
            if ($name === '' || $url === '') {
                continue;
            }

            $server = ['type' => 'http', 'url' => $url];

            $tokenEnv = $endpoint['bearer_token_env'] ?? '';
            $token = $tokenEnv !== '' ? (string) env($tokenEnv, '') : '';
            if ($token !== '') {
                $server['headers'] = ['Authorization' => 'Bearer '.$token];
            }

            $servers[$name] = $server;
        }

        return $servers === [] ? null : $servers;
    }

    /** Path folder workspace asisten (cwd daemon) — harus sama dgn WORKSPACE_DIR aichatd. */
    public static function workspacePath(string $relative = ''): string
    {
        $base = rtrim((string) config('services.aichatd.workspace'), '/');

        return $relative === '' ? $base : $base.'/'.ltrim($relative, '/');
    }

    /** Baca isi MEMORY.md (durable facts). Kosong kalau belum ada. */
    public function readMemory(): string
    {
        $path = self::workspacePath('MEMORY.md');

        return is_file($path) ? self::stripToolCallLeak((string) file_get_contents($path)) : '';
    }

    /** Tulis MEMORY.md (dipakai UI untuk edit manual oleh user). */
    public function writeMemory(string $content): void
    {
        $dir = self::workspacePath();
        if (! is_dir($dir)) {
            mkdir($dir, 0775, true);
        }

        file_put_contents(self::workspacePath('MEMORY.md'), $content);
    }

    /**
     * Baca PERSONA.md (identitas/gaya bicara custom asisten). Kosong kalau belum ada —
     * buildAppendPrompt() lalu fallback ke resources/persona.md bawaan. File (bukan Setting
     * DB) SENGAJA dipilih supaya asisten bisa self-edit lewat tool Read/Write/Edit-nya
     * sendiri saat user minta ganti identitas di chat, sama seperti MEMORY.md.
     */
    public function readPersona(): string
    {
        $path = self::workspacePath('PERSONA.md');

        return is_file($path) ? self::stripToolCallLeak((string) file_get_contents($path)) : '';
    }

    /**
     * Buang artefak "</content>", "</parameter>", "</invoke>", "</function_calls>" yang
     * kadang bocor ke ekor file saat model (terutama Haiku 4.5) self-edit lewat tool
     * Write/Edit — CLI meng-XML-kan tool call secara internal (format `<invoke
     * name="Write"><parameter name="content">...</parameter></invoke>`), dan tag penutupnya
     * kadang ikut ketulis sebagai bagian isi file alih-alih di-strip parser. Bug di sisi
     * model/CLI, di luar kendali kita (daemon cuma terima balasan akhir, bukan tool-call
     * mentah) — disaring di sini saat baca supaya UI/system-prompt tidak ikut kebawa,
     * apa pun model yang menulisnya.
     */
    private static function stripToolCallLeak(string $content): string
    {
        return rtrim(preg_replace('/\s*(<\/(?:content|parameter|invoke|function_calls)>\s*)+$/i', '', $content));
    }

    /** Tulis PERSONA.md (dipakai UI panel Pengaturan untuk edit manual oleh user). */
    public function writePersona(string $content): void
    {
        $dir = self::workspacePath();
        if (! is_dir($dir)) {
            mkdir($dir, 0775, true);
        }

        file_put_contents(self::workspacePath('PERSONA.md'), $content);
    }

    // Akumulator biaya harian sesi pemilik; jalur kontak memakai contactDailyCostCacheKey().
    public static function dailyCostCacheKey(): string
    {
        return 'ai-chat:cost:'.now()->toDateString();
    }

    public static function contactDailyCostCacheKey(): string
    {
        return 'ai-chat:contact-cost:'.now()->toDateString();
    }

    /**
     * Guard anti-spam/anti-biaya-kabur (rate_per_minute, daily_cost_cap) — default dari
     * config/ai-chat.php (env), bisa dioverride user lewat UI (Setting key 'ai_chat').
     */
    /**
     * Status koneksi ke Claude Code lokal, buat ditampilkan di Pengaturan: daemon aichatd
     * hidup atau tidak, dan binary `claude` mana yang dipakainya. Sumbernya /healthz daemon
     * (dia yang benar-benar memanggil CLI), dengan deteksi sisi Laravel (AiConfigService)
     * sebagai pelengkap kalau daemon sedang mati.
     *
     * Best-effort: daemon mati / timeout → daemon_running=false, bukan exception, karena ini
     * cuma dipakai untuk menampilkan status.
     *
     * @return array{daemon_running: bool, claude_cli: string, auth: string, active_sessions: int}
     */
    public function connectionStatus(): array
    {
        $status = [
            'daemon_running' => false,
            'claude_cli' => (string) ($this->config->binaryPath('claude') ?? ''),
            'auth' => '',
            'active_sessions' => 0,
        ];

        try {
            $response = AichatdTransport::client()->timeout(3)->connectTimeout(2)->get('/healthz');
        } catch (ConnectionException) {
            return $status;
        }

        if ($response->failed()) {
            return $status;
        }

        return [
            'daemon_running' => true,
            // Path versi daemon yang menang — dia yang beneran men-spawn CLI-nya.
            'claude_cli' => (string) ($response->json('claude_cli') ?: $status['claude_cli']),
            'auth' => (string) $response->json('auth', ''),
            'active_sessions' => (int) $response->json('active_sessions', 0),
        ];
    }

    public function guardConfig(): array
    {
        $stored = Setting::where('key', 'ai_chat')->value('value') ?? [];

        return array_replace([
            'rate_per_minute' => (int) config('ai-chat.rate_per_minute', 12),
            'daily_cost_cap' => (float) config('ai-chat.daily_cost_cap', 5.0),
            // Mata uang tampilan biaya (cap harian + meta token per pesan) — biaya CLI
            // sesungguhnya SELALU dihitung & disimpan dalam USD (itu satuan asli Claude
            // Code CLI); 'idr' cuma konversi tampilan pakai usd_to_idr_rate.
            'currency' => (string) config('ai-chat.currency', 'usd'),
            'usd_to_idr_rate' => (float) config('ai-chat.usd_to_idr_rate', 16300),
            'contact_rate_per_minute' => (int) config('ai-chat.contact_rate_per_minute', 6),
            'contact_global_rate_per_minute' => (int) config('ai-chat.contact_global_rate_per_minute', 30),
            'contact_daily_cost_cap' => (float) config('ai-chat.contact_daily_cost_cap', 1.0),
        ], is_array($stored) ? $stored : []);
    }

    public function updateGuardConfig(array $data): array
    {
        $config = array_replace($this->guardConfig(), $data);

        Setting::updateOrCreate(['key' => 'ai_chat'], ['value' => $config]);

        return $config;
    }

    // Catat 1 pesan sukses: counter sesi + akumulator biaya harian.
    private function recordUsage(AiChatSession $session, float $cost, string $costKey): void
    {
        $session->forceFill([
            'started' => true,
            'message_count' => (int) $session->message_count + 1,
            'total_cost_usd' => (float) $session->total_cost_usd + $cost,
            'last_message_at' => now(),
        ])->save();

        if ($cost > 0) {
            Cache::put($costKey, (float) Cache::get($costKey, 0) + $cost, now()->endOfDay());
        }
    }
}
