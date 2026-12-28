//! Calendar and Reminders through EventKit, the way macOS offers them to
//! other apps. Each call opens its own store: opening one is cheap, it always
//! has the latest, and nothing here has to outlive the call.

use std::sync::mpsc;
use std::time::Duration;

use block2::RcBlock;
use chrono::{DateTime, Datelike, Local, NaiveDate, NaiveDateTime, TimeZone, Timelike};
use objc2::available;
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::Bool;
use objc2_event_kit::{
    EKAlarm, EKAuthorizationStatus, EKCalendar, EKCalendarItem, EKEntityType, EKEvent,
    EKEventStore, EKReminder, EKSpan,
};
use objc2_foundation::{NSArray, NSDate, NSDateComponents, NSError, NSInteger, NSString};

use super::when::When;
use super::{
    Access, App, Event, EventEdit, NewEvent, NewReminder, Organizer, Place, Reminder, ReminderEdit,
};

pub struct Mac;

/// How long the person has to answer macOS's question.
const ANSWER: Duration = Duration::from_secs(300);
const FETCH: Duration = Duration::from_secs(30);

fn kind(app: App) -> EKEntityType {
    match app {
        App::Calendar => EKEntityType::Event,
        App::Reminders => EKEntityType::Reminder,
        App::Contacts => unreachable!("Contacts uses CNContactStore, not EventKit"),
    }
}

fn store() -> Retained<EKEventStore> {
    // SAFETY: plain `[EKEventStore new]`; usable from any thread.
    unsafe { EKEventStore::new() }
}

fn why(e: &NSError) -> String {
    e.localizedDescription().to_string()
}

/// This Mac's clock to a moment. A time skipped when clocks go forward
/// becomes the hour after.
fn to_date(t: NaiveDateTime) -> Retained<NSDate> {
    let at = Local
        .from_local_datetime(&t)
        .earliest()
        .or_else(|| {
            Local
                .from_local_datetime(&(t + chrono::Duration::hours(1)))
                .earliest()
        })
        .map_or_else(|| t.and_utc().timestamp(), |d| d.timestamp());
    NSDate::dateWithTimeIntervalSince1970(at as f64)
}

fn from_date(d: &NSDate) -> NaiveDateTime {
    DateTime::from_timestamp(d.timeIntervalSince1970().round() as i64, 0)
        .unwrap_or_default()
        .with_timezone(&Local)
        .naive_local()
}

fn some(s: Option<Retained<NSString>>) -> Option<String> {
    s.map(|s| s.to_string()).filter(|s| !s.trim().is_empty())
}

fn title_of(item: &EKCalendarItem) -> String {
    // SAFETY: a getter. An untitled item can hand back nil here, which the
    // binding calls impossible, so ask for an optional.
    let t: Option<Retained<NSString>> = unsafe { objc2::msg_send![item, title] };
    some(t).unwrap_or_else(|| "Untitled".into())
}

fn place_of(item: &EKCalendarItem) -> String {
    // SAFETY: getters on a live item.
    unsafe { item.calendar().map(|c| c.title().to_string()) }.unwrap_or_default()
}

fn event_of(e: &EKEvent) -> Event {
    // SAFETY: getters on a live event, on the thread that fetched it.
    unsafe {
        let all_day = e.isAllDay();
        let start = from_date(&e.startDate());
        let mut end = from_date(&e.endDate());
        if all_day {
            // Midnight belongs to the day before.
            if end > start && end.time() == chrono::NaiveTime::MIN {
                end -= chrono::Duration::days(1);
            }
            end = end.date().and_time(chrono::NaiveTime::MIN);
        }
        let people = e
            .attendees()
            .map(|all| {
                all.iter()
                    .filter(|p| !p.isCurrentUser())
                    .map(|p| some(p.name()).unwrap_or_else(|| "Someone".into()))
                    .collect()
            })
            .unwrap_or_default();
        Event {
            id: some(e.eventIdentifier()).unwrap_or_default(),
            start,
            end,
            all_day,
            title: title_of(e),
            calendar: place_of(e),
            location: some(e.location()),
            notes: some(e.notes()),
            repeats: e.hasRecurrenceRules(),
            people,
        }
    }
}

