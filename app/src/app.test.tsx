import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { App } from "./App";
import { type Api, CoreError } from "./core/api";
import { group } from "./core/groups";
import { LANGUAGES } from "./core/i18n";
import { plural } from "./core/i18n/pl";
import { scanResultSchema } from "./core/schema";
import { demoApi, demoResult } from "./demo";
import { shapeOf } from "./icons";
import { approach, slice, TAU } from "./ring/geometry";

beforeEach(() => {
  vi.stubGlobal("matchMedia", () => ({
    matches: false,
    addEventListener: () => {},
    removeEventListener: () => {},
  }));
});
afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
  localStorage.clear();
});

async function scanned(api: Api) {
  const user = userEvent.setup();
  render(<App api={api} />);
  await user.click(await screen.findByRole("button", { name: "Scan the disk" }));
  await screen.findByText("The blue part can go");
  return user;
}

test("only the chosen items are sent to the core, after a confirmation", async () => {
  const api = demoApi(0);
  const clean = vi.spyOn(api, "clean");
  const user = await scanned(api);
  await user.click(screen.getByRole("checkbox", { name: "Select: Agent worktrees" }));
  await user.click(screen.getByRole("checkbox", { name: "Select: Packages and caches" }));
  await user.click(screen.getByRole("button", { name: /^Free up/ }));
  expect(clean).not.toHaveBeenCalled();
  await user.click(screen.getByRole("button", { name: "Remove now" }));
  await screen.findByText(/Done/);
  const names = clean.mock.calls[0]?.[1].map((id) => demoResult.items[id]?.name);
  expect(names).toEqual(["Docker build cache", "dashboard/node_modules", "api/.venv"]);
});

test("the way back from the confirmation keeps the choice and removes nothing", async () => {
  const api = demoApi(0);
  const clean = vi.spyOn(api, "clean");
  const user = await scanned(api);
  await user.click(screen.getByRole("checkbox", { name: "Select: Agent worktrees" }));
  await user.click(screen.getByRole("button", { name: /^Free up/ }));
  await user.click(screen.getByRole("button", { name: "Back" }));
  const box = await screen.findByRole("checkbox", { name: "Select: Agent worktrees" });
  expect(box.getAttribute("aria-checked")).toBe("false");
  expect(clean).not.toHaveBeenCalled();
});

test("items that need a decision cannot be ticked and say why", async () => {
  const user = await scanned(demoApi(0));
  const section = screen.getByRole("region", { name: "You decide" });
  expect(within(section).queryByRole("checkbox")).toBeNull();
  await user.click(within(section).getByRole("button", { name: /Leftovers of programs/ }));
  expect(within(section).getByText(/May belong to Pi Roam/)).toBeDefined();
});

test("a refused item is shown with its reason and saved files can be opened", async () => {
  const api = demoApi(0);
  const revealKept = vi.spyOn(api, "revealKept");
  const user = await scanned(api);
  await user.click(screen.getByRole("button", { name: /^Free up/ }));
  expect(screen.getByText(/release-1-134/)).toBeDefined();
  await user.click(screen.getByRole("button", { name: "Remove now" }));
  await screen.findByText(/Left in place/);
  expect(screen.getByText(/Bun packages: Something started using it/)).toBeDefined();
  await user.click(screen.getByRole("button", { name: "Show saved files" }));
  expect(revealKept).toHaveBeenCalledOnce();
});

test("stopping is passed to the core and reported", async () => {
  const api = demoApi(0);
  let release = () => {};
  const stop = vi.fn(async () => release());
  const user = await scanned({
    ...api,
    stop,
    clean: async (_scan, ids, onEvent) => {
      onEvent({ event: "started", id: ids[0] ?? 0 });
      await new Promise<void>((resolve) => {
        release = resolve;
      });
      onEvent({ event: "removed", id: ids[0] ?? 0, kept: false, unfinished: false, free: null });
      return { before: demoResult.disk, after: demoResult.disk, stopped: true };
    },
  });
  await user.click(screen.getByRole("button", { name: /^Free up/ }));
  await user.click(screen.getByRole("button", { name: "Remove now" }));
  await user.click(await screen.findByRole("button", { name: "Stop" }));
  await screen.findByText(/Stopped/);
  expect(stop).toHaveBeenCalledOnce();
  expect(screen.getByText(/Removed: 1 item/)).toBeDefined();
});

test("a failure is shown and the scan can be repeated", async () => {
  const api = demoApi(0);
  const user = userEvent.setup();
  const scan = vi.spyOn(api, "scan").mockRejectedValueOnce(new CoreError({ code: "busy" }));
  render(<App api={api} />);
  await user.click(await screen.findByRole("button", { name: "Scan the disk" }));
  expect((await screen.findByRole("alert")).textContent).toContain("still running");
  await user.click(screen.getByRole("button", { name: "Scan again" }));
  await waitFor(() => expect(scan).toHaveBeenCalledTimes(2));
  await screen.findByText("The blue part can go");
  await act(async () => {});
});

