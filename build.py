#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
"""Build, check and serve Bracket.

    uv run build.py              build the browser module, then run every check
    uv run build.py serve        build if stale, then serve on 127.0.0.1:8787
    uv run build.py build        build the browser module only
    uv run build.py check        every check, without rebuilding
    uv run build.py check --fast skip the slow ones: cargo test, wasm bindings
    uv run build.py mutate       the sabotage suites on their own
    uv run build.py fmt          format and lint, fixing what can be fixed
    uv run build.py deploy       build, check, then list exactly what to upload
    uv run build.py deploy --stage dist   and copy that set into dist/

No third-party dependencies: uv is here for the pinned interpreter and the one
entry point, not for a dependency tree. Everything below shells out to the
toolchain that already exists.

Why a front door at all: the checks live in several languages because they test
things in several languages, and remembering which runner each needs, and that
the .mjs ones want a recent node, is friction that belongs in a script rather
than in your head.
"""

from __future__ import annotations

import argparse
import hashlib
import os
import pathlib
import re
import shutil
import subprocess
import sys
import time

ROOT = pathlib.Path(__file__).resolve().parent
WASM_OUT = ROOT / "web" / "pkg"
WASM_FILE = WASM_OUT / "bracket_wasm_bg.wasm"

# Build tools come from package.json, installed by `npm ci`, so the version
# that shaped a release is recorded in the lockfile rather than being whatever
# the machine happens to have. An old wasm-opt silently breaks the module.
TOOLS = ROOT / "node_modules" / ".bin"

# Chosen on measurement: -Oz is smaller on disk, -O2 compresses better and
# runs faster, and transfer plus execution is what a visitor pays.
WASM_OPT_FLAGS = ["-O2", "--strip-debug", "--strip-producers", "--strip-target-features"]

BOLD = "\033[1m"
DIM = "\033[2m"
RED = "\033[31m"
GREEN = "\033[32m"
OFF = "\033[0m"

if not sys.stdout.isatty() or os.environ.get("NO_COLOR"):
    BOLD = DIM = RED = GREEN = OFF = ""


def newest_node() -> str | None:
    """The newest node nvm has, else whatever is on PATH.

    The .mjs checks need a recent node, and a distribution's default is often
    older than the tooling they call accepts. Picking the newest installed is
    less surprising than asking the caller to remember.
    """
    versions = sorted(
        (pathlib.Path.home() / ".nvm" / "versions" / "node").glob("v*/bin/node"),
        key=lambda path: [int(part) for part in re.findall(r"\d+", path.parts[-3])],
    )
    if versions:
        return str(versions[-1])
    return shutil.which("node")


NODE = newest_node()


class Step:
    def __init__(self, label: str, command: list[str], *, slow: bool = False):
        self.label = label
        self.command = command
        self.slow = slow


def run(step: Step) -> tuple[bool, float, str]:
    started = time.monotonic()
    result = subprocess.run(
        step.command,
        cwd=ROOT,
        capture_output=True,
        text=True,
    )
    elapsed = time.monotonic() - started
    output = (result.stdout or "") + (result.stderr or "")
    return result.returncode == 0, elapsed, output


def run_all(steps: list[Step], *, fast: bool) -> int:
    chosen = [step for step in steps if not (fast and step.slow)]
    width = max(len(step.label) for step in chosen)
    failures: list[tuple[str, str]] = []

    for step in chosen:
        print(f"  {step.label.ljust(width)} ", end="", flush=True)
        ok, elapsed, output = run(step)
        if ok:
            print(f"{GREEN}ok{OFF} {DIM}{elapsed:5.1f}s{OFF}")
        else:
            print(f"{RED}FAIL{OFF} {DIM}{elapsed:5.1f}s{OFF}")
            failures.append((step.label, output))

    print()
    if not failures:
        print(f"{GREEN}{BOLD}all {len(chosen)} checks passed{OFF}")
        return 0

    for label, output in failures:
        print(f"{RED}{BOLD}--- {label} ---{OFF}")
        # The tail is where a test runner puts the verdict.
        lines = output.strip().splitlines()
        for line in lines[-40:]:
            print(f"  {line}")
        print()
    print(f"{RED}{BOLD}{len(failures)} of {len(chosen)} failed{OFF}")
    return 1


def wasm_is_stale() -> bool:
    if not WASM_FILE.exists():
        return True
    built = WASM_FILE.stat().st_mtime
    sources = [
        *(ROOT / "crates").rglob("*.rs"),
        *(ROOT / "crates").rglob("Cargo.toml"),
        ROOT / "Cargo.toml",
    ]
    return any(path.stat().st_mtime > built for path in sources if path.exists())


