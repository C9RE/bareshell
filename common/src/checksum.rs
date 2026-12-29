//! SHA-256 checksums.
use sha2::{Digest, Sha256};

/// Lower-case hex SHA-256 of `data`.
pub fn sha256_hex(data: &[u8]) -> String {
    Sha256::digest(data).iter().map(|x| format!("{x:02x}")).collect()
}

/// Lower-case hex SHA-256 of everything `r` gives, read in pieces so that a large file never sits in memory. `go_on` gets
/// the bytes read so far after each piece; None when it said stop.
pub fn sha256_read(r: &mut impl std::io::Read, mut go_on: impl FnMut(u64) -> bool) -> std::io::Result<Option<String>> {
    let (mut sha, mut buf, mut read) = (Sha256::new(), vec![0u8; 1 << 20], 0u64);
    loop {
        let n = r.read(&mut buf)?;
        if n == 0 { break; }
        sha.update(&buf[..n]);
        read += n as u64;
        if !go_on(read) { return Ok(None); }
    }
    Ok(Some(sha.finalize().iter().map(|x| format!("{x:02x}")).collect()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_read_in_pieces_has_the_checksum_of_the_whole() {
        assert_eq!(sha256_read(&mut &b"abc"[..], |_| true).unwrap().unwrap(), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_eq!(sha256_read(&mut &b""[..], |_| true).unwrap().unwrap(), sha256_hex(b""));
        let big: Vec<u8> = (0..(2 << 20) + 7).map(|i| (i % 251) as u8).collect();
        let mut seen = vec![];
        assert_eq!(sha256_read(&mut &big[..], |n| { seen.push(n); true }).unwrap().unwrap(), sha256_hex(&big));
        assert_eq!(seen, [1 << 20, 2 << 20, (2 << 20) + 7]);
    }

    #[test]
    fn a_checksum_stops_when_asked() {
        let mut calls = 0;
        assert_eq!(sha256_read(&mut std::io::repeat(0), |_| { calls += 1; calls < 3 }).unwrap(), None);
        assert_eq!(calls, 3);
    }
}
