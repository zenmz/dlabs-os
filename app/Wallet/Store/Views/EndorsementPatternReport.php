<?php

namespace App\Wallet\Store\Views;

use App\Wallet\Store\Models\EndorsementRecord;
use App\Wallet\Store\Models\MembershipRecord;

/**
 * Siapa menjamin siapa — bahan review pola endorsement yang diminta
 * `15-threat-model.md` ("komunitas besar tetap perlu review pola endorsement").
 *
 * Ini **laporan, bukan gerbang**, dan pemisahan itu disengaja. Gerbang otomatis
 * yang lebih keras dari "dua introducer aktif yang berbeda" akan menolak
 * komunitas kecil yang sah — tempat di mana memang cuma ada beberapa orang yang
 * saling menjamin, dan itu bukan Sybil melainkan komunitas kecil. Yang bisa
 * dilakukan mesin adalah membuat polanya terlihat; yang memutuskan adalah
 * governance, dengan alasan tersendiri.
 */
final class EndorsementPatternReport
{
    /**
     * @return list<array{introducer_member_id: string, endorsed: int, share_bps: int, members: list<string>}>
     */
    public function byIntroducer(string $poolId): array
    {
        $rows = EndorsementRecord::query()->where('pool_id', $poolId)->get();
        $total = max(1, $rows->count());

        $byIntroducer = [];

        foreach ($rows as $row) {
            $byIntroducer[$row->introducer_member_id][] = $row->request_id;
        }

        $report = [];

        foreach ($byIntroducer as $introducer => $requests) {
            $report[] = [
                'introducer_member_id' => (string) $introducer,
                'endorsed' => count($requests),
                // Porsi dari seluruh endorsement pool dalam BASIS POIN (integer),
                // bukan pecahan. Bukan kehati-hatian berlebihan: penjaga
                // struktural `NoFloatGuardTest` menolak float di seluruh
                // `app/Wallet/` justru supaya tak ada yang perlu menilai
                // sendiri mana pecahan yang "aman" — dan angka laporan hari ini
                // punya kebiasaan menjadi angka keputusan besok.
                'share_bps' => intdiv(count($requests) * 10000, $total),
                'members' => array_values(array_unique($requests)),
            ];
        }

        usort($report, fn (array $a, array $b) => $b['endorsed'] <=> $a['endorsed']);

        return $report;
    }

    /**
     * Member yang seluruh penjaminnya adalah orang yang sama persis dengan
     * penjamin member lain — bentuk klaster yang paling sering muncul saat satu
     * pihak memasukkan beberapa identitas sekaligus.
     *
     * @return list<array{signature: string, members: list<string>}>
     */
    public function clusters(string $poolId): array
    {
        $members = MembershipRecord::query()->where('pool_id', $poolId)->get();
        $clusters = [];

        foreach ($members as $member) {
            $refs = $member->endorsement_refs ?? [];

            if ($refs === []) {
                continue;
            }

            $introducers = EndorsementRecord::query()
                ->whereIn('endorsement_id', $refs)
                ->pluck('introducer_member_id')
                ->sort()
                ->values()
                ->all();

            if ($introducers === []) {
                continue;
            }

            $clusters[implode('+', $introducers)][] = $member->member_id;
        }

        $out = [];

        foreach ($clusters as $signature => $memberIds) {
            if (count(array_unique($memberIds)) < 2) {
                continue;
            }

            $out[] = ['signature' => (string) $signature, 'members' => array_values(array_unique($memberIds))];
        }

        return $out;
    }
}
