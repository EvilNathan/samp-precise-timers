//! samp-precise-timers core — Fase 8.
//!
//! Plugin asli samp-precise-timers (bmisiak) **sudah Rust**
//! (LGPL-3.0); clean-room dari `samp-precise-timers.inc` + README
//! saja. Native persis `.inc`:
//! `SetPreciseTimer(callback, interval, repeat, types="", ...)`
//! → id timer / 0 gagal; `DeletePreciseTimer(id)` → 1/0;
//! `ResetPreciseTimer(id, interval, repeat)` → 1/0.
//! Contoh format `.inc`: `"ds"` (cell, string), `"dsaA"`
//! (cell, string, array + ukuran).
//!
//! Di server ini timer-nya core (`timers::TimerManager`, Rust):
//! native di atas didaftarkan sebagai native bawaan
//! (`natives.rs`) di atas mekanisme timer yang sama dengan
//! `SetTimerEx`, jadi `.pwn` lama yang include
//! `samp-precise-timers.inc` jalan tanpa plugin. Keunggulan
//! plugin asli — hanya memeriksa deadline terdekat per tick —
//! disediakan `TimerManager::next_deadline`.
//!
//! Batas presisi jujur: timer diperiksa sekali per tick server
//! (`sleep` server.cfg, default 5 ms), jadi resolusi fire
//! terburuk = interval tick, bukan sub-ms. Plugin asli pun
//! terikat tick server SA-MP yang sama.

use crate::amx::{Amx, Cell};
use crate::host::OwnedCallArg;

/// Konversi argumen variadic `SetPreciseTimer` per string tipe.
///
/// Tipe `.inc`: `d`/`i` cell, `f` float (cell mentah), `s` string
/// tersalin, `a` array diikuti argumen ukuran — ditulis `aA`
/// pada contoh `.inc` (`A` = penanda ukuran, dikonsumsi sebagai
/// ukuran array, bukan argumen callback tersendiri). `a` tanpa
/// `A` sesudahnya juga mengambil argumen berikutnya sebagai
/// ukuran (gaya `SetTimerEx`). Argumen PAWN diteruskan by
/// reference: nilai cell dibaca dari alamat argumen.
pub fn parse_types(amx: &Amx, types: &str, raw: &[Cell]) -> Vec<OwnedCallArg> {
    let deref = |a: Cell| amx.read_cell(a).unwrap_or(a);
    let chars: Vec<char> = types.chars().collect();
    let mut out = Vec::new();
    let mut i = 0usize; // indeks raw
    let mut t = 0usize; // indeks tipe
    while t < chars.len() {
        let spec = chars[t];
        t += 1;
        let arg = raw.get(i).copied().unwrap_or(0);
        i += 1;
        match spec {
            's' => out.push(OwnedCallArg::Str(
                amx.get_string(arg).unwrap_or_default(),
            )),
            'a' => {
                // Ukuran = argumen raw berikutnya; 'A' sesudah 'a'
                // adalah penandanya, bukan tipe terpisah.
                if chars.get(t) == Some(&'A') {
                    t += 1;
                }
                let size = deref(raw.get(i).copied().unwrap_or(0)).clamp(0, 4096) as usize;
                i += 1;
                let cells: Vec<Cell> = (0..size)
                    .map(|k| amx.read_cell(arg + (k as Cell) * 4).unwrap_or(0))
                    .collect();
                out.push(OwnedCallArg::Array(cells));
            }
            // 'A' yatim / tipe tak dikenal: cell apa adanya.
            _ => out.push(OwnedCallArg::Cell(deref(arg))),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::timers::TimerManager;

    #[test]
    fn timer_manager_reset_and_next_deadline() {
        let mut m = TimerManager::new();
        assert_eq!(m.next_deadline(), None);
        let a = m.add("A", 1000, true, 0, 0, Vec::new());
        let b = m.add("B", 100, false, 0, 0, Vec::new());
        assert_eq!(m.next_deadline(), Some(100));
        // Reset: interval + repeat baru, deadline dari now.
        assert!(m.reset(b, 5000, true, 100));
        assert_eq!(m.next_deadline(), Some(1000));
        assert!(!m.reset(999, 10, false, 0));
        // Timer reset tidak fire di deadline lama.
        assert!(m.due(100).is_empty());
        let fired = m.due(1000);
        assert_eq!(fired.len(), 1);
        assert_eq!(fired[0].id, a);
        assert!(m.kill(a));
        // b sekarang repeating: fire di 5100, lalu dijadwal ulang.
        let fired = m.due(5100);
        assert_eq!(fired.len(), 1);
        assert_eq!(fired[0].id, b);
        assert!(fired[0].repeating);
        assert_eq!(m.next_deadline(), Some(5100 + 5000));
    }
}
