use std::io::{ErrorKind, Read, Write};

use crate::error::IpcError;

/// The largest message either side will send or accept: 4 MiB.
pub const MAX_MESSAGE: usize = 4 * 1024 * 1024;

/// Write one frame: a 4-byte big-endian length, then the payload.
pub fn write_frame<W: Write>(w: &mut W, payload: &[u8]) -> Result<(), IpcError> {
    if payload.len() > MAX_MESSAGE {
        return Err(IpcError::TooLarge(payload.len()));
    }
    w.write_all(&(payload.len() as u32).to_be_bytes()).map_err(map_io)?;
    w.write_all(payload).map_err(map_io)?;
    w.flush().map_err(map_io)
}

/// Read one frame. A length over the limit is refused before any of the body is read, so
/// a hostile peer cannot make the reader allocate gigabytes.
pub fn read_frame<R: Read>(r: &mut R) -> Result<Vec<u8>, IpcError> {
    let mut len = [0u8; 4];
    r.read_exact(&mut len).map_err(map_io)?;
    let len = u32::from_be_bytes(len) as usize;
    if len > MAX_MESSAGE {
        return Err(IpcError::TooLarge(len));
    }
    let mut buf = vec![0u8; len];
    r.read_exact(&mut buf).map_err(map_io)?;
    Ok(buf)
}

fn map_io(e: std::io::Error) -> IpcError {
    match e.kind() {
        ErrorKind::UnexpectedEof | ErrorKind::BrokenPipe | ErrorKind::ConnectionReset => IpcError::Closed,
        ErrorKind::WouldBlock | ErrorKind::TimedOut => IpcError::Timeout,
        _ => IpcError::Io(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_empty_frames() {
        let mut buf = Vec::new();
        write_frame(&mut buf, b"hello").unwrap();
        write_frame(&mut buf, b"").unwrap();
        let mut r = &buf[..];
        assert_eq!(read_frame(&mut r).unwrap(), b"hello");
        assert_eq!(read_frame(&mut r).unwrap(), b"");
        assert!(matches!(read_frame(&mut r), Err(IpcError::Closed)));
    }

    #[test]
    fn oversized_frames_are_refused_on_both_sides_without_reading_the_body() {
        assert!(matches!(write_frame(&mut Vec::new(), &vec![0u8; MAX_MESSAGE + 1]), Err(IpcError::TooLarge(_))));
        write_frame(&mut Vec::new(), &vec![0u8; MAX_MESSAGE]).unwrap();
        // A header claiming 4 GiB with no body: refused from the header alone.
        let mut r = &u32::MAX.to_be_bytes()[..];
        assert!(matches!(read_frame(&mut r), Err(IpcError::TooLarge(n)) if n == u32::MAX as usize));
    }

    #[test]
    fn a_truncated_body_is_a_closed_connection() {
        let mut buf = Vec::new();
        write_frame(&mut buf, b"0123456789").unwrap();
        buf.truncate(8);
        assert!(matches!(read_frame(&mut &buf[..]), Err(IpcError::Closed)));
    }
}
