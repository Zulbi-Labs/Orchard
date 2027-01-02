//! The panel of an artifact type: a stranger's page, shown closed in a frame of Orchard's own.
//! `contracts/artifact/README.md` says what it may do, and `web/tests/panel` tries every way out.

use std::collections::BTreeSet;

use axum::{
    http::{HeaderName, header},
    response::{IntoResponse, Response},
};
use sha2::{Digest, Sha256};

use crate::{
    proof::HostKey,
    secret::{from_hex, hex},
};

/// Where every panel is. The page may frame nothing else.
pub const PLACE: &str = "/panels/";

const POLICY: &str = include_str!("panel/policy.txt");
/// Runs before anything of the panel.
const FIRST: &str = include_str!("panel/first.js");

/// Makes the addresses of panels, and knows its own again. Only the signed-in page is told one, and
/// they end with the Host. A closed frame has no sign-in that it could show instead.
#[derive(Clone, Default)]
pub struct Panels(HostKey);

impl Panels {
    /// `version` is another one after its files changed, so the browser takes the new panel.
    pub fn address(&self, kind: &str, version: &str) -> String {
        let name = format!("{}.{}", hex(kind.as_bytes()), hex(version.as_bytes()));
        format!("{PLACE}{name}.{}", self.0.for_run(&name))
    }

    /// The artifact type whose panel is at this address, without [`PLACE`].
    pub fn kind_at(&self, address: &str) -> Option<String> {
        let (name, proof) = address.rsplit_once('.')?;
        // Both are hashes under a key that nobody has, so how long this takes tells nothing.
        if crate::hash(&self.0.for_run(name)) != crate::hash(proof) {
            return None;
        }
        String::from_utf8(from_hex(name.split_once('.')?.0)?).ok()
    }
}

/// A panel's file as a frame gets it: with Orchard's own lines before it. Only the scripts that stand
/// in the file may run, so what somebody wrote into its data never does. A browser would also load a
/// script from elsewhere that names one of these hashes, so a second policy allows none with an address.
pub fn closed(file: &str) -> Response {
    // A browser reads lines this way before it compares a script.
    let file = file.replace("\r\n", "\n").replace('\r', "\n");
    let headers = [
        (header::CONTENT_TYPE, "text/html; charset=utf-8".to_owned()),
        (header::CONTENT_SECURITY_POLICY, policy(&file)),
        // Chrome opens no connection at all with it: no WebRTC, and no look at where a link leads.
        (HeaderName::from_static("connection-allowlist"), "()".into()),
        (header::X_DNS_PREFETCH_CONTROL, "off".into()),
    ];
    let page = format!("<!doctype html><meta charset=\"utf-8\"><script>{FIRST}</script>\n{file}");
    (headers, page).into_response()
}

fn policy(file: &str) -> String {
    let allowed: BTreeSet<_> = [FIRST].into_iter().chain(scripts(file)).collect();
    let allowed = allowed
        .into_iter()
        .map(|script| format!("'sha256-{}'", base64(&Sha256::digest(script.as_bytes()))));
    let allowed: Vec<_> = allowed.collect();
    let policy = POLICY.trim().replace('\n', " ");
    policy.replace("{scripts}", &allowed.join(" "))
}

/// What stands in the `<script>` elements. Where a browser reads a strange file in another way, the
/// script does not run.
fn scripts(file: &str) -> Vec<&str> {
    // Only ASCII letters change, so every place is the same in both.
    let small = file.to_ascii_lowercase();
    let mut found = vec![];
    let mut at = 0;
    while let Some(start) = small[at..].find("<script").map(|one| at + one) {
        let Some(open) = small[start..].find('>').map(|one| start + one + 1) else {
            break;
        };
        let Some(end) = small[open..].find("</script").map(|one| open + one) else {
            break;
        };
        found.push(&file[open..end]);
        at = end;
    }
    found
}

/// As a policy writes a hash.
fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut text = String::new();
    for three in bytes.chunks(3) {
        let at = |place: usize| u32::from(three.get(place).copied().unwrap_or(0));
        let bits = at(0) << 16 | at(1) << 8 | at(2);
        for place in 0..4 {
            text.push(match place <= three.len() {
                true => LETTERS[(bits >> (18 - 6 * place) & 63) as usize].into(),
                false => '=',
            });
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_leads_to_its_kind_and_nobody_can_make_one() {
        let panels = Panels::default();
        let address = panels.address("artifact-types/flag-file", "v1");
        let given = address.strip_prefix(PLACE).unwrap();
        assert_eq!(
            panels.kind_at(given).as_deref(),
            Some("artifact-types/flag-file")
        );
        assert_eq!(address, panels.address("artifact-types/flag-file", "v1"));
        assert_ne!(address, panels.address("artifact-types/flag-file", "v2"));
        assert_ne!(
            address,
            Panels::default().address("artifact-types/flag-file", "v1")
        );

        let (name, proof) = given.rsplit_once('.').unwrap();
        let other = format!("{}.{}.{proof}", hex(b"artifact-types/other"), hex(b"v1"));
        for wrong in [
            "",
            ".",
            "..",
            name,
            &other,
            &given[1..],
            &given[..given.len() - 1],
        ] {
            assert_eq!(panels.kind_at(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn exactly_the_scripts_of_the_file_may_run() {
        let file = "<SCRIPT type=\"module\">one</Script ><p>two</p><script>\nthree\n</script>";
        assert_eq!(scripts(file), ["one", "\nthree\n"]);
        assert!(scripts("<script>open").is_empty() && scripts("<script").is_empty());
        assert_eq!(scripts("İ<script>é</script>"), ["é"]);
        // `echo -n one | openssl dgst -sha256 -binary | base64`
        assert!(policy(file).contains("'sha256-dpLDrTVAu4A8Ags67mbNiIcSMjTqDG5xQ8Ct1z/0Me0='"));
        assert!(!policy(file).contains(['\n', '{']) && !policy(file).contains("two"));
    }
}
