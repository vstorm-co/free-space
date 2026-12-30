import type { LabelId } from "../groups";
import type { Doubt, Hold } from "../schema";

type Label = readonly [name: string, hint: string];

const things = (n: number, one: string, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;
const files = (n: number) => things(n, "file");
const items = (n: number) => things(n, "item");
const ago = (days: number) => {
  if (days >= 730) return `${things(Math.floor(days / 365), "year")} ago`;
  if (days >= 60) return `${things(Math.floor(days / 30), "month")} ago`;
  return `${things(days, "day")} ago`;
};

const onlyYou = "Only you know what matters";

const groups: Record<LabelId, Label> = {
  safe_worktree: ["Agent worktrees", "The code is on the server"],
  safe_known: ["Packages and caches", "They come back when needed"],
  safe_project_dependencies: [
    "Dependencies of old projects",
    "An install or a build brings them back",
  ],
  safe_docker: ["Docker build cache", "No layer is in use"],

  packages: ["Packages and caches", "These need your decision"],
  caches: ["Program caches", "Usually come back on their own"],
  tools: ["Tools", "Something may stop working without them"],
  models: ["AI models", "Can be downloaded again, slowly"],
  history: ["Agent history", "A record of your conversations"],
  containers: ["Virtual machines", "May hold databases"],
  volumes: ["Docker volumes", "May hold databases"],
  images: ["Docker images", "No running container uses them"],
  stopped_containers: ["Stopped containers", "Nothing runs in them now"],
  phone_backups: ["iPhone and iPad backups", "Check that you have a newer one"],
  trash: ["Trash", "Already thrown away once"],
  mail: ["Mail and messages", "Including attachments"],
  downloads: ["Downloads", "Often no longer needed"],
  videos: ["Videos and recordings", onlyYou],
  photos: ["Photos and graphics", onlyYou],
  audio: ["Music and sound", onlyYou],
  documents: ["Documents", onlyYou],
  archives: ["Archives and installers", "May be left over from unpacking"],
  outside_git: ["Big files in projects", "Git does not keep them"],
  memory: ["Memory on the disk", "Grows when RAM runs short"],
  temporary: ["Old temporary files", "Untouched for at least 3 days"],
  worktree: ["Worktrees to check", "Something could not be confirmed"],
  project_dependencies: [
    "Dependencies and build files",
    "The project is active or has no lock file",
  ],
  personal: ["Other files and folders", onlyYou],
  orphan: ["Leftovers of programs", "Settings and data"],
  project: ["Projects set aside", "No changes for over 3 months"],
  program: ["Unused programs", "Not opened for a month or longer"],
  app_data: ["Program data", "Settings and working files"],
  system: ["System", "Parts of macOS"],

  keep_docker: ["Docker in use", "Running containers and their data"],
  keep_project: ["Projects", "Touched in the last 3 months"],
  keep_program: ["Programs", "Used in the last month"],
  keep_app_data: ["Program data", "Clean it up in their own settings"],
  keep_system: ["macOS and the rest", "Parts of the system and small files"],
  busy: ["Left alone", "In use or with unsaved work"],
};

function hold(h: Hold): string {
  switch (h.code) {
    case "in_use":
      return `In use now by ${h.by.slice(0, 3).join(", ")}${h.by.length > 3 ? " and others" : ""}`;
    case "unsaved_changes":
      return `Unsaved changes in git: ${files(h.files)}`;
    case "commits_only_here":
      return "Has commits that exist nowhere else";
    case "git_operation_in_progress":
      return "A merge, rebase or similar is in progress";
    case "locked_worktree":
      return "The worktree is locked in git";
    case "tracked_by_git":
      return "These files are part of the repository";
    case "belongs_to_program":
      return `Belongs to ${h.program.replace(/^\./, "")}`;
    case "used_lately":
      return h.days === 0 ? "Used today" : `Used ${ago(h.days)}`;
    case "until_restart":
      return "Comes back after a restart, or when you close big programs";
    case "part_of_system":
      return "Part of the system";
    case "outside_home":
      return "Outside your home folder, so it is only shown";
    case "many_small_pieces":
      return "Many small files, none of them large";
  }
}

/** `reason` is already in this language. */
function doubt(d: Doubt): string {
  switch (d.code) {
    case "cannot_be_restored":
      return "Cannot be brought back once removed";
    case "usage_not_checked":
      return "Could not check whether something uses it";
    case "not_fully_read":
      return "Some files could not be read";
    case "changed_recently":
      return d.days === 0 ? "Changed in the last 24 hours" : `Changed ${ago(d.days)}`;
    case "git_check_failed":
      return "Git did not answer properly";
    case "git_ignores_changes":
      return `Git was told to ignore changes: ${files(d.files)}`;
    case "commits_only_in_local_branch":
      return "The commits are only on this computer";
    case "files_only_here":
      return `Has ${files(d.files)} that git does not keep`;
    case "has_submodules":
      return "Has submodules, which are not checked";
    case "owner_not_found":
      return "No program found that made it";
    case "may_belong_to_program":
      return `May belong to ${d.program}`;
    case "may_belong_to_project":
      return `May be data of your project ${d.path.split("/").at(-1) ?? d.path}`;
    case "holds_repository":
      return "Has other repositories inside";
    case "may_hold_secrets":
      return `May hold keys or logins: ${files(d.files)}`;
    case "not_used_for":
      return `Last used ${ago(d.days)}`;
    case "no_sign_of_use":
      return "No sign of use";
    case "created_ago":
      return d.days === 0 ? "Created today" : `Created ${ago(d.days)}`;
    case "used_by_stopped":
      return `Needed by the stopped container ${d.containers.join(", ")}`;
    case "looks_like_database":
      return `Looks like a ${d.engine} database`;
    case "left_by_project":
      return `From the project ${d.project}`;
    case "unnamed":
      return "Named by Docker, usually for a container that is gone";
    case "copy_of_project":
      return `Another copy of the project ${d.project}`;
    case "used_around":
      return `Programs work in the folder around it: ${d.by.slice(0, 3).join(", ")}`;
    case "not_in_git":
      return "Git does not keep it";
    case "already_installed":
      return `An installer, and ${d.program} is already installed`;
    case "costly":
      return d.reason.charAt(0).toUpperCase() + d.reason.slice(1);
  }
}

export const en = {
  locale: "en-US",
  groups,
  hold,
  doubt,
  ago,

  explain: {
    worktreeOf: (project: string) => `Worktree of ${project}`,
    changedToday: "Changed today",
    changed: (days: number) => `Last changed ${ago(days)}`,
    restoredBy: (command: string) => `Comes back with ${command}`,
    restoredAlone: "Comes back on its own when needed",
    saves: (names: string, more: number) =>
      `Will save ${names}${more > 0 ? ` and ${more} more` : ""}`,
    certain: (size: string) => `Frees at least ${size}`,
  },
  refused: {
    gone: "It is gone or has changed since the scan",
    usedMeanwhile: "Something started using it, so it was put back",
    binTooSmall: "It does not fit in the Recycle Bin, so it stayed",
    unexpectedPlace: "Not a plain folder inside your home folder",
    failed: (message: string) => `Error: ${message}`,
  },
  failed: {
    title: "Something went wrong",
    busy: "Another scan or removal is still running.",
    outdated: "This list is out of date. Scan the disk again.",
  },
  notes: {
    putBack: (name: string) => `Interrupted removal: ${name} is back in its place.`,
    done: (name: string) => `Interrupted removal: ${name} is now fully removed.`,
    trashed: (name: string) => `Interrupted removal: ${name} is in the Trash.`,
    waiting: (name: string) => `Interrupted removal: ${name} needs one more try.`,
    dockerSilent: "Docker does not answer, so it is not counted.",
    dockerRemote: "Docker runs on another computer, so it is skipped.",
    deadWorktrees: (n: number) =>
      `Git remembers ${things(n, "deleted worktree")}. Tidy up with git worktree prune.`,
  },

  scanAgain: "Scan again",
  lightLook: "Switch to light",
  darkLook: "Switch to dark",
  language: "Language",
  live: {
    start: "",
    scan: "Scanning",
    ready: "Scan finished",
    sort: "One by one",
    confirm: "Confirm removal",
    clean: "Removing",
    done: "Finished",
    failed: "An error occurred",
  },
  ring: {
    free: "GB free",
    seen: "GB scanned",
    trash: (unit: string) => `${unit} for the Trash`,
    inTrash: (unit: string) => `${unit} in the Trash`,
    certain: (unit: string) => `${unit} sure to come back`,
    possible: (unit: string) => `${unit} can come back`,
  },
  disk: {
    size: "Disk",
    used: "Used",
    free: "Free",
    after: "Free afterwards",
    gained: "Got back",
    atLeast: (size: string) => `at least ${size}`,
    about: (size: string) => `about ${size}`,
    trash: (size: string) => `${size} of this comes back when you empty the Trash.`,
  },
  start: {
    title: "Let’s see what takes up space",
    text: "Just looking at first. Nothing goes without your say.",
    scan: "Scan the disk",
  },
  scan: {
    title: "Looking for what can go",
    files: (n: string) => `Files checked: ${n}`,
    steps: {
      walking: "Going through folders",
      checking: "Asking git, Docker and running programs",
      measuring: "Measuring what will surely come back",
    },
  },
  list: {
    safe: "You can remove",
    decide: "You decide",
    keep: "Stays",
    accessTitle: "Mail, trash and some data are hidden",
    accessText: "Turn on Free Space in the list to count them.",
    accessButton: "Give access",
    sort: "One by one",
    bySize: "By size",
    select: (name: string) => `Select: ${name}`,
    reveal: (name: string) => `Show in Finder: ${name}`,
  },
  ready: {
    title: "The blue part can go",
    empty: "Choose what to remove",
    text: "Everything selected can be restored.",
    withTrash: (size: string) => `What you added goes to the Trash (${size}).`,
    withDocker: (size: string) => `Docker deletes its part for good (${size}).`,
    rest: "What was selected at the start can be restored.",
    shared: (size: string) => `It takes up ${size}, but shares some of that with other files.`,
    free: (size: string) => `Free up ${size}`,
    nothing: "Select something in the list",
  },
  confirm: {
    title: (n: number) => `Remove ${items(n)}?`,
    text: (taken: string, certain: string) =>
      `They take up ${taken}, and at least ${certain} will come back. This is permanent and skips the trash.`,
    savingTitle: "Files that cannot be recreated are saved first.",
    saving: (names: string) =>
      `For example .env and media. They will wait in a separate folder, from: ${names}.`,
    again: "Each folder is checked once more right before removal. You can stop at any time.",
    go: "Remove now",
    back: "Back",
  },
  deck: {
    title: "Keep it or not?",
    over: "That was the last one",
    progress: (at: number, all: number) => `${at} of ${all}`,
    none: "Nothing picked for the Trash yet.",
    picked: (n: number, size: string) => `${items(n)} for the Trash, ${size}.`,
    trash: "Trash",
    keep: "Keep",
    look: "Show in Finder",
    undo: "Undo",
    list: "Back to the list",
    finishNone: "Finish",
    finish: (size: string) => `Finish, ${size}`,
  },
  confirmTrash: {
    title: (n: number) => `Move ${items(n)} to the Trash?`,
    part: (n: number) => `${items(n)} for the Trash.`,
    text: (size: string) => `That is ${size}. The space comes back when you empty the Trash.`,
    again: "Anything in use or changed since the scan stays where it is.",
    go: "Move to the Trash",
    goBoth: "Move and remove",
    also: (n: number, taken: string, certain: string) =>
      `Also removes ${items(n)} for good. They can be restored and take up ${taken}; at least ${certain} comes back.`,
  },
  confirmDocker: {
    title: (n: number) => `${items(n)} from Docker, with no way back`,
    text: (size: string) =>
      `That is ${size}. Docker has no Trash, so data in volumes is lost for good. On a Mac the space may come back with a delay.`,
    sure: "I do not need this data any more",
  },
  clean: {
    trashing: "Moving to the Trash",
    moving: (name: string) => `Checking and moving: ${name}`,
    title: "Freeing up space",
    stopping: "Stopping",
    finishing: "Finishing the current folder. The rest stays.",
    current: (name: string) => `Checking and removing: ${name}`,
    comparing: "Comparing free space before and after",
    stop: "Stop",
    progress: (done: number, all: number) => `${done} of ${all}`,
  },
  done: {
    nothing: "Nothing was removed",
    stopped: "Stopped.",
    title: "Done.",
    gained: (size: string) => `You have ${size} more`,
    removed: (n: number, free: string) => `Removed: ${items(n)}. Free space: ${free}.`,
    trashed: (n: number, size: string) =>
      `${items(n)} in the Trash, ${size}. Empty it to get the space back, or put things back from there.`,
    openTrash: "Open the Trash",
    unfinished: "Some files resist and will be tried again at the next scan.",
    refused: "Left in place:",
    showKept: "Show saved files",
  },
};

export type Words = typeof en;
