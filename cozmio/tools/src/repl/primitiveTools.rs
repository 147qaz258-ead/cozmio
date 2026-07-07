//! Primitive tools accessible inside the REPL VM context.
//!
//! In the TS original this lazily loads tool references to avoid TDZ issues
//! with circular imports. In Rust we simply expose the tool name list since
//! the tool registry is globally accessible.

/// Tool names that are considered "primitive" in REPL mode.
/// These tools are hidden from direct model use when REPL mode is on
/// but still accessible inside the REPL VM context.
pub fn get_repl_primitive_tool_names() -> &'static [&'static str] {
    &[
        cozmio_core::constants::tools::READ_TOOL_NAME_LC,
        cozmio_core::constants::tools::WRITE_TOOL_NAME_LC,
        cozmio_core::constants::tools::EDIT_TOOL_NAME_LC,
        cozmio_core::constants::tools::GLOB_TOOL_NAME_LC,
        cozmio_core::constants::tools::GREP_TOOL_NAME_LC,
        cozmio_core::constants::tools::BASH_TOOL_NAME_LC,
        cozmio_core::constants::tools::NOTEBOOK_EDIT_TOOL_NAME,
        cozmio_core::constants::tools::AGENT_TOOL_NAME_LC,
    ]
}
