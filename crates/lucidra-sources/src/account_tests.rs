// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use crate::fake::Fake;

fn server(password_login: bool) -> Fake {
    Fake::new(move |a| {
        let ok = a.body.contains(r#""email":"a@b.c""#) && a.body.contains(r#""password":" pw ""#);
        let text = match a.at.as_str() {
            "/api/auth/login" if ok => r#"{"accessToken":"moment"}"#.into(),
            "/api/auth/login" if a.body.contains("not-an-email") => return (400, vec![]),
            "/api/auth/login" => return (401, vec![]),
            "/api/server/features" => format!(r#"{{"passwordLogin":{password_login}}}"#),
            "/api/api-keys" => r#"{"id":"k/1","secret":"made"}"#.into(),
            _ => "{}".into(),
        };
        (200, text.into_bytes())
    })
}

#[test]
fn ac_svc_2_a_password_is_used_once_for_a_key_that_may_do_little() {
    let s = server(true);
    let c = Immich::sign_in(&s.base, " a@b.c ", " pw ", None).unwrap();
    let made = c.make_key("Nyra").unwrap();
    assert_eq!(made.secret, "made");
    c.drop_key(&made);
    c.sign_out();
    let asked = s.asked.lock().unwrap();
    let at: Vec<&str> = asked.iter().map(|a| &*a.at).collect();
    assert_eq!(
        at,
        [
            "/api/auth/login",
            "/api/api-keys",
            "/api/api-keys/k1",
            "/api/auth/logout"
        ]
    );
    assert!(asked[1..].iter().all(|a| !a.body.contains("pw")));
    let key = &asked[1].body;
    for no in ["\"all\"", "apiKey", "user.update", "admin", "album.delete"] {
        assert!(!key.contains(no), "{no}: {key}");
    }
    assert!(!format!("{c:?}").contains("moment"));
}

#[test]
fn ac_svc_3_why_a_sign_in_did_not_work() {
    let s = server(true);
    let ask = |who: &str| Immich::sign_in(&s.base, who, "x", None).err();
    assert_eq!(ask("a@b.c"), Some(Fault::WrongKey));
    assert_eq!(ask("not-an-email"), Some(Fault::WrongKey));
    let web = server(false);
    let c = Immich::sign_in(&web.base, "a@b.c", "x", None);
    assert_eq!(c.err(), Some(Fault::WebLogin));
    let other = Fake::new(|_| (404, vec![]));
    let c = Immich::sign_in(&other.base, "a@b.c", "x", None);
    assert_eq!(c.err(), Some(Fault::OtherServer));
}
