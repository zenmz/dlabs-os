<?php

namespace App\AgentMesh\Registry;

use InvalidArgumentException;

final readonly class AgentCard
{
    /** @param  list<Capability>  $capabilities */
    public function __construct(
        public string $agent,
        public string $label,
        public array $capabilities,
    ) {
        if (! preg_match('/^[a-z0-9][a-z0-9_-]*$/', $agent)) {
            throw new InvalidArgumentException("Agent slug is invalid: {$agent}");
        }
        foreach ($capabilities as $capability) {
            if (! $capability instanceof Capability || $capability->agent() !== $agent) {
                throw new InvalidArgumentException("Capability does not belong to agent {$agent}.");
            }
        }
    }

    /** @return array{agent: string, capabilities: list<array{id: string, mode: string, model: bool}>} */
    public function announced(): array
    {
        return [
            'agent' => $this->agent,
            'capabilities' => array_values(array_map(fn (Capability $c) => $c->announced(), array_filter($this->capabilities, fn (Capability $c) => ! $c->ownerOnly))),
        ];
    }
}
