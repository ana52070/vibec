// 画布：拖、改、连线、排版、走线，以及“你改了什么”。
import { _ } from './i18n.js';
import { $ as $doc, el, clone, clamp, iconButton } from './ui.js';

const KIDS = ['body', 'no', 'yes'];
export function walk(steps, visit, key) {
  visit(steps, key);
  steps.forEach(s => KIDS.forEach(k => Array.isArray(s[k]) && walk(s[k], visit, s.id + ':' + k)));
}
export function indexOf(fns) {
  const m = {};
  fns.forEach(f => walk(f.steps, (l, key) => l.forEach((s, i) => (m[s.id] = { s, f, l, i, key })), f.id));
  return m;
}

// 一串原来的序号，最少挪动哪几个就能排回顺序；返回这些的下标
export function strays(v) {
  const len = v.map(() => 1),
    from = v.map(() => -1),
    keep = new Set();
  v.forEach((x, i) => {
    for (let j = 0; j < i; j++)
      if (v[j] < x && len[j] + 1 > len[i]) {
        len[i] = len[j] + 1;
        from[i] = j;
      }
  });
  for (let i = len.indexOf(Math.max(...len, 0)); i >= 0; i = from[i]) keep.add(i);
  return new Set(v.map((_, i) => i).filter(i => !keep.has(i)));
}
const MARK = { new: _`新加的`, chg: _`改过`, gone: _`删掉了`, move: _`挪了位置`, quiet: _`代码变了，图没变` };

