// 设置页：左边分类，右边一张张卡片。改了立刻生效，没有“保存”按钮；改过的那一项旁边能单独恢复。
import { _ } from './i18n.js';
import { getVersion } from '@tauri-apps/api/app';
import { mark, writer } from './agent.js';
import { api } from './api.js';
import { app, attempt, draw, openProject } from './app.js';
import { editor } from './editor.js';
import { COMMANDS, FIXED, GROUPS, combo, isOwn, keyOf, resetKeys, setKey, usedBy } from './keys.js';
import { chooseFolder, drawNav, drawTop, menu } from './nav.js';
import { paint } from './paint.js';
import { running, shellList, takerList, takerNow } from './plugins/builtin.js';
import { agentPage } from './chat/agents.js';
import { pluginPage } from './plugins/page.js';
import { isOn } from './plugins/registry.js';
import { ACCENTS, DEFAULTS, ZOOMS, changed, onPref, pref, setPref, themes } from './prefs.js';
import { check, fresh, install } from './update.js';
import { $, ask, clamp, copy, enter, h, icon, iconButton, leave, slide, store, toast } from './ui.js';

const PAGES = [
  ['look', _`外观`, 'palette'],
  ['edit', _`编辑器`, 'code'],
  ['review', _`画布与审查`, 'canvas'],
  ['agents', 'Agent', 'chat'],
  ['ai', _`AI 工具`, 'robot'],
  ['term', _`终端`, 'terminal'],
  ['plugins', _`插件`, 'plug'],
  ['keys', _`快捷键`, 'keys'],
  ['git', 'Git', 'git'],
  ['about', _`关于`, 'info'],
];
let page = 'look',
  back = null;
export const settingsOpen = () => !!$('#settings');
export function closeSettings() {
  const s = $('#settings');
  if (!s) return false;
  s.removeAttribute('id');
  s.classList.add('setpage', 'going');
  leave(s, 6);
  for (const e of ['#nav', '#stage', '#aside']) $(e).inert = false;
  $('#panel').inert = document.body.classList.contains('closed');
  back?.isConnected && back.focus();
  drawTop();
  return true;
}
export function openSettings(to) {
  if (settingsOpen()) return to && to !== page ? show(to) : closeSettings();
  if (to) page = to;
  back = document.activeElement;
  const s = h(
    'section.setpage',
    { id: 'settings', 'aria-label': _`设置` },
    h(
      'nav',
      { 'aria-label': _`设置分类` },
      h('h2', null, _`偏好设置`),
      h('div.setnav', {
        role: 'tablist',
        'aria-orientation': 'vertical',
        onkeydown: e => {
          const d = { ArrowDown: 1, ArrowUp: -1 }[e.key];
          if (!d) return;
          e.preventDefault();
          const k = PAGES.findIndex(p => p[0] === page);
          show(PAGES[(k + d + PAGES.length) % PAGES.length][0]);
          $('.setnav .on').focus();
        },
      }),
    ),
    h('main'),
  );
  document.body.append(s);
  for (const e of ['#nav', '#stage', '#aside']) $(e).inert = true;
  enter(s, 0, 8, 180);
  show(page);
  $('.setnav .on').focus({ preventScroll: true });
  drawTop();
}
function show(k) {
  const s = $('#settings'),
    other = page !== k;
  page = k;
  const [, name] = PAGES.find(p => p[0] === k);
  $('.setnav', s).replaceChildren(
    ...PAGES.map(([id, t, ic]) =>
      h(
        'button' + (id === k ? '.on' : ''),
        { role: 'tab', 'aria-selected': String(id === k), tabIndex: id === k ? 0 : -1, onclick: () => show(id) },
        icon(ic),
        h('span', null, t),
      ),
    ),
  );
  slide($('.setnav', s), 'setnav');
  const main = $('main', s),
    body = h('div.setbody', { role: 'tabpanel', 'aria-label': name }, DRAW[k]());
  main.replaceChildren(
    h('header', null, h('h1', null, name), iconButton('close', _`关掉设置  Esc`, closeSettings)),
    h('div.setscroll', null, body),
  );
  if (other) enter(body, 0, 6, 180);
}
export const refresh = () => redraw();
const redraw = () => {
  if (!settingsOpen()) return;
  const at = $('.setscroll').scrollTop;
  show(page);
  $('.setscroll').scrollTop = at;
};
onPref(k => {
  if (['theme', 'zoom'].includes(k)) redraw();
});

