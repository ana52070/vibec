export type LoopRoute = { page: 'home'; tab?: 'graph'|'all'|'worktree' } | { page: 'issue'; issueId: number } | { page: 'pr'; prId: string } | { page: 'final'; issueId: number };
