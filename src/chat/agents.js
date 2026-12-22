// 设置里的“Agent”页：装、更新、卸载、自己加。清单来自 ACP 官方。
import { Channel } from '@tauri-apps/api/core';
import { api } from '../api.js';
import { attempt } from '../app.js';
import { _ } from '../i18n.js';
import { card, refresh } from '../settings.js';
import { $, ask, h, icon, iconButton, toast } from '../ui.js';
import { agentsChanged, chats, loadAgents } from './store.js';
import { agentFace } from './panel.js';

const going = new Map(); // 正在装的：id → {text, done, total}
const put = a => {
  const k = chats.agents.findIndex(x => x.id === a.id);
  k < 0 ? chats.agents.push(a) : (chats.agents[k] = a);
};
const again = () => loadAgents().then(refresh);
const NEED = {
  node: [_`要先装 Node.js 22 以上`, 'https://nodejs.org/'],
  uv: [_`要先装 uv`, 'https://docs.astral.sh/uv/getting-started/installation/'],
};
export const stale = a => a.installed?.how === 'managed' && a.latest && a.installed.version !== a.latest;

async function install(a, done) {
  if (going.has(a.id)) return;
  const g = { text: _`准备下载`, done: 0, total: 0 };
  going.set(a.id, g);
  paint(a.id);
  const on = new Channel();
  on.onmessage = p => {
    Object.assign(g, p);
    paint(a.id);
  };
  try {
    put(await api.acp_install({ id: a.id, on }));
    toast(_`${a.name} 装好了`);
  } catch (e) {
    toast(e.message, { bad: true });
  }
  going.delete(a.id);
  agentsChanged();
  done?.();
  refresh();
}
const bars = id => document.querySelectorAll(`.aprog[data-id="${CSS.escape(id)}"]`);
const paint = id => {
  const g = going.get(id);
  for (const b of bars(id)) {
    b.hidden = !g;
    if (!g) continue;
    const part = g.total ? Math.round((g.done / g.total) * 100) : 0;
    b.classList.toggle('any', !g.total);
    b.firstChild.style.width = g.total ? part + '%' : '';
    b.lastChild.textContent =
      { download: _`正在下载`, check: _`正在核对`, unpack: _`正在解压`, npm: _`正在安装` }[g.step] || g.text;
    if (g.total) b.lastChild.textContent += ` ${part}%`;
    b.title = g.text || '';
  }
};
const progress = a =>
  h('div.aprog', { 'data-id': a.id, hidden: !going.has(a.id) }, h('i'), h('span', null, going.get(a.id)?.text || ''));

// 一行：图标、名字、说明、能做的事
export function installRow(a, done) {
  const need = !a.installed && NEED[a.needs],
    on = going.has(a.id);
  const btn = (text, main) =>
    h(
      'button' + (main ? '.main' : ''),
      {
        disabled: on,
        onclick: e => {
          e.currentTarget.disabled = true;
          install(a, done);
        },
      },
      text,
    );
  return h(
    'div.arow',
    null,
    agentFace(a),
    h(
      'div',
      null,
      h('b', null, a.name, a.installed?.version && h('em', null, a.installed.version)),
      h(
        'small',
        { title: a.description },
        a.source === 'custom' ? [a.command, ...(a.args || [])].join(' ') : a.description,
      ),
      need && h('button.link', { onclick: () => attempt(() => api.open_url({ url: need[1] })) }, icon('info'), need[0]),
      progress(a),
    ),
    h(
      'span.aact',
      null,
      !a.installed && !need && btn(_`安装`),
      stale(a) && btn(_`更新`, true),
      a.installed && a.installed.how === 'system' && h('small', { title: a.installed.path }, _`电脑上装的`),
    ),
  );
}
const toggle = a => {
  const b = h(
    'button.switch',
    {
      role: 'switch',
      'aria-label': _`启用 ${a.name}`,
      'aria-checked': String(a.enabled),
      onclick: () =>
        attempt(async () => {
          await api.acp_enable({ id: a.id, on: !a.enabled });
          a.enabled = !a.enabled;
          b.setAttribute('aria-checked', String(a.enabled));
        }),
    },
    h('i'),
  );
  return b;
};
const readyRow = a => {
  const r = installRow(a);
  $('.aact', r).append(
    iconButton('gear', _`环境变量`, () => (a.source === 'custom' ? edit(a) : envs(a))),
    ...(a.source === 'custom'
      ? [
          iconButton(
            'trash',
            _`删除`,
            async () =>
              (await ask(_`删除 ${a.name}？`, _`只从 Vibec 里去掉，不影响程序本身。`, _`删除`)) &&
              attempt(() => api.acp_remove({ id: a.id }).then(again)),
          ),
        ]
      : a.installed.how === 'managed'
        ? [
            iconButton(
              'trash',
              _`卸载`,
              async () =>
                (await ask(_`卸载 ${a.name}？`, _`对话记录会留着。登录信息由它自己保管，不会动。`, _`卸载`)) &&
                attempt(() => api.acp_uninstall({ id: a.id }).then(again)),
            ),
          ]
        : []),
    toggle(a),
  );
  return r;
};

// 环境变量：一行一个 名字=值
const toText = env => (env || []).map(([k, v]) => `${k}=${v}`).join('\n'),
  toEnv = t =>
    t
      .split('\n')
      .map(l => l.trim())
      .filter(l => l && !l.startsWith('#'))
      .map(l => {
        const k = l.indexOf('=');
        if (k < 1) throw new Error(_`这一行要写成 名字=值：${l}`);
        return [l.slice(0, k).trim(), l.slice(k + 1).trim()];
      });
