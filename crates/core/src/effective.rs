//! What an action is at one place, after everything that the owner changed about it. Whoever shows an
//! action, runs it or lets it happen takes it from here. `contracts/artifact` has the words.

use std::collections::{BTreeMap, BTreeSet};

use crate::artifact::{
    Choice, Condition, Input, Limit, Of, Reach, Titled, Type, Value, ValueTitles, Values, Who,
    check_choice, check_input, says,
};

/// In a fixed text it stands for the version that the yes is about.
const VERSION: &str = "{version}";

/// Only an explicit declaration can give plain words their own permission.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Effect {
    Comment,
    Merge,
    #[default]
    Change,
}

/// An action as its artifact type describes it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Action {
    pub effect: Option<Effect>,
    pub name: String,
    pub title: String,
    pub says: String,
    pub inputs: Vec<Input>,
    pub changes: String,
    pub protects: String,
    pub risk: Option<String>,
    pub did_it: bool,
    pub seen_by_others: bool,
    pub can_be_undone: bool,
    pub suggests: Vec<Condition>,
    /// They stand in every rule, whatever the owner chooses.
    pub always: Vec<Condition>,
    /// If one of them is known not to hold, the action cannot work. They allow nothing.
    pub possible_if: Vec<Condition>,
    /// The fields that it changes itself.
    pub sets: Vec<String>,
    /// How to tell what became of it, if its program can answer that it only asked.
    pub later: Option<Later>,
    pub choices: Vec<Ready>,
    /// Somebody else can do something because of it, such as a bot that reads a comment.
    pub can_ask: bool,
    /// How a part can end, if its artifact type can follow one by its name.
    pub parts: Option<BTreeSet<String>>,
}

/// What is different for the owner, for one artifact type.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Override {
    pub defaults: Overlay,
    /// By the place as the owner wrote it. Upper and lower case do not matter.
    pub places: BTreeMap<String, Overlay>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Overlay {
    pub settings: Values,
    pub fields: BTreeMap<String, OfField>,
    pub actions: BTreeMap<String, OfAction>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct OfField {
    pub title: Option<String>,
    pub value_titles: ValueTitles,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct OfAction {
    pub hide: Option<bool>,
    pub title: Option<String>,
    pub says: Option<String>,
    pub does: Option<String>,
    pub with: Values,
    pub starts: Values,
    pub later: OfLater,
    /// Without what the artifact type always asks for, and without the inputs that an agent may choose freely.
    pub who: Option<Choice>,
}

/// What stands in it counts instead of what a wider layer or the artifact type says, each on its own.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OfLater {
    pub part: Option<String>,
    pub also: Option<Vec<String>>,
    pub happened: Option<Vec<Condition>>,
    pub failed: Option<Vec<Condition>>,
    pub minutes: Option<u32>,
    pub flaky: Option<Vec<String>>,
    pub real: Option<Vec<String>>,
}

impl OfLater {
    fn over(&mut self, wider: &Self) {
        let Self {
            part,
            also,
            happened,
            failed,
            minutes,
            flaky,
            real,
        } = wider;
        fn or<T: Clone>(mine: &mut Option<T>, wider: &Option<T>) {
            if mine.is_none() {
                mine.clone_from(wider);
            }
        }
        or(&mut self.part, part);
        or(&mut self.also, also);
        or(&mut self.happened, happened);
        or(&mut self.failed, failed);
        or(&mut self.minutes, minutes);
        or(&mut self.flaky, flaky);
        or(&mut self.real, real);
    }
}

impl From<&Later> for OfLater {
    fn from(later: &Later) -> Self {
        Self {
            part: later.part.clone(),
            also: Some(later.also.clone()),
            happened: Some(later.happened.clone()),
            failed: Some(later.failed.clone()),
            minutes: Some(later.minutes),
            flaky: Some(later.flaky.clone()),
            real: Some(later.real.clone()),
        }
    }
}

impl Override {
    pub fn at(&self, place: &str) -> Option<&Overlay> {
        let place = place.to_lowercase();
        let mut all = self.places.iter();
        all.find(|(name, _)| name.to_lowercase() == place)
            .map(|(_, overlay)| overlay)
    }

    /// Whether the owner hid an action of this name there, also if its artifact type has none any more.
    pub fn hides(&self, name: &str, place: &str) -> bool {
        let layers = self.layers(Place::At(place)).into_iter().rev();
        let mut said = layers.filter_map(|(_, overlay)| overlay.actions.get(name)?.hide);
        said.next().unwrap_or(false)
    }

    /// The widest one first.
    fn layers(&self, place: Place<'_>) -> Vec<(Layer, &Overlay)> {
        let of_place = match place {
            Place::At(place) => self.at(place),
            Place::Everywhere | Place::Unknown => None,
        };
        let of_place = of_place.map(|overlay| (Layer::Place, overlay));
        [(Layer::Everywhere, &self.defaults)]
            .into_iter()
            .chain(of_place)
            .collect()
    }
}

/// Where an artifact is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Where {
    /// What its last reading said.
    pub place: Option<String>,
    /// Another one that counted before, until the owner confirms the new one.
    pub before: Option<String>,
}

impl Where {
    /// After a reading that says this.
    pub fn after(&self, said: Option<&str>) -> Self {
        let counted = self.counted();
        let is_same = counted.is_none() || said.is_some_and(|said| self.is_known_at(said));
        Self {
            place: said.map(Into::into),
            before: counted.filter(|_| !is_same).map(Into::into),
        }
    }

    /// The only place that can count without another word of the owner, now or after the next reading.
    /// If there is none, the next reading can name any.
    pub fn counted(&self) -> Option<&str> {
        self.before.as_deref().or(self.place.as_deref())
    }

    /// Where it is now, if that waits for the owner's word.
    pub fn waits_at(&self) -> Option<&str> {
        self.place.as_deref().filter(|_| self.before.is_some())
    }

    pub fn is_known_at(&self, place: &str) -> bool {
        let counted = self.counted().map(str::to_lowercase);
        counted == Some(place.to_lowercase())
    }

    pub fn counts(&self) -> Place<'_> {
        match (&self.place, &self.before) {
            (Some(place), None) => Place::At(place),
            _ => Place::Unknown,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Effective {
    /// What the owner, rules and agents call it.
    pub name: String,
    /// The action of the artifact type that its program gets.
    pub runs: String,
    /// The action of the artifact type that nobody can reach here any more, because this one took its place.
    pub stands_in_for: Option<String>,
    pub title: String,
    pub says: String,
    /// What somebody can still say about it. The fixed ones are not here.
    pub inputs: Vec<Input>,
    pub fixed: Vec<(Input, Value)>,
    /// What a form begins with, and what counts if an agent leaves it out.
    pub starts: Values,
    pub changes: String,
    pub protects: String,
    pub risk: Option<String>,
    pub did_it: bool,
    pub seen_by_others: bool,
    pub can_be_undone: bool,
    pub suggests: Vec<Condition>,
    pub always: Vec<Condition>,
    pub possible_if: Vec<Condition>,
    pub sets: Vec<String>,
    /// Its outcome comes later, and this says how to tell.
    pub later: Option<Later>,
    /// Its program tells asked from done, because the artifact type has an outcome to come for what it runs.
    pub tells_asked: bool,
    pub choices: Vec<Ready>,
    pub can_ask: bool,
    /// Its artifact type can follow a part by its name.
    pub has_parts: bool,
    /// What nobody can compare any more once this one, which only asks for something, was sent.
    pub unprotected: Option<String>,
    /// What the owner chose for everywhere or for this place.
    pub who: Option<Choice>,
    /// Where each of its values comes from. One that is not here is the artifact type's.
    pub from: BTreeMap<String, Layer>,
    /// The settings of the artifact type that are other ones here. Its program gets them too, so a yes is also for
    /// them.
    pub settings: Values,
    /// The owner changed something about it here, besides who may trigger it.
    pub changed: bool,
    /// Nobody knows for sure where this is, and at some place it is another one, or there is none. So only
    /// the owner can do it.
    pub may_differ: bool,
    /// Why nobody can do it any more, such as that the artifact type lost what it needs.
    pub rests: Option<String>,
}

/// Where somebody wants to know what an action is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place<'a> {
    /// Nowhere in particular, such as in the settings, or the artifact type has no places.
    Everywhere,
    /// As the artifact type says it, such as `github.com/acme/site`.
    At(&'a str),
    /// The artifact type has places, and nobody knows this one for sure.
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layer {
    Kind,
    Everywhere,
    Place,
}

/// How to tell what became of an action that only asks.
#[derive(Clone, Debug, PartialEq)]
pub struct Later {
    /// The part that tells how it went.
    pub part: Option<String>,
    /// Other parts of the same request. They only tell why it failed.
    pub also: Vec<String>,
    /// All of them together. Without any, that its part passed.
    pub happened: Vec<Condition>,
    /// Proves it too: how the action that this one stands in for tells that it happened.
    pub instead: Vec<Condition>,
    pub failed: Vec<Condition>,
    /// After that long without an outcome there was no answer.
    pub minutes: u32,
    /// Outcomes of the artifact type, or names in `also`.
    pub flaky: Vec<String>,
    pub real: Vec<String>,
}

/// So long nobody says that there was no answer, if nothing else is said.
pub const MINUTES: u32 = 60;

/// A whole choice under one name, which an artifact type offers for "by itself".
#[derive(Clone, Debug, PartialEq)]
pub struct Ready {
    pub name: String,
    pub title: String,
    pub says: String,
    pub conditions: Vec<Condition>,
}

/// How often a rule asks once more after a failure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Again {
    /// All of them for one version together.
    pub tries: u32,
    /// Before the second one. Each later pause is three times as long.
    pub minutes: u32,
}

impl Effective {
    /// Whatever its program says, it only asked.
    pub fn only_asks(&self) -> bool {
        self.later.is_some() && !self.tells_asked
    }
}

impl Later {
    /// It only reports about what was asked for, and says nothing about the content.
    pub fn is_own(&self, part: &str) -> bool {
        self.part.iter().chain(&self.also).any(|own| own == part)
    }

    /// Every part that says something about it, the one that tells how it went first.
    pub fn parts(&self) -> impl Iterator<Item = &String> {
        let conditions = self.happened.iter().chain(&self.failed);
        let named = conditions.filter_map(|one| match &one.of {
            Of::Part(name) => Some(name),
            Of::Field(_) => None,
        });
        let all: BTreeSet<_> = named.chain(&self.also).collect();
        let part = self.part.as_ref();
        part.into_iter()
            .chain(all.into_iter().filter(move |name| Some(*name) != part))
    }
}

impl Default for Again {
    fn default() -> Self {
        Self {
            tries: 3,
            minutes: 5,
        }
    }
}

/// One run of something that an artifact is made of, such as a check of a pull request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part {
    pub name: String,
    pub version: String,
    /// Another one for each new run.
    pub run: String,
    pub state: PartState,
    pub outcome: Option<String>,
    pub link: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PartState {
    /// There is no run for this version. Only a condition says it, and never a reading.
    Missing,
    Running,
    Passed,
    Failed,
    Skipped,
}

impl PartState {
    pub const ALL: [Self; 5] = [
        Self::Missing,
        Self::Running,
        Self::Passed,
        Self::Failed,
        Self::Skipped,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Missing => "missing",
            Self::Running => "running",
            Self::Passed => "passed",
            Self::Failed => "failed",
            Self::Skipped => "skipped",
        }
    }
}

/// What the maker of an artifact type says.
#[derive(Clone, Copy, Debug)]
pub struct OfKind<'a> {
    pub actions: &'a [Action],
    /// How it opens a new one. It is not among the actions, because those are for what is there.
    pub creates: Option<&'a Action>,
    pub fields: &'a [Titled],
    /// Each with the value that counts if the owner says none.
    pub settings: &'a [(Input, Value)],
}

