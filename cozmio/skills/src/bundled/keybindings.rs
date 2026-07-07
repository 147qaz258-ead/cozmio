//! Bundled skill: keybindings-help — customize keyboard shortcuts.
//!
//! Use when the user wants to customize keyboard shortcuts, rebind keys,
//! add chord bindings, or modify ~/.claude/keybindings.json.

use std::collections::HashMap;

use super::super::bundled_skills::{BundledSkillDefinition, ContentBlock};

const SECTION_INTRO: &str = r#"# Keybindings Skill

Create or modify `~/.claude/keybindings.json` to customize keyboard shortcuts.

## CRITICAL: Read Before Write

**Always read `~/.claude/keybindings.json` first** (it may not exist yet). Merge changes with existing bindings — never replace the entire file.

- Use **Edit** tool for modifications to existing files
- Use **Write** tool only if the file does not exist yet"#;

const SECTION_FILE_FORMAT: &str = r#"## File Format

```json
{
  "$schema": "https://www.schemastore.org/claude-code-keybindings.json",
  "$docs": "https://code.claude.com/docs/en/keybindings",
  "bindings": [
    {
      "context": "Chat",
      "bindings": {
        "ctrl+e": "chat:externalEditor"
      }
    }
  ]
}
```

Always include the `$schema` and `$docs` fields."#;

const SECTION_KEYSTROKE_SYNTAX: &str = r#"## Keystroke Syntax

**Modifiers** (combine with `+`):
- `ctrl` (alias: `control`)
- `alt` (aliases: `opt`, `option`) — note: `alt` and `meta` are identical in terminals
- `shift`
- `meta` (aliases: `cmd`, `command`)

**Special keys**: `escape`/`esc`, `enter`/`return`, `tab`, `space`, `backspace`, `delete`, `up`, `down`, `left`, `right`

**Chords**: Space-separated keystrokes, e.g. `ctrl+k ctrl+s` (1-second timeout between keystrokes)

**Examples**: `ctrl+shift+p`, `alt+enter`, `ctrl+k ctrl+n`"#;

const SECTION_UNBINDING: &str = r#"## Unbinding Default Shortcuts

Set a key to `null` to remove its default binding:

```json
{
  "context": "Chat",
  "bindings": {
    "ctrl+s": null
  }
}
```"#;

const SECTION_INTERACTION: &str = r#"## How User Bindings Interact with Defaults

- User bindings are **additive** — they are appended after the default bindings
- To **move** a binding to a different key: unbind the old key (`null`) AND add the new binding
- A context only needs to appear in the user's file if they want to change something in that context"#;

const SECTION_COMMON_PATTERNS: &str = r#"## Common Patterns

### Rebind a key
To change the external editor shortcut from `ctrl+g` to `ctrl+e`:
```json
{
  "context": "Chat",
  "bindings": {
    "ctrl+g": null,
    "ctrl+e": "chat:externalEditor"
  }
}
```

### Add a chord binding
```json
{
  "context": "Global",
  "bindings": {
    "ctrl+k ctrl+t": "app:toggleTodos"
  }
}
```"#;

const SECTION_BEHAVIORAL_RULES: &str = r#"## Behavioral Rules

1. Only include contexts the user wants to change (minimal overrides)
2. Validate that actions and contexts are from the known lists below
3. Warn the user proactively if they choose a key that conflicts with reserved shortcuts or common tools like tmux (`ctrl+b`) and screen (`ctrl+a`)
4. When adding a new binding for an existing action, the new binding is additive (existing default still works unless explicitly unbound)
5. To fully replace a default binding, unbind the old key AND add the new one"#;

const SECTION_DOCTOR: &str = r#"## Validation with /doctor

The `/doctor` command includes a "Keybinding Configuration Issues" section that validates `~/.claude/keybindings.json`.

### Common Issues and Fixes

| Issue | Cause | Fix |
|-------|-------|-----|
| `keybindings.json must have a "bindings" array` | Missing wrapper object | Wrap bindings in `{ "bindings": [...] }` |
| `"bindings" must be an array` | `bindings` is not an array | Set `"bindings"` to an array |
| `Unknown context "X"` | Typo or invalid context name | Use exact context names from the Available Contexts table |
| `Duplicate key "X" in Y bindings` | Same key defined twice in one context | Remove the duplicate; JSON uses only the last value |
| `"X" may not work: ...` | Key conflicts with terminal/OS reserved shortcut | Choose a different key (see Reserved Shortcuts section) |
| `Could not parse keystroke "X"` | Invalid key syntax | Check syntax: use `+` between modifiers, valid key names |
| `Invalid action for "X"` | Action value is not a string or null | Actions must be strings like `"app:help"` or `null` to unbind |

