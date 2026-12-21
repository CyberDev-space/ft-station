#!/usr/bin/env python3
"""The guards of the rules, each held by a test that fails without it.

scripts/guards.toml names the guards: the lines of code that keep a rule of the project, what takes
each of them away, and the tests that fail when it is gone. docs/invariants.md, on the developer's
machine only, is the map made of them.

  scripts/guards.py --check    the gate's step, which runs nothing: every guard is in its file
                               as written, exactly once, every test named for it exists, and so
                               does every test docs/invariants.md names, where it is
  scripts/guards.py [word...]  takes each guard away in turn, runs its tests and puts it back;
                               with words, only the guards of those rules and the ones whose
                               names have one of the words. 5-30 s a guard, a quarter of an hour
                               for all of them
  scripts/guards.py --list     the guards there are

A guard is away from its file while its tests run: not beside the gate, the bench or another
session at work in this tree. A run that was killed is undone by the next one, whatever it is
asked.

It needs Python 3.11. Exit: 0 as written, 1 a guard that no test holds or one caught that was
said to be left, 2 guards.toml or the map is wrong, 3 the bench or another run of this is at work.
"""

import os
import pathlib
import re
import shlex
import signal
import subprocess
import sys
import time

try:
    import tomllib
except ModuleNotFoundError:
    print(f"guards: Python 3.11 is needed, and this is {sys.version.split()[0]}", file=sys.stderr)
    sys.exit(2)

ROOT = pathlib.Path(__file__).resolve().parent.parent
GUARDS = ROOT / "scripts" / "guards.toml"
MAP = ROOT / "docs" / "invariants.md"
# A test as it is written: the attribute, whatever attributes follow it, the function.
TEST = re.compile(
    r"#\[(?:tokio::)?test\b[^\]]*\]\s*(?:#\[[^\]]*\]\s*)*(?:pub\s+)?(?:async\s+)?fn\s+(\w+)"
)
FAILED = re.compile(r"^test (\S+) \.\.\. FAILED", re.M)
# A test the map names: the package, then the function.
CITED = re.compile(r"`([a-z0-9-]+)::(\w+)`")


def wrong(said):
    """guards.toml or the map is not what this script reads."""
    for line in said:
        print(f"guards: {line}", file=sys.stderr)
    sys.exit(2)


def named_in(files):
    return {t for f in files for t in TEST.findall(f.read_text())}


def targets():
    """The test targets of the workspace's packages, each with the names of the tests in its
    files: `lib` for src/ but the program's main.rs, `bin` for that, a file of tests/ by its name."""
    found = {}
    for group in ("crates", "apps", "bench"):
        for manifest in sorted((ROOT / group).glob("*/Cargo.toml")):
            name = re.search(r'^name\s*=\s*"([^"]+)"', manifest.read_text(), re.M)
            if not name:
                continue
            root, own = manifest.parent, {}
            main = root / "src" / "main.rs"
            own["lib"] = named_in(p for p in sorted((root / "src").rglob("*.rs")) if p != main)
            own["bin"] = named_in([main] if main.is_file() else [])
            for test in sorted((root / "tests").glob("*.rs")):
                own[test.stem] = named_in([test, *sorted((root / "tests" / test.stem).rglob("*.rs"))])
            found[name[1]] = own
    return found


def suite_tests(command, tests):
    """The tests a suite's `cargo test` arguments run: `--lib`, `--bins`, `--test NAME`, or every
    target of the package when none is named."""
    words = shlex.split(command)
    package = words[words.index("-p") + 1] if "-p" in words[:-1] else None
    own = tests.get(package, {})
    chosen = []
    if "--lib" in words:
        chosen.append("lib")
    if "--bins" in words:
        chosen.append("bin")
    chosen += [words[i + 1] for i, w in enumerate(words[:-1]) if w == "--test"]
    return package, set().union(*(own.get(c, set()) for c in chosen or own))


