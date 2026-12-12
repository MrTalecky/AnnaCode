# Appearance, usage and updates

Open **Settings** from the account menu or press Cmd+, / Ctrl+,. Search for appearance, model connections, dictation and keyboard shortcuts. Under **Appearance**, choose Anna (default), Paper (warm) or Slate (cool). Keep your preferred light, dark or system mode. Choose **Match scheme** to use the built-in accent or pick a separate accent. If you previously used Aqua, choose Blue to keep a blue accent across all three schemes.

**Appearance → Chat font** changes messages and the composer. Appearance also controls the interface font, transcript width, contrast, theme and reduced motion. Update your local display name under **Profile**.

Use **Usage** to filter recorded requests by model and session type, compare daily or weekly totals and inspect reported token counts.

Use **Assistant** to set instructions, a writing profile for drafts in your voice, and workspace memory notes. Import adds Markdown or plain text to the editable notes. Enable **Use workspace memory** to include the notes when sending a regular chat or code request to your chosen model. Send a separate message such as “Remember: keep my work emails brief” to save a preference for work emails, personal emails, or work messages. The preference is used for matching drafts. A request to change one draft applies to that draft. You can edit all three scopes in **Settings → Assistant**. Incognito starts without shared instructions, writing preferences, or memory. Use the chat menu to assign a project directly or to create, move to, or leave a sidebar group.

Choose **Anna**, **Paper**, or **Slate** in Appearance. Light, Dark and System modes and your accent are separate choices. **Settings → Usage** shows local request and token totals with filters for model and session type.

## macOS updates

Open **Settings → Updates** to check manually. AnnaCode also checks at startup and periodically while open. When a new version is available, choose **Download and install**, then **Restart AnnaCode** when your chats have finished. Install the updater-enabled preview from the DMG once if your current copy predates this setting. Copy the app to a writable Applications folder before updating.

Release maintainers build the DMG and signed macOS updater archive together:

```sh
ANNACODE_SIGN_UPDATE=1 npm run desktop:dmg:local
```

Set `TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` through the release environment. The private key must match the public key in `src-tauri/tauri.conf.json`. Keep an encrypted backup outside the repository. This Mac stores the encrypted key at `~/Library/Application Support/AnnaCode Release/updater.key` and its password in Keychain under `dev.annacode.release.updater`.

Upload the DMG, checksum, and signed `.app.tar.gz` archive to the GitHub release for the same version. Generate the manifest with `node scripts/macos-update-manifest.mjs /path/to/AnnaCode.app.tar.gz > updates/macos.json`, verify the public archive URL, then push the manifest to `main`. This makes the version available to installed copies, including for GitHub prereleases. Updater signatures protect the package and version; Apple signing and notarization are separate release steps.

[![Appearance settings with Anna, Paper and Slate](https://annacode.dev/images/v0110/anna-appearance-light-preview.webp)](https://annacode.dev/images/v0110/anna-appearance-light-retina.png)
