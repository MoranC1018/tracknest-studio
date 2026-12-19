"""Build the public Tracknest documentation from its pinned source checkpoint."""
import argparse
import json
import os
import re
import subprocess
import sys
import tempfile
import tomllib
from html.parser import HTMLParser
from pathlib import Path
from urllib.parse import unquote, urljoin, urlsplit

HERE = Path(__file__).resolve().parent
REPO = "MoranC1018/tracknest-studio"
SITE_URL = "https://moranc1018.github.io/tracknest-studio/"
MARKDOWN = ("Features.md", "Guide.md", "Workflows.md")
SOURCE_LIMIT = 1024 * 1024


def stage_docs(sha, out, read):
    if not re.fullmatch(r"[a-f0-9]{40}", sha):
        raise ValueError("The documentation source must be a full lowercase Git commit SHA.")
    raw = {name: read(f"docs/{name}").decode("utf-8") for name in MARKDOWN}
    version = tomllib.loads(read("app/Cargo.toml").decode("utf-8"))["package"]["version"]
    if not re.fullmatch(r"\d+\.\d+\.\d+(?:-[a-zA-Z0-9.-]+)?", version):
        raise ValueError("Unexpected app version.")
    storage = read("app/src/storage.rs").decode("utf-8")
    headers = dict(re.findall(r'const (\w+): &\[u8; 8\] = b"TRACKN(\d\d)";', storage))
    latest = re.search(r"pub const LATEST: u8 = number\((\w+)\);", storage)
    if "MAGIC" not in headers or latest is None or latest[1] not in headers:
        raise ValueError("The source reader changed; verify its project compatibility before publishing.")
    reader_range = f"{int(headers['MAGIC'])}–{int(headers[latest[1]])}"
    declared = re.search(r"This build reads \.nest formats (\d+) through (\d+)\.", raw["Guide.md"])
    guide_range = "–".join(declared.groups()) if declared else ""

    source_url = f"https://github.com/{REPO}"
    for name, md in raw.items():
        # This one companion file is on GitHub, not part of the wiki website.
        md = re.sub(r"\]\(Production-Readiness\.md(?=[#)])",
                    f"]({source_url}/blob/{sha}/docs/Production-Readiness.md", md)
        (out / name).write_bytes(md.encode("utf-8"))
    assets = out / "assets"
    assets.mkdir()
    (assets / "tracknest.svg").write_bytes(read("app/assets/Tracknest-Takeoff-C.svg"))
    (assets / "tracknest.css").write_bytes((HERE / "tracknest.css").read_bytes())
    (out / "index.md").write_text(f"""# Tracknest Studio documentation

**Windows development source · {version}**

Make a first track, look up a control, or see what still needs testing. This site documents a Windows development checkpoint, not a released installer.

## Where to start

- [Make your first song](Guide.md#get-your-first-line-into-the-song): record a line or draw a pattern, then arrange and export.
- [Find a feature or shortcut](Features.md): look up controls by their labels in the app.
- [Check what works today](Workflows.md): compare available tools, known gaps and hands-on exercises.

## About this documentation

The same feature index is available offline in **Help → Feature guide** or with **F1**.

[Read the exact documented source ({sha[:7]})]({source_url}/tree/{sha}). The feature wiki, guide and workflows are built from the Markdown at that revision.
""", encoding="utf-8")
    return {"version": version, "reader_range": reader_range,
            "guide_range": guide_range if guide_range != reader_range else ""}


def mirror_source(sha, mirror, offline):
    """Fetch one public commit, or verify its presence in an existing local mirror."""
    if not re.fullmatch(r"[a-f0-9]{40}", sha):
        raise ValueError("The documentation source must be a full lowercase Git commit SHA.")
    git = ["git", "-C", str(mirror)]
    if not offline:
        subprocess.run(git + ["init", "-q"], check=True, timeout=15)
        subprocess.run(git + ["fetch", "--quiet", "--depth=1", "--no-tags",
                              f"https://github.com/{REPO}.git", sha], check=True, timeout=90)
        if subprocess.check_output(git + ["rev-parse", "FETCH_HEAD"], text=True).strip() != sha:
            raise ValueError("The fetched documentation commit does not match the pin.")
    subprocess.run(git + ["cat-file", "-e", f"{sha}^{{commit}}"], check=True, timeout=15)
    def read(path):
        size = int(subprocess.check_output(git + ["cat-file", "-s", f"{sha}:{path}"], timeout=15))
        if size > SOURCE_LIMIT:
            raise ValueError(f"{path} exceeds the documentation source size limit.")
        return subprocess.check_output(git + ["show", f"{sha}:{path}"], timeout=15)
    return read


