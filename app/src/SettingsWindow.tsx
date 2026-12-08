import { ACCENT_SWATCHES, normalizeAccent } from './themeModel';
import UserAvatar, { prepareAvatar } from './ui/UserAvatar';
import { useEffect, useState, type ReactNode } from 'react';
import { api, inTauri, launcher, type Tools } from './api';
import TitleBar, { Icon } from './TitleBar';
import AiSettings from './AiSettings';
import { Segmented, SettingInput, SettingTextarea, Switch } from './ui/SettingControls';
import { ZOOM_LEVELS, resetSettings, updateSetting, useSettings, type Settings as Values } from './settings';

const groups = [
  ['appearance', '外观', Icon.palette], ['editor', '编辑器', Icon.code], ['files', '文件', Icon.folder],
  ['canvas', '画布', Icon.grid], ['prompt', '提示词', Icon.chat], ['ai', 'AI 模型', Icon.chat], ['terminal', '终端', Icon.terminal], ['general', '常规', Icon.sliders], ['about', '关于', Icon.info],
] as const;
type Item = { key: keyof Values; title: string; desc: string; icon: ReactNode; segmented?: boolean; options?: [string | number, string][]; min?: number; max?: number; multiline?: boolean; hint?: string };
const items: Item[] = [
  { key: 'appearance.theme', segmented: true, icon: Icon.sun, title: '主题', desc: '选择界面的明暗风格。', options: [['light','白灰（默认）'],['dark','深色'],['warm','暖米'],['contrast','高对比'],['system','跟随系统']] },
  { key: 'appearance.zoom', icon: Icon.zoom, title: '界面缩放', desc: '调整整个窗口的显示比例。', options: ZOOM_LEVELS.map(n => [n, n === 100 ? '100%（默认）' : `${n}%`]), hint:'Ctrl+= 放大 · Ctrl+- 缩小 · Ctrl+0 重置' },
  { key: 'appearance.uiFontSize', icon: Icon.textSize, title: '界面字号', desc: '调整界面文字大小，单位为像素。', min:12, max:16 },
  { key: 'editor.fontFamily', icon: Icon.font, title: '字体', desc: '使用本机已安装字体，支持逗号分隔的字体栈。' },
  { key: 'editor.fontSize', icon: Icon.codeSize, title: '字号', desc: '调整源码文字大小，单位为像素。', min:8, max:40 },
  { key: 'editor.tabSize', segmented: true, icon: Icon.indent, title: 'Tab 宽度', desc: '设置制表符的显示宽度与缩进宽度。', options:[[2,'2 个空格'],[4,'4 个空格'],[8,'8 个空格']] },
  { key: 'editor.wordWrap', icon: Icon.wrap, title: '自动换行', desc: '将长行折叠到编辑器可见宽度内。' },
  { key: 'editor.showAnnotations', icon: Icon.annotation, title: '显示白话说明', desc: '在函数上方显示白话说明，并启用说明悬浮提示。' },
  { key: 'editor.showGitGutter', icon: Icon.branch, title: '显示 git 行标记', desc: '在行号旁标记新增、修改和删除位置。' },
  { key: 'editor.highlightActiveLine', icon: Icon.activeLine, title: '高亮当前行', desc: '强调光标所在行及其行号。' },
  { key: 'editor.autoSave', segmented: true, icon: Icon.save, title: '自动保存', desc: '自动保存复用编辑器的磁盘冲突检查。', options:[['off','关闭'],['blur','失焦时'],['afterDelay','延迟 1 秒']] },
  { key: 'files.encoding', icon: Icon.encoding, title: '默认编码', desc: '保存默认编码偏好，供文件读写模块使用。', options:[['auto','自动识别'],['utf8','UTF-8'],['gbk','GBK']] },
  { key: 'files.exclude', icon: Icon.exclude, title: '额外排除目录', desc: '每行一个工程相对目录前缀，资源管理器和快速打开即时过滤。', multiline:true, hint:'例如：build 或 src/vendor' },
  { key: 'canvas.cardsPerLane', icon: Icon.columns, title: '每条泳道最多卡片数', desc: '设置折叠泳道的常规卡片数量；线程入口和固定卡片优先保留。', min:3, max:8 },
  { key: 'canvas.lanesPerRow', icon: Icon.rows, title: '每行泳道数', desc: '超过此数量的线程排列到下一行。', min:3, max:8 },
  { key: 'canvas.detail', icon: Icon.detail, title: '默认展开卡片细节', desc: '显示白话步骤与完整备注。' },
  { key: 'terminal.shell', icon: Icon.code, title: '终端 shell', desc: '留空自动选择：Windows 使用 PowerShell，其他平台使用 $SHELL 或 bash。填写可执行文件名称或完整路径，新建终端时生效。' },
  { key: 'prompt.extra', icon: Icon.pen, title: '附加要求', desc: '追加到复制给 harness 的提示词末尾。', multiline:true },
  { key: 'prompt.includeSkillPath', icon: Icon.link, title: '包含 SKILL.md 路径', desc: '在提示词开头附上 vibec 工作规则（SKILL.md）路径。' },
  { key: 'general.showLauncherOnClose', icon: Icon.window, title: '关闭最后一个工程窗口时显示启动器', desc: '便于继续选择其他工程。' },
  { key: 'general.restoreTabs', icon: Icon.tabs, title: '重新打开工程时恢复文件标签', desc: '保存标签恢复偏好，供工程标签恢复功能使用。' },
];
function NumberSetting({ item, value, onChange }: { item: Item; value: number; onChange: (value: number) => void }) {
  const [draft, setDraft] = useState(String(value));
  useEffect(() => setDraft(String(value)), [value]);
  return <div className="set-stepper"><button aria-label={`减小${item.title}`} disabled={value <= item.min!} onClick={() => onChange(value - 1)}>−</button><input type="number" aria-label={item.title} min={item.min} max={item.max} value={draft}
    onBlur={() => setDraft(String(value))}
    onChange={e => {
      setDraft(e.target.value);
      const n = e.target.valueAsNumber;
      if (Number.isInteger(n) && n >= item.min! && n <= item.max!) onChange(n);
    }} /><button aria-label={`增大${item.title}`} disabled={value >= item.max!} onClick={() => onChange(value + 1)}>+</button></div>;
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
  const card = (title: string, description: string, controls: ReactNode, key: string, icon: ReactNode, current: string, hint?: string) => <section className="set-card set-row" key={key}>
    <div className="set-row-description"><h2><span className="set-icon">{icon}</span>{title}</h2>
    <p>{description}</p>{hint && <small>{hint}</small>}</div><div className="set-row-control">{controls}<small className="set-current">当前：{current}</small></div>
  </section>;
  return <div className="set-window">
    <TitleBar noMax><strong className="set-title" data-tauri-drag-region>设置</strong></TitleBar>
    <div className="set-layout"><nav className="set-nav" aria-label="设置分类"><small>偏好设置</small>{groups.map(([id,name,icon]) => <button key={id} className={group === id ? 'set-selected' : ''} aria-current={group === id ? 'page' : undefined} onClick={() => setGroup(id)}><span className="set-icon">{icon}</span>{name}</button>)}</nav>
    <main className="set-content" key={group}><div className="set-heading"><h1>{groups.find(g => g[0] === group)![1]}</h1><span>{group === 'ai' ? '保存配置后生效' : '即时生效 · 自动保存'}</span></div>
      {group === 'appearance' && <>
        {card('强调色','主要按钮、选中项和焦点的颜色。',<AccentSetting value={settings['appearance.accent']} onChange={v=>set('appearance.accent',v)}/>, 'accent', Icon.palette, settings['appearance.accent'])}
        {card('你的头像','上传 PNG、JPEG 或 WebP，最大 512KB，保存为 128 × 128 像素。',<div className="set-avatar-control"><UserAvatar size={48}/><input className="set-upload" type="file" aria-label="上传头像" accept="image/png,image/jpeg,image/webp" onChange={e=>{const file=e.target.files?.[0];e.target.value='';if(file)run(prepareAvatar(file).then(v=>updateSetting('appearance.avatar',v)));}}/><button disabled={!settings['appearance.avatar']} onClick={()=>set('appearance.avatar','')}>恢复默认头像</button></div>,'avatar',Icon.info,settings['appearance.avatar']?'自定义图片':'名字首字')}
      </>}
      {group === 'ai' && <AiSettings />}
      {group === 'canvas' && card('画布背景色', '设置所有画布的底色，实时生效并同步到其他窗口。', <AccentSetting label="画布背景色" swatches={['#FFFFFF','#F7F7F8','#F5F2EA','#EAF2F8','#18181B']} value={settings['canvas.background']} onChange={v=>set('canvas.background',v)}/>, 'canvas-background', Icon.palette, settings['canvas.background'])}
      {error && <div className="set-error" role="alert">{error}</div>}
      {items.filter(item => item.key.startsWith(group + '.')).map(item => {
        const value = settings[item.key];
        let control: ReactNode;
        if (item.segmented) control = <Segmented label={item.title} value={value} options={item.options!} onChange={v => set(item.key, v)} />;
        else if (item.options) control = <span className="set-select"><select aria-label={item.title} value={String(value)} onChange={e => set(item.key, typeof value === 'number' ? Number(e.target.value) : e.target.value)}>{item.options.map(([v,label]) => <option key={v} value={v}>{label}</option>)}</select><svg viewBox="0 0 16 16" aria-hidden="true"><path d="m5 6 3 3 3-3" /></svg></span>;
        else if (typeof value === 'boolean') control = <Switch label={item.title} checked={value} onChange={v => set(item.key, v)} />;
        else if (typeof value === 'number') control = <NumberSetting item={item} value={value} onChange={n => set(item.key,n)} />;
        else if (item.multiline) control = <SettingTextarea aria-label={item.title} rows={5} value={value} onChange={e => set(item.key,e.target.value)} />;
        else control = <SettingInput aria-label={item.title} value={value} onChange={e => set(item.key,e.target.value)} />;
        const display = item.options?.find(([v]) => v === value)?.[1] ?? (typeof value === 'boolean' ? (value ? '开启' : '关闭') : String(value).trim() || '未设置');
        return card(item.title,item.desc,control,item.key,item.icon,display,item.hint);
      })}
      {group === 'about' && <>
        {card('版本', '用画布读懂工程代码。', <dl><dt>应用</dt><dd>vibec</dd><dt>版本</dt><dd>{info?.version ?? '读取中…'}</dd></dl>, 'version', Icon.info, info?.version ?? '读取中…')}
        {card('CLI', '命令行工具路径与安装状态。', <dl><dt>CLI 路径</dt><dd>{tools?.cliDir ?? '未找到'}</dd><dt>PATH</dt><dd>{tools?.cliOnPath ? '已加入' : '未加入'}</dd></dl>, 'cli', Icon.terminal, tools?.cliOnPath ? '已加入 PATH' : '未加入 PATH')}
        {card('设置文件', '全局偏好保存在应用配置目录的 settings.json。', <button disabled={!inTauri} onClick={() => run(api.openSettingsDirectory())}>打开设置文件所在目录</button>, 'directory', Icon.folder, info?.directory ?? '读取中…')}
        {card('恢复默认值', '将全部偏好恢复为初始值，所有窗口同步更新。', confirmReset ? <div className="set-confirm" role="alertdialog" aria-label="恢复全部默认设置"><p>确认恢复全部默认设置？</p><button onClick={() => { run(resetSettings()); setConfirmReset(false); }}>确认恢复</button><button onClick={() => setConfirmReset(false)}>取消</button></div> : <button onClick={() => setConfirmReset(true)}>恢复全部默认设置</button>, 'reset', Icon.refresh, confirmReset ? '等待确认' : '保留现有偏好')}
      </>}
    </main></div>
  </div>;
}

function AccentSetting({value,onChange,label='强调色',swatches=ACCENT_SWATCHES}:{value:string;onChange:(value:string)=>void;label?:string;swatches?:string[]}) {
  const [draft,setDraft]=useState(value);
  useEffect(()=>setDraft(value),[value]);
  const valid=normalizeAccent(draft);
  return <div><div className="set-colors">{swatches.map(color=><button key={color} style={{'--swatch':color} as import('react').CSSProperties} aria-label={`${label} ${color}`} aria-pressed={value===color} onClick={()=>onChange(color)}/>)}</div><div className="set-color-input"><input type="color" aria-label={`${label}取色器`} value={value} onChange={e=>onChange(e.target.value)}/><input type="text" aria-label={`自定义${label}`} aria-invalid={!valid} value={draft} placeholder="#RRGGBB" onChange={e=>{setDraft(e.target.value);const c=normalizeAccent(e.target.value);if(c && e.target.value.trim().length===7)onChange(c);}} onBlur={()=>{if(valid)onChange(valid);}}/>{!valid&&<small role="status">输入 #RGB 或 #RRGGBB</small>}</div></div>;
}
