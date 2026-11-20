<?php

namespace App\Licensing\Store;

use RuntimeException;

/** New checkpoint has a lower head than the stored one, indicating a local store rollback. */
final class RollbackDetectedException extends RuntimeException {}
