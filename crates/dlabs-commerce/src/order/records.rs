use subtle::ConstantTimeEq;
use super::record::OrderRecord;
use super::state_machine::OrderStateMachine;
use super::vertical::OrderVertical;
use crate::error::CommerceError;
use std::collections::HashMap;
use std::sync::RwLock;

/// Order store repository trait matching `App\Commerce\Order\OrderRecords`.
pub trait OrderStore: Send + Sync {
    fn find(&self, order_id: &str, role: &str) -> Option<OrderRecord>;
    fn save(&self, record: OrderRecord) -> Result<OrderRecord, CommerceError>;
    fn list_by_role(&self, role: &str) -> Vec<OrderRecord>;
}

/// In-memory order store implementation for testing and embedding.
#[derive(Debug, Default)]
pub struct MemoryOrderStore {
    records: RwLock<HashMap<(String, String), OrderRecord>>,
}

impl MemoryOrderStore {
    pub fn new() -> Self {
        Self {
            records: RwLock::new(HashMap::new()),
        }
    }
}

impl OrderStore for MemoryOrderStore {
    fn find(&self, order_id: &str, role: &str) -> Option<OrderRecord> {
        let key = (order_id.to_string(), role.to_string());
        self.records.read().ok()?.get(&key).cloned()
    }

    fn save(&self, mut record: OrderRecord) -> Result<OrderRecord, CommerceError> {
        let key = (record.order_id.clone(), record.role.clone());
        let mut map = self
            .records
            .write()
            .map_err(|_| CommerceError::Internal("Lock poisoned".to_string()))?;

        if record.id.is_none() {
            record.id = Some((map.len() + 1) as i64);
        }

        map.insert(key, record.clone());
        Ok(record)
    }

    fn list_by_role(&self, role: &str) -> Vec<OrderRecord> {
        let map = match self.records.read() {
            Ok(m) => m,
            Err(_) => return Vec::new(),
        };
        map.values().filter(|r| r.role == role).cloned().collect()
    }
}

/// OrderRecords helper functions matching static methods in PHP `App\Commerce\Order\OrderRecords`.
pub struct OrderRecords;

impl OrderRecords {
    pub fn require(store: &dyn OrderStore, order_id: &str, expected_role: &str) -> Result<OrderRecord, CommerceError> {
        store.find(order_id, expected_role).ok_or_else(|| CommerceError::OrderNotFound {
            order_id: order_id.to_string(),
            expected_role: expected_role.to_string(),
        })
    }

    pub fn vertical_of(record: &OrderRecord) -> OrderVertical {
        record.vertical_enum()
    }

    pub fn state_machine_for(record: &OrderRecord) -> OrderStateMachine {
        OrderStateMachine::new(Self::vertical_of(record))
    }

    /// Whether an inbound frame really comes from this record's counterparty: an in-process caller (`None`) passes.
    pub fn sent_by_counterparty(record: &OrderRecord, sender: Option<&str>) -> bool {
        let Some(sender) = sender else {
            return true;
        };
        if sender.is_empty() {
            return false;
        }
        let expected = Self::counterparty_of(record);
        expected.len() == sender.len() && expected.as_bytes().ct_eq(sender.as_bytes()).into()
    }

    pub fn counterparty_of(record: &OrderRecord) -> String {
        if let Some(ref cp) = record.counterparty_endpoint_id
            && !cp.is_empty()
        {
            return cp.clone();
        }

        if record.role == "buyer" {
            record.request_json
                .get("seller_endpoint_id")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string()
        } else {
            record.request_json
                .get("buyer_reply_address")
                .and_then(|v| v.get("endpoint_id"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string()
        }
    }
}
