#!/usr/bin/env python3
"""Cross-check the page's markup, script and stylesheet against each other.

The app builds its DOM in JavaScript and there is no browser automation here,
so nothing else notices when the three drift apart: an element id the script
reaches for and the page does not define, a class the script applies and the
stylesheet never styles, a custom property used but never declared. Each of
those is silent at load and wrong on screen.

Run: python3 scripts/check-markup.py
"""

import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
WEB = ROOT / "web"

# Classes that exist only so the script can find an element with
# querySelector. They are styled through element selectors, not by name.
SELECTOR_HOOKS = {
    "band-lo",
    "band-hi",
    "band-lo-out",
    "band-hi-out",
    "band-label",
    "picker-legend",
}

# Custom properties set on elements at runtime or by a tone class, so they are
# used without a matching declaration in :root. `from` and `span` place the
# selected interval on its rail and are written by the picker.
RUNTIME_PROPERTIES = {"tone", "wash", "track", "thumb", "grab", "at-lo", "at-hi"}

html = (WEB / "index.html").read_text()
js = (WEB / "app.js").read_text()
css = (WEB / "style.css").read_text()

failures = []


def check(ok, label, detail=""):
    print(f"  {'ok   ' if ok else 'FAIL '} {label}" + ("" if ok or not detail else f" -- {detail}"))
    if not ok:
        failures.append(label)


print("ids")
ids_js = set(re.findall(r"\$\('([a-z0-9-]+)'\)", js))
# `on` takes the id as a string too, so those lookups are checked alongside.
ids_js |= set(re.findall(r"\bon\('([a-z0-9-]+)', '", js))
ids_html = set(re.findall(r'id="([a-z0-9-]+)"', html))
ids_runtime = set(re.findall(r"\.id = '([a-z0-9-]+)'", js))
missing = sorted(ids_js - ids_html - ids_runtime)
check(not missing, "every id the script looks up exists", ", ".join(missing))

print("\nclasses")
used = set(re.findall(r"element\('[a-z]+', '([a-z0-9 -]+)'", js))
used |= set(re.findall(r"class: '([a-z0-9 -]+)'", js))
used |= set(re.findall(r'class="([a-z0-9 -]+)"', html))
flat = {c for group in used for c in group.split() if "$" not in c and "{" not in c}
styled = set(re.findall(r"\.([a-z][a-z0-9-]*)", css))
unstyled = sorted(flat - styled - SELECTOR_HOOKS)
check(not unstyled, "every class applied has a style", ", ".join(unstyled))

print("\ncustom properties")
declared = set(re.findall(r"^\s*--([a-z0-9-]+):", css, re.M))
referenced = set(re.findall(r"var\(--([a-z0-9-]+)", css))
undeclared = sorted(referenced - declared - RUNTIME_PROPERTIES)
check(not undeclared, "every property referenced is declared", ", ".join(undeclared))
unused = sorted(declared - referenced - RUNTIME_PROPERTIES)
check(not unused, "no property is declared and never used", ", ".join(unused))

print("\npanels")
shown = set(re.findall(r"show\('(panel-[a-z]+)'\)", js))
defined = set(re.findall(r'id="(panel-[a-z]+)"', html))
check(not (shown - defined), "every panel the script shows exists", ", ".join(sorted(shown - defined)))
orphans = sorted(defined - shown)
check(not orphans, "no panel is defined and never shown", ", ".join(orphans))

print("\nwasm bindings")
header = js.split("} from './pkg/")[0]
imported = set(re.findall(r"^\s{2}([a-zA-Z]+),$", header, re.M))
binding = (ROOT / "crates/wasm/src/lib.rs").read_text()
exported = set(re.findall(r"js_name = (\w+)", binding))
exported |= set(re.findall(r"#\[wasm_bindgen\]\npub fn (\w+)", binding))
unbound = sorted(imported - exported)
check(not unbound, "every imported binding is exported by the crate", ", ".join(unbound))

