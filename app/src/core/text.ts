import type { Words } from "./i18n/en";
import type { Failure, Item, Reason, ScanResult, Verdict } from "./schema";

/** Everything the window says, in one language. */
export type Texts = ReturnType<typeof texts>;

/** `names` translates what the rules call things; keys are English. */
export function texts(words: Words, names: Readonly<Record<string, string>>) {
  const number = new Intl.NumberFormat(words.locale);
  const millions = new Intl.NumberFormat(words.locale, {
    notation: "compact",
    minimumFractionDigits: 2,
    maximumFractionDigits: 2,
  });
  const oneDigit = new Intl.NumberFormat(words.locale, {
    minimumFractionDigits: 1,
    maximumFractionDigits: 1,
  });

  const translate = (text: string) => (Object.hasOwn(names, text) ? names[text] : undefined);

  /** Decimal gigabytes, as in Finder. */
  const gigabytes = (bytes: number) => oneDigit.format(bytes / 1e9);

  const size = (bytes: number) => {
    if (bytes < 1e6) return `${Math.floor(bytes / 1e3)}\u00a0kB`;
    // 999.6 MB would round to "1000 MB".
    if (bytes < 999.5e6) return `${Math.round(bytes / 1e6)}\u00a0MB`;
    return `${gigabytes(bytes)}\u00a0GB`;
  };

  const count = (n: number) => (n >= 1e6 ? millions : number).format(n);

  /** Folders and programs keep their own names, whatever these are. */
  const name = (item: Item) => {
    if (!["known", "docker", "system"].includes(item.kind)) return item.name;
    const id = item.name.match(/^volume (.+)$/)?.[1];
    const volume = translate("volume");
    if (item.topic === "volumes" && id && volume) return `${volume} ${id}`;
    return translate(item.name) ?? item.name;
  };

  const reasons = (verdict: Verdict): string[] => {
    switch (verdict.verdict) {
      case "safe":
        return [];
      case "decide":
        return verdict.doubts.map((d) =>
          words.doubt(d.code === "costly" ? { ...d, reason: translate(d.reason) ?? d.reason } : d),
        );
      case "keep":
        return verdict.holds.map(words.hold);
    }
  };

  /** `now` in milliseconds. */
  const explain = (item: Item, now = Date.now()): string => {
    const about = explainVerdict(item, now);
    if (item.worktree_of === null) return about;
    return `${words.explain.worktreeOf(item.worktree_of)}. ${about}`;
  };

  const explainVerdict = (item: Item, now: number): string => {
    const say = words.explain;
    if (item.kind === "personal" && item.verdict === "decide" && item.modified !== null) {
      const days = Math.max(0, Math.floor((now / 1000 - item.modified) / 86_400));
      // The date is said already.
      const dated = { ...item, doubts: item.doubts.filter((d) => d.code !== "changed_recently") };
      return [days === 0 ? say.changedToday : say.changed(days), ...reasons(dated)].join(". ");
    }
    const { restore } = item.evidence;
    if (item.verdict !== "safe") {
      const parts = reasons(item);
      // The way back is what a decision about code depends on.
      const code = item.kind === "project" || item.kind === "project_dependencies";
      if (item.verdict === "decide" && code && restore.how === "command") {
        parts.push(say.restoredBy(restore.command));
      }
      return parts.join(". ");
    }
    const parts = [restore.how === "command" ? say.restoredBy(restore.command) : say.restoredAlone];
    if (item.save_first.length > 0) {
      parts.push(say.saves(item.save_first.slice(0, 2).join(", "), item.save_first.length - 2));
    }
    if (item.exclusive !== null && item.exclusive < item.allocated * 0.9) {
      parts.push(say.certain(size(item.exclusive)));
    }
    return parts.join(". ");
  };

  const refused = (reason: Reason): string => {
    switch (reason.code) {
      case "gone":
        return words.refused.gone;
      case "no_longer_safe":
        return reasons(reason).join(". ");
      case "used_meanwhile":
        return words.refused.usedMeanwhile;
      case "unexpected_place":
        return words.refused.unexpectedPlace;
      case "bin_too_small":
        return words.refused.binTooSmall;
      case "failed":
        return words.refused.failed(reason.message);
    }
  };

  const failed = (failure: Failure): string => {
    switch (failure.code) {
      case "busy":
        return words.failed.busy;
      case "outdated":
        return words.failed.outdated;
      case "other":
        return failure.message;
    }
  };

  /** What the scan did not cover or settled on its own. */
  const notes = (result: ScanResult): string[] => {
    const say = words.notes;
    const all = result.recovered.map(({ name, stage }) => {
      const shown = translate(name) ?? name;
      if (stage === "trashed") return say.trashed(shown);
      if (stage === "put_back") return say.putBack(shown);
      return stage === "done" ? say.done(shown) : say.waiting(shown);
    });
    if (result.docker === "not_running") all.push(say.dockerSilent);
    if (result.docker === "remote") all.push(say.dockerRemote);
    const dead = result.dead_worktrees.reduce((sum, d) => sum + d.missing.length, 0);
    if (dead > 0) all.push(say.deadWorktrees(dead));
    return all;
  };

  return { words, gigabytes, size, count, name, explain, refused, failed, notes };
}
