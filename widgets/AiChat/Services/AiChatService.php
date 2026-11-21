<?php

namespace App\Widgets\AiChat\Services;

use App\AgentMesh\Policy\AnswererUnavailable;
use App\AgentMesh\Policy\AnswerFailed;
use App\AgentMesh\RefusalReason;
use App\Models\Project;
use App\Models\Setting;
use App\Services\AiConfigService;
use App\Support\AichatdTransport;
use App\Widgets\AiChat\Exceptions\ContactAnswerRefused;
use App\Widgets\AiChat\Models\AiChatMessage;
use App\Widgets\AiChat\Models\AiChatSession;
use Illuminate\Contracts\Cache\LockTimeoutException;
use Illuminate\Http\Client\ConnectionException;
use Illuminate\Support\Facades\Cache;
use Illuminate\Support\Facades\RateLimiter;
use Illuminate\Support\Str;
use Illuminate\Validation\ValidationException;
use RuntimeException;
use Throwable;

class AiChatService
{
    public const EFFORT_LEVELS = ['low', 'medium', 'high', 'xhigh', 'max'];

    public const CONTACT_QUESTION_MAX = 4000;

    public const AGENT_ANSWER_MAX = 8000;

    /** Loopback URL of this session's state on the host and port of /mcp/dlabs; null when that is not a loopback URL. */
    public static function peerStateUrl(string $sessionId): ?string
    {
        $parts = parse_url((string) config('services.aichatd.mcp_url', ''));
        if (! is_array($parts) || ($parts['scheme'] ?? '') !== 'http' || ! in_array($parts['host'] ?? '', ['127.0.0.1', 'localhost', '[::1]'], true)) {
            return null;
        }

        return 'http://'.$parts['host'].(isset($parts['port']) ? ':'.$parts['port'] : '').'/api/ai-chat/'.rawurlencode($sessionId).'/state';
    }

    /** Built-in tools of an owner session once its chat holds member data: read only. */
    public const PEER_DATA_TOOLS = ['Read'];

    private const MODELS_CACHE_KEY = 'ai-chat:models';

    // CLI built-ins verified in headless mode (`-p`) and safe (quick info); skill-named commands run full tasks and are excluded.
    private const BUILTIN_COMMANDS = [
        ['id' => 'context', 'name' => 'context', 'desc' => 'Show context window usage of this session', 'source' => 'Built-in'],
        ['id' => 'cost', 'name' => 'cost', 'desc' => 'Show subscription quota/limit usage', 'source' => 'Built-in'],
    ];

    public function __construct(private AiConfigService $config) {}

    /** Typed "/" commands: built-ins + skills from the project, the user and installed plugins (CLI-bundled skills cannot be discovered). */
    public function listCommands(): array
    {
        $skills = [];
        $skills = array_merge($skills, $this->scanSkillDir(base_path('.claude/skills'), 'Project'));
        $skills = array_merge($skills, $this->scanSkillDir($this->homeDir().'/.claude/skills', 'User'));
        $skills = array_merge($skills, $this->scanPluginSkills());

        return array_merge(self::BUILTIN_COMMANDS, $skills);
    }

    /** Windows has neither HOME nor ext-posix; USERPROFILE is the only source there. */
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

    /** Minimal frontmatter parse (single-line `name`/`description` between `---`). */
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
     * The model menu as the agent platform reports it: the Claude CLI's own list via aichatd, else the models in the AI settings.
     *
     * @return array{models: list<array{id: string, name: string, desc: string, efforts: list<string>}>, default_model: string}
     */
    public function models(): array
    {
        $claude = $this->config->get()['providers']['claude'] ?? [];
        $models = Cache::get(self::MODELS_CACHE_KEY);
        if (! is_array($models)) {
            $models = $this->platformModels();
            // an empty answer is kept briefly too, so a down daemon is not asked again on every send
            Cache::put(self::MODELS_CACHE_KEY, $models, $models === [] ? now()->addMinute() : now()->addMinutes(10));
        }
        if ($models === []) {
            $models = array_map(
                fn ($id) => ['id' => (string) $id, 'name' => (string) $id, 'desc' => '', 'efforts' => []],
                array_values(array_filter((array) ($claude['models'] ?? []), fn ($id) => is_string($id) && trim($id) !== '')),
            );
        }

        return ['models' => $models, 'default_model' => trim((string) ($claude['default_model'] ?? ''))];
    }

