//! Discord local RPC framing: `[op: u32 LE][len: u32 LE][JSON]`.

use serde_json::{json, Value};
use std::io::{self, Read, Write};

pub const OP_HANDSHAKE: u32 = 0;
pub const OP_FRAME: u32 = 1;
pub const OP_CLOSE: u32 = 2;
pub const OP_PING: u32 = 3;
pub const OP_PONG: u32 = 4;

/// Frames larger than this are treated as a protocol error.
const MAX_FRAME: u32 = 64 * 1024;

pub fn write_frame(w: &mut impl Write, op: u32, payload: &Value) -> io::Result<()> {
    let body = serde_json::to_vec(payload)?;
    let mut buf = Vec::with_capacity(8 + body.len());
    buf.extend_from_slice(&op.to_le_bytes());
    buf.extend_from_slice(&(body.len() as u32).to_le_bytes());
    buf.extend_from_slice(&body);
    w.write_all(&buf)?;
    w.flush()
}

pub fn read_frame(r: &mut impl Read) -> io::Result<(u32, Value)> {
    let mut header = [0u8; 8];
    r.read_exact(&mut header)?;
    let op = u32::from_le_bytes([header[0], header[1], header[2], header[3]]);
    let len = u32::from_le_bytes([header[4], header[5], header[6], header[7]]);
    if len > MAX_FRAME {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "frame too large",
        ));
    }
    let mut body = vec![0u8; len as usize];
    r.read_exact(&mut body)?;
    let value = if body.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&body)?
    };
    Ok((op, value))
}

/// Why a connection attempt or request failed.
#[derive(Debug)]
pub enum RpcError {
    Io(io::Error),
    /// Discord closed the connection with a reason (e.g. invalid client id).
    Closed {
        code: i64,
        message: String,
    },
    /// Discord answered a command with an ERROR event.
    Rejected(String),
    Unexpected(String),
}

impl std::fmt::Display for RpcError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RpcError::Io(e) => write!(f, "{e}"),
            RpcError::Closed { code, message } => {
                write!(f, "closed by Discord ({code}): {message}")
            }
            RpcError::Rejected(m) => write!(f, "rejected by Discord: {m}"),
            RpcError::Unexpected(m) => write!(f, "unexpected reply: {m}"),
        }
    }
}

impl From<io::Error> for RpcError {
    fn from(e: io::Error) -> Self {
        RpcError::Io(e)
    }
}

fn closed(payload: &Value) -> RpcError {
    RpcError::Closed {
        code: payload["code"].as_i64().unwrap_or(0),
        message: payload["message"].as_str().unwrap_or("").to_string(),
    }
}

/// Sends the handshake and waits for READY. Returns the display name of the
/// signed-in Discord user, if Discord reports one.
pub fn handshake<S: Read + Write>(s: &mut S, client_id: &str) -> Result<Option<String>, RpcError> {
    write_frame(s, OP_HANDSHAKE, &json!({ "v": 1, "client_id": client_id }))?;
    let (op, payload) = read_frame(s)?;
    match op {
        OP_FRAME if payload["evt"] == "READY" => {
            let user = &payload["data"]["user"];
            let name = user["global_name"]
                .as_str()
                .filter(|n| !n.is_empty())
                .or_else(|| user["username"].as_str())
                .map(str::to_string);
            Ok(name)
        }
        OP_CLOSE => Err(closed(&payload)),
        _ => Err(RpcError::Unexpected(payload.to_string())),
    }
}

/// Sends SET_ACTIVITY (`None` clears the status) and checks the reply.
pub fn set_activity<S: Read + Write>(
    s: &mut S,
    pid: u32,
    activity: Option<&Value>,
    nonce: u64,
) -> Result<(), RpcError> {
    let payload = json!({
        "cmd": "SET_ACTIVITY",
        "args": { "pid": pid, "activity": activity },
        "nonce": nonce.to_string(),
    });
    write_frame(s, OP_FRAME, &payload)?;
    loop {
        let (op, reply) = read_frame(s)?;
        match op {
            OP_FRAME if reply["evt"] == "ERROR" => {
                return Err(RpcError::Rejected(
                    reply["data"]["message"].as_str().unwrap_or("").to_string(),
                ))
            }
            OP_FRAME if reply["cmd"] == "SET_ACTIVITY" => return Ok(()),
            OP_FRAME | OP_PONG => continue, // unrelated dispatches
            OP_CLOSE => return Err(closed(&reply)),
            OP_PING => write_frame(s, OP_PONG, &reply)?,
            _ => return Err(RpcError::Unexpected(reply.to_string())),
        }
    }
}

