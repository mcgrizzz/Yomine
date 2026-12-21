use std::sync::Mutex;

use tauri::State;

use crate::{
    dto::KnowledgeSummaryDto,
    state::AppState,
};

#[tauri::command]
pub fn get_knowledge_summary(state: State<'_, Mutex<AppState>>) -> Option<KnowledgeSummaryDto> {
    state.lock().unwrap().knowledge_summary.clone()
}