    /** A model id the owner may pick, or null (= the platform default) when it is no longer offered. */
    public function acceptedModel(?string $model): ?string
    {
        $model = trim((string) $model);
        if ($model === '') {
            return null;
        }
        if ($model === trim((string) ($this->config->get()['providers']['claude']['default_model'] ?? ''))) {
            return $model;
        }
        $menu = $this->models();

        return in_array($model, [...array_column($menu['models'], 'id'), $menu['default_model']], true) ? $model : null;
    }

    /** @return list<array{id: string, name: string, desc: string, efforts: list<string>}> */
    private function platformModels(): array
    {
        try {
            // the first call spawns the CLI once to read its initialize result
            $response = AichatdTransport::client()->timeout(20)->connectTimeout(2)->get('/v1/models');
        } catch (Throwable) {
            return [];
        }
        if (! $response->successful()) {
            return [];
        }

        $out = [];
        foreach ((array) $response->json('models', []) as $m) {
            $id = is_array($m) ? trim((string) ($m['id'] ?? '')) : '';
            if ($id === '' || strlen($id) > 100) {
                continue;
            }
            $out[] = [
                'id' => $id,
                'name' => (string) ($m['name'] ?? $id),
                'desc' => (string) ($m['desc'] ?? ''),
                'efforts' => array_values(array_intersect((array) ($m['efforts'] ?? []), self::EFFORT_LEVELS)),
            ];
        }

        return $out;
    }

    /** @return array{reply: string, usage: array{input_tokens: int, output_tokens: int}, peer_data: bool} */
    public function sendMessage(string $sessionId, string $text, ?string $model = null, ?string $effort = null, ?string $scopeContext = null): array
    {
        $config = $this->config->get();
        $model = $model ?: ($config['providers']['claude']['default_model'] ?? '');

        // a chat holding member data loses Write/Edit; inside the turn that brings it in, the daemon's write guard asks peer_state_url before each write
        $peerData = AgentTurnTaint::sessionHasPeerData($sessionId);
        $stateUrl = self::peerStateUrl($sessionId);
        $review = app(PeerReview::class);
        $before = $peerData ? null : $review->snapshot();
        try {
            $out = $this->runTurn($config, $sessionId, self::withScope($text, $scopeContext), 'messages', [
                'model' => $model !== '' ? $model : null,
                'effort' => in_array($effort, self::EFFORT_LEVELS, true) ? $effort : null,
                'append_prompt' => $this->buildAppendPrompt($config),
                'mcp_servers' => $this->buildMcpServers($config, $sessionId),
            ] + ($peerData || $stateUrl === null ? ['tools' => self::PEER_DATA_TOOLS] : ['peer_state_url' => $stateUrl]), contact: false, logText: $text);
        } finally {
            if ($before !== null && AgentTurnTaint::sessionHasPeerData($sessionId)) {
                $review->guard($before);
            }
        }

        return $out + ['peer_data' => AgentTurnTaint::sessionHasPeerData($sessionId)];
    }

    /**
     * The session's scope for this send: the stored one (a request may only repeat it), the requested one for a chat that
     * has none yet, or false when the request names another scope or tries to scope a chat that already ran unscoped.
     *
     * @param  array{provider: string, ref: array}|null  $requested
     * @return array{provider: string, ref: array}|null|false
     */
    public function bindScope(string $sessionId, ?array $requested): array|null|false
    {
        $session = AiChatSession::query()->find($sessionId);
        $stored = $session?->scope;
        if (is_array($stored)) {
            return $requested === null || self::sameScope($stored, $requested) ? $stored : false;
        }
        if ($requested === null) {
            return null;
        }

        return $session !== null && ($session->started || $session->message_count > 0) ? false : $requested;
    }

