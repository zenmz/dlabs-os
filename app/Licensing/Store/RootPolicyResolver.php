<?php

namespace App\Licensing\Store;

use App\Licensing\Cert\RootPolicy;

/** Source of the `RootPolicy` valid at an epoch; separate from whether that epoch was opened by a valid root-rotate. */
interface RootPolicyResolver
{
    public function forEpoch(int $epoch): ?RootPolicy;
}
