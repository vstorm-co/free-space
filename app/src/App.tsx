import { useCallback, useEffect, useMemo, useReducer, useState } from "react";
import { type Api, toFailure } from "./core/api";
import { certain, total } from "./core/groups";
import { isLanguage, LANGUAGES, TextContext, useLanguage } from "./core/i18n";
import type { CleanEvent, Item, Summary } from "./core/schema";
import { type Choice, chosen, initial, picked, plan, reduce, type State } from "./core/state";
import type { Texts } from "./core/text";
import { Ring, type RingModel, type Segment } from "./ring/Ring";
import { useTheme } from "./theme";
import { Button, Logo } from "./ui";
import { DiskBar } from "./views/DiskBar";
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

  const scan =
    state.view === "ready" || state.view === "sort" || state.view === "confirm"
      ? state.results.data.scan
      : null;
  // Kept between renders, or each one would ask for the icons again.
  const icons = useCallback(
    async (ids: number[]) => (scan === null ? {} : api.icons(scan, ids)),
    [api, scan],
  );

  // Kept between renders too: a card in flight waits for one of them.
  const swipe = useCallback((choice: Choice) => dispatch({ do: "swipe", choice }), []);
  const undo = useCallback(() => dispatch({ do: "undo" }), []);

  const on: Handlers = {
    icons,
    swipe,
    undo,
    sort: () => {
      setOpen(null);
      setHover(null);
      dispatch({ do: "sort" });
    },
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
      const { scan } = state.results.data;
      const { remove, erase, trash } = plan(state.results);
      const ids = (items: Item[]) => items.map((item) => item.id);
      const onEvent = (event: CleanEvent) => dispatch({ do: "clean-event", event });
      dispatch({ do: "clean" });
      const work = async () => {
        const steps = [
          // First, because deleting inside a folder would look like fresh work in it.
          [api.trash, trash],
          [api.clean, remove],
          [api.erase, erase],
        ] as const;
        const done: Summary[] = [];
        for (const [act, items] of steps) {
          if (items.length === 0 || done.at(-1)?.stopped) continue;
          done.push(await act(scan, ids(items), onEvent));
        }
        const [first, last] = [done[0], done.at(-1)];
        if (!first || !last) throw new Error("nothing was chosen");
        return { ...last, before: first.before };
      };
      work().then((summary) => dispatch({ do: "cleaned", summary }), fail);
    },
    stop: () => {
      dispatch({ do: "stopping" });
      api.stop().catch(fail);
    },
    select: (ids, value) => dispatch({ do: "select", ids, on: value }),
    reveal: (id) => {
      if (scan !== null) api.reveal(scan, id).catch(fail);
    },
    revealKept: () => {
      api.revealKept().catch(fail);
    },
    openTrash: () => {
      api.openTrash().catch(fail);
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
          {(ready || state.view === "sort" || state.view === "confirm") && (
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
          <div className="flex h-full min-h-0 flex-col items-center gap-6">
            <div className="@container-size relative grid min-h-0 w-full flex-1 place-items-center">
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
            <DiskBar state={state} />
          </div>
          <div className="flex h-full max-h-190 min-h-0 w-full max-w-120 flex-col justify-center pt-4 pb-2">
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

/** Things in the Trash still take up space, so the number speaks about them, not about free space. */
function trashCenter(items: Item[], { words, size }: Texts, moved = false) {
  const sum = total(items);
  const [value = "", unit = ""] = sum > 0 ? size(sum).split("\u00a0") : ["0", "GB"];
  return { value, label: moved ? words.ring.inTrash(unit) : words.ring.trash(unit) };
}

function centerOf(
  state: State,
  focus: string | null,
  text: Texts,
): { value: string; label: string } {
  const { words, gigabytes, size } = text;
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
    case "sort":
    case "confirm":
    case "ready": {
      if (state.results.sorting) return trashCenter(chosen(state.results), text);
      const group = state.results.groups.find((g) => g.key === focus);
      const { remove, erase, trashed } = plan(state.results);
      const questions = [...erase, ...trashed];
      // The big number has the same unit as in the list.
      const [value = "", unit = ""] = size(
        group ? group.allocated : certain(remove) + total(questions),
      ).split("\u00a0");
      if (group) return { value, label: `${unit}, ${words.groups[group.label][0]}` };
      return { value, label: questions.length > 0 ? say.possible(unit) : say.certain(unit) };
    }
    case "clean":
      if (state.results.sorting) return trashCenter(chosen(state.results), text);
      return { value: gigabytes(state.free), label: say.free };
    case "done":
      if (state.results.sorting) {
        const moved = chosen(state.results).filter((i) => state.fates.get(i.id)?.is === "removed");
        return trashCenter(moved, text, true);
      }
      return { value: gigabytes(state.summary.after.free), label: say.free };
  }
}

function ringModel(state: State, focus: string | null): RingModel {
  const base = {
    logo: false,
    free: null,
    progress: null,
    segments: [],
    focus,
    slice: null,
    raised: false,
    merged: false,
  };
  switch (state.view) {
    case "start":
    case "failed": {
      const { disk } = state;
      return { ...base, logo: true, free: disk && disk.total > 0 ? disk.free / disk.total : null };
    }
    case "scan": {
      const used = state.disk ? state.disk.total - state.disk.free : null;
      // The home folder is only a part of the used space, so the ring fills up at the end.
      const share =
        state.step === "walking" ? (used ? Math.min(0.92, state.bytes / used) : 0.5) : 0.97;
      return { ...base, progress: share };
    }
    case "ready":
    case "sort":
    case "confirm":
    case "clean":
    case "done": {
      const { groups, deck, sorting } = state.results;
      const selected = picked(state.results);
      const trashed = new Set(plan(state.results).trashed.map((item) => item.id));
      const fates = state.view === "clean" || state.view === "done" ? state.fates : null;
      const segments = groups.flatMap((g) =>
        g.items.map((item): Segment => {
          const fate = fates?.get(item.id);
          const waits = trashed.has(item.id);
          return {
            id: item.id,
            group: g.key,
            size: item.allocated,
            verdict: item.verdict,
            selected: selected.has(item.id) && fate?.is !== "refused",
            // The Trash still takes up the space.
            gone: waits || !fate ? 0 : fate.is === "removed" ? 1 : fate.is === "removing" ? 0.6 : 0,
          };
        }),
      );
      return {
        ...base,
        segments,
        slice: (state.view === "sort" ? deck.queue[deck.choices.length] : null) ?? null,
        raised: state.view !== "done",
        merged: state.view === "done" && !sorting,
      };
    }
  }
}