def load():
    try:
        data = tomllib.loads(GUARDS.read_text())
    except (OSError, tomllib.TOMLDecodeError) as e:
        wrong([f"scripts/guards.toml: {e}"])
    return data.get("suites", {}), data.get("guard", [])


def faults(suites, guards, tests):
    """What is wrong with guards.toml and the map, in words; nothing when all is as written."""
    said = []
    names = set()
    for g in guards:
        name = g.get("breaks", "?")
        where = f"scripts/guards.toml, {name!r}"
        missing = [k for k in ("rule", "breaks", "file", "old", "new", "suite") if not isinstance(g.get(k), str)]
        if missing:
            said.append(f"{where}: no {', '.join(missing)}")
            continue
        if name in names:
            said.append(f"{where}: two guards of this name")
        names.add(name)
        path = ROOT / g["file"]
        if not path.is_file():
            said.append(f"{where}: no file {g['file']}")
        else:
            n = path.read_text().count(g["old"])
            if n != 1:
                said.append(
                    f"{where}: the guard is in {g['file']} {n} times, not once. The code changed:"
                    f" write `old` and `new` as it is now, and run scripts/guards.py {shlex.quote(name)}"
                )
        if g["old"] == g["new"]:
            said.append(f"{where}: `new` takes nothing away")
        if g["suite"] not in suites:
            said.append(f"{where}: no suite {g['suite']}")
            continue
        held, left = g.get("tests"), g.get("no_test")
        if (held is None) == (left is None) or held == [] or left == "":
            said.append(f"{where}: either `tests`, the tests that fail without it, or `no_test`, why none can")
        run = [suite_tests(c, tests) for c in suites[g["suite"]]]
        for test in held or []:
            if not any(test in names for _, names in run):
                said.append(f"{where}: no test {test} among those `{g['suite']}` runs")
    # The map is on the developer's machine only, which git ignores: elsewhere (CI) none is read.
    cited = []
    if MAP.exists():
        try:
            cited = CITED.findall(MAP.read_text())
        except OSError as e:
            said.append(f"docs/invariants.md: {e}")
    for package, test in cited:
        if package in tests and not any(test in names for names in tests[package].values()):
            said.append(f"docs/invariants.md: no test {test} in {package}")
        # A lint is written the same way (`clippy::unwrap_used`), and no group of lints has a
        # hyphen in its name; every package here has.
        elif package not in tests and "-" in package:
            said.append(f"docs/invariants.md: no package {package} (`{package}::{test}`)")
    return said


def git_dir():
    out = subprocess.run(
        ["git", "rev-parse", "--git-dir"], cwd=ROOT, capture_output=True, text=True, check=True
    )
    return (ROOT / out.stdout.strip()).resolve()


def alive(pid):
    try:
        os.kill(pid, 0)
    except ProcessLookupError:
        return False
    except PermissionError:
        pass
    return True


class Away:
    """A guard taken out of its file, and put back whatever happens: the file as it was is kept
    beside the repository's own files first, with the number of the process that took it, where
    the next run finds it if this one is killed."""

    def __init__(self):
        self.kept = git_dir() / "guards-undo"

    def undo(self):
        """Put back what a run that was killed left changed; a run under way is not to be
        undone, and nothing is to be checked or run beside it."""
        whose = self.kept / "file"
        if not whose.is_file():
            return
        pid, _, name = whose.read_text().partition("\n")
        if name and pid.isdigit() and int(pid) != os.getpid() and alive(int(pid)):
            print(
                f"guards: a run of the guards is under way (process {pid}), with a guard away from"
                f" {name}. Run this again when it ends.",
                file=sys.stderr,
            )
            sys.exit(3)
        # No name: the run was killed before it changed the file.
        if name:
            (ROOT / name).write_bytes((self.kept / "bytes").read_bytes())
            print(f"guards: a run was killed with a guard away: {name} is put back")
        self.forget()

    def forget(self):
        for name in ("file", "bytes"):
            (self.kept / name).unlink(missing_ok=True)

    def take(self, g):
        path = ROOT / g["file"]
        original = path.read_bytes()
        self.kept.mkdir(exist_ok=True)
        (self.kept / "bytes").write_bytes(original)
        (self.kept / "file").write_text(f"{os.getpid()}\n{g['file']}")
        path.write_text(original.decode().replace(g["old"], g["new"]))
        return path, original

    def put_back(self, path, original):
        path.write_bytes(original)
        self.forget()


