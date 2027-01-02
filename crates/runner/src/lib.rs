//! Git, processes and agent tools for the Host. The README beside this crate says what each tool's
//! sandbox does and does not stop.

mod adapter;
mod attempt;
#[cfg(target_os = "linux")]
mod below;
mod both_ways;
#[cfg(not(target_os = "linux"))]
mod by_group;
mod claude_names;
mod error;
mod git;
mod group;
pub mod guard;
mod hidden;
pub mod in_room;
pub mod leash;
pub mod limits;
mod mouth;
mod only_gateway;
mod port;
mod private;
pub mod room;
mod run;
mod sandbox;
mod serve;
mod short_way;
pub mod stand_in;
mod step;
mod text;
mod toolbox;
#[cfg(target_os = "linux")]
mod way_in;
mod way_out;
#[cfg(test)]
#[path = "../tests/common/written_program.rs"]
mod written_program;

pub use adapter::{
    Adapter, Answer, Answered, Antigravity, Assignment, Availability, Became, ByUse, Claude, Codex,
    CommandCheck, CommandState, Conversation, Effort, Ending, Exit, Failure, Heard, Kind,
    LONGEST_ANSWER, LONGEST_CALL, LeftOf, LimitReading, LineKind, LogLine, McpCommand, Model,
    OwnerWords, Person, Reader, Reset, StandIn, Steered, Stream, Talks, TokenCommand, Usage,
    WhatIsLeft, WhyNot, is_a_model, is_an_id, run_to_end, steers, told_to_stop, tool_log_says_why,
};
pub use attempt::{Attempt, is_a_try};
pub use error::{Error, Result};
pub use git::{
    Account, Apart, Aside, Becomes, Branch, ChangedName, Changes, Chosen, Commit, FileChange,
    Found, Got, Half, Held, Joined, Kept, Known, LeftOut, Leftover, Looked, Misplaced, Name, Named,
    Newer, NotRead, OneCommit, Onto, Opened, Place, Programs, Project, Reason, Repository, Request,
    SAVES_LEAVE, Said, Sent, SignIn, Size, Special, Stood, TakenBack, Tally, Upstream, Words,
    WorkSoFar, WouldJoin, Written, author, begin_repository, halves, has_room, incoming, move_away,
    park, read_file, remove, remove_what_moved, sweep_copy, sweep_locks, take_back_repository,
};
pub use group::{Recorded, Seen, State, Stopped, stop_recorded};
pub use guard::stop_guarded;
pub use hidden::{Traces, stop_hidden};
pub use only_gateway::{Goal, OnlyGateway};
pub use port::{Listening, free_port};
pub use private::{RunFolder, TOOL_LOG};
pub use run::{CommandReports, Ended, Event, GuardCommand, Launch, Run, Waiting};
pub use sandbox::{CheckRoom, Network, Sandbox};
pub use serve::Served;
pub use short_way::remove_short_way;
pub use step::{Does, Edit, Step, StepState, Todo};
pub use text::plain;
pub use toolbox::{
    HOMEBREWS_SETTINGS, Outcome, Toolbox, Tried, Where, before_mise, mise_ignores, mise_trust,
    small_file, try_programs,
};
#[cfg(target_os = "linux")]
pub use way_in::WayIn;
pub use way_out::{LeadsTo, MOST_TO_TOOLS, Reach, Route, Tools};
