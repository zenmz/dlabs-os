<?php

namespace App\AgentMesh\Tasks;

use RuntimeException;

/** Neither the kind's handler nor the core fallback could take the task; the frame is left un-acked and replayed. */
class TaskHandlerFailed extends RuntimeException {}
