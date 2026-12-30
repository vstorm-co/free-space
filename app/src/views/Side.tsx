import { useState } from "react";
import { certain, type Group, total } from "../core/groups";
import { useText } from "../core/i18n";
import type { Item } from "../core/schema";
import {
  type Choice,
  type Fate,
  picked,
  plan,
  type Results,
  type State,
  whole,
} from "../core/state";
import { ItemIcon } from "../icons";
import { Button, Check, Panel, Step, Tick, Title } from "../ui";
import { DeckView } from "./Deck";
import { List } from "./List";
import { useIcons } from "./useIcons";

export type Handlers = {
  scan: () => void;
  ask: () => void;
  back: () => void;
  sort: () => void;
  swipe: (choice: Choice) => void;
  undo: () => void;
  clean: () => void;
  stop: () => void;
  select: (ids: number[], on: boolean) => void;
  reveal: (id: number) => void;
  revealKept: () => void;
  openTrash: () => void;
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
      const { remove, erase, trashed } = plan(state.results);
      const shared = total(remove) - certain(remove);
      const questions = [...erase, ...trashed];
      const nothing = remove.length + questions.length === 0;
      const freed = certain(remove) + total(questions);
      return (
        <Panel>
          <div>
            <Title>{nothing ? words.ready.empty : words.ready.title}</Title>
            {!nothing && (
              <p className="text-grey mt-2 text-base">
                {trashed.length > 0 && `${words.ready.withTrash(size(total(trashed)))} `}
                {erase.length > 0 && `${words.ready.withDocker(size(total(erase)))} `}
                {questions.length > 0 ? words.ready.rest : words.ready.text}
                {questions.length === 0 &&
                  shared > 0.1 * total(remove) &&
                  ` ${words.ready.shared(size(total(remove)))}`}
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
            onSort={on.sort}
            loadIcons={on.icons}
          />
          <Button variant="primary" className="flex-none" disabled={nothing} onClick={on.ask}>
            {nothing ? words.ready.nothing : words.ready.free(size(freed))}
          </Button>
        </Panel>
      );
    }
    case "sort":
      return <DeckView results={state.results} home={state.results.data.home} on={on} />;
    case "confirm": {
      const what = plan(state.results);
      if (what.trash.length + what.erase.length === 0)
        return <Confirm items={what.remove} on={on} />;
      return <ConfirmQuestions results={state.results} on={on} />;
    }
    case "clean": {
      const current = state.results.data.items.find(
        (i) => state.fates.get(i.id)?.is === "removing",
      );
      return (
        <Panel>
          <div>
            <Title>
              {state.stopping
                ? words.clean.stopping
                : allMoved(state.results)
                  ? words.clean.trashing
                  : words.clean.title}
            </Title>
            <p className="text-grey mt-2.5 min-h-6 text-base">
              {state.stopping
                ? words.clean.finishing
                : current
                  ? current.trash
                    ? words.clean.moving(name(current))
                    : words.clean.current(name(current))
                  : words.clean.comparing}
            </p>
          </div>
          <CleanSteps
            groups={state.results.groups}
            selected={picked(state.results)}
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

/** Nothing but the Trash: the title may say so. */
function allMoved(results: Results): boolean {
  const { remove, erase } = plan(results);
  return remove.length + erase.length === 0;
}

/** Shown when any of the chosen items was a question. */
function ConfirmQuestions({ results, on }: { results: Results; on: Handlers }) {
  const { remove, erase, trash, trashed } = plan(results);
  const { words, size } = useText();
  const [sure, setSure] = useState(false);
  const say = words.confirmTrash;
  const only = allMoved(results);
  return (
    <Panel>
      <Title>
        {only
          ? say.title(trash.length)
          : words.confirm.title(remove.length + erase.length + trash.length)}
      </Title>
      <div className="-mr-3 flex min-h-0 flex-col gap-4 overflow-y-auto pr-3">
        {erase.length > 0 && (
          <section className="bg-warn rounded-2xl px-5 py-4">
            <h2 className="text-base font-semibold">{words.confirmDocker.title(erase.length)}</h2>
            <p className="mt-1 text-sm">{words.confirmDocker.text(size(total(erase)))}</p>
            <Chosen items={erase} results={results} on={on} explained />
          </section>
        )}
        {trash.length > 0 && (
          <section>
            <p className="text-grey text-base">
              {!only && `${say.part(trash.length)} `}
              {say.text(size(total(trashed)))}
            </p>
            <Chosen items={trash} results={results} on={on} />
          </section>
        )}
        {remove.length > 0 && (
          <p className="bg-soft rounded-2xl px-5 py-4 text-base">
            {say.also(remove.length, size(total(remove)), size(certain(remove)))}
          </p>
        )}
        <p className="text-grey text-base">{say.again}</p>
      </div>
      {erase.length > 0 && (
        <button
          type="button"
          role="checkbox"
          aria-checked={sure}
          className="hover:bg-soft -mx-3 flex min-h-11 flex-none items-center gap-3 rounded-xl px-3 text-left text-base font-medium"
          onClick={() => setSure(!sure)}
        >
          <Check state={sure ? "on" : "off"} />
          {words.confirmDocker.sure}
        </button>
      )}
      <div className="flex flex-none flex-wrap gap-2.5">
        <Button
          variant="primary"
          className="flex-1"
          disabled={erase.length > 0 && !sure}
          onClick={on.clean}
        >
          {only ? say.go : trash.length > 0 ? say.goBoth : words.confirm.go}
        </Button>
        <Button variant="secondary" onClick={on.back}>
          {words.confirm.back}
        </Button>
      </div>
    </Panel>
  );
}

type ChosenProps = { items: Item[]; results: Results; on: Handlers; explained?: boolean };

function Chosen({ items, results, on, explained = false }: ChosenProps) {
  const { size, name, explain } = useText();
  const icons = useIcons(items, true, on.icons);
  return (
    <ul className="mt-2 text-base">
      {items.map((item) => (
        <li key={item.id} className="flex items-center gap-3 py-1.5">
          <ItemIcon item={item} src={icons[item.id]} className="size-9" />
          <span className="min-w-0 flex-1 break-words">
            {name(item)}
            {explained && <span className="block text-[13px]">{explain(item)}</span>}
          </span>
          <span className="whitespace-nowrap">{size(whole(results, item))}</span>
        </li>
      ))}
    </ul>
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
  const what = plan(results);
  const done = (items: Item[]) => items.filter((item) => fates.get(item.id)?.is === "removed");
  const moved = done(what.trash);
  const deleted = done([...what.remove, ...what.erase]);
  const kept = all.some(([, f]) => f.is === "removed" && f.kept);
  const unfinished = all.some(([, f]) => f.is === "removed" && f.unfinished);
  const refusals = all.flatMap(([id, f]) => {
    // What is inside a folder shares its fate and needs no line of its own.
    const item = [...what.trash, ...what.remove, ...what.erase].find((i) => i.id === id);
    return f.is === "refused" && item ? [{ id, name: name(item), why: refused(f.reason) }] : [];
  });
  return (
    <Panel>
      {removed.length > 0 && <Tick />}
      <h1 className="text-[50px] leading-[1.05] font-medium tracking-[-0.045em]">
        {removed.length === 0
          ? words.done.nothing
          : summary.stopped
            ? words.done.stopped
            : words.done.title}
        {/* Other programs write to the disk too, so a tiny or negative change says nothing. */}
        {deleted.length > 0 && gained > 5e7 && (
          <>
            <br />
            {words.done.gained(size(gained))}
          </>
        )}
      </h1>
      {moved.length > 0 && (
        <p className="text-grey text-lg">
          {words.done.trashed(moved.length, size(total(done(what.trashed))))}
        </p>
      )}
      {deleted.length > 0 && (
        <p className="text-grey text-lg">
          {words.done.removed(deleted.length, `${gigabytes(summary.after.free)}\u00a0GB`)}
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
        {moved.length > 0 && (
          <Button variant="secondary" onClick={on.openTrash}>
            {words.done.openTrash}
          </Button>
        )}
        {kept && (
          <Button variant="secondary" onClick={on.revealKept}>
            {words.done.showKept}
          </Button>
        )}
      </div>
    </Panel>
  );
}