**Errors** prevent bindings from working and must be fixed. **Warnings** indicate potential conflicts but the binding may still work."#;

const SECTION_RESERVED_SHORTCUTS: &str = r#"## Reserved Shortcuts

### Non-rebindable (errors)
- `ctrl+c` — Terminal interrupt (SIGINT)
- `ctrl+d` — Terminal EOF

### Terminal reserved (errors/warnings)
- `ctrl+z` — Terminal suspend (SIGTSTP) — may conflict
- `ctrl+l` — Terminal clear — may conflict

### macOS reserved (errors)
- `cmd+q` — Quit application
- `cmd+w` — Close window
- `cmd+n` — New window"#;

const SECTION_AVAILABLE_CONTEXTS: &str = r#"## Available Contexts

| Context | Description |
|---------|-------------|
| `Global` | Active in all contexts |
| `Chat` | Main chat input |
| `Autocomplete` | Autocomplete menu |
| `Confirmation` | Confirmation dialogs |
| `Tabs` | Tab navigation |
| `Transcript` | Transcript view |
| `HistorySearch` | History search |
| `Task` | Task display |
| `ThemePicker` | Theme picker |
| `Help` | Help overlay |
| `Attachments` | File attachments |
| `Footer` | Footer bar |
| `MessageSelector` | Message selection |
| `DiffDialog` | Diff viewer |
| `ModelPicker` | Model picker |
| `Select` | Generic selection |

## Available Actions

| Action | Default Key(s) | Context |
|--------|---------------|---------|
| `app:help` | `escape` | Global |
| `chat:submit` | `enter` | Chat |
| `chat:newline` | `shift+enter` | Chat |
| `chat:externalEditor` | `ctrl+g` | Chat |
| `autocomplete:select` | `enter` | Autocomplete |
| `autocomplete:cancel` | `escape` | Autocomplete |
| `confirm:accept` | `enter` | Confirmation |
| `confirm:cancel` | `escape` | Confirmation |
| `tabs:next` | `ctrl+n` | Tabs |
| `tabs:previous` | `ctrl+p` | Tabs |"#;

fn get_prompt(args: &str) -> Vec<ContentBlock> {
    let mut sections = vec![
        SECTION_INTRO.to_string(),
        SECTION_FILE_FORMAT.to_string(),
        SECTION_KEYSTROKE_SYNTAX.to_string(),
        SECTION_UNBINDING.to_string(),
        SECTION_INTERACTION.to_string(),
        SECTION_COMMON_PATTERNS.to_string(),
        SECTION_BEHAVIORAL_RULES.to_string(),
        SECTION_DOCTOR.to_string(),
        SECTION_RESERVED_SHORTCUTS.to_string(),
        SECTION_AVAILABLE_CONTEXTS.to_string(),
    ];

    if !args.is_empty() {
        sections.push(format!("## User Request\n\n{}", args));
    }

    vec![ContentBlock::Text {
        text: sections.join("\n\n"),
    }]
}

/// Return the bundled skill definition for `/keybindings-help`.
pub fn keybindings_skill() -> BundledSkillDefinition {
    BundledSkillDefinition {
        name: "keybindings-help".to_string(),
        description: r#"Use when the user wants to customize keyboard shortcuts, rebind keys, add chord bindings, or modify ~/.claude/keybindings.json. Examples: "rebind ctrl+s", "add a chord shortcut", "change the submit key", "customize keybindings"."#.to_string(),
        aliases: vec![],
        when_to_use: None,
        argument_hint: None,
        allowed_tools: vec!["Read".to_string()],
        model: None,
        disable_model_invocation: false,
        user_invocable: false,
        is_enabled: None, // In TS: isKeybindingCustomizationEnabled
        hooks: None,
        context: None,
        agent: None,
        files: HashMap::new(),
        get_prompt_for_command: get_prompt,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prompt_contains_file_format() {
        let blocks = get_prompt("");
        match &blocks[0] {
            ContentBlock::Text { text } => {
                assert!(text.contains("File Format"));
                assert!(text.contains("Keystroke Syntax"));
            }
            _ => panic!("expected text block"),
        }
    }

    #[test]
    fn args_add_user_request() {
        let blocks = get_prompt("rebind ctrl+s");
        match &blocks[0] {
            ContentBlock::Text { text } => {
                assert!(text.contains("rebind ctrl+s"));
            }
            _ => panic!("expected text block"),
        }
    }
}
