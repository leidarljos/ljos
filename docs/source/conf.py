"""Sphinx configuration for the ljos project site (Shibuya theme)."""

from __future__ import annotations

import html
import importlib.util
import json
import re
from pathlib import Path

_DOCS = Path(__file__).resolve().parent
_ROOT = _DOCS.parent.parent

project = "ljos"
copyright = "2026, Rohit Goswami"
author = "Rohit Goswami"
# The version is the workspace's, so the site never lags a release.
import re as _re
from pathlib import Path as _Path
_CARGO = _Path(__file__).resolve().parents[2] / "Cargo.toml"
_m = _re.search(r'^version\s*=\s*"([^"]+)"', _CARGO.read_text(), _re.M)
release = _m.group(1) if _m else "0.0.0"
version = release

extensions = [
    "sphinx.ext.mathjax",
    "sphinx_copybutton",
]
if importlib.util.find_spec("sphinx_sitemap"):
    extensions.append("sphinx_sitemap")
    sitemap_url_scheme = "{link}"

templates_path = ["_templates"]
exclude_patterns: list[str] = []

html_theme = "shibuya"
html_static_path = ["_static"]
html_extra_path = ["robots.txt", "llms.txt"]
html_favicon = "_static/favicon.svg"
html_logo = "_static/mark.svg"
html_title = "ljos"
html_baseurl = "https://leidarljos.github.io/ljos/"
html_copy_source = True
html_css_files = ["custom.css"]

# Preview card. .github/render-og-png.sh paints docs/source/_static/og.svg.
_OG_IMAGE = "https://leidarljos.github.io/ljos/_static/og.png"
_PAGE_DESCRIPTION = {
    "search": "Search the ljos documentation.",
    "genindex": "Index of the ljos documentation.",
}

html_context = {
    "source_type": "github",
    "source_user": "leidarljos",
    "source_repo": "ljos",
    "source_version": "main",
    "source_docs_path": "/docs/source/",
}

html_theme_options = {
    "accent_color": "gold",
    "color_mode": "auto",
    "dark_code": True,
    "open_in_chatgpt": False,
    "open_in_claude": False,
    "github_url": "https://github.com/leidarljos/ljos",
    "og_image_url": _OG_IMAGE,
    "nav_links": [
        {"title": "Get started", "url": "getting-started"},
        {"title": "How-to", "url": "howto"},
        {"title": "Reference", "url": "reference"},
        {"title": "Explanation", "url": "explanation"},
        {"title": "Search", "url": "search"},
    ],
}

# Offline builds must not reach for an inventory.
intersphinx_mapping: dict = {}

copybutton_prompt_text = r"\$ "
copybutton_prompt_is_regexp = True


# Org page titles. Each page but the index exports its #+title as its own
# first heading (docs/scripts/export_org_to_rst.sh). The index keeps the hero
# at its top, so it gets the clipped h1, with its sections shifted down a level.
_PAGE_TITLE = {
    "index": "ljos",
}
_OPEN_HEADING = re.compile(r"<h([1-6])((?:\s[^>]*)?)>", re.IGNORECASE)
_CLOSE_HEADING = re.compile(r"</h([1-6])>", re.IGNORECASE)


def _one_heading(body: str, title: str) -> str:
    """One h1 for the page, with the old sections shifted down a level."""
    if len(_OPEN_HEADING.findall(body)) <= 1:
        return body

    def open_tag(match: re.Match[str]) -> str:
        level = int(match.group(1))
        attrs = match.group(2) or ""
        marker = f"ll-h{level}"
        if re.search(r"\bclass=", attrs):
            attrs = re.sub(r'\bclass="', f'class="{marker} ', attrs, count=1)
        else:
            attrs += f' class="{marker}"'
        return f"<h{level + 1}{attrs}>"

    shifted = _OPEN_HEADING.sub(open_tag, body)
    shifted = _CLOSE_HEADING.sub(lambda match: f"</h{int(match.group(1)) + 1}>", shifted)
    return f'<h1 class="ll-page-title">{html.escape(title)}</h1>\n' + shifted


def _social(app, pagename, templatename, context, doctree):
    """Description and preview image on generated pages, and the index title."""
    meta = context.get("meta")
    meta = dict(meta) if isinstance(meta, dict) else {}
    if pagename == "index":
        context["title"] = "ljos"
    if not str(meta.get("description") or "").strip():
        meta["description"] = _PAGE_DESCRIPTION.get(
            pagename,
            "Documentation for ljos, a seat over memory, a tracker, and a command guard.",
        )
    if not str(meta.get("cover") or "").strip():
        meta["cover"] = _OG_IMAGE
    context["meta"] = meta
    body = context.get("body")
    title = _PAGE_TITLE.get(pagename)
    if isinstance(body, str) and title:
        context["body"] = _one_heading(body, title)


# Old section ids from howto.html and reference.html at 0eb8cdc9. An empty
# value stays on this page. Any other value is the page the section moved to.
_LEGACY_ANCHORS = json.loads(
    (_DOCS / "_static" / "legacy-anchors.json").read_text(encoding="utf-8")
)


def _legacy_script(pagename: str) -> str:
    """Send an old fragment to the page that now holds that section."""
    page = _LEGACY_ANCHORS.get(pagename)
    if not page:
        return ""
    moved = {key: value for key, value in page.items() if value}
    if not moved:
        return ""
    payload = json.dumps(moved, ensure_ascii=True, separators=(",", ":"))
    return (
        "<script>(function(){var m="
        + payload
        + ";function go(){var h=location.hash.replace(/^#/,\"\");"
        + "try{h=decodeURIComponent(h)}catch(e){return}"
        + "var n=m[h];if(!n)return;if(document.getElementById(h))return;"
        + "location.replace(n)}"
        + "if(document.readyState===\"loading\")"
        + "document.addEventListener(\"DOMContentLoaded\",go);else go()})();"
        + "</script>"
    )


def _legacy(app, pagename, templatename, context, doctree):
    script = _legacy_script(pagename)
    if not script:
        return
    body = context.get("body")
    if isinstance(body, str):
        context["body"] = body + "\n" + script


def setup(app):
    app.connect("html-page-context", _social)
    app.connect("html-page-context", _legacy)
