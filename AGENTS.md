# AnnieCode implementation rules

When the user links a component, plugin, or library for a feature, use that exact implementation in the production path. Obtain it from its official package or source registry, retain its license, and record the source. If it cannot be integrated, explain the concrete blocker and agree on a replacement with the user before substituting it. For unspecified controls, check dependencies already used in AnnieCode first.

Run a relevant test after each implementation iteration. Verify user-facing behavior through the normal entry point, including interactions between changed features.
