import * as paths from "../api/paths.ts";
import type { AfterAcceptance, DeclineWish, LetRuleCount, PutWishAway, SaidNo, Task, Wish, WishBy, WishToSend } from "../api/types.ts";
import { Button } from "../components/button.tsx";
import { Inert } from "../text/Text.tsx";
import { Act, More, Quote, When } from "../ui/parts.tsx";
import { useShown } from "../ui/shown.ts";
import { useChange } from "../ui/use.ts";
import { list } from "../ui/words.ts";
import { Why } from "./NeedsPerson.tsx";

const WHO: Record<Exclude<WishBy, "rule">, string> = { agent: "The worker", lead: "The Lead" };
/** What stands there whatever becomes of a wish. */
const FOCUS = "title";
const PART = "grid grid-cols-[minmax(0,1fr)] justify-items-start gap-2";

/** That somebody else wants a pull request, or that the owner said no to one. One line, which opens to the reason and the no while nothing waits for the owner. */
export const Wishes = ({ task, asked = true }: { task: Task; asked?: boolean }) => <>{asked && task.wish && <Asked task={task} wish={task.wish} />}{task.saidNo && <No task={task} no={task.saidNo} />}</>;

/** It only says so. What would leave stands where the owner sends it. */
export function Asked({ task, wish: { id, by, state, why, problem, at } }: { task: Task; wish: Wish }) {
  const change = useChange();
  const shown = useShown({ id }, { id: "what is out of date" });
  const old = state === "old";
  const says = <>{by === "rule" ? "Your rule would open a pull request" : `${WHO[by]} ${old ? "requested" : "requests"} a pull request`} <span className="text-sm text-muted-foreground"><When at={at} /></span></>;
  const reason = why && <p className="text-sm"><Quote text={why} /></p>;
  const decline = <div><Decline task={task} wish={id} /></div>;
  return (
    <div role="group" aria-label="Requested pull request" className={PART}>
      {problem && <p className="note"><b>{old ? "Out of date." : "Waiting for you."}</b> <Why text={problem} kept={task.kept} /></p>}
      {state !== "waits" ? (
        <>
          <p>{says}</p>
          {reason}
          {old ? <Act change={change} shown={shown} onAct={(was) => void change.send<Task, PutWishAway>(paths.task(task.id) + "/wish/put-away", { wish: was.id }, {
            say: "Dismissed", shows: paths.read.task(task.id), focus: FOCUS,
          })}>Dismiss</Act> : decline}
        </>
      ) : (
        <More title={<span className="font-normal">{says}</span>}>{() => (
          <>
            {reason}
            {!problem && task.afterAcceptance && (
              <div className="text-sm text-muted-foreground"><Effects after={task.afterAcceptance} tap="accept" /></div>
            )}
            {decline}
          </>
        )}</More>
      )}
    </div>
  );
}

/** The same no for what waits and for what a rule is just sending. */
export function Decline({ task, wish }: { task: Task; wish: string }) {
  const change = useChange();
  const shown = useShown({ wish }, { wish: "what was asked for" });
  return <Act change={change} shown={shown} onAct={(was) => void change.send<Task, DeclineWish>(paths.task(task.id) + "/wish/decline", { wish: was.wish }, {
    say: "Declined. Automatic rules will not open it.", shows: paths.read.task(task.id), focus: FOCUS,
  })}>Decline</Act>;
}

/** What the no of the owner still does, and how it ends. */
function No({ task, no: { id, at, rule, says } }: { task: Task; no: SaidNo }) {
  const change = useChange();
  const shown = useShown({ id, rule }, { id: "what you said no to", rule: "your rule" });
  const what = <>You declined automatic pull requests for this task <span className="text-sm text-muted-foreground"><When at={at} /></span></>;
  return (
    <div role="group" aria-label="Declined pull request">
      {rule !== undefined && says ? (
        <More title={<span className="font-normal">{what}</span>}>{() => (
          <>
            <p className="text-sm text-muted-foreground">Project rule: <Inert text={says} /></p>
            <div><Act change={change} shown={shown} onAct={(was) => void change.send<Task, LetRuleCount>(paths.task(task.id) + "/wish/let-rule-count", { no: was.id, rule: was.rule ?? 0 }, {
              say: "Project rule enabled for this task again", shows: paths.read.task(task.id), focus: FOCUS,
            })}>Re-enable project rule</Act></div>
          </>
        )}</More>
      ) : <p>{what}</p>}
    </div>
  );
}

