import { useCallback, useEffect, useMemo, useReducer, useState } from "react";
import { type Api, toFailure } from "./core/api";
import { certain } from "./core/groups";
import { isLanguage, LANGUAGES, TextContext, useLanguage } from "./core/i18n";
import { chosen, initial, reduce, type State } from "./core/state";
import type { Texts } from "./core/text";
import { Ring, type RingModel, type Segment } from "./ring/Ring";
import { useTheme } from "./theme";
import { Button, Logo } from "./ui";
import { type Handlers, Side } from "./views/Side";

export function App({ api }: { api: Api }) {
  const [state, dispatch] = useReducer(reduce, initial);
  const [open, setOpen] = useState<string | null>(null);
  const [hover, setHover] = useState<string | null>(null);
  const [theme, flipTheme] = useTheme();
  const [language, setLanguage] = useLanguage();
  const text = LANGUAGES[language].texts;
  const { words } = text;

  const fail = useCallback((error: unknown) => {
    dispatch({ do: "failed", failure: toFailure(error) });
  }, []);

  useEffect(() => {
    api.disk().then((disk) => dispatch({ do: "disk", disk }), fail);
  }, [api, fail]);

  const scan = state.view === "ready" ? state.results.data.scan : null;
  // Kept between renders, or each one would ask for the icons again.
  const icons = useCallback(
    async (ids: number[]) => (scan === null ? {} : api.icons(scan, ids)),
    [api, scan],
  );

  const on: Handlers = {
    icons,
    scan: () => {
      setOpen(null);
      setHover(null);
      dispatch({ do: "scan" });
      api
        .scan((event) => dispatch({ do: "scan-event", event }))
        .then((data) => dispatch({ do: "scanned", data }), fail);
    },
    ask: () => {
      setOpen(null);
      setHover(null);
      dispatch({ do: "ask" });
    },
    back: () => dispatch({ do: "back" }),
    clean: () => {
      if (state.view !== "confirm") return;
      const { data, groups, selected } = state.results;
      // The same order as on screen.
      const ids = groups.flatMap((g) => g.items.map((i) => i.id)).filter((id) => selected.has(id));
      dispatch({ do: "clean" });
      api
        .clean(data.scan, ids, (event) => dispatch({ do: "clean-event", event }))
        .then((summary) => dispatch({ do: "cleaned", summary }), fail);
    },
    stop: () => {
      dispatch({ do: "stopping" });
      api.stop().catch(fail);
    },
    select: (ids, value) => dispatch({ do: "select", ids, on: value }),
    reveal: (id) => {
      if (state.view === "ready") api.reveal(state.results.data.scan, id).catch(fail);
    },
    revealKept: () => {
      api.revealKept().catch(fail);
    },
    openAccess: () => {
      api.openAccess().catch(fail);
    },
    open: setOpen,
    hover: setHover,
  };

  const ready = state.view === "ready";
  const focus = ready ? (hover ?? open) : null;
  const model = useMemo(() => ringModel(state, focus), [state, focus]);
  const center = centerOf(state, focus, text);

  return (
    <TextContext value={text}>
      <main className="relative flex h-screen flex-col px-10 pt-2 pb-8">
        <header data-tauri-drag-region className="flex min-h-11 items-center gap-2 pl-14">
          <span
            data-tauri-drag-region
            className="mr-auto flex items-center gap-2.5 text-base font-semibold"
          >
            <Logo />
            Free Space
          </span>
          {(ready || state.view === "confirm") && (
            <Button variant="quiet" onClick={on.scan}>
              {words.scanAgain}
            </Button>
          )}
          <select
            aria-label={words.language}
            value={language}
            onChange={(e) => {
              if (isLanguage(e.target.value)) setLanguage(e.target.value);
            }}
            className="text-grey hover:bg-soft min-h-11 cursor-pointer appearance-none rounded-xl px-3.5 text-center font-medium"
          >
            {Object.entries(LANGUAGES).map(([code, { name }]) => (
              <option key={code} value={code}>
                {name}
              </option>
            ))}
          </select>
          <Button
            variant="quiet"
            aria-label={theme === "dark" ? words.lightLook : words.darkLook}
            onClick={flipTheme}
          >
            <svg aria-hidden="true" width="20" height="20" viewBox="0 0 20 20">
              <circle
                cx="10"
                cy="10"
                r="7.2"
                fill="none"
                strokeWidth="1.6"
                className="stroke-grey"
              />
              <path d="M10 2.8a7.2 7.2 0 0 1 0 14.4z" className="fill-grey" />
            </svg>
          </Button>
        </header>
        <div className="grid min-h-0 flex-1 grid-cols-[minmax(0,1.15fr)_minmax(360px,1fr)] items-center gap-x-14">
          <div className="@container-size relative grid h-full min-h-0 place-items-center">
            <div className="relative aspect-square w-[min(100cqw,100cqh,700px)]">
              <Ring
                model={model}
                onHover={ready ? setHover : null}
                onPick={ready ? (g) => setOpen(open === g ? null : g) : null}
              />
              <div className="@container pointer-events-none absolute inset-0 flex flex-col items-center justify-center gap-1">
                <span
                  className={`text-[13.5cqw] leading-none font-medium tracking-[-0.055em] ${state.view === "scan" || state.view === "clean" ? "tabular-nums" : ""}`}
                >
                  {center.value}
                </span>
                <span className="text-grey max-w-[36cqw] text-center text-[max(13px,2.5cqw)] leading-tight">
                  {center.label}
                </span>
              </div>
            </div>
          </div>
          <div className="flex h-full max-h-190 min-h-0 w-full max-w-120 flex-col justify-center py-2">
            <Side key={state.view} state={state} openGroup={open} on={on} />
          </div>
        </div>
        <span aria-live="polite" className="sr-only">
          {words.live[state.view]}
        </span>
      </main>
    </TextContext>
  );
}

