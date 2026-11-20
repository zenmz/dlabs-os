<?php

namespace App\Widgets\AiChat\Tests\Feature;

use App\Widgets\AiChat\Mcp\Tools\RecallTool;
use App\Widgets\AiChat\Models\AiChatMessage;
use App\Widgets\AiChat\Support\RecallQuery;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Laravel\Mcp\Request as McpRequest;
use Tests\TestCase;

/** Exercises what the model cannot correct itself: the right messages are caught, the most relevant rank first, and the snippet holds the searched part. */
class RecallToolTest extends TestCase
{
    use RefreshDatabase;

    private function message(string $session, string $role, string $content, string $when = '-1 day'): AiChatMessage
    {
        $m = AiChatMessage::create(['session_id' => $session, 'role' => $role, 'content' => $content]);
        $m->created_at = now()->parse($when);
        $m->save();

        return $m;
    }

    private function recallText(array $args): string
    {
        return (string) (new RecallTool)->handle(new McpRequest($args))->content();
    }

    /** Old failure mode: two far-apart words in one message were never found. */
    public function test_finds_two_far_apart_words_in_one_message(): void
    {
        $this->message('s1', 'user', 'Aku mau tanya soal gerbang lisensi yang mengunci core desktop itu.');

        $text = $this->recallText(['query' => 'gerbang core']);

        $this->assertStringContainsString('gerbang lisensi', $text);
        $this->assertStringNotContainsString('No old conversation', $text);
    }

    /** Token coverage must beat recency, otherwise this degrades to `latest()`. */
    public function test_message_with_all_words_beats_a_newer_one(): void
    {
        $this->message('s1', 'user', 'Catatan lama: gerbang core dibahas panjang lebar di sini.', '-20 days');
        $this->message('s2', 'user', 'Baru kemarin aku sebut gerbang saja tanpa kata satunya.', '-1 hour');

        $text = $this->recallText(['query' => 'gerbang core']);

        $this->assertStringContainsString('Catatan lama', $text);
        $posisiLama = strpos($text, 'Catatan lama');
        $posisiBaru = strpos($text, 'Baru kemarin');
        if ($posisiBaru !== false) {
            $this->assertLessThan($posisiBaru, $posisiLama, 'message with full token coverage must rank higher');
        }
    }

    /** The snippet must not start at the message head, where the searched word is often missing. */
    public function test_snippet_contains_the_searched_word_not_the_message_start(): void
    {
        $pembuka = str_repeat('basa basi pembuka yang panjang sekali. ', 30);
        $this->message('s1', 'assistant', $pembuka.'Jawabannya: pakai presence_seen untuk stempel liveness.');

        $text = $this->recallText(['query' => 'presence_seen']);

        $this->assertStringContainsString('presence_seen', $text);
    }

    /** A chatty session must not eat the whole result quota. */
    public function test_one_session_yields_at_most_two_results(): void
    {
        for ($i = 0; $i < 5; $i++) {
            $this->message('s-ramai', 'user', "Pesan ke-{$i} soal metrics daemon.", '-'.($i + 1).' days');
        }
        $this->message('s-lain', 'user', 'Sekali saja menyebut metrics daemon di sesi lain.', '-10 days');

        $text = $this->recallText(['query' => 'metrics daemon']);

        $this->assertSame(2, substr_count($text, 'session s-ramai'), 'max 2 results per session');
        $this->assertStringContainsString('session s-lain', $text);
    }

    /** Loose results may be returned but must not pose as a full match. */
    public function test_falls_back_to_loose_matching_and_says_so(): void
    {
        $this->message('s1', 'user', 'Cuma menyebut gerbang, tak pernah menyebut kata satunya.');

        $text = $this->recallText(['query' => 'gerbang kuantum']);

        $this->assertStringContainsString('only some', $text);
        $this->assertStringContainsString('Cuma menyebut gerbang', $text);
    }

    public function test_empty_query_gets_a_friendly_answer_without_touching_database(): void
    {
        $this->message('s1', 'user', 'apa pun');

        $this->assertStringContainsString('Empty query', $this->recallText(['query' => '   ...  ']));
    }

    public function test_includes_neighbour_message_from_the_same_session(): void
    {
        $this->message('s1', 'user', 'Kenapa daemon p2p tak mau connect?', '-3 days');
        $this->message('s1', 'assistant', 'Karena presence bohong soal tetangga swarm.', '-3 days');

        $text = $this->recallText(['query' => 'presence bohong']);

        $this->assertStringContainsString('↳', $text);
        $this->assertStringContainsString('Kenapa daemon p2p', $text, 'the triggering question must be included');
    }

    /** A query matching both question and answer must not take two slots for one conversation. */
    public function test_one_conversation_does_not_take_two_slots(): void
    {
        $this->message('s1', 'user', 'aku pingin lihat resource komputer', '-2 days');
        $this->message('s1', 'assistant', 'Ini resource komputer Anda saat ini: CPU 25%.', '-2 days');
        $this->message('s2', 'user', 'bahas resource komputer lagi dong', '-5 days');

        $text = $this->recallText(['query' => 'resource komputer']);

        $this->assertSame(1, substr_count($text, 'session s1'), 'the same conversation may appear only once');
        $this->assertStringContainsString('session s2', $text);
    }

    public function test_limit_is_capped(): void
    {
        for ($i = 0; $i < 30; $i++) {
            $this->message("s{$i}", 'user', "Bahas widget metrics nomor {$i}.", '-'.($i + 1).' days');
        }

        $text = $this->recallText(['query' => 'widget metrics', 'limit' => 999]);

        $this->assertSame(20, substr_count($text, '· session '), 'limit must be clamped to 20');
    }

    // pure helpers

    public function test_tokens_keep_quoted_phrases_and_drop_one_letter_words(): void
    {
        $this->assertSame(['gerbang core', 'lisensi'], RecallQuery::tokens('"gerbang core" a lisensi'));
    }

    public function test_score_is_zero_when_no_token_matches(): void
    {
        $this->assertSame(0.0, RecallQuery::score('halo dunia', 'user', ['kuantum'], 0));
    }

    public function test_recency_only_breaks_ties(): void
    {
        $baruSatuToken = RecallQuery::score('cuma gerbang', 'user', ['gerbang', 'core'], 0);
        $lamaDuaToken = RecallQuery::score('gerbang dan core', 'user', ['gerbang', 'core'], 300);

        $this->assertGreaterThan($baruSatuToken, $lamaDuaToken);
    }
}
