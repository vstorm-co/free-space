import type { Item } from "./schema";

export type Group = {
  key: string;
  label: LabelId;
  verdict: Item["verdict"];
  items: Item[];
  allocated: number;
};

type Kind = Item["kind"];
type Topic = NonNullable<Item["topic"]>;

/** Which of the texts in `i18n` names a group. */
export type LabelId =
  | Topic
  | Exclude<Kind, "known" | "docker">
  | "safe_worktree"
  | "safe_known"
  | "safe_project_dependencies"
  | "safe_docker"
  | "keep_docker"
  | "keep_project"
  | "keep_program"
  | "keep_app_data"
  | "keep_system"
  | "busy";

const SAFE: Partial<Record<Kind, LabelId>> = {
  worktree: "safe_worktree",
  known: "safe_known",
  project_dependencies: "safe_project_dependencies",
  docker: "safe_docker",
};

const KEEP: Partial<Record<Kind, LabelId>> = {
  docker: "keep_docker",
  project: "keep_project",
  program: "keep_program",
  app_data: "keep_app_data",
  system: "keep_system",
};

function question({ kind, topic }: Item): LabelId {
  if (topic) return topic;
  if (kind === "known") return "packages";
  if (kind === "docker") return "containers";
  return kind;
}

function label(item: Item): LabelId {
  switch (item.verdict) {
    case "safe":
      return SAFE[item.kind] ?? question(item);
    case "decide":
      return question(item);
    case "keep":
      // The one part of the system that the user can do something about.
      if (item.topic === "memory") return "memory";
      return KEEP[item.kind] ?? "busy";
  }
}

const ORDER = ["safe", "decide", "keep"] as const satisfies Item["verdict"][];

/** Groups in the order they appear on screen and around the ring. */
export function group(items: Item[]): Group[] {
  const groups = new Map<string, Group>();
  for (const item of items) {
    const id = label(item);
    const key = `${item.verdict}/${id}`;
    const found = groups.get(key) ?? {
      key,
      label: id,
      verdict: item.verdict,
      items: [],
      allocated: 0,
    };
    found.items.push(item);
    found.allocated += item.allocated;
    groups.set(key, found);
  }
  for (const { items } of groups.values()) items.sort((a, b) => b.allocated - a.allocated);
  return [...groups.values()].sort(
    (a, b) => ORDER.indexOf(a.verdict) - ORDER.indexOf(b.verdict) || b.allocated - a.allocated,
  );
}

/** Whether the user may choose it at all. */
export const canGo = (item: Item) => item.verdict === "safe" || item.trash || item.erase;

const pathOf = (item: Item) => ("path" in item.location ? item.location.path : null);

function isInside(inner: Item, outer: Item): boolean {
  const [a, b] = [pathOf(inner), pathOf(outer)];
  return a !== null && b !== null && (a.startsWith(`${b}/`) || a.startsWith(`${b}\\`));
}

/** What goes to the Trash together with each folder, because it is inside. */
export function contents(items: Item[]): ReadonlyMap<number, Item[]> {
  return new Map(
    items
      .filter((item) => item.trash && !item.file)
      .map((outer) => [outer.id, items.filter((inner) => isInside(inner, outer))] as const)
      .filter(([, inside]) => inside.length > 0),
  );
}

export function total(items: Item[]): number {
  return items.reduce((sum, item) => sum + item.allocated, 0);
}

/** Space sure to come back. Files shared with other folders are left out. */
export function certain(items: Item[]): number {
  return items.reduce((sum, item) => sum + (item.exclusive ?? 0), 0);
}
