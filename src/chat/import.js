// 把在 Claude Code 这些工具里聊过的会话拿进来：先选哪个 Agent，再勾要哪几个。
import { app, attempt } from '../app.js';
import { _ } from '../i18n.js';
import { ago, enter, h, icon, iconButton, slide, store, toast } from '../ui.js';
import { bring, sessionsOf, usable } from './store.js';
import { agentFace, seat } from './room.js';

const MORE = 60;
export function bringIn() {
  const agents = usable().filter(a => a.can?.list !== false && a.can?.load !== false);
  if (!agents.length) return toast(_`装好的 Agent 都不支持列出以前的会话`, { bad: true });
  let agent = null,
    all = [],
    show = MORE,
    ticket = 0,
    working = false;
  const picked = new Set(),
    strip = h('div.agents', { role: 'tablist' }),
    find = h('input', {
      type: 'text',
      placeholder: _`按名字找`,
      'aria-label': _`按名字找`,
      oninput: () => ((show = MORE), draw()),
    }),
    list = h('div.blist'),
    count = h('span.dim'),
    ok = h('button.main', { disabled: true, onclick: () => run() }),
    prog = h('div.aprog', { hidden: true }, h('i'), h('span')),
    d = h(
      'dialog.bring',
      {
        'aria-label': _`拿进以前的会话`,
        oncancel: e => {
          if (working) e.preventDefault();
        },
        onclose: () => d.remove(),
      },
      h(
        'header',
        null,
        h(
          'div',
          null,
          h('h2', null, _`拿进以前的会话`),
          h('p', null, _`只看在“${app.project.name}”里聊过的。拿进来以后能接着聊，原来的不动。`),
        ),
        iconButton('close', _`关闭`, () => working || d.close()),
      ),
      strip,
      find,
      list,
      prog,
      h('div.row', null, count, h('button', { onclick: () => working || d.close() }, _`取消`), ok),
    );
  const hits = () => {
    const q = find.value.trim().toLowerCase();
    return q ? all.filter(x => (x.title || '').toLowerCase().includes(q)) : all;
  };
  const drawFoot = () => {
    ok.disabled = working || !picked.size;
    ok.textContent = picked.size ? _`拿进来 ${picked.size} 个` : _`拿进来`;
    const n = all.filter(x => x.known).length;
    count.textContent = all.length ? _`共 ${all.length} 个` + (n ? _`，${n} 个已经在这里` : '') : '';
  };
  const draw = () => {
    const got = hits(),
      part = got.slice(0, show);
    list.replaceChildren(
      ...part.map(x =>
        h(
          'label.opt' + (x.known ? '.known' : ''),
          null,
          h('input', {
            type: 'checkbox',
            checked: picked.has(x) || !!x.known,
            disabled: !!x.known,
            onchange: e => {
              e.target.checked ? picked.add(x) : picked.delete(x);
              drawFoot();
            },
          }),
          h('span', null, h('b', null, x.title || _`没有名字`), h('small', null, ago(x.updated))),
          x.known && h('em', null, _`已经在这里`),
        ),
      ),
      ...(got.length > show
        ? [
            h(
              'button.quiet',
              { onclick: () => ((show += MORE), draw()) },
              _`再看 ${Math.min(MORE, got.length - show)} 个`,
            ),
          ]
        : []),
      ...(got.length ? [] : [h('p.dim', null, all.length ? _`没有找到。` : _`它在这个项目里还没有聊过。`)]),
    );
    drawFoot();
  };
  const choose = async a => {
    if (working) return;
    agent = a;
    all = [];
    picked.clear();
    show = MORE;
    find.value = '';
    strip.replaceChildren(
      ...agents.map(x =>
        h(
          'button' + (x === a ? '.on' : ''),
          { role: 'tab', 'aria-selected': String(x === a), title: x.name, onclick: () => x !== agent && choose(x) },
          agentFace(x),
          h('span', null, x.name),
        ),
      ),
    );
    slide(strip, 'bring');
    drawFoot();
    list.replaceChildren(h('p.bwait', null, h('i.spin'), _`正在问 ${a.name} 有哪些会话…`));
    const t = ++ticket;
    try {
      const got = await sessionsOf(a.id);
      if (t !== ticket) return;
      all = got;
      draw();
      enter(list, 0, 6);
    } catch (e) {
      if (t === ticket) list.replaceChildren(h('p.bwait.bad', null, icon('warn'), e.message));
    }
  };
  const run = () =>
    attempt(async () => {
      working = true;
      drawFoot();
      prog.hidden = false;
      const bar = (done, total) => {
        prog.firstChild.style.width = (done / total) * 100 + '%';
        prog.lastChild.textContent = _`已经拿进来 ${done} / ${total}`;
      };
      const items = [...picked].map(({ session, title, updated }) => ({ session, title, updated }));
      bar(0, items.length);
      try {
        const got = await bring(agent.id, items, p => bar(p.done, p.total));
        d.close();
        if (got.done.length === 1) seat.open(got.done[0].id);
        if (got.failed.length)
          toast(_`${got.done.length} 个拿进来了，${got.failed.length} 个没成：${got.failed[0].error}`, { bad: true });
        else if (got.done.length > 1) toast(_`${got.done.length} 个会话拿进来了，在左边的列表里`);
      } finally {
        working = false;
        prog.hidden = true;
        drawFoot();
      }
    });
  document.body.append(d);
  d.showModal();
  choose(agents.find(a => a.id === store.get('agent')) || agents[0]); // 先看最近用的那个
}