// ---------- 标准件 ----------
export const card = (ic, title, text, ...kids) =>
  h('section.setcard', null, h('header', null, icon(ic), h('h2', null, title)), text && h('p', null, text), ...kids);
export const rows = (...kids) => h('div.setrows', null, ...kids);
export function row(title, text, control, key, ic) {
  // key：给了就能单独恢复默认
  const r = h('div.setrow', null, ic && icon(ic), h('div', null, h('b', null, title), text && h('small', null, text))),
    undo =
      key &&
      iconButton('undo', _`恢复默认`, () => {
        setPref(key, DEFAULTS[key]);
        redraw();
      }),
    check = () => {
      if (undo) undo.hidden = !changed(key);
    };
  check();
  r.append(...[undo, control].filter(Boolean));
  if (key) r.addEventListener('set', check);
  return r;
}
const put = (el, key, v) => {
  setPref(key, v);
  el.dispatchEvent(new Event('set', { bubbles: true }));
};
const onoff = (key, title, text) => {
  const b = h(
    'button.switch',
    {
      role: 'switch',
      'aria-label': title,
      'aria-checked': String(pref(key)),
      onclick: () => {
        put(b, key, !pref(key));
        b.setAttribute('aria-checked', String(pref(key)));
      },
    },
    h('i'),
  );
  return row(title, text, b, key);
};
function pick(list, value, run, label) {
  // [[值, 名字, 说明, 字体]]
  const now = () => list.find(x => x[0] === value()) || [value(), String(value())],
    b = h('button.setpick', {
      'aria-haspopup': 'menu',
      'aria-label': label,
      onclick: () =>
        menu(
          b,
          list.map(([v, t, sub, font]) => ({
            text: t,
            sub,
            font,
            on: v === value(),
            run: () => {
              run(v, b);
              paintIt();
              b.focus();
            },
          })),
        ),
    }),
    paintIt = () => b.replaceChildren(h('span', null, now()[1]), icon('down'));
  paintIt();
  return b;
}
const choose = (key, title, text, list) =>
  row(
    title,
    text,
    pick(
      list,
      () => pref(key),
      (v, b) => put(b, key, v),
      title,
    ),
    key,
  );
function stepper(key, title, text, [min, max], unit = '') {
  const out = h('output', null),
    draw = () => {
      out.textContent = pref(key) + unit;
      less.disabled = pref(key) <= min;
      more.disabled = pref(key) >= max;
    },
    go = d => () => {
      put(out, key, clamp(pref(key) + d, min, max));
      draw();
    },
    less = iconButton('min', title + _`：小一点`, go(-1)),
    more = iconButton('plus', title + _`：大一点`, go(1));
  draw();
  return row(title, text, h('div.step2', { role: 'group', 'aria-label': title }, less, out, more), key);
}

// 只列这台电脑上真装了的字体：量一下宽度，和三种兜底字体都不一样才算有
const pen = document.createElement('canvas').getContext('2d'),
  wide = (f, back) => {
    pen.font = `72px ${f ? `"${f}",` : ''}${back}`;
    return pen.measureText(_`mmMWli10&@永国`).width;
  };
const has = f => ['monospace', 'serif', 'sans-serif'].some(b => wide(f, b) !== wide('', b));
const UI_FONTS = [
    'Microsoft YaHei UI',
    'DengXian',
    'HarmonyOS Sans SC',
    'MiSans',
    'Source Han Sans SC',
    'Noto Sans SC',
    'LXGW WenKai',
    'Segoe UI',
    'Inter',
  ],
  CODE_FONTS = [
    'Cascadia Mono',
    'Cascadia Code',
    'JetBrains Mono',
    'Fira Code',
    'Source Code Pro',
    'Maple Mono',
    'Sarasa Mono SC',
    'IBM Plex Mono',
    'Hack',
    'Consolas',
    'Courier New',
  ];
