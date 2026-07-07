"""Web input source adapter — converts clipboard content and bookmarks to Evidence.

First version: manual input only (clipboard), no automatic browser monitoring.
Each input is converted into an Evidence via ``evidence_ext.from_web_page``.

Spec reference: §13 Slice 4 — "web page content change → Evidence Store"
"""
from __future__ import annotations

from datetime import datetime, timezone
from typing import Any

from latent_world_core.evidence_ext import from_web_page


class WebAdapter:
    """Converts web-sourced data (clipboard, bookmarks) into Evidence objects.

    This adapter does **not** automatically monitor a browser.  Callers
    explicitly invoke ``from_clipboard`` or ``from_bookmark`` with the data
    they have collected.
    """

    def from_clipboard(self, text: str, url: str) -> Any:
        """Convert clipboard content from a web page into an Evidence.

        Parameters
        ----------
        text :
            The text content pasted from the clipboard.
        url :
            The URL of the web page the content was copied from.

        Returns
        -------
        Evidence
            An Evidence with kind="web_page" and privacy_level="can_embed".
        """
        page: dict[str, Any] = {
            "url": url,
            "title": "",
            "content": text,
            "timestamp": datetime.now(timezone.utc).isoformat(),
        }
        return from_web_page(page)

    def from_bookmark(self, bookmark: dict[str, Any]) -> Any:
        """Convert a browser bookmark into an Evidence.

        Parameters
        ----------
        bookmark :
            A dict with at least a ``url`` key.  Optional keys:
            ``title``, ``description``, ``timestamp``.

        Returns
        -------
        Evidence
            An Evidence with kind="web_page" and privacy_level="can_embed".
        """
        page: dict[str, Any] = {
            "url": str(bookmark.get("url", "")),
            "title": str(bookmark.get("title", "")),
            "content": str(bookmark.get("description", "")),
            "timestamp": str(
                bookmark.get("timestamp", "")
                or datetime.now(timezone.utc).isoformat()
            ),
        }
        return from_web_page(page)
