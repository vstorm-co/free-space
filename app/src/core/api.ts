import { Channel, invoke } from "@tauri-apps/api/core";
import type { z } from "zod";
import {
  type CleanEvent,
  cleanEventSchema,
  type Failure,
  failureSchema,
  iconsSchema,
  type ScanEvent,
  type ScanResult,
  type Space,
  type Summary,
  scanEventSchema,
  scanResultSchema,
  spaceSchema,
  summarySchema,
} from "./schema";

/** Everything the window can ask the core to do. */
export type Api = {
  disk(): Promise<Space>;
  scan(onEvent: (event: ScanEvent) => void): Promise<ScanResult>;
  clean(scan: number, ids: number[], onEvent: (event: CleanEvent) => void): Promise<Summary>;
  /** Deletes for good what the user decided on inside Docker. */
  erase(scan: number, ids: number[], onEvent: (event: CleanEvent) => void): Promise<Summary>;
  /** Moves items the user decided on to the Trash. */
  trash(scan: number, ids: number[], onEvent: (event: CleanEvent) => void): Promise<Summary>;
  stop(): Promise<void>;
  reveal(scan: number, id: number): Promise<void>;
  revealKept(): Promise<void>;
  openTrash(): Promise<void>;
  /** Icons of the programs behind these items; the ones without an icon are left out. */
  icons(scan: number, ids: number[]): Promise<Record<string, string>>;
  /** Opens the system page where the user can let the program see everything. */
  openAccess(): Promise<void>;
};

export class CoreError extends Error {
  constructor(
    readonly failure: Failure,
    options?: ErrorOptions,
  ) {
    super(failure.code === "other" ? failure.message : failure.code, options);
    this.name = "CoreError";
  }
}

export function toFailure(error: unknown): Failure {
  if (error instanceof CoreError) return error.failure;
  return { code: "other", message: error instanceof Error ? error.message : String(error) };
}

async function call(command: string, args: Record<string, unknown> = {}): Promise<unknown> {
  try {
    return await invoke(command, args);
  } catch (error) {
    const known = failureSchema.safeParse(error);
    throw new CoreError(known.success ? known.data : toFailure(error), { cause: error });
  }
}

function channel<T>(schema: z.ZodType<T>, onEvent: (event: T) => void): Channel<unknown> {
  const events = new Channel<unknown>();
  events.onmessage = (raw) => onEvent(schema.parse(raw));
  return events;
}

async function change(
  command: "clean" | "discard" | "erase",
  scan: number,
  ids: number[],
  onEvent: (event: CleanEvent) => void,
): Promise<Summary> {
  const events = channel(cleanEventSchema, onEvent);
  return summarySchema.parse(await call(command, { choice: { scan, ids }, events }));
}

export const tauriApi: Api = {
  disk: async () => spaceSchema.parse(await call("disk")),
  scan: async (onEvent) =>
    scanResultSchema.parse(await call("scan", { events: channel(scanEventSchema, onEvent) })),
  clean: (scan, ids, onEvent) => change("clean", scan, ids, onEvent),
  erase: (scan, ids, onEvent) => change("erase", scan, ids, onEvent),
  trash: (scan, ids, onEvent) => change("discard", scan, ids, onEvent),
  stop: async () => {
    await call("stop");
  },
  reveal: async (scan, id) => {
    await call("reveal", { scan, id });
  },
  revealKept: async () => {
    await call("reveal_kept");
  },
  icons: async (scan, ids) => iconsSchema.parse(await call("icons", { choice: { scan, ids } })),
  openTrash: async () => {
    await call("open_trash");
  },
  openAccess: async () => {
    await call("open_access");
  },
};
