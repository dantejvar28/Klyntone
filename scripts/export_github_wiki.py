#!/usr/bin/env python3
"""Export docs/wiki/{en,fr,es,zh}/*.md into a flat GitHub Wiki directory."""

from __future__ import annotations

import argparse
import re
from pathlib import Path

LANGS = ("en", "fr", "es", "zh")
DEFAULT_REPO_BLOB_BASE = "https://github.com/dantejvar28/Klyntone/blob/main"
DEFAULT_REPO_RAW_BASE = "https://raw.githubusercontent.com/dantejvar28/Klyntone/main"

LINK_RE = re.compile(r'(!?\[[^\]]*\]\()([^)\s]+)(\))')


def wiki_slug(lang: str, stem: str) -> str:
    return stem if lang == "en" else f"{stem}-{lang}"


def rewrite_target(
    target: str,
    src_file: Path,
    wiki_root: Path,
    repo_root: Path,
    current_lang: str,
    repo_blob_base: str,
) -> str:
    if target.startswith(("http://", "https://", "mailto:", "#")):
        return target

    path_part, sep, anchor = target.partition("#")
    anchor_suffix = f"#{anchor}" if sep else ""

    resolved = (src_file.parent / path_part).resolve()

    # Link to another page inside docs/wiki/<lang>/<stem>.md
    try:
        rel_wiki = resolved.relative_to(wiki_root.resolve())
        if len(rel_wiki.parts) == 2 and rel_wiki.parts[0] in LANGS and resolved.suffix == ".md":
            target_lang = rel_wiki.parts[0]
            target_slug = wiki_slug(target_lang, resolved.stem)
            return f"{target_slug}{anchor_suffix}"
    except ValueError:
        pass

    # Link to a file in the main repository (e.g. README.md, docs/i18n/README.es.md)
    try:
        rel_repo = resolved.relative_to(repo_root.resolve())
        return f"{repo_blob_base}/{rel_repo.as_posix()}{anchor_suffix}"
    except ValueError:
        return target


def transform_markdown(
    text: str,
    src_file: Path,
    wiki_root: Path,
    repo_root: Path,
    current_lang: str,
    repo_blob_base: str,
    repo_raw_base: str,
) -> str:
    def repl(match: re.Match[str]) -> str:
        prefix, target, suffix = match.groups()
        is_image = prefix.startswith("!")
        base = repo_raw_base if is_image else repo_blob_base
        new_target = rewrite_target(
            target, src_file, wiki_root, repo_root, current_lang, base
        )
        return f"{prefix}{new_target}{suffix}"

    return LINK_RE.sub(repl, text)


def page_title(text: str, fallback: str) -> str:
    for line in text.splitlines():
        if line.startswith("# "):
            return line[2:].strip()
    return fallback


def build_sidebar(pages_by_lang: dict[str, list[tuple[str, str]]], repo_blob_base: str) -> str:
    lines = [
        "### 🌐 Languages",
        "",
        "[English](Home) · [Français](Home-fr) · [Español](Home-es) · [中文 (简体)](Home-zh)",
        "",
        "---",
        "",
    ]

    headings = {
        "en": "📖 User Guide (EN)",
        "fr": "📖 Guide utilisateur (FR)",
        "es": "📖 Guía de uso (ES)",
        "zh": "📖 使用指南 (ZH)",
    }

    for lang in LANGS:
        lines.append(f"**{headings[lang]}**")
        lines.append("")
        for slug, title in pages_by_lang[lang]:
            lines.append(f"- [{title}]({slug})")
        lines.append("")

    lines.extend(
        [
            "---",
            "",
            f"- [README]({repo_blob_base}/README.md)",
            f"- [Technical Docs (EN)]({repo_blob_base}/docs/TECHNICAL.md)",
        ]
    )
    return "\n".join(lines) + "\n"


def export_wiki(
    repo_root: Path,
    out_dir: Path,
    repo_blob_base: str,
    repo_raw_base: str,
) -> int:
    wiki_root = repo_root / "docs" / "wiki"
    out_dir.mkdir(parents=True, exist_ok=True)

    # Remove previously generated .md pages so deleted/renamed pages stay clean.
    for existing in out_dir.glob("*.md"):
        existing.unlink()

    pages_by_lang: dict[str, list[tuple[str, str]]] = {lang: [] for lang in LANGS}
    count = 0

    for lang in LANGS:
        lang_dir = wiki_root / lang
        for src_file in sorted(lang_dir.glob("*.md")):
            raw = src_file.read_text(encoding="utf-8")
            slug = wiki_slug(lang, src_file.stem)
            title = page_title(raw, src_file.stem)
            pages_by_lang[lang].append((slug, title))

            transformed = transform_markdown(
                raw, src_file, wiki_root, repo_root, lang, repo_blob_base, repo_raw_base
            )
            (out_dir / f"{slug}.md").write_text(transformed, encoding="utf-8")
            count += 1

    sidebar = build_sidebar(pages_by_lang, repo_blob_base)
    (out_dir / "_Sidebar.md").write_text(sidebar, encoding="utf-8")
    return count


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--repo-root",
        type=Path,
        default=Path(__file__).resolve().parent.parent,
    )
    parser.add_argument("--out-dir", type=Path, required=True)
    parser.add_argument("--repo-blob-base", default=DEFAULT_REPO_BLOB_BASE)
    parser.add_argument("--repo-raw-base", default=DEFAULT_REPO_RAW_BASE)
    args = parser.parse_args()

    count = export_wiki(
        args.repo_root, args.out_dir, args.repo_blob_base, args.repo_raw_base
    )
    print(f"Exported {count} wiki pages + _Sidebar.md to {args.out_dir}")


if __name__ == "__main__":
    main()
