<?php

namespace App\Mcp\Attributes;

use Attribute;

/**
 * A tool that changes state but stays offered in an assistant chat that holds member data, because it applies the
 * peer-data rules itself (confirmations, refusals, or a peer-provenance stamp on what it writes).
 */
#[Attribute(Attribute::TARGET_CLASS)]
final class AllowedWithPeerData {}
