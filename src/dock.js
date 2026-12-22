// 底部面板：一排标签，下面是内容。终端和插件的底部面板都放这里。
import { _ } from './i18n.js';
import { hint } from './keys.js';
import { $, clamp, h, hub, icon, iconButton, reshape, store } from './ui.js';

// pane: {id, title, icon, el, focus(), close() 返回 false 表示先别关, menu() 右键菜单, tag 小字, done 已结束}
const panes = [];
let now = null,
  open = false,
  height = store.get('dock') || 280,
  plus = null;

const box = h(
  'section',
  { id: 'dock', 'aria-label': _`底部面板`, inert: true },
  h('div.dsplit', { role: 'separator', 'aria-label': _`拖动调整高度，双击放大` }),
  h('div.dcard', null, h('header', null, h('div.dtabs', { role: 'tablist' }), h('div.dtools')), h('div.dbody')),
);
const strip = $('.dtabs', box),
  body = $('.dbody', box);

export const dock = {
  get open() {
    return open;
  },
  get now() {
    return now;
  },
  get list() {
    return panes;
  },
  onPlus(fn) {
    plus = fn;
    draw();
  }, // “＋”按钮点开什么
  add(pane, show = true) {
    panes.push(pane);
    pane.el.hidden = true;
    body.append(pane.el);
    if (show) dock.show(pane.id);
    else draw();
  },
  show(id, focus = true) {
    now = id;
    if (!open) toggle(true);
    for (const p of panes) p.el.hidden = p.id !== id;
    draw();
    if (focus) requestAnimationFrame(() => paneOf(id)?.focus?.());
  },
  async close(id) {
    const p = paneOf(id);
    if (!p || (await p.close?.()) === false) return false;
    const k = panes.indexOf(p);
    panes.splice(k, 1);
    p.el.remove();
    if (now === id) now = (panes[k] || panes[k - 1])?.id ?? null;
    if (now != null) dock.show(now);
    else {
      draw();
      toggle(false);
    }
    return true;
  },
  toggle,
  draw: () => draw(),
  has: id => !!paneOf(id),
  step(d) {
    if (panes.length) dock.show(panes[(panes.findIndex(p => p.id === now) + d + panes.length) % panes.length].id);
  },
};
const paneOf = id => panes.find(p => p.id === id);

const size = () =>
  document.body.style.setProperty('--dock', clamp(height, 120, Math.max(120, innerHeight - 220)) + 'px');
function toggle(on = !open) {
  if (on === open) return;
  open = on;
  size();
  box.inert = !on;
  reshape(() => {
    document.body.classList.toggle('docked', on);
    if (!on) document.body.classList.remove('dockmax');
  });
  hub.docked?.();
  if (on) paneOf(now)?.focus?.();
  else if (box.contains(document.activeElement)) document.activeElement.blur();
}
const max = () => {
  document.body.classList.toggle('dockmax');
  draw();
  paneOf(now)?.focus?.();
};

function draw() {
  strip.replaceChildren(
    ...panes.map(p =>
      h(
        'div.dtab' + (p.id === now ? '.on' : '') + (p.done ? '.done' : ''),
        {
          title: p.hint || p.title,
          onauxclick: e => e.button === 1 && dock.close(p.id),
          oncontextmenu: e => {
            e.preventDefault();
            if (p.menu) hub.menu(e, p.menu());
          },
        },
        h(
          'button',
          { role: 'tab', 'aria-selected': String(p.id === now), onclick: () => dock.show(p.id) },
          typeof p.icon === 'string' ? icon(p.icon) : p.icon.cloneNode(true),
          h('span', null, p.title),
          p.tag && h('small', null, p.tag),
        ),
        iconButton('close', _`关闭 ` + p.title, () => dock.close(p.id)),
      ),
    ),
  );
  $('.on', strip)?.scrollIntoView({ block: 'nearest', inline: 'nearest' });
  const big = document.body.classList.contains('dockmax'),
    add = plus && iconButton('plus', _`新建终端或连接`, e => plus(e.currentTarget));
  $('.dtools', box).replaceChildren(
    ...[
      add,
      h('span.grow'),
      iconButton(big ? 'down' : 'up', big ? _`恢复大小` : _`放大`, max),
      iconButton('close', hint(_`收起`, 'terminal'), () => toggle(false)),
    ].filter(Boolean),
  );
}

const grip = $('.dsplit', box);
grip.onpointerdown = e => {
  grip.setPointerCapture(e.pointerId);
  document.body.classList.remove('dockmax');
  draw();
  grip.onpointermove = m => {
    height = clamp(innerHeight - m.clientY - 12, 120, innerHeight - 220);
    size();
    store.set('dock', height);
  };
};
grip.onpointerup = grip.onpointercancel = () => {
  grip.onpointermove = null;
};
grip.ondblclick = max;
addEventListener('resize', size);
document.body.append(box);
draw();
