//! Claude Code with its input left open, so that it hears the owner while it works. Everything else is as
//! in a run that hears nothing: the same command line, settings and sandbox. See decision 008.

use serde_json::{Value, json};

use super::{Answered, ClaudeReader, Ending, Exit, LogLine, Reader, Stream, at, is_an_id};
use crate::adapter::{Became, OwnerWords, Steered};

/// Beside what every run gets.
pub(super) const HEARS: [&str; 3] = [
    "--input-format",
    "stream-json",
    // It says each message again that it took from its input.
    "--replay-user-messages",
];

pub(super) struct TalkReader {
    reader: ClaudeReader,
    says: Vec<u8>,
    /// Went out, and Claude Code named none of them yet.
    open: Vec<String>,
    /// Went out, and no result named them. One that Claude Code only repeated can still get a turn of its own.
    unanswered: Vec<String>,
    steered: Vec<Steered>,
    /// From then on nothing more goes in, so that it ends once it is done. That is so after its first result.
    is_closed: Option<&'static str>,
    /// The last turn has its result. Words that came right before that begin another one.
    is_over: bool,
    /// The line about a limit that came after the last result. It is for another turn, if one begins.
    next_limit: Option<Vec<u8>>,
}

const FINISHED: &str = "The agent takes no more messages in this run";
const ASKED: &str =
    "The agent asked for something that Orchard cannot answer, so it tells it nothing more";
const MISSED: &str = "Orchard missed something that the agent said, so it tells it nothing more";

impl TalkReader {
    pub fn new(task: &str) -> Self {
        let mut all = Self {
            reader: ClaudeReader::default(),
            says: Vec::new(),
            open: Vec::new(),
            unanswered: Vec::new(),
            steered: Vec::new(),
            is_closed: None,
            is_over: false,
            next_limit: None,
        };
        all.say(task, None);
        all
    }

    fn say(&mut self, text: &str, id: Option<&str>) {
        let mut line = json!({
            "type": "user",
            "message": { "role": "user", "content": text },
            "parent_tool_use_id": null,
        });
        if let Some(id) = id {
            line["uuid"] = id.into();
        }
        // For Node a line also ends at these two, and JSON lets them stand as they are.
        let line = line.to_string();
        let line = line
            .replace('\u{2028}', "\\u2028")
            .replace('\u{2029}', "\\u2029");
        self.says.extend_from_slice(line.as_bytes());
        self.says.push(b'\n');
    }

    /// Whether it is news that it got them.
    fn got(&mut self, id: &str) -> bool {
        let before = self.open.len();
        self.open.retain(|one| one != id);
        let is_news = self.open.len() < before;
        if is_news {
            // Whoever got words began, however the run ends.
            self.reader.may_have_asked = true;
            let (id, became) = (id.into(), Became::Got);
            self.steered.push(Steered { id, became });
        }
        is_news
    }

    /// Nothing of the turn before says how this one ends.
    fn begins_another_turn(&mut self) {
        self.is_over = false;
        self.reader.ending = None;
        self.reader.usage = Default::default();
        self.reader.category.clear();
        self.reader.failed = None;
        self.reader.resets = None;
        self.reader.trouble.went_on();
        if let Some(limit) = self.next_limit.take() {
            self.reader.line(Stream::Out, &limit);
        }
    }

    fn closes(&mut self, why: &'static str) {
        self.is_closed.get_or_insert(why);
    }

    /// The line that is gone can have been its result, and it ends only once its input does. Whatever it
    /// has begun it still finishes. If words are left that begin another turn, that one can have ended in it.
    fn misses(&mut self) {
        self.closes(MISSED);
        if self.is_over && !self.unanswered.is_empty() {
            self.begins_another_turn();
        }
    }

    fn refuse(&mut self, id: String, why: &str) {
        let became = Became::Refused(why.into());
        self.steered.push(Steered { id, became });
    }
}

impl Reader for TalkReader {
    fn usage(&self) -> crate::Usage {
        self.reader.usage()
    }
    fn command_state(&self) -> crate::CommandState {
        self.reader.command_state()
    }

