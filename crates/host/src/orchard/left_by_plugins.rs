//! Runs whose agent a plugin started, before Orchard started agents only by itself. Nobody can ask the
//! plugin any more whether such an agent still works, so only the owner can say it, for each run.
//! Until then the run keeps its place and nothing else starts beside it.

use std::{collections::BTreeMap, fs};

use orchard_core::RunFor;
use orchard_store::{LeftRun as Left, LogKind, OfPlugin, PluginRun, Worker};

use super::{
    Orchard, Reply, SPACE,
    owner::{did, tap},
    places,
};
use crate::{
    secret,
    types::{LeftRun, Looked, Problem, Refusal},
};

/// What the agents of each plugin ran in, by its ID, as the owner confirmed it with each account. A plugin
/// is left out if nobody knows that, or if its accounts do not agree.
pub(super) fn products(accounts: &[OfPlugin]) -> BTreeMap<String, String> {
    let mut all: BTreeMap<&str, Vec<Option<&str>>> = BTreeMap::new();
    for one in accounts {
        let products = all.entry(&one.plugin).or_default();
        products.push(one.product.as_deref());
    }
    let one_each = all.into_iter().filter_map(|(plugin, mut products)| {
        products.dedup();
        match products[..] {
            [Some(product)] => Some((plugin.into(), product.into())),
            _ => None,
        }
    });
    one_each.collect()
}

pub(super) fn of_plugin(plugin: &str) -> String {
    format!("the plugin {plugin}")
}

/// The product that this run was started in. Only the confirmation that it worked for says that, and the
/// Orchard of then kept a hash of it with the run.
fn product_then(left: &Left) -> Option<&str> {
    let is_the_same =
        left.signed_in.is_some() && left.signed_in == left.confirmed.as_deref().map(secret::hash);
    left.product.as_deref().filter(|_| is_the_same)
}

impl Orchard {
    /// Waits until the owner said that the agent of this run does not work any more. Without a start there
    /// is no agent, and then nothing waits.
    pub(super) async fn until_looked(&self, worker: &Worker, run: &PluginRun) -> Reply<()> {
        if run.go_at.is_none() {
            return Ok(());
        }
        let mut looked = self.looked_after.subscribe();
        let mut closing = self.closing.subscribe();
        let mut is_told = false;
        loop {
            if let Some(at) = self.store.accepted_end(worker).await? {
                let line = format!(
                    "You looked for the agent of this run and said on {} that it does not work any \
                     more. So the next worker may start.",
                    at.get(..10).unwrap_or(&at)
                );
                self.write_down(worker, &[(LogKind::Orchard, &line)]).await;
                return Ok(());
            }
            if self.is_closing() {
                let why = "Orchard was closed before you looked for its agent.";
                return Err(Refusal::new(Problem::Failed, why));
            }
            if !is_told {
                is_told = true;
                let nobody = match self.standing(worker).await?.is_for {
                    RunFor::Task { .. } => "Nothing else starts in this task",
                    RunFor::Lead { .. } => "This Lead does not start again",
                    RunFor::ReviewRequest { .. } => "No other agent reads this review",
                    RunFor::Logs { .. } => "No other agent reads these logs",
                    RunFor::Thread => "This thread does not go on",
                };
                // This line stays, so it says no product of which that is not sure.
                let mut left = self.store.left_by_plugins(SPACE).await?.into_iter();
                let left = left.find(|left| left.worker == *worker);
                let product = left.as_ref().and_then(product_then);
                let product = product.map_or_else(|| of_plugin(&run.plugin), Into::into);
                let line = format!(
                    "Orchard started this agent through {product} and cannot ask any more whether it \
                     still works. {nobody} before you looked and said so on the Agents and plans page."
                );
                // It can wait through many starts of Orchard.
                if !self.store.has_logged(worker, &line).await? {
                    self.write_down(worker, &[(LogKind::Problem, &line)]).await;
                }
                self.everything_changed();
            }
            tokio::select! {
                _ = looked.changed() => {}
                _ = closing.wait_for(|closing| *closing) => {}
            }
        }
    }