function centerOf(
  state: State,
  focus: string | null,
  { words, gigabytes, size }: Texts,
): { value: string; label: string } {
  const say = words.ring;
  switch (state.view) {
    case "start":
    case "failed":
      return {
        value: state.disk ? gigabytes(state.disk.free) : "",
        label: state.disk ? say.free : "",
      };
    case "scan":
      return { value: gigabytes(state.bytes), label: say.seen };
    case "ready":
    case "confirm": {
      const group = state.results.groups.find((g) => g.key === focus);
      // The big number has the same unit as in the list.
      const [value = "", unit = ""] = size(
        group ? group.allocated : certain(chosen(state.results)),
      ).split("\u00a0");
      return {
        value,
        label: group ? `${unit}, ${words.groups[group.label][0]}` : say.certain(unit),
      };
    }
    case "clean":
      return { value: gigabytes(state.free), label: say.free };
    case "done":
      return { value: gigabytes(state.summary.after.free), label: say.free };
  }
}

function ringModel(state: State, focus: string | null): RingModel {
  const base = { logo: false, progress: null, segments: [], focus, raised: false, merged: false };
  switch (state.view) {
    case "start":
    case "failed":
      return { ...base, logo: true };
    case "scan": {
      const used = state.disk ? state.disk.total - state.disk.free : null;
      // The home folder is only a part of the used space, so the ring fills up at the end.
      const share =
        state.step === "walking" ? (used ? Math.min(0.92, state.bytes / used) : 0.5) : 0.97;
      return { ...base, progress: share };
    }
    case "ready":
    case "confirm":
    case "clean":
    case "done": {
      const { groups, selected } = state.results;
      const fates = state.view === "clean" || state.view === "done" ? state.fates : null;
      const segments = groups.flatMap((g) =>
        g.items.map((item): Segment => {
          const fate = fates?.get(item.id)?.is;
          return {
            id: item.id,
            group: g.key,
            size: item.allocated,
            verdict: item.verdict,
            selected: selected.has(item.id) && fate !== "refused",
            gone: fate === "removed" ? 1 : fate === "removing" ? 0.6 : 0,
          };
        }),
      );
      return { ...base, segments, raised: state.view !== "done", merged: state.view === "done" };
    }
  }
}