    fn line(&mut self, stream: Stream, line: &[u8]) -> Vec<LogLine> {
        let event = match (stream, serde_json::from_slice::<Value>(line)) {
            (Stream::Out, Ok(event)) => event,
            // Something else can stand in front of it, without a line of its own.
            (Stream::Out, Err(_)) if line.contains(&b'{') => {
                self.misses();
                Value::Null
            }
            _ => Value::Null,
        };
        let is_again = event["type"] == "user" && event["isReplay"] == true;
        let is_new = is_again && self.got(at(&event, "/uuid"));
        let begins = match (at(&event, "/type"), at(&event, "/subtype")) {
            // A turn can also fail before anything else shows that it began.
            ("system", "init") | ("assistant" | "stream_event" | "result", _) => true,
            _ => is_new,
        };
        if self.is_over && begins {
            self.begins_another_turn();
        }
        if is_again {
            // What went in comes out again. It is no work of the agent's.
            self.reader.may_have_asked = true;
            return Vec::new();
        }
        // It would wait for an answer. Without an input it goes on or ends, as in a run that hears nothing.
        if event["type"] == "control_request" {
            self.closes(ASKED);
        }
        if event["type"] == "result" {
            self.is_over = true;
            self.closes(FINISHED);
            let named = event["user_message_uuids"].as_array();
            for id in named.into_iter().flatten().filter_map(Value::as_str) {
                self.got(id);
                self.unanswered.retain(|one| one != id);
            }
        }
        // The limit comes before the words that tell of it, and by itself it begins nothing.
        if self.is_over && event["type"] == "rate_limit_event" {
            self.reader.may_have_asked = true;
            // Another limit that is still open says nothing against this one.
            if event["rate_limit_info"]["status"] == "rejected" {
                self.next_limit = Some(line.into());
            }
            return Vec::new();
        }
        self.reader.line(stream, line)
    }

    fn missed(&mut self) {
        self.misses();
    }

    fn answered(&mut self) -> Option<Answered> {
        self.reader.answered()
    }

    fn asks_for(&mut self) -> Option<String> {
        self.reader.asks_for()
    }

    fn steer(&mut self, words: OwnerWords) {
        if let Some(why) = self.is_closed {
            return self.refuse(words.id, why);
        }
        // It names messages by such IDs only, and nobody says what it does with another one.
        if !is_an_id(&words.id) {
            return self.refuse(words.id, "Claude Code would not take this message");
        }
        self.say(&words.text, Some(&words.id));
        self.unanswered.push(words.id.clone());
        self.open.push(words.id);
    }