function dialog(title, note, fields, save) {
  const end = () => {
      d.close();
      d.remove();
    },
    ok = () =>
      attempt(async () => {
        await save();
        end();
        again();
      });
  const form = h('form.sshform', { onsubmit: e => (e.preventDefault(), ok()) }, fields, h('button', { hidden: true })),
    d = h(
      'dialog.sshdialog',
      { oncancel: e => (e.preventDefault(), end()) },
      h('h2', null, title),
      note && h('p', null, note),
      form,
      h('div.row', null, h('button', { onclick: end }, _`取消`), h('button.main', { onclick: ok }, _`保存`)),
    );
  document.body.append(d);
  d.showModal();
  $('input,textarea', form).focus();
}
const field = (label, input) => h('label', null, label, input);
const envArea = env =>
  h('textarea', { rows: 4, value: toText(env), placeholder: 'HTTPS_PROXY=http://127.0.0.1:7890', spellcheck: false });
function envs(a) {
  const t = envArea(a.env);
  dialog(
    a.name,
    _`启动它时额外带上的环境变量，比如代理。只存在这台电脑上，没有加密。`,
    [field(_`一行一个，名字=值`, t)],
    () => api.acp_env({ id: a.id, env: toEnv(t.value) }),
  );
}
function edit(a = {}) {
  const name = h('input', { type: 'text', value: a.name || '', placeholder: _`我的 Agent`, spellcheck: false }),
    cmd = h('input', {
      type: 'text',
      value: a.command || '',
      placeholder: 'C:\\tools\\my-agent.exe',
      spellcheck: false,
    }),
    args = h('textarea', { rows: 2, value: (a.args || []).join('\n'), placeholder: 'acp', spellcheck: false }),
    env = envArea(a.env);
  dialog(
    a.id ? _`修改 ${a.name}` : _`自己加一个 Agent`,
    _`任何支持 ACP 协议、用标准输入输出通信的程序都可以。`,
    [
      field(_`显示的名字`, name),
      field(_`程序`, cmd),
      field(_`参数，一行一个`, args),
      field(_`环境变量，一行一个，名字=值`, env),
    ],
    () => {
      if (!name.value.trim() || !cmd.value.trim()) throw new Error(_`名字和程序都要填`);
      return api.acp_custom({
        agent: {
          ...(a.id ? { id: a.id } : {}),
          name: name.value.trim(),
          command: cmd.value.trim(),
          args: args.value
            .split('\n')
            .map(x => x.trim())
            .filter(Boolean),
          env: toEnv(env.value),
        },
      });
    },
  );
}

let asked = false; // 每次打开客户端，第一次看这页时在后台更新一下清单
const HOT = [
  'claude-acp',
  'antigravity-acp',
  'codex-acp',
  'gemini',
  'opencode',
  'kimi-code',
  'minimax-code',
  'qwen-code',
];
let word = '';
export function agentPage() {
  if (!chats.agents) {
    attempt(() => loadAgents()).then(refresh);
    return [card('robot', _`Agent`, _`正在看电脑上有哪些 Agent…`)];
  }
  if (!asked) {
    asked = true;
    loadAgents(true).then(refresh, () => {});
  }
  const have = chats.agents.filter(a => a.installed),
    rest = chats.agents
      .filter(a => !a.installed)
      .sort((a, b) => (HOT.indexOf(a.id) + 1 || 99) - (HOT.indexOf(b.id) + 1 || 99) || a.name.localeCompare(b.name)),
    list = h('div.alist'),
    fill = () => {
      const q = word.trim().toLowerCase(),
        hit = rest.filter(a => (a.name + a.id + a.description).toLowerCase().includes(q));
      list.replaceChildren(
        ...(hit.length ? (q ? hit : hit.slice(0, 8)).map(a => installRow(a)) : [h('p.dim', null, _`没有找到。`)]),
        ...(!q && hit.length > 8
          ? [
              h(
                'button.quiet',
                { onclick: () => list.replaceChildren(...hit.map(a => installRow(a))) },
                _`看全部 ${hit.length} 个`,
              ),
            ]
          : []),
      );
    };
  fill();
  return [
    card(
      'check',
      _`能用的`,
      have.length ? _`在右侧“和 AI 对话”里选用。登录由它们自己完成，Vibec 不碰密钥。` : _`还没有。在下面装一个。`,
      have.length > 0 && h('div.alist', null, have.map(readyRow)),
    ),
    card(
      'plus',
      _`可以安装的`,
      _`清单来自 ACP 官方。程序由各自的作者发布，装之前请看清楚是谁做的。`,
      h('input.asearch', {
        type: 'text',
        value: word,
        placeholder: _`按名字找`,
        'aria-label': _`按名字找`,
        spellcheck: false,
        oninput: e => {
          word = e.currentTarget.value;
          fill();
        },
      }),
      list,
    ),
    card(
      'code',
      _`别的`,
      '',
      h(
        'div.pair2',
        null,
        h('button', { onclick: () => edit() }, icon('plus'), _`自己加一个`),
        h(
          'button',
          { onclick: e => attempt(() => loadAgents(true).then(refresh), e.currentTarget) },
          icon('undo'),
          _`重新读清单`,
        ),
      ),
    ),
  ];
}
