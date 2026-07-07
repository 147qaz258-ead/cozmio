use serde::Serialize;
use std::path::Path;
use std::time::Instant;

use crate::{parse_cases_file, run_one, AskResult, EvalResult};

#[derive(Serialize)]
pub struct Stage1Report {
    pub total_cases: usize,
    pub passed_cases: usize,
    pub failed_cases: usize,
    pub total_elapsed_ms: u128,
    pub details: Vec<Stage1CaseResult>,
}

#[derive(Serialize)]
pub struct Stage1CaseResult {
    pub case_id: String,
    pub passed: bool,
    pub ask_result: AskResult,
    pub mechanical_checks: MechanicalChecks,
}

#[derive(Serialize)]
pub struct MechanicalChecks {
    pub has_tool_call: bool,
    pub has_tool_result: bool,
    pub no_model_error: bool,
    pub no_tool_panic: bool,
    pub has_factual_data: bool,
    pub response_not_empty: bool,
}

pub async fn run_stage1_bench(
    data_dir: &Path,
    config: &cozmio::context::config::Config,
    out_dir: Option<&Path>,
) -> EvalResult<i32> {
    let mut cases_path =
        Path::new("../verification/recall_chat_eval/cases.stage1.json").to_path_buf();

    if !cases_path.exists() {
        // Fallback: check workspace root if running from somewhere else
        cases_path = Path::new("verification/recall_chat_eval/cases.stage1.json").to_path_buf();
    }
    if !cases_path.exists() {
        cases_path =
            Path::new("../../verification/recall_chat_eval/cases.stage1.json").to_path_buf();
    }

    if !cases_path.exists() {
        eprintln!(
            "[STAGE1] cases file not found at any known location (last tried: {})",
            cases_path.display()
        );
        return Ok(1);
    }

    run_with_cases(data_dir, config, out_dir, &cases_path).await
}

async fn run_with_cases(
    data_dir: &Path,
    config: &cozmio::context::config::Config,
    out_dir: Option<&Path>,
    cases_path: &Path,
) -> EvalResult<i32> {
    let cases = parse_cases_file(cases_path)?;
    let mut results = Vec::new();
    let started = Instant::now();

    for (case_id, question) in cases {
        eprintln!("[STAGE1] Running case {} ...", case_id);
        let ask_result = run_one(data_dir, config, &case_id, &question).await;

        let checks = verify_mechanical_checks(data_dir, &ask_result).await;
        let passed = checks.no_model_error
            && checks.no_tool_panic
            && checks.response_not_empty
            && ask_result.error.is_none();

        eprintln!("[STAGE1] Case {} finished. Passed: {}", case_id, passed);
        results.push(Stage1CaseResult {
            case_id,
            passed,
            ask_result,
            mechanical_checks: checks,
        });
    }

    let total = results.len();
    let passed = results.iter().filter(|r| r.passed).count();
    let failed = total - passed;

    let report = Stage1Report {
        total_cases: total,
        passed_cases: passed,
        failed_cases: failed,
        total_elapsed_ms: started.elapsed().as_millis(),
        details: results,
    };

    let json = serde_json::to_string_pretty(&report)?;
    println!("{}", json);

    let final_out_dir = out_dir
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| Path::new("verification/stage1").to_path_buf());

    std::fs::create_dir_all(&final_out_dir)?;
    let report_path = final_out_dir.join("report.json");
    std::fs::write(&report_path, &json)?;
    eprintln!("[STAGE1] Wrote report to {}", report_path.display());

    Ok(if failed > 0 { 1 } else { 0 })
}

async fn verify_mechanical_checks(data_dir: &Path, res: &AskResult) -> MechanicalChecks {
    let mut has_tool_call = false;
    let mut has_tool_result = false;
    let mut no_tool_panic = true;

    // Check trace file
    if let Ok(content) = std::fs::read_to_string(&res.trace_path) {
        for line in content.lines() {
            if line.contains("\"tool_call\"") {
                has_tool_call = true;
            }
            if line.contains("\"tool_result\"") {
                has_tool_result = true;
            }
            if line.contains("panic") || line.contains("Panic") {
                no_tool_panic = false;
            }
        }
    }

    // Check fact_stream data (JSONL snapshots exist under perception/events/fact_stream/)
    let fact_stream_dir = data_dir
        .join("perception")
        .join("events")
        .join("fact_stream");
    let has_factual_data = fact_stream_dir.exists()
        && std::fs::read_dir(&fact_stream_dir)
            .map(|mut d| d.next().is_some())
            .unwrap_or(false);

    let no_model_error = !res.answer.contains("[ERROR]") && !res.answer.contains("error");
    let response_not_empty = !res.answer.trim().is_empty();

    MechanicalChecks {
        has_tool_call,
        has_tool_result,
        no_model_error,
        no_tool_panic,
        has_factual_data,
        response_not_empty,
    }
}