    /** Pins the scope on the session; a block holding member-written text marks the chat like any peer content. */
    public function storeScope(string $sessionId, array $scope, bool $peerContent): void
    {
        $session = AiChatSession::firstOrCreate(['id' => $sessionId], ['claude_session_id' => (string) Str::uuid(), 'started' => false]);
        $session->forceFill(['scope' => $scope] + ($peerContent && $session->peer_data_at === null ? ['peer_data_at' => now()] : []))->save();
    }

    private static function sameScope(array $a, array $b): bool
    {
        $norm = function (array $scope): string {
            $ref = (array) ($scope['ref'] ?? []);
            ksort($ref);

            return json_encode([(string) ($scope['provider'] ?? ''), $ref]);
        };

        return $norm($a) === $norm($b);
    }

    /** Per turn, not in append_prompt: the daemon fixes the system prompt when it connects, and the open item changes between turns. */
    public static function withScope(string $text, ?string $scopeContext): string
    {
        if ($scopeContext === null) {
            return $text;
        }

        return "Context of this chat, from the app window the owner has it open in:\n{$scopeContext}\n\nOwner message:\n{$text}";
    }

    /**
     * Contact turn via the daemon `isolated-messages` route: fixed persona, no PERSONA/MEMORY, not recalled;
     * cost goes to the contact daily cap.
     *
     * @return array{reply: string, usage: array{input_tokens: int, output_tokens: int}}
     *
     * @throws ContactAnswerRefused message is safe for the contact
     */
    public function answerContact(string $sessionId, string $text): array
    {
        $question = trim($text);
        if ($question === '') {
            throw new ContactAnswerRefused('Empty question.');
        }
        if (mb_strlen($question) > self::CONTACT_QUESTION_MAX) {
            throw new ContactAnswerRefused('Question too long (max '.self::CONTACT_QUESTION_MAX.' characters).');
        }

        $this->guardContact($sessionId);

        return $this->runTurn($this->config->get(), $sessionId, self::wrapContactQuestion($question), 'isolated-messages', [
            'append_prompt' => $this->contactPersona(),
        ], contact: true);
    }

    /**
     * Agent-mesh answer for a peer, from an isolated session keyed by core (`p2p-agent:` + key): contact persona plus
     * the capability scope, and only the scoped MCP server when the capability has tools. Cost goes to the contact cap.
     *
     * @param  array{scope?: string, capability?: string, mcp?: array{url: string, token: string}}  $context
     * @return array{text: string, cost: float}
     *
     * @throws AnswererUnavailable when the daemon cannot be reached or fails on its side
     */
    public function answerAgent(string $sessionKey, string $question, array $context): array
    {
        $question = trim($question);
        if ($question === '' || mb_strlen($question) > self::CONTACT_QUESTION_MAX) {
            throw new RuntimeException('The question is empty or too long.');
        }

        $scope = trim((string) ($context['scope'] ?? ''));
        $fields = ['append_prompt' => $this->contactPersona().($scope !== '' ? "\n\n## Scope of this answer\n".$scope : '')];
        if (isset($context['mcp']['url'], $context['mcp']['token'])) {
            $fields['scoped_mcp'] = ['url' => (string) $context['mcp']['url'], 'token' => (string) $context['mcp']['token']];
        }

        $reservation = $this->reserveContactBudget();
        try {
            $out = $this->runTurn($this->config->get(), 'p2p-agent:'.$sessionKey, self::wrapContactQuestion($question), 'isolated-messages', $fields, contact: true, mesh: true);
        } finally {
            $this->releaseContactBudget($reservation);
        }

        return ['text' => mb_substr($out['reply'], 0, self::AGENT_ANSWER_MAX), 'cost' => (float) $out['cost_usd']];
    }

