// 人工验收：小 PR 全部合入后，照步骤实际跑一遍，过了才能合进主分支。跳过要写理由。
import { _ } from './i18n.js';
import { api, upload } from './api.js';
import { app, attempt, copyPrompt, draw, put, tick } from './app.js';
import { rich } from './rich.js';
import { ago, copy, h, icon, iconButton, leave, toast } from './ui.js';

const act = fn => e => attempt(fn, e.currentTarget);
const from = s => (s.mine ? h('span.tag', null, _`我加的`) : s.pr > 0 && h('span.tag.dimtag', null, `PR ${s.pr}`));
export const trio = (s, key) =>
  h(
    'div.trio',
    null,
    h('div', null, h('b', null, _`应该看到`), s.see ? rich(s.see, key && key + 'see') : h('p.dim', null, _`没写`)),
    h('div', null, h('b', null, _`算失败`), s.fail ? rich(s.fail, key && key + 'fail') : h('p.dim', null, _`没写`)),
  );
// PR 说明里的预告：合入以后要照着做的事
export const uatPlan = (d, key) =>
  d.uat?.length
    ? h(
        'ol.uplan',
        null,
        d.uat.map((s, k) =>
          h('li', null, h('i.num', null, String(k + 1)), h('div', null, rich(s.do, key + k), trio(s, key + k))),
        ),
      )
    : d.no_uat
      ? rich(_`不用实测：` + d.no_uat, key + 'no')
      : null;

// ---------- 照片 ----------
const urls = new Map();
async function urlOf(path) {
  const k = app.root + path;
  if (!urls.has(k))
    urls.set(
      k,
      api
        .image({ root: app.root, path })
        .then(b =>
          URL.createObjectURL(new Blob([b], { type: 'image/' + path.split('.').pop().replace('jpg', 'jpeg') })),
        ),
    );
  return urls.get(k);
}
function pic(path, drop) {
  const img = h('img', { alt: _`验收照片` });
  urlOf(path).then(
    u => (img.src = u),
    () => (img.alt = _`照片读不到`),
  );
  return h(
    'span.upic',
    null,
    h(
      'button',
      {
        title: _`看大图`,
        onclick: () => {
          const d = h(
            'dialog.big-pic',
            {
              onclick: () => {
                d.close();
                d.remove();
              },
              onclose: () => d.remove(),
            },
            h('img', { src: img.src, alt: _`验收照片` }),
          );
          document.body.append(d);
          d.showModal();
        },
      },
      img,
    ),
    drop && iconButton('close', _`去掉这张`, drop),
  );
}
const EXT = { 'image/png': 'png', 'image/jpeg': 'jpg', 'image/webp': 'webp', 'image/gif': 'gif', 'image/bmp': 'bmp' };

function why(title, text) {
  // 跳过要写理由
  return new Promise(done => {
    const end = v => {
        d.close();
        d.remove();
        done(v);
      },
      t = h('textarea', {
        rows: 3,
        placeholder: _`例如：设备不在手边，周四到现场再测`,
        'aria-label': _`理由`,
        oninput: () => (ok.disabled = !t.value.trim()),
      }),
      ok = h('button.main', { disabled: true, onclick: () => end(t.value.trim()) }, _`跳过验收`);
    const d = h(
      'dialog',
      {
        oncancel: e => {
          e.preventDefault();
          end('');
        },
      },
      h('h2', null, title),
      h('p', null, text),
      t,
      h('div.row', null, h('button', { onclick: () => end('') }, _`取消`), ok),
    );
    document.body.append(d);
    d.showModal();
    t.focus();
  });
}

let kept = {};
const keyOf = (i, u) =>
  JSON.stringify([app.root, i.id, u.status, i.prs.map(p => p.head + p.status), u.steps.map(s => s.id)]);
