import { createContext } from 'react';

export type LodLevel = 'full' | 'compact' | 'minimal';

export const LodContext = createContext<LodLevel>('full');

export interface HighlightState {
  activeIds: ReadonlySet<string>;
  neighborIds: ReadonlySet<string>;
  pickedFnId: string | null;
}

export const HighlightContext = createContext<HighlightState>({
  activeIds: new Set(),
  neighborIds: new Set(),
  pickedFnId: null,
});

export function lodForZoom(zoom: number): LodLevel {
  return zoom < 0.14 ? 'minimal' : zoom < 0.3 ? 'compact' : 'full';
}
