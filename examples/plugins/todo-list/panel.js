import { scan } from './scan.js';

const $ = id => document.getElementById(id);
const { lang } = await vibec.ready;
const say =
  lang === 'en'
    ? { title: 'TODO list', again: 'Refresh', none: 'Nothing left to do.', busy: 'Looking…' }
    : { title: 'TODO 清单', again: '刷新', none: '没有要做的了。', busy: '正在找…' };

$('title').textContent = say.title;
$('again').textContent = say.again;
$('again').onclick = draw;

async function draw() {
  $('count').textContent = say.busy;
  const found = await scan();
  $('count').textContent = found.length || '';
  $('list').replaceChildren(...found.map(row));
  if (!found.length) $('list').textContent = say.none;
}

function row(item) {
  const button = document.createElement('button'),
    text = document.createElement('span'),
    word = document.createElement('em'),
    at = document.createElement('small');
  word.textContent = item.word;
  text.append(word, item.text);
  at.textContent = `${item.path}:${item.line}`;
  button.append(text, at);
  button.onclick = () => vibec.ui.openFile(item.path, item.line);
  return button;
}

// 换了项目、Git 有变化、改了设置，都重新找一遍
// Look again when the project, Git or the settings change
vibec.on('project', draw);
vibec.settings.onChange(draw);
draw();
