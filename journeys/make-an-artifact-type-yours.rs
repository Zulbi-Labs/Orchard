// Guards rights, tap, data: who may trigger an action that the owner changed, and what was sent stays what it was
// Runs with: artifact-types
// In Orchard: yes
//! What is different for one owner at an artifact type that somebody else wrote: other names, fixed words, an action
//! that takes the place of another one, and who may trigger it, everywhere or at one place. Through the
//! real Host, with the tickets of a made-up company.

mod program;

use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::PathBuf,
    thread::sleep,
    time::{Duration, Instant},
};

use program::*;
use serde_json::{Value, json};

const KIND: &str = "/api/kinds/acme%2Fticket";
const NOT_READ: &str = "Your rules let something else happen by itself now. Look at it again.";

struct Desk {
    place: Place,
    host: Orchard,
    project: String,
    task: String,
}

fn until<T>(what: &str, is: impl Fn() -> Option<T>) -> T {
    let began = Instant::now();
    loop {
        if let Some(there) = is() {
            return there;
        }
        assert!(began.elapsed().as_secs() < 60, "never {what}");
        sleep(Duration::from_millis(100));
    }
}

fn at(ticket: &Value, what: &str) -> String {
    format!("/api/artifacts/{}{what}", text(&ticket["id"]))
}

/// What can be done there, by its name.
fn can<'a>(ticket: &'a Value, name: &str) -> Option<&'a Value> {
    ticket["can"]
        .as_array()
        .unwrap()
        .iter()
        .find(|one| one["name"] == name)
}

fn over(defaults: Value, places: Value) -> String {
    let all = json!({"format": 1, "kind": "acme/ticket", "defaults": defaults, "places": places});
    all.to_string()
}

/// "Finish" only asks a bot, as at a company that lets nobody finish anything themselves.
fn by_bot(who: Value) -> Value {
    let mut finish =
        json!({"title": "Finish with the bot", "does": "comment", "with": {"text": "/finish"}});
    if who.is_object() {
        finish["who"] = who;
    }
    json!({"actions": {"finish": finish}})
}

impl Desk {
    fn open(start: impl FnOnce(&Place) -> Orchard) -> Self {
        let place = Place::new();
        let folder = place.data().join("artifact-types/ticket");
        fs::create_dir_all(&folder).unwrap();
        for private in [place.data(), place.data().join("artifact-types")] {
            fs::set_permissions(private, fs::Permissions::from_mode(0o700)).unwrap();
        }
        let ours = concat!(env!("CARGO_MANIFEST_DIR"), "/../../journeys/ticket");
        for file in ["artifact-type.json", "main.mjs"] {
            fs::copy(format!("{ours}/{file}"), folder.join(file)).unwrap();
        }
        place.script("implement", "write a.txt One\nhang\n");
        let host = start(&place);
        let project = host.add_project(&place);
        let task = host.add_task(&project, "New menu");
        let desk = Self {
            place,
            host,
            project,
            task,
        };
        desk.agree();
        desk
    }

    fn and_hold_at(points: &str) -> (Self, Hold) {
        let mut hold = None;
        let desk = Self::open(|place| {
            let (host, its) = Orchard::start_and_hold_at(place, points);
            hold = Some(its);
            host
        });
        (desk, hold.unwrap())
    }

    /// How often somebody looked at an artifact. One question can be about several.
    fn looks(&self) -> usize {
        let asked = self.asked("look").into_iter();
        let artifacts = asked.map(|one| one["artifacts"].as_array().unwrap().len());
        artifacts.sum()
    }

    /// Whoever wants to look by itself had its chance.
    fn nobody_looks_after(self, looks: usize) {
        sleep(Duration::from_millis(1500));
        assert_eq!(self.looks(), looks, "{:#?}", self.asked("look"));
        self.host.stop();
    }

    fn kind(&self) -> Value {
        let all = self.host.get("/api/kinds");
        let mut all = all["attached"].as_array().unwrap().iter();
        all.find(|one| one["id"] == "acme/ticket").unwrap().clone()
    }

    fn agree(&self) {
        let kind = self.kind();
        let mut yes = json!({"shown": kind["shown"]});
        if let Some(number) = kind.pointer("/override/number") {
            yes["override"] = number.clone();
        }
        self.host.tap(&format!("{KIND}/agree"), &yes);
    }

    /// The text and what it takes the place of.
    fn new_text(&self, text: &str) -> Value {
        let kind = self.kind();
        let after = kind
            .pointer("/override/number")
            .cloned()
            .unwrap_or(json!(0));
        json!({"text": text, "after": after, "files": kind["shown"]})
    }

    fn set(&self, text: &str) -> Value {
        self.host
            .tap(&format!("{KIND}/override"), &self.new_text(text));
        self.kind()
    }

    fn looks_at(&self, text: &str) -> Value {
        self.host
            .tap(&format!("{KIND}/override/look"), &json!({"text": text}))
    }

    fn file(&self, name: &str) -> PathBuf {
        let folder = self.place.path("").canonicalize().unwrap();
        folder.join(format!("{name}.ticket.json"))
    }

    /// At once and never in place, because the board and this test read the file while the other writes it.
    fn put(&self, name: &str, ticket: &[u8]) {
        let (file, new) = (self.file(name), self.file(&format!("{name}.new")));
        fs::write(&new, ticket).unwrap();
        fs::rename(new, file).unwrap();
    }

    fn write(&self, name: &str, more: Value) {
        let mut ticket = json!({"title": name, "board": "acme/shop", "column": "Open", "version": 1,
            "comments": []});
        for (key, value) in more.as_object().unwrap() {
            ticket[key] = value.clone();
        }
        self.put(name, ticket.to_string().as_bytes());
    }

    fn change(&self, name: &str, more: Value) {
        let mut ticket = self.says(name);
        for (key, value) in more.as_object().unwrap() {
            ticket[key] = value.clone();
        }
        self.put(name, ticket.to_string().as_bytes());
    }

    fn says(&self, name: &str) -> Value {
        serde_json::from_slice(&fs::read(self.file(name)).unwrap()).unwrap()
    }

    fn comments(&self, name: &str) -> Vec<String> {
        let ticket = self.says(name);
        let all = ticket["comments"].as_array().unwrap().iter();
        all.map(|one| text(&one["text"]).to_owned()).collect()
    }

    fn allow_comment(&self, ticket: &Value) {
        self.allow(ticket, "comment");
    }

    fn allow(&self, ticket: &Value, action: &str) {
        let shown = self.host.get(&at(ticket, ""));
        let link = &shown["links"][0];
        assert_eq!(link["access"][action], false, "{link}");
        let route = format!("/api/links/{}/access", text(&link["id"]));
        self.host.tap(&route,&json!({"number":link["number"],"shown":link["access"]["shown"],"action":action,"allow":true}));
    }

    fn link(&self, name: &str) -> Value {
        self.host.tap("/api/artifacts", &self.to_link(name, true))
    }

    /// What the page sends for that, after it looked what this is and named what rules let happen.
    fn to_link(&self, name: &str, with_place: bool) -> Value {
        self.to_link_to(&self.task, name, with_place)
    }

    fn to_link_to(&self, task: &str, name: &str, with_place: bool) -> Value {
        let file = self.file(name);
        let file = file.display();
        let found = self.host.get(&format!("/api/artifacts/find?text={file}"));
        let one = &found["found"][0];
        let mut new = json!({"kindId": one["kindId"], "theirs": one["theirs"], "taskId": task,
            "role": "What it is about", "wants": []});
        let mut of = format!("task={task}&kind=acme%2Fticket&theirs={file}");
        if let Some(place) = one["place"].as_str().filter(|_| with_place) {
            new["place"] = place.into();
            of += &format!("&place={place}");
        }
        let mut would = self.host.get(&format!("/api/artifacts/would?{of}"));
        new["byItself"] = would["byItself"].take();
        new["lead"] = would["lead"].take();
        new["worker"] = would["worker"].take();
        new
    }

    fn look(&self, ticket: &Value) -> Value {
        self.host.tap(&at(ticket, "/look"), &json!({}))
    }

    fn act(&self, ticket: &Value, name: &str, input: Value) -> Value {
        let now = self.host.get(&at(ticket, ""));
        self.host.tap(&at(ticket, "/act"), &yes(&now, name, input))
    }

    /// Every question about a ticket so far.
    fn asked(&self, question: &str) -> Vec<Value> {
        let all = fs::read_to_string(self.place.path("asked.jsonl")).unwrap_or_default();
        let all = all
            .lines()
            .map(|line| serde_json::from_str::<Value>(line).unwrap());
        all.filter(|one| one["question"] == question).collect()
    }

    fn rules(&self, what: &str) -> String {
        format!("/api/projects/{}/rules{what}", self.project)
    }

    fn rule(&self, action: &Value, who: &str, more: Value) -> Value {
        let mut rule = json!({"kindId": "acme/ticket", "action": action["name"], "who": who,
            "conditions": [], "input": [], "shown": action["shown"], "number": 0});
        for (name, value) in more.as_object().unwrap() {
            rule[name] = value.clone();
        }
        rule
    }

    /// Whatever may happen by itself had its chance.
    fn waits(&self, ticket: &Value) -> Value {
        self.look(ticket);
        sleep(Duration::from_millis(1500));
        self.host.get(&at(ticket, ""))
    }
}

/// The owner's yes to what is on this screen.
fn yes(ticket: &Value, name: &str, input: Value) -> Value {
    json!({"action": name, "input": input, "version": ticket["version"],
        "reading": ticket["reading"], "shown": can(ticket, name).unwrap()["shown"]})
}

fn no_more() -> Value {
    json!({})
}

/// An artifact type can say with what it found where that is. Then the page names only what counts there, and the
/// first reading has to say the same.
#[test]
fn the_page_names_what_counts_where_the_link_says_and_nothing_else_happens() {
    let desk = Desk::open(Orchard::start);
    let who = json!({"may": "by_itself", "conditions": [{"field": "agreed", "is": true}]});
    let comments = |title: &str, says: &str| {
        let one = json!({"title": title, "says": "Writes it there.", "does": "comment",
            "with": {"text": says}, "who": who});
        json!({"actions": {"tell": one}})
    };
    let places = json!({"acme/shop": comments("Tell the shop", "/shop"),
        "acme/kitchen": comments("Tell the kitchen", "/kitchen")});
    desk.set(&over(json!({}), places));
    desk.agree();
    for (name, board) in [
        ("menu", "acme/shop"),
        ("soup", "acme/kitchen"),
        ("salad", "acme/garden"),
        ("moved", "acme/shop"),
        ("secret", "acme/garden"),
    ] {
        desk.write(name, json!({"board": board, "agreed": true}));
    }
    let to_link = |name: &str| desk.to_link(name, true);
    assert_eq!(titles(&to_link("menu")), ["Tell the shop"]);
    assert_eq!(titles(&to_link("soup")), ["Tell the kitchen"]);
    assert_eq!(titles(&to_link("salad")), [""; 0]);
    let all = ["Tell the kitchen", "Tell the shop"];
    assert_eq!(titles(&desk.to_link("salad", false)), all);

    // What the page named is what the Host compares, also for one that nobody read yet.
    let mut less = to_link("menu");
    less["byItself"] = json!([]);
    assert_eq!(desk.host.refused("/api/artifacts", &less).0, 409);
    less["place"] = "acme\nshop".into();
    assert_eq!(desk.host.refused("/api/artifacts", &less).0, 404);
    let soup = desk.link("soup");
    assert_eq!(soup.get("placeBefore"), None, "{soup}");
    desk.allow(&soup, "change");
    until("the kitchen heard of it", || {
        (desk.comments("soup") == ["/kitchen"]).then_some(())
    });

    // The board got another name after the page had looked. The owner's yes was not for what counts there.
    let new = to_link("moved");
    desk.change("moved", json!({"board": "acme/kitchen"}));
    let moved = desk.host.tap("/api/artifacts", &new);
    let shown = desk.waits(&moved);
    assert_eq!(
        (&shown["place"], &shown["placeBefore"]),
        (&json!("acme/kitchen"), &json!("acme/shop")),
        "{shown}"
    );
    assert_eq!(desk.comments("moved"), [""; 0], "{shown}");
    // "This is right" is a yes to what counts there, so the page names that too.
    assert_eq!(titles(&shown), ["Tell the kitchen"]);
    let mut there = json!({"place": "acme/kitchen"});
    let place = at(&moved, "/place");
    let (code, why) = desk.host.refused(&place, &there);
    assert_eq!((code, &*why), (409, NOT_READ));
    let still = desk.waits(&moved);
    assert_eq!(still["placeBefore"], "acme/shop", "{still}");
    assert_eq!(desk.comments("moved"), [""; 0], "{still}");
    there["byItself"] = still["byItself"].clone();
    let shown = desk.host.tap(&place, &there);
    assert_eq!(shown.get("byItself"), None, "{shown}");
    desk.allow(&moved, "change");
    until("the kitchen heard of this one", || {
        (desk.comments("moved") == ["/kitchen"]).then_some(())
    });

    // Nobody could read this one yet, and what the link said still counts.
    desk.write("lost", json!({"board": "acme/shop", "agreed": false}));
    let new = to_link("lost");
    let there = fs::read(desk.file("lost")).unwrap();
    desk.put("lost", b"{");
    let lost = desk.host.tap("/api/artifacts", &new);
    assert_eq!(lost["reading"], 0, "{lost}");
    desk.put("lost", &there);
    assert_eq!(titles(&desk.to_link("lost", false)), ["Tell the shop"]);

    // The same for a link of an agent, before the owner confirms it.
    desk.write(
        "theirs",
        json!({"board": "acme/kitchen", "found": "acme/shop", "agreed": true}),
    );
    let run = desk.host.start_phase(&desk.task, "Implement");
    let run = phase(&run, "Implement");
    let link = json!({"names": desk.file("theirs"), "role": "Another one"});
    let theirs = call(&desk.place, run, "link_artifact", &link).unwrap();
    let theirs = format!("/api/artifacts/{}", text(&theirs["artifact"]));
    let shown = desk.host.get(&theirs);
    assert_eq!(shown["placeBefore"], "acme/shop", "{shown}");
    // It belongs to no task yet, so "This is right" lets nothing happen. But the shop can come back.
    assert_eq!(shown.get("byItself"), None, "{shown}");
    assert_eq!(titles(&shown["links"][0]), ["Tell the shop"]);

    // Without a place in the link the page named all, so the first reading decides at once.
    desk.change("secret", json!({"board": "acme/shop"}));
    let secret = desk
        .host
        .tap("/api/artifacts", &desk.to_link("secret", false));
    assert_eq!(secret.get("placeBefore"), None, "{secret}");
    desk.allow(&secret, "change");
    until("the shop heard of it", || {
        (desk.comments("secret") == ["/shop"]).then_some(())
    });
}

/// "Tell" at both places, each with other words.
fn tells(shop: &str) -> String {
    let who = json!({"may": "by_itself", "conditions": [{"field": "agreed", "is": true}]});
    let tells = |title: &str| {
        json!({"actions": {"tell": {"title": title, "says": "Writes it there.", "does": "comment",
            "with": {"text": title}, "who": who}}})
    };
    let kitchen = tells("Tell the kitchen");
    over(
        json!({}),
        json!({"acme/shop": tells(shop), "acme/kitchen": kitchen}),
    )
}

fn titles(new: &Value) -> Vec<&str> {
    let all = new["byItself"].as_array().unwrap().iter();
    all.map(|one| text(&one["title"])).collect()
}

