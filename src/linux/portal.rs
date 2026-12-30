//! The dialogs of the desktop, which every desktop offers under the same name.
use crate::lang::tr;
use serde::Serialize;
use std::{
    collections::HashMap,
    sync::atomic::{AtomicU32, Ordering},
};
use x11rb::protocol::xproto::{AtomEnum, ConnectionExt};
use zbus::{
    MatchRule,
    blocking::{Connection, MessageIterator, fdo::DBusProxy},
    message::Type,
    zvariant::{DynamicType, OwnedValue, Value},
};

pub(crate) const PORTAL: &str = "org.freedesktop.portal.Desktop";
pub(crate) const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
const DONE: u32 = 0;
const CANCELLED: u32 = 1;

/// What a dialog answers, and most of what it takes.
pub(crate) type Named = HashMap<String, OwnedValue>;

pub(crate) fn named<const N: usize>(values: [(&str, Value); N]) -> Named {
    // Only an open file could fail to be copied.
    let owned = |(name, value): (&str, Value)| Some((name.to_owned(), value.try_to_owned().ok()?));
    values.into_iter().filter_map(owned).collect()
}

/// What `ask` says when something else than the user ended it, as far as the desktop can tell.
pub(crate) fn unfinished() -> &'static str {
    tr("桌面環境沒有完成", "The desktop did not finish it")
}

/// Opens a dialog and waits for its end. None if the user did not go through with it. `body` makes
/// the arguments of the method from the name of Glint's window and the options.
pub(crate) fn ask<B: Serialize + DynamicType>(
    interface: &str,
    method: &str,
    options: Named,
    body: impl FnOnce(String, Named) -> B,
) -> Result<Option<Named>, String> {
    match answer(interface, method, options, body) {
        Ok(Some((DONE, answers))) => Ok(Some(answers)),
        // Without an answer the dialog is gone too, maybe long ago: GNOME's preview of a desktop
        // picture does not tell when Escape closes it.
        Ok(Some((CANCELLED, _)) | None) => Ok(None),
        Ok(_) => Err(unfinished().into()),
        Err(error) => Err(error.to_string()),
    }
}

/// None if the desktop's side ended without an answer. The connection stays open until then, as
/// the dialog closes with it.
fn answer<B: Serialize + DynamicType>(
    interface: &str,
    method: &str,
    mut options: Named,
    body: impl FnOnce(String, Named) -> B,
) -> zbus::Result<Option<(u32, Named)>> {
    static ASKED: AtomicU32 = AtomicU32::new(0);
    let bus = Connection::session()?;
    let own_name = bus.unique_name().map_or("", |name| name.as_str());
    let token = format!("glint{}", ASKED.fetch_add(1, Ordering::Relaxed));
    let sender = own_name.trim_start_matches(':').replace('.', "_");
    let request = format!("{PORTAL_PATH}/request/{sender}/{token}");

    // Listening first, because the answer may come before the call returns.
    let messages = MessageIterator::from(&bus);
    let daemon = DBusProxy::new(&bus)?;
    let answers = MatchRule::builder()
        .msg_type(Type::Signal)
        .interface("org.freedesktop.portal.Request")?
        .member("Response")?
        .path(request.as_str())?;
    daemon.add_match_rule(answers.build())?;
    let owners = MatchRule::builder()
        .msg_type(Type::Signal)
        .interface("org.freedesktop.DBus")?
        .member("NameOwnerChanged")?
        .arg(0, PORTAL)?;
    daemon.add_match_rule(owners.build())?;

    options.extend(named([("handle_token", token.into())]));
    let body = body(window_name().unwrap_or_default(), options);
    bus.call_method(Some(PORTAL), PORTAL_PATH, Some(interface), method, &body)?;

    for message in messages {
        let message = message?;
        let header = message.header();
        match header.member().map(|member| member.as_str()) {
            Some("Response") if header.path().is_some_and(|path| path.as_str() == request) => {
                return Ok(Some(message.body().deserialize()?));
            }
            Some("NameOwnerChanged") => {
                let (name, _, owner): (String, String, String) = message.body().deserialize()?;
                if name == PORTAL && owner.is_empty() {
                    return Ok(None);
                }
            }
            _ => {}
        }
    }
    Ok(None)
}

/// Glint's window, for the dialog to open above it. Wayland would need another protocol for that.
fn window_name() -> Option<String> {
    let (connection, screen) = x11rb::connect(None).ok()?;
    let root = x11rb::connection::Connection::setup(&connection)
        .roots
        .get(screen)?
        .root;
    let number = |window, name: &[u8], kind| {
        let atom = connection.intern_atom(true, name).ok()?.reply().ok()?.atom;
        let property = connection.get_property(false, window, atom, kind, 0, 1);
        property.ok()?.reply().ok()?.value32()?.next()
    };
    let window = number(root, b"_NET_ACTIVE_WINDOW", AtomEnum::WINDOW)?;
    let own = number(window, b"_NET_WM_PID", AtomEnum::CARDINAL)? == std::process::id();
    own.then(|| format!("x11:{window:x}"))
}