/// Everything that counts at one place.
#[derive(Clone, Debug, PartialEq)]
pub struct Resolved {
    pub actions: Vec<Effective>,
    /// How the artifact type opens a new one here, if it can and the owner did not hide it.
    pub creates: Option<Effective>,
    /// What they would be, but nobody can reach them there.
    pub hidden: Vec<Effective>,
    /// With the owner's words for them.
    pub fields: Vec<Titled>,
    /// All that a program needs to know from the owner.
    pub settings: Values,
}

impl Resolved {
    /// With the one that opens something new.
    pub fn all(&self) -> impl Iterator<Item = &Effective> {
        self.actions.iter().chain(&self.creates)
    }

    pub fn action(&self, name: &str) -> Option<&Effective> {
        self.all().find(|one| one.name == name)
    }
}

/// The only way to an action of an artifact type. What checks an override, what tells the owner about it and what
/// runs an action all take it from here.
pub fn resolve(kind: OfKind<'_>, over: Option<&Override>, place: Place<'_>) -> Resolved {
    let layers = over.map_or_else(Vec::new, |over| over.layers(place));
    let settings = settings(kind.settings, &layers);
    let differ = (kind.settings.iter())
        .filter(|(input, value)| settings.get(&input.name) != Some(value))
        .filter_map(|(input, _)| settings.get_key_value(&input.name));
    let differ: Values = differ
        .map(|(name, value)| (name.clone(), value.clone()))
        .collect();
    let own_ones: Vec<_> = kind.actions.iter().chain(kind.creates).collect();
    let of_kind: Vec<_> = own_ones.iter().map(|one| &*one.name).collect();
    let own: BTreeSet<_> = (layers.iter())
        .flat_map(|(_, overlay)| overlay.actions.keys().map(String::as_str))
        .filter(|name| !of_kind.contains(name))
        .collect();
    let said: Vec<_> = (of_kind.into_iter().chain(own))
        .map(|name| Said::of(name, &layers))
        .collect();
    // Each place that this could be.
    let could_be: Vec<_> = (over.iter())
        .filter(|_| place == Place::Unknown)
        .flat_map(|over| over.places.keys())
        .map(|place| resolve(kind, over, Place::At(place)))
        .collect();
    let all = said.iter().map(|one| {
        let mut action = one.resulting(kind, &said);
        if let Some(why) = kind.creates.and_then(|creates| one.no_create(creates)) {
            action.rests = Some(why);
        }
        action.changed |= !differ.is_empty();
        action.settings.clone_from(&differ);
        if action.rests.is_none()
            && let Some(choice) = one.who
        {
            match action.choice(choice.clone(), kind.fields) {
                // An exception for the place could forbid it.
                Ok(choice) => action.who = Some(choice).filter(|_| place != Place::Unknown),
                Err(why) => action.rests = Some(why),
            }
        }
        action.may_differ = could_be.iter().any(|there| {
            let there = there.action(one.name);
            there.is_none_or(|there| !there.is_like_besides_who(&action))
        });
        (one.hide, action)
    });
    let (hidden, actions): (Vec<_>, Vec<_>) = all.partition(|(hide, _)| *hide);
    let actions_of = |all: Vec<(bool, Effective)>| all.into_iter().map(|(_, one)| one).collect();
    let mut actions: Vec<Effective> = actions_of(actions);
    let is_new = |one: &mut Effective| kind.creates.is_some_and(|new| new.name == one.name);
    let creates = actions.extract_if(.., is_new).next();
    Resolved {
        actions,
        creates,
        hidden: actions_of(hidden),
        fields: fields(kind.fields, &layers),
        settings,
    }
}

fn fields(kind: &[Titled], layers: &[(Layer, &Overlay)]) -> Vec<Titled> {
    let mut all = kind.to_vec();
    for (_, overlay) in layers {
        for one in &mut all {
            let Some(said) = overlay.fields.get(&one.field.name) else {
                continue;
            };
            if let Some(title) = &said.title {
                one.title.clone_from(title);
            }
            let titles = said.value_titles.iter();
            let known = titles.filter(|(value, _)| one.values.contains(value));
            (one.value_titles).extend(known.map(|(value, title)| (value.clone(), title.clone())));
        }
    }
    all
}

fn settings(kind: &[(Input, Value)], layers: &[(Layer, &Overlay)]) -> Values {
    let all = kind.iter().map(|(input, value)| {
        let said = layers.iter().rev();
        let mut said = said.filter_map(|(_, overlay)| overlay.settings.get(&input.name));
        let value = said.find(|value| input.takes(value)).unwrap_or(value);
        (input.name.clone(), value.clone())
    });
    all.collect()
}

/// Everything that the layers say about one action.
struct Said<'a> {
    name: &'a str,
    hide: bool,
    title: Option<&'a String>,
    says: Option<&'a String>,
    does: &'a str,
    with: BTreeMap<&'a String, &'a Value>,
    starts: BTreeMap<&'a String, &'a Value>,
    later: OfLater,
    who: Option<&'a Choice>,
    from: BTreeMap<String, Layer>,
}

impl<'a> Said<'a> {
    fn nothing(name: &'a str, does: &'a str) -> Self {
        Self {
            name,
            hide: false,
            title: None,
            says: None,
            does,
            with: BTreeMap::new(),
            starts: BTreeMap::new(),
            later: OfLater::default(),
            who: None,
            from: BTreeMap::new(),
        }
    }

