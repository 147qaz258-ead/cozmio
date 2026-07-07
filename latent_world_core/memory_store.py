"""Memory Store — read-only consumer of ~/.cozmio/memory/ markdown files.

Writes are the Curator agent's responsibility. This module only reads and
structures what already exists on disk.
"""

from __future__ import annotations

import os
from dataclasses import dataclass
from pathlib import Path


@dataclass(frozen=True)
class MemoryEntry:
    """A single item read from the memory directory."""

    id: str
    kind: str  # principle / project / thread / question / fact
    text: str
    source_path: str


class MemoryStore:
    """Read-only view over the Cozmio memory directory.

    Directory layout expected under *store_path*::

        memory/
          preferences/   → principles
          open_questions/ → questions
          facts/          → projects, threads
    """

    _KIND_MAP: dict[str, str] = {
        "preferences": "principle",
        "open_questions": "question",
        "facts": "fact",
    }

    def __init__(self, store_path: str) -> None:
        self._root = Path(store_path)

    # ------------------------------------------------------------------
    # Public API
    # ------------------------------------------------------------------

    def query(self, kind: str | None = None, limit: int = 20) -> list[MemoryEntry]:
        """Return memory entries, optionally filtered by *kind*."""
        entries = self._load_all()
        if kind is not None:
            entries = [e for e in entries if e.kind == kind]
        return entries[:limit]

    def get_principles(self) -> list[str]:
        """Read user principles from memory/preferences/."""
        return [e.text for e in self.query(kind="principle")]

    def get_active_projects(self) -> list[str]:
        """Read active projects from memory/facts/ (files whose name starts with 'project')."""
        return [e.text for e in self._load_subdir("facts", "project", kind="project")]

    def get_recent_threads(self) -> list[str]:
        """Read recent discussion threads from memory/facts/ (files whose name starts with 'thread')."""
        return [e.text for e in self._load_subdir("facts", "thread", kind="thread")]

    # ------------------------------------------------------------------
    # Internals
    # ------------------------------------------------------------------

    def _load_all(self) -> list[MemoryEntry]:
        """Walk every known subdirectory and collect entries."""
        entries: list[MemoryEntry] = []
        for subdir, kind in self._KIND_MAP.items():
            entries.extend(self._load_subdir(subdir, prefix=None, kind=kind))
        return entries

    def _load_subdir(
        self,
        subdir: str,
        prefix: str | None = None,
        kind: str | None = None,
    ) -> list[MemoryEntry]:
        """Read markdown files from a subdirectory.

        Parameters
        ----------
        subdir:
            Directory name under the root (e.g. ``"preferences"``).
        prefix:
            If given, only include files whose stem starts with this prefix.
            The prefix is stripped from the resulting entry id.
        kind:
            Override the kind label for returned entries.  When *None* the
            kind is derived from the subdirectory via ``_KIND_MAP``.
        """
        dir_path = self._root / subdir
        if not dir_path.is_dir():
            return []

        effective_kind = kind or self._KIND_MAP.get(subdir, "fact")
        entries: list[MemoryEntry] = []

        for md_file in sorted(dir_path.glob("*.md")):
            stem = md_file.stem
            if prefix is not None:
                if not stem.startswith(prefix + "_"):
                    continue
                entry_id = stem[len(prefix) + 1 :]
            else:
                entry_id = stem

            text = md_file.read_text(encoding="utf-8").strip()
            if not text:
                continue

            entries.append(
                MemoryEntry(
                    id=entry_id,
                    kind=effective_kind,
                    text=text,
                    source_path=str(md_file),
                )
            )

        return entries
