<?php

namespace App\Wallet\Ledger\Validation;

final readonly class RuleResult
{
    private function __construct(
        public Rule $rule,
        public RuleOutcome $outcome,
        public string $detail,
    ) {}

    public static function pass(Rule $rule): self
    {
        return new self($rule, RuleOutcome::Pass, '');
    }

    public static function fail(Rule $rule, string $detail): self
    {
        return new self($rule, RuleOutcome::Fail, $detail);
    }

    /**
     * @param  string  $waitingFor  objek/fase yang ditunggu — bukan basa-basi:
     *                              "belum ditegakkan" tanpa menyebut apa yang
     *                              ditunggu tidak punya tanggal jatuh tempo, dan
     *                              yang begitu tidak pernah dikerjakan.
     */
    public static function notEnforced(Rule $rule, string $waitingFor): self
    {
        return new self($rule, RuleOutcome::NotEnforced, $waitingFor);
    }

    public function passed(): bool
    {
        return $this->outcome === RuleOutcome::Pass;
    }
}