    fn says(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.says)
    }

    fn has_said_all(&self) -> bool {
        self.is_closed.is_some()
    }

    fn steered(&mut self) -> Vec<Steered> {
        std::mem::take(&mut self.steered)
    }

    fn shortened(&mut self) -> bool {
        self.reader.shortened()
    }

    fn did_nothing(&self) -> bool {
        self.reader.did_nothing()
    }

    fn limit(&self) -> Option<Ending> {
        self.reader.limit()
    }

    fn end(&mut self, exit: Exit) -> Ending {
        self.reader.end(exit)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapter::Failure;

    const ID: &str = "0199a1b2-0000-4000-8000-000000000001";

    fn words(id: &str) -> OwnerWords {
        OwnerWords {
            id: id.into(),
            text: "Look at the flag".into(),
        }
    }

    fn hears(reader: &mut TalkReader, said: &Value) {
        reader.line(Stream::Out, said.to_string().as_bytes());
    }

    #[test]
    fn every_message_is_one_line_whatever_is_in_it() {
        let task = "One\nTwo\r\u{2028}three\u{2029} \"four\"";
        let mut reader = TalkReader::new(task);
        let said = String::from_utf8(reader.says()).unwrap();
        assert!(!said.contains(['\r', '\u{2028}', '\u{2029}']));
        assert_eq!(said.matches('\n').count(), 1);
        let said: Value = serde_json::from_str(&said).unwrap();
        assert_eq!(at(&said, "/message/content"), task);
    }

    #[test]
    fn nothing_goes_in_after_the_result() {
        let mut reader = TalkReader::new("The task");
        reader.says();
        hears(
            &mut reader,
            &json!({ "type": "user", "uuid": ID, "isReplay": true }),
        );
        assert_eq!(reader.steered(), [], "Nobody sent it");
        assert!(!reader.has_said_all());
        let result = json!({ "type": "result", "subtype": "success", "is_error": false });
        hears(&mut reader, &result);
        assert!(reader.has_said_all());
        reader.steer(words(ID));
        assert_eq!(reader.says(), b"");
        let became = Became::Refused(FINISHED.into());
        let id = ID.into();
        assert_eq!(reader.steered(), [Steered { id, became }]);
    }

    #[test]
    fn a_message_that_claude_code_could_not_name_again_never_goes_out() {
        let mut reader = TalkReader::new("The task");
        reader.says();
        reader.steer(words("message 1"));
        assert_eq!(reader.says(), b"");
        assert!(matches!(
            &reader.steered()[..],
            [Steered {
                became: Became::Refused(_),
                ..
            }]
        ));
    }

    fn result(more: &Value) -> Value {
        let mut all = json!({ "type": "result", "subtype": "success", "is_error": false });
        for (name, value) in more.as_object().unwrap() {
            all[name] = value.clone();
        }
        all
    }

    fn end(reader: &mut TalkReader) -> Ending {
        reader.end(Exit {
            code: Some(0),
            signal: None,
        })
    }

    /// Else another agent could begin with the same yes of the owner.
    #[test]
    fn an_agent_that_got_words_did_something_however_it_ended() {
        let mut reader = TalkReader::new("The task");
        reader.steer(words(ID));
        let failed = json!({ "is_error": true, "result": "Something", "user_message_uuids": [ID] });
        hears(&mut reader, &result(&failed));
        assert!(matches!(
            &reader.steered()[..],
            [Steered {
                became: Became::Got,
                ..
            }]
        ));
        assert!(!reader.did_nothing());
    }

    #[test]
    fn whatever_shows_that_another_turn_began_takes_the_result_of_the_one_before() {
        let signs = [
            json!({ "type": "system", "subtype": "init", "model": "m", "mcp_servers": [] }),
            json!({ "type": "user", "uuid": ID, "isReplay": true }),
            json!({ "type": "assistant", "message": { "content": [] } }),
            json!({ "type": "stream_event", "event": {} }),
        ];
        for sign in signs {
            let mut reader = TalkReader::new("The task");
            reader.steer(words(ID));
            hears(&mut reader, &result(&json!({})));
            hears(&mut reader, &sign);
            let ending = end(&mut reader);
            assert!(
                matches!(ending, Ending::Failed { .. }),
                "{sign}: {ending:?}"
            );
        }
        // These belong to the turn before, or to none.
        for other in [
            json!({ "type": "user", "uuid": ID, "isReplay": true }),
            json!({ "type": "system", "subtype": "task_notification" }),
            json!({ "type": "rate_limit_event", "rate_limit_info": { "status": "allowed" } }),
            json!({ "type": "rate_limit_event",
                "rate_limit_info": { "status": "rejected", "resetsAt": 1_800_000_000 } }),
        ] {
            let mut reader = TalkReader::new("The task");
            reader.steer(words(ID));
            hears(&mut reader, &result(&json!({ "user_message_uuids": [ID] })));
            hears(&mut reader, &other);
            assert_eq!(end(&mut reader), Ending::Finished, "{other}");
        }
    }

    #[test]
    fn a_turn_does_not_end_for_the_reason_of_the_one_before() {
        let limit = json!({ "type": "rate_limit_event",
            "rate_limit_info": { "status": "rejected", "resetsAt": 1_800_000_000 } });
        let said = json!({ "type": "assistant", "error": "rate_limit",
            "message": { "content": [{ "type": "text", "text": "You hit your limit" }] } });
        let over = result(&json!({ "is_error": true, "result": "You hit your limit" }));
        let is_limit = |ending: &Ending| {
            matches!(
                ending,
                Ending::Failed {
                    failure: Failure::UsageLimit { resets: Some(_) },
                    ..
                }
            )
        };
        let mut reader = TalkReader::new("The task");
        reader.steer(words(ID));
        for one in [&limit, &said, &over] {
            hears(&mut reader, one);
        }
        assert!(reader.limit().as_ref().is_some_and(is_limit));
        hears(
            &mut reader,
            &json!({ "type": "user", "uuid": ID, "isReplay": true }),
        );
        assert_eq!(reader.limit(), None);
        let error = json!({ "is_error": true, "subtype": "error_during_execution",
            "errors": ["Not logged in"] });
        hears(&mut reader, &result(&error));
        let ending = end(&mut reader);
        let is_told = matches!(
            &ending,
            Ending::Failed {
                failure: Failure::SignedOut,
                ..
            }
        );
        assert!(is_told, "{ending:?}");

        // Also if nothing else says that another turn began.
        let mut reader = TalkReader::new("The task");
        reader.steer(words(ID));
        for one in [&limit, &said, &over, &result(&error)] {
            hears(&mut reader, one);
        }
        let ending = end(&mut reader);
        let failure = Failure::SignedOut;
        assert!(
            matches!(&ending, Ending::Failed { failure: one, .. } if *one == failure),
            "{ending:?}"
        );

        // One that says nothing of its reset does not get the time of the one before.
        let mut reader = TalkReader::new("The task");
        reader.steer(words(ID));
        for one in [&limit, &said, &over] {
            hears(&mut reader, one);
        }
        let replay = json!({ "type": "user", "uuid": ID, "isReplay": true });
        for one in [&replay, &said, &over] {
            hears(&mut reader, one);
        }
        let ending = end(&mut reader);
        let failure = Failure::UsageLimit { resets: None };
        assert!(
            matches!(&ending, Ending::Failed { failure: one, .. } if *one == failure),
            "{ending:?}"
        );

        // Its own limit still counts, also if it comes first.
        let mut reader = TalkReader::new("The task");
        hears(&mut reader, &result(&json!({})));
        let other = json!({ "type": "rate_limit_event",
            "rate_limit_info": { "status": "allowed" } });
        for one in [&limit, &other, &said, &over] {
            hears(&mut reader, one);
        }
        let ending = end(&mut reader);
        assert!(is_limit(&ending), "{ending:?}");
    }

    /// The line can have been the result, or it wants an answer. Then both would wait.
    #[test]
    fn its_input_ends_once_orchard_missed_something_or_cannot_answer() {
        let cut: fn(&mut TalkReader) = |reader| {
            reader.line(Stream::Out, b"{\"type\":\"result\",\"res");
        };
        let too_long: fn(&mut TalkReader) = |reader| reader.missed();
        let behind: fn(&mut TalkReader) = |reader| {
            reader.line(Stream::Out, b"A warning{\"type\":\"result\"}");
        };
        let asks: fn(&mut TalkReader) = |reader| {
            hears(
                reader,
                &json!({ "type": "control_request", "request_id": "1", "request": {} }),
            );
        };
        for (misses, why) in [
            (cut, MISSED),
            (behind, MISSED),
            (too_long, MISSED),
            (asks, ASKED),
        ] {
            let mut reader = TalkReader::new("The task");
            reader.line(Stream::Out, b"A warning");
            reader.line(Stream::Err, b"{");
            assert!(!reader.has_said_all());
            misses(&mut reader);
            assert!(reader.has_said_all());
            reader.says();
            reader.steer(words(ID));
            assert_eq!(reader.says(), b"");
            let became = Became::Refused(why.into());
            assert_eq!(
                reader.steered(),
                [Steered {
                    id: ID.into(),
                    became
                }]
            );
        }
    }

    #[test]
    fn a_run_is_not_done_if_the_result_of_its_last_turn_is_lost() {
        let cut: fn(&mut TalkReader) = |reader| {
            reader.line(Stream::Out, b"{\"type\":\"result\",\"res");
        };
        for loses in [cut, |reader| reader.missed()] {
            let after = |named: &Value| {
                let mut reader = TalkReader::new("The task");
                reader.steer(words(ID));
                hears(&mut reader, &result(named));
                loses(&mut reader);
                end(&mut reader)
            };
            let ending = after(&json!({}));
            assert!(matches!(ending, Ending::Failed { .. }), "{ending:?}");
            // That Claude Code repeated them does not say that this result answers them.
            let mut reader = TalkReader::new("The task");
            reader.steer(words(ID));
            let replay = json!({ "type": "user", "uuid": ID, "isReplay": true });
            hears(&mut reader, &replay);
            hears(&mut reader, &result(&json!({})));
            loses(&mut reader);
            let ending = end(&mut reader);
            assert!(matches!(ending, Ending::Failed { .. }), "{ending:?}");
            // The first turn took the words, so there is no other one.
            let took = json!({ "user_message_uuids": [ID] });
            assert_eq!(after(&took), Ending::Finished);
        }
    }

    /// Else a run that never reached a model could count as one that did, or the other way around.
    #[test]
    fn only_a_run_that_took_its_task_did_something() {
        let mut reader = TalkReader::new("The task");
        assert!(reader.did_nothing());
        hears(
            &mut reader,
            &json!({ "type": "user", "uuid": ID, "isReplay": true }),
        );
        assert!(!reader.did_nothing());

        let mut reader = TalkReader::new("The task");
        let error = json!({ "is_error": true, "subtype": "error_during_execution" });
        hears(&mut reader, &result(&error));
        assert!(reader.did_nothing());
        // A service counts only what somebody asked of it.
        hears(
            &mut reader,
            &json!({ "type": "rate_limit_event", "rate_limit_info": { "status": "allowed" } }),
        );
        assert!(!reader.did_nothing());
    }
}
