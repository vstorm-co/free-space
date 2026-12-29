import { type Group, group } from "./groups";
import type { CleanEvent, Failure, Reason, ScanEvent, ScanResult, Space, Summary } from "./schema";

export type Fate =
  | { is: "removing" }
  | { is: "removed"; kept: boolean; unfinished: boolean }
  | { is: "refused"; reason: Reason };

export type Results = {
  data: ScanResult;
  groups: Group[];
  selected: ReadonlySet<number>;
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
  | { view: "ready" | "confirm"; results: Results }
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

export function chosen(results: Results) {
  return results.data.items.filter((item) => results.selected.has(item.id));
}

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
      return state.view === "ready" && state.results.selected.size > 0
        ? { ...state, view: "confirm" }
        : state;
    case "back":
      return state.view === "confirm" ? { ...state, view: "ready" } : state;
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
