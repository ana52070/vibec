export interface ScrollCalcInput {
  scrollTop: number;
  clientHeight: number;
  targetTop: number;
  targetHeight: number;
}

export function computeNearestScrollTop({ scrollTop, clientHeight, targetTop, targetHeight }: ScrollCalcInput): number | null {
  if (clientHeight <= 0) return null;
  const targetBottom = targetTop + targetHeight;
  const viewBottom = scrollTop + clientHeight;
  if (targetTop >= scrollTop && targetBottom <= viewBottom) return null;
  if (targetTop < scrollTop || targetHeight >= clientHeight) return Math.max(0, targetTop);
  return Math.max(0, targetBottom - clientHeight);
}

export interface ScrollableSourceContainer {
  scrollTop: number;
  clientHeight: number;
  clientTop: number;
  getBoundingClientRect: () => { top: number };
  scrollTo?: (options: { top: number; behavior?: 'auto' | 'smooth' }) => void;
}

export interface HighlightRowElement {
  getBoundingClientRect: () => { top: number; height: number };
}

export function scrollSourceContainerToHighlight(
  container: ScrollableSourceContainer | null | undefined,
  hiElement: HighlightRowElement | null | undefined,
  options: { open: boolean; reduceMotion?: boolean },
): boolean {
  if (!options.open || !container || !hiElement) return false;
  const boxRect = container.getBoundingClientRect();
  const hiRect = hiElement.getBoundingClientRect();
  const targetTop = container.scrollTop + (hiRect.top - (boxRect.top + container.clientTop));
  const nextScrollTop = computeNearestScrollTop({
    scrollTop: container.scrollTop,
    clientHeight: container.clientHeight,
    targetTop,
    targetHeight: hiRect.height,
  });
  if (nextScrollTop === null || Math.abs(nextScrollTop - container.scrollTop) < 0.5) return false;
  if (typeof container.scrollTo === 'function') {
    container.scrollTo({ top: nextScrollTop, behavior: options.reduceMotion ? 'auto' : 'smooth' });
  } else {
    container.scrollTop = nextScrollTop;
  }
  return true;
}
