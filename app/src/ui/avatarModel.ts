const AGENTS: Record<string, string> = {
  vibec: 'vibec',
  'claude-code': 'Claude Code', codex: 'Codex', 'gemini-cli': 'Gemini CLI', opencode: 'OpenCode',
  cline: 'Cline', openclaw: 'OpenClaw', 'qwen-code': 'Qwen Code', cursor: 'Cursor', antigravity: 'Antigravity',
};
export function commitIdentity(commit: {actor?:string;parents?:string[];subject?:string}, agent?:string|null) {
  const raw = commit.actor || agent || 'user';
  const actor = raw.trim().toLowerCase() === 'vibec' ? 'user' : raw;
  return {actor, label: actor === 'user' ? '你' : agentIdentity(actor).label};
}
export function gitUserDisplayName(author?: string | null, fallbackAuthor?: string | null, projectUserName?: string | null) {
  const pick = [author, fallbackAuthor].map(v => v?.trim() ?? '').find(v => v && v.toLowerCase() !== 'vibec') ?? '';
  const avatarName = pick || (projectUserName?.trim() ?? '');
  return { avatarName, displayName: avatarName || '你' };
}
export function agentIdentity(agent?: string | null) {
  const raw = agent?.trim() ?? '';
  const alias = raw.toLowerCase().replace(/[ _]+/g, '-');
  const id = ({claude:'claude-code', gemini:'gemini-cli', qwen:'qwen-code', 'open-code':'opencode'} as Record<string,string>)[alias] ?? alias;
  return {id, label: AGENTS[id] ?? (raw || 'AI'), icon: AGENTS[id] ? id : 'generic'};
}
export function userIdentity(name: string) {
  const normalized = name.trim() || '你';
  let hash = 2166136261;
  for (const c of normalized) hash = Math.imul(hash ^ c.codePointAt(0)!, 16777619) >>> 0;
  return {initial: Array.from(normalized)[0].toUpperCase(), background: `hsl(${hash % 360} 58% 36%)`};
}
export function validAvatar(value: string) {
  return value === '' || (/^data:image\/(png|jpeg|webp);base64,[A-Za-z\d+/]+={0,2}$/.test(value) && value.length <= 512 * 1024);
}
