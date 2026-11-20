<?php

namespace App\AgentMesh;

/** The fixed refusal codes carried in `reason` of `agent.answer`, `agent.action_result`, and `task.reject`. */
enum RefusalReason: string
{
    case NotMember = 'not_member';
    case Blocked = 'blocked';
    case Private = 'private';
    case Focus = 'focus';
    case Budget = 'budget';
    case Rate = 'rate';
    case PackageGate = 'package_gate';
    case RepoMismatch = 'repo_mismatch';
    case RepoUnlinked = 'repo_unlinked';
    case OwnerRejected = 'owner_rejected';
    case Expired = 'expired';
    case HandoverRefused = 'handover_refused';
}
