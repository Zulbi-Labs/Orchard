//! Artifacts and their artifact types, as the page has them. `contracts/artifact` says what each word means.

use std::collections::BTreeMap;

use super::*;

/// One value of a field, of an input or in a condition: a yes or no, a number, or a text. A choice and
/// a time are texts here.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Scalar {
    YesNo(bool),
    Number(serde_json::Number),
    Text(String),
}

/// One comparison of a closed field. Exactly one of the others is there.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(optional_fields))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Condition {
    pub field: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is: Option<Scalar>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at_least: Option<Scalar>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at_most: Option<Scalar>,
}

/// What a rule lets one input be: `is` alone, or `from` with `step`, or limits. `at_least` and
/// `at_most` can stand with `from` too.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(optional_fields))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct InputLimit {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is: Option<Scalar>,
    /// The field with a number that it starts from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    /// How far from there. It can be below 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<Scalar>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at_least: Option<Scalar>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at_most: Option<Scalar>,
}

/// How often a rule asks once more after a failure.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct Again {
    /// 1 to 10, for one version together.
    pub tries: u32,
    /// 1 to 1440, before the second one. Each later pause is three times as long.
    pub minutes: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct InputValue {
    pub name: String,
    pub value: Scalar,
}

/// What a rule of the owner lets happen without asking them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ActsThen {
    pub action: Id,
    pub title: String,
    /// Stands for exactly what it does there, so a yes is one to that.
    pub shown: String,
    /// A personal setting still requires a tap for this action.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub asks: Option<bool>,
    /// The rule may act, but a merge still needs the owner.
    #[serde(
        default,
        rename = "asksToMerge",
        skip_serializing_if = "Option::is_none"
    )]
    #[cfg_attr(test, ts(optional))]
    pub asks_to_merge: Option<bool>,
    /// An unconfirmed link asks now. The approval still allows the rule to act once that link ends.
    #[serde(
        default,
        rename = "waitsForLink",
        skip_serializing_if = "Option::is_none"
    )]
    #[cfg_attr(test, ts(optional))]
    pub waits_for_link: Option<bool>,
    /// The Lead or the worker, if one of them may do it. Absent if it happens by itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub who: Option<WhoMay>,
    /// What this rule can do here with the current permissions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub decision: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub task_id: Option<Id>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub permission: Option<String>,
}

/// How a task wants one event. `event` is one of the artifact type’s `events`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct Wanted {
    pub event: String,
    pub how: How,
}

words! {
    /// `long_text` can have several lines, and only an input is one.
    enum FieldType { Number, Choice, Time, YesNo, Text, LongText, Link, }
    enum Tone { Good, Warn, Bad, }
    /// - `observe`: it is on the page and goes to nobody.
    /// - `batch`: it goes along with the next messages of the task's agent.
    /// - `wake`: it also ends a wait.
    enum How { Observe, Batch, Wake, }
    /// - `new`: nobody looked at it yet.
    /// - `known`: the last look could read it.
    /// - `unknown`: the last look could not. `why` says why, and the reading is an older one.
    /// - `gone`: its source says that it is no more.
    enum ArtifactState { New, Known, Unknown, Gone, }
    /// `cannot_tell` is no yes: also if the last look could not read it.
    enum ContainsIt { Yes, No, CannotTell, }
    /// - `held`: words of others. The owner has to send it, or to choose who wrote it.
    /// - `waiting`: the next agent of the task gets it.
    /// - `given`: an agent got it and did not say yet that it dealt with it.
    /// - `settled`: an agent dealt with it.
    /// - `dismissed`: the owner said that nobody needs it.
    enum NewsState { Held, Waiting, Given, Settled, Dismissed, }
    /// - `asks`: the owner has to answer.
    /// - `declined`: the owner said no.
    /// - `outdated`: it was not answered in time. `why` says what changed.
    /// - `running`: the artifact type's program was asked. Nobody can take that back.
    /// - `did`, `refused`: what the program said.
    /// - `asked`: the program did its part, and what was asked for comes later or not at all.
    /// - `unsure`: nobody knows whether it happened. The owner has to settle it.
    /// - `did_not`: it was unsure, and there is proof that it did not happen.
    enum ActionState { Asks, Declined, Outdated, Running, Asked, Did, Refused, Unsure, DidNot, }
    /// What came of an action that only asked for something.
    /// - `sending`: its program did not say yet that it asked.
    /// - `asked`: nobody answered yet. `running`: somebody is at work on it.
    /// - `no_answer`: it took too long. That is no failure, and a later answer still counts.
    enum AskedState { Sending, Asked, Running, Happened, Failed, NoAnswer, }
    /// Why it failed: `real` would fail again, `flaky` looks like a fault of the machines, `unknown`
    /// says nobody, also for `no_answer`. The others are for that only: no run began, it never ended, or
    /// it passed and the change is not there.
    enum AskedWhy { Real, Flaky, Unknown, Silent, Unended, Passed, }
    /// Why Orchard does not ask again by itself: another version is there, another try would fail as
    /// well, a condition of the rule does not hold, no rule let it happen, it was the last try, the
    /// action, the place or the rule is another one, or the owner said how it went. `kind` is for the
    /// action: other files of its artifact type, or something else that is different for the owner.
    enum AskedStop {
        NewVersion, Real, Condition, NoRule, LastTry, Kind, Place, Rule, Settled,
    }
    /// Who wanted an action. `kind` is a proposal of the artifact type in a moment, such as an accepted result.
    enum ActionBy { Owner, Agent, Lead, Kind, Rule, }
    /// Who may trigger an action without asking the owner. An agent that may not leaves a draft.
    enum WhoMay { Owner, Lead, Worker, ByItself, }

    /// Where something that the owner changed about an artifact type stands: for everywhere, or for this place.
    /// What is in neither is the artifact type's.
    enum FromYou { Everywhere, Place, }
}

