//! Answers the requests of one step of a case, as they were recorded. Nothing goes to the outside.
//! `check-artifact-type` and the journeys of the Host use it.

use std::{
    collections::BTreeMap,
    io::{self, BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::Duration,
};

use serde::Deserialize;
use serde_json::Value as Json;

use crate::check::{filled, same, short};

const TICK: Duration = Duration::from_millis(5);
const SLOWEST: Duration = Duration::from_secs(10);
const LONGEST_LINE: u64 = 64 * 1024;
const LARGEST: u64 = 4 * 1024 * 1024;

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Exchange {
    #[serde(default = "get")]
    method: String,
    url: String,
    /// What has to be in the JSON that it sends. Without it nobody looks at that.
    sends: Option<Json>,
    status: u16,
    #[serde(default)]
    headers: BTreeMap<String, String>,
    #[serde(default)]
    body: Json,
}

fn get() -> String {
    "GET".into()
}

impl Exchange {
    pub(crate) fn filled(mut self, folder: &str) -> Self {
        self.url = self.url.replace("{folder}", folder);
        self.sends = self.sends.map(|sends| filled(sends, folder));
        self.body = filled(self.body, folder);
        self
    }
}

#[derive(Default)]
struct State {
    left: Vec<Exchange>,
    wrong: Vec<String>,
}

pub struct Outside {
    address: String,
    state: Arc<Mutex<State>>,
    stop: Arc<AtomicBool>,
    listens: JoinHandle<()>,
}

impl Outside {
    pub fn open(recorded: Vec<Exchange>) -> io::Result<Self> {
        let listener = TcpListener::bind(("127.0.0.1", 0))?;
        listener.set_nonblocking(true)?;
        let address = format!("http://{}", listener.local_addr()?);
        let left = State {
            left: recorded,
            wrong: vec![],
        };
        let state = Arc::new(Mutex::new(left));
        let stop = Arc::new(AtomicBool::new(false));
        let (shared, stopped) = (state.clone(), stop.clone());
        let listens = thread::spawn(move || {
            let mut answers = vec![];
            while !stopped.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let state = shared.clone();
                        // A program may send several at once and wait for all of them.
                        answers.push(thread::spawn(move || {
                            // A connection without a request is no request.
                            let _ = answer(&stream, &state);
                        }));
                    }
                    Err(_) => thread::sleep(TICK),
                }
            }
        });
        Ok(Self {
            address,
            state,
            stop,
            listens,
        })
    }

    pub fn address(&self) -> String {
        self.address.clone()
    }

    /// What was different from the record.
    pub fn close(self) -> Vec<String> {
        self.stop.store(true, Ordering::Relaxed);
        let _ = self.listens.join();
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let mut wrong = std::mem::take(&mut state.wrong);
        wrong.extend(state.left.drain(..).map(|one| {
            let sends = one.sends.map(|sends| format!(" with {sends}"));
            let sends = short(&sends.unwrap_or_default());
            format!(
                "The program did not send {} {}{sends}.",
                one.method, one.url
            )
        }));
        wrong
    }
}

/// Whether everything in `part` is there too, at each depth. A list is the whole list.
fn holds(all: &Json, part: &Json) -> bool {
    match (all, part) {
        (Json::Object(all), Json::Object(part)) => {
            let mut part = part.iter();
            part.all(|(name, one)| all.get(name).is_some_and(|other| holds(other, one)))
        }
        (Json::Array(all), Json::Array(part)) => {
            all.len() == part.len() && all.iter().zip(part).all(|(all, part)| holds(all, part))
        }
        _ => same(all, part),
    }
}

struct Request {
    method: String,
    url: String,
    body: Vec<u8>,
}

