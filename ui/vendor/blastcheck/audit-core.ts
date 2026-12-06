import { runChecks } from "./runner.js";
import { verdict } from "./scorecard/verdict.js";
import type { Check, CheckContext, CheckResult } from "./types.js";

export { check as requiredChecksCheck } from "./checks/required-checks.js";
export { check as scopeAdhesionCheck } from "./checks/scope-adhesion.js";
export type {
  Check,
  CheckContext,
  CheckResult,
  Contract,
  DiffEntry,
  TrajectoryEvent,
} from "./types.js";

export type EvidenceOutcome = "pass" | "fail" | "unverified";
export type AuditVerdict = EvidenceOutcome | "warn";

/** Combine rules with outcomes already verified by the host, such as browser assertions. */
export function summarizeAudit(
  results: CheckResult[],
  thresholds: Record<string, number>,
  evidence: readonly EvidenceOutcome[] = [],
): AuditVerdict {
  const hasRules = results.some((result) => result.status !== "skipped");
  const ruleVerdict = hasRules ? verdict(results, thresholds) : "unverified";
  if (ruleVerdict === "fail" || evidence.includes("fail")) return "fail";
  if (ruleVerdict === "warn") return "warn";
  if (ruleVerdict === "pass" || evidence.includes("pass")) return "pass";
  return "unverified";
}

/** Evaluate supplied evidence. Collection, credentials and persistence belong to the host. */
export function evaluateAudit(context: CheckContext, checks: Check[]) {
  const evaluated = runChecks(checks, context);
  return {
    ...evaluated,
    verdict: summarizeAudit(evaluated.results, context.contract.thresholds),
  };
}
