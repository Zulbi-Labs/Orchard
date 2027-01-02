//! What a worker shows of its result. The Host reads each file once and keeps its bytes, so nothing
//! that happens in the worker's folder later changes what the owner sees.

use std::fs;

use orchard_core::RunFor;
use orchard_store::{Attached, EvidenceView, FileShown, FileView, NewEvidence, Worker as Holder};
use sha2::{Digest, Sha256};

use super::places::Places;
use super::{Orchard, Reply, SPACE, blocking, nothing_here};
use crate::{
    data,
    desk::{AttachEvidence, ShownFile},
    evidence_file::{Format, Looked, can_draw, take},
    panel::Panels,
    secret::hex,
    types::{Evidence, EvidenceFile, EvidenceSort, Problem, Refusal},
};

/// No artifact type has a name with this sign.
const PAGE: &str = "evidence:";

pub(super) fn page_named(name: &str) -> Option<i64> {
    name.strip_prefix(PAGE)?.parse().ok()
}

/// The words are for a Lead, which cannot look at a file.
pub(super) fn in_words(one: &EvidenceView) -> String {
    let mut words = one.claim.clone();
    if !one.method.is_empty() {
        words += &format!(" ({})", one.method);
    }
    if !one.observed.is_empty() {
        words += &format!(": {}", one.observed);
    }
    if let Some(shown) = &one.file {
        words += &format!(
            " [It shows {}, which only the owner can open.]",
            shown.file.name
        );
    }
    words
}

pub(super) fn shown(one: &EvidenceView, panels: &Panels) -> Evidence {
    let file = |of: &Option<FileView>| of.as_ref().and_then(|view| shown_file(view, panels));
    Evidence {
        claim: one.claim.clone(),
        method: one.method.clone(),
        observed: one.observed.clone(),
        commit: one.commit.clone(),
        current: one.current,
        result_id: one.result.clone(),
        point: one.point.clone(),
        file: file(&one.file),
        before: file(&one.before),
        chart: (one.chart.as_deref()).and_then(|chart| serde_json::from_str(chart).ok()),
    }
}

fn shown_file(view: &FileView, panels: &Panels) -> Option<EvidenceFile> {
    let sort = Format::named(&view.file.format)?.sort();
    let page = (sort == EvidenceSort::Page)
        .then(|| panels.address(&format!("{PAGE}{}", view.id), &view.file.hash));
    Some(EvidenceFile {
        id: view.id,
        name: view.file.name.clone(),
        sort,
        size: view.file.size,
        width: view.file.width,
        height: view.file.height,
        address: page,
    })
}

fn refused(problem: Problem, why: impl Into<String>) -> Refusal {
    Refusal::new(problem, why)
}

impl Orchard {
    pub(super) async fn keep_evidence(&self, worker: &Holder, new: AttachEvidence) -> Reply<()> {
        let point = match new.point {
            Some(number) => Some(self.point(worker, number).await?),
            None => None,
        };
        let file = self.taken(worker, new.file).await?;
        let before = self.taken(worker, new.before).await?;
        let is_picture = |(_, file): &(FileShown, Looked)| file.size.is_some();
        if before.is_some() && ![&file, &before].into_iter().flatten().all(is_picture) {
            let why = "`before` and `file` have to be pictures, one of before the change and one \
                       of now.";
            return Err(refused(Problem::Invalid, why));
        }
        let chart = match (&new.chart, &file) {
            (Some(chart), Some((_, table))) => {
                can_draw(chart, table).map_err(|why| refused(Problem::Invalid, why))?;
                Some(serde_json::to_string(chart).expect("a chart is JSON"))
            }
            _ => None,
        };
        let evidence = NewEvidence {
            claim: &new.claim,
            method: &new.method,
            observed: &new.observed,
            point: point.as_deref(),
            chart: chart.as_deref(),
            file: file.as_ref().map(|(file, _)| file),
            before: before.as_ref().map(|(file, _)| file),
        };
        let _one = self.attaching.lock().await;
        let mut written = vec![];
        let files = [&file, &before].into_iter().flatten();
        let attached = (self.keep_and_attach(worker, evidence, files, &mut written)).await;
        if !matches!(attached, Ok(Attached::Done)) {
            self.forget(written).await;
        }
        let attached = attached?;
        match attached {
            Attached::Done => Ok(()),
            Attached::Fenced => Err(super::worker::over()),
            Attached::WrongRole => Err(refused(
                Problem::Forbidden,
                "Only a worker of a task has evidence.",
            )),
            Attached::NothingSaved => Err(refused(
                Problem::Blocked,
                "Save first. Evidence belongs to one exact save of the work you do now.",
            )),
            Attached::TooMany => Err(refused(
                Problem::Blocked,
                "This save has as much evidence as one save may. Say the rest in your summary.",
            )),
            Attached::TooLarge => Err(refused(
                Problem::Blocked,
                "The files of this run would be larger than 200 MB together. Attach a smaller \
                 one, or say it in your summary.",
            )),
            Attached::ShowsAnother => Err(refused(
                Problem::Blocked,
                "The same claim about this save shows something else already, and that stays. Say \
                 in `claim` what is different here.",
            )),
        }
    }

