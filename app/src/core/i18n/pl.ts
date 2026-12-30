import type { Doubt, Hold } from "../schema";
import type { Words } from "./en";

/** Polish has three plural forms: 1 pozycja, 2 pozycje, 5 pozycji. */
export function plural(n: number, one: string, few: string, many: string): string {
  if (n === 1) return `${n} ${one}`;
  const tens = n % 100;
  const isFew = n % 10 >= 2 && n % 10 <= 4 && (tens < 12 || tens > 14);
  return `${n} ${isFew ? few : many}`;
}

const files = (n: number) => plural(n, "plik", "pliki", "plików");
const ago = (days: number) => {
  if (days >= 730) return `${plural(Math.floor(days / 365), "rok", "lata", "lat")} temu`;
  if (days >= 60) return `${plural(Math.floor(days / 30), "miesiąc", "miesiące", "miesięcy")} temu`;
  return `${plural(days, "dzień", "dni", "dni")} temu`;
};

const onlyYou = "Tylko Ty wiesz, co jest ważne";

const groups: Words["groups"] = {
  safe_worktree: ["Worktrees po agentach", "Kod jest na serwerze"],
  safe_known: ["Pakiety i cache", "Odtworzą się w razie potrzeby"],
  safe_project_dependencies: ["Zależności starych projektów", "Wrócą po instalacji lub zbudowaniu"],
  safe_docker: ["Cache budowania Dockera", "Żadna warstwa nie jest w użyciu"],

  packages: ["Pakiety i cache", "Wymagają Twojej decyzji"],
  caches: ["Cache programów", "Zwykle odtwarza się sam"],
  tools: ["Narzędzia", "Bez nich coś może przestać działać"],
  models: ["Modele AI", "Da się je pobrać, ale to trwa"],
  history: ["Historia agentów", "Zapis Twoich rozmów"],
  containers: ["Maszyny wirtualne", "Mogą zawierać bazy danych"],
  volumes: ["Wolumeny Dockera", "Mogą trzymać bazy danych"],
  images: ["Obrazy Dockera", "Nie używa ich żaden działający kontener"],
  stopped_containers: ["Zatrzymane kontenery", "Nic w nich teraz nie działa"],
  phone_backups: ["Kopie iPhone'a i iPada", "Sprawdź, czy masz nowszą"],
  trash: ["Kosz", "Raz już to wyrzucono"],
  mail: ["Poczta i wiadomości", "Razem z załącznikami"],
  downloads: ["Pobrane pliki", "Często są już niepotrzebne"],
  videos: ["Filmy i nagrania", onlyYou],
  photos: ["Zdjęcia i grafika", onlyYou],
  audio: ["Muzyka i dźwięk", onlyYou],
  documents: ["Dokumenty", onlyYou],
  archives: ["Archiwa i instalatory", "Mogły zostać po rozpakowaniu"],
  outside_git: ["Duże pliki w projektach", "Nie ma ich w git"],
  memory: ["Pamięć na dysku", "Rośnie, gdy brakuje RAM-u"],
  temporary: ["Stare pliki tymczasowe", "Nieruszane od co najmniej 3 dni"],
  worktree: ["Worktrees do sprawdzenia", "Czegoś nie mogę potwierdzić"],
  project_dependencies: [
    "Zależności i pliki budowania",
    "Projekt jest aktywny albo nie ma pliku lock",
  ],
  personal: ["Inne pliki i foldery", onlyYou],
  orphan: ["Resztki po programach", "Ustawienia i dane"],
  project: ["Odłożone projekty", "Bez zmian od ponad 3 miesięcy"],
  program: ["Nieużywane programy", "Nieotwierane od co najmniej miesiąca"],
  app_data: ["Dane programów", "Ustawienia i pliki robocze"],
  system: ["System", "Części macOS"],

  keep_docker: ["Docker w użyciu", "Działające kontenery i ich dane"],
  keep_project: ["Projekty", "Ruszane w ostatnich 3 miesiącach"],
  keep_program: ["Programy", "Używane w ostatnim miesiącu"],
  keep_app_data: ["Dane programów", "Porządki zrobisz w ich ustawieniach"],
  keep_system: ["macOS i reszta", "Części systemu i drobne pliki"],
  busy: ["Tego nie ruszam", "W użyciu albo z niezapisaną pracą"],
};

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
    case "until_restart":
      return "Wróci po restarcie albo gdy zamkniesz duże programy";
    case "part_of_system":
      return "Część systemu";
    case "outside_home":
      return "Poza katalogiem domowym, więc tylko to pokazuję";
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
    case "files_only_here":
      return `Ma ${files(d.files)} poza git`;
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
    case "copy_of_project":
      return `Druga kopia projektu ${d.project}`;
    case "used_around":
      return `W folderze wokół pracuje: ${d.by.slice(0, 3).join(", ")}`;
    case "not_in_git":
      return "Nie ma tego w git";
    case "already_installed":
      return `Instalator, a ${d.program} jest już zainstalowany`;
    case "costly":
      return d.reason.charAt(0).toUpperCase() + d.reason.slice(1);
  }
}

