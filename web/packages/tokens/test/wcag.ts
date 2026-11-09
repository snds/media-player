// WCAG 2 contrast, for the colours tokens.css can hold: #rrggbb, #rrggbbaa and rgba(). A see-through colour
// is first laid over what it sits on, as the browser draws it.

export type Rgba = [r: number, g: number, b: number, a: number];

export function parse(css: string): Rgba {
  const hex = /^#([0-9a-f]{6})([0-9a-f]{2})?$/i.exec(css);
  if (hex) {
    const n = parseInt(hex[1]!, 16);
    return [(n >> 16) & 255, (n >> 8) & 255, n & 255, hex[2] ? parseInt(hex[2], 16) / 255 : 1];
  }
  const rgba = /^rgba\(\s*(\d+)\s*,\s*(\d+)\s*,\s*(\d+)\s*,\s*([\d.]+)\s*\)$/i.exec(css);
  if (rgba) return [Number(rgba[1]), Number(rgba[2]), Number(rgba[3]), Number(rgba[4])];
  throw new Error(`Not a colour this test reads: ${css}`);
}

/** `top` drawn over each of `layers` in turn, from the bottom (which must be opaque). */
export function flatten(...layers: string[]): Rgba {
  const [bottom, ...rest] = layers.map(parse);
  if (!bottom || bottom[3] !== 1) throw new Error(`The bottom layer must be opaque: ${layers[0]}`);
  return rest.reduce<Rgba>((under, [r, g, b, a]) => [r * a + under[0] * (1 - a), g * a + under[1] * (1 - a), b * a + under[2] * (1 - a), 1], bottom);
}

const channel = (c: number) => {
  const s = c / 255;
  return s <= 0.04045 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
};
const luminance = ([r, g, b]: Rgba) => 0.2126 * channel(r) + 0.7152 * channel(g) + 0.0722 * channel(b);

export function ratio(a: Rgba, b: Rgba): number {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x) as [number, number];
  return (hi + 0.05) / (lo + 0.05);
}
