// SPDX-License-Identifier: GPL-3.0-or-later
//! The form that connects a server (AC-SVC-2, -3, -4): who signs in, the test, the certificate to trust.
use lucidra_sources::cert::{self, Print};
use lucidra_sources::immich::Immich;

use super::clients::{account, client};
use super::*;

/// Why connecting did not work.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Trouble {
    BadAddress,
    /// The key, the name or the password is still to be typed.
    Missing,
    Server(Fault),
    /// The system's keyring did not take the key.
    Keyring,
}

#[derive(Debug, Clone)]
pub struct Form {
    pub kind: ServerKind,
    pub address: String,
    /// Who signs in (an Immich's email).
    pub user: String,
    /// The password, or the key.
    pub key: String,
    /// An Immich key instead of a name and password.
    pub by_key: bool,
    /// The certificate the user trusts, for this address.
    pub trusted: Option<Print>,
    /// Asking the server now.
    pub busy: bool,
    pub answer: Option<Result<Server, Trouble>>,
}

impl Form {
    /// It is signed in to with a name and a password.
    pub fn with_name(&self) -> bool {
        self.kind == ServerKind::Music || !self.by_key
    }

    /// The certificate the answer asks to trust.
    pub fn untrusted(&self) -> Option<(Print, bool)> {
        match &self.answer {
            Some(Err(Trouble::Server(Fault::Certificate { print, changed }))) => {
                Some((*print, *changed))
            }
            _ => None,
        }
    }
}

/// What the form says, ready to be asked with.
pub struct Given {
    pub kind: ServerKind,
    pub at: String,
    pub user: String,
    pub key: String,
    /// The key is a password to sign in with (an Immich's; a music server is always asked with one).
    pub signs_in: bool,
    pub trusted: Option<Print>,
    /// The user went on without waiting for it.
    pub dropped: Arc<AtomicBool>,
}

fn signed(g: &Given) -> Result<Immich, Trouble> {
    Immich::sign_in(&g.at, &g.user, &g.key, g.trusted).map_err(Trouble::Server)
}

fn who(c: &Client) -> Result<Server, Trouble> {
    match c {
        Client::Photos(c) => c.check(),
        Client::Music(c) => c.check(),
    }
    .map_err(Trouble::Server)
}

/// Asks who the server is; nothing is kept, here or there.
pub(super) fn check(g: Given) -> Result<Server, Trouble> {
    if !g.signs_in {
        return who(&client(&g));
    }
    let c = signed(&g)?;
    let found = c.check().map_err(Trouble::Server);
    c.sign_out();
    found
}

/// Asks who the server is, then keeps its key: the one given, or the one it makes for Nyra. One made for nothing (the
/// server or the keyring did not take part, or the user cancelled meanwhile) is taken back.
pub(super) fn connect(g: Given) -> Result<(Server, Link), Trouble> {
    if !g.signs_in {
        return keep(g);
    }
    let c = signed(&g)?;
    // (its name says which computer's it is, in the server's own list)
    let computer = lucidra_platform::this_pc::name();
    let name = computer.map_or("Nyra".into(), |c| format!("Nyra · {c}"));
    let done = c.make_key(&name).map_err(Trouble::Server).and_then(|made| {
        let key = made.secret.clone();
        let kept = keep(Given {
            key,
            signs_in: false,
            ..g
        });
        if kept.is_err() {
            c.drop_key(&made);
        }
        kept
    });
    c.sign_out();
    done
}

fn keep(g: Given) -> Result<(Server, Link), Trouble> {
    let link = client(&g);
    let server = who(&link)?;
    if g.dropped.load(Ordering::Relaxed) {
        return Err(Trouble::Missing);
    }
    keys::save(&account(g.kind, &server.source), &g.key).map_err(|_| Trouble::Keyring)?;
    Ok((server, Link(Arc::new(link))))
}