fn due_of(c: &NSDateComponents) -> Option<When> {
    // Parts that aren't set read as NSIntegerMax, which doesn't fit.
    let part = |n: NSInteger| u32::try_from(n).ok();
    let date = NaiveDate::from_ymd_opt(
        i32::try_from(c.year()).ok()?,
        part(c.month())?,
        part(c.day())?,
    )?;
    Some(match part(c.hour()) {
        Some(h) => When {
            at: date.and_hms_opt(h, part(c.minute()).unwrap_or(0), 0)?,
            timed: true,
        },
        None => When::day(date),
    })
}

fn components(w: When) -> Retained<NSDateComponents> {
    let c = NSDateComponents::new();
    c.setYear(w.at.year() as NSInteger);
    c.setMonth(w.at.month() as NSInteger);
    c.setDay(w.at.day() as NSInteger);
    if w.timed {
        c.setHour(w.at.hour() as NSInteger);
        c.setMinute(w.at.minute() as NSInteger);
    }
    c
}

fn reminder_of(r: &EKReminder) -> Reminder {
    // SAFETY: getters on a live reminder.
    unsafe {
        Reminder {
            id: r.calendarItemIdentifier().to_string(),
            title: title_of(r),
            list: place_of(r),
            due: r.dueDateComponents().and_then(|c| due_of(&c)),
            notes: some(r.notes()),
            done: r.isCompleted(),
            repeats: r.hasRecurrenceRules(),
        }
    }
}

/// Sets when a reminder is due. A due time alone stays silent, so a timed one
/// also gets an alarm at that time, as the Reminders app does.
fn set_due(r: &EKReminder, due: Option<When>) {
    // SAFETY: setters on a reminder this call owns.
    unsafe {
        r.setDueDateComponents(due.map(components).as_deref());
        if let Some(old) = r.alarms() {
            for a in old.iter().filter(|a| a.absoluteDate().is_some()) {
                r.removeAlarm(&a);
            }
        }
        if let Some(w) = due.filter(|w| w.timed) {
            r.addAlarm(&EKAlarm::alarmWithAbsoluteDate(&to_date(w.at)));
        }
    }
}

fn find_calendar(s: &EKEventStore, app: App, name: &str) -> Option<Retained<EKCalendar>> {
    // SAFETY: reads the store's calendars.
    unsafe {
        s.calendarsForEntityType(kind(app))
            .iter()
            .find(|c| c.allowsContentModifications() && c.title().to_string() == name)
    }
}

fn find_event(
    s: &EKEventStore,
    id: &str,
    start: NaiveDateTime,
) -> Result<Retained<EKEvent>, String> {
    // The identifier is the same for a whole series, so look for the one
    // that starts then.
    // SAFETY: the predicate comes from this store, as EventKit requires.
    unsafe {
        let p = s.predicateForEventsWithStartDate_endDate_calendars(
            &to_date(start),
            &to_date(start + chrono::Duration::minutes(1)),
            None,
        );
        s.eventsMatchingPredicate(&p).iter().find(|e| {
            some(e.eventIdentifier()).as_deref() == Some(id) && from_date(&e.startDate()) == start
        })
    }
    .ok_or_else(|| "that event is gone or was moved. Read the calendar again.".to_string())
}

fn find_reminder(s: &EKEventStore, id: &str) -> Result<Retained<EKReminder>, String> {
    // SAFETY: looks an item up in this store.
    unsafe { s.calendarItemWithIdentifier(&NSString::from_str(id)) }
        .and_then(|i| i.downcast::<EKReminder>().ok())
        .ok_or_else(|| "that reminder is gone. Read the reminders again.".to_string())
}

fn save_reminder(s: &EKEventStore, r: &EKReminder) -> Result<Reminder, String> {
    // SAFETY: the reminder belongs to this store.
    unsafe { s.saveReminder_commit_error(r, true) }
        .map_err(|e| format!("Reminders didn't save it: {}", why(&e)))?;
    Ok(reminder_of(r))
}

fn save_event(s: &EKEventStore, e: &EKEvent) -> Result<Event, String> {
    // SAFETY: the event belongs to this store.
    unsafe { s.saveEvent_span_commit_error(e, EKSpan::ThisEvent, true) }
        .map_err(|e| format!("Calendar didn't save it: {}", why(&e)))?;
    Ok(event_of(e))
}

impl Organizer for Mac {
    fn supported(&self) -> bool {
        true
    }

