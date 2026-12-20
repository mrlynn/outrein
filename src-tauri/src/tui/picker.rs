//! Searchable local picker; model discovery populates it asynchronously.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Models,
    Sessions,
    Tools,
}
pub(super) struct Item {
    pub id: String,
    pub label: String,
    pub detail: String,
}
pub(super) struct Picker {
    pub kind: Kind,
    pub items: Vec<Item>,
    pub query: String,
    pub selected: usize,
    pub loading: bool,
    pub notice: String,
    pub details: Option<String>,
    pub scroll: usize,
}
impl Picker {
    pub fn new(kind: Kind, items: Vec<Item>) -> Self {
        Self {
            kind,
            items,
            query: String::new(),
            selected: 0,
            loading: false,
            notice: String::new(),
            details: None,
            scroll: 0,
        }
    }
    pub fn title(&self) -> &str {
        match self.kind {
            Kind::Models => "Choose your model",
            Kind::Sessions => "Pick up a conversation",
            Kind::Tools => "Behind the work · tool details",
        }
    }
    pub fn filtered(&self) -> Vec<&Item> {
        let q = self.query.to_lowercase();
        self.items
            .iter()
            .filter(|item| {
                format!("{} {} {}", item.label, item.detail, item.id)
                    .to_lowercase()
                    .contains(&q)
            })
            .collect()
    }
    pub fn move_by(&mut self, delta: isize) {
        self.selected = self
            .selected
            .saturating_add_signed(delta)
            .min(self.filtered().len().saturating_sub(1));
    }
    pub fn chosen(&self) -> Option<&Item> {
        self.filtered().get(self.selected).copied()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn filters_by_title_and_metadata_and_bounds_selection() {
        let mut p = Picker::new(
            Kind::Sessions,
            vec![Item {
                id: "id".into(),
                label: "Garden".into(),
                detail: "/code/project".into(),
            }],
        );
        p.query = "PROJECT".into();
        p.move_by(10);
        assert_eq!(p.chosen().unwrap().id, "id");
        p.query = "missing".into();
        p.move_by(-10);
        assert!(p.chosen().is_none());
    }
}