def build(force: bool = False) -> int:
    if not force and not wasm_is_stale():
        print(f"  {DIM}browser module is up to date{OFF}")
        return 0
    print(f"  {BOLD}building the browser module{OFF}")
    result = subprocess.run(
        [
            "wasm-pack",
            "build",
            "crates/wasm",
            "--target",
            "web",
            "--out-dir",
            "../../web/pkg",
            "--release",
        ],
        cwd=ROOT,
    )
    if result.returncode != 0:
        return result.returncode

    before = WASM_FILE.stat().st_size
    optimiser = TOOLS / "wasm-opt"
    if not optimiser.exists():
        # Serving and testing work on an unoptimised module, so a checkout
        # that has not run `npm ci` is still usable. Only `deploy` insists,
        # because that is the one that produces what a visitor downloads.
        print(f"{DIM}  not optimised: no {optimiser.relative_to(ROOT)} (run npm ci){OFF}")
        return 0
    # In place via a temporary, because wasm-opt will not read and write the
    # same path.
    optimised = WASM_FILE.with_suffix(".opt.wasm")
    result = subprocess.run(
        [str(optimiser), *WASM_OPT_FLAGS, str(WASM_FILE), "-o", str(optimised)],
        cwd=ROOT,
        capture_output=True,
        text=True,
    )
    if result.returncode != 0:
        print(f"{RED}  wasm-opt failed{OFF}\n{result.stderr[-600:]}")
        optimised.unlink(missing_ok=True)
        return result.returncode
    optimised.replace(WASM_FILE)

    after = WASM_FILE.stat().st_size
    saved = (1 - after / before) * 100
    print(
        f"  {DIM}{WASM_FILE.relative_to(ROOT)}  {after / 1024:.0f} KiB"
        f"  (wasm-opt took off {saved:.0f}%){OFF}"
    )
    return 0


def checks(fast: bool) -> list[Step]:
    node = NODE or "node"
    return [
        Step("cargo fmt", ["cargo", "fmt", "--all", "--check"]),
        Step("cargo clippy", ["cargo", "clippy", "--all-targets", "--", "-D", "warnings"]),
        Step("cargo test", ["cargo", "test", "--quiet"], slow=True),
        # The proofs by exhaustion, which are quadratic in the axis and so are
        # not part of every run. Slow, but they are the assurance the design
        # rests on, so CI spends the time on every push.
        Step("exhaustive proofs", ["cargo", "test", "--quiet", "--", "--ignored"], slow=True),
        # The Lean development, and an audit of what its theorems rest on. A
        # proof that compiles can still establish nothing, so the build alone
        # is not the check.
        Step("proof", ["bash", "scripts/check-proof.sh"], slow=True),
        Step("markup", [sys.executable, "scripts/check-markup.py"]),
        Step("diagrams", [node, "scripts/check-diagrams.mjs"]),
        Step("vault", [node, "--no-warnings", "scripts/check-vault.mjs"]),
        Step("filing", [node, "--no-warnings", "scripts/check-filing.mjs"]),
        Step("interval", [node, "--no-warnings", "scripts/check-interval.mjs"]),
        Step("wasm bindings", ["bash", "scripts/check-wasm.sh"], slow=True),
        Step("http", ["bash", "scripts/check-http.sh"]),
    ]


def mutations() -> list[Step]:
    return [
        Step("relation sabotage", ["bash", "scripts/mutation-test.sh"], slow=True),
        Step("bit-proof sabotage", ["bash", "scripts/mutation-test-crypto.sh"], slow=True),
    ]


def wanted(path: pathlib.Path) -> bool:
    """Does a browser ever ask for this file?

    wasm-pack writes web/pkg as an npm package, so it leaves behind a
    manifest, TypeScript declarations, a .gitignore and a copy of the
    licence. Nothing in the page requests any of them, and listing them
    would describe an upload that does not match what is actually served.

    Those two names are refused only inside that generated directory. Refusing
    them anywhere under web/ would mean a licence put there deliberately, to be
    served next to the module it covers, was dropped from the upload while
    every check stayed green.
    """
    if path.name.startswith("."):
        return False
    if path.name.endswith(".d.ts"):
        return False
    generated = path.parent == WASM_OUT
    return not (generated and path.name in {"package.json", "LICENSE"})