test("the number in the ring uses the same unit as the list", async () => {
  const items = demoResult.items.filter((i) => i.name === "npm packages");
  await scanned({ ...demoApi(0), scan: async () => ({ ...demoResult, items }) });
  expect(screen.getByText("MB sure to come back")).toBeDefined();
  expect(screen.getByText("200")).toBeDefined();
});

test("groups keep every item once and put safe ones first", () => {
  const groups = group(demoResult.items);
  expect(groups.flatMap((g) => g.items)).toHaveLength(demoResult.items.length);
  expect(new Set(groups.map((g) => g.key)).size).toBe(groups.length);
  expect(groups[0]?.verdict).toBe("safe");
  expect(groups.at(-1)?.verdict).toBe("keep");
  const labels = (kind: string) => groups.filter((g) => g.verdict === kind).map((g) => g.label);
  expect(labels("decide")).toContain("volumes");
  expect(labels("keep")).toContain("keep_system");
});

const english = LANGUAGES.en.texts;
const polish = LANGUAGES.pl.texts;
const plain = (text: string) => text.replaceAll("\u00a0", " ");
const demoItem = (name: string) => {
  const found = demoResult.items.find((i) => i.name === name);
  if (!found) throw new Error(`no demo item ${name}`);
  return found;
};

test("numbers follow the language and never round up to a wrong unit", () => {
  const sizes = [999_000, 12e6, 999.6e6, 21.54e9];
  expect(sizes.map((n) => plain(english.size(n)))).toEqual([
    "999 kB",
    "12 MB",
    "1.0 GB",
    "21.5 GB",
  ]);
  expect(sizes.map((n) => plain(polish.size(n)))).toEqual(["999 kB", "12 MB", "1,0 GB", "21,5 GB"]);
  expect(plain(polish.count(2_612_000))).toBe("2,61 mln");
});

test("both languages get plurals right", () => {
  const forms = [1, 2, 5, 12, 22, 112].map((n) => plural(n, "plik", "pliki", "plików"));
  expect(forms).toEqual(["1 plik", "2 pliki", "5 plików", "12 plików", "22 pliki", "112 plików"]);
  expect([1, 45, 140, 800].map(english.words.ago)).toEqual([
    "1 day ago",
    "45 days ago",
    "4 months ago",
    "2 years ago",
  ]);
  expect([1, 45, 140, 800].map(polish.words.ago)).toEqual([
    "1 dzień temu",
    "45 dni temu",
    "4 miesiące temu",
    "2 lata temu",
  ]);
});

test("explanations say what a volume holds and what will come back", () => {
  const volume = demoItem("shop_postgres");
  expect(english.explain(volume)).toBe(
    "Looks like a PostgreSQL database. From the project shop. Created 4 months ago. Cannot be brought back once removed",
  );
  expect(polish.explain(volume)).toBe(
    "Wygląda na bazę danych PostgreSQL. Z projektu shop. Utworzone 4 miesiące temu. Po usunięciu nie wróci",
  );
  expect(plain(english.explain(demoItem("Bun packages")))).toContain("Frees at least 20 MB");
});

test("names from the rules are translated and the user's own are not", () => {
  const packages = demoItem("Bun packages");
  expect(english.name(packages)).toBe("Bun packages");
  expect(polish.name(packages)).toBe("Pakiety Bun");
  expect(polish.name(demoItem("volume 92eab2ff0acc"))).toBe("wolumen 92eab2ff0acc");
  expect(polish.name({ ...demoItem("holiday-film"), name: "Mail" })).toBe("Mail");
});

test("the language can be changed at any time and is remembered", async () => {
  const api = demoApi(0);
  const user = await scanned(api);
  await user.selectOptions(screen.getByRole("combobox", { name: "Language" }), "Polski");
  expect(screen.getByText("Niebieskie możesz usunąć")).toBeDefined();
  expect(document.documentElement.lang).toBe("pl");
  cleanup();
  render(<App api={api} />);
  expect(await screen.findByRole("button", { name: "Skanuj dysk" })).toBeDefined();
});

test("programs show their own icon and other items a drawn one", async () => {
  const user = await scanned(demoApi(0));
  const pictures = () => document.querySelectorAll("li img").length;
  expect(pictures()).toBe(0);
  await user.click(screen.getByRole("button", { name: /^Unused programs/ }));
  await waitFor(() => expect(pictures()).toBe(1));
  expect(shapeOf(demoItem("recording.mp4"))).toBe("video");
  expect(shapeOf(demoItem("installer.dmg"))).toBe("file");
  expect(shapeOf(demoItem("holiday-film"))).toBe("folder");
  expect(shapeOf(demoItem("shop_postgres"))).toBe("volume");
});

test("a list without program icons still works", async () => {
  const api = demoApi(0);
  api.icons = () => Promise.reject(new Error("no icons"));
  const user = await scanned(api);
  await user.click(screen.getByRole("button", { name: /^Unused programs/ }));
  expect(screen.getByText("Old Editor")).toBeDefined();
  expect(document.querySelector("li img")).toBeNull();
});

