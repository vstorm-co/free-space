import type { Doubt, Failure, Hold, Item, Reason, ScanResult, Verdict } from "./schema";

const number = new Intl.NumberFormat("pl-PL");
const oneDigit = new Intl.NumberFormat("pl-PL", {
  minimumFractionDigits: 1,
  maximumFractionDigits: 1,
});

/** Decimal gigabytes, as in Finder. */
export function gigabytes(bytes: number): string {
  return oneDigit.format(bytes / 1e9);
}

export function size(bytes: number): string {
  if (bytes < 1e6) return `${Math.floor(bytes / 1e3)}\u00a0kB`;
  // 999.6 MB would round to "1000 MB".
  if (bytes < 999.5e6) return `${Math.round(bytes / 1e6)}\u00a0MB`;
  return `${gigabytes(bytes)}\u00a0GB`;
}

export function count(n: number): string {
  return n >= 1e6 ? `${(n / 1e6).toFixed(2).replace(".", ",")} mln` : number.format(n);
}

/** Polish has three plural forms: 1 pozycja, 2 pozycje, 5 pozycji. */
export function plural(n: number, one: string, few: string, many: string): string {
  if (n === 1) return `${n} ${one}`;
  const tens = n % 100;
  const isFew = n % 10 >= 2 && n % 10 <= 4 && (tens < 12 || tens > 14);
  return `${n} ${isFew ? few : many}`;
}

const files = (n: number) => plural(n, "plik", "pliki", "plików");

/** `5 dni temu`, `4 miesiące temu`, `2 lata temu` */
export function ago(days: number): string {
  if (days >= 730) return `${plural(Math.floor(days / 365), "rok", "lata", "lat")} temu`;
  if (days >= 60) return `${plural(Math.floor(days / 30), "miesiąc", "miesiące", "miesięcy")} temu`;
  return `${plural(days, "dzień", "dni", "dni")} temu`;
}

function hold(h: Hold): string {
  switch (h.code) {
    case "in_use":
      return `Używa tego teraz: ${h.by.slice(0, 3).join(", ")}${h.by.length > 3 ? " i inne" : ""}`;
    case "unsaved_changes":
      return `Niezapisane zmiany w git: ${files(h.files)}`;
    case "commits_only_here":
      return "Ma commity, których nie ma nigdzie indziej";
    case "git_operation_in_progress":
      return "Trwa merge, rebase lub podobna operacja";
    case "locked_worktree":
      return "Worktree jest zablokowany w git";
    case "tracked_by_git":
      return "Te pliki są częścią repozytorium";
    case "belongs_to_program":
      return `Należy do programu ${h.program.replace(/^\./, "")}`;
    case "used_lately":
      return h.days === 0 ? "Używane dzisiaj" : `Używane ${ago(h.days)}`;
    case "part_of_system":
      return "Część systemu";
    case "many_small_pieces":
      return "Wiele drobnych plików, z których żaden nie zajmuje dużo";
  }
}

function doubt(d: Doubt): string {
  switch (d.code) {
    case "cannot_be_restored":
      return "Po usunięciu nie wróci";
    case "usage_not_checked":
      return "Nie udało się sprawdzić, czy coś tego używa";
    case "not_fully_read":
      return "Części plików nie dało się odczytać";
    case "changed_recently":
      return d.days === 0 ? "Zmieniane w ciągu ostatniej doby" : `Zmieniane ${ago(d.days)}`;
    case "git_check_failed":
      return "Git nie odpowiedział poprawnie";
    case "git_ignores_changes":
      return `Git ma wyłączone śledzenie zmian: ${files(d.files)}`;
    case "commits_only_in_local_branch":
      return "Commity są tylko na tym komputerze";
    case "has_submodules":
      return "Ma submoduły, których nie sprawdzam";
    case "owner_not_found":
      return "Nie widzę programu, który to założył";
    case "may_belong_to_program":
      return `Może należeć do ${d.program}`;
    case "may_belong_to_project":
      return `Może to dane Twojego projektu ${d.path.split("/").at(-1) ?? d.path}`;
    case "holds_repository":
      return "W środku są inne repozytoria";
    case "may_hold_secrets":
      return `Może zawierać klucze lub loginy: ${files(d.files)}`;
    case "not_used_for":
      return `Ostatnio używane ${ago(d.days)}`;
    case "no_sign_of_use":
      return "Nie widzę śladów używania";
    case "created_ago":
      return d.days === 0 ? "Utworzone dzisiaj" : `Utworzone ${ago(d.days)}`;
    case "used_by_stopped":
      return `Potrzebuje go zatrzymany kontener ${d.containers.join(", ")}`;
    case "looks_like_database":
      return `Wygląda na bazę danych ${d.engine}`;
    case "left_by_project":
      return `Z projektu ${d.project}`;
    case "unnamed":
      return "Docker nazwał go sam, zwykle dla usuniętego już kontenera";
    case "costly":
      return d.reason.charAt(0).toUpperCase() + d.reason.slice(1);
  }
}

