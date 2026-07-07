use crate::config::InjectiveConfig;
use crate::error::InjectiveError;
use crate::types::AgentRegistration;
use std::process::Command;

pub async fn run_registration(
    config: &InjectiveConfig,
) -> Result<AgentRegistration, InjectiveError> {
    let script_path = config
        .register_script_path
        .as_ref()
        .ok_or_else(|| InjectiveError::Config("register_script_path not set".into()))?;

    let private_key = config
        .private_key
        .as_ref()
        .ok_or_else(|| InjectiveError::Config("private_key not set".into()))?;

    let pinata_jwt = config
        .pinata_jwt
        .as_ref()
        .ok_or_else(|| InjectiveError::Config("pinata_jwt not set".into()))?;

    log::info!("[injective] starting sidecar registration...");

    let output = Command::new("node")
        .arg(script_path)
        .env("INJ_PRIVATE_KEY", private_key)
        .env("INJ_NETWORK", &config.network)
        .env("PINATA_JWT", pinata_jwt)
        .env("AGENT_NAME", "Cozmio-Recall")
        .env("AGENT_TYPE", "data")
        .env(
            "AGENT_DESCRIPTION",
            "Memory query agent, answers 'what just happened'",
        )
        .output();

    let output = match output {
        Ok(o) => o,
        Err(e) => {
            return Err(InjectiveError::Sidecar(format!(
                "Failed to start node process: {}",
                e
            )))
        }
    };

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(InjectiveError::RegistrationFailed(format!(
            "Sidecar exited with error: {}",
            stderr
        )));
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let registration: AgentRegistration = serde_json::from_str(stdout.trim()).map_err(|e| {
        InjectiveError::RegistrationFailed(format!(
            "Failed to parse sidecar output: {} (raw: {})",
            e, stdout
        ))
    })?;

    save_identity(config, &registration)?;
    log::info!(
        "[injective] registration complete: agent_id={}, scan_url={}",
        registration.agent_id,
        registration.scan_url
    );

    Ok(registration)
}

pub fn save_identity(
    config: &InjectiveConfig,
    registration: &AgentRegistration,
) -> Result<(), InjectiveError> {
    config.ensure_runtime_dir()?;
    let json = serde_json::to_string_pretty(registration)?;
    std::fs::write(config.identity_path(), json)?;
    Ok(())
}

pub fn load_identity(config: &InjectiveConfig) -> Result<AgentRegistration, InjectiveError> {
    let path = config.identity_path();
    if !path.exists() {
        return Err(InjectiveError::IdentityNotFound);
    }
    let data = std::fs::read_to_string(&path)?;
    let registration: AgentRegistration = serde_json::from_str(&data)?;
    Ok(registration)
}

pub fn has_identity(config: &InjectiveConfig) -> bool {
    config.identity_path().exists()
}