/// Orchard read it, but its artifact type did not say where it is. The next look can say that.
#[test]
fn one_that_was_read_without_a_place_can_turn_out_to_be_at_any() {
    let mut hold = None;
    let desk = Desk::open(|place| {
        let (host, held) = Orchard::start_and_hold_at(place, "link compared");
        hold = Some(held);
        host
    });
    let hold = hold.unwrap();
    desk.set(&tells("Tell the shop"));
    desk.agree();
    let nowhere = json!({"board": null, "agreed": true});
    for name in ["any", "found", "late"] {
        desk.write(name, nowhere.clone());
        let there = desk.link(name);
        assert_eq!((&there["reading"], there.get("place")), (&json!(1), None));
    }
    let another = desk.host.add_task(&desk.project, "Another menu");
    let of_another = |name: &str| desk.to_link_to(&another, name, true);
    let both = ["Tell the kitchen", "Tell the shop"];
    let new = of_another("any");
    assert_eq!(titles(&new), both);
    let mut less = new.clone();
    less["byItself"].as_array_mut().unwrap().pop();
    let (code, why) = desk.host.refused("/api/artifacts", &less);
    assert_eq!((code, &*why), (409, NOT_READ));

    // If the artifact type says it with what it found, only that counts, and another one waits.
    desk.change("found", json!({"found": "acme/shop"}));
    let new = of_another("found");
    assert_eq!(titles(&new), ["Tell the shop"]);
    let found = desk.host.tap("/api/artifacts", &new);
    desk.change("found", json!({"board": "acme/kitchen"}));
    let shown = desk.waits(&found);
    assert_eq!(shown["placeBefore"], "acme/shop", "{shown}");
    assert_eq!(desk.comments("found"), [""; 0]);

    // A look says another place while the tap is on its way.
    desk.change("late", json!({"found": "acme/shop"}));
    let new = of_another("late");
    hold.on();
    std::thread::scope(|scope| {
        let tapped = scope.spawn(|| desk.host.refused("/api/artifacts", &new));
        hold.until_there();
        desk.change("late", json!({"board": "acme/kitchen", "agreed": false}));
        let there = desk.host.get("/api/artifacts");
        let mut there = there.as_array().unwrap().iter();
        let late = there.find(|one| one["title"] == "late").unwrap();
        assert_eq!(desk.look(late)["place"], "acme/kitchen");
        hold.go_on();
        assert_eq!(tapped.join().unwrap().0, 409);
    });
}

/// A rule triggered it, and nobody read what the rules let happen at the new one.
#[test]
fn what_an_action_makes_waits_for_the_owner() {
    let desk = making_tickets();
    desk.set(&tells("Tell the shop"));
    desk.agree();
    let kitchen = json!({"board": "acme/kitchen", "agreed": true});
    for name in ["next", "mine"] {
        desk.write(name, kitchen.clone());
    }
    let mine = desk.link("mine");
    let makes = |name: &str, place: &str| json!({"agreed": true, "makes": {"id": desk.file(name), "place": place}});
    desk.write("menu", makes("next", "acme/kitchen"));
    let menu = desk.link("menu");
    assert!(menu["links"][0]["access"].get("comment").is_none());
    assert!(desk.comments("menu").is_empty());
    desk.allow(&menu, "change");
    let next = until("the next one is there", || {
        let all = desk.host.get("/api/artifacts");
        let mut all = all.as_array().unwrap().iter();
        all.find(|one| one["title"] == "next").cloned()
    });
    let shown = desk.waits(&next);
    let link = &shown["links"][0];
    let from = json!({"artifactId": menu["id"], "artifact": "menu", "action": "Tell the shop"});
    assert_eq!(
        (&link["confirmed"], &link["madeBy"]),
        (&json!(false), &from),
        "{shown}"
    );
    assert_eq!(titles(link), ["Tell the kitchen"]);
    assert_eq!(
        link["byItself"][0]["decision"],
        shown["rules"][0]["decision"]
    );
    assert!(link["byItself"][0].get("permission").is_none());
    assert_eq!(
        desk.to_link("next", true)["byItself"][0]["decision"],
        link["byItself"][0]["decision"]
    );
    assert_eq!(
        shown["rules"][0]["rests"],
        "You did not confirm this link yet. Do that first."
    );
    assert_eq!(desk.comments("next"), [""; 0]);
    let confirm = format!("/api/links/{}", text(&link["id"]));
    let mut yes = json!({"number": link["number"], "role": link["role"], "wants": []});
    let (code, why) = desk.host.refused(&confirm, &yes);
    assert_eq!((code, &*why), (409, NOT_READ));
    yes["byItself"] = link["byItself"].clone();
    desk.host.tap(&confirm, &yes);
    until("the kitchen heard of it", || {
        (desk.comments("next") == ["Tell the kitchen"]).then_some(())
    });

    // One that the owner linked before stays confirmed.
    desk.write("again", makes("mine", "acme/kitchen"));
    let again = desk.link("again");
    desk.allow(&again, "change");
    until("it was made", || {
        let now = desk.host.get(&at(&again, ""));
        (now["actions"][0]["made"] == mine["id"]).then_some(())
    });
    let links = desk.host.get(&at(&mine, ""))["links"].clone();
    assert_eq!(links, mine["links"]);

    // Its artifact type said another place than the first reading.
    desk.write("other", kitchen);
    desk.write("third", makes("other", "acme/shop"));
    desk.allow(&desk.link("third"), "change");
    let other = until("the other one is there", || {
        let all = desk.host.get("/api/artifacts");
        let mut all = all.as_array().unwrap().iter();
        all.find(|one| one["title"] == "other").cloned()
    });
    let shown = desk.host.get(&at(&other, ""));
    assert_eq!(shown["placeBefore"], "acme/shop", "{shown}");
}

/// What the owner chose is read only once nothing else of theirs can be saved.
#[test]
fn what_becomes_different_during_a_tap_needs_a_yes_of_its_own() {
    let mut hold = None;
    let desk = Desk::open(|place| {
        let (host, held) = Orchard::start_and_hold_at(place, "link asked");
        hold = Some(held);
        host
    });
    let hold = hold.unwrap();
    desk.set(&tells("Tell the shop"));
    desk.agree();
    let agreed = json!({"agreed": true});
    desk.write("menu", agreed.clone());
    desk.write("theirs", agreed);
    let run = desk.host.start_phase(&desk.task, "Implement");
    let run = phase(&run, "Implement");
    let link = json!({"names": desk.file("theirs"), "role": "Another one"});
    let theirs = call(&desk.place, run, "link_artifact", &link).unwrap();
    let theirs = format!("/api/artifacts/{}", text(&theirs["artifact"]));
    let theirs = desk.host.get(&theirs)["links"][0].clone();
    assert_eq!(titles(&theirs), ["Tell the shop"]);

    let new = desk.to_link("menu", true);
    let yes = json!({"number": theirs["number"], "role": theirs["role"], "wants": [],
        "byItself": theirs["byItself"]});
    let confirm = format!("/api/links/{}", text(&theirs["id"]));
    for (path, tap, says) in [
        ("/api/artifacts", new, "Tell all of the shop"),
        (&confirm, yes, "Tell everybody"),
    ] {
        hold.on();
        std::thread::scope(|scope| {
            let tapped = scope.spawn(|| desk.host.refused(path, &tap));
            hold.until_there();
            desk.set(&tells(says));
            hold.go_on();
            let (code, why) = tapped.join().unwrap();
            assert_eq!((code, &*why), (409, NOT_READ), "{path}");
        });
        // The next one is for what is different now.
        desk.set(&tells("Tell the shop"));
    }
}

/// Nothing else of the owner is saved between the comparison and the yes to a place.
#[test]
fn what_becomes_different_waits_for_the_yes_to_a_place() {
    let mut hold = None;
    let desk = Desk::open(|place| {
        let (host, held) = Orchard::start_and_hold_at(place, "place compared");
        hold = Some(held);
        host
    });
    let hold = hold.unwrap();
    desk.set(&tells("Tell the shop"));
    desk.agree();
    desk.write("menu", json!({"agreed": false}));
    let menu = desk.link("menu");
    desk.change("menu", json!({"board": "acme/kitchen"}));
    let shown = desk.look(&menu);
    let mut yes = json!({"place": "acme/kitchen", "byItself": shown["byItself"]});
    yes["requestId"] = new_id().into();
    let place = at(&menu, "/place");
    hold.on();
    std::thread::scope(|scope| {
        let tapped = scope.spawn(|| desk.host.tap(&place, &yes));
        hold.until_there();
        let saved = scope.spawn(|| desk.set(&tells("Tell everybody")));
        sleep(Duration::from_millis(700));
        let waits = !saved.is_finished();
        hold.go_on();
        tapped.join().unwrap();
        saved.join().unwrap();
        assert!(waits, "it was saved in between");
    });
    // The same tap once more is no other one, whatever is different since.
    desk.host.tap(&place, &yes);
}

#[test]
fn the_narrowest_word_counts_and_the_page_says_whose_it_is() {
    let desk = Desk::open(Orchard::start);
    desk.write("back", json!({"board": "acme/back"}));
    desk.write("front", json!({"board": "ACME/Front"}));
    let (back, front) = (desk.link("back"), desk.link("front"));
    let mut everywhere = by_bot(json!({"may": "worker"}));
    everywhere["actions"]["finish"]["with"]["text"] = "/finish {version}".into();
    everywhere["fields"] = json!({"state": {"title": "Column"}});
    let places = json!({"acme/front": {
        "actions": {"finish": {"does": "finish"}, "move": {"who": {"may": "lead"}}},
        "fields": {"state": {"valueTitles": {"open": "waiting"}}}}});
    let kind = desk.set(&over(everywhere, places));
    assert_eq!(kind["override"]["unusedPlaces"], json!([]), "{kind}");

    let back = desk.host.get(&at(&back, ""));
    let finish = can(&back, "finish").unwrap();
    assert_eq!(finish["title"], "Finish with the bot");
    assert_eq!(finish["standsInFor"], "Finish");
    assert_eq!(finish["fixed"][0]["value"], "/finish {version}");
    let from = json!({"title": "everywhere", "does": "everywhere", "with.text": "everywhere",
        "who": "everywhere"});
    assert_eq!(finish["from"], from);
    // It has to meet what both need, and says what nobody can compare.
    assert_eq!(finish["always"].as_array().unwrap().len(), 2, "{finish}");
    assert_eq!(finish["canBeUndone"], false);
    assert!(text(&finish["risk"]).contains("Nobody can open it again."));
    assert!(
        text(&finish["unprotected"]).contains("only the bot"),
        "{finish}"
    );
    assert_eq!(back["fields"][0]["title"], "Column");

    // Here it is the one of the artifact type, and nothing of the wider word is left.
    let front = desk.host.get(&at(&front, ""));
    let finish = can(&front, "finish").unwrap();
    assert_eq!(finish["title"], "Finish");
    assert_eq!(
        (&finish["fixed"], finish.get("standsInFor")),
        (&json!([]), None)
    );
    assert_eq!(finish["from"], json!({"does": "place"}));
    assert_eq!(front["fields"][0]["valueTitle"], "waiting", "{front}");

    // Nobody can change the fixed words, and the version of the yes stands in them.
    let mut own_words = yes(
        &back,
        "finish",
        json!([{"name": "text", "value": "/finish 7"}]),
    );
    assert_eq!(desk.host.refused(&at(&back, "/act"), &own_words).0, 400);
    own_words["input"] = json!([]);
    let done = desk.host.tap(&at(&back, "/act"), &own_words);
    assert_eq!(
        (&done["state"], &done["changes"]),
        (&json!("did"), &json!("This stands there: /finish 1"))
    );
    assert_eq!(desk.comments("back"), ["/finish 1"]);
    assert_eq!(desk.act(&front, "finish", json!([]))["state"], "did");
    assert_eq!(desk.says("front")["column"], "Done");

    // Of the rules the one for this ticket counts, then the project's, then the owner's for a place.
    let here = |ticket: &Value, action: &str| {
        let now = desk.host.get(&at(ticket, ""));
        let mut rules = now["rules"].as_array().unwrap().iter();
        let rule = rules.find(|one| one["action"] == action).cloned();
        rule.map(|one| (one["who"].clone(), one["number"] == 0, one["from"].clone()))
    };
    let place = |who: &str, from: &str| Some((json!(who), true, json!(from)));
    assert_eq!(here(&back, "finish"), place("worker", "everywhere"));
    assert_eq!(here(&front, "finish"), None);
    assert_eq!(here(&front, "move"), place("lead", "place"));
    assert_eq!(here(&back, "move"), None);
    let finish = can(&back, "finish").unwrap();
    let everywhere = desk.host.get(&desk.rules(""))["everywhere"].clone();
    assert_eq!(everywhere.as_array().unwrap().len(), 2, "{everywhere}");
    let rules = desk
        .host
        .tap(&desk.rules(""), &desk.rule(finish, "by_itself", no_more()));
    assert_eq!(rules["everywhere"].as_array().unwrap().len(), 1, "{rules}");
    assert_eq!(
        here(&back, "finish"),
        Some((json!("by_itself"), false, Value::Null))
    );
    let for_task = desk.rule(finish, "worker", json!({"taskId": desk.task}));
    desk.host.tap(&desk.rules(""), &for_task);
    assert_eq!(
        here(&back, "finish"),
        Some((json!("worker"), false, Value::Null))
    );
    let only_here = desk.rule(finish, "by_itself", json!({"artifactId": back["id"]}));
    desk.host.tap(&desk.rules(""), &only_here);
    assert_eq!(
        here(&back, "finish"),
        Some((json!("by_itself"), false, Value::Null))
    );
    desk.host.stop();
}

#[test]
fn a_yes_is_for_exactly_the_text_that_was_shown() {
    let desk = Desk::open(Orchard::start);
    desk.write("menu", json!({"ready": true, "agreed": true}));
    let ticket = desk.link("menu");
    let path = format!("{KIND}/override");
    let wrong = "{\n \"format\": 1,\n \"kind\": \"acme/ticket\",\n \"defaults\": {\"actions\": {\n\
                 \"finish\": {\"always\": []},\n \"jump\": {\"title\": \"Jump\"} } }\n}";
    let look = desk.looks_at(wrong);
    let problem = &look["problems"][0];
    assert!(text(&problem["at"]).starts_with("Line 5"), "{look}");
    let (code, why) = desk.host.refused(&path, &desk.new_text(wrong));
    assert!(code == 400 && why.contains("Line 5"), "{why}");

    let one = over(
        by_bot(json!({"may": "by_itself"})),
        json!({"acme/none": {}}),
    );
    let look = desk.looks_at(&one);
    assert_eq!(look["problems"], json!([]), "{look}");
    assert_eq!(look["atOnce"][0]["title"], "New menu", "{look}");
    let says = look["changes"].to_string();
    assert!(
        says.contains("“Finish with the bot” takes the place of “Finish”"),
        "{says}"
    );
    assert!(
        says.contains("Orchard does “Finish with the bot” by itself everywhere"),
        "{says}"
    );
    assert_eq!(desk.kind().get("override"), None, "a look keeps nothing");

    // The files changed under it, or somebody else said something in between.
    let two = over(json!({"actions": {"finish": {"hide": true}}}), json!({}));
    let (first, second) = (desk.new_text(&two), desk.new_text(&one));
    let mut old = first.clone();
    old["files"] = "others".into();
    assert_eq!(desk.host.refused(&path, &old).0, 409);
    desk.host.tap(&path, &first);
    assert_eq!(desk.host.refused(&path, &second).0, 409);
    let kind = desk.kind();
    assert_eq!(kind["override"]["text"], two.as_str());
    let ticket = desk.host.get(&at(&ticket, ""));
    assert!(can(&ticket, "finish").is_none());

    // The answer to a yes from before was lost, and the page sends it again.
    let mut again = desk.new_text(&one);
    again["requestId"] = new_id().into();
    desk.host.tap(&path, &again);
    desk.host.tap(&path, &again);
    let kind = desk.kind();
    assert_eq!(kind["override"]["number"], 2);
    assert_eq!(kind["override"]["unusedPlaces"], json!(["acme/none"]));
    // A page from before still has the artifact type's own words.
    let mut before = yes(&desk.link("menu"), "finish", json!([]));
    before["shown"] = kind["shown"].clone();
    assert_eq!(desk.host.refused(&at(&ticket, "/act"), &before).0, 409);
    let remove = format!("{path}/remove");
    let files = kind["shown"].clone();
    for old in [
        json!({"after": 1, "files": files}),
        json!({"after": 2, "files": "others"}),
    ] {
        assert_eq!(desk.host.refused(&remove, &old).0, 409);
    }
    desk.host.tap(&remove, &json!({"after": 2, "files": files}));
    assert_eq!(desk.kind().get("override"), None);
    desk.host.stop();
}

