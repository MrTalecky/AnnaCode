export function WorkspaceMark({ code = false }: { code?: boolean }) {
  return <svg className="workspace-mark" aria-hidden="true" width="24" height="24" viewBox="0 0 24 24" fill="none">
    <path d="M3.75 16.25v-9A2.5 2.5 0 0 1 6.25 4.75h11.5a2.5 2.5 0 0 1 2.5 2.5v9a2.5 2.5 0 0 1-2.5 2.5H6.25a2.5 2.5 0 0 1-2.5-2.5Z"
      fill="currentColor" fillOpacity=".08" stroke="currentColor" strokeOpacity=".44" strokeWidth="1.25" />
    {code
      ? <path d="m8 9 2.6 2.6L8 14.2m4.5.2h3.25" stroke="currentColor" strokeWidth="1.55" strokeLinecap="round" strokeLinejoin="round" />
      : <path d="M7.75 14.15v-1.6m2.8 1.6v-4.8m2.9 4.8v-3.1m2.8 3.1v-5.7" stroke="currentColor" strokeWidth="1.55" strokeLinecap="round" />}
    <circle cx="19.25" cy="5.25" r="2" fill="var(--workspace-mark-surface, var(--surface))" />
    <circle cx="19.25" cy="5.25" r="1.13" fill="currentColor" />
    <path d="M8.25 21h7.5" stroke="currentColor" strokeOpacity=".46" strokeWidth="1.25" strokeLinecap="round" />
  </svg>;
}
