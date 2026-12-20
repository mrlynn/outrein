//! Compatibility adapter preserving desktop and JSON CLI event serialization.
use crate::{
    agent::ChatEvent,
    error::{AppError, AppResult},
    runtime::EventSink,
};
use tauri::ipc::Channel;

impl EventSink for Channel<ChatEvent> {
    fn send(&self, event: ChatEvent) -> AppResult<()> {
        Channel::send(self, event).map_err(|e| AppError::Other(format!("UI channel closed: {e}")))
    }
}