    fn of(name: &'a str, layers: &[(Layer, &'a Overlay)]) -> Self {
        let mut all = Self::nothing(name, name);
        for (layer, overlay) in layers {
            let Some(one) = overlay.actions.get(name) else {
                continue;
            };
            if let Some(does) = &one.does {
                // Words and values for one thing say nothing true about another one.
                if all.does != does {
                    all = Self {
                        hide: all.hide,
                        ..Self::nothing(name, does)
                    };
                }
                all.from.insert("does".into(), *layer);
            }
            all.hide = one.hide.unwrap_or(all.hide);
            all.title = one.title.as_ref().or(all.title);
            all.says = one.says.as_ref().or(all.says);
            all.who = one.who.as_ref().or(all.who);
            all.with.extend(&one.with);
            all.starts.extend(&one.starts);
            let wider = std::mem::replace(&mut all.later, one.later.clone());
            all.later.over(&wider);
            let whole = [
                ("title", one.title.is_some()),
                ("says", one.says.is_some()),
                ("later", one.later != OfLater::default()),
                ("who", one.who.is_some()),
            ];
            let whole = whole.into_iter().filter(|(_, is)| *is);
            let mut from: Vec<_> = whole.map(|(key, _)| key.to_owned()).collect();
            from.extend(one.with.keys().map(|name| format!("with.{name}")));
            from.extend(one.starts.keys().map(|name| format!("starts.{name}")));
            (all.from).extend(from.into_iter().map(|key| (key, *layer)));
        }
        all
    }

    /// `all` is what is said about every action here.
    fn resulting(&self, kind: OfKind<'_>, all: &[Self]) -> Effective {
        let own_ones = kind.actions.iter().chain(kind.creates);
        let named = |name: &str| own_ones.clone().find(|one| one.name == name);
        let replaced = named(self.name).filter(|_| self.does != self.name);
        let runs = named(self.does);
        let mut one = of_kind(&runs.or(replaced).cloned().unwrap_or_default());
        let title = self.title.or(replaced.map(|of| &of.title));
        if let Some(title) = title {
            one.title.clone_from(title);
        } else if runs.is_none() {
            one.title = self.name.into();
        }
        if let Some(says) = self.says {
            one.says.clone_from(says);
        }
        one.name = self.name.into();
        one.runs = self.does.into();
        one.changed = self.from.keys().any(|key| key != "who");
        one.from.clone_from(&self.from);
        one.stands_in_for = replaced.map(|of| of.name.clone());
        let is_replaced = |other: &Self| {
            other.name == self.does && other.name != self.name && other.does != other.name
        };
        if runs.is_none() {
            one.rests = Some(match self.does == self.name {
                true => no_such_action(self.name),
                false => format!("The artifact type has no action `{}`.", self.does),
            });
            return one;
        }
        if all.iter().any(is_replaced) {
            let does = self.does;
            let why = format!("Something else stands in for `{does}` here, so nothing can run it.");
            one.rests = Some(why);
            return one;
        }
        let filled = self.fill(&mut one);
        let asks = self.asks(&mut one, runs, kind.fields);
        if let Err(why) = filled.and(asks) {
            one.rests = Some(why);
        }
        if let Some(replaced) = replaced {
            one.meets(replaced);
        }
        one
    }

    /// Why this cannot be, because `creates` opens what is not there yet.
    fn no_create(&self, creates: &Action) -> Option<String> {
        let name = &*creates.name;
        if self.name != name {
            let why = || format!("`{name}` opens something new, so no other action can run it.");
            return (self.does == name).then(why);
        }
        let version = |value: &&Value| matches!(value, Value::Text(text) if text.contains(VERSION));
        if self.does != name {
            Some(format!(
                "`{name}` opens something new, so nothing else can stand in for it."
            ))
        } else if self.who.is_some_and(|choice| choice.who != Who::Owner) {
            Some(format!(
                "Who may open something new is chosen in the settings of a project, because that names the \
                 place and the author. So `who` of `{name}` can only be the owner here."
            ))
        } else if self.with.values().chain(self.starts.values()).any(version) {
            Some(format!(
                "Nothing is there before `{name}`, so {VERSION} stands for nothing."
            ))
        } else {
            None
        }
    }

    /// Makes a request of it, if the owner said how to tell what became of it.
    fn asks(
        &self,
        one: &mut Effective,
        runs: Option<&Action>,
        fields: &[Titled],
    ) -> Result<(), String> {
        let Some(runs) = runs.filter(|_| self.later != OfLater::default()) else {
            return Ok(());
        };
        let mut said = self.later.clone();
        if let Some(later) = &runs.later {
            said.over(&later.into());
        } else if !runs.can_ask {
            return Err(format!(
                "Nobody else does anything because of `{}`, so it has no `later`.",
                runs.name
            ));
        }
        let later = Later {
            part: said.part,
            also: said.also.unwrap_or_default(),
            happened: said.happened.unwrap_or_default(),
            instead: vec![],
            failed: said.failed.unwrap_or_default(),
            minutes: said.minutes.unwrap_or(MINUTES),
            flaky: said.flaky.unwrap_or_default(),
            real: said.real.unwrap_or_default(),
        };
        if later.part.is_none() && later.happened.is_empty() {
            return Err("`later` needs `part` or `happened`.".into());
        }
        if later.parts().next().is_some() && runs.parts.is_none() {
            return Err(NO_PARTS.into());
        }
        for condition in later.happened.iter().chain(&later.failed) {
            condition.fits(fields)?;
        }
        let known = |word: &&String| {
            later.also.contains(word) || runs.parts.as_ref().is_some_and(|all| all.contains(*word))
        };
        if let Some(word) = later
            .flaky
            .iter()
            .chain(&later.real)
            .find(|one| !known(one))
        {
            return Err(format!(
                "`{word}` is no way that a part of this artifact type can end, and is not in `also`."
            ));
        }
        one.later = Some(later);
        Ok(())
    }

    fn fill(&self, one: &mut Effective) -> Result<(), String> {
        let runs = self.does;
        let find = |inputs: &[Input], name: &str| inputs.iter().position(|it| it.name == name);
        for (name, value) in &self.with {
            let Some(at) = find(&one.inputs, name) else {
                return Err(format!("`{runs}` has no input `{name}`."));
            };
            let input = one.inputs.remove(at);
            if !input.entries.is_empty() {
                return Err(format!("`{name}` names an entry, so it cannot be fixed."));
            }
            if !input.takes(value) {
                return Err(format!("`{name}` cannot be this value."));
            }
            one.fixed.push((input, (*value).clone()));
        }
        for (name, value) in &self.starts {
            let input = find(&one.inputs, name).map(|at| &one.inputs[at]);
            let Some(input) = input else {
                return Err(format!(
                    "`{runs}` has no input `{name}` that is still open."
                ));
            };
            if !input.takes(value) {
                return Err(format!("`{name}` cannot begin with this value."));
            }
            one.starts.insert((*name).clone(), (*value).clone());
        }
        Ok(())
    }
}

impl Effective {
    /// What stands in for an action has to meet what both need. What the replaced one protects is not
    /// said, because its program does not run.
    fn meets(&mut self, replaced: &Action) {
        for (all, more) in [
            (&mut self.always, &replaced.always),
            (&mut self.possible_if, &replaced.possible_if),
        ] {
            let more: Vec<_> = more.iter().filter(|one| !all.contains(one)).collect();
            all.extend(more.into_iter().cloned());
        }
        let risks = [replaced.risk.as_ref(), self.risk.as_ref()];
        let risks: Vec<_> = risks.into_iter().flatten().map(String::as_str).collect();
        self.risk = (!risks.is_empty()).then(|| risks.join(" "));
        self.seen_by_others |= replaced.seen_by_others;
        self.can_be_undone &= replaced.can_be_undone;
        self.suggests.clone_from(&replaced.suggests);
        self.choices.clone_from(&replaced.choices);
        if let (Some(later), Some(real)) = (&mut self.later, &replaced.later) {
            later.instead.clone_from(&real.happened);
        }
        let mut texts = self
            .fixed
            .iter()
            .filter_map(|(input, value)| text(input, value));
        let title = &self.title;
        self.unprotected = Some(match texts.any(|text| text.contains(VERSION)) {
            true => format!(
                "The version goes along with “{title}”, and only the bot that gets it can compare it."
            ),
            false => format!("“{title}” then happens with whatever is there when it runs."),
        });
    }

    /// The same for everybody, wherever its values come from.
    pub fn is_like(&self, other: &Self) -> bool {
        let from = &self.from;
        *self
            == Self {
                from: from.clone(),
                changed: self.changed,
                ..other.clone()
            }
    }

    fn is_like_besides_who(&self, other: &Self) -> bool {
        let who = other.who.clone();
        Self {
            who,
            ..self.clone()
        }
        .is_like(other)
    }

    /// A choice of the owner with everything that the artifact type asks for besides. What an agent may say is
    /// open where the owner said nothing. By itself nobody says anything, so there it is an error.
    pub fn choice(&self, mut choice: Choice, fields: &[Titled]) -> Result<Choice, String> {
        if choice.who == Who::Owner {
            return Ok(choice);
        }
        let ready = match &choice.ready {
            None => &vec![],
            Some(name) => {
                let mut all = self.choices.iter();
                let one = all.find(|one| one.name == *name);
                &one.ok_or_else(|| format!("It has no choice `{name}`."))?
                    .conditions
            }
        };
        for one in ready.iter().chain(&self.always) {
            if !choice.conditions.contains(one) {
                choice.conditions.push(one.clone());
            }
        }
        if choice.who != Who::ByItself {
            for input in &self.inputs {
                let limit = choice.input.entry(input.name.clone());
                limit.or_insert(Limit::Open);
            }
        }
        let mut parts = (choice.conditions.iter()).filter_map(|one| match &one.of {
            Of::Part(name) => Some(name),
            Of::Field(_) => None,
        });
        if parts.clone().next().is_some() && !self.has_parts {
            return Err(NO_PARTS.into());
        }
        let later = self.later.as_ref();
        if let Some(own) = parts.find(|part| {
            self.stands_in_for.is_some() && later.is_some_and(|later| later.is_own(part))
        }) {
            return Err(format!(
                "“{own}” only tells how this went, so it says nothing about whether it may happen."
            ));
        }
        match (later, choice.again) {
            (None, Some(_)) => return Err("Only what asks for something is tried again.".into()),
            (Some(_), None) if choice.who == Who::ByItself => {
                choice.again = Some(Again::default());
            }
            _ => {}
        }
        check_choice(&choice, &self.inputs, fields)?;
        Ok(choice)
    }