/// Checks that Discord is still there.
pub fn ping<S: Read + Write>(s: &mut S, nonce: u64) -> Result<(), RpcError> {
    write_frame(s, OP_PING, &json!({ "nonce": nonce.to_string() }))?;
    let (op, reply) = read_frame(s)?;
    match op {
        OP_PONG => Ok(()),
        OP_CLOSE => Err(closed(&reply)),
        _ => Ok(()), // any reply proves the connection is alive
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    /// In-memory duplex: reads scripted replies, records what was written.
    struct Fake {
        input: Cursor<Vec<u8>>,
        output: Vec<u8>,
    }

    impl Fake {
        fn replying(frames: &[(u32, Value)]) -> Self {
            let mut input = Vec::new();
            for (op, v) in frames {
                write_frame(&mut input, *op, v).unwrap();
            }
            Fake {
                input: Cursor::new(input),
                output: Vec::new(),
            }
        }

        fn sent(&self) -> Vec<(u32, Value)> {
            let mut r = Cursor::new(self.output.clone());
            let mut out = Vec::new();
            while (r.position() as usize) < self.output.len() {
                out.push(read_frame(&mut r).unwrap());
            }
            out
        }
    }

    impl Read for Fake {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            self.input.read(buf)
        }
    }

    impl Write for Fake {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.output.write(buf)
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn frame_roundtrip_and_layout() {
        let mut buf = Vec::new();
        write_frame(&mut buf, OP_FRAME, &json!({"a": 1})).unwrap();
        assert_eq!(&buf[0..4], &1u32.to_le_bytes());
        assert_eq!(&buf[4..8], &7u32.to_le_bytes());
        let (op, v) = read_frame(&mut Cursor::new(buf)).unwrap();
        assert_eq!((op, v), (OP_FRAME, json!({"a": 1})));
    }

    #[test]
    fn oversized_or_truncated_frames_fail() {
        let mut big = Vec::new();
        big.extend_from_slice(&1u32.to_le_bytes());
        big.extend_from_slice(&(MAX_FRAME + 1).to_le_bytes());
        assert!(read_frame(&mut Cursor::new(big)).is_err());
        let mut short = Vec::new();
        write_frame(&mut short, OP_FRAME, &json!({"x": "yz"})).unwrap();
        short.truncate(short.len() - 2);
        assert!(read_frame(&mut Cursor::new(short)).is_err());
    }

    #[test]
    fn handshake_sends_client_id_and_reads_user() {
        let mut s = Fake::replying(&[(
            OP_FRAME,
            json!({"cmd":"DISPATCH","evt":"READY","data":{"user":{"username":"misha","global_name":"Миша"}}}),
        )]);
        let user = handshake(&mut s, "123456789012345678").unwrap();
        assert_eq!(user.as_deref(), Some("Миша"));
        let sent = s.sent();
        assert_eq!(sent[0].0, OP_HANDSHAKE);
        assert_eq!(sent[0].1, json!({"v":1,"client_id":"123456789012345678"}));
    }

    #[test]
    fn handshake_reports_invalid_client_id() {
        let mut s =
            Fake::replying(&[(OP_CLOSE, json!({"code":4000,"message":"Invalid Client ID"}))]);
        match handshake(&mut s, "1") {
            Err(RpcError::Closed { code, message }) => {
                assert_eq!(code, 4000);
                assert_eq!(message, "Invalid Client ID");
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn set_activity_payload_and_reply() {
        let mut s =
            Fake::replying(&[(OP_FRAME, json!({"cmd":"SET_ACTIVITY","evt":null,"data":{}}))]);
        let activity = json!({"details":"Зима"});
        set_activity(&mut s, 42, Some(&activity), 7).unwrap();
        let sent = s.sent();
        assert_eq!(sent[0].1["cmd"], "SET_ACTIVITY");
        assert_eq!(sent[0].1["args"]["pid"], 42);
        assert_eq!(sent[0].1["args"]["activity"]["details"], "Зима");
        assert_eq!(sent[0].1["nonce"], "7");
    }

    #[test]
    fn clearing_sends_null_activity() {
        let mut s = Fake::replying(&[(OP_FRAME, json!({"cmd":"SET_ACTIVITY"}))]);
        set_activity(&mut s, 1, None, 1).unwrap();
        assert_eq!(s.sent()[0].1["args"]["activity"], Value::Null);
    }

    #[test]
    fn rejected_activity_is_an_error() {
        let mut s = Fake::replying(&[(
            OP_FRAME,
            json!({"cmd":"SET_ACTIVITY","evt":"ERROR","data":{"code":4000,"message":"child \"activity\" fails"}}),
        )]);
        assert!(matches!(
            set_activity(&mut s, 1, Some(&json!({})), 1),
            Err(RpcError::Rejected(_))
        ));
    }

    #[test]
    fn unrelated_dispatches_are_skipped() {
        let mut s = Fake::replying(&[
            (OP_FRAME, json!({"cmd":"DISPATCH","evt":"ACTIVITY_JOIN"})),
            (OP_FRAME, json!({"cmd":"SET_ACTIVITY"})),
        ]);
        set_activity(&mut s, 1, None, 1).unwrap();
    }

    #[test]
    fn eof_is_an_io_error() {
        let mut s = Fake::replying(&[]);
        assert!(matches!(ping(&mut s, 1), Err(RpcError::Io(_))));
    }
}
