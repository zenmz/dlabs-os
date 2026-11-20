<?php

namespace App\AgentMesh\Policy;

use RuntimeException;

/** The model daemon cannot answer right now; the request stays queued and is retried, never reported as unavailable. */
class AnswererUnavailable extends RuntimeException {}
