use crate::archive::legacy_decision_layer::task_context_protocol::TaskContextPromptPacket;

pub const MAX_COMPILED_TASK_SECTION_CHARS: usize = 480;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContextCompilerInput {
    pub current_screen: String,
    pub task_context: Option<TaskContextPromptPacket>,
    pub long_term_memory: String,
    pub recall_memory: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompiledContextPacket {
    pub final_context: String,
    pub channels: Vec<(String, String)>,
}

pub fn compile_observer_context(
    input: ContextCompilerInput,
    max_chars: usize,
) -> CompiledContextPacket {
    let mut protected_lines = Vec::new();
    let mut channels = Vec::new();

    push_channel(
        &mut protected_lines,
        &mut channels,
        "【当前屏幕】",
        "current_screen",
        &input.current_screen,
    );

    if let Some(task_context) = input.task_context {
        push_channel(
            &mut protected_lines,
            &mut channels,
            "【当前任务】",
            "current_task",
            &task_context.to_prompt_block(MAX_COMPILED_TASK_SECTION_CHARS),
        );
    }

    push_channel(
        &mut protected_lines,
        &mut channels,
        "【长期记忆】",
        "long_term_memory",
        &input.long_term_memory,
    );
    push_channel(
        &mut protected_lines,
        &mut channels,
        "【记忆召回】",
        "recall_memory",
        &input.recall_memory,
    );

    CompiledContextPacket {
        final_context: clip_chars(&protected_lines.join("\n"), max_chars),
        channels,
    }
}

fn push_channel(
    protected_lines: &mut Vec<String>,
    channels: &mut Vec<(String, String)>,
    label: &str,
    channel_name: &str,
    content: &str,
) {
    let trimmed = content.trim();
    if trimmed.is_empty() {
        return;
    }
    protected_lines.push(label.to_string());
    protected_lines.push(trimmed.to_string());
    channels.push((channel_name.to_string(), trimmed.to_string()));
}

fn clip_chars(value: &str, max_chars: usize) -> String {
    let clipped: String = value.chars().take(max_chars).collect();
    if value.chars().count() > max_chars {
        format!("{clipped}...")
    } else {
        clipped
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task_context() -> TaskContextPromptPacket {
        TaskContextPromptPacket {
            task_id: "task-1".to_string(),
            brief: "Old stable memory says make a Bilibili script.".to_string(),
            amendments: "Latest user amendment: only make Xiaohongshu images.".to_string(),
            decisions: "No decisions yet.".to_string(),
            materials: "source://article-a".to_string(),
            open_questions: "Need confirm visual style.".to_string(),
        }
    }

    #[test]
    fn current_task_is_inserted_before_long_term_memory_and_recall() {
        let packet = compile_observer_context(
            ContextCompilerInput {
                current_screen: "window facts".to_string(),
                task_context: Some(task_context()),
                long_term_memory: "stable preference".to_string(),
                recall_memory: "historical episode".to_string(),
            },
            4000,
        );

        assert!(packet.final_context.contains("【当前任务】"));
        assert!(
            packet.final_context.find("【当前任务】") < packet.final_context.find("【长期记忆】")
        );
        assert!(
            packet.final_context.find("latest_amendments:")
                < packet.final_context.find("【长期记忆】")
        );
        assert!(packet
            .channels
            .iter()
            .any(|(name, _)| name == "current_task"));
    }

    #[test]
    fn empty_channels_are_not_rendered() {
        let packet = compile_observer_context(
            ContextCompilerInput {
                current_screen: "screen".to_string(),
                task_context: None,
                long_term_memory: String::new(),
                recall_memory: String::new(),
            },
            4000,
        );

        assert!(packet.final_context.contains("【当前屏幕】"));
        assert!(!packet.final_context.contains("【当前任务】"));
        assert!(!packet.final_context.contains("【长期记忆】"));
        assert_eq!(packet.channels.len(), 1);
    }
}
