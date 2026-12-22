// 设置里的“插件”页：自带的开关、装新的、看它要什么权限、改它的设置。
import { _ } from '../i18n.js';
import { open as pickFile } from '@tauri-apps/plugin-dialog';
import { api } from '../api.js';
import { attempt } from '../app.js';
import { menu } from '../nav.js';
import { card, refresh, row, rows } from '../settings.js';
import { ask, h, icon, iconButton, toast } from '../ui.js';
import { isOn, turn } from './registry.js';
import { loadPlugins, plugins, tellPlugin } from './sandbox.js';

const DOCS = 'https://github.com/ana52070/vibec/blob/master/docs/plugins.md';
const CAN = {
  'project.read': ['files', _`读这个项目里的文件`],
  'project.write': ['pen', _`改这个项目里的文件`, true],
  'git.read': ['git', _`看 Git 状态、历史和差异`],
  'canvas.read': ['canvas', _`看画布`],
  'issues.read': ['issue', _`看需求和 PR`],
  terminal: ['terminal', _`打开终端并运行程序`, true],
  'clipboard.write': ['copy', _`往剪贴板里写`],
};
const permission = p => CAN[p] || ['globe', _`连接 ${p.replace(/^net:/, '')}`, true];
const permissions = (list, fresh = []) =>
  list.length
    ? h(
        'ul.perms',
        null,
        list.map(p => {
          const [ic, text, sharp] = permission(p);
          return h(
            'li' + (sharp ? '.sharp' : ''),
            null,
            icon(ic),
            h('span', null, text),
            fresh.includes(p) && h('em', null, _`新增`),
          );
        }),
      )
    : h('p.dim', null, _`不需要任何权限。`);

const flip = (on, label, run) => {
  const b = h(
    'button.switch',
    {
      role: 'switch',
      'aria-label': label,
      'aria-checked': String(on),
      onclick: async () => {
        b.disabled = true;
        await run(b.getAttribute('aria-checked') !== 'true');
        b.disabled = false;
      },
    },
    h('i'),
  );
  return b;
};
const opened = new Set();

export function pluginPage() {
  const list = h('div.plugs');
  draw(list);
  const add = h(
    'button.main',
    {
      onclick: () =>
        menu(add, [
          {
            icon: 'file',
            text: _`从 .zip 文件安装`,
            run: () => install({ filters: [{ name: 'Vibec', extensions: ['zip'] }] }),
          },
          {
            icon: 'folder',
            text: _`从文件夹安装`,
            sub: _`自己写插件时用这个`,
            run: () => install({ directory: true }),
          },
        ]),
    },
    icon('plus'),
    _`安装插件`,
  );
  const own = (id, ic, title, text) =>
    row(
      title,
      text,
      flip(isOn(id), title, async on => {
        turn(id, on);
        refresh();
      }),
      null,
      ic,
    );
  return [
    card(
      'plug',
      _`自带的`,
      '',
      rows(
        own('terminal', 'terminal', _`终端`, _`在客户端里直接跑命令、跟 AI 工具对话`),
        isOn('terminal') && own('ssh', 'server', 'SSH', _`保存连接，点一下就登录开发板或服务器`),
      ),
    ),
    card(
      'stack',
      _`你装的`,
      _`插件关在沙盒里，只能做你同意过的事。`,
      h(
        'div.plugtop',
        null,
        add,
        h('button', { onclick: () => attempt(() => api.plugin_folder()) }, icon('folder'), _`插件文件夹`),
        h(
          'button',
          {
            onclick: async () => {
              await loadPlugins();
              draw(list);
              toast(_`已重新加载插件`);
            },
          },
          icon('undo'),
          _`重新加载`,
        ),
      ),
      list,
    ),
    card(
      'code',
      _`自己写一个`,
      _`一个文件夹，一个 plugin.json，加上普通的网页。能加面板、命令、设置和配色。`,
      h(
        'div.plugtop',
        null,
        h('button', { onclick: () => attempt(() => api.open_url({ url: DOCS })) }, icon('globe'), _`看开发说明`),
      ),
    ),
  ];
}

async function install(options) {
  const path = await pickFile({ title: _`选插件`, ...options });
  if (!path) return;
  await attempt(async () => {
    const m = await api.plugin_inspect({ path }),
      old = plugins.find(p => p.id === m.id);
    if (!(await confirm(m, old))) return;
    await api.plugin_install({ path, permissions: m.permissions || [] });
    await loadPlugins();
    opened.add(m.id);
    refresh();
    toast(old ? _`${m.name} 已更新到 ${m.version}` : _`${m.name} 已装好`);
  });
}
function confirm(m, old) {
  return new Promise(done => {
    const end = v => {
        d.close();
        d.remove();
        done(v);
      },
      need = m.permissions || [],
      fresh = old ? need.filter(p => !old.manifest?.permissions?.includes(p)) : [];
    const d = h(
      'dialog.plugask',
      {
        oncancel: e => {
          e.preventDefault();
          end(false);
        },
      },
      h('h2', null, old ? _`更新 ${m.name}？` : _`安装 ${m.name}？`),
      h('p', null, [m.author && _`作者 ${m.author}`, _`版本 ${m.version}`].filter(Boolean).join(' · ')),
      m.description && h('p.about', null, m.description),
      h('h3', null, _`它可以`),
      permissions(need, fresh),
      h('p.dim', null, _`作者的名字是插件自己写的，Vibec 没有核实。只装你信得过的。`),
      h(
        'div.row',
        null,
        h('button', { onclick: () => end(false) }, _`取消`),
        h('button.main', { onclick: () => end(true) }, old ? _`更新` : _`安装`),
      ),
    );
    document.body.append(d);
    d.showModal();
  });
}

