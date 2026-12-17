"""Build a private Tracknest Studio review package from a tested, clean checkout."""
import argparse
from contextlib import contextmanager
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile
import zipfile
from check_icon import audit as audit_icon

ROOT = Path(__file__).resolve().parents[1]
PROOF = ROOT / ".build/proof"
TARGET = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / ".build/target")) / "release/Tracknest.exe"
TARGET_TRIPLE = "x86_64-pc-windows-msvc"


def run(*args):
    return subprocess.check_output(args, cwd=ROOT, encoding="utf-8").strip()


def checksum(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


# Qt's x64 llvmpipe build for disposable, GPU-less Windows CI jobs only.
RENDERER_SHA256 = "b04de4541863bc7d8879040a78889c4849c1b1da2784c4630f734c146c2998ce"


@contextmanager
def native_renderer(exe, checkpoint):
    driver = os.environ.get("TRACKNEST_CI_OPENGL")
    if not driver:
        yield
        return
    if (not checkpoint or os.environ.get("GITHUB_ACTIONS") != "true"
            or os.environ.get("RUNNER_ENVIRONMENT") != "github-hosted"):
        raise ValueError("A test renderer is only allowed in a hosted, disposable checkpoint")
    data = Path(driver).read_bytes()
    if hashlib.sha256(data).hexdigest() != RENDERER_SHA256:
        raise ValueError("Unexpected software renderer checksum")
    # Windows resolves WGL next to the executable. Never replace a file or
    # keep the test driver while archiving, even if a native launch fails.
    target = exe.with_name("opengl32.dll")
    stream = target.open("xb")
    try:
        with stream:
            stream.write(data)
        yield
    finally:
        target.unlink()


def verify_open(exe, project):
    # GUI binaries have no console. Give the child a real stderr handle and
    # keep the reason with the exception, even in a shortened CI log.
    result = subprocess.run([exe, project, "--verify-open"], stderr=subprocess.PIPE, timeout=90)
    if result.returncode:
        reason = result.stderr.decode("utf-8", "replace").strip()
        raise RuntimeError(
            f"Native open failed for {project.name} (exit {result.returncode}): "
            f"{reason[-1600:] or 'no diagnostic from Windows'}"
        )


def generate_notices(path):
    args = ["--manifest-path", "app/Cargo.toml", "--locked", "--offline"]
    meta = json.loads(run("cargo", "metadata", *args, "--format-version", "1",
                          "--filter-platform", TARGET_TRIPLE))
    tree = run("cargo", "tree", *args, "--target", TARGET_TRIPLE,
               "--prefix", "none", "--format", "{p}")
    ids = set(tuple(line.split()[:2]) for line in tree.splitlines())
    active = [p for p in meta["packages"] if (p["name"], "v"+p["version"]) in ids]
    if len(active) != len(ids):
        raise ValueError("Dependency graph does not match Cargo metadata")
    external = [p for p in active if p["source"]]
    bases = {p["name"]: Path(p["manifest_path"]).parent for p in external}
    fallback = {
        "MPL-2.0": ROOT / "packaging" / "MPL-2.0.txt",
        "Apache-2.0": bases["sha2"] / "LICENSE-APACHE",
        "BSL-1.0": bases["error-code"] / "LICENSE",
        "Unlicense": bases["byteorder-lite"] / "UNLICENSE",
    }
    texts = {}
    lines = [
        "Tracknest Studio | Windows dependency notices",
        "",
        "Private Windows candidate. The list includes build dependencies.",
        "The license expressions below come from the locked crate manifests.",
        "Identical legal texts are printed once and cross-referenced by number.",
        "Where a dual-licensed archive omits its own license text, the Apache",
        "option is used when available. See the listed upstream repositories.",
        "",
    ]
    font_files = set()
    for p in sorted(external, key=lambda item: (item["name"],item["version"])):
        base = Path(p["manifest_path"]).parent
        candidates = []
        for item in sorted(base.rglob("*")):
            if item.is_file() and re.match(
                r"^(?:licen[cs]e|copying|copyright|notice|ofl|ufl|unlicense|hack-regular.txt|emoji-icon-font-mit-license)",
                item.name, re.I
            ) and item.suffix.lower() not in {".rs", ".ttf", ".png"}:
                candidates.append((item.relative_to(base).as_posix(), item))
        if p["name"] == "epaint_default_fonts":
            font_files.update(dest for dest, _ in candidates)
        if not candidates or p["name"] == "epaint_default_fonts":
            selected = next((name for name in fallback if name in p["license"]), None)
            if selected is None:
                raise ValueError(f"Review missing notices for {p['name']}")
            candidates.append((selected+" common text", fallback[selected]))
        lines.extend([p["name"]+" "+p["version"]+"   |   "+p["license"],
                      p["repository"] or f"https://crates.io/crates/{p['name']}/{p['version']}"])
        if p["authors"]:
            lines.append("Contributors   "+" / ".join(p["authors"]))
        if "MPL-2.0" in p["license"]:
            lines.append("Unmodified source   https://crates.io/api/v1/crates/"+p["name"]+"/"+p["version"]+"/download")
        for label, file in candidates:
            body = file.read_text(encoding="utf-8-sig").strip()
            if not body:
                raise ValueError(f"Empty notice {label}")
            number = texts.setdefault(body, len(texts)+1)
            lines.append(f"  {label}   [{number}]")
        lines.append("")
    required = {"fonts/emoji-icon-font-mit-license.txt", "fonts/Hack-Regular.txt",
                "fonts/OFL.txt", "fonts/UFL.txt"}
    if not required <= font_files:
        raise ValueError("Missing font license")
    for body, number in texts.items():
        lines.extend(["", "="*68, f"[{number}]", body, ""])
    path.write_text("\n".join(lines), encoding="utf-8")
    return len(external), len(texts)


def archive(folder, destination):
    with zipfile.ZipFile(destination, "x", zipfile.ZIP_DEFLATED, compresslevel=7) as zipped:
        for path in sorted(folder.rglob("*")):
            if path.is_file():
                zipped.write(path, path.relative_to(folder.parent))
    with zipfile.ZipFile(destination) as zipped:
        if zipped.testzip() is not None:
            raise ValueError("Corrupt zip")

def verify_reduction(proof, report, raw):
    """Measure the independent block prints without using Tracknest's meter."""
    import math
    import struct

    def pairs(path):
        return struct.unpack("<192000f", raw(path))

    original = pairs(proof / "Noise/Night duet.wav")
    prints = [pairs(path) for path in (proof / "Noise/Phrases").glob("*.wav")]
    if len(prints) != 3 or prints.count(original) != 1:
        raise ValueError("Expected an untouched stereo take and two cleaned phrases")
    wet = [x for x in prints if x != original]
    if wet[0] != wet[1]:
        raise ValueError("The linked reductions differ")
    if [i for i in range(96000) if original[2*i] != wet[0][2*i]] != [45845]:
        raise ValueError("The input with a repaired click changed elsewhere")

    def levels(data):
        room = math.sqrt(math.fsum(s*s for s in data[2*16800+1:2*28800:2]))
        def component(f):
            return math.fsum(data[2*i+1]*f(math.tau*220*i/48000) for i in range(33600, 55200))
        return room, math.hypot(component(math.sin), component(math.cos))

    before = levels(original)
    after = levels(wet[0])
    floor, voice = [20*math.log10(a/b) for a, b in zip(after, before)]
    if not (floor < -7 and abs(voice) < 0.5 and abs(floor-report["room_db"]) < 1e-6
            and abs(voice-report["voice_db"]) < 1e-6):
        raise ValueError("Independent noise or voice measurement disagrees")
    return {"background_db": floor, "tone_change_db": voice, "only_left_change": 45845}


def verify_buses(proof, raw):
    """Decode the actual master and both stem sets outside the application."""
    from array import array
    import math
    import sys

    root = proof / "Buses"

    def floats(path):
        pcm = array("f")
        pcm.frombytes(raw(path))
        if sys.byteorder != "little":
            pcm.byteswap()
        if len(pcm) != 768000 or not all(map(math.isfinite, pcm)):
            raise ValueError("Incorrect stereo bus length or non-finite sample")
        return pcm

    def prints(folder, kind, expected):
        base = root / folder
        manifest = json.loads((base / "manifest.json").read_bytes())
        if manifest["version"] != 4 or manifest["mode"] != kind or manifest["master_db"] != -6:
            raise ValueError("Unexpected stem policy")
        items = manifest["files"]
        if len(items) != expected or items[-1]["file"] != "return-delay.wav":
            raise ValueError("Expected a single wet return after the channels")
        paths = [item["file"] for item in items]
        if set(paths) != {p.name for p in base.glob("*.wav")} or len(set(paths)) != expected:
            raise ValueError("Invalid or duplicate stem file")
        return manifest, [floats(base / name) for name in paths]

    m, mix = prints("Stems", "master-inputs", 3)
    f, feeds = prints("Feeds", "track-feeds", 5)
    if m["routing"] != f["routing"] or mix[0] != feeds[3] or mix[-1] != feeds[-1]:
        raise ValueError("These exports disagree on direct percussion, shared delay or routing")
    voices, ensemble = [b["id"] for b in m["routing"]["buses"]]
    tracks = [row["track"] for row in f["files"][:-1]]
    if (m["routing"]["routes"] != {str(tracks[0]): voices, str(tracks[1]): voices,
                                    str(voices): ensemble, str(tracks[2]): ensemble}
            or m["files"][1]["bus"] != ensemble or m["files"][0]["track"] != tracks[3]):
        raise ValueError("An editable channel has the wrong destination")
    audio = floats(root / "Mix.wav")
    gain = 10.0 ** (m["master_db"] / 20.0)

    def difference(channels):
        return max(abs(y - gain * sum(frame)) for y, frame in zip(audio, zip(*channels)))

    error = difference(mix)
    separation = difference(feeds)
    if error > 2e-6 or separation < 0.005 or max(map(abs, mix[-1])) < 0.0001:
        raise ValueError("Missing bus processing or incorrect reconstruction")
    return {"master_input_error": error, "pre_bus_difference": separation,
            "peak_wet": max(map(abs, mix[-1])), "voices": voices, "ensemble": ensemble}


def verify_opening(proof, raw):
    """Check the links, independent gain and elapsed times in the actual files."""
    from array import array
    import math
    import sys

    root = proof / "Find"

    def read(path, frames):
        pcm = array("f")
        pcm.frombytes(raw(path))
        if sys.byteorder != "little":
            pcm.byteswap()
        if len(pcm) != frames * 2 or not all(map(math.isfinite, pcm)):
            raise ValueError("Invalid opening phrase samples")
        return pcm

    def bundle(name, expected):
        base = root / name
        meta = json.loads((base / "manifest.json").read_bytes())
        items = meta["files"]
        paths = {item["file"] for item in items}
        if (meta["sample_rate"] != 48000 or meta["tail_frames"] or meta["master_db"] != -6
                or meta["tempo_millibpm"] != [{"at": 0, "bpm": 96000}, {"at": 7680, "bpm": 80000}]
                or len(items) != expected or len(paths) != expected
                or paths != {p.name for p in base.glob("*.wav")}):
            raise ValueError(f"Invalid tempo, file list or gain in {name}")
        return items, [read(base / item["file"], item["frames"]) for item in items]

    sections, _ = bundle("Groups", 3)
    parts, pcm = bundle("Parts", 6)
    stems, channels = bundle("Stems", 5)
    if ([s["start_frame"] for s in sections] != [0, 120000, 240000]
            or [s["tempo_bpm"] for s in sections] != [96, 96, 80]
            or [s["frames"] for s in sections] != [120000, 120000, 144000]
            or [s["frames"] for s in parts] != [120000] * 5 + [144000]
            or any(s["frames"] != 384000 or s["start_frame"] for s in stems)
            or stems[-1]["file"] != "return-delay.wav"):
        raise ValueError("The dry recording should keep its length across the tempo change")
    for triplet in [sections, parts[::2], parts[1::2]]:
        if (triplet[0]["definition"] != triplet[1]["definition"]
                or triplet[0]["definition"] == triplet[2]["definition"]
                or [p["start_frame"] for p in triplet] != [0, 120000, 240000]):
            raise ValueError("The ending must have independent definitions")
    if ([p["source_region"]["routing"]["inputs"][0]["db"] for p in parts[::2]] != [-3, -3, -9]
            or pcm[0] != pcm[2] or max(map(abs, pcm[0])) < 0.01):
        raise ValueError("Linked recordings diverged")
    gain = 10 ** (-6 / 20)
    scale_error = max(abs(y - gain * x) for x, y in zip(pcm[0], pcm[4]))
    master = read(root / "Mix.wav", 384000)
    mix_error = max(abs(y - gain * sum(frame)) for y, frame in zip(master, zip(*channels)))
    if max(scale_error, mix_error) > 2e-6 or not 0.01 < max(map(abs, master)) < 0.95:
        raise ValueError("Incorrect independent gain or stem reconstruction in the opening phrase")
    return {"master_input_error": mix_error, "last_voice_error": scale_error,
            "level_delta_db": -6, "shared_voice_unchanged": True}


def verify_motion(proof, raw):
    """Rebuild the four-bar mix from dry clips and an independent tempo clock."""
    import math
    import sys
    from array import array
    from bisect import bisect_right

    root = proof / "Motion"
    frames = 432000
    tempo = [{"at": 0, "bpm": 96000}, {"at": 7680, "bpm": 120000}]

    def floats(path, length=frames):
        pcm = array("f")
        pcm.frombytes(raw(path))
        if sys.byteorder != "little":
            pcm.byteswap()
        if len(pcm) != 2 * length or not all(map(math.isfinite, pcm)):
            raise ValueError("Bad sample or length in " + path.name)
        return pcm

    def load(folder, version, count):
        base = root / folder
        m = json.loads((base / "manifest.json").read_bytes())
        files = m["files"]
        if (m["version"] != version or m["sample_rate"] != 48000 or m["ppq"] != 960
                or m["tail_frames"] or m["tempo_millibpm"] != tempo or len(files) != count
                or len(set(item["file"] for item in files)) != count
                or {item["file"] for item in files} != {path.name for path in base.glob("*.wav")}):
            raise ValueError("Incorrect tempo, file count or export policy in " + folder)
        if version == 5 and (m["return_db"] != -6 or m["master_db"] != -6
                             or files[-1]["file"] != "return-delay.wav"
                             or any(item["frames"] != frames or item["start_frame"] for item in files)):
            raise ValueError("Shared effect, alignment or trim changed")
        return m, [floats(base / row["file"], row["frames"]) for row in files]

    m, stems = load("Stems", 5, 4)
    f, feeds = load("Feeds", 5, 5)
    g, groups = load("Groups", 2, 7)
    p, parts = load("Parts", 2, 15)
    master = floats(root / "Mix.wav")
    if (m["mode"] != "master-inputs" or f["mode"] != "track-feeds"
            or m["routing"] != f["routing"] or m["automation"] != f["automation"]
            or feeds[2:] != [stems[0], stems[1], stems[-1]] or groups[4:] != parts[12:]):
        raise ValueError("Bus routing, printed direct tracks or isolated clips disagree")
    channels = [item["track"] for item in f["files"][:-1]]
    bus, = m["routing"]["buses"]
    if (m["routing"]["routes"] != {str(key): bus["id"] for key in channels[:2]}
            or m["files"][2]["bus"] != bus["id"]
            or (m["files"][0]["track"], m["files"][1]["track"]) != tuple(channels[2:])
            or [item["name"] for item in f["files"][:-1]] != ["Street beat", "Low line", "Answer", "Guide"]
            or not (m["session_id"] == g["session_id"] == p["session_id"] == f["session_id"])):
        raise ValueError("Wrong channel identity or destination")

    # Musical intent is specified here independently of the manifest.
    shaker = [(0, -0.5), (2, 0.5), (4, -0.5)]
    pan = [(0, 0), (2, -0.5), (4, 0), (7, 0.75), (8, 0), (12, -0.5), (14, 0.5), (16, 0)]
    send = [(0, 0), (3, 0), (3.5, 0.625), (4, 0), (7, 0), (7.75, 0.75),
            (8.5, 0), (14, 0), (15, 0.5), (16, 0)]
    trim = [(0, 0.5625), (6, 0.5625), (7, 0.25), (8, 1), (14, 1), (16, 0.25)]

    def lane(curve, key="value"):
        return {"bypass": False, "points": [{"at": int(at * 960), key: value} for at, value in curve]}

    def sample(curve, beat):
        right = bisect_right(curve, (beat, math.inf))
        a, x = curve[right-1]
        b, y = curve[right]
        return x + (y-x) * (beat-a) / (b-a)

    tracks = m["automation"]["tracks"]
    rhythm = tracks[str(p["files"][2]["tracks"][1])]
    if (rhythm["group"] != g["files"][0]["definition"] or rhythm["motion"] != {"pan": lane(shaker)}
            or tracks[str(channels[3])]["motion"] != {"pan": lane(pan), "delay": lane(send)}
            or bus["volume"] != lane(trim, "gain")):
        raise ValueError("Printed automation metadata differs from the edited lanes")

    def amplitude(db):
        return 10 ** (db / 20)

    def mono(dry, angle):
        return dry * math.sqrt(2) * math.cos(angle), dry * math.sqrt(2) * math.sin(angle)

    kick_gain, clap_gain, shake_gain = map(amplitude, (-8, -10, -13))
    bass_gain, answer_gain, master_gain = map(amplitude, (-7, -9, -6))
    errors = dict.fromkeys(["pan", "shaker", "beat", "bass", "answer", "bus", "return", "master"], 0.)
    answer_pan = mono(answer_gain, math.pi * 1.3 / 4)  # Wood mallet stays 30% right.
    delay = [0.] * 24000
    boundaries = [0, 120000, 240000, 336000, frames]
    for bar, (start, end) in enumerate(zip(boundaries, boundaries[1:])):
        block = g["files"][bar]
        rows = p["files"][3*bar:3*bar+3]
        if (block["definition"] != rhythm["group"] or block["placements"] != rows[0]["placements"][:1]
                or [row["name"] for row in rows] != ["Tight kick", "Clap", "Shaker"]
                or any(row["start_frame"] != start or row["frames"] != end - start
                       or row["placements"][0] != block["placements"][0] for row in [block] + rows)):
            raise ValueError("A linked beat failed to follow the song tempo")
        kick, clap, shake = parts[3*bar:3*bar+3]
        for i in range(start, end):
            beat = i / 30000 if i < 240000 else 8 + (i-240000) / 24000
            level = sample(trim, beat)
            amount = sample(send, beat)
            voice = mono(groups[6][2*i], math.pi * (1+sample(pan, beat)) / 4)
            hat = mono(shake[2*(i-start)], math.pi * (1+sample(shaker, beat-4*bar)) / 4)
            for c in range(2):
                k = 2*i+c
                j = 2*(i-start)+c
                drums = kick[j]*kick_gain + clap[j]*clap_gain + hat[c]*shake_gain
                bass = groups[4][k] * bass_gain
                answer = groups[5][k-480000] * answer_pan[c] if i >= 240000 else 0.
                bus_value = (drums + bass) * level
                slot = k % len(delay)
                wet = delay[slot] * master_gain
                delay[slot] = voice[c] * amount + delay[slot] * 0.25
                output = (voice[c] + answer + bus_value + wet) * master_gain
                errors["pan"] = max(errors["pan"], abs(voice[c] - stems[1][k]))
                errors["shaker"] = max(errors["shaker"], abs(drums - groups[bar][j]))
                errors["beat"] = max(errors["beat"], abs(drums - feeds[0][k]))
                errors["bass"] = max(errors["bass"], abs(bass - feeds[1][k]))
                errors["answer"] = max(errors["answer"], abs(answer - stems[0][k]))
                errors["bus"] = max(errors["bus"], abs(bus_value - stems[2][k]))
                errors["return"] = max(errors["return"], abs(wet - stems[3][k]))
                errors["master"] = max(errors["master"], abs(output - master[k]))
    wet_peak = max(map(abs, stems[3]))
    if max(errors.values()) >= 2e-6 or wet_peak < 0.005 or not 0.04 < max(map(abs, master)) < 0.89:
        raise ValueError("Mismatch in the mix from independent dry parts: " + str(errors))
    return {"frames": frames, "peak_wet": wet_peak, "max_errors": errors}


def drum_events(data):
    """Read just the generated SMF subset independently of Tracknest's MIDI library."""
    from io import BytesIO

    def take(source, n):
        part = source.read(n)
        if len(part) != n:
            raise ValueError("Truncated drum MIDI")
        return part

    def variable(source):
        value = 0
        for _ in range(4):
            byte = take(source, 1)[0]
            value = value * 128 + (byte & 127)
            if byte < 128:
                return value
        raise ValueError("Invalid MIDI event delay")

    stream = BytesIO(data)
    if take(stream, 14) != bytes.fromhex("4d546864 00000006 0001 0003 03c0"):
        raise ValueError("Expected two parts plus tempo at 960 PPQ")
    tempo, events, ends = [], [], []
    for index in range(3):
        if take(stream, 4) != b"MTrk":
            raise ValueError("Missing SMF track header")
        row = BytesIO(take(stream, int.from_bytes(take(stream, 4), "big")))
        tick = running = 0
        while True:
            tick += variable(row)
            status = take(row, 1)[0]
            if status == 255:
                running = 0
                kind = take(row, 1)[0]
                payload = take(row, variable(row))
                if kind == 0x2f:
                    if payload or row.read(1):
                        raise ValueError("Unexpected event after the MIDI ending")
                    ends.append(tick)
                    break
                if kind == 0x51 and not index and len(payload) == 3:
                    tempo.append((tick, int.from_bytes(payload, "big")))
                elif kind != 3:
                    raise ValueError("Unexpected drum MIDI metadata")
                continue
            if status >= 128:
                running = status
                key = take(row, 1)[0]
            else:
                key = status
            velocity = take(row, 1)[0]
            if not index or running >> 4 not in (8, 9) or max(key, velocity) > 127:
                raise ValueError("Unexpected drum message or data byte")
            events.append((index, tick, running, key, velocity))
    if stream.read(1) or tempo != [(0, 625000), (7680, 500000)]:
        raise ValueError("Wrong drum tempo map or trailing data")
    return sorted(events), ends


def read_prints(root, raw, frames, title, tempo):
    """Validate the complete set of printed float files before comparing samples."""
    from array import array
    import math
    import sys

    def floats(path, length=frames):
        data = array("f")
        data.frombytes(raw(path))
        if sys.byteorder != "little":
            data.byteswap()
        if len(data) != length * 2 or not all(map(math.isfinite, data)):
            raise ValueError("Wrong print length or sample in " + path.name)
        return data

    def bundle(folder, size, tail=0, version=2):
        base = root / folder
        m = json.loads((base / "manifest.json").read_bytes())
        files = m["files"]
        if (m["version"] != version or m["sample_rate"] != 48000 or m["ppq"] != 960
                or m["session"] != title or m["tail_frames"] != tail or m["tempo_millibpm"] != tempo
                or len(files) != size or len(set(item["file"] for item in files)) != size
                or {item["file"] for item in files} != {path.name for path in base.glob("*.wav")}):
            raise ValueError("Wrong export list or tempo in " + folder)
        return m, [floats(base / row["file"], row["frames"]) for row in files]

    return floats, bundle


def verify_drums(proof, raw):
    """Rebuild the linked rhythm and independent ending from their unprocessed parts."""
    from array import array

    root = proof / "Drums"
    tempo = [{"at": 0, "bpm": 96000}, {"at": 7680, "bpm": 120000}]
    frames = 336000

    floats, bundle = read_prints(root, raw, frames, "Switchback", tempo)
    s, stems = bundle("Stems", 3)
    g, groups = bundle("Groups", 3)
    p, parts = bundle("Parts", 14)
    rings, ringing = bundle("Ringing", 3, 96000)
    isolated = [array("d", [0.0]) * (2 * frames) for _ in range(2)]
    release_peaks = []
    master = floats(root / "Mix.wav")
    if (not s["session_id"] == g["session_id"] == p["session_id"] == rings["session_id"] or s["master_db"] != -6
            or any(row["frames"] != frames or row["start_frame"] for row in s["files"])
            or s["files"][-1]["file"] != "return-delay.wav" or any(stems[-1])):
        raise ValueError("Incorrect master level, start or wet signal")
    bars = g["files"]
    if ([row["name"] for row in bars] != ["Pocket", "Pocket", "Fill"]
            or not bars[0]["definition"] == bars[1]["definition"] != bars[2]["definition"]
            or len({row["placements"][0] for row in bars}) != 3):
        raise ValueError("A linked placement, group identity or ending changed")

    keys = {"Tight Kick": 36, "Room Snare": 38, "Metal Hat": 42, "Dry Shaker": 82,
            "Low Tom": 45, "Hand Clap": 39}
    notes, peaks, ids = [], [], []
    error = 0.0
    for i, (start, length) in enumerate([(0, 120000), (120000, 120000), (240000, 96000)]):
        hits = {"Tight Kick": [0, 6, 8, 14], "Room Snare": [4, 12],
                "Metal Hat": range(16), "Dry Shaker": [3, 7, 11, 15]}
        track = int(i == 2)
        if track:
            hits["Room Snare"].append(15)
            hits.update({"Low Tom": [8, 10, 12, 14, 15], "Hand Clap": [12]})
        else:
            hits["Tight Kick"].append(3)
        outer = bars[i]
        items = [(r, data) for r, data in zip(p["files"], parts) if r["start_frame"] == start]
        if (len(items) != len(hits) or {r["name"] for r, _ in items} != hits.keys()
                or outer["tracks"] != [s["files"][track]["track"]]
                or any((row["start_frame"], row["frames"], row["start_tick"], row["tempo_bpm"])
                       != (start, length, i * 3840, 120 if track else 96)
                       for row in [outer] + [r for r, _ in items])):
            raise ValueError("Unexpected beat placement, tempo or missing drum part")
        identity = {}
        for row, audio in items:
            name = row["name"]
            if row["placements"][:-1] != outer["placements"] or row["tracks"][:-1] != outer["tracks"]:
                raise ValueError("Incorrect parent track or beat placement")
            identity[name] = (row["definition"], row["tracks"][-1], row["placements"][-1])
            for step in hits[name]:
                tick = 240 * step + 48 * (step % 2)
                sample = length * tick // 3840
                velocity = 96
                if name == "Metal Hat":
                    velocity = 64 if step % 4 else 68
                if name == "Tight Kick" and step == 3:
                    velocity = 112
                notes.append((track + 1, i * 3840 + tick, keys[name], velocity))
                if max(map(abs, audio[2*sample:2*(sample+1200)])) < 0.005:
                    raise ValueError("Expected a " + name + " hit in its own audio file")
            if name == "Room Snare" and any(audio[:2 * (length // 4)]):
                raise ValueError("Unexpected signal before the first snare")
            if name == "Tight Kick":
                at = length // 5
                peaks.append(max(map(abs, audio[2*at:2*(at+1200)])))
        ids.append(identity)
        if (rings["files"][i] != dict(outer, frames=length + 96000)
                or ringing[i][:2*length] != groups[i]):
            raise ValueError("Adding the optional release changed the drum placement or its opening")
        tail = ringing[i][2*length:]
        release_peaks.append(max(map(abs, tail)))
        for sample, value in enumerate(ringing[i][:2 * (frames-start)], 2 * start):
            isolated[track][sample] += value
        for stack, printed in zip(zip(*(data for _, data in items)), groups[i]):
            error = max(error, abs(sum(stack) * 10**(-9/20) - printed))
    if (ids[0] != ids[1] or {n for row in ids[0].values() for n in row}
            & {n for row in ids[2].values() for n in row}):
        raise ValueError("A copied track, placement or sound lost its identity")
    if min(peaks[:2]) < 0.1 or peaks[2] > 0.001 or len(notes) != 87:
        raise ValueError("The extra swung kick must affect just the two linked bars")
    overlap_error = max(abs(a-b) for track in (0, 1)
                        for a, b in zip(stems[track], isolated[track]))
    if not 0.001 < min(release_peaks[:2]) or overlap_error >= 2e-6:
        raise ValueError("The two linked beats and ending must sum with their natural releases")
    mix_error = max(abs(sum(pair) * 10**(-6/20) - v) for pair, v in zip(zip(*stems), master))
    if max(error, mix_error) >= 2e-6:
        raise ValueError("Separate drum parts, group faders or final mix disagree")

    for filename, kit in [("Kit.mid", True), ("Pitches.mid", False)]:
        actual, ends = drum_events((root / filename).read_bytes())
        expected = []
        for track, tick, key, velocity in notes:
            channel = 9 if kit else track - 1
            expected.append((track, tick, 0x90 | channel, key, velocity))
            expected.append((track, tick + 120, 0x80 | channel, key, 0))
        if actual != sorted(expected) or (kit and ends != [7680, 7680, 11520]):
            raise ValueError("Incorrect MIDI kit mapping, swing, length or dynamics in " + filename)
    return {"parts_to_groups_max_error": error, "master_max_error": mix_error,
            "release_peaks": release_peaks, "groups_to_stems_max_error": overlap_error,
            "extra_kick_peaks": peaks, "note_pairs_per_file": len(notes), "sample_rate": 48000}


def verify_edges(proof, raw, report):
    """Calculate both vocal edits directly from the immutable 44.1 kHz source."""
    from array import array
    import math
    import struct
    import sys

    root = proof / "Edges"
    frames = 432000
    tempo = [{"at": 3840 * i, "bpm": v} for i, v in enumerate([96000, 120000] * 2)]
    data = (root / "Window Seat.nest").read_bytes()
    start = 48 + int.from_bytes(data[8:16], "little")
    if data[:8] != b"TRACKN02" or hashlib.sha256(data[48:start]).digest() != data[16:48]:
        raise ValueError("Wrong header or manifest checksum for Window Seat")
    doc = json.loads(data[48:start])
    source = data[start:]
    digest = hashlib.sha256(struct.pack("<IHQ", 44100, 1, 198450) + source).hexdigest()
    if (doc["media"] != {digest: {"rate": 44100, "channels": 1, "frames": 198450}}
            or digest != report["dry_sha256"] or len(source) != 4 * 198450 or doc["tempos"] != tempo):
        raise ValueError("A trimmed phrase changed the recording or its time map")
    pcm = array("f")
    pcm.frombytes(source)
    if sys.byteorder != "little":
        pcm.byteswap()
    if not all(map(math.isfinite, pcm)) or max(map(abs, pcm)) < 0.15:
        raise ValueError("Expected one finite dry melody")
    floats, bundle = read_prints(root, raw, frames, "Window Seat", tempo)
    s, stems = bundle("Stems", 4)
    g, groups = bundle("Groups", 6)
    p, parts = bundle("Parts", 12)
    master = floats(root / "Mix.wav")
    if (not s["session_id"] == g["session_id"] == p["session_id"] == str(doc["id"])
            or s["master_db"] != -6 or any(stems[3])
            or [v["name"] for v in s["files"][:3]] != ["Voice", "Nylon", "Drums"]
            or any(v["frames"] != frames or v["start_frame"] for v in s["files"])):
        raise ValueError("Expected three aligned tracks and a silent wet return")

    def gain(j, length, fi, fo):
        up = min(1, j / fi) if fi else 1
        down = min(1, (length - 1 - j) / fo) if fo else 1
        return up * down

    def read_group(track, name, start, length, fades):
        track_id = s["files"][track]["track"]
        hits = [(r, a) for r, a in zip(g["files"], groups) if r["tracks"] == [track_id]
                and r["name"] == name and r["start_frame"] == start]
        if len(hits) != 1:
            raise ValueError("Expected exactly one " + name + " at frame " + str(start))
        row, printed = hits[0]
        if row["frames"] != length or (row["fade_in_frames"], row["fade_out_frames"]) != fades:
            raise ValueError("Incorrect fades or length for " + name)
        children = {v["name"]: a for v, a in zip(p["files"], parts)
                    if v["placements"][:1] == row["placements"] and v["tracks"][:1] == [track_id]
                    and v["frames"] == length and v["start_frame"] == start}
        return row, printed, children

    cut_error = 0.
    totals = [array("d", [0.]) * (2 * frames) for _ in range(3)]
    voice = doc["tracks"][0]["clips"]
    if len(voice) != 2 or voice[0]["block"] != voice[1]["block"] or voice[0]["id"] == voice[1]["id"]:
        raise ValueError("Expected separate placements of one editable line")
    for clip, (at, n, offset, fade_out) in zip(voice, [(30000, 162000, 30000, 12000),
                                                      (216000, 216000, 0, 24000)]):
        r, file, parts_here = read_group(0, "First line", at, n, (15000, fade_out))
        region = r["source_region"]
        if (r["definition"] != clip["block"] or r["placements"] != [clip["id"]]
                or r["placement_trim"] != {"offset": offset, "span": n if offset else None, "unit": "project_frames"}
                or [region[k] for k in ("sample_rate", "start_frame", "end_frame_exclusive")] != [44100, 0, 198450]
                or parts_here != {"First line": file}):
            raise ValueError("The trimmed print lost its original bounds or its identity")
        for j in range(n):
            # Rational sample positions avoid accumulating resampler error over a long phrase.
            i, rem = divmod((j + offset) * 147, 160)
            value = pcm[i] + (pcm[min(i + 1, len(pcm)-1)] - pcm[i]) * (rem / 160)
            expected = value * gain(j, n, 15000, fade_out) * math.sqrt(.5)
            for side in (0, 1):
                totals[0][2*(at+j)+side] = expected
                cut_error = max(cut_error, abs(file[2*j+side]-expected))

    _, nylon, split = read_group(1, "First line melody", 216000, 216000, (0, 0))
    if split != {"First line melody": nylon} or max(map(abs, nylon)) < .03:
        raise ValueError("The extracted melody was lost")
    for j, sample in enumerate(nylon, 2*216000):
        totals[1][j] = sample * 10**(-9/20)
    layer_error = 0.
    patterns = set()
    for at, n, fades in [(120000, 96000, (48000, 0)), (216000, 120000, (0, 0)),
                         (336000, 96000, (0, 24000))]:
        row, printed, sounds = read_group(2, "Brushes", at, n, fades)
        patterns.add(row["definition"])
        if sounds.keys() != {"Tight Kick", "Room Snare", "Dry Shaker"}:
            raise ValueError("Wrong number of drum parts")
        for j, three in enumerate(zip(*sounds.values())):
            value = sum(three) * 10**(-9/20) * gain(j // 2, n, *fades)
            totals[2][2*at+j] += value
            layer_error = max(layer_error, abs(printed[j]-value))
    if len(patterns) != 1:
        raise ValueError("Expected one shared beat")
    track_errors = [max(abs(a-b) for a, b in zip(stem, values))
                    for stem, values in zip(stems[:3], totals)]
    master_error = max(abs(sum(trio) * 10**(-6/20) - final)
                       for trio, final in zip(zip(*totals), master))
    error = max(cut_error, layer_error, master_error, *track_errors)
    if error >= 2e-6:
        raise ValueError(f"Vocal {cut_error}, drums {layer_error}, stems {track_errors}, master {master_error}")
    return {"dry_sha256": digest, "voice_error": cut_error, "beat_error": layer_error,
            "stem_errors": track_errors, "master_error": master_error, "max_error": error}


def verify_ranges(proof, raw, report):
    """Compare the exact excerpt to a separate performance built from blank."""
    root = proof / "Ranges"
    prior = proof / "Edges"
    lo, hi = 60075, 267884
    count = hi - lo
    tempo = [{"at": 3840*i, "bpm": v} for i, v in enumerate([96000, 120000] * 2)]

    def load(path, header):
        data = path.read_bytes()
        start = 48 + int.from_bytes(data[8:16], "little")
        if data[:8] != header or hashlib.sha256(data[48:start]).digest() != data[16:48]:
            raise ValueError("Wrong header or checksum in " + path.name)
        return json.loads(data[48:start]), data[start:]

    doc, pcm = load(root / "Window Seat rehearsal.nest", b"TRACKN12")
    earlier, original = load(prior / "Window Seat.nest", b"TRACKN02")
    if (doc["id"] == earlier["id"] or pcm != original or set(doc["media"]) != {report["dry_sha256"]}
            or any(doc[k] != earlier[k] for k in ("media", "tempos", "tracks", "blocks", "master_db", "return_db"))):
        raise ValueError("Saving a range changed the performance")
    left, right = doc["regions"]
    if (left["name"] != "Verse into the beat" or right["name"] != "Close on the line"
            or left["span"] != {"Beats": {"start": 1920, "end": 9600}}
            or right["span"] != {"Time": {"start": lo, "end": hi}}
            or not 0 < left["id"] < right["id"] < doc["next"]):
        raise ValueError("Names, identities or timeline anchors changed during the save")
    floats, bundle = read_prints(root, raw, count, "Window Seat rehearsal", tempo)
    m, parts = bundle("Stems", 4, version=3)
    scope = m["scope"]
    if (m["session_id"] != str(doc["id"]) or m["master_db"] != -6
            or scope["kind"] != "range" or scope["start_frame"] != lo or scope["end_frame"] != hi
            or scope["frames"] != count or scope["end_exclusive"] is not True
            or [v["name"] for v in m["files"][:3]] != ["Voice", "Nylon", "Drums"]
            or m["files"][3]["file"] != "return-delay.wav" or any(parts[3])):
        raise ValueError("Wrong song, sample bounds, gain or shared return in the stem export")
    for info, audio in zip(m["files"], parts):
        full = floats(prior / "Stems" / info["file"], 432000)
        if info["start_frame"] != lo or info["frames"] != count or audio != full[2*lo:2*hi]:
            raise ValueError("Wrong excerpt in " + info["file"])
    master = floats(root / "Mix.wav")
    reference = floats(prior / "Mix.wav", 432000)
    if master != reference[2*lo:2*hi] or master[0] == reference[2*lo-2] or master[-1] == reference[2*hi+1]:
        raise ValueError("The marked mix missed its first or last sample")
    error = max(abs(sum(channels) * 10**(-6/20) - out) for channels, out in zip(zip(*parts), master))
    if error >= 2e-6:
        raise ValueError("The marked stem sum disagrees with the mix")
    return {"frames": count, "start": lo, "end_exclusive": hi, "sum_error": error,
            "independent_mix_matched": True, "separate_stems_matched": len(parts)}


def verify_listening(proof, raw, report):
    """Recreate the audition from the unchanged automation export in double precision."""
    from math import isfinite
    from struct import iter_unpack

    folder = proof / "Monitor"
    standard = proof / "Motion/Mix.wav"
    printed = folder / "Stereo print.wav"
    if checksum(standard) != checksum(printed) or report["stereo_export_unchanged"] is not True:
        raise ValueError("Headphone changes reached the master export")
    source, mono, silent = (raw(path) for path in (standard, folder / "Mono check.wav",
                                                  folder / "Muted check.wav"))
    frames = 432000
    if (len(source) != frames * 8 or len(mono) != len(source) or silent != bytes(len(source))
            or report["mono_db"] != -18 or report["hardware"] is not False):
        raise ValueError("Muted transfer, sample count or monitor mode changed")
    for name, size in (("mono", 480), ("silenced", 211)):
        r = report[name]
        if ((r["delivered_frames"], r["sample_rate"], r["channels"], r["largest_buffer"],
             r["callbacks"]) != (frames, 48000, 2, size, (frames + size - 1) // size)
                or r["first_gap_after"] is not None
                or any(r[k] for k in ("missing_frames", "longest_gap", "starved_buffers", "invalid_frames",
                                      "hot_frames", "startup_silence", "end_padding"))):
            raise ValueError("Unexpected playback transfer counters")
    gain = 10 ** (-18 / 20)
    peak = diff = width = 0.0
    for (left, right), (a, b) in zip(iter_unpack("<ff", source), iter_unpack("<ff", mono), strict=True):
        if not all(map(isfinite, (left, right, a, b))) or a != b:
            raise ValueError("Expected finite and identical mono channels")
        ref = (left + right) * 0.5 * gain
        diff = max(diff, abs(ref - a))
        peak = max(peak, abs(a))
        width = max(width, abs(left - right))
    if (not 0.003 < peak < 1 or width < 0.01 or diff > 1e-7 or not 0 <= report["max_error"] < 1e-7
            or abs(report["peak"] - peak) > 1e-7):
        raise ValueError("The monitor differs from the scaled stereo average")
    return {"rate": 48000, "frames": frames, "mono_db": -18, "peak": peak,
            "stereo_difference_peak": width, "max_error": diff, "silence_frames": len(silent) // 8,
            "stereo_print_identical": True, "hardware": False}


def verify_wired(proof, raw, decode, report):
    """Independently derive the median, location and every dry output sample."""
    from math import isfinite, sqrt
    from statistics import median
    from struct import pack, unpack, iter_unpack

    folder = proof / "Timing"
    probes = [1440, 1438, 1444, 1440, 1439, 1441, 1442, 1440, 1436, 1439]
    actual = report["probes"]
    if (report["hardware"] is not False or probes != report["requested"] or len(actual) != 10
            or any(abs(a - b) > 1 for a, b in zip(probes, actual, strict=True))
            or median(actual) != 1440 or report["median_frames"] != 1440):
        raise ValueError("Expected ten stable generated returns")
    at = 120000 - int(median(actual))
    total = 344000
    marks = [124800, 220800]
    expected = {"original_start": 120000, "start": at, "source_rate": 44100,
                "source_frames": 132300, "frames": total, "markers": marks, "tempo": [96, 120, 90]}
    if any(report[k] != v for k, v in expected.items()) or not 0 <= report["stem_error"] < 1e-6:
        raise ValueError("Changed recording position, tempo or output")

    data = (folder / "Between Lines.nest").read_bytes()
    end = 48 + int.from_bytes(data[8:16], "little")
    if (data[:8] != b"TRACKN02" or hashlib.sha256(data[48:end]).digest() != data[16:48]
            or b"Generated return" in data[:end] or b"Silent output" in data[:end]):
        raise ValueError("Unexpected file version, manifest hash or device preference")
    doc = json.loads(data[48:end])
    source = hashlib.sha256(pack("<IHQ", 44100, 1, 132300) + data[end:]).hexdigest()
    if (source != report["dry_sha256"] or len(data[end:]) != 4 * 132300 or doc.get("pending_takes")
            or doc["media"] != {source: {"rate": 44100, "channels": 1, "frames": 132300}}
            or doc["tempos"] != [{"at": 3840*i, "bpm": 1000*b} for i, b in enumerate(expected["tempo"])]
            or doc["master_db"] != -6 or len(doc["tracks"]) != 2):
        raise ValueError("The test retained temporary audio or changed the dry source")
    rhythm, line = doc["tracks"]
    clip, = line["clips"]
    if (line["id"] != report["track"] or clip["block"] != report["block"]
            or clip["id"] != report["clip"] or clip["locks"] != {"": at} or clip["offset"] != 0):
        raise ValueError("The saved placement lost its time lock")
    lead = unpack("<132300f", data[end:])
    if abs(lead[5733] - 0.56) > 1e-6 or abs(lead[93933] + 0.60) > 1e-6:
        raise ValueError("Dry source landmarks shifted")

    def samples(path, length):
        payload = raw(path)
        if len(payload) != length * 8:
            raise ValueError("Wrong frame count in " + path.name)
        for pair in iter_unpack("<ff", payload):
            if not all(map(isfinite, pair)):
                raise ValueError("Invalid waveform in " + path.name)
            yield pair

    name = f"item-{clip['id']}-block-{clip['block']}.wav"
    manifest = json.loads((folder / "Blocks/manifest.json").read_bytes())
    item, = [x for x in manifest["files"] if x["file"] == name]
    if (item["start_frame"], item["frames"], item["tracks"]) != (at, 144000, [line["id"]]):
        raise ValueError("The reusable vocal has incorrect metadata")
    child = samples(folder / "Blocks" / name, 144000)
    dry = samples(folder / "Stems" / f"track-002-{line['id']}.wav", total)
    pulse = samples(folder / "Stems" / f"track-001-{rhythm['id']}.wav", total)
    ret = samples(folder / "Stems/return-delay.wav", total)
    master = samples(folder / "Delivery.wav", total)
    printed = decode(folder / "Delivery.wav")
    if len(printed) != total * 6 or decode(folder / "Delivery.flac") != printed:
        raise ValueError("Timed 24-bit WAV and FLAC differ")
    gain = 10 ** (-6 / 20)
    direct_error = mix_error = 0.0
    for i, (vocal, beat, shared, mix) in enumerate(zip(dry, pulse, ret, master, strict=True)):
        value = 0.0
        if at <= i < at + 144000:
            n, rest = divmod((i - at) * 147, 160)
            a, b = lead[n], lead[min(n+1, len(lead)-1)]
            value = (a + (b-a) * rest / 160) / sqrt(2)
            for v in next(child):
                direct_error = max(direct_error, abs(v-value))
        for d, r, s, out in zip(vocal, beat, shared, mix, strict=True):
            direct_error = max(direct_error, abs(d-value))
            mix_error = max(mix_error, abs((d+r+s) * gain - out))
    if direct_error > 2e-6 or mix_error > 2e-6:
        raise ValueError("A channel, cue or aligned stem changed in the timed export")
    return {"probes": actual, "median_frames": int(median(actual)), "markers": marks,
            "frames": total, "block_frames": 144000, "start_frame": at, "dry_error": direct_error,
            "master_error": mix_error, "pcm_s24le_sha256": hashlib.sha256(printed).hexdigest(),
            "hardware": False}


def verify_drafts(proof, report, decode, reference):
    """Compare saved choices and printed PCM with the independent direct performance."""
    from struct import pack

    folder = proof / "Drafts"
    direct = proof / "Comp"
    if (report["hardware"] is not False or report["version"] != 13
            or report["tempo"] != [96, 120] or report["frames"] != 384000 or report["fade"] != 240
            or not 0 <= report["sample_error"] < 2e-6 or not 0 <= report["stem_error"] < 2e-6):
        raise ValueError("Unexpected draft exercise parameters or measured errors")

    def read(file, version):
        raw = file.read_bytes()
        end = 48 + int.from_bytes(raw[8:16], "little")
        if raw[:8] != version or end > len(raw) or hashlib.sha256(raw[48:end]).digest() != raw[16:48]:
            raise ValueError("Unexpected draft version, length or manifest digest")
        return json.loads(raw[48:end]), raw[end:]

    baseline, dry = read(direct / "Morning Signal.nest", b"TRACKN06")
    source = baseline["media"]
    if len(source) != 2 or report["dry"] != sorted(source):
        raise ValueError("Expected the original two voices")
    cursor = 0
    for digest, asset in sorted(source.items()):
        frames, rate = asset["frames"], asset["rate"]
        end = cursor + frames * 4
        if (asset["channels"] != 1 or end > len(dry)
                or hashlib.sha256(pack("<IHQ", rate, 1, frames) + dry[cursor:end]).hexdigest() != digest):
            raise ValueError("The dry source changed")
        cursor = end
    if cursor != len(dry):
        raise ValueError("Unexpected extra vocal data")

    anchors = []
    for i, strip in enumerate(baseline["tracks"][:2]):
        clip, = strip["clips"]
        block = baseline["blocks"][str(clip["block"])]
        digest = block["kind"]["source"]
        rate, frames = [(48000, 384000), (44100, 348390)][i]
        if source[digest] != {"rate": rate, "frames": frames, "channels": 1}:
            raise ValueError("Changed dry take length or rate")
        anchors.append(dict(clip=clip["id"], track=strip["id"], block=clip["block"], source=digest,
                            rate=rate, frame=[0, 24][i], offset=0, length=[384000, 379200][i],
                            speed=1065353216, stretch=4607182418800017408,
                            **{"from": 0, "to": frames}))
    ids = [a["clip"] for a in anchors]
    if report["takes"] != ids or len(set(report["drafts"])) != 2:
        raise ValueError("Unexpected take or draft identity")
    expected = []
    for i, name in enumerate(["First answer", "Two answers"]):
        intervals = [(48000, 144000), (240000, 336000)][:i+1]
        picks = [{"clip": ids[1], "from": start, "to": end} for start, end in intervals]
        action = dict(takes=ids, fade=240*i, deep=bool(i), mute_originals=True, picks=picks)
        expected.append(dict(id=report["drafts"][i], name=name, action=action, anchors=anchors))

    for step, name in enumerate(["One phrase.nest", "Both versions.nest", "Morning Signal drafts.nest"]):
        doc, pcm = read(folder / name, b"TRACKN13")
        rows = doc["tracks"]
        if doc["media"] != source or pcm != dry:
            raise ValueError("Drafts must reuse both complete dry sources")
        if (doc["comp_drafts"] != expected[:step+1] or len(rows) != (5 if step == 2 else 4)
                or doc["tempos"] != baseline["tempos"] or rows[2:4] != baseline["tracks"][2:4]):
            raise ValueError("Changed vocal choices, tempo or backing")
        for i, row in enumerate(rows[:2]):
            clip, = row["clips"]
            original, = baseline["tracks"][i]["clips"]
            if clip != dict(original, mute=step == 2) or row["id"] != anchors[i]["track"]:
                raise ValueError("A draft changed the original clip")
    result = rows[4]
    clips = result["clips"]
    if (result["id"] != report["track"] or len(clips) != 5
            or len({x["block"] for x in clips}) != 2 or len(doc["blocks"]) != 6):
        raise ValueError("Missing independent comp track")
    for c, ref in zip(clips, baseline["tracks"][4]["clips"], strict=True):
        current = doc["blocks"][str(c["block"])]
        original = baseline["blocks"][str(ref["block"])]
        if (c["block"] in {a["block"] for a in anchors} or current["kind"] != original["kind"]
                or c != dict(ref, id=c["id"], block=c["block"])):
            raise ValueError("The finished crossfades, offsets or source identity changed")

    if decode(folder / "Delivery.wav") != reference or decode(folder / "Delivery.flac") != reference:
        raise ValueError("The reopened comp did not reproduce the direct WAV and FLAC")
    for kind, count in [("Stems", 6), ("Blocks", 9)]:
        printed = sorted((folder / kind).glob("*.wav"))
        previous = sorted((direct / kind).glob("*.wav"))
        if len(printed) != count or len(previous) != count:
            raise ValueError("Missing or extra printed " + kind)
        if kind == "Stems":
            if any(x.read_bytes() != y.read_bytes() for x, y in zip(printed, previous, strict=True)):
                raise ValueError("The stem files must match the direct render, including the wet return")
        else:
            def entries(base):
                return json.loads((base / kind / "manifest.json").read_bytes())["files"]

            actual, prior = entries(folder), entries(direct)
            if len(actual) != count or len(prior) != count:
                raise ValueError("Unexpected draft block inventory")
            for i, (x, y) in enumerate(zip(actual, prior, strict=True)):
                row = rows[min(i, 4)]
                placement = row["clips"][max(i-4, 0)]
                filename = f"item-{placement['id']}-block-{placement['block']}.wav"
                before = direct / kind / y["file"]
                after = folder / kind / filename
                if (x["file"] != filename or x["placements"] != [placement["id"]]
                        or x["definition"] != placement["block"] or x["tracks"] != [row["id"]]
                        or any(x[k] != y[k] for k in ("frames", "start_frame", "start_tick", "muted",
                                "placement_trim", "fade_in_frames", "fade_out_frames", "gain_db", "pan"))
                        or before not in previous or after not in printed or before.read_bytes() != after.read_bytes()):
                    raise ValueError("Changed block identity, timing, fade or samples")
    return {"version": 13, "voices": 2, "drafts": 2, "pieces": 5, "unchanged_stems": 6,
            "unchanged_blocks": 9, "pcm_s24le_sha256": hashlib.sha256(reference).hexdigest(),
            "hardware": False}


RECORDING_VIEWS = {
    "Choose devices": (980, 640),
    "Choose inputs": (980, 640),
    "Listening output": (1280, 790),
}


def verify_equipment(proof, pair):
    import struct
    import zlib

    equipment = pair.get("equipment")
    if (type(equipment) is not dict or set(equipment) != {"input_channels", "output_only", "changed_mix"}
            or type(equipment["input_channels"]) is not int or equipment["input_channels"] != 4
            or equipment["output_only"] is not True or equipment["changed_mix"] is not False):
        raise ValueError("Input selection or output-only listening affected the mix")
    folder = proof / "Recording"
    for project in ("Two inputs.nest", "Placed pair.nest"):
        data = (folder / project).read_bytes()
        for label in (b"Headphones", b"Four channel interface", b"Built-in microphone", b"Built-in speakers"):
            if label in data:
                raise ValueError(f"A local device entered {project}")
    seen = set()
    for view, dimensions in RECORDING_VIEWS.items():
        pixels = (folder / (view + ".png")).read_bytes()
        invalid = ValueError(f"Incorrect or damaged view of {view}")
        if (len(pixels) < 57 or pixels[:16] != b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR"
                or struct.unpack_from(">II", pixels, 16) != dimensions or pixels[24:29] != b"\x08\x02\0\0\0"):
            raise invalid
        cursor = 8
        compressed = bytearray()
        while cursor + 12 <= len(pixels):
            length, kind = struct.unpack_from(">I4s", pixels, cursor)
            end = cursor + 8 + length
            if (end + 4 > len(pixels)
                    or zlib.crc32(pixels[cursor + 4:end]) != struct.unpack_from(">I", pixels, end)[0]):
                raise invalid
            if kind == b"IDAT":
                compressed.extend(pixels[cursor + 8:end])
            cursor = end + 4
            if kind == b"IEND":
                if length or cursor != len(pixels):
                    raise invalid
                break
        else:
            raise invalid
        width, height = dimensions
        expected = (3 * width + 1) * height
        decoder = zlib.decompressobj()
        try:
            rows = decoder.decompress(compressed, expected + 1)
        except zlib.error as exc:
            raise invalid from exc
        if (not decoder.eof or decoder.unused_data or len(rows) != expected
                or max(rows[::width * 3 + 1]) > 4 or hashlib.sha256(rows).digest() in seen):
            raise invalid
        seen.add(hashlib.sha256(rows).digest())


def verify_masters(proof, report):
    """Check the packaged executable independently. Never send playback to speakers."""
    wave = proof / "Ode to Joy.wav"
    flac = proof / "Ode to Joy.flac"
    meta = json.loads(run("ffprobe", "-v", "error", "-select_streams", "a:0",
                          "-show_entries", "stream=sample_rate,channels,bits_per_raw_sample,duration_ts,codec_name",
                          "-of", "json", str(flac)))["streams"][0]
    if (meta["codec_name"], meta["sample_rate"], meta["channels"],
            meta["bits_per_raw_sample"], meta["duration_ts"]) != ("flac", "48000", 2, "24", 864000):
        raise ValueError("Unexpected FLAC stream format or duration")

    def decode(path):
        return subprocess.check_output(["ffmpeg", "-nostdin", "-v", "error", "-xerror", "-i", str(path),
                                        "-c:a", "pcm_s24le", "-f", "s24le", "pipe:1"])

    stereo_wav=decode(proof / "Stereo/Delivery.wav")
    if len(stereo_wav) != 6*192000 or stereo_wav != decode(proof / "Stereo/Delivery.flac"):
        raise ValueError("The repaired stereo WAV and FLAC do not decode to the same samples")
    repaired=decode(proof / "Repairs/Delivery.wav")
    if len(repaired) != 6*192000 or repaired != decode(proof / "Repairs/Delivery.flac"):
        raise ValueError("The restored phrase differs in 24-bit WAV and FLAC")
    automation=decode(proof / "Automation/Delivery.wav")
    if len(automation) != 6*528000 or automation != decode(proof / "Automation/Delivery.flac"):
        raise ValueError("The volume rehearsal differs in 24-bit WAV and FLAC")
    comp = decode(proof / "Comp/Delivery.wav")
    if len(comp) != 6*384000 or comp != decode(proof / "Comp/Delivery.flac"):
        raise ValueError("The comp delivery differs in 24-bit WAV and FLAC")
    punches = decode(proof / "Punch/Delivery.wav")
    if len(punches) != 6*384000 or punches != decode(proof / "Punch/Delivery.flac"):
        raise ValueError("The punch-in comp differs in 24-bit WAV and FLAC")
    phrase = decode(proof / "Excerpts/Phrase.wav")
    if phrase != punches[6*110003:6*214015] or phrase != decode(proof / "Excerpts/Phrase.flac"):
        raise ValueError("The excerpt differs from the full master at its original offset")
    answer = decode(proof / "Time pitch/Delivery.wav")
    if len(answer) != 6*318000 or answer != decode(proof / "Time pitch/Delivery.flac"):
        raise ValueError("Changed pitch or duration in 24-bit WAV and FLAC")
    clicks = decode(proof / "Clicks/Delivery.wav")
    if len(clicks) != 6*216000 or clicks != decode(proof / "Clicks/Delivery.flac"):
        raise ValueError("Repaired WAV and FLAC deliveries disagree")

    def raw(path):
        return subprocess.check_output(["ffmpeg", "-nostdin", "-v", "error", "-xerror", "-i", str(path),
                                        "-c:a", "pcm_f32le", "-f", "f32le", "pipe:1"])

    chorus = decode(proof / "Buses/Delivery.wav")
    if len(chorus) != 6*384000 or chorus != decode(proof / "Buses/Delivery.flac"):
        raise ValueError("Mixed bus WAV and FLAC differ")
    routed = verify_buses(proof, raw)
    opening = verify_opening(proof, raw)
    side = decode(proof / "Motion/Delivery.wav")
    if len(side) != 6*432000 or side != decode(proof / "Motion/Delivery.flac"):
        raise ValueError("Automated mix differs between WAV and FLAC")
    for name, codec in (("Delivery.wav", "pcm_s24le"), ("Delivery.flac", "flac")):
        meta = json.loads(run("ffprobe", "-v", "error", "-select_streams", "a:0",
                              "-show_entries", "stream=sample_rate,channels,bits_per_raw_sample,codec_name",
                              "-of", "json", str(proof / "Motion" / name)))["streams"][0]
        if (meta["codec_name"], meta["sample_rate"], meta["channels"], meta["bits_per_raw_sample"]) != (
                codec, "48000", 2, "24"):
            raise ValueError("Unexpected automated mix format in " + name)
    motion = verify_motion(proof, raw)
    beat = decode(proof / "Drums/Delivery.wav")
    if len(beat) != 6 * 336000 or beat != decode(proof / "Drums/Delivery.flac"):
        raise ValueError("Drum deliveries differ between WAV and FLAC")
    drums = verify_drums(proof, raw)
    cut = decode(proof / "Edges/Delivery.wav")
    if len(cut) != 6 * 432000 or cut != decode(proof / "Edges/Delivery.flac"):
        raise ValueError("Vocal deliveries differ between WAV and FLAC")
    edges = verify_edges(proof, raw, report["clip_edges"])
    selected = decode(proof / "Ranges/Delivery.wav")
    if len(selected) != 6 * 207809 or selected != decode(proof / "Ranges/Delivery.flac"):
        raise ValueError("The named passage changed between 24-bit WAV and FLAC")
    ranges = verify_ranges(proof, raw, report["rehearsal"])
    listening = verify_listening(proof, raw, report["listening"])
    wired = verify_wired(proof, raw, decode, report["wired_return"])
    drafts = verify_drafts(proof, report["comp_drafts"], decode, comp)
    room = decode(proof / "Noise/Delivery.wav")
    if len(room) != 6*240000 or room != decode(proof / "Noise/Delivery.flac"):
        raise ValueError("Cleaned duet changed between WAV and FLAC")
    reduction = verify_reduction(proof, report["noise_reduction"], raw)
    dirty = raw(proof / "Clicks/Air duet.wav")
    prints = [raw(path) for path in (proof / "Clicks/Phrases").glob("*.wav")]
    if len(prints) != 3 or prints.count(dirty) != 1 or len(set(prints)) != 2:
        raise ValueError("Expected two repaired phrases and one independent original")
    restored = next(x for x in prints if x != dirty)
    changed = [i // 4 for i in range(0, len(dirty), 4) if dirty[i:i+4] != restored[i:i+4]]
    if len(dirty) != 8*96000 or len(restored) != len(dirty) or changed != [32769, 132082, 132084, 132086, 132088]:
        raise ValueError("The repair changed the wrong input or time range")
    recorded = decode(proof / "Recording/Delivery.wav")
    if len(recorded) != 6*336000 or recorded != decode(proof / "Recording/Delivery.flac"):
        raise ValueError("The corrected stereo take differs in 24-bit WAV and FLAC")
    pcm = decode(wave)
    if len(pcm) != 6 * report["frames"] or pcm != decode(flac):
        raise ValueError("The exported FLAC and 24-bit WAV differ")
    log = subprocess.run(["ffmpeg", "-nostdin", "-hide_banner", "-i", str(wave), "-af", "ebur128=peak=true",
                          "-f", "null", "-"], check=True, capture_output=True).stderr.decode("utf-8", "replace")
    summary = log.rsplit("Summary:", 1)[-1]
    lufs = float(re.search(r"I:\s+(-?[\d.]+) LUFS", summary)[1])
    dbtp = float(re.search(r"Peak:\s+(-?[\d.]+) dBFS", summary)[1])
    m = report["master_check"]
    if (m["frames"] != len(pcm) // 6 or abs(m["lufs"] - lufs) > 0.2
            or abs(m["true_dbtp"] - dbtp) > 0.3 or dbtp >= 0
            or abs(m["sample_dbfs"] - report["peak_dbfs"]) > 0.001):
        raise ValueError(f"Check master disagrees with the independent meter {m} {lufs} {dbtp}")
    return {"decoder": run("ffmpeg", "-version").splitlines()[0].split(" Copyright")[0],
            "frames": len(pcm) // 6, "pcm_24bit_identical": True,
            "pcm_s24le_sha256": hashlib.sha256(pcm).hexdigest(),
            "repair_pcm_s24le_sha256": hashlib.sha256(stereo_wav).hexdigest(),
            "restored_pcm_s24le_sha256": hashlib.sha256(repaired).hexdigest(),
            "automation_pcm_s24le_sha256": hashlib.sha256(automation).hexdigest(),
            "recorded_pcm_s24le_sha256": hashlib.sha256(recorded).hexdigest(),
            "comp_pcm_s24le_sha256": hashlib.sha256(comp).hexdigest(),
            "time_pitch_pcm_s24le_sha256": hashlib.sha256(answer).hexdigest(),
            "click_pcm_s24le_sha256": hashlib.sha256(clicks).hexdigest(),
            "changed_interleaved_samples": changed,
            "noise_pcm_s24le_sha256": hashlib.sha256(room).hexdigest(),
            "room_comparison": reduction,
            "chorus_pcm_s24le_sha256": hashlib.sha256(chorus).hexdigest(),
            "bus_comparison": routed,
            "opening_comparison": opening,
            "motion_pcm_s24le_sha256": hashlib.sha256(side).hexdigest(),
            "motion_comparison": motion,
            "drum_pcm_s24le_sha256": hashlib.sha256(beat).hexdigest(),
            "drum_comparison": drums,
            "edge_pcm_s24le_sha256": hashlib.sha256(cut).hexdigest(),
            "edge_comparison": edges,
            "marked_pcm_s24le_sha256": hashlib.sha256(selected).hexdigest(),
            "range_comparison": ranges,
            "listening_comparison": listening,
            "wired_comparison": wired,
            "draft_comparison": drafts,
            "punch_pcm_s24le_sha256": hashlib.sha256(punches).hexdigest(),
            "passage_pcm_s24le_sha256": hashlib.sha256(phrase).hexdigest(),
            "wav_bytes": wave.stat().st_size, "flac_bytes": flac.stat().st_size,
            "integrated_lufs": lufs, "true_peak_dbtp": dbtp,
            "loudness_tolerance_lu": 0.2, "true_peak_tolerance_db": 0.3}


# A green test count alone would miss deletion or accidental skipping of a
# migration regression. Require these release-critical cases in each profile.
PROJECT_CHECKS = frozenset({
    "older_embedded_media_keeps_linkage_and_absolute_locks_across_save_as_move_and_export",
    "future_formats_are_refused_before_manifest_decode_or_replacement",
    "studio::compatibility_tests::future_open_cancel_keeps_the_session_path_undo_and_file_intact",
    "legacy_open_save_as_is_non_destructive",
    "portable_groups_audio_anchors_and_deep_copy",
    "stale_saves_recoveries_and_deleted_originals_are_protected",
    "sends_settings_and_tail_survive_undo_reopen_and_print_once",
})


def check_project_tests(tests, profile):
    missing = PROJECT_CHECKS.difference(tests)
    if missing:
        raise ValueError(f"Missing {profile} compatibility checks: {', '.join(sorted(missing))}")


def test_inventory(tag, commit, executable, log_directory):
    records = {}
    counts = {}
    for profile in ("debug", "release"):
        counts[profile] = 0
        for component in ("core", "bank", "mixer", "app"):
            log = log_directory / f"{tag}-{profile}-{component}.log"
            body = log.read_text(encoding="utf-8-sig", errors="replace")
            tests = re.findall(r"^test (\S+) \.\.\. ok$", body, re.MULTILINE)
            totals = re.findall(r"^test result: ok\. (\d+) passed; 0 failed; (\d+) ignored;", body, re.MULTILINE)
            if not tests or len(tests) != sum(int(t[0]) for t in totals) or "FAILED" in body:
                raise ValueError(f"Incomplete test record in {log.name}")
            if component == "app":
                check_project_tests(tests, profile)
            records[f"{profile}-{component}"] = tests
            counts[profile] += len(tests)
    if counts["debug"] != counts["release"]:
        raise ValueError("The debug and release test counts differ")
    checks = []
    for component in ("core", "bank", "mixer", "app"):
        lint = (log_directory / f"{tag}-clippy-{component}.log").read_text(encoding="utf-8-sig")
        fmt = (log_directory / f"{tag}-format-{component}.log").read_text(encoding="utf-8-sig")
        if "Finished" not in lint or "error:" in lint or fmt.strip():
            raise ValueError("Missing clean formatting or Clippy result for "+component)
        checks.append(component)
    audio = (log_directory / f"{tag}-formats.log").read_text(encoding="utf-8-sig")
    lines = [line for line in audio.splitlines() if line.startswith(("Verified ", "Gapless VBR "))]
    if len(lines) != 7 or "test result: ok. 2 passed" not in audio:
        raise ValueError("The synthetic format and transient checks did not both pass")
    return {"source":commit,"executable_sha256":checksum(executable),
            "platform":TARGET_TRIPLE, "compiler":run("rustc","--version"),
            "tested_profiles":counts, "additional_format_tests":2, "formats_and_cues":lines,
            "fmt_and_clippy_deny_warnings":checks, "tests":records,
            "limitations":"No microphone, speakers, desktop clicks, native file dialogs or default selection in this run."}

def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("tag")
    parser.add_argument("--test-evidence", action="store_true")
    parser.add_argument("--log-directory", type=Path, default=PROOF)
    parser.add_argument("--checkpoint", action="store_true", help="Validate a disposable package")
    parser.add_argument("--licenses-only", action="store_true")
    parser.add_argument("--screenshots", action="store_true", help="Include labelled offscreen images only for a UI change")
    cli = parser.parse_args()
    if not re.fullmatch(r"[0-9a-zA-Z][0-9a-zA-Z.-]*", cli.tag):
        raise ValueError("Use a short version label")
    if cli.licenses_only:
        print(generate_notices(PROOF / "License-inventory.txt"))
        return
    if run("git", "status", "--porcelain", "--untracked-files=normal"):
        raise ValueError("Build from a clean repository")
    if cli.checkpoint:
        logs = cli.log_directory.resolve(strict=True)
        if not cli.test_evidence or logs.parent != PROOF.resolve():
            raise ValueError("A checkpoint needs its own verification log directory")
        # Never touch a staged candidate or reuse a previous extraction directory.
        with tempfile.TemporaryDirectory(dir=logs, prefix="package-") as directory:
            scratch = Path(directory).resolve(strict=True)
            if scratch.parent != logs:
                raise ValueError("Unexpected checkpoint directory")
            package(cli, scratch / cli.tag, scratch / "unpacked")
    else:
        package(cli, ROOT / "out" / cli.tag, PROOF / f"unpacked-{cli.tag}")


def package(cli, root, extracted):
    revision = run("git", "rev-parse", "HEAD")
    root.mkdir(parents=True, exist_ok=False)
    app = root / "Tracknest"
    app.mkdir()
    proof = root / "Verification"
    shutil.copy2(TARGET, app / "Tracknest.exe")
    for rel in ["CHANGELOG.md", "docs/Features.md", "docs/Guide.md", "docs/Workflows.md",
                "docs/Third-party.md",
                "docs/Validation.md", "packaging/Tracknest-Association.ps1"]:
        shutil.copy2(ROOT / rel, app / Path(rel).name)
    # Offline readers find the same pages beside the executable. The source-only
    # development notes are outside the portable collection.
    readme = (ROOT / "README.md").read_text(encoding="utf-8").replace(
        "[development notes](docs/Development.md)", "development notes in the source tree"
    ).replace("](docs/", "](")
    (app / "README.md").write_text(readme, encoding="utf-8")
    deps, licenses = generate_notices(app / "Licenses.txt")
    print("External dependencies",deps,"Distinct legal texts",licenses)
    exe = app / "Tracknest.exe"
    subprocess.run([exe, "--verify", proof], check=True)
    icons = audit_icon(exe)
    shutil.copy2(ROOT / "app/assets/Tracknest.ico",app / "Tracknest.ico")
    (proof / "Icon.json").write_text(json.dumps(icons,indent=2),encoding="utf-8")
    report = json.loads((proof / "report.json").read_text(encoding="utf-8"))
    if report["frames"] != 864000 or report["gestures"] != "pass" or not report["monitor_matches"]:
        raise ValueError("Incomplete validation")
    take = report["partial_take"]
    if (take["frames"] != 324000 or take["rate"] != 48000 or take["hardware"]
            or take["tracks"] != 2 or take["source_count"] != 1 or len(take["notes"]) != 11
            or take["velocity_spread"] <= 0.04 or not take["single_discard_kept"]
            or not take["undo_redo"] or not take["reopened"]):
        raise ValueError("The prepared partial take did not survive arrangement and reopening")
    sections = report["sections"]
    if (sections["tempo"] != [96, 120, 100] or sections["take_anchors"] != [0, 240000, 0]
            or sections["theme_uses"] != 3 or sections["song_frames"] != 892800
            or sections["groups"] != 3 or sections["individual"] != 16 or sections["stems"] != 4
            or not sections["original_preserved"] or not sections["common_audio_identical"]
            or sections["tail_frames"] != 96000 or sections["tail_peak"] <= 0.0005
            or sections["late_gain_db"] <= 1.0 or sections["stem_error"] >= 2e-6):
        raise ValueError("Incomplete three-section arrangement check")
    pair = report["channel_repair"]
    if (pair["frames"] != 192000 or pair["source_frames"] != 176400 or pair["hardware"]
            or pair["source_rate"] != 44100 or pair["muted_left"] != [44100,88200]
            or pair["definitions"] != 4 or pair["sources"] != 1 or pair["tempo"] != [96, 120]
            or pair["sample_error"] > 2e-6 or pair["stem_error"] > 2e-6
            or (proof / "Stereo/Channel repair.nest").read_bytes()[:8] != b"TRACKN03"):
        raise ValueError("Stereo channel edits did not survive the rehearsal")
    for view in ["Channel mix", "Left range", "Split parts"]:
        shutil.copy2(proof / "Stereo" / (view+".png"),proof / (view+".png"))
    edits = report["sample_edits"]
    if (edits["source_rate"] != 44100 or edits["source_frames"] != 176400
            or edits["source_sha256"] != pair["source_sha256"] or edits["hardware"]
            or not 0 <= edits["sample_edit"] < edits["source_frames"]
            or edits["points"] != [4, 3] or edits["frames"] != 192000
            or edits["outputs_checked"] != 3 or edits["tempo"] != [96, 120]
            or not 0 <= edits["sample_error"] < 2e-6 or not 0 <= edits["stem_error"] < 2e-6
            or (proof / "Precision/Phrase balance.nest").read_bytes()[:8] != b"TRACKN04"):
        raise ValueError("Native gain edits diverged from the direct sample comparison")
    for view in ["Sample detail", "Gain curves"]:
        shutil.copy2(proof / "Precision" / (view+".png"),proof / (view+".png"))
    restored = report["source_repair"]
    if (restored["source_rate"] != 44100 or restored["source_frames"] != 176400
            or restored["version"] != 5 or restored["hardware"] or restored["tempo"] != [96,120]
            or restored["frames"] != 192000 or restored["float_outputs_checked"] != 4
            or restored["reverse_and_dc_left"] != [44100,132300]
            or restored["normalize_both"] != [22050,154350] or restored["peak_target_dbfs"] != -1
            or not 0.124 < restored["left_offset"] < 0.126 or not 1 < restored["multiplier"] < 2
            or not 0 <= restored["sample_error"] < 2e-6 or not 0 <= restored["stem_error"] < 2e-6
            or (proof / "Repairs/Restored phrase.nest").read_bytes()[:8] != b"TRACKN05"):
        raise ValueError("Source repairs diverged from the independent waveform check")
    levels = report["automation"]
    if (levels["version"] != 6 or levels["hardware"] or levels["tempo"] != [96,120]
            or levels["notes"] != [64,67,69,71,69,67,62,64,67,71,74,76,72,71,67,64]
            or levels["dry_frames"] != 430800 or len(levels["dry_sha256"]) != 64
            or levels["frames"] != 528000 or levels["tail"] != 96000 or levels["blocks"] != 3
            or levels["tracks"] != 3 or levels["checked_reusable_frames"] != 528000
            or levels["points"] != 8 or not levels["backing_energy"] > 1
            or not 0 <= levels["sample_error"] < 2e-6 or not 0 <= levels["stem_error"] < 2e-6
            or (proof / "Automation/Tidal Lines.nest").read_bytes()[:8] != b"TRACKN06"):
        raise ValueError("Backing level, block or wet return differs from expected samples")
    pair = report["recorded_pair"]
    verify_equipment(proof, pair)
    if (pair["version"] != 7 or pair["placed_version"] != 3 or pair["hardware"] is not False
            or pair["source_rate"] != 44100 or pair["source_frames"] != 176400
            or pair["inputs"] != [2, 1] or not re.fullmatch("[0-9a-f]{64}", pair["dry_sha256"])
            or pair["recorded_start"] != 120000 or pair["manual_advance"] != 360
            or pair["printed_start"] != 119640 or pair["printed_length"] != 192000
            or pair["tempo"] != [96,120] or pair["frames"] != 336000
            or pair["left_silence"] != [44100,88200]
            or not 0 <= pair["sample_error"] < 2e-6 or not 0 <= pair["stem_error"] < 2e-6
            or (proof / "Recording/Two inputs.nest").read_bytes()[:8] != b"TRACKN07"
            or (proof / "Recording/Placed pair.nest").read_bytes()[:8] != b"TRACKN03"):
        raise ValueError("Recorded pair, portable cue, repaired output or placement differs")
    phrases = report["take_comp"]
    if (phrases["source_rates"] != [48000,44100] or phrases["source_lengths"] != [384000,348390]
            or phrases["alternate_delay"] != 24 or phrases["frames"] != 384000 or phrases["hardware"] is not False
            or phrases["tempo"] != [96,120] or phrases["crossfade_frames"] != 240
            or phrases["picks"] != [[48000,144000],[240000,336000]]
            or phrases["placements"] != [[0,48121],[47880,144121],[143880,240121],[239880,336121],[335880,384000]]
            or phrases["tracks"] != 5 or phrases["media"] != 2 or phrases["blocks"] != 6
            or phrases["checked_pieces"] != 5 or not 0 <= phrases["sample_error"] < 2e-6
            or not 0 <= phrases["stem_error"] < 2e-6
            or (proof / "Comp/Two performances.nest").read_bytes()[:8] != b"TRACKN06"
            or (proof / "Comp/Morning Signal.nest").read_bytes()[:8] != b"TRACKN06"):
        raise ValueError("Take selections, fades, individual clips or delivery differ")
    punches = report["punch"]
    if (punches["hardware"] is not False or punches["source_frames_checked"] is not True
            or punches["rate"] != 44100 or punches["tempo"] != [96,120] or punches["frames"] != 384000
            or punches["from"] != 90017 or punches["to"] != 240030 or punches["lead"] != 90017
            or punches["guide_frames"] != 496177 or punches["cuts"] != [0,137825,275649,325450]
            or punches["passes"] != 3 or punches["dry_frames"] != 325450 or punches["partial_frames"] != 49801
            or punches["chosen_pass"] != 2 or punches["phrase"] != [110003,214015]
            or punches["pieces"] != [[0,110124],[109883,214136],[213895,384000]]
            or punches["tracks"] != 7 or punches["media"] != 4
            or not 0 <= punches["sample_error"] < 2e-6 or not 0 <= punches["stem_error"] < 2e-6
            or (proof / "Punch/Morning Signal passes.nest").read_bytes()[:8] != b"TRACKN06"
            or (proof / "Punch/Morning Signal punch.nest").read_bytes()[:8] != b"TRACKN06"):
        raise ValueError("Punch timing, pass retention or edited delivery changed")
    for view in ["Choose range", "Third pass", "Recordings", "Punch comp"]:
        shutil.copy2(proof / "Punch" / (view+".png"),proof / (view+".png"))
    clips = report["excerpts"]
    if (clips["hardware"] is not False or clips["keyboard"] is not True
            or clips["pcm_match"] is not True or clips["monitor_match"] is not True
            or clips["source_preserved"] is not True or clips["tempo"] != [96,120]
            or clips["start"] != 110003 or clips["end"] != 214015 or clips["frames"] != 104012
            or clips["source_start"] != 90017 or clips["dry_frames"] != 150013
            or clips["stems"] != 8 or clips["wet"] != 1
            or not 0 <= clips["sample_error"] < 2e-6 or not 0 <= clips["stem_error"] < 2e-6
            or clips["measured"]["start_frame"] != 110003 or clips["measured"]["frames"] != 104012):
        raise ValueError("Selected take, start frame or measured excerpt changed")
    for view in ["Selected take", "Measure passage", "Aligned passage"]:
        shutil.copy2(proof / "Excerpts" / (view+".png"),proof / (view+".png"))
    answer = report["time_pitch"]
    if (answer["source_rate"] != 44100 or answer["source_frames"] != 88200
            or answer["source_assets"] != 1 or answer["linked"] != 2
            or answer["changed_frames"] != 102000 or answer["independent_frames"] != 96000
            or not abs(answer["measured_hz"] - 261.625565) < 0.45
            or not abs(answer["independent_hz"] - 220.0) < 0.1
            or answer["mix_frames"] != 318000 or answer["matches_monitor"] is not True
            or answer["files"] != 3 or answer["stems"] != 5
            or not 0 <= answer["max_stem_error"] < 2e-6
            or (proof / "Time pitch/Answering Lines.nest").read_bytes()[:8] != b"TRACKN08"):
        raise ValueError("Pitch, block duration, copy identity or tempo changed")
    for view in ["Pitch and beats", "Exact duration", "Linked answer"]:
        shutil.copy2(proof / "Time pitch" / (view+".png"),proof / (view+".png"))
    click = report["click_repair"]
    if (click["version"] != 5 or click["source_rate"] != 48000 or click["source_frames"] != 96000
            or click["right_frame"] != 16384 or click["left_range"] != [66041, 66045]
            or click["blocks"] != 3 or click["linked"] != 2 or click["previews"] != 4
            or click["changed_samples"] != 5 or not 0 <= click["repaired_error"] < 0.0001
            or click["frames"] != 216000 or click["stems"] != 3 or click["monitor_matches"] is not True
            or not 0 <= click["stem_error"] < 2e-6 or click["hardware"] is not False
            or (proof / "Clicks/Quiet Interval.nest").read_bytes()[:8] != b"TRACKN05"):
        raise ValueError("Click repair, audition or delivery changed")
    for view in ["Located click", "Repaired input", "Second input"]:
        shutil.copy2(proof / "Clicks" / (view+".png"), proof / (view+".png"))
    reduced = report["noise_reduction"]
    if (reduced["version"] != 9 or reduced["rate"] != 48000 or reduced["source_frames"] != 96000
            or reduced["right_profile"] != [0, 14400] or reduced["depth_db"] != 15
            or reduced["linked"] != 2 or reduced["files"] != 3 or reduced["changed_left"] != 1
            or reduced["left_click"] != 45845 or reduced["tone_hz"] != 220
            or reduced["clean_sha256"] == reduced["source_sha256"] or reduced["frames"] != 240000
            or not 0 <= reduced["residual_error"] < 1e-6 or not 0 <= reduced["stem_error"] < 2e-6
            or reduced["monitor_matches"] is not True or reduced["stems"] != 3 or reduced["hardware"] is not False
            or (proof / "Noise/Room Light.nest").read_bytes()[:8] != b"TRACKN09"):
        raise ValueError("Noise profile, comparison, channel isolation or export changed")
    for view in ["Room tone", "Compare room noise", "Cleaned duet"]:
        shutil.copy2(proof / "Noise" / (view+".png"), proof / (view+".png"))
    buses = report["bus_mix"]
    if (buses["version"] != 10 or buses["rate"] != 48000 or buses["frames"] != 384000
            or buses["inputs"] != [48000, 44100] or buses["tempo"] != [96, 120] or buses["tracks"] != 4
            or buses["buses"] != 2 or buses["stems"] != 3 or buses["feeds"] != 5
            or not 0.02 < buses["peak"] < 0.90 or not 0 <= buses["stem_error"] < 2e-6
            or not buses["pre_bus_difference"] > 0.005 or buses["hardware"] is not False
            or buses["monitor_matches"] is not True
            or (proof / "Buses/Ribbon Choir.nest").read_bytes()[:8] != b"TRACKN10"):
        raise ValueError("Bus rehearsal, output choices or project version changed")
    for view in ["Route the voices", "Shared faders", "Tracks before buses"]:
        shutil.copy2(proof / "Buses" / (view+".png"), proof / (view+".png"))
    find = report["commands"]
    if (find["frames"] != 384000 or find["tempo"] != [96, 80] or find["pitches"] != [64, 64, 65, 67]
            or find["starts"] != [0, 120000, 240000] or find["shared"] != 2 or find["independent"] != 1
            or find["groups"] != 3 or find["parts"] != 6 or not 0 <= find["stem_error"] < 2e-6
            or find["dry_unchanged"] is not True or find["monitor_matches"] is not True
            or find["hardware"] is not False or (proof / "Find/Opening phrase.nest").read_bytes()[:8] != b"TRACKN03"):
        raise ValueError("The command search rehearsal or copy identity changed")
    for view in ["Find from blank", "Choose a copy", "Find an export"]:
        shutil.copy2(proof / "Find" / (view + ".png"), proof / (view + ".png"))
    motion = report["mix_automation"]
    expected = {"version": 11, "frames": 432000, "rate": 48000, "tempo": [96, 120], "transition_frame": 240000,
                "beat_copies": 4, "stems": 4, "feeds": 5, "groups": 7, "parts": 15, "pan_points": 8,
                "send_points": 10, "trim_points": 6}
    if (any(motion[key] != value for key, value in expected.items())
            or motion["hardware"] is not False or motion["monitor_matches"] is not True
            or not 0 <= motion["stem_error"] < 2e-6 or not 0.005 < motion["wet_peak"] < 1
            or not 0.04 < motion["peak"] < 0.89
            or (proof / "Motion/Side Street.nest").read_bytes()[:8] != b"TRACKN11"):
        raise ValueError("The beat-led rehearsal, routing or automation changed")
    for view in ["Pan the guide", "Delay on a word", "Automation in Mixer"]:
        shutil.copy2(proof / "Motion" / (view + ".png"), proof / (view + ".png"))
    kit = report["drum_grid"]
    expected = {"version": 2, "frames": 336000, "rate": 48000, "tempo": [96, 120], "swing": 60,
                "starts": [0, 120000, 240000], "groups": 3, "with_tails": 3, "parts": 14, "stems": 3,
                "linked": 2, "independent": 1, "midi_notes": 87, "midi_kits": 2}
    if (any(kit[key] != value for key, value in expected.items()) or kit["hardware"] is not False
            or kit["monitor_matches"] is not True or not 0 <= kit["stem_error"] < 2e-6
            or len(kit["separate_drums"]) != 6 or not 0.04 < kit["peak"] < 0.89
            or (proof / "Drums/Switchback.nest").read_bytes()[:8] != b"TRACKN02"):
        raise ValueError("The drum rehearsal lost its tempo, drums, mix or portable save")
    for view in ["Draw a beat", "Linked bars and fill", "Drum MIDI"]:
        shutil.copy2(proof / "Drums" / (view + ".png"), proof / (view + ".png"))
    edges = report["clip_edges"]
    expected = {"version": 2, "frames": 432000, "rate": 48000, "source_rate": 44100,
                "tempo_frames": [0, 120000, 216000, 336000], "voice_starts": [30000, 216000],
                "voice_lengths": [162000, 216000], "notes": 8, "stems": 4, "parts": 12, "groups": 6,
                "fades": [[15000, 12000], [15000, 24000], [48000, 0], [0, 0], [0, 24000]]}
    if (any(edges[k] != v for k, v in expected.items()) or edges["hardware"] is not False
            or edges["monitor_matches"] is not True or not 0 <= edges["stem_error"] < 2e-6
            or not 0.04 < edges["peak"] < 0.89):
        raise ValueError("The vocal edits lost their clip bounds, fades or backing")
    for view in ["Trim a phrase", "Vocal and beat", "Fade at playhead"]:
        shutil.copy2(proof / "Edges" / (view + ".png"), proof / (view + ".png"))
    passage = report["rehearsal"]
    expected = {"version": 12, "rate": 48000, "frames": 207809, "passes": 3, "start": 60075, "end": 267884,
                "beat_out": [276000, 300000, 276000], "clock_hz": [44100, 48000, 96000],
                "tempo_frames": [0, 120000, 216000, 336000], "recalled": 2, "simulated_takes": 2, "stems": 4}
    if (any(passage[k] != v for k, v in expected.items()) or passage["hardware"] is not False
            or passage["monitor_matches"] is not True or not 0 <= passage["rate_error"] < 1e-6
            or not 0 <= passage["stem_error"] < 2e-6 or passage["dry_sha256"] != edges["dry_sha256"]):
        raise ValueError("The rehearsal missed a marked range, its clock, a take or a stem")
    for view in ["Rehearse a transition", "Prepare another take", "Print the passage"]:
        shutil.copy2(proof / "Ranges" / (view + ".png"), proof / (view + ".png"))
    for view in ["Quiet start", "Check the guide in mono"]:
        shutil.copy2(proof / "Monitor" / (view + ".png"), proof / (view + ".png"))
    for view in ["Wired return", "Compare ten runs", "Place the guide"]:
        shutil.copy2(proof / "Timing" / (view + ".png"), proof / (view + ".png"))
    for view in ["Keep a vocal draft", "Choose a version", "Resume the vocal"]:
        shutil.copy2(proof / "Drafts" / (view + ".png"), proof / (view + ".png"))
    for view in RECORDING_VIEWS:
        shutil.copy2(proof / "Recording" / (view + ".png"), proof / (view + ".png"))
    if report["version"] != cli.tag:
        raise ValueError("Executable and package version disagree")
    if cli.test_evidence:
        (proof / "Tests.json").write_text(json.dumps(test_inventory(cli.tag, revision, exe, cli.log_directory),indent=2),encoding="utf-8")
        masters = verify_masters(proof, report)
        (proof / "Master.json").write_text(json.dumps(masters, indent=2), encoding="utf-8")
    if cli.screenshots:
        shots = root / "Screenshots"
        shots.mkdir()
        checklist = {
            "Choose devices": "Can you distinguish a Windows default from a specific input and headphones before confirming?",
            "Choose inputs": "Check the input pair order, with channel 2 on the left and channel 1 on the right.",
            "Listening output": "Can you change only the listening output while the monitor is muted, without checking a microphone?",
        }
        record = {"build":cli.tag, "commit":revision, "executable_sha256":checksum(exe),
                  "method":"Offscreen render of the packaged executable's egui draw commands. No desktop capture or audio device.",
                  "views":[]}
        for screen, review in checklist.items():
            name = "Tracknest-" + cli.tag + "-" + screen.replace(" ", "-") + "-offscreen.png"
            shutil.copy2(proof / (screen + ".png"), shots / name)
            record["views"].append({"file":name,"proof_source":screen+".png","review":review,"sha256":checksum(shots / name)})
        (shots / "Review.json").write_text(json.dumps(record,indent=2),encoding="utf-8")
        shutil.copy2(shots/"Review.json",proof/"Screenshots.json")
    examples = app / "Examples"
    examples.mkdir()
    expected_examples = {}
    for rel in ["Ode to Joy.nest", "Verses/Two verses.nest", "Sections/Lantern Steps.nest", "Stereo/Channel repair.nest", "Precision/Phrase balance.nest", "Repairs/Restored phrase.nest", "Automation/Tidal Lines.nest", "Recording/Two inputs.nest", "Recording/Placed pair.nest", "Comp/Two performances.nest", "Comp/Morning Signal.nest", "Punch/Morning Signal passes.nest", "Punch/Morning Signal punch.nest", "Time pitch/Answering Lines.nest", "Clicks/Quiet Interval.nest", "Noise/Room Light.nest", "Buses/Ribbon Choir.nest", "Find/Opening phrase.nest", "Motion/Side Street.nest", "Drums/Switchback.nest", "Edges/Window Seat.nest", "Ranges/Window Seat rehearsal.nest", "Timing/Between Lines.nest", "Drafts/Morning Signal drafts.nest"]:
        project = examples / Path(rel).name
        if project.name.casefold() in expected_examples:
            raise ValueError(f"Duplicate example filename: {project.name}")
        expected_examples[project.name.casefold()] = (project.name, checksum(proof / rel))
        shutil.copy2(proof / rel, project)
    with native_renderer(exe, cli.checkpoint):
        for name, expected in expected_examples.values():
            project = examples / name
            if checksum(project) != expected:
                raise ValueError("The staged example differs from its source")
            verify_open(exe, project)
            if checksum(project) != expected:
                raise ValueError("The launch check modified a sample")
    data = {"product":"Tracknest Studio","build":cli.tag,"commit":revision,
            "target":TARGET_TRIPLE,"compiler":run("rustc","--version"),
            "executable_sha256":checksum(exe), "packages":deps, "license_texts":licenses,
            "verification":report}
    (app / "Build.json").write_text(json.dumps(data, indent=2), encoding="utf-8")
    binary = root / f"Tracknest-Windows-x64-{cli.tag}.zip"
    source = root / f"Tracknest-source-{cli.tag}.zip"
    evidence = root / f"Tracknest-validation-{cli.tag}.zip"
    archive(app, binary)
    archive(proof, evidence)
    run("git", "archive", "--format=zip", "--prefix=Tracknest/", "--output="+str(source),
        "HEAD", "app", "core", "bank", "mixer", "packaging", "README.md", "CHANGELOG.md",
        "dev.ps1", ".gitignore", ".gitattributes", "AGENTS.md", "docs", ".githooks",
        ".github/workflows/checkpoint.yml")
    extracted.mkdir()
    for z in [binary, source, evidence]:
        with zipfile.ZipFile(z) as handle:
            if handle.testzip() is not None:
                raise ValueError("Corrupt zip")
            if z == binary:
                if any(Path(name).name.casefold() == "opengl32.dll" for name in handle.namelist()):
                    raise ValueError("A test renderer reached the Windows package")
                handle.extractall(extracted)
    installed = extracted / "Tracknest/Tracknest.exe"
    if checksum(installed) != checksum(TARGET):
        raise ValueError("Extracted executable does not match the build")
    if audit_icon(installed) != icons or checksum(installed.parent / "Tracknest.ico") != icons["ico_sha256"]:
        raise ValueError("The extracted executable or Shell icon differs from the staged build")
    subprocess.run([installed, "--verify", extracted/"Result"], check=True)
    installed_examples = sorted((extracted/"Tracknest/Examples").glob("*.nest"))
    expected_files = dict(expected_examples.values())
    extracted_files = {sample.name: checksum(sample) for sample in installed_examples}
    if extracted_files != expected_files:
        different = sorted(name for name in set(expected_files) | set(extracted_files)
                           if expected_files.get(name) != extracted_files.get(name))
        raise ValueError(f"Missing, unexpected or changed extracted examples: {different}")
    with native_renderer(installed, cli.checkpoint):
        for sample in installed_examples:
            before = checksum(sample)
            verify_open(installed, sample)
            if checksum(sample) != before or before != checksum(examples/sample.name):
                raise ValueError("The extracted example changed")
    renderer = RENDERER_SHA256 if os.environ.get("TRACKNEST_CI_OPENGL") else "Windows graphics"
    print("Native opens passed for", len(installed_examples), "staged and extracted projects using", renderer)
    if cli.test_evidence and verify_masters(extracted/"Result", report) != masters:
        raise ValueError("The extracted executable rendered a different master")
    if json.loads((extracted/"Result/report.json").read_text(encoding="utf-8")) != report:
        raise ValueError("The extracted application diverged from the staged build")
    hashes = "\n".join(checksum(f)+"  "+f.name for f in [binary, source, evidence])
    (root / "SHA256SUMS.txt").write_text(hashes+"\n",encoding="ascii")
    print("Validated deployed archives from commit",revision)
    print(hashes)


if __name__ == "__main__":
    main()
