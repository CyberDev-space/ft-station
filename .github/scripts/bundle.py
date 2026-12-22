#!/usr/bin/env python3
"""What a release puts beside the programs of one target, and the sources it gives with them.

  .github/scripts/bundle.py TARGET OUT_DIR

puts in OUT_DIR, for TARGET, one of the six of the release:

  cty.dat                       AD1C's Big CTY, the list of DXCC entities the program reads
  licenses/cty.dat.txt          its licence
  licenses/NotoSansJP.txt       the licence of the window's Japanese letters
  licenses/rust-crates.txt      the Rust crates built into the programs, with their licences

and for x86_64-pc-windows-msvc also Hamlib's library, the very files "Update Hamlib" installs, of
the release crates/fts-engine/src/hamlib_update.rs pins:

  libhamlib-4.dll, libusb-1.0.dll, libwinpthread-1.dll
  licenses/hamlib/              their licences, and where their sources are

  .github/scripts/bundle.py sources OUT_DIR

puts in OUT_DIR the sources of the two libraries under the LGPL among those, Hamlib and libusb,
which the release gives beside the programs.

Every file downloaded is checked by its SHA256 before it is used. Run from the repository after the
target's build, which has fetched the crates whose licences are read.
"""

import hashlib
import io
import json
import pathlib
import re
import subprocess
import sys
import urllib.request
import zipfile

ROOT = pathlib.Path(__file__).resolve().parents[2]
TARGETS = [
    "x86_64-unknown-linux-gnu",
    "aarch64-unknown-linux-gnu",
    "x86_64-pc-windows-msvc",
    "aarch64-pc-windows-msvc",
    "x86_64-apple-darwin",
    "aarch64-apple-darwin",
]
# Hamlib publishes no library for Windows on ARM.
HAMLIB_TARGET = "x86_64-pc-windows-msvc"
PROGRAMS = ("ft-station-desktop", "ft-station-web")

# Big CTY of 30 November 2026, VER20261130, by Jim Reisert, AD1C.
CTY_URL = "https://www.country-files.com/bigcty/download/2026/bigcty-20261130.zip"
CTY_ZIP = "bb9276287c5882e8388ba72b7dc5337a5fdaad38e2f83dd6b7f773b52027c979"
CTY_DAT = "8a965639f47286a58ef518c311f7c7fde8859ab473ae427c92cacb62813c2ca2"
# The licence of winpthreads, which libwinpthread-1.dll is, from MinGW-w64's repository.
WINPTHREADS_URL = (
    "https://raw.githubusercontent.com/mingw-w64/mingw-w64/0ed7805292c3e7e8ee6342b08c115be4276f3ffa/"
    "mingw-w64-libraries/winpthreads/COPYING"
)
WINPTHREADS = "63263614cdd29f2f93cba85e992f041b31f9fc7b4033692f31269489a8a1b177"
# The sources of the libraries under the LGPL. The libusb-1.0.dll of Hamlib's archive is the one
# of libusb's own release 1.0.24 for MinGW64, byte for byte, and its source is signed by
# Chris Dickens (98928A68DEC3549C96F865B04658AEE82B5E6442).
LIBUSB = "1.0.24"
LIBUSB_URL = f"https://github.com/libusb/libusb/releases/download/v{LIBUSB}/libusb-{LIBUSB}.tar.bz2"
LIBUSB_SOURCE = "7efd2685f7b327326dcfb85cee426d9b871fd70e22caa15bb68d595ce2a2b12a"
# Hamlib's source, beside the archive hamlib_update.rs pins, with its SHA256 as Hamlib's
# SHA256SUM-<version> gives it.
HAMLIB_SOURCE = "ae1fcf2dbc80ea0786ea8f047b09399c3f7737d1930442f61a031708ed33e88f"

LICENCE_NAMES = ("LICENSE", "LICENCE", "COPYING", "COPYRIGHT", "NOTICE", "UNLICENSE")


def fail(why):
    sys.exit(f"bundle: {why}")


def sha256(data):
    return hashlib.sha256(data).hexdigest()


def fetch(url, expected):
    with urllib.request.urlopen(url, timeout=120) as response:
        data = response.read()
    if sha256(data) != expected:
        fail(f"{url} has the SHA256 {sha256(data)}, not {expected}")
    return data


