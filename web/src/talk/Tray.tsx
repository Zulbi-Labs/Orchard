import { useId } from "react";
import type { Account, InterruptWith, InterruptWithNote, Run } from "../api/types.ts";
import { Bolt } from "../components/icons.tsx";
import { designChanged } from "../screens/facts.ts";
import { WithChips } from "../screens/Chip.tsx";
import { Act } from "../ui/parts.tsx";
import { useShown } from "../ui/shown.ts";
import { useChange } from "../ui/use.ts";
import { GOES_ON_SOON } from "../ui/words.ts";
import type { Line, Partner } from "./Conversation.tsx";
import { Became, idOf, LateWording, OwnWords, Reword, type Rewords, useIsLate } from "./Own.tsx";
import { Time } from "./Time.tsx";

// What the owner wrote and no agent has read. It stands right above the field, where nothing that the agent says or does can
// push it away, until an agent has it. Then it stands in the conversation. Nothing in here is ever sent by itself.

/** `all` are the messages that the page knows, and `waiting` those of them that wait. */
export function Tray({ to, all, waiting, account }: { to: Pick<Partner, "atWork" | "run"> & { rewords: Rewords }; all: Line[]; waiting: Line[]; account: Account | undefined }) {
  const id = useId();
  const { rewords, atWork, run } = to;
  const isLate = useIsLate(rewords, all);
  return (waiting.length > 0 || isLate) && (
    <WithChips><section data-slot="tray" id={id} tabIndex={-1} aria-label="Not read yet" className="grid max-h-[32dvh] grid-cols-[minmax(0,1fr)] divide-y divide-border overflow-y-auto rounded-lg border border-input bg-muted px-3 outline-none">
      {waiting.map((one) => (
        <div key={idOf(one)} role="group" aria-label="You" className="grid grid-cols-[minmax(0,1fr)] gap-1.5 py-2.5">
          <OwnWords message={one} />
          <div className="flex flex-wrap items-start justify-between gap-x-3 gap-y-1.5">
            <p className="py-1 text-sm text-muted-foreground">{one.fate ? <Became fate={one.fate} written={one.at} run={run} atWork={atWork} over={rewords.over} /> : atWork ? "Waits in line" : "Not read yet"} · <Time at={one.at} /></p>
            {one.fate && (
              <Reword message={one.id ?? `${one.n}`} first={one.first} text={one.text} fate={one.fate} to={rewords}>
                {atWork && run && one.fate.state === "waits" && one.fate.mayChange && <InterruptNow message={one} run={run} to={rewords} account={account} box={id} />}
              </Reword>
            )}
          </div>
        </div>
      ))}
      <LateWording to={rewords} all={all} />
    </section></WithChips>
  );
}

/** The agent at work ends and goes on with this message, which stays the same one. */
function InterruptNow({ message: { id, n, text }, run, to: { interrupts, shows, design, warning }, account, box }: { message: Line; run: Run; to: Rewords; account: Account | undefined; box: string }) {
  const change = useChange();
  const shown = useShown({ text, run: { generation: run.generation }, design, warning }, { warning: "the project’s token limit", text: "your message", run: "which agent is at work", design: designChanged });
  const off = account ? account.cannot.interrupt : "Off until it is known what this agent can do.";
  return (
    <Act size="sm" look="stop" change={change} shown={shown} off={off} hush title={off ?? "It stops what it does now and goes on with these words, in the same thread."} onAct={(was) =>
      void change.send<unknown, InterruptWith | InterruptWithNote>(interrupts, { message: id ?? `${n}`, was: was.text, ...was.run, ...(was.warning && { warning: was.warning }), ...(was.design && { publication: was.design.number }) }, {
        say: `Interrupted. ${GOES_ON_SOON}`, focus: box, ...(shows && { shows }),
      })}><Bolt />Interrupt now</Act>
  );
}
