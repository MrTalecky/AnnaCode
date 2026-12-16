#!/bin/sh
set -eu

if [ -z "${APPLE_SIGNING_IDENTITY:-}" ]; then
  identities=$(security find-identity -v -p codesigning 2>/dev/null | awk '/"Apple Development:/ { print $2 }')
  case "$identities" in
    ""|*'
'*)
      echo 'Using an ad hoc signature. Set APPLE_SIGNING_IDENTITY to retain Keychain trust across builds.'
      APPLE_SIGNING_IDENTITY=-
      ;;
    *)
      APPLE_SIGNING_IDENTITY="$identities"
      ;;
  esac
fi

export APPLE_SIGNING_IDENTITY
if [ "${ANNACODE_SIGN_UPDATE:-}" = 1 ]; then
  : "${TAURI_SIGNING_PRIVATE_KEY:?Set the updater signing key or its path}"
  # Exercise both useful recovery and refusal to publish unsupported claims.
  # Do not expose updater credentials to the test processes.
  (
    unset TAURI_SIGNING_PRIVATE_KEY TAURI_SIGNING_PRIVATE_KEY_PASSWORD
    node test/web-diagnostics.mjs
    cargo test --locked -p harness-core --lib -- \
      web_repair_ repeated_missing_citation example_search_ discovery_tests \
      repairs_uncited_secondary_web_claim exhaustive_web_answer
  )
  set -- --config '{"bundle":{"createUpdaterArtifacts":true}}' "$@"
fi
exec tauri build --debug --bundles app,dmg --ci "$@"
