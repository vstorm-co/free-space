import { useEffect, useRef, useState } from "react";
import { canGo, type Group } from "../core/groups";
import { useText } from "../core/i18n";
import type { Item } from "../core/schema";
import { GROUP_SHAPE, Icon, shapeOf } from "../icons";
import { Button, Check } from "../ui";
import { useIcons } from "./useIcons";

const SECTIONS = ["safe", "decide", "keep"] as const satisfies Item["verdict"][];

type Props = {
  groups: Group[];
  selected: ReadonlySet<number>;
  open: string | null;
  notes: string[];
  /** Set when the system hides some folders from the program. */
  onAccess: (() => void) | null;
  onOpen: (key: string | null) => void;
  onHover: (key: string | null) => void;
  onSelect: (ids: number[], on: boolean) => void;
  onReveal: (id: number) => void;
  /** Starts going through the questions one by one. */
  onSort: () => void;
  loadIcons: (ids: number[]) => Promise<Record<string, string>>;
};

export function List({ groups, notes, onAccess, onSort, ...rest }: Props) {
  const say = useText().words.list;
  const [bySize, setBySize] = useState(false);
  return (
    <div data-list className="fade-end -mx-3.5 min-h-0 flex-1 overflow-y-auto pb-6">
      {onAccess && (
        <div className="bg-soft mx-3.5 mb-1 flex items-center gap-3 rounded-2xl py-2 pr-1.5 pl-4">
          <p className="min-w-0 flex-1 text-[13px]">
            <strong className="block text-sm font-medium">{say.accessTitle}</strong>
            <span className="text-grey tall:inline hidden">{say.accessText}</span>
          </p>
          <Button
            variant="quiet"
            className="text-ink hover:bg-line whitespace-nowrap"
            onClick={onAccess}
          >
            {say.accessButton}
          </Button>
        </div>
      )}
      {SECTIONS.map((verdict) => {
        const rows = groups.filter((g) => g.verdict === verdict);
        const flat = verdict === "decide" && bySize;
        if (rows.length === 0) return null;
        return (
          <section key={verdict} aria-label={say[verdict]}>
            <div className="flex min-h-9 items-center justify-between mt-2 pr-3.5">
              <h2 className="text-grey px-3.5 text-sm font-medium">{say[verdict]}</h2>
              {verdict === "decide" && (
                <span className="-mr-3 flex">
                  <button
                    type="button"
                    aria-pressed={bySize}
                    className={`hover:bg-soft min-h-9 rounded-xl px-3 text-sm font-medium ${bySize ? "text-ink bg-soft" : "text-accent"}`}
                    onClick={() => setBySize(!bySize)}
                  >
                    {say.bySize}
                  </button>
                  {rows.some((g) => g.items.some((item) => item.trash)) && (
                    <button
                      type="button"
                      className="text-accent hover:bg-soft flex min-h-9 items-center gap-2 rounded-xl px-3 text-sm font-medium"
                      onClick={onSort}
                    >
                      <Icon shape="cards" className="stroke-current" />
                      {say.sort}
                    </button>
                  )}
                </span>
              )}
            </div>
            {flat ? (
              <Biggest items={rows.flatMap((g) => g.items)} {...rest} />
            ) : (
              rows.map((g) => <GroupRow key={g.key} group={g} {...rest} />)
            )}
          </section>
        );
      })}
      {notes.length > 0 && (
        <ul className="text-grey flex flex-col gap-1.5 px-3.5 pt-5 text-sm">
          {notes.map((note) => (
            <li key={note}>{note}</li>
          ))}
        </ul>
      )}
    </div>
  );
}

/** All questions together, whatever they are. */
function Biggest({ items, selected, onSelect, onReveal, loadIcons }: BiggestProps) {
  const sorted = [...items].sort((a, b) => b.allocated - a.allocated);
  const icons = useIcons(items, true, loadIcons);
  return (
    <ul>
      {sorted.map((item) => (
        <ItemRow
          key={item.id}
          item={item}
          icon={icons[item.id]}
          selected={selected.has(item.id)}
          onSelect={onSelect}
          onReveal={onReveal}
          indent="pl-3.5"
        />
      ))}
    </ul>
  );
}

type BiggestProps = Pick<Props, "selected" | "onSelect" | "onReveal" | "loadIcons"> & {
  items: Item[];
};

/** The same as `duration-350` below. */
const UNFOLD_MS = 360;

type RowProps = Omit<Props, "groups" | "notes" | "onAccess" | "onSort"> & { group: Group };