    /// The whole choice in words.
    pub fn rule(&self, choice: &Choice, reach: Reach<'_>, fields: &[Titled]) -> String {
        let said = says(choice, reach, &self.title, &self.inputs, fields);
        match self
            .unprotected
            .as_ref()
            .filter(|_| choice.who != Who::Owner)
        {
            Some(more) => format!("{said} {more}"),
            None => said,
        }
    }

    pub fn all_inputs(&self) -> Vec<Input> {
        let fixed = self.fixed.iter().map(|(input, _)| input);
        self.inputs.iter().chain(fixed).cloned().collect()
    }

    /// What keeps it from working, as far as this reading knows. What nobody knows keeps nothing away.
    pub fn impossible(&self, now: &Values) -> Option<&Condition> {
        let mut all = self.possible_if.iter();
        all.find(|one| one.holds(now) == Some(false))
    }

    /// Only the open words of a draft. Fixed inputs are the owner's own words,
    /// sometimes an exact command that another program expects.
    pub fn attribute(&self, given: &mut Values, account: Option<&str>) -> Result<(), String> {
        let line = credit(account);
        for field in &self.inputs {
            if field.of == Type::LongText
                && let Some(Value::Text(body)) = given.get_mut(&field.name)
            {
                if body.trim().is_empty() {
                    return Err(format!("{} has no words.", field.title));
                }
                body.insert_str(0, &line);
            }
        }
        check_input(&self.inputs, given)
    }

    /// Never silently change an edited or older draft after the owner saw it.
    pub fn check_credit(&self, given: &Values, account: Option<&str>) -> Result<(), String> {
        let line = credit(account);
        for field in &self.inputs {
            if field.of == Type::LongText
                && let Some(Value::Text(body)) = given.get(&field.name)
                && body
                    .strip_prefix(&line)
                    .is_none_or(|rest| rest.trim().is_empty())
            {
                return Err(format!(
                    "Keep “{}” on the first line, then a blank line and the message.",
                    line.trim_end()
                ));
            }
        }
        Ok(())
    }

    /// Compare commands against the draft itself. An owner command starting
    /// with “From” would otherwise catch every comment.
    pub fn draft_body(&self, given: &Values, account: Option<&str>) -> Values {
        let mut words = given.clone();
        let line = credit(account);
        for field in &self.inputs {
            if field.of == Type::LongText
                && let Some(Value::Text(body)) = words.get_mut(&field.name)
                && body.starts_with(&line)
            {
                body.drain(..line.len());
            }
        }
        words
    }

    /// What the program gets: what somebody said, and what is fixed, for this version.
    pub fn sent(&self, given: &Values, version: &str) -> Result<Values, String> {
        check_input(&self.inputs, given)?;
        let mut all = given.clone();
        for (input, value) in &self.fixed {
            let value = at_version(input, value, version);
            if !input.takes(&value) {
                return Err(format!("{} cannot be this value.", input.title));
            }
            all.insert(input.name.clone(), value);
        }
        Ok(all)
    }

    /// What is fixed, as the program gets it for this version. Without a version it is as the owner wrote it.
    pub fn fixed_at(&self, version: Option<&str>) -> Values {
        let fixed = self.fixed.iter().map(|(input, value)| {
            let value = version.map_or_else(|| value.clone(), |one| at_version(input, value, one));
            (input.name.clone(), value)
        });
        fixed.collect()
    }

    /// The part of it that somebody said.
    pub fn given(&self, sent: &Values) -> Values {
        let mut given = sent.clone();
        given.retain(|name, _| self.inputs.iter().any(|input| input.name == *name));
        given
    }
}

fn credit(account: Option<&str>) -> String {
    let safe = |name: &&str| {
        !name.is_empty()
            && !name.contains(['/', '@', '<', '>', '[', ']', '{', '}'])
            && !name.chars().any(char::is_control)
    };
    match account.map(str::trim).filter(safe) {
        Some(name) => format!("From Orchard, for {name}\n\n"),
        None => "From Orchard\n\n".into(),
    }
}

fn at_version(input: &Input, value: &Value, version: &str) -> Value {
    match text(input, value) {
        Some(text) => Value::Text(text.replace(VERSION, version)),
        None => value.clone(),
    }
}

fn text<'a>(input: &Input, value: &'a Value) -> Option<&'a String> {
    match value {
        Value::Text(text) if matches!(input.of, Type::Text | Type::LongText) => Some(text),
        _ => None,
    }
}

/// The title of another action here that these words would trigger as well, because the owner gave it the
/// same ones. An agent that writes them would go around the owner's choice for that action, also if it is
/// hidden. Whose action the words belong to makes no difference, only its own ones are no other order. It can
/// do that with each action that others listen to. That holds also for an action that the agent may
/// trigger: as a comment, its words would pass by `everyHours` and by the conditions of its rule.
pub fn same_as(
    kind: &[Action],
    over: &Override,
    place: Place<'_>,
    (action, given): (&Effective, &Values),
) -> Option<String> {
    let mut stacks = vec![over.layers(place)];
    if place == Place::Unknown {
        let all = over.places.keys();
        stacks.extend(all.map(|place| over.layers(Place::At(place))));
    }
    let heard = |name: &str| kind.iter().any(|one| one.name == name && one.can_ask);
    let written: Vec<_> = (given.values())
        .filter_map(|value| match value {
            Value::Text(text) => Some(lines(text)),
            _ => None,
        })
        .flatten()
        .collect();
    for layers in stacks {
        let own = (layers.iter()).flat_map(|(_, overlay)| overlay.actions.keys());
        let names: BTreeSet<_> = own.map(String::as_str).collect();
        for name in names {
            let said = Said::of(name, &layers);
            let of_kind = kind.iter().find(|one| one.name == name);
            if name == action.name
                || said.does != action.runs && !(heard(said.does) && heard(&action.runs))
            {
                continue;
            }
            let texts = said.with.values().chain(said.starts.values());
            let signs = texts.filter_map(|value| match value {
                Value::Text(text) => Some(signs(text)),
                _ => None,
            });
            let signs: Vec<_> = signs.flatten().collect();
            if (written.iter()).any(|line| signs.iter().any(|sign| has(line, sign))) {
                let title = of_kind.map(|one| &one.title).or(said.title);
                return Some(title.map_or(name, String::as_str).into());
            }
        }
    }
    None
}

/// A slash command or mention can address a bot even when no later outcome was declared.
pub fn addresses_a_bot(values: &Values) -> bool {
    values.values().any(|one| match one {
        Value::Text(text) => signs(&crate::needs_person::without_links(&text.to_lowercase()))
            .iter()
            .any(|word| word.starts_with(['/', '@'])),
        _ => false,
    })
}

/// How to recognize the orders in a text, whatever else stands in them: by each command such as `/merge`
/// and each mention, and by the first word of each line. Without its options an order can do the same.
/// One that begins with the version and has neither could be anything, so its sign is in every text.
fn signs(text: &str) -> Vec<String> {
    let alone = |line: &String| line.is_empty() || line == VERSION;
    let mut said: Vec<_> = lines(text).filter(|line| !alone(line)).collect();
    if said.is_empty() {
        said.push(VERSION.into());
    }
    said.iter().flat_map(|line| signs_of(line)).collect()
}

fn signs_of(line: &str) -> Vec<String> {
    let mut signs: Vec<String> = Vec::new();
    for (at, sign) in line.match_indices(['/', '@']) {
        let after = &line[at + 1..];
        let end = after.find(|c: char| !c.is_alphanumeric() && !"-_".contains(c));
        let name = &after[..end.unwrap_or(after.len())];
        if !name.is_empty() && !line[..at].ends_with(|c: char| c.is_ascii_alphanumeric()) {
            signs.push(format!("{sign}{name}"));
        }
    }
    let first = line.split(' ').next().unwrap_or_default();
    let word = first.split(VERSION).next().unwrap_or_default();
    let word = word.trim_start_matches(|c: char| !c.is_alphanumeric() && !"/@".contains(c));
    let word = word.trim_end_matches(|c: char| c.is_ascii_punctuation() && !"+=".contains(c));
    match (word, signs.is_empty()) {
        ("", true) if first.contains(VERSION) => signs.push(String::new()),
        ("", true) => signs.push(first.into()),
        ("", false) => {}
        (word, _) if word.starts_with(['/', '@']) => {}
        (word, _) => signs.push(word.into()),
    }
    signs
}

/// At the beginning of a word, whatever stands before it, such as a quote or a comment of HTML. Bots read
/// a mention everywhere.
fn has(line: &str, sign: &str) -> bool {
    line.match_indices(sign).any(|(at, _)| {
        !sign.starts_with(char::is_alphanumeric) && !sign.starts_with('/')
            || !line[..at].ends_with(|c: char| c.is_ascii_alphanumeric())
    })
}

