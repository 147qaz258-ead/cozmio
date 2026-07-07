"""Tests for MemoryStore — uses a temporary directory, never the real ~/.cozmio/memory/."""

import os
from pathlib import Path

from latent_world_core.memory_store import MemoryEntry, MemoryStore


def _build_memory_tree(base: Path) -> Path:
    """Create a minimal memory directory tree under *base* and return its root."""
    mem = base / "memory"
    (mem / "preferences").mkdir(parents=True)
    (mem / "open_questions").mkdir(parents=True)
    (mem / "facts").mkdir(parents=True)

    # Principles
    (mem / "preferences" / "prefer_simple.md").write_text(
        "Prefer simple solutions over clever ones.", encoding="utf-8"
    )
    (mem / "preferences" / "no_unwrap.md").write_text(
        "Never use unwrap() in production Rust code.", encoding="utf-8"
    )

    # Open questions
    (mem / "open_questions" / "q_vector_db.md").write_text(
        "Should we adopt a vector DB for long-term recall?", encoding="utf-8"
    )

    # Facts — projects
    (mem / "facts" / "project_cozmio_core.md").write_text(
        "Cozmio core: perception, memory, and coordination runtime.", encoding="utf-8"
    )
    (mem / "facts" / "project_latent_world.md").write_text(
        "Latent World: evidence-driven anchor lifecycle.", encoding="utf-8"
    )

    # Facts — threads
    (mem / "facts" / "thread_memory_arch.md").write_text(
        "Thread on memory architecture: file-based vs DB-based.", encoding="utf-8"
    )

    return mem


def test_get_principles_reads_preferences_dir(tmp_path: Path):
    """get_principles() returns text from memory/preferences/*.md."""
    mem = _build_memory_tree(tmp_path)
    store = MemoryStore(str(mem))

    principles = store.get_principles()

    assert len(principles) == 2
    assert "Prefer simple solutions over clever ones." in principles
    assert "Never use unwrap() in production Rust code." in principles


def test_get_active_projects_reads_facts_project_files(tmp_path: Path):
    """get_active_projects() returns text from memory/facts/project_*.md."""
    mem = _build_memory_tree(tmp_path)
    store = MemoryStore(str(mem))

    projects = store.get_active_projects()

    assert len(projects) == 2
    assert "Cozmio core: perception, memory, and coordination runtime." in projects
    assert "Latent World: evidence-driven anchor lifecycle." in projects


def test_query_with_kind_filter(tmp_path: Path):
    """query(kind='question') returns only question entries."""
    mem = _build_memory_tree(tmp_path)
    store = MemoryStore(str(mem))

    questions = store.query(kind="question")

    assert len(questions) == 1
    assert questions[0].kind == "question"
    assert "vector DB" in questions[0].text


def test_query_limit(tmp_path: Path):
    """query(limit=N) returns at most N entries."""
    mem = _build_memory_tree(tmp_path)
    store = MemoryStore(str(mem))

    limited = store.query(limit=2)

    assert len(limited) == 2


def test_get_recent_threads(tmp_path: Path):
    """get_recent_threads() returns text from memory/facts/thread_*.md."""
    mem = _build_memory_tree(tmp_path)
    store = MemoryStore(str(mem))

    threads = store.get_recent_threads()

    assert len(threads) == 1
    assert "memory architecture" in threads[0]


def test_memory_entry_dataclass():
    """MemoryEntry is a frozen dataclass with the expected fields."""
    entry = MemoryEntry(
        id="prefer_simple",
        kind="principle",
        text="Prefer simple solutions.",
        source_path="/tmp/memory/preferences/prefer_simple.md",
    )
    assert entry.id == "prefer_simple"
    assert entry.kind == "principle"
    assert entry.text == "Prefer simple solutions."
    assert entry.source_path.endswith("prefer_simple.md")


def test_missing_directory_returns_empty(tmp_path: Path):
    """If the memory directory doesn't exist, all queries return empty lists."""
    store = MemoryStore(str(tmp_path / "nonexistent"))

    assert store.get_principles() == []
    assert store.get_active_projects() == []
    assert store.get_recent_threads() == []
    assert store.query() == []
