export type ModelBudget = { requests: number; seconds?: number };
export type BudgetUsage = { remaining: number; limit: number };
export type BudgetPause = { reason: 'requests' | 'time'; next_step?: string | null };

export function budgetPrompt(prompt: string, budget?: ModelBudget) {
  if (!budget || /^\s*\/budget(?:\s|$)/u.test(prompt)) return prompt;
  return `/budget ${budget.requests}${budget.seconds ? ` ${budget.seconds}s` : ''}\n${prompt.trim() || 'Review the attached files.'}`;
}