    async fn keep_and_attach(
        &self,
        worker: &Holder,
        evidence: NewEvidence<'_>,
        files: impl Iterator<Item = &(FileShown, Looked)>,
        written: &mut Vec<String>,
    ) -> Reply<Attached> {
        for (shown, looked) in files {
            let (places, hash) = (self.places.clone(), shown.hash.clone());
            let bytes = looked.bytes.clone();
            if blocking(move || keep(&places, &hash, &bytes)).await?? {
                written.push(shown.hash.clone());
            }
        }
        Ok(self.store.attach(worker, evidence).await?)
    }

    /// What was written for evidence that did not come about. If nobody can say whether some names
    /// a file, it stays.
    async fn forget(&self, written: Vec<String>) {
        for hash in written {
            if let Ok(false) = self.store.shows_file(&hash).await {
                _ = fs::remove_file(self.places.evidence().join(hash));
            }
        }
    }

    /// The acceptance case with this number in the brief.
    async fn point(&self, worker: &Holder, number: usize) -> Reply<String> {
        let place = self.store.place(SPACE, &worker.phase).await?;
        let Some(RunFor::Task { task, .. }) = place else {
            return Err(nothing_here("task"));
        };
        let design = self.approved_design(&task).await?;
        let cases = design.map(|design| design.acceptance).unwrap_or_default();
        let named = number.checked_sub(1).and_then(|at| cases.get(at)).cloned();
        named.ok_or_else(|| {
            let why = match cases.len() {
                0 => "Your brief has no `acceptance`, so leave `point` out.".into(),
                all => format!("`acceptance` in your brief has {all} cases. Count them from 1."),
            };
            refused(Problem::Invalid, why)
        })
    }

    async fn taken(
        &self,
        worker: &Holder,
        name: Option<String>,
    ) -> Reply<Option<(FileShown, Looked)>> {
        let Some(name) = name else { return Ok(None) };
        let folder = self.places.work(worker);
        // An agent often names a file by its whole path.
        let name = match std::path::Path::new(&name).strip_prefix(&folder) {
            Ok(inside) => inside.to_string_lossy().into_owned(),
            Err(_) => name,
        };
        let from = name.clone();
        let read = move |most| orchard_runner::read_file(&folder, &from, most);
        let path = name.clone();
        let looked = blocking(move || take(&path, read)).await?;
        let looked =
            looked.map_err(|why| refused(Problem::Invalid, format!("{}: {why}", brief(&name))))?;
        let shown = FileShown {
            hash: hex(&Sha256::digest(&looked.bytes)),
            format: looked.format.name().into(),
            size: looked.bytes.len() as i64,
            width: looked.size.map(|(width, _)| width),
            height: looked.size.map(|(_, height)| height),
            name,
        };
        Ok(Some((shown, looked)))
    }

    pub(super) async fn shown_file(&self, file: i64) -> Reply<ShownFile> {
        let (format, bytes) = self.kept_file(file).await?;
        let media_type = format.media_type().ok_or_else(|| nothing_here("file"))?;
        Ok(ShownFile { media_type, bytes })
    }

    pub(super) async fn evidence_page(&self, file: i64) -> Reply<Vec<u8>> {
        match self.kept_file(file).await? {
            (Format::Html, bytes) => Ok(bytes),
            _ => Err(nothing_here("page")),
        }
    }

    async fn kept_file(&self, file: i64) -> Reply<(Format, Vec<u8>)> {
        let found = self.store.evidence_file(SPACE, file).await?;
        let found = found.ok_or_else(|| nothing_here("file"))?.file;
        let format = Format::named(&found.format).ok_or_else(|| nothing_here("file"))?;
        let path = self.places.evidence().join(&found.hash);
        let bytes = blocking(move || fs::read(path)).await??;
        // The owner decides by it, so a damaged disk must not show something else.
        if hex(&Sha256::digest(&bytes)) != found.hash {
            return Err(refused(
                Problem::Failed,
                "Orchard's copy of this file is damaged, so it does not show it.",
            ));
        }
        Ok((format, bytes))
    }
}

fn brief(name: &str) -> String {
    orchard_runner::plain(name.as_bytes(), super::worker::NAME)
}

/// Whether the file is new.
fn keep(places: &Places, hash: &str, bytes: &[u8]) -> Reply<bool> {
    let path = places.evidence().join(hash);
    if fs::read(&path).is_ok_and(|kept| kept == bytes) {
        return Ok(false);
    }
    if !orchard_runner::has_room(&places.evidence(), bytes.len() as u64)? {
        let why = "The disk of this computer is nearly full, so Orchard keeps no more files. Say \
                   it in your summary.";
        return Err(refused(Problem::Blocked, why));
    }
    let is_new = !path.exists();
    data::replace(&path, bytes)?;
    Ok(is_new)
}