fn answer(stream: &TcpStream, state: &Mutex<State>) -> io::Result<()> {
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(Some(SLOWEST))?;
    let request = read(stream)?;
    let sent = match serde_json::from_slice(&request.body) {
        Ok(sent) => Some(sent),
        Err(_) if request.body.is_empty() => None,
        Err(_) => Some(String::from_utf8_lossy(&request.body).into()),
    };
    let found = {
        let mut state = state.lock().unwrap_or_else(PoisonError::into_inner);
        let at = state.left.iter().position(|one| {
            let sends = one.sends.as_ref();
            let same_body =
                sends.is_none_or(|one| sent.as_ref().is_some_and(|all| holds(all, one)));
            one.method == request.method && one.url == request.url && same_body
        });
        if at.is_none() {
            let with = sent.map(|sent| format!(" with {sent}")).unwrap_or_default();
            let what = short(&format!("{} {}{with}", request.method, request.url));
            let why = format!("The program sent {what}, which `outside` does not have.");
            state.wrong.push(why);
        }
        at.map(|at| state.left.remove(at))
    };
    let (status, headers, body) = match found {
        Some(one) => (one.status, one.headers, one.body),
        None => (501, BTreeMap::new(), "This is not in the case.".into()),
    };
    let (own, body) = match body {
        Json::Null => ("", String::new()),
        Json::String(text) => ("text/plain; charset=utf-8", text),
        other => ("application/json; charset=utf-8", other.to_string()),
    };
    let mut head = format!("HTTP/1.1 {status} Recorded\r\nConnection: close\r\n");
    let has_type = headers
        .keys()
        .any(|name| name.eq_ignore_ascii_case("content-type"));
    if !own.is_empty() && !has_type {
        head += &format!("Content-Type: {own}\r\n");
    }
    for (name, value) in headers {
        let sets_length = [
            "content-length",
            "transfer-encoding",
            "content-encoding",
            "connection",
        ];
        let safe = |text: &str| !text.contains(['\r', '\n']);
        if !sets_length.contains(&&*name.to_ascii_lowercase()) && safe(&name) && safe(&value) {
            head += &format!("{name}: {value}\r\n");
        }
    }
    // These two have no body, and no length either.
    if status != 204 && status != 304 {
        head += &format!("Content-Length: {}\r\n\r\n{body}", body.len());
    } else {
        head += "\r\n";
    }
    let mut stream = stream;
    stream.write_all(head.as_bytes())?;
    stream.flush()
}

fn read(stream: &TcpStream) -> io::Result<Request> {
    let bad = |why: &str| io::Error::new(io::ErrorKind::InvalidData, why);
    let mut from = BufReader::new(stream);
    let mut line = || -> io::Result<String> {
        let mut line = String::new();
        (&mut from).take(LONGEST_LINE).read_line(&mut line)?;
        let whole = line
            .strip_suffix("\r\n")
            .or_else(|| line.strip_suffix('\n'));
        whole.map(Into::into).ok_or_else(|| bad("half a line"))
    };
    let first = line()?;
    let mut words = first.split(' ');
    let (Some(method), Some(target)) = (words.next(), words.next()) else {
        return Err(bad("no request"));
    };
    let url = target.trim_start_matches('/');
    // Some clients make one slash of two.
    let url = match url.split_once(":/") {
        Some((scheme, rest)) => format!("{scheme}://{}", rest.trim_start_matches('/')),
        None => url.into(),
    };
    let method = method.to_owned();
    let (mut length, mut chunked, mut waits) = (0, false, false);
    loop {
        let header = line()?;
        if header.is_empty() {
            break;
        }
        let (name, value) = header.split_once(':').ok_or_else(|| bad("no header"))?;
        let value = value.trim();
        match &*name.to_ascii_lowercase() {
            "content-length" => length = value.parse().map_err(|_| bad("no length"))?,
            "transfer-encoding" => chunked = value.eq_ignore_ascii_case("chunked"),
            "expect" => waits = true,
            _ => {}
        }
    }
    if waits {
        let mut stream = stream;
        stream.write_all(b"HTTP/1.1 100 Continue\r\n\r\n")?;
    }
    let mut body = vec![];
    if chunked {
        loop {
            let size = {
                let mut size = String::new();
                (&mut from).take(LONGEST_LINE).read_line(&mut size)?;
                let size = size.trim().split(';').next().unwrap_or_default().to_owned();
                u64::from_str_radix(&size, 16).map_err(|_| bad("no size"))?
            };
            if size == 0 {
                break;
            }
            if body.len() as u64 + size > LARGEST {
                return Err(bad("too much"));
            }
            (&mut from).take(size).read_to_end(&mut body)?;
            from.read_exact(&mut [0; 2])?;
        }
    } else {
        from.take(length.min(LARGEST)).read_to_end(&mut body)?;
    }
    Ok(Request { method, url, body })
}
