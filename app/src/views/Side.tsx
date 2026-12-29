import { certain, type Group, total } from "../core/groups";
import { useText } from "../core/i18n";
import type { Item } from "../core/schema";
import { chosen, type Fate, type State } from "../core/state";
import { Button, Panel, Step, Title } from "../ui";
import { List } from "./List";

export type Handlers = {
  scan: () => void;
  ask: () => void;
  back: () => void;
  clean: () => void;
  stop: () => void;
  select: (ids: number[], on: boolean) => void;
  reveal: (id: number) => void;
  revealKept: () => void;
  openAccess: () => void;
  icons: (ids: number[]) => Promise<Record<string, string>>;
  open: (key: string | null) => void;
  hover: (key: string | null) => void;
};

type Props = { state: State; openGroup: string | null; on: Handlers };

export function Side({ state, openGroup, on }: Props) {
  const { words, size, name, notes, failed } = useText();
  switch (state.view) {
    case "start":
      return (
        <Panel>
          <h1 className="text-[48px] leading-[1.08] font-medium tracking-[-0.04em] text-balance">
            {words.start.title}
          </h1>
          <p className="text-grey text-lg">{words.start.text}</p>
          <Button variant="primary" className="self-start" onClick={on.scan}>
            {words.start.scan}
          </Button>
        </Panel>
      );
    case "scan":
      return <Scanning files={state.files} step={state.step} />;
    case "ready": {
      const { data, groups, selected } = state.results;
      const items = chosen(state.results);
      const shared = total(items) - certain(items);
      return (
        <Panel>
          <div>
            <Title>{items.length > 0 ? words.ready.title : words.ready.empty}</Title>
            {items.length > 0 && (
              <p className="text-grey mt-2 text-base">
                {words.ready.text}
                {shared > 0.1 * total(items) && ` ${words.ready.shared(size(total(items)))}`}
              </p>
            )}
          </div>
          <List
            groups={groups}
            selected={selected}
            open={openGroup}
            notes={notes(data)}
            onAccess={data.full_access ? null : on.openAccess}
            onOpen={on.open}
            onHover={on.hover}
            onSelect={on.select}
            onReveal={on.reveal}
            loadIcons={on.icons}
          />
          <Button
            variant="primary"
            className="flex-none"
            disabled={items.length === 0}
            onClick={on.ask}
          >
            {items.length === 0 ? words.ready.nothing : words.ready.free(size(certain(items)))}
          </Button>
        </Panel>
      );
    }
    case "confirm":
      return <Confirm items={chosen(state.results)} on={on} />;
    case "clean": {
      const current = state.results.data.items.find(
        (i) => state.fates.get(i.id)?.is === "removing",
      );
      return (
        <Panel>
          <div>
            <Title>{state.stopping ? words.clean.stopping : words.clean.title}</Title>
            <p className="text-grey mt-2.5 min-h-6 text-base">
              {state.stopping
                ? words.clean.finishing
                : current
                  ? words.clean.current(name(current))
                  : words.clean.comparing}
            </p>
          </div>
          <CleanSteps
            groups={state.results.groups}
            selected={state.results.selected}
            fates={state.fates}
          />
          <Button
            variant="secondary"
            className="self-start"
            disabled={state.stopping}
            onClick={on.stop}
          >
            {words.clean.stop}
          </Button>
        </Panel>
      );
    }
    case "done":
      return <Done state={state} on={on} />;
    case "failed":
      return (
        <Panel>
          <Title>{words.failed.title}</Title>
          <p role="alert" className="text-grey text-base select-text">
            {failed(state.failure)}
          </p>
          <Button variant="primary" className="self-start" onClick={on.scan}>
            {words.scanAgain}
          </Button>
        </Panel>
      );
  }
}

const SCAN_STEPS = ["walking", "checking", "measuring"] as const;

function Scanning({ files, step }: { files: number; step: (typeof SCAN_STEPS)[number] }) {
  const { words, count } = useText();
  const current = SCAN_STEPS.indexOf(step);
  return (
    <Panel>
      <div>
        <Title>{words.scan.title}</Title>
        <p className="text-grey mt-2.5 text-base tabular-nums">{words.scan.files(count(files))}</p>
      </div>
      <ul>
        {SCAN_STEPS.map((key, i) => (
          <Step
            key={key}
            name={words.scan.steps[key]}
            detail=""
            state={i < current ? "done" : i === current ? "running" : "waiting"}
          />
        ))}
      </ul>
    </Panel>
  );
}

