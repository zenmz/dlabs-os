use serde::{Deserialize, Serialize};

/// Transaction vertical matching `App\Commerce\Order\OrderVertical`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum OrderVertical {
    #[default]
    License,
    Marketplace,
}

impl OrderVertical {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::License => "license",
            Self::Marketplace => "marketplace",
        }
    }

    pub fn from_str_lossy(s: &str) -> Self {
        match s {
            "marketplace" => Self::Marketplace,
            _ => Self::License,
        }
    }
}