    /** True when one more agent answer could overrun the contact cap: spent + live reservations + one turn's maximum. */
    public function contactBudgetExhausted(): bool
    {
        $cap = (float) $this->guardConfig()['contact_daily_cost_cap'];

        return $cap <= 0 || (float) Cache::get(self::contactDailyCostCacheKey(), 0) + self::reservedNow() + self::agentTurnReserve() > $cap;
    }

    public static function agentTurnReserve(): float
    {
        return max(0.0, (float) config('services.aichatd.isolated_max_budget_usd', 0.05));
    }

    public static function contactReservedCacheKey(): string
    {
        return self::contactDailyCostCacheKey().':reserved';
    }

    /** Sum of in-flight reservations; each entry expires on its own, so one a crash never released ages out. */
    public static function reservedNow(): float
    {
        $now = now()->getTimestamp();

        return array_sum(array_map(fn ($r) => $r[1] > $now ? (float) $r[0] : 0.0, (array) Cache::get(self::contactReservedCacheKey(), [])));
    }

    /**
     * @return string reservation id
     *
     * @throws AnswerFailed when the reservation would overrun the cap (the peer gets `denied` / budget)
     */
    private function reserveContactBudget(): string
    {
        $id = (string) Str::uuid();
        $ttl = max(1, (int) ($this->config->get()['timeout'] ?? 600)) + 120;
        try {
            Cache::lock('ai-chat:contact-budget', 10)->block(5, function () use ($id, $ttl) {
                if ($this->contactBudgetExhausted()) {
                    throw new AnswerFailed('The contact budget for today is used up.', RefusalReason::Budget);
                }
                $live = array_filter((array) Cache::get(self::contactReservedCacheKey(), []), fn ($r) => $r[1] > now()->getTimestamp());
                $live[$id] = [self::agentTurnReserve(), now()->getTimestamp() + $ttl];
                Cache::put(self::contactReservedCacheKey(), $live, now()->addDay());
            });
        } catch (LockTimeoutException) {
            throw new AnswererUnavailable('The contact budget is busy.');
        }

        return $id;
    }

    /** Best effort and never throws: a failure here must not requeue an answer already paid for; the entry then ages out. */
    private function releaseContactBudget(string $id): void
    {
        try {
            Cache::lock('ai-chat:contact-budget', 10)->block(5, function () use ($id) {
                $live = (array) Cache::get(self::contactReservedCacheKey(), []);
                unset($live[$id]);
                Cache::put(self::contactReservedCacheKey(), $live, now()->addDay());
            });
        } catch (Throwable $e) {
            report($e);
        }
    }

    /** First char is never `/`, stray `@` is neutralized, and a random per-message marker stops the contact closing the data block. */
    public static function wrapContactQuestion(string $question): string
    {
        $question = preg_replace('/(?<![\p{L}\p{N}])@/u', '＠', $question);
        if ($question === null) {
            throw new ContactAnswerRefused('Question is not valid UTF-8 text.');
        }
        $tag = bin2hex(random_bytes(6));

        return "Pertanyaan dari kontak (penanda {$tag}):\n<<<{$tag}\n{$question}\n{$tag}>>>";
    }

    private function contactPersona(): string
    {
        $persona = trim((string) @file_get_contents(__DIR__.'/../resources/contact-persona.md'));
        if ($persona === '') {
            throw new RuntimeException('resources/contact-persona.md is empty or unreadable.');
        }

        return $persona;
    }

