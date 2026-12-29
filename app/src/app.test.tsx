import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { App } from "./App";
import { type Api, CoreError } from "./core/api";
import { group } from "./core/groups";
import { scanResultSchema } from "./core/schema";
import { ago, explain, plural, size } from "./core/text";
import { demoApi, demoResult } from "./demo";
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
  localStorage.clear();
});

async function scanned(api: Api) {
  const user = userEvent.setup();
  render(<App api={api} />);
  await user.click(await screen.findByRole("button", { name: "Skanuj dysk" }));
  await screen.findByText("Niebieskie możesz usunąć");
  return user;
}

test("only the chosen items are sent to the core, after a confirmation", async () => {
  const api = demoApi(0);
  const clean = vi.spyOn(api, "clean");
  const user = await scanned(api);
  await user.click(screen.getByRole("checkbox", { name: "Zaznacz: Worktrees po agentach" }));
  await user.click(screen.getByRole("checkbox", { name: "Zaznacz: Pakiety i cache" }));
  await user.click(screen.getByRole("button", { name: /^Zwolnij/ }));
  expect(clean).not.toHaveBeenCalled();
  await user.click(screen.getByRole("button", { name: "Usuń teraz" }));
  await screen.findByText(/Gotowe/);
  const names = clean.mock.calls[0]?.[1].map((id) => demoResult.items[id]?.name);
  expect(names).toEqual(["Cache budowania Dockera", "panel/node_modules", "api/.venv"]);
});

test("the way back from the confirmation keeps the choice and removes nothing", async () => {
  const api = demoApi(0);
  const clean = vi.spyOn(api, "clean");
  const user = await scanned(api);
  await user.click(screen.getByRole("checkbox", { name: "Zaznacz: Worktrees po agentach" }));
  await user.click(screen.getByRole("button", { name: /^Zwolnij/ }));
  await user.click(screen.getByRole("button", { name: "Wróć" }));
  const box = await screen.findByRole("checkbox", { name: "Zaznacz: Worktrees po agentach" });
  expect(box.getAttribute("aria-checked")).toBe("false");
  expect(clean).not.toHaveBeenCalled();
});

test("items that need a decision cannot be ticked and say why", async () => {
  const user = await scanned(demoApi(0));
  const section = screen.getByRole("region", { name: "Zdecyduj" });
  expect(within(section).queryByRole("checkbox")).toBeNull();
  await user.click(within(section).getByRole("button", { name: /Resztki po programach/ }));
  expect(within(section).getByText(/Może należeć do Pi Roam/)).toBeDefined();
});

test("a refused item is shown with its reason and saved files can be opened", async () => {
  const api = demoApi(0);
  const revealKept = vi.spyOn(api, "revealKept");
  const user = await scanned(api);
  await user.click(screen.getByRole("button", { name: /^Zwolnij/ }));
  expect(screen.getByText(/wersja-1-134/)).toBeDefined();
  await user.click(screen.getByRole("button", { name: "Usuń teraz" }));
  await screen.findByText(/Zostało na swoim miejscu/);
  expect(screen.getByText(/Pakiety Bun: Coś zaczęło tego używać/)).toBeDefined();
  await user.click(screen.getByRole("button", { name: "Pokaż zachowane pliki" }));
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
  await user.click(screen.getByRole("button", { name: /^Zwolnij/ }));
  await user.click(screen.getByRole("button", { name: "Usuń teraz" }));
  await user.click(await screen.findByRole("button", { name: "Zatrzymaj" }));
  await screen.findByText(/Zatrzymane/);
  expect(stop).toHaveBeenCalledOnce();
  expect(screen.getByText(/Usunięte: 1 pozycja/)).toBeDefined();
});

test("a failure is shown and the scan can be repeated", async () => {
  const api = demoApi(0);
  const user = userEvent.setup();
  const scan = vi.spyOn(api, "scan").mockRejectedValueOnce(new CoreError({ code: "busy" }));
  render(<App api={api} />);
  await user.click(await screen.findByRole("button", { name: "Skanuj dysk" }));
  expect((await screen.findByRole("alert")).textContent).toContain("jeszcze trwa");
  await user.click(screen.getByRole("button", { name: "Skanuj ponownie" }));
  await waitFor(() => expect(scan).toHaveBeenCalledTimes(2));
  await screen.findByText("Niebieskie możesz usunąć");
  await act(async () => {});
});

test("the number in the ring uses the same unit as the list", async () => {
  const items = demoResult.items.filter((i) => i.name === "Pakiety npm");
  await scanned({ ...demoApi(0), scan: async () => ({ ...demoResult, items }) });
  expect(screen.getByText("MB na pewno wróci")).toBeDefined();
  expect(screen.getByText("200")).toBeDefined();
});

test("groups keep every item once and put safe ones first", () => {
  const groups = group(demoResult.items);
  expect(groups.flatMap((g) => g.items)).toHaveLength(demoResult.items.length);
  expect(new Set(groups.map((g) => g.key)).size).toBe(groups.length);
  expect(groups[0]?.verdict).toBe("safe");
  expect(groups.at(-1)?.verdict).toBe("keep");
  const names = (kind: string) => groups.filter((g) => g.verdict === kind).map((g) => g.name);
  expect(names("decide")).toContain("Wolumeny Dockera");
  expect(names("keep")).toContain("macOS i reszta");
});

test("texts use Polish forms and never round up to a wrong unit", () => {
  const forms = [1, 2, 5, 12, 22, 112].map((n) => plural(n, "plik", "pliki", "plików"));
  expect(forms).toEqual(["1 plik", "2 pliki", "5 plików", "12 plików", "22 pliki", "112 plików"]);
  expect([999_000, 12e6, 999.6e6, 21.54e9].map((n) => size(n).replace("\u00a0", " "))).toEqual([
    "999 kB",
    "12 MB",
    "1,0 GB",
    "21,5 GB",
  ]);
  const shared = demoResult.items.find((i) => i.name === "Pakiety Bun");
  expect(shared && explain(shared)).toContain("Na pewno zwolni 20\u00a0MB");
});

test("explanations say how old things are and what a volume holds", () => {
  expect([0, 1, 45, 140, 800].map(ago)).toEqual([
    "0 dni temu",
    "1 dzień temu",
    "45 dni temu",
    "4 miesiące temu",
    "2 lata temu",
  ]);
  const volume = demoResult.items.find((i) => i.name === "sklep_postgres");
  expect(volume && explain(volume)).toBe(
    "Wygląda na bazę danych PostgreSQL. Z projektu sklep. Utworzone 4 miesiące temu. Po usunięciu nie wróci",
  );
});

test("full access is asked for only when it is missing", async () => {
  const api = demoApi(0);
  const openAccess = vi.spyOn(api, "openAccess");
  const user = await scanned(api);
  await user.click(screen.getByRole("button", { name: "Daj dostęp" }));
  expect(openAccess).toHaveBeenCalledOnce();
  cleanup();
  await scanned({ ...api, scan: async () => ({ ...demoResult, full_access: true }) });
  expect(screen.queryByRole("button", { name: "Daj dostęp" })).toBeNull();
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
