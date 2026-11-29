//! One connection, in either dialect: an HTTP request from the page, or the one
//! JSON line the tooling and the menu process send.

use super::*;

/// Largest HTTP request accepted, headers and body together.
pub const MAX_HTTP_BYTES: usize = 8 * 1024 * 1024;

/// Largest header block accepted, and the most header lines in it.
///
/// The body budget alone is not enough: every header line becomes two `String`s
/// before any authentication, so an 8 MiB block of `a:b` lines would be tens of
/// megabytes of allocation per connection. A page or the tooling sends a dozen
/// short headers.
pub const MAX_HEADER_BYTES: usize = 64 * 1024;

pub const MAX_HEADER_LINES: usize = 64;

/// Read one newline-terminated line, giving up after `budget` of wall clock.
///
/// A per-read socket timeout does not bound a peer that drips one byte at a
/// time; a separate reader thread with a receive timeout does, and the request
/// size stays capped by `max`.
pub fn read_line_within(stream: &TcpStream, max: u64, budget: Duration) -> Result<String, String> {
    use std::io::Read as _;
    let reader = stream
        .try_clone()
        .map_err(|e| format!("cannot read request: {e}"))?;
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        let mut line = String::new();
        let result = BufReader::new(reader)
            .take(max)
            .read_line(&mut line)
            .map(|_| line);
        let _ = sender.send(result);
    });
    match receiver.recv_timeout(budget) {
        Ok(Ok(line)) => Ok(line),
        Ok(Err(e)) => Err(format!("cannot read request: {e}")),
        Err(_) => {
            // Shut the read half down so the detached reader cannot stay
            // blocked (holding its clone and its stack) after this handler has
            // given up. Without this a peer can exceed the connection cap by
            // dripping slowly.
            let _ = stream.shutdown(std::net::Shutdown::Read);
            Err(format!("request not received within {budget:?}"))
        }
    }
}

pub fn handle_connection(
    mut stream: TcpStream,
    bound: &str,
    token: &str,
    tickets: &Arc<Mutex<BTreeMap<String, (Instant, Ticket)>>>,
    scoped: &Arc<Mutex<BTreeMap<String, u64>>>,
    proxy: crate::events::Shared,
) -> std::io::Result<()> {
    // The first read is the one an idle or stalling peer controls: it gets the
    // request budget, not the per-read socket timeout, so a socket that says
    // nothing gives its slot back quickly.
    let _ = stream.set_read_timeout(Some(REQUEST_BUDGET));
    let _ = stream.set_write_timeout(Some(IO_TIMEOUT));
    // A browser (or a webview loading the configuration page) speaks HTTP; the
    // tooling and the tests speak one JSON line. The first bytes decide which.
    let mut peek = [0u8; 4];
    let read = stream.peek(&mut peek)?;
    if read >= 3 && (&peek[..3] == b"GET" || (&peek[..4] == b"POST")) {
        return handle_http(stream, bound, token, tickets, scoped, proxy);
    }
    let line = match read_line_within(&stream, MAX_REQUEST_BYTES + 1, REQUEST_BUDGET) {
        Ok(line) => line,
        Err(message) => {
            let mut body = serde_json::to_vec(&ControlResponse::Error { message })
                .unwrap_or_else(|_| b"{\"type\":\"error\",\"message\":\"bad request\"}".to_vec());
            body.push(b'\n');
            stream.write_all(&body)?;
            stream.flush()?;
            return Ok(());
        }
    };
    let read = line.len() as u64;
    let wire_request = serde_json::from_str::<WireRequest>(&line);
    if matches!(
        &wire_request,
        Ok(wire) if matches!(wire.request, ControlRequest::PickFile | ControlRequest::PickDirectory)
    ) {
        let _ = stream.set_read_timeout(None);
        let _ = stream.set_write_timeout(Some(PICKER_TIMEOUT));
    }
    let response = if read > MAX_REQUEST_BYTES {
        ControlResponse::Error {
            message: format!("request larger than {MAX_REQUEST_BYTES} bytes"),
        }
    } else {
        match wire_request {
            Ok(wire) if tokens_match(token, &wire.token) => dispatch(&proxy, wire.request),
            Ok(_) => ControlResponse::Error {
                message: "invalid token".to_string(),
            },
            Err(e) => ControlResponse::Error {
                message: format!("invalid request: {e}"),
            },
        }
    };
    let mut body = encoded_response(response);
    body.push(b'\n');
    stream.write_all(&body)?;
    stream.flush()
}