function GroupRow({
  group,
  selected,
  open,
  onOpen,
  onHover,
  onSelect,
  onReveal,
  loadIcons,
}: RowProps) {
  const { words, size } = useText();
  const [name, hint] = words.groups[group.label];
  const row = useRef<HTMLDivElement>(null);
  const isOpen = open === group.key;
  const icons = useIcons(group.items, isOpen, loadIcons);
  const ids = group.items.filter(canGo).map((item) => item.id);
  const on = ids.filter((id) => selected.has(id)).length;
  const state = on === 0 ? "off" : on === ids.length ? "on" : "mixed";

  // The ring can open a group that is scrolled out of sight. A group near the edge
  // has its full height only after it has unfolded.
  useEffect(() => {
    if (!isOpen) return;
    const timer = setTimeout(() => {
      const element = row.current;
      const room = element?.closest("[data-list]")?.clientHeight ?? 0;
      const block = (element?.offsetHeight ?? 0) > room ? "start" : "nearest";
      element?.scrollIntoView?.({ block, behavior: "smooth" });
    }, UNFOLD_MS);
    return () => clearTimeout(timer);
  }, [isOpen]);

  return (
    <div ref={row}>
      {/* biome-ignore lint/a11y/noStaticElementInteractions: hover only highlights the ring; focus does the same below */}
      <div
        className={`hover:bg-soft flex min-h-13 items-stretch rounded-[14px] transition-colors ${isOpen ? "bg-soft" : ""}`}
        onMouseEnter={() => onHover(group.key)}
        onMouseLeave={() => onHover(null)}
      >
        {ids.length > 0 ? (
          <button
            type="button"
            role="checkbox"
            aria-checked={state === "mixed" ? "mixed" : state === "on"}
            aria-label={words.list.select(name)}
            className="grid w-12 flex-none place-items-center rounded-xl"
            onClick={() => onSelect(ids, state !== "on")}
          >
            <Check state={state} />
          </button>
        ) : (
          <span aria-hidden="true" className="grid w-12 flex-none place-items-center">
            <span
              className={`size-2.5 rounded-full ${group.verdict === "decide" ? "bg-ring-ask" : "bg-line"}`}
            />
          </span>
        )}
        <button
          type="button"
          aria-expanded={isOpen}
          className="flex min-w-0 flex-1 items-center gap-3 rounded-xl py-1.5 pr-3 text-left active:scale-100"
          onClick={() => onOpen(isOpen ? null : group.key)}
          onFocus={() => onHover(group.key)}
          onBlur={() => onHover(null)}
        >
          <Icon shape={GROUP_SHAPE[group.label]} className="stroke-ink" />
          <span className="min-w-0 flex-1">
            <span className="block text-base font-medium">{name}</span>
            <span className="text-grey block text-sm">{hint}</span>
          </span>
          <span className="text-base font-medium whitespace-nowrap">{size(group.allocated)}</span>
          <svg
            aria-hidden="true"
            width="18"
            height="18"
            viewBox="0 0 20 20"
            fill="none"
            strokeWidth="1.7"
            strokeLinecap="round"
            strokeLinejoin="round"
            className={`stroke-grey ease-spring flex-none transition-transform duration-300 ${isOpen ? "rotate-180" : ""}`}
          >
            <path d="M5 7.8l5 5 5-5" />
          </svg>
        </button>
      </div>
      <div
        className={`ease-spring grid transition-[grid-template-rows,visibility] duration-350 ${isOpen ? "visible grid-rows-[1fr]" : "invisible grid-rows-[0fr]"}`}
      >
        <ul className="min-h-0 overflow-hidden">
          {group.items.map((item) => (
            <ItemRow
              key={item.id}
              item={item}
              icon={icons[item.id]}
              selected={selected.has(item.id)}
              onSelect={onSelect}
              onReveal={onReveal}
              indent="pl-12"
            />
          ))}
        </ul>
      </div>
    </div>
  );
}

type ItemProps = Pick<Props, "onSelect" | "onReveal"> & {
  item: Item;
  icon: string | undefined;
  selected: boolean;
  indent: string;
};

function ItemRow({ item, icon, selected, onSelect, onReveal, indent }: ItemProps) {
  const { words, name, explain, size } = useText();
  const body = (
    <>
      {icon ? (
        <img src={icon} alt="" width="28" height="28" className="animate-enter -mx-1 flex-none" />
      ) : (
        <Icon shape={shapeOf(item)} className="stroke-grey" />
      )}
      <span className="min-w-0 flex-1">
        <span className="block break-words">{name(item)}</span>
        <span className="text-grey block text-[13px]">{explain(item)}</span>
      </span>
      <span className="whitespace-nowrap">{size(item.allocated)}</span>
    </>
  );
  const line = "flex min-h-11 min-w-0 flex-1 items-center gap-3 rounded-xl py-1.5 text-left";
  return (
    <li
      className={`hover:bg-soft flex items-center rounded-[14px] pr-1.5 transition-colors ${indent}`}
    >
      {canGo(item) ? (
        <button
          type="button"
          role="checkbox"
          aria-checked={selected}
          className={`${line} active:scale-100`}
          onClick={() => onSelect([item.id], !selected)}
        >
          <Check state={selected ? "on" : "off"} />
          {body}
        </button>
      ) : (
        <div className={line}>
          {item.verdict === "decide" && <span className="w-5.5 flex-none" />}
          {body}
        </div>
      )}
      {"path" in item.location ? (
        <button
          type="button"
          title={item.location.path}
          aria-label={words.list.reveal(name(item))}
          className="hover:bg-line ml-1 grid size-9 flex-none place-items-center rounded-lg"
          onClick={() => onReveal(item.id)}
        >
          <Icon shape="reveal" className="stroke-grey" />
        </button>
      ) : (
        <span className="ml-1 w-9 flex-none" />
      )}
    </li>
  );
}