class Page(HTMLParser):
    def __init__(self):
        super().__init__()
        self.ids, self.links = set(), []
        self.remote_assets = []

    def handle_starttag(self, tag, raw_attrs):
        attrs = dict(raw_attrs)
        if attrs.get("id"):
            self.ids.add(attrs["id"])
        target = attrs.get("href") if tag in ("a", "link") else attrs.get("src")
        if target:
            self.links.append(target)
            if tag != "a" and (urlsplit(target).netloc or urlsplit(target).scheme not in ("", "data")):
                if not target.startswith(SITE_URL):
                    self.remote_assets.append(target)


def check_render(site):
    """Check links in published HTML, not just Markdown references."""
    pages = {}
    for path in site.rglob("*.html"):
        page = Page()
        page.feed(path.read_text(encoding="utf-8"))
        pages[path.relative_to(site).as_posix()] = page
    assert {"index.html", "Features/index.html", "Guide/index.html", "Workflows/index.html"} <= pages.keys()
    base = urlsplit(SITE_URL)
    errors, local_links = [], 0
    for name, page in pages.items():
        errors.extend(f"{name}: off-site asset {a}" for a in page.remote_assets)
        logical = name.removesuffix("index.html")
        for target in page.links:
            url = urlsplit(urljoin(SITE_URL + logical, target))
            if url.scheme != base.scheme or url.netloc != base.netloc or not url.path.startswith(base.path):
                continue
            path = unquote(url.path.removeprefix(base.path))
            if path.endswith("/") or not path:
                path += "index.html"
            if not (site / path).is_file():
                errors.append(f"{name}: missing {target}")
            elif url.fragment and path in pages and unquote(url.fragment) not in pages[path].ids:
                errors.append(f"{name}: missing anchor {target}")
            local_links += 1
    index = json.loads((site / "search" / "search_index.json").read_text(encoding="utf-8"))
    locations = {entry["location"].split("#")[0] for entry in index["docs"]}
    if not {"", "Features/", "Guide/", "Workflows/"} <= locations:
        errors.append("Search index is missing documentation pages.")
    if errors:
        raise ValueError("\n".join(errors))
    print(f"Checked {len(pages)} rendered pages, {local_links} internal links and {len(index['docs'])} search entries.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--public-mirror", type=Path, help="Local Git mirror already holding the pinned public commit.")
    args = parser.parse_args()
    sha = (HERE / "source.txt").read_text(encoding="ascii").strip()
    with tempfile.TemporaryDirectory(prefix="tracknest-docs-") as temp:
        stage = Path(temp) / "content"
        stage.mkdir()
        mirror = args.public_mirror
        if mirror is None:
            mirror = Path(temp) / "source"
            mirror.mkdir()
        vals = stage_docs(sha, stage, mirror_source(sha, mirror, args.public_mirror is not None))
        env = os.environ | {
            "TRACKNEST_DOCS_DIR": str(stage),
            "TRACKNEST_DOCS_SHA": sha,
            "TRACKNEST_DOCS_VERSION": vals["version"],
            "TRACKNEST_DOCS_GUIDE_RANGE": vals["guide_range"],
            "TRACKNEST_DOCS_READER_RANGE": vals["reader_range"],
        }
        subprocess.run([sys.executable, "-m", "mkdocs", "build", "--strict",
                        "--config-file", str(HERE / "mkdocs.yml")], env=env, check=True)
    check_render(HERE / "_build")


if __name__ == "__main__":
    main()
