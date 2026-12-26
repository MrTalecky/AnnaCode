---
title: GEPA and HALO experiments
---

In **Settings → Experiments**, inspect the demonstration or a previous run. The example uses an intentionally flawed instruction as the baseline. Its score measures nine [synthetic holdouts](https://github.com/MrTalecky/AnnaCode/blob/v0.1.44/evals/goal-retention/cases.jsonl) about revision changes and CI. It does not measure overall coding ability.

1. Save an OpenRouter key in model settings. Choose **Repeat test on Luna**. The Apple Silicon preview bundles Python, [GEPA](https://github.com/gepa-ai/gepa) and [HALO](https://github.com/context-labs/HALO).
2. Review what will be sent. Synthetic scenarios are the default. In a Code workspace with recorded events, optionally preview up to 40 event categories from this chat. Only those categories in sequence are included from chat. Text, command arguments, output, identifiers and filenames are excluded.
3. **Start paid run** sends data to GPT-6 Luna through OpenRouter. The local meter allows up to 96 requests of up to 2,500 output tokens each. Input lengths and rates vary. There is no fixed dollar cap. Closing Settings leaves the run in progress. Failed requests may incur charges. The report shows a total only when the provider supplies cost for every request.
4. HALO reviews traces. GEPA uses the analysis while optimizing an instruction on development cases. The Code runner then compares both instructions on the same nine held-out cases. Expand the comparison to review individual answers, errors and the proposed text. Run history lists the 20 most recent reports.
5. Only a new candidate from the latest run that matches every expected answer is eligible. Review it carefully before applying. It affects future requests in this Code chat for its current workspace. **Restore previous** restores a prior instruction. **Use default instruction** clears the override and its rollback history. Deleting the chat clears its override.

Reports and logs are stored under the app data directory in `optimization/runs`. They can include synthetic prompts, anonymous categories and model responses. Removing a chat does not delete these independent reports.
