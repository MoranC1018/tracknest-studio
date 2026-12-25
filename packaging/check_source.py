"""Inspect the actual Git objects that would become reachable on a source push."""
import hashlib
import io
import re
import subprocess
import sys

# These three assets are the reviewed application mark. Validate the bytes, too.
ART = {
    "app/assets/Tracknest.ico": "be99e5fb97eac28e2eac988c0f241ade887e09c320dc7c21fce053a90f3804f7",
    "app/assets/Tracknest-header.png": "18d63e680bee9dad9534b050249517247b10b0fcf50d0c1904159083aec34f41",
    "app/assets/Tracknest-Takeoff-C.svg": "08ae72eba2e886e9d3387de70f89151b4d2bcf03710e61b01e8870c3d8f5813e",
}
# The old public website pinned one reviewed development commit before the wiki
# moved into the app checkout. Keep only that exact public history blob allowed.
HISTORICAL_SOURCE = {"site/source.txt": b"e2c7fde8ae7511a75ec0ee82141f461b6c9d0230"}
SOURCE = re.compile(
    r"AGENTS\.md|README\.md|CHANGELOG\.md|\.gitignore|\.gitattributes|dev\.ps1|"
    r"\.github/workflows/checkpoint\.yml|\.githooks/pre-push|docs/[\w-]+\.md|"
    r"\.github/workflows/docs\.yml|site/(?:\.gitignore|README\.md|build\.py|test_build\.py|"
    r"mkdocs\.yml|overrides/main\.html|requirements\.txt|tracknest\.css)|"
    r"app/assets/\.gitattributes|core/\.gitignore|"
    r"(?:app|core|bank|mixer)/(?:Cargo\.(?:lock|toml)|README\.md|build\.rs|"
    r"(?:src|tests|examples)/(?:\w+/)*\w+\.rs)|"
    r"packaging/(?:MPL-2\.0\.txt|[\w-]+\.(?:py|ps1))",
    re.ASCII,
)
RULES = {
    "local path": (
        r"(?i)(?:\b[A-Z]:[\\/]+(?:Users|Coding|Documents|Downloads|Temp|Windows|Program Files)\b"
        r"|/(?:Users|home|root)/)"
    ),
    "credential": (
        r"(?i)(?:\b(?:gh[pousr]_|github_pat_|sk-(?:proj-)?)[\w=-]{18,}"
        r"|-----BEGIN [\w ]*PRIVATE KEY|https?://[^/\s]+:[^/\s]+@"
        r"|(?:api[_-]?key|password|token|secret)['\x22]?\s*[:=]\s*['\x22]?[^\s'\x22]{12,})"
    ),
    "embedded data": r"(?i)(?:data:[^;\s]+;base64,|[A-Za-z0-9+/]{160})",
}


def git(*args, data=b""):
    return subprocess.check_output(["git", "--no-replace-objects", *args], input=data)


def scan(text, label):
    for category, pattern in RULES.items():
        if re.search(pattern, text):
            raise ValueError(f"{label}: possible {category}. Review privately.")


def tree_objects(commit, objects):
    paths = set()
    for entry in git("ls-tree", "-r", "-z", commit).split(b"\0")[:-1]:
        info, name = entry.split(b"\t", 1)
        mode, kind, oid = info.split()
        path = name.decode("utf-8")
        scan(path, commit[:9])
        expected = b"100755" if path == ".githooks/pre-push" else b"100644"
        if mode != expected or kind != b"blob" or path.casefold() in paths:
            raise ValueError(f"{commit[:9]}: unexpected mode, type or duplicate path for object {oid[:9].decode()}")
        paths.add(path.casefold())
        if (path not in ART and not SOURCE.fullmatch(path)
                and HISTORICAL_SOURCE.get(path) != oid):
            raise ValueError(f"{commit[:9]}: unreviewed source path for object {oid[:9].decode()}")
        objects.setdefault(oid, set()).add(path)


def inspect_blobs(objects):
    request = b"".join(oid + b"\n" for oid in objects)
    sizes = git("cat-file", "--batch-check=%(objectsize)", data=request).splitlines()
    if len(sizes) != len(objects) or any(int(n) > 1024 * 1024 for n in sizes):
        raise ValueError("Unexpected or oversized source blob. Review before sharing.")
    stream = io.BytesIO(git("cat-file", "--batch", data=request))
    for oid, paths in objects.items():
        actual, kind, size = stream.readline().split()
        content = stream.read(int(size))
        if actual != oid or kind != b"blob" or stream.read(1) != b"\n":
            raise ValueError("Incomplete object read")
        for path in paths:
            if path in ART:
                if hashlib.sha256(content).hexdigest() != ART[path]:
                    raise ValueError(f"{path}: artwork needs a new provenance review")
            elif b"\0" in content:
                raise ValueError(f"Object {oid[:9].decode()}: binary data in a source file")
            else:
                scan(content.decode("utf-8"), f"object {oid[:9].decode()}")


def review_base(event, base, head):
    """A PR's target can advance independently of its proposed source."""
    if event not in ("push", "pull_request"):
        raise ValueError("Expected a push or an ordinary pull request")
    if not all(re.fullmatch(r"[a-f0-9]{40}", oid) for oid in (base, head)):
        raise ValueError("Invalid event commit IDs")
    if git("rev-parse", "HEAD").decode().strip() != head:
        raise ValueError("The checked out commit differs from the event head")
    if event == "push" and base != "0" * 40:
        git("merge-base", "--is-ancestor", base, head)
        return base
    target = "refs/remotes/origin/main" if event == "push" else base
    return git("merge-base", target, head).decode().strip()


def check(base, head):
    if not all(re.fullmatch(r"[a-f0-9]{40}", oid) for oid in (base, head)):
        raise ValueError("Supply the full previous and proposed commit IDs")
    if git("rev-parse", "--is-shallow-repository").strip() != b"false":
        raise ValueError("Full history required")
    if git("rev-parse", "HEAD").decode().strip() != head or git("status", "--porcelain"):
        raise ValueError("Use a clean checkout of the proposed commit")
    git("merge-base", "--is-ancestor", base, head)
    outgoing = git("rev-list", f"{base}..{head}").decode().splitlines()
    if not outgoing:
        raise ValueError("No outgoing commits")
    objects = {}
    for commit in git("rev-list", head).decode().splitlines():
        tree_objects(commit, objects)
        scan(git("show", "-s", "--format=%an %ae %cn %ce%n%B", commit).decode(), commit[:9])
    for commit in outgoing:
        try:
            git("diff-tree", "-m", "--root", "--check", commit)
        except subprocess.CalledProcessError:
            raise ValueError(f"{commit[:9]}: check diff whitespace privately") from None
    git("diff", "--check", base, head)
    inspect_blobs(objects)
    print(f"Checked {len(outgoing)} outgoing commits and {len(objects)} source blobs.")


if __name__ == "__main__":
    try:
        if len(sys.argv) == 5 and sys.argv[1] == "--review-base":
            print(review_base(*sys.argv[2:]))
        elif len(sys.argv) == 3:
            check(*sys.argv[1:])
        else:
            raise ValueError("Provide the base and head for the source checkpoint")
    except (ValueError, OSError, subprocess.CalledProcessError) as error:
        sys.exit(f"Source checkpoint failed: {error}")
