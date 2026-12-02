//! Terminal accessors that read the fake server's private state.

use super::{super::terminal_routes::Terminals, FakeServer};

impl FakeServer {
    pub(crate) fn terminals<T>(&self, access: impl FnOnce(&mut Terminals) -> T) -> T {
        access(&mut self.state.lock().unwrap().runtime.terminals)
    }

    pub(crate) fn pending_attempts(&self) -> usize {
        self.state.lock().unwrap().runtime.attempts.len()
    }
}
