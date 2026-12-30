import { z } from "zod";

/** What the Rust side sends. Parsed once here, trusted everywhere else. */

const hold = z.discriminatedUnion("code", [
  z.object({ code: z.literal("in_use"), by: z.array(z.string()) }),
  z.object({ code: z.literal("unsaved_changes"), files: z.number() }),
  z.object({ code: z.literal("commits_only_here") }),
  z.object({ code: z.literal("git_operation_in_progress") }),
  z.object({ code: z.literal("locked_worktree") }),
  z.object({ code: z.literal("tracked_by_git") }),
  z.object({ code: z.literal("belongs_to_program"), program: z.string() }),
  z.object({ code: z.literal("used_lately"), days: z.number() }),
  z.object({ code: z.literal("part_of_system") }),
  z.object({ code: z.literal("outside_home") }),
  z.object({ code: z.literal("until_restart") }),
  z.object({ code: z.literal("many_small_pieces") }),
]);

const doubt = z.discriminatedUnion("code", [
  z.object({ code: z.literal("cannot_be_restored") }),
  z.object({ code: z.literal("usage_not_checked") }),
  z.object({ code: z.literal("not_fully_read") }),
  z.object({ code: z.literal("changed_recently"), days: z.number() }),
  z.object({ code: z.literal("git_check_failed") }),
  z.object({ code: z.literal("git_ignores_changes"), files: z.number() }),
  z.object({ code: z.literal("commits_only_in_local_branch") }),
  z.object({ code: z.literal("files_only_here"), files: z.number() }),
  z.object({ code: z.literal("has_submodules") }),
  z.object({ code: z.literal("owner_not_found") }),
  z.object({ code: z.literal("may_belong_to_program"), program: z.string() }),
  z.object({ code: z.literal("may_belong_to_project"), path: z.string() }),
  z.object({ code: z.literal("holds_repository") }),
  z.object({ code: z.literal("may_hold_secrets"), files: z.number() }),
  z.object({ code: z.literal("not_used_for"), days: z.number() }),
  z.object({ code: z.literal("no_sign_of_use") }),
  z.object({ code: z.literal("created_ago"), days: z.number() }),
  z.object({ code: z.literal("used_by_stopped"), containers: z.array(z.string()) }),
  z.object({ code: z.literal("looks_like_database"), engine: z.string() }),
  z.object({ code: z.literal("left_by_project"), project: z.string() }),
  z.object({ code: z.literal("unnamed") }),
  z.object({ code: z.literal("copy_of_project"), project: z.string() }),
  z.object({ code: z.literal("not_in_git") }),
  z.object({ code: z.literal("used_around"), by: z.array(z.string()) }),
  z.object({ code: z.literal("already_installed"), program: z.string() }),
  z.object({ code: z.literal("costly"), reason: z.string() }),
]);

const verdict = z.discriminatedUnion("verdict", [
  z.object({ verdict: z.literal("safe"), save_first: z.array(z.string()) }),
  z.object({ verdict: z.literal("decide"), doubts: z.array(doubt) }),
  z.object({ verdict: z.literal("keep"), holds: z.array(hold) }),
]);

const restore = z.discriminatedUnion("how", [
  z.object({ how: z.literal("automatic") }),
  z.object({ how: z.literal("command"), command: z.string() }),
  z.object({ how: z.literal("not_known") }),
]);

const item = z
  .object({
    id: z.number(),
    /** A single file, not a folder. */
    file: z.boolean(),
    /** The user may move it to the Trash. */
    trash: z.boolean(),
    /** The user may delete it for good, because it has no Trash. */
    erase: z.boolean(),
    kind: z.enum([
      "worktree",
      "known",
      "project_dependencies",
      "docker",
      "personal",
      "orphan",
      "project",
      "program",
      "app_data",
      "system",
    ]),
    topic: z
      .enum([
        "packages",
        "tools",
        "models",
        "history",
        "containers",
        "volumes",
        "images",
        "stopped_containers",
        "caches",
        "phone_backups",
        "trash",
        "mail",
        "downloads",
        "videos",
        "photos",
        "audio",
        "documents",
        "archives",
        "outside_git",
        "memory",
        "temporary",
      ])
      .nullable(),
    /** The project that a worktree was made from. */
    worktree_of: z.string().nullable(),
    name: z.string(),
    location: z.union([z.object({ path: z.string() }), z.object({ docker: z.unknown() })]),
    allocated: z.number(),
    exclusive: z.number().nullable(),
    modified: z.number().nullable(),
    evidence: z.object({ restore }),
  })
  .and(verdict);

export const spaceSchema = z.object({ total: z.number(), free: z.number() });

export const scanResultSchema = z.object({
  scan: z.number(),
  home: z.string(),
  disk: spaceSchema,
  files: z.number(),
  items: z.array(item),
  dead_worktrees: z.array(z.object({ repository: z.string(), missing: z.array(z.string()) })),
  docker: z.enum(["checked", "not_installed", "not_running", "remote", "skipped"]),
  unreadable: z.number(),
  full_access: z.boolean(),
  recovered: z.array(
    z.object({
      name: z.string(),
      stage: z
        .enum(["started", "put_back", "deleting", "done", "trashed", "interrupted"])
        .nullable(),
    }),
  ),
});

/** Item id to an image as a data URL. */
export const iconsSchema = z.record(z.string(), z.string().startsWith("data:image/"));

export const scanEventSchema = z.discriminatedUnion("event", [
  z.object({ event: z.literal("walking"), files: z.number(), bytes: z.number() }),
  z.object({ event: z.literal("phase"), phase: z.enum(["checking", "measuring"]) }),
]);

const reason = z.union([
  z.object({ code: z.literal("no_longer_safe") }).and(verdict),
  z.object({ code: z.enum(["gone", "used_meanwhile", "unexpected_place", "bin_too_small"]) }),
  z.object({ code: z.literal("failed"), message: z.string() }),
]);

export const cleanEventSchema = z.discriminatedUnion("event", [
  z.object({ event: z.literal("started"), id: z.number() }),
  z.object({
    event: z.literal("removed"),
    id: z.number(),
    kept: z.boolean(),
    unfinished: z.boolean(),
    free: z.number().nullable(),
  }),
  z.object({ event: z.literal("refused"), id: z.number(), reason }),
]);

export const summarySchema = z.object({
  before: spaceSchema,
  after: spaceSchema,
  stopped: z.boolean(),
});

export const failureSchema = z.discriminatedUnion("code", [
  z.object({ code: z.enum(["busy", "outdated"]) }),
  z.object({ code: z.literal("other"), message: z.string() }),
]);

export type Hold = z.infer<typeof hold>;
export type Doubt = z.infer<typeof doubt>;
export type Verdict = z.infer<typeof verdict>;
export type Item = z.infer<typeof item>;
export type Space = z.infer<typeof spaceSchema>;
export type ScanResult = z.infer<typeof scanResultSchema>;
export type ScanEvent = z.infer<typeof scanEventSchema>;
export type Reason = z.infer<typeof reason>;
export type CleanEvent = z.infer<typeof cleanEventSchema>;
export type Summary = z.infer<typeof summarySchema>;
export type Failure = z.infer<typeof failureSchema>;
