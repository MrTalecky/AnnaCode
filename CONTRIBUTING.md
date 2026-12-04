# Contributing to AnnieCode

Keep each commit focused on one change. Use a short imperative title that describes the behavior or area changed, for example `Refine conversation and personalization prompts`. Explain the reason for the change or important trade-offs in the body when the title needs context.

Review the staged diff and run relevant checks before pushing. Keep private notes, credentials and local test output outside the public history.

For prompt changes, update the corresponding rule and acceptance evidence in the [prompt audit](PROMPT-AUDIT.md).

## Verify a macOS release

Build from the commit you plan to release. Use the [source installer](README.md#from-source) on a fresh checkout. Run `npx playwright install chromium webkit`, then `npm run test:panels`. Run the [Rust tests](README.md#build-and-contribute).

Build a release DMG with a Developer ID Application certificate and Apple notarization credentials configured for Tauri. Use the architecture you have tested. [Tauri signing and notarization](https://v2.tauri.app/distribute/sign/macos/)

```sh
npm ci
CMAKE_POLICY_VERSION_MINIMUM=3.5 MACOSX_DEPLOYMENT_TARGET=11.0 \
  npm exec -- tauri build --bundles app,dmg --ci
```

Install the app from the DMG on a Mac with a fresh user account. Confirm that Gatekeeper allows launch, complete a model connection test, and open a project in Code. Publish the tested DMG and its SHA-256 checksum on GitHub Releases. List the tested macOS version and chip architecture in the release notes.
