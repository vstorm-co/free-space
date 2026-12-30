import { certain, total } from "../core/groups";
import { useText } from "../core/i18n";
import { diskOf, plan, type State } from "../core/state";

/** The disk now, and as it would be after what is selected goes. */
export function DiskBar({ state }: { state: State }) {
  const { words, size } = useText();
  const space = diskOf(state);
  if (!space) return null;
  const say = words.disk;
  const free = state.view === "clean" ? state.free : space.free;
  const used = space.total - free;
  const { sure, erase, trash, gained } = effect(state);
  const waiting = Math.min(sure + erase + trash, used);
  const share = (bytes: number) => `${(bytes / space.total) * 100}%`;
  const part = "transition-[width] duration-500 motion-reduce:transition-none";
  return (
    <div className="w-full max-w-130">
      <div aria-hidden="true" className="bg-soft flex h-2 overflow-hidden rounded-full">
        <span className={`bg-ring-ask ${part}`} style={{ width: share(used - waiting) }} />
        <span
          className={`bg-ring-off ${part}`}
          style={{ width: share(waiting - Math.min(sure + erase, waiting)) }}
        />
        <span
          className={`bg-accent ${part}`}
          style={{ width: share(Math.min(sure + erase, waiting)) }}
        />
      </div>
      <dl className="mt-2.5 flex justify-between gap-4">
        <Figure label={say.size} value={size(space.total)} />
        <Figure label={say.used} value={size(used)} />
        <Figure label={say.free} value={size(free)} />
        {gained !== null && <Figure label={say.gained} value={size(gained)} />}
        {waiting > 0 && (
          <Figure
            strong
            label={say.after}
            // Some files share space with others, so the sum is never exact.
            value={
              trash + erase > 0
                ? say.about(size(free + waiting))
                : say.atLeast(size(free + waiting))
            }
          />
        )}
      </dl>
      {/* Keeps its place, so that the ring does not jump when the first question is selected. */}
      <p className="text-grey mt-2 min-h-5 text-[13px]">{trash > 0 && say.trash(size(trash))}</p>
    </div>
  );
}

type FigureProps = { label: string; value: string; strong?: boolean };

function Figure({ label, value, strong = false }: FigureProps) {
  return (
    <div className={`flex flex-col ${strong ? "text-accent" : ""}`}>
      <dt className={`text-[13px] ${strong ? "" : "text-grey"}`}>{label}</dt>
      <dd className="font-semibold whitespace-nowrap tabular-nums">{value}</dd>
    </div>
  );
}

type Effect = { sure: number; erase: number; trash: number; gained: number | null };

/** Bytes sure to come back, promised by Docker, that wait in the Trash, and that came back already. */
function effect(state: State): Effect {
  switch (state.view) {
    case "start":
    case "scan":
    case "failed":
      return { sure: 0, erase: 0, trash: 0, gained: null };
    case "ready":
    case "sort":
    case "confirm": {
      const { remove, erase, trashed } = plan(state.results);
      return { sure: certain(remove), erase: total(erase), trash: total(trashed), gained: null };
    }
    case "clean":
    case "done": {
      const { remove, erase, trashed } = plan(state.results);
      const moved = trashed.filter((item) => state.fates.get(item.id)?.is === "removed");
      const [before, now] =
        state.view === "done"
          ? [state.summary.before.free, state.summary.after.free]
          : [state.results.data.disk.free, state.free];
      const gained = remove.length + erase.length > 0 ? Math.max(0, now - before) : null;
      return { sure: 0, erase: 0, trash: total(moved), gained };
    }
  }
}
