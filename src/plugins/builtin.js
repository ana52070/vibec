// 自带的两个插件：终端和 SSH。能在设置里关掉，走的是和第三方插件一样的登记入口。
import { _ } from '../i18n.js';
import { open as pickFile } from '@tauri-apps/plugin-dialog';
import { mark } from '../agent.js';
import { api } from '../api.js';
import { app, attempt, copyPrompt, draw, handPrompt } from '../app.js';
import { dock } from '../dock.js';
import { menu } from '../nav.js';
import { openSide } from '../panel.js';
import { pref, setPref } from '../prefs.js';
import { $, ask, group, h, icon, iconButton, toast } from '../ui.js';
import { addPanel, isOn, onRegistry } from './registry.js';

const load = () => import('../terminal.js'); // 用到终端才加载，不拖慢启动
let shells = null,
  tools = [],
  hosts = [],
  conns = [];
export const running = async () => (dock.list.some(p => p.id.startsWith('term')) ? (await load()).running() : []);

// ---------- 终端 ----------
export const newTerminal = (opt = {}) =>
  attempt(async () => {
    if (!isOn('terminal')) return;
    shells ||= await api.term_shells();
    const id = pref('shell'),
      shell = opt.shell || shells.find(s => s.id === id) || shells[0];
    return (await load()).openShell({ cwd: app.root || undefined, ...opt, shell });
  });
export function toggleTerminal() {
  if (!isOn('terminal')) return;
  if (!dock.list.length) return newTerminal();
  dock.toggle();
}
export const terminalAt = path => newTerminal({ cwd: path ? `${app.root}/${path}` : app.root });
export const shellList = async () => (shells ||= await api.term_shells());

const plus = async from => {
  await attempt(async () => {
    shells ||= await api.term_shells();
    if (isOn('ssh')) await readHosts();
  });
  const list = [
    ...conns.map(c => ({ text: c.name || c.host, target: { conn: c }, sub: where(c) })),
    ...hosts.map(c => ({ text: c.alias, target: { alias: c.alias }, sub: where(c) })),
  ];
  menu(from, [
    { head: _`终端` },
    ...(shells || []).map(s => ({ icon: 'terminal', text: s.name, run: () => newTerminal({ shell: s }) })),
    tools.length > 0 && { head: _`AI 工具` },
    ...tools.map(t => ({ icon: 'robot', text: t.name, run: () => runTool(t) })),
    isOn('ssh') && { head: 'SSH' },
    ...(isOn('ssh')
      ? list.slice(0, 12).map(x => ({ icon: 'server', text: x.text, sub: x.sub, run: () => connect(x.target, x.text) }))
      : []),
    isOn('ssh') && { icon: 'plus', text: _`新建 SSH 连接…`, run: () => editConn() },
  ]);
};

// ---------- 把活直接交给 AI 工具 ----------
// 提示词写进文件，命令行里只传一句话：多行文字经过 .cmd 会被截断。没列出来的工具不知道怎么带话，就启动后让用户粘贴
const SAY = {
  claude: s => [s],
  codex: s => [s],
  'cursor-agent': s => [s],
  gemini: s => ['-i', s],
  qwen: s => ['-i', s],
  opencode: s => ['--prompt', s],
};
export async function findTools() {
  try {
    tools = await api.term_tools();
  } catch (e) {
    tools = [];
  }
  if (tools.length && app.project) draw();
}
const runTool = (t, args = [], tag) => newTerminal({ program: t.path, args, title: t.name, ic: logo(t.name), tag });
const logo = name => h('i.tlogo', null, mark(name));
export const toolNow = () => isOn('terminal') && (tools.find(t => t.id === pref('tool')) || tools[0]);
export const toolList = () => tools;

async function hand(t, kind, id, n) {
  await attempt(async () => {
    if (!SAY[t.id]) {
      await copyPrompt(kind, id, n);
      await runTool(t);
      return toast(_`提示词已复制，等 ${t.name} 启动好后粘贴进去`);
    }
    const path = await api.prompt_file({ root: app.root, kind, id, n, extra: pref('extra').trim() });
    await runTool(t, SAY[t.id](_`请完整读一遍 ${path} ，然后照里面说的做。`), id ? '#' + id : '');
  });
}
// “交给 Claude Code ▾”：装了 AI 命令行就直接在终端里开工，没装就还是复制提示词
export function handButtons(kind, id, n, label = _`复制提示词`, main = true) {
  const t = toolNow(),
    plain = h('button' + (main && !t ? '.main' : ''), { onclick: handPrompt(kind, id, n) }, icon('copy'), label);
  if (!t) return plain;
  const more = h(
    'button' + (main ? '.main' : ''),
    {
      title: _`换一个工具`,
      'aria-label': _`换一个工具`,
      onclick: () =>
        menu(more, [
          ...tools.map(x => ({
            icon: 'robot',
            text: x.name,
            on: x.id === t.id,
            run: () => {
              setPref('tool', x.id);
              hand(x, kind, id, n);
              draw();
            },
          })),
          { sep: true },
          { icon: 'copy', text: label, sub: _`自己贴给别的 AI`, run: () => plain.click() },
        ]),
    },
    icon('down'),
  );
  return h(
    'span.hand',
    null,
    h(
      'button' + (main ? '.main' : ''),
      { title: _`在终端里打开 ${t.name}，把提示词直接给它`, onclick: e => hand(t, kind, id, n) },
      icon('terminal'),
      _`交给 ${t.name}`,
    ),
    more,
    h('span', { hidden: true }, plain),
  );
}

// ---------- SSH ----------
const where = c =>
  [c.user && c.user + '@', c.host || c.alias, c.port && c.port !== 22 && ':' + c.port].filter(Boolean).join('');
