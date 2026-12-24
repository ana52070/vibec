// 对话内容怎么显示。内容不断变长，所以只改动过的那几块，不整页重画。
import { api } from '../api.js';
import { _, lang } from '../i18n.js';
import { attempt } from '../app.js';
import { copy, drawer, enter, h, icon, iconButton, leave, play, reveal, signed, zoom } from '../ui.js';
import { busy, canDo } from './store.js';
import {
  failed,
  fileRow,
  filesOf,
  lasts,
  picture,
  planOf,
  planList,
  pre,
  reply,
  summary,
  timeline,
  tokens,
} from './steps.js';

const STOP = {
  cancelled: _`你停下了这一轮。`,
  max_tokens: _`回答太长，到上限停了。可以让它接着说。`,
  max_turn_requests: _`这一轮步数到上限停了。可以让它接着做。`,
  refusal: _`它拒绝了这个请求。`,
};
export const clock = ms => {
  const d = new Date(ms),
    two = n => String(n).padStart(2, '0'),
    day = d.toDateString() === new Date().toDateString() ? '' : `${d.getMonth() + 1}-${two(d.getDate())} `;
  return `${day}${two(d.getHours())}:${two(d.getMinutes())}`;
};
export const fullTime = ms =>
  new Date(ms).toLocaleString(lang === 'zh' ? 'zh-CN' : 'en-US', { dateStyle: 'medium', timeStyle: 'short' });
export const wordsIn = blocks =>
  (blocks || [])
    .filter(b => b.type === 'text')
    .map(b => b.text)
    .join('\n')
    .trim();
const tick = b => {
  b.replaceChildren(icon('check'));
  setTimeout(() => b.replaceChildren(icon('copy')), 1200);
};
const copier = (title, text) =>
  iconButton('copy', title, async e => {
    const b = e.currentTarget;
    if (await copy(text())) tick(b);
  });

// 记录里的图只存了位置，显示时再读
const saved = (s, b) => {
  const img = h('img.tpic', { alt: _`图片`, onclick: () => img.src && zoom(img.src) }),
    path = b.path?.startsWith('.vibec/') ? b.path : `.vibec/issues/chats/${s.id}/${b.path}`;
  api.image({ root: s.root, path }).then(
    data => (img.src = URL.createObjectURL(new Blob([data], { type: b.mimeType }))),
    () => (img.alt = _`图片已经不在了`),
  );
  return img;
};

const nameIn = uri => {
  const t = String(uri || '')
    .split('/')
    .pop();
  try {
    return decodeURIComponent(t);
  } catch (e) {
    return t;
  }
};

// ---------- 你说的话 ----------
function userBox(s, turn, act) {
  const blocks = turn.user,
    files = blocks.filter(b => b.type === 'resource_link' || b.type === 'resource'),
    pics = blocks.filter(b => b.type === 'image'),
    t = wordsIn(blocks),
    long = t.length > 700 || t.split('\n').length > 12,
    words = h('p', null, t),
    box = h(
      'div.mine' + (long ? '.long' : ''),
      null,
      pics.length > 0 &&
        h(
          'div.pics',
          null,
          pics.map(b => (b.data ? picture(b) : saved(s, b))),
        ),
      files.length > 0 &&
        h(
          'div.refs',
          null,
          files.map(b =>
            h('span', { title: b.uri || b.resource?.uri }, icon('file'), b.name || nameIn(b.resource?.uri || b.uri)),
          ),
        ),
      t && words,
      long &&
        h(
          'button.quiet',
          {
            onclick: e => {
              const a = words.offsetHeight,
                on = box.classList.toggle('open');
              e.currentTarget.textContent = on ? _`收起` : _`看全部`;
              play(words, { height: a + 'px' }, { height: words.offsetHeight + 'px' }, 220);
            },
          },
          _`看全部`,
        ),
    );
  return h(
    'div.said',
    null,
    box,
    h(
      'div.saidbar',
      null,
      turn.t0 > 0 && h('small', { title: fullTime(turn.t0) }, clock(turn.t0)),
      t && copier(_`复制这句话`, () => t),
      canDo(s.chat, 'fork') && iconButton('pen', _`改一改重新问（原来的对话留着）`, () => act.edit(turn)),
    ),
  );
}

