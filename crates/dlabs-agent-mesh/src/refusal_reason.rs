use serde::{Deserialize, Serialize};

/// The fixed refusal codes carried in `reason` of `agent.answer`, `agent.action_result`, and `task.reject`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RefusalReason {
    NotMember,
    Blocked,
    Private,
    Focus,
    Budget,
    Rate,
    PackageGate,
    RepoMismatch,
    RepoUnlinked,
    OwnerRejected,
    Expired,
    HandoverRefused,
}

impl RefusalReason {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::NotMember => "not_member",
            Self::Blocked => "blocked",
            Self::Private => "private",
            Self::Focus => "focus",
            Self::Budget => "budget",
            Self::Rate => "rate",
            Self::PackageGate => "package_gate",
            Self::RepoMismatch => "repo_mismatch",
            Self::RepoUnlinked => "repo_unlinked",
            Self::OwnerRejected => "owner_rejected",
            Self::Expired => "expired",
            Self::HandoverRefused => "handover_refused",
        }
    }

    pub fn from_str_lossy(s: &str) -> Option<Self> {
        match s {
            "not_member" => Some(Self::NotMember),
            "blocked" => Some(Self::Blocked),
            "private" => Some(Self::Private),
            "focus" => Some(Self::Focus),
            "budget" => Some(Self::Budget),
            "rate" => Some(Self::Rate),
            "package_gate" => Some(Self::PackageGate),
            "repo_mismatch" => Some(Self::RepoMismatch),
            "repo_unlinked" => Some(Self::RepoUnlinked),
            "owner_rejected" => Some(Self::OwnerRejected),
            "expired" => Some(Self::Expired),
            "handover_refused" => Some(Self::HandoverRefused),
            _ => None,
        }
    }
}
