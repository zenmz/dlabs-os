<?php

namespace App\Wallet\Ledger\Validation;

/**
 * Kumpulan hasil aturan untuk satu block.
 *
 * `isAcceptable()` **tidak** memaafkan `NotEnforced` — ia false begitu ada satu
 * `Fail`, dan pemanggil yang peduli pada celah penegakan menanyakannya lewat
 * {@see self::notEnforcedNumbers()}. Dua pertanyaan berbeda ("apakah block ini
 * sah menurut yang bisa kuperiksa" vs "apa yang tidak bisa kuperiksa") sengaja
 * tidak dilebur jadi satu boolean; melebur keduanya adalah cara paling rapi
 * untuk membuat celah penegakan tak terlihat.
 */
final readonly class ValidationReport
{
    /** @param  list<RuleResult>  $results */
    public function __construct(public array $results) {}

    public function isAcceptable(): bool
    {
        return $this->failures() === [];
    }

    /** @return list<RuleResult> */
    public function failures(): array
    {
        return array_values(array_filter($this->results, fn (RuleResult $r) => $r->outcome === RuleOutcome::Fail));
    }

    /** @return list<int> nomor aturan yang GAGAL, urut menaik */
    public function failedNumbers(): array
    {
        $numbers = array_map(fn (RuleResult $r) => $r->rule->number(), $this->failures());
        sort($numbers);

        return $numbers;
    }

    /** @return list<int> nomor aturan yang BELUM DITEGAKKAN, urut menaik */
    public function notEnforcedNumbers(): array
    {
        $numbers = array_map(
            fn (RuleResult $r) => $r->rule->number(),
            array_filter($this->results, fn (RuleResult $r) => $r->outcome === RuleOutcome::NotEnforced),
        );
        sort($numbers);

        return array_values($numbers);
    }

    public function forRule(Rule $rule): ?RuleResult
    {
        foreach ($this->results as $result) {
            if ($result->rule === $rule) {
                return $result;
            }
        }

        return null;
    }

    public function summary(): string
    {
        return implode('; ', array_map(
            fn (RuleResult $r) => "#{$r->rule->number()} {$r->outcome->value}".($r->detail !== '' ? " ({$r->detail})" : ''),
            $this->results,
        ));
    }
}