/// Encode a response once, and let a snapshot that would not fit the client's
/// read limit become a plain error instead of unparseable, truncated JSON.
///
/// The measurement is the encoding: a snapshot is tens of megabytes, and
/// serialising it twice cost that twice on every settings-page poll.
pub fn encoded_response(response: ControlResponse) -> Vec<u8> {
    let encoded = match serde_json::to_vec(&response) {
        Ok(encoded) => encoded,
        Err(e) => {
            return format!("{{\"type\":\"error\",\"message\":\"cannot encode response: {e}\"}}")
                .into_bytes()
        }
    };
    if matches!(response, ControlResponse::Snapshot { .. })
        && encoded.len() as u64 + 1024 >= MAX_RESPONSE_BYTES
    {
        let message = format!(
            "snapshot is {} bytes, more than the {MAX_RESPONSE_BYTES}-byte limit; reduce plugin output",
            encoded.len()
        );
        return serde_json::to_vec(&ControlResponse::Error { message }).unwrap_or_default();
    }
    encoded
}

/// Serve the configuration page and its protocol over HTTP.
///
/// The page is the document a `wry` window embeds; nothing else loads it
/// opens it, so it is served here rather than injected into a webview: one
/// carrier, one set of requests.
pub fn handle_http(
    mut stream: TcpStream,
    bound: &str,
    token: &str,
    tickets: &Arc<Mutex<BTreeMap<String, (Instant, Ticket)>>>,
    scoped: &Arc<Mutex<BTreeMap<String, u64>>>,
    proxy: crate::events::Shared,
) -> std::io::Result<()> {
    let request = match read_http_request(&mut stream, |presented| {
        tokens_match(presented, token)
            || scoped
                .lock()
                .map(|scoped| scoped.contains_key(presented))
                .unwrap_or(false)
    }) {
        Ok(request) => request,
        Err(message) => return write_http(&mut stream, 400, "text/plain", message.as_bytes()),
    };
    // A page served on loopback can be reached by any local process and by a
    // rebinding DNS name: both the Host header and the token are checked.
    if !host_allowed(&request.host, bound) {
        return write_http(&mut stream, 403, "text/plain", b"host not allowed");
    }
    let (path, query) = request
        .path
        .split_once('?')
        .map_or((request.path.as_str(), ""), |(path, query)| (path, query));
    // A malformed escape in the query is refused before it can name anything:
    // the page writes these URLs, so a bad one is a bug worth an answer.
    let parameter = |wanted: &str| -> Result<Option<String>, String> {
        for (key, value) in query.split('&').filter_map(|pair| pair.split_once('=')) {
            if key == wanted {
                return crate::webview::percent_decode(value).map(Some);
            }
        }
        Ok(None)
    };
    let decode = |name: &str| match parameter(name) {
        Ok(value) => Ok(value),
        Err(e) => Err(format!("{name}: {e}")),
    };
    let ticket = match decode("ticket") {
        Ok(ticket) => ticket,
        Err(e) => return write_http(&mut stream, 400, "text/plain", e.as_bytes()),
    };
    let header_token = request
        .headers
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("x-trayscripter-token"))
        .map(|(_, value)| value.clone());
    // The page's modules come from one list, so a module the script imports is
    // one the server knows how to serve.
    if request.method == "GET" {
        if let Some((_, source)) = crate::settings::PAGE_MODULES
            .iter()
            .find(|(route, _)| *route == path)
        {
            return write_http(
                &mut stream,
                200,
                "text/javascript; charset=utf-8",
                source.as_bytes(),
            );
        }
    }
    match (request.method.as_str(), path) {
        ("GET", "/settings" | "/settings/" | "/") => {
            // One ticket, one page. The token goes into that document and
            // nowhere else: no cookie to be sent by another origin, and no
            // secret in a URL that a process or a browser history can keep.
            let Some(ticket) = ticket else {
                return write_http(&mut stream, 401, "text/plain", b"invalid or used ticket");
            };
            if redeem_ticket(tickets, &ticket, TicketRoute::Settings).is_none() {
                return write_http(&mut stream, 401, "text/plain", b"invalid or used ticket");
            }
            let page = crate::settings::page_with_token(token);
            write_http(
                &mut stream,
                200,
                "text/html; charset=utf-8",
                page.as_bytes(),
            )
        }
        // The browser fallback for a prompt: the page carries a token that can
        // answer this one confirmation and ask about a name, and nothing else.
        // The route does not consult the application, so a prompt that has
        // since gone serves a page whose first request says so.
        ("GET", "/confirm" | "/confirm/") => {
            let Some(ticket) = ticket else {
                return write_http(&mut stream, 401, "text/plain", b"invalid or used ticket");
            };
            let Some(Ticket::Confirm(id)) = redeem_ticket(tickets, &ticket, TicketRoute::Confirm)
            else {
                return write_http(&mut stream, 401, "text/plain", b"invalid or used ticket");
            };
            let Ok(value) = new_token() else {
                return write_http(
                    &mut stream,
                    500,
                    "text/plain",
                    b"cannot mint a page token: no randomness available",
                );
            };
            if let Ok(mut scoped) = scoped.lock() {
                scoped.insert(value.clone(), id);
            }
            let page = crate::settings::page_with_token(&value);
            write_http(
                &mut stream,
                200,
                "text/html; charset=utf-8",
                page.as_bytes(),
            )
        }
        ("GET", "/settings.css") => write_http(
            &mut stream,
            200,
            "text/css; charset=utf-8",
            crate::settings::CSS.as_bytes(),
        ),
        ("GET", "/settings.js") => write_http(
            &mut stream,
            200,
            "text/javascript; charset=utf-8",
            crate::settings::JS.as_bytes(),
        ),
        ("POST", "/rpc") => {
            // The credential is checked before the body is parsed: an
            // unauthenticated peer must not be able to spend the tray's CPU on
            // JSON, nor learn from a 400 whether the body was acceptable.
            let Some(provided) = header_token else {
                return write_http(
                    &mut stream,
                    401,
                    "application/json",
                    b"{\"type\":\"error\",\"message\":\"invalid token\"}",
                );
            };
            let Some(scope) = scope_of(token, scoped, &provided) else {
                return write_http(
                    &mut stream,
                    401,
                    "application/json",
                    b"{\"type\":\"error\",\"message\":\"invalid token\"}",
                );
            };
            let request: ControlRequest = match serde_json::from_slice(&request.body) {
                Ok(request) => request,
                Err(e) => {
                    let body =
                        format!("{{\"type\":\"error\",\"message\":\"invalid request: {e}\"}}");
                    return write_http(&mut stream, 400, "application/json", body.as_bytes());
                }
            };
            if !scope_allows(scope, &request) {
                return write_http(
                    &mut stream,
                    401,
                    "application/json",
                    b"{\"type\":\"error\",\"message\":\"invalid token\"}",
                );
            }
            // A chooser waits on the reader, and so does its reply.
            if matches!(
                request,
                ControlRequest::PickFile | ControlRequest::PickDirectory
            ) {
                let _ = stream.set_write_timeout(Some(PICKER_TIMEOUT));
            }
            let body = encoded_response(dispatch(&proxy, request));
            write_http(&mut stream, 200, "application/json", &body)
        }
        _ => write_http(&mut stream, 404, "text/plain", b"not found"),
    }
}

