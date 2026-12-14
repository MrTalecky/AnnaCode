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

## Evidence review in 0.1.22

Upgrade the private service as well as Desktop. Restart the server with the existing policy and database. Back up the database first. Older facts start as active. Clients using the ordinary list operation receive active records only. Use `{"op":"list","repo":"web","manage":true}` to include your own review queue, archive and previous evidence. Historical text is returned only to the author in this management view. Revocation still permanently deletes the fact and its history.

- **Use clean HEAD** fills in the current Git commit. Before including a pinned fact in a model request Desktop checks the working tree for tracked changes and compares the SHA, including the active Code worktree. For a different repository the client needs exactly one local mapping to that repository. Missing, ambiguous or dirty checkouts suppress pinned evidence on that device. Untracked files are ignored. Local checks do not modify team data.
- **Verify** asks the author to confirm the source. **Replace** saves corrected fields and keeps the previous evidence in history. **Archive** removes the fact from retrieval until explicitly restored. These operations require the original repository, author, current revision and publish permission. After a conflict refresh the list before trying again.
- Set the optional top-level policy property `"review_days": 28` to require review 28 days after publication, replacement or confirmation. The default is 0 (off). This is an age limit on evidence. It does not track readers or delete records. An age-only restriction ends if the administrator disables the policy.
- A change event makes the affected records unavailable to all model clients until reviewed. A new event invalidates a previously opened review form. Access, version, age and event state are checked at retrieval. Previously displayed replies remain visible.

### Sending change events

Use a separate user with a token digest as above. Example policy entry under `users`

```json
{"ci":{"org":"demo","teams":[],"repos":["web"],"sources":["cases"],"publish":[],"observe_only":true,"observe":["code","build","issue","test"]}}
```

A trusted CI job or tracker adapter sends a JSON POST to the same endpoint with that user's Bearer token. Example

```json
{"op":"observe","kind":"issue","repo":"web","product":"demo-suite","version":"21","source":"cases","reference":"TEST-1","value":"Closed","sequence":42}
```

Use the exact reference saved on the fact for issue and test events. Send a normalized status or a run ID plus result. For code (full lowercase commit SHA) and build (build ID), omit the reference. These signals apply to the entire repository within that source and product version. A matching SHA does not invalidate a pinned fact. The first observation is treated as a change. The service stores a digest of the value. Do not send logs or credentials.

Increase the integer sequence per organization, repository, version, source, kind and reference. Older events and identical retries are ignored. Reusing the same sequence with different data is rejected. Sending the same value again with a newer sequence advances the cursor without demanding another review. The server does not poll external systems. Without an event sender, only the configured age policy and local Git checks operate.

Management clients send `op` equal to `confirm` (also restores archived records) or `archive`, plus `repo`, `id`, `revision` and `confirm: true`. Replacement uses `update` with the full edited fact. See [the HTTP scenarios](test_service.py).
