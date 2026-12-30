import type { LabelId } from "./core/groups";
import type { Item } from "./core/schema";

/** Drawn on a 20 by 20 grid, lines only. */
const SHAPES = {
  folder:
    "M2.8 15.2V5.4c0-.6.5-1.1 1.1-1.1h3.5l1.7 1.9h7c.6 0 1.1.5 1.1 1.1v7.9c0 .6-.5 1.1-1.1 1.1H3.9c-.6 0-1.1-.5-1.1-1.1z",
  file: "M11.4 2.8H6.1c-.7 0-1.3.6-1.3 1.3v11.8c0 .7.6 1.3 1.3 1.3h7.8c.7 0 1.3-.6 1.3-1.3V6.6zM11.2 3v3.8h3.8",
  document:
    "M11.4 2.8H6.1c-.7 0-1.3.6-1.3 1.3v11.8c0 .7.6 1.3 1.3 1.3h7.8c.7 0 1.3-.6 1.3-1.3V6.6zM11.2 3v3.8h3.8M7.7 10.4h4.6M7.7 13.4h4.6",
  app: "M6.3 2.8h7.4a3.5 3.5 0 0 1 3.5 3.5v7.4a3.5 3.5 0 0 1-3.5 3.5H6.3a3.5 3.5 0 0 1-3.5-3.5V6.3a3.5 3.5 0 0 1 3.5-3.5zM2.8 7h14.4M5.7 4.9h.01M8 4.9h.01",
  branch:
    "M6 7.2v5.6M6 12.8a2 2 0 1 0 0 4 2 2 0 0 0 0-4zM6 3.2a2 2 0 1 0 0 4 2 2 0 0 0 0-4zM14 3.2a2 2 0 1 0 0 4 2 2 0 0 0 0-4zM14 7.2c0 3.4-3 3.6-5.2 4.1-1.6.4-2.8.8-2.8 1.8",
  package:
    "M10 2.6l6.6 3.7v7.4L10 17.4l-6.6-3.7V6.3zM3.6 6.4L10 10l6.4-3.6M10 10v7.2M6.7 4.5l6.5 3.7",
  cache: "M16.6 10a6.6 6.6 0 1 1-2-4.7l2 1.9M16.6 3.4v3.8h-3.8",
  tool: "M12.9 3.2a4.3 4.3 0 0 0-5.1 5.7l-4.6 4.6a1.9 1.9 0 0 0 2.7 2.7l4.6-4.6a4.3 4.3 0 0 0 5.7-5.1l-2.5 2.4-2.6-.6-.6-2.6z",
  model:
    "M9 3.4c.6 3.7 1.9 5 5.6 5.6-3.7.6-5 1.9-5.6 5.6C8.4 10.9 7.1 9.6 3.4 9 7.1 8.4 8.4 7.1 9 3.4zM15.2 12.8c.2 1.3.7 1.8 2 2-1.3.2-1.8.7-2 2-.2-1.3-.7-1.8-2-2 1.3-.2 1.8-.7 2-2z",
  chat: "M4.5 3.8h11c.9 0 1.7.8 1.7 1.7v6.3c0 .9-.8 1.7-1.7 1.7h-5.3L6.4 16.7v-3.2H4.5c-.9 0-1.7-.8-1.7-1.7V5.5c0-.9.8-1.7 1.7-1.7z",
  machine:
    "M4.3 3.4h11.4c.6 0 1.1.5 1.1 1.1v3.3c0 .6-.5 1.1-1.1 1.1H4.3c-.6 0-1.1-.5-1.1-1.1V4.5c0-.6.5-1.1 1.1-1.1zM4.3 11.1h11.4c.6 0 1.1.5 1.1 1.1v3.3c0 .6-.5 1.1-1.1 1.1H4.3c-.6 0-1.1-.5-1.1-1.1v-3.3c0-.6.5-1.1 1.1-1.1zM6.3 6.15h.01M6.3 13.85h.01",
  volume:
    "M10 2.9c3.3 0 6 1.1 6 2.5s-2.7 2.5-6 2.5-6-1.1-6-2.5 2.7-2.5 6-2.5zM4 5.4v9.2c0 1.4 2.7 2.5 6 2.5s6-1.1 6-2.5V5.4M4 10c0 1.4 2.7 2.5 6 2.5s6-1.1 6-2.5",
  layers: "M10 2.9l7 3.7-7 3.7-7-3.7zM3 10l7 3.7 7-3.7M3 13.4l7 3.7 7-3.7",
  phone:
    "M6.9 2.6h6.2c.8 0 1.5.7 1.5 1.5v11.8c0 .8-.7 1.5-1.5 1.5H6.9c-.8 0-1.5-.7-1.5-1.5V4.1c0-.8.7-1.5 1.5-1.5zM8.9 14.9h2.2",
  trash:
    "M3.6 5.5h12.8M7.7 5.5V3.9c0-.5.4-.9.9-.9h2.8c.5 0 .9.4.9.9v1.6M5 5.5l.7 10.2c.1.7.6 1.3 1.3 1.3h6c.7 0 1.3-.6 1.3-1.3L15 5.5M8.5 8.7v5M11.5 8.7v5",
  mail: "M3.9 4.5h12.2c.6 0 1.1.5 1.1 1.1v8.8c0 .6-.5 1.1-1.1 1.1H3.9c-.6 0-1.1-.5-1.1-1.1V5.6c0-.6.5-1.1 1.1-1.1zM3.1 5.2l6.9 5.6 6.9-5.6",
  download:
    "M10 3v9M6.3 8.5L10 12.2l3.7-3.7M3.5 13.4v2c0 .9.7 1.6 1.6 1.6h9.8c.9 0 1.6-.7 1.6-1.6v-2",
  video:
    "M4.3 3.9h11.4c.8 0 1.5.7 1.5 1.5v9.2c0 .8-.7 1.5-1.5 1.5H4.3c-.8 0-1.5-.7-1.5-1.5V5.4c0-.8.7-1.5 1.5-1.5zM8.4 7.3v5.4l4.4-2.7z",
  photo:
    "M4.3 3.6h11.4c.8 0 1.5.7 1.5 1.5v9.8c0 .8-.7 1.5-1.5 1.5H4.3c-.8 0-1.5-.7-1.5-1.5V5.1c0-.8.7-1.5 1.5-1.5zM7 6.4a1.3 1.3 0 1 0 0 2.6 1.3 1.3 0 0 0 0-2.6zM3 14.3l4-3.6 2.6 2.3 3.5-3.9 4 4.3",
  audio:
    "M7.4 14.5V4.8l8.6-1.7v9.7M5.3 12.4a2.1 2.1 0 1 0 0 4.2 2.1 2.1 0 0 0 0-4.2zM13.9 10.7a2.1 2.1 0 1 0 0 4.2 2.1 2.1 0 0 0 0-4.2z",
  archive:
    "M3.5 3.6h13c.4 0 .7.3.7.7v2.5c0 .4-.3.7-.7.7h-13c-.4 0-.7-.3-.7-.7V4.3c0-.4.3-.7.7-.7zM4.1 7.5v7.8c0 .6.5 1.1 1.1 1.1h9.6c.6 0 1.1-.5 1.1-1.1V7.5M8.2 10.5h3.6",
  code: "M6.8 6.2L3 10l3.8 3.8M13.2 6.2L17 10l-3.8 3.8M11.3 4.3L8.7 15.7",
  leftover:
    "M7.7 4.7a1.7 1.7 0 1 1 3.4 0v1h3.6c.5 0 .9.4.9.9v2.9h-1a1.7 1.7 0 1 0 0 3.4h1v3.1c0 .5-.4.9-.9.9H4.9c-.5 0-.9-.4-.9-.9V6.6c0-.5.4-.9.9-.9h2.8z",
  computer:
    "M4 3.9h12c.7 0 1.2.5 1.2 1.2v7c0 .7-.5 1.2-1.2 1.2H4c-.7 0-1.2-.5-1.2-1.2v-7c0-.7.5-1.2 1.2-1.2zM7 16.6h6M10 13.3v3.3",
  lock: "M5.7 8.8h8.6c.6 0 1.1.5 1.1 1.1v5.8c0 .6-.5 1.1-1.1 1.1H5.7c-.6 0-1.1-.5-1.1-1.1V9.9c0-.6.5-1.1 1.1-1.1zM6.9 8.6V6.2a3.1 3.1 0 0 1 6.2 0v2.4",
  cards:
    "M7.2 5.8h7.6c.7 0 1.2.5 1.2 1.2v8.6c0 .7-.5 1.2-1.2 1.2H7.2c-.7 0-1.2-.5-1.2-1.2V7c0-.7.5-1.2 1.2-1.2zM4 13.4V4.6c0-.7.5-1.2 1.2-1.2h7.4",
  check: "M4.5 10.6l3.7 3.7 7.4-8.2",
  left: "M16 10H4.4M9 5.2L4.2 10 9 14.8",
  right: "M4 10h11.6M11 5.2l4.8 4.8-4.8 4.8",
  undo: "M7.3 4.2L3.7 7.8l3.6 3.6M4 7.8h7.5a4.3 4.3 0 0 1 0 8.6H8",
  reveal:
    "M8.3 4.3H5.2c-.8 0-1.4.6-1.4 1.4v9.1c0 .8.6 1.4 1.4 1.4h9.1c.8 0 1.4-.6 1.4-1.4v-3.1M11.5 3.8h4.7v4.7M16 4l-6.7 6.7",
} as const;