print("\nrelations")
# The six relation names cross the WebAssembly boundary as bare strings, and
# are written out independently on each side. The crate's spelling is pinned by
# the node smoke test and the page's by the diagram checker, but until this
# check neither tied one to the other, which is the only pair the running app
# depends on. A drift is silent rather than loud: every lookup in the page
# falls back to a value that reads as an answer, and the tone falls back to
# agreement, so a friend who rates you far higher would be shown as agreeing.
emitted = set(re.findall(r'Relation::\w+ => "(\w+)",', binding))
table = js.split("const GROUPS")[0]
listed = set(re.findall(r"^  (\w+):\s*\{\s*group:", table, re.M))
check(
    emitted and emitted == listed,
    "the page's relation table matches the names the crate emits",
    f"only in crate: {sorted(emitted - listed)}; only in page: {sorted(listed - emitted)}",
)

print("\ncurrencies")
# Same shape of invariant as the relations: the crate decides which currencies
# exist, because the axis bounds have to be plausible salaries in each, and the
# page holds a flag for each. A currency the crate offers and the page has no
# flag for renders as a bare code; one the page knows and the crate dropped is
# dead weight. Neither is loud.
offered = set(re.findall(r'Currency::\w+ => "([A-Z]{3})"', (ROOT / "crates/core/src/currency.rs").read_text()))
flagged = set(re.findall(r"^  ([A-Z]{3}): '", js, re.M))
check(
    offered and offered == flagged,
    "the page has a flag for every currency the crate offers",
    f"only in crate: {sorted(offered - flagged)}; only in page: {sorted(flagged - offered)}",
)

print("\nthe published id contract")
# Every id below has been served to a browser, and a browser keeps the page it
# was served. The entry page is the one file whose URL cannot carry a build
# tag, so a cached copy can be paired with a much newer script for as long as
# that copy survives, and the script can only find an element the cached page
# already had.
#
# Adding an id is therefore free and removing or renaming one is not: a rename
# reads as a removal to every page already out there, and passes every other
# check here because both files move together. So the set is pinned. Growing
# it is a line in this list; shrinking it is a decision about everyone holding
# an older page.
PUBLISHED_IDS = {
    "activity", "answer-heading", "answer-out", "answer-sub", "confirm-field",
    "data-clear", "data-copy", "data-dump", "data-panel", "data-summary",
    "error-home", "error-text", "how-heading", "lock-blurb", "lock-error",
    "lock-form", "lock-heading", "lock-note", "lock-now", "lock-stuck",
    "lock-stuck-copy", "lock-stuck-dump", "lock-stuck-erase",
    "lock-stuck-note", "main", "outcome", "outcome-body", "outcome-done",
    "outcome-title", "panel-answer", "panel-error", "panel-home", "panel-lock",
    "passphrase", "passphrase-again", "paste-box", "paste-go", "picker-theirs",
    "send-answer", "start-round", "starter", "tpl-picker", "unlock",
}

withdrawn = sorted(PUBLISHED_IDS - ids_html)
check(
    not withdrawn,
    "no id that has been published is gone",
    f"{', '.join(withdrawn)} -- a cached page still looks for these",
)

fresh = sorted(ids_html - PUBLISHED_IDS)
check(
    not fresh,
    "every id in the page is in the contract",
    f"{', '.join(fresh)} -- add to PUBLISHED_IDS, and keep the script tolerant of its absence",
)

print("\nbinding")
# A cached entry page can be paired with a newer script, because the page is
# the one file whose URL cannot carry a build tag and each file expires on its
# own timer. Binding straight to an element then throws while the module loads,
# on an element the older page never had, and the visitor gets a blank screen
# rather than a stale one. Going through `on` makes a missing element a no-op.
direct = re.findall(r"\$\('([a-z0-9-]+)'\)\.addEventListener", js)
check(
    not direct,
    "every listener is bound through `on`, so a missing element cannot throw",
    ", ".join(sorted(set(direct))),
)

print("\nencoding")
# Both files, not only the stylesheet: the page already spells its ellipsis,
# middot and non-breaking hyphen as entities, and an editor quietly pasting the
# character itself is the drift worth catching. The script is exempt, because
# the relation icons there are emoji on purpose.
non_ascii = [
    (path.name, i + 1)
    for path in (WEB / "style.css", WEB / "index.html")
    for i, line in enumerate(path.read_text().splitlines())
    if any(ord(character) > 127 for character in line)
]
check(not non_ascii, "the page and the stylesheet are plain ascii", str(non_ascii))

print()
if failures:
    print(f"{len(failures)} problem(s)")
    sys.exit(1)
print("markup, script and stylesheet agree")
