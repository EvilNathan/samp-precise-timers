# QA Ledger — JIT + Profiler + nativechecker + samp-precise-timers (core)

Clean-room: hanya README/.inc/LICENSE repo asli/mirror, tanpa
membaca source plugin asli. Semua empat jadi **core**
`samp-server-script` (interpreter AMX memang Rust), bukan crate
plugin terpisah.

## JIT (Zeex) — status core, TANPA codegen

- Ledger asli: 0 native, 1 forward `OnJITCompile`, stock
  `IsJITPresent()` via `#emit lctrl 7` (jit.inc mirror
  oscar-broman/samp-plugin-jit; repo Zeex hilang/404).
- Implementasi: `src/jit.rs` status eksplisit
  (`jit_present=false`, engine = Rust AMX interpreter) +
  `benchmark_interpreter`. `pawn/jit.inc` kompatibel compile.
- Jujur: `IsJITPresent()` = false (lctrl 7 tak diimplementasikan),
  `OnJITCompile` tidak pernah dipanggil. Tidak ada JIT.
- Benchmark release (loop jumlah 1..1.000.000, penghitung
  instruksi aktif): 5.000.006 instruksi, 26,05 ms,
  **≈191,9 juta instruksi/detik**, retval wrapping benar.
- Test: 3 (status, hitungan instruksi+jumlah persis, clamp).

## Profiler (Zeex) — core

- Ledger asli: 0 native, 0 .inc; config server.cfg
  `profile_gamemode`, `profile_filterscripts`, `profile_format`
  (html/xml/txt), `call_graph`, `call_graph_format dot`
  (README mirror kjagiello/samp-plugin-profiler).
- Implementasi: `src/profiler.rs`; timing public di
  `scripts::exec_on_amx` (gate GM/daftar nama FS persis per
  slot), timing native di `amx::do_sysreq`; laporan
  `profiler.<html|xml|txt>` + `call_graph.dot` ditulis saat
  shutdown (samp-server), config diparse dari server.cfg.
- Batas: fungsi Pawn biasa/static tidak diinstrumentasi
  per-fungsi (butuh debug info; loader membuangnya) — hanya
  public + native. Call graph tepi public→public & public→native.
- Test: 3 (parse config, statistik+tepi, format laporan/dot).

## nativechecker (Wyu) — core, selalu aktif

- Ledger asli: 0 native, 0 .inc; cetak native tak terdaftar
  saat load (README mirror Konstantinos-Sk/Nativechecker).
- Implementasi: `src/nativechecker.rs`; validasi di
  `scripts::load_amx` sesudah semua binding (bawaan/stub →
  plugin Rust dinamis → AmxLoad legacy) + jalur NPC. Format log
  asli `Error: Function not registered: '<nama>'` + ringkasan.
  Stub bawaan dihitung terpisah, tidak dilaporkan missing.
  Hook SYSREQ plugin ditandai di ringkasan.
- Test: 2 (missing+duplikat+format, bersih bila semua ter-bind).

## samp-precise-timers (bmisiak, sudah Rust, LGPL-3.0) — core

- Ledger asli: 3 native persis `.inc` — `SetPreciseTimer`,
  `DeletePreciseTimer`, `ResetPreciseTimer` (0 forward).
  `.inc` asli disalin ke `pawn/samp-precise-timers.inc`.
- Implementasi: native bawaan di `natives.rs` di atas
  `TimerManager` core; parser tipe `d/f/s/aA` di
  `src/precise_timers.rs` (`A` = penanda ukuran array);
  `TimerManager::reset` + `next_deadline` (cek satu deadline
  per tick gaya plugin asli); `ResetPreciseTimer` diplumbing
  host trait → HostAction → drain samp-server.
- Batas presisi: fire diperiksa per tick server (`sleep`
  default 5 ms) — resolusi terburuk = interval tick.
  Reset timer sekali-fire yang sudah fire = 0 (sesuai catatan
  asli). Reset sebelum registrasi loop (jendela 1 tick)
  diabaikan di jalur HostAction.
- Test: 1 (reset/next_deadline/repeat) + native terdaftar di
  registry bawaan (ter-bind saat load, nativechecker bersih).

## Test

`samp-server-script --lib`: 179/179 (170 baseline + 9 baru).
`samp-server --lib`: 62/62. Workspace penuh: lihat integrasi
batch (tree bersama worker paralel).
