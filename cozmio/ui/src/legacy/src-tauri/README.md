Legacy src-tauri frontend/task references moved during the desktop React migration.

This directory preserves the old `src-tauri/src/components` and `src-tauri/src/tasks`
trees so their UI behavior, IPC names, and task rendering assumptions can still be
compared while the real desktop frontend lives under `cozmio/ui/src`.

Do not import from this directory in new React code. Port the useful behavior into
`src/components`, `src/hooks`, `src/stores`, or `src/lib` with Tauri IPC adapters.