function draw(box) {
  box.replaceChildren(...(plugins.length ? plugins.map(p => one(p, box)) : [h('p.dim', null, _`还没有装别的插件。`)]));
}
function one(p, box) {
  const m = p.manifest || { name: p.id, version: '' },
    open = opened.has(p.id),
    news = p.new_permissions || [],
    again = async () => {
      await loadPlugins();
      draw(box);
    };
  const more = h(
    'button.quiet',
    {
      'aria-expanded': String(open),
      onclick: () => {
        open ? opened.delete(p.id) : opened.add(p.id);
        draw(box);
      },
    },
    open ? _`收起` : _`详情`,
    icon(open ? 'up' : 'down'),
  );
  const set = on =>
    attempt(async () => {
      if (
        on &&
        news.length &&
        !(await confirm(m, { manifest: { permissions: m.permissions.filter(x => !news.includes(x)) } }))
      )
        return;
      await api.plugin_enable({ id: p.id, on });
      await again();
    });
  return h(
    'article.plug' + (p.enabled && !p.problem ? '' : '.off'),
    null,
    h(
      'header',
      null,
      h(
        'i.pic',
        null,
        m.icon && p.enabled && !p.problem
          ? h('img', { src: `http://vibec-plugin.localhost/${p.id}/${m.icon}`, alt: '' })
          : icon('plug'),
      ),
      h('div', null, h('b', null, m.name, h('small', null, m.version)), h('p', null, m.description || p.id)),
      more,
      flip(p.enabled && !p.problem, m.name, set),
    ),
    p.problem && h('p.problem', null, icon('warn'), p.problem),
    open &&
      h(
        'div.plugbody',
        null,
        h('h3', null, _`它可以`),
        permissions(m.permissions || [], news),
        settings(p),
        h(
          'footer',
          null,
          h('span.dim', null, [p.id, m.author && _`作者 ${m.author}`].filter(Boolean).join(' · ')),
          m.homepage &&
            h(
              'button.quiet',
              { onclick: () => attempt(() => api.open_url({ url: m.homepage })) },
              icon('globe'),
              _`主页`,
            ),
          h(
            'button.quiet.bad',
            {
              onclick: async () => {
                if (await ask(_`卸载 ${m.name}？`, _`插件和它存的数据都会删掉。`, _`卸载`))
                  attempt(async () => {
                    await api.plugin_uninstall({ id: p.id });
                    await again();
                  });
              },
            },
            icon('trash'),
            _`卸载`,
          ),
        ),
      ),
  );
}
function settings(p) {
  const list = p.manifest?.contributes?.settings || [];
  if (!list.length || !p.enabled || p.problem) return '';
  const box = h('div.setrows');
  api
    .plugin_settings_get({ id: p.id })
    .then(v =>
      box.replaceChildren(
        ...list.map(s => {
          const save = x =>
              attempt(async () => {
                await api.plugin_settings_set({ id: p.id, key: s.id, value: x });
                v[s.id] = x;
                tellPlugin(p.id, 'settings', { ...v });
              }),
            now = v[s.id] ?? s.default;
          let c;
          if (s.type === 'boolean') {
            c = flip(!!now, s.title, async on => {
              await save(on);
              c.setAttribute('aria-checked', String(on));
            });
          } else if (s.type === 'select') {
            const name = () => s.options.find(o => o.value === (v[s.id] ?? s.default))?.title || '';
            const text = h('span', null, name());
            c = h(
              'button.setpick',
              {
                'aria-label': s.title,
                onclick: () =>
                  menu(
                    c,
                    s.options.map(o => ({
                      text: o.title,
                      on: o.value === (v[s.id] ?? s.default),
                      run: async () => {
                        await save(o.value);
                        text.textContent = name();
                      },
                    })),
                  ),
              },
              text,
              icon('down'),
            );
          } else
            c = h('input', {
              type: s.type === 'number' ? 'number' : 'text',
              value: now ?? '',
              min: s.min,
              max: s.max,
              'aria-label': s.title,
              onchange: () => save(s.type === 'number' ? +c.value : c.value),
            });
          return row(s.title, s.description, c);
        }),
      ),
    )
    .catch(e => box.replaceChildren(h('p.dim', null, e.message)));
  return [h('h3', null, _`设置`), box];
}
