"""Email input source adapter — reads local maildir and converts to Evidence.

First version: reads local maildir format only (no IMAP connection).
Each message file under the maildir's ``new/`` directory is parsed and
converted into an Evidence via ``evidence_ext.from_email``.
"""
from __future__ import annotations

import email
import os
from email.utils import parsedate_to_datetime
from pathlib import Path
from typing import Any

from latent_world_core.evidence_ext import from_email


class EmailAdapter:
    """Polls a local maildir for new email messages and returns Evidence objects.

    Parameters
    ----------
    imap_config :
        Placeholder for future IMAP connection config.  Ignored in this
        version which only reads local maildir files.
    maildir_path :
        Path to the maildir root directory (containing ``new/`` and ``cur/``
        subdirectories).  Defaults to ``~/Maildir`` if not provided.
    """

    def __init__(
        self,
        imap_config: dict[str, Any] | None = None,
        maildir_path: str | Path | None = None,
    ) -> None:
        self._imap_config = imap_config  # reserved for future use
        if maildir_path is not None:
            self._maildir = Path(maildir_path)
        else:
            self._maildir = Path(os.environ.get("MAILDIR", Path.home() / "Maildir"))

    def poll(self) -> list:
        """Scan the maildir ``new/`` directory and return Evidence for each message.

        Only unread messages in ``new/`` are processed.  Malformed messages
        that cannot be parsed are silently skipped.
        """
        new_dir = self._maildir / "new"
        if not new_dir.is_dir():
            return []

        evidences: list = []
        for msg_path in sorted(new_dir.iterdir()):
            if not msg_path.is_file():
                continue
            email_dict = self._parse_message(msg_path)
            if email_dict is not None:
                evidences.append(from_email(email_dict))
        return evidences

    @staticmethod
    def _parse_message(path: Path) -> dict[str, Any] | None:
        """Parse a single email file into the dict expected by ``from_email``."""
        try:
            raw = path.read_bytes()
        except OSError:
            return None

        # Reject files that contain null bytes — not valid email text.
        if b"\x00" in raw:
            return None

        msg = email.message_from_bytes(raw)

        from_addr = msg.get("From", "")
        subject = msg.get("Subject", "")
        timestamp_str = msg.get("Date", "")

        # Heuristic: if no From header was parsed, the file is likely not a
        # valid email message (e.g. random binary data that the parser treated
        # as a body-only message).
        if not from_addr and not subject:
            return None

        # Best-effort ISO-8601 conversion
        captured_at = timestamp_str
        if timestamp_str:
            try:
                captured_at = parsedate_to_datetime(timestamp_str).isoformat()
            except (ValueError, TypeError):
                pass

        # Extract body text
        body = ""
        if msg.is_multipart():
            for part in msg.walk():
                content_type = part.get_content_type()
                if content_type == "text/plain":
                    payload = part.get_payload(decode=True)
                    if payload is not None:
                        body = payload.decode("utf-8", errors="replace")
                        break
        else:
            payload = msg.get_payload(decode=True)
            if payload is not None:
                body = payload.decode("utf-8", errors="replace")

        return {
            "from": from_addr,
            "subject": subject,
            "body": body,
            "source": "email",
            "timestamp": captured_at,
        }
