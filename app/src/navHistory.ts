import type { LoopRoute } from './loop/route';
export type Location =
  | { kind: "loop"; route?: LoopRoute }
  | { kind: "canvas"; selected: string | null }
  | { kind: "blocks"; id: string }
  | { kind: "editor"; rel: string; line: number };

const same = (a: Location, b: Location) => a.kind === b.kind && (
  a.kind === "loop" && b.kind === "loop" ? JSON.stringify(a.route ?? {page:'home'}) === JSON.stringify(b.route ?? {page:'home'}) :
  a.kind === "canvas" && b.kind === "canvas" ? a.selected === b.selected :
  a.kind === "blocks" && b.kind === "blocks" ? a.id === b.id :
  a.kind === "editor" && b.kind === "editor" && a.rel === b.rel && a.line === b.line);

/** 位置总数最多 100；小幅移动更新当前位置，保留跳转前的最新行。 */
export class NavHistory {
  private past: Location[] = [];
  private future: Location[] = [];
  current: Location;
  constructor(initial: Location) { this.current = initial; }
  get canBack() { return this.past.length > 0; }
  get canForward() { return this.future.length > 0; }
  destinations(forward: boolean): readonly Location[] { return [...(forward ? this.future : this.past)].reverse(); }
  push(next: Location): boolean {
    if (same(this.current, next)) return false;
    const previous = this.current;
    if (!(previous.kind === "editor" && next.kind === "editor" && previous.rel === next.rel && Math.abs(previous.line - next.line) < 10)) {
      this.past = [...this.past, previous].slice(-99);
    }
    this.current = next;
    this.future = [];
    return true;
  }
  back(valid: (loc: Location) => boolean = () => true): Location | null { return this.travel(false, valid); }
  forward(valid: (loc: Location) => boolean = () => true): Location | null { return this.travel(true, valid); }
  private travel(forward: boolean, valid: (loc: Location) => boolean): Location | null {
    const source = forward ? this.future : this.past;
    let next: Location | undefined;
    while ((next = source.pop())) {
      if (!valid(next)) continue;
      (forward ? this.past : this.future).push(this.current);
      this.current = next;
      return next;
    }
    return null;
  }
}
