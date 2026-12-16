//! A pretend desktop for tests: a Calculator that adds and subtracts, and a
//! Notes window with a text area, a password field and a menu bar.

use std::sync::Mutex;

use super::{AppInfo, Desktop, Node};

/// Calculator's window as the accessibility tree shows it: the display,
/// then an unnamed group of keys.
pub fn calculator(display: &str) -> Vec<Node> {
    // Four keys to a row under the display, 50 points apart.
    let key = |(i, title): (usize, &&str)| Node {
        role: "AXButton".into(),
        title: (*title).into(),
        pressable: true,
        size: Some((40.0, 40.0)),
        position: Some((110.0 + (i % 4) as f64 * 50.0, 190.0 + (i / 4) as f64 * 50.0)),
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
        position: Some((100.0, 100.0)),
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
                children: keys.iter().enumerate().map(key).collect(),
                ..Node::default()
            },
        ],
        ..Node::default()
    }]
}

/// Notes: a body, a password field, a picture without a press action, and
/// File and Format menus.
pub fn notes(body: &str) -> Vec<Node> {
    let item = |t: &str| Node {
        role: "AXMenuItem".into(),
        title: t.into(),
        pressable: true,
        ..Node::default()
    };
    let bar_item = |t: &str, items: Vec<Node>| Node {
        role: "AXMenuBarItem".into(),
        title: t.into(),
        pressable: true,
        children: vec![Node {
            role: "AXMenu".into(),
            children: items,
            ..Node::default()
        }],
        ..Node::default()
    };
    vec![
        Node {
            role: "AXWindow".into(),
            title: "Notes".into(),
            size: Some((800.0, 600.0)),
            position: Some((300.0, 80.0)),
            children: vec![
                Node {
                    role: "AXTextArea".into(),
                    description: "Note body".into(),
                    value: Some(body.into()),
                    size: Some((600.0, 500.0)),
                    position: Some((450.0, 100.0)),
                    ..Node::default()
                },
                Node {
                    role: "AXTextField".into(),
                    subrole: "AXSecureTextField".into(),
                    title: "Password".into(),
                    secure: true,
                    size: Some((200.0, 24.0)),
                    position: Some((310.0, 620.0)),
                    ..Node::default()
                },
                Node {
                    role: "AXImage".into(),
                    description: "Attachment".into(),
                    size: Some((80.0, 80.0)),
                    position: Some((310.0, 500.0)),
                    ..Node::default()
                },
                Node {
                    role: "AXButton".into(),
                    title: "Delete".into(),
                    pressable: true,
                    size: Some((60.0, 24.0)),
                    position: Some((310.0, 90.0)),
                    ..Node::default()
                },
            ],
            ..Node::default()
        },
        Node {
            role: "AXMenuBar".into(),
            children: vec![
                bar_item("File", vec![item("New Note"), item("Close")]),
                bar_item("Format", vec![item("Bold")]),
            ],
            ..Node::default()
        },
    ]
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
    /// Installed but not running.
    pub installed: Vec<AppInfo>,
    calc: Mutex<Calc>,
    body: Mutex<String>,
    pub focused_secure: Mutex<bool>,
    /// Screen Recording is on.
    pub screen: bool,
    /// What the actions did, in order, such as `key 1+1048576`.
    pub log: Mutex<Vec<String>>,
}

impl Fake {
    pub fn new(apps: Vec<AppInfo>) -> Self {
        Fake {
            apps,
            trusted: true,
            installed: Vec::new(),
            calc: Mutex::new(Calc {
                display: "0".into(),
                ..Calc::default()
            }),
            body: Mutex::new(String::new()),
            focused_secure: Mutex::new(false),
            screen: true,
            log: Mutex::new(Vec::new()),
        }
    }

    pub fn body(&self) -> String {
        self.body.lock().unwrap().clone()
    }

    pub fn log(&self) -> Vec<String> {
        self.log.lock().unwrap().clone()
    }