    // Contact limits are clamped to at least 1 so an owner rate of 0 (off) never opens them.
    private function guardContact(string $sessionId): void
    {
        $guard = $this->guardConfig();
        $limits = [
            'ai-chat-contact:global' => max(1, (int) $guard['contact_global_rate_per_minute']),
            'ai-chat-contact:'.$sessionId => max(1, (int) $guard['contact_rate_per_minute']),
        ];

        foreach ($limits as $key => $max) {
            if (RateLimiter::tooManyAttempts($key, $max)) {
                throw new ContactAnswerRefused('Too many questions — try again shortly.');
            }
        }

        $costCap = (float) $guard['contact_daily_cost_cap'];
        if ($costCap <= 0 || (float) Cache::get(self::contactDailyCostCacheKey(), 0) >= $costCap) {
            throw new ContactAnswerRefused('The assistant is not accepting questions today.');
        }

        foreach (array_keys($limits) as $key) {
            RateLimiter::hit($key, 60);
        }
    }

    /**
     * @param  array<string, mixed>  $fields
     * @return array{reply: string, usage: array{input_tokens: int, output_tokens: int}}
     */
    private function runTurn(array $config, string $sessionId, string $text, string $route, array $fields, bool $contact, bool $mesh = false, ?string $logText = null): array
    {
        if ($mesh && ! ($config['enabled'] ?? false)) {
            throw new RuntimeException('AI is not enabled on this node.');
        }
        if (! ($config['enabled'] ?? false)) {
            throw ValidationException::withMessages([
                'ai' => 'AI is not enabled. Enable it from the AI Config page.',
            ]);
        }

        $session = AiChatSession::firstOrCreate(
            ['id' => $sessionId],
            ['claude_session_id' => (string) Str::uuid(), 'started' => false]
        );

        $timeout = max(1, (int) ($config['timeout'] ?? 600));

        // A turn can run for minutes; keep PHP's time limit above the daemon HTTP timeout so the clearer HTTP timeout fires first.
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
            if ($mesh) {
                throw new AnswererUnavailable('aichatd is unreachable.');
            }
            throw ValidationException::withMessages([
                'ai' => 'aichatd is unreachable — make sure the daemon is running (see daemons/ai-chat/README.md).',
            ]);
        }

        if ($response->failed()) {
            $this->recordFailedCost((float) $response->json('cost_usd', 0), $contact);
        }
        if ($mesh && in_array($response->status(), [404, 405, 503], true)) {
            throw new AnswererUnavailable('aichatd cannot answer now (HTTP '.$response->status().').');
        }
        if ($mesh && $response->failed()) {
            $error = self::describeDaemonError((string) $response->json('error'));
            throw $response->json('budget_exceeded') === true
                ? new AnswerFailed($error, null, (float) $response->json('cost_usd', 0))
                : new RuntimeException($error);
        }

