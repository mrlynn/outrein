//! Which relays help a phone and a Mac find each other from two networks. A
//! relay passes on what it can't read. It does learn which two devices talk,
//! when, how much, and their internet addresses.

use iroh::RelayUrl;

/// What is used unless the person names their own. For now these are the free
/// ones iroh keeps for trying things out, with no promise that they stay up.
/// To move everyone to another relay, change this.
pub fn usual_relays() -> Vec<String> {
    let all = iroh::defaults::prod::default_relay_map();
    all.urls::<Vec<RelayUrl>>()
        .iter()
        .map(ToString::to_string)
        .collect()
}

/// A relay's address as a person writes it, or nothing if it can't be one.
/// Only a relay on this device may go without a certificate.
pub fn relay(text: &str) -> Option<String> {
    let text = text.trim();
    let text = match text.contains("://") {
        true => text.to_string(),
        false => format!("https://{text}"),
    };
    let url: RelayUrl = text.parse().ok()?;
    let host = url.host_str().filter(|h| !h.is_empty())?;
    let here = matches!(host, "localhost" | "127.0.0.1");
    let plain = url.username().is_empty() && url.password().is_none();
    let known = url.scheme() == "https" || (url.scheme() == "http" && here);
    (plain && known && url.as_str().len() <= 200).then(|| url.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_relay_is_a_safe_address() {
        let tidy = relay(" relay.example.com ").unwrap();
        assert!(tidy.starts_with("https://relay.example.com"), "{tidy}");
        assert_eq!(relay(&tidy), Some(tidy));
        assert!(relay("http://127.0.0.1:3340").is_some());
        for no in [
            "",
            "http://relay.example.com",
            "ftp://a.b",
            "https://me:pw@a.b",
            "a b",
        ] {
            assert_eq!(relay(no), None, "{no}");
        }
    }

    #[test]
    fn the_usual_ones_are_addresses_too() {
        let usual = usual_relays();
        assert!(!usual.is_empty());
        assert!(
            usual.iter().all(|r| relay(r).as_ref() == Some(r)),
            "{usual:?}"
        );
    }
}
