import { useEffect, useState } from "react";
import type { Item } from "../core/schema";

const HAS_APP: Item["kind"][] = ["program", "app_data"];
const NO_ICONS: Record<string, string> = {};

/** Icons of the programs behind these items, asked for once they are wanted. */
export function useIcons(
  items: Item[],
  wanted: boolean,
  load: (ids: number[]) => Promise<Record<string, string>>,
) {
  const [found, setFound] = useState<{ items: Item[]; icons: Record<string, string> }>();
  const icons = found?.items === items ? found.icons : undefined;
  useEffect(() => {
    if (!wanted || icons) return;
    const ids = items.filter((i) => HAS_APP.includes(i.kind)).map((i) => i.id);
    if (ids.length === 0) return;
    let current = true;
    const show = (icons: Record<string, string>) => {
      if (current) setFound({ items, icons });
    };
    // Drawn icons stay in place, so a failure needs no message.
    load(ids).then(show, () => show(NO_ICONS));
    return () => {
      current = false;
    };
  }, [items, wanted, icons, load]);
  return icons ?? NO_ICONS;
}