def minify(target: pathlib.Path) -> bool:
    """Compress the staged scripts, leaving web/ as the readable source.

    The page tells a visitor its source is the repository, so the repository
    keeps the version with the comments in it. What travels is smaller.
    """
    terser = TOOLS / "terser"
    if not terser.exists():
        print(f"{RED}  {terser.relative_to(ROOT)} is missing; run: npm ci{OFF}")
        return False

    scripts = sorted(target.rglob("*.js"))
    before = sum(path.stat().st_size for path in scripts)
    for path in scripts:
        result = subprocess.run(
            [str(terser), str(path), "--module", "--compress", "--mangle", "-o", str(path)],
            cwd=ROOT,
            capture_output=True,
            text=True,
        )
        if result.returncode != 0:
            print(f"{RED}  terser failed on {path.name}{OFF}\n{result.stderr[-600:]}")
            return False
    after = sum(path.stat().st_size for path in scripts)
    print(f"  {DIM}minified {len(scripts)} scripts, {before:,} -> {after:,} B{OFF}")
    return True


def stamp_references(target: pathlib.Path) -> str:
    """Give every subresource a URL that changes when the build changes.

    A static host caches each file on its own timer, so after a deployment a
    browser can hold a fresh page and a stale module at the same time. That
    mixture is the dangerous state: the page and the module disagree about a
    format and the failure surfaces as something unrelated. Tagging every
    reference with one hash of the whole build stops a fresh page loading a
    stale module, because a tagged URL is one the browser has never fetched
    and so cannot answer from its cache.

    It does not stop the converse. The host ignores the query, so a cached
    page revalidating its own assets is served whatever is current, and old
    markup can meet a new script. Everything the script binds to is therefore
    optional, which `on` in app.js is for.

    The page itself cannot be tagged, since its URL is the one people have, so
    it stays cacheable for as long as the host says. That bounds how stale a
    visitor can be. It also makes the tag a signal: a page that loads app.js
    without one was written before tagging existed and is coming from a cache
    no reload will shift, which is what `repairIfUntagged` acts on. The miss
    check below is what keeps that signal honest.
    """
    digest = hashlib.sha256()
    for path in sorted(target.rglob("*")):
        if path.is_file():
            digest.update(path.read_bytes())
    # The tools shape the output too, so a pinned-version bump has to move the
    # tag even when nothing in web/ changed.
    digest.update((ROOT / "package-lock.json").read_bytes())
    tag = digest.hexdigest()[:10]

    # Each entry is the file to rewrite, the text to find, and how many times
    # it must appear. A miss is an error rather than a silent no-op: a renamed
    # import that stopped being tagged is exactly the bug this prevents.
    rewrites = [
        ("index.html", 'href="style.css"', 1),
        ("index.html", 'href="icon.svg"', 1),
        ("index.html", 'href="favicon.ico"', 1),
        ("index.html", 'src="app.js"', 1),
        ("index.html", 'href="pkg/bracket_wasm.js"', 1),
        ("app.js", "'./pkg/bracket_wasm.js'", 1),
        ("app.js", "'./vault.js'", 1),
        ("app.js", "'./interval.js'", 1),
        ("app.js", "'./filing.js'", 1),
        ("pkg/bracket_wasm.js", "'bracket_wasm_bg.wasm'", 1),
    ]

    for name, needle, expected in rewrites:
        path = target / name
        text = path.read_text()
        found = text.count(needle)
        if found != expected:
            print(f"{RED}{name}: expected {expected} of {needle}, found {found}{OFF}")
            return ""
        quote = needle[-1]
        stamped = f"{needle[:-1]}?v={tag}{quote}"
        path.write_text(text.replace(needle, stamped, expected))

    # Nothing may reference a versioned asset without the tag, and every
    # tagged URL must name a file that was staged.
    for name in ("index.html", "app.js", "pkg/bracket_wasm.js"):
        text = (target / name).read_text()
        for url in re.findall(r"""['"]([^'"]*\?v=[0-9a-f]{10})['"]""", text):
            relative = url.split("?")[0].lstrip("./")
            candidate = target / relative
            if not candidate.exists():
                candidate = (target / name).parent / relative
            if not candidate.exists():
                print(f"{RED}{name} points at {url}, which was not staged{OFF}")
                return ""

    print(f"  {DIM}every subresource tagged ?v={tag}{OFF}")
    return tag