const CN = {
  'Microsoft YaHei UI': _`微软雅黑 UI`,
  DengXian: _`等线`,
  'Source Han Sans SC': _`思源黑体`,
  'Noto Sans SC': _`Noto Sans 简体`,
  'LXGW WenKai': _`霞鹜文楷`,
};
const fonts = l => [['', _`默认`], ...l.filter(has).map(f => [f, CN[f] || f, '', f])];

async function setLang(v) {
  if (v === pref('lang')) return;
  if (editor.unsaved.length && !(await editor.saveAll())) return;
  if ((await running()).length && !(await ask(_`换语言要重新加载界面`, _`开着的终端会被关掉。`, _`继续`)))
    return refresh();
  setPref('lang', v);
  store.set('settings:open', 'look');
  location.reload();
}
const DRAW = {
  term() {
    const on = isOn('terminal'),
      shells = rows(h('p.dim', null, '…'));
    if (!on)
      return card(
        'terminal',
        _`终端`,
        _`终端插件关着。`,
        h('div.plugtop', null, h('button', { onclick: () => show('plugins') }, icon('plug'), _`去插件页打开`)),
      );
    shellList()
      .then(l =>
        shells.replaceChildren(
          row(
            _`默认用哪个`,
            _`新建终端时先用它，点“＋”能选别的`,
            pick(
              [['', _`自动选`, l[0]?.name], ...l.map(s => [s.id, s.name, s.path])],
              () => pref('shell'),
              v => setPref('shell', v),
              _`默认用哪个`,
            ),
          ),
        ),
      )
      .catch(e => shells.replaceChildren(h('p.dim', null, e.message)));
    return [
      card('terminal', _`启动`, '', shells),
      card(
        'palette',
        _`显示`,
        '',
        rows(
          choose('termTheme', _`配色`, '', [
            ['auto', _`跟着界面`],
            ['light', _`浅色`],
            ['dark', _`深色`],
          ]),
          stepper('termSize', _`字号`, '', [10, 22], ' px'),
          choose('termLines', _`往回能翻多少行`, _`越多越占内存`, [
            [1000, '1,000'],
            [5000, '5,000'],
            [20000, '20,000'],
            [50000, '50,000'],
          ]),
        ),
      ),
    ];
  },
  plugins: () => pluginPage(),
  look() {
    const shot = (t, x) =>
        h(
          'span.shot',
          {
            'data-look': x ? x.base : t,
            style: x ? `--shot:${x.vars?.frame || ''};--shot2:${x.vars?.['frame-cur'] || ''}` : null,
            'aria-hidden': 'true',
          },
          h('i'),
          h('i'),
          h('i'),
        ),
      tiles = [
        ['light', _`浅色`, _`暖白外框`],
        ['dark', _`黑框`, _`黑色外框，中间还是白的`],
        ['system', _`跟随系统`, _`跟着 Windows 的深浅走`],
        ...themes().map(t => [t.id, t.name, _`来自 ${t.from}`, t]),
      ];
    const sw = h(
      'div.swatches',
      { role: 'radiogroup', 'aria-label': _`主题颜色` },
      ACCENTS.map(([c, n]) =>
        h(
          'button',
          {
            role: 'radio',
            'aria-checked': String(pref('accent') === c),
            onclick: e => {
              setPref('accent', c);
              [...sw.children].forEach(b => b.setAttribute('aria-checked', String(b === e.currentTarget)));
            },
          },
          h('i', { style: c ? `background:${c}` : 'background:var(--ink)' }),
          h('span', null, n),
        ),
      ),
    );
    return [
      card(
        'theme',
        _`配色`,
        _`两套配色只换外框，画布和代码永远是白底，看久了颜色含义不会变。`,
        h(
          'div.looks',
          { role: 'radiogroup', 'aria-label': _`配色` },
          tiles.map(([k, t, s, x]) =>
            h(
              'button',
              {
                role: 'radio',
                'aria-checked': String(pref('theme') === k),
                onclick: () => {
                  setPref('theme', k);
                  $('.looks [aria-checked=true]')?.focus();
                },
              },
              shot(k, x),
              h('b', null, t),
              h('small', null, s),
            ),
          ),
        ),
      ),
      card(
        'globe',
        _`语言`,
        '',
        rows(
          row(
            _`界面和给 AI 的规矩用什么语言`,
            _`换了以后界面会重新加载一次`,
            pick(
              [
                ['', _`跟随系统`],
                ['zh', '简体中文'],
                ['en', 'English'],
              ],
              () => pref('lang'),
              setLang,
              _`语言`,
            ),
          ),
        ),
      ),
      card('palette', _`主题颜色`, _`用在选中的项、链接和图标上。红色一直留给“等你处理”，所以这里没有红。`, sw),
      card(
        'search',
        _`缩放`,
        _`整个界面一起放大缩小。`,
        rows(
          row(
            _`界面大小`,
            _`${combo('zoomIn')} 放大，${combo('zoomOut')} 缩小，${combo('zoom0')} 恢复`,
            pick(
              ZOOMS.map(z => [z, z + '%']),
              () => pref('zoom'),
              v => setPref('zoom', v),
              _`界面大小`,
            ),
            'zoom',
          ),
        ),
      ),
      card(
        'write',
        _`字体`,
        _`只列出这台电脑上装了的。`,
        rows(
          choose('uiFont', _`界面字体`, '', fonts(UI_FONTS)),
          choose('codeFont', _`代码字体`, _`编辑器和差异里用`, fonts(CODE_FONTS)),
        ),
      ),
      card('next', _`动画`, '', rows(onoff('calm', _`减少动画`, _`面板、标签、列表都直接切换，不滑动`))),
    ];
  },
  edit() {
    const demo = h('pre.demo', { 'aria-hidden': 'true' });
    demo.innerHTML = paint(
      _`// 改字号和字体，这里马上能看到\nvoid enqueue(const Cloud& cloud) {\n    std::lock_guard<std::mutex> lock(mutex_);\n    queue_.push(cloud);  // 0O 1lI\n}`,
    ).join('\n');
    return [
      card(
        'code',
        _`显示`,
        '',
        demo,
        rows(
          stepper('size', _`字号`, '', [11, 22], ' px'),
          choose('tab', _`默认缩进`, _`文件里已经有缩进的，跟着文件走`, [
            [2, _`2 个空格`],
            [4, _`4 个空格`],
            [8, _`8 个空格`],
          ]),
          onoff('wrap', _`自动换行`, _`一行太长时折到下一行，不用左右拖。编辑时按 Alt+Z 也能切换`),
          onoff('numbers', _`行号`),
          onoff('folds', _`折叠箭头`, _`行号旁边的小箭头，把一段代码收起来`),
          onoff('gutter', _`改动标记`, _`和上次提交比，新加、改过、删掉的行在左边标颜色，点一下能看原样、能还原`),
          onoff('blanks', _`显示空格和 Tab`),
        ),
      ),
      card(
        'pen',
        _`打字时`,
        '',
        rows(
          onoff('suggest', _`输入提示`, _`项目里的函数、类、变量、关键字和常用片段。Ctrl+空格 手动叫出来`),
          onoff('pairs', _`括号和引号自动配对`),
          onoff('hover', _`悬停说明`, _`鼠标停在名字上，显示它的声明和所在文件`),
        ),
      ),
      card(
        'file',
        _`保存`,
        '',
        rows(
          choose('autosave', _`自动保存`, _`文件在外面被改过时不会覆盖，会先告诉你`, [
            ['off', _`关`],
            ['delay', _`停下 1 秒后`],
            ['leave', _`切走的时候`, _`换文件或者换窗口`],
          ]),
          onoff('trim', _`保存时去掉行尾空格`, _`会让没改过的行也出现在差异里，和 AI 一起改时建议关着`),
          onoff('eof', _`保存时在末尾补一个换行`),
        ),
      ),
    ];
  },
  review() {
    const own = rows(h('p.dim', null, app.root ? '…' : _`先打开一个项目。`));
    if (app.root) ruleRows(own);
    return [
      card(
        'canvas',
        _`画布`,
        '',
        rows(onoff('popup', _`点画布上的东西，右栏自动展开`, _`关掉以后，右栏收着时点画布只选中`)),
      ),
      card(
        'code',
        _`画布外的代码`,
        _`画布没画到的改动，用这几样帮你看。`,
        rows(
          onoff('bySegment', _`回车先走完这个文件的每一段`, _`关掉以后，一个文件按一次就算看过`),
          onoff('skim', _`自动收起可以略过的段`, _`只动了空格、注释、引用，或者原样搬了位置的`),
        ),
      ),
      card('pr', _`这个项目的 PR 多大合适`, _`写进给 AI 的规矩里，只管这个项目。PR 越小，你一次要看的越少。`, own),
      card('info', _`提醒`, '', rows(onoff('flash', _`AI 交来 PR 时闪任务栏`, _`窗口不在最前面时才闪`))),
    ];
  },
  agents: () => agentPage(),
  ai() {
    const n = {};
    app.issues
      .flatMap(i => i.prs)
      .filter(p => p.status !== 'doing')
      .forEach(p => {
        const w = writer(p);
        n[w] = (n[w] || 0) + 1;
      });
    const list = Object.entries(n).sort((a, b) => b[1] - a[1]),
      more = h('textarea', {
        rows: 4,
        value: pref('extra'),
        'aria-label': _`附加要求`,
        placeholder: _`比如：注释写中文；不要引入新的第三方库；改完先在本机编译一遍。`,
        oninput: () => setPref('extra', more.value),
      });
    const all = takerList();
    return [
      card(
        'send',
        _`“交给 AI”按钮`,
        all.length
          ? _`需求和 PR 页上的那个按钮，默认交给谁。`
          : _`还没有能接活的。到 Agent 页装一个，或者装好 Claude Code 之类的命令行工具。`,
        all.length > 0
          ? rows(
              row(
                _`默认交给`,
                '',
                pick(
                  all.map(t => [t.id, t.name, t.agent ? _`在右侧对话` : _`在终端里打开`]),
                  () => takerNow().id,
                  v => {
                    setPref('tool', v);
                    draw();
                  },
                  _`默认交给`,
                ),
              ),
            )
          : h('div.plugtop', null, h('button', { onclick: () => show('agents') }, icon('chat'), _`去 Agent 页`)),
      ),
      card(
        'robot',
        _`给这个项目干过活的`,
        _`工具交 PR 时自己报名字，Vibec 按名字配图标。`,
        list.length
          ? h(
              'div.makers',
              null,
              list.map(([w, k]) =>
                h('div', null, h('i', null, mark(w)), h('b', null, w), h('span', null, _`${k} 个 PR`)),
              ),
            )
          : h('p.dim', null, app.root ? _`还没有 AI 交过 PR。` : _`先打开一个项目。`),
      ),
      card('talk', _`附加要求`, _`每次复制提示词，都会把这段话接在最后。对所有项目都有效。`, more),
      card(
        'terminal',
        _`vbc 命令`,
        _`AI 用它读需求、交 PR。复制出去的提示词里已经带好了位置，一般不用管。`,
        rows(
          h(
            'div.setpath',
            null,
            h('code', null, app.vbc),
            h(
              'button',
              {
                onclick: async () => {
                  await copy(app.vbc);
                  toast(_`已复制 ` + app.vbc);
                },
              },
              icon('copy'),
              _`复制`,
            ),
          ),
        ),
      ),
    ];
  },
  keys() {
    const box = h('div.keylist'),
      q = h('input', {
        type: 'search',
        placeholder: _`按名字或按键找，比如 保存、Ctrl+P`,
        'aria-label': _`找快捷键`,
        oninput: () => fill(),
      });
    const cap = k => (k ? k.split('+').map(x => h('kbd', null, x)) : h('span.dim', null, _`没有`));
    const fill = () => {
      const s = q.value.trim().toLowerCase(),
        hit = (name, key) =>
          !s || name.toLowerCase().includes(s) || key.toLowerCase().replace(/\s/g, '').includes(s.replace(/\s/g, '')),
        out = [];
      for (const [g, [ic, title]] of Object.entries(GROUPS)) {
        const l = COMMANDS.filter(c => c.group === g && hit(c.name, combo(c.id)));
        if (l.length) out.push(card(ic, title, '', rows(l.map(keyRow))));
      }
      for (const [g, title, l] of FIXED) {
        const m = l.filter(([k, t]) => hit(t, k));
        if (m.length)
          out.push(
            card(
              { edit: 'code', jump: 'search', tree: 'files', review: 'canvas' }[g],
              title,
              g === 'review' ? '' : _`和 VS Code 一样，固定不变。`,
              rows(
                m.map(([k, t]) =>
                  row(
                    t,
                    '',
                    h(
                      'span.caps',
                      null,
                      k.split(' / ').flatMap((x, j) => [j > 0 && h('em', null, _`或`), h('kbd', null, x)]),
                    ),
                  ),
                ),
              ),
            ),
          );
      }
      box.replaceChildren(...(out.length ? out : [h('p.dim', null, _`没有这样的快捷键`)]));
    };
    const keyRow = c => {
      const r = row(
        c.name,
        '',
        h(
          'button.keycap',
          { title: _`点一下，再按新的组合`, onclick: e => record(c, e.currentTarget) },
          h('span.caps', null, cap(combo(c.id))),
        ),
      );
      if (isOwn(c.id))
        r.lastChild.before(
          iconButton('undo', _`恢复成 ${c.def}`, () => {
            const u = usedBy(c.def, c.id);
            if (u) setKey(u.id, '');
            setKey(c.id, null);
            fill();
            names();
            if (u) toast(_`${c.def} 还给了「${c.name}」，「${u.name}」现在没有快捷键`);
          }),
        );
      return r;
    };
    const record = (c, b) => {
      b.classList.add('rec');
      b.replaceChildren(_`按下新的组合，Esc 取消，退格清掉`);
      const end = () => {
        removeEventListener('keydown', on, true);
        removeEventListener('pointerdown', end, true);
        fill();
        names();
      };
      const on = e => {
        e.preventDefault();
        e.stopPropagation();
        if (e.key === 'Escape') return end();
        if (e.key === 'Backspace' && !e.ctrlKey && !e.altKey) {
          setKey(c.id, '');
          return end();
        }
        const k = keyOf(e);
        if (!k) return;
        if (!/^(Ctrl|Alt)\+/.test(k) && !/^(Shift\+)?F\d+$/.test(k)) {
          b.replaceChildren(_`要带 Ctrl 或 Alt，或者用 F1～F12`);
          return;
        }
        const taken = usedBy(k, c.id),
          fixed =
            FIXED.slice(0, 2)
              .flatMap(g => g[2])
              .find(([x]) => x.split(' / ').includes(k)) ||
            (/^Ctrl\+[CXVAZYF]$/.test(k) && [k, _`编辑`]);
        if (fixed) {
          b.replaceChildren(_`${k} 是「${fixed[1]}」，换一个`);
          return;
        }
        if (taken) setKey(taken.id, '');
        setKey(c.id, k);
        end();
        if (taken) toast(_`${k} 原来是「${taken.name}」，它现在没有快捷键了`);
      };
      addEventListener('keydown', on, true);
      addEventListener('pointerdown', end, true);
    };
    const names = () => {
      drawTop();
      drawNav();
    };
    fill();
    return [
      h(
        'div.keytop',
        null,
        q,
        h(
          'button',
          {
            onclick: async () => {
              if (await ask(_`快捷键全部恢复默认？`, _`你改过的组合都会换回去。`, _`恢复`)) {
                resetKeys();
                fill();
                names();
              }
            },
          },
          icon('undo'),
          _`全部恢复`,
        ),
      ),
      box,
    ];
  },
  git() {
    const who = h('div', null, h('p.dim', null, app.project?.is_git ? '…' : _`先打开一个用 Git 管着的项目。`));
    if (app.project?.is_git) gitRows(who);
    return [
      card('git', _`提交时用的名字`, _`写在每一次提交上。这里只改这个项目，不动电脑上别的项目。`, who),
      app.project?.is_git &&
        card(
          'info',
          _`这个仓库`,
          '',
          rows(
            row(_`当前分支`, '', h('code.br', null, app.project.branch || _`没有分支`)),
            row(
              _`项目位置`,
              '',
              h(
                'div.setpath',
                null,
                h('code', { title: app.root }, app.root),
                h(
                  'button',
                  { onclick: () => attempt(() => api.reveal({ root: app.root, path: '' })) },
                  icon('folder'),
                  _`打开`,
                ),
              ),
            ),
          ),
        ),
    ].filter(Boolean);
  },
  about() {
    const v = h('span', null, ''),
      logo = $('#mark').cloneNode(true),
      recent = (store.get('recent') || []).filter(r => r.root !== app.root);
    logo.removeAttribute('id');
    logo.setAttribute('class', 'logo');
    getVersion()
      .then(x => (v.textContent = _`版本 ${x}`))
      .catch(() => {});
    return [
      h(
        'section.setcard.aboutme',
        null,
        logo,
        h(
          'div',
          null,
          h('h2', null, 'Vibec'),
          v,
          h('p', null, _`让你看得懂、管得住 AI 写的代码。`),
          h(
            'div.links',
            null,
            link('https://github.com/ana52070/vibec', _`项目主页`),
            link('https://github.com/ana52070/vibec/issues', _`反馈问题`),
            h('button.quiet', { onclick: () => attempt(() => api.open_logs()) }, icon('file'), _`日志`),
          ),
        ),
      ),
      updates(),
      card(
        'files',
        _`最近打开的项目`,
        '',
        recent.length
          ? rows(
              recent.map(r =>
                row(
                  r.name,
                  r.root,
                  h(
                    'span.setdo',
                    null,
                    h(
                      'button',
                      {
                        onclick: () =>
                          attempt(async () => {
                            await openProject(r.root);
                            closeSettings();
                          }),
                      },
                      _`打开`,
                    ),
                    iconButton('close', _`从列表里去掉，不会删文件`, () => {
                      store.set(
                        'recent',
                        (store.get('recent') || []).filter(x => x.root !== r.root),
                      );
                      redraw();
                    }),
                  ),
                ),
              ),
            )
          : h('p.dim', null, _`没有别的项目。`),
        h(
          'button',
          {
            onclick: async () => {
              const was = app.root;
              await chooseFolder();
              if (app.root !== was) closeSettings();
            },
          },
          icon('folder'),
          _`打开别的文件夹`,
        ),
      ),
      card(
        'info',
        _`数据放在哪`,
        '',
        rows(
          row(_`需求、PR、画布`, _`跟着项目走，在项目文件夹的 .vibec 里`),
          row(_`这些设置`, _`只在这台电脑上，不会上传`),
        ),
      ),
      card(
        'undo',
        _`恢复默认`,
        _`外观、编辑器、审查的设置全部换回去。快捷键、附加要求和项目里的东西不动。`,
        h(
          'button',
          {
            onclick: async () => {
              if (!(await ask(_`设置全部恢复默认？`, _`快捷键、附加要求和项目里的东西不动。`, _`恢复`))) return;
              Object.keys(DEFAULTS)
                .filter(k => k !== 'extra')
                .forEach(k => setPref(k, DEFAULTS[k]));
              redraw();
              toast(_`已恢复默认设置`);
            },
          },
          _`全部恢复默认`,
        ),
      ),
    ];
  },
};