function reasons(verdict: Verdict): string[] {
  switch (verdict.verdict) {
    case "safe":
      return [];
    case "decide":
      return verdict.doubts.map(doubt);
    case "keep":
      return verdict.holds.map(hold);
  }
}

/** `now` in milliseconds. */
export function explain(item: Item, now = Date.now()): string {
  if (item.kind === "personal" && item.verdict === "decide" && item.modified !== null) {
    const days = Math.max(0, Math.floor((now / 1000 - item.modified) / 86_400));
    const changed = days === 0 ? "Zmieniane dzisiaj" : `Ostatnia zmiana ${ago(days)}`;
    return [changed, ...reasons(item)].join(". ");
  }
  if (item.verdict !== "safe") return reasons(item).join(". ");
  const { restore } = item.evidence;
  const parts = [
    restore.how === "command"
      ? `Wróci przez ${restore.command}`
      : "Odtworzy się samo, gdy będzie potrzebne",
  ];
  if (item.save_first.length > 0) {
    const more = item.save_first.length - 2;
    parts.push(
      `Zachowam ${item.save_first.slice(0, 2).join(", ")}${more > 0 ? ` i ${more} inne` : ""}`,
    );
  }
  if (item.exclusive !== null && item.exclusive < item.allocated * 0.9) {
    parts.push(`Na pewno zwolni ${size(item.exclusive)}`);
  }
  return parts.join(". ");
}

export function refused(reason: Reason): string {
  switch (reason.code) {
    case "gone":
      return "Już tego nie ma albo zmieniło się od skanu";
    case "no_longer_safe":
      return reasons(reason).join(". ");
    case "used_meanwhile":
      return "Coś zaczęło tego używać, więc wróciło na miejsce";
    case "unexpected_place":
      return "To nie jest zwykły folder w katalogu domowym";
    case "failed":
      return `Błąd: ${reason.message}`;
  }
}

export function failed(failure: Failure): string {
  switch (failure.code) {
    case "busy":
      return "Inny skan albo usuwanie jeszcze trwa.";
    case "outdated":
      return "Lista jest już nieaktualna. Przeskanuj dysk jeszcze raz.";
    case "other":
      return failure.message;
  }
}

/** What the scan did not cover or settled on its own. */
export function notes(result: ScanResult): string[] {
  const all = result.recovered.map(({ name, stage }) => {
    if (stage === "put_back") return `Przerwane usuwanie: ${name} jest z powrotem na miejscu.`;
    if (stage === "done") return `Przerwane usuwanie: ${name} usunięte do końca.`;
    return `Przerwane usuwanie: ${name} wymaga jeszcze jednej próby.`;
  });
  if (result.docker === "not_running") all.push("Docker nie odpowiada, więc go nie policzyłem.");
  if (result.docker === "remote") all.push("Docker działa na innym komputerze, więc go pomijam.");
  const dead = result.dead_worktrees.reduce((sum, d) => sum + d.missing.length, 0);
  if (dead > 0) {
    all.push(
      `Git pamięta ${plural(dead, "usunięty worktree", "usunięte worktrees", "usuniętych worktrees")}. Porządkuje je git worktree prune.`,
    );
  }
  return all;
}