function Confirm({ items, on }: { items: Item[]; on: Handlers }) {
  const { words, size, name } = useText();
  const say = words.confirm;
  const saving = items.filter((i) => i.verdict === "safe" && i.save_first.length > 0);
  return (
    <Panel>
      <Title>{say.title(items.length)}</Title>
      <p className="text-grey text-base">{say.text(size(total(items)), size(certain(items)))}</p>
      {saving.length > 0 && (
        <p className="bg-soft rounded-2xl px-5 py-4.5 text-base">
          <strong className="font-semibold">{say.savingTitle}</strong>{" "}
          {say.saving(saving.map(name).join(", "))}
        </p>
      )}
      <p className="text-grey text-base">{say.again}</p>
      <div className="flex flex-wrap gap-2.5">
        <Button variant="primary" className="flex-1" onClick={on.clean}>
          {say.go}
        </Button>
        <Button variant="secondary" onClick={on.back}>
          {say.back}
        </Button>
      </div>
    </Panel>
  );
}

type CleanProps = {
  groups: Group[];
  selected: ReadonlySet<number>;
  fates: ReadonlyMap<number, Fate>;
};

function CleanSteps({ groups, selected, fates }: CleanProps) {
  const { words } = useText();
  return (
    <ul>
      {groups.map((g) => {
        const items = g.items.filter((i) => selected.has(i.id));
        if (items.length === 0) return null;
        const settled = items.filter((i) =>
          ["removed", "refused"].includes(fates.get(i.id)?.is ?? ""),
        );
        const removed = items.filter((i) => fates.get(i.id)?.is === "removed");
        const started = items.some((i) => fates.has(i.id));
        const finished = settled.length === items.length;
        return (
          <Step
            key={g.key}
            name={words.groups[g.label][0]}
            detail={words.clean.progress(removed.length, items.length)}
            progress={settled.length / items.length}
            state={
              finished ? (removed.length > 0 ? "done" : "kept") : started ? "running" : "waiting"
            }
          />
        );
      })}
    </ul>
  );
}

function Done({ state, on }: { state: Extract<State, { view: "done" }>; on: Handlers }) {
  const { words, gigabytes, size, name, refused } = useText();
  const { summary, fates, results } = state;
  const gained = summary.after.free - summary.before.free;
  const all = [...fates.entries()];
  const removed = all.filter(([, f]) => f.is === "removed");
  const kept = all.some(([, f]) => f.is === "removed" && f.kept);
  const unfinished = all.some(([, f]) => f.is === "removed" && f.unfinished);
  const refusals = all.flatMap(([id, f]) => {
    const item = results.data.items.find((i) => i.id === id);
    return f.is === "refused" && item ? [{ id, name: name(item), why: refused(f.reason) }] : [];
  });
  return (
    <Panel>
      <h1 className="text-[50px] leading-[1.05] font-medium tracking-[-0.045em]">
        {removed.length === 0
          ? words.done.nothing
          : summary.stopped
            ? words.done.stopped
            : words.done.title}
        {/* Other programs write to the disk too, so a tiny or negative change says nothing. */}
        {removed.length > 0 && gained > 5e7 && (
          <>
            <br />
            {words.done.gained(size(gained))}
          </>
        )}
      </h1>
      {removed.length > 0 && (
        <p className="text-grey text-lg">
          {words.done.removed(removed.length, `${gigabytes(summary.after.free)}\u00a0GB`)}
          {unfinished && ` ${words.done.unfinished}`}
        </p>
      )}
      {refusals.length > 0 && (
        <div className="bg-warn rounded-2xl px-5 py-4 text-base">
          <strong className="font-semibold">{words.done.refused}</strong>
          <ul className="mt-1 max-h-44 overflow-y-auto">
            {refusals.map(({ id, name, why }) => (
              <li key={id} className="py-0.5">
                {name}: {why}
              </li>
            ))}
          </ul>
        </div>
      )}
      <div className="flex flex-wrap gap-2.5">
        <Button variant="primary" onClick={on.scan}>
          {words.scanAgain}
        </Button>
        {kept && (
          <Button variant="secondary" onClick={on.revealKept}>
            {words.done.showKept}
          </Button>
        )}
      </div>
    </Panel>
  );
}
