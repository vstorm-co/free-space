import { useEffect, useRef } from "react";
import {
  approach,
  clamp,
  ease,
  INNER,
  mark,
  OUTER,
  OUTER_KEEP,
  shift,
  slice,
  TAU,
} from "./geometry";

export type Segment = {
  id: number;
  group: string;
  size: number;
  verdict: "safe" | "decide" | "keep";
  selected: boolean;
  /** 0 is untouched, 1 is gone. */
  gone: number;
};

export type RingModel = {
  /** The mark of the app: a grey ring with a blue slice. */
  logo: boolean;
  /** Share of the disk that is free, which the blue slice of the mark then shows. */
  free: number | null;
  /** Share of the disk looked at so far, or `null` when not scanning. */
  progress: number | null;
  segments: Segment[];
  /** Group to bring forward while the rest fades. */
  focus: string | null;
  /** One slice to bring forward instead of a group. What is selected does not fade then. */
  slice: number | null;
  /** Selected slices stand out only while they can still be changed. */
  raised: boolean;
  /** Joins removed slices into one free slice. */
  merged: boolean;
};

type Props = {
  model: RingModel;
  onHover: ((group: string | null) => void) | null;
  onPick: ((group: string) => void) | null;
};

const COLOR = { safe: "ring-off", decide: "ring-ask", keep: "ring-keep" } as const;

type Motion = {
  logo: number;
  /** Angle of the blue slice of the mark. */
  mark: number;
  sweep: number;
  reveal: number;
  merge: number;
  pop: Map<number, number>;
  fade: Map<number, number>;
  gone: Map<number, number>;
};

export function Ring({ model, onHover, onPick }: Props) {
  const root = useRef<SVGGElement>(null);
  const latest = useRef(model);
  const motion = useRef<Motion>({
    logo: 1,
    mark: mark(model.free),
    sweep: 0,
    reveal: 0,
    merge: 0,
    pop: new Map(),
    fade: new Map(),
    gone: new Map(),
  });
  const wake = useRef<(() => void) | null>(null);

  // One loop for the life of the ring. It draws straight to the elements, because
  // rendering sixty slices through React on every frame would be wasted work.
  useEffect(() => {
    let frame = 0;
    let last = 0;
    const calm = window.matchMedia("(prefers-reduced-motion: reduce)");
    const tick = (now: number) => {
      const seconds = Math.min(0.05, (now - last) / 1000);
      last = now;
      const moving = advance(motion.current, latest.current, seconds, calm.matches);
      if (root.current) draw(root.current, motion.current, latest.current);
      frame = moving ? requestAnimationFrame(tick) : 0;
    };
    wake.current = () => {
      if (frame !== 0) return;
      last = performance.now();
      frame = requestAnimationFrame(tick);
    };
    wake.current();
    return () => {
      cancelAnimationFrame(frame);
      wake.current = null;
    };
  }, []);

  useEffect(() => {
    latest.current = model;
    wake.current?.();
  }, [model]);

  return (
    <svg
      aria-hidden="true"
      viewBox="-400 -400 800 800"
      className="absolute inset-0 size-full overflow-visible"
    >
      <g ref={root}>
        <circle
          r="286"
          fill="none"
          strokeWidth="116"
          className={`stroke-soft transition-opacity duration-500 ${model.segments.length > 0 && !model.merged ? "opacity-0" : ""}`}
        />
        <path data-part="logo-ring" className="fill-line stroke-line" />
        <path data-part="sweep" className="fill-ring-off stroke-ring-off" />
        {model.segments.map((segment) => (
          // biome-ignore lint/a11y/noStaticElementInteractions: a shortcut; the list offers the same to keyboards
          <path
            key={segment.id}
            data-id={segment.id}
            style={{
              color: `var(--color-${segment.selected ? "accent" : COLOR[segment.verdict]})`,
            }}
            className={`fill-current stroke-current transition-colors duration-300 ${onPick ? "cursor-pointer" : ""}`}
            onMouseEnter={onHover ? () => onHover(segment.group) : undefined}
            onMouseLeave={onHover ? () => onHover(null) : undefined}
            onClick={onPick ? () => onPick(segment.group) : undefined}
          />
        ))}
        <path data-part="wedge" className="fill-accent stroke-accent" />
      </g>
    </svg>
  );
}

