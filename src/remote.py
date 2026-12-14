"""Read only Codex session metadata or one selected log. Invoked via SSH stdin."""
import io
import json
import os
import re
import shutil
import sys
from pathlib import Path


def records(path):
    if path.suffix == ".zst":
        try:
            from compression import zstd
        except ImportError:
            try:
                import zstandard as zstd
            except ImportError:
                return
        try:
            with io.BufferedReader(zstd.open(str(path), "rb")) as stream:
                yield from lines(stream)
        except zstd.ZstdError as error:
            raise OSError(str(error)) from error
        return
    with path.open("rb") as stream:
        yield from lines(stream)


def lines(stream):
    for line in stream:
        try:
            data = json.loads(line)
            if isinstance(data, dict):
                yield data
        except (ValueError, UnicodeError):
            continue


def clean_title(value):
    if not isinstance(value, str):
        return ""
    title = " ".join(value.split())
    return "" if re.fullmatch(r"rollout-.*\.jsonl(?:\.zst)?", title) else title


def metadata(home):
    names, threads, projects, roots = {}, {}, {}, []
    index = home / "session_index.jsonl"
    if index.is_file() and not index.is_symlink():
        for item in records(index):
            title = clean_title(item.get("thread_name"))
            if title:
                names[item.get("id")] = title
    try:
        import sqlite3
    except ImportError:
        return names, threads, projects, ({}, [])
    databases = [(int(m[1]), p) for p in home.glob("state_*.sqlite")
                 for m in [re.fullmatch(r"state_(\d+)\.sqlite", p.name)] if m and not p.is_symlink()]
    for _, path in sorted(databases, reverse=True):
        try:
            db = sqlite3.connect(path.as_uri() + "?mode=ro", uri=True, timeout=1)
        except sqlite3.Error:
            continue

        def query(sql):
            try:
                return list(db.execute(sql))
            except sqlite3.Error:
                return []

        try:
            threads = {i: (cwd, clean_title(title)) for i, cwd, title in query("SELECT id,cwd,title FROM threads")}
            projects = dict(query("SELECT id,name FROM projects"))
            roots = query("SELECT path,project_id FROM project_roots ORDER BY length(path) DESC")
            assignments = dict(query("SELECT id,project_id FROM threads WHERE project_id IS NOT NULL"))
            if threads or projects:
                return names, threads, projects, (assignments, roots)
        finally:
            db.close()
    return names, threads, projects, ({}, [])


def user_title(kind, payload):
    # Match session.rs: skip injected context per part, including mixed messages.
    if kind == "event_msg" and payload.get("type") == "user_message":
        parts = [payload.get("message")]
    elif kind == "response_item" and payload.get("type") == "message" and payload.get("role") == "user":
        content = payload.get("content")
        parts = [content] if isinstance(content, str) else [
            part.get("text") for part in content or [] if isinstance(part, dict)
            and part.get("type") in ("input_text", "output_text", "text")]
    else:
        return ""
    prefixes = ("<environment_context>", "<permissions instructions>", "# AGENTS.md instructions for ",
                "<turn_aborted>", "<subagent_notification>", "<external_codex_apps_", "<skill>")
    for part in parts:
        text = part.strip() if isinstance(part, str) else ""
        if text and not text.startswith(prefixes) and text not in ("<image>", "</image>"):
            return " ".join(text.split("\n", 1)[0][:90].split())
    return ""


def summarize(path, info):
    names, threads, projects, mapping = info
    assignments, roots = mapping
    match = re.search(r"([a-fA-F0-9-]{36})\.jsonl", path.name)
    ident = match[1] if match else ""
    session, cwd, first = "", "", ""
    if path.suffix != ".zst" or not (names.get(ident) or threads.get(ident, ("", ""))[1]):
        for item in records(path):
            p = item.get("payload")
            if not isinstance(p, dict):
                continue
            if item.get("type") == "session_meta":
                session = p.get("session_id") or ""
                ident = p.get("id") or session or ident
                cwd = p.get("cwd") or ""
                if names.get(ident) or threads.get(ident, ("", ""))[1]:
                    break
            first = user_title(item.get("type"), p)
            if first:
                break
    saved_cwd, title = threads.get(ident, ("", ""))
    cwd = cwd or saved_cwd or ""
    title = names.get(ident) or title or first or "未命名会话"
    project = assignments.get(ident) or assignments.get(session)
    if project not in projects:
        project = next((pid for root, pid in roots if root and
                        (cwd == root or cwd.startswith(root.rstrip("/") + "/"))), None)
    return dict(id=ident, session_id=session or ident, cwd=cwd, title=title,
                project=dict(id=str(project), name=projects[project]) if projects.get(project) else None,
                updated=max(0, int(path.stat().st_mtime)))


def run(directory, selected):
    home = Path(directory or os.getenv("CODEX_HOME") or "~/.codex").expanduser().resolve()
    folders = ("sessions", "archived_sessions")
    if not any((home / name).is_dir() for name in folders):
        sys.exit("找不到 sessions 或 archived_sessions，请检查远程 Codex 目录：" + str(home))

    def valid(path):
        return (path.name != "session_index.jsonl" and path.name.endswith((".jsonl", ".jsonl.zst"))
                and path.is_file() and path.resolve() == path)

    if selected:
        path = home / selected
        if path.relative_to(home).parts[0] not in folders or not valid(path):
            sys.exit("远程日志已移动或不可用，请刷新")
        with path.open("rb") as stream:
            shutil.copyfileobj(stream, sys.stdout.buffer)
        return

    info = metadata(home)
    rows, errors = [], []
    for name in folders:
        folder = home / name
        if not folder.is_dir() or folder.is_symlink():
            continue
        for parent, _, files in os.walk(folder, onerror=errors.append):
            for filename in files:
                path = Path(parent) / filename
                try:
                    if valid(path):
                        rows.append(dict(summarize(path, info), archived=name == "archived_sessions",
                                         file=path.relative_to(home).as_posix()))
                except (OSError, ValueError, TypeError, RuntimeError, AttributeError) as error:
                    errors.append(str(error))
    rows.sort(key=lambda row: -row["updated"])
    print(json.dumps(dict(home=str(home), rows=rows, failed=len(errors))))


if __name__ == "__main__":
    run(*request)