    fn access(&self, app: App) -> Access {
        if app == App::Contacts {
            return super::contacts::access();
        }
        // SAFETY: a class method that only reads the current state.
        match unsafe { EKEventStore::authorizationStatusForEntityType(kind(app)) } {
            EKAuthorizationStatus::NotDetermined => Access::NotAsked,
            EKAuthorizationStatus::FullAccess => Access::Granted,
            _ => Access::Denied,
        }
    }

    fn request(&self, app: App) -> Result<Access, String> {
        if app == App::Contacts {
            return super::contacts::request();
        }
        if self.access(app) != Access::NotAsked {
            return Ok(self.access(app));
        }
        let s = store();
        let (tx, rx) = mpsc::channel();
        let done = RcBlock::new(move |_ok: Bool, error: *mut NSError| {
            // SAFETY: nil or a live error for the length of the call.
            let _ = tx.send(unsafe { error.as_ref() }.map(why));
        });
        // SAFETY: the block lives until this returns, and EventKit copies it.
        // Which method exists depends on the macOS version.
        unsafe {
            if available!(macos = 14.0) {
                match app {
                    App::Calendar => {
                        s.requestFullAccessToEventsWithCompletion(RcBlock::as_ptr(&done))
                    }
                    App::Reminders => {
                        s.requestFullAccessToRemindersWithCompletion(RcBlock::as_ptr(&done))
                    }
                    App::Contacts => unreachable!("Contacts asks through CNContactStore"),
                }
            } else {
                #[allow(deprecated)]
                s.requestAccessToEntityType_completion(kind(app), RcBlock::as_ptr(&done));
            }
        }
        match rx.recv_timeout(ANSWER) {
            Ok(Some(error)) if self.access(app) == Access::NotAsked => Err(error),
            Ok(_) => Ok(self.access(app)),
            Err(_) => Err("macOS didn't get an answer.".into()),
        }
    }

    fn places(&self, app: App) -> Result<Vec<Place>, String> {
        if app == App::Contacts {
            return super::contacts::places();
        }
        autoreleasepool(|_| {
            let s = store();
            // SAFETY: getters on calendars of a live store.
            let mut all: Vec<Place> = unsafe {
                s.calendarsForEntityType(kind(app))
                    .iter()
                    .map(|c| Place {
                        name: c.title().to_string(),
                        account: c
                            .source()
                            .map(|s| s.title().to_string())
                            .unwrap_or_default(),
                        writable: c.allowsContentModifications(),
                    })
                    .collect()
            };
            all.sort_by_key(|p| (p.account.to_lowercase(), p.name.to_lowercase()));
            Ok(all)
        })
    }

    fn events(&self, from: NaiveDateTime, to: NaiveDateTime) -> Result<Vec<Event>, String> {
        autoreleasepool(|_| {
            let s = store();
            // SAFETY: the predicate comes from this store.
            Ok(unsafe {
                let p = s.predicateForEventsWithStartDate_endDate_calendars(
                    &to_date(from),
                    &to_date(to),
                    None,
                );
                s.eventsMatchingPredicate(&p)
                    .iter()
                    .map(|e| event_of(&e))
                    .collect()
            })
        })
    }

    fn event(&self, id: &str, start: NaiveDateTime) -> Result<Event, String> {
        autoreleasepool(|_| find_event(&store(), id, start).map(|e| event_of(&e)))
    }

    fn add_event(&self, new: &NewEvent) -> Result<Event, String> {
        autoreleasepool(|_| {
            let s = store();
            // SAFETY: a new event of this store, set up before it is saved.
            unsafe {
                let calendar = match &new.calendar {
                    Some(name) => find_calendar(&s, App::Calendar, name),
                    None => s.defaultCalendarForNewEvents(),
                }
                .ok_or("there is no calendar to add it to.")?;
                let e = EKEvent::eventWithEventStore(&s);
                e.setCalendar(Some(&calendar));
                e.setTitle(Some(&NSString::from_str(&new.title)));
                e.setAllDay(new.all_day);
                e.setStartDate(Some(&to_date(new.start)));
                e.setEndDate(Some(&to_date(new.end)));
                if let Some(l) = &new.location {
                    e.setLocation(Some(&NSString::from_str(l)));
                }
                if let Some(n) = &new.notes {
                    e.setNotes(Some(&NSString::from_str(n)));
                }
                save_event(&s, &e)
            }
        })
    }

