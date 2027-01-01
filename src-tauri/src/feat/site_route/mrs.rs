use std::{io::Read, net::IpAddr};

const LIMIT: u64 = 16 * 1024 * 1024;

pub(super) fn matches(reader: impl Read, host: &str, ip: Option<IpAddr>, count: u32) -> Option<bool> {
    let mut decoder = zstd::Decoder::new(reader.take(LIMIT)).ok()?;
    decoder.window_log_max(24).ok()?;
    let mut bytes = Vec::new();
    decoder.take(LIMIT + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() as u64 > LIMIT {
        return None;
    }
    parse(&bytes, host, ip, count)
}

fn number(data: &mut &[u8]) -> Option<usize> {
    usize::try_from(u64::from_be_bytes(*data.split_off(..8)?.first_chunk::<8>()?)).ok()
}

fn block<'a>(data: &mut &'a [u8], size: usize) -> Option<&'a [u8]> {
    let len = number(data)?.checked_mul(size)?;
    data.split_off(..len)
}

fn parse(mut data: &[u8], host: &str, ip: Option<IpAddr>, count: u32) -> Option<bool> {
    if data.split_off(..4)? != b"MRS\x01"
        || *data.split_off_first()? != u8::from(ip.is_some())
        || number(&mut data)? != count as usize
    {
        return None;
    }
    block(&mut data, 1)?;
    if *data.split_off_first()? != 1 {
        return None;
    }
    if let Some(ip) = ip {
        let address = match ip {
            IpAddr::V4(v) => v.to_ipv6_mapped(),
            IpAddr::V6(v) => v,
        }
        .octets();
        let ranges = block(&mut data, 32)?;
        return Some(
            ranges
                .as_chunks::<32>()
                .0
                .iter()
                .any(|r| r[..16] <= address[..] && address[..] <= r[16..]),
        );
    }
    let leaves = block(&mut data, 8)?;
    let edges = block(&mut data, 8)?;
    let labels = block(&mut data, 1)?;
    let key: Vec<_> = host.bytes().rev().collect();
    let mut pending = std::collections::VecDeque::from([(0, 0)]);
    let mut node = 0;
    let mut edge = 0;
    let mut label = 0;
    while let Some((target, pos)) = pending.pop_front() {
        if pos == key.len() && bit(leaves, target)? {
            return Some(true);
        }
        while node <= target {
            while !bit(edges, edge)? {
                let ch = *labels.get(label)?;
                label += 1;
                edge += 1;
                if node != target || pos == key.len() {
                    continue;
                }
                match ch {
                    b'+' if bit(leaves, label)? => return Some(true),
                    b'*' => {
                        let end = key[pos..]
                            .iter()
                            .position(|c| *c == b'.')
                            .map_or(key.len(), |n| pos + n);
                        pending.push_back((label, end));
                    }
                    _ if key[pos] == ch => pending.push_back((label, pos + 1)),
                    _ => {}
                }
            }
            edge += 1;
            node += 1;
        }
    }
    Some(false)
}

fn bit(data: &[u8], index: usize) -> Option<bool> {
    Some(data.get(index / 64 * 8 + 7 - index % 64 / 8)? & (1 << (index % 8)) != 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn header(behavior: u8) -> Vec<u8> {
        let mut buf = b"MRS\x01".to_vec();
        buf.push(behavior);
        buf.extend(1u64.to_be_bytes());
        buf.extend(0u64.to_be_bytes());
        buf.push(1);
        buf
    }

    #[test]
    fn compressed_domain_suffix_and_truncated_cache() -> std::io::Result<()> {
        let mut buf = header(0);
        for n in [1u64, 0b1010, 1, 0b1101010, 3] {
            buf.extend(n.to_be_bytes())
        }
        buf.extend(b"x.+");
        let compressed = zstd::encode_all(&buf[..], 1)?;
        for (host, hit) in [("x", true), ("a.b.x", true), ("ax", false), ("y", false)] {
            assert_eq!(matches(&compressed[..], host, None, 1), Some(hit));
        }
        assert_eq!(matches(&compressed[..], "x", None, 2), None);
        for i in 0..buf.len() {
            assert_eq!(parse(&buf[..i], "x", None, 1), None)
        }
        Ok(())
    }

    #[test]
    fn ipv4_mapped_range_is_inclusive() {
        let mut buf = header(1);
        buf.extend(1u64.to_be_bytes());
        for last in [1, 3] {
            buf.extend(std::net::Ipv4Addr::new(192, 0, 2, last).to_ipv6_mapped().octets())
        }
        for last in 0..5 {
            let ip = IpAddr::from([192, 0, 2, last]);
            assert_eq!(parse(&buf, "", Some(ip), 1), Some((1..=3).contains(&last)));
        }
    }
}