/** Returns whether anything still moves. */
function advance(motion: Motion, model: RingModel, seconds: number, calm: boolean): boolean {
  let moving = false;
  const to = (value: number, goal: number, speed: number) => {
    const next = calm ? goal : approach(value, goal, 1 - Math.exp(-seconds * speed));
    if (next !== goal) moving = true;
    return next;
  };
  motion.logo = to(motion.logo, model.logo ? 1 : 0, 9);
  // Keeps its size while it fades away.
  if (model.logo) motion.mark = to(motion.mark, mark(model.free), 5);
  motion.sweep = to(motion.sweep, model.progress ?? 0, model.progress === null ? 9 : 4);
  motion.merge = to(motion.merge, model.merged ? 1 : 0, 4);

  const shown = model.segments.length > 0;
  // Constant speed, so that slices appear one after another.
  if (!shown) motion.reveal = 0;
  else if (motion.reveal < 1) {
    motion.reveal = calm ? 1 : Math.min(1, motion.reveal + seconds / 1.1);
    moving ||= motion.reveal < 1;
  }
  for (const { id, group, selected, gone } of model.segments) {
    const focused = model.slice === null ? model.focus === group : model.slice === id;
    const others = model.slice === null ? model.focus !== null : !selected;
    const pop = (model.raised && selected ? 1 : 0) + (focused ? 0.3 : 0);
    const fade = others && !focused ? 0.35 : 1;
    motion.pop.set(id, to(motion.pop.get(id) ?? 0, pop, 11));
    motion.fade.set(id, to(motion.fade.get(id) ?? 1, fade, 11));
    motion.gone.set(id, to(motion.gone.get(id) ?? 0, gone, gone === 1 ? 5 : 1.6));
  }
  return moving;
}

function draw(root: SVGGElement, motion: Motion, model: RingModel): void {
  const part = (name: string) => root.querySelector<SVGPathElement>(`[data-part="${name}"]`);
  paint(part("logo-ring"), motion.logo, slice(INNER, OUTER, motion.mark, TAU * 0.9999));
  const sweep = Math.min(0.9999, motion.sweep) * TAU;
  paint(part("sweep"), sweep > 0.02 ? 1 : 0, slice(INNER, OUTER, 0, sweep));

  const all = model.segments.reduce((sum, s) => sum + s.size, 0);
  const merge = ease(motion.merge);
  const revealed = ease(motion.reveal) * all;
  const freed = model.segments.reduce(
    (sum, s) => sum + (s.gone === 1 ? s.size * (motion.gone.get(s.id) ?? 0) : 0),
    0,
  );
  const free = all > 0 ? (freed / all) * TAU : 0;

  let before = 0;
  let angle = free * merge;
  for (const segment of model.segments) {
    const path = root.querySelector<SVGPathElement>(`[data-id="${segment.id}"]`);
    const gone = ease(motion.gone.get(segment.id) ?? 0);
    const part = clamp((revealed - before) / segment.size);
    const width =
      ((segment.size * part * (1 - merge * (segment.gone === 1 ? gone : 0))) / all) * TAU;
    const full =
      (segment.verdict === "keep" ? OUTER_KEEP : OUTER) + 40 * (motion.pop.get(segment.id) ?? 0);
    const outer = Math.max(INNER + 8, full - (full - INNER - 8) * gone * 0.55);
    const visible = width > 0.0015 && gone < 0.995;
    paint(
      path,
      visible ? (motion.fade.get(segment.id) ?? 1) * (1 - gone) : 0,
      visible ? slice(INNER, outer, angle, angle + width) : "",
      shift(gone * 56, angle + width / 2),
    );
    before += segment.size;
    angle += width;
  }

  const wedge =
    motion.logo > 0.01 ? { size: motion.mark, show: motion.logo } : { size: free, show: merge };
  const out = wedge.size > 0.01 ? wedge.show : 0;
  paint(part("wedge"), out, slice(INNER, OUTER, 0, wedge.size), shift(18 * out, wedge.size / 2));
}

function paint(path: SVGPathElement | null, opacity: number, d: string, transform = ""): void {
  if (!path) return;
  // A hidden slice must not catch the pointer.
  path.style.display = opacity < 0.01 ? "none" : "";
  path.setAttribute("opacity", opacity.toFixed(3));
  path.setAttribute("d", d);
  path.setAttribute("transform", transform);
  path.setAttribute("stroke-width", "7");
  path.setAttribute("stroke-linejoin", "round");
}