    fn change_event(
        &self,
        id: &str,
        start: NaiveDateTime,
        edit: &EventEdit,
    ) -> Result<Event, String> {
        autoreleasepool(|_| {
            let s = store();
            let e = find_event(&s, id, start)?;
            // SAFETY: setters on an event of this store.
            unsafe {
                if !e.calendar().is_some_and(|c| c.allowsContentModifications()) {
                    return Err("that calendar can't be changed.".into());
                }
                if let Some(t) = &edit.title {
                    e.setTitle(Some(&NSString::from_str(t)));
                }
                if let Some((from, to, all_day)) = edit.time {
                    e.setAllDay(all_day);
                    e.setStartDate(Some(&to_date(from)));
                    e.setEndDate(Some(&to_date(to)));
                }
                if let Some(l) = &edit.location {
                    e.setLocation(Some(&NSString::from_str(l)));
                }
                if let Some(n) = &edit.notes {
                    e.setNotes(Some(&NSString::from_str(n)));
                }
            }
            save_event(&s, &e)
        })
    }

    fn reminders(&self, done: bool) -> Result<Vec<Reminder>, String> {
        let s = store();
        let (tx, rx) = mpsc::channel();
        let got = RcBlock::new(move |all: *mut NSArray<EKReminder>| {
            // SAFETY: nil or a live array for the length of the call.
            let list = unsafe { all.as_ref() }
                .map(|a| a.iter().map(|r| reminder_of(&r)).collect::<Vec<_>>())
                .unwrap_or_default();
            let _ = tx.send(list);
        });
        // SAFETY: the predicate comes from this store, which outlives the wait.
        unsafe {
            let p = if done {
                s.predicateForCompletedRemindersWithCompletionDateStarting_ending_calendars(
                    None, None, None,
                )
            } else {
                s.predicateForIncompleteRemindersWithDueDateStarting_ending_calendars(
                    None, None, None,
                )
            };
            let _ = s.fetchRemindersMatchingPredicate_completion(&p, &got);
        }
        rx.recv_timeout(FETCH)
            .map_err(|_| "Reminders took too long to answer.".to_string())
    }

    fn reminder(&self, id: &str) -> Result<Reminder, String> {
        autoreleasepool(|_| find_reminder(&store(), id).map(|r| reminder_of(&r)))
    }

    fn add_reminder(&self, new: &NewReminder) -> Result<Reminder, String> {
        autoreleasepool(|_| {
            let s = store();
            // SAFETY: a new reminder of this store, set up before it is saved.
            unsafe {
                let list = match &new.list {
                    Some(name) => find_calendar(&s, App::Reminders, name),
                    None => s.defaultCalendarForNewReminders(),
                }
                .ok_or("there is no list to add it to.")?;
                let r = EKReminder::reminderWithEventStore(&s);
                r.setCalendar(Some(&list));
                r.setTitle(Some(&NSString::from_str(&new.title)));
                if let Some(n) = &new.notes {
                    r.setNotes(Some(&NSString::from_str(n)));
                }
                set_due(&r, new.due);
                save_reminder(&s, &r)
            }
        })
    }

    fn change_reminder(&self, id: &str, edit: &ReminderEdit) -> Result<Reminder, String> {
        autoreleasepool(|_| {
            let s = store();
            let r = find_reminder(&s, id)?;
            // SAFETY: setters on a reminder of this store.
            unsafe {
                if let Some(t) = &edit.title {
                    r.setTitle(Some(&NSString::from_str(t)));
                }
                if let Some(n) = &edit.notes {
                    r.setNotes(Some(&NSString::from_str(n)));
                }
                if let Some(due) = edit.due {
                    set_due(&r, due);
                }
                if let Some(done) = edit.done {
                    r.setCompleted(done);
                }
            }
            save_reminder(&s, &r)
        })
    }

    fn contacts(&self) -> Result<Vec<super::Contact>, String> {
        super::contacts::contacts()
    }

    fn contact(&self, id: &str) -> Result<super::Contact, String> {
        super::contacts::contact(id)
    }
}

pub fn open_privacy(app: App) {
    let pane = match app {
        App::Calendar => "Privacy_Calendars",
        App::Reminders => "Privacy_Reminders",
        App::Contacts => "Privacy_Contacts",
    };
    let _ = std::process::Command::new("/usr/bin/open")
        .arg(format!(
            "x-apple.systempreferences:com.apple.preference.security?{pane}"
        ))
        .spawn();
}
