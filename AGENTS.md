# AnnaCode implementation rules

For AnnaCode Desktop changes, use [$annacode-dev](docs/skills/annacode-dev/SKILL.md) from this checkout. Read [the constitution](CONSTITUTION.md) and [the requirements map](docs/requirements/index.md), then load only relevant rules with `python3 scripts/requirements.py REC AGT-003` (replace these examples). Product conflicts and exceptions go to the owner. Work on independent parts while a decision is open.

When shared behavior or requirement sources change, use $annacode-docs-sync from annacode-web/docs/skills/annacode-docs-sync to compare Desktop, Web, QA and course materials. Follow docs/requirements/index.md. Report missing checkouts and keep platform acceptance separate.

Before handoff, push or release, run [applicable checks](docs/quality/acceptance.md) and update evidence and [backlog](BACKLOG.md). The lead must request independent read-only `annacode-reviewer` review of the final change, including new files, with separate technical and [product verdicts](docs/quality/product-review.md). Supply the request, baseline, prior edits, graph coverage and checks. Fix confirmed issues, retest and have the reviewer recheck. If unavailable, identify the gap and perform a local review. Skip delegation for read-only work and never review a review recursively.

When the user links a component, plugin, or library for a feature, use that exact implementation in the production path. Obtain it from its official package or source registry, retain its license, and record the source. If it cannot be integrated, explain the concrete blocker and agree on a replacement with the user before substituting it. For unspecified controls, check dependencies already used in AnnaCode first.

Run a relevant test after each implementation iteration. Verify user-facing behavior through the normal entry point, including interactions between changed features.

On macOS, use `sh scripts/install-macos.sh --build-only` to build and verify the desktop bundle from this checkout. For prerequisites and the install command, see the [README](README.md#install-on-macos).