    pub(super) async fn show_left_runs(&self) -> Reply<Vec<LeftRun>> {
        let mut shown = vec![];
        for left in self.store.left_by_plugins(SPACE).await? {
            shown.push(self.show_left_run(left).await?);
        }
        Ok(shown)
    }

    async fn show_left_run(&self, left: Left) -> Reply<LeftRun> {
        let then = product_then(&left).map(str::to_owned);
        let Left {
            worker,
            plugin,
            go_at,
            account,
            product: last,
            folder: came_from,
            ..
        } = left;
        let standing = self.standing(&worker).await?;
        let (what, title) = match &standing.is_for {
            RunFor::Task { .. } => {
                let (task, phase, _) = self.names(&standing, &worker).await?;
                let title = format!("{task}: {phase}");
                (format!("{phase} of \"{task}\""), Some(title))
            }
            RunFor::Lead { project } => {
                // The owner can have archived it, and has to look for its Lead all the same.
                let project = self.project_view(project).await.ok();
                let title = project.map(|project| format!("Lead of {}", project.name));
                ("a Lead".into(), title)
            }
            RunFor::ReviewRequest { .. } => ("a review reader".into(), None),
            RunFor::Logs { .. } => ("a log reader".into(), None),
            RunFor::Thread => ("a thread".into(), Some("Thread".into())),
        };
        let through = then.clone().unwrap_or_else(|| of_plugin(&plugin));
        let nobody_knows = match (&then, last) {
            (Some(_), _) => String::new(),
            (None, Some(last)) => format!(
                " Orchard does not know in which product that was. The last one that you confirmed for its \
                 account is {last}, and it can have been another one when this agent started."
            ),
            (None, None) => " Orchard does not know in which product that was.".into(),
        };
        // From the names of today. Nobody kept those of then.
        let title = title.map_or_else(String::new, |title: String| {
            format!(
                " It asked for a title like \"{title}\", with the names that these had when the agent \
                 started."
            )
        });
        let there = then.as_deref().unwrap_or("that product");
        let notes = self.places.plugin_notes().join(places::run_name(&worker));
        let notes = fs::symlink_metadata(&notes)
            .is_ok_and(|one| one.is_dir())
            .then_some(notes);
        Ok(LeftRun {
            says: format!(
                "Orchard started the agent of {what} through {through}.{nobody_knows} It cannot ask any \
                 more whether that agent still works, and it does not know which conversation is that \
                 agent's.{title} First look in {there} and in the list of \
                 programs of this computer, which is Activity Monitor on a Mac, and end the agent there. If \
                 you go on while it works, two agents can change the same files."
            ),
            phase_id: worker.phase.clone(),
            generation: worker.generation,
            since: go_at,
            folder: self.places.work(&worker).display().to_string(),
            account,
            plugin: came_from,
            notes: notes.map(|notes| notes.display().to_string()),
        })
    }

    /// Gives those that still wait.
    pub(super) async fn looked_for(
        &self,
        owner: &str,
        phase: &str,
        looked: Looked,
    ) -> Reply<Vec<LeftRun>> {
        {
            let _turn = self.owner_turn.lock().await;
            let worker = Worker {
                space: SPACE.into(),
                phase: phase.into(),
                generation: looked.generation,
            };
            let tap = tap(owner, &looked.request_id);
            did(self.store.accept_end(tap, &worker).await?)?;
        }
        self.looked_after.send_replace(());
        self.everything_changed();
        self.show_left_runs().await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plugin_has_a_product_only_if_all_its_accounts_name_the_same_one() {
        let one = |plugin: &str, product: Option<&str>| OfPlugin {
            account: String::new(),
            plugin: plugin.into(),
            product: product.map(Into::into),
        };
        let known = products(&[
            one("a", Some("T3 Code")),
            one("b", Some("T3 Code")),
            one("a", Some("T3 Code")),
            one("b", Some("Omnigent")),
            one("c", None),
            one("d", Some("Omnigent")),
            one("d", None),
        ]);
        assert_eq!(known, BTreeMap::from([("a".into(), "T3 Code".into())]));
    }
}
