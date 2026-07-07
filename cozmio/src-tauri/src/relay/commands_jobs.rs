use super::*;
#[tauri::command]
pub fn list_relay_jobs() -> Result<Vec<crate::relay::job_queue::RelayJob>, String> {
    let data_dir = dirs::data_local_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("cozmio");
    Ok(crate::relay::job_queue::list_jobs(&data_dir))
}

/// Read a single Relay job by id.
#[tauri::command]
pub fn get_relay_job(job_id: String) -> Result<Option<crate::relay::job_queue::RelayJob>, String> {
    let data_dir = dirs::data_local_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("cozmio");
    crate::relay::job_queue::read_job(&data_dir, &job_id)
}