def member(archive, name, expected=None):
    try:
        data = archive.read(name)
    except KeyError:
        fail(f"no {name} in the archive")
    if expected and sha256(data) != expected:
        fail(f"{name} has the SHA256 {sha256(data)}, not {expected}")
    return data


def hamlib_release():
    """The release hamlib_update.rs pins: its version, archive, SHA256 and files."""
    source = (ROOT / "crates/fts-engine/src/hamlib_update.rs").read_text(encoding="utf-8")
    library = re.search(r'pub const LIBRARY: &str = "([^"]+)";', source)
    start = source.find("pub const HAMLIB: Release")
    if not library or start < 0:
        fail("hamlib_update.rs has no HAMLIB and LIBRARY to read")
    block = source[start : source.index("\n};", start)]
    head = re.search(
        r'version: "([^"]+)",\s*url: "([^"]+)",\s*sha256: "([0-9a-f]{64})",\s*files:', block
    )
    files = re.findall(r'name: (LIBRARY|"[^"]+"),.*?sha256: "([0-9a-f]{64})"', block, re.S)
    if not head or len(files) != 3:
        fail("HAMLIB in hamlib_update.rs is not laid out as this script reads it")
    names = [(library.group(1) if n == "LIBRARY" else n.strip('"'), s) for n, s in files]
    return head.group(1), head.group(2), head.group(3), names


def write(path, data):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(data)


def licence_files(package):
    """The licence texts a crate ships: at its root, those of its fonts, and for a crate of a git
    repository those at the repository's root."""
    root = pathlib.Path(package["manifest_path"]).parent
    found = []
    if package.get("license_file"):
        found.append(root / package["license_file"])
    places = [root]
    if package["source"].startswith("git+"):
        # The crate's folder within the checkout, up to the checkout itself.
        for parent in root.parents:
            places.append(parent)
            if (parent / ".git").exists() or parent.parent.name == "checkouts":
                break
    for place in places:
        for f in sorted(place.iterdir()):
            if f.is_file() and f.name.upper().startswith(LICENCE_NAMES) and f not in found:
                found.append(f)
        if found:
            break
    fonts = root / "fonts"
    if fonts.is_dir():
        found += sorted(f for f in fonts.iterdir() if f.suffix == ".txt")
    return found


def crates(target):
    """The crates of other authors built into the two programs for `target`: what they depend on
    to run, not what builds them (build scripts, procedural macros)."""
    out = subprocess.run(
        ["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", target],
        cwd=ROOT,
        check=True,
        capture_output=True,
        text=True,
    ).stdout
    meta = json.loads(out)
    packages = {p["id"]: p for p in meta["packages"]}
    nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
    macro = {i for i, p in packages.items() if any("proc-macro" in t["kind"] for t in p["targets"])}
    todo = [i for i, p in packages.items() if p["name"] in PROGRAMS and p["source"] is None]
    seen = set()
    while todo:
        i = todo.pop()
        if i in seen or i in macro:
            continue
        seen.add(i)
        todo += [d["pkg"] for d in nodes[i]["deps"] if any(k["kind"] is None for k in d["dep_kinds"])]
    chosen = [packages[i] for i in seen if packages[i]["source"] is not None]
    return sorted(chosen, key=lambda p: (p["name"], p["version"]))


def notices(target):
    """licenses/rust-crates.txt: each crate, its licence, and the texts it ships; a text given
    once is not given again."""
    lines = [
        "FT Station is built with these Rust crates. Each one is named with its version, its",
        "licence and where it comes from, and followed by the licence texts it ships. A text given",
        "once is not given again: a later crate names the one it is given with.",
        "",
    ]
    given = {}
    without = []
    for p in crates(target):
        lines.append("=" * 100)
        lines.append(f"{p['name']} {p['version']}: {p['license'] or 'no licence named'}")
        if p.get("repository"):
            lines.append(p["repository"])
        files = licence_files(p)
        if not files:
            without.append(p)
            lines.append("No licence text in the crate: see the end of this file.")
        for f in files:
            text = f.read_text(encoding="utf-8", errors="replace").strip()
            key = sha256(re.sub(r"\s+", " ", text).encode())
            if key in given:
                lines.append(f"{f.name}: the same text as {given[key]} above.")
            else:
                given[key] = f"{f.name} of {p['name']} {p['version']}"
                lines += ["", f"--- {f.name}", "", text, ""]
        lines.append("")
    if without:
        lines += ["=" * 100, "Crates that ship no licence text are under the standard licences their authors name:"]
        lines += [f"  {p['name']} {p['version']}: {p['license']}" for p in without]
        lines.append("The standard texts of those licences are at https://spdx.org/licenses/.")
    return "\n".join(lines) + "\n"