/// Its lines as a bot may read them: in small letters, with single spaces and nothing that nobody sees.
fn lines(text: &str) -> impl Iterator<Item = String> {
    let unseen = |c: char| {
        matches!(c, '\u{ad}' | '\u{61c}' | '\u{180e}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}' | '\u{fe00}'..='\u{fe0f}' | '\u{feff}')
    };
    let ends = [
        '\n', '\r', '\u{b}', '\u{c}', '\u{85}', '\u{2028}', '\u{2029}',
    ];
    text.split(ends).map(move |line| {
        let seen: String = line.chars().filter(|c| !unseen(*c)).collect();
        let words: Vec<_> = seen.split_whitespace().collect();
        words.join(" ").to_lowercase()
    })
}

fn of_kind(action: &Action) -> Effective {
    let Action {
        effect: _,
        name,
        title,
        says,
        inputs,
        changes,
        protects,
        risk,
        did_it,
        seen_by_others,
        can_be_undone,
        suggests,
        always,
        possible_if,
        sets,
        later,
        choices,
        can_ask,
        parts,
    } = action.clone();
    Effective {
        runs: name.clone(),
        name,
        stands_in_for: None,
        title,
        says,
        inputs,
        fixed: vec![],
        starts: Values::new(),
        changes,
        protects,
        risk,
        did_it,
        seen_by_others,
        can_be_undone,
        suggests,
        always,
        possible_if,
        sets,
        tells_asked: later.is_some(),
        later,
        choices,
        can_ask,
        has_parts: parts.is_some(),
        unprotected: None,
        who: None,
        from: BTreeMap::new(),
        settings: Values::new(),
        changed: false,
        may_differ: false,
        rests: None,
    }
}

const NO_PARTS: &str = "The artifact type can tell nothing about one part, such as a job.";

fn no_such_action(name: &str) -> String {
    format!(
        "The artifact type has no action `{name}`. For one of your own, say in `does` what runs."
    )
}

/// Something in an override that does not fit its artifact type.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Misfit {
    /// Its keys from the outside to the inside, such as `defaults`, `actions`, `merge`.
    pub at: Vec<String>,
    pub why: String,
}

