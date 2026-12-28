//! A calendar, reminders and contacts in memory, for tests.

use std::sync::Mutex;

use chrono::NaiveDateTime;

use super::*;

pub struct Fake {
    pub access: Access,
    pub events: Mutex<Vec<Event>>,
    pub reminders: Mutex<Vec<Reminder>>,
    pub contacts: Mutex<Vec<Contact>>,
}

pub fn at(text: &str) -> NaiveDateTime {
    NaiveDateTime::parse_from_str(text, "%Y-%m-%d %H:%M").unwrap()
}

fn event(id: &str, start: &str, end: &str, title: &str) -> Event {
    Event {
        id: id.into(),
        start: at(start),
        end: at(end),
        all_day: false,
        title: title.into(),
        calendar: "Home".into(),
        location: None,
        notes: None,
        repeats: false,
        people: Vec::new(),
    }
}

impl Default for Fake {
    fn default() -> Self {
        let mut standup = event("s", "2026-12-28 09:00", "2026-12-28 09:15", "Stand-up");
        standup.repeats = true;
        standup.people = vec!["Ada".into(), "Bo".into()];
        standup.calendar = "Work".into();
        let mut trip = event("t", "2026-12-24 00:00", "2026-12-26 00:00", "Lake trip");
        trip.all_day = true;
        let mut dentist = event("d", "2026-12-29 15:00", "2026-12-29 15:45", "Dentist");
        dentist.location = Some("12 High St".into());
        dentist.notes = Some("Bring the\nform".into());
        let reminder = |id: &str, title: &str, list: &str, due| Reminder {
            id: id.into(),
            title: title.into(),
            list: list.into(),
            due,
            notes: None,
            done: false,
            repeats: false,
        };
        let due = |t: &str, timed| Some(When { at: at(t), timed });
        let labeled = |label: &str, value: &str| Labeled {
            label: label.into(),
            value: value.into(),
        };
        let sam = Contact {
            id: "sam".into(),
            name: "Sam Rivera".into(),
            given: "Sam".into(),
            family: "Rivera".into(),
            organization: Some("Garden Club".into()),
            emails: vec![labeled("home", "sam@example.com")],
            phones: vec![labeled("mobile", "555-0101")],
            addresses: vec![labeled("home", "12 High St, Town")],
            birthday: Some(Birthday {
                month: 12,
                day: 14,
                year: Some(1990),
            }),
        };
        let ada = Contact {
            id: "ada".into(),
            name: "Ada Moss".into(),
            given: "Ada".into(),
            family: "Moss".into(),
            organization: None,
            emails: vec![labeled("work", "ada@example.com")],
            phones: vec![labeled("mobile", "555-0142")],
            addresses: Vec::new(),
            birthday: Some(Birthday {
                month: 3,
                day: 2,
                year: None,
            }),
        };
        let bo = Contact {
            id: "bo".into(),
            name: "Bo Chen".into(),
            given: "Bo".into(),
            family: "Chen".into(),
            organization: Some("Library".into()),
            emails: Vec::new(),
            phones: vec![labeled("home", "555-0199")],
            addresses: Vec::new(),
            birthday: None,
        };
        Fake {
            access: Access::Granted,
            events: Mutex::new(vec![dentist, standup, trip]),
            reminders: Mutex::new(vec![
                reminder("m", "Buy milk", "Shopping", None),
                reminder("p", "Pay rent", "Home", due("2026-12-24 00:00", false)),
                reminder("c", "Call Ada", "Home", due("2026-12-25 17:00", true)),
            ]),
            contacts: Mutex::new(vec![sam, ada, bo]),
        }
    }
}

