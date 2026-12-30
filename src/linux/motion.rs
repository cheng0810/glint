//! Whether the desktop shows animations.
use crate::{AppWindow, Theme, linux::portal};
use slint::ComponentHandle;
use std::sync::atomic::{AtomicBool, Ordering};
use zbus::{
    MatchRule,
    blocking::{Connection, MessageIterator, fdo::DBusProxy},
    message::Type,
    zvariant::{OwnedValue, Value},
};

const SETTINGS: &str = "org.freedesktop.portal.Settings";
const GROUP: &str = "org.gnome.desktop.interface";
const KEY: &str = "enable-animations";

/// What the desktop said last. It is asked in the background, because the first photo is on its way.
static SHOWN: AtomicBool = AtomicBool::new(true);

pub(crate) fn shown() -> bool {
    SHOWN.load(Ordering::Relaxed)
}

/// Follows the desktop until Glint ends. Without its answer, animations are shown.
pub(crate) fn follow(ui: &AppWindow) {
    let ui = ui.as_weak();
    std::thread::spawn(move || {
        let _ = listen(|shown| {
            SHOWN.store(shown, Ordering::Relaxed);
            let _ = ui.upgrade_in_event_loop(move |ui| ui.global::<Theme>().set_moves(shown));
        });
    });
}

fn listen(tell: impl Fn(bool)) -> zbus::Result<()> {
    let bus = Connection::session()?;
    // Listening first, because it may change before the answer.
    let messages = MessageIterator::from(&bus);
    let changes = MatchRule::builder()
        .msg_type(Type::Signal)
        .interface(SETTINGS)?
        .member("SettingChanged")?
        .path(portal::PORTAL_PATH)?
        .arg(0, GROUP)?
        .arg(1, KEY)?;
    DBusProxy::new(&bus)?.add_match_rule(changes.build())?;
    let (name, path) = (Some(portal::PORTAL), portal::PORTAL_PATH);
    // `ReadOne` is missing from older desktops.
    if let Ok(reply) = bus.call_method(name, path, Some(SETTINGS), "Read", &(GROUP, KEY))
        && let Some(shown) = answer(&reply.body().deserialize()?)
    {
        tell(shown);
    }
    for message in messages {
        let message = message?;
        let header = message.header();
        if header
            .member()
            .is_some_and(|member| member.as_str() == "SettingChanged")
            && let Ok((GROUP, KEY, value)) =
                message.body().deserialize::<(&str, &str, OwnedValue)>()
            && let Some(shown) = answer(&value)
        {
            tell(shown);
        }
    }
    Ok(())
}

/// The value may be wrapped more than once.
fn answer(value: &Value) -> Option<bool> {
    match value {
        Value::Value(inner) => answer(inner),
        Value::Bool(shown) => Some(*shown),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_is_found_however_it_is_wrapped() {
        let wrapped = |value: Value<'static>| Value::Value(Box::new(value));
        assert_eq!(answer(&Value::Bool(false)), Some(false));
        assert_eq!(answer(&wrapped(wrapped(Value::Bool(true)))), Some(true));
        assert_eq!(answer(&wrapped(Value::U32(0))), None);
    }
}
