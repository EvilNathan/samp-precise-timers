//! TimerManager — timer script (`SetTimer`/`SetTimerEx`) murni, tanpa Amx.
//!
//! Mereplikasi PERILAKU teramati dari sisi script (scripting-pawn.md §3.4):
//! `SetTimer(funcname, interval, repeating)` memanggil public bernama
//! `funcname` tiap `interval` ms. Mekanisme internal aslinya — public
//! `@timer` yang dipanggil berulang lewat debug hook `Idle`
//! (`amx_SetDebugHook("Idle")` + `amx_SetCallback(0x809e5b0, "Idle")`) —
//! adalah INFERENSI (B-08), bukan perilaku yang ditiru di sini: manager
//! ini tidak memakai debug hook, hanya menghitung jatuh tempo dari jam
//! `now_ms` yang diberikan pemanggil.
//!
//! Yang BELUM TERBUKTI dan TIDAK dikunci di sini (B-08): frekuensi
//! pemanggilan Idle, apakah interval dihitung dari `tickcount` atau waktu
//! wall, dan apakah timer berhenti saat script sleep. Pemanggil (host /
//! scripts) yang memutuskan kapan memanggil [`TimerManager::due`] dan jam
//! apa yang dipakai sebagai `now_ms`.
//!
//! `owner`: 0 = gamemode, 1..=16 = filterscript slot+1 (16 slot FS,
//! scripting-pawn.md §3.3). Manager tidak menafsirkan owner selain
//! menyimpannya — unload script membersihkan timernya sendiri via
//! [`TimerManager::kill`] / [`TimerManager::kill_owner`].

use crate::host::OwnedCallArg;

/// Satu timer script yang terdaftar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Timer {
    /// Id unik yang dikembalikan `SetTimer` (mulai dari 1; 0 = tidak ada).
    pub id: u32,
    /// Nama public yang dipanggil tiap interval.
    pub funcname: String,
    /// Interval antar pemanggilan, dalam milidetik.
    pub interval_ms: u32,
    /// True = diulang tiap interval; false = sekali lalu dihapus.
    pub repeating: bool,
    /// `now_ms` saat timer berikutnya jatuh tempo.
    pub next_fire_ms: u64,
    /// Pemilik: 0 = gamemode, 1..=16 = filterscript slot+1.
    pub owner: u8,
    /// Argumen `SetTimerEx` terkonversi (Fase 4c); kosong untuk
    /// `SetTimer`. Disalin saat jatuh tempo ke public tujuan.
    pub args: Vec<OwnedCallArg>,
}

/// Daftar timer script; murni (tanpa Amx, tanpa host, tanpa thread).
#[derive(Debug, Default)]
pub struct TimerManager {
    timers: Vec<Timer>,
    next_id: u32,
}

impl TimerManager {
    /// Manager kosong (id timer berikutnya = 1).
    pub fn new() -> Self {
        Self {
            timers: Vec::new(),
            next_id: 1,
        }
    }

    /// Jumlah timer yang saat ini terdaftar.
    pub fn len(&self) -> usize {
        self.timers.len()
    }

    /// True bila tidak ada timer terdaftar.
    pub fn is_empty(&self) -> bool {
        self.timers.is_empty()
    }