impl Organizer for Fake {
    fn supported(&self) -> bool {
        true
    }
    fn access(&self, _: App) -> Access {
        self.access
    }
    fn request(&self, _: App) -> Result<Access, String> {
        Ok(self.access)
    }
    fn places(&self, app: App) -> Result<Vec<Place>, String> {
        let names: &[(&str, bool)] = match app {
            App::Calendar => &[("Home", true), ("Work", true), ("Holidays", false)],
            App::Reminders => &[("Home", true), ("Shopping", true)],
            App::Contacts => &[("iCloud", false), ("Google", false)],
        };
        Ok(names
            .iter()
            .map(|(name, writable)| Place {
                name: (*name).into(),
                account: if app == App::Contacts {
                    (*name).into()
                } else {
                    "iCloud".into()
                },
                writable: *writable,
            })
            .collect())
    }
    fn events(&self, from: NaiveDateTime, to: NaiveDateTime) -> Result<Vec<Event>, String> {
        Ok(self
            .events
            .lock()
            .unwrap()
            .iter()
            .filter(|e| e.start < to && (e.end > from || (e.all_day && e.end >= from)))
            .cloned()
            .collect())
    }
    fn event(&self, id: &str, start: NaiveDateTime) -> Result<Event, String> {
        self.events
            .lock()
            .unwrap()
            .iter()
            .find(|e| e.id == id && e.start == start)
            .cloned()
            .ok_or_else(|| "gone".into())
    }
    fn add_event(&self, new: &NewEvent) -> Result<Event, String> {
        let e = Event {
            id: format!("new{}", self.events.lock().unwrap().len()),
            start: new.start,
            end: new.end,
            all_day: new.all_day,
            title: new.title.clone(),
            calendar: new.calendar.clone().unwrap_or_else(|| "Home".into()),
            location: new.location.clone(),
            notes: new.notes.clone(),
            repeats: false,
            people: Vec::new(),
        };
        self.events.lock().unwrap().push(e.clone());
        Ok(e)
    }
    fn change_event(
        &self,
        id: &str,
        start: NaiveDateTime,
        edit: &EventEdit,
    ) -> Result<Event, String> {
        let mut all = self.events.lock().unwrap();
        let e = all
            .iter_mut()
            .find(|e| e.id == id && e.start == start)
            .ok_or("gone")?;
        if let Some(t) = &edit.title {
            e.title = t.clone();
        }
        if let Some((start, end, all_day)) = edit.time {
            (e.start, e.end, e.all_day) = (start, end, all_day);
        }
        if edit.location.is_some() {
            e.location = edit.location.clone();
        }
        if edit.notes.is_some() {
            e.notes = edit.notes.clone();
        }
        Ok(e.clone())
    }
    fn reminders(&self, done: bool) -> Result<Vec<Reminder>, String> {
        let all = self.reminders.lock().unwrap();
        Ok(all.iter().filter(|r| r.done == done).cloned().collect())
    }
    fn reminder(&self, id: &str) -> Result<Reminder, String> {
        let all = self.reminders.lock().unwrap();
        all.iter()
            .find(|r| r.id == id)
            .cloned()
            .ok_or_else(|| "gone".into())
    }
    fn add_reminder(&self, new: &NewReminder) -> Result<Reminder, String> {
        let r = Reminder {
            id: format!("new{}", self.reminders.lock().unwrap().len()),
            title: new.title.clone(),
            list: new.list.clone().unwrap_or_else(|| "Home".into()),
            due: new.due,
            notes: new.notes.clone(),
            done: false,
            repeats: false,
        };
        self.reminders.lock().unwrap().push(r.clone());
        Ok(r)
    }
    fn change_reminder(&self, id: &str, edit: &ReminderEdit) -> Result<Reminder, String> {
        let mut all = self.reminders.lock().unwrap();
        let r = all.iter_mut().find(|r| r.id == id).ok_or("gone")?;
        if let Some(t) = &edit.title {
            r.title = t.clone();
        }
        if let Some(due) = edit.due {
            r.due = due;
        }
        if edit.notes.is_some() {
            r.notes = edit.notes.clone();
        }
        if let Some(done) = edit.done {
            r.done = done;
        }
        Ok(r.clone())
    }
    fn contacts(&self) -> Result<Vec<Contact>, String> {
        Ok(self.contacts.lock().unwrap().clone())
    }
    fn contact(&self, id: &str) -> Result<Contact, String> {
        self.contacts
            .lock()
            .unwrap()
            .iter()
            .find(|c| c.id == id)
            .cloned()
            .ok_or_else(|| "gone".into())
    }
}
