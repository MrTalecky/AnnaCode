export type ModelBudget = { requests?: number; seconds?: number };
export type BudgetUsage = { remaining: number; limit: number };
export type BudgetPause = { reason: 'requests' | 'time'; next_step?: string | null };

export function budgetPrompt(prompt: string, budget?: ModelBudget) {
  if ((!budget?.requests && !budget?.seconds) || /^\s*\/budget(?:\s|$)/u.test(prompt)) return prompt;
  return `/budget ${[budget.requests, budget.seconds && `${budget.seconds}s`].filter(Boolean).join(' ')}\n${prompt.trim() || 'Review the attached files.'}`;
}

export function readBudget(prompt: string): ModelBudget | undefined {
  const match = /^\s*\/budget(?:[ \t]+(\d+))?(?:[ \t]+(\d+)s)?[ \t]*\r?\n/u.exec(prompt);
  if (!match || !(match[1] || match[2])) return undefined;
  return { requests: match[1] ? Number(match[1]) : undefined, seconds: match[2] ? Number(match[2]) : undefined };
}

export function pauseLabel(budget: ModelBudget, ru: boolean) {
  if (budget.requests) return ru ? 'Свои условия' : 'Custom conditions';
  const seconds = budget.seconds ?? 0;
  if (seconds % 60 === 0) return ru ? `Пауза через ${seconds / 60} мин` : `Pause after ${seconds / 60} min`;
  return ru ? `Пауза через ${seconds} с` : `Pause after ${seconds}s`;
}
