//! PowerShell Common Parameters (available on all cmdlets via [CmdletBinding()]).
//!
//! Shared between pathValidation and readOnlyValidation to break import cycles.
//! Stored lowercase with leading dash -- callers `.to_lowercase()` their input.

use once_cell::sync::Lazy;
use std::collections::HashSet;

pub const COMMON_SWITCHES: &[&str] = &["-verbose", "-debug"];

pub const COMMON_VALUE_PARAMS: &[&str] = &[
    "-erroraction", "-warningaction", "-informationaction", "-progressaction",
    "-errorvariable", "-warningvariable", "-informationvariable",
    "-outvariable", "-outbuffer", "-pipelinevariable",
];

pub static COMMON_PARAMETERS: Lazy<HashSet<&'static str>> = Lazy::new(|| {
    COMMON_SWITCHES.iter().chain(COMMON_VALUE_PARAMS.iter()).copied().collect()
});
