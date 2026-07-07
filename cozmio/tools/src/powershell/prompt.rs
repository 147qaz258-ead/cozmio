//! PowerShell tool prompt / description generator.
//!
//! Builds the model-facing prompt text for the PowerShell tool, including
//! edition-specific syntax guidance, usage notes, and tool cross-references.

/// PowerShell edition detected on the current system.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PowerShellEdition {
    /// Windows PowerShell 5.1 (powershell.exe)
    Desktop,
    /// PowerShell 7+ (pwsh)
    Core,
}

/// Returns the default timeout in milliseconds for PowerShell commands.
pub fn get_default_timeout_ms() -> u64 {
    // Matches BashTool default
    120_000
}

/// Returns the maximum timeout in milliseconds for PowerShell commands.
pub fn get_max_timeout_ms() -> u64 {
    600_000
}

/// Returns the maximum output length before truncation.
pub fn get_max_output_length() -> usize {
    30_000
}

fn get_background_usage_note(disable_background: bool) -> Option<String> {
    if disable_background {
        return None;
    }
    Some(
        "  - You can use the `run_in_background` parameter to run the command in the background. \
        Only use this if you don't need the result immediately and are OK being notified when the \
        command completes later. You do not need to check the output right away - you'll be \
        notified when it finishes."
            .to_string(),
    )
}

fn get_sleep_guidance(disable_background: bool) -> Option<String> {
    if disable_background {
        return None;
    }
    Some(
        "  - Avoid unnecessary `Start-Sleep` commands:\n\
         \t    - Do not sleep between commands that can run immediately -- just run them.\n\
         \t    - If your command is long running and you would like to be notified when it \
         finishes -- simply run your command using `run_in_background`. There is no need to \
         sleep in this case.\n\
         \t    - Do not retry failing commands in a sleep loop -- diagnose the root cause or \
         consider an alternative approach.\n\
         \t    - If waiting for a background task you started with `run_in_background`, you \
         will be notified when it completes -- do not poll.\n\
         \t    - If you must poll an external process, use a check command rather than \
         sleeping first.\n\
         \t    - If you must sleep, keep the duration short (1-5 seconds) to avoid blocking \
         the user."
            .to_string(),
    )
}

/// Version-specific syntax guidance. The model's training data covers both
/// editions but it can't tell which one it's targeting.
fn get_edition_section(edition: Option<&PowerShellEdition>) -> &'static str {
    match edition {
        Some(PowerShellEdition::Desktop) => "\
PowerShell edition: Windows PowerShell 5.1 (powershell.exe)
   - Pipeline chain operators `&&` and `||` are NOT available -- they cause a parser error. \
To run B only if A succeeds: `A; if ($?) { B }`. To chain unconditionally: `A; B`.
   - Ternary (`?:`), null-coalescing (`??`), and null-conditional (`?.`) operators are NOT \
available. Use `if/else` and explicit `$null -eq` checks instead.
   - Avoid `2>&1` on native executables. In 5.1, redirecting a native command's stderr inside \
PowerShell wraps each line in an ErrorRecord (NativeCommandError) and sets `$?` to `$false` \
even when the exe returned exit code 0. stderr is already captured for you -- don't redirect it.
   - Default file encoding is UTF-16 LE (with BOM). When writing files other tools will read, \
pass `-Encoding utf8` to `Out-File`/`Set-Content`.
   - `ConvertFrom-Json` returns a PSCustomObject, not a hashtable. `-AsHashtable` is not \
available.",

        Some(PowerShellEdition::Core) => "\
PowerShell edition: PowerShell 7+ (pwsh)
   - Pipeline chain operators `&&` and `||` ARE available and work like bash. \
Prefer `cmd1 && cmd2` over `cmd1; cmd2` when cmd2 should only run if cmd1 succeeds.
   - Ternary (`$cond ? $a : $b`), null-coalescing (`??`), and null-conditional (`?.`) \
operators are available.
   - Default file encoding is UTF-8 without BOM.",

        None => "\
PowerShell edition: unknown -- assume Windows PowerShell 5.1 for compatibility
   - Do NOT use `&&`, `||`, ternary `?:`, null-coalescing `??`, or null-conditional `?.`. \
These are PowerShell 7+ only and parser-error on 5.1.
   - To chain commands conditionally: `A; if ($?) { B }`. Unconditionally: `A; B`.",
    }
}