// ---------- 出错了 ----------
// 从它的原话里认出是哪种错，告诉用户能做什么
const WRONG = [
  [/usage limit|quota|insufficient|credit|balance|billing|余额|额度/i, _`额度用完了`, _`等额度恢复，或者换一个模型。`],
  [/rate.?limit|too many requests|\b429\b/i, _`请求太频繁`, _`等一会儿再试。`],
  [
    /context.{0,12}(length|window|limit)|too long|maximum.{0,20}token|prompt is too/i,
    _`对话太长，它装不下了`,
    _`压缩一下前面的内容，或者新开一个对话。`,
    'long',
  ],
  [/overloaded|\b5(00|02|03|04|29)\b|unavailable/i, _`它的服务暂时不可用`, _`不是你这边的问题，过一会儿再试。`],
  [
    /ECONN|ENOTFOUND|ETIMEDOUT|EAI_AGAIN|fetch failed|network|socket|disconnected|timed? ?out/i,
    _`连不上它的服务`,
    _`看看网络和代理是不是通的。`,
  ],
];
export function wrong(text, tools) {
  const [, title, hint, kind] = WRONG.find(([re]) => re.test(text)) || [0, _`这一轮出错了`, ''],
    raw = drawer(pre(text)),
    b = h(
      'button.quiet',
      {
        'aria-expanded': 'false',
        onclick: () => {
          const on = b.getAttribute('aria-expanded') !== 'true';
          b.setAttribute('aria-expanded', String(on));
          raw.set(on);
        },
      },
      icon('right'),
      _`它的原话`,
    );
  return h(
    'section.twrong',
    { role: 'alert' },
    h('h3', null, icon('warn'), title),
    hint && h('p', null, hint),
    !hint && text.length < 160 ? h('p', null, text) : [b, raw.el],
    tools(kind).length > 0 && h('div.askrow', null, tools(kind)),
  );
}

