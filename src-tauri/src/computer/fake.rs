//! A pretend desktop for tests: one Calculator that adds and subtracts.

use std::sync::Mutex;

use super::{AppInfo, Desktop, Node};

/// Calculator's window as the accessibility tree shows it: the display,
/// then an unnamed group of keys.
pub fn calculator(display: &str) -> Vec<Node> {
    let key = |title: &str| Node {
        role: "AXButton".into(),
        title: title.into(),
        pressable: true,
        size: Some((40.0, 40.0)),
        ..Node::default()
    };
    let keys = [
        "All Clear",
        "7",
        "8",
        "9",
        "Subtract",
        "1",
        "2",
        "3",
        "Add",
        "0",
        "Equals",
    ];
    vec![Node {
        role: "AXWindow".into(),
        title: "Calculator".into(),
        size: Some((230.0, 400.0)),
        children: vec![
            Node {
                role: "AXStaticText".into(),
                value: Some(display.into()),
                size: Some((200.0, 60.0)),
                ..Node::default()
            },
            Node {
                role: "AXGroup".into(),
                size: Some((230.0, 300.0)),
                children: keys.iter().map(|k| key(k)).collect(),
                ..Node::default()
            },
        ],
        ..Node::default()
    }]
}

#[derive(Default)]
struct Calc {
    display: String,
    acc: Option<i64>,
    op: Option<char>,
    fresh: bool,
}

pub struct Fake {
    pub apps: Vec<AppInfo>,
    pub trusted: bool,
    calc: Mutex<Calc>,
}

impl Fake {
    pub fn new(apps: Vec<AppInfo>) -> Self {
        Fake {
            apps,
            trusted: true,
            calc: Mutex::new(Calc {
                display: "0".into(),
                ..Calc::default()
            }),
        }
    }

    pub fn display(&self) -> String {
        self.calc.lock().unwrap().display.clone()
    }
}

impl Desktop for Fake {
    fn supported(&self) -> bool {
        true
    }
    fn trusted(&self) -> bool {
        self.trusted
    }
    fn apps(&self) -> Vec<AppInfo> {
        self.apps.clone()
    }
    fn read(&self, _: &AppInfo, _menus: bool) -> Result<Vec<Node>, String> {
        Ok(calculator(&self.display()))
    }
    fn press(&self, _: &AppInfo, path: &[usize], role: &str) -> Result<(), String> {
        let roots = calculator(&self.display());
        let node = super::outline::at(&roots, path).ok_or("no element there")?;
        if node.role != role {
            return Err("the element changed".into());
        }
        let mut c = self.calc.lock().unwrap();
        let apply = |c: &mut Calc| {
            let cur: i64 = c.display.parse().unwrap_or(0);
            if let (Some(acc), Some(op)) = (c.acc, c.op) {
                let v = if op == '+' { acc + cur } else { acc - cur };
                c.display = v.to_string();
            }
            c.acc = None;
            c.op = None;
        };
        match node.title.as_str() {
            "All Clear" => {
                *c = Calc {
                    display: "0".into(),
                    ..Calc::default()
                }
            }
            "Add" | "Subtract" => {
                apply(&mut c);
                c.acc = c.display.parse().ok();
                c.op = Some(if node.title == "Add" { '+' } else { '-' });
                c.fresh = true;
            }
            "Equals" => {
                apply(&mut c);
                c.fresh = true;
            }
            digit => {
                if c.fresh || c.display == "0" {
                    c.display = digit.to_string();
                } else {
                    c.display.push_str(digit);
                }
                c.fresh = false;
            }
        }
        Ok(())
    }
}
