use std::io::{self, BufRead, Read, Write};

use crate::wire_response::WireResponse;

const CONTENT_LENGTH: &str = "content-length";
const TRANSFER_ENCODING: &str = "transfer-encoding";
/// The largest request head and body the fake server reads; no case comes near it.
const LARGEST_HEAD: u64 = 64 * 1024;
const LARGEST_BODY: u64 = 8 * 1024 * 1024;
/// The statuses that never carry a body.
const BODYLESS_STATUSES: [u16; 2] = [204, 304];

/// One HTTP/1.1 request, header names in lower case.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct HttpRequest {
    pub(crate) method: String,
    /// The path as sent, with its query.
    pub(crate) target: String,
    pub(crate) headers: Vec<(String, String)>,
    pub(crate) body: Vec<u8>,
}

impl HttpRequest {
    /// The values of the header `name`, joined as HTTP joins repeated headers.
    pub(crate) fn header(&self, name: &str) -> Option<String> {
        let values: Vec<&str> = self
            .headers
            .iter()
            .filter(|(header, _)| header == name)
            .map(|(_, value)| value.as_str())
            .collect();

        (!values.is_empty()).then(|| values.join(", "))
    }

    /// The request on `reader`, `None` when the connection closed without sending anything.
    ///
    /// # Errors
    ///
    /// The bytes are no request the server reads, and why.
    pub(crate) fn read_from(reader: &mut impl BufRead) -> Result<Option<Self>, String> {
        let mut head = reader.take(LARGEST_HEAD);
        let Some(request_line) = read_line(&mut head)? else {
            return Ok(None);
        };
        let mut words = request_line.split(' ');
        let (Some(method), Some(target), Some(version), None) =
            (words.next(), words.next(), words.next(), words.next())
        else {
            return Err(format!("'{request_line}' is no request line"));
        };

        if !version.starts_with("HTTP/1.") {
            return Err(format!("the server reads HTTP/1.1, not '{version}'"));
        }

        let headers = read_headers(&mut head)?;
        let mut request = Self {
            method: method.to_owned(),
            target: target.to_owned(),
            headers,
            body: Vec::new(),
        };

        request.body = request.read_body(head.into_inner())?;

        Ok(Some(request))
    }

    fn read_body(&self, reader: &mut impl BufRead) -> Result<Vec<u8>, String> {
        if let Some(encoding) = self.header(TRANSFER_ENCODING) {
            return Err(format!(
                "the server reads a body by its content-length, not a '{encoding}' transfer"
            ));
        }

        let Some(length) = self.header(CONTENT_LENGTH) else {
            return Ok(Vec::new());
        };
        let length: u64 = length
            .parse()
            .ok()
            .filter(|length| *length <= LARGEST_BODY)
            .ok_or_else(|| format!("'{length}' is no content-length the server reads"))?;
        let mut body = Vec::new();

        reader
            .take(length)
            .read_to_end(&mut body)
            .map_err(|error| format!("the body cannot be read: {error}"))?;

        if u64::try_from(body.len()).ok() != Some(length) {
            return Err("the body is shorter than its content-length".to_owned());
        }

        Ok(body)
    }
}

/// The next head line without its line break, `None` at the end of the stream.
fn read_line(reader: &mut impl BufRead) -> Result<Option<String>, String> {
    let mut line = String::new();
    let read = reader
        .read_line(&mut line)
        .map_err(|error| format!("the request head cannot be read: {error}"))?;

    if read == 0 {
        return Ok(None);
    }

    let Some(line) = line.strip_suffix('\n') else {
        return Err("the request head is cut or too long".to_owned());
    };

    Ok(Some(line.strip_suffix('\r').unwrap_or(line).to_owned()))
}

fn read_headers(reader: &mut impl BufRead) -> Result<Vec<(String, String)>, String> {
    let mut headers = Vec::new();

    loop {
        let line = read_line(reader)?.ok_or("the request head has no end")?;

        if line.is_empty() {
            return Ok(headers);
        }

        let (name, value) = line
            .split_once(':')
            .ok_or_else(|| format!("'{line}' is no header"))?;

        headers.push((name.to_ascii_lowercase(), value.trim().to_owned()));
    }
}

/// Writes `response` and asks the client to close the connection.
pub(crate) fn write_response(writer: &mut impl Write, response: &WireResponse) -> io::Result<()> {
    write!(writer, "HTTP/1.1 {} seampact\r\n", response.status)?;

    for (name, value) in &response.headers {
        write!(writer, "{name}: {value}\r\n")?;
    }

    let has_body = !BODYLESS_STATUSES.contains(&response.status);

    if has_body {
        write!(writer, "{CONTENT_LENGTH}: {}\r\n", response.body.len())?;
    }

    writer.write_all(b"connection: close\r\n\r\n")?;

    if has_body {
        writer.write_all(&response.body)?;
    }

    writer.flush()
}
