import type { Item } from "./schema";

export type Group = {
  key: string;
  name: string;
  hint: string;
  verdict: Item["verdict"];
  items: Item[];
  allocated: number;
};

type Label = readonly [name: string, hint: string];

const TOPICS = {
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
  videos: ["Filmy i nagrania", "Tylko Ty wiesz, co jest ważne"],
  photos: ["Zdjęcia i grafika", "Tylko Ty wiesz, co jest ważne"],
  audio: ["Muzyka i dźwięk", "Tylko Ty wiesz, co jest ważne"],
  documents: ["Dokumenty", "Tylko Ty wiesz, co jest ważne"],
  archives: ["Archiwa i instalatory", "Mogły zostać po rozpakowaniu"],
} as const satisfies Record<NonNullable<Item["topic"]>, Label>;

/** Used when an item has no topic. */
const DECIDE = {
  worktree: ["Worktrees do sprawdzenia", "Czegoś nie mogę potwierdzić"],
  known: TOPICS.packages,
  project_dependencies: ["Zależności bez pliku lock", "Mogą nie wrócić w tej samej wersji"],
  docker: TOPICS.containers,
  personal: ["Inne pliki i foldery", "Tylko Ty wiesz, co jest ważne"],
  orphan: ["Resztki po programach", "Ustawienia i dane"],
  project: ["Odłożone projekty", "Bez zmian od ponad 3 miesięcy"],
  program: ["Nieużywane programy", "Nie widać, żeby ktoś je otwierał"],
  app_data: ["Dane programów", "Ustawienia i pliki robocze"],
  system: ["System", "Części macOS"],
} as const satisfies Record<Item["kind"], Label>;

const SAFE: Partial<Record<Item["kind"], Label>> = {
  worktree: ["Worktrees po agentach", "Kod jest na serwerze"],
  known: ["Pakiety i cache", "Odtworzą się w razie potrzeby"],
  project_dependencies: ["Zależności starych projektów", "Wrócą po ponownej instalacji"],
  docker: ["Cache budowania Dockera", "Żadna warstwa nie jest w użyciu"],
};

const KEEP: Partial<Record<Item["kind"], Label>> = {
  docker: ["Docker w użyciu", "Działające kontenery i ich dane"],
  project: ["Projekty", "Ruszane w ostatnich 3 miesiącach"],
  program: ["Programy", "Używane w ostatnich 3 miesiącach"],
  app_data: ["Dane programów", "Porządki zrobisz w ich ustawieniach"],
  system: ["macOS i reszta", "Części systemu i drobne pliki"],
};
const BUSY: Label = ["Tego nie ruszam", "W użyciu albo z niezapisaną pracą"];

function label(item: Item): Label {
  switch (item.verdict) {
    case "safe":
      return SAFE[item.kind] ?? DECIDE[item.kind];
    case "decide":
      return item.topic ? TOPICS[item.topic] : DECIDE[item.kind];
    case "keep":
      return KEEP[item.kind] ?? BUSY;
  }
}

const ORDER = ["safe", "decide", "keep"] as const satisfies Item["verdict"][];

/** Groups in the order they appear on screen and around the ring. */
export function group(items: Item[]): Group[] {
  const groups = new Map<string, Group>();
  for (const item of items) {
    const [name, hint] = label(item);
    const key = `${item.verdict}/${name}`;
    const found = groups.get(key) ?? {
      key,
      name,
      hint,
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

export function total(items: Item[]): number {
  return items.reduce((sum, item) => sum + item.allocated, 0);
}

/** Space sure to come back. Files shared with other folders are left out. */
export function certain(items: Item[]): number {
  return items.reduce((sum, item) => sum + (item.exclusive ?? 0), 0);
}