    /// Daftarkan timer; kembalikan id-nya.
    ///
    /// `next_fire_ms` pertama = `now_ms + interval_ms`. `owner` 0 = GM,
    /// 1..=16 = FS slot+1 (tidak divalidasi — pemanggil yang menjamin).
    pub fn add(
        &mut self,
        funcname: &str,
        interval_ms: u32,
        repeating: bool,
        owner: u8,
        now_ms: u64,
        args: Vec<OwnedCallArg>,
    ) -> u32 {
        let id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1);
        if self.next_id == 0 {
            // Id 0 dicadangkan sebagai "tidak ada timer"; lewati.
            self.next_id = 1;
        }
        self.timers.push(Timer {
            id,
            funcname: funcname.to_string(),
            interval_ms,
            repeating,
            next_fire_ms: now_ms.saturating_add(u64::from(interval_ms)),
            owner,
            args,
        });
        id
    }

    /// Hapus timer berdasarkan id; true bila timer ada dan dihapus.
    pub fn kill(&mut self, id: u32) -> bool {
        if let Some(pos) = self.timers.iter().position(|t| t.id == id) {
            self.timers.remove(pos);
            true
        } else {
            false
        }
    }

    /// Deadline terdekat semua timer (Fase 8 precise-timers:
    /// tick hanya perlu memeriksa satu nilai ini, gaya plugin
    /// asli, bukan memindai semua timer).
    pub fn next_deadline(&self) -> Option<u64> {
        self.timers.iter().map(|t| t.next_fire_ms).min()
    }

    /// `ResetPreciseTimer`: jadwal ulang timer yang ada dengan
    /// interval/repeat baru dari `now_ms`. True bila timer ada.
    /// Timer sekali-fire yang sudah fire sudah terhapus dari
    /// daftar, jadi reset-nya gagal (sesuai catatan plugin asli:
    /// buat timer baru).
    pub fn reset(&mut self, id: u32, interval_ms: u32, repeating: bool, now_ms: u64) -> bool {
        match self.timers.iter_mut().find(|t| t.id == id) {
            Some(t) => {
                t.interval_ms = interval_ms;
                t.repeating = repeating;
                t.next_fire_ms = now_ms.saturating_add(u64::from(interval_ms));
                true
            }
            None => false,
        }
    }

    /// Hapus semua timer milik satu owner (dipakai saat script unload);
    /// kembalikan jumlah yang dihapus.
    pub fn kill_owner(&mut self, owner: u8) -> usize {
        let before = self.timers.len();
        self.timers.retain(|t| t.owner != owner);
        before - self.timers.len()
    }

    /// Timer yang jatuh tempo pada `now_ms` (diurutkan berdasarkan id).
    ///
    /// Timer non-repeating yang jatuh tempo DIHAPUS; timer repeating
    /// di-reset dari waktu fire `next_fire_ms = now_ms + interval`
    /// (drift gaya asli `0x80ebaf0`: countdown=interval sesudah
    /// fire, tanpa catch-up — TERAMATI W7-5a). Interval 0 dimajukan
    /// minimal 1 ms agar tidak berputar tanpa henti.
    pub fn due(&mut self, now_ms: u64) -> Vec<Timer> {
        let mut fired = Vec::new();
        let mut i = 0;
        while i < self.timers.len() {
            if self.timers[i].next_fire_ms <= now_ms {
                let mut timer = self.timers[i].clone();
                if timer.repeating {
                    let step = u64::from(timer.interval_ms.max(1));
                    timer.next_fire_ms = now_ms.saturating_add(step);
                    self.timers[i] = timer.clone();
                    i += 1;
                } else {
                    self.timers.remove(i);
                }
                fired.push(timer);
            } else {
                i += 1;
            }
        }
        fired.sort_by_key(|t| t.id);
        fired
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn add_returns_incrementing_ids() {
        let mut m = TimerManager::new();
        assert_eq!(m.add("OnTick", 1000, true, 0, 0, Vec::new()), 1);
        assert_eq!(m.add("OnTick2", 500, false, 1, 0, Vec::new()), 2);
        assert_eq!(m.len(), 2);
        assert!(!m.is_empty());
    }

    #[test]
    fn non_repeating_fires_once_then_gone() {
        let mut m = TimerManager::new();
        let id = m.add("Once", 100, false, 0, 1_000, Vec::new());
        assert!(m.due(1_099).is_empty());
        let fired = m.due(1_100);
        assert_eq!(fired.len(), 1);
        assert_eq!(fired[0].id, id);
        assert_eq!(fired[0].funcname, "Once");
        assert!(!fired[0].repeating);
        assert_eq!(fired[0].owner, 0);
        assert!(m.is_empty());
        assert!(m.due(2_000).is_empty());
    }

    #[test]
    fn repeating_fires_each_interval_and_advances() {
        let mut m = TimerManager::new();
        let id = m.add("Tick", 100, true, 0, 0, Vec::new());
        let f1 = m.due(100);
        assert_eq!(f1.len(), 1);
        assert_eq!(f1[0].id, id);
        // Timer yang dikembalikan membawa state TERKINI (next_fire sudah
        // dimajukan ke 200).
        assert_eq!(f1[0].next_fire_ms, 200);
        assert!(m.due(150).is_empty());
        let f2 = m.due(200);
        assert_eq!(f2.len(), 1);
        assert_eq!(f2[0].next_fire_ms, 300);
        assert_eq!(m.len(), 1);
    }

    #[test]
    fn kill_removes_only_that_timer() {
        let mut m = TimerManager::new();
        let a = m.add("A", 10, true, 0, 0, Vec::new());
        let b = m.add("B", 10, true, 0, 0, Vec::new());
        assert!(m.kill(a));
        assert!(!m.kill(a));
        assert!(!m.kill(999));
        assert_eq!(m.len(), 1);
        let fired = m.due(10);
        assert_eq!(fired.len(), 1);
        assert_eq!(fired[0].id, b);
    }

    #[test]
    fn kill_owner_removes_only_that_script() {
        let mut m = TimerManager::new();
        m.add("GM", 10, true, 0, 0, Vec::new());
        m.add("FS1a", 10, true, 1, 0, Vec::new());
        m.add("FS1b", 10, true, 1, 0, Vec::new());
        m.add("FS2", 10, true, 2, 0, Vec::new());
        assert_eq!(m.kill_owner(1), 2);
        assert_eq!(m.len(), 2);
        assert_eq!(m.kill_owner(9), 0);
    }

    #[test]
    fn due_returns_in_id_order_and_mixed() {
        let mut m = TimerManager::new();
        let once = m.add("Once", 50, false, 0, 0, Vec::new());
        let rep = m.add("Rep", 50, true, 0, 0, Vec::new());
        let fired = m.due(50);
        assert_eq!(fired.len(), 2);
        assert_eq!(fired[0].id, once);
        assert_eq!(fired[1].id, rep);
        assert_eq!(m.len(), 1); // hanya repeating yang tersisa
    }

    #[test]
    fn zero_interval_does_not_spin() {
        let mut m = TimerManager::new();
        m.add("Zero", 0, true, 0, 0, Vec::new());
        assert_eq!(m.due(0).len(), 1);
        assert!(m.due(0).is_empty()); // next_fire dimajukan ke 1
        assert_eq!(m.due(1).len(), 1);
    }

    #[test]
    fn owner_values_preserved() {
        let mut m = TimerManager::new();
        m.add("Fs16", 100, false, 16, 0, Vec::new());
        let fired = m.due(100);
        assert_eq!(fired[0].owner, 16);
    }
}
