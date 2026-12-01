#!/usr/bin/env bash
#
# Everything the page needs from whatever serves it: the content types that
# make the browser accept each file, the policy headers, the no-store that
# stops a stale script being read as the current one, and the absence of any
# third-party reference.
#
# One server for all of it. Two scripts each starting their own was the same
# check twice.
set -u
cd "$(dirname "$0")/.." || exit 1

python3 scripts/serve.py --port 8791 > /tmp/bracket-http.log 2>&1 &
pid=$!
# Wait for the port to answer rather than sleeping a guess.
for _ in $(seq 1 40); do
  if curl -fsS -o /dev/null "http://127.0.0.1:8791/" 2>/dev/null; then break; fi
  sleep 0.25
done

fail=0

header_of() {  # path, header name
  curl -fsS -D - -o /dev/null "http://127.0.0.1:8791/$1" 2>/dev/null \
    | tr -d '\r' | awk -F': ' -v want="$2" 'tolower($1)==want{print $2}'
}

probe() {  # path, expected content-type fragment
  local label=${1:-/}
  local ctype csp cache
  ctype=$(header_of "$1" "content-type")
  csp=$(header_of "$1" "content-security-policy")
  cache=$(header_of "$1" "cache-control")

  if [ -z "$ctype" ]; then
    printf '  FAIL  %-34s did not load\n' "$label"; fail=1; return
  fi
  if printf '%s' "$ctype" | grep -qi "$2"; then
    printf '  ok    %-34s %s\n' "$label" "$ctype"
  else
    printf '  FAIL  %-34s got %s, wanted %s\n' "$label" "$ctype" "$2"; fail=1
  fi
  [ -n "$csp" ] || { printf '  FAIL  %-34s no CSP header\n' "$label"; fail=1; }
  printf '%s' "$cache" | grep -q "no-store" \
    || { printf '  FAIL  %-34s cache-control was "%s"\n' "$label" "$cache"; fail=1; }
}

echo "served responses, with their policy and cache headers"
probe ""                             "text/html"
probe "style.css"                    "text/css"
probe "app.js"                       "javascript"
probe "filing.js"                    "javascript"
probe "vault.js"                     "javascript"
probe "interval.js"                  "javascript"
probe "icon.svg"                     "image/svg+xml"
probe "favicon.ico"                  "image/"
probe "pkg/bracket_wasm.js"      "javascript"
probe "pkg/bracket_wasm_bg.wasm" "application/wasm"

echo
echo "the page fetches nothing off this origin"
# The distinction is between a request the page issues and a destination a
# reader can choose. A stylesheet, script, image or font from elsewhere is the
# first and must not appear. An `a href` is the second: following it is a
# navigation away, which discloses nothing about this page's state, since
# payloads live in the fragment and a browser keeps that out of a Referer.
#
# Both arms below remove what is allowed and then look at whatever is left.
# Removing rather than skipping the line is the whole point: an off-origin
# subresource that happens to share a line with something permitted must still
# be found, so the guard cannot rest on how the file is wrapped.
#
# Permitted in an asset: the W3C namespace URIs, which are identifiers rather
# than addresses. The SVG one appears both as an xmlns and in createElementNS,
# and no browser fetches either.
# Permitted in the page: the destination of a link, which a reader chooses to
# follow. Everything else is a request this origin would issue.
offenders=""
scan() {  # file, sed expression removing what is allowed
  local hits
  hits=$(sed -E "$2" "$1" | grep -nEi "https?://|//cdn|fonts\.|googleapis" || true)
  [ -n "$hits" ] && offenders="${offenders}    $1 $hits"$'\n'
  return 0
}

allowed_in_asset='s#https?://www\.w3\.org/(2000/svg|1999/xhtml|1999/xlink)##g'
for asset in web/style.css web/app.js web/filing.js web/vault.js web/interval.js web/icon.svg; do
  scan "$asset" "$allowed_in_asset"
done
scan web/index.html 's/<a[^>]*href="https?:\/\/[^"]*"/<a/gI'

if [ -n "$offenders" ]; then
  printf '%s' "$offenders"
  echo "  FAIL  an off-origin reference the page would fetch"; fail=1
else
  echo "  ok    nothing off-origin but the destinations of links"
fi

echo
echo "the page says where it came from and under what terms"
# Serving a compiled module hands someone object code, so the source it was
# built from and the licence it carries have to be reachable from the page.
for required in "github.com/Ignition/bracket" "gnu.org/licenses/gpl-3.0" "Gareth Lloyd"; do
  if grep -qF "$required" web/index.html; then
    printf '  ok    %s\n' "$required"
  else
    printf '  FAIL  %s is missing from the page\n' "$required"; fail=1
  fi
done

echo
echo "no inline script (the CSP forbids it)"
if grep -nE "<script[^>]*>[^<]" web/index.html | grep -v 'src='; then
  echo "  FAIL  inline script found"; fail=1
else
  echo "  ok    none"
fi

kill "$pid" 2>/dev/null
wait "$pid" 2>/dev/null
echo
echo "result: $([ $fail -eq 0 ] && echo 'all served checks passed' || echo 'FAILURES above')"
exit $fail
