/** SVG 由 Codeg（Apache-2.0）提取，来源与许可证见 AgentIcons.tsx。 */
import type { CSSProperties, ComponentType } from 'react';
import vibecIcon from '../../src-tauri/icons/128x128.png';
import { agentIdentity } from './avatarModel';
import { ClineMonoIcon, OpenCodeMonoIcon, GeminiCliColorIcon, OpenClawColorIcon, CodexColorIcon, ClaudeCodeColorIcon, CursorMonoIcon, AntigravityMonoIcon } from './AgentIcons';
const icons: Record<string, ComponentType<{size?: number | string}>> = {
  codex: CodexColorIcon, 'claude-code': ClaudeCodeColorIcon, 'gemini-cli': GeminiCliColorIcon,
  opencode: OpenCodeMonoIcon, cline: ClineMonoIcon, openclaw: OpenClawColorIcon, cursor: CursorMonoIcon, antigravity: AntigravityMonoIcon,
};
export default function AgentAvatar({agent, size=32}: {agent?: string | null; size?: number}) {
  const identity = agentIdentity(agent), Icon = icons[identity.icon];
  return <span role="img" aria-label={identity.label} title={identity.label} className="ui-avatar ui-agent-avatar" style={{'--avatar-size': `${size}px`} as CSSProperties}>
    {identity.id === 'vibec' ? <img src={vibecIcon} alt=""/> : Icon ? <Icon size="100%"/> : identity.id === 'qwen-code' ? <svg viewBox="0 0 24 24" aria-hidden="true"><title>Qwen Code</title><rect width="24" height="24" rx="5" fill="var(--purple)"/><text x="12" y="17" textAnchor="middle" fill="var(--on-status)" fontSize="17" fontWeight="700">Q</text></svg> : <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.7" aria-hidden="true"><rect x="4" y="7" width="16" height="13" rx="4"/><path d="M12 7V3M8 16h8M8 11v2m8-2v2M1 12v5m22-5v5"/><circle cx="12" cy="3" r="1"/></svg>}
  </span>;
}
export function AgentIdentity({agent,size=24}: {agent?:string|null;size?:number}) {
  return <span className="ui-identity"><AgentAvatar agent={agent} size={size}/><span>{agentIdentity(agent).label}</span></span>;
}
