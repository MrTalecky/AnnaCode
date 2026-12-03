import { createContext, useContext } from 'react';

export const ReducedWorkspaceMotion = createContext(false);
export function useWorkspaceReducedMotion() {
  return useContext(ReducedWorkspaceMotion);
}
