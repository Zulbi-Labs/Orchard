use std::path::PathBuf;

use serde_json::{Value, json};

use super::{
    Adapter, Answered, Antigravity, Assignment, Availability, Became, Claude, Codex, Conversation,
    Ending, Exit, Failure, Heard, Kind, LineKind, LogLine, OwnerWords, Person, Reader, Reset,
    Steered, Stream, Talks, WhyNot, at, check, environment, text,
};
use crate::{error::Result, run::Launch};

/// A program that follows a script instead of a model. For tests and the demo.
pub struct StandIn {
    /// How to run [`crate::stand_in::main`], such as `orchard stand-in`.
    pub program: PathBuf,
    pub args: Vec<String>,
    pub script: PathBuf,
    /// The one that it plays, which it says with its first line. No real one is asked.
    pub model: Option<String>,
}

impl Adapter for StandIn {
    fn kind(&self) -> Kind {
        Kind::StandIn
    }

    fn available(&self) -> Availability {
        let why = match (self.program.is_file(), self.script.is_file()) {
            (false, _) => Some("The stand-in program is missing"),
            (_, false) => Some("The stand-in's script is missing"),
            _ => None,
        };
        Availability {
            version: Some(env!("CARGO_PKG_VERSION").into()),
            why_not: why.map(WhyNot::definite),
            who: None,
        }
    }

    fn goes_on(&self) -> bool {
        true
    }

    /// Whoever the file `signed-in` beside the scripts names. If it is empty, nobody knows.
    fn person(&self) -> Person {
        match std::fs::read_to_string(self.script.with_file_name("signed-in")) {
            Err(_) => Person::NoMore,
            Ok(name) if name.is_empty() => Person::Unknown,
            Ok(name) => Person::Is(name),
        }
    }

    fn model_of(&self, _: &Conversation) -> Option<String> {
        // A demo records the model in the answer. Today's script can name a
        // different one, so leave the earlier answer as the only evidence.
        self.model.is_none().then(|| "stand-in".into())
    }

    fn prepare(&self, assignment: &Assignment) -> Result<Launch> {
        let assignment = &check(assignment)?;
        let mut args = self.args.clone();
        args.push("--script".into());
        args.push(text(&self.script));
        args.push("--run".into());
        args.push(assignment.generation.to_string());
        if let Some(kept) = &assignment.conversation {
            let home = kept.open_home(&assignment.private)?;
            args.extend(["--conversations".into(), text(&home)]);
            if let Some(id) = kept.earlier()? {
                args.extend(["--resume".into(), id.into()]);
            }
        }
        if assignment.only_orchard {
            args.push("--only-orchard".into());
        }
        args.push("--mcp".into());
        args.push(text(&assignment.mcp.program));
        args.extend(assignment.mcp.args.iter().cloned());
        Ok(Launch {
            program: self.program.clone(),
            args,
            env: environment(assignment, &[]),
            folder: assignment.folder.clone(),
            stdin: Some(assignment.run.write("task", assignment.task.as_bytes())?),
            talks: false,
        })
    }

    fn reader(&self) -> Box<dyn Reader> {
        Box::new(StandInReader {
            model: self.model.clone(),
            asks: self.model.clone(),
            ..StandInReader::default()
        })
    }

    fn why_deaf(&self) -> Option<&'static str> {
        None
    }

    /// If its script has a step for that.
    fn talks(&self, assignment: &Assignment) -> Result<Talks> {
        let script = std::fs::read_to_string(&self.script).unwrap_or_default();
        let mut steps = script
            .lines()
            .filter_map(|line| line.split_whitespace().next());
        if !steps.any(|step| ["hear", "refuse"].contains(&step)) {
            return Ok(Talks::No(
                "This stand-in takes no words while it works".into(),
            ));
        }
        let launch = Launch {
            stdin: Some(assignment.run.pipe()?),
            talks: true,
            ..self.prepare(assignment)?
        };
        let reader = StandInReader {
            model: self.model.clone(),
            asks: self.model.clone(),
            listens: true,
            ..StandInReader::default()
        };
        Ok(Talks::Yes(launch, Box::new(reader)))
    }
}

#[derive(Default)]
struct StandInReader {
    finished: bool,
    limit: Option<Failure>,
    did_something: bool,
    shortened: bool,
    conversation: Option<String>,
    last_error: String,
    /// Until it was said.
    model: Option<String>,
    asks: Option<String>,
    /// The tool whose recorded lines it repeats, with the reader of that tool.
    repeats: Option<(String, Box<dyn Reader>)>,
    listens: bool,
    to_say: Vec<u8>,
    steered: Vec<Steered>,
}

