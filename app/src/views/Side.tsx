import { certain, type Group, total } from "../core/groups";
import type { Item } from "../core/schema";
import { chosen, type Fate, type State } from "../core/state";
import { count, failed, gigabytes, notes, plural, refused, size } from "../core/text";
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
  open: (key: string | null) => void;
  hover: (key: string | null) => void;
};

type Props = { state: State; openGroup: string | null; on: Handlers };

export function Side({ state, openGroup, on }: Props) {
  switch (state.view) {
    case "start":
      return (
        <Panel>
          <h1 className="text-[48px] leading-[1.08] font-medium tracking-[-0.04em] text-balance">
            Zobaczmy, co zajmuje miejsce
          </h1>
          <p className="text-grey text-lg">
            Najpierw tylko patrzę. Nic nie zniknie bez Twojej zgody.
          </p>
          <Button variant="primary" className="self-start" onClick={on.scan}>
            Skanuj dysk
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
            <Title>{items.length > 0 ? "Niebieskie możesz usunąć" : "Zaznacz, co usunąć"}</Title>
            {items.length > 0 && (
              <p className="text-grey mt-2 text-base">
                Wszystko, co zaznaczone, da się odtworzyć.
                {shared > 0.1 * total(items) &&
                  ` Zajmuje ${size(total(items))}, ale część miejsca dzieli z innymi plikami.`}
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
          />
          <Button
            variant="primary"
            className="flex-none"
            disabled={items.length === 0}
            onClick={on.ask}
          >
            {items.length === 0 ? "Zaznacz coś na liście" : `Zwolnij ${size(certain(items))}`}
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
            <Title>{state.stopping ? "Zatrzymuję" : "Zwalniam miejsce"}</Title>
            <p className="text-grey mt-2.5 min-h-6 text-base">
              {state.stopping
                ? "Kończę bieżący folder. Resztę zostawiam."
                : current
                  ? `Sprawdzam i usuwam: ${current.name}`
                  : "Porównuję wolne miejsce sprzed i po"}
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
            Zatrzymaj
          </Button>
        </Panel>
      );
    }
    case "done":
      return <Done state={state} on={on} />;
    case "failed":
      return (
        <Panel>
          <Title>Coś poszło nie tak</Title>
          <p role="alert" className="text-grey text-base select-text">
            {failed(state.failure)}
          </p>
          <Button variant="primary" className="self-start" onClick={on.scan}>
            Skanuj ponownie
          </Button>
        </Panel>
      );
  }
}

const SCAN_STEPS = [
  ["walking", "Przeglądam foldery"],
  ["checking", "Pytam git, Dockera i działające programy"],
  ["measuring", "Mierzę, ile na pewno wróci"],
] as const;

function Scanning({ files, step }: { files: number; step: (typeof SCAN_STEPS)[number][0] }) {
  const current = SCAN_STEPS.findIndex(([key]) => key === step);
  return (
    <Panel>
      <div>
        <Title>Szukam tego, co zbędne</Title>
        <p className="text-grey mt-2.5 text-base tabular-nums">Sprawdzone pliki: {count(files)}</p>
      </div>
      <ul>
        {SCAN_STEPS.map(([key, name], i) => (
          <Step
            key={key}
            name={name}
            detail=""
            state={i < current ? "done" : i === current ? "running" : "waiting"}
          />
        ))}
      </ul>
    </Panel>
  );
}

function Confirm({ items, on }: { items: Item[]; on: Handlers }) {
  const saving = items.filter((i) => i.verdict === "safe" && i.save_first.length > 0);
  return (
    <Panel>
      <Title>Usunąć {plural(items.length, "pozycję", "pozycje", "pozycji")}?</Title>
      <p className="text-grey text-base">
        Zajmują {size(total(items))}, na pewno wróci {size(certain(items))}. Znikną na stałe, bez
        kosza.
      </p>
      {saving.length > 0 && (
        <p className="bg-soft rounded-2xl px-5 py-4.5 text-base">
          <strong className="font-semibold">
            Najpierw odłożę pliki, których nie da się odtworzyć.
          </strong>{" "}
          Na przykład .env i media. Będą czekać w osobnym folderze, z:{" "}
          {saving.map((i) => i.name).join(", ")}.
        </p>
      )}
      <p className="text-grey text-base">
        Tuż przed usunięciem sprawdzę każdy folder jeszcze raz. Możesz zatrzymać w każdej chwili.
      </p>
      <div className="flex flex-wrap gap-2.5">
        <Button variant="primary" className="flex-1" onClick={on.clean}>
          Usuń teraz
        </Button>
        <Button variant="secondary" onClick={on.back}>
          Wróć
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
            name={g.name}
            detail={`${removed.length} z ${items.length}`}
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
  const { summary, fates, results } = state;
  const gained = summary.after.free - summary.before.free;
  const all = [...fates.entries()];
  const removed = all.filter(([, f]) => f.is === "removed");
  const kept = all.some(([, f]) => f.is === "removed" && f.kept);
  const unfinished = all.some(([, f]) => f.is === "removed" && f.unfinished);
  const refusals = all.flatMap(([id, f]) =>
    f.is === "refused"
      ? [
          {
            id,
            name: results.data.items.find((i) => i.id === id)?.name ?? "",
            why: refused(f.reason),
          },
        ]
      : [],
  );
  return (
    <Panel>
      <h1 className="text-[50px] leading-[1.05] font-medium tracking-[-0.045em]">
        {removed.length === 0 ? "Nic nie zniknęło" : summary.stopped ? "Zatrzymane." : "Gotowe."}
        {/* Other programs write to the disk too, so a tiny or negative change says nothing. */}
        {removed.length > 0 && gained > 5e7 && (
          <>
            <br />
            Masz {size(gained)} więcej
          </>
        )}
      </h1>
      {removed.length > 0 && (
        <p className="text-grey text-lg">
          Usunięte: {plural(removed.length, "pozycja", "pozycje", "pozycji")}. Wolne miejsce:{" "}
          {gigabytes(summary.after.free)} GB.
          {unfinished && " Część plików stawia opór, spróbuję ponownie przy następnym skanie."}
        </p>
      )}
      {refusals.length > 0 && (
        <div className="bg-warn rounded-2xl px-5 py-4 text-base">
          <strong className="font-semibold">Zostało na swoim miejscu:</strong>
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
          Skanuj ponownie
        </Button>
        {kept && (
          <Button variant="secondary" onClick={on.revealKept}>
            Pokaż zachowane pliki
          </Button>
        )}
      </div>
    </Panel>
  );
}
