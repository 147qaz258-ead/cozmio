# Cozmio OCR Runtime

This directory is the product OCR runtime slot bundled by Tauri.

The application looks here first in packaged builds, and expects:

- `python.exe` or `Scripts/python.exe` on Windows
- `python` or `bin/python` on Unix-like systems
- `paddle_ocr_daemon.py`
- the Python `Lib/site-packages` and native DLLs needed by PaddleOCR
- any model cache required for offline startup

The checked-in README keeps the resource directory present. Large runtime
artifacts are staged locally for release builds and are not committed.
