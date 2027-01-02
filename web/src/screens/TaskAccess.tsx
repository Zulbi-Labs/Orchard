import { useState } from "react";
import * as paths from "../api/paths.ts";
import type { AccessResult, AllowEarlier, Artifact, ArtifactLink, EarlierPublication, SetTaskAccess, Task } from "../api/types.ts";
import { Tick } from "../components/choice.tsx";
import { cardVariants } from "../components/card.tsx";
import { Inert } from "../text/Text.tsx";
import { Act } from "../ui/parts.tsx";
import { href } from "../ui/route.ts";
import { useShown } from "../ui/shown.ts";
import { artifactPanel } from "../ui/tabs.ts";
import { useChange } from "../ui/use.ts";

const words = { comment: "Comment", change: "Change" };

function BotNotice() {
  return <p className="basis-full text-sm text-muted-foreground">A comment can also start a bot that listens to it.</p>;
}

export function Permission({ artifact, link, action }: { artifact: Artifact; link: ArtifactLink; action: keyof typeof words }) {
  const save = useChange();
  const on = link.access?.[action];
  const shown = useShown(link.access && on !== undefined ? { id: link.id, number: link.number, shown: link.access.shown, action, allow: !on } : undefined,
    { id: "the link", number: "this permission", shown: "the task or its rules", action: "this action", allow: "this permission" });
  if (on === undefined) return null;
  return (
    <>
      <Act change={save} shown={shown} checked={on} onAct={({ id, ...body }) => void save.send<Artifact, SetTaskAccess>(`${paths.link(id)}/access`, body, {
        shows: paths.read.artifact(artifact.id),
        say: body.allow ? `${words[body.action]} is on for this task` : `${words[body.action]} is off for this task`,
      })}>
        {words[action]}
      </Act>
      {action === "comment" && <BotNotice />}
    </>
  );
}

export function TaskPermissions({ artifact, link }: { artifact: Artifact; link: ArtifactLink }) {
  return (
    <section aria-label="Access for this task" className="flex flex-wrap items-center gap-x-4">
      <h3 className="basis-full text-sm font-semibold sm:basis-auto">For this task</h3>
      <Permission artifact={artifact} link={link} action="comment" />
      <Permission artifact={artifact} link={link} action="change" />
    </section>
  );
}

export function PublishedBefore({ links }: { links: EarlierPublication[] }) {
  const save = useChange();
  const [leftOut, setLeftOut] = useState<string[]>([]);
  const choices = links.map((link) => ({ ...link, allow: !leftOut.includes(link.linkId) }));
  const any = choices.some((one) => one.allow);
  const shown = useShown({ links, choices }, { links: "the pull requests or their rules", choices: () => undefined });
  return (
    <section aria-labelledby="before-update" className={cardVariants({ tone: "needs" })}>
      <h3 id="before-update" className="font-semibold">Let these go on by themselves as before?</h3>
      <p className="text-sm text-muted-foreground">Published for these tasks before the update</p>
      {choices.some((choice) => choice.comment) && <BotNotice />}
      {choices.map(({ linkId, taskId, artifactId, task, title, comment, change, allow }) => (
        <div className="flex flex-wrap items-center gap-x-3" key={linkId}>
          <Tick checked={allow} disabled={save.busy || shown.changed.length > 0} onTick={(yes) => setLeftOut((all) => yes ? all.filter((id) => id !== linkId) : [...all, linkId])}>
            <Inert text={task} />
          </Tick>
          <a href={href(["tasks", taskId], { panel: artifactPanel(taskId, artifactId) })}><Inert text={title} /></a>
          <span className="basis-full text-sm text-muted-foreground sm:basis-auto">{[comment && words.comment, change && words.change].filter(Boolean).join(", ")}</span>
        </div>
      ))}
      <Act change={save} shown={shown} look="go" onAct={(was) => {
        const picked = was.choices.map(({ linkId, shown, allow }) => ({ linkId, shown, allow }));
        void save.send<AccessResult, AllowEarlier>(paths.earlier, { links: picked }, {
          say: ({ skipped }) => skipped.length === 0 ? (any ? "The rules can continue for your selection" : "All permissions stayed off") : `Changed or closed, left out: ${was.links.filter(({ linkId }) => skipped.includes(linkId)).map(({ title }) => title).join(", ")}`,
        });
      }}>{any ? "Let them go on" : "Leave them off"}</Act>
    </section>
  );
}

/** A previous choice is a suggestion until the owner approves this exact work. */
export function useApprovalLinks(task: Task) {
  const [ticked, setTicked] = useState<Record<string, Partial<Record<keyof typeof words, string | false>>>>({});
  const proposals = task.artifacts.flatMap(({ artifact, linkId, proposal }) =>
    proposal ? [{ title: artifact.title, address: artifact.theirs, linkId, ...proposal }] : []);
  const access = proposals.map(({ linkId, shown, comment, change }) => {
    const picks = ticked[linkId];
    return {
      linkId, shown,
      ...(comment !== undefined && { comment: picks?.comment === false ? false : picks?.comment === shown || comment }),
      ...(change !== undefined && { change: picks?.change === false ? false : picks?.change === shown || change }),
    };
  });
  const lines = proposals.map(({ title, address, linkId, shown }, i) => (
    <fieldset key={linkId} className="flex flex-wrap items-center gap-x-4">
      <legend className="font-semibold"><Inert text={title} /> <span className="font-normal"><Inert text={address} /></span></legend>
      <span className="basis-full text-sm sm:basis-auto">May do here by itself</span>
      {(["comment", "change"] as const).map((action) => {
        const on = access[i]![action];
        return on === undefined ? null : (
          <Tick key={action} checked={on} onTick={(yes) => setTicked((was) => ({ ...was, [linkId]: { ...was[linkId], [action]: yes && shown } }))}>
            {words[action]}
          </Tick>
        );
      })}
      {access[i]!.comment !== undefined && <BotNotice />}
    </fieldset>
  ));
  return { lines, facts: { proposals, access }, names: { proposals: "the links or their permissions", access: () => undefined } };
}
