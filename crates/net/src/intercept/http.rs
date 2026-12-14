//! HTTP/1.1 read from one direction of a connection as it passes, never changed:
//! the head of each message, its body by length, by chunks or up to the close.
//! Anything that is not HTTP/1.1 (or an upgraded connection) stops the reading,
//! never the connection.

/// Longest head read; a longer one is not a request a model API takes.
const HEAD_MAX: usize = 64 * 1024;
/// Longest chunk-size or trailer line.
const LINE_MAX: usize = 4 * 1024;
const HEADERS_MAX: usize = 128;

/// A message's head.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Head {
    /// A request's method and target; empty in a response.
    pub method: String,
    pub path: String,
    /// A response's status; 0 in a request.
    pub status: u16,
    pub headers: Vec<(String, String)>,
}

impl Head {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

/// What a message is made of, in order.
#[derive(Debug, PartialEq, Eq)]
pub enum Part<'a> {
    Head(Head),
    Body(&'a [u8]),
    /// The message is whole.
    End,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Chunk {
    Size,
    Data(u64),
    DataEnd,
    Trailer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Head,
    Length(u64),
    Chunked(Chunk),
    UntilClose,
    /// Not HTTP/1.1 any more: nothing is read.
    Off,
}

/// How the answer to a request is framed, which only the request tells.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Asked {
    /// A HEAD: its answer has no body.
    Head,
    Other,
}

/// One direction's reader.
#[derive(Debug)]
pub struct Reader {
    response: bool,
    state: State,
    line: Vec<u8>,
}

impl Reader {
    pub fn requests() -> Self {
        Self {
            response: false,
            state: State::Head,
            line: Vec::new(),
        }
    }

    pub fn responses() -> Self {
        Self {
            response: true,
            state: State::Head,
            line: Vec::new(),
        }
    }

    pub fn off(&self) -> bool {
        self.state == State::Off
    }

    /// Stops reading (the connection was upgraded).
    pub fn stop(&mut self) {
        self.state = State::Off;
    }

    /// Reads `data`; `asked` says, for a response's head, what the oldest open
    /// request was.
    pub fn feed<'a>(
        &mut self,
        mut data: &'a [u8],
        asked: impl Fn() -> Asked,
        out: &mut impl FnMut(Part<'a>),
    ) {
        while !data.is_empty() {
            match self.state {
                State::Off => return,
                State::Head => {
                    let Some(rest) = self.head(data, &asked, out) else {
                        return;
                    };
                    data = rest;
                }
                State::Length(left) => {
                    let n = usize::try_from(left).unwrap_or(usize::MAX).min(data.len());
                    out(Part::Body(&data[..n]));
                    data = &data[n..];
                    let left = left - n as u64;
                    self.state = State::Length(left);
                    if left == 0 {
                        self.state = State::Head;
                        out(Part::End);
                    }
                }
                State::UntilClose => {
                    out(Part::Body(data));
                    return;
                }
                State::Chunked(c) => data = self.chunked(c, data, out),
            }
        }
    }

    /// The connection closed: a body that ran to the close is whole.
    pub fn close(&mut self, out: &mut impl FnMut(Part<'_>)) {
        if self.state == State::UntilClose {
            out(Part::End);
        }
        self.state = State::Off;
    }

    fn head<'a>(
        &mut self,
        data: &'a [u8],
        asked: &impl Fn() -> Asked,
        out: &mut impl FnMut(Part<'a>),
    ) -> Option<&'a [u8]> {
        let before = self.line.len();
        self.line.extend_from_slice(data);
        let Some(end) = self.line.windows(4).position(|w| w == b"\r\n\r\n") else {
            if self.line.len() > HEAD_MAX {
                self.state = State::Off;
            }
            return None;
        };
        let used = end + 4 - before;
        let mut headers = [httparse::EMPTY_HEADER; HEADERS_MAX];
        let head = if self.response {
            let mut r = httparse::Response::new(&mut headers);
            match r.parse(&self.line[..end + 4]) {
                Ok(httparse::Status::Complete(_)) => Head {
                    status: r.code.unwrap_or(0),
                    headers: pairs(r.headers),
                    ..Head::default()
                },
                _ => return self.give_up(),
            }
        } else {
            let mut r = httparse::Request::new(&mut headers);
            match r.parse(&self.line[..end + 4]) {
                Ok(httparse::Status::Complete(_)) => Head {
                    method: r.method.unwrap_or("").to_owned(),
                    path: r.path.unwrap_or("").to_owned(),
                    headers: pairs(r.headers),
                    ..Head::default()
                },
                _ => return self.give_up(),
            }
        };
        self.line.clear();
        self.state = self.framing(&head, asked);
        let none = self.state == State::Head;
        let interim = self.response && (100..200).contains(&head.status) && head.status != 101;
        if !interim {
            let upgraded = head.status == 101;
            out(Part::Head(head));
            if none || upgraded {
                out(Part::End);
            }
            if upgraded {
                self.state = State::Off;
            }
        }
        Some(&data[used..])
    }

    fn give_up<'a>(&mut self) -> Option<&'a [u8]> {
        self.state = State::Off;
        self.line = Vec::new();
        None
    }

