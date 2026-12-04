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
exec tauri build --debug --bundles app,dmg --ci "$@"
