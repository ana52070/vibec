import type { Fn } from "./api";

export interface TreeNode { path: string; name: string; children?: TreeNode[]; changeCount?: number }
export interface TreeRow { node: TreeNode; depth: number }
export interface FileChange {path:string;status:string;additions?:number|null;deletions?:number|null}
export function changeMap(status: {staged:FileChange[];unstaged:FileChange[]}): Map<string,FileChange> {
  return new Map([...status.staged,...status.unstaged].map(c=>[c.path,c]));
}
export function buildChangeTree(files:string[], changes:Map<string,FileChange>, changedOnly:boolean):TreeNode[] {
  const tree=buildTree(changedOnly ? [...changes.keys()] : [...new Set([...files,...changes.keys()])]);
  const count=(node:TreeNode):number => node.changeCount=node.children ? node.children.reduce((n,c)=>n+count(c),0) : Number(changes.has(node.path));
  tree.forEach(count); return tree;
}
export function buildTree(files: string[]): TreeNode[] {
  const roots: TreeNode[] = [];
  const nodes = new Map<string, TreeNode>();
  for (const file of files) {
    const parts = file.replace(/\/$/, "").split("/");
    let siblings = roots;
    for (let i = 0; i < parts.length; i++) {
      const path = parts.slice(0, i + 1).join("/");
      let node = nodes.get(path);
      if (!node) {
        node = { path, name: parts[i], ...(i < parts.length - 1 || file.endsWith("/") ? { children: [] } : {}) };
        nodes.set(path, node);
        siblings.push(node);
      }
      siblings = node.children ?? [];
    }
  }
  const sort = (nodes: TreeNode[]) => {
    nodes.sort((a, b) => Number(!!b.children) - Number(!!a.children) || a.name.localeCompare(b.name));
    for (const node of nodes) if (node.children) sort(node.children);
  };
  sort(roots);
  return roots;
}

export function visibleRows(tree: TreeNode[], expanded: Set<string>, query: string): TreeRow[] {
  const q = query.trim().toLowerCase();
  const matches = new Set<string>();
  if (q) {
    const visit = (node: TreeNode): boolean => {
      const hit = node.children ? node.children.map(visit).some(Boolean) : node.name.toLowerCase().includes(q);
      if (hit) matches.add(node.path);
      return hit;
    };
    tree.forEach(visit);
  }
  const rows: TreeRow[] = [];
  const walk = (nodes: TreeNode[], depth: number) => {
    for (const node of nodes) {
      if (q && !matches.has(node.path)) continue;
      rows.push({ node, depth });
      if (node.children && (q || expanded.has(node.path))) walk(node.children, depth + 1);
    }
  };
  walk(tree, 0);
  return rows;
}

export function fileCounts(functions: Pick<Fn, "file" | "status">[]): Map<string, { stale: number; missing: number }> {
  const counts = new Map<string, { stale: number; missing: number }>();
  for (const fn of functions) {
    const count = counts.get(fn.file) ?? { stale: 0, missing: 0 };
    if (fn.status !== "fresh") count[fn.status]++;
    counts.set(fn.file, count);
  }
  return counts;
}
