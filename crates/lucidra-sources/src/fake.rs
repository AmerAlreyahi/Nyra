// SPDX-License-Identifier: GPL-3.0-or-later
//! A server of a few lines for tests: answers each request with what `reply` says and keeps what was asked.
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};

/// One request: its method, address, key header and body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asked {
    pub method: String,
    pub at: String,
    pub key: String,
    pub body: String,
}

pub struct Fake {
    pub base: String,
    pub asked: Arc<Mutex<Vec<Asked>>>,
}

impl Fake {
    pub fn new(reply: impl Fn(&Asked) -> (u16, Vec<u8>) + Send + Sync + 'static) -> Fake {
        let door = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", door.local_addr().unwrap());
        let asked = Arc::new(Mutex::new(Vec::new()));
        let (seen, reply) = (asked.clone(), Arc::new(reply));
        std::thread::spawn(move || {
            for caller in door.incoming().flatten() {
                let (seen, reply) = (seen.clone(), reply.clone());
                std::thread::spawn(move || while serve(&caller, &seen, &*reply).is_some() {});
            }
        });
        Fake { base, asked }
    }

    pub fn count(&self) -> usize {
        self.asked.lock().unwrap().len()
    }
}

fn serve(
    caller: &TcpStream,
    seen: &Mutex<Vec<Asked>>,
    reply: &dyn Fn(&Asked) -> (u16, Vec<u8>),
) -> Option<()> {
    let mut from = BufReader::new(caller);
    let mut line = String::new();
    if from.read_line(&mut line).ok()? == 0 {
        return None;
    }
    let mut words = line.split_whitespace();
    let (method, at) = (words.next()?.to_string(), words.next()?.to_string());
    let (mut key, mut long, mut range) = (String::new(), 0, None);
    loop {
        let mut head = String::new();
        from.read_line(&mut head).ok()?;
        let Some((name, value)) = head.trim().split_once(':') else {
            break;
        };
        match name.to_ascii_lowercase().as_str() {
            "x-api-key" | "authorization" => key = value.trim().to_string(),
            "range" => range = value.trim().strip_prefix("bytes=").map(String::from),
            "content-length" => long = value.trim().parse().ok()?,
            _ => {}
        }
    }
    let mut body = vec![0; long];
    from.read_exact(&mut body).ok()?;
    let asked = Asked {
        method,
        at,
        key,
        body: String::from_utf8_lossy(&body).into_owned(),
    };
    seen.lock().unwrap().push(asked.clone());
    let (status, mut body) = reply(&asked);
    // (206: the part asked for, of the whole that `reply` gave)
    let mut part = String::new();
    if status == 206 {
        let (from, last) = range.as_deref()?.split_once('-')?;
        let (from, last): (usize, usize) = (from.parse().ok()?, last.parse().ok()?);
        part = format!("Content-Range: bytes {from}-{last}/{}\r\n", body.len());
        body = body.get(from..=last)?.to_vec();
    }
    let mut to = caller;
    write!(
        to,
        "HTTP/1.1 {status} X\r\nContent-Length: {}\r\n{}\r\n",
        body.len(),
        if status == 302 {
            "Location: http://127.0.0.1:1/x\r\n"
        } else {
            &part
        },
    )
    .ok()?;
    to.write_all(&body).ok()
}