test("full access is asked for only when it is missing", async () => {
  const api = demoApi(0);
  const openAccess = vi.spyOn(api, "openAccess");
  const user = await scanned(api);
  await user.click(screen.getByRole("button", { name: "Give access" }));
  expect(openAccess).toHaveBeenCalledOnce();
  cleanup();
  await scanned({ ...api, scan: async () => ({ ...demoResult, full_access: true }) });
  expect(screen.queryByRole("button", { name: "Give access" })).toBeNull();
});

test("an unknown answer from the core is rejected", () => {
  expect(scanResultSchema.safeParse(demoResult).success).toBe(true);
  const [first, ...rest] = demoResult.items;
  const odd = { ...demoResult, items: [{ ...first, verdict: "maybe" }, ...rest] };
  expect(scanResultSchema.safeParse(odd).success).toBe(false);
});

test("slices stay finite at the edges and motion comes to rest", () => {
  for (const [from, to] of [
    [0, 0.0015],
    [0, TAU * 0.9999],
    [3, 3.2],
  ] as const) {
    expect(slice(228, 344, from, to)).not.toMatch(/NaN|Infinity/);
  }
  let value = 0;
  for (let i = 0; i < 200; i++) value = approach(value, 1, 0.15);
  expect(value).toBe(1);
});

async function sorting(api: Api) {
  const user = await scanned(api);
  await user.click(screen.getByRole("button", { name: "One by one" }));
  await screen.findByText("Keep it or not?");
  return user;
}
const top = () => screen.getByRole("heading", { level: 2 }).textContent;
const demoName = (id: number) => demoResult.items[id]?.name;

test("cards put things in the Trash only after a confirmation, and never delete", async () => {
  const api = demoApi(0);
  const clean = vi.spyOn(api, "clean");
  const trash = vi.spyOn(api, "trash");
  const user = await sorting(api);
  expect(top()).toBe("holiday-film");
  await user.click(screen.getByRole("button", { name: "Trash" }));
  await waitFor(() => expect(top()).toBe("iPhone and iPad backups"));
  await user.keyboard("{ArrowRight}");
  await waitFor(() => expect(top()).toBe("Old Editor"));
  await user.keyboard("{ArrowLeft}");
  await waitFor(() => expect(top()).toBe("Hugging Face models"));
  expect(trash).not.toHaveBeenCalled();
  await user.click(screen.getByRole("button", { name: /^Finish/ }));
  await screen.findByText("Move 2 items to the Trash?");
  await user.click(screen.getByRole("button", { name: "Move to the Trash" }));
  await screen.findByText(/^2 items in the Trash/);
  // They still take up space, so the ring must not call it free.
  expect(screen.getByText("GB in the Trash")).toBeDefined();
  expect(trash.mock.calls[0]?.[1].map(demoName)).toEqual(["holiday-film", "Old Editor"]);
  expect(clean).not.toHaveBeenCalled();
});

test("a card can be dragged or flicked, and a small move is not an answer", async () => {
  // A made-up pointer cannot be captured.
  vi.spyOn(Element.prototype, "setPointerCapture").mockImplementation(() => {});
  await sorting(demoApi(0));
  const drag = (way: number) => {
    const card = screen.getByRole("heading", { level: 2 }).closest("li");
    if (!card) throw new Error("no card");
    fireEvent.pointerDown(card, { clientX: 300, button: 0 });
    fireEvent.pointerMove(card, { clientX: 300 + way });
    fireEvent.pointerUp(card, { clientX: 300 + way });
  };
  drag(-30);
  await new Promise((resolve) => setTimeout(resolve, 350));
  expect(top()).toBe("holiday-film");
  drag(-200);
  await waitFor(() => expect(top()).toBe("iPhone and iPad backups"));
  expect(screen.getByText(/1 item for the Trash/)).toBeDefined();
  drag(60);
  await waitFor(() => expect(top()).toBe("Old Editor"));
  expect(screen.getByText(/1 item for the Trash/)).toBeDefined();
});

test("answers can be undone and survive a visit to the list, which keeps its own choice", async () => {
  const api = demoApi(0);
  const clean = vi.spyOn(api, "clean");
  const user = await sorting(api);
  await user.keyboard("{ArrowLeft}");
  await waitFor(() => expect(top()).toBe("iPhone and iPad backups"));
  await user.click(screen.getByRole("button", { name: "Undo" }));
  expect(top()).toBe("holiday-film");
  await user.keyboard("{ArrowLeft}");
  await waitFor(() => expect(top()).toBe("iPhone and iPad backups"));
  await user.click(screen.getByRole("button", { name: "Back to the list" }));
  await user.click(screen.getByRole("button", { name: /^Free up/ }));
  await user.click(screen.getByRole("button", { name: "Remove now" }));
  await screen.findByText(/Done/);
  expect(clean.mock.calls[0]?.[1].map(demoName)).not.toContain("holiday-film");
});

test("volumes and the photo library never become cards", () => {
  const cards = demoResult.items.filter((item) => item.trash).map((item) => item.name);
  expect(cards).not.toContain("shop_postgres");
  expect(cards).not.toContain("Photos library");
});
