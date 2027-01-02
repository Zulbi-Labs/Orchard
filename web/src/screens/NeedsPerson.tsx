import { useState } from "react";
import * as paths from "../api/paths.ts";
import type { Read } from "../api/host.ts";
import type { AlwaysNeedsPerson, KeptForPerson, NeedsNoPerson, NeedsPerson, WouldGoOn } from "../api/types.ts";
import { Button } from "../components/button.tsx";
import { Tick } from "../components/choice.tsx";
import { Segmented } from "../components/segmented.tsx";
import { Group, Setting } from "../components/setting.tsx";
import { Inert } from "../text/Text.tsx";
import { toSettings } from "../ui/groups.ts";
import { Act, Place, Wait, When } from "../ui/parts.tsx";
import { href } from "../ui/route.ts";
import { useShown, type Shown } from "../ui/shown.ts";
import { focusOn, useChange, useRead, useStatus } from "../ui/use.ts";

/** Where the owner says that something always needs a person. */
export type At = { space: true } | { project: string } | { initiative: string };

export const NEEDS_PERSON = "Always needs a person";

const idOf = (action: string) => `needs-person-${action}`;

/** The setting itself, to change it there. */
const toKept = ({ level, id, action }: KeptForPerson): string =>
  level === "project" && id !== undefined ? toSettings(id, "person", idOf(action))
  : level === "initiative" && id !== undefined ? href(["initiatives", id, "change"], { at: idOf(action) })
  : href(["settings", "person"], { at: idOf(action) });

/** Why something rests or waits, in the Host's words. If a setting keeps it for a person, the way there stands with it. */
export function Why({ text, kept }: { text: string; kept: KeptForPerson[] | undefined }) {
  const by = kept?.find(({ says, level }) => level !== "task" && level !== "workflow" && text.includes(says));
  return <><Inert text={text} />{by && <> <a className="text-primary touch:inline-flex touch:min-h-touch touch:items-center" href={toKept(by)}>Change this setting</a></>}</>;
}

const pathOf = (at: At): Read<NeedsPerson[]> => ("project" in at ? paths.read.needsPersonInProject(at.project) : "initiative" in at ? paths.read.needsPersonInInitiative(at.initiative) : paths.read.needsPerson);

const SAYS = "These actions need your tap. Agents already at work can finish.";

/** The same group for the space, a project and an initiative. `named` says that something above it shows its name already. */
export function NeedsPersonGroup({ at, named = false }: { at: At; named?: boolean }) {
  return (
    <div className="grid grid-cols-[minmax(0,1fr)] gap-3">
      <p>{SAYS}</p>
      <Group id="needs-person" name={NEEDS_PERSON} named={named}>
        <Wait of={useRead(pathOf(at))} what="what always needs a person">
          {(all) => all.map((one) => <OneAction key={one.action} at={at} of={one} />)}
        </Wait>
      </Group>
      <p>Turning a flag off after a crossed limit always works by itself.</p>
      <p>For bots that merge on a comment, also turn on “Answer on a pull request”. For custom artifact types, turn on “Change anything else outside Orchard”.</p>
    </div>
  );
}

const WIDER = { task: "On for this task.", workflow: "On for this workflow.", space: "On for the whole space.", project: "On for the whole project.", initiative: "On for the initiative." };
const SWITCH = { off: "Off", on: "On" };

function OneAction({ at, of: { action, title, here, above } }: { at: At; of: NeedsPerson }) {
  const id = idOf(action);
  const path = pathOf(at);
  const change = useChange(id);
  const { online } = useStatus();
  const [ending, end] = useState(false);
  if (ending && !here) end(false);
  // This only takes away, so nothing on screen has to be right for it. The other way goes through `Act`.
  const keep = () => {
    if (online && !change.busy) void change.send<NeedsPerson[], AlwaysNeedsPerson>(path, { action }, { say: `${title}: always needs a person`, shows: path });
  };
  return (
    <Setting id={id} name={<>{title}
      {above ? <> · {WIDER[above.level]} {above.level !== "workflow" && above.level !== "task" && <a className="text-primary touch:inline-flex touch:min-h-touch touch:items-center" href={toKept(above)}>Change it there</a>}{here && " It is on here too."}</>
        : here && <> · You turned this on <When at={here.at} />.</>}
    </>} end={(!above || here) && (
      <Segmented aria-label={`${title}: ${NEEDS_PERSON.toLowerCase()}`} options={SWITCH} value={here ? "on" : "off"} onValueChange={(to) => {
        if (to === "on") return keep();
        end(true);
        focusOn(`${id}-end`);
      }} />
    )}>
      <Place id={id} />
      <Place id={change.place} />
      {ending && here && <Ends at={at} id={id} title={title} number={here.number} above={above !== undefined} close={() => { end(false); focusOn(id); }} />}
    </Setting>
  );
}

