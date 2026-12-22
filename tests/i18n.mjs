// 核对中英文案：src 里每句 _`…` 都要在 en.js 里有英文，en.js 里也不能有没人用的。node tests/i18n.mjs
import { readdirSync, readFileSync } from 'node:fs';
import { parseAst } from 'vite';

const files = readdirSync('src', { recursive: true })
  .map(f => f.replaceAll('\\', '/'))
  .filter(f => f.endsWith('.js') && !['en.js', 'i18n.js'].includes(f));
const used = new Map(),
  bare = [];
for (const f of files) {
  const text = readFileSync('src/' + f, 'utf8');
  const at = n => `${f}:${text.slice(0, n.start).split('\n').length}`;
  const walk = (n, tagged) => {
    if (!n || typeof n !== 'object') return;
    if (Array.isArray(n)) return n.forEach(x => walk(x, tagged));
    if (n.type === 'TaggedTemplateExpression' && n.tag.name === '_') {
      const key = n.quasi.quasis.map((q, i) => (i ? `{${i - 1}}` : '') + q.value.cooked).join('');
      if (!used.has(key)) used.set(key, at(n));
      return walk(n.quasi.expressions);
    }
    const s =
      n.type === 'Literal' && typeof n.value === 'string'
        ? n.value
        : n.type === 'TemplateElement'
          ? n.value.cooked
          : '';
    if (/[\u4e00-\u9fff]/.test(s) && s !== '简体中文') bare.push(`${at(n)}  ${s.slice(0, 60)}`);
    for (const k in n) if (k !== 'type') walk(n[k]);
  };
  walk(parseAst(text).body);
}
const en = (await import('../src/en.js')).default;
const missing = [...used].filter(([k]) => !(k in en)),
  extra = Object.keys(en).filter(k => !used.has(k));
const holes = [...used].filter(
  ([k]) =>
    k in en && [...new Set(k.match(/\{\d+/g))].sort().join() !== [...new Set(en[k].match(/\{\d+/g))].sort().join(),
);
if (process.argv[2] === '--json')
  console.log(
    JSON.stringify(
      missing.map(m => m[0]),
      null,
      1,
    ),
  );
else {
  for (const [k, at] of missing) console.log('没有英文', at, JSON.stringify(k));
  for (const k of extra) console.log('没人用  ', JSON.stringify(k));
  for (const [k, at] of holes) console.log('占位不一致', at, JSON.stringify(k), '→', JSON.stringify(en[k]));
  for (const b of bare) console.log('没包起来', b);
  console.log(
    `${used.size} 句，缺 ${missing.length}，多 ${extra.length}，占位不一致 ${holes.length}，没包起来 ${bare.length}`,
  );
}
process.exitCode = missing.length + extra.length + holes.length + bare.length ? 1 : 0;
