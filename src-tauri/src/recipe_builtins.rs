//! Built-in recipes compiled into the binary. They update with the app.

use super::recipes::{LoadedRecipe, parse_manifest};

macro_rules! skill {
    ($folder:literal, $name:literal) => {
        (
            $name,
            include_str!(concat!(
                "../recipes/",
                $folder,
                "/skills/",
                $name,
                "/SKILL.md"
            )),
        )
    };
}

struct Pack {
    json: &'static str,
    system: &'static str,
    skills: &'static [(&'static str, &'static str)],
}

const POETRY: Pack = Pack {
    json: include_str!("../recipes/builtin.poetry-assistant/recipe.json"),
    system: include_str!("../recipes/builtin.poetry-assistant/prompts/system.md"),
    skills: &[
        skill!("builtin.poetry-assistant", "poetry"),
        skill!("builtin.poetry-assistant", "intent"),
        skill!("builtin.poetry-assistant", "form"),
        skill!("builtin.poetry-assistant", "stanza-map"),
        skill!("builtin.poetry-assistant", "arc-shaping"),
        skill!("builtin.poetry-assistant", "polish"),
    ],
};

const MEETING: Pack = Pack {
    json: include_str!("../recipes/builtin.meeting-notes/recipe.json"),
    system: include_str!("../recipes/builtin.meeting-notes/prompts/system.md"),
    skills: &[
        skill!("builtin.meeting-notes", "gather"),
        skill!("builtin.meeting-notes", "sort"),
        skill!("builtin.meeting-notes", "owners"),
        skill!("builtin.meeting-notes", "recap"),
    ],
};

const LEARN: Pack = Pack {
    json: include_str!("../recipes/builtin.learn-topic/recipe.json"),
    system: include_str!("../recipes/builtin.learn-topic/prompts/system.md"),
    skills: &[
        skill!("builtin.learn-topic", "aim"),
        skill!("builtin.learn-topic", "map"),
        skill!("builtin.learn-topic", "practice"),
        skill!("builtin.learn-topic", "check"),
    ],
};

const REVIEW: Pack = Pack {
    json: include_str!("../recipes/builtin.code-review/recipe.json"),
    system: include_str!("../recipes/builtin.code-review/prompts/system.md"),
    skills: &[
        skill!("builtin.code-review", "scope"),
        skill!("builtin.code-review", "read"),
        skill!("builtin.code-review", "findings"),
        skill!("builtin.code-review", "report"),
    ],
};

const LETTER: Pack = Pack {
    json: include_str!("../recipes/builtin.letter-drafter/recipe.json"),
    system: include_str!("../recipes/builtin.letter-drafter/prompts/system.md"),
    skills: &[
        skill!("builtin.letter-drafter", "purpose"),
        skill!("builtin.letter-drafter", "shape"),
        skill!("builtin.letter-drafter", "draft"),
        skill!("builtin.letter-drafter", "read-through"),
    ],
};

const PACKS: &[&Pack] = &[&POETRY, &MEETING, &LEARN, &REVIEW, &LETTER];

fn load_pack(pack: &Pack) -> LoadedRecipe {
    let manifest = parse_manifest(pack.json).expect("built-in recipe parses");
    LoadedRecipe {
        manifest,
        source: "builtin".into(),
        folder: None,
        system_prompt: pack.system.to_string(),
        skills: pack
            .skills
            .iter()
            .map(|(name, body)| ((*name).to_string(), (*body).to_string()))
            .collect(),
        problem: None,
    }
}

pub fn all() -> Vec<LoadedRecipe> {
    PACKS.iter().map(|pack| load_pack(pack)).collect()
}

pub fn ids() -> Vec<String> {
    all().into_iter().map(|r| r.manifest.id).collect()
}

pub fn is_builtin_id(id: &str) -> bool {
    ids().iter().any(|known| known == id)
}

/// Files to write when duplicating a built-in onto disk.
pub fn files(id: &str) -> Option<Vec<(String, String)>> {
    let pack = PACKS
        .iter()
        .find(|pack| parse_manifest(pack.json).ok().is_some_and(|m| m.id == id))?;
    let mut out = vec![
        ("recipe.json".into(), pack.json.to_string()),
        ("prompts/system.md".into(), pack.system.to_string()),
    ];
    for (name, body) in pack.skills {
        out.push((format!("skills/{name}/SKILL.md"), (*body).to_string()));
    }
    Some(out)
}
