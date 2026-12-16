//! Deterministic d20 rolls. A roll depends only on the session seed and the
//! roll's position, so replaying a session's choices reproduces every roll.

use serde::{Deserialize, Serialize};

use crate::character::Stat;

pub const PROFICIENCY_BONUS: i32 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Outcome {
    Fail,
    Partial,
    Success,
    Crit,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Roll {
    pub stat: Stat,
    pub proficiency: Option<String>,
    pub die: i32,
    pub stat_bonus: i32,
    pub proficiency_bonus: i32,
    /// The writer's difficulty: negative makes the roll harder, positive easier.
    #[serde(default)]
    pub modifier: i32,
    pub total: i32,
    pub outcome: Outcome,
}

/// splitmix64: a small, well-distributed mixer that stays stable across library versions.
fn mix(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

pub fn d20(seed: u64, counter: u64) -> i32 {
    (mix(mix(seed) ^ counter) % 20) as i32 + 1
}

pub fn stat_bonus(value: i32) -> i32 {
    (value - 10).div_euclid(2)
}

/// Natural 20 is always a crit and natural 1 always fails; otherwise the total decides:
/// 1-7 fail, 8-11 partial, 12-17 success, 18+ crit.
pub fn outcome(die: i32, total: i32) -> Outcome {
    match (die, total) {
        (20, _) => Outcome::Crit,
        (1, _) => Outcome::Fail,
        (_, t) if t >= 18 => Outcome::Crit,
        (_, t) if t >= 12 => Outcome::Success,
        (_, t) if t >= 8 => Outcome::Partial,
        _ => Outcome::Fail,
    }
}

pub fn roll(seed: u64, counter: u64, stat: Stat, value: i32, proficiency: Option<String>, proficient: bool, modifier: i32) -> Roll {
    let die = d20(seed, counter);
    let stat_bonus = stat_bonus(value);
    let proficiency_bonus = if proficient { PROFICIENCY_BONUS } else { 0 };
    let total = die + stat_bonus + proficiency_bonus + modifier;
    Roll { stat, proficiency, die, stat_bonus, proficiency_bonus, modifier, total, outcome: outcome(die, total) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn d20_covers_one_to_twenty_evenly() {
        let mut counts = [0u32; 21];
        for i in 0..20_000 {
            counts[d20(1234, i) as usize] += 1;
        }
        assert_eq!(counts[0], 0);
        for c in &counts[1..] {
            assert!((800..1200).contains(c), "uneven distribution: {counts:?}");
        }
    }

    #[test]
    fn rolls_are_deterministic() {
        assert_eq!(d20(7, 3), d20(7, 3));
    }

    #[test]
    fn low_totals_fail_and_naturals_override() {
        assert_eq!(outcome(2, -1), Outcome::Fail);
        assert_eq!(outcome(2, 0), Outcome::Fail);
        assert_eq!(outcome(1, 30), Outcome::Fail);
        assert_eq!(outcome(20, 5), Outcome::Crit);
        assert_eq!(outcome(10, 8), Outcome::Partial);
        assert_eq!(outcome(10, 12), Outcome::Success);
        assert_eq!(outcome(17, 18), Outcome::Crit);
    }

    #[test]
    fn stat_bonus_rounds_down() {
        assert_eq!(stat_bonus(8), -1);
        assert_eq!(stat_bonus(9), -1);
        assert_eq!(stat_bonus(10), 0);
        assert_eq!(stat_bonus(11), 0);
        assert_eq!(stat_bonus(16), 3);
        assert_eq!(stat_bonus(6), -2);
    }
}