def failing(commands):
    """The tests that fail now, by the last word of their names; or why they were not run."""
    failed = set()
    for command in commands:
        try:
            run = subprocess.run(
                ["cargo", "test", *shlex.split(command), "--locked", "--no-fail-fast"],
                cwd=ROOT,
                capture_output=True,
                text=True,
                timeout=1800,
                env={**os.environ, "CARGO_TERM_COLOR": "never"},
            )
        except subprocess.TimeoutExpired:
            return failed, f"cargo test {command} did not end in half an hour"
        out = run.stdout + run.stderr
        names = {n.rsplit("::", 1)[-1] for n in FAILED.findall(out)}
        if run.returncode != 0 and not names:
            errors = [line for line in out.splitlines() if line.startswith("error")]
            return failed, "it does not build without the guard: " + " | ".join(errors[:3])
        failed |= names
    return failed, None


def run(suites, guards, words):
    chosen = [g for g in guards if not words or g["rule"] in words or any(w in g["breaks"] for w in words)]
    if not chosen:
        wrong([f"no guard of {' '.join(words)}: scripts/guards.py --list names them"])
    bench = subprocess.run(["pgrep", "-x", "decode-bench|ap_qso|ap_false|ap_hunt"], capture_output=True)
    if bench.returncode == 0:
        print("guards: the bench is running. Run this again when it ends.", file=sys.stderr)
        sys.exit(3)
    away = Away()
    loose = 0
    for g in chosen:
        t0 = time.monotonic()
        path, original = away.take(g)
        try:
            failed, trouble = failing(suites[g["suite"]])
        finally:
            away.put_back(path, original)
        named = g.get("tests")
        if trouble:
            verdict, loose = f"NOT RUN  {trouble}", loose + 1
        elif named is None and failed:
            verdict, loose = "CAUGHT, though said to be left: by " + ", ".join(sorted(failed)), loose + 1
        elif named is None:
            verdict = "left    " + g["no_test"]
        elif not failed:
            verdict, loose = "LOOSE   no test fails without it", loose + 1
        elif not set(named) <= failed:
            others = ", ".join(sorted(failed))
            verdict, loose = f"LOOSE   {', '.join(sorted(set(named) - failed))} did not fail; these did: {others}", loose + 1
        else:
            more = len(failed) - len(named)
            verdict = "held    by " + ", ".join(named) + (f" and {more} more" if more else "")
        print(f"{g['rule']:>5}  {g['breaks']}: {verdict}  [{time.monotonic() - t0:.0f} s]", flush=True)
    print(f"guards: {len(chosen) - loose} of {len(chosen)} as written" + (f", {loose} NOT" if loose else ""))
    sys.exit(1 if loose else 0)


def main():
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(143))
    signal.signal(signal.SIGHUP, lambda *_: sys.exit(129))
    words = sys.argv[1:]
    if words in (["-h"], ["--help"]):
        print(__doc__.strip())
        return
    Away().undo()
    suites, guards = load()
    said = faults(suites, guards, targets())
    if said:
        wrong(said)
    if words == ["--list"]:
        for g in guards:
            print(f"{g['rule']:>5}  {g['breaks']}")
    elif words == ["--check"]:
        rules = sorted({g["rule"] for g in guards}, key=lambda r: (not r.isdigit(), int(r) if r.isdigit() else 0, r))
        left = sum("no_test" in g for g in guards)
        print(f"{len(guards)} guards ({', '.join(rules)}): {len(guards) - left} held by tests, {left} left with the reason said")
    else:
        run(suites, guards, words)


if __name__ == "__main__":
    main()
