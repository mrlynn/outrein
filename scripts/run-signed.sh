#!/bin/sh
# Cargo starts every program it built through this script (.cargo/config.toml).
# It signs the app with your own Apple certificate and then becomes the app.
#
# macOS remembers "Always Allow" on a saved key by who signed the app. A build
# without a certificate is a new app to macOS each time, so it asks for every
# key again. See docs/dev-signing.md.
#
# OUTREIN_DEV_SIGN=off            don't sign (a debugger can't attach to a signed app)
# OUTREIN_DEV_SIGN="Apple Dev…"   use this certificate: its name or its hash

app=$1
shift

say() { echo "signing: $*" >&2; }

# Certificates from Apple only. One you made yourself has no team, and without
# a team macOS goes by the build again. "Developer ID" is first because
# releases use it, so a build and a release share what you allowed.
find_certificate() {
  all=$(security find-identity -v -p codesigning 2>/dev/null)
  for kind in "Developer ID Application" "Apple Development"; do
    hash=$(printf '%s\n' "$all" | awk -v kind="\"$kind: " 'index($0, kind) { print $2; exit }')
    if [ -n "$hash" ]; then
      echo "$hash"
      return
    fi
  done
}

sign() {
  # Tests come through here too, and nobody is there to answer on CI.
  [ "$(basename "$app")" = outrein ] || return 0
  [ -z "$CI" ] || return 0
  [ "$OUTREIN_DEV_SIGN" != off ] || return 0

  certificate=${OUTREIN_DEV_SIGN:-$(find_certificate)}
  if [ -z "$certificate" ]; then
    say "no Apple certificate on this Mac, so macOS may ask for saved keys again after each build. See docs/dev-signing.md."
    return 0
  fi
  # The hardened runtime, as in a release: without it any program could load
  # itself into the app and read the keys that you allowed the app to read.
  if ! problem=$(codesign --force --sign "$certificate" \
    --identifier com.outrein.app \
    --options runtime \
    --entitlements "$(dirname "$0")/../src-tauri/Entitlements.plist" \
    --timestamp=none "$app" 2>&1); then
    say "it didn't work, so macOS may ask for saved keys again: $problem"
  fi
}

sign
exec "$app" "$@"
