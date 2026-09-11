<?php

namespace App\Licensing\Store;

use RuntimeException;

/** Checkpoint baru punya head lebih rendah dari checkpoint tersimpan — indikasi store lokal di-rollback ke snapshot lama. */
final class RollbackDetectedException extends RuntimeException {}