sent! {
    struct Kinds {
        /// These come first, because something is to be done about them.
        refused: Vec<Refused>,
        /// Artifact types that are not there any more, while artifacts of them are linked. They stay as they
        /// were read last.
        missing: Vec<Id>,
        attached: Vec<Kind>,
        /// A folder with an `artifact-type.json` in here is attached as well when the page asks again. Its program
        /// does not run before the owner agrees.
        folder: String,
    }

    /// What Orchard knows about one sort of artifacts, from one folder. All of it is the maker's words.
    struct Kind {
        /// Its name, such as `example/switch-file`. In an address, escape its slash.
        id: Id,
        version: String,
        title: String,
        description: String,
        /// Absolute real path.
        folder: String,
        /// It came with Orchard. Its program needs a yes all the same.
        own: bool,
        /// What Orchard runs for each question. It has the rights of the owner, also when it only
        /// looks.
        command: String,
        reaches: Vec<String>,
        /// Stands for all of its files. `AgreeToKind` sends it back.
        shown: String,
        finds: Vec<KindFinds>,
        fields: Vec<KindField>,
        entries: Vec<KindEntry>,
        events: Vec<KindEvent>,
        actions: Vec<KindAction>,
        moments: Vec<String>,
        /// It can open a new one from an accepted commit.
        creates: bool,
        has_panel: bool,
        /// It can say whether one contains the change of a task.
        contains: bool,
        /// What is different from what the owner agreed to before, by its place in the folder.
        changed: Vec<String>,
        /// Those whose entries go to an agent without a tap.
        people: Vec<ChosenPerson>,
        /// The same for everybody.
        everyone: bool,
        /// What stands still without it. Only for an artifact type that can be taken out, which is one with
        /// `copiedFrom`.
        uses: Vec<KindUse>,
        /// What only the owner knows, with the value that counts everywhere.
        settings: Vec<KindSetting>,
        ;
        service: String,
        supports: ArtifactSupport,
        /// What is different for the owner. It is already in `fields`, `actions` and `settings`.
        #[serde(rename = "override")]
        over: KindOverride,
        rename: String,
        /// The artifact type says of each artifact where it is, and something can be different there.
        place: KindPlace,
        /// It can follow named parts, such as automatic checks.
        parts: KindParts,
        /// The folder that the owner named. Orchard runs a copy of its own, in `folder`.
        copied_from: String,
        /// A newer copy, which runs only once the owner agrees to it. Until then this one stays in
        /// force. Its `changed` says which files are other ones.
        newer: Box<Kind>,
        icon: String,
        /// The command whose output it gets as a token.
        token: String,
        /// When the owner agreed to it as it is now.
        agreed_at: String,
        /// When the owner agreed to it last, also if its files have changed since and it does not run.
        /// `TakeBackKind` sends this back.
        yes_at: String,
        /// Why it could not look at anything the last time.
        why: String,
    }

    struct ArtifactSupport {
        family: String,
        parts: Vec<String>,
        terminal: Vec<String>,
        ;
        form: String,
        state: String,
        again: String,
        basis: String,
    }

    struct ArtifactDiff {
        /// The validated section as JSON, never sent to the artifact panel.
        part: String,
    }

    struct KindPlace { title: String, example: String, }

    struct KindParts {
        /// What it calls one of them.
        title: String,
        /// The artifact type's words for `AskedOutside.outcome`.
        outcomes: BTreeMap<String, String>,
    }

    struct KindSetting {
        name: String,
        title: String,
        value: Scalar,
        ;
        from: FromYou,
    }

    struct KindOverride {
        /// Another one after each change. `SetOverride` sends it back.
        number: i64,
        /// As the owner wrote it.
        text: String,
        /// What it changes, a sentence for each.
        changes: Vec<String>,
        /// What does not fit the artifact type any more. Only that counts for nothing, and nothing else takes its
        /// place.
        rests: Vec<OverrideProblem>,
        /// No artifact is from there, so the name can be wrong.
        unused_places: Vec<String>,
        by: String,
        at: String,
    }

    struct OverrideProblem {
        /// Such as “Line 6, defaults, actions, merge”.
        at: String,
        why: String,
    }

    /// What a text would do. Nothing of it is kept.
    struct OverrideLook {
        /// Without problems the owner can say yes to it.
        problems: Vec<OverrideProblem>,
        changes: Vec<String>,
        /// Tasks for which something would happen at once, without a tap.
        at_once: Vec<TaskAtOnce>,
    }

    struct TaskAtOnce { task_id: Id, title: String, }

    /// An artifact that is linked, or a rule of the owner.
    struct KindUse {
        id: Id,
        says: String,
        ;
        artifact_id: Id,
    }

    struct KindFinds { says: String, example: String, starts: Vec<String>, }

    struct KindEntry { name: String, title: String, }

    struct KindField {
        name: String,
        title: String,
        #[serde(rename = "type")]
        of: FieldType,
        /// It can hold no words of others. Only such a field can be in a condition.
        closed: bool,
        values: Vec<String>,
        /// What to show for a value. One that is not here stands for itself.
        value_titles: BTreeMap<String, String>,
    }

    struct KindEvent {
        name: String,
        says: String,
        suggests: How,
    }

    struct KindAction {
        name: String,
        title: String,
        says: String,
        input: Vec<KindInput>,
        /// What is different afterwards. `{percent}` stands for that input.
        changes: String,
        /// What cannot have changed since the version that was seen.
        protects: String,
        /// Conditions for a rule. They count only once the owner saved them.
        suggests: Vec<Condition>,
        /// Orchard adds these to each rule. Show them as fixed. The owner's own tap does not need them.
        always: Vec<Condition>,
        /// If one of these is known not to hold, the action cannot work now, so do not offer it.
        possible_if: Vec<Condition>,
        /// Other people see what it does.
        seen_by_others: bool,
        can_be_undone: bool,
        /// Whole conditions under one name, for a rule by itself. `SetRule.when` names one.
        choices: Vec<KindChoice>,
        /// Stands for this action as it is here: the files of its artifact type, and what the owner changed about
        /// it. `ActOnArtifact` and `SetRule` send it back, so a yes is one to these words.
        shown: String,
        /// Inputs with a value that nobody can change. The question shows them.
        fixed: Vec<FixedInput>,
        /// What a form begins with, before `startsWith`.
        starts: Vec<InputValue>,
        /// What of it is the owner's, by `title`, `says`, `does`, `who`, `with.<input>`, `starts.<input>`.
        from: BTreeMap<String, FromYou>,
        /// Somebody else can do something because of it, such as a bot that reads a comment.
        can_ask: bool,
        ;
        /// The title of the action whose place it took. Nobody can reach that one here.
        stands_in_for: String,
        /// What nobody can compare once this one was sent. Show it with each question and each rule.
        unprotected: String,
        /// Nobody knows for sure where the artifact is, and somewhere the owner changed this action. Show it
        /// with each question and each rule. Until that is known, only the owner's own tap does it.
        unsure: String,
        /// Why nobody can do it, such as that the artifact type lost what it needs.
        rests: String,
        /// It ends a draft, so it is always the owner's own tap. Offer no rule for it.
        only_you: bool,
        /// What it cannot protect. Show it with each question and each rule.
        risk: String,
        /// It can only ask for the change, and what comes of that is known later.
        later: KindLater,
    }

    struct KindLater {
        /// After that long without an outcome there was no answer.
        minutes: i64,
        ;
        /// The part of the artifact that tells how it went, such as a job.
        part: String,
    }

    struct KindChoice {
        name: String,
        title: String,
        says: String,
        conditions: Vec<Condition>,
    }

    struct FixedInput {
        name: String,
        title: String,
        /// `{version}` in it stands for the version on screen.
        value: Scalar,
        ;
        /// What the artifact type calls this value.
        value_title: String,
    }

    struct KindInput {
        name: String,
        title: String,
        #[serde(rename = "type")]
        of: FieldType,
        values: Vec<String>,
        value_titles: BTreeMap<String, String>,
        /// If there are any, the value is the `id` of an entry with one of these as its `sort`, which
        /// has to be there now.
        entries: Vec<String>,
        optional: bool,
        ;
        /// The field whose present value the form begins with. Only what is sent counts.
        starts_with: String,
        /// The field that names those of `values` that can work now, with commas.
        values_from: String,
        at_least: Scalar,
        at_most: Scalar,
    }

    struct ChosenPerson { id: Id, name: String, }

    /// What the artifact types say about a text that the owner pasted.
    struct Found {
        found: Vec<FoundArtifact>,
        /// What an artifact type said that is about this text and could not find it, one sentence each. Also if an
        /// artifact type waits for the owner's yes.
        problems: Vec<String>,
        /// If nothing was found, why the artifact types that were asked do not know this text.
        hints: Vec<String>,
    }

    struct FoundArtifact {
        kind_id: Id,
        /// The artifact type's own ID of it.
        theirs: Id,
        title: String,
        ;
        link: String,
        /// Where it is, if the artifact type knows that. As in `ArtifactSummary.place`.
        place: String,
        /// If Orchard has it already.
        artifact_id: Id,
    }

    #[derive(Default)]
    struct ReviewCounts {
        ;
        failed: u32,
        stopped: u32,
        waiting: u32,
        running: u32,
        passed: u32,
        opposed: u32,
        approved: u32,
    }

    struct ArtifactSummary {
        id: Id,
        kind_id: Id,
        /// The artifact type's own ID of it.
        theirs: Id,
        /// The title of its artifact type.
        kind: String,
        title: String,
        state: ArtifactState,
        /// The number of its last reading, which goes up when something in it is different, and when
        /// an action was done here. 0 if there is none.
        reading: i64,
        fields: Vec<ArtifactField>,
        /// Its way from the beginning to the end, as its artifact type says it. Empty for an artifact type that names none,
        /// and before the first reading.
        steps: Vec<ArtifactStep>,
        links: Vec<ArtifactLink>,
        /// How many of its actions wait for the owner.
        asks: i64,
        /// How much of the news came since the owner had it open.
        unseen: i64,
        ;
        /// The allowed files whose declaration gives this reading its meaning.
        review_files: String,
        /// Outcomes shown in the review and its task card. An absent count proves nothing.
        review_counts: ReviewCounts,
        access_denied: bool,
        icon: String,
        link: String,
        /// Where it is, as its artifact type says it.
        place: String,
        version: String,
        /// The account under which an action appears there. Say it in each question.
        acts_as: String,
        /// When Orchard could read it last.
        read_at: String,
        why: String,
        /// Since when nobody can read it.
        why_since: String,
    }

    struct Artifact {
        #[serde(flatten)]
        summary: ArtifactSummary,
        /// The newest 200 and entries returned in this review, newest first.
        entries: Vec<ArtifactEntry>,
        /// There are older entries that Orchard did not read.
        more: bool,
        /// The newest 100, the newest one first.
        news: Vec<ArtifactNews>,
        /// What can be done here. For this artifact it counts instead of the artifact type’s `actions`.
        can: Vec<KindAction>,
        /// The newest 50 and any older decisions waiting for the owner, newest first.
        actions: Vec<ArtifactAction>,
        /// What counts on each linked task, for each action where the owner did not keep the choice.
        rules: Vec<RuleHere>,
        /// The fields of its artifact type with the owner's words for this place.
        kind_fields: Vec<KindField>,
        /// Whether it contains each change that a linked task merged, those of open tasks first. Empty if
        /// its artifact type cannot tell, or if nothing was merged yet.
        contains: Vec<ChangeThere>,
        /// What the artifact type's own panel gets besides the rest, as JSON.
        data: String,
        /// Its tasks that came back and for which a rule would do something now.
        rules_rest: Vec<RulesRest>,
        /// What always needs a person in one of its tasks.
        kept: Vec<KeptForPerson>,
        ;
        /// Only ordinary sections from the approved files. Never a requested diff.
        details: String,
        /// Entry IDs returned in the latest review reading. Older entries may still be available.
        review_entries: Vec<String>,
        /// Only these whole values of `data` may open outside. The rest stays text.
        data_links: Vec<String>,
        /// Absent if the artifact type has none, or if its files changed.
        panel: PanelAt,
        /// Since when Orchard compares anew, because the files of its artifact type changed. What happened right
        /// before is not in the news.
        began_again_at: String,
        /// It was here before. What is different for the owner at `place` lets nobody act until they
        /// confirm it with `ConfirmPlace`.
        place_before: String,
        /// What the owner's rules let happen by itself once they confirm it, for every task that it
        /// belongs to. Absent if that is nothing.
        by_itself: Vec<ActsThen>,
        /// It is a draft, or was one and the owner did not say yes to what is there now. No rule acts
        /// until then.
        after_draft: AfterDraft,
        /// The change can be opened for review. This carries no permission.
        merge_offer: MergeOffer,
        /// Absent if nothing here merges it, or if it is merged already.
        hold: MergeHold,
    }

    /// What stops every merge of this one, also one that the owner taps. `KindAction.rests` says it too.
    struct MergeHold {
        /// Nobody can tell now whether somebody holds it where it is. Nothing merges then.
        unknown: bool,
        /// It can still be merged: its source does that by itself now, or Orchard asked for it, also at an
        /// earlier version. No hold in Orchard stops that any more.
        under_way: bool,
        ;
        /// The owner took back the result sent as this commit. Only their own tap can merge it.
        taken_back: String,
        /// A rule can merge this once every hold is gone.
        by_itself: bool,
        /// What can merge by itself if the owner releases the hold, across the whole address.
        after_hold: String,
        /// The address that reported a queue entry, which can be different from this card.
        stop_at: String,
        /// The owner set it in Orchard.
        own: OwnHold,
        /// What holds it where it is and who set that, in words of others, or which other artifact in
        /// Orchard knows of a hold on the same change. Empty if its artifact type does not say.
        there: String,
    }

    struct OwnHold {
        number: i64,
        by: String,
        at: String,
        ;
        /// The title of the other artifact on which the owner set it, if that is not this one. It is the same
        /// change, and the hold ends there. Empty if the project of that one is deleted.
        on: String,
    }

    struct MergeReviewStep { id: Id, name: String, }

    struct MergeOffer {
        task_id: Id,
        number: i64,
        ;
        waiting: String,
        notice: String,
        withdraw: i64,
        reviews: Vec<MergeReviewStep>,
    }

    struct ChangeDecision {
        line: Id,
        head: String,
        effects: Vec<String>,
        ;
        confirmation: i64,
        refused: String,
    }

    struct ChangeDecisions {
        rows: Vec<ChangeDecision>,
        ;
        shown: String,
    }

    /// Only from opening this change, never from its summary.
    struct MergeReview {
        number: i64,
        task_id: Id,
        result_id: Id,
        design: i64,
        summary: String,
        repository: String,
        account: String,
        head: String,
        base: String,
        tip: String,
        method: String,
        changes: Changes,
        evidence: Vec<Evidence>,
        gaps: Vec<String>,
        accepted: bool,
        without_checks: bool,
        acceptance: String,
        checks: String,
        reviews: String,
        conditions: String,
        ;
        hold: String,
        shown: String,
    }

    struct AfterDraft {
        /// It is one now. The action with `KindAction.onlyYou` is the yes. Otherwise `YesAfterDraft` is.
        still: bool,
        /// How often it was made a draft again, as far as Orchard knows.
        again: i64,
        /// What the owner's rules let happen after that yes, for every task that it belongs to. With what
        /// the Lead and the worker may do then.
        by_itself: Vec<ActsThen>,
        ;
        /// The last yes was given before Orchard kept the terms.
        before_update: bool,
    }

    /// An answer about one change. It counts for the last look only.
    struct ChangeThere {
        task_id: Id,
        /// The commit that has the work of the task since the merge.
        version: String,
        is: ContainsIt,
        /// What the answer rests on. Words of others.
        says: String,
        ;
        link: String,
    }

    /// Its value is absent if nobody knows it now.
    struct ArtifactField {
        name: String,
        title: String,
        #[serde(rename = "type")]
        of: FieldType,
        ;
        value: Scalar,
        /// What to show for the value, if the artifact type has its own words for it.
        value_title: String,
        tone: Tone,
    }

    struct ArtifactStep {
        title: String,
        reached: bool,
        ;
        /// The name of the field that says more about it.
        shows: String,
    }

    /// What somebody wrote or did there. Never show it as words of Orchard.
    struct ArtifactEntry {
        id: Id,
        /// The title of its sort, such as "Comment".
        sort: String,
        text: String,
        edited: bool,
        /// An action through Orchard wrote it.
        ours: bool,
        ;
        review_requested: bool,
        recipient: String,
        about: String,
        by: String,
        /// The account, as its source knows it. Only then the owner can choose this person.
        by_id: Id,
        at: String,
        link: String,
        /// It is about this version, which is not the present one.
        older_version: String,
        /// Where it stands in the artifact, such as `src/menu.ts:12`.
        place: String,
        /// The entry that it answers. It may be one that is not here.
        reply_to: Id,
    }

    struct ArtifactNews {
        /// Goes up. `HandleNews` sends it back.
        id: i64,
        /// Its name in the artifact type’s `events`. `gone`, `gap` and those with a dot are Orchard's own.
        event: String,
        /// The artifact type's words, such as "A check failed".
        says: String,
        at: String,
        /// The reading that it came with.
        reading: i64,
        ;
        version: String,
        /// The values of the field in the words of the artifact type, if it is about one.
        was: Scalar,
        is: Scalar,
        /// As it was in that reading.
        entry: ArtifactEntry,
        /// The action through Orchard that it came of. Then nobody else did it, and it asks nothing.
        action_id: Id,
        /// How something ended that an action had asked for.
        request: AskedNews,
    }

    struct AskedNews {
        action_id: Id,
        title: String,
        state: AskedState,
        /// Other parts of it that failed.
        also: Vec<String>,
        ;
        /// `real`, `flaky`, `unknown`, `last_try` or `waits`, which is for something else before the
        /// next try.
        why: String,
        part: String,
        outcome: String,
        /// Words of others.
        link: String,
        /// The version that it was asked for, if another one was there at its end.
        asked_for: String,
    }

    /// An artifact at one task.
    struct ArtifactLink {
        id: Id,
        task_id: Id,
        /// What it is for the task, in the words of who linked it.
        role: String,
        wants: Vec<Wanted>,
        by: ActionBy,
        /// The owner linked it or confirmed it. Rules count only then. `ChangeLink` confirms it.
        confirmed: bool,
        /// Goes up with each change. `ChangeLink` and `Unlink` send it back.
        number: i64,
        ;
        /// Whether confirming or taking off this link changes a draft approval.
        confirm_ends_yes: bool,
        unlink_ends_yes: bool,
        /// The news goes only to this phase.
        phase_id: Id,
        /// What can happen by itself once the owner confirms it. Only at one artifact, and only if there
        /// is any. `ChangeLink` sends it back.
        by_itself: Vec<ActsThen>,
        lead: Vec<ActsThen>,
        worker: Vec<ActsThen>,
        /// An action through Orchard made the artifact, and so it was linked.
        made_by: MadeBy,
        access: TaskAccess,
    }

    struct EarlierPublication {
        link_id: Id,
        artifact_id: Id,
        task_id: Id,
        task: String,
        title: String,
        comment: bool,
        change: bool,
        shown: String,
    }

    struct AccessResult {
        skipped: Vec<Id>,
    }

    struct TaskAccess {
        shown: String,
        ;
        comment: bool,
        change: bool,
    }

    struct MadeBy {
        artifact_id: Id,
        /// How that artifact is called now.
        artifact: String,
        /// How the action was called then.
        action: String,
    }

    struct RuleLook {
        decision: String,
        rule: String,
    }

    /// What rules of the owner allow at an artifact as soon as it is linked to a task.
    struct WouldAct {
        by_itself: Vec<ActsThen>,
        /// What the owner's rules let the Lead trigger without asking.
        lead: Vec<ActsThen>,
        /// What the owner's rules let a worker trigger without asking.
        worker: Vec<ActsThen>,
        ;
        ends_yes: bool,
    }

    /// One thread on a line of the pull request this task sent, in the order people spoke.
    struct ReviewConversation {
        id: Id,
        resolved: bool,
        outdated: bool,
        partial: bool,
        comments: Vec<ArtifactEntry>,
        ;
        /// The file and line may still be known when all comments are missing.
        place: String,
        /// The latest assessment that belongs to this task and conversation.
        assessment: String,
        /// Why this conversation needs the owner. Closed work never asks.
        needs_owner: String,
        /// A confirmed reply, independent of the source's resolution.
        answered: bool,
    }

    /// The same, for the page of the task.
    struct TaskArtifact {
        link_id: Id,
        artifact: ArtifactSummary,
        /// Updates that need the owner, oldest first.
        held: Vec<ArtifactNews>,
        /// Other pending updates, including observations during a rollout.
        waiting: Vec<ArtifactNews>,
        /// After ten batches in a row that went by themselves, the owner is asked again.
        asks_again: bool,
        ;
        /// Offered again only beside the tap that approves work.
        proposal: TaskAccess,
        conversations: Vec<ReviewConversation>,
        /// The total before the reader shortened its list. During an outage this is the last known count.
        conversation_count: usize,
        /// No current reading of the conversations. Never infer zero from an absent list.
        conversations_unread: bool,
    }

    /// An agent ended its run to wait for news. Absent once another run began.
    struct PhaseWait {
        on: Vec<WaitsOn>,
        since: String,
        /// It ends then in any case.
        until: String,
        ;
        /// News came, and the wait ends then if no more comes.
        ends_at: String,
        /// The wait has ended. One sentence of Orchard's why, such as that the artifact is gone.
        ended: String,
        /// Why no agent starts by itself now. Then the owner continues the phase.
        needs_tap: String,
    }

    struct WaitsOn { artifact_id: Id, title: String, events: Vec<String>, }

    struct ArtifactAction {
        id: Id,
        artifact_id: Id,
        artifact: String,
        /// Its name in `Artifact.can`.
        action: String,
        title: String,
        input: Vec<InputValue>,
        /// What is different afterwards, with the inputs in it.
        changes: String,
        protects: String,
        version: String,
        state: ActionState,
        by: ActionBy,
        at: String,
        seen_by_others: bool,
        can_be_undone: bool,
        ;
        acts_as: String,
        risk: String,
        task_id: Id,
        /// Why somebody proposed it, or why it is not to be answered any more.
        why: String,
        /// Who said yes or no.
        decided_by: String,
        /// The words of the rule that allowed it.
        rule: String,
        decided_at: String,
        ended_at: String,
        /// The program's words about how it ended.
        says: String,
        /// Another artifact that came of it.
        made: Id,
        /// It is another try of this one, of which nobody knows whether it happened.
        again_of: Id,
        /// A later attempt has taken over this question or settled it.
        tried_again: bool,
        /// Three starts ended before permission. Only a tap can retry this merge.
        merge_stopped: bool,
        /// If it can only ask. `asked` never says that anything happened.
        request: AskedOutside,
        /// A draft with words that do the same as this other action, which the owner gave the same ones.
        same_as: String,
    }

    struct AskedOutside {
        state: AskedState,
        /// Other parts of it that failed.
        also: Vec<String>,
        /// Everything that was asked for this version since the count began, the first one first and
        /// this one last. Empty if there is a newer one.
        tries: Vec<AskedOnce>,
        ;
        why: AskedWhy,
        part: String,
        outcome: String,
        /// Of its run. Words of others.
        link: String,
        since: String,
        /// If nothing came of it by then, there was no answer.
        until: String,
        /// Orchard asks again by itself then, if everything else is right.
        next_at: String,
        /// Why the retry has to wait instead of coming at a known time.
        retry_waits: String,
        stopped: AskedStop,
        /// The version that was there when it happened, if that is another one.
        happened_to: String,
    }

    struct AskedOnce {
        action_id: Id,
        at: String,
        state: AskedState,
        ;
        why: AskedWhy,
        outcome: String,
        link: String,
    }

    /// Where the frame of a panel gets its file. It has an origin of its own and no network.
    struct PanelAt {
        address: String,
        /// Another one after its files changed.
        version: String,
    }

    struct RuleHere {
        project_id: Id,
        task_id: Id,
        /// `ActionRule.number`, and 0 for one that stands in what is different for the owner.
        number: i64,
        action: String,
        who: WhoMay,
        says: String,
        conditions: Vec<ConditionHere>,
        /// Those that do not hold now, or of which nobody knows.
        waits_for: Vec<NeededHere>,
        ;
        decision: String,
        /// Permission this rule still needs from the task.
        missing: String,
        /// Absent for a rule of the project.
        from: FromYou,
        /// Why it does nothing here now, although its conditions may hold.
        rests: String,
        /// It asks the owner instead of doing it.
        kept: KeptForPerson,
    }

    /// Such as `Test`, `“passed”` and `failed`.
    struct NeededHere {
        title: String,
        needs: String,
        ;
        /// Absent if nobody knows it now.
        is: String,
    }

    struct ConditionHere {
        /// In words of Orchard's, such as “Test” is “passed”.
        says: String,
        ;
        /// Absent if nobody knows it now. Then it does not hold.
        holds: bool,
    }

    /// Who may trigger the actions of an artifact type in a project. Where there is no rule, only the owner may.
    /// It holds for what goes through Orchard. Say so beside it: an agent with a sign-in of its own can
    /// act past it.
    struct Rules {
        rules: Vec<ActionRule>,
        /// What the owner lets somebody do everywhere or at a place, where the project has no choice of
        /// its own. It stands in the artifact type’s `override`.
        everywhere: Vec<RuleEverywhere>,
    }

    struct RuleEverywhere {
        kind_id: Id,
        action: String,
        title: String,
        who: WhoMay,
        says: String,
        ;
        place: String,
    }

    struct ActionRule {
        kind_id: Id,
        action: String,
        title: String,
        who: WhoMay,
        /// Those of `KindAction.always` are among them. `SetRule` can send them back or leave them out.
        conditions: Vec<Condition>,
        input: Vec<InputLimit>,
        /// The whole rule in words of Orchard's. Each action that it allows keeps them.
        says: String,
        by: String,
        at: String,
        /// Goes up with each change in the project. `SetRule` sends it back.
        number: i64,
        ;
        /// An exception for this task or this artifact. The one for an artifact counts first, then the
        /// one for a task, then the one for the project.
        task_id: Id,
        artifact_id: Id,
        /// It acts again on what its own action made, but not before so many hours are over.
        every_hours: i64,
        /// The one of `KindAction.choices` that the owner took.
        when: String,
        again: Again,
        /// Why it does nothing now, such as that the files of its artifact type changed. Saving it again is the
        /// yes that it needs.
        rests: String,
        save_again: bool,
        kept: KeptForPerson,
    }
}