export const pl: Words = {
  locale: "pl-PL",
  groups,
  hold,
  doubt,
  ago,

  explain: {
    worktreeOf: (project) => `Worktree projektu ${project}`,
    changedToday: "Zmieniane dzisiaj",
    changed: (days) => `Ostatnia zmiana ${ago(days)}`,
    restoredBy: (command) => `Wróci przez ${command}`,
    restoredAlone: "Odtworzy się samo, gdy będzie potrzebne",
    saves: (names, more) => `Zachowam ${names}${more > 0 ? ` i ${more} inne` : ""}`,
    certain: (size) => `Na pewno zwolni ${size}`,
  },
  refused: {
    gone: "Już tego nie ma albo zmieniło się od skanu",
    usedMeanwhile: "Coś zaczęło tego używać, więc wróciło na miejsce",
    binTooSmall: "Nie mieści się w Koszu, więc zostaje na miejscu",
    unexpectedPlace: "To nie jest zwykły folder w katalogu domowym",
    failed: (message) => `Błąd: ${message}`,
  },
  failed: {
    title: "Coś poszło nie tak",
    busy: "Inny skan albo usuwanie jeszcze trwa.",
    outdated: "Lista jest już nieaktualna. Przeskanuj dysk jeszcze raz.",
  },
  notes: {
    putBack: (name) => `Przerwane usuwanie: ${name} jest z powrotem na miejscu.`,
    done: (name) => `Przerwane usuwanie: ${name} usunięte do końca.`,
    trashed: (name) => `Przerwane usuwanie: ${name} jest w Koszu.`,
    waiting: (name) => `Przerwane usuwanie: ${name} wymaga jeszcze jednej próby.`,
    dockerSilent: "Docker nie odpowiada, więc go nie policzyłem.",
    dockerRemote: "Docker działa na innym komputerze, więc go pomijam.",
    deadWorktrees: (n) =>
      `Git pamięta ${plural(n, "usunięty worktree", "usunięte worktrees", "usuniętych worktrees")}. Porządkuje je git worktree prune.`,
  },

  scanAgain: "Skanuj ponownie",
  lightLook: "Włącz jasny wygląd",
  darkLook: "Włącz ciemny wygląd",
  language: "Język",
  live: {
    start: "",
    scan: "Skanowanie",
    ready: "Skan gotowy",
    sort: "Po kolei",
    confirm: "Potwierdź usunięcie",
    clean: "Usuwanie",
    done: "Zakończone",
    failed: "Wystąpił błąd",
  },
  ring: {
    free: "GB wolne",
    seen: "GB przejrzane",
    trash: (unit) => `${unit} do Kosza`,
    inTrash: (unit) => `${unit} w Koszu`,
    certain: (unit) => `${unit} na pewno wróci`,
    possible: (unit) => `${unit} może wrócić`,
  },
  disk: {
    size: "Dysk",
    used: "Zajęte",
    free: "Wolne",
    after: "Wolne po usunięciu",
    gained: "Odzyskane",
    atLeast: (size) => `min. ${size}`,
    about: (size) => `ok. ${size}`,
    trash: (size) => `Z tego ${size} wróci, gdy opróżnisz Kosz.`,
  },
  start: {
    title: "Zobaczmy, co zajmuje miejsce",
    text: "Najpierw tylko patrzę. Nic nie zniknie bez Twojej zgody.",
    scan: "Skanuj dysk",
  },
  scan: {
    title: "Szukam tego, co zbędne",
    files: (n) => `Sprawdzone pliki: ${n}`,
    steps: {
      walking: "Przeglądam foldery",
      checking: "Pytam git, Dockera i działające programy",
      measuring: "Mierzę, ile na pewno wróci",
    },
  },
  list: {
    safe: "Możesz usunąć",
    decide: "Zdecyduj",
    keep: "Zostaje",
    accessTitle: "Nie widzę kosza, poczty i części danych",
    accessText: "Włącz Free Space na liście, a też je policzę.",
    accessButton: "Daj dostęp",
    sort: "Po kolei",
    bySize: "Od największych",
    select: (name) => `Zaznacz: ${name}`,
    reveal: (name) => `Pokaż w Finderze: ${name}`,
  },
  ready: {
    title: "Niebieskie możesz usunąć",
    empty: "Zaznacz, co usunąć",
    text: "Wszystko, co zaznaczone, da się odtworzyć.",
    withTrash: (size) => `To, co dodajesz, trafi do Kosza (${size}).`,
    withDocker: (size) => `Docker usunie swoją część na stałe (${size}).`,
    rest: "To, co było zaznaczone od początku, da się odtworzyć.",
    shared: (size) => `Zajmuje ${size}, ale część miejsca dzieli z innymi plikami.`,
    free: (size) => `Zwolnij ${size}`,
    nothing: "Zaznacz coś na liście",
  },
  confirm: {
    title: (n) => `Usunąć ${plural(n, "pozycję", "pozycje", "pozycji")}?`,
    text: (taken, certain) =>
      `Zajmują ${taken}, na pewno wróci ${certain}. Znikną na stałe, bez kosza.`,
    savingTitle: "Najpierw odłożę pliki, których nie da się odtworzyć.",
    saving: (names) => `Na przykład .env i media. Będą czekać w osobnym folderze, z: ${names}.`,
    again:
      "Tuż przed usunięciem sprawdzę każdy folder jeszcze raz. Możesz zatrzymać w każdej chwili.",
    go: "Usuń teraz",
    back: "Wróć",
  },
  deck: {
    title: "Zostaje czy nie?",
    over: "To już wszystko",
    progress: (at, all) => `${at} z ${all}`,
    none: "Nic jeszcze nie idzie do Kosza.",
    picked: (n, size) => `Do Kosza: ${plural(n, "pozycja", "pozycje", "pozycji")}, ${size}.`,
    trash: "Do Kosza",
    keep: "Zostaje",
    look: "Pokaż w Finderze",
    undo: "Cofnij",
    list: "Wróć do listy",
    finishNone: "Zakończ",
    finish: (size) => `Zakończ, ${size}`,
  },
  confirmTrash: {
    title: (n) => `Przenieść ${plural(n, "pozycję", "pozycje", "pozycji")} do Kosza?`,
    part: (n) => `Do Kosza: ${plural(n, "pozycja", "pozycje", "pozycji")}.`,
    text: (size) => `Razem ${size}. Miejsce wróci, gdy opróżnisz Kosz.`,
    again: "To, co jest w użyciu albo zmieniło się od skanu, zostanie na miejscu.",
    go: "Przenieś do Kosza",
    goBoth: "Przenieś i usuń",
    also: (n, taken, certain) =>
      `Usunę też na stałe ${plural(n, "pozycję", "pozycje", "pozycji")}, które da się odtworzyć. Zajmują ${taken}, na pewno wróci ${certain}.`,
  },
  confirmDocker: {
    title: (n) => `Z Dockera, bezpowrotnie: ${plural(n, "pozycja", "pozycje", "pozycji")}`,
    text: (size) =>
      `Razem ${size}. Docker nie ma Kosza, więc dane z wolumenów znikną na zawsze. Na Macu miejsce może wrócić z opóźnieniem.`,
    sure: "Nie potrzebuję już tych danych",
  },
  clean: {
    trashing: "Przenoszę do Kosza",
    moving: (name) => `Sprawdzam i przenoszę: ${name}`,
    title: "Zwalniam miejsce",
    stopping: "Zatrzymuję",
    finishing: "Kończę bieżący folder. Resztę zostawiam.",
    current: (name) => `Sprawdzam i usuwam: ${name}`,
    comparing: "Porównuję wolne miejsce sprzed i po",
    stop: "Zatrzymaj",
    progress: (done, all) => `${done} z ${all}`,
  },
  done: {
    nothing: "Nic nie zniknęło",
    stopped: "Zatrzymane.",
    title: "Gotowe.",
    gained: (size) => `Masz ${size} więcej`,
    removed: (n, free) =>
      `Usunięte: ${plural(n, "pozycja", "pozycje", "pozycji")}. Wolne miejsce: ${free}.`,
    trashed: (n, size) =>
      `W Koszu: ${plural(n, "pozycja", "pozycje", "pozycji")}, ${size}. Opróżnij go, żeby odzyskać miejsce, albo przywróć coś stamtąd.`,
    openTrash: "Otwórz Kosz",
    unfinished: "Część plików stawia opór, spróbuję ponownie przy następnym skanie.",
    refused: "Zostało na swoim miejscu:",
    showKept: "Pokaż zachowane pliki",
  },
};
