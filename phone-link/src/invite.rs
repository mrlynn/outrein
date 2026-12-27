//! The invitation in the code a phone scans: who the Mac is, where it is, and
//! a secret that is good for one phone and a few minutes.

use iroh::EndpointId;

const START: &str = "outrein://pair?";

#[derive(Debug, Clone, PartialEq)]
pub struct Invite {
    pub mac: EndpointId,
    /// Addresses with a port, such as `192.168.1.20:47310`. A name such as
    /// `mini.local:47310` still finds the Mac after its address changes.
    pub at: Vec<String>,
    pub secret: String,
}

fn plain(s: &str, also: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || also.contains(c))
}

impl Invite {
    pub fn parse(text: &str) -> Option<Self> {
        let rest = text.trim().strip_prefix(START)?;
        let (mut mac, mut at, mut secret) = (None, Vec::new(), None);
        for (key, value) in rest.split('&').filter_map(|p| p.split_once('=')) {
            match key {
                "m" => mac = value.parse().ok(),
                "a" => at = value.split(',').map(str::to_string).collect(),
                "k" => secret = Some(value.to_string()),
                _ => {}
            }
        }
        at.retain(|a: &String| plain(a, ".:-[]%"));
        at.truncate(12);
        Some(Self {
            mac: mac?,
            at: (!at.is_empty()).then_some(at)?,
            secret: secret.filter(|s| plain(s, ""))?,
        })
    }
}

impl std::fmt::Display for Invite {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{START}m={}&a={}&k={}",
            self.mac,
            self.at.join(","),
            self.secret
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_invitation_survives_the_trip() {
        let invite = Invite {
            mac: iroh::SecretKey::generate().public(),
            at: vec!["192.168.1.20:47310".into(), "mini-2.local:47310".into()],
            secret: "abc123".into(),
        };
        assert_eq!(Invite::parse(&format!(" {invite}\n")), Some(invite));
    }

    #[test]
    fn other_codes_are_not_invitations() {
        let mac = iroh::SecretKey::generate().public();
        for text in [
            "".into(),
            "https://outrein.com".into(),
            format!("{START}m={mac}&k=abc"),
            format!("{START}m={mac}&a=1.2.3.4:5"),
            format!("{START}m=nobody&a=1.2.3.4:5&k=abc"),
            format!("{START}m={mac}&a=1.2.3.4:5&k=a b"),
        ] {
            assert_eq!(Invite::parse(&text), None, "{text}");
        }
    }
}