    fn framing(&self, head: &Head, asked: &impl Fn() -> Asked) -> State {
        if self.response
            && (head.status < 200 || head.status == 204 || head.status == 304 || asked() == Asked::Head)
        {
            return State::Head;
        }
        let chunked = head
            .header("transfer-encoding")
            .is_some_and(|t| t.to_ascii_lowercase().contains("chunked"));
        if chunked {
            return State::Chunked(Chunk::Size);
        }
        match head.header("content-length").map(|l| l.trim().parse::<u64>()) {
            Some(Ok(0)) => State::Head,
            Some(Ok(n)) => State::Length(n),
            Some(Err(_)) => State::Off,
            None if self.response => State::UntilClose,
            None => State::Head,
        }
    }

    /// One line of a chunked body (size or trailer) from `data`, or none yet.
    fn take_line<'a>(&mut self, data: &'a [u8]) -> (Option<Vec<u8>>, &'a [u8]) {
        let Some(i) = data.iter().position(|b| *b == b'\n') else {
            self.line.extend_from_slice(data);
            if self.line.len() > LINE_MAX {
                self.state = State::Off;
            }
            return (None, &[]);
        };
        self.line.extend_from_slice(&data[..i]);
        let mut line = std::mem::take(&mut self.line);
        if line.last() == Some(&b'\r') {
            line.pop();
        }
        (Some(line), &data[i + 1..])
    }

    fn chunked<'a>(&mut self, c: Chunk, data: &'a [u8], out: &mut impl FnMut(Part<'a>)) -> &'a [u8] {
        match c {
            Chunk::Size => {
                let (line, rest) = self.take_line(data);
                if let Some(line) = line {
                    let text = String::from_utf8_lossy(&line);
                    let hex = text.split(';').next().unwrap_or("").trim();
                    self.state = match u64::from_str_radix(hex, 16) {
                        Ok(0) => State::Chunked(Chunk::Trailer),
                        Ok(n) => State::Chunked(Chunk::Data(n)),
                        Err(_) => State::Off,
                    };
                }
                rest
            }
            Chunk::Data(left) => {
                let n = usize::try_from(left).unwrap_or(usize::MAX).min(data.len());
                out(Part::Body(&data[..n]));
                let left = left - n as u64;
                self.state = State::Chunked(if left == 0 {
                    Chunk::DataEnd
                } else {
                    Chunk::Data(left)
                });
                &data[n..]
            }
            Chunk::DataEnd => {
                let (line, rest) = self.take_line(data);
                if line.is_some() {
                    self.state = State::Chunked(Chunk::Size);
                }
                rest
            }
            Chunk::Trailer => {
                let (line, rest) = self.take_line(data);
                if line.is_some_and(|l| l.is_empty()) {
                    self.state = State::Head;
                    out(Part::End);
                }
                rest
            }
        }
    }
}

fn pairs(h: &[httparse::Header<'_>]) -> Vec<(String, String)> {
    h.iter()
        .map(|h| (h.name.to_owned(), String::from_utf8_lossy(h.value).into_owned()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(r: &mut Reader, pieces: &[&[u8]], asked: Asked) -> Vec<String> {
        let mut seen = Vec::new();
        for p in pieces {
            r.feed(p, || asked, &mut |part| {
                seen.push(match part {
                    Part::Head(h) => format!("head {} {} {}", h.method, h.path, h.status),
                    Part::Body(b) => format!("body {}", String::from_utf8_lossy(b)),
                    Part::End => "end".to_owned(),
                });
            });
        }
        seen
    }

    #[test]
    fn requests_by_length_are_read_across_pieces_and_kept_alive() {
        let mut r = Reader::requests();
        let seen = read(
            &mut r,
            &[
                b"POST /v1/messages HTTP/1.1\r\nContent-Le",
                b"ngth: 5\r\n\r\nhel",
                b"loGET /x HTTP/1.1\r\n\r\n",
            ],
            Asked::Other,
        );
        assert_eq!(
            seen,
            [
                "head POST /v1/messages 0",
                "body hel",
                "body lo",
                "end",
                "head GET /x 0",
                "end"
            ]
        );
    }

    #[test]
    fn chunked_answers_end_at_the_last_chunk_and_interim_ones_are_skipped() {
        let mut r = Reader::responses();
        let seen = read(
            &mut r,
            &[
                b"HTTP/1.1 100 Continue\r\n\r\nHTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nab",
                b"c\r\n2;x=1\r\nde\r\n0\r\n\r\n",
            ],
            Asked::Other,
        );
        assert_eq!(seen, ["head   200", "body ab", "body c", "body de", "end"]);
    }

    #[test]
    fn an_answer_to_head_has_no_body_and_an_upgrade_stops_reading() {
        let mut r = Reader::responses();
        let seen = read(
            &mut r,
            &[b"HTTP/1.1 200 OK\r\nContent-Length: 9\r\n\r\n"],
            Asked::Head,
        );
        assert_eq!(seen, ["head   200", "end"]);
        let seen = read(
            &mut r,
            &[b"HTTP/1.1 101 Switching\r\n\r\n\x81\x05hello"],
            Asked::Other,
        );
        assert_eq!(seen, ["head   101", "end"]);
        assert!(r.off());
    }

    #[test]
    fn a_body_to_the_close_ends_with_it_and_garbage_stops_reading() {
        let mut r = Reader::responses();
        let mut seen = read(&mut r, &[b"HTTP/1.1 200 OK\r\n\r\ndata"], Asked::Other);
        r.close(&mut |p| seen.push(format!("{p:?}")));
        assert_eq!(seen, ["head   200", "body data", "End"]);
        let mut r = Reader::requests();
        assert!(read(&mut r, &[b"\x16\x03\x01garbage\r\n\r\n"], Asked::Other).is_empty());
        assert!(r.off());
    }
}