// 一块画布。审查时会同时开两块，所以全部状态都在函数里面。main：接收键盘的那一块
export function makeCanvas(root, main) {
  const $ = (s, r = root) => r.querySelector(s),
    $$ = (s, r = root) => [...r.querySelectorAll(s)];
  const world = el('div', 'world'),
    dock = el('div', 'dock'),
    zoom = el('div', 'zoom');
  root.append(world, dock, zoom);

  // ========== 数据：base 是代码生成的图，doc 是用户正在改的图 ==========
  let G,
    base,
    CODE,
    O,
    OF,
    R,
    mode = 'ro',
    shape = '',
    layout = {},
    hooks = {};
  let doc,
    S = {},
    F = {},
    D = { st: {}, items: [] },
    T,
    undo = [],
    redo = [],
    sel = null,
    view = { x: 0, y: 0, k: 1 },
    only = null,
    editing = null,
    nodes = {},
    links = [];
  const ro = () => mode !== 'edit';
  function setBase(g) {
    G = g;
    R = g.review || null;
    shape = shapeOf(g);
    base = {
      fns: g.functions.map(f => {
        const n = { id: f.id, title: f.title, sub: f.sub, thread: f.thread, steps: clone(f.steps) };
        walk(n.steps, l =>
          l.forEach(s => {
            s.calls = s.call ? [{ to: s.call, rel: s.rel || '', fresh: s.newcall }] : [];
            if (s.oldcall) s.calls.push({ ...s.oldcall, del: true });
            delete s.call;
            delete s.rel;
          }),
        );
        return n;
      }),
    };
    CODE = Object.fromEntries(g.functions.map(f => [f.id, f]));
    O = indexOf(base.fns);
    OF = Object.fromEntries(base.fns.map(f => [f.id, f]));
  }
  // 只有画布内容变了才算换图；代码挪了几行不算
  const shapeOf = g =>
    JSON.stringify(g.functions, (k, v) => (['line', 'code', 'bad', 'diff', 'file'].includes(k) ? undefined : v));
  const save = () => {
    if (ro()) return;
    if (layout.manual) layout.at = Object.fromEntries(doc.fns.map(f => [f.id, { x: f.x, y: f.y, w: f.w }]));
  };
  const uid = () => 'n' + Date.now().toString(36) + Math.random().toString(36).slice(2, 5);
  const newStep = (kind, t) =>
    kind === 'if'
      ? { id: uid(), kind, t: t || _`新的判断？`, no: [], yes: [], calls: [] }
      : kind === 'loop'
        ? { id: uid(), kind, t: t || _`一直循环`, body: [], calls: [] }
        : { id: uid(), t: t || _`新的一步`, calls: [] };
  const newFn = (x, y, steps) => ({ id: uid(), title: _`新函数()`, steps, x: Math.round(x), y: Math.round(y) });
  function change(fn, prio) {
    if (ro()) return;
    undo.push(JSON.stringify(doc));
    if (undo.length > 100) undo.shift();
    redo = [];
    const r = fn();
    refresh(prio);
    return r;
  }
  let widths = {}; // 框变宽时，右边的框整体右移让位
  const noteWidths = () => (widths = Object.fromEntries(doc.fns.map(f => [f.id, nodes[f.id].offsetWidth])));
  function makeRoom() {
    doc.fns.forEach(f => {
      const was = widths[f.id],
        d = nodes[f.id].offsetWidth - was;
      if (d > 0)
        doc.fns.forEach(o => {
          if (o !== f && o.x >= f.x + was) {
            o.x += d;
            nodes[o.id].style.left = o.x + 'px';
          }
        });
    });
  }
  function refresh(prio) {
    render();
    makeRoom();
    resolve(prio);
    noteWidths();
    route();
    save();
    bar();
    hooks.change && hooks.change();
  }
  function travel(from, to) {
    if (!from.length) return;
    to.push(JSON.stringify(doc));
    doc = JSON.parse(from.pop());
    widths = {};
    if (sel && !exists(sel)) sel = null;
    refresh();
  }
  const exists = q => {
    const i = indexOf(doc.fns);
    return q.type === 'step'
      ? i[q.id]
      : q.type === 'fn'
        ? doc.fns.some(f => f.id === q.id)
        : i[q.id] && i[q.id].s.calls.some(c => c.to === q.to);
  };

  // ========== 线程：顺着调用关系往下传，遇到“开线程 / 唤醒”就换线程 ==========
  const PALETTE = [
      ['#dae8fc', '#6c8ebf'],
      ['#d5e8d4', '#82b366'],
      ['#e1d5e7', '#9673a6'],
      ['#fff2cc', '#d6b656'],
      ['#f8cecc', '#b85450'],
    ],
    NOTHREAD = ['#f5f5f5', '#999'];
  function threads() {
    const own = {},
      th = {},
      order = [];
    doc.fns.forEach(f => {
      th[f.id] = new Set();
      if (f.thread) own[f.id] = f.thread;
    });
    links.forEach(l => {
      if (!l.dead && l.rel && !own[l.to]) own[l.to] = F[l.to].title.replace(/\(\)$/, '');
    });
    doc.fns.forEach(f => {
      if (own[f.id]) {
        th[f.id].add(own[f.id]);
        if (!order.includes(own[f.id])) order.push(own[f.id]);
      }
    });
    for (let again = true; again;) {
      again = false;
      links.forEach(l => {
        if (l.dead || l.rel || own[l.to]) return;
        th[l.f.id].forEach(t => {
          if (!th[l.to].has(t)) {
            th[l.to].add(t);
            again = true;
          }
        });
      });
    }
    return {
      own,
      th,
      order,
      color: id => {
        const t = [...th[id]][0];
        return t ? PALETTE[order.indexOf(t) % PALETTE.length] : NOTHREAD;
      },
    };
  }
  function collect() {
    S = indexOf(doc.fns);
    F = Object.fromEntries(doc.fns.map(f => [f.id, f]));
    links = [];
    doc.fns.forEach(f =>
      walk(f.steps, l =>
        l.forEach(s =>
          s.calls.forEach(
            c => F[c.to] && links.push({ s, f, c, to: c.to, rel: c.rel, dead: c.del || s.del || f.del || F[c.to].del }),
          ),
        ),
      ),
    );
    T = threads();
    D = diff();
  }

  // ========== 对比 base 和 doc，得出用户改了什么 ==========
  function diff() {
    const st = {},
      items = [],
      isNew = f => !OF[f.id];
    const at = (id, line) => CODE[id].file + (line ? ':' + line : '');
    const ref = id => (O[id] ? `「${O[id].s.t}」（${at(O[id].f.id, O[id].s.line)}）` : _`新增的「${S[id].s.t}」`);
    const fname = f => (OF[f.id] ? OF[f.id].title : f.title);
    const where = id => {
      const { l, i, key, f } = S[id],
        prev = l
          .slice(0, i)
          .reverse()
          .find(s => !s.del),
        next = l.slice(i + 1).find(s => !s.del && O[s.id]);
      if (prev) return _`${fname(f)} 里${ref(prev.id)}的后面`;
      if (next) return _`${fname(f)} 里${ref(next.id)}的前面`;
      const [p, k] = key.split(':');
      return k
        ? _`${fname(f)} 里${ref(p)}的${{ yes: _`“是”分支`, no: _`“否”分支`, body: _`循环里` }[k]}`
        : _`${fname(f)} 里`;
    };
    const tree = (l, pad) =>
      l
        .filter(s => !s.del)
        .map(
          s =>
            `${pad}- ${s.kind === 'if' ? _`判断：` : s.kind === 'loop' ? _`循环：` : ''}${s.t}` +
            (O[s.id] ? _`（原有步骤）` : '') +
            KIDS.map(k =>
              Array.isArray(s[k]) && s[k].length
                ? `\n${pad}  ${{ yes: _`是`, no: _`否`, body: _`循环里` }[k]}：\n${tree(s[k], pad + '  ')}`
                : '',
            ).join(''),
        )
        .join('\n');
    // 同一个列表里只调了顺序：找出最少需要挪动的那几步
    const moved = new Set();
    doc.fns.forEach(f =>
      walk(
        f.steps,
        (l, key) => {
          const stay = [];
          l.forEach(s => {
            if (!O[s.id] || s.del) return;
            if (O[s.id].key !== key) moved.add(s.id);
            else stay.push(s.id);
          });
          strays(stay.map(id => O[id].i)).forEach(i => moved.add(stay[i]));
        },
        f.id,
      ),
    );
    const say = (id, kind, head, text) => items.push({ id, kind, head, text });
    doc.fns.forEach(f => {
      if (isNew(f))
        say(
          f.id,
          'fn',
          _`新增函数 ${f.title}`,
          _`新增函数 ${f.title}` +
            (T.own[f.id] ? _`，运行在它自己的新线程里` : '') +
            _`，依次做：\n${tree(f.steps, '   ') || _`   （还没写）`}`,
        );
      else if (f.del)
        say(f.id, 'fn', _`删除函数 ${OF[f.id].title}`, _`删除函数 ${OF[f.id].title}（${at(f.id, CODE[f.id].line)}）`);
      else if (f.title !== OF[f.id].title) say(f.id, 'fn', _`函数改名`, _`把函数 ${OF[f.id].title} 改名为 ${f.title}`);
      if (f.del) return;
      walk(
        f.steps,
        (l, key) =>
          l.forEach(s => {
            const o = O[s.id],
              parent = S[key.split(':')[0]];
            if (!o) {
              st[s.id] = 'added';
              const told = isNew(f) || (parent && !O[parent.s.id]);
              if (!told && !s.del)
                say(
                  s.id,
                  'step',
                  _`新增「${s.t}」`,
                  _`在 ${where(s.id)}，新增${s.kind === 'if' ? _`一个判断` : s.kind === 'loop' ? _`一个循环` : _`一步`}：「${s.t}」` +
                    (s.kind ? `\n${tree([s], '   ')}` : ''),
                );
              return;
            }
            if (s.del) {
              st[s.id] = 'deleted';
              if (!(parent && parent.s.del))
                say(s.id, 'step', _`删掉「${o.s.t}」`, _`在 ${fname(o.f)} 里，去掉${ref(s.id)}`);
              return;
            }
            if (moved.has(s.id)) {
              st[s.id] = 'moved';
              say(s.id, 'step', _`移动「${o.s.t}」`, _`把 ${fname(o.f)} 里的${ref(s.id)}，移到 ${where(s.id)}`);
            }
            if (s.t !== o.s.t) {
              st[s.id] = 'edited';
              say(s.id, 'step', _`改成「${s.t}」`, _`在 ${fname(f)} 里，把${ref(s.id)}改成：「${s.t}」`);
            }
            if (s.kind === 'guard' && s.no !== o.s.no) {
              st[s.id] = 'edited';
              say(
                s.id,
                'step',
                _`改“否”的处理`,
                _`在 ${fname(f)} 里，${ref(s.id)}不成立时，改成：「${s.no.replace(/^(否：|no:\s*)/i, '')}」`,
              );
            }
          }),
        f.id,
      );
    });
    links.forEach(l => {
      const was = O[l.s.id] && O[l.s.id].s.calls.find(c => c.to === l.to),
        to = fname(F[l.to]),
        at = { id: l.s.id, to: l.to };
      if (l.s.del || l.f.del || F[l.to].del) return;
      if (l.c.del)
        items.push({ ...at, kind: 'link', head: _`断开到 ${to} 的线`, text: _`${ref(l.s.id)}不再调用 ${to}` });
      else if (!was)
        items.push({
          ...at,
          kind: 'link',
          head: _`连到 ${to}`,
          text: _`让${ref(l.s.id)}${l.rel ? _`开一个新线程来运行` : _`调用`} ${to}`,
        });
      else if (was.rel !== l.rel)
        items.push({
          ...at,
          kind: 'link',
          head: _`改变调用方式`,
          text: _`${ref(l.s.id)}对 ${to} 的调用，改成${l.rel ? _`开一个新线程来运行` : _`在当前线程里直接调用`}`,
        });
    });
    return { st, items };
  }
  // ========== 画 ==========
  const badge = (id, m) => {
    const b = el('i', 'badge k-' + m.kind + (R.seen(m.key) ? ' seen' : ''), String(m.no));
    b.title = R.seen(m.key) ? _`看过了` : _`第 ` + m.no + _` 处`;
    return b;
  };
  const lost = s => O[s.id] && O[s.id].s.bad && D.st[s.id] !== 'deleted';
  function stepNode(s) {
    const m = R && R.marks[s.id],
      dia = s.kind === 'if' || s.kind === 'guard',
      n = el(
        'div',
        `step${dia ? ' dia' : ''}${dia && s.t.length > 12 ? ' tall' : ''} ${m ? 'k-' + m.kind : D.st[s.id] || ''}${lost(s) && !(m && m.kind === 'gone') ? ' lost' : ''}`,
      );
    n.dataset.step = s.id;
    n.tabIndex = 0;
    n.setAttribute('role', 'button');
    if (dia)
      n.innerHTML =
        '<svg viewBox="0 0 100 100" preserveAspectRatio="none"><polygon points="50,1 99.5,50 50,99 .5,50"/></svg>';
    if (m && m.no) n.append(badge(s.id, m));
    if (m && m.was && m.was.t) n.append(el('s', 'was', m.was.t));
    n.append(el('span', 't', s.t));
    if (s.c) n.append(el('code', '', s.c));
    if (m) n.append(el('span', 'chip mk', MARK[m.kind] + (m.moved && m.kind !== 'move' ? _`，也挪了位置` : '')));
    if (lost(s) && !(m && m.kind === 'gone')) n.append(el('span', 'chip lost', _`代码里找不到了`));
    if (s.shared) {
      const c = el('span', 'chip shared', _`共享 ` + s.shared + _`（加锁）`);
      c.dataset.shared = s.shared;
      n.append(c);
    }
    if (s.off) n.append(el('span', 'chip off', s.off));
    if (!ro() && s.kind !== 'loop' && !s.del) {
      const p = el('i', 'port');
      p.title = _`按住拉线到别的函数`;
      n.append(p);
    }
    return n;
  }
  function arrow(label, long) {
    const a = el('div', 'arrow' + (long ? ' long' : ''));
    if (label) a.append(el('i', '', label));
    return a;
  }
  function column(steps, key) {
    const col = el('div', 'col');
    col.dataset.list = key;
    if (!steps.length) col.append(el('div', 'empty', _`把步骤拖到这里`));
    steps.forEach((s, i) => {
      if (i) {
        const g = steps[i - 1].kind === 'guard';
        col.append(arrow(g ? _`是` : '', g));
      }
      const it = el('div', 'item');
      it.dataset.item = s.id;
      col.append(it);
      if (s.kind === 'loop') {
        const b = el('div', 'loop');
        b.append(stepNode(s), column(s.body, s.id + ':body'));
        it.append(b);
      } else if (s.kind === 'guard') {
        const g = el('div', 'guard'),
          no = el('span', 'no', s.no),
          was = R && R.marks[s.id]?.was?.no;
        no.dataset.no = s.id;
        if (was) no.prepend(el('s', 'was', was));
        g.append(stepNode(s), no);
        it.append(g);
      } else if (s.kind === 'if') {
        const b = el('div', 'branches' + (i < steps.length - 1 ? ' merge' : ''));
        [
          [_`否`, 'no'],
          [_`是`, 'yes'],
        ].forEach(([w, k]) => {
          const c = el('div', 'branch');
          c.append(arrow(w), column(s[k], s.id + ':' + k));
          b.append(c);
        });
        it.append(stepNode(s), b);
      } else it.append(stepNode(s));
    });
    return col;
  }
  const NS = 'http://www.w3.org/2000/svg',
    svg = document.createElementNS(NS, 'svg'),
    ins = el('div');
  ins.id = 'ins';
  function sv(tag, attrs) {
    const e = document.createElementNS(NS, tag);
    for (const k in attrs) e.setAttribute(k, attrs[k]);
    return e;
  }
  function render() {
    collect();
    nodes = {};
    if (only && !T.order.includes(only)) only = null;
    world.replaceChildren(
      svg,
      ins,
      ...doc.fns.map(f => {
        const n = el('section', `fn${OF[f.id] ? '' : ' added'}${f.del ? ' deleted' : ''}`),
          [fill, stroke] = T.color(f.id),
          th = [...T.th[f.id]];
        n.dataset.fn = f.id;
        n.style.setProperty('--f', fill);
        n.style.setProperty('--s', stroke);
        let br = false;
        walk(f.steps, l =>
          l.forEach(s => {
            if (s.kind === 'if') br = true;
          }),
        );
        n.style.width = (f.w || (br ? 400 : 290)) + 'px';
        n.style.left = (f.x || 0) + 'px';
        n.style.top = (f.y || 0) + 'px';
        if (T.own[f.id]) n.append(el('div', 'thread', _`线程：` + T.own[f.id]));
        if (only) n.classList.add(T.th[f.id].has(only) ? 'hot' : 'dim');
        n.append(el('h2', '', f.title));
        const fm = R && R.fnm[f.id];
        if (fm) {
          n.classList.add('k-' + fm.kind);
          if (fm.no) n.append(badge(f.id, fm));
          if (fm.kind !== 'chg')
            n.append(el('span', 'chip mk', { new: _`新函数`, gone: _`删掉的函数`, quiet: MARK.quiet }[fm.kind]));
        }
        if (f.sub) n.append(el('div', 'sub', f.sub));
        if (th.length > 1) n.append(el('div', 'also', _`也被这些线程调用：` + th.slice(1).join('、')));
        const c = column(f.steps, f.id);
        c.classList.add('steps');
        n.append(c);
        if (!ro()) n.append(el('div', 'resize'));
        return (nodes[f.id] = n);
      }),
    );
    hooks.threads && hooks.threads();
    mark();
  }
  function mark() {
    $$('.sel').forEach(e => e.classList.remove('sel'));
    if (!sel) return;
    const n = sel.type === 'step' ? $(`.step[data-step="${sel.id}"]`) : sel.type === 'fn' ? nodes[sel.id] : null;
    if (n) n.classList.add('sel');
  }

  // ========== 排版：每深一层调用往右一列，被调函数对齐调用它的那一步 ==========
  const GAP = 100;
  function rel(node, box) {
    // 元素相对函数框的位置，去掉缩放
    const a = node.getBoundingClientRect(),
      b = box.getBoundingClientRect();
    return { x: (a.left - b.left) / view.k, y: (a.top - b.top) / view.k, w: a.width / view.k, h: a.height / view.k };
  }
  function autoLayout() {
    const depth = {},
      colW = [],
      calls = id =>
        links
          .filter(l => l.f.id === id)
          .sort(
            (a, b) =>
              rel($(`.step[data-step="${a.s.id}"]`), nodes[id]).y - rel($(`.step[data-step="${b.s.id}"]`), nodes[id]).y,
          );
    const dive = (id, d) => {
      if (id in depth) return;
      depth[id] = d;
      colW[d] = Math.max(colW[d] || 0, nodes[id].offsetWidth);
      calls(id).forEach(l => dive(l.to, d + 1));
    };
    if (nodes[G.root]) dive(G.root, 0);
    doc.fns.forEach(f => dive(f.id, 0));
    const colX = [];
    colW.reduce((x, w, i) => ((colX[i] = x), x + w + GAP), 0);
    const bottom = colW.map(() => 40),
      done = new Set();
    const place = (id, want) => {
      if (done.has(id)) return;
      done.add(id);
      const d = depth[id],
        y = Math.max(want, bottom[d]);
      F[id].x = colX[d];
      F[id].y = Math.round(y);
      bottom[d] = y + nodes[id].offsetHeight + 56;
      calls(id).forEach(l => {
        const r = rel($(`.step[data-step="${l.s.id}"]`), nodes[id]);
        place(l.to, y + r.y + r.h / 2 - 60);
      });
    };
    if (nodes[G.root]) place(G.root, 40);
    doc.fns.forEach(f => place(f.id, 0));
    doc.fns.forEach(f => {
      nodes[f.id].style.left = f.x + 'px';
      nodes[f.id].style.top = f.y + 'px';
    });
  }
  const boxOf = f => {
    const n = nodes[f.id];
    return { id: f.id, x: f.x, y: f.y, r: f.x + n.offsetWidth, b: f.y + n.offsetHeight };
  };
  function resolve(prio) {
    // 框变高或挪动后，把压住的框往下推开
    for (let k = 0; k < 200; k++) {
      let hit = null;
      const bs = doc.fns.map(boxOf);
      for (let i = 0; i < bs.length && !hit; i++)
        for (let j = i + 1; j < bs.length; j++) {
          const a = bs[i],
            b = bs[j];
          if (a.x < b.r + 10 && b.x < a.r + 10 && a.y < b.b + 34 && b.y < a.b + 34) {
            hit = [a, b];
            break;
          }
        }
      if (!hit) return;
      let [up, low] = hit[0].y <= hit[1].y ? hit : [hit[1], hit[0]];
      if (low.id === prio) [up, low] = [low, up];
      F[low.id].y = Math.round(up.b + 36);
      nodes[low.id].style.top = F[low.id].y + 'px';
    }
  }

  function arrange() {
    // 用户手动摆过就照他的摆法，新出现的函数放到调用它的函数右边
    const at = (layout.manual && layout.at) || {};
    if (!doc.fns.some(f => at[f.id])) return autoLayout();
    doc.fns.forEach(f => {
      if (at[f.id]) Object.assign(f, at[f.id]);
    });
    doc.fns.forEach(f => {
      if (at[f.id]) return;
      const l = links.find(l => l.to === f.id && l.f.x != null);
      f.x = l ? l.f.x + nodes[l.f.id].offsetWidth + GAP : 0;
      f.y = l ? l.f.y : 40;
    });
    render();
    resolve();
  }

  // ========== 走线 ==========
  function route() {
    svg.replaceChildren();
    const boxes = doc.fns.map(boxOf),
      B = Object.fromEntries(boxes.map(b => [b.id, b])),
      used = [],
      groups = {};
    const crosses = (p, skip) =>
      p.some(
        (q, i) =>
          i &&
          boxes.some(b => {
            const a = p[i - 1];
            if (b.id === skip && i === 1) return false;
            return (
              Math.max(a[0], q[0]) > b.x + 1 &&
              Math.min(a[0], q[0]) < b.r - 1 &&
              Math.max(a[1], q[1]) > b.y + 1 &&
              Math.min(a[1], q[1]) < b.b - 1
            );
          }),
      );
    links.forEach(l => {
      const r = rel($(`.step[data-step="${l.s.id}"]`), nodes[l.f.id]),
        sb = B[l.f.id];
      Object.assign(l, { sb, tb: B[l.to], lx: sb.x + r.x, sx: sb.x + r.x + r.w, sy: sb.y + r.y + r.h / 2 });
      l.ty = clamp(l.sy, l.tb.y + 18, l.tb.b - 12);
      (groups[l.tb.x] = groups[l.tb.x] || []).push(l);
    });
    Object.values(groups).forEach(g =>
      g
        .sort((a, b) => a.sy - b.sy)
        .forEach((l, i) => {
          const x = l.tb.x - 24 - ((i + 1) * 54) / (g.length + 1),
            p =
              Math.abs(l.ty - l.sy) < 1
                ? [
                    [l.sx, l.sy],
                    [l.tb.x, l.ty],
                  ]
                : [
                    [l.sx, l.sy],
                    [x, l.sy],
                    [x, l.ty],
                    [l.tb.x, l.ty],
                  ];
          if (x > l.sb.r + 4 && !crosses(p, l.sb.id)) {
            l.p = p;
            used.push(p);
          } else l.p = null;
        }),
    );
    links.forEach(l => {
      if (!l.p) {
        l.p = detour(l, boxes, used);
        used.push(l.p);
      }
      const color =
        l.c.del || l.dead
          ? '#c0392b'
          : l.c.fresh || !O[l.s.id] || !O[l.s.id].s.calls.some(c => c.to === l.to)
            ? '#2c7a3d'
            : l.rel
              ? T.color(l.to)[1]
              : '#1b1b1b';
      const on = sel && sel.type === 'link' && sel.id === l.s.id && sel.to === l.to,
        d = 'M' + l.p.map(q => q.join(' ')).join('L'),
        n = l.p.length,
        [ex, ey] = l.p[n - 1],
        dir = l.p[n - 2][0] < ex ? -1 : 1;
      const g = sv('g', { opacity: only && !(T.th[l.f.id].has(only) && T.th[l.to].has(only)) ? 0.15 : 1 });
      g.append(
        sv('path', {
          class: 'line' + (on ? ' on' : ''),
          d,
          stroke: on ? '#1f6feb' : color,
          'stroke-dasharray': l.rel || l.c.del ? '6 4' : 'none',
        }),
        sv('path', { d: `M${ex} ${ey}l${9 * dir} -4.5v9z`, fill: on ? '#1f6feb' : color }),
      );
      const hit = sv('path', { class: 'hit', d });
      hit.dataset.link = l.s.id;
      hit.dataset.to = l.to;
      g.append(hit);
      const label = l.c.del ? _`断开` : l.rel;
      if (label) {
        const t = sv('text', {
          x: ex + 12 * dir,
          y: ey - 6,
          'font-size': 11.5,
          fill: color,
          'text-anchor': dir < 0 ? 'end' : 'start',
        });
        t.textContent = label;
        g.append(t);
      }
      svg.append(g);
    });
  }
  function detour(l, boxes, used) {
    // 挡路时绕开所有框，尽量少拐弯
    const M = 14,
      xs = new Set(),
      ys = new Set([l.sy, l.ty]);
    boxes.forEach(b => {
      [b.x - M, b.x - 2 * M, b.r + M, b.r + 2 * M].forEach(v => xs.add(v));
      [b.y - M - 26, b.b + M].forEach(v => ys.add(v));
    });
    const X = [...xs].sort((a, b) => a - b),
      Y = [...ys].sort((a, b) => a - b),
      W = X.length,
      H = Y.length,
      cost = new Float64Array(W * H * 2).fill(Infinity),
      prev = new Int32Array(W * H * 2).fill(-1),
      heap = [];
    const inside = (x, y) => boxes.some(b => x > b.x - 4 && x < b.r + 4 && y > b.y - 4 && y < b.b + 4);
    const busy = (a, b, v) =>
      used.some(p =>
        p.some((q, i) => {
          if (!i) return false;
          const o = p[i - 1];
          return v
            ? Math.abs(o[0] - a[0]) < 3 &&
                Math.abs(q[0] - a[0]) < 3 &&
                Math.max(o[1], q[1]) > Math.min(a[1], b[1]) &&
                Math.min(o[1], q[1]) < Math.max(a[1], b[1])
            : Math.abs(o[1] - a[1]) < 3 &&
                Math.abs(q[1] - a[1]) < 3 &&
                Math.max(o[0], q[0]) > Math.min(a[0], b[0]) &&
                Math.min(o[0], q[0]) < Math.max(a[0], b[0]);
        }),
      );
    const push = (c, s) => {
      let i = heap.push([c, s]) - 1;
      while (i) {
        const p = (i - 1) >> 1;
        if (heap[p][0] <= heap[i][0]) break;
        [heap[p], heap[i]] = [heap[i], heap[p]];
        i = p;
      }
    };
    const pop = () => {
      const top = heap[0],
        e = heap.pop();
      if (heap.length) {
        heap[0] = e;
        for (let i = 0; ;) {
          let m = i;
          for (const c of [2 * i + 1, 2 * i + 2]) if (c < heap.length && heap[c][0] < heap[m][0]) m = c;
          if (m === i) break;
          [heap[m], heap[i]] = [heap[i], heap[m]];
          i = m;
        }
      }
      return top;
    };
    const at = (x, y, d) => (Y.indexOf(y) * W + X.indexOf(x)) * 2 + d,
      seed = (x, extra) => {
        if (inside(x, l.sy)) return;
        const s = at(x, l.sy, 0);
        cost[s] = extra;
        push(extra, s);
      };
    seed(l.sb.r + M, 0);
    if (l.lx - l.sb.x < 30) seed(l.sb.x - M, 20);
    const goals = [at(l.tb.x - M, l.ty, 0), at(l.tb.r + M, l.ty, 0)];
    let end = -1;
    while (heap.length) {
      const [c, s] = pop();
      if (c > cost[s]) continue;
      if (goals.includes(s)) {
        end = s;
        break;
      }
      const d = s & 1,
        n = s >> 1,
        x = n % W,
        y = (n / W) | 0;
      for (const [dx, dy] of [
        [1, 0],
        [-1, 0],
        [0, 1],
        [0, -1],
      ]) {
        const a = x + dx,
          b = y + dy,
          nd = dy ? 1 : 0;
        if (a < 0 || b < 0 || a >= W || b >= H) continue;
        if (
          inside(X[a], Y[b]) ||
          boxes.some(
            q =>
              Math.max(X[x], X[a]) > q.x &&
              Math.min(X[x], X[a]) < q.r &&
              Math.max(Y[y], Y[b]) > q.y &&
              Math.min(Y[y], Y[b]) < q.b,
          )
        )
          continue;
        const v =
            c +
            Math.abs(X[a] - X[x]) +
            Math.abs(Y[b] - Y[y]) +
            (nd !== d ? 40 : 0) +
            (busy([X[x], Y[y]], [X[a], Y[b]], nd) ? 60 : 0),
          t = (b * W + a) * 2 + nd;
        if (v < cost[t]) {
          cost[t] = v;
          prev[t] = s;
          push(v, t);
        }
      }
    }
    if (end < 0)
      return [
        [l.sx, l.sy],
        [l.tb.x, l.ty],
      ];
    const pts = [];
    for (let s = end; s >= 0; s = prev[s]) pts.unshift([X[(s >> 1) % W], Y[((s >> 1) / W) | 0]]);
    pts.unshift([pts[0][0] > l.sb.x ? l.sx : l.lx, l.sy]);
    pts.push([pts.at(-1)[0] < l.tb.x ? l.tb.x : l.tb.r, l.ty]);
    return pts.filter(
      (p, i) =>
        !i ||
        i === pts.length - 1 ||
        !((pts[i - 1][0] === p[0] && p[0] === pts[i + 1][0]) || (pts[i - 1][1] === p[1] && p[1] === pts[i + 1][1])),
    );
  }

  // ========== 视角 ==========
  function apply() {
    world.style.transform = `translate(${view.x}px,${view.y}px) scale(${view.k})`;
    const v = root;
    hooks.view && hooks.view(view);
    v.style.backgroundSize = `${20 * view.k}px ${20 * view.k}px`;
    v.style.backgroundPosition = `${view.x}px ${view.y}px`;
    v.style.backgroundImage = view.k < 0.45 ? 'none' : '';
    bar();
  }
  let anim = 0;
  function glide(to, now) {
    // 视角平滑移过去，用户才知道自己被带到了哪
    cancelAnimationFrame(anim);
    if (now || matchMedia('(prefers-reduced-motion:reduce)').matches) {
      Object.assign(view, to);
      return apply();
    }
    const from = { ...view },
      t0 = performance.now(),
      step = t => {
        const p = clamp((t - t0) / 260, 0, 1),
          e = 1 - (1 - p) ** 3;
        for (const k of ['x', 'y', 'k']) view[k] = from[k] + (to[k] - from[k]) * e;
        apply();
        if (p < 1) anim = requestAnimationFrame(step);
      };
    anim = requestAnimationFrame(step);
  }
  let fitted = false; // 正看着全图：窗口或两边的栏变宽变窄时，跟着重新居中
  function fit(now, some) {
    const v = root,
      bs = doc.fns.filter(f => !some || some.has(f.id)).map(boxOf);
    if (!bs.length) return glide({ x: v.clientWidth / 2, y: v.clientHeight / 3, k: 1 }, now);
    const x = Math.min(...bs.map(b => b.x)) - 24,
      y = Math.min(...bs.map(b => b.y)) - 48,
      w = Math.max(...bs.map(b => b.r)) + 24 - x,
      H = Math.max(...bs.map(b => b.b)) + 24 - y,
      room = v.clientHeight - (ro() ? 0 : 64),
      edge = Math.min(20, v.clientWidth / 30),
      k = Math.min((v.clientWidth - edge * 2) / w, (room - edge) / H, 1);
    glide({ k, x: (v.clientWidth - w * k) / 2 - x * k, y: (room - H * k) / 2 - y * k }, now);
    fitted = !some;
  }
  new ResizeObserver(() => {
    if (G && fitted && root.clientWidth && $doc('#stage').dataset.show === 'canvas') fit(true);
  }).observe(root);
  // 只看一个线程：别的函数变淡，画布移过去；传 null 恢复
  function showThread(name) {
    only = T.order.includes(name) ? name : null;
    doc.fns.forEach(f => {
      const has = only && T.th[f.id].has(only);
      nodes[f.id].classList.toggle('hot', !!has);
      nodes[f.id].classList.toggle('dim', !!only && !has);
    });
    route();
    fit(false, only ? new Set(doc.fns.filter(f => T.th[f.id].has(only)).map(f => f.id)) : null);
    hooks.threads && hooks.threads();
  }
  function zoomAt(f, x, y) {
    cancelAnimationFrame(anim);
    fitted = false;
    const k = clamp(view.k * f, 0.12, 2.5);
    view.x = x - ((x - view.x) * k) / view.k;
    view.y = y - ((y - view.y) * k) / view.k;
    view.k = k;
    apply();
  }
  function focusFn(id, step) {
    const n = nodes[id],
      v = root;
    if (!n) return;
    const k = clamp(v.clientHeight / (n.offsetHeight + 110), 0.62, 1),
      s = step && $(`.step[data-step="${step}"]`),
      y = s
        ? F[id].y + rel(s, n).y + rel(s, n).h / 2
        : n.offsetHeight * k > v.clientHeight - 60
          ? F[id].y - 50 + v.clientHeight / 2 / k
          : F[id].y + n.offsetHeight / 2;
    fitted = false;
    glide({ k, x: v.clientWidth / 2 - (F[id].x + n.offsetWidth / 2) * k, y: v.clientHeight / 2 - y * k });
    $$('.lit').forEach(e => e.classList.remove('lit'));
    n.classList.add('lit');
  }
  const toWorld = (cx, cy) => {
    const r = root.getBoundingClientRect();
    return { x: (cx - r.left - view.x) / view.k, y: (cy - r.top - view.y) / view.k };
  };

  // ========== 底部工具坞：左边是能拖的新块，选中东西后右边出现能做的事 ==========
  const SHAPES = [
    ['step', _`步骤`],
    ['if', _`判断`],
    ['loop', _`循环`],
    ['fn', _`函数`],
  ];
  function bar() {
    const b = dock;
    if (ro()) {
      if (mode !== 'review') b.hidden = true;
      return;
    }
    b.hidden = false;
    const parts = SHAPES.map(([k, t]) => {
      const n = el('button', 'shape s-' + k);
      n.dataset.new = k;
      n.title = _`拖进画布，新建一个${t}`;
      n.append(el('i'), el('span', '', t));
      return n;
    });
    const add = (t, fn, on) => {
      const x = el('button', on ? 'act on' : 'act', t);
      x.onclick = fn;
      parts.push(x);
    };
    if (sel && !editing && !(drag && drag.on) && exists(sel)) {
      parts.push(el('hr'));
      if (sel.type === 'link') {
        const l = links.find(l => l.s.id === sel.id && l.to === sel.to);
        add(_`直接调用`, () => change(() => (l.c.rel = '')), !l.rel);
        add(_`开新线程`, () => change(() => (l.c.rel = l.c.rel || _`开线程`)), !!l.rel);
        add(l.c.del ? _`恢复` : _`删除`, remove);
      } else {
        const dead = sel.type === 'fn' ? F[sel.id].del : S[sel.id].s.del;
        if (!dead) {
          add(sel.type === 'fn' ? _`改名` : _`改字`, () => startEdit(sel));
          add(sel.type === 'fn' ? _`末尾加一步` : _`下面加一步`, () => {
            const s = newStep('step'),
              q = sel;
            change(() => {
              if (q.type === 'fn') F[q.id].steps.push(s);
              else S[q.id].l.splice(S[q.id].i + 1, 0, s);
            });
            pick({ type: 'step', id: s.id });
            startEdit(sel);
          });
        }
        add(dead ? _`恢复` : _`删除`, remove);
      }
    }
    b.replaceChildren(...parts);
  }
  function remove() {
    const q = sel;
    if (ro() || !q || !exists(q)) return;
    if (q.type === 'link') {
      const l = links.find(l => l.s.id === q.id && l.to === q.to),
        was = O[q.id] && O[q.id].s.calls.some(c => c.to === q.to);
      if (!was) sel = null;
      change(() => {
        if (was) l.c.del = !l.c.del;
        else l.s.calls = l.s.calls.filter(c => c !== l.c);
      });
    } else if (q.type === 'fn') {
      const own = OF[q.id];
      if (!own) sel = null;
      change(() => {
        if (own) F[q.id].del = !F[q.id].del;
        else {
          // 删新框时，里面原有的步骤放回原处
          walk(F[q.id].steps, l => l.forEach(s => O[s.id] && back(s)));
          doc.fns = doc.fns.filter(f => f.id !== q.id);
          doc.fns.forEach(f => walk(f.steps, l => l.forEach(s => (s.calls = s.calls.filter(c => c.to !== q.id)))));
        }
      });
    } else {
      const at = S[q.id],
        own = O[q.id];
      if (!own) sel = null;
      change(() => {
        if (own) at.s.del = !at.s.del;
        else {
          KIDS.forEach(k => Array.isArray(at.s[k]) && walk(at.s[k], l => l.forEach(s => O[s.id] && back(s))));
          at.l.splice(at.l.indexOf(at.s), 1);
        }
      });
    }
  }
  function back(s) {
    const o = O[s.id],
      [p, k] = o.key.split(':'),
      l = k ? S[p] && S[p].s[k] : F[p] && F[p].steps;
    if (l) l.splice(Math.min(o.i, l.length), 0, clone(s));
  }
  function pick(q, quiet) {
    sel = q;
    canvas.picked && canvas.picked(q);
    mark();
    route();
    bar();
    if (!quiet && hooks.select) hooks.select(q);
  }

  // ========== 双击改字 ==========
  function startEdit(q, no) {
    if (ro()) return;
    const n = no
      ? $(`[data-no="${q.id}"]`)
      : q.type === 'fn'
        ? $('h2', nodes[q.id])
        : q.type === 'step'
          ? $(`.step[data-step="${q.id}"] .t`)
          : null;
    if (!n) return;
    const old = n.textContent;
    let done = false;
    n.contentEditable = 'plaintext-only';
    if (n.contentEditable !== 'plaintext-only') n.contentEditable = 'true';
    const end = ok => {
      if (done) return;
      done = true;
      editing = null;
      const v = n.textContent.replace(/\s+/g, ' ').trim();
      n.removeAttribute('contenteditable');
      n.textContent = old;
      if (ok && v && v !== old)
        change(() => {
          if (no) S[q.id].s.no = v;
          else if (q.type === 'fn') F[q.id].title = v;
          else S[q.id].s.t = v;
        });
      else bar();
    };
    editing = end;
    bar();
    n.focus();
    getSelection().selectAllChildren(n);
    n.onblur = () => end(true);
    n.onkeydown = e => {
      e.stopPropagation();
      if (e.key === 'Enter' && !e.isComposing) {
        e.preventDefault();
        end(true);
      }
      if (e.key === 'Escape') end(false);
    };
  }

  // ========== 鼠标：拖框、拖步骤、拉线、从左侧拖新块、改宽度、平移 ==========
  let drag = null;
  const tip = (t, e) => {
    const n = $doc('#tip');
    n.style.display = t ? 'block' : 'none';
    if (t) {
      n.textContent = t;
      n.style.left = e.clientX + 14 + 'px';
      n.style.top = e.clientY + 18 + 'px';
    }
  };
  root.addEventListener('pointerdown', e => {
    cancelAnimationFrame(anim);
    if (e.button || e.target.closest('[contenteditable]')) return;
    if (editing) {
      editing(true);
      return;
    }
    const q = s => e.target.closest(s),
      d = { sx: e.clientX, sy: e.clientY };
    let n;
    if ((n = q('[data-new]')))
      Object.assign(d, { kind: n.dataset.new === 'fn' ? 'newfn' : 'step', fresh: n.dataset.new, node: n });
    else if (q('.dock,.zoom')) return;
    else if (q('.port')) Object.assign(d, { kind: 'wire', id: q('.step').dataset.step });
    else if ((n = q('.hit')))
      Object.assign(d, {
        kind: 'pan',
        click: { type: 'link', id: n.dataset.link, to: n.dataset.to },
        vx: view.x,
        vy: view.y,
      });
    else if ((n = q('.resize'))) Object.assign(d, { kind: 'width', id: q('.fn').dataset.fn, w: q('.fn').offsetWidth });
    else if ((n = q('.step')))
      Object.assign(d, { kind: 'step', id: n.dataset.step, node: n, click: { type: 'step', id: n.dataset.step } });
    else if ((n = q('.fn')))
      Object.assign(d, {
        kind: 'fn',
        id: n.dataset.fn,
        click: { type: 'fn', id: n.dataset.fn },
        x: F[n.dataset.fn].x,
        y: F[n.dataset.fn].y,
      });
    else Object.assign(d, { kind: 'pan', click: null, vx: view.x, vy: view.y });
    if (ro() && d.kind !== 'pan') Object.assign(d, { kind: 'pan', vx: view.x, vy: view.y });
    drag = d;
  });
  function dropSpot(e) {
    // 鼠标落在哪个函数的第几步
    const fn = $$('.fn').find(n => {
      const r = n.getBoundingClientRect();
      return e.clientX >= r.left && e.clientX <= r.right && e.clientY >= r.top && e.clientY <= r.bottom;
    });
    if (!fn) return null;
    const mine = drag.id && $(`[data-item="${drag.id}"]`),
      cols = $$('.col[data-list]', fn).filter(c => !(mine && mine.contains(c)));
    const area = c => {
      const r = c.getBoundingClientRect();
      return r.width * r.height;
    };
    const col =
      cols
        .filter(c => {
          const r = c.getBoundingClientRect();
          return (
            e.clientX >= r.left - 6 && e.clientX <= r.right + 6 && e.clientY >= r.top - 8 && e.clientY <= r.bottom + 8
          );
        })
        .sort((a, b) => area(a) - area(b))[0] || cols[0];
    const items = $$(':scope>.item', col),
      i = items.filter(n => {
        const r = n.getBoundingClientRect();
        return (r.top + r.bottom) / 2 < e.clientY;
      }).length;
    const cr = col.getBoundingClientRect(),
      y = !items.length
        ? cr.top
        : i < items.length
          ? items[i].getBoundingClientRect().top - 9 * view.k
          : items.at(-1).getBoundingClientRect().bottom + 6 * view.k;
    return { key: col.dataset.list, i, fn: fn.dataset.fn, at: toWorld(cr.left, y), w: cr.width / view.k };
  }
  const listOf = key => {
    const [p, k] = key.split(':');
    return k ? S[p].s[k] : F[p].steps;
  };
  const overFn = e => {
    const n = document.elementsFromPoint(e.clientX, e.clientY).find(n => n.closest && n.closest('.fn'));
    return n && n.closest('.fn').dataset.fn;
  };
  const inView = e => {
    const r = root.getBoundingClientRect();
    return e.clientX > r.left && e.clientX < r.right && e.clientY > r.top && e.clientY < r.bottom;
  };
  addEventListener('pointermove', e => {
    const d = drag;
    if (!d) return;
    const dx = e.clientX - d.sx,
      dy = e.clientY - d.sy;
    if (!d.on) {
      if (Math.hypot(dx, dy) < 5) return;
      d.on = true;
      bar();
      document.body.style.userSelect = 'none';
      if (d.kind === 'pan') {
        fitted = false;
        root.classList.add('pan');
      }
      if (d.kind === 'step' || d.kind === 'newfn') {
        const r = d.node.getBoundingClientRect(),
          k = d.fresh ? 1 : view.k;
        d.ghost = d.node.cloneNode(true);
        d.ghost.id = 'ghost';
        d.ghost.style.width = r.width / k + 'px';
        d.ghost.style.transform = `scale(${k})`;
        if (d.fresh)
          d.ghost.style.cssText += ';background:#fff;border:1px solid #1b1b1b;padding:5px 0;text-align:center';
        d.ox = d.sx - r.left;
        d.oy = d.sy - r.top;
        document.body.append(d.ghost);
        if (!d.fresh) $(`[data-item="${d.id}"]`).classList.add('dragging');
      }
    }
    if (d.kind === 'pan') {
      view.x = d.vx + dx;
      view.y = d.vy + dy;
      apply();
    }
    if (d.kind === 'fn') {
      const f = F[d.id];
      if (!d.saved) d.saved = JSON.stringify(doc);
      f.x = Math.round(d.x + dx / view.k);
      f.y = Math.round(d.y + dy / view.k);
      nodes[d.id].style.left = f.x + 'px';
      nodes[d.id].style.top = f.y + 'px';
      nodes[d.id].style.zIndex = 1;
      route();
    }
    if (d.kind === 'width') {
      const f = F[d.id];
      if (!d.saved) d.saved = JSON.stringify(doc);
      f.w = Math.round(clamp(d.w + dx / view.k, 220, 900));
      nodes[d.id].style.width = f.w + 'px';
      route();
    }
    if (d.ghost) {
      d.ghost.style.left = e.clientX - d.ox + 'px';
      d.ghost.style.top = e.clientY - d.oy + 'px';
    }
    if (d.kind === 'step') {
      d.spot = inView(e) ? dropSpot(e) : null;
      ins.style.display = d.spot ? 'block' : 'none';
      if (d.spot) {
        ins.style.left = d.spot.at.x + 'px';
        ins.style.top = d.spot.at.y - 2 + 'px';
        ins.style.width = d.spot.w + 'px';
      }
      tip(!inView(e) ? '' : d.spot ? _`放进 ${F[d.spot.fn].title}` : _`放到空白处：装进一个新函数`, e);
    }
    if (d.kind === 'wire') {
      const l = $(`.step[data-step="${d.id}"]`).getBoundingClientRect(),
        a = toWorld(l.right, (l.top + l.bottom) / 2),
        b = toWorld(e.clientX, e.clientY);
      $$('.temp', svg).forEach(x => x.remove());
      svg.append(
        sv('path', { class: 'line temp', d: `M${a.x} ${a.y}L${b.x} ${b.y}`, stroke: '#1f6feb', 'stroke-width': 2 }),
      );
      const t = overFn(e);
      d.to = t && t !== S[d.id].f.id ? t : null;
      $$('.target').forEach(n => n.classList.remove('target'));
      if (d.to) nodes[d.to].classList.add('target');
      tip(d.to ? _`调用 ${F[d.to].title}` : t ? '' : _`松手：新建一个函数并连上`, e);
      d.blank = !t;
    }
  });
  function stop() {
    const d = drag;
    drag = null;
    tip('');
    ins.style.display = 'none';
    if (d && d.ghost) d.ghost.remove();
    root.classList.remove('pan');
    document.body.style.userSelect = '';
    $$('.dragging,.target').forEach(n => n.classList.remove('dragging', 'target'));
    $$('.temp', svg).forEach(n => n.remove());
    return d;
  }
  addEventListener('pointerup', e => {
    if (!drag) return;
    const d = stop();
    if (!d.on) {
      if (!d.fresh && 'click' in d) pick(d.click);
      return;
    }
    const w = toWorld(e.clientX, e.clientY);
    if (d.kind === 'pan') bar();
    if (d.saved) {
      undo.push(d.saved);
      redo = [];
      layout.manual = true;
      refresh(d.id);
    }
    if (d.kind === 'newfn' && inView(e)) {
      const f = newFn(w.x - 40, w.y - 15, [newStep('step', _`第一步`)]);
      change(() => doc.fns.push(f), f.id);
      pick({ type: 'fn', id: f.id });
      startEdit(sel);
    }
    if (d.kind === 'step' && inView(e)) {
      const from = d.id && S[d.id];
      if (d.spot) {
        const l = listOf(d.spot.key);
        let i = d.spot.i;
        if (from && from.l === l && from.i < i) i--;
        if (!(from && from.l === l && from.i === i)) {
          const s = from ? from.s : newStep(d.fresh);
          change(() => {
            if (from) from.l.splice(from.i, 1);
            l.splice(i, 0, s);
          }, d.spot.fn);
          pick({ type: 'step', id: s.id });
          if (!from) startEdit(sel);
        } else bar();
      } else {
        const s = from ? from.s : newStep(d.fresh),
          f = newFn(w.x - 145, w.y - 40, [s]);
        change(() => {
          if (from) from.l.splice(from.i, 1);
          doc.fns.push(f);
        }, f.id);
        pick({ type: 'fn', id: f.id });
        startEdit(sel);
      }
    }
    if (d.kind === 'wire') {
      const s = S[d.id].s;
      if (d.to) {
        const old = s.calls.find(c => c.to === d.to);
        change(() => {
          if (old) delete old.del;
          else s.calls.push({ to: d.to, rel: '' });
        });
        pick({ type: 'link', id: s.id, to: d.to });
      } else if (d.blank && inView(e)) {
        const f = newFn(w.x, w.y - 18, [newStep('step', _`第一步`)]);
        change(() => {
          doc.fns.push(f);
          s.calls.push({ to: f.id, rel: '' });
        }, f.id);
        pick({ type: 'fn', id: f.id });
        startEdit(sel);
      }
    }
  });
  addEventListener('pointercancel', () => {
    const d = stop();
    if (d && d.saved) doc = JSON.parse(d.saved);
    refresh();
  });
  world.addEventListener('dblclick', e => {
    const no = e.target.closest('[data-no]'),
      s = e.target.closest('.step'),
      h = e.target.closest('h2');
    if (editing) return;
    if (no) startEdit({ type: 'step', id: no.dataset.no }, true);
    else if (s) startEdit({ type: 'step', id: s.dataset.step });
    else if (h) startEdit({ type: 'fn', id: h.closest('.fn').dataset.fn });
  });
  world.addEventListener('mouseover', e => {
    const c = e.target.closest('[data-shared]');
    $$('.shared-lit').forEach(x => x.classList.remove('shared-lit'));
    if (c) $$(`[data-shared="${c.dataset.shared}"]`).forEach(x => x.closest('.step').classList.add('shared-lit'));
  });
  root.addEventListener(
    'wheel',
    e => {
      e.preventDefault();
      if (editing) editing(true);
      const r = root.getBoundingClientRect();
      zoomAt(Math.exp(-e.deltaY * 0.0015), e.clientX - r.left, e.clientY - r.top);
    },
    { passive: false },
  );
  addEventListener('keydown', e => {
    if (
      !main ||
      !G ||
      $doc('#stage').dataset.show !== 'canvas' ||
      e.target.closest('input,textarea,[contenteditable],dialog,#panel,#nav')
    )
      return;
    const c = e.ctrlKey || e.metaKey,
      k = e.key.toLowerCase();
    if (c && k === 'z' && !e.shiftKey) {
      e.preventDefault();
      travel(undo, redo);
    } else if (c && (k === 'y' || k === 'z')) {
      e.preventDefault();
      travel(redo, undo);
    } else if (k === 'delete' || k === 'backspace') {
      e.preventDefault();
      remove();
    } else if (k === 'escape') {
      if (drag) {
        const d = stop();
        if (d.saved) {
          doc = JSON.parse(d.saved);
          refresh();
        }
      } else {
        pick(null);
        if (only) showThread(null);
      }
    } else if ((k === 'enter' || k === ' ') && e.target.matches('.step')) {
      e.preventDefault();
      const q = { type: 'step', id: e.target.dataset.step };
      if (sel && sel.id === q.id && k === 'enter') startEdit(q);
      else pick(q);
    } else if (k === 'f2' && sel) startEdit(sel);
  });
  zoom.append(iconButton('fit', _`看全图`, () => fit()));

  // ========== 给外面用的 ==========
  const canvas = {
    hooks,
    dock,
    // {graph, mode: edit | ro | review, doc: 接着上次的改, layout, keep: 保持视角}
    show({ graph, mode: m, doc: d, layout: l, keep }) {
      if (editing) editing(false);
      const same = m === 'edit' && mode === 'edit' && shapeOf(graph) === shape && !d;
      mode = m;
      if (l) layout = l;
      setBase(graph);
      root.dataset.mode = m;
      if (same) {
        render();
        route();
        bar();
        return;
      }
      undo = [];
      redo = [];
      sel = null;
      canvas.picked && canvas.picked(null);
      only = null;
      const first = !doc?.fns.length; // 第一次有东西看，视角没有可保持的
      doc = d ? clone(d) : clone(base);
      widths = {};
      render();
      if (!d || doc.fns.some(f => f.x == null)) arrange();
      noteWidths();
      route();
      bar();
      if (!keep || first) fit(true);
      hooks.change && hooks.change();
    },
    get items() {
      return D.items;
    },
    get doc() {
      return doc;
    },
    get graph() {
      return G;
    },
    get shape() {
      return shape;
    },
    get canUndo() {
      return undo.length > 0;
    },
    get canRedo() {
      return redo.length > 0;
    },
    shapeOf,
    undo: () => travel(undo, redo),
    redo: () => travel(redo, undo),
    fit,
    tidy() {
      layout = {};
      const go = () => {
        doc.fns.forEach(f => delete f.w);
        render();
        autoLayout();
        widths = {};
      };
      ro() ? (go(), noteWidths(), route()) : change(go);
      fit();
    },
    reset() {
      sel = null;
      change(() => {
        doc = clone(base);
        render();
        arrange();
        widths = {};
      });
    },
    get layout() {
      return layout;
    },
    get view() {
      return { ...view };
    },
    look(v) {
      cancelAnimationFrame(anim);
      const h = hooks.view;
      hooks.view = null;
      Object.assign(view, v);
      apply();
      hooks.view = h;
    },
    // 只更新标记（看过了没有），不动视角
    redraw() {
      render();
      route();
    },
    // 每个函数现在摆在哪，给另一块画布照着摆
    places: () => ({ manual: true, at: Object.fromEntries(doc.fns.map(f => [f.id, { x: f.x, y: f.y, w: f.w }])) }),
    get threads() {
      return T.order.map((name, i) => ({
        name,
        color: PALETTE[i % PALETTE.length],
        on: only === name,
        fns: doc.fns.filter(f => T.th[f.id].has(name)).map(f => ({ id: f.id, title: f.title })),
      }));
    },
    showThread,
    // 目录：按线程分的函数，以及被多处读写的共享变量
    outline() {
      const by = T.order.map((name, i) => ({ name, color: PALETTE[i % PALETTE.length], fns: [] })),
        rest = { name: _`没标线程`, color: NOTHREAD, fns: [] },
        shared = {};
      doc.fns.forEach(f => {
        const t = [...T.th[f.id]][0];
        (by.find(b => b.name === t) || rest).fns.push({
          id: f.id,
          title: f.title,
          file: CODE[f.id]?.file || '',
          also: T.th[f.id].size > 1,
        });
        walk(f.steps, l =>
          l.forEach(
            s => s.shared && (shared[s.shared] ||= []).push({ id: s.id, t: s.t, fn: f.title, color: T.color(f.id)[1] }),
          ),
        );
      });
      return {
        threads: [...by, rest].filter(b => b.fns.length),
        shared: Object.entries(shared).map(([name, steps]) => ({ name, steps })),
      };
    },
    get count() {
      let n = 0;
      doc.fns.forEach(f => walk(f.steps, l => (n += l.length)));
      return { fns: doc.fns.length, steps: n, threads: T.order.length };
    },
    // 选中的块看不见时才挪过去
    reveal(q) {
      const n = q.type === 'fn' ? nodes[q.id] : q.type === 'step' && $(`.step[data-step="${q.id}"]`),
        v = root.getBoundingClientRect();
      if (!n) return;
      const r = n.getBoundingClientRect();
      if (r.left < v.left || r.right > v.right || r.top < v.top || r.bottom > v.bottom - 60)
        focusFn(q.type === 'fn' ? q.id : S[q.id].f.id, q.type === 'fn' ? null : q.id);
    },
    focus: focusFn,
    pick,
    exists,
    picked: null,
    // 画布上的一块对应哪个文件哪一行；新画的还没有代码，返回 null
    source(q) {
      if (!q) return null;
      const o = q.type === 'fn' ? null : O[q.id],
        f = CODE[q.type === 'fn' ? q.id : o && o.f.id];
      return f ? { fn: f, step: o && o.s, file: f.file, line: (o && o.s.line) || f.line } : null;
    },
    text(q) {
      return q.type === 'fn' ? F[q.id].title : S[q.id].s.t;
    },
    fnOf: id => S[id] && S[id].f.id,
    title: id => (F[id] ? F[id].title : id),
    anchors(id) {
      const m = {};
      if (OF[id]) walk(OF[id].steps, l => l.forEach(s => s.line && (m[s.line] = m[s.line] || s)));
      return m;
    },
    color: id => (F[id] ? T.color(id)[1] : NOTHREAD[1]),
  };
  return canvas;
}

export const canvas = makeCanvas($doc('#view'), true),
  second = makeCanvas($doc('#view2'), false);