/** Before the owner takes it back: what would go on by itself then, and which of it may. */
function Ends({ at, id, title, number, above, close }: { at: At; id: string; title: string; number: number; above: boolean; close: () => void }) {
  const read = useRead(paths.read.goesOnWithout(number));
  const change = useChange(id);
  const shown = useShown(read.value && { number, then: read.value }, { number: "this setting", then: "what would go on by itself" });
  const path = pathOf(at);
  return (
    <div className="grid grid-cols-[minmax(0,1fr)] justify-items-start gap-3 pb-2">
      <p id={`${id}-end`} tabIndex={-1} className="text-sm">{above ? "It stays on through the wider setting." : "Only what you already allowed can go on."}</p>
      <Wait of={read} what="what would go on">{(then) => <Choose key={shown.round} {...{ then, shown, title, change, close }} send={(was, lets) =>
        void change.send<NeedsPerson[], NeedsNoPerson>(`${path}/end`, { number: was.number, shown: was.then.map(sent), lets: lets.map(sent) }, { say: `${title}: no person needed any more`, shows: path, focus: id })} />}</Wait>
    </div>
  );
}

const sent = ({ id, about }: WouldGoOn) => ({ id, about });

interface Was { number: number; then: WouldGoOn[] }

function Choose({ then, shown, title, change, close, send }: { then: WouldGoOn[]; shown: Shown<Was>; title: string; change: ReturnType<typeof useChange>; close: () => void; send: (was: Was, lets: WouldGoOn[]) => void }) {
  const [lets, choose] = useState<ReadonlySet<string>>(new Set());
  const free = then.filter((one) => !one.asksAgain);
  const all = lets.size === free.length;
  return (
    <>
      {then.filter((one) => one.asksAgain).map((one) => (
        <p key={one.taskId}><a className="text-primary" href={href(["tasks", one.taskId])}><Inert text={one.title} /></a> · <Inert text={one.says} /></p>
      ))}
      {free.length > 0 && (
        <fieldset className="w-full">
          <legend className="text-sm font-semibold">{free.length === 1 ? "This waits only for that. Shall it go on?" : "These wait only for that. Which of them go on?"}</legend>
          <ul className="list-none">
            {free.map((one) => (
              <li key={`${one.id} ${one.about}`} className="flex flex-wrap items-center gap-x-2">
                <Tick checked={lets.has(one.id)} disabled={shown.changed.length > 0} onTick={(yes) => choose((was) => { const now = new Set(was); if (yes) now.add(one.id); else now.delete(one.id); return now; })}>
                  <Inert text={one.says} />
                </Tick>
                <a className="text-sm text-primary touch:inline-flex touch:min-h-touch touch:items-center" href={href(["tasks", one.taskId])}><Inert text={one.title} /></a>
              </li>
            ))}
          </ul>
          {!all && <p className="text-sm text-muted-foreground">What you leave out waits for your tap.</p>}
        </fieldset>
      )}
      <div className="flex flex-wrap items-start gap-2">
        <Act size="sm" change={change} shown={shown} second={false} onAct={(was) => send(was, was.then.filter((one) => !one.asksAgain && lets.has(one.id)))}>
          {lets.size === 0 ? "Turn it off" : `Turn it off and let ${lets.size === 1 ? "one" : lets.size} go on`}<span className="sr-only">: {title}</span>
        </Act>
        <Button variant="ghost" size="sm" className="touch:min-h-touch" onClick={close}>Keep it on</Button>
      </div>
    </>
  );
}