/// Everything that keeps an override from fitting. Each action that is named here rests.
pub fn misfits(kind: OfKind<'_>, over: &Override) -> Vec<Misfit> {
    let everywhere = (
        vec!["defaults".to_owned()],
        Place::Everywhere,
        &over.defaults,
    );
    let places = over.places.iter().map(|(name, overlay)| {
        let at = vec!["places".to_owned(), name.clone()];
        (at, Place::At(name), overlay)
    });
    let mut all: Vec<Misfit> = Vec::new();
    let mut told = BTreeSet::new();
    for (at, place, overlay) in [everywhere].into_iter().chain(places) {
        let mut add = |keys: &[&str], why: String| {
            let at = at.iter().cloned().chain(keys.iter().map(|&key| key.into()));
            all.push(Misfit {
                at: at.collect(),
                why,
            });
        };
        for (name, value) in &overlay.settings {
            let setting = kind.settings.iter().find(|(input, _)| input.name == *name);
            match setting {
                None => add(
                    &["settings", name],
                    format!("The artifact type has no setting `{name}`."),
                ),
                Some((input, _)) if !input.takes(value) => {
                    let why = format!("`{name}` cannot be this value.");
                    add(&["settings", name], why);
                }
                Some(_) => {}
            }
        }
        for (name, said) in &overlay.fields {
            let field = kind.fields.iter().find(|one| one.field.name == *name);
            let Some(field) = field else {
                add(
                    &["fields", name],
                    format!("The artifact type has no field `{name}`."),
                );
                continue;
            };
            for value in said.value_titles.keys() {
                if !field.values.contains(value) {
                    let why = format!("`{name}` has no value `{value}`.");
                    add(&["fields", name, "valueTitles", value], why);
                }
            }
        }
        for name in overlay.actions.keys() {
            let runs_something = |of: &Overlay| {
                let said = of.actions.get(name);
                said.is_some_and(|said| said.does.is_some())
            };
            let mut own_ones = kind.actions.iter().chain(kind.creates);
            let is_there = own_ones.any(|one| one.name == *name)
                || runs_something(overlay)
                || runs_something(&over.defaults);
            let why = no_such_action(name);
            if !is_there && told.insert((name.clone(), why.clone())) {
                add(&["actions", name], why);
            }
        }
        let here = resolve(kind, Some(over), place);
        let all = here.actions.into_iter().chain(here.creates);
        for one in all.chain(here.hidden) {
            if let Some(why) = one.rests
                && told.insert((one.name.clone(), why.clone()))
            {
                add(&["actions", &one.name], why);
            }
        }
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::artifact::{Asker, Field, No, Of, Standing, Test};

    fn yes(field: &str) -> Vec<Condition> {
        vec![Condition {
            of: Of::Field(field.into()),
            test: Test::Is(Value::YesNo(true)),
        }]
    }

    fn input(name: &str, of: Type) -> Input {
        Input {
            name: name.into(),
            title: name.into(),
            of,
            values: vec![],
            value_titles: ValueTitles::new(),
            at_least: None,
            at_most: None,
            optional: false,
            starts_with: None,
            values_from: None,
            entries: vec![],
        }
    }

    fn kind() -> [Action; 3] {
        let merge = Action {
            name: "merge".into(),
            title: "Merge".into(),
            says: "Merges it.".into(),
            inputs: vec![input("squash", Type::YesNo)],
            changes: "It is merged.".into(),
            protects: "Exactly this commit.".into(),
            risk: Some("Nobody can undo it.".into()),
            did_it: true,
            seen_by_others: true,
            suggests: yes("approved"),
            always: yes("ready"),
            possible_if: yes("open"),
            sets: vec!["state".into()],
            ..Action::default()
        };
        let comment = Action {
            name: "comment".into(),
            title: "Comment".into(),
            says: "Writes it.".into(),
            inputs: vec![input("text", Type::LongText)],
            can_be_undone: true,
            can_ask: true,
            ..Action::default()
        };
        let close = Action {
            name: "close".into(),
            title: "Close".into(),
            ..Action::default()
        };
        [merge, comment, close]
    }

    #[test]
    fn from_orchard_is_in_the_draft_and_counts_toward_the_limit() {
        let mut action = of_kind(&kind()[1]);
        action.inputs.push(input("line", Type::Text));
        let given = |text: &str| {
            Values::from([
                ("text".into(), Value::Text(text.into())),
                ("line".into(), Value::Text("line-12".into())),
            ])
        };
        let original = given("All set.");
        assert_eq!(action.sent(&original, "").unwrap(), original);
        for (name, line) in [
            (Some("kim"), "From Orchard, for kim"),
            (Some("Kim Lee"), "From Orchard, for Kim Lee"),
            (None, "From Orchard"),
            (Some("kim@example.org"), "From Orchard"),
            (Some("kim\n@here"), "From Orchard"),
        ] {
            let mut draft = original.clone();
            action.attribute(&mut draft, name).unwrap();
            assert_eq!(draft, given(&format!("{line}\n\nAll set.")));
            assert!(action.check_credit(&draft, name).is_ok());
            assert_eq!(action.draft_body(&draft, name), original);
            assert!(action.check_credit(&original, name).is_err());
            assert!(action.check_credit(&draft, Some("other")).is_err());
        }
        assert!(action.attribute(&mut given("  "), None).is_err());
        assert!(
            action
                .check_credit(&given("From Orchard\n\n"), None)
                .is_err()
        );
        let mut full = given(&"é".repeat(16_000));
        assert!(action.attribute(&mut full, Some("kim")).is_err());
    }

    fn fields() -> Vec<Titled> {
        let all = ["approved", "ready", "open", "quiet", "merged", "thrown_out"];
        let all = all.map(|name| Titled {
            field: Field {
                name: name.into(),
                of: Type::YesNo,
                per_version: false,
            },
            title: name.into(),
            values: vec![],
            value_titles: ValueTitles::new(),
        });
        all.into()
    }

    fn runs(does: &str, with: &[(&str, &str)]) -> OfAction {
        let with = with.iter();
        OfAction {
            does: Some(does.into()),
            with: with
                .map(|(name, text)| ((*name).into(), Value::Text((*text).into())))
                .collect(),
            ..OfAction::default()
        }
    }

    fn may(who: Who) -> Choice {
        Choice {
            who,
            conditions: vec![],
            input: BTreeMap::new(),
            every_hours: None,
            ready: None,
            again: None,
        }
    }

    fn overlay(actions: &[(&str, OfAction)]) -> Overlay {
        let actions = actions.iter().cloned();
        Overlay {
            actions: actions.map(|(name, one)| (name.into(), one)).collect(),
            ..Overlay::default()
        }
    }

    /// The bot merges everywhere but in the handbook, and closing is hidden everywhere but there.
    fn acme() -> Override {
        let bot = OfAction {
            title: Some("Merge with the bot".into()),
            who: Some(may(Who::ByItself)),
            ..runs("comment", &[("text", "/merge")])
        };
        let hide = |hide| OfAction {
            hide: Some(hide),
            ..OfAction::default()
        };
        let ci = runs("comment", &[("text", "/ci run")]);
        let handbook = [("merge", runs("merge", &[])), ("close", hide(false))];
        Override {
            defaults: overlay(&[("merge", bot), ("run_ci", ci), ("close", hide(true))]),
            places: [("GitHub.com/acme/Handbook".into(), overlay(&handbook))].into(),
        }
    }

    fn there(actions: &[Action], over: Option<&Override>, place: Place<'_>) -> Vec<Effective> {
        let kind = OfKind {
            actions,
            creates: None,
            fields: &fields(),
            settings: &[],
        };
        resolve(kind, over, place).actions
    }

    fn at(over: &Override, place: Place<'_>) -> BTreeMap<String, Effective> {
        let all = there(&kind(), Some(over), place).into_iter();
        all.map(|one| (one.name.clone(), one)).collect()
    }

    fn why(over: &Override) -> Vec<(String, String)> {
        let kind = OfKind {
            actions: &kind(),
            creates: None,
            fields: &fields(),
            settings: &[],
        };
        let all = misfits(kind, over).into_iter();
        all.map(|one| (one.at.join("."), one.why)).collect()
    }

    #[test]
    fn without_a_word_of_the_owner_an_action_is_what_its_kind_says() {
        let kind = kind();
        let all = there(&kind, None, Place::Everywhere);
        let names: Vec<_> = all.iter().map(|one| (&*one.name, &*one.runs)).collect();
        assert_eq!(
            names,
            [
                ("merge", "merge"),
                ("comment", "comment"),
                ("close", "close")
            ]
        );
        let (one, merge) = (&all[0], &kind[0]);
        assert_eq!(
            (&one.always, &one.possible_if, &one.suggests),
            (&merge.always, &merge.possible_if, &merge.suggests)
        );
        assert_eq!((&one.risk, &one.protects), (&merge.risk, &merge.protects));
        assert_eq!((one.stands_in_for.as_ref(), one.changed), (None, false));
        assert_eq!((one.who.as_ref(), one.rests.as_ref()), (None, None));
    }

    #[test]
    fn what_stands_in_meets_what_both_need() {
        let all = at(&acme(), Place::At("github.com/acme/site"));
        let merge = &all["merge"];
        assert_eq!(merge.runs, "comment");
        assert_eq!(merge.stands_in_for.as_deref(), Some("merge"));
        assert_eq!(merge.title, "Merge with the bot");
        assert_eq!(
            (&merge.always, &merge.possible_if),
            (&yes("ready"), &yes("open"))
        );
        assert_eq!(merge.suggests, yes("approved"));
        assert_eq!((merge.seen_by_others, merge.can_be_undone), (true, false));
        assert_eq!(merge.risk.as_deref(), Some("Nobody can undo it."));
        // A merge of somebody else is news, and this program protects no commit.
        assert_eq!(merge.sets, Vec::<String>::new());
        assert!(!merge.protects.contains("Exactly"));
        assert_eq!(merge.inputs, []);
        let sent = merge.sent(&Values::new(), "v7").unwrap_or_default();
        assert_eq!(sent["text"], Value::Text("/merge".into()));

        let choice = merge.who.as_ref().expect("the owner chose");
        assert_eq!(choice.conditions, yes("ready"));
        let now = [("ready".into(), Value::YesNo(false))].into();
        let standing = Standing {
            confirmed: true,
            ..Standing::default()
        };
        let said = choice.allows(Asker::Orchard, &Values::new(), &now, standing, None);
        assert_eq!(said, Err(No::Condition(0)));
        assert!(!all.contains_key("close"));
        assert_eq!(all["run_ci"].stands_in_for, None);
    }

    fn part(name: &str, state: PartState) -> Condition {
        Condition {
            of: Of::Part(name.into()),
            test: Test::Is(Value::Text(state.name().into())),
        }
    }

    /// The same artifact type, which knows how a part can end and what a merge in line is.
    fn asking() -> [Action; 3] {
        let mut kind = kind();
        for one in &mut kind {
            one.parts = Some(["timed_out".into(), "action_required".into()].into());
        }
        kind[0].later = Some(Later {
            part: None,
            also: vec![],
            happened: yes("merged"),
            instead: vec![],
            failed: yes("thrown_out"),
            minutes: 600,
            flaky: vec![],
            real: vec![],
        });
        kind[0].choices = vec![Ready {
            name: "agreed".into(),
            title: "When all agreed".into(),
            says: "Everybody agreed.".into(),
            conditions: yes("approved"),
        }];
        kind
    }

    fn bot() -> OfAction {
        OfAction {
            later: OfLater {
                part: Some("acme/merge".into()),
                also: Some(vec!["acme/smoke".into()]),
                flaky: Some(vec!["timed_out".into(), "acme/smoke".into()]),
                ..OfLater::default()
            },
            who: Some(Choice {
                conditions: vec![part("acme/e2e", PartState::Passed)],
                ready: Some("agreed".into()),
                ..may(Who::ByItself)
            }),
            ..runs("comment", &[("text", "/merge")])
        }
    }

    fn only(kind: &[Action], defaults: &[(&str, OfAction)], name: &str) -> Effective {
        let over = Override {
            defaults: overlay(defaults),
            ..Override::default()
        };
        let all = there(kind, Some(&over), Place::Everywhere);
        all.into_iter().find(|one| one.name == name).unwrap()
    }

    #[test]
    fn a_comment_that_asks_for_a_merge_is_a_request() {
        let merge = only(&asking(), &[("merge", bot())], "merge");
        assert_eq!(merge.rests, None);
        assert!(merge.only_asks());
        let later = merge.later.as_ref().unwrap();
        assert_eq!((later.minutes, &later.failed), (MINUTES, &vec![]));
        assert_eq!(later.instead, yes("merged"), "a real merge proves it too");
        let choice = merge.who.as_ref().unwrap();
        let both = [part("acme/e2e", PartState::Passed)].into_iter();
        let both: Vec<_> = both.chain(yes("approved")).chain(yes("ready")).collect();
        assert_eq!(choice.conditions, both);
        assert_eq!(choice.again, Some(Again::default()));
        let says = merge.rule(choice, Reach::Everywhere, &fields());
        assert!(says.contains("“acme/e2e” is “passed”"), "{says}");
        assert!(says.contains("3 times in all"), "{says}");

        // What the artifact type asks for itself is only a request if its program says so.
        assert!(!there(&asking(), None, Place::Everywhere)[0].only_asks());
    }

    #[test]
    fn how_to_tell_goes_key_by_key_and_begins_anew_with_another_thing_to_do() {
        let sooner = |minutes| OfAction {
            later: OfLater {
                minutes: Some(minutes),
                ..OfLater::default()
            },
            ..OfAction::default()
        };
        let merge = only(&asking(), &[("merge", sooner(5))], "merge");
        assert!(
            !merge.only_asks(),
            "its program still tells asked from done"
        );
        let later = merge.later.unwrap();
        assert_eq!((later.minutes, later.happened), (5, yes("merged")));
        let over = Override {
            defaults: overlay(&[("merge", bot())]),
            places: [
                ("one".into(), overlay(&[("merge", sooner(5))])),
                ("two".into(), overlay(&[("merge", runs("merge", &[]))])),
            ]
            .into(),
        };
        let later = |place| {
            let all = there(&asking(), Some(&over), Place::At(place));
            all.into_iter().next().unwrap().later.unwrap()
        };
        assert_eq!(later("one").part.as_deref(), Some("acme/merge"));
        assert_eq!(later("one").minutes, 5);
        assert_eq!((later("two").part, later("two").minutes), (None, 600));
    }

    #[test]
    fn a_request_that_could_not_be_followed_rests() {
        let rests = |kind: &[Action], name: &str, change: &dyn Fn(&mut OfAction)| {
            let mut one = bot();
            change(&mut one);
            only(kind, &[(name, one)], name).rests.unwrap_or_default()
        };
        let who = |one: &mut OfAction, condition| {
            one.who.as_mut().unwrap().conditions = vec![condition];
        };
        let fine = asking();
        assert_eq!(rests(&fine, "merge", &|_| {}), "");
        let nobody_hears = rests(&fine, "merge", &|one| {
            one.does = Some("close".into());
            one.with.clear();
        });
        assert!(nobody_hears.contains("no `later`"), "{nobody_hears}");
        let nothing = rests(&fine, "merge", &|one| one.later.part = None);
        assert!(nothing.contains("needs `part` or `happened`"), "{nothing}");
        let mut no_parts = asking();
        no_parts.iter_mut().for_each(|one| one.parts = None);
        assert_eq!(rests(&no_parts, "merge", &|_| {}), NO_PARTS);
        let only_in_who = rests(&no_parts, "merge", &|one| {
            one.later = OfLater {
                happened: Some(yes("open")),
                ..OfLater::default()
            };
        });
        assert_eq!(only_in_who, NO_PARTS);
        let unheard = rests(&fine, "merge", &|one| {
            one.later.real = Some(vec!["exploded".into()]);
        });
        assert!(unheard.contains("`exploded`"), "{unheard}");
        let nowhere = rests(&fine, "merge", &|one| {
            one.later.happened = Some(yes("nowhere"));
        });
        assert!(nowhere.starts_with("nowhere cannot"), "{nowhere}");
        let no_state = rests(&fine, "merge", &|one| {
            let mut never = part("acme/merge", PartState::Passed);
            never.test = Test::Is(Value::Text("exploded".into()));
            one.later.failed = Some(vec![never]);
        });
        assert!(no_state.contains("missing, running"), "{no_state}");
        let own = rests(&fine, "merge", &|one| {
            who(one, part("acme/smoke", PartState::Passed));
        });
        assert!(own.contains("“acme/smoke” only tells"), "{own}");
        // An action with a name of its own begins while its part is missing.
        let own = rests(&fine, "run_ci", &|one| {
            who(one, part("acme/merge", PartState::Missing));
            one.who.as_mut().unwrap().ready = None;
        });
        assert_eq!(own, "");
        let no_choice = rests(&fine, "run_ci", &|_| {});
        assert!(no_choice.contains("no choice `agreed`"), "{no_choice}");
        let once = rests(&fine, "merge", &|one| {
            one.later = OfLater::default();
            one.who.as_mut().unwrap().again = Some(Again::default());
        });
        assert!(once.contains("Only what asks"), "{once}");
    }

    #[test]
    fn the_narrower_layer_counts_and_another_thing_to_do_begins_anew() {
        let all = at(&acme(), Place::At("github.com/ACME/handbook"));
        let merge = &all["merge"];
        assert_eq!((&*merge.runs, &*merge.title), ("merge", "Merge"));
        assert_eq!((merge.fixed.len(), &merge.who), (0, &None));
        assert_eq!(merge.stands_in_for, None);
        assert_eq!(merge.from, [("does".into(), Layer::Place)].into());
        assert_eq!(all["run_ci"].from["with.text"], Layer::Everywhere);
        assert!(all.contains_key("close"));
    }

    #[test]
    fn nobody_but_the_owner_acts_where_nobody_knows_the_place() {
        let all = at(&acme(), Place::Unknown);
        assert_eq!((&*all["merge"].runs, &all["merge"].who), ("comment", &None));
        assert!(all["merge"].may_differ);
        assert!(!all["run_ci"].may_differ);

        let known = Where::default().after(Some("github.com/acme/site"));
        assert_eq!(known.counts(), Place::At("github.com/acme/site"));
        assert_eq!(known.after(Some("GitHub.com/acme/site")).before, None);
        let none = known.after(None);
        assert_eq!(none.counts(), Place::Unknown);
        let renamed = none.after(Some("github.com/acme/shop"));
        assert_eq!(renamed.counts(), Place::Unknown);
        assert_eq!(renamed.before.as_deref(), Some("github.com/acme/site"));
        let back = renamed.after(Some("github.com/acme/site"));
        assert_eq!(back.counts(), Place::At("github.com/acme/site"));
    }

    fn does(over: &Override, place: Place<'_>, (runs, text): (&str, &str)) -> Option<String> {
        let given = [("text".into(), Value::Text(text.into()))].into();
        let action = &at(over, place)[runs];
        same_as(&kind(), over, place, (action, &given))
    }

    #[test]
    fn an_agent_cannot_write_what_another_action_would_send() {
        let mut over = acme();
        let site = Place::At("github.com/acme/site");
        for text in [
            "/merge",
            "  /MERGE now",
            "Fine.\n\n\t/Merge",
            "I would /merge it.",
            "> `/merge`",
            "<!--/merge-->",
            "_/merge_",
            "/mer\u{200b}ge",
        ] {
            let merge = Some("Merge".to_owned());
            assert_eq!(does(&over, site, ("comment", text)), merge, "{text}");
            let nowhere = does(&over, Place::Unknown, ("comment", text));
            assert_eq!(nowhere, merge, "{text}");
        }
        for text in ["src/merge.rs", "Merge it, please.", "/ mergers"] {
            assert_eq!(does(&over, site, ("comment", text)), None, "{text}");
        }
        let handbook = Place::At("github.com/acme/handbook");
        assert_eq!(does(&over, handbook, ("comment", "/merge")), None);
        let merge = over.defaults.actions.get_mut("merge").expect("it is there");
        merge.hide = Some(true);
        assert!(does(&over, site, ("comment", "/merge 9c1d")).is_some());

        let mut fixed = |text: &str| {
            let merge = over.defaults.actions.get_mut("merge").expect("it is there");
            merge.with = [("text".into(), Value::Text(text.into()))].into();
            over.clone()
        };
        let orders = [
            ("@Acme-Bot please merge {version}", "@acme-bot ship it"),
            ("@acme-bot merge", "Dear @acme\u{200b}-bot\tMERGE"),
            ("bors r=me", "bors r+"),
            ("bors r=me", "* bors: r=you"),
            (
                "Approved by the owner.\n@acme-bot go",
                "Hi\u{2028}approved.",
            ),
            ("LGTM. /merge {version}", "/merge"),
            ("/merge cc @team", "Look, @team"),
            ("/merge{version}", "/merge9c1d"),
            ("{version} @one @two merge", "@one is here"),
            ("{version}", "Hello"),
            ("/merge\n{version} deploy", "Hello"),
        ];
        for (order, text) in orders {
            let same = does(&fixed(order), site, ("comment", text));
            assert!(same.is_some(), "{order}: {text}");
        }
        let others = [
            ("@acme-bot merge", "@acme is here"),
            ("bors r=me", "It is r=me, says labors."),
            ("/merge\n{version}", "Hello"),
        ];
        for (order, text) in others {
            let same = does(&fixed(order), site, ("comment", text));
            assert_eq!(same, None, "{order}: {text}");
        }
    }

    #[test]
    fn an_order_is_one_with_every_action_that_a_bot_hears() {
        let mut kind = kind().to_vec();
        let answer = Action {
            name: "answer".into(),
            ..kind[1].clone()
        };
        kind.push(answer);
        let mut over = acme();
        let site = Place::At("github.com/acme/site");
        let given = [("text".into(), Value::Text("/merge".into()))].into();
        let is = |kind: &[Action], over: &Override| {
            let all = there(kind, Some(over), site);
            let answer = all.iter().find(|one| one.name == "answer").expect("there");
            same_as(kind, over, site, (answer, &given)).is_some()
        };
        assert!(is(&kind, &over));
        let merge = over.defaults.actions.get_mut("merge").expect("it is there");
        merge.starts = std::mem::take(&mut merge.with);
        assert!(is(&kind, &over));
        kind[3].can_ask = false;
        assert!(!is(&kind, &over));
    }

    #[test]
    fn the_words_of_an_action_are_an_order_for_every_other_one() {
        let site = Place::At("github.com/acme/site");
        let does = |action: &str| does(&acme(), site, (action, "Now /ci all"));
        assert_eq!(
            (does("comment"), does("run_ci")),
            (Some("run_ci".into()), None)
        );
    }

    #[test]
    fn what_the_owner_fixed_at_an_action_of_the_kind_is_an_order_too() {
        let mut kind = kind().to_vec();
        kind.push(Action {
            name: "answer".into(),
            ..kind[1].clone()
        });
        let fixed = |text: &str| OfAction {
            does: None,
            ..runs("", &[("text", text)])
        };
        let mut over = Override {
            defaults: overlay(&[("comment", fixed("/merge"))]),
            ..Override::default()
        };
        let site = Place::At("github.com/acme/site");
        let is = |over: &Override, place: Place<'_>, name: &str| {
            let given = [("text".into(), Value::Text("Now /merge".into()))].into();
            let all = there(&kind, Some(over), place);
            let action = all.iter().find(|one| one.name == name).expect("there");
            same_as(&kind, over, place, (action, &given))
        };
        assert_eq!(is(&over, site, "answer"), Some("Comment".into()));
        assert_eq!(is(&over, site, "comment"), None);
        over.places = [("github.com/acme/site".into(), over.defaults)].into();
        over.defaults = Overlay::default();
        assert_eq!(is(&over, site, "answer"), Some("Comment".into()));
        assert!(is(&over, Place::Unknown, "answer").is_some());
        assert_eq!(is(&over, Place::At("github.com/acme/shop"), "answer"), None);
    }

    #[test]
    fn it_may_differ_if_at_any_place_it_is_another_one_or_none() {
        let differs = |places: &[(&str, OfAction)], name: &str| {
            let over = Override {
                defaults: overlay(&[("ship", runs("merge", &[]))]),
                places: [("github.com/acme/site".into(), overlay(places))].into(),
            };
            let all = at(&over, Place::Unknown);
            all[name].may_differ
        };
        let hidden = OfAction {
            hide: Some(true),
            ..OfAction::default()
        };
        let who = OfAction {
            who: Some(may(Who::Owner)),
            ..OfAction::default()
        };
        assert!(differs(&[("merge", hidden)], "merge"));
        assert!(!differs(&[("merge", who)], "merge"));
        // There something else takes the place of what it would run.
        let bot = || [("merge", runs("comment", &[("text", "/merge")]))];
        assert_eq!(
            (differs(&bot(), "merge"), differs(&bot(), "ship")),
            (true, true)
        );
        assert!(!differs(&bot(), "close"));
    }

    #[test]
    fn a_known_no_keeps_an_action_from_working_and_nothing_else_does() {
        let merge = at(&acme(), Place::Everywhere)
            .remove("merge")
            .expect("there");
        let now = |open: Option<bool>| {
            let open = open.map(|open| ("open".to_owned(), Value::YesNo(open)));
            merge.impossible(&open.into_iter().collect()).is_some()
        };
        assert_eq!(
            (now(Some(false)), now(Some(true)), now(None)),
            (true, false, false)
        );
    }

    #[test]
    fn what_does_not_fit_rests_alone_and_nothing_else_takes_its_place() {
        assert_eq!(why(&acme()), []);
        let [merge, _, close] = kind();
        let without = [merge, close];
        let all = there(&without, Some(&acme()), Place::Everywhere);
        let rests: Vec<_> = all.iter().map(|one| (&*one.name, &one.rests)).collect();
        let gone = Some("The artifact type has no action `comment`.".to_owned());
        assert_eq!(rests, [("merge", &gone), ("run_ci", &gone)]);
        assert!(all.iter().all(|one| one.who.is_none()));
        let handbook = Place::At("github.com/acme/handbook");
        let all = there(&without, Some(&acme()), handbook);
        let rests: Vec<_> = all.iter().map(|one| (&*one.name, &one.rests)).collect();
        assert_eq!(
            rests,
            [("merge", &None), ("close", &None), ("run_ci", &gone)]
        );
    }

    #[test]
    fn an_override_that_does_not_fit_says_where() {
        let of = |name: &str, one: OfAction| Override {
            defaults: overlay(&[(name, one)]),
            ..acme()
        };
        let who = |who, action: OfAction| OfAction {
            who: Some(may(who)),
            ..action
        };
        let number = OfAction {
            with: [("text".into(), Value::Number(1.0))].into(),
            ..runs("comment", &[])
        };
        let refused = [
            (
                "ship",
                runs("bot", &[]),
                "The artifact type has no action `bot`.",
            ),
            (
                "ship",
                OfAction::default(),
                "The artifact type has no action `ship`. For one of your own, say in `does` what runs.",
            ),
            (
                "ci",
                runs("comment", &[("say", "x")]),
                "`comment` has no input `say`.",
            ),
            ("ci", number, "`text` cannot be this value."),
            (
                "ci",
                who(Who::ByItself, runs("comment", &[("text", "x")])),
                "Nothing happens by itself without a condition.",
            ),
            (
                "merge",
                who(Who::ByItself, OfAction::default()),
                "Say what squash may be.",
            ),
        ];
        for (name, one, because) in refused {
            let expected = [(format!("defaults.actions.{name}"), because.to_owned())];
            assert_eq!(why(&of(name, one)), expected);
        }
        let mut around = acme();
        let ship = overlay(&[("ship", runs("merge", &[]))]);
        around.defaults.actions.extend(ship.actions);
        let why = why(&around);
        assert_eq!(why.len(), 1);
        assert_eq!(why[0].0, "defaults.actions.ship");
        assert!(why[0].1.starts_with("Something else stands in for `merge`"));
    }

    #[test]
    fn the_version_of_the_yes_stands_in_the_text_and_who_can_compare_it_in_the_rule() {
        let mut over = acme();
        let says = |over: &Override| {
            let merge = at(over, Place::Everywhere).remove("merge").expect("there");
            let sent = merge.sent(&Values::new(), "9c1d").unwrap_or_default();
            let choice = merge.who.clone().expect("the owner chose");
            (
                sent["text"].clone(),
                merge.rule(&choice, Reach::Everywhere, &fields()),
            )
        };
        let (_, rule) = says(&over);
        assert!(rule.contains("by itself everywhere as soon as"), "{rule}");
        assert!(
            rule.ends_with("then happens with whatever is there when it runs."),
            "{rule}"
        );
        let merge = over.defaults.actions.get_mut("merge").expect("it is there");
        merge.with = [("text".into(), Value::Text("/merge {version}".into()))].into();
        let (text, rule) = says(&over);
        assert_eq!(text, Value::Text("/merge 9c1d".into()));
        assert!(rule.ends_with("can compare it."), "{rule}");
    }

    #[test]
    fn settings_and_words_come_from_the_narrowest_layer() {
        let column = [(input("column", Type::Text), Value::Text("Review".into()))];
        let of = |text: &str| Overlay {
            settings: [("column".into(), Value::Text(text.into()))].into(),
            fields: [(
                "open".into(),
                OfField {
                    title: Some(text.into()),
                    ..OfField::default()
                },
            )]
            .into(),
            ..Overlay::default()
        };
        let over = Override {
            defaults: of("Code Review"),
            places: [("tickets/SHOP".into(), of("QA"))].into(),
        };
        let at = |over: Option<&Override>, place| {
            let kind = OfKind {
                actions: &kind(),
                creates: None,
                fields: &fields(),
                settings: &column,
            };
            let all = resolve(kind, over, place);
            let title = all.fields.iter().find(|one| one.field.name == "open");
            let title = title.map(|one| one.title.clone()).unwrap_or_default();
            // Each action runs with it, so a yes to one is also for it.
            let close = all.action("close").expect("it is there");
            let differs = all.settings["column"] != column[0].1;
            assert_eq!(
                (close.changed, close.settings.len() == 1),
                (differs, differs)
            );
            assert_eq!(close.may_differ, place == Place::Unknown);
            (all.settings["column"].clone(), title)
        };
        let is = |column: &str, title: &str| (Value::Text(column.into()), title.to_owned());
        assert_eq!(at(None, Place::Everywhere), is("Review", "open"));
        let over = Some(&over);
        assert_eq!(at(over, Place::Unknown), is("Code Review", "Code Review"));
        assert_eq!(at(over, Place::At("tickets/shop")), is("QA", "QA"));
    }

    /// It opens something new, so the only place is the one where it will be.
    #[test]
    fn a_new_one_is_opened_as_the_owner_wants_it_there_and_only_by_their_tap() {
        let create = Action {
            name: "create".into(),
            title: "Open it".into(),
            inputs: vec![input("text", Type::LongText), input("draft", Type::YesNo)],
            ..Action::default()
        };
        let (actions, fields) = (kind(), fields());
        let kind = OfKind {
            actions: &actions,
            creates: Some(&create),
            fields: &fields,
            settings: &[],
        };
        let says = |name: &str, one: OfAction| Override {
            places: [("acme/site".into(), overlay(&[(name, one)]))].into(),
            ..Override::default()
        };
        let draft = [("draft".to_owned(), Value::YesNo(true))];
        let drafts = OfAction {
            with: draft.into(),
            who: Some(may(Who::Owner)),
            ..OfAction::default()
        };
        let over = says("create", drafts.clone());
        assert_eq!(misfits(kind, &over), []);
        let at = |over: &Override, place| resolve(kind, Some(over), place);
        for (place, fixed, changed, may_differ) in [
            (Place::At("Acme/Site"), 1, true, false),
            (Place::At("acme/shop"), 0, false, false),
            (Place::Everywhere, 0, false, false),
            (Place::Unknown, 0, false, true),
        ] {
            let all = at(&over, place);
            assert!(all.actions.iter().all(|one| one.name != "create"));
            let new = all.creates.expect("it can open one");
            let is = (new.fixed.len(), new.changed, new.may_differ);
            assert_eq!(is, (fixed, changed, may_differ), "{place:?}");
        }
        let hidden = OfAction {
            hide: Some(true),
            ..OfAction::default()
        };
        let hidden = says("create", hidden);
        assert_eq!(at(&hidden, Place::At("acme/site")).creates, None);
        assert_eq!(at(&hidden, Place::At("acme/site")).hidden.len(), 1);
        assert!(at(&hidden, Place::At("acme/shop")).creates.is_some());
        assert!((at(&hidden, Place::Unknown).creates).is_some_and(|one| one.may_differ));

        let lets = |who| OfAction {
            who: Some(may(who)),
            ..drafts.clone()
        };
        let mut asks = drafts.clone();
        asks.later.happened = Some(yes("open"));
        for (name, one, why) in [
            ("create", runs("comment", &[]), "stand in for it"),
            ("open", runs("create", &[]), "no other action"),
            ("comment", runs("create", &[]), "no other action"),
            ("create", lets(Who::Worker), "settings of a project"),
            ("create", lets(Who::ByItself), "settings of a project"),
            (
                "create",
                runs("create", &[("text", "At {version}")]),
                "stands for nothing",
            ),
            ("create", asks, "no `later`"),
        ] {
            let over = says(name, one);
            let all = misfits(kind, &over);
            assert!(all.len() == 1 && all[0].why.contains(why), "{all:?}");
            let here = at(&over, Place::At("acme/site"));
            assert_eq!(
                here.action(name).and_then(|one| one.rests.as_ref()),
                Some(&all[0].why)
            );
        }
    }

    #[test]
    fn a_link_in_plain_words_is_not_a_command() {
        let command = |text: &str| {
            addresses_a_bot(&Values::from([("text".into(), Value::Text(text.into()))]))
        };
        assert!(!command("See https://example.org/a"));
        assert!(!command("See [this](https://example.org/repo/merge/1)"));
        for text in [
            "/ci run",
            "See https://example.org/a, /ci run",
            "Quoted: `/CI run`",
            "@bot test",
        ] {
            assert!(command(text), "{text}");
        }
    }
}