#[test]
fn by_itself_it_happens_only_where_nothing_speaks_against_it() {
    let desk = Desk::open(Orchard::start);
    desk.write("menu", json!({"ready": true, "agreed": false}));
    desk.write(
        "nowhere",
        json!({"board": null, "ready": true, "agreed": true}),
    );
    let (menu, nowhere) = (desk.link("menu"), desk.link("nowhere"));
    desk.set(&over(by_bot(json!({"may": "by_itself"})), json!({})));
    desk.allow(&menu, "change");
    // Somebody does not agree yet, and of the other one nobody knows where it is.
    let shown = desk.waits(&menu);
    assert_eq!(
        shown["rules"][0]["conditions"][1]["holds"], false,
        "{shown}"
    );
    let shown = desk.waits(&nowhere);
    assert_eq!(
        (&shown["rules"], shown.get("place")),
        (&json!([]), None),
        "{shown}"
    );
    assert_eq!(
        can(&shown, "finish").unwrap()["title"],
        "Finish with the bot"
    );
    assert!(desk.comments("menu").is_empty() && desk.comments("nowhere").is_empty());

    desk.change("menu", json!({"agreed": true}));
    desk.look(&menu);
    until("asked the bot", || {
        (desk.comments("menu") == ["/finish"]).then_some(())
    });

    // The board has another name now, and an exception there could forbid it.
    desk.change("menu", json!({"agreed": false}));
    desk.look(&menu);
    desk.change(
        "menu",
        json!({"board": "acme/kitchen", "agreed": true, "version": 2}),
    );
    let shown = desk.waits(&menu);
    assert_eq!(
        (&shown["place"], &shown["placeBefore"]),
        (&json!("acme/kitchen"), &json!("acme/shop")),
        "{shown}"
    );
    assert_eq!(desk.comments("menu").len(), 1, "{shown}");
    let old = json!({"place": "acme/shop"});
    assert_eq!(desk.host.refused(&at(&menu, "/place"), &old).0, 409);
    let shown = desk.host.tap(
        &at(&menu, "/place"),
        &json!({"place": "acme/kitchen", "byItself": shown["byItself"]}),
    );
    assert_eq!(shown.get("placeBefore"), None, "{shown}");
    until("asked again", || {
        (desk.comments("menu").len() == 2).then_some(())
    });

    // One tap ends all of it in this project.
    let ended = desk.host.tap(&desk.rules("/end"), &json!({}));
    let rules = ended["rules"].as_array().unwrap();
    assert_eq!(rules.len(), 1, "{ended}");
    assert_eq!(
        (&rules[0]["who"], &ended["everywhere"]),
        (&json!("owner"), &json!([]))
    );
    assert_eq!(
        rules[0]["says"],
        "“Finish with the bot” waits for you each time."
    );
    desk.change("menu", json!({"agreed": false}));
    desk.look(&menu);
    desk.change("menu", json!({"agreed": true, "version": 3}));
    desk.waits(&menu);
    assert_eq!(desk.comments("menu").len(), 2);
    desk.host.stop();
}

