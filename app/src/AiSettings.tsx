import { useEffect, useState } from 'react';
import { api, type AiConfig } from './api';
import { Icon } from './TitleBar';
import { SettingInput } from './ui/SettingControls';

export default function AiSettings() {
  const [config, setConfig] = useState<AiConfig>();
  const [baseUrl, setBaseUrl] = useState('https://api.openai.com/v1');
  const [model, setModel] = useState('');
  const [key, setKey] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const [message, setMessage] = useState('');
  const load = () => {
    setBusy(true); setError('');
    api.aiConfig().then(value => { setConfig(value); setBaseUrl(value.baseUrl); setModel(value.model); setKey(null); })
      .catch(e => setError(String(e))).finally(() => setBusy(false));
  };
  useEffect(load, []);
  const save = async (test: boolean) => {
    if (busy || !config) return;
    setBusy(true); setError(''); setMessage('');
    try {
      const value = await api.aiSave({ baseUrl, model, key });
      setConfig(value); setBaseUrl(value.baseUrl); setModel(value.model); setKey(null);
      setMessage('已保存');
      if (test) { await api.aiTest(); setMessage('连接成功'); }
    } catch (e) { setMessage(''); setError(String(e)); }
    finally { setBusy(false); }
  };
  return <>
    <p>仅用于起名等轻量辅助，写代码仍交给你的 harness</p>
    <p className="set-current">配置以明文 JSON 保存在应用配置目录的 ai.json；CLI 与桌面端共用。</p>
    {error && <div className="set-error" role="alert">{error}</div>}
    {!config && !busy && <button onClick={load}>重新读取配置</button>}
    <fieldset className="set-ai-fields" disabled={busy || !config}>
      <section className="set-card set-row"><div className="set-row-description"><h2><span className="set-icon">{Icon.link}</span>服务地址</h2><p>OpenAI 兼容服务地址，例如 https://api.openai.com/v1；自动处理末尾斜杠。</p></div><div className="set-row-control">
        <SettingInput aria-label="AI 服务地址" value={baseUrl} onChange={e => { setBaseUrl(e.target.value); setMessage(''); }} spellCheck={false} />
      </div></section>
      <section className="set-card set-row"><div className="set-row-description"><h2><span className="set-icon">{Icon.sliders}</span>API Key</h2><p>可留空，本地 Ollama 通常不需要 Key。留空输入框保留已保存的 Key。</p></div><div className="set-row-control">
        <SettingInput type="password" aria-label="AI API Key" autoComplete="new-password" value={key ?? ''} placeholder={config?.hasKey ? '已配置，输入新 Key 可替换' : '未配置'} onChange={e => { setKey(e.target.value || null); setMessage(''); }} />
        <small className="set-current">{config?.hasKey ? '已配置' : '未配置'}{key === '' ? ' · 保存后清除' : key ? ' · 保存后替换' : ''}</small>
        <button type="button" onClick={() => { setKey(''); setMessage(''); }}>清除 Key</button>
      </div></section>
      <section className="set-card set-row"><div className="set-row-description"><h2><span className="set-icon">{Icon.chat}</span>模型名</h2><p>填写服务支持的模型名，例如 deepseek-chat 或 qwen2.5:7b。</p></div><div className="set-row-control">
        <SettingInput aria-label="AI 模型名" value={model} onChange={e => { setModel(e.target.value); setMessage(''); }} spellCheck={false} />
      </div></section>
      <div className="set-ai-actions"><button type="button" onClick={() => void save(false)}>保存配置</button><button className="btn-primary" type="button" disabled={!model.trim() || !baseUrl.trim()} onClick={() => void save(true)}>保存并测试连接</button></div>
    </fieldset>
    <p role="status">{busy ? '处理中…' : message}</p>
  </>;
}
