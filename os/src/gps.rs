//! Minimal zero-alloc `$GPGGA` satellite fix parser over `UART_1`.

use crate::state::{OsState, SCREEN_HEALTH};

pub fn feed_gps_byte(b: u8, nmea_pos: &mut usize, nmea_buf: &mut [u8; 80], state: &mut OsState) {
    if b == b'$' {
        *nmea_pos = 0;
    }
    if *nmea_pos < nmea_buf.len() {
        nmea_buf[*nmea_pos] = b;
        *nmea_pos += 1;
    }
    if b == b'\n' && *nmea_pos >= 20 && &nmea_buf[..6] == b"$GPGGA" {
        let mut commas = 0usize;
        let mut sats = 0u8;
        for &c in &nmea_buf[..*nmea_pos] {
            if c == b',' {
                commas += 1;
                continue;
            }
            if commas == 7 && c.is_ascii_digit() {
                sats = sats.saturating_mul(10).saturating_add(c - b'0');
            } else if commas >= 8 {
                break;
            }
        }
        state.gps_fix = sats > 0;
        state.gps_sats = sats;
        if state.screen == SCREEN_HEALTH {
            state.dirty = true;
        }
        *nmea_pos = 0;
    }
}
