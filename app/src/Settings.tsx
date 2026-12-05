import { useEffect, useState, type ReactNode } from 'react';
import { api, inTauri, launcher, type Tools } from './api';
import TitleBar, { Icon } from './TitleBar';
import { DEFAULTS, resetSettings, updateSetting, useSettings, type Settings as Values } from './settings';

const groups = [
  ['appearance', '外观', Icon.home], ['editor', '编辑器', Icon.doc], ['files', '文件', Icon.left],
  ['canvas', '画布', Icon.branch], ['prompt', '提示词', Icon.diff], ['general', '常规', Icon.settings], ['about', '关于', Icon.commit],
] as const;
type Item = { key: keyof Values; title: string; desc: string; options?: [string | number, string][]; min?: number; max?: number; multiline?: boolean; hint?: string };
const items: Item[] = [
  { key: 'appearance.theme', title: '主题', desc: '选择界面的明暗风格。', options: [['light','浅色'],['dark','深色'],['system','跟随系统']] },
  { key: 'appearance.zoom', title: '界面缩放', desc: '调整整个窗口的显示比例。', min:80, max:150, hint:'Ctrl+= 放大 · Ctrl+- 缩小 · Ctrl+0 重置' },
  { key: 'appearance.uiFontSize', title: '界面字号', desc: '调整界面文字大小，单位为像素。', min:12, max:16 },
  { key: 'editor.fontFamily', title: '字体', desc: '使用本机已安装字体，支持逗号分隔的字体栈。' },
  { key: 'editor.fontSize', title: '字号', desc: '调整源码文字大小，单位为像素。', min:8, max:40 },
  { key: 'editor.tabSize', title: 'Tab 宽度', desc: '设置制表符的显示宽度与缩进宽度。', options:[[2,'2 个空格'],[4,'4 个空格'],[8,'8 个空格']] },
  { key: 'editor.wordWrap', title: '自动换行', desc: '将长行折叠到编辑器可见宽度内。' },
  { key: 'editor.showAnnotations', title: '显示白话说明', desc: '在函数上方显示白话说明，并启用说明悬浮提示。' },
  { key: 'editor.showGitGutter', title: '显示 git 行标记', desc: '在行号旁标记新增、修改和删除位置。' },
  { key: 'editor.highlightActiveLine', title: '高亮当前行', desc: '强调光标所在行及其行号。' },
  { key: 'editor.autoSave', title: '自动保存', desc: '自动保存复用编辑器的磁盘冲突检查。', options:[['off','关闭'],['blur','失焦时'],['afterDelay','延迟 1 秒']] },
  { key: 'files.encoding', title: '默认编码', desc: '保存默认编码偏好，供文件读写模块使用。', options:[['auto','自动识别'],['utf8','UTF-8'],['gbk','GBK']] },
  { key: 'files.exclude', title: '额外排除目录', desc: '每行一个工程相对目录前缀，资源管理器和快速打开即时过滤。', multiline:true, hint:'例如：build 或 src/vendor' },
  { key: 'canvas.cardsPerLane', title: '每条泳道最多卡片数', desc: '设置折叠泳道的常规卡片数量；线程入口和固定卡片优先保留。', min:3, max:8 },
  { key: 'canvas.lanesPerRow', title: '每行泳道数', desc: '超过此数量的线程排列到下一行。', min:3, max:8 },
  { key: 'canvas.detail', title: '默认展开卡片细节', desc: '显示白话步骤与完整备注。' },
  { key: 'prompt.extra', title: '附加要求', desc: '追加到复制给 harness 的提示词末尾。', multiline:true },
  { key: 'prompt.includeSkillPath', title: '包含 SKILL.md 路径', desc: '在提示词开头附上工程内的 vibec 工作规则路径。' },
  { key: 'general.showLauncherOnClose', title: '关闭最后一个工程窗口时显示启动器', desc: '便于继续选择其他工程。' },
  { key: 'general.restoreTabs', title: '重新打开工程时恢复文件标签', desc: '保存标签恢复偏好，供工程标签恢复功能使用。' },
];
function NumberSetting({ item, value, onChange }: { item: Item; value: number; onChange: (value: number) => void }) {
  const [draft, setDraft] = useState(String(value));
  useEffect(() => setDraft(String(value)), [value]);
  return <input type="number" aria-label={item.title} min={item.min} max={item.max} value={draft}
    onBlur={() => setDraft(String(value))}
    onChange={e => {
      setDraft(e.target.value);
      const n = e.target.valueAsNumber;
      if (Number.isInteger(n) && n >= item.min! && n <= item.max!) onChange(n);
    }} />;
}
export default function Settings() {
  const settings = useSettings();
  const [group, setGroup] = useState('appearance');
  const [error, setError] = useState('');
  const [info, setInfo] = useState<{ version: string; directory: string }>();
  const [tools, setTools] = useState<Tools>();
  const [confirmReset, setConfirmReset] = useState(false);
  useEffect(() => { Promise.all([api.settingsInfo(), launcher.tools()]).then(([i,t]) => { setInfo(i); setTools(t); }).catch(e => setError(String(e))); }, []);
  const run = (task: Promise<void>) => { setError(''); void task.catch(e => setError(String(e))); };
  const set = (key: keyof Values, value: Values[keyof Values]) => run(updateSetting(key, value));
  const card = (title: string, description: string, controls: ReactNode, key: string, hint?: string) => <section className="set-card" key={key}>
    <h2><span className="set-icon">{groups.find(g => g[0] === group)![2]}</span>{title}</h2>
    <p>{description}</p>{controls}{hint && <small>{hint}</small>}
  </section>;
  return <div className="set-window">
    <TitleBar noMax><strong className="set-title" data-tauri-drag-region>设置</strong></TitleBar>
    <div className="set-layout"><nav className="set-nav" aria-label="设置分类"><small>偏好设置</small>{groups.map(([id,name,icon]) => <button key={id} className={group === id ? 'set-selected' : ''} aria-current={group === id ? 'page' : undefined} onClick={() => setGroup(id)}><span className="set-icon">{icon}</span>{name}</button>)}</nav>
    <main className="set-content" key={group}><div className="set-heading"><h1>{groups.find(g => g[0] === group)![1]}</h1><span>即时生效 · 自动保存</span></div>
      {error && <div className="set-error" role="alert">{error}</div>}
      {items.filter(item => item.key.startsWith(group + '.')).map(item => {
        const value = settings[item.key];
        let control: ReactNode;
        if (item.options) control = <select aria-label={item.title} value={String(value)} onChange={e => set(item.key, typeof value === 'number' ? Number(e.target.value) : e.target.value)}>{item.options.map(([v,label]) => <option key={v} value={v}>{label}</option>)}</select>;
        else if (typeof value === 'boolean') control = <button className="set-switch" role="switch" aria-label={item.title} aria-checked={value} onClick={() => set(item.key, !value)}><i /></button>;
        else if (typeof value === 'number') control = <NumberSetting item={item} value={value} onChange={n => set(item.key,n)} />;
        else if (item.multiline) control = <textarea aria-label={item.title} rows={5} value={value} onChange={e => set(item.key,e.target.value)} />;
        else control = <input className="set-text" aria-label={item.title} value={value} onChange={e => set(item.key,e.target.value)} />;
        return card(item.title,item.desc,control,item.key,item.hint ?? (typeof value === 'number' ? `当前值：${value}${item.key === 'appearance.zoom' ? '%' : ''}` : undefined));
      })}
      {group === 'about' && <>
        {card('vibec', '用画布读懂工程代码。', <dl><dt>版本</dt><dd>{info?.version ?? '读取中…'}</dd><dt>CLI 路径</dt><dd>{tools?.cliDir ?? '未找到'}</dd><dt>PATH</dt><dd>{tools?.cliOnPath ? '已加入' : '未加入'}</dd><dt>设置目录</dt><dd>{info?.directory}</dd></dl>, 'version')}
        {card('设置文件', '全局偏好保存在应用配置目录的 settings.json。', <button disabled={!inTauri} onClick={() => run(api.openSettingsDirectory())}>打开设置文件所在目录</button>, 'directory')}
        {card('恢复默认值', '将全部偏好恢复为初始值，所有窗口同步更新。', confirmReset ? <div className="set-confirm" role="alertdialog" aria-label="恢复全部默认设置"><p>确认恢复全部默认设置？</p><button onClick={() => { run(resetSettings()); setConfirmReset(false); }}>确认恢复</button><button onClick={() => setConfirmReset(false)}>取消</button></div> : <button onClick={() => setConfirmReset(true)}>恢复全部默认设置</button>, 'reset')}
      </>}
      <span className="set-foot">vibec · {Object.keys(DEFAULTS).length} 项偏好设置</span>
    </main></div>
  </div>;
}
