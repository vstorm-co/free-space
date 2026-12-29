import { type Group, group } from "./groups";
import type { CleanEvent, Failure, Reason, ScanEvent, ScanResult, Space, Summary } from "./schema";

export type Fate =
  | { is: "removing" }
  | { is: "removed"; kept: boolean; unfinished: boolean }
  | { is: "refused"; reason: Reason };

/** What to do with one card. */
export type Choice = "trash" | "keep";

/** Questions shown one by one. The first `choices.length` of them have an answer. */
export type Deck = { queue: readonly number[]; choices: readonly Choice[] };

export function forTrash(deck: Deck): ReadonlySet<number> {
  return new Set(deck.queue.filter((_, i) => deck.choices[i] === "trash"));
}

export type Results = {
  data: ScanResult;
  groups: Group[];
  selected: ReadonlySet<number>;
  deck: Deck;
  /** True from the first card to the end: the next step moves the picked cards to the
   * Trash, instead of deleting what is selected in the list. */
  sorting: boolean;
};

export type State =
  | { view: "start"; disk: Space | null }
  | {
      view: "scan";
      disk: Space | null;
      files: number;
      bytes: number;
      step: "walking" | "checking" | "measuring";
    }
  | { view: "ready" | "sort" | "confirm"; results: Results }
  | {
      view: "clean";
      results: Results;
      fates: ReadonlyMap<number, Fate>;
      free: number;
      stopping: boolean;
    }
  | { view: "done"; results: Results; fates: ReadonlyMap<number, Fate>; summary: Summary }
  | { view: "failed"; failure: Failure; disk: Space | null };

export type Action =
  | { do: "disk"; disk: Space }
  | { do: "scan" }
  | { do: "scan-event"; event: ScanEvent }
  | { do: "scanned"; data: ScanResult }
  | { do: "select"; ids: number[]; on: boolean }
  | { do: "sort" }
  | { do: "swipe"; choice: Choice }
  | { do: "undo" }
  | { do: "ask" }
  | { do: "back" }
  | { do: "clean" }
  | { do: "clean-event"; event: CleanEvent }
  | { do: "stopping" }
  | { do: "cleaned"; summary: Summary }
  | { do: "failed"; failure: Failure };

export const initial: State = { view: "start", disk: null };

export function diskOf(state: State): Space | null {
  switch (state.view) {
    case "start":
    case "scan":
    case "failed":
      return state.disk;
    case "done":
      return state.summary.after;
    default:
      return state.results.data.disk;
  }
}

/** What the next step is about. */
export function picked(results: Results): ReadonlySet<number> {
  return results.sorting ? forTrash(results.deck) : results.selected;
}

export function chosen(results: Results) {
  const ids = picked(results);
  return results.data.items.filter((item) => ids.has(item.id));
}

const withResults = <S extends { results: Results }>(state: S, change: Partial<Results>): S => ({
  ...state,
  results: { ...state.results, ...change },
});

/** Actions that do not fit the current view are late or repeated, so they change nothing. */
export function reduce(state: State, action: Action): State {
  switch (action.do) {
    case "disk":
      return state.view === "start" ? { ...state, disk: action.disk } : state;
    case "scan":
      if (state.view === "scan" || state.view === "clean") return state;
      return { view: "scan", disk: diskOf(state), files: 0, bytes: 0, step: "walking" };
    case "scan-event":
      if (state.view !== "scan") return state;
      return action.event.event === "walking"
        ? { ...state, files: action.event.files, bytes: action.event.bytes }
        : { ...state, step: action.event.phase };
    case "scanned": {
      if (state.view !== "scan") return state;
      const { data } = action;
      const safe = data.items.filter((item) => item.verdict === "safe");
      return {
        view: "ready",
        results: {
          data,
          groups: group(data.items),
          selected: new Set(safe.map((item) => item.id)),
          sorting: false,
          deck: {
            // The biggest first, because they matter most.
            queue: data.items
              .filter((item) => item.trash)
              .sort((a, b) => b.allocated - a.allocated)
              .map((item) => item.id),
            choices: [],
          },
        },
      };
    }
    case "select": {
      if (state.view !== "ready") return state;
      const selected = new Set(state.results.selected);
      for (const item of state.results.data.items) {
        if (item.verdict !== "safe" || !action.ids.includes(item.id)) continue;
        if (action.on) selected.add(item.id);
        else selected.delete(item.id);
      }
      return { ...state, results: { ...state.results, selected } };
    }
    case "ask":
      return (state.view === "ready" || state.view === "sort") && picked(state.results).size > 0
        ? { ...state, view: "confirm" }
        : state;
    case "back":
      if (state.view === "sort") {
        // The answers stay, so the user can come back to the same card.
        return withResults({ ...state, view: "ready" }, { sorting: false });
      }
      return state.view === "confirm"
        ? { ...state, view: state.results.sorting ? "sort" : "ready" }
        : state;
    case "sort":
      return state.view === "ready" && state.results.deck.queue.length > 0
        ? withResults({ ...state, view: "sort" }, { sorting: true })
        : state;
    case "swipe": {
      const { deck } = state.view === "sort" ? state.results : { deck: null };
      if (state.view !== "sort" || !deck || deck.choices.length >= deck.queue.length) return state;
      return withResults(state, {
        deck: { ...deck, choices: [...deck.choices, action.choice] },
      });
    }
    case "undo": {
      if (state.view !== "sort") return state;
      const { deck } = state.results;
      return withResults(state, { deck: { ...deck, choices: deck.choices.slice(0, -1) } });
    }
    case "clean":
      if (state.view !== "confirm") return state;
      return {
        view: "clean",
        results: state.results,
        fates: new Map(),
        free: state.results.data.disk.free,
        stopping: false,
      };
    case "clean-event": {
      if (state.view !== "clean") return state;
      const { event } = action;
      const fates = new Map(state.fates);
      switch (event.event) {
        case "started":
          fates.set(event.id, { is: "removing" });
          return { ...state, fates };
        case "removed":
          fates.set(event.id, { is: "removed", kept: event.kept, unfinished: event.unfinished });
          return { ...state, fates, free: event.free ?? state.free };
        case "refused":
          fates.set(event.id, { is: "refused", reason: event.reason });
          return { ...state, fates };
      }
      return state;
    }
    case "stopping":
      return state.view === "clean" ? { ...state, stopping: true } : state;
    case "cleaned":
      return state.view === "clean"
        ? { view: "done", results: state.results, fates: state.fates, summary: action.summary }
        : state;
    case "failed":
      return { view: "failed", failure: action.failure, disk: diskOf(state) };
  }
}
