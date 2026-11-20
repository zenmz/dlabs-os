<?php

namespace App\AgentMesh\Policy;

use RuntimeException;

/** A send toward a peer refused because the assistant conversation asking for it holds member-written text. */
class PeerSendRefused extends RuntimeException {}
