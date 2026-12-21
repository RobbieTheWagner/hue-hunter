import type { PixelGridData, PositionData } from './types';

export type Input =
  | 'select'
  | 'cancel'
  | `zoom-diameter/${number}`
  | `zoom-density/${number}`;

declare global {
  interface Window {
    __hueHunter?: {
      frame(position: PositionData, grid: PixelGridData): void;
    };
  }
}

/** Reports input to the plugin, which serves this page and reads these paths. */
export function send(input: Input): void {
  void fetch(`input/${input}`, { method: 'POST' });
}

/** The plugin calls this with every sampled frame. */
export function onFrame(
  handler: (position: PositionData, grid: PixelGridData) => void
): void {
  window.__hueHunter = { frame: handler };
}