/// One parsed HTTP request, limited to what the page sends.
pub struct HttpRequest {
    pub method: String,
    pub path: String,
    pub host: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

pub fn read_http_request(
    stream: &mut TcpStream,
    may_send_body: impl Fn(&str) -> bool,
) -> Result<HttpRequest, String> {
    // One budget for the whole request, not per `read`: a peer that drips a byte
    // every few seconds would otherwise hold a connection slot forever. The
    // socket's own timeout only bounds each syscall.
    let deadline = Instant::now() + REQUEST_BUDGET;
    let mut raw = Vec::new();
    let mut chunk = [0u8; 4096];
    let mut end = None;
    while raw.len() < MAX_HTTP_BYTES {
        if Instant::now() >= deadline {
            return Err("request took too long".to_string());
        }
        let read = stream.read(&mut chunk).map_err(|e| e.to_string())?;
        if read == 0 {
            break;
        }
        let searched = raw.len().saturating_sub(3);
        raw.extend_from_slice(&chunk[..read]);
        // Only the new bytes are searched (minus the three that could straddle
        // the boundary): rescanning everything after each read was quadratic.
        if let Some(position) = find_blank_line(&raw[searched..]) {
            end = Some(searched + position);
            break;
        }
        // The budget is checked while reading, not after a header block is
        // found: a peer that never sends the blank line used to grow this buffer
        // to the whole request allowance.
        if raw.len() > MAX_HEADER_BYTES {
            return Err(format!(
                "request headers exceeded the {MAX_HEADER_BYTES}-byte budget; refused"
            ));
        }
    }
    let head_end = end.ok_or_else(|| "incomplete request".to_string())?;
    if head_end > MAX_HEADER_BYTES {
        return Err(format!(
            "request headers of {head_end} bytes are larger than the {MAX_HEADER_BYTES}-byte budget"
        ));
    }
    let head = String::from_utf8_lossy(&raw[..head_end]).into_owned();
    let mut lines = head.split("\r\n");
    let mut start = lines
        .next()
        .ok_or_else(|| "no request line".to_string())?
        .split(' ');
    let method = start.next().unwrap_or_default().to_string();
    let path = start.next().unwrap_or_default().to_string();
    let mut headers: Vec<(String, String)> = Vec::new();
    let mut length = 0usize;
    for line in lines {
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        if headers.len() >= MAX_HEADER_LINES {
            return Err(format!(
                "more than {MAX_HEADER_LINES} request headers; refused"
            ));
        }
        let name = name.trim().to_string();
        let value = value.trim().to_string();
        if name.eq_ignore_ascii_case("content-length") {
            length = value.parse().unwrap_or(0);
        }
        headers.push((name, value));
    }
    let host = headers
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("host"))
        .map(|(_, value)| value.clone())
        .unwrap_or_default();
    // A body is read only from a caller that already holds a credential: an
    // unauthenticated peer may not make the tray buffer anything, however small
    // each request is, because a slot is cheap and a megabyte is not.
    if length > 0 {
        let presented = headers
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case("x-trayscripter-token"))
            .map(|(_, value)| value.as_str())
            .unwrap_or_default();
        if !may_send_body(presented) {
            return Err("a request body needs a valid token; refused".to_string());
        }
    }
    // The body is bounded before a byte of it is read: `length` is whatever the
    // peer claimed, and this runs before the Host and token checks, so an
    // unauthenticated peer must not be able to make the tray allocate.
    let budget = MAX_HTTP_BYTES.saturating_sub(head_end);
    if length > budget {
        return Err(format!(
            "request body of {length} bytes is larger than the {budget}-byte budget"
        ));
    }
    let mut body = raw[head_end..].to_vec();
    while body.len() < length {
        if Instant::now() >= deadline {
            return Err("request body took too long".to_string());
        }
        let read = stream.read(&mut chunk).map_err(|e| e.to_string())?;
        if read == 0 {
            break;
        }
        let room = budget.saturating_sub(body.len());
        body.extend_from_slice(&chunk[..read.min(room)]);
        if room == 0 {
            break;
        }
    }
    body.truncate(length);
    Ok(HttpRequest {
        method,
        path,
        host,
        headers,
        body,
    })
}

/// Offset just past the blank line that ends the headers.
pub fn find_blank_line(raw: &[u8]) -> Option<usize> {
    raw.windows(4)
        .position(|window| window == b"\r\n\r\n")
        .map(|position| position + 4)
}

/// True for the loopback names the server can legitimately be reached under.
pub fn host_allowed(host: &str, bound: &str) -> bool {
    host == bound || host == format!("localhost:{}", bound.rsplit(':').next().unwrap_or_default())
}

pub fn write_http(
    stream: &mut TcpStream,
    status: u16,
    content_type: &str,
    body: &[u8],
) -> std::io::Result<()> {
    let reason = match status {
        200 => "OK",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        500 => "Internal Server Error",
        _ => "Error",
    };
    let head = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {content_type}\r\n\
         Content-Length: {}\r\nCache-Control: no-store\r\n\
         X-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\n\
         Content-Security-Policy: default-src 'none'; style-src 'self'; script-src 'self'; \
         img-src 'self' data: blob:; connect-src 'self'; form-action 'none'; \
         frame-ancestors 'none'; base-uri 'none'\r\n\
         Connection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()
}