async function ruleRows(box) {
  let r;
  try {
    r = await api.rules({ root: app.root });
  } catch (e) {
    return box.replaceChildren(h('p.dim', null, e.message));
  }
  const root = app.root,
    base = { waiting: 3, steps: 8, lines: 250 };
  const one = (k, title, text, [min, max, by], unit) => {
    const out = h('output'),
      draw = () => {
        out.textContent = r[k] + unit;
        less.disabled = r[k] <= min;
        more.disabled = r[k] >= max;
        undo.hidden = r[k] === base[k];
      },
      set = v =>
        attempt(async () => {
          r = (await api.set_rules({ root, rules: { ...r, [k]: clamp(v, min, max) } })) || {
            ...r,
            [k]: clamp(v, min, max),
          };
          draw();
        }),
      less = iconButton('min', title + _`：少一点`, () => set(r[k] - by)),
      more = iconButton('plus', title + _`：多一点`, () => set(r[k] + by)),
      undo = iconButton('undo', _`恢复默认`, () => set(base[k]));
    draw();
    return h(
      'div.setrow',
      null,
      h('div', null, h('b', null, title), h('small', null, text)),
      undo,
      h('div.step2', { role: 'group', 'aria-label': title }, less, out, more),
    );
  };
  box.replaceChildren(
    one('steps', _`一个 PR 最多动几步`, _`画布上新加、改过、删掉的步骤`, [3, 30, 1], _` 步`),
    one('lines', _`一个 PR 最多改几行`, _`加减的代码行`, [50, 1000, 50], _` 行`),
    one('waiting', _`最多叠几个没看的 PR`, _`到了这个数，AI 会停下来等你`, [1, 10, 1], _` 个`),
  );
}
const link = (url, text) =>
  h('button.quiet', { onclick: () => attempt(() => api.open_url({ url })) }, icon('globe'), text);
