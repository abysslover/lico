use super::*;

/// A connection whose reads are interrupted between its parts, as those of a process that was stopped and went on: `None` is such a read.
struct Halting(Vec<Option<&'static [u8]>>);

impl Read for Halting {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.0.is_empty() {
            return Ok(0);
        }
        match self.0.remove(0) {
            None => Err(ErrorKind::Interrupted.into()),
            Some(part) => {
                buf[..part.len()].copy_from_slice(part);
                Ok(part.len())
            }
        }
    }
}

#[test]
fn a_request_whose_reads_are_interrupted_is_read_whole_and_one_that_ends_early_is_still_refused() {
    let mut stream = Halting(vec![None, Some(b"POST /v1/x?a=1 HTTP/1.1\r\nHost: 127."), None, None, Some(b"0.0.1:9\r\nContent-Length: 6\r\n\r\nab"), None, Some(b"cd"), None, Some(b"ef")]);
    let head = read_head(&mut stream).ok().expect("the head, across the interruptions");
    let request = read_body(&mut stream, head, 64).ok().expect("the body, across the interruptions");
    assert_eq!((request.method.as_str(), request.path.as_str(), request.query.as_str(), request.body.as_slice()), ("POST", "/v1/x", "a=1", &b"abcdef"[..]));
    assert_eq!(header(&request, "host"), Some("127.0.0.1:9"));
    // an end is still an end, in the head and in the body
    assert_eq!(read_head(&mut Halting(vec![Some(b"GET / HTTP/1.1\r\n"), None])).err(), Some(400));
    let mut short = Halting(vec![Some(b"POST / HTTP/1.1\r\nContent-Length: 4\r\n\r\nab"), None]);
    let head = read_head(&mut short).ok().expect("a whole head");
    assert_eq!(read_body(&mut short, head, 64).err(), Some(400));
}

#[test]
fn what_a_refused_client_still_sends_is_read_past_an_interruption_and_the_reading_ends() {
    let mut rest = Halting(vec![Some(b"x"), None, Some(b"y"), None]);
    read_past(&mut rest);
    assert!(rest.0.is_empty(), "everything the client sent was read, {} parts were left", rest.0.len());
    let mut endless = Halting(vec![None; 40]);
    read_past(&mut endless);
    assert_eq!(endless.0.len(), 24, "16 reads at the most, whatever they say");
}