#[test]
fn an_agent_cannot_go_around_what_the_owner_changed() {
    let desk = Desk::open(Orchard::start);
    desk.write("menu", json!({"ready": true, "agreed": true}));
    let ticket = desk.link("menu");
    let mut mine = by_bot(Value::Null);
    mine["actions"]["comment"] = json!({"who": {"may": "worker"}});
    mine["actions"]["delete"] = json!({"hide": true});
    mine["actions"]["run_ci"] = json!({"title":"Run CI","does":"comment","with":{"text":"/ci run"}, "who":{"may":"worker"}});
    mine["actions"]["thank"] = json!({"title": "Say thanks", "does": "comment",
        "starts": {"text": "Thank you"}, "who": {"may": "worker"}});
    mine["actions"]["greet"] = json!({"title": "Greet", "does": "comment",
        "with": {"text": "From the team"}});
    mine["actions"]["ping"] = json!({"title": "Ask everybody", "does": "comment",
        "with": {"text": "@acme-bot ping everybody"}});
    let old = desk.host.get(&at(&ticket, ""));
    desk.set(&over(mine, json!({})));
    let run = desk.host.start_phase(&desk.task, "Implement");
    let run = phase(&run, "Implement");
    let ask = |tool: &str, given: Value| call(&desk.place, run, tool, &given);
    let read = || ask("read_artifact", json!({"artifact": ticket["id"]})).unwrap();
    let names: Vec<_> = read()["actions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|one| one["action"].clone())
        .collect();
    assert_eq!(
        names,
        [
            "finish", "move", "comment", "greet", "ping", "run_ci", "thank"
        ]
    );
    let propose = |action: &str, input: Value| {
        ask(
            "propose_action",
            json!({"artifact": ticket["id"], "action": action, "reading": read()["reading"],
            "input": input, "why": "It is ready."}),
        )
    };
    let words = |words: &str| json!([{"name": "text", "value": words}]);

    desk.allow_comment(&ticket);
    for (order, same_as) in [
        ("/ci run", "Run CI"),
        ("  /FINISH now", "Finish"),
        ("I would `/finish` it.", "Finish"),
        ("Dear @acme-bot, thank you", "Ask everybody"),
        ("Thank you too", "Say thanks"),
        ("From the team", "Greet"),
    ] {
        let draft = propose("comment", words(order)).unwrap();
        assert_eq!(draft["state"], "asks", "{order}: {draft}");
        let now = desk.host.get(&at(&ticket, ""));
        let mut drafts = now["actions"].as_array().unwrap().iter();
        let shown = drafts.find(|one| one["id"] == draft["id"]).unwrap();
        assert_eq!(shown["sameAs"], same_as, "{shown}");
        assert_eq!(shown["input"], words(&format!("From Orchard\n\n{order}")));
    }
    assert_eq!(propose("thank", words("/finish")).unwrap()["state"], "asks");
    assert_eq!(propose("finish", json!([])).unwrap()["state"], "asks");
    assert_eq!(desk.comments("menu"), [""; 0]);
    let polite = propose("comment", words("I would finish it.")).unwrap();
    assert_eq!(polite["state"], "did", "{polite}");
    // Its own words are its own, and nobody else's.
    let thanks = propose("thank", words("Thank you all")).unwrap();
    assert_eq!(thanks["state"], "did", "{thanks}");
    assert_eq!(
        desk.comments("menu"),
        [
            "From Orchard\n\nThank you all",
            "From Orchard\n\nI would finish it."
        ]
    );

    // Nobody can reach a hidden one: no agent, no page from before, no rule.
    assert!(
        propose("delete", json!([]))
            .unwrap_err()
            .contains("There is no such action")
    );
    let delete = yes(&old, "delete", json!([]));
    assert_eq!(desk.host.refused(&at(&ticket, "/act"), &delete).0, 404);
    let rule = desk.rule(can(&old, "delete").unwrap(), "worker", no_more());
    assert_ne!(desk.host.refused(&desk.rules(""), &rule).0, 200);
    assert_eq!(desk.asked("act").len(), 2);
    assert_eq!(
        propose("comment", words("See https://example.org/a")).unwrap()["state"],
        "did"
    );
    assert_eq!(propose("run_ci", json!([])).unwrap()["state"], "asks");
    desk.allow(&ticket, "change");
    assert_eq!(propose("run_ci", json!([])).unwrap()["state"], "did");
    assert_eq!(desk.comments("menu")[0], "/ci run");
    desk.host.stop();
}

/// The artifact type proposes three things, and knows nothing of what the owner changed.
#[test]
fn a_kind_proposes_only_what_somebody_can_do_here() {
    let desk = Desk::open(|place| {
        place.script("implement", "write a.txt One\ncall take_messages {}\n\
             call finish_phase {\"summary\": \"Done\", \"gaps\": [], \"handled\": \"$ids\"}\nfinish\n");
        Orchard::start(place)
    });
    desk.write("menu", json!({"ready": true}));
    let ticket = desk.link("menu");
    let mut mine = by_bot(Value::Null);
    mine["actions"]["delete"] = json!({"hide": true});
    desk.set(&over(mine, json!({})));
    desk.host.start_phase(&desk.task, "Implement");
    desk.host.until_checked(&desk.task, "Implement");
    desk.host.accept(&desk.task, "Implement", true);
    let shown = until("two drafts", || {
        let now = desk.host.get(&at(&ticket, ""));
        (now["actions"].as_array()?.len() >= 2).then_some(now)
    });
    let drafts = shown["actions"].as_array().unwrap();
    let comment = drafts
        .iter()
        .find(|one| one["action"] == "comment")
        .unwrap();
    let mut approve = yes(&shown, "comment", comment["input"].clone());
    approve["proposal"] = comment["id"].clone();
    let mut stripped = approve.clone();
    stripped["input"][0]["value"] = "Thanks".into();
    let path = at(&ticket, "/act");
    assert!(
        desk.host
            .refused(&path, &stripped)
            .1
            .contains("From Orchard")
    );
    desk.change("menu", json!({"refuse": true}));
    let mut previous = desk.host.tap(&path, &approve);
    assert_eq!(previous["id"], comment["id"]);
    for attempt in 1..=2 {
        assert_eq!(previous["state"], "refused", "{previous}");
        let mut retry = yes(&shown, "comment", previous["input"].clone());
        retry["retryOf"] = previous["id"].clone();
        let mut stripped = retry.clone();
        stripped["input"][0]["value"] = "Thanks".into();
        assert!(
            desk.host
                .refused(&path, &stripped)
                .1
                .contains("From Orchard")
        );
        if attempt == 2 {
            desk.change("menu", json!({"refuse": false}));
        }
        retry["requestId"] = new_id().into();
        previous = desk.host.tap(&path, &retry);
        assert_eq!(desk.host.tap(&path, &retry)["id"], previous["id"]);
    }
    assert_eq!(desk.comments("menu"), ["From Orchard\n\nThanks"]);
    let mut drafts: Vec<_> = drafts
        .iter()
        .map(|one| (text(&one["title"]), text(&one["changes"])))
        .collect();
    drafts.sort_unstable();
    let bot = ("Finish with the bot", "This stands there: /finish");
    assert_eq!(
        drafts,
        [
            bot,
            (
                "Write a comment",
                "This stands there: From Orchard\n\nThanks"
            )
        ]
    );
    desk.host.stop();
}

#[test]
fn what_an_update_takes_away_rests_alone_and_a_rule_only_for_what_changed() {
    let desk = Desk::open(Orchard::start);
    desk.write("menu", json!({"ready": true, "agreed": true}));
    let ticket = desk.link("menu");
    for action in ["finish", "move"] {
        let rule = desk.rule(can(&ticket, action).unwrap(), "worker", no_more());
        desk.host.tap(&desk.rules(""), &rule);
    }
    desk.set(&over(by_bot(Value::Null), json!({})));
    desk.allow_comment(&ticket);
    desk.allow(&ticket, "change");
    let rests = || {
        let now = desk.host.get(&at(&ticket, ""));
        let all = now["rules"].as_array().unwrap().iter();
        all.map(|one| (text(&one["action"]).to_owned(), one["rests"].is_string()))
            .collect::<Vec<_>>()
    };
    assert_eq!(rests(), [("finish".into(), true), ("move".into(), false)]);
    // The same yes again counts for the words that are there now.
    let now = desk.host.get(&at(&ticket, ""));
    let mut again = desk.rule(can(&now, "finish").unwrap(), "worker", no_more());
    let there = desk.host.get(&desk.rules(""));
    let mut there = there["rules"].as_array().unwrap().iter();
    again["number"] = there.find(|one| one["action"] == "finish").unwrap()["number"].clone();
    desk.host.tap(&desk.rules(""), &again);
    assert_eq!(rests(), [("finish".into(), false), ("move".into(), false)]);

    // The next version writes no comments any more.
    let file = desk
        .place
        .data()
        .join("artifact-types/ticket/artifact-type.json");
    let mut kind: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    kind["actions"]
        .as_array_mut()
        .unwrap()
        .retain(|one| one["name"] != "comment");
    fs::write(&file, kind.to_string()).unwrap();
    let kind = desk.kind();
    assert_eq!(
        kind["override"]["rests"].as_array().unwrap().len(),
        1,
        "{kind}"
    );
    let only_files = json!({"shown": kind["shown"]});
    assert_eq!(
        desk.host.refused(&format!("{KIND}/agree"), &only_files).0,
        409
    );
    desk.agree();
    let now = desk.look(&ticket);
    let finish = can(&now, "finish").unwrap();
    assert!(
        text(&finish["rests"]).contains("has no action `comment`"),
        "{finish}"
    );
    let (code, why) = desk
        .host
        .refused(&at(&ticket, "/act"), &yes(&now, "finish", json!([])));
    assert!(
        code == 422 && why.contains("cannot be done now"),
        "{code} {why}"
    );
    let to = json!([{"name": "to", "value": "done"}]);
    assert_eq!(desk.act(&ticket, "move", to)["state"], "did");
    assert_eq!(desk.asked("act").len(), 1);
    desk.host.stop();
}

#[test]
fn after_a_crash_orchard_asks_about_what_it_sent_and_not_about_what_counts_now() {
    let desk = Desk::open(|place| Orchard::start_and_die_at(place, Some("a rule began")));
    desk.write("menu", json!({"ready": true, "agreed": true}));
    let ticket = desk.link("menu");
    let mut mine = by_bot(json!({"may": "by_itself"}));
    mine["settings"] = json!({"column_done": "Shipped"});
    // It can be gone before it answers.
    let new = desk.new_text(&over(mine, json!({})));
    desk.host.tap(&format!("{KIND}/override"), &new);
    let shown = desk.host.get(&at(&ticket, ""));
    let link = &shown["links"][0];
    let route = format!("/api/links/{}/access", text(&link["id"]));
    desk.host.try_tap(&route,&json!({"number":link["number"],"shown":link["access"]["shown"],"action":"change","allow":true}));
    let Desk { place, host, .. } = desk;
    host.died();
    let other = over(
        json!({"actions": {"finish": {"title": "Close it"}}}),
        json!({}),
    );
    place.sql(&format!("UPDATE kind_overrides SET text='{other}'"));
    let host = Orchard::start(&place);
    let asked = until("asked whether it happened", || {
        let all = fs::read_to_string(place.path("asked.jsonl")).unwrap();
        let mut all = all
            .lines()
            .map(|line| serde_json::from_str::<Value>(line).unwrap());
        all.find(|one| one["question"] == "did_it")
    });
    assert_eq!(asked["action"], "comment", "{asked}");
    assert_eq!(asked["input"], json!({"text": "/finish"}));
    assert_eq!(asked["settings"]["column_done"], "Shipped");
    host.stop();
}

#[test]
fn each_look_gets_the_values_of_its_place() {
    let desk = Desk::open(Orchard::start);
    let defaults = json!({"settings": {"column_in_review": "Code Review"}});
    let shop = json!({"settings": {"column_in_review": "QA"}});
    desk.set(&over(defaults, json!({"acme/shop": shop})));
    desk.write("shop", json!({"column": "QA"}));
    desk.write(
        "other",
        json!({"board": "acme/other", "column": "Code Review"}),
    );
    // If the link does not say where it is, that comes only with the first look, so there is a second
    // one before anything is kept.
    let new = desk.to_link("shop", false);
    let shop = desk.host.tap("/api/artifacts", &new);
    assert_eq!(
        (&shop["fields"][0]["value"], &shop["reading"]),
        (&json!("in_review"), &json!(1))
    );
    let sent = |all: &[Value]| -> Vec<String> {
        let of = all
            .iter()
            .map(|one| &one["artifacts"][0]["settings"]["column_in_review"]);
        of.map(|one| text(one).to_owned()).collect()
    };
    assert_eq!(sent(&desk.asked("look")), ["Code Review", "QA"]);
    let other = desk.link("other");
    assert_eq!(other["fields"][0]["value"], "in_review");
    desk.look(&shop);
    assert_eq!(sent(&desk.asked("look"))[2..], ["Code Review", "QA"]);
    let to = json!([{"name": "to", "value": "in_review"}]);
    desk.act(&shop, "move", to);
    assert_eq!(desk.says("shop")["column"], "QA");
    desk.write("said", json!({"column": "QA"}));
    let before = desk.asked("look").len();
    assert_eq!(desk.link("said")["fields"][0]["value"], "in_review");
    assert_eq!(sent(&desk.asked("look"))[before..], ["QA"]);
    desk.host.stop();
}

/// Each look costs a part of somebody's limit. The one that comes by itself stands in line behind the
/// owner's, and then nothing is due any more.
#[test]
fn a_look_that_came_too_late_does_not_look_again() {
    let (desk, hold) = Desk::and_hold_at("looks are due");
    desk.write("shop", json!({}));
    let shop = desk.link("shop");
    hold.on();
    desk.place.sql("UPDATE artifacts SET asked_at=0");
    hold.until_there();
    desk.look(&shop);
    hold.go_on();
    desk.nobody_looks_after(2);
}

/// The same the other way round: it looks at a new one before whoever linked it does.
#[test]
fn whoever_links_something_does_not_look_again_after_another_look() {
    let (desk, hold) = Desk::and_hold_at("linked|kind asked");
    desk.write("shop", json!({}));
    // The page asks the artifact type what this is before it links, and that is not held.
    let new = desk.to_link("shop", true);
    hold.on();
    std::thread::scope(|scope| {
        let linked = scope.spawn(|| desk.host.tap("/api/artifacts", &new));
        hold.until_there();
        // Both wait at the same file then.
        hold.on();
        until("a look by itself", || (!hold.is_wanted()).then_some(()));
        hold.go_on();
        assert_eq!(linked.join().unwrap()["state"], "known");
    });
    desk.nobody_looks_after(1);
}

/// What the owner links after a change is read with that change already.
#[test]
fn a_change_of_the_kind_looks_only_at_what_was_there() {
    let (desk, hold) = Desk::and_hold_at("looks for rules");
    desk.write("before", json!({}));
    desk.write("after", json!({}));
    desk.link("before");
    hold.on();
    let review = json!({"settings": {"column_in_review": "QA"}});
    desk.set(&over(review, json!({})));
    hold.until_there();
    desk.link("after");
    hold.go_on();
    until("the first one again", || (desk.looks() > 2).then_some(()));
    desk.nobody_looks_after(3);
}

/// However new the rule is, because the owner could not see which action it will be.
#[test]
fn where_nobody_knows_the_place_no_rule_does_what_is_different_somewhere() {
    let desk = Desk::open(Orchard::start);
    desk.set(&over(
        json!({}),
        json!({"acme/shop": {"actions": {"finish": {"hide": true}}}}),
    ));
    let ready = json!({"board": null, "ready": true, "agreed": true});
    desk.write("nowhere", ready);
    let ticket = desk.link("nowhere");
    let finish = can(&ticket, "finish").unwrap();
    let unsure = text(&finish["unsure"]);
    assert!(
        unsure.starts_with("Nobody knows for sure where this is"),
        "{unsure}"
    );
    assert_eq!(can(&ticket, "move").unwrap().get("unsure"), None);
    let lets = |action: &Value, who: &str, number: u32| {
        let more = json!({"artifactId": ticket["id"], "number": number,
            "conditions": [{"field": "ready", "is": true}]});
        desk.host
            .tap(&desk.rules(""), &desk.rule(action, who, more))
    };
    lets(finish, "by_itself", 0);
    let shown = desk.waits(&ticket);
    let why = &shown["rules"][0]["rests"];
    assert!(text(why).contains("only you can do it"), "{shown}");
    assert_eq!(desk.says("nowhere")["column"], "Open");

    // For an agent it is the same.
    lets(finish, "worker", 1);
    let run = desk.host.start_phase(&desk.task, "Implement");
    let run = phase(&run, "Implement");
    let wants = json!({"artifact": ticket["id"], "action": "finish", "reading": shown["reading"],
        "input": [], "why": "It is ready."});
    let draft = call(&desk.place, run, "propose_action", &wants).unwrap();
    assert_eq!(draft["state"], "asks", "{draft}");
    assert_eq!(desk.says("nowhere")["column"], "Open");

    // Known to be elsewhere, it is the action of the artifact type, and a rule for that one counts.
    desk.change("nowhere", json!({"board": "acme/kitchen"}));
    desk.look(&ticket);
    let known = desk.host.get(&at(&ticket, ""));
    let finish = can(&known, "finish").unwrap();
    assert_eq!(finish.get("unsure"), None, "{known}");
    desk.allow(&ticket, "change");
    lets(finish, "by_itself", 2);
    until("finished", || {
        (desk.says("nowhere")["column"] == "Done").then_some(())
    });
    desk.host.stop();
}

#[test]
fn the_owner_can_do_it_where_nobody_knows_the_place() {
    let desk = Desk::open(Orchard::start);
    desk.set(&over(
        json!({}),
        json!({"acme/shop": {"actions": {"finish": {"hide": true}}}}),
    ));
    desk.write("nowhere", json!({"board": null}));
    let ticket = desk.link("nowhere");
    let done = desk.act(&ticket, "finish", json!([]));
    assert_eq!(desk.says("nowhere")["column"], "Done", "{done:?}");
    desk.host.stop();
}

#[test]
fn a_yes_is_also_for_the_values_that_its_program_gets() {
    let desk = Desk::open(Orchard::start);
    let shipped = |name: &str| json!({"settings": {"column_done": name}});
    desk.set(&over(shipped("Done"), json!({})));
    desk.write("menu", json!({"ready": true, "agreed": false}));
    desk.write("nowhere", json!({"board": null}));
    let (menu, nowhere) = (desk.link("menu"), desk.link("nowhere"));
    let finish = |ticket: &Value| {
        let now = desk.host.get(&at(ticket, ""));
        can(&now, "finish").unwrap()["shown"].clone()
    };
    let (before, unknown) = (finish(&menu), finish(&nowhere));
    assert_eq!(
        before,
        desk.kind()["shown"],
        "it is the one of the artifact type"
    );
    let action = can(&menu, "finish").unwrap();
    let rule = desk.rule(action, "by_itself", no_more());
    desk.host.tap(&desk.rules(""), &rule);

    desk.set(&over(shipped("Shipped"), json!({})));
    let old = json!({"action": "finish", "input": [], "version": menu["version"],
        "reading": menu["reading"], "shown": before});
    assert_eq!(desk.host.refused(&at(&menu, "/act"), &old).0, 409);
    desk.change("menu", json!({"agreed": true}));
    let now = desk.waits(&menu);
    assert!(now["rules"][0]["rests"].is_string(), "{now}");
    assert_eq!(desk.says("menu")["column"], "Open");
    let shipped_now = finish(&menu);
    desk.set(&over(shipped("Sent"), json!({})));
    assert_ne!(finish(&menu), shipped_now);

    // Nobody knows where the other one is, and one place has another value.
    desk.set(&over(json!({}), json!({"acme/shop": shipped("Shipped")})));
    assert_ne!(finish(&nowhere), unknown);
    assert_ne!(finish(&menu), before);
    desk.host.stop();
}

#[test]
fn an_action_that_only_one_place_has_says_there_who_may_trigger_it() {
    let desk = Desk::open(Orchard::start);
    let hidden = json!({"actions": {"finish": {"hide": true, "who": {"may": "worker"}}}});
    let mine = over(
        hidden,
        json!({"acme/shop": {"actions": {"finish": {"hide": false}}}}),
    );
    let look = desk.looks_at(&mine);
    let says = [
        "Nobody can see or trigger “Finish”, not even you.",
        "For acme/shop: “Finish” is there.",
        "The worker of a linked task may do “Finish” for acme/shop without asking you, if “Ready” is \
         “yes” and “All agreed” is “yes”. Otherwise it is a draft for you.",
    ];
    assert_eq!(look["changes"], json!(says));
    desk.set(&mine);
    let everywhere = desk.host.get(&desk.rules(""))["everywhere"].clone();
    assert_eq!(
        (&everywhere[0]["place"], &everywhere[0]["who"]),
        (&json!("acme/shop"), &json!("worker")),
        "{everywhere}"
    );
    desk.host.stop();
}

#[test]
fn taking_all_of_it_away_says_first_what_happens_at_once() {
    let desk = Desk::open(Orchard::start);
    desk.write("menu", json!({"ready": true, "agreed": false}));
    let ticket = desk.link("menu");
    let rule = desk.rule(can(&ticket, "finish").unwrap(), "by_itself", no_more());
    desk.host.tap(&desk.rules(""), &rule);
    let title = json!({"actions": {"finish": {"title": "Close it"}}});
    let kind = desk.set(&over(title, json!({})));
    desk.change("menu", json!({"agreed": true}));
    desk.waits(&ticket);
    assert_eq!(desk.says("menu")["column"], "Open");

    let look = desk.host.tap(&format!("{KIND}/override/look"), &json!({}));
    assert_eq!(
        (&look["changes"], &look["atOnce"][0]["title"]),
        (&json!([]), &json!("New menu")),
        "{look}"
    );
    let yes = json!({"after": kind["override"]["number"], "files": kind["shown"]});
    desk.host.tap(&format!("{KIND}/override/remove"), &yes);
    desk.allow(&ticket, "change");
    until("finished", || {
        (desk.says("menu")["column"] == "Done").then_some(())
    });
    desk.host.stop();
}

#[test]
fn what_is_known_not_to_work_is_refused_for_everybody() {
    let desk = Desk::open(Orchard::start);
    let ready = json!({"ready": true, "agreed": true, "column": "Done"});
    desk.write("menu", ready.clone());
    desk.write("plain", ready);
    desk.change("plain", json!({"board": "acme/plain"}));
    let (menu, plain) = (desk.link("menu"), desk.link("plain"));
    let mine = over(
        by_bot(json!({"may": "by_itself"})),
        json!({"acme/plain": {"actions": {"finish": {"does": "finish", "who": {"may": "by_itself"}}}}}),
    );
    assert_eq!(desk.looks_at(&mine)["atOnce"], json!([]));
    desk.set(&mine);
    desk.allow(&menu, "change");
    desk.allow(&plain, "change");
    for ticket in [&menu, &plain] {
        let now = desk.waits(ticket);
        let sent = yes(&now, "finish", json!([]));
        let (code, why) = desk.host.refused(&at(ticket, "/act"), &sent);
        assert!(
            code == 422 && why.contains("only if “State” is “open”"),
            "{code} {why}"
        );
    }
    assert_eq!(desk.asked("act").len(), 0);

    desk.change("menu", json!({"column": "Open", "version": 2}));
    desk.look(&menu);
    until("asked the bot", || {
        (desk.comments("menu") == ["/finish"]).then_some(())
    });
    desk.host.stop();
}

#[test]
fn a_lost_answer_comes_again_although_the_action_is_hidden_now() {
    let desk = Desk::open(Orchard::start);
    desk.write("menu", no_more());
    let ticket = desk.link("menu");
    let words = json!([{"name": "text", "value": "Hello"}]);
    let mut sent = yes(&ticket, "comment", words);
    sent["requestId"] = new_id().into();
    let first = desk.host.tap(&at(&ticket, "/act"), &sent);
    let hide = json!({"actions": {"comment": {"hide": true}}});
    desk.set(&over(hide, json!({})));
    let again = desk.host.tap(&at(&ticket, "/act"), &sent);
    assert_eq!(
        (&again["id"], &again["state"]),
        (&first["id"], &json!("did"))
    );
    assert_eq!(desk.comments("menu"), ["Hello"]);
    sent["input"][0]["value"] = "Something else".into();
    assert_eq!(desk.host.refused(&at(&ticket, "/act"), &sent).0, 400);
    desk.host.stop();
}

#[test]
fn a_condition_that_an_update_takes_away_lets_one_action_rest() {
    let desk = Desk::open(Orchard::start);
    desk.write("menu", json!({"ready": true}));
    let ticket = desk.link("menu");
    let mut mine = by_bot(Value::Null);
    mine["actions"]["move"] = json!({"who": {"may": "worker",
        "conditions": [{"field": "agreed", "is": true}]}});
    desk.set(&over(mine, json!({})));
    let file = desk
        .place
        .data()
        .join("artifact-types/ticket/artifact-type.json");
    let mut kind: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    let gone = |one: &Value| one["field"] != "agreed" && one["name"] != "agreed";
    kind["fields"].as_array_mut().unwrap().retain(gone);
    let always = &mut kind["actions"][0]["always"];
    always.as_array_mut().unwrap().retain(gone);
    fs::write(&file, kind.to_string()).unwrap();
    let main = desk.place.data().join("artifact-types/ticket/main.mjs");
    let program = fs::read_to_string(&main).unwrap();
    fs::write(&main, program.replace("ready, agreed }", "ready }")).unwrap();

    let kind = desk.kind();
    let rests = kind["override"]["rests"].as_array().unwrap();
    assert_eq!(rests.len(), 1, "{kind}");
    assert!(text(&rests[0]["at"]).ends_with("actions, move"), "{kind}");
    desk.agree();
    let now = desk.look(&ticket);
    let rest = |name: &str| can(&now, name).unwrap()["rests"].is_string();
    assert_eq!(
        (rest("move"), rest("finish"), rest("comment")),
        (true, false, false),
        "{now}"
    );
    assert_eq!(desk.act(&ticket, "finish", json!([]))["state"], "did");
    desk.host.stop();
}

/// Place-only and everywhere override rules for agents are named by `would` (also when the place is
/// not yet known) and refused on link if omitted.
#[test]
fn a_link_names_a_place_rule_for_an_agent_and_refuses_without_it() {
    let desk = Desk::open(Orchard::start);
    let defaults = json!({"actions": {"comment": {"who": {"may": "lead"}}}});
    let shop = json!({"actions": {"tell": {"title": "Tell the shop", "says": "Writes it there.",
        "does": "comment", "with": {"text": "/shop"}, "who": {"may": "worker"}}}});
    desk.set(&over(defaults, json!({"acme/shop": shop})));
    desk.agree();
    desk.write("shop", json!({"board": "acme/shop", "agreed": true}));
    desk.write("garden", json!({"board": "acme/garden", "agreed": true}));

    fn names<'a>(new: &'a Value, key: &str) -> Vec<&'a str> {
        new[key]
            .as_array()
            .unwrap()
            .iter()
            .map(|one| text(&one["action"]))
            .collect()
    }
    let at_shop = desk.to_link("shop", true);
    let at_garden = desk.to_link("garden", true);
    let unplaced = desk.to_link("garden", false);

    assert_eq!(
        (names(&at_shop, "lead"), names(&at_shop, "worker")),
        (vec!["comment"], vec!["tell"])
    );
    assert_eq!(
        (names(&at_garden, "lead"), names(&at_garden, "worker")),
        (vec!["comment"], vec![])
    );
    assert_eq!(
        (names(&unplaced, "lead"), names(&unplaced, "worker")),
        (vec!["comment"], vec!["tell"])
    );

    // An "Only me" exception at the task hides the everywhere Lead rule for that task alone.
    let other_task = desk.host.add_task(&desk.project, "Quiet task");
    let comment = desk.kind()["actions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|one| one["name"] == "comment")
        .unwrap()
        .clone();
    desk.host.tap(
        &desk.rules(""),
        &desk.rule(&comment, "owner", json!({"taskId": other_task})),
    );
    let quiet = desk.to_link_to(&other_task, "garden", true);
    assert_eq!(
        (names(&quiet, "lead"), names(&quiet, "worker")),
        (vec![], vec![])
    );

    let mut less = at_shop.clone();
    less["worker"] = json!([]);
    assert_eq!(desk.host.refused("/api/artifacts", &less).0, 409);
    let mut less_lead = at_shop.clone();
    less_lead["lead"] = json!([]);
    assert_eq!(desk.host.refused("/api/artifacts", &less_lead).0, 409);
    let linked = desk.host.tap("/api/artifacts", &at_shop);
    assert!(linked["id"].is_string(), "{linked}");
    desk.host.stop();
}

