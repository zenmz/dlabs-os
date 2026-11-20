<?php

namespace App\Commerce\Order;

/** Transaction vertical; selects the `OrderStateMachine` transition map that decides how an order ends. */
enum OrderVertical: string
{
    case License = 'license';

    case Marketplace = 'marketplace';
}
