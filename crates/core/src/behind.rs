// Decides: rights, start
//! A change behind an existing flag. This declaration grants no right to move it.

use crate::{
    artifact::{ByShare, Value, Values},
    block, line,
};
use std::collections::BTreeMap;

#[derive(Debug, PartialEq, Eq)]
pub struct Behind {
    pub change: Option<String>,
    pub flag: String,
    pub place: String,
    pub variant: Option<String>,
}

const BLOCK: block::Sort = block::Sort {
    begins: "```behind",
    is: "A flag for a change",
    no_end: "The block naming the flag for a change does not end.",
    looks_like_one: |_, words| {
        words
            .and_then(|s| s.split_whitespace().next())
            .is_some_and(|s| s.eq_ignore_ascii_case("behind"))
    },
};

pub fn named(design: &str) -> Result<Vec<Behind>, String> {
    let blocks = block::all(design, &BLOCK)?;
    if blocks.is_empty() {
        return Ok(vec![]);
    }
    let changes = line::named(design)?;
    let mut all = Vec::new();
    for text in blocks {
        let mut fields = BTreeMap::new();
        for line in text.lines() {
            let Some((key, value)) = line.split_once(':') else {
                return Err("Give each line of a behind block a name and a value.".into());
            };
            let (key, value) = (key.trim(), value.trim());
            if !matches!(key, "change" | "flag" | "runs in" | "variant")
                || value.is_empty()
                || fields.insert(key, value.to_owned()).is_some()
            {
                return Err(
                    "A behind block takes flag, runs in, change and variant, each at most once."
                        .into(),
                );
            }
        }
        let change = fields.remove("change");
        if match &change {
            None => changes.len() > 1,
            Some(name) => !changes.iter().any(|one| one.name == *name),
        } {
            return Err("Name the change behind this flag as the design names it.".into());
        }
        let change = change.or_else(|| changes.first().map(|one| one.name.clone()));
        if all.iter().any(|one: &Behind| one.change == change) {
            return Err("Name the flag for each change only once.".into());
        }
        all.push(Behind {
            change,
            flag: fields
                .remove("flag")
                .ok_or("Name the flag in the behind block.")?,
            place: fields
                .remove("runs in")
                .ok_or("Name where the change runs in the behind block.")?,
            variant: fields.remove("variant"),
        });
    }
    Ok(all)
}

#[derive(Debug, PartialEq, Eq)]
pub enum Reach {
    Off,
    SomePeople,
    Unknown,
    UnnamedVariant,
}

/// A type can report one share for the whole flag, one labelled share, or an
/// exhaustive list of variants other than plain off. An empty list proves nothing.
pub enum Variants<'a> {
    Whole,
    Labelled,
    Shares(&'a BTreeMap<String, Option<f64>>),
}