        if ($contact && in_array($response->status(), [404, 405], true)) {
            throw ValidationException::withMessages([
                'ai' => 'aichatd has no isolated-messages route yet — the contact path is closed until the daemon is updated.',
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
            $this->logTurn($session->id, $logText ?? $text, $reply);
        }

        return ['reply' => $reply, 'usage' => $usage, 'cost_usd' => $costUsd];
    }

    /** "Not logged in" from the CLI means it failed to READ credentials, not that the user is logged out, so say that. */
    public static function describeDaemonError(string $error): string
    {
        if ($error === '') {
            return 'aichatd failed to process the message.';
        }

        foreach (['Not logged in', 'Login expired', 'Please run /login'] as $marker) {
            if (str_contains($error, $marker)) {
                $source = PHP_OS_FAMILY === 'Windows'
                    ? 'Claude Code credential store in the user profile'
                    : 'macOS login (Keychain ACL)';

                return "Claude CLI cannot read credentials from the {$source}. "
                    .'Run `claude login` in a terminal, then resend this message. '
                    ."Original CLI message: {$error}";
            }
        }

        return $error;
    }

    /** Best-effort: a logging failure must not fail an already successful reply. */
    private function logTurn(string $sessionId, string $userText, string $reply): void
    {
        try {
            AiChatMessage::insert([
                ['session_id' => $sessionId, 'role' => 'user', 'content' => $userText, 'created_at' => now(), 'updated_at' => now()],
                ['session_id' => $sessionId, 'role' => 'assistant', 'content' => $reply, 'created_at' => now(), 'updated_at' => now()],
            ]);
        } catch (Throwable $e) {
            report($e);
        }
    }

    /** Text APPENDED to the daemon's system prompt, stable to volatile: persona, optional system_message, MEMORY.md; null when all empty. */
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

    /** Empty PERSONA.md falls back to resources/persona.md so the assistant still knows how to maintain its memory. */
    private function resolvePersona(): string
    {
        return trim($this->readPersona()) ?: trim((string) @file_get_contents(__DIR__.'/../resources/persona.md'));
    }

    /** Maps mcp_endpoints to Claude Agent SDK mcp_servers, with Laravel's own `dlabs` MCP server first. */
    private function buildMcpServers(array $config, string $sessionId): ?array
    {
        $servers = [];

        $mcpUrl = (string) config('services.aichatd.mcp_url');
        if ($mcpUrl !== '') {
            $server = ['type' => 'http', 'url' => $mcpUrl, 'headers' => [AgentTurnTaint::HEADER => $sessionId]];
            $mcpToken = (string) config('services.aichatd.mcp_token');
            if ($mcpToken !== '') {
                $server['headers']['Authorization'] = 'Bearer '.$mcpToken;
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

    /** Assistant workspace folder (daemon cwd); must equal aichatd's WORKSPACE_DIR. */
    public static function workspacePath(string $relative = ''): string
    {
        $base = rtrim((string) config('services.aichatd.workspace'), '/');

        return $relative === '' ? $base : $base.'/'.ltrim($relative, '/');
    }

    public function readMemory(): string
    {
        $path = self::workspacePath('MEMORY.md');

        return is_file($path) ? self::stripToolCallLeak((string) file_get_contents($path)) : '';
    }

    public function writeMemory(string $content): void
    {
        $dir = self::workspacePath();
        if (! is_dir($dir)) {
            mkdir($dir, 0775, true);
        }

        file_put_contents(self::workspacePath('MEMORY.md'), $content);
    }

    /** A file (not a DB Setting) so the assistant can self-edit it with its own tools, like MEMORY.md. */
    public function readPersona(): string
    {
        $path = self::workspacePath('PERSONA.md');

        return is_file($path) ? self::stripToolCallLeak((string) file_get_contents($path)) : '';
    }

    /** Strips closing tool-call tags the model/CLI sometimes leaks into file tails when self-editing. */
    private static function stripToolCallLeak(string $content): string
    {
        return rtrim(preg_replace('/\s*(<\/(?:content|parameter|invoke|function_calls)>\s*)+$/i', '', $content));
    }

    public function writePersona(string $content): void
    {
        $dir = self::workspacePath();
        if (! is_dir($dir)) {
            mkdir($dir, 0775, true);
        }

        file_put_contents(self::workspacePath('PERSONA.md'), $content);
    }

    // Daily cost accumulator for owner sessions; the contact path uses contactDailyCostCacheKey().
    public static function dailyCostCacheKey(): string
    {
        return 'ai-chat:cost:'.now()->toDateString();
    }

    public static function contactDailyCostCacheKey(): string
    {
        return 'ai-chat:contact-cost:'.now()->toDateString();
    }

    /**
     * Local Claude Code connection status for Settings: from the daemon's /healthz, with Laravel-side detection as fallback.
     * Best-effort: a dead daemon yields daemon_running=false, not an exception.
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
            // The daemon's path wins: it is what actually spawns the CLI.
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
            // Display-only: cost is always computed and stored in USD.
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

    // Records one successful message: session counters + daily cost accumulator.
    /** A failed turn can still have spent money (e.g. the per-turn budget ran out); it counts against the same cap. */
    private function recordFailedCost(float $cost, bool $contact): void
    {
        $key = $contact ? self::contactDailyCostCacheKey() : self::dailyCostCacheKey();
        if ($cost > 0) {
            Cache::put($key, (float) Cache::get($key, 0) + $cost, now()->endOfDay());
        }
    }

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