/// "Finish" writes these words, and a bot reads them.
fn finish_says(text: &str) -> String {
    let finish = json!({"title": "Finish with the bot", "does": "comment", "with": {"text": text}});
    over(json!({"actions": {"finish": finish}}), json!({}))
}

/// The owner's words name the version, so only what is sent tells what they do.
#[test]
fn words_that_order_a_merge_only_with_the_version_are_held_too() {
    let desk = Desk::open(Orchard::start);
    desk.set(&finish_says("/{version}"));
    desk.agree();
    desk.write("menu", json!({"version": "merge"}));
    let ticket = desk.link("menu");
    let now = desk.host.tap(&at(&ticket, "/hold"), &no_more());
    let rests = |now: &Value| can(now, "finish").unwrap()["rests"].clone();
    assert!(text(&rests(&now)).contains("on hold in Orchard"), "{now}");
    desk.change("menu", json!({"version": "later"}));
    assert_eq!(rests(&desk.look(&ticket)), Value::Null);
    desk.host.stop();
}

/// Its program asks nothing before it writes. So Orchard asks as the last thing before it starts it, and by
/// then the tap is written down already.
#[test]
fn a_hold_after_the_tap_stops_a_program_that_asks_nothing() {
    let (desk, hold) = Desk::and_hold_at("a merge starts");
    desk.set(&finish_says("/merge"));
    desk.agree();
    desk.write("menu", no_more());
    let ticket = desk.link("menu");
    assert_eq!(ticket["hold"]["underWay"], false, "{ticket}");
    let tap = yes(&ticket, "finish", json!([]));
    hold.on();
    let ended = std::thread::scope(|scope| {
        let ended = scope.spawn(|| desk.host.tap(&at(&ticket, "/act"), &tap));
        hold.until_there();
        desk.host.tap(&at(&ticket, "/hold"), &no_more());
        hold.go_on();
        ended.join().unwrap()
    });
    assert_eq!(ended["state"], "refused", "{ended}");
    assert_eq!(desk.comments("menu"), [""; 0]);

    let now = desk.look(&ticket);
    let own = &now["hold"]["own"]["number"];
    desk.host
        .tap(&at(&ticket, "/hold/end"), &json!({"number": own}));
    let done = desk.act(&ticket, "finish", json!([]));
    assert_eq!(done["state"], "did", "{done}");
    assert_eq!(desk.comments("menu"), ["/merge"]);
    desk.host.stop();
}

/// A comment is there for its bot, whatever Orchard says from there on. The bot takes the version that the
/// words name, or whatever is there once it gets to it.
#[test]
fn a_bot_that_was_asked_can_still_merge_what_is_on_hold() {
    let desk = Desk::open(Orchard::start);
    for (words, later_too) in [("/merge {version}", false), ("/merge", true)] {
        desk.set(&finish_says(words));
        desk.agree();
        let name = format!("menu-{later_too}");
        desk.write(&name, json!({"version": "v1"}));
        let ticket = desk.link(&name);
        assert_eq!(desk.act(&ticket, "finish", json!([]))["state"], "did");
        let now = desk.host.tap(&at(&ticket, "/hold"), &no_more());
        assert_eq!(now["hold"]["underWay"], true, "{words}: {now}");
        desk.change(&name, json!({"version": "v2"}));
        let now = desk.look(&ticket);
        assert_eq!(now["hold"]["underWay"], later_too, "{words}: {now}");
    }
    desk.host.stop();
}

/// Another artifact type knows the same change and sees a label there. The page names whoever set that.
#[test]
fn a_label_that_another_kind_sees_says_who_set_it() {
    const BY: &str = "the label “hold”, set by lee";
    let desk = Desk::open(|place| {
        let folder = |name: &str| place.data().join("artifact-types").join(name);
        let (ticket, board) = (folder("ticket"), folder("board"));
        let put = |file: PathBuf, text: &str, change: (&str, &str)| {
            let new = text.replace(change.0, change.1);
            assert_ne!(new, text);
            fs::write(file, &new).unwrap();
            new
        };
        fs::create_dir(&board).unwrap();
        let link = (
            "data: {},",
            "data: {}, link: \"https://acme.example/menu\",",
        );
        let program = fs::read_to_string(ticket.join("main.mjs")).unwrap();
        let program = put(ticket.join("main.mjs"), &program, link);
        let held = format!("fields: {{ held: true, held_by: \"{BY}\" }}");
        let says = ("fields: { state, ready, agreed }", &*held);
        put(board.join("main.mjs"), &program, says);
        let kind = fs::read(ticket.join("artifact-type.json")).unwrap();
        let mut kind: Value = serde_json::from_slice(&kind).unwrap();
        for none in ["actions", "events", "moments"] {
            kind[none] = json!([]);
        }
        kind["name"] = "acme/board".into();
        kind["fields"] = json!([
            {"name": "held", "title": "Held", "type": "yes_no"},
            {"name": "held_by", "title": "Who holds it", "type": "text"},
            {"name": "fine", "title": "Fine", "type": "yes_no", "perVersion": true}]);
        let fine = json!([{"field": "fine", "is": true}]);
        kind["merge"] = json!({"hold": "held", "heldBy": "held_by", "unopposed": fine,
            "checked": fine, "reviewed": fine});
        fs::write(board.join("artifact-type.json"), kind.to_string()).unwrap();
        Orchard::start(place)
    });
    desk.set(&finish_says("/merge"));
    desk.agree();
    desk.write("menu", no_more());
    let ticket = desk.link("menu");
    let all = desk.host.get("/api/kinds");
    let mut all = all["attached"].as_array().unwrap().iter();
    let board = all.find(|one| one["id"] == "acme/board").unwrap();
    let agree = json!({"shown": board["shown"]});
    desk.host.tap("/api/kinds/acme%2Fboard/agree", &agree);
    desk.place.git(&["branch", "next"]);
    let repo = desk.place.repo();
    let boards = json!({"name": "Boards", "repo": repo, "git": repo.join(".git"), "base": "next",
        "checks": []});
    let boards = desk.host.tap("/api/projects", &boards);
    let boards = boards["id"].as_str().unwrap();
    let task = desk.host.add_task(boards, "A board");
    let board = json!({"kindId": "acme/board", "theirs": desk.file("menu"), "taskId": task,
        "role": "Its board", "wants": [], "place": "acme/shop", "byItself": []});
    let board = desk.host.tap("/api/artifacts", &board);
    // Nothing of Orchard merges it here, and still the owner can hold it.
    assert_eq!(board["hold"]["there"], BY, "{board}");
    let now = desk.host.get(&at(&ticket, ""));
    let there = format!("{BY}, as “menu” says, which is the same change in Orchard");
    assert_eq!(now["hold"]["there"], there, "{now}");
    let tap = yes(&now, "finish", json!([]));
    let (code, why) = desk.host.refused(&at(&ticket, "/act"), &tap);
    assert!(code == 422 && why.contains(BY), "{code} {why}");
    // The owner holds that one too, and the page here says on which one that is.
    let hold = desk.host.tap(&at(&board, "/hold"), &json!({}));
    let own = &hold["hold"]["own"];
    assert!(own.get("on").is_none(), "{hold}");
    let now = desk.host.get(&at(&ticket, ""));
    assert_eq!(now["hold"]["own"]["on"], "menu", "{now}");
    let (code, why) = desk.host.refused(&at(&ticket, "/act"), &tap);
    let by = own["by"].as_str().unwrap();
    let words = format!("{by} put “menu” on hold");
    assert!(code == 422 && why.contains(&words), "{code} {why}");

    // The project of that one is deleted. The hold is still there, and nobody can say on what it was.
    let path = format!("/api/projects/{boards}/archive");
    let card = desk.host.get(&path);
    let seen = json!({"newest": card["newest"], "openTasks": card["openTasks"], "stops": [],
        "pullRequests": [], "waitedForBy": []});
    let archived = desk.host.tap(&path, &seen);
    let mut archived = archived.as_array().unwrap().iter();
    let archived = archived.find(|one| one["id"] == boards).unwrap();
    let delete = json!({"pause": archived["pause"], "name": archived["name"],
        "onlyHere": archived["onlyHere"]});
    let path = format!("/api/projects/{boards}/delete");
    desk.host.tap(&path, &delete);
    let now = desk.host.get(&at(&ticket, ""));
    let own = &now["hold"]["own"];
    assert_eq!(own["on"], "", "{now}");
    let (code, why) = desk.host.refused(&at(&ticket, "/act"), &tap);
    let words = format!("{by} put this change on hold in Orchard, at ");
    assert!(
        code == 422 && why.contains(&words) && why.contains("in a project that is deleted now"),
        "{code} {why}"
    );
    let end = json!({"number": own["number"]});
    let free = desk.host.tap(&at(&ticket, "/hold/end"), &end);
    assert!(free["hold"].get("own").is_none(), "{free}");
    desk.host.stop();
}

fn merge_ticket(place: &Place, same_change: bool) {
    let ticket = place.data().join("artifact-types/ticket");
    let main = ticket.join("main.mjs");
    let program = fs::read_to_string(&main).unwrap();
    let program = if same_change {
        program.replace(
            "data: {},",
            r#"data: {}, link: "https://acme.example/menu","#,
        )
    } else {
        program
    };
    let program = program.replace(
        "fields: { state, ready, agreed }",
        "fields: { state, ready, agreed, held: false }",
    );
    let program = program.replace(
        r#"const asked = JSON.parse(readFileSync(0, "utf8"));"#,
        r#"import { createInterface } from "node:readline";
const input = createInterface({ input: process.stdin });
const lines = input[Symbol.asyncIterator]();
const asked = JSON.parse((await lines.next()).value);
if (asked.question === "act") {
  say({ mayI: true });
  if (!JSON.parse((await lines.next()).value).yes) throw Error("No permission");
}
input.close();"#,
    );
    fs::write(main, program).unwrap();
    let path = ticket.join("artifact-type.json");
    let mut kind: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    for action in kind["actions"].as_array_mut().unwrap() {
        action["asksBefore"] = true.into();
    }
    kind["actions"][0]["effect"] = "merge".into();
    kind["fields"][1]["perVersion"] = true.into();
    let ready = json!([{"field":"ready","is":true}]);
    kind["fields"].as_array_mut().unwrap().extend([
        json!({"name":"held","title":"Held","type":"yes_no"}),
        json!({"name":"held_by","title":"Held by","type":"text"}),
    ]);
    kind["merge"] = json!({"hold":"held","heldBy":"held_by","unopposed":ready,"checked":ready,"reviewed":ready});
    fs::write(path, kind.to_string()).unwrap();
}

/// Two tasks have different tickets for the same change. Only the first can ask its bot.
#[test]
fn releasing_from_the_other_task_says_when_the_bot_will_merge() {
    for (name, agreed, moved) in [
        ("waiting", false, false),
        ("now", true, false),
        ("returned", true, true),
    ] {
        let desk = Desk::open(|place| {
            merge_ticket(place, true);
            Orchard::start(place)
        });
        desk.set(&finish_says("/merge"));
        desk.agree();
        let other = desk.host.add_task(&desk.project, "Another menu");
        desk.write(name, json!({"ready":true,"agreed":agreed}));
        desk.write("copy", json!({"ready":true,"agreed":true}));
        let ticket = desk.link(name);
        let held = desk.host.tap(&at(&ticket, "/hold"), &no_more());
        let copy = desk
            .host
            .tap("/api/artifacts", &desk.to_link_to(&other, "copy", true));
        let number = &held["hold"]["own"]["number"];
        assert_eq!(copy["hold"]["own"]["number"], *number);
        assert!(copy["hold"]["afterHold"].is_null(), "{copy}");
        let action = can(&ticket, "finish").unwrap();
        let rule = desk.rule(action, "by_itself", json!({"artifactId":ticket["id"]}));
        desk.host.tap(&desk.rules(""), &rule);
        if moved {
            desk.change(name, json!({"board":"acme/kitchen"}));
            assert_eq!(desk.look(&ticket)["placeBefore"], "acme/shop");
        }
        let end = at(&copy, "/hold/end");
        assert_eq!(desk.host.refused(&end, &json!({"number":number})).0, 409);
        let page = desk.host.get(&at(&copy, ""));
        let words = &page["hold"]["afterHold"];
        let expected = if agreed {
            "Without the hold it merges by itself once checks and reviews are good."
        } else {
            "Without the hold it merges by itself once checks and reviews are good and “All agreed” is “yes”."
        };
        if moved {
            let warning = text(words);
            assert!(
                warning.contains("acme/shop") && warning.contains("merges by itself"),
                "{page}"
            );
        } else {
            assert_eq!(words, expected, "{page}");
        }
        desk.host
            .tap(&end, &json!({"number":number,"afterHold":words}));
        desk.look(&ticket);
        if moved {
            desk.waits(&ticket);
            assert!(desk.comments(name).is_empty());
            desk.change(name, json!({"board":"acme/shop"}));
            desk.look(&ticket);
        }
        if !agreed {
            desk.waits(&ticket);
            assert!(desk.comments(name).is_empty());
            desk.change(name, json!({"agreed":true}));
            desk.look(&ticket);
        }
        until("one merge on the first ticket", || {
            (desk.comments(name) == ["/merge"]).then_some(())
        });
        assert!(desk.comments("copy").is_empty());
        desk.host.stop();
    }
}