impl State {
    pub(super) fn ask_form(&mut self, kind: ServerKind, which: Option<Source>) -> Task<Message> {
        self.servers.next_press();
        let known = which.and_then(|s| self.server(&s)).cloned();
        let known = known.as_ref();
        self.servers.form = Some(Form {
            kind,
            user: known
                .filter(|_| kind == ServerKind::Music)
                .map_or(String::new(), |s| s.user.clone()),
            address: known.map_or(String::new(), |s| s.address.clone()),
            key: String::new(),
            by_key: false,
            trusted: known.and_then(|s| cert::parse(&s.certificate)),
            busy: false,
            answer: None,
        });
        use crate::view::settings::service_page::{ADDRESS, USER};
        iced::widget::operation::focus(if known.is_some() { USER } else { ADDRESS })
    }

    pub(super) fn edit(&mut self, change: impl FnOnce(&mut Form)) {
        if let Some(f) = &mut self.servers.form {
            change(f);
            // (what was found belongs to the words it was asked with)
            f.answer = None;
            f.busy = false;
            self.servers.next_press();
        }
    }

    /// Asks the server in the form, once per press.
    pub(super) fn ask_server<T: Send + 'static>(
        &mut self,
        ask: impl FnOnce(Given) -> Result<T, Trouble> + Send + 'static,
        then: fn(u64, Result<T, Trouble>) -> Msg,
    ) -> Task<Message> {
        let dropped = self.servers.next_press();
        let press = self.servers.press;
        let Some(f) = self.servers.form.as_mut().filter(|f| !f.busy) else {
            return Task::none();
        };
        let named = f.with_name();
        let at = match address::base(&f.address) {
            None => Err(Trouble::BadAddress),
            Some(_) if named && f.user.trim().is_empty() => Err(Trouble::Missing),
            Some(_) if f.key.trim().is_empty() => Err(Trouble::Missing),
            Some(at) => Ok(Given {
                kind: f.kind,
                at,
                user: f.user.trim().to_string(),
                // (a password may well begin or end with a space)
                key: if named { &*f.key } else { f.key.trim() }.to_string(),
                signs_in: named && f.kind == ServerKind::Immich,
                trusted: f.trusted,
                dropped,
            }),
        };
        match at {
            Err(t) => {
                f.answer = Some(Err(t));
                Task::none()
            }
            Ok(given) => {
                f.busy = true;
                f.answer = None;
                Task::perform(blocking("nyra-servers", move || ask(given)), move |r| {
                    let lost = || Err(Trouble::Server(Fault::Unreachable(String::new())));
                    Message::Servers(then(press, r.unwrap_or_else(lost)))
                })
            }
        }
    }

    /// The server let Nyra in: it is kept; one that is new waits on its page for what it should do.
    pub(super) fn signed_in(
        &mut self,
        press: u64,
        answer: Result<(Server, Link), Trouble>,
    ) -> Task<Message> {
        let mine = press == self.servers.press;
        let Some(f) = self.servers.form.as_mut().filter(|_| mine) else {
            // (cancelled meanwhile: what the press had saved goes again, unless it was there before)
            if let Ok((server, link)) = answer
                && self.server(&server.source).is_none()
            {
                let at = account(clients::kind(&link.0), &server.source);
                let forget = blocking("nyra-servers", move || keys::forget(&at).is_ok());
                return Task::perform(forget, |_| Message::Servers(Msg::Told));
            }
            return Task::none();
        };
        let (server, link) = match answer {
            Ok(both) => both,
            Err(t) => {
                f.busy = false;
                f.answer = Some(Err(t));
                return Task::none();
            }
        };
        let before = f.trusted;
        self.servers.form = None;
        let was = self.server(&server.source).cloned();
        let saved = Saved {
            kind: clients::kind(&link.0),
            address: link.0.base().to_string(),
            source: remote::hex(&server.source),
            user: server.user,
            version: server.version,
            upload: server.rights.upload,
            certificate: before.map_or(String::new(), |p| cert::words(&p)),
            started: was.as_ref().is_some_and(|w| w.started),
            ..was.unwrap_or_default()
        };
        let (new, kind) = (!saved.started, saved.kind);
        self.settings.servers.retain(|s| s.source != saved.source);
        self.settings.servers.push(saved);
        self.remember();
        self.servers.page = Some(kind);
        let source = server.source;
        self.servers.found = Some((source, server.photos + server.videos + server.songs));
        let connected = self.connected(source, link);
        let choose = match new {
            true => self.choose(source),
            false => Task::none(),
        };
        Task::batch([connected, choose, crate::app::settings_to_top()])
    }
}