// ---------- 一轮：你说的话，它做的事，它的回答 ----------
const TAIL = ['text', 'image', 'note', 'qa'];
function turnBox(s, turn, act) {
  const line = timeline(),
    work = drawer(line.el),
    label = h('b'),
    facts = h('span'),
    head = h('button.whead', { 'aria-expanded': 'false', onclick: () => show(!open) }, icon('right'), label, facts),
    bad = h('button.wbad', { hidden: true, title: _`跳到失败的那一步`, onclick: () => jumpBad() }),
    say = h('div.final'),
    made = h('div'),
    foot = h('footer.tfoot'),
    el = h(
      'section.round',
      null,
      turn.user && userBox(s, turn, act),
      h('div.wrow', null, head, bad),
      work.el,
      say,
      made,
      foot,
    ),
    views = new Map();
  let open = false,
    chose = false, // 用户自己开合过，就听用户的
    fails = [],
    nextBad = 0,
    footSig = '';
  const show = (on, auto) => {
    if (!auto) chose = true;
    open = on;
    head.setAttribute('aria-expanded', String(on));
    work.set(on);
  };
  const jumpBad = () => {
    show(true);
    const at = line.find(fails[nextBad++ % fails.length]);
    if (at) flash(at);
  };
  return {
    el,
    find: it => (show(true), line.find(it)),
    sync(last) {
      const live = last && s.state === 'running' && !turn.t1;
      // 最后那段话是回答，前面的都是过程。说到一半又去干活，那段话就归到过程里
      let cut = turn.items.length;
      while (cut && TAIL.includes(turn.items[cut - 1].type)) cut--;
      const steps = turn.items.slice(0, cut),
        tail = turn.items.slice(cut),
        rows = line.sync(steps);
      for (const [it, v] of views)
        if (!tail.includes(it)) {
          v.el.remove();
          views.delete(it);
        }
      for (const it of tail) {
        let v = views.get(it);
        if (!v) {
          v = it.type === 'text' ? reply() : { el: timeline(true) };
          if (it.type !== 'text') v = { t: v.el, el: v.el.el, set: x => v.t.sync(x) };
          views.set(it, v);
          say.append(v.el);
        }
        if (v.rev !== it.rev) {
          v.set([it]);
          v.rev = it.rev;
        }
      }
      // 标题：在做的时候说做到第几步，做完说做了什么
      const sum = summary(steps),
        ms = turn.t1 - turn.t0,
        spent = turn.t0 && ms > 0 ? lasts(ms) : '';
      if (!chose) {
        if (live && rows && !open) show(true, true);
        else if (!live && open) show(false, true);
      }
      head.parentElement.hidden = !rows;
      label.textContent = live ? _`正在做` : sum.steps ? _`做了 ${sum.steps} 步` : _`想了想`;
      facts.textContent = (live ? [sum.steps && _`第 ${sum.steps} 步`] : [...sum.parts, spent])
        .filter(Boolean)
        .join(' · ');
      fails = sum.bad;
      bad.hidden = !fails.length;
      if (fails.length) {
        const top = turn.items.filter(i => i.type === 'tool').at(-1),
          over = !live && !turn.error && tail.length > 0 && !failed(top);
        bad.className = 'wbad' + (over ? ' over' : '');
        bad.textContent = over ? _`${fails.length} 次失败，后来好了` : _`${fails.length} 次失败`;
      }
      el.classList.toggle('live', live);
      // 做完才有的：改了哪些文件、页脚
      const login = last && turn.error?.auth && !!s.why?.auth, // 下面有登录的卡片，这里不再说一遍
        sig = [live, last, turn.t1, turn.stop, tail.length, busy(s), login].join();
      if (sig === footSig) return;
      footSig = sig;
      made.replaceChildren(...(live ? [] : [filesBox(filesOf(steps))].filter(Boolean)));
      const answer = () =>
          tail
            .filter(i => i.type === 'text')
            .map(i => i.text)
            .join('\n\n'),
        u = turn.usage,
        total = u && (u.totalTokens ?? (u.inputTokens || 0) + (u.outputTokens || 0));
      foot.replaceChildren(
        ...(live
          ? []
          : [
              STOP[turn.stop] && h('p', null, icon('info'), STOP[turn.stop]),
              tail.length > 0 && copier(_`复制回答`, answer),
              tail.length > 0 &&
                canDo(s.chat, 'fork') &&
                iconButton('fork', _`从这里分出一个新对话`, e => attempt(() => act.fork(turn), e.currentTarget)),
              turn.user &&
                el.offsetHeight > 500 &&
                iconButton('up', _`回到这一轮的问题`, () => flash(el.firstElementChild, 'start')),
              h(
                'small',
                null,
                turn.model && h('span', null, turn.model),
                total > 0 &&
                  h(
                    'span',
                    {
                      title: [
                        [_`输入`, u.inputTokens],
                        [_`输出`, u.outputTokens],
                        [_`读缓存`, u.cachedReadTokens],
                        [_`写缓存`, u.cachedWriteTokens],
                        [_`思考`, u.thoughtTokens],
                      ]
                        .filter(x => x[1])
                        .map(([k, n]) => `${k} ${n.toLocaleString()}`)
                        .join('\n'),
                    },
                    tokens(total) + ' tokens',
                  ),
                turn.t1 > 0 && h('span', { title: fullTime(turn.t1) }, clock(turn.t1)),
              ),
            ]
        ).filter(Boolean),
      );
      if (login) {
        el.err?.remove();
        el.err = null;
      } else if (turn.error && !live) {
        // 又接着聊了，旧的那张就不再给“再试一次”
        if (el.wasLast !== last) el.err?.remove();
        if (!el.err?.isConnected) foot.before((el.err = wrong(turn.error.text, kind => act.fix(turn, kind, last))));
        el.wasLast = last;
      }
      foot.hidden = !foot.childElementCount;
    },
  };
}
// 这一轮改了哪些文件
function filesBox(files) {
  if (!files.length) return null;
  const FEW = 6,
    sum = k => files.reduce((n, f) => n + f[k], 0),
    list = h('div', null, files.slice(0, FEW).map(fileRow)),
    more =
      files.length > FEW &&
      h(
        'button.quiet',
        {
          onclick: () => {
            const rest = files.slice(FEW).flatMap(fileRow);
            more.remove();
            list.append(...rest);
            rest.forEach(r => enter(r, 0, 6));
          },
        },
        _`看全部 ${files.length} 个`,
      );
  return h(
    'section.tmade',
    null,
    h('header', null, icon('pen'), h('b', null, _`改了 ${files.length} 个文件`), signed(sum('add'), sum('cut'))),
    list,
    more,
  );
}
// 滚过去，亮一下，知道跳到了哪
export function flash(el, block = 'center') {
  setTimeout(() => {
    el.scrollIntoView({ block, behavior: document.body.classList.contains('calm') ? 'auto' : 'smooth' });
    el.classList.remove('lit');
    void el.offsetWidth;
    el.classList.add('lit');
    setTimeout(() => el.classList.remove('lit'), 1600);
  }, 210); // 等展开的动画走完，位置才准
}

