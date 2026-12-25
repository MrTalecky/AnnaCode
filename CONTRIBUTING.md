# Contributing to AnnaCode

Keep each commit focused on one change. Use a short imperative title that describes the behavior or area changed, for example `Refine conversation and personalization prompts`. Explain the reason for the change or important trade-offs in the body when the title needs context.

Review the staged diff and run relevant checks before pushing. Keep private notes, credentials and local test output outside the public history.

For prompt changes, update the corresponding rule and acceptance evidence in the [prompt audit](PROMPT-AUDIT.md).

## Check the user outcome

Follow [the development skill](docs/skills/annacode-dev/SKILL.md) in this checkout. See [the requirements map](docs/requirements/index.md) and [product review](docs/quality/product-review.md). Run `python3 scripts/requirements.py` and `python3 -B test/requirements_test.py` with Python 3.9 or later. These check the map, not the application. For local Codex discovery copy `docs/skills/annacode-dev` into your skills directory if absent. Keep the checkout version authoritative when switching branches.

## Verify an approved change on macOS

Commit the approved changes on the branch that contains the full set of work under test. Run `sh scripts/package-qa-macos.sh` from that checkout. Each package gets a new QA version with the build time and commit SHA, uses its own app profile, and records the exact bundle in `/private/tmp/annacode-latest-qa/latest.json`. Use that bundle for subsequent checks. A test of the updater starts on the preceding version in a separate profile and finishes on the latest version.

After the new QA build is verified, remove superseded QA bundles and their caches only when neither the app nor its managed command worker is running. Keep the working application and its profile out of the QA cleanup.

## Verify a macOS release

Build from the commit you plan to release. Use the [source installer](README.md#from-source) on a fresh checkout. Run `npx playwright install chromium webkit`, then `npm run test:panels`. Run the [Rust tests](README.md#build-and-contribute).

Build a release DMG with a Developer ID Application certificate and Apple notarization credentials configured for Tauri. Use the architecture you have tested. [Tauri signing and notarization](https://v2.tauri.app/distribute/sign/macos/)

```sh
npm ci
CMAKE_POLICY_VERSION_MINIMUM=3.5 MACOSX_DEPLOYMENT_TARGET=11.0 \
  npm exec -- tauri build --bundles app,dmg --ci
```

Install the app from the DMG on a Mac with a fresh user account. Confirm that Gatekeeper allows launch, complete a model connection test, and open a project in Code. Publish the tested DMG and its SHA-256 checksum on GitHub Releases. List the tested macOS version and chip architecture in the release notes.
