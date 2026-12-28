//! Contacts through CNContactStore, the way macOS offers them to other apps.
//! Each call opens its own store. Nothing here writes, and contact data is
//! never logged.

use std::ptr::NonNull;
use std::sync::Mutex;
use std::sync::mpsc;
use std::time::Duration;

use block2::RcBlock;
use objc2::AnyThread;
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::{Bool, ProtocolObject};
use objc2_contacts::{
    CNAuthorizationStatus, CNContact, CNContactBirthdayKey, CNContactEmailAddressesKey,
    CNContactFamilyNameKey, CNContactFetchRequest, CNContactGivenNameKey, CNContactIdentifierKey,
    CNContactMiddleNameKey, CNContactNamePrefixKey, CNContactNameSuffixKey, CNContactNicknameKey,
    CNContactOrganizationNameKey, CNContactPhoneNumbersKey, CNContactPostalAddressesKey,
    CNContactStore, CNContainer, CNEntityType, CNKeyDescriptor, CNLabeledValue, CNPostalAddress,
};
use objc2_foundation::{NSArray, NSDateComponents, NSError, NSInteger, NSString};

use super::{Access, Contact, Labeled, Place};

/// How long the person has to answer macOS's question.
const ANSWER: Duration = Duration::from_secs(300);

fn store() -> Retained<CNContactStore> {
    // SAFETY: plain `[CNContactStore new]`; usable from any thread.
    unsafe { CNContactStore::new() }
}

fn why(e: &NSError) -> String {
    e.localizedDescription().to_string()
}

fn some(s: Retained<NSString>) -> Option<String> {
    let t = s.to_string();
    (!t.trim().is_empty()).then_some(t)
}

fn keys(full: bool) -> Retained<NSArray<ProtocolObject<dyn CNKeyDescriptor>>> {
    // SAFETY: the Contacts key constants are live NSStrings.
    unsafe {
        let mut raw: Vec<&NSString> = vec![
            CNContactIdentifierKey,
            CNContactNamePrefixKey,
            CNContactGivenNameKey,
            CNContactMiddleNameKey,
            CNContactFamilyNameKey,
            CNContactNameSuffixKey,
            CNContactNicknameKey,
            CNContactOrganizationNameKey,
            CNContactEmailAddressesKey,
            CNContactPhoneNumbersKey,
            CNContactBirthdayKey,
        ];
        if full {
            raw.push(CNContactPostalAddressesKey);
        }
        let objs: Vec<&ProtocolObject<dyn CNKeyDescriptor>> =
            raw.into_iter().map(ProtocolObject::from_ref).collect();
        NSArray::from_slice(&objs)
    }
}

fn label_of(label: Option<Retained<NSString>>) -> String {
    let Some(label) = label else {
        return String::new();
    };
    // SAFETY: a class method that only localizes a label.
    unsafe { CNLabeledValue::<NSString>::localizedStringForLabel(&label) }.to_string()
}

fn emails_of(c: &CNContact) -> Vec<Labeled> {
    // SAFETY: the email key was fetched.
    unsafe {
        c.emailAddresses()
            .iter()
            .filter_map(|v| {
                let value = v.value().to_string();
                (!value.trim().is_empty()).then(|| Labeled {
                    label: label_of(v.label()),
                    value,
                })
            })
            .collect()
    }
}

fn phones_of(c: &CNContact) -> Vec<Labeled> {
    // SAFETY: the phone key was fetched.
    unsafe {
        c.phoneNumbers()
            .iter()
            .filter_map(|v| {
                let value = v.value().stringValue().to_string();
                (!value.trim().is_empty()).then(|| Labeled {
                    label: label_of(v.label()),
                    value,
                })
            })
            .collect()
    }
}

fn address_of(a: &CNPostalAddress) -> String {
    // SAFETY: getters on a live address.
    unsafe {
        [
            a.street().to_string().replace('\n', ", "),
            a.city().to_string(),
            a.state().to_string(),
            a.postalCode().to_string(),
            a.country().to_string(),
        ]
        .into_iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(", ")
    }
}

fn addresses_of(c: &CNContact) -> Vec<Labeled> {
    // SAFETY: the postal-address key was fetched.
    unsafe {
        c.postalAddresses()
            .iter()
            .filter_map(|v| {
                let value = address_of(&v.value());
                (!value.is_empty()).then(|| Labeled {
                    label: label_of(v.label()),
                    value,
                })
            })
            .collect()
    }
}

fn birthday_of(c: &NSDateComponents) -> Option<super::Birthday> {
    let part = |n: NSInteger| u32::try_from(n).ok();
    Some(super::Birthday {
        month: part(c.month())?,
        day: part(c.day())?,
        year: i32::try_from(c.year())
            .ok()
            .filter(|y| (1..10_000).contains(y)),
    })
}