async function readHosts() {
  [hosts, conns] = await Promise.all([api.ssh_hosts(), api.ssh_conns()]);
}
const connect = (target, title) => attempt(async () => (await load()).openSsh(target, title));

async function sshPanel(box) {
  const body = h('div.body');
  box.append(body);
  await attempt(readHosts);
  if (!body.isConnected) return;
  const line = (title, sub, run, ...tools) =>
    h(
      'div.sshline',
      null,
      h(
        'button',
        { title: _`连接 ${title}`, onclick: run },
        icon('server'),
        h('span', null, h('b', null, title), h('small', null, sub)),
      ),
      ...tools,
    );
  body.replaceChildren(
    h(
      'div.big',
      null,
      h('i', null, icon('server')),
      h('div', null, h('h2', null, _`远程连接`), h('p', null, _`在终端里登录开发板或服务器`)),
    ),
    h('button.main.sshnew', { onclick: () => editConn(null, () => redraw(box)) }, icon('plus'), _`新建连接`),
    group(
      'server',
      _`保存的连接`,
      String(conns.length),
      conns.length
        ? conns.map(c =>
            line(
              c.name || c.host,
              where(c) + (c.dir ? '  ' + c.dir : ''),
              () => connect({ conn: c }, c.name || c.host),
              iconButton('pen', _`修改`, () => editConn(c, () => redraw(box))),
              iconButton('trash', _`删除`, async () => {
                if (
                  await ask(_`删除连接 ${c.name || c.host}？`, _`只从 Vibec 里去掉，不影响远端和你的密钥。`, _`删除`)
                ) {
                  await attempt(() => api.ssh_remove({ id: c.id }));
                  redraw(box);
                }
              }),
            ),
          )
        : h('p.dim', null, _`还没有。`),
    ),
    group(
      'file',
      _`电脑上的 SSH 配置`,
      String(hosts.length),
      hosts.length
        ? hosts.map(c => line(c.alias, where(c), () => connect({ alias: c.alias }, c.alias)))
        : h('p.dim', null, _`~/.ssh/config 里没有找到主机。`),
    ),
    h('p.dim.sshnote', null, _`密码只在终端里由 ssh 询问，Vibec 不会看到，也不会保存。`),
  );
}
const redraw = box => {
  box.replaceChildren();
  sshPanel(box);
};

function editConn(c = null, done) {
  const v = { id: '', name: '', host: '', user: '', port: 22, key: '', dir: '', start: '', ...c },
    field = (k, label, hint, more = {}) =>
      h(
        'label',
        null,
        label,
        h('input', {
          type: 'text',
          name: k,
          value: v[k] ?? '',
          placeholder: hint,
          spellcheck: false,
          autocomplete: 'off',
          ...more,
        }),
      );
  const key = field('key', _`私钥文件（可以不填）`, '~/.ssh/id_ed25519'),
    form = h(
      'form.sshform',
      null,
      h(
        'div.two',
        null,
        field('host', _`主机`, '192.168.1.20'),
        field('port', _`端口`, '22', { type: 'number', min: 1, max: 65535 }),
      ),
      h('div.two.even', null, field('user', _`用户名`, 'root'), field('name', _`显示的名字（可以不填）`, _`树莓派`)),
      h(
        'div.keyrow',
        null,
        key,
        h(
          'button',
          {
            type: 'button',
            onclick: () =>
              attempt(async () => {
                const p = await pickFile({ title: _`选私钥文件` });
                if (p) $('input', key).value = p;
              }),
          },
          _`选文件`,
        ),
      ),
      field('dir', _`登录后进入的文件夹（可以不填）`, '/home/pi/project'),
      field('start', _`登录后先运行（可以不填）`, 'claude'),
    );
  const end = () => {
      d.close();
      d.remove();
    },
    save = async go => {
      const x = { ...v };
      for (const i of form.querySelectorAll('input')) x[i.name] = i.name === 'port' ? +i.value || 22 : i.value.trim();
      if (!x.host) {
        $('[name=host]', form).focus();
        return;
      }
      await attempt(async () => {
        const list = await api.ssh_save({ conn: x });
        end();
        done?.();
        openSide('x:ssh', true);
        if (go)
          connect(
            {
              conn:
                (Array.isArray(list) &&
                  list.find(y => y.host === x.host && y.user === x.user && (!x.id || y.id === x.id))) ||
                x,
            },
            x.name || x.host,
          );
      });
    };
  form.onsubmit = e => {
    e.preventDefault();
    save(true);
  };
  const d = h(
    'dialog.sshdialog',
    {
      oncancel: e => {
        e.preventDefault();
        end();
      },
    },
    h('h2', null, c ? _`修改连接` : _`新建 SSH 连接`),
    form,
    h(
      'div.row',
      null,
      h('button', { onclick: end }, _`取消`),
      h('button', { onclick: () => save(false) }, _`只保存`),
      h('button.main', { onclick: () => save(true) }, _`保存并连接`),
    ),
  );
  form.append(h('button', { hidden: true }));
  document.body.append(d);
  d.showModal();
  $('[name=host]', form).focus();
}

let drop = null,
  ready = false;
function sync() {
  const on = isOn('ssh') && isOn('terminal');
  if (on === ready) return;
  ready = on; // 先记下来：登记面板也会触发这里
  if (on)
    drop = addPanel({
      id: 'ssh',
      where: 'side',
      title: _`远程连接`,
      icon: 'server',
      mount: box => {
        sshPanel(box);
      },
    });
  else drop();
}
// 由 main.js 在所有模块都就绪之后调用
export function startBuiltin() {
  dock.onPlus(plus);
  onRegistry(sync);
  sync();
}
