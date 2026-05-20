// Task confirmation flow helpers
// The complex command functions (confirm_pending_task, cancel_pending_task, etc.)
// remain in mod.rs as #[tauri::command] wrappers. This module is reserved for
// extracted internal helper logic if future refactoring splits out sub-steps.
