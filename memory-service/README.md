# Shared project memory · preview

AnnaCode runs without this service. Local suggestions stay on the device until a user explicitly publishes a copy. A server-side personal fact is visible to the author and the service administrator. Use a local note for anything that should never reach the service.

## Pilot setup

Run Python 3.10+ on a trusted host. Keep the database and policy in a private directory outside the repository. Generate a different random token per person, deliver the token privately and put only its SHA-256 digest in the policy. Never reuse account identifiers for different people.

```sh
python3 -c 'import secrets,hashlib; t=secrets.token_urlsafe(32); print(t,hashlib.sha256(t.encode()).hexdigest())'
```

Example policy for two people and two folders in the same product version

```json
{
  "tokens": {"<digest A>":"alice","<digest B>":"bob"},
  "users": {
    "alice":{"org":"demo","teams":["qa"],"repos":["web","reports"],"sources":["cases"],"publish":["team/qa","organization/demo","project/demo-suite"]},
    "bob":{"org":"demo","teams":["qa"],"repos":["web","reports"],"sources":["cases"],"publish":[]}
  },
  "repositories":{"web":["demo-suite","21"],"reports":["demo-suite","21"]},
  "sources":{"cases":["demo-suite","21"]}
}
```

Run `python3 server.py /private/path/policy.json /private/path/memory.db 8765` from this directory. The server listens on loopback. For a network pilot put it behind an HTTPS reverse proxy with request limits. SQLite stores readable text. Restrict backups and file access. This preview has no hosted instance or enterprise directory sync.

On each Mac create `shared-memory.json` next to AnnaCode's `sessions.json` in the app data directory. Use canonical folder paths. Give the file mode 600 with `chmod 600 shared-memory.json`. Use the actual token on the client. HTTP is accepted only at 127.0.0.1.

```json
{"url":"http://127.0.0.1:8765/v1/memory","token":"<private token>","projects":{"/absolute/path/web":"web","/absolute/path/reports":"reports"}}
```

## Publish and retrieve

1. In Project settings → Memory, review local suggestions. Saving or editing a suggestion keeps it local. Reject suppresses the same content.
2. Select **New fact** or copy a local note. Choose an audience, source permission group, type and folder. Add a precise reference such as an issue ID or test run. Include the service, environment, commit and lines when known. Check the content for sensitive information before confirming. Pattern filters only catch some credential formats.
3. In another authorized repository ask about the same topic, or enter `/recall Reporting` to search by folder. The client matches words locally across permitted facts and forwards up to eight matches within 6,000 bytes to the selected model. The same rules apply to subagents. A model can omit or misinterpret evidence. Check the source before acting.
4. **Hide from chat** mutes the fact for one reader. Authors can edit or revoke from the originating repository. Changing audience or source requires a new publication. History records authors, dates and revisions. Revoking removes the active record and its revision metadata.

## Access and boundaries

POST JSON to `/v1/memory` with a Bearer token and a repo. The operations are `list`, `create`, `update`, `mute` and `revoke`. See [HTTP tests](test_service.py) for executable examples. List includes muted facts for management. Other clients must exclude muted facts from model input.

The server checks current author and reader membership, source grants and repository permissions on each request. Update the policy atomically when access changes. Remove tokens and user entries on departure. The administrator owns source grants and product/version mappings. The service does not check live issue tracker permissions or infer versions from a Git branch. Use distinct repository identifiers for incompatible releases. A reader must have access to both the current repository and the originating repository.

No transcript or search query is sent to this service. Authorized facts may reach the selected model provider. Changing permissions stops subsequent retrieval. Previously displayed answers, already sent prompts, reports and separately saved copies cannot be recalled. Refresh an open settings panel to recheck access. Disable automatic project memory to stop retrieval. Incognito sessions and background turns skip shared lookup.

Run `python3 -B -m unittest` in this directory. From the repository root run `cargo test --locked -p annacode --bin annacode -- two_desktops_recheck_live_policy --ignored` for the desktop client and loopback service.
