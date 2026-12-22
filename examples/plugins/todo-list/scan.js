// 两个页面共用：把项目里的文件读一遍，找出带这些词的行。
// Shared by both pages: read the project's files and pick out the lines with these words.
const CODE =
  /\.(c|cc|cpp|h|hpp|cs|css|go|html|java|js|jsx|kt|lua|md|php|py|rb|rs|sh|sql|swift|toml|ts|tsx|vue|yaml|yml)$/i;

export async function scan() {
  const settings = await vibec.settings.get();
  const words = (settings.words || 'TODO, FIXME')
    .split(/[,，]/)
    .map(w => w.trim())
    .filter(Boolean);
  if (!words.length || !(await vibec.project.info())) return [];

  const pattern = new RegExp('\\b(' + words.map(w => w.replace(/\W/g, '\\$&')).join('|') + ')\\b[:：]?\\s*(.*)');
  const files = (await vibec.project.files()).filter(f => CODE.test(f)).slice(0, 2000);
  const found = [];
  for (const path of files) {
    let text;
    try {
      ({ text } = await vibec.project.read(path));
    } catch {
      continue;
    } // 太大或打不开的跳过 / skip what cannot be read
    text.split('\n').forEach((line, i) => {
      const m = pattern.exec(line);
      if (m) found.push({ path, line: i + 1, word: m[1], text: m[2].replace(/\s*(\*\/|-->)\s*$/, '') });
    });
  }
  if (settings.sort === 'word') found.sort((a, b) => a.word.localeCompare(b.word) || a.path.localeCompare(b.path));
  return found;
}
