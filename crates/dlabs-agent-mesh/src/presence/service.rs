use super::status::{CalendarBlock, ManualPresence, PresenceState};
use std::sync::RwLock;

/// Presence service matching `App\AgentMesh\Presence\PresenceService`.
#[derive(Debug, Default)]
pub struct PresenceService {
    manual: RwLock<Option<ManualPresence>>,
    calendar: RwLock<Option<CalendarBlock>>,
    is_away: RwLock<bool>,
}

impl PresenceService {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_away(&self, away: bool) {
        if let Ok(mut a) = self.is_away.write() {
            *a = away;
        }
    }

    pub fn set_manual(&self, status: PresenceState, until: Option<i64>) {
        if let Ok(mut m) = self.manual.write() {
            *m = Some(ManualPresence { status, until });
        }
    }

    pub fn clear_manual(&self) {
        if let Ok(mut m) = self.manual.write() {
            *m = None;
        }
    }

    pub fn manual(&self, now: i64) -> Option<ManualPresence> {
        let m = self.manual.read().ok()?.clone()?;
        if let Some(until) = m.until
            && now >= until
        {
            return None;
        }
        Some(m)
    }

    pub fn set_calendar_block(&self, state: PresenceState, until: i64) {
        if let Ok(mut c) = self.calendar.write() {
            *c = Some(CalendarBlock { state, until });
        }
    }

    pub fn calendar_block(&self, now: i64) -> Option<CalendarBlock> {
        let c = self.calendar.read().ok()?.clone()?;
        if now >= c.until {
            return None;
        }
        Some(c)
    }

    pub fn current(&self, now: i64) -> PresenceState {
        if self.is_away.read().map(|g| *g).unwrap_or(false) {
            return PresenceState::Away;
        }

        if let Some(m) = self.manual(now) {
            return m.status;
        }

        if let Some(c) = self.calendar_block(now) {
            return c.state;
        }

        PresenceState::Online
    }

    pub fn in_focus(&self, now: i64) -> bool {
        self.current(now) == PresenceState::Focus
    }
}