impl StandInReader {
    /// `tool` is the name of one, or nothing.
    fn repeated(&mut self, tool: &str, line: &str) -> Vec<LogLine> {
        if self.repeats.as_ref().is_none_or(|(name, _)| name != tool) {
            let reader = match tool {
                "claude" => Claude::installed("").reader(),
                "codex" => Codex::installed("").reader(),
                "antigravity" => Antigravity::installed("").reader(),
                _ => return vec![LogLine::new(LineKind::Problem, "No such tool")],
            };
            self.repeats = Some((tool.into(), reader));
        }
        let reader = self.repeats.as_mut();
        reader.map_or_else(Vec::new, |(_, reader)| {
            reader.line(Stream::Out, line.as_bytes())
        })
    }
}

impl Reader for StandInReader {
    fn usage(&self) -> crate::Usage {
        self.repeats
            .as_ref()
            .map_or_else(crate::Usage::default, |(_, reader)| reader.usage())
    }
    fn line(&mut self, stream: Stream, line: &[u8]) -> Vec<LogLine> {
        let event = match (stream, serde_json::from_slice::<Value>(line)) {
            (Stream::Out, Ok(event)) if event.is_object() => event,
            (stream, _) => {
                self.did_something |= stream == Stream::Out;
                self.last_error = String::from_utf8_lossy(line).into_owned();
                return vec![LogLine::new(LineKind::Problem, &*self.last_error)];
            }
        };
        if at(&event, "/kind") == "conversation" {
            self.conversation = Some(at(&event, "/text").into());
            return Vec::new();
        }
        self.did_something = true;
        let kind = match at(&event, "/kind") {
            "said" => LineKind::Said,
            "ran" => LineKind::Ran,
            "edited" => LineKind::Edited,
            "orchard" => LineKind::Orchard,
            "repeats" => return self.repeated(at(&event, "/tool"), at(&event, "/text")),
            "limit" => {
                let resets = at(&event, "/text").parse().ok().map(Reset::at);
                self.limit = Some(Failure::UsageLimit { resets });
                return Vec::new();
            }
            word @ ("heard" | "refused") => {
                let became = match word {
                    "heard" => Became::Got,
                    _ => Became::Refused(at(&event, "/why").into()),
                };
                let id = at(&event, "/text").into();
                self.steered.push(Steered { id, became });
                return Vec::new();
            }
            "shortened" => {
                self.shortened = true;
                return Vec::new();
            }
            "finished" => {
                self.finished = true;
                return Vec::new();
            }
            _ => LineKind::Problem,
        };
        vec![LogLine::new(kind, at(&event, "/text"))]
    }

    fn conversation(&mut self) -> Option<String> {
        self.conversation.take()
    }

    fn heard(&self, line: &LogLine) -> Option<Heard> {
        let called = line.text.strip_prefix("orchard ")?;
        let (tool, text) = called.split_once(": ")?;
        Some(Heard {
            tool: tool.into(),
            text: text.into(),
        })
        .filter(|_| line.kind == LineKind::Orchard)
    }

    fn steer(&mut self, words: OwnerWords) {
        let line = json!({ "id": words.id, "text": words.text });
        self.to_say.extend(format!("{line}\n").into_bytes());
    }

    fn says(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.to_say)
    }

    fn has_said_all(&self) -> bool {
        !self.listens || self.finished
    }

    fn steered(&mut self) -> Vec<Steered> {
        std::mem::take(&mut self.steered)
    }

    fn shortened(&mut self) -> bool {
        std::mem::take(&mut self.shortened)
    }

    fn did_nothing(&self) -> bool {
        !self.did_something
    }

    fn asks_for(&mut self) -> Option<String> {
        self.asks.take()
    }

    fn answered(&mut self) -> Option<Answered> {
        Answered::new("", &self.model.take()?)
    }

    fn limit(&self) -> Option<Ending> {
        self.repeats.as_ref()?.1.limit()
    }

    fn end(&mut self, exit: Exit) -> Ending {
        if self.finished && exit.code == Some(0) {
            return Ending::Finished;
        }
        if let Some(failure) = self.limit.take() {
            return Ending::Failed {
                failure,
                sure: true,
                detail: "The plan of the stand-in is used up".into(),
            };
        }
        Ending::unexplained(exit, &self.last_error)
    }
}