def describe_deployment(stage: str | None = None) -> int:
    """What a host has to serve, and what it has to get right.

    Only web/ is reachable from a browser. The Rust, the analysis and the
    checks never leave the repository, so a deployment is smaller than the
    project by a long way, and listing it is the simplest way to be sure
    nothing else is being shipped by accident.

    With a staging directory, the same list is copied there, so whatever
    publishes it uploads the set printed here rather than its own guess at
    which files matter.
    """
    web = ROOT / "web"
    files = sorted(path for path in web.rglob("*") if path.is_file() and wanted(path))
    if not files:
        print(f"{RED}web/ is empty; run build first{OFF}")
        return 1

    listing, root = files, web
    if stage is not None:
        target = pathlib.Path(stage)
        if target.is_absolute() is False:
            target = ROOT / target
        shutil.rmtree(target, ignore_errors=True)
        for path in files:
            destination = target / path.relative_to(web)
            destination.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(path, destination)
        if not stamp_references(target):
            return 1
        if not minify(target):
            return 1
        # Report what was staged, not what it was copied from: the sizes are
        # the point of this list, and minifying changed them.
        listing = sorted(path for path in target.rglob("*") if path.is_file())
        root = target
        print(f"  {DIM}staged {len(listing)} files in {target}{OFF}")

    width = max(len(str(path.relative_to(root))) for path in listing)
    total = 0
    print(f"\n{BOLD}upload{OFF}")
    for path in listing:
        size = path.stat().st_size
        total += size
        print(f"  {str(path.relative_to(root)).ljust(width)}  {size:>9,} B")
    print(f"  {'total'.ljust(width)}  {total:>9,} B")

    print(f"\n{BOLD}what the host must get right{OFF}")
    print("  serve .wasm as application/wasm, or the browser refuses to compile it")
    print("  serve over https, or crypto.subtle is unavailable and nothing unlocks")
    print(
        f"\n{DIM}  The page carries its own Content-Security-Policy in a meta tag, so a\n"
        "  host that cannot set headers still enforces it. Sending it as a header\n"
        "  too is stricter, and worth doing wherever the host allows it.\n"
        f"  Payloads ride in the URL fragment, so the host never receives one.{OFF}"
    )
    return 0


def require_tools(names: list[str]) -> int:
    missing = [name for name in names if shutil.which(name) is None]
    if missing:
        print(f"{RED}missing from PATH: {', '.join(missing)}{OFF}")
        return 1
    if NODE is None:
        print(f"{RED}no node found, and the .mjs checks need one{OFF}")
        return 1
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(
        description=__doc__,
        formatter_class=argparse.RawDescriptionHelpFormatter,
    )
    parser.add_argument(
        "task",
        nargs="?",
        default="all",
        choices=["all", "build", "check", "serve", "mutate", "fmt", "deploy"],
    )
    parser.add_argument("--fast", action="store_true", help="skip the slow suites")
    parser.add_argument("--port", type=int, default=8787)
    parser.add_argument(
        "--stage",
        metavar="DIR",
        help="with deploy: also copy the files to upload into DIR",
    )
    arguments = parser.parse_args()

    if arguments.task == "fmt":
        subprocess.run(["cargo", "fmt", "--all"], cwd=ROOT, check=False)
        return subprocess.run(
            ["cargo", "clippy", "--all-targets", "--fix", "--allow-dirty", "--allow-staged"],
            cwd=ROOT,
            check=False,
        ).returncode

    if arguments.task in {"all", "build", "serve", "deploy"}:
        if (code := require_tools(["cargo", "wasm-pack"])) != 0:
            return code
        if (code := build(force=arguments.task == "build")) != 0:
            return code
        if arguments.task == "build":
            return 0

    if arguments.task == "deploy":
        for tool in ("wasm-opt", "terser"):
            if not (TOOLS / tool).exists():
                print(f"{RED}{(TOOLS / tool).relative_to(ROOT)} is missing; run: npm ci{OFF}")
                return 1
        if (code := run_all(checks(arguments.fast), fast=arguments.fast)) != 0:
            return code
        return describe_deployment(arguments.stage)

    if arguments.task == "serve":
        print(f"  {BOLD}serving{OFF} http://127.0.0.1:{arguments.port}/")
        return subprocess.run(
            [sys.executable, "scripts/serve.py", "--port", str(arguments.port)],
            cwd=ROOT,
            check=False,
        ).returncode

    if arguments.task == "mutate":
        print(f"{BOLD}sabotage suites{OFF}  {DIM}each breaks the code and requires a failure{OFF}")
        return run_all(mutations(), fast=False)

    if (code := require_tools(["cargo"])) != 0:
        return code

    label = "checks" + (" (fast)" if arguments.fast else "")
    print(f"{BOLD}{label}{OFF}")
    return run_all(checks(arguments.fast), fast=arguments.fast)


if __name__ == "__main__":
    try:
        sys.exit(main())
    except KeyboardInterrupt:
        sys.exit(130)