fn name_of(c: &CNContact) -> String {
    // SAFETY: name keys were fetched.
    unsafe {
        let parts = [
            some(c.namePrefix()),
            some(c.givenName()),
            some(c.middleName()),
            some(c.familyName()),
            some(c.nameSuffix()),
        ];
        let name = parts.into_iter().flatten().collect::<Vec<_>>().join(" ");
        if !name.is_empty() {
            return name;
        }
        some(c.nickname())
            .or_else(|| some(c.organizationName()))
            .unwrap_or_else(|| "No name".into())
    }
}

fn contact_of(c: &CNContact, full: bool) -> Contact {
    // SAFETY: getters on a contact fetched with the keys we asked for.
    unsafe {
        Contact {
            id: c.identifier().to_string(),
            name: name_of(c),
            given: some(c.givenName()).unwrap_or_default(),
            family: some(c.familyName()).unwrap_or_default(),
            organization: some(c.organizationName()),
            emails: emails_of(c),
            phones: phones_of(c),
            addresses: if full { addresses_of(c) } else { Vec::new() },
            birthday: c.birthday().and_then(|b| birthday_of(&b)),
        }
    }
}

pub fn access() -> Access {
    // SAFETY: a class method that only reads the current state.
    match unsafe { CNContactStore::authorizationStatusForEntityType(CNEntityType::Contacts) } {
        CNAuthorizationStatus::NotDetermined => Access::NotAsked,
        CNAuthorizationStatus::Authorized | CNAuthorizationStatus::Limited => Access::Granted,
        _ => Access::Denied,
    }
}

pub fn request() -> Result<Access, String> {
    if access() != Access::NotAsked {
        return Ok(access());
    }
    let s = store();
    let (tx, rx) = mpsc::channel();
    let done = RcBlock::new(move |_ok: Bool, error: *mut NSError| {
        // SAFETY: nil or a live error for the length of the call.
        let _ = tx.send(unsafe { error.as_ref() }.map(why));
    });
    // SAFETY: the block lives until this returns, and Contacts copies it.
    unsafe {
        s.requestAccessForEntityType_completionHandler(CNEntityType::Contacts, &done);
    }
    match rx.recv_timeout(ANSWER) {
        Ok(Some(error)) if access() == Access::NotAsked => Err(error),
        Ok(_) => Ok(access()),
        Err(_) => Err("macOS didn't get an answer.".into()),
    }
}

pub fn places() -> Result<Vec<Place>, String> {
    autoreleasepool(|_| {
        let s = store();
        // SAFETY: lists containers of a live store.
        let mut all: Vec<Place> = unsafe {
            s.containersMatchingPredicate_error(None)
                .map_err(|e| format!("Contacts didn't answer: {}", why(&e)))?
                .iter()
                .map(|c: Retained<CNContainer>| {
                    let name = c.name().to_string();
                    Place {
                        name: name.clone(),
                        account: name,
                        writable: false,
                    }
                })
                .collect()
        };
        all.sort_by_key(|p| p.name.to_lowercase());
        Ok(all)
    })
}

pub fn contacts() -> Result<Vec<Contact>, String> {
    autoreleasepool(|_| {
        let s = store();
        let keys = keys(false);
        // SAFETY: a fetch request with the keys we read.
        let request = unsafe {
            CNContactFetchRequest::initWithKeysToFetch(CNContactFetchRequest::alloc(), &keys)
        };
        let collected = Mutex::new(Vec::new());
        let block = RcBlock::new(|contact: NonNull<CNContact>, _stop: NonNull<Bool>| {
            // SAFETY: Contacts hands a live contact for the length of the call.
            let c = unsafe { contact.as_ref() };
            collected.lock().unwrap().push(contact_of(c, false));
        });
        let mut error = None;
        // SAFETY: the request, error slot and block live until this returns.
        let ok = unsafe {
            s.enumerateContactsWithFetchRequest_error_usingBlock(&request, Some(&mut error), &block)
        };
        if !ok {
            return Err(error
                .as_ref()
                .map(|e| format!("Contacts didn't answer: {}", why(e)))
                .unwrap_or_else(|| "Contacts didn't answer.".into()));
        }
        drop(block);
        Ok(collected.into_inner().unwrap())
    })
}

pub fn contact(id: &str) -> Result<Contact, String> {
    autoreleasepool(|_| {
        let s = store();
        let keys = keys(true);
        // SAFETY: looks a contact up in this store.
        unsafe { s.unifiedContactWithIdentifier_keysToFetch_error(&NSString::from_str(id), &keys) }
            .map(|c| contact_of(&c, true))
            .map_err(|_| "that contact is gone. Search contacts again.".to_string())
    })
}