// 正在填的时候后台刷新不能清掉：内容没换就用回同一张单子
export function uatCard(i, shut) {
  const u = i.uat || { steps: [], status: '', say: '' },
    key = keyOf(i, u);
  if (kept.key !== key) kept = { key, el: build(i, u) };
  kept.el.querySelector('.ushut').replaceChildren(shut);
  return kept.el;
}
export const refocus = () => {
  const e = document.activeElement;
  return () => e?.isConnected && e !== document.activeElement && e.focus?.();
};

function build(i, u) {
  const root = app.root,
    id = i.id,
    dir = `${root}/.vibec/work/${id}`,
    note = `uat${id}`,
    seat = h('span.ushut');
  const send = async (status, steps, say) => {
    put(await api.uat_submit({ root, id, steps, say, status, head: await api.uat_head({ root, id }) }));
    draw();
  };
  const again = clear =>
    act(async () => {
      put(
        await api.uat_save({
          root,
          id,
          steps: u.steps.map(s => (clear ? { ...s, result: '' } : s)),
          say: clear ? '' : u.say,
        }),
      );
      draw();
    });
  const frame = (tone, ic, title, sub, body, ...end) =>
    h(
      'div.say',
      null,
      h('i.face.' + tone, null, icon(ic)),
      h('section.card.uat', null, h('header', null, h('b', null, title), sub), body, h('div.ubar', null, seat, ...end)),
    );
  const read = list =>
    list.length > 0 &&
    h(
      'ol.usteps',
      null,
      list.map(s =>
        h(
          'li.ustep' + (s.result ? '.' + s.result : ''),
          null,
          h(
            'div.uhead',
            null,
            h('i.num', null, String(u.steps.indexOf(s) + 1)),
            rich(s.do, note + s.id + 'r'),
            from(s),
            s.result && h('span.verd', null, s.result === 'ok' ? _`对` : _`不对`),
          ),
          s.note && h('p.unote', null, s.note),
          s.pics.length > 0 &&
            h(
              'div.upics',
              null,
              s.pics.map(p => pic(p)),
            ),
        ),
      ),
    );

  if (u.status === 'pass' || u.status === 'skip') {
    const pass = u.status === 'pass';
    return frame(
      pass ? 'green' : 'grey',
      pass ? 'check' : 'warn',
      pass ? _`验收过了` : _`跳过了验收`,
      ago(u.at),
      h(
        'div.ubody',
        null,
        !pass && h('p', null, _`理由：` + u.say),
        pass && u.say && h('p', null, u.say),
        u.steps.length
          ? h('details', null, h('summary', null, _`看验收记录（${u.steps.length} 步）`), read(u.steps))
          : pass && h('p.dim', null, _`这个需求没有可实测的内容。`),
      ),
      h('button', { onclick: again(false) }, _`改验收结果`),
      h(
        'button.good',
        {
          onclick: act(async () => {
            put(await api.finish({ root, id }));
            await tick(true);
            draw();
            toast(_`需求 #${id} 已合进 ${i.target}`);
          }),
          title: _`会改动你工作目录里的代码`,
        },
        icon('merge'),
        _`合进 ${i.target}`,
      ),
    );
  }
  if (u.status === 'fail')
    return frame(
      'red',
      'back2',
      _`验收没过`,
      ago(u.at),
      h('div.ubody', null, u.say && h('p', null, u.say), read(u.steps.filter(s => s.result === 'bad'))),
      h('button', { onclick: again(false) }, _`改验收结果`),
      h(
        'button.main',
        {
          onclick: act(async () => {
            await copyPrompt('uat', id);
            toast(_`已复制，贴给你的 AI。它会交一个新 PR 来修`);
          }),
        },
        icon('copy'),
        _`复制修改提示词`,
      ),
    );
  if (u.status === 'stale')
    return frame(
      'red',
      'warn',
      _`验收作废了，要重测`,
      _`验收之后又合入了新的 PR`,
      h(
        'div.ubody',
        null,
        h('p', null, _`上次的结果留在这里供参考。重测时现象和照片会保留，对错要重新勾。`),
        read(u.steps),
      ),
      h('button.main', { onclick: again(true) }, _`开始重测`),
    );

  // ---------- 正在验收 ----------
  const steps = structuredClone(u.steps),
    list = h('ol.usteps'),
    count = h('span'),
    none = i.prs.filter(p => p.desc.no_uat && !p.desc.uat?.length);
  let timer = 0;
  const say = h('textarea', {
    rows: 2,
    value: u.say || '',
    placeholder: _`整体还有什么要说的（可以不写）`,
    'aria-label': _`整体的话`,
    oninput: () => later(),
  });
  const full = () => steps.filter(s => s.do.trim()); // 刚点“加一步”还没写的先不存
  const save = async () => {
    clearTimeout(timer);
    timer = 0;
    const r = await api.uat_save({ root, id, steps: full(), say: say.value });
    if (app.root === root) {
      put(r);
      if (kept.el === el) kept.key = keyOf(r, r.uat);
    }
  };
  const later = () => {
    state();
    clearTimeout(timer);
    timer = setTimeout(() => attempt(save), 500);
  };
  const finish = (status, text) => async () => {
    clearTimeout(timer);
    await send(status, full(), text ?? say.value.trim());
  };
  const ok = h(
      'button.good',
      { onclick: act(finish('pass')) },
      icon('check'),
      steps.length ? _`验收通过` : _`确认，不用实测`,
    ),
    bad = h(
      'button',
      {
        onclick: act(async () => {
          await finish('fail')();
          await copyPrompt('uat', id);
          toast(_`修改提示词已复制，贴给你的 AI`);
        }),
      },
      _`没过，让 AI 修`,
    );
  const skip = h(
    'button',
    {
      onclick: act(async () => {
        const t = await why(_`跳过验收`, _`理由会写进 Git 的提交说明，以后查得到。`);
        if (t) await finish('skip', t)();
      }),
    },
    _`跳过`,
  );
  function state() {
    const done = steps.filter(s => s.result).length,
      no = steps.filter(s => s.result === 'bad').length;
    count.textContent = steps.length ? _`${done} / ${steps.length} 步${no ? _`，${no} 步不对` : ''}` : '';
    ok.disabled = steps.some(s => s.result !== 'ok');
    ok.title = ok.disabled ? _`每一步都勾“对”才能通过` : '';
    bad.disabled = !no && !say.value.trim();
    bad.title = bad.disabled ? _`先勾出哪一步不对，或者写一句哪里不行` : '';
    bad.className = no ? 'main' : '';
  }

  function row(s) {
    const li = h('li.ustep' + (s.result ? '.' + s.result : '')),
      pics = h('div.upics'),
      k = () => String(steps.indexOf(s) + 1);
    const text = h('textarea', {
      rows: 1,
      value: s.note,
      placeholder: _`实际看到了什么。可以直接粘贴截图`,
      'aria-label': _`实际看到的`,
      oninput: () => {
        s.note = text.value;
        later();
      },
    });
    const mark = (v, t, ic) =>
      h(
        'button.' + v + (s.result === v ? '.on' : ''),
        {
          'aria-pressed': String(s.result === v),
          onclick: () => {
            s.result = s.result === v ? '' : v;
            [...judge.children].forEach(b => {
              const on = b.classList.contains(s.result);
              b.classList.toggle('on', on);
              b.setAttribute('aria-pressed', String(on));
            });
            li.classList.toggle('ok', s.result === 'ok');
            li.classList.toggle('bad', s.result === 'bad');
            if (s.result === 'bad' && !s.note) text.focus();
            later();
          },
        },
        icon(ic),
        t,
      );
    const judge = h('div.judge', null, mark('ok', _`对`, 'check'), mark('bad', _`不对`, 'close'));
    const add = files =>
      attempt(async () => {
        for (const f of files) {
          const ext = EXT[f.type];
          if (!ext) {
            toast(_`只能放 png、jpg、webp、gif、bmp 图片`, { bad: true });
            continue;
          }
          s.pics.push(await upload(root, id, ext, new Uint8Array(await f.arrayBuffer())));
        }
        drawPics();
        await save();
      });
    const pick = h('input', {
      type: 'file',
      accept: Object.keys(EXT).join(','),
      multiple: true,
      hidden: true,
      onchange: () => {
        add([...pick.files]);
        pick.value = '';
      },
    });
    const drawPics = () =>
      pics.replaceChildren(
        ...s.pics.map(p =>
          pic(p, () => {
            s.pics.splice(s.pics.indexOf(p), 1);
            drawPics();
            later();
          }),
        ),
      );
    const view = () => {
      li.replaceChildren(
        h(
          'div.uhead',
          null,
          h('i.num', null, k()),
          rich(s.do),
          from(s),
          h(
            'span.utools',
            null,
            iconButton('pen', _`改这一步`, edit),
            iconButton('close', _`删掉这一步`, () => {
              steps.splice(steps.indexOf(s), 1);
              leave(li, -6);
              later();
              requestAnimationFrame(number);
            }),
          ),
        ),
        trio(s, ''),
        h(
          'div.ufill',
          null,
          judge,
          text,
          h(
            'button.quiet',
            { title: _`也可以在左边的框里直接粘贴`, onclick: () => pick.click() },
            icon('plus'),
            _`照片`,
          ),
          pick,
        ),
        pics,
      );
      drawPics();
    };
    const edit = () => {
      const f = (key, label, ph) =>
          h(
            'label',
            null,
            label,
            h('textarea', { rows: 2, value: s[key], placeholder: ph, oninput: e => (s[key] = e.target.value) }),
          ),
        first = f('do', _`做什么`, _`具体动作，例如：把温度升到 81℃ 以上`);
      li.replaceChildren(
        h(
          'div.uedit',
          null,
          first,
          f('see', _`应该看到什么`, _`具体的数、现象、日志字样`),
          f('fail', _`什么样算失败`, _`看到什么就说明不对`),
          h(
            'div.uend',
            null,
            h(
              'button.main',
              {
                onclick: () => {
                  if (!s.do.trim()) return first.querySelector('textarea').focus();
                  view();
                  later();
                },
              },
              _`改好了`,
            ),
          ),
        ),
      );
      first.querySelector('textarea').focus();
    };
    li.onpaste = e => {
      const f = [...e.clipboardData.files].filter(f => f.type.startsWith('image/'));
      if (f.length) {
        e.preventDefault();
        add(f);
      }
    };
    li.edit = edit;
    view();
    return li;
  }
  const number = () => {
    list.querySelectorAll('.uhead>.num').forEach((n, k) => (n.textContent = String(k + 1)));
    state();
  };
  list.append(...steps.map(row));
  const more = h(
    'button.quiet',
    {
      onclick: () => {
        const s = { id: '', pr: 0, do: '', see: '', fail: '', mine: true, result: '', note: '', pics: [] },
          li = row(s);
        const top = Math.max(0, ...steps.map(s => +s.id.slice(1) || 0));
        s.id = 'u' + (top + 1);
        steps.push(s);
        list.append(li);
        li.edit();
        state();
      },
    },
    icon('plus'),
    _`加一步`,
  );
  const el = frame(
    'green',
    'issue',
    _`验收：自己实际跑一遍`,
    count,
    h(
      'div.ubody',
      null,
      h(
        'div.uwhere',
        null,
        h('span', null, _`要测的完整代码在 `, h('code', null, dir)),
        h(
          'button.quiet',
          {
            onclick: async () => {
              await copy(dir.replaceAll('/', '\\'));
              toast(_`路径已复制`);
            },
          },
          icon('copy'),
          _`复制路径`,
        ),
      ),
      !steps.length &&
        (none.length
          ? [
              h('p', null, _`AI 说这些改动没有可实测的内容：`),
              none.map(p => h('div.uwhy', null, h('b', null, p.desc.title), rich(p.desc.no_uat))),
            ]
          : h('p', null, _`这些 PR 没带验收步骤。可以自己加几步，或者直接确认。`)),
      list,
      more,
      steps.length > 0 && say,
    ),
    skip,
    steps.length > 0 && bad,
    ok,
  );
  state();
  return el;
}
