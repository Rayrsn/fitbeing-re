//! Zero-alloc decimal formatting helpers for `#![no_std]` watch UI strings.

pub fn fmt_u32(mut n: u32, buf: &mut [u8; 10]) -> &[u8] {
    if n == 0 {
        buf[9] = b'0';
        return &buf[9..];
    }
    let mut i = 10usize;
    while n > 0 && i > 0 {
        i -= 1;
        buf[i] = b'0' + (n % 10) as u8;
        n /= 10;
    }
    &buf[i..]
}

pub fn fmt_2d(v: u8, out: &mut [u8; 2]) {
    out[0] = b'0' + (v / 10) % 10;
    out[1] = b'0' + (v % 10);
}
