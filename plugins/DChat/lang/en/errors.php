<?php

return [
    'package_not_installed' => 'The :type package ":slug" is not installed on this machine.',
    'artifact_too_large' => 'The :size MB package exceeds the 64 MB kernel blob ceiling, and blob transfer has no resume.',
    'artifact_gone' => 'The artifact for this offer is no longer on the sender\'s disk.',
    'blob_id_mismatch' => 'The kernel stored the blob as :actual, not :expected.',
    'blob_id_mismatch_short' => 'kernel blob id does not match the artifact sha256',
    'export_dir_failed' => 'Could not prepare :dir.',
    'push_failed' => 'Could not offer the package: :error',

    'job_not_found' => 'No such delivery on this machine.',
    'decide_failed' => 'Could not send the decision: :error',
    'offer_not_pending' => 'That offer has already been decided.',
    'offer_expired' => 'This offer expired before it was decided.',
    'declined_by_user' => 'Declined on the receiving node.',
    'too_many_offers_from_sender' => 'This node is already holding :max undecided offers from you.',
    'too_many_offers_total' => 'This node is already holding :max undecided offers.',
    'adoption_removed' => 'This node no longer has a notion of managers — offer the package instead; every delivery is decided on its own.',
    'legacy_app' => 'Package delivery moved into DChat on this node — update the sending node, its version speaks a protocol nobody listens to here anymore.',

    'sender_lacks_bytes' => 'The sender is reachable but does not have the artifact bytes.',
    'sha256_mismatch' => 'The artifact sha256 does not match what the sender announced.',
    'slug_mismatch' => 'The slug in the artifact manifest does not match what the sender announced.',
    'protected_package' => 'Packages shipped with the OS cannot be overwritten by a delivery from another node.',
    'daemon_no_runner_here' => 'This package carries a daemon, but this machine has no daemon runner (drunnerd/launchd), so the daemon would never start.',
    'frontend_no_npm_here' => 'This package has a frontend, but this machine has no npm — its bundle would never be built and its window would open empty.',
    'zip_unreadable' => 'The artifact is not a zip that can be opened.',
    'manifest_missing' => 'The artifact has no readable manifest.json.',
    'daemon_unreachable' => 'The P2P daemon is not reachable yet, so groups cannot be stored on this node.',
];
