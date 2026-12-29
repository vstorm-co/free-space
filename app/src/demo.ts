import type { Api } from "./core/api";
import type { Item, ScanResult } from "./core/schema";

/** Made-up results for tests and for work on the design in a browser. */

type Row = [
  name: string,
  gb: number,
  certain: number | null,
  kind: Item["kind"],
  topic: Item["topic"],
  verdict: "safe" | "decide" | "keep",
];

const ROWS: Row[] = [
  ["zadanie-130", 6.8, 5.9, "worktree", null, "safe"],
  ["nowe-pokoje", 6.2, 4.2, "worktree", null, "safe"],
  ["wersja-1-134", 4.2, 2.2, "worktree", null, "safe"],
  ["Cache budowania Dockera", 2.6, 2.6, "docker", "containers", "safe"],
  ["Pakiety Bun", 1.2, 0.02, "known", "packages", "safe"],
  ["Pakiety npm", 0.2, 0.2, "known", "packages", "safe"],
  ["panel/node_modules", 0.97, 0.74, "project_dependencies", null, "safe"],
  ["api/.venv", 0.55, 0.55, "project_dependencies", null, "safe"],
  ["film-z-wakacji", 22.3, null, "personal", "videos", "decide"],
  ["nagranie.mp4", 2.2, null, "personal", "videos", "decide"],
  ["Biblioteka Zdjęć", 31, null, "known", "photos", "decide"],
  ["Kopie zapasowe iPhone'a i iPada", 18.4, null, "known", "phone_backups", "decide"],
  ["instalator.dmg", 1.4, null, "personal", "downloads", "decide"],
  ["sklep_postgres", 9.3, null, "docker", "volumes", "decide"],
  ["wolumen 92eab2ff0acc", 4.1, null, "docker", "volumes", "decide"],
  ["postgres:16", 0.4, null, "docker", "images", "decide"],
  ["Modele Hugging Face", 3.9, null, "known", "models", "decide"],
  ["Stary Edytor", 7.2, null, "program", null, "decide"],
  ["Pi", 0.53, null, "orphan", null, "decide"],
  ["Pakiety Pythona (uv)", 11.6, null, "known", "packages", "keep"],
  ["poprawki-wygladu", 6.1, null, "worktree", null, "keep"],
  ["sklep", 14, null, "project", null, "keep"],
  ["Przeglądarka", 9.2, null, "app_data", null, "keep"],
  ["Edytor wideo", 12, null, "program", null, "keep"],
  ["Xcode", 4, null, "program", null, "keep"],
  ["macOS i dane bez dostępu", 48, null, "system", null, "keep"],
  ["Dodatki i narzędzia systemowe", 14.7, null, "system", null, "keep"],
];

function item([name, gb, certain, kind, topic, verdict]: Row, id: number): Item {
  const base = {
    id,
    kind,
    topic,
    name,
    location: kind === "docker" ? { docker: "volumes" } : { path: `/Users/demo/${name}` },
    allocated: gb * 1e9,
    exclusive: certain === null ? null : certain * 1e9,
    modified: null,
  };
  switch (verdict) {
    case "safe":
      return {
        ...base,
        evidence: {
          restore:
            kind === "worktree"
              ? { how: "command", command: "git worktree add" }
              : { how: "automatic" },
        },
        verdict,
        save_first: name === "wersja-1-134" ? ["backend/.env", "backend/media/"] : [],
      };
    case "decide":
      return {
        ...base,
        evidence: { restore: { how: "not_known" } },
        verdict,
        doubts:
          name === "Pi"
            ? [
                { code: "may_belong_to_program", program: "Pi Roam" },
                { code: "cannot_be_restored" },
              ]
            : name === "sklep_postgres"
              ? [
                  { code: "looks_like_database", engine: "PostgreSQL" },
                  { code: "left_by_project", project: "sklep" },
                  { code: "created_ago", days: 140 },
                  { code: "cannot_be_restored" },
                ]
              : [{ code: "cannot_be_restored" }],
      };
    case "keep":
      return {
        ...base,
        evidence: { restore: { how: "not_known" } },
        verdict,
        holds:
          kind === "worktree"
            ? [{ code: "unsaved_changes", files: 43 }]
            : kind === "system"
              ? [{ code: "part_of_system" }]
              : kind === "app_data"
                ? [{ code: "belongs_to_program", program: name }]
                : kind === "project" || kind === "program"
                  ? [{ code: "used_lately", days: 3 }]
                  : [{ code: "in_use", by: ["node", "zsh"] }],
      };
  }
}

const TOTAL = 494.4e9;
const FREE = 93.5e9;

export const demoResult: ScanResult = {
  scan: 1,
  home: "/Users/demo",
  disk: { total: TOTAL, free: FREE },
  files: 2_615_893,
  items: ROWS.map(item),
  dead_worktrees: [{ repository: "/Users/demo/app", missing: ["/tmp/a", "/tmp/b"] }],
  docker: "checked",
  unreadable: 53,
  full_access: false,
  recovered: [],
};

const wait = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

/** `pace` 0 runs without waiting. */
export function demoApi(pace = 1): Api {
  let stopped = false;
  return {
    disk: async () => demoResult.disk,
    scan: async (onEvent) => {
      for (let i = 0; i <= 40; i++) {
        onEvent({ event: "walking", files: i * 65_000, bytes: i * 6.2e9 });
        await wait(80 * pace);
      }
      onEvent({ event: "phase", phase: "checking" });
      await wait(900 * pace);
      onEvent({ event: "phase", phase: "measuring" });
      await wait(1100 * pace);
      return demoResult;
    },
    clean: async (_scan, ids, onEvent) => {
      stopped = false;
      let free = FREE;
      for (const id of ids) {
        if (stopped) break;
        const found = demoResult.items[id];
        if (!found) throw new Error(`no demo item ${id}`);
        onEvent({ event: "started", id });
        await wait(900 * pace);
        if (found.name === "Pakiety Bun") {
          onEvent({ event: "refused", id, reason: { code: "used_meanwhile" } });
          continue;
        }
        free += found.exclusive ?? 0;
        const kept = found.verdict === "safe" && found.save_first.length > 0;
        onEvent({ event: "removed", id, kept, unfinished: false, free });
      }
      return { before: { total: TOTAL, free: FREE }, after: { total: TOTAL, free }, stopped };
    },
    stop: async () => {
      stopped = true;
    },
    reveal: async () => {},
    revealKept: async () => {},
    openAccess: async () => {},
  };
}
