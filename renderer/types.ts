export interface ColorData {
  hex: string;
  r: number;
  g: number;
  b: number;
}

/** The cursor in the page's CSS pixels. */
export interface PositionData {
  x: number;
  y: number;
}

export interface PixelGridData {
  centerColor: ColorData;
  colorName: string | null;
  pixels: Array<Array<ColorData>>;
  diameter: number;
  gridSize: number;
  squareSize: number;
}
