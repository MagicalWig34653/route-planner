//! A mail server that keeps everything it gets.

use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;

#[derive(Clone, Debug)]
pub struct Mail {
    pub to: String,
    pub text: String,
}

pub struct Mailbox {
    pub port: u16,
    mails: Arc<Mutex<Vec<Mail>>>,
}

/// Undoes the encodings a mail program would undo.
fn readable(raw: &str) -> String {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let (head, body) = raw.split_once("\r\n\r\n").unwrap_or((raw, ""));
    let lower = head.to_lowercase();
    let body = if lower.contains("content-transfer-encoding: base64") {
        String::from_utf8(STANDARD.decode(body.replace(['\r', '\n'], "")).unwrap()).unwrap()
    } else if lower.contains("quoted-printable") {
        let joined = body.replace("=\r\n", "");
        let bytes = joined.as_bytes();
        let (mut out, mut i) = (Vec::new(), 0);
        while i < bytes.len() {
            if bytes[i] == b'=' && i + 2 < bytes.len() {
                out.push(u8::from_str_radix(&joined[i + 1..i + 3], 16).unwrap());
                i += 3;
            } else {
                out.push(bytes[i]);
                i += 1;
            }
        }
        String::from_utf8(out).unwrap()
    } else {
        body.into()
    };
    format!("{head}\n\n{body}")
}

impl Mailbox {
    pub async fn open() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let mails = Arc::new(Mutex::new(Vec::new()));
        let store = mails.clone();
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                let store = store.clone();
                tokio::spawn(async move {
                    let (r, mut w) = stream.into_split();
                    let mut lines = BufReader::new(r).lines();
                    let _ = w.write_all(b"220 test\r\n").await;
                    let (mut to, mut data, mut in_data) = (String::new(), String::new(), false);
                    while let Ok(Some(line)) = lines.next_line().await {
                        if in_data {
                            if line == "." {
                                in_data = false;
                                store.lock().unwrap().push(Mail {
                                    to: to.clone(),
                                    text: readable(&data),
                                });
                                data.clear();
                                let _ = w.write_all(b"250 kept\r\n").await;
                            } else {
                                data += line.strip_prefix('.').unwrap_or(&line);
                                data += "\r\n";
                            }
                            continue;
                        }
                        let upper = line.to_uppercase();
                        let answer: &[u8] = if upper.starts_with("EHLO") {
                            b"250 test\r\n"
                        } else if upper.starts_with("RCPT") {
                            to = line.split(['<', '>']).nth(1).unwrap().into();
                            b"250 ok\r\n"
                        } else if upper == "DATA" {
                            in_data = true;
                            b"354 go\r\n"
                        } else if upper == "QUIT" {
                            let _ = w.write_all(b"221 bye\r\n").await;
                            break;
                        } else {
                            b"250 ok\r\n"
                        };
                        let _ = w.write_all(answer).await;
                    }
                });
            }
        });
        Self { port, mails }
    }

    /// The first mail to `to` containing `part`, waiting a little for it.
    pub async fn wait(&self, to: &str, part: &str) -> Mail {
        for _ in 0..100 {
            if let Some(m) = self
                .mails
                .lock()
                .unwrap()
                .iter()
                .rev()
                .find(|m| m.to == to && m.text.contains(part))
            {
                return m.clone();
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!(
            "no mail to {to} with {part:?}: {:#?}",
            self.mails.lock().unwrap()
        );
    }

    pub fn count(&self, to: &str) -> usize {
        self.mails
            .lock()
            .unwrap()
            .iter()
            .filter(|m| m.to == to)
            .count()
    }

    pub fn clear(&self) {
        self.mails.lock().unwrap().clear();
    }
}

impl Mail {
    pub fn code(&self) -> String {
        self.text
            .split(|c: char| !c.is_ascii_digit())
            .rfind(|w| w.len() == 6)
            .expect("a six digit code")
            .into()
    }

    pub fn link(&self) -> String {
        self.text
            .split_whitespace()
            .find(|w| w.starts_with("http") && w.contains('#'))
            .expect("a link")
            .into()
    }
}
