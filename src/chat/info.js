// AI 视角的右栏：这个对话的底细——用了多少、改了什么、说过哪些话。
import { app, attempt, go, issueOf } from '../app.js';
import { _ } from '../i18n.js';
import { menu } from '../nav.js';
import { cards, group, h, icon } from '../ui.js';
import { actions, copyId, faceOf, mood, seat, STATUS, statusOf } from './room.js';
import { agentName, chatOf, mark, session, titleOfChat } from './store.js';
import { fileRow, filesOf, lasts, tokens } from './steps.js';
import { clock, fullTime, wordsIn } from './view.js';

// 状态小标签，点一下换
export const statusChip = c => {
  const st = statusOf(c),
    b = h(
      'button.cstate.' + st,
      {
        title: _`换个状态`,
        'aria-haspopup': 'menu',
        onclick: () =>
          menu(
            b,
            Object.entries(STATUS).map(([k, [ic, text]]) => ({
              icon: ic,
              text,
              on: k === st,
              run: () => attempt(() => mark(c.id, { status: k })),
            })),
          ),
      },
      icon(STATUS[st][0]),
      STATUS[st][1],
      icon('down'),
    );
  return b;
};
const fact = (k, v, run, title) => [
  h('dt', null, k),
  h('dd', null, run ? h('button.link', { onclick: run, title: title || '' }, v) : v),
];
// 1:14 是 1 分 14 秒，2:05:30 是 2 小时多
const span = ms => {
  const s = Math.round(ms / 1000),
    two = n => String(n).padStart(2, '0'),
    m = Math.floor(s / 60);
  return m < 60 ? `${m}:${two(s % 60)}` : `${Math.floor(m / 60)}:${two(m % 60)}:${two(s % 60)}`;
};
export function chatInfo(c) {
  const s = session(c.id),
    k = c.tokens || {},
    u = s?.usage || (c.context?.size ? c.context : null),
    i = c.issue && issueOf({ id: c.issue }),
    from = c.from && chatOf(c.from.chat),
    files = s ? filesOf(s.turns.flatMap(t => t.items)) : [],
    said = s ? s.turns.map((t, n) => [n, wordsIn(t.user), t]).filter(x => x[2].user) : [],
    full = u?.size ? Math.min(100, (u.used / u.size) * 100) : 0;
  return h(
    'div.body.cinfo',
    null,
    h(
      'div.big',
      null,
      faceOf(c.agent),
      h('div', null, h('h2', { title: titleOfChat(c) }, titleOfChat(c)), h('p', null, statusChip(c))),
    ),
    cards([
      [c.turns, _`说了几轮`],
      [k.total ? tokens(k.total) : '—', _`用掉 tokens`],
      [c.spent ? span(c.spent) : '—', _`干活时间`],
    ]),
    full > 0 &&
      group(
        'think',
        _`它的记忆`,
        Math.max(1, Math.round(full)) + '%',
        h('div.cbar' + (full > 80 ? '.hot' : ''), null, h('i', { style: `width:${full}%` })),
        h('p.dim', null, _`装了 ${tokens(u.used)}，最多 ${tokens(u.size)}。快满时它会自己压缩前面的内容。`),
      ),
    files.length > 0 && group('pen', _`它改过的文件`, _`共 ${files.length} 个`, files.map(fileRow)),
    said.length > 0 &&
      group(
        'talk',
        _`你说过的话`,
        _`共 ${said.length} 句`,
        said
          .slice(-60)
          .reverse()
          .map(([n, t, turn]) =>
            h(
              'button.ln',
              { title: t, onclick: () => seat.jump(c.id, n) },
              h('i.num', null, String(n + 1)),
              h('span', null, t.split('\n')[0] || _`图片`),
              h('small', null, turn.t0 > 0 ? clock(turn.t0) : ''),
            ),
          ),
      ),
    group(
      'info',
      _`底细`,
      null,
      h(
        'dl.cfacts',
        null,
        fact('Agent', agentName(c.agent)),
        c.model && fact(_`模型`, c.model),
        fact(_`现在`, mood(c)[1]),
        i && fact(_`需求`, `#${i.id} ${i.title}`, () => go({ type: 'issue', id: i.id })),
        c.branch && fact(_`所在分支`, c.branch, () => go({ type: 'git' })),
        c.from && fact(_`从哪分来`, from ? titleOfChat(from) : c.from.title, from && (() => seat.open(from.id))),
        c.source === 'import' && fact(_`来源`, _`从 ${agentName(c.agent)} 拿进来的`),
        fact(_`开始`, fullTime(c.created)),
        fact(_`最近更新`, fullTime(c.updated)),
        c.session &&
          fact(_`会话编号`, c.session.length > 20 ? c.session.slice(0, 18) + '…' : c.session, copyId(c), _`点一下复制`),
      ),
    ),
    h(
      'div.askrow',
      null,
      h('button', { onclick: () => seat.side(c.id) }, icon('aside'), _`放到右栏，边看画布边聊`),
      h('button', { onclick: e => menu(e.currentTarget, actions(c)) }, _`更多`, icon('down')),
    ),
  );
}
export const lobbyInfo = () => {
  const p = app.project;
  return h(
    'div.body.cinfo',
    null,
    h(
      'div.big',
      null,
      h('i', null, icon('chat')),
      h('div', null, h('h2', null, p.name), h('p', { title: p.root }, p.root)),
    ),
    group(
      'info',
      _`怎么用更顺手`,
      null,
      h(
        'dl',
        null,
        [
          ['@', _`引用文件、函数、画布上的步骤`],
          ['/', _`用它自己的命令，比如压缩对话`],
          [_`忙的时候`, _`接着写会排队，做完自动发`],
          [_`笔图标`, _`改以前说过的话，会分出一个新对话`],
          [_`分叉图标`, _`从某个回答开始试另一条路`],
          ['Ctrl+Alt+I', _`在别的视角里把对话叫到右栏`],
        ].map(([a, b]) => [h('dt', null, a), h('dd', null, b)]),
      ),
    ),
  );
};
