//! A display that stays on during a slideshow.
use std::{
    cell::RefCell,
    sync::mpsc::{self, Receiver, Sender},
};

thread_local! {
    /// The display may turn off again once this is dropped.
    static SHOWING: RefCell<Option<Sender<()>>> = const { RefCell::new(None) };
}

pub(crate) fn keep_display_on(on: bool) {
    let showing = on.then(|| {
        let (sender, ended) = mpsc::channel();
        // The desktop may take its time to answer.
        std::thread::spawn(move || hold(&ended));
        sender
    });
    SHOWING.set(showing);
}

/// The desktop also forgets the request when the connection closes, so also when Glint crashes.
fn hold(ended: &Receiver<()>) -> zbus::Result<()> {
    let bus = zbus::blocking::Connection::session()?;
    let (name, path) = (
        "org.freedesktop.ScreenSaver",
        "/org/freedesktop/ScreenSaver",
    );
    let request = ("Glint", "Slideshow");
    let reply = bus.call_method(Some(name), path, Some(name), "Inhibit", &request)?;
    let cookie: u32 = reply.body().deserialize()?;
    let _ = ended.recv();
    bus.call_method(Some(name), path, Some(name), "UnInhibit", &cookie)?;
    Ok(())
}
