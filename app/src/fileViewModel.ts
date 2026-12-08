export function breadcrumbs(rel: string) {
  const parts = rel.replaceAll('\\', '/').split('/').filter(Boolean);
  return parts.map((label, i) => ({label, path: parts.slice(0, i + 1).join('/') + (i < parts.length - 1 ? '/' : ''), directory: i < parts.length - 1}));
}
export interface DiffRow {kind:'hunk'|'context'|'add'|'delete'|'note';text:string;oldLine:number|null;newLine:number|null}
export function parsePatch(patch: string): DiffRow[] {
  const rows: DiffRow[] = []; let old = 0, next = 0, hunk = false;
  for (const line of patch.split('\n')) {
    const match = /^@@ -(\d+)(?:,\d+)? \+(\d+)(?:,\d+)? @@/.exec(line);
    if (match) { old = Number(match[1]); next = Number(match[2]); hunk = true; rows.push({kind:'hunk',text:line,oldLine:null,newLine:null}); continue; }
    if (!hunk) continue;
    const kind = line[0] === '+' ? 'add' : line[0] === '-' ? 'delete' : line[0] === ' ' ? 'context' : line[0] === '\\' ? 'note' : null;
    if (!kind) continue;
    rows.push({kind,text:kind === 'note' ? line : line.slice(1),oldLine:kind === 'add' || kind === 'note' ? null : old++,newLine:kind === 'delete' || kind === 'note' ? null : next++});
  }
  return rows;
}
export function splitRows(rows: DiffRow[]): {left:DiffRow|null;right:DiffRow|null}[] {
  const result: {left:DiffRow|null;right:DiffRow|null}[] = [];
  for (let i=0; i<rows.length;) {
    if (rows[i].kind !== 'add' && rows[i].kind !== 'delete') { result.push({left:rows[i],right:rows[i]}); i++; continue; }
    const deleted:DiffRow[]=[], added:DiffRow[]=[];
    while (i<rows.length && (rows[i].kind==='add' || rows[i].kind==='delete')) { (rows[i].kind==='delete'?deleted:added).push(rows[i++]); }
    for (let j=0;j<Math.max(deleted.length,added.length);j++) result.push({left:deleted[j]??null,right:added[j]??null});
  }
  return result;
}