// 整段对话。sync() 可以随便多叫，只会动变了的地方
const PAGE = 24;
export function transcript(s, act) {
  const el = h('div.turns'),
    older = h('button.quiet.older', { hidden: true, onclick: () => earlier(PAGE) }),
    wait = h('div.twait', { hidden: true }, h('i.spin'), h('span')),
    boxes = new Map();
  let tick = 0,
    from = null; // 太长时先只画最后这些轮
  const beat = () => {
    const t = s.turns.at(-1);
    wait.lastChild.textContent =
      s.state === 'starting' ? _`正在启动…` : t?.t0 ? _`正在做 · ${lasts(Date.now() - t.t0)}` : _`正在做`;
  };
  const box = (t, k) => {
    let b = boxes.get(t);
    if (!b) {
      boxes.set(t, (b = turnBox(s, t, act)));
      b.k = k;
      const next = [...boxes.values()].filter(x => x.k > k).sort((a, b) => a.k - b.k)[0];
      next ? next.el.before(b.el) : el.append(b.el);
      if (el.lived && !next) enter(b.el, 0, 10, 240);
    }
    return b;
  };
  function earlier(n) {
    const list = el.closest('.clist'),
      old = list.scrollHeight - list.scrollTop;
    from = Math.max(0, from - n);
    sync(true);
    list.scrollTop = list.scrollHeight - old; // 往上多了内容，眼前这句不动
  }
  function sync(all) {
    const n = s.turns.length;
    if (!s.loaded && !n) return;
    from ??= Math.max(0, n - PAGE);
    older.hidden = !from;
    older.textContent = _`看更早的 ${from} 轮`;
    s.turns.forEach((t, k) => {
      if (k < from) return;
      const b = box(t, k);
      if (all === true || k >= n - 2 || !b.once) b.sync(k === n - 1);
      b.once = true;
    });
    el.lived = el.isConnected;
    const on = s.state === 'running' || s.state === 'starting';
    if (on) beat();
    reveal(wait, on && !s.asks.length);
    clearInterval(tick);
    if (on) tick = setInterval(() => (el.isConnected ? beat() : clearInterval(tick)), 1000);
  }
  return {
    el,
    older,
    wait,
    sync,
    // 跳到第 k 轮；还没画出来就先画
    jump(k) {
      if (k < from) {
        from = k;
        sync(true);
      }
      const b = boxes.get(s.turns[k]);
      if (b) flash(b.el.firstElementChild, 'start');
    },
  };
}
// 贴在输入框上面的计划：在做的时候一直看得到做到哪
export function planBar() {
  const head = h('button', { 'aria-expanded': 'false', onclick: () => flip() }),
    box = drawer(),
    el = h('section.planbar', { hidden: true, 'data-key': 'plan' }, box.el, head);
  let open = false;
  const flip = () => {
    open = !open;
    head.setAttribute('aria-expanded', String(open));
    box.set(open);
  };
  return {
    el,
    set(s) {
      const it = s.state === 'running' && s.turns.at(-1)?.items.findLast(i => i.type === 'plan'),
        p = it && planOf(it.entries),
        on = !!p && p.done < p.all;
      if (!on) return reveal(el, false);
      if (el.of === it && el.rev === it.rev) return reveal(el);
      el.of = it;
      el.rev = it.rev;
      head.replaceChildren(
        icon('list'),
        h('b', null, _`计划 ${p.done} / ${p.all}`),
        h('span', null, p.now?.content || ''),
        icon('up'),
      );
      box.inner.replaceChildren(planList(it.entries));
      reveal(el);
    },
  };
}
// 选中一段回答：旁边冒出“复制 / 引用”
export function picker(list, act) {
  let bar = null;
  const hide = () => {
    if (bar) leave(bar);
    bar = null;
  };
  const look = e => {
    const room = e.composedPath().find(x => x instanceof ShadowRoot),
      sel = (room?.getSelection ? room : document).getSelection(),
      t = sel?.toString().trim();
    hide();
    if (!t || t.length < 2 || !sel.rangeCount) return;
    const r = sel.getRangeAt(0).getBoundingClientRect(),
      box = list.parentElement.getBoundingClientRect();
    if (!r.width || r.bottom < box.top || r.top > box.bottom) return;
    const act2 = run => () => {
      run();
      sel.removeAllRanges();
      hide();
    };
    bar = h(
      'div.selbar',
      { onpointerdown: e => e.preventDefault() },
      h('button', { onclick: act2(() => copy(t)) }, icon('copy'), _`复制`),
      h('button', { onclick: act2(() => act.quote(t)) }, icon('quote'), _`引用着问`),
    );
    list.parentElement.append(bar);
    bar.style.left =
      Math.min(Math.max(8, r.left - box.left + r.width / 2 - bar.offsetWidth / 2), box.width - bar.offsetWidth - 8) +
      'px';
    bar.style.top = Math.max(6, r.top - box.top - bar.offsetHeight - 7) + 'px';
    enter(bar, 0, 5, 160);
  };
  list.addEventListener('pointerup', e =>
    setTimeout(look, 0, {
      composedPath: (
        p => () =>
          p
      )(e.composedPath()),
    }),
  );
  list.addEventListener('pointerdown', hide);
  list.addEventListener('scroll', hide, { passive: true });
}
