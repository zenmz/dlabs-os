<?php

namespace App\AgentMesh\Registry;

final readonly class AgentCall
{
    /** @param  array<string, mixed>  $args */
    public function __construct(
        public Capability $capability,
        public array $args,
        public Caller $caller,
        public string $corrId,
        public ?string $question = null,
    ) {}
}