/** Whose words stand in the form, so that nobody takes them for Orchard’s. With `folded` the page says elsewhere that somebody asked, and how to say no. */
export function Theirs({ task, wish: { id, by, gave, why, problem }, own, busy, folded }: { task: Task; wish: WishToSend; own: () => void; busy: boolean; folded: boolean }) {
  const words = ["title", "text"].filter((name) => gave.includes(name));
  const decline = !folded && task.wish?.id === id && <Decline task={task} wish={id} />;
  if (folded && (by === "rule" || gave.length === 0)) return null;
  if (by === "rule") {
    return (
      <div className="note grid justify-items-start gap-2" role="group" aria-label="Requested pull request">
        <p><b>{problem ? "Project rule waiting for you:" : "Your rule would open a pull request."}</b> {problem && <Why text={problem} kept={task.kept} />}</p>
        {decline}
      </div>
    );
  }
  return (
    <div className="note grid justify-items-start gap-2" role="group" aria-label={folded ? "Its own words" : "Requested pull request"}>
      <p>
        <b>{WHO[by]} proposed this pull request.</b>{" "}
        {words.length > 0 && <>Its {list(words)} {words.length === 1 ? "is" : "are"} filled in below.</>}
        {gave.includes("draft") && " Draft setting is its own."}
      </p>
      {!folded && why && <p className="text-sm"><Quote text={why} /></p>}
      {!folded && problem && <p className="text-sm"><b>Project rule waiting for you:</b> <Why text={problem} kept={task.kept} /></p>}
      <div className="flex flex-wrap items-center gap-2">
        {gave.length > 0 && <Button variant="outline" size="sm" aria-disabled={busy} onClick={() => { if (!busy) own(); }}>Use Orchard’s wording</Button>}
        {decline}
      </div>
    </div>
  );
}

export const endingFacts = (after: AfterAcceptance | undefined) => after?.accept.map(({ fact }) => fact) ?? [];

export const EffectList = ({ title, items }: { title: string; items: AfterAcceptance["accept"] }) => (
  <div>
    <div className="font-medium text-foreground">{title}</div>
    <ul aria-label={title} className="list-disc space-y-1 pl-4">
      {items.map(({ fact, says, rules }) => (
        <li key={fact.kind + fact.target} className="wrap-anywhere">
          <Inert text={says} />
          {rules && <More title={<span className="link">{rules.length === 1 ? "View rule" : "View rules"}</span>}>{() => rules.map((rule, i) => <p key={i}><Inert text={rule} /></p>)}</More>}
        </li>
      ))}
    </ul>
  </div>
);

export function Effects({ after, tap, title = "After you accept" }: { title?: string; after: AfterAcceptance; tap: "accept" | "onlyAccept" | "send" | "sendDraft" }) {
  const exposure = after[tap].find(({ fact }) => fact.kind === "exposure");
  const anyway = after.onlyAccept.filter(({ fact }) => fact.kind !== "exposure" && !fact.then.length);
  const chosen = after[tap].filter(({ fact }, index) => index >= after.onlyAccept.length || fact.then.length > 0);
  return (
    <div className="space-y-2 text-left">
      {exposure && <p className="wrap-anywhere font-medium text-foreground"><Inert text={exposure.says} /></p>}
      {chosen.length ? <EffectList title={title} items={chosen} /> : !anyway.length && after.nothing}
      {anyway.length > 0 && <EffectList title="Happens anyway" items={anyway} />}
    </div>
  );
}
