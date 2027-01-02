import { useEffect, useState } from "react";
import { same } from "../api/host.ts";
import * as paths from "../api/paths.ts";
import type { Project, RenameProject, SetAgent, SetIdentity, SetProjectLimit } from "../api/types.ts";
import { Button } from "../components/button.tsx";
import { Inert } from "../text/Text.tsx";
import { useDraft, useHost, useStatus } from "../ui/use.ts";

type Request = Omit<RenameProject, "requestId"> | Omit<SetIdentity, "requestId"> | Omit<SetAgent, "requestId"> | Omit<SetProjectLimit, "requestId">;
interface Field<T> {
  read: (project: Project) => T;
  apply: (project: Project, value: T) => Project;
  path: "name" | "identity" | "agent" | "limits";
  body: (value: T, was: T) => Request;
  describe: (value: T) => string;
  invalid?: (value: T) => string | undefined;
  clean?: (value: T) => T;
  equal?: (a: T, b: T) => boolean;
}
interface Edit<T> {
  value: T;
  was: T;
  sent?: { value: T };
  error?: string;
  replaced?: true;
}

// A timer belongs to an edit, not the screen. After reload a draft has no timer:
// read the project first and leave an unconfirmed write for an explicit retry.
const pending = new WeakSet<object>();
const waiting = new WeakMap<object, () => void>();
export const preference = (project: string, field: string) => `preference ${project} ${field}`;

export function usePreference<T>(project: Project, field: string, spec: Field<T>) {
  const host = useHost();
  const { online } = useStatus();
  const key = preference(project.id, field);
  const [draft, set] = useDraft<Edit<T>>(key);
  const saved = spec.read(project);
  const clean = spec.clean ?? ((value: T) => value);
  const equal = spec.equal ?? same;
  const value = draft ? draft.value : saved;
  const invalid = spec.invalid?.(value);
  const busy = draft && pending.has(draft);
  const received = draft && online && !busy && !invalid && equal(clean(value), saved);
  const reconciled = draft?.sent && !busy && equal(saved, draft.sent.value);
  const conflict = draft && !busy && !received && !reconciled && (draft.replaced || !equal(saved, draft.was));
  useEffect(() => {
    if (received) {
      host.dropDraft(key, draft);
      host.forget(key);
    }
  }, [host, key, draft, received]);

  function schedule(edit: Edit<T>, delay: number) {
    if (spec.invalid?.(edit.value) || !host.status().online) return set(edit);
    pending.add(edit);
    set(edit);
    const hide = () => { if (document.hidden) void send(); };
    const send = async () => {
      clearTimeout(timer);
      document.removeEventListener("visibilitychange", hide);
      waiting.delete(edit);
      if (host.draft(key) !== edit) return;
      const sent = { value: clean(edit.value) };
      const latestRead = host.peek(paths.read.projects).value?.find((one) => one.id === project.id);
      if (latestRead && !equal(spec.read(latestRead), edit.was)) {
        set({ ...edit });
        return;
      }
      const sending = { ...edit, sent };
      pending.add(sending);
      set(sending);
      const outcome = await host.change<Project, RenameProject | SetIdentity | SetAgent | SetProjectLimit>(
        paths.project(project.id) + "/" + spec.path, spec.body(sent.value, edit.was), undefined, key,
      );
      // Never install an old whole-project response over newer reads or another field.
      if (outcome.kind === "done" || outcome.kind === "refused") await host.again(paths.read.projects);
      const latest = host.draft<Edit<T>>(key);
      if (!latest || latest.sent !== sent) return;
      // A failed refresh leaves the pre-save project in the cache. The reply is newer.
      const current = host.status().online && !host.look(paths.read.projects)
        ? host.peek(paths.read.projects).value?.find((one) => one.id === project.id) : undefined;
      // A repeated request returns the project as it stands now, even if another window undid this edit.
      const actual = current ?? (outcome.kind === "done" ? outcome.value : undefined);
      if (!current && outcome.kind === "done") {
        const answered = spec.read(outcome.value);
        host.renew(paths.read.projects, (all) => all.map((one) => one.id === project.id ? spec.apply(one, answered) : one));
      }
      const confirmed = actual && equal(spec.read(actual), sent.value);
      const was = confirmed ? spec.read(actual) : edit.was;
      if (outcome.kind === "done" && !confirmed) {
        set({ was, value: latest.value, replaced: true });
      } else if (confirmed && (latest === sending || equal(clean(latest.value), was))) {
        host.forget(key);
        set(undefined);
      } else if (latest !== sending && (confirmed || outcome.kind === "refused")) {
        schedule({ was, value: latest.value }, delay);
      } else {
        set({ was, value: latest.value, ...(outcome.kind === "unknown" && { sent }), error: outcome.kind === "refused" ? outcome.refusal.message : "Could not confirm the change." });
      }
    };
    const timer = setTimeout(send, delay);
    waiting.set(edit, send);
    document.addEventListener("visibilitychange", hide);
    if (document.hidden) void send();
  }

  function edit(next: T, delay = 0) {
    const current = host.draft<Edit<T>>(key);
    // Until the next read, the cached value can predate our own lost answer.
    if (current?.sent && (pending.has(current) || !host.status().online)) {
      const queued = { ...current, value: next };
      if (pending.has(current)) pending.add(queued);
      set(queued);
    } else if (equal(next, saved)) {
      remember(undefined);
      host.forget(key);
      set(undefined);
    } else {
      schedule({ was: current && !reconciled ? current.was : saved, value: next }, delay);
    }
  }

  const [edited, remember] = useState<string>();
  useEffect(() => {
    if (draft) return remember(key);
    if (edited !== key) return;
    const timer = setTimeout(() => remember(undefined), 1800);
    return () => clearTimeout(timer);
  }, [draft, key, edited]);
  const progress = <span role="status" aria-live="polite" className="absolute ml-2 text-sm font-normal text-muted-foreground">
    {draft ? busy && online && !invalid ? "Saving…" : "" : edited === key ? "Saved" : ""}
  </span>;
  const status = draft && !received && (invalid || !online || !busy) && <div role="status" className="flex flex-wrap items-center gap-2 text-sm text-muted-foreground">
    {invalid ? invalid : !online ? "Offline. Not saved." : conflict ? <>
      <span>Saved elsewhere: <Inert text={spec.describe(saved)} /></span>
      <span>Yours: <Inert text={spec.describe(value)} /></span>
      <Button size="sm" variant="outline" onClick={() => schedule({ was: saved, value }, 0)}>Keep mine</Button>
      <Button size="sm" variant="outline" onClick={() => edit(saved)}>Use saved</Button>
    </> : <>
      <Inert text={draft.error ?? "Not saved."} />
      <Button size="sm" variant="outline" onClick={() => schedule({ was: reconciled ? saved : draft.was, value }, 0)}>Retry</Button>
    </>}
  </div>;
  const flush = () => {
    const current = host.draft<Edit<T>>(key);
    if (current) waiting.get(current)?.();
  };
  return { value, edit, flush, progress, status, written: !!draft && !received };
}
