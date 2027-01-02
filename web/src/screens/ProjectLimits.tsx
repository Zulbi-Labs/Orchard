import * as paths from "../api/paths.ts";
import type { Project, ProjectLimits, SetProjectLimit } from "../api/types.ts";
import { Button } from "../components/button.tsx";
import { Input } from "../components/input.tsx";
import { Group, Setting } from "../components/setting.tsx";
import { Inert } from "../text/Text.tsx";
import { toSettings } from "../ui/groups.ts";
import { Act, More, Place } from "../ui/parts.tsx";
import { useShown } from "../ui/shown.ts";
import { useChange } from "../ui/use.ts";
import { tokenCount } from "../ui/words.ts";
import { usePreference } from "./Preference.tsx";

const empty: ProjectLimits = { running: [], ended: 0, used: "0", readings: [] };

export function Limits({ project }: { project: Project }) {
  const limits = project.limits ?? empty;
  return (
    <Group id="limits" name="Limits">
      <Limit project={project} field="tasks" label="Tasks at once" />
      <Limit project={project} field="tokens" label="Token limit" />
      <Usage project={project} limits={limits} />
    </Group>
  );
}

function Limit({ project, field, label }: { project: Project; field: "tasks" | "tokens"; label: string }) {
  const number = (value: string) => value === "No limit" ? 0 : Number(value);
  const saved = usePreference<string>(project, field, {
    path: "limits",
    read: (one) => one.limits?.[field] === 0 ? "No limit" : one.limits?.[field]?.toString() ?? "",
    apply: (one, value) => ({ ...one, limits: { ...(one.limits ?? empty), [field]: number(value) } }),
    body: (value, was) => ({ field, value: number(value), ...(was && { was: number(was) }) }),
    describe: (text) => text || "Not set",
    invalid: (text) => text === "No limit" || /^[1-9]\d*$/.test(text) && Number.isSafeInteger(Number(text)) ? undefined : "Enter a whole number or choose No limit.",
  });
  const unlimited = saved.value === "No limit";
  return (
    <Setting id={field + "-limit"} name={<>{label}{saved.progress}</>} end={
      <div className="flex flex-wrap items-center gap-2">
        <Input className="w-36" aria-label={label} inputMode="numeric" placeholder={unlimited ? "No limit" : "Not set"}
          value={unlimited ? "" : saved.value} onBlur={saved.flush}
          onChange={(event) => saved.edit(event.target.value, 450)} />
        <Button variant={unlimited ? "default" : "outline"} size="sm" aria-pressed={unlimited} className="touch:min-h-touch" onClick={() => saved.edit("No limit")}>No limit</Button>
      </div>
    }>
      {saved.status}
      {field === "tokens" && <p>Stops automatic starts. You can still start. Runs can go over.</p>}
    </Setting>
  );
}

function Usage({ project, limits }: { project: Project; limits: ProjectLimits }) {
  const { used, ended, readings, charge, review, tokens } = limits;
  const change = useChange("review-usage");
  const shown = useShown({ review, tokens }, { review: "which runs reported tokens", tokens: "the token limit" });
  const total = tokenCount(used);
  return (
    <Setting id="usage" name="Tokens used" end={<span>{readings.length ? "Unknown" : total}{charge !== undefined && <> · ${charge} reported</>}</span>}>
      {readings.length > 0 && (
        <More title={`${total} tokens from ${readings.filter((one) => one.tokens !== undefined).length} of ${ended} ${ended === 1 ? "run" : "runs"}`}>
          {() => <>
            <ul>{readings.map((run) => <li key={run.phaseId + "/" + run.generation}>
              {run.title && <><Inert text={run.title} /> · </>}<Inert text={run.name} /> · Run {run.generation} · {run.tokens === undefined ? "Unknown" : tokenCount(run.tokens)}
            </li>)}</ul>
            {review !== undefined && <Act change={change} shown={shown} onAct={({ review, tokens }) => {
              if (review !== undefined && tokens !== undefined) void change.send<Project, SetProjectLimit>(paths.project(project.id) + "/limits",
                { field: "review", value: review, was: tokens }, { say: "Missing totals reviewed", focus: "usage" });
            }}>Allow starts with these totals missing</Act>}
            <Place id={change.place} />
          </>}
        </More>
      )}
    </Setting>
  );
}

export function fullFor(project: Project | undefined, task: string) {
  const limits = project?.limits;
  return limits?.full && !limits.running.includes(task) ? limits.full : undefined;
}

export function ChangeLimit({ projectId }: { projectId: string }) {
  return <a href={toSettings(projectId, "work", "limits")}>Change limit</a>;
}

export function ProjectWait({ project, task }: { project: Project | undefined; task?: string }) {
  const full = task !== undefined && fullFor(project, task);
  const why = [full, project?.limits?.warning].filter(Boolean).join(" · ");
  if (!project || !why) return null;
  return <p className="note"><Inert text={why} /> · <ChangeLimit projectId={project.id} /></p>;
}
