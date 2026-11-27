//! Pure gate rules: no I/O, no clock. Every unsure case holds, never allows.

use super::names::GateName;
use crate::memory::{Level, Limits, Sample, level};
use std::collections::BTreeMap;

const MB_PER_GB: f64 = 1024.0;
/// Swap only counts as a cushion when at least this much is free.
const SWAP_MIN_FREE_MB: u64 = 1024;
/// Headroom that must remain after the job when leaning on swap.
const SWAP_HEADROOM_MB: u64 = 4096;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Need {
    Slot { gate: GateName, expect_mb: Option<u64> },
    QueueTask,
    Capacity { expect_mb: u64 },
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct GateState {
    pub in_use: BTreeMap<GateName, u8>,
    pub queue_active: u8,
    pub last_launch_ms: Option<u64>,
    pub paused: bool,
}

impl GateState {
    /// Slots currently held on `g`; 0 when the gate is unknown.
    pub fn in_use_of(&self, g: &GateName) -> u8 {
        self.in_use.get(g).copied().unwrap_or(0)
    }

    /// Pulls a launch stamp that lies in the future (clock moved back) down to `now_ms`, so
    /// the gap restarts from now instead of looking stuck until the clock catches up.
    pub fn clamp_clock(&mut self, now_ms: u64) {
        if let Some(last) = self.last_launch_ms.as_mut() {
            *last = (*last).min(now_ms);
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    Allow { slot: Option<u8> },
    Hold { reason: HoldReason },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HoldReason {
    Level(Level),
    /// Every slot of `gate` is taken. `in_use` is clamped to the slot count, so it reads "n/n".
    Slots { gate: GateName, in_use: u8 },
    MaxActive { active: u8 },
    MinAvail { avail_mb: u64, need_mb: u64 },
    Gap { wait_s: u64 },
    Paused,
    /// The sampler has not produced a sample yet.
    NoSample,
}

fn hold(reason: HoldReason) -> Decision {
    Decision::Hold { reason }
}

/// The level the gate acts on: the worse of the level recomputed from the current limits and
/// the sampler's level (which recovers only with hysteresis). A value hovering just above a
/// threshold never lets more run than the status bar shows.
pub fn gate_level(s: &Sample, l: &Limits) -> Level {
    level(s.avail_mb, l).max(s.level)
}

pub fn decide(need: &Need, s: &Sample, g: &GateState, l: &Limits, now_ms: u64) -> Decision {
    if s.at_ms == 0 {
        return hold(HoldReason::NoSample);
    }
    let lvl = gate_level(s, l);
    if lvl == Level::Critical {
        return hold(HoldReason::Level(lvl));
    }
    match need {
        Need::Slot { gate, expect_mb } => {
            let slots = l.slots_for(gate);
            let used = g.in_use_of(gate);
            if used >= slots {
                return hold(HoldReason::Slots { gate: gate.clone(), in_use: slots });
            }
            // Slot 1 on OK/TIGHT, further slots only on OK.
            let allowed = if used == 0 { matches!(lvl, Level::Ok | Level::Tight) } else { lvl == Level::Ok };
            if !allowed {
                return hold(HoldReason::Level(lvl));
            }
            if let Some(e) = expect_mb {
                let need_mb = e.saturating_add(l.heavy_margin_mb);
                if s.avail_mb < need_mb {
                    return hold(HoldReason::MinAvail { avail_mb: s.avail_mb, need_mb });
                }
            }
            Decision::Allow { slot: Some(used.saturating_add(1)) }
        }
        Need::QueueTask => {
            if g.paused {
                return hold(HoldReason::Paused);
            }
            if lvl != Level::Ok {
                return hold(HoldReason::Level(lvl));
            }
            if s.avail_mb < l.queue_min_avail_mb {
                return hold(HoldReason::MinAvail { avail_mb: s.avail_mb, need_mb: l.queue_min_avail_mb });
            }
            if g.queue_active >= l.queue_max_active {
                return hold(HoldReason::MaxActive { active: g.queue_active });
            }
            if let Some(last) = g.last_launch_ms {
                let last = last.min(now_ms);
                let gap_ms = l.queue_gap_s.saturating_mul(1000);
                let elapsed = now_ms.saturating_sub(last);
                if elapsed < gap_ms {
                    return hold(HoldReason::Gap { wait_s: (gap_ms - elapsed).div_ceil(1000) });
                }
            }
            Decision::Allow { slot: None }
        }
        Need::Capacity { expect_mb } => {
            let need_mb = expect_mb.saturating_add(l.heavy_margin_mb);
            if s.avail_mb < need_mb {
                return hold(HoldReason::MinAvail { avail_mb: s.avail_mb, need_mb });
            }
            Decision::Allow { slot: None }
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SwapInfo {
    pub avail_gb: f32,
    pub swap_free_gb: f32,
    pub fits_with_swap: bool,
}

pub fn swap_info(s: &Sample, need: &Need, l: &Limits) -> SwapInfo {
    let need_mb = match need {
        Need::Slot { expect_mb: Some(e), .. } | Need::Capacity { expect_mb: e } => *e,
        Need::Slot { expect_mb: None, .. } | Need::QueueTask => l.queue_min_avail_mb,
    };
    let fits = s.swap_free_mb >= SWAP_MIN_FREE_MB
        && s.avail_mb.saturating_add(s.swap_free_mb) >= need_mb.saturating_add(SWAP_HEADROOM_MB);
    SwapInfo {
        avail_gb: (s.avail_mb as f64 / MB_PER_GB) as f32,
        swap_free_gb: (s.swap_free_mb as f64 / MB_PER_GB) as f32,
        fits_with_swap: fits,
    }
}

/// Confirmations required for "Lanjut sekali ini".
pub fn override_confirms(level: Level, swap: &SwapInfo) -> u8 {
    if level == Level::Critical && !swap.fits_with_swap { 2 } else { 1 }
}

/// `5,1 GB`: comma decimal, one digit.
pub fn gb(mb: u64) -> String {
    format!("{:.1} GB", mb as f64 / MB_PER_GB).replace('.', ",")
}

pub fn reason_text(r: &HoldReason) -> String {
    match r {
        HoldReason::Level(lv) => format!("memori {}", lv.label()),
        HoldReason::Slots { gate, in_use } => format!("slot {gate} penuh ({in_use}/{in_use})"),
        HoldReason::MaxActive { active } => format!("{active} task aktif"),
        HoldReason::MinAvail { avail_mb, need_mb } => {
            format!("tersedia {}, butuh {}", gb(*avail_mb), gb(*need_mb))
        }
        HoldReason::Gap { wait_s } => format!("jeda antar task, tunggu {wait_s} dtk"),
        HoldReason::Paused => "antrian dijeda".into(),
        HoldReason::NoSample => "memori belum terbaca".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(avail: u64) -> Sample {
        sample_swap(avail, 0)
    }
    fn sample_swap(avail: u64, swap: u64) -> Sample {
        Sample { at_ms: 1, avail_mb: avail, total_mb: 32768, swap_free_mb: swap, ..Sample::default() }
    }
    fn gs(heavy: u8, q: u8) -> GateState {
        GateState { in_use: [(GateName::heavy(), heavy)].into(), queue_active: q, ..GateState::default() }
    }
    fn heavy(e: Option<u64>) -> Need {
        Need::Slot { gate: GateName::heavy(), expect_mb: e }
    }
    fn browser(e: Option<u64>) -> Need {
        Need::Slot { gate: GateName::browser(), expect_mb: e }
    }
    fn full(gate: GateName, in_use: u8) -> HoldReason {
        HoldReason::Slots { gate, in_use }
    }
    fn allow(slot: Option<u8>) -> Decision {
        Decision::Allow { slot }
    }

    #[test]
    fn heavy_slots_by_level() {
        let l = Limits::default();
        assert_eq!(decide(&heavy(None), &sample(7000), &gs(0, 0), &l, 0), allow(Some(1)));
        assert!(matches!(
            decide(&heavy(None), &sample(7000), &gs(1, 0), &l, 0),
            Decision::Hold { reason: HoldReason::Level(Level::Tight) }
        ));
        assert_eq!(decide(&heavy(None), &sample(9000), &gs(1, 0), &l, 0), allow(Some(2)));
        assert!(matches!(
            decide(&heavy(Some(6000)), &sample(9000), &gs(0, 0), &l, 0),
            Decision::Hold { reason: HoldReason::MinAvail { avail_mb: 9000, need_mb: 10096 } }
        ));
        assert!(matches!(
            decide(&heavy(None), &sample(3000), &gs(0, 0), &l, 0),
            Decision::Hold { reason: HoldReason::Level(Level::Critical) }
        ));
    }

    #[test]
    fn heavy_boundaries() {
        let l = Limits::default();
        // (avail, in_use, expect) -> allowed slot
        let cases: [(u64, u8, Option<u64>, Option<u8>); 12] = [
            (8192, 0, None, Some(1)),
            (6144, 0, None, Some(1)),
            (6143, 0, None, None), // LOW: no heavy at all
            (4096, 0, None, None),
            (4095, 0, None, None), // CRITICAL
            (8192, 1, None, Some(2)),
            (8191, 1, None, None), // slot 2 only on OK
            (9000, 2, None, None), // slots full
            (9000, 5, None, None), // over-full after limit lowered
            (10096, 0, Some(6000), Some(1)),
            (10095, 0, Some(6000), None),
            (7000, 0, Some(0), Some(1)),
        ];
        for (avail, used, exp, want) in cases {
            let d = decide(&heavy(exp), &sample(avail), &gs(used, 0), &l, 0);
            match want {
                Some(s) => assert_eq!(d, allow(Some(s)), "{avail} {used} {exp:?}"),
                None => assert!(matches!(d, Decision::Hold { .. }), "{avail} {used} {exp:?}: {d:?}"),
            }
        }
        assert_eq!(
            decide(&heavy(None), &sample(9000), &gs(2, 0), &l, 0),
            hold(full(GateName::heavy(), 2))
        );
        assert_eq!(
            decide(&heavy(None), &sample(9000), &gs(5, 0), &l, 0),
            hold(full(GateName::heavy(), 2))
        );
    }

    #[test]
    fn browser_counts_its_own_slots() {
        let l = Limits::default();
        let g = GateState { in_use: [(GateName::heavy(), 2)].into(), ..GateState::default() };
        assert_eq!(decide(&browser(None), &sample(9000), &g, &l, 0), allow(Some(1)));
        let g = GateState { in_use: [(GateName::browser(), 4)].into(), ..GateState::default() };
        let d = decide(&browser(None), &sample(9000), &g, &l, 0);
        assert_eq!(d, hold(full(GateName::browser(), 4)));
        let Decision::Hold { reason } = d else { unreachable!() };
        assert_eq!(reason_text(&reason), "slot browser penuh (4/4)");
    }

    #[test]
    fn zero_slot_gate_always_holds() {
        let l = Limits { gate_slots: [("docker".to_string(), 0)].into(), ..Limits::default() };
        let docker = GateName::parse("docker").unwrap();
        let need = Need::Slot { gate: docker.clone(), expect_mb: None };
        for avail in [9000, 20000] {
            assert_eq!(decide(&need, &sample(avail), &GateState::default(), &l, 0), hold(full(docker.clone(), 0)));
        }
    }

    #[test]
    fn level_rule_applies_to_every_gate() {
        let l = Limits::default();
        let g = GateState { in_use: [(GateName::browser(), 1)].into(), ..GateState::default() };
        assert_eq!(decide(&browser(None), &sample(7000), &g, &l, 0), hold(HoldReason::Level(Level::Tight)));
        assert_eq!(decide(&browser(None), &sample(9000), &g, &l, 0), allow(Some(2)));
        assert!(matches!(
            decide(&browser(Some(6000)), &sample(9000), &GateState::default(), &l, 0),
            Decision::Hold { reason: HoldReason::MinAvail { .. } }
        ));
    }

    #[test]
    fn heavy_zero_slots_holds() {
        let l = Limits { heavy_slots: 0, ..Limits::default() };
        assert!(matches!(
            decide(&heavy(None), &sample(20000), &gs(0, 0), &l, 0),
            Decision::Hold { reason: HoldReason::Slots { .. } }
        ));
    }

    #[test]
    fn missing_sample_holds_everything() {
        let l = Limits::default();
        let s = Sample::default();
        for n in [heavy(None), Need::QueueTask, Need::Capacity { expect_mb: 0 }] {
            assert_eq!(decide(&n, &s, &gs(0, 0), &l, 0), hold(HoldReason::NoSample), "{n:?}");
        }
        // Even a huge avail with at_ms == 0 is not trusted.
        let s = Sample { avail_mb: 30000, ..Sample::default() };
        assert_eq!(decide(&heavy(None), &s, &gs(0, 0), &l, 0), hold(HoldReason::NoSample));
    }

    #[test]
    fn critical_always_holds() {
        let l = Limits::default();
        let g = GateState { paused: true, ..gs(0, 0) };
        for n in [heavy(None), Need::QueueTask, Need::Capacity { expect_mb: 0 }] {
            assert_eq!(
                decide(&n, &sample(4095), &g, &l, 0),
                hold(HoldReason::Level(Level::Critical)),
                "{n:?}"
            );
        }
    }

    #[test]
    fn level_uses_current_limits_not_sample_field() {
        let l = Limits { ok_mb: 20000, ..Limits::default() };
        let s = Sample { level: Level::Ok, ..sample(9000) };
        assert_eq!(decide(&heavy(None), &s, &gs(1, 0), &l, 0), hold(HoldReason::Level(Level::Tight)));
    }

    /// Recovering from TIGHT needs 256 MB over the OK line in the sampler: between the line
    /// and that, the raw level says OK but the gate still acts on TIGHT.
    #[test]
    fn worse_of_raw_and_hysteresis_level_at_boundaries() {
        let l = Limits::default();
        let at = |avail: u64, lv: Level| Sample { level: lv, ..sample(avail) };
        // Hysteresis still TIGHT at 8192..8447: second heavy slot and queue held.
        for avail in [8192, 8300, 8447] {
            assert_eq!(decide(&heavy(None), &at(avail, Level::Tight), &gs(1, 0), &l, 0), hold(HoldReason::Level(Level::Tight)));
            assert_eq!(decide(&Need::QueueTask, &at(avail, Level::Tight), &gs(0, 0), &l, 0), hold(HoldReason::Level(Level::Tight)));
        }
        // Sampler recovered: OK again.
        assert_eq!(decide(&heavy(None), &at(8448, Level::Ok), &gs(1, 0), &l, 0), allow(Some(2)));
        assert_eq!(decide(&Need::QueueTask, &at(8448, Level::Ok), &gs(0, 0), &l, 0), allow(None));
        // Raw worse than the sample (sudden drop, or limits raised): raw wins.
        assert_eq!(decide(&heavy(None), &at(8191, Level::Ok), &gs(1, 0), &l, 0), hold(HoldReason::Level(Level::Tight)));
        assert_eq!(decide(&heavy(None), &at(4095, Level::Ok), &gs(0, 0), &l, 0), hold(HoldReason::Level(Level::Critical)));
        // Sample still CRITICAL just above the LOW line: everything held.
        assert_eq!(decide(&heavy(None), &at(4096, Level::Critical), &gs(0, 0), &l, 0), hold(HoldReason::Level(Level::Critical)));
        assert_eq!(gate_level(&at(4096, Level::Critical), &l), Level::Critical);
        assert_eq!(gate_level(&at(6144, Level::Low), &l), Level::Low);
        assert_eq!(gate_level(&at(6143, Level::Tight), &l), Level::Low);
    }

    #[test]
    fn queue_gap_and_max_active() {
        let l = Limits::default();
        let g = GateState { queue_active: 1, last_launch_ms: Some(0), ..GateState::default() };
        let q = Need::QueueTask;
        assert_eq!(decide(&q, &sample(10000), &g, &l, 60_000), hold(HoldReason::Gap { wait_s: 60 }));
        assert_eq!(decide(&q, &sample(10000), &g, &l, 119_999), hold(HoldReason::Gap { wait_s: 1 }));
        assert_eq!(decide(&q, &sample(10000), &g, &l, 0), hold(HoldReason::Gap { wait_s: 120 }));
        assert_eq!(decide(&q, &sample(10000), &g, &l, 120_000), allow(None));
        assert_eq!(
            decide(&q, &sample(10000), &GateState { queue_active: 2, ..g.clone() }, &l, 999_999),
            hold(HoldReason::MaxActive { active: 2 })
        );
        // Clock going backwards waits at most one full gap, never panics.
        let g2 = GateState { last_launch_ms: Some(500_000), ..g.clone() };
        assert_eq!(decide(&q, &sample(10000), &g2, &l, 100), hold(HoldReason::Gap { wait_s: 120 }));
        // A launch stamp from the future is clamped to now once (GateState::clamp_clock), so
        // the gap counts from now instead of waiting until the clock reaches the stamp.
        let mut g3 = GateState { last_launch_ms: Some(10_000_000), ..g.clone() };
        g3.clamp_clock(100);
        assert_eq!(g3.last_launch_ms, Some(100));
        assert_eq!(decide(&q, &sample(10000), &g3, &l, 120_099), hold(HoldReason::Gap { wait_s: 1 }));
        assert_eq!(decide(&q, &sample(10000), &g3, &l, 120_100), allow(None));
        let mut g4 = GateState { last_launch_ms: Some(50), ..g.clone() };
        g4.clamp_clock(100);
        assert_eq!(g4.last_launch_ms, Some(50), "past stamps stay");
        // Never launched: no gap.
        assert_eq!(decide(&q, &sample(10000), &gs(0, 0), &l, 0), allow(None));
        // Zero gap.
        let l0 = Limits { queue_gap_s: 0, ..Limits::default() };
        assert_eq!(decide(&q, &sample(10000), &g, &l0, 0), allow(None));
    }

    #[test]
    fn queue_level_and_avail_boundaries() {
        let l = Limits::default();
        let q = Need::QueueTask;
        let g = gs(0, 0);
        assert_eq!(decide(&q, &sample(8192), &g, &l, 0), allow(None));
        assert_eq!(decide(&q, &sample(8191), &g, &l, 0), hold(HoldReason::Level(Level::Tight)));
        assert_eq!(decide(&q, &sample(5000), &g, &l, 0), hold(HoldReason::Level(Level::Low)));
        // Level OK but min_avail raised above ok_mb.
        let l2 = Limits { queue_min_avail_mb: 9000, ..Limits::default() };
        assert_eq!(
            decide(&q, &sample(8500), &g, &l2, 0),
            hold(HoldReason::MinAvail { avail_mb: 8500, need_mb: 9000 })
        );
        assert_eq!(decide(&q, &sample(9000), &g, &l2, 0), allow(None));
        // max_active 0 holds.
        let l3 = Limits { queue_max_active: 0, ..Limits::default() };
        assert_eq!(decide(&q, &sample(9000), &g, &l3, 0), hold(HoldReason::MaxActive { active: 0 }));
    }

    #[test]
    fn queue_paused_holds_but_heavy_ignores_pause() {
        let l = Limits::default();
        let g = GateState { paused: true, ..gs(0, 0) };
        assert_eq!(decide(&Need::QueueTask, &sample(20000), &g, &l, 0), hold(HoldReason::Paused));
        assert_eq!(decide(&heavy(None), &sample(20000), &g, &l, 0), allow(Some(1)));
        // Unpausing is the way out.
        assert_eq!(decide(&Need::QueueTask, &sample(20000), &gs(0, 0), &l, 0), allow(None));
    }

    #[test]
    fn capacity_rules() {
        let l = Limits::default();
        let c = |e| Need::Capacity { expect_mb: e };
        assert_eq!(decide(&c(2000), &sample(6096), &gs(9, 9), &l, 0), allow(None));
        assert_eq!(
            decide(&c(2000), &sample(6095), &gs(0, 0), &l, 0),
            hold(HoldReason::MinAvail { avail_mb: 6095, need_mb: 6096 })
        );
        assert_eq!(decide(&c(u64::MAX), &sample(9000), &gs(0, 0), &l, 0).clone(), hold(HoldReason::MinAvail {
            avail_mb: 9000,
            need_mb: u64::MAX
        }));
        // Critical even when expect is tiny.
        assert_eq!(decide(&c(0), &sample(4095), &gs(0, 0), &l, 0), hold(HoldReason::Level(Level::Critical)));
    }

    #[test]
    fn swap_hint_and_confirms() {
        let l = Limits::default();
        let need = heavy(Some(2000));
        let si = swap_info(&sample_swap(3000, 8000), &need, &l);
        assert!(si.fits_with_swap);
        assert_eq!(override_confirms(Level::Critical, &si), 1);
        let si2 = swap_info(&sample_swap(3000, 500), &need, &l);
        assert!(!si2.fits_with_swap);
        assert_eq!(override_confirms(Level::Critical, &si2), 2);
    }

    #[test]
    fn swap_boundaries() {
        let l = Limits::default();
        let need = heavy(Some(2000)); // needs avail + swap >= 6096
        let f = |a, s| swap_info(&sample_swap(a, s), &need, &l).fits_with_swap;
        assert!(f(3000, 3096));
        assert!(!f(3000, 3095));
        assert!(!f(5000, 1023)); // swap below 1 GB never counts
        assert!(f(5072, 1024));
        assert!(!f(3000, 0)); // no swap at all
        // Queue / unknown-expect heavy use queue_min_avail_mb (6144 + 4096).
        assert!(swap_info(&sample_swap(3000, 7240), &Need::QueueTask, &l).fits_with_swap);
        assert!(!swap_info(&sample_swap(3000, 7239), &Need::QueueTask, &l).fits_with_swap);
        assert!(swap_info(&sample_swap(3000, 7240), &heavy(None), &l).fits_with_swap);
        // Overflow does not wrap into a pass.
        assert!(!swap_info(&sample_swap(0, 2000), &Need::Capacity { expect_mb: u64::MAX }, &l).fits_with_swap);
    }

    #[test]
    fn swap_info_gb_values() {
        let si = swap_info(&sample_swap(5120, 2048), &Need::QueueTask, &Limits::default());
        assert_eq!(si.avail_gb, 5.0);
        assert_eq!(si.swap_free_gb, 2.0);
    }

    #[test]
    fn override_confirms_table() {
        let fit = SwapInfo { avail_gb: 1.0, swap_free_gb: 8.0, fits_with_swap: true };
        let nofit = SwapInfo { fits_with_swap: false, ..fit.clone() };
        for (lv, si, want) in [
            (Level::Critical, &nofit, 2),
            (Level::Critical, &fit, 1),
            (Level::Low, &nofit, 1),
            (Level::Low, &fit, 1),
            (Level::Tight, &nofit, 1),
            (Level::Ok, &nofit, 1),
        ] {
            assert_eq!(override_confirms(lv, si), want, "{lv:?} {si:?}");
        }
    }

    #[test]
    fn reason_text_indonesian() {
        assert_eq!(reason_text(&HoldReason::MaxActive { active: 2 }), "2 task aktif");
        assert_eq!(reason_text(&full(GateName::heavy(), 2)), "slot heavy penuh (2/2)");
        assert_eq!(reason_text(&HoldReason::Level(Level::Critical)), "memori CRITICAL");
        assert_eq!(reason_text(&HoldReason::Paused), "antrian dijeda");
        assert_eq!(reason_text(&HoldReason::NoSample), "memori belum terbaca");
        assert_eq!(reason_text(&HoldReason::Gap { wait_s: 60 }), "jeda antar task, tunggu 60 dtk");
        assert_eq!(
            reason_text(&HoldReason::MinAvail { avail_mb: 5222, need_mb: 10240 }),
            "tersedia 5,1 GB, butuh 10,0 GB"
        );
    }

    #[test]
    fn gb_format() {
        for (mb, want) in [(5222, "5,1 GB"), (0, "0,0 GB"), (1024, "1,0 GB"), (8192, "8,0 GB"), (6144, "6,0 GB"), (512, "0,5 GB")] {
            assert_eq!(gb(mb), want);
        }
    }
}