def hamlib_files(out):
    """Hamlib's DLLs, with their licences and where their sources are."""
    version, url, archive_sha, files = hamlib_release()
    archive = zipfile.ZipFile(io.BytesIO(fetch(url, archive_sha)))
    inside = f"hamlib-w64-{version}"
    for name, expected in files:
        write(out / name, member(archive, f"{inside}/bin/{name}", expected))
    licences = out / "licenses" / "hamlib"
    for name in ("LICENSE.txt", "COPYING.LIB.txt", "COPYING.txt"):
        write(licences / name, member(archive, f"{inside}/{name}"))
    write(licences / "winpthreads-COPYING.txt", fetch(WINPTHREADS_URL, WINPTHREADS))
    readme = (
        f"The DLLs beside the program are those of Hamlib {version} for 64-bit Windows, as Hamlib\n"
        f"publishes them ({url}), unchanged:\n\n"
        "- libhamlib-4.dll: Hamlib, LGPL-2.1 or later (LICENSE.txt, COPYING.LIB.txt).\n"
        f"- libusb-1.0.dll: libusb {LIBUSB}, LGPL-2.1 or later (COPYING.LIB.txt).\n"
        "- libwinpthread-1.dll: winpthreads of MinGW-w64, MIT and BSD (winpthreads-COPYING.txt).\n\n"
        "The sources of Hamlib and libusb are given with the release of FT Station these files came\n"
        f"with, as hamlib-{version}.tar.gz and libusb-{LIBUSB}.tar.bz2:\n"
        "https://github.com/CyberDev-space/ft-station/releases\n"
        "and by their own projects: https://github.com/Hamlib/Hamlib, https://github.com/libusb/libusb.\n"
        "That of winpthreads is at https://github.com/mingw-w64/mingw-w64.\n\n"
        "Any of these DLLs may be replaced by another build of the same library.\n"
    )
    write(licences / "README.txt", readme.encode())


def bundle(target, out):
    cty_zip = zipfile.ZipFile(io.BytesIO(fetch(CTY_URL, CTY_ZIP)))
    write(out / "cty.dat", member(cty_zip, "cty.dat", CTY_DAT))
    cty_licence = (
        "cty.dat: Big CTY of 30 November 2026 (VER20261130), the Amateur Radio Country Files by\n"
        "Jim Reisert, AD1C, https://www.country-files.com/. Its licence, as the archive gives it:\n\n"
    ).encode() + member(cty_zip, "copyright.txt")
    write(out / "licenses" / "cty.dat.txt", cty_licence)
    font = ROOT / "apps" / "ft-station-desktop" / "fonts" / "NotoSansJP-OFL.txt"
    write(out / "licenses" / "NotoSansJP.txt", font.read_bytes())
    write(out / "licenses" / "rust-crates.txt", notices(target).encode())
    if target == HAMLIB_TARGET:
        hamlib_files(out)
    print(f"{out}: {sum(1 for f in out.rglob('*') if f.is_file())} files for {target}")


def sources(out):
    version, url, _, _ = hamlib_release()
    hamlib = url.rsplit("/", 1)[0] + f"/hamlib-{version}.tar.gz"
    for source_url, expected in ((hamlib, HAMLIB_SOURCE), (LIBUSB_URL, LIBUSB_SOURCE)):
        path = out / source_url.rsplit("/", 1)[1]
        write(path, fetch(source_url, expected))
        print(path)


def main():
    if len(sys.argv) != 3 or sys.argv[1] not in [*TARGETS, "sources"]:
        fail("usage: bundle.py TARGET OUT_DIR | bundle.py sources OUT_DIR; TARGET: " + ", ".join(TARGETS))
    out = pathlib.Path(sys.argv[2])
    if sys.argv[1] == "sources":
        sources(out)
    else:
        bundle(sys.argv[1], out)


if __name__ == "__main__":
    main()