#[test]
fn linking_a_ticket_gives_neither_task_the_right_to_comment() {
    for chosen in [0usize, 1] {
        let desk = Desk::open(Orchard::start);
        desk.set(&tells("Tell the shop"));
        desk.agree();
        desk.write("shared", json!({"agreed": true}));
        let first = desk.link("shared");
        let other = desk.host.add_task(&desk.project, "Other menu");
        desk.host
            .tap("/api/artifacts", &desk.to_link_to(&other, "shared", true));
        let shown = desk.waits(&first);
        let waiting = || {
            let inbox = desk.host.get("/api/inbox");
            let mut tasks: Vec<_> = inbox["items"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|one| {
                    one["kind"] == "action"
                        && one["artifactId"] == first["id"]
                        && one.get("actionId").is_none()
                })
                .map(|one| text(&one["taskId"]).to_owned())
                .collect();
            tasks.sort();
            tasks
        };
        let mut both = [desk.task.clone(), other.clone()];
        both.sort();
        assert_eq!(waiting(), both);
        assert_eq!(desk.comments("shared"), [""; 0]);
        let link = &shown["links"][chosen];
        let tasks = [&desk.task, &other];
        assert_eq!(link["taskId"], *tasks[chosen]);
        assert_eq!(link["access"]["comment"], false);
        assert_eq!(link["access"]["change"], false);
        assert_eq!(shown["links"][1 - chosen]["access"]["comment"], false);
        let route = format!("/api/links/{}/access", text(&link["id"]));
        let grant = json!({"number":link["number"],"shown":link["access"]["shown"],"action":"comment","allow":true});
        desk.host.tap(&route, &grant);
        until("only the chosen task wrote", || {
            (desk.comments("shared") == ["Tell the shop"]).then_some(())
        });
        let now = desk.host.get(&at(&first, ""));
        assert_eq!(now["links"][chosen]["access"]["comment"], true);
        assert_eq!(now["links"][chosen]["access"]["change"], false);
        assert_eq!(now["links"][1 - chosen]["access"]["comment"], false);
        assert_eq!(waiting(), [tasks[1 - chosen].clone()]);
        for (index, task) in tasks.iter().enumerate() {
            let rule = now["rules"]
                .as_array()
                .unwrap()
                .iter()
                .find(|rule| rule["taskId"] == task.as_str() && rule["who"] == "by_itself")
                .unwrap();
            assert_eq!(
                rule.get("missing").and_then(Value::as_str),
                (index != chosen).then_some("comment"),
                "{rule}"
            );
        }
        assert_eq!(desk.host.refused(&route, &grant).0, 409);
        assert_eq!(desk.comments("shared"), ["Tell the shop"]);
    }
}

#[test]
fn both_projects_show_the_inherited_rule_that_can_act_on_the_same_ticket() {
    for reverse in [false, true] {
        let desk = Desk::open(Orchard::start);
        let other = Place::new();
        let project = desk.host.add_project(&other);
        let task = desk.host.add_task(&project, "Another menu");
        desk.set(&over(by_bot(json!({"may": "by_itself"})), json!({})));
        desk.write("menu", json!({"ready": true, "agreed": false}));
        let (a, b) = if reverse {
            (&task, &desk.task)
        } else {
            (&desk.task, &task)
        };
        let ticket = desk
            .host
            .tap("/api/artifacts", &desk.to_link_to(a, "menu", true));
        let second = desk.to_link_to(b, "menu", true);
        assert_eq!(titles(&second), ["Finish with the bot"]);
        assert_eq!(desk.host.tap("/api/artifacts", &second)["id"], ticket["id"]);
        let pending = desk.look(&ticket);
        assert!(desk.comments("menu").is_empty());
        let shown = |artifact: &Value, project: &str, task: &str| {
            let rules = artifact["rules"].as_array().unwrap();
            let mut here = rules.iter().filter(|one| {
                one["action"] == "finish" && one["projectId"] == project && one["taskId"] == task
            });
            let found = here.next().cloned();
            assert!(here.next().is_none());
            found
        };
        for (project, task) in [(&desk.project, &desk.task), (&project, &task)] {
            let rule = shown(&pending, project, task)
                .unwrap_or_else(|| panic!("{project} {task}: {}", pending["rules"]));
            assert_eq!(rule["who"], "by_itself");
            assert_eq!(rule["number"], 0);
            assert!(!rule["waitsFor"].as_array().unwrap().is_empty());
        }

        let right = pending["links"]
            .as_array()
            .unwrap()
            .iter()
            .find(|one| one["taskId"] == task)
            .unwrap();
        let route = format!("/api/links/{}/access", text(&right["id"]));
        desk.host.tap(&route, &json!({"number":right["number"], "shown":right["access"]["shown"], "action":"change","allow":true}));
        let shown_now = desk.look(&ticket);
        assert_eq!(
            shown(&shown_now, &desk.project, &desk.task).unwrap()["missing"],
            "change"
        );
        assert!(
            shown(&shown_now, &project, &task)
                .unwrap()
                .get("missing")
                .is_none()
        );
        let finish = can(&pending, "finish").unwrap();
        let stop = desk.rule(finish, "owner", json!({"artifactId": ticket["id"]}));
        desk.host.tap(&desk.rules(""), &stop);
        let after = desk.look(&ticket);
        assert!(shown(&after, &desk.project, &desk.task).is_none());
        assert_eq!(shown(&after, &project, &task).unwrap()["who"], "by_itself");
        desk.change("menu", json!({"agreed": true}));
        desk.look(&ticket);
        until("the other project still acts", || {
            (desk.comments("menu") == ["/finish"]).then_some(())
        });
        desk.host.stop();
    }
}

#[test]
fn two_tasks_in_one_project_show_their_own_choices_until_the_ticket_is_stopped() {
    let desk = Desk::open(Orchard::start);
    let task = desk.host.add_task(&desk.project, "Another menu");
    desk.write("menu", json!({"ready": true, "agreed": false}));
    let ticket = desk.link("menu");
    desk.host
        .tap("/api/artifacts", &desk.to_link_to(&task, "menu", true));
    let finish = can(&ticket, "finish").unwrap();
    for (id, who) in [(&desk.task, "worker"), (&task, "by_itself")] {
        desk.host.tap(
            &desk.rules(""),
            &desk.rule(finish, who, json!({"taskId": id})),
        );
    }
    let pending = desk.look(&ticket);
    let rules = pending["rules"].as_array().unwrap();
    for (id, who) in [(&desk.task, "worker"), (&task, "by_itself")] {
        assert!(
            rules
                .iter()
                .any(|one| one["taskId"] == *id && one["action"] == "finish" && one["who"] == who),
            "{rules:?}"
        );
    }
    let stop = desk.rule(finish, "owner", json!({"artifactId": ticket["id"]}));
    desk.host.tap(&desk.rules(""), &stop);
    assert!(desk.look(&ticket)["rules"].as_array().unwrap().is_empty());
    desk.host.stop();
}

#[test]
fn changed_terms_hold_an_inherited_grant_until_another_save() {
    let desk = Desk::open(Orchard::start);
    desk.write(
        "menu",
        json!({"ready": true, "agreed": true, "column": "Done"}),
    );
    let menu = desk.link("menu");
    let mine = over(by_bot(json!({"may": "by_itself"})), json!({}));
    desk.set(&mine);
    desk.allow(&menu, "change");
    let file = desk
        .place
        .data()
        .join("artifact-types/ticket/artifact-type.json");
    let before = fs::read_to_string(&file).unwrap();
    fs::write(
        &file,
        before.replace("made-up company", "different company"),
    )
    .unwrap();
    let uses = desk.kind()["uses"].clone();
    desk.agree();
    desk.allow(&menu, "change");
    desk.change("menu", json!({"column": "Open", "version": 2}));
    desk.waits(&menu);
    assert!(desk.comments("menu").is_empty());
    assert!(
        uses.as_array()
            .unwrap()
            .iter()
            .any(|u| u["id"].as_str().unwrap().starts_with("rule ")),
        "{uses}"
    );
    fs::write(&file, before).unwrap();
    desk.agree();
    desk.allow(&menu, "change");
    desk.waits(&menu);
    assert!(desk.comments("menu").is_empty());
    desk.set(&mine);
    desk.allow(&menu, "change");
    desk.look(&menu);
    until("asked the bot", || {
        (desk.comments("menu") == ["/finish"]).then_some(())
    });
    desk.host.stop();
}

#[test]
fn the_words_for_each_task_match_what_reaches_the_ticket() {
    // The same project can have two tasks with the same title. Either can be linked first.
    for (action, words, tick, count, projects, chosen, expected) in [
        ("comment", "Thanks", "comment", 1, 1, 0, "sent"),
        ("comment", "Thanks @Kim", "comment", 2, 1, 1, "Change"),
        ("comment", "Thanks @Kim", "change", 2, 2, 1, "sent"),
        ("comment", "Thanks", "change", 2, 2, 0, "Comment"),
        ("comment", "/merge", "change", 1, 1, 0, "ask"),
        ("finish", "", "change", 2, 1, 0, "sent"),
    ] {
        let desk = Desk::open(|place| {
            if action == "comment" {
                let path = place
                    .data()
                    .join("artifact-types/ticket/artifact-type.json");
                let mut kind: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
                kind["actions"]
                    .as_array_mut()
                    .unwrap()
                    .retain(|a| a["name"] == "comment");
                fs::write(path, kind.to_string()).unwrap();
            }
            Orchard::start(place)
        });
        let other = Place::new();
        let host = &desk.host;
        let mut tasks = vec![(desk.project.clone(), desk.task.clone())];
        if count == 2 {
            let project = if projects == 2 {
                host.add_project(&other)
            } else {
                desk.project.clone()
            };
            tasks.push((project.clone(), host.add_task(&project, "New menu")));
        }
        desk.write("shared", json!({"agreed":false,"ready":true}));
        let ticket = desk.link("shared");
        if count == 2 {
            host.tap(
                "/api/artifacts",
                &desk.to_link_to(&tasks[1].1, "shared", true),
            );
        }
        let entry = can(&ticket, action).unwrap();
        let input = if action == "comment" {
            json!([{"name":"text","is":words}])
        } else {
            json!([])
        };
        let draft = desk.rule(
            entry,
            "by_itself",
            json!({"input":input,"conditions":[{"field":"agreed","is":true}]}),
        );
        let preview = |task: &str| {
            let mut body = draft.clone();
            body["taskId"] = task.into();
            body["scope"] = "project".into();
            let fields = body.as_object_mut().unwrap();
            fields.remove("number");
            fields.remove("kindId");
            host.tap(&at(&ticket, "/rule"), &body)
        };
        let before = preview(&desk.task);
        for (project, _) in tasks.iter().take(projects) {
            host.tap(&format!("/api/projects/{project}/rules"), &draft);
        }
        let saved = host.get(&at(&ticket, ""));
        assert_eq!(before["decision"], saved["rules"][0]["decision"], "{saved}");
        let link = &saved["links"][chosen];
        assert_eq!(link["taskId"], tasks[chosen].1);
        assert_eq!(link["access"][tick], false, "{link}");
        host.tap(&format!("/api/links/{}/access",text(&link["id"])),
            &json!({"number":link["number"],"shown":link["access"]["shown"],"action":tick,"allow":true}));
        let now = host.get(&at(&ticket, ""));
        let names = host.get("/api/projects");
        for (i, (project, task)) in tasks.iter().enumerate() {
            let shown = preview(task);
            let rule = now["rules"]
                .as_array()
                .unwrap()
                .iter()
                .find(|r| r["taskId"] == *task)
                .unwrap();
            assert_eq!(shown["decision"], rule["decision"]);
            assert_eq!(shown["rule"], rule["says"]);
            let line = text(&shown["decision"]);
            let name = names
                .as_array()
                .unwrap()
                .iter()
                .find(|p| p["id"] == *project)
                .unwrap();
            assert!(
                line.contains(text(&name["name"]))
                    && line.contains(text(&host.task(task)["shortName"]))
                    && line.contains("“New menu”"),
                "{line}"
            );
            let says = if i != chosen {
                if action == "finish" || words.contains('@') {
                    "Change"
                } else {
                    "Comment"
                }
            } else {
                expected
            };
            match says {
                "sent" => assert!(line.contains("by itself"), "{line}"),
                "ask" => assert!(
                    line.contains("might merge") && !line.contains("draft"),
                    "{line}"
                ),
                tick => assert!(line.contains(&format!("needs {tick}")), "{line}"),
            }
        }
        desk.change(
            "shared",
            json!({"board":"acme/kitchen","version":2,"agreed":true}),
        );
        let moved = desk.look(&ticket);
        let acts = moved["byItself"].as_array().unwrap();
        assert_eq!(acts.len(), count, "{moved}");
        for rule in now["rules"].as_array().unwrap() {
            let read = acts.iter().find(|a| a["taskId"] == rule["taskId"]).unwrap();
            assert_eq!(read["decision"], rule["decision"]);
        }
        let mut yes = json!({"place":"acme/kitchen","byItself":acts});
        if count == 2 {
            let mut wrong = yes.clone();
            wrong["byItself"][1]["taskId"] = acts[0]["taskId"].clone();
            assert_eq!(host.refused(&at(&ticket, "/place"), &wrong).0, 409);
        }
        desk.waits(&ticket);
        assert_eq!(desk.says("shared")["column"], "Open");
        assert!(desk.comments("shared").is_empty());
        yes["requestId"] = new_id().into();
        host.tap(&at(&ticket, "/place"), &yes);
        let after = desk.waits(&ticket);
        let sent = expected == "sent";
        assert_eq!(
            desk.comments("shared"),
            if sent && action == "comment" {
                vec![words]
            } else {
                vec![]
            },
            "{after}"
        );
        assert_eq!(
            desk.says("shared")["column"],
            if sent && action == "finish" {
                "Done"
            } else {
                "Open"
            },
            "{after}"
        );
        if expected == "ask" {
            assert!(
                text(&after["rules"][0]["rests"]).contains("checks"),
                "{after}"
            );
            assert!(
                after["actions"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|a| a["state"] == "asks"),
                "{after}"
            );
        }
        if sent {
            assert_eq!(after["actions"][0]["taskId"], tasks[chosen].1, "{after}");
        }
    }
}

#[test]
fn a_ticket_found_afterwards_or_linked_before_needs_a_grant() {
    for lost in [true, false] {
        let desk = making_tickets();
        desk.set(&tells("Tell the shop"));
        desk.agree();
        desk.write("next", json!({"board":"acme/kitchen","agreed":true}));
        if !lost {
            let other = desk.host.add_task(&desk.project, "Other");
            desk.host
                .tap("/api/artifacts", &desk.to_link_to(&other, "next", true));
        }
        desk.write("menu", json!({"agreed":true,"lost":lost,"makes":{"id":desk.file("next"),"place":"acme/kitchen"}}));
        let menu = desk.link("menu");
        desk.allow(&menu, "change");
        let next = until("it names the next ticket", || {
            let now = desk.host.get(&at(&menu, ""));
            let id = now["actions"][0]["made"].as_str()?;
            Some(desk.host.get(&format!("/api/artifacts/{id}")))
        });
        let before = desk.waits(&next);
        let link = before["links"]
            .as_array()
            .unwrap()
            .iter()
            .find(|one| one["taskId"] == desk.task)
            .unwrap();
        assert_eq!(link["confirmed"], false);
        assert_eq!(link["byItself"][0]["permission"], "change");
        let path = format!("/api/links/{}", text(&link["id"]));
        desk.host.tap(&path,&json!({"number":link["number"],"role":link["role"],"wants":[],"byItself":link["byItself"]}));
        let now = desk.waits(&next);
        let rule = now["rules"]
            .as_array()
            .unwrap()
            .iter()
            .find(|rule| rule["taskId"] == desk.task)
            .unwrap();
        assert_eq!(rule["decision"], link["byItself"][0]["decision"]);
        assert_eq!(rule["missing"], "change");
        assert!(desk.comments("next").is_empty());
        let confirmed = now["links"]
            .as_array()
            .unwrap()
            .iter()
            .find(|one| one["id"] == link["id"])
            .unwrap();
        desk.host.tap(
            &format!("{path}/access"),
            &json!({
                "number":confirmed["number"], "shown":confirmed["access"]["shown"],
                "action":"change","allow":true
            }),
        );
        until("the task can now tell the kitchen", || {
            (desk.comments("next") == ["Tell the kitchen"]).then_some(())
        });
        let sent = desk.host.get(&at(&next, ""));
        assert_eq!(sent["actions"][0]["taskId"], desk.task);
        desk.host.stop();
    }
}