function updates() {
  const box = h('div.setrow'),
    say = (title, text, ...kids) =>
      box.replaceChildren(h('div', null, h('b', null, title), text && h('small', null, text)), ...kids);
  const look = () =>
    h(
      'button',
      {
        onclick: async e => {
          e.currentTarget.disabled = true;
          try {
            (await check()) ? found() : say(_`已经是最新版`, '', look());
          } catch (x) {
            say(_`没查到`, x.message, look());
          }
        },
      },
      _`检查更新`,
    );
  const found = () => {
    const go = h(
      'button.main',
      {
        onclick: async () => {
          go.disabled = true;
          await install(n => {
            go.textContent = _`下载 ${n}%`;
          });
          go.disabled = false;
          go.textContent = _`更新并重启`;
        },
      },
      _`更新并重启`,
    );
    say(
      _`有新版本 ${fresh.version}`,
      (fresh.notes || '')
        .split('\n')
        .find(l => l.trim())
        ?.replace(/^[#\s*-]+/, '') || '',
      go,
    );
  };
  fresh ? found() : say(_`看看有没有新版本`, '', look());
  return card(
    'bolt',
    _`更新`,
    '',
    rows(box, onoff('updates', _`有新版本时提醒我`, _`每天问一次 GitHub，不带任何个人信息`)),
  );
}
async function gitRows(box) {
  let u;
  try {
    u = await api.git_user({ root: app.root });
  } catch (e) {
    return box.replaceChildren(h('p.dim', null, e.message));
  }
  const name = h('input', { type: 'text', value: u.name, placeholder: _`你的名字`, oninput: () => check() }),
    mail = h('input', { type: 'text', value: u.email, placeholder: 'you@example.com', oninput: () => check() }),
    save = h(
      'button.main',
      {
        onclick: e =>
          attempt(async () => {
            u = (await api.set_git_user({ root: app.root, name: name.value.trim(), email: mail.value.trim() })) || {
              name: name.value.trim(),
              email: mail.value.trim(),
              local: true,
            };
            check();
            toast(_`已改好，下一次提交就用它`);
          }, e.currentTarget),
      },
      _`保存`,
    ),
    from = h('small');
  const check = () => {
    save.disabled =
      !name.value.trim() || !mail.value.trim() || (name.value.trim() === u.name && mail.value.trim() === u.email);
    from.textContent = u.local
      ? _`现在用的是这个项目自己的`
      : u.name
        ? _`现在用的是电脑上统一的`
        : _`还没有设过，提交会失败`;
  };
  check();
  box.replaceChildren(
    h('div.setform', null, h('label', null, _`名字`, name), h('label', null, _`邮箱`, mail)),
    h('div.setend', null, from, save),
  );
}
