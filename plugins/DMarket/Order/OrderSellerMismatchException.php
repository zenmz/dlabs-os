<?php

namespace App\Plugins\DMarket\Order;

use RuntimeException;

/** The approving cert does not own the ordered offer; HTTP callers map to 403, not 422 (the request and order state are valid, the issuer identity is not). */
class OrderSellerMismatchException extends RuntimeException {}