/// Only call for a current reading. An absent or incomplete answer is never zero.
pub fn audience(
    fields: &Values,
    share: Option<&ByShare>,
    variant: Option<&str>,
    variants: Variants<'_>,
) -> (Reach, Option<String>) {
    let words = match fields.get("audience") {
        Some(Value::Text(text)) if !text.trim().is_empty() => Some(text.clone()),
        _ => None,
    };
    let off = share.and_then(|by| by.is_off(fields));
    let labelled = |name: &str| matches!(fields.get("variant"), Some(Value::Text(v)) if v==name);
    let portion = match variants {
        Variants::Shares(all) => {
            let entry = match variant {
                Some(name) => all.get_key_value(name),
                None if all.len() == 1 => all.first_key_value(),
                None => return (Reach::UnnamedVariant, None),
            };
            let Some((name, portion)) = entry else {
                return (Reach::Unknown, None);
            };
            if off == Some(false)
                && portion.is_none()
                && matches!(fields.get("default_variant"), Some(Value::Text(default)) if default == name)
            {
                return (Reach::SomePeople, words);
            }
            *portion
        }
        Variants::Whole | Variants::Labelled => {
            if variant.is_none() && matches!(variants, Variants::Labelled) {
                return (Reach::UnnamedVariant, None);
            }
            if off != Some(true) && variant.is_some_and(|name| !labelled(name)) {
                return (Reach::Unknown, None);
            }
            if let Some(Value::YesNo(off)) = fields.get("off_for_everyone") {
                return (if *off { Reach::Off } else { Reach::SomePeople }, words);
            }
            share.and_then(|by| by.now(fields))
        }
    };
    if off == Some(true) {
        return (Reach::Off, Some("0%".into()));
    }
    match portion {
        Some(n) if off == Some(false) && (0.0..=100.0).contains(&n) => (
            if n == 0.0 {
                Reach::Off
            } else {
                Reach::SomePeople
            },
            words.or_else(|| Some(format!("{n}%"))),
        ),
        _ => (Reach::Unknown, words),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_flag_is_for_one_named_change_and_grants_no_steps() {
        let block = "```behind\nflag: https://example.test/menu\nruns in: production\n```";
        let design = "```change\nname: data\ntitle: Data\nstands on: nothing\n```\n```change\nname: page\ntitle: Page\nstands on: data\n```";
        assert_eq!(named(block).unwrap()[0].change, None);
        assert!(named(&format!("{design}\n{block}")).is_err());
        let page = block.replace("flag:", "change: page\nflag:");
        let both = format!("{design}\n{page}");
        assert_eq!(named(&both).unwrap()[0].change.as_deref(), Some("page"));
        assert!(crate::rollout::named(&both).unwrap().is_empty());
        assert!(named(&format!("{both}\n{page}")).is_err());
        assert!(named(&both.replace("change: page", "change: other")).is_err());
        assert!(named(&block.replace("runs in:", "steps:")).is_err());
    }
    #[test]
    fn a_share_is_only_of_the_named_or_only_variant() {
        use crate::artifact::{Condition, Of, Test};
        let share = ByShare {
            field: "percent".into(),
            off_if: vec![Condition {
                of: Of::Field("enabled".into()),
                test: Test::Is(Value::YesNo(false)),
            }],
            set: String::new(),
            input: String::new(),
            off: String::new(),
            off_input: Values::new(),
        };
        let mut fields = Values::from([
            ("enabled".into(), Value::YesNo(true)),
            ("variant".into(), Value::Text("classic".into())),
            ("percent".into(), Value::Number(0.0)),
        ]);
        let mut shares =
            BTreeMap::from([("classic".into(), Some(0.0)), ("new".into(), Some(100.0))]);
        assert_eq!(
            audience(&fields, Some(&share), None, Variants::Shares(&shares)).0,
            Reach::UnnamedVariant
        );
        assert_eq!(
            audience(&fields, Some(&share), None, Variants::Labelled).0,
            Reach::UnnamedVariant
        );
        assert_eq!(
            audience(&fields, Some(&share), Some("new"), Variants::Labelled).0,
            Reach::Unknown
        );
        assert_eq!(
            audience(
                &fields,
                Some(&share),
                Some("new"),
                Variants::Shares(&shares)
            ),
            (Reach::SomePeople, Some("100%".into()))
        );
        fields.insert("enabled".into(), Value::YesNo(false));
        assert_eq!(
            audience(&fields, Some(&share), None, Variants::Shares(&shares)),
            (Reach::UnnamedVariant, None)
        );
        fields.insert("enabled".into(), Value::YesNo(true));
        shares.remove("classic");
        assert_eq!(
            audience(&fields, Some(&share), None, Variants::Shares(&shares)),
            (Reach::SomePeople, Some("100%".into()))
        );
        fields.insert("enabled".into(), Value::YesNo(false));
        assert_eq!(
            audience(&fields, Some(&share), Some("new"), Variants::Labelled).0,
            Reach::Off
        );
        fields.insert("enabled".into(), Value::YesNo(true));
        fields.remove("variant");
        fields.insert("audience".into(), Value::Text("Nobody on duty".into()));
        assert_eq!(
            audience(&fields, Some(&share), None, Variants::Whole),
            (Reach::Off, Some("Nobody on duty".into()))
        );
    }

    #[test]
    fn a_sentence_is_not_a_percentage_or_proof_that_nobody_gets_it() {
        let mut fields = Values::new();
        let words = "Staff, and 5% in Europe".to_owned();
        fields.insert("audience".into(), Value::Text(words.clone()));
        assert_eq!(
            audience(&fields, None, None, Variants::Whole),
            (Reach::Unknown, Some(words.clone()))
        );
        fields.insert("off_for_everyone".into(), Value::YesNo(false));
        assert_eq!(
            audience(&fields, None, None, Variants::Whole),
            (Reach::SomePeople, Some(words))
        );
        fields.insert("off_for_everyone".into(), Value::YesNo(true));
        assert_eq!(audience(&fields, None, None, Variants::Whole).0, Reach::Off);
        assert_eq!(
            audience(&fields, None, Some("other"), Variants::Whole).0,
            Reach::Unknown
        );
    }
}
