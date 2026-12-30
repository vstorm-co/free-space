import type { ButtonHTMLAttributes, ReactNode } from "react";

const BUTTON = {
  primary:
    "min-h-14 rounded-2xl bg-accent px-8 text-lg font-semibold text-on-accent enabled:hover:bg-accent-strong",
  secondary: "min-h-14 rounded-2xl bg-soft px-6 text-base font-medium hover:bg-line",
  quiet: "min-h-11 rounded-xl px-3.5 font-medium text-grey hover:bg-soft",
} as const;

type ButtonProps = ButtonHTMLAttributes<HTMLButtonElement> & { variant: keyof typeof BUTTON };

export function Button({ variant, className = "", ...props }: ButtonProps) {
  return <button type="button" className={`${BUTTON[variant]} ${className}`} {...props} />;
}

/** The app icon without the empty margin that systems want around it. */
export function Logo() {
  return (
    <svg
      aria-hidden="true"
      width="26"
      height="26"
      viewBox="100 100 824 824"
      className="pointer-events-none flex-none"
    >
      <defs>
        <linearGradient id="logo" x1="0" y1="0" x2="0" y2="1">
          <stop offset="0" stopColor="#4A7BFF" />
          <stop offset="1" stopColor="#1D45D0" />
        </linearGradient>
      </defs>
      <rect x="100" y="100" width="824" height="824" rx="186" fill="url(#logo)" />
      <path
        d="M674.8 544.3L796.8 555.0A288 288 0 1 1 469.0 227.2L479.7 349.2A166 166 0 1 0 674.8 544.3Z"
        fill="#FFFFFF"
        stroke="#FFFFFF"
        strokeWidth="36"
        strokeLinejoin="round"
      />
      <g opacity=".3">
        <path
          d="M544.3 349.2L555.0 227.2A288 288 0 0 1 796.8 469.0L674.8 479.7A166 166 0 0 0 544.3 349.2Z"
          fill="#FFFFFF"
          stroke="#FFFFFF"
          strokeWidth="36"
          strokeLinejoin="round"
        />
      </g>
    </svg>
  );
}

export function Title({ children }: { children: ReactNode }) {
  return (
    <h1 className="text-[28px] leading-[1.1] lg:text-[36px] font-medium tracking-[-0.035em] text-balance">
      {children}
    </h1>
  );
}

export function Panel({ children }: { children: ReactNode }) {
  return <section className="animate-enter flex min-h-0 flex-col gap-5">{children}</section>;
}

type CheckProps = { state: "on" | "off" | "mixed" };

export function Check({ state }: CheckProps) {
  return (
    <svg
      aria-hidden="true"
      width="22"
      height="22"
      viewBox="0 0 22 22"
      fill="none"
      className="flex-none"
    >
      <rect
        x="1.5"
        y="1.5"
        width="19"
        height="19"
        rx="6"
        strokeWidth="1.8"
        className={`transition-colors duration-200 ${state === "off" ? "fill-transparent stroke-grey" : "fill-accent stroke-accent"}`}
      />
      <path
        d={state === "mixed" ? "M6.5 11h9" : "M6.3 11.4l3.2 3.2 6.2-6.8"}
        strokeWidth="2.3"
        strokeLinecap="round"
        strokeLinejoin="round"
        pathLength="1"
        strokeDasharray="1"
        className={`stroke-on-accent transition-[stroke-dashoffset,opacity] duration-250 ${state === "off" ? "opacity-0 [stroke-dashoffset:1]" : "[stroke-dashoffset:0]"}`}
      />
    </svg>
  );
}

/** A tick that draws itself. */
export function Tick() {
  return (
    <svg aria-hidden="true" viewBox="0 0 56 56" fill="none" className="size-14 flex-none">
      <circle cx="28" cy="28" r="28" className="fill-accent" />
      <path
        d="M17.5 29l7.3 7.3 14-15.6"
        strokeWidth="4"
        strokeLinecap="round"
        strokeLinejoin="round"
        pathLength="1"
        strokeDasharray="1"
        className="animate-draw stroke-on-accent"
      />
    </svg>
  );
}

type StepProps = {
  name: string;
  detail: string;
  state: "waiting" | "running" | "done" | "kept";
  progress?: number;
};

/** A line with a small ring that fills up and turns into a tick. */
export function Step({ name, detail, state, progress = 0.3 }: StepProps) {
  const spinning = state === "running" && progress === 0.3;
  const share = state === "done" ? 1 : state === "running" ? Math.max(0.06, progress) : 0;
  return (
    <li
      className={`flex min-h-12 items-center gap-3.5 transition-opacity duration-300 ${state === "waiting" ? "opacity-50" : ""}`}
    >
      <svg
        aria-hidden="true"
        width="26"
        height="26"
        viewBox="0 0 26 26"
        fill="none"
        className="flex-none"
      >
        <circle cx="13" cy="13" r="10.5" strokeWidth="2.6" className="stroke-line" />
        <circle
          cx="13"
          cy="13"
          r="10.5"
          strokeWidth="2.6"
          strokeLinecap="round"
          pathLength="1"
          strokeDasharray={`${share} 1`}
          className={`origin-center stroke-accent transition-[stroke-dasharray] duration-500 ${share === 0 ? "opacity-0" : ""} ${spinning ? "animate-spin" : "-rotate-90"}`}
        />
        {state === "done" && (
          <path
            d="M8.6 13.4l3 3 5.8-6.4"
            strokeWidth="2.4"
            strokeLinecap="round"
            strokeLinejoin="round"
            className="animate-enter stroke-accent"
          />
        )}
        {state === "kept" && (
          <path d="M9 13h8" strokeWidth="2.4" strokeLinecap="round" className="stroke-grey" />
        )}
      </svg>
      <span className="min-w-0 flex-1 text-[17px]">{name}</span>
      <span className="text-grey tabular-nums">{detail}</span>
    </li>
  );
}