#[test]
fn a_comment_cannot_also_make_a_ticket() {
    let desk = Desk::open(Orchard::start);
    desk.write(
        "menu",
        json!({"makes":{"id":desk.file("next"),"place":"acme/shop"}}),
    );
    let menu = desk.link("menu");
    let answer = desk.act(&menu, "comment", json!([{"name":"text","value":"Hello"}]));
    assert!(answer.get("made").is_none(), "{answer}");
    assert!(text(&answer["says"]).contains("made"), "{answer}");
    desk.host.stop();
}

fn making_tickets() -> Desk {
    Desk::open(|place| {
        let path = place
            .data()
            .join("artifact-types/ticket/artifact-type.json");
        let mut file: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        let comment = file["actions"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|one| one["name"] == "comment")
            .unwrap();
        comment.as_object_mut().unwrap().remove("effect");
        fs::write(path, file.to_string()).unwrap();
        Orchard::start(place)
    })
}

#[test]
fn a_rule_after_acceptance_offers_only_the_one_action_that_is_possible() {
    let desk = Desk::open(|place| {
        let done = "call finish_phase {\"summary\":\"Done\",\"gaps\":[],\"handled\":\"$ids\"}";
        place.script(
            "default",
            &format!("call take_messages {{}}\n{done}\nfinish\n"),
        );
        place.script(
            "implement",
            &format!("call take_messages {{}}\nappend notes.txt x\n{done}\nfinish\n"),
        );
        Orchard::start(place)
    });
    let host = &desk.host;
    let tickets = ["open", "closed"].map(|name| {
        desk.write(name, json!({"ready":true,"agreed":false}));
        let ticket = desk.link(name);
        desk.allow(&ticket, "change");
        ticket
    });
    let rule = desk.rule(can(&tickets[0], "finish").unwrap(), "by_itself", no_more());
    host.tap(&desk.rules(""), &rule);
    host.accept_all(&desk.task);
    for (ticket, column) in tickets.iter().zip(["Open", "Done"]) {
        desk.change(
            text(&ticket["title"]),
            json!({"agreed":true,"column":column,"version":2}),
        );
        let now = desk.waits(ticket);
        assert!(now["links"][0].get("access").is_none());
        assert!(
            text(&now["rules"][0]["decision"]).contains("Change ended"),
            "{now}"
        );
    }
    let notices = || {
        let inbox = host.get("/api/inbox");
        inbox["items"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|one| {
                one["kind"] == "action"
                    && one["why"]
                        .as_str()
                        .is_some_and(|why| why.contains("Change ended"))
            })
            .cloned()
            .collect::<Vec<_>>()
    };
    let once = notices();
    assert_eq!(once.len(), 2, "{}", host.get("/api/inbox"));
    let one = |ticket: &Value| {
        once.iter()
            .find(|item| item["artifactId"] == ticket["id"])
            .unwrap()
    };
    assert!(one(&tickets[1]).get("actionId").is_none());
    assert_eq!(once, notices());
    assert_eq!(desk.says("open")["column"], "Open");
    let mut tap = yes(&host.get(&at(&tickets[0], "")), "finish", json!([]));
    tap["proposal"] = one(&tickets[0])["actionId"].clone();
    assert!(tap["proposal"].is_string());
    let did = host.tap(&at(&tickets[0], "/act"), &tap);
    assert_eq!(did["state"], "did", "{did}");
    assert_eq!(desk.says("open")["column"], "Done");
    let after = desk.waits(&tickets[0]);
    assert!(after["links"][0].get("access").is_none());
    assert_eq!(notices(), [one(&tickets[1]).clone()]);
    desk.host.stop();
}

fn approve_with_actions(host: &Orchard, task: &str, mut yes: Value, expected: &[(&Value, &str)]) {
    let path = format!("/api/tasks/{task}/approve");
    let plan = approval_preview(host, task, &yes);
    let rows = plan["effects"]
        .as_array()
        .unwrap_or_else(|| panic!("{plan}"));
    assert_eq!(rows.len(), expected.len(), "{plan}");
    for (ticket, action) in expected {
        let prefix = format!("{}@", text(&ticket["id"]));
        assert!(
            rows.iter().any(|row| {
                let fact = &row["fact"];
                fact["kind"] == "action"
                    && text(&fact["target"]).starts_with(&prefix)
                    && fact["then"][0]["action"] == *action
                    && !text(&row["says"]).is_empty()
            }),
            "{prefix}{action}: {plan}"
        );
    }
    if !rows.is_empty() {
        assert_eq!(host.refused(&path, &yes).0, 409);
        yes["effects"] = rows.iter().map(|row| row["fact"].clone()).collect();
    }
    host.tap(&path, &yes);
}

#[test]
fn the_rule_before_linking_names_the_first_approval() {
    first_approval_with_merge_proof(false);
    first_approval_with_merge_proof(true);
}

fn first_approval_with_merge_proof(proven: bool) {
    let desk = Desk::open(|place| {
        if proven {
            merge_ticket(place, false);
            return Orchard::start(place);
        }
        let path = place
            .data()
            .join("artifact-types/ticket/artifact-type.json");
        let mut file: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        file["actions"][0]["effect"] = "merge".into();
        assert_eq!(file["actions"][0]["name"], "finish");
        fs::write(path, file.to_string()).unwrap();
        Orchard::start(place)
    });
    desk.write("first", json!({"ready":false,"agreed":false}));
    let ticket = desk.link("first");
    desk.host.tap(
        &desk.rules(""),
        &desk.rule(can(&ticket, "finish").unwrap(), "by_itself", no_more()),
    );
    let task = desk
        .host
        .draft_task(&desk.project, "Menu” — next", SMALL_CHANGE, DESIGN);
    desk.write("second", json!({"ready":true,"agreed":true}));
    let new = desk.to_link_to(&task, "second", true);
    let before = text(&new["byItself"][0]["decision"]);
    assert!(
        before.contains("“Menu' — next”")
            && before.contains("once you approve")
            && !before.contains("right away"),
        "{before}"
    );
    let second = desk.host.tap("/api/artifacts", &new);
    let shown = desk.waits(&second);
    assert_eq!(shown["rules"][0]["decision"], before);
    assert_eq!(desk.says("second")["column"], "Open");
    let yes = approval(&desk.host.task(&task));
    approve_with_actions(&desk.host, &task, yes, &[(&second, "finish")]);
    if proven {
        until("the approved rule acted", || {
            (desk.says("second")["column"] == "Done").then_some(())
        });
    } else {
        let now = desk.waits(&second);
        let rule = &now["rules"][0];
        assert!(text(&rule["rests"]).contains("passed its checks"), "{rule}");
        assert_eq!(desk.says("second")["column"], "Open");
        assert!(desk.asked("act").is_empty());

        // A comment that might ask a bot to merge leaves the decision to the owner.
        let ask = desk.rule(
            can(&now, "comment").unwrap(),
            "by_itself",
            json!({"artifactId":second["id"], "input":[{"name":"text","is":"/merge"}],
                "conditions":[{"field":"agreed","is":true}]}),
        );
        desk.host.tap(&desk.rules(""), &ask);
        let after = desk.waits(&second);
        assert_eq!(after["actions"][0]["state"], "asks", "{after}");
        assert!(desk.comments("second").is_empty());
        assert_eq!(desk.says("second")["column"], "Open");
        assert!(desk.asked("act").is_empty());
    }
    desk.host.stop();
}

fn rule_question(start: impl FnOnce(&Place) -> Orchard) -> (Desk, Value) {
    let desk = Desk::open(|place| {
        merge_ticket(place, false);
        let ticket = place.data().join("artifact-types/ticket");
        let path = ticket.join("artifact-type.json");
        let mut kind: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        kind["fields"].as_array_mut().unwrap().push(json!({
            "name":"approvals","title":"Approvals","type":"number","perVersion":true
        }));
        kind["merge"]["reviewed"] = json!([{"field":"approvals","atLeast":1}]);
        fs::write(path, kind.to_string()).unwrap();
        let main = ticket.join("main.mjs");
        let program = fs::read_to_string(&main)
            .unwrap()
            .replace("held: false", "held: false, approvals: 0");
        fs::write(main, program).unwrap();
        start(place)
    });
    desk.write("menu", json!({"ready":true,"agreed":true}));
    let ticket = desk.link("menu");
    let ask = desk.rule(
        can(&ticket, "comment").unwrap(),
        "by_itself",
        json!({"artifactId":ticket["id"], "input":[{"name":"text","is":"/merge"}],
            "conditions":[{"field":"agreed","is":true}]}),
    );
    desk.host.tap(&desk.rules(""), &ask);
    let after = desk.waits(&ticket);
    assert_eq!(after["actions"][0]["state"], "asks", "{after}");
    assert_eq!(
        after["rules"][0]["rests"], "Orchard cannot confirm a review. Only you can do it.",
        "{after}"
    );
    assert!(desk.comments("menu").is_empty());
    assert!(desk.asked("act").is_empty());
    (desk, after)
}

#[test]
fn a_comment_that_might_merge_still_asks_the_owner_without_an_approval() {
    let (desk, _) = rule_question(Orchard::start);
    desk.host.stop();
}

fn rule_answer(ticket: &Value) -> Value {
    let question = &ticket["actions"][0];
    let mut tap = yes(ticket, text(&question["action"]), question["input"].clone());
    tap["proposal"] = question["id"].clone();
    tap["requestId"] = new_id().into();
    tap
}

#[test]
fn the_owner_can_send_the_rule_command_once() {
    let (desk, ticket) = rule_question(Orchard::start);
    let tap = rule_answer(&ticket);
    let path = at(&ticket, "/act");
    let done = desk.host.tap(&path, &tap);
    assert_eq!(done["state"], "did", "{done}");
    assert_eq!(done["id"], tap["proposal"]);
    assert_eq!(done["by"], "rule");
    assert_eq!(desk.host.tap(&path, &tap)["id"], done["id"]);
    assert_eq!(desk.host.refused(&path, &rule_answer(&ticket)).0, 409);
    assert_eq!(desk.comments("menu"), ["/merge"]);
    assert_eq!(desk.asked("act").len(), 1);
    desk.host.stop();
}

#[test]
fn changed_terms_hold_inherited_worker_grants_until_another_save() {
    inherited_grant("worker");
}

#[test]
fn changed_terms_hold_inherited_lead_grants_until_another_save() {
    inherited_grant("lead");
}

fn inherited_grant(who: &str) {
    let desk = Desk::open(Orchard::start);
    desk.write("menu", json!({"ready": true, "agreed": true}));
    let menu = desk.link("menu");
    let mine = over(by_bot(json!({"may": who})), json!({}));
    let allowed = || {
        let now = desk.look(&menu);
        now["rules"].as_array().unwrap().iter().any(|rule| {
            rule["action"] == "finish" && rule["who"] == who && rule["from"] == "everywhere"
        })
    };
    desk.set(&mine);
    assert!(allowed(), "{who}");
    let file = desk
        .place
        .data()
        .join("artifact-types/ticket/artifact-type.json");
    let before = fs::read_to_string(&file).unwrap();
    fs::write(
        &file,
        before.replace("made-up company", "different company"),
    )
    .unwrap();
    desk.agree();
    assert!(!allowed(), "{who}");
    fs::write(&file, before).unwrap();
    desk.agree();
    assert!(!allowed(), "{who}");
    desk.set(&mine);
    assert!(allowed(), "{who}");
    desk.host.stop();
}

#[test]
fn the_owner_wrote_the_edit_to_a_rule_question() {
    let (desk, ticket) = rule_question(Orchard::start);
    let mut tap = rule_answer(&ticket);
    tap["input"][0]["value"] = "Please wait.".into();
    let done = desk.host.tap(&at(&ticket, "/act"), &tap);
    assert_eq!(done["state"], "did", "{done}");
    assert_eq!(done["by"], "owner");
    assert_eq!(desk.comments("menu"), ["Please wait."]);
    desk.host.stop();
}

#[test]
fn a_rule_question_cannot_outlive_the_rule() {
    for end in [true, false] {
        let (desk, ticket) = rule_question(Orchard::start);
        let tap = rule_answer(&ticket);
        if end {
            desk.host.tap(&desk.rules("/end"), &no_more());
        } else {
            let rule = desk.rule(
                can(&ticket, "comment").unwrap(), "by_itself",
                json!({"artifactId":ticket["id"], "number":desk.host.get(&desk.rules(""))["rules"][0]["number"],
                    "input":[{"name":"text","is":"/merge later"}],
                    "conditions":[{"field":"agreed","is":true}]}),
            );
            desk.host.tap(&desk.rules(""), &rule);
        }
        assert_eq!(desk.host.refused(&at(&ticket, "/act"), &tap).0, 409);
        assert!(desk.comments("menu").is_empty());
        assert!(desk.asked("act").is_empty());
        desk.host.stop();
    }
}

#[test]
fn a_restart_before_sending_a_rule_answer_needs_a_new_tap() {
    let mut stop = None;
    let (mut desk, ticket) = rule_question(|place| {
        let (host, hold) = Orchard::start_and_hold_at(place, "a merge asks to send");
        stop = Some(hold);
        host
    });
    let hold = stop.unwrap();
    let path = at(&ticket, "/act");
    let tap = rule_answer(&ticket);
    hold.on();
    std::thread::scope(|scope| {
        let sending = scope.spawn(|| desk.host.try_tap(&path, &tap));
        hold.until_there();
        desk.host.signal("-KILL");
        assert!(sending.join().unwrap().is_none());
    });
    desk.host.died();
    desk.host = Orchard::start(&desk.place);
    let stopped = desk.host.tap(&path, &tap);
    assert_eq!(stopped["id"], tap["proposal"]);
    assert_eq!(stopped["state"], "refused", "{stopped}");
    assert!(desk.comments("menu").is_empty());
    let mut retry = yes(
        &desk.host.get(&at(&ticket, "")),
        "comment",
        stopped["input"].clone(),
    );
    retry["retryOf"] = stopped["id"].clone();
    let done = desk.host.tap(&path, &retry);
    assert_eq!(done["state"], "did", "{done}");
    assert_eq!(desk.comments("menu"), ["/merge"]);
    desk.host.stop();
}