export type Shape = keyof typeof SHAPES;

export function Icon({ shape, className = "" }: { shape: Shape; className?: string }) {
  return (
    <svg
      aria-hidden="true"
      width="20"
      height="20"
      viewBox="0 0 20 20"
      fill="none"
      strokeWidth="1.5"
      strokeLinecap="round"
      strokeLinejoin="round"
      className={`flex-none ${className}`}
    >
      <path d={SHAPES[shape]} />
    </svg>
  );
}

const TOPIC = {
  packages: "package",
  caches: "cache",
  tools: "tool",
  models: "model",
  history: "chat",
  containers: "machine",
  volumes: "volume",
  images: "layers",
  stopped_containers: "machine",
  phone_backups: "phone",
  trash: "trash",
  mail: "mail",
  downloads: "download",
  videos: "video",
  photos: "photo",
  audio: "audio",
  documents: "document",
  archives: "archive",
  outside_git: "code",
  memory: "machine",
  temporary: "folder",
} as const satisfies Record<NonNullable<Item["topic"]>, Shape>;

export const GROUP_SHAPE: Record<LabelId, Shape> = {
  ...TOPIC,
  safe_worktree: "branch",
  safe_known: "package",
  safe_project_dependencies: "package",
  safe_docker: "layers",
  worktree: "branch",
  project_dependencies: "package",
  personal: "folder",
  orphan: "leftover",
  project: "code",
  program: "app",
  app_data: "app",
  system: "computer",
  keep_docker: "machine",
  keep_project: "code",
  keep_program: "app",
  keep_app_data: "app",
  keep_system: "computer",
  busy: "lock",
};

/** A download can be anything, so a single one is just a file. */
const FILE: Partial<Record<NonNullable<Item["topic"]>, Shape>> = {
  videos: "video",
  photos: "photo",
  audio: "audio",
  documents: "document",
  archives: "archive",
  outside_git: "code",
  memory: "machine",
  temporary: "folder",
};

export function shapeOf(item: Item): Shape {
  if (item.file) return (item.topic && FILE[item.topic]) ?? "file";
  switch (item.kind) {
    case "worktree":
      return "branch";
    case "docker":
      return item.topic ? TOPIC[item.topic] : "machine";
    case "program":
    case "app_data":
      return "app";
    case "system":
      return "computer";
    default:
      return "folder";
  }
}

type ItemIconProps = { item: Item; src: string | undefined; className?: string };

/** The real icon of a program, or a drawn one on a tile. */
export function ItemIcon({ item, src, className = "" }: ItemIconProps) {
  if (src) return <img src={src} alt="" draggable={false} className={`flex-none ${className}`} />;
  return (
    <span
      className={`bg-soft dark:bg-line/60 grid flex-none place-items-center rounded-[28%] ${className}`}
    >
      <Icon shape={shapeOf(item)} className="stroke-ink size-1/2" />
    </span>
  );
}
