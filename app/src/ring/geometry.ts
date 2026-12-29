export const TAU = 2 * Math.PI;
export const INNER = 228;
export const OUTER = 344;
export const OUTER_KEEP = 312;

/** Angles start at the top and grow clockwise. */
function point(radius: number, angle: number): string {
  return `${(radius * Math.sin(angle)).toFixed(1)} ${(-radius * Math.cos(angle)).toFixed(1)}`;
}

/** A ring slice. The sides are pulled in by a constant width, so gaps look parallel. */
export function slice(inner: number, outer: number, from: number, to: number): string {
  const inset = (radius: number) => Math.min(6 / radius, (to - from) * 0.42);
  const a = inset(inner);
  const b = inset(outer);
  const large = (span: number) => (span > Math.PI ? 1 : 0);
  const r0 = inner.toFixed(1);
  const r1 = outer.toFixed(1);
  return [
    `M${point(inner, from + a)}`,
    `L${point(outer, from + b)}`,
    `A${r1} ${r1} 0 ${large(to - from - 2 * b)} 1 ${point(outer, to - b)}`,
    `L${point(inner, to - a)}`,
    `A${r0} ${r0} 0 ${large(to - from - 2 * a)} 0 ${point(inner, from + a)}Z`,
  ].join("");
}

/** Moves a slice away from the centre along its middle. */
export function shift(distance: number, angle: number): string {
  return `translate(${(distance * Math.sin(angle)).toFixed(1)} ${(-distance * Math.cos(angle)).toFixed(1)})`;
}

export const ease = (x: number) => x * x * (3 - 2 * x);
export const clamp = (x: number) => Math.max(0, Math.min(1, x));

/** Moves `value` towards `goal`; lands exactly, so the animation can stop. */
export function approach(value: number, goal: number, rate: number): number {
  const next = value + (goal - value) * rate;
  return Math.abs(goal - next) < 0.002 ? goal : next;
}
