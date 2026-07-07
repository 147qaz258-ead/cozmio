//! `NotebookEdit` tool: replace/insert/delete cells in Jupyter notebooks.
//!
//! Reads and writes `.ipynb` files (JSON format) using serde_json.
//! Operations: replace a cell, insert a new cell, or delete a cell.

use std::fs;
use std::path::Path;

use once_cell::sync::Lazy;
use serde::Serialize;
use serde_json::Value;

use crate::tool_def::required_str;
use crate::{ToolCapability, ToolContext, ToolDef, ToolError, ToolExecutionKind};

use super::constants::NOTEBOOK_EDIT_TOOL_NAME;
use super::prompt::NOTEBOOK_EDIT_SPEC;

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum CellType {
    Code,
    Markdown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum EditMode {
    Replace,
    Insert,
    Delete,
}

#[derive(Debug, Clone, Serialize)]
pub struct NotebookEditOutput {
    pub status: &'static str,
    pub new_source: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cell_id: Option<String>,
    pub cell_type: CellType,
    pub language: String,
    pub edit_mode: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub notebook_path: String,
}

// ---------------------------------------------------------------------------
// Notebook I/O helpers
// ---------------------------------------------------------------------------

/// Read a .ipynb file as JSON.
fn read_notebook(path: &Path) -> Result<Value, ToolError> {
    let content = fs::read_to_string(path).map_err(|e| {
        ToolError::new(
            "notebook_read_failed",
            format!("Failed to read notebook '{}': {}", path.display(), e),
        )
    })?;
    serde_json::from_str(&content).map_err(|e| {
        ToolError::new(
            "notebook_parse_failed",
            format!("Failed to parse notebook '{}': {}", path.display(), e),
        )
    })
}

/// Atomically write a .ipynb file as JSON.
fn write_notebook(path: &Path, notebook: &Value) -> Result<(), ToolError> {
    let tmp_path = path.with_extension("ipynb.tmp");

    let content = serde_json::to_string_pretty(notebook).map_err(|e| {
        ToolError::new(
            "serialization_failed",
            format!("Failed to serialize notebook: {}", e),
        )
    })?;

    fs::write(&tmp_path, &content).map_err(|e| {
        ToolError::new(
            "notebook_write_failed",
            format!("Failed to write notebook tmp file: {}", e),
        )
    })?;

    fs::rename(&tmp_path, path).map_err(|e| {
        let _ = fs::remove_file(&tmp_path);
        ToolError::new(
            "notebook_write_failed",
            format!("Failed to rename notebook tmp file: {}", e),
        )
    })
}

/// Find the index of a cell by its id in the cells array.
fn find_cell_index(cells: &[Value], cell_id: &str) -> Option<usize> {
    for (i, cell) in cells.iter().enumerate() {
        let id = cell.get("id").and_then(|v| v.as_str()).unwrap_or("");
        if id == cell_id {
            return Some(i);
        }
    }
    None
}

/// Build a new notebook cell JSON value.
fn make_cell(cell_type: CellType, new_source: &str, cell_id: Option<&str>) -> Value {
    let cell_type_str = match cell_type {
        CellType::Code => "code",
        CellType::Markdown => "markdown",
    };

    let mut cell = serde_json::json!({
        "cell_type": cell_type_str,
        "source": new_source,
        "metadata": {},
    });

    if cell_type == CellType::Code {
        cell["outputs"] = serde_json::json!([]);
        cell["execution_count"] = Value::Null;
    }

    if let Some(id) = cell_id {
        cell["id"] = serde_json::json!(id);
    }

    cell
}

/// Detect the kernel language from notebook metadata.
fn detect_language(notebook: &Value) -> String {
    notebook
        .get("metadata")
        .and_then(|m| m.get("kernelspec"))
        .and_then(|k| k.get("language"))
        .and_then(|l| l.as_str())
        .unwrap_or("python")
        .to_string()
}

// ---------------------------------------------------------------------------
// Tool struct
// ---------------------------------------------------------------------------

pub struct NotebookEditTool;

impl ToolDef for NotebookEditTool {
    fn name(&self) -> &'static str {
        NOTEBOOK_EDIT_TOOL_NAME
    }

    fn description(&self) -> &'static str {
        super::prompt::DESCRIPTION
    }

    fn spec(&self) -> &'static Lazy<Value> {
        &NOTEBOOK_EDIT_SPEC
    }

    fn execution(&self) -> ToolExecutionKind {
        ToolExecutionKind::InProcess
    }

    fn capability(&self) -> ToolCapability {
        ToolCapability::Write
    }

    fn is_concurrency_safe(&self) -> bool {
        false
    }

    fn execute(&self, _ctx: &ToolContext, args: &Value) -> Result<Value, ToolError> {
        let notebook_path = required_str(args, "notebook_path")?;
        let new_source = required_str(args, "new_source")?;
        let cell_id = args
            .get("cell_id")
            .and_then(|v| v.as_str())
            .map(String::from);
        let cell_type_str = args.get("cell_type").and_then(|v| v.as_str());
        let edit_mode_str = args
            .get("edit_mode")
            .and_then(|v| v.as_str())
            .unwrap_or("replace");

        // Validate notebook_path extension.
        let path = Path::new(notebook_path);
        if path.extension().map_or(true, |ext| ext != "ipynb") {
            return Err(ToolError::new(
                "invalid_argument",
                "File must be a Jupyter notebook (.ipynb file). For editing other file types, use the Edit tool.",
            ));
        }

        // Validate edit_mode.
        let edit_mode = match edit_mode_str {
            "replace" => EditMode::Replace,
            "insert" => EditMode::Insert,
            "delete" => EditMode::Delete,
            _ => {
                return Err(ToolError::new(
                    "invalid_argument",
                    "Edit mode must be replace, insert, or delete.",
                ));
            }
        };

        // Validate cell_type.
        let cell_type = match cell_type_str {
            Some("code") => CellType::Code,
            Some("markdown") => CellType::Markdown,
            None => CellType::Code,
            Some(_) => {
                return Err(ToolError::new(
                    "invalid_argument",
                    "Cell type must be code or markdown.",
                ));
            }
        };

        if edit_mode == EditMode::Insert && cell_type_str.is_none() {
            return Err(ToolError::new(
                "invalid_argument",
                "Cell type is required when using edit_mode=insert.",
            ));
        }

        // Read the notebook.
        let mut notebook = read_notebook(path)?;

        // Detect language before mutable borrow of cells.
        let language = detect_language(&notebook);

        // Get the cells array.
        let cells = notebook
            .get_mut("cells")
            .ok_or_else(|| {
                ToolError::new(
                    "notebook_invalid",
                    "Notebook does not contain a 'cells' array",
                )
            })?
            .as_array_mut()
            .ok_or_else(|| {
                ToolError::new("notebook_invalid", "Notebook 'cells' is not an array")
            })?;

        match edit_mode {
            EditMode::Replace => {
                // cell_id is required for replace.
                let cid = cell_id.as_deref().ok_or_else(|| {
                    ToolError::new("invalid_argument", "cell_id is required for replace mode")
                })?;
                let idx = find_cell_index(cells, cid).ok_or_else(|| {
                    ToolError::new(
                        "cell_not_found",
                        format!("Cell with id '{}' not found", cid),
                    )
                })?;
                let new_cell = make_cell(cell_type, new_source, Some(cid));
                cells[idx] = new_cell;
            }
            EditMode::Insert => {
                // Insert after the cell with cell_id, or at the beginning if no cell_id.
                let new_cell = make_cell(cell_type, new_source, None);
                match cell_id.as_deref() {
                    Some(cid) => {
                        let idx = find_cell_index(cells, cid).ok_or_else(|| {
                            ToolError::new(
                                "cell_not_found",
                                format!("Cell with id '{}' not found", cid),
                            )
                        })?;
                        cells.insert(idx + 1, new_cell);
                    }
                    None => {
                        cells.insert(0, new_cell);
                    }
                }
            }
            EditMode::Delete => {
                let cid = cell_id.as_deref().ok_or_else(|| {
                    ToolError::new("invalid_argument", "cell_id is required for delete mode")
                })?;
                let idx = find_cell_index(cells, cid).ok_or_else(|| {
                    ToolError::new(
                        "cell_not_found",
                        format!("Cell with id '{}' not found", cid),
                    )
                })?;
                cells.remove(idx);
            }
        }

        // Write the modified notebook back to disk.
        write_notebook(path, &notebook)?;

        let output = NotebookEditOutput {
            status: "notebook_edit_success",
            new_source: new_source.to_string(),
            cell_id,
            cell_type,
            language,
            edit_mode: edit_mode_str.to_string(),
            message: None,
            error: None,
            notebook_path: notebook_path.to_string(),
        };

        serde_json::to_value(output)
            .map_err(|e| ToolError::new("serialization_failed", e.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample_notebook() -> Value {
        json!({
            "nbformat": 4,
            "nbformat_minor": 5,
            "metadata": {
                "kernelspec": {
                    "language": "python",
                    "name": "python3"
                }
            },
            "cells": [
                {
                    "id": "cell-1",
                    "cell_type": "code",
                    "source": "print('hello')",
                    "metadata": {},
                    "outputs": [],
                    "execution_count": null
                },
                {
                    "id": "cell-2",
                    "cell_type": "markdown",
                    "source": "# Title",
                    "metadata": {}
                }
            ]
        })
    }

    #[test]
    fn find_cell_index_existing() {
        let nb = sample_notebook();
        let cells = nb["cells"].as_array().expect("cells array");
        assert_eq!(find_cell_index(cells, "cell-1"), Some(0));
        assert_eq!(find_cell_index(cells, "cell-2"), Some(1));
    }

    #[test]
    fn find_cell_index_missing() {
        let nb = sample_notebook();
        let cells = nb["cells"].as_array().expect("cells array");
        assert_eq!(find_cell_index(cells, "nonexistent"), None);
    }

    #[test]
    fn make_cell_code() {
        let cell = make_cell(CellType::Code, "x = 1", Some("test-id"));
        assert_eq!(cell["cell_type"], "code");
        assert_eq!(cell["source"], "x = 1");
        assert_eq!(cell["id"], "test-id");
        assert!(cell.get("outputs").is_some());
    }

    #[test]
    fn make_cell_markdown() {
        let cell = make_cell(CellType::Markdown, "# Hello", None);
        assert_eq!(cell["cell_type"], "markdown");
        assert_eq!(cell["source"], "# Hello");
        assert!(cell.get("id").is_none());
    }

    #[test]
    fn detect_language_python() {
        let nb = sample_notebook();
        assert_eq!(detect_language(&nb), "python");
    }

    #[test]
    fn detect_language_missing_kernelspec() {
        let nb = json!({"metadata": {}});
        assert_eq!(detect_language(&nb), "python");
    }

    #[test]
    fn notebook_roundtrip() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("test.ipynb");
        let nb = sample_notebook();
        write_notebook(&path, &nb).expect("write");
        let read_back = read_notebook(&path).expect("read");
        assert_eq!(read_back["nbformat"], 4);
        assert_eq!(read_back["cells"].as_array().expect("cells").len(), 2);
    }
}
