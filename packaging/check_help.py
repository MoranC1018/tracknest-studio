"""Validate the offline wiki, its links and the linked task and test guides."""
from pathlib import Path
import posixpath
import re
from urllib.parse import unquote, urlsplit


def validate_target(site: dict[str, set[str]], source: str, target: str) -> None:
    url = urlsplit(target)
    if url.scheme == "https" and url.netloc:
        return
    path = unquote(url.path)
    if url.scheme or url.netloc or path.startswith("/") or "\\" in path or ":" in path:
        raise ValueError(f"{source}: unsupported help target {target}")
    key = posixpath.normpath(posixpath.join(posixpath.dirname(source), path)) if path else source
    if key not in site or (url.fragment and unquote(url.fragment) not in site[key]):
        raise ValueError(f"{source}: broken help link {target}")


def validate(root: Path) -> None:
    pages = ["README.md", "AGENTS.md", "docs/Features.md", "docs/Guide.md",
             "docs/Workflows.md", "docs/Development.md", "docs/Production-Readiness.md",
             "docs/Validation.md"]
    site = {}
    links = []
    for page in pages:
        data = (root / page).read_text(encoding="utf-8")
        headings = re.findall(r"^#{1,6} (.+)$", data, re.MULTILINE)
        site[page] = {re.sub(r"[^a-z0-9 -]", "", h.lower()).replace(" ", "-") for h in headings}
        for target in re.findall(r"\]\(([^)]+)\)", data):
            links.append((page, target))
            path = urlsplit(target).path
            if not urlsplit(target).scheme and path:
                link = posixpath.normpath(posixpath.join(posixpath.dirname(page), path))
                if not link.startswith(("../", "/")) and "\\" not in path and ":" not in path:
                    file = (root / link).resolve()
                    if file.is_relative_to(root.resolve()) and file.is_file():
                        site.setdefault(link, set())
        if page == "docs/Features.md":
            rows = [row for row in data.splitlines() if row.startswith("| [")]
            if not rows:
                raise ValueError("Empty feature wiki")
            for row in rows:
                if not re.fullmatch(r"\| \[[^]]+\]\(Guide\.md#[a-z0-9-]+\) \| [^|]+ \| [^|]+ \|", row):
                    raise ValueError(f"Expected a control, guide topic, shortcut and task in {row}")
    for source, target in links:
        validate_target(site, source, target)


if __name__ == "__main__":
    validate(Path(__file__).resolve().parents[1])
    print("Feature wiki links, topics and tasks checked.")