/// Builds the full prompt string for the PowerShell tool.
pub fn get_prompt(edition: Option<&PowerShellEdition>, disable_background: bool) -> String {
    let background_note = get_background_usage_note(disable_background);
    let sleep_guidance = get_sleep_guidance(disable_background);
    let edition_section = get_edition_section(edition);
    let default_timeout = get_default_timeout_ms();
    let max_timeout = get_max_timeout_ms();
    let max_output = get_max_output_length();

    let mut prompt = format!(
        "Executes a given PowerShell command with optional timeout. \
Working directory persists between commands; shell state (variables, functions) does not.\n\n\
IMPORTANT: This tool is for terminal operations via PowerShell: git, npm, docker, and PS cmdlets. \
DO NOT use it for file operations (reading, writing, editing, searching, finding files) - use the \
specialized tools for this instead.\n\n\
{edition_section}\n\n\
Before executing the command, please follow these steps:\n\n\
1. Directory Verification:\n\
   - If the command will create new directories or files, first use `Get-ChildItem` (or `ls`) \
to verify the parent directory exists and is the correct location\n\n\
2. Command Execution:\n\
   - Always quote file paths that contain spaces with double quotes\n\
   - Capture the output of the command.\n\n\
PowerShell Syntax Notes:\n\
   - Variables use $ prefix: $myVar = \"value\"\n\
   - Escape character is backtick (`), not backslash\n\
   - Use Verb-Noun cmdlet naming: Get-ChildItem, Set-Location, New-Item, Remove-Item\n\
   - Common aliases: ls (Get-ChildItem), cd (Set-Location), cat (Get-Content), rm (Remove-Item)\n\
   - Pipe operator | works similarly to bash but passes objects, not text\n\
   - Use Select-Object, Where-Object, ForEach-Object for filtering and transformation\n\
   - String interpolation: \"Hello $name\" or \"Hello $($obj.Property)\"\n\
   - Registry access uses PSDrive prefixes: `HKLM:\\SOFTWARE\\...`, `HKCU:\\...` -- NOT raw \
`HKEY_LOCAL_MACHINE\\...`\n\
   - Environment variables: read with `$env:NAME`, set with `$env:NAME = \"value\"` \
(NOT `Set-Variable` or bash `export`)\n\
   - Call native exe with spaces in path via call operator: \
`& \"C:\\Program Files\\App\\app.exe\" arg1 arg2`\n\n\
Interactive and blocking commands (will hang -- this tool runs with -NonInteractive):\n\
   - NEVER use `Read-Host`, `Get-Credential`, `Out-GridView`, `$Host.UI.PromptForChoice`, \
or `pause`\n\
   - Destructive cmdlets (`Remove-Item`, `Stop-Process`, `Clear-Content`, etc.) may prompt \
for confirmation. Add `-Confirm:$false` when you intend the action to proceed. Use `-Force` \
for read-only/hidden items.\n\
   - Never use `git rebase -i`, `git add -i`, or other commands that open an interactive editor\n\n\
Passing multiline strings (commit messages, file content) to native executables:\n\
   - Use a single-quoted here-string so PowerShell does not expand `$` or backticks inside. \
The closing `'@` MUST be at column 0 (no leading whitespace) on its own line -- indenting it \
is a parse error:\n\
   - Use `@'...'@` (single-quoted, literal) not `@\"...\"@` (double-quoted, interpolated) \
unless you need variable expansion\n\
   - For arguments containing `-`, `@`, or other characters PowerShell parses as operators, \
use the stop-parsing token: `git log --% --format=%H`\n\n\
Usage notes:\n\
  - The command argument is required.\n\
  - You can specify an optional timeout in milliseconds (up to {max_timeout}ms / \
{max_timeout_mins} minutes). If not specified, commands will timeout after \
{default_timeout}ms ({default_timeout_mins} minutes).\n\
  - It is very helpful if you write a clear, concise description of what this command does.\n\
  - If the output exceeds {max_output} characters, output will be truncated before being \
returned to you.",
        edition_section = edition_section,
        max_timeout = max_timeout,
        max_timeout_mins = max_timeout / 60000,
        default_timeout = default_timeout,
        default_timeout_mins = default_timeout / 60000,
        max_output = max_output,
    );

    if let Some(ref note) = background_note {
        prompt.push_str(&format!("\n{}", note));
    }

    prompt.push_str("\n  - Avoid using PowerShell to run commands that have dedicated tools, \
unless explicitly instructed:\n\
    - File search: Use GlobTool (NOT Get-ChildItem -Recurse)\n\
    - Content search: Use GrepTool (NOT Select-String)\n\
    - Read files: Use FileReadTool (NOT Get-Content)\n\
    - Edit files: Use FileEditTool\n\
    - Write files: Use FileWriteTool (NOT Set-Content/Out-File)\n\
    - Communication: Output text directly (NOT Write-Output/Write-Host)\n\
  - When issuing multiple commands:\n\
    - If the commands are independent and can run in parallel, make multiple PowerShell tool \
calls in a single message.\n\
    - If the commands depend on each other and must run sequentially, chain them in a single \
PowerShell call (see edition-specific chaining syntax above).\n\
    - Use `;` only when you need to run commands sequentially but don't care if earlier \
commands fail.\n\
    - DO NOT use newlines to separate commands (newlines are ok in quoted strings and \
here-strings)\n\
  - Do NOT prefix commands with `cd` or `Set-Location` -- the working directory is already set \
to the correct project directory automatically.");

    if let Some(ref guidance) = sleep_guidance {
        prompt.push_str(&format!("\n{}", guidance));
    }

    prompt.push_str("\n  - For git commands:\n\
    - Prefer to create a new commit rather than amending an existing commit.\n\
    - Before running destructive operations (e.g., git reset --hard, git push --force, git \
checkout --), consider whether there is a safer alternative that achieves the same goal. Only \
use destructive operations when they are truly the best approach.\n\
    - Never skip hooks (--no-verify) or bypass signing (--no-gpg-sign, -c commit.gpgsign=false) \
unless the user has explicitly asked for it. If a hook fails, investigate and fix the \
underlying issue.");

    prompt
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_prompt_contains_essential_sections() {
        let prompt = get_prompt(None, false);
        assert!(prompt.contains("PowerShell edition"));
        assert!(prompt.contains("timeout"));
        assert!(prompt.contains("Read-Host"));
        assert!(prompt.contains("stop-parsing"));
        assert!(prompt.contains("git"));
    }

    #[test]
    fn test_prompt_desktop_edition() {
        let prompt = get_prompt(Some(&PowerShellEdition::Desktop), false);
        assert!(prompt.contains("Windows PowerShell 5.1"));
        assert!(prompt.contains("NOT available"));
    }

    #[test]
    fn test_prompt_core_edition() {
        let prompt = get_prompt(Some(&PowerShellEdition::Core), false);
        assert!(prompt.contains("PowerShell 7+"));
        assert!(prompt.contains("ARE available"));
    }

    #[test]
    fn test_background_disabled() {
        let prompt = get_prompt(None, true);
        assert!(!prompt.contains("run_in_background"));
    }

    #[test]
    fn test_background_enabled() {
        let prompt = get_prompt(None, false);
        assert!(prompt.contains("run_in_background"));
    }
}
