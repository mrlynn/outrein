//! Three words both screens show while pairing. They come from both devices'
//! keys and the invitation's secret, so they only match when nobody is between.

use iroh::EndpointId;
use sha2::{Digest, Sha256};

/// 64 short words that are easy to tell apart when read aloud.
const WORDS: [&str; 64] = [
    "acorn", "amber", "apple", "ash", "barn", "beach", "bell", "birch", "bramble", "bridge",
    "brook", "candle", "cedar", "cherry", "cliff", "clover", "cobble", "copper", "cottage",
    "cricket", "daisy", "dune", "elm", "ember", "fern", "field", "finch", "flint", "garden",
    "ginger", "harbor", "hazel", "heron", "honey", "island", "ivy", "juniper", "kettle", "lantern",
    "lemon", "linen", "maple", "marsh", "meadow", "mint", "moss", "nettle", "oak", "olive",
    "orchard", "otter", "pebble", "plum", "quill", "reed", "robin", "saffron", "silver", "thistle",
    "tulip", "velvet", "willow", "windmill", "wren",
];

pub fn words(mac: &EndpointId, phone: &EndpointId, secret: &str) -> String {
    let mut h = Sha256::new();
    for part in [
        b"outrein pair".as_slice(),
        mac.as_bytes(),
        phone.as_bytes(),
        secret.as_bytes(),
    ] {
        h.update((part.len() as u64).to_be_bytes());
        h.update(part);
    }
    let hash = h.finalize();
    [0, 1, 2]
        .map(|i| WORDS[hash[i] as usize % WORDS.len()])
        .join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use iroh::SecretKey;

    #[test]
    fn the_words_depend_on_everything() {
        let [a, b, c] = [1, 2, 3].map(|n| SecretKey::from_bytes(&[n; 32]).public());
        let same = words(&a, &b, "s");
        assert_eq!(same, words(&a, &b, "s"));
        for other in [words(&a, &c, "s"), words(&b, &a, "s"), words(&a, &b, "t")] {
            assert_ne!(same, other);
        }
        assert_eq!(same.split(", ").count(), 3);
    }

    #[test]
    fn no_word_is_there_twice() {
        let mut all = WORDS.to_vec();
        all.dedup();
        assert_eq!(all.len(), WORDS.len());
        assert!(all.is_sorted());
    }
}