    fn roots(&self, app: &AppInfo) -> Vec<Node> {
        if app.name == "Notes" {
            notes(&self.body())
        } else {
            calculator(&self.display())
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
    fn read(&self, app: &AppInfo, menus: bool) -> Result<Vec<Node>, String> {
        let mut roots = self.roots(app);
        if !menus {
            roots.retain(|r| r.role != "AXMenuBar");
        }
        Ok(roots)
    }
    fn focus(&self, app: &AppInfo, path: &[usize], role: &str) -> Result<(), String> {
        let roots = self.roots(app);
        let node = super::outline::at(&roots, path).ok_or("no element there")?;
        if node.role != role {
            return Err("the element changed".into());
        }
        *self.focused_secure.lock().unwrap() = node.secure;
        self.log
            .lock()
            .unwrap()
            .push(format!("focus {}", node.role));
        Ok(())
    }
    fn set_value(&self, _: &AppInfo, _: &[usize], _: &str, text: &str) -> Result<(), String> {
        *self.body.lock().unwrap() = text.to_string();
        Ok(())
    }
    fn focused_secure(&self, _: &AppInfo) -> bool {
        *self.focused_secure.lock().unwrap()
    }
    fn type_text(&self, _: &AppInfo, text: &str) -> Result<(), String> {
        self.body.lock().unwrap().push_str(text);
        Ok(())
    }
    fn key(&self, _: &AppInfo, key: &super::actions::Key) -> Result<(), String> {
        self.log
            .lock()
            .unwrap()
            .push(format!("key {}+{}", key.code, key.flags));
        if key.code == 36 {
            self.body.lock().unwrap().push('\n');
        }
        Ok(())
    }
    fn scroll(&self, _: &AppInfo, at: (f64, f64), dx: i32, dy: i32) -> Result<(), String> {
        self.log
            .lock()
            .unwrap()
            .push(format!("scroll {dx},{dy} at {},{}", at.0, at.1));
        Ok(())
    }
    fn click_at(&self, app: &AppInfo, at: (f64, f64)) -> Result<(), String> {
        self.log
            .lock()
            .unwrap()
            .push(format!("click {},{}", at.0, at.1));
        // A click on a Calculator key presses it.
        fn find(
            nodes: &[Node],
            at: (f64, f64),
            path: &mut Vec<usize>,
        ) -> Option<(Vec<usize>, String)> {
            for (i, n) in nodes.iter().enumerate() {
                path.push(i);
                if n.pressable && n.frame().is_some_and(|f| super::grounding::inside(at, f)) {
                    return Some((path.clone(), n.role.clone()));
                }
                if let Some(hit) = find(&n.children, at, path) {
                    return Some(hit);
                }
                path.pop();
            }
            None
        }
        if app.name != "Notes"
            && let Some((path, role)) = find(&self.roots(app), at, &mut Vec::new())
        {
            self.press(app, &path, &role)?;
        }
        Ok(())
    }
    fn installed(&self, query: &str) -> Option<AppInfo> {
        self.installed
            .iter()
            .find(|a| a.name.eq_ignore_ascii_case(query) || a.bundle_id.eq_ignore_ascii_case(query))
            .cloned()
    }
    fn launch(&self, app: &AppInfo) -> Result<AppInfo, String> {
        self.log
            .lock()
            .unwrap()
            .push(format!("launch {}", app.bundle_id));
        Ok(AppInfo {
            pid: 77,
            ..app.clone()
        })
    }
    fn press(&self, app: &AppInfo, path: &[usize], role: &str) -> Result<(), String> {
        let roots = self.roots(app);
        let node = super::outline::at(&roots, path).ok_or("no element there")?;
        if node.role != role {
            return Err("the element changed".into());
        }
        if app.name == "Notes" {
            self.log
                .lock()
                .unwrap()
                .push(format!("press {}", node.title));
            if node.title == "Delete" {
                self.body.lock().unwrap().clear();
            }
            return Ok(());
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
    fn screen_trusted(&self) -> bool {
        self.screen
    }
    fn capture(&self, app: &AppInfo) -> Result<super::capture::Shot, String> {
        let roots = self.roots(app);
        let window = roots.first().ok_or("no window")?;
        let frame = window.frame().ok_or("the window has no frame")?;
        let mut boxes = Vec::new();
        fn walk(n: &Node, out: &mut Vec<(f64, f64, f64, f64)>) {
            if let Some(f) = n.frame() {
                out.push(f);
            }
            n.children.iter().for_each(|c| walk(c, out));
        }
        window.children.iter().for_each(|c| walk(c, &mut boxes));
        self.log
            .lock()
            .unwrap()
            .push(format!("capture {}", app.name));
        Ok(super::capture::Shot {
            bytes: super::capture::sketch(frame, &boxes, 2.0),
            frame,
        })
    }
}
