use std::fmt;
use std::sync::Arc;

pub type EventHandlerFn = Arc<dyn Fn(&str) -> Result<(), String> + Send + Sync>;

pub struct EventHandler {
    pub event_name: String,
    pub handler: EventHandlerFn,
}

impl fmt::Debug for EventHandler {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EventHandler")
            .field("event_name", &self.event_name)
            .finish_non_exhaustive()
    }
}

#[derive(Default, Clone)]
pub struct EventRegistry {
    handlers: Vec<Arc<EventHandler>>,
}

impl fmt::Debug for EventRegistry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EventRegistry")
            .field("handlers_count", &self.handlers.len())
            .finish()
    }
}

impl EventRegistry {
    pub fn new() -> Self {
        Self {
            handlers: Vec::new(),
        }
    }

    pub fn subscribe<F>(&mut self, event_name: impl Into<String>, handler: F) -> &mut Self
    where
        F: Fn(&str) -> Result<(), String> + Send + Sync + 'static,
    {
        self.handlers.push(Arc::new(EventHandler {
            event_name: event_name.into(),
            handler: Arc::new(handler),
        }));
        self
    }

    pub fn handle(&self, event_name: &str, payload_json: &str) -> Result<(), String> {
        let mut handled = false;
        for h in &self.handlers {
            if h.event_name == "*" || h.event_name == event_name {
                (h.handler)(payload_json)?;
                handled = true;
            }
        }
        if !handled {
            // Unhandled events are harmless, return Ok
        }
        Ok(())
    }
}
