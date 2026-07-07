use super::*;
use crate::runtime_context::RecallRuntimeContext;

pub fn build_recall_runtime_context(data_dir: &Path, _session_id: &str) -> RecallRuntimeContext {
    let bundle = cozmio_context::recall_context_bundle(data_dir);
    RecallRuntimeContext {
        roots: bundle.roots,
        entries: bundle.entries,
        sections: bundle.sections,
    }
}

pub fn build_recall_runtime_context_parts(
    data_dir: &Path,
    session_id: &str,
) -> (Vec<ContextRoot>, Vec<ContextEntry>) {
    let ctx = build_recall_runtime_context(data_dir, session_id);
    (ctx.roots, ctx.entries)
}
