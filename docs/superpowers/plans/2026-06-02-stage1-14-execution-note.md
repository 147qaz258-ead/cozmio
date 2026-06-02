# Stage 1 Plan 14 Execution Note

Date: 2026-06-02

This note governs the ongoing execution of Stage 1 Plan 14 (Runtime Context Compressor).

1. **Cozmio is NOT a chat agent**; the chat panel is merely a verification surface and entry point. Do not conflate context compression with "optimizing a chatbot".
2. **Plan 14's compressor** serves the ambient intelligence core to restore session context mechanically, completely independent of the chat product itself. Do not add chat-specific behaviors to the compressor logic.
3. **OCR Issues**: Before attributing any issues to the OCR algorithm, you must first execute Plan 14A (OCR Information Retention Evaluation) via `verification/ocr_runtime/run_information_retention_eval.ps1`. OCR algorithms may not be modified without explicit evidence of characters dropped by the backend according to the decision gate criteria.