received! {
    /// Orchard copies this folder. The same artifact type again is an update.
    struct BringKind {
        request_id: RequestId,
        /// The full path on the computer where Orchard runs.
        folder: String,
    }

    struct AgreeToKind {
        request_id: RequestId,
        /// The artifact type’s `shown` on screen, so it is a yes to exactly those files. It can be the one of `newer`.
        shown: String,
        /// `KindOverride.number` beside them. The yes is for both.
        #[serde(rename = "override")]
        over: Option<i64>,
    }

    /// Without `text` it is what taking all of it away would change.
    struct LookAtOverride { request_id: RequestId, text: Option<String>, }

    /// The owner's yes to exactly this text.
    struct SetOverride {
        request_id: RequestId,
        text: String,
        /// `KindOverride.number` on screen, and 0 if there was none.
        after: i64,
        /// The artifact type’s `shown` on screen.
        files: String,
    }

    /// The artifact type is as its maker made it again.
    struct RemoveOverride {
        request_id: RequestId,
        /// `KindOverride.number` on screen.
        after: i64,
        /// The artifact type’s `shown` on screen.
        files: String,
    }

    struct ConfirmPlace {
        request_id: RequestId,
        /// `Artifact.place` on screen.
        place: String,
        /// `Artifact.by_itself` as on screen. If something else can happen by itself now, the Host
        /// refuses. Absent like an empty list.
        by_itself: Option<Vec<ActsThen>>,
    }

    /// Only without `AfterDraft.still`.
    struct YesAfterDraft {
        request_id: RequestId,
        /// `ArtifactSummary.version` on screen. The yes is for that one alone.
        version: String,
        /// A hold that came after this reading ends the tap, even if it has since been lifted.
        reading: Option<i64>,
        /// `AfterDraft.again` on screen. The yes ends once it was a draft more often.
        again: i64,
        /// `AfterDraft.by_itself` as on screen. If something else can happen by itself then, the Host
        /// refuses. Absent like an empty list.
        by_itself: Option<Vec<ActsThen>>,
    }

    struct ChangePick {
        line: Id,
        artifact: Id,
        head: String,
        review: String,
        merge: bool,
        without_checks: bool,
    }

    struct DecideChanges {
        request_id: RequestId,
        picks: Vec<ChangePick>,
        /// "preview" asks what this selection would do. Only its returned value can commit it.
        shown: String,
    }

    struct ConfirmMerge { request_id: RequestId, shown: String, }
    struct WithdrawMerge { request_id: RequestId, number: i64, task_id: Id, }

    /// Nothing merges it from then on, also no tap. It counts from an old page too.
    struct HoldMerge { request_id: RequestId, }

    /// After a fresh look the owner's rules count again.
    struct EndHold {
        request_id: RequestId,
        /// `OwnHold.number` on screen.
        number: i64,
        /// The automatic merge and its conditions as shown by `MergeHold`.
        after_hold: Option<String>,
    }

    /// It also takes back the yes.
    struct TakeOutKind {
        request_id: RequestId,
        /// The artifact type’s `shown` on screen. If it is the one of `newer`, only that copy goes, and the yes stays.
        shown: String,
        /// The `id` of each entry in the artifact type’s `uses` on screen. Nothing else of it is compared.
        uses: Vec<Id>,
    }

    struct TakeBackKind {
        request_id: RequestId,
        /// The artifact type’s `agreedAt` on screen.
        at: String,
    }

    struct ChoosePerson {
        request_id: RequestId,
        /// `ArtifactEntry.by_id`. Absent for everybody.
        person: Option<Id>,
        name: Option<String>,
        choose: bool,
    }

    struct LinkArtifact {
        request_id: RequestId,
        kind_id: Id,
        theirs: Id,
        /// `FoundArtifact.place` as on screen. If the first reading says another one, what is different
        /// there waits for the owner's `ConfirmPlace`.
        place: Option<String>,
        task_id: Id,
        role: String,
        /// The events that are not here come as the artifact type suggests.
        wants: Vec<Wanted>,
        phase_id: Option<Id>,
        /// `WouldAct.byItself` as on screen. The Host refuses if more can happen by itself now.
        by_itself: Option<Vec<ActsThen>>,
        /// `WouldAct.lead` as on screen. The Host refuses if the Lead can trigger something else now.
        lead: Option<Vec<ActsThen>>,
        /// `WouldAct.worker` as on screen. The Host refuses if a worker can trigger something else now.
        worker: Option<Vec<ActsThen>>,
        ends_yes: Option<bool>,
    }

    /// Also confirms a link that an agent made.
    struct ChangeLink {
        request_id: RequestId,
        number: i64,
        role: String,
        wants: Vec<Wanted>,
        phase_id: Option<Id>,
        /// `ArtifactLink.byItself` as on screen, for one that is not confirmed yet.
        by_itself: Option<Vec<ActsThen>>,
        lead: Option<Vec<ActsThen>>,
        worker: Option<Vec<ActsThen>>,
        ends_yes: Option<bool>,
    }

    struct LinkChoice {
        link_id: Id,
        shown: String,
        comment: Option<bool>,
        change: Option<bool>,
    }

    struct AllowEarlier {
        request_id: RequestId,
        links: Vec<EarlierLink>,
    }

    struct EarlierLink {
        link_id: Id,
        shown: String,
        allow: bool,
    }

    struct SetTaskAccess {
        request_id: RequestId,
        number: i64,
        shown: String,
        action: String,
        allow: bool,
    }

    struct Unlink {
        request_id: RequestId,
        number: i64,
        ends_yes: Option<bool>,
    }

    struct LookAtRule {
        request_id: RequestId,
        task_id: Id,
        action: String,
        shown: String,
        scope: String,
        who: WhoMay,
        conditions: Vec<Condition>,
        input: Vec<InputLimit>,
        every_hours: Option<i64>,
        when: Option<String>,
        again: Option<Again>,
    }

    struct LookAgain { request_id: RequestId, }

    struct HandleNews {
        request_id: RequestId,
        news: Vec<i64>,
        /// The next agent gets it. False if nobody needs it.
        send: bool,
    }

    /// The owner's yes, from Orchard's own question and never from a panel. It is for exactly this.
    struct ActOnArtifact {
        request_id: RequestId,
        action: String,
        input: Vec<InputValue>,
        /// `ArtifactSummary.version` on screen.
        version: String,
        /// `ArtifactSummary.reading` on screen. If the same action was done since, this one is refused.
        reading: i64,
        /// `KindAction.shown` on screen, so it is a yes to exactly these words and files.
        shown: String,
        /// The proposal that it answers, with the state `asks`. The input can be another one.
        proposal: Option<Id>,
        /// An unsure one that is tried again, or a request without an answer. The question has to name the risk of doing it twice.
        again_of: Option<Id>,
        /// `AfterDraft.by_itself` as on screen, for the action with `KindAction.onlyYou`.
        by_itself: Option<Vec<ActsThen>>,
        /// The unsuccessful action whose text was brought back for a new attempt.
        retry_of: Option<Id>,
    }

    struct DeclineAction { request_id: RequestId, }

    /// The page showed the news up to this one.
    struct SeeNews { request_id: RequestId, newest: i64, }

    /// The owner found out whether an unsure one happened, or what became of a request.
    struct SettleAction {
        request_id: RequestId,
        happened: bool,
    }

    struct SetRule {
        request_id: RequestId,
        kind_id: Id,
        action: String,
        /// For an exception. At most one of them.
        task_id: Option<Id>,
        artifact_id: Option<Id>,
        /// Absent takes this choice away. Then the next wider one counts.
        who: Option<WhoMay>,
        conditions: Vec<Condition>,
        input: Vec<InputLimit>,
        every_hours: Option<i64>,
        /// One of `KindAction.choices`. Its conditions count besides those in `conditions`.
        when: Option<String>,
        /// Only by itself, and only for an action with `later`. Absent stands for 3 tries and 5
        /// minutes.
        again: Option<Again>,
        /// `KindAction.shown` on screen.
        shown: String,
        /// `ActionRule.number` on screen, and 0 if there was none.
        number: i64,
    }

    struct EndRules { request_id: RequestId, }
}

#[cfg(test)]
pub(super) fn all(cfg: &ts_rs::Config) -> Vec<page::Declared> {
    [words(cfg), sent(cfg), received(cfg)].concat()
}