#[test]
fn a_worker_question_beside_the_rule_still_needs_credit() {
    let (desk, ticket) = rule_question(Orchard::start);
    let run = desk.host.start_phase(&desk.task, "Implement");
    let worker = phase(&run, "Implement");
    let read = call(
        &desk.place,
        worker,
        "read_artifact",
        &json!({"artifact":ticket["id"]}),
    )
    .unwrap();
    let draft = call(
        &desk.place,
        worker,
        "propose_action",
        &json!({
            "artifact":ticket["id"], "action":"comment", "reading":read["reading"],
            "input":[{"name":"text","value":"Thanks"}], "why":"It is ready."
        }),
    )
    .unwrap();
    assert_eq!(draft["state"], "asks", "{draft}");
    let mut tap = rule_answer(&ticket);
    tap["proposal"] = draft["id"].clone();
    let (status, why) = desk.host.refused(&at(&ticket, "/act"), &tap);
    assert_eq!(status, 400, "{why}");
    assert!(why.contains("From Orchard"), "{why}");
    assert!(desk.comments("menu").is_empty());
    assert!(desk.asked("act").is_empty());
    desk.host.stop();
}

#[test]
fn what_the_rule_says_before_approval_matches_what_it_does_after() {
    enum Outcome {
        Asks,
        Needs(&'static str),
        Acts,
    }
    use Outcome::*;
    let merge = "might merge work. Orchard asks you first";
    for (words, kept, comment, change, promise, outcome) in [
        ("/merge", "", true, true, merge, Asks),
        ("Thanks", "", false, true, "allow Comment", Needs("comment")),
        ("/finish", "", true, false, "allow Change", Needs("change")),
        ("Thanks", "", true, false, "allow Comment", Acts),
        (
            "Thanks",
            "outside",
            true,
            true,
            "still asks you first",
            Asks,
        ),
        ("", "merge", false, false, "asks you first", Asks),
        ("", "", false, false, "starts once you approve", Acts),
        ("", "flag", true, false, "allow Change", Needs("change")),
        ("", "flag", false, true, "allow Change", Acts),
    ] {
        let desk = Desk::open(|place| {
            if kept != "flag" {
                merge_ticket(place, false);
                return Orchard::start(place);
            }
            let path = place
                .data()
                .join("artifact-types/ticket/artifact-type.json");
            let mut file: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
            // Finish turns a flag off. That still needs Change, even though it never widens the share.
            file["fields"]
                .as_array_mut()
                .unwrap()
                .push(json!({"name":"percent","title":"Share","type":"number"}));
            file["actions"][1]["input"] = json!([{"name":"to","title":"Share","type":"number"}]);
            file["share"] = json!({"field":"percent","set":{"action":"move","input":"to"},
                    "off":{"when":[{"field":"state","is":"done"}],"action":"finish","input":{}}});
            fs::write(path, file.to_string()).unwrap();
            Orchard::start(place)
        });
        let host = &desk.host;
        if !kept.is_empty() {
            host.tap(
                &format!("/api/projects/{}/needs-person", desk.project),
                &json!({"action":kept}),
            );
        }
        desk.write("sample", json!({"ready":false,"agreed":false}));
        let sample = desk.link("sample");
        let (action, input) = if words.is_empty() {
            ("finish", json!([]))
        } else {
            ("comment", json!([{"name":"text","is":words}]))
        };
        let rule = desk.rule(
            can(&sample, action).unwrap(),
            "by_itself",
            json!({"input":input,"conditions":[{"field":"agreed","is":true}]}),
        );
        host.tap(&desk.rules(""), &rule);
        let task = host.draft_task(&desk.project, "Next menu", SMALL_CHANGE, DESIGN);
        desk.write("second", json!({"ready":true,"agreed":true}));
        let new = desk.to_link_to(&task, "second", true);
        let before = text(&new["byItself"][0]["decision"]);
        let ticket = host.tap("/api/artifacts", &new);
        let linked = desk.look(&ticket);
        assert_eq!(linked["rules"][0]["decision"], before);
        assert_eq!(
            linked["rules"][0]["rests"],
            "Waiting for the first approval."
        );
        assert_eq!(desk.says("second")["column"], "Open");
        assert!(desk.comments("second").is_empty());
        let path = format!("/api/tasks/{task}/approve");
        let mut yes = approval(&host.task(&task));
        if kept == "outside" {
            assert!(yes.get("access").is_none(), "{yes}");
            assert!(!before.contains("allow Comment"), "{before}");
        } else {
            let choice = &mut yes["access"][0];
            assert_eq!(choice["change"], false, "{choice}");
            choice["change"] = change.into();
            if kept == "flag" {
                assert!(choice.get("comment").is_none(), "{choice}");
                let mut extra = yes.clone();
                extra["access"][0]["comment"] = comment.into();
                assert_eq!(host.refused(&path, &extra).0, 409);
            } else {
                assert_eq!(choice["comment"], false, "{choice}");
                choice["comment"] = comment.into();
            }
        }
        let expected = [(&ticket, action)];
        approve_with_actions(
            host,
            &task,
            yes,
            if matches!(outcome, Acts) {
                &expected
            } else {
                &[]
            },
        );
        let now = desk.waits(&ticket);
        let after = &now["rules"][0];
        assert!(
            before.contains(promise),
            "{action} {words} {kept}: {before} -> {after}"
        );
        assert_eq!(
            before.contains("asks you first"),
            matches!(outcome, Asks),
            "{before}"
        );
        assert_eq!(
            before.contains("starts once"),
            kept.is_empty() && action == "finish",
            "{before}"
        );
        match outcome {
            Asks => assert_eq!(now["actions"][0]["state"], "asks", "{now}"),
            Needs(tick) => assert_eq!(after["missing"], tick, "{after}"),
            Acts => assert!(text(&after["decision"]).contains("by itself"), "{after}"),
        }
        let acts = matches!(outcome, Acts);
        assert_eq!(
            desk.says("second")["column"] == "Done",
            acts && action == "finish"
        );
        assert_eq!(
            desk.comments("second").len(),
            usize::from(acts && action == "comment")
        );
        desk.host.stop();
    }
}

#[test]
fn the_two_choices_at_first_approval_match_the_rules_that_act() {
    let desk = Desk::open(|place| {
        let done = "call finish_phase {\"summary\":\"Done\",\"gaps\":[],\"handled\":\"$ids\"}";
        place.script(
            "default",
            &format!("call take_messages {{}}\n{done}\nfinish\n"),
        );
        place.script(
            "implement",
            &format!("call take_messages {{}}\nappend notes.txt x\n{done}\nfinish\n"),
        );
        Orchard::start(place)
    });
    let host = &desk.host;
    desk.write("sample", json!({"ready":false,"agreed":false}));
    let sample = desk.link("sample");
    for (action, input) in [
        ("comment", json!([{"name":"text","is":"Thanks"}])),
        ("finish", json!([])),
    ] {
        let rule = desk.rule(
            can(&sample, action).unwrap(),
            "by_itself",
            json!({"input":input,"conditions":[{"field":"agreed","is":true}]}),
        );
        host.tap(&desk.rules(""), &rule);
    }
    let task = host.draft_task(&desk.project, "Next menu", SMALL_CHANGE, DESIGN);
    let cases = [
        ("neither", false, false),
        ("words", true, false),
        ("change", false, true),
        ("both", true, true),
    ];
    let mut tickets = Vec::new();
    for (name, comment, change) in cases {
        desk.write(name, json!({"agreed":true,"ready":true}));
        let new = desk.to_link_to(&task, name, true);
        let ticket = host.tap("/api/artifacts", &new);
        let read = desk.look(&ticket);
        let preview = new["byItself"].as_array().unwrap();
        assert_eq!(preview.len(), 2);
        for one in preview {
            let tick = if one["action"] == "comment" {
                "Comment"
            } else {
                "Change"
            };
            let line = text(&one["decision"]);
            assert!(
                line.contains("approve") && line.contains(tick) && !line.contains("right away"),
                "{line}"
            );
            assert_eq!(one["permission"], tick.to_lowercase());
            let saved = read["rules"]
                .as_array()
                .unwrap()
                .iter()
                .find(|r| r["action"] == one["action"])
                .unwrap();
            assert_eq!(one["decision"], saved["decision"]);
        }
        tickets.push((name, comment, change, read));
    }
    let mut yes = approval(&host.task(&task));
    for (name, comment, change, read) in &tickets {
        assert!(desk.comments(name).is_empty());
        assert_eq!(desk.says(name)["column"], "Open");
        let choice = yes["access"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|c| c["linkId"] == read["links"][0]["id"])
            .unwrap();
        choice["comment"] = json!(comment);
        choice["change"] = json!(change);
    }
    let mut expected = Vec::new();
    for (_, comment, change, ticket) in &tickets {
        if *comment {
            expected.push((ticket, "comment"));
        }
        if *change {
            expected.push((ticket, "finish"));
        }
    }
    approve_with_actions(host, &task, yes, &expected);
    until("each approved rule ran", || {
        tickets
            .iter()
            .all(|(name, comment, change, _)| {
                (!comment || !desk.comments(name).is_empty())
                    && (!change || desk.says(name)["column"] == "Done")
            })
            .then_some(())
    });
    for (name, comment, change, read) in &tickets {
        let now = host.get(&at(read, ""));
        for rule in now["rules"].as_array().unwrap() {
            let allowed = if rule["action"] == "comment" {
                comment
            } else {
                change
            };
            assert_eq!(
                text(&rule["decision"]).contains("by itself"),
                *allowed,
                "{rule}"
            );
        }
        assert_eq!(desk.comments(name).len(), usize::from(*comment));
        assert_eq!(desk.says(name)["column"] == "Done", *change);
    }
    host.accept_all(&task);
    for (name, comment, _, ticket) in &tickets {
        desk.change(name, json!({"version":2,"column":"Open"}));
        let accepted = desk.look(ticket);
        assert!(accepted["links"][0].get("access").is_none());
        for rule in accepted["rules"].as_array().unwrap() {
            assert!(text(&rule["decision"]).contains("ended"), "{rule}");
        }
        assert_eq!(desk.comments(name).len(), usize::from(*comment));
    }
    let archive = format!("/api/projects/{}/archive", desk.project);
    let card = host.get(&archive);
    host.tap(&archive,&json!({"newest":card["newest"],"openTasks":card["openTasks"],"stops":[],"pullRequests":[],"waitedForBy":[]}));
    for (name, comment, _, ticket) in &tickets {
        let now = host.get(&at(ticket, ""));
        assert_eq!(now["rules"], json!([]));
        assert_eq!(desk.comments(name).len(), usize::from(*comment));
        assert_eq!(desk.says(name)["column"], "Open");
    }
    desk.host.stop();
}

#[test]
fn a_ticket_waits_for_the_place_even_after_the_rules_look_and_a_restart() {
    for way in ["confirm", "return", "missing"] {
        let (mut desk, hold) = Desk::and_hold_at("looked for a rule");
        desk.write("menu", json!({"agreed":false, "ready":true}));
        let menu = desk.link("menu");
        let rule = desk.rule(
            can(&menu, "comment").unwrap(),
            "by_itself",
            json!({
                "input":[{"name":"text","is":"Thanks"}],"conditions":[{"field":"agreed","is":true}]
            }),
        );
        desk.host.tap(&desk.rules(""), &rule);
        desk.allow(&menu, "comment");
        desk.waits(&menu);
        let board = if way == "missing" {
            Value::Null
        } else {
            json!("acme/kitchen")
        };
        if way == "confirm" {
            // The first reading wakes the rule. Its own look finds the new board.
            desk.change("menu", json!({"agreed":true,"nextBoard":board}));
            hold.on();
            desk.look(&menu);
            hold.until_there();
            assert_eq!(desk.host.get(&at(&menu, ""))["placeBefore"], "acme/shop");
            hold.go_on();
        } else {
            desk.change("menu", json!({"agreed":true, "board":board, "version":2}));
        }
        let moved = desk.waits(&menu);
        assert_eq!(moved["placeBefore"], "acme/shop");
        assert_eq!(moved["place"], board);
        assert!(desk.comments("menu").is_empty());
        if way == "missing" {
            assert!(moved.get("byItself").is_none());
            assert!(
                text(&moved["rules"][0]["rests"]).contains("back"),
                "{moved}"
            );
        } else {
            assert_eq!(moved["rules"][0]["rests"], "Confirm where it is first.");
            assert_eq!(moved["byItself"][0]["action"], "comment");
        }
        desk.host.stop();
        desk.host = Orchard::start(&desk.place);
        assert_eq!(desk.waits(&menu)["placeBefore"], "acme/shop");
        assert!(desk.comments("menu").is_empty());
        if way == "confirm" {
            desk.host.tap(
                &at(&menu, "/place"),
                &json!({"place":board,"byItself":moved["byItself"]}),
            );
        } else {
            desk.change("menu", json!({"board":"acme/shop"}));
            desk.look(&menu);
        }
        until("one comment", || {
            (desk.comments("menu") == ["Thanks"]).then_some(())
        });
        let after = desk.waits(&menu);
        assert!(after.get("placeBefore").is_none());
        assert_eq!(desk.comments("menu"), ["Thanks"]);
        desk.host.stop();
    }
}

mod moved_place;
const FIXTURE: &str = "tickets";

fn after_move(action: &str, step: moved_place::Movement) {
    use moved_place::Movement::*;
    let merge = action == "merge";
    let mut desk = Desk::open(|place| {
        if merge {
            merge_ticket(place, true);
        }
        Orchard::start(place)
    });
    if merge {
        desk.set(&finish_says("/merge"));
        desk.agree();
    }
    desk.write("menu", json!({"agreed":false,"ready":true}));
    let ticket = desk.link("menu");
    let name = if action == "comment" {
        "comment"
    } else {
        "finish"
    };
    let mut rule = desk.rule(
        can(&ticket, name).unwrap(),
        "by_itself",
        json!({"artifactId":ticket["id"]}),
    );
    if action == "comment" {
        rule["conditions"] = json!([{"field":"agreed","is":true}]);
        rule["input"] = json!([{"name":"text","is":"Thanks"}]);
    }
    desk.host.tap(&desk.rules(""), &rule);
    if !merge {
        desk.allow(&ticket, action);
    }
    let check = |desk: &Desk| {
        let page = desk.waits(&ticket);
        assert_eq!(page["placeBefore"], "acme/shop");
        assert!(desk.comments("menu").is_empty());
        assert_eq!(desk.says("menu")["column"], "Open");
        page
    };
    desk.change(
        "menu",
        json!({"agreed":true,"board":"acme/kitchen","version":2}),
    );
    let mut page = check(&desk);
    if step == Reopen {
        desk.change("menu", json!({"column":"Done","version":3}));
        assert_eq!(desk.look(&ticket)["placeBefore"], "acme/shop");
        desk.host.stop();
        desk.host = Orchard::start(&desk.place);
        desk.change("menu", json!({"column":"Open","version":4}));
        page = check(&desk);
    }
    if step == Twice {
        desk.change("menu", json!({"board":"acme/hall","version":3}));
        page = check(&desk);
        assert_eq!(page["place"], "acme/hall");
    }
    if step == Return {
        desk.change("menu", json!({"board":"acme/shop","version":3}));
        desk.look(&ticket);
    } else {
        desk.host.tap(
            &at(&ticket, "/place"),
            &json!({"place":page["place"],"byItself":page["byItself"]}),
        );
    }
    until("one action at the confirmed place", || {
        let done = if action == "change" {
            desk.says("menu")["column"] == "Done"
        } else {
            desk.comments("menu") == [if merge { "/merge" } else { "Thanks" }]
        };
        done.then_some(())
    });
    assert!(desk.look(&ticket)["placeBefore"].is_null());
    assert_eq!(desk.asked("act").len(), 1);
    desk.host.stop();
}
