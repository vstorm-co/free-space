import {
  type CSSProperties,
  type PointerEvent,
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import { total } from "../core/groups";
import { useText } from "../core/i18n";
import type { Item } from "../core/schema";
import { type Choice, chosen, forTrash, type Results, whole } from "../core/state";
import { Icon, ItemIcon } from "../icons";
import { Button, Panel, Tick, Title } from "../ui";
import type { Handlers } from "./Side";
import { useIcons } from "./useIcons";

/** How far a card has to travel, in pixels, to count as an answer. */
const FAR = 110;
/** A quick flick counts after a shorter way. */
const FLICK = { pixels: 45, ms: 220 };
/** The same as `duration-250` below. */
const FLIGHT_MS = 250;
/** Cards seen at once. One more waits behind them, invisible, so that none pops up. */
const STACK = 3;

type Props = { results: Results; home: string; on: Handlers };

/** One question at a time: left goes to the Trash, right stays. Nothing moves until the end. */
export function DeckView({ results, home, on }: Props) {
  const { deck } = results;
  const { items } = results.data;
  const { words, size } = useText();
  const say = words.deck;
  const cards = useMemo(() => {
    const byId = new Map(items.map((item) => [item.id, item]));
    return deck.queue.flatMap((id) => byId.get(id) ?? []);
  }, [items, deck.queue]);
  const icons = useIcons(cards, true, on.icons);
  const at = deck.choices.length;
  const [flight, setFlight] = useState<Choice | null>(null);
  const [drag, setDrag] = useState(0);
  /** The card that undo brought back, and the side it comes from. */
  const [returned, setReturned] = useState<{ at: number; from: Choice } | null>(null);
  const { swipe, undo } = on;

  // The answer counts when the card has left, so a second key press during the flight is ignored.
  const answer = useCallback(
    (choice: Choice) => {
      if (at < cards.length) setFlight((now) => now ?? choice);
    },
    [at, cards.length],
  );
  useEffect(() => {
    if (!flight) return;
    const timer = setTimeout(() => {
      setFlight(null);
      setDrag(0);
      setReturned(null);
      swipe(flight);
    }, FLIGHT_MS);
    return () => clearTimeout(timer);
  }, [flight, swipe]);

  const last = deck.choices[at - 1];
  const takeBack = useCallback(() => {
    if (flight || !last) return;
    setDrag(0);
    setReturned({ at: at - 1, from: last });
    undo();
  }, [flight, last, at, undo]);

  useEffect(() => {
    const press = (event: KeyboardEvent) => {
      if (event.repeat || event.target instanceof HTMLSelectElement) return;
      if (event.key === "ArrowLeft") answer("trash");
      else if (event.key === "ArrowRight") answer("keep");
      else if (event.key === "Backspace" || event.key === "ArrowUp") takeBack();
      else return;
      event.preventDefault();
    };
    window.addEventListener("keydown", press);
    return () => window.removeEventListener("keydown", press);
  }, [answer, takeBack]);

  const picked = forTrash(deck);
  const weight = total(chosen(results));
  const over = at >= cards.length;
  /** -1 is an answer to the left, 1 to the right. */
  const lean = flight ? (flight === "trash" ? -1 : 1) : Math.max(-1, Math.min(1, drag / FAR));

  return (
    <Panel>
      <div>
        <Title>{say.title}</Title>
        <p className="text-grey mt-2 text-base tabular-nums" aria-live="polite">
          {!over && `${say.progress(at + 1, cards.length)}. `}
          {picked.size > 0 ? say.picked(picked.size, size(weight)) : say.none}
        </p>
        <div className="bg-soft mt-3.5 h-1.5 overflow-hidden rounded-full" aria-hidden="true">
          <div
            className="bg-accent ease-spring h-full origin-left rounded-full transition-transform duration-500"
            style={{ transform: `scaleX(${at / cards.length})` }}
          />
        </div>
      </div>
      <ul className="relative h-[clamp(14rem,40vh,21rem)]">
        {over && (
          <li className="border-line animate-enter absolute inset-0 bottom-5 flex flex-col items-center justify-center gap-3 rounded-3xl border border-dashed">
            <Tick />
            <span className="text-lg font-medium">{say.over}</span>
          </li>
        )}
        {cards
          .slice(at, at + STACK + 1)
          .map((item, depth) => (
            <Card
              key={item.id}
              item={item}
              bytes={whole(results, item)}
              icon={icons[item.id]}
              home={home}
              // The cards behind come closer while the top one leaves.
              depth={depth === 0 ? 0 : depth - Math.abs(lean)}
              drag={depth === 0 ? drag : 0}
              lean={depth === 0 ? lean : 0}
              flight={depth === 0 ? flight : null}
              from={depth === 0 && returned?.at === at ? returned.from : null}
              onDrag={setDrag}
              onAnswer={depth === 0 ? answer : null}
              onReveal={on.reveal}
            />
          ))
          .reverse()}
      </ul>
      <div className="grid grid-cols-[1fr_auto_1fr] gap-2.5">
        <Answer to="trash" lit={lean === -1} disabled={over} onAnswer={answer} />
        <Button
          variant="secondary"
          className="grid w-14 place-items-center px-0!"
          aria-label={say.undo}
          title={say.undo}
          disabled={at === 0}
          onClick={takeBack}
        >
          <Icon shape="undo" className="stroke-current" />
        </Button>
        <Answer to="keep" lit={lean === 1} disabled={over} onAnswer={answer} />
      </div>
      <div className="flex gap-2.5">
        <Button variant="quiet" className="-ml-3.5 whitespace-nowrap" onClick={on.back}>
          {say.list}
        </Button>
        <Button
          variant="primary"
          className="flex-1 px-4 whitespace-nowrap"
          disabled={picked.size === 0}
          onClick={on.ask}
        >
          {picked.size > 0 ? say.finish(size(weight)) : say.finishNone}
        </Button>
      </div>
    </Panel>
  );
}

type AnswerProps = {
  to: Choice;
  /** Letting the card go now would give this answer. */
  lit: boolean;
  disabled: boolean;
  onAnswer: (choice: Choice) => void;
};

const LIT = { trash: "bg-accent! text-on-accent", keep: "bg-ink! text-sheet" } as const;

function Answer({ to, lit, disabled, onAnswer }: AnswerProps) {
  const say = useText().words.deck;
  return (
    <Button
      variant="secondary"
      className={`flex items-center justify-center gap-2 px-2 whitespace-nowrap ${lit ? LIT[to] : ""}`}
      disabled={disabled}
      onClick={() => onAnswer(to)}
    >
      {to === "trash" && <Icon shape="left" className="stroke-current" />}
      {say[to]}
      {to === "keep" && <Icon shape="right" className="stroke-current" />}
    </Button>
  );
}

type CardProps = {
  item: Item;
  bytes: number;
  icon: string | undefined;
  home: string;
  /** 0 is on top. */
  depth: number;
  drag: number;
  lean: number;
  flight: Choice | null;
  from: Choice | null;
  onDrag: (x: number) => void;
  onAnswer: ((choice: Choice) => void) | null;
  onReveal: (id: number) => void;
};

function Card(props: CardProps) {
  const { item, bytes, icon, home, depth, drag, lean, flight, from, onDrag, onAnswer, onReveal } =
    props;
  const { words, name, explain, size } = useText();
  const start = useRef<{ x: number; time: number } | null>(null);
  const x = flight ? (flight === "trash" ? -620 : 620) : drag;
  const held = drag !== 0 && !flight;

  const move = (event: PointerEvent) => {
    if (start.current) onDrag(event.clientX - start.current.x);
  };
  const release = (event: PointerEvent) => {
    if (!start.current) return;
    const way = event.clientX - start.current.x;
    const quick = event.timeStamp - start.current.time < FLICK.ms;
    start.current = null;
    if (Math.abs(way) >= (quick ? FLICK.pixels : FAR)) onAnswer?.(way < 0 ? "trash" : "keep");
    else onDrag(0);
  };
  const cancel = () => {
    start.current = null;
    onDrag(0);
  };
  const style: CSSProperties & { "--from"?: number } = {
    transform: `translate(${x}px, ${depth * 10}px) rotate(${x / 28}deg) scale(${1 - depth * 0.05})`,
    opacity: flight ? 0 : Math.max(0, Math.min(1, STACK - depth)),
    ...(from && { "--from": from === "trash" ? -1 : 1 }),
  };

  return (
    <li
      aria-hidden={onAnswer === null}
      inert={onAnswer === null}
      className={`bg-card border-line absolute inset-0 bottom-5 flex origin-bottom touch-none flex-col items-center justify-center rounded-3xl border px-6 py-4 text-center ${depth < 1 ? "shadow-[0_12px_32px_rgb(20_30_60/0.10)] dark:shadow-[0_12px_32px_rgb(0_0_0/0.35)]" : ""} ${held ? "cursor-grabbing" : "ease-spring transition-[transform,opacity] duration-250"} ${onAnswer && !held ? "cursor-grab" : ""} ${from ? "animate-return" : ""}`}
      style={style}
      onPointerDown={(event) => {
        if (!onAnswer || flight || event.button !== 0) return;
        if ((event.target as Element).closest("button")) return;
        start.current = { x: event.clientX, time: event.timeStamp };
        event.currentTarget.setPointerCapture?.(event.pointerId);
      }}
      onPointerMove={move}
      onPointerUp={release}
      onPointerCancel={cancel}
    >
      <Stamp shown={-lean} className="bg-accent text-on-accent right-5 rotate-6">
        {words.deck.trash}
      </Stamp>
      <Stamp shown={lean} className="bg-ink text-sheet left-5 -rotate-6">
        {words.deck.keep}
      </Stamp>
      <ItemIcon item={item} src={icon} className="size-12 tall:size-18" />
      <h2 className="tall:mt-4 tall:line-clamp-2 mt-2 line-clamp-1 text-lg leading-tight font-medium tracking-[-0.02em] break-words">
        {name(item)}
      </h2>
      <p className="tall:text-[32px] tall:mt-1 text-2xl leading-tight font-medium tracking-[-0.035em]">
        {size(bytes)}
      </p>
      <p className="text-grey tall:mt-1.5 tall:line-clamp-2 mt-0.5 line-clamp-1 text-sm">
        {explain(forTheTrash(item))}
      </p>
      {"path" in item.location && (
        <button
          type="button"
          title={words.deck.look}
          aria-label={words.list.reveal(name(item))}
          className="bg-soft dark:bg-line/60 hover:bg-line text-grey tall:mt-4 mt-2 flex min-h-9 max-w-full flex-none items-center gap-2 rounded-xl px-3 text-sm"
          onClick={() => onReveal(item.id)}
        >
          <span className="min-w-0 truncate">{short(item.location.path, home)}</span>
          <Icon shape="reveal" className="size-4 stroke-current" />
        </button>
      )}
    </li>
  );
}

/** The Trash gives things back, so this warning would be untrue here. */
function forTheTrash(item: Item): Item {
  if (item.verdict !== "decide") return item;
  return { ...item, doubts: item.doubts.filter((d) => d.code !== "cannot_be_restored") };
}

const short = (path: string, home: string) =>
  path.startsWith(`${home}/`) ? `~${path.slice(home.length)}` : path;

type StampProps = { shown: number; className: string; children: string };

/** Tells what letting go would mean. */
function Stamp({ shown, className, children }: StampProps) {
  return (
    <span
      aria-hidden="true"
      className={`absolute top-5 rounded-xl px-3.5 py-1.5 text-base font-semibold ${className}`}
      style={{ opacity: Math.max(0, shown) }}
    >
      {children}
    </span>
  );
}
