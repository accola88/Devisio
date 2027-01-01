//! Keeps the requests within the limits that the trade site sends with each answer. The times are Unix milliseconds, so
//! that all programs of Devisio can share them in a file: the site counts them together.

use serde::{Deserialize, Serialize};
use std::time::Duration;

/// Added to each window, since the server counts a request later than it was sent.
const LATENCY: u64 = 2000;
/// What searches in the background leave free in each window, for the price checks of the user.
const LEFT_FREE: usize = 5;
/// A window from this length on is slow to get free again. The background leaves half of it, or a price check of the user
/// could wait for minutes after the stash was read.
const SLOW_WINDOW: u64 = 300 * 1000;
/// Windows from this length on are for the whole evening, so the background only takes two thirds of them.
const LONG_WINDOW: u64 = 3 * 3600 * 1000;
/// Longer blocks can only come from a wrong clock.
const LONGEST_BLOCK: u64 = 24 * 3600 * 1000;
/// In seconds, after a refusal without a time.
const SHORTEST_BLOCK: u64 = 60;
const FORGET_REFUSAL: u64 = 3600 * 1000;
/// No rule of the site allows nearly as many.
const MOST_REQUESTS: u64 = 100_000;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Rule {
    max: usize,
    window: u64,
    sent: Vec<u64>,
}

impl Rule {
    fn new(max: usize, window: u64) -> Self {
        Self { max, window, sent: Vec::new() }
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct RateLimiter {
    rules: Vec<Rule>,
    blocked_until: u64,
    #[serde(default)]
    blocked_at: u64,
}

impl Default for RateLimiter {
    fn default() -> Self {
        // Until the first answer says more
        Self { rules: vec![Rule::new(1, 5000)], blocked_until: 0, blocked_at: 0 }
    }
}

impl RateLimiter {
    /// For requests that the site does not count in its answers.
    pub fn generous() -> Self {
        Self { rules: vec![Rule::new(10, 10_000)], ..Self::default() }
    }

    /// For all requests together. The site does not tell this limit, and blocks everything for ten minutes although each
    /// of its rules has room. A client that forgets the session of the site was blocked after 27 requests in 48 seconds,
    /// 28 in 74, 31 in 135 and 37 in 248. One that keeps it sent 60 in 229 seconds and 78 in 480 without a block. Where
    /// its limit lies is unknown, so this stays below what was tried.
    pub fn whole() -> Self {
        Self { rules: vec![Rule::new(17, 62_000), Rule::new(55, 302_000), Rule::new(75, 602_000)], ..Self::default() }
    }

    /// Takes the requests that a file knows, but not its rules, which can be those of an older version.
    pub fn keep_rules(&mut self, own: Self) {
        let longest = std::mem::take(&mut self.rules).into_iter().map(|rule| rule.sent).max_by_key(Vec::len).unwrap_or_default();
        self.rules = own.rules.into_iter().map(|rule| Rule { sent: longest.clone(), ..rule }).collect();
    }

    /// How many requests of the last minutes it knows, to learn from a block that the site did not announce.
    pub fn counts(&self, now: u64) -> String {
        let sent = self.rules.iter().map(|rule| &rule.sent).max_by_key(|sent| sent.len());
        let within = |seconds: u64| sent.map_or(0, |sent| sent.iter().filter(|at| now.saturating_sub(**at) < seconds * 1000).count());
        [30, 60, 120, 180, 300, 600].map(|seconds| format!("{} in {seconds} s", within(seconds))).join(", ")
    }

    /// Whether more than half of a window is used up.
    pub fn is_scarce(&self, now: u64) -> bool {
        self.rules.iter().any(|rule| rule.wait(now, rule.max.div_ceil(2)) > 0)
    }

    /// Whether the numbers can come from the site. A damaged file can hold anything.
    pub fn is_sane(&self) -> bool {
        let is_sane = |rule: &Rule| rule.max >= 1 && rule.window <= LONGEST_BLOCK && rule.sent.len() <= 1_000_000;
        !self.rules.is_empty() && self.rules.iter().all(is_sane)
    }

    /// How long the next request must wait.
    pub fn wait(&self, now: u64) -> Duration {
        self.wait_for(now, |rule| rule.max)
    }

    /// The same for a request in the background, which leaves room for what the user asks for.
    pub fn background_wait(&self, now: u64) -> Duration {
        self.wait_for(now, |rule| match rule.max {
            max if rule.window >= LONG_WINDOW => max * 2 / 3,
            max if rule.window >= SLOW_WINDOW => max / 2,
            max if max > 2 * LEFT_FREE => max - LEFT_FREE,
            max => max,
        })
    }

    fn wait_for(&self, now: u64, max: impl Fn(&Rule) -> usize) -> Duration {
        // With a block from the future the clock was set back, and the block is over or comes again with the next answer
        let is_real = self.blocked_at <= now && self.blocked_until.saturating_sub(self.blocked_at) <= LONGEST_BLOCK;
        let blocked = if is_real { self.blocked_until.saturating_sub(now) } else { 0 };
        Duration::from_millis(self.rules.iter().map(|rule| rule.wait(now, max(rule).max(1))).fold(blocked, u64::max))
    }

    /// After the clock was set back, what lies in the future now counts as from this moment. So a wait can last longer than
    /// needed, but never less.
    pub fn follow_clock(&mut self, now: u64) {
        for rule in &mut self.rules {
            rule.sent.iter_mut().for_each(|at| *at = (*at).min(now));
        }
        if self.blocked_at > now {
            let length = self.blocked_until.saturating_sub(self.blocked_at);
            (self.blocked_at, self.blocked_until) = (now, now.saturating_add(length.min(LONGEST_BLOCK)));
        }
    }

    pub fn sent(&mut self, now: u64) {
        for rule in &mut self.rules {
            rule.forget_old(now);
            rule.sent.push(now);
        }
    }

    /// Reads the limits of an answer. `header` returns a header by its name in lower case.
    pub fn answered(&mut self, now: u64, header: impl Fn(&str) -> Option<String>) {
        if let Some(seconds) = header("retry-after").and_then(|v| v.trim().parse().ok()) {
            self.block(now, seconds);
        }
        let Some(names) = header("x-rate-limit-rules") else { return };
        let mut rules = Vec::new();
        for name in names.split(',').map(|n| n.trim().to_lowercase()) {
            let limits = header(&format!("x-rate-limit-{name}"));
            let states = header(&format!("x-rate-limit-{name}-state"));
            let (Some(limits), Some(states)) = (limits, states) else { continue };
            for (limit, state) in limits.split(',').zip(states.split(',')) {
                let (Some([max, window, _]), Some([hits, _, blocked])) = (numbers(limit), numbers(state)) else {
                    log::warn!("cannot read the rate limit {limit} with the state {state}");
                    continue;
                };
                if blocked > 0 {
                    self.block(now, blocked);
                }
                let window = window.saturating_mul(1000).saturating_add(LATENCY);
                if !(1..=MOST_REQUESTS).contains(&max) || window > LONGEST_BLOCK {
                    log::warn!("the rate limit {limit} cannot be right");
                    continue;
                }
                rules.push(self.updated(now, max as usize, window, hits as usize));
            }
        }
        if !rules.is_empty() {
            self.rules = rules;
        }
    }

    /// The site refused a request. When it does not say for how long, each refusal doubles the wait. `has_rules` tells
    /// that the answer had the limits, so the wait follows from them.
    pub fn refused(&mut self, now: u64, has_rules: bool) {
        if self.blocked_until <= now && !(has_rules && self.wait(now) > Duration::ZERO) {
            let last = self.blocked_until.saturating_sub(self.blocked_at) / 1000;
            let is_again = self.blocked_at <= now && now.saturating_sub(self.blocked_until) < FORGET_REFUSAL;
            self.block(now, if is_again { (last * 2).clamp(SHORTEST_BLOCK, 3600) } else { SHORTEST_BLOCK });
        }
    }

    fn block(&mut self, now: u64, seconds: u64) {
        let until = now.saturating_add(seconds.saturating_mul(1000).min(LONGEST_BLOCK));
        if until > self.blocked_until || self.blocked_at > now {
            (self.blocked_at, self.blocked_until) = (now, until);
        }
    }

    fn updated(&self, now: u64, max: usize, window: u64, hits: usize) -> Rule {
        // A new rule takes over what the client sent, and the server may count requests of other programs too
        let known = self.rules.iter().find(|r| r.max == max && r.window == window);
        let mut rule = Rule { sent: known.map(|r| r.sent.clone()).unwrap_or_default(), ..Rule::new(max, window) };
        rule.forget_old(now);
        while rule.sent.len() < hits.min(max * 2) {
            rule.sent.push(now);
        }
        rule
    }
}

impl Rule {
    /// Also those from the future, which come from a clock that was set back.
    fn forget_old(&mut self, now: u64) {
        self.sent.retain(|at| *at <= now && now - *at < self.window);
    }

    fn wait(&self, now: u64, max: usize) -> u64 {
        let mut free_at: Vec<u64> = self.sent.iter().filter(|at| **at <= now).map(|at| at.saturating_add(self.window).saturating_sub(now)).filter(|wait| *wait > 0).collect();
        free_at.sort_unstable();
        free_at.len().checked_sub(max).map_or(0, |over| free_at[over])
    }
}

fn numbers(entry: &str) -> Option<[u64; 3]> {
    let mut parts = entry.trim().split(':').map(|n| n.parse().ok());
    Some([parts.next()??, parts.next()??, parts.next()??])
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 1_800_000_000_000;

    fn headers(limit: &str, state: &str) -> impl Fn(&str) -> Option<String> {
        let (limit, state) = (limit.to_owned(), state.to_owned());
        move |name| match name {
            "x-rate-limit-rules" => Some("Ip".into()),
            "x-rate-limit-ip" => Some(limit.clone()),
            "x-rate-limit-ip-state" => Some(state.clone()),
            _ => None,
        }
    }

    #[test]
    fn waits_when_the_window_is_full() {
        let (mut limiter, now) = (RateLimiter::default(), NOW);
        assert_eq!(limiter.wait(now), Duration::ZERO);
        limiter.sent(now);
        limiter.answered(now, headers("2:10:60,5:60:300", "1:10:0,1:60:0"));
        assert_eq!(limiter.wait(now), Duration::ZERO);
        limiter.sent(now);
        assert_eq!(limiter.wait(now), Duration::from_secs(12));
        assert_eq!(limiter.wait(now + 12_000), Duration::ZERO);
    }

    #[test]
    fn counts_requests_of_other_programs() {
        let (mut limiter, now) = (RateLimiter::default(), NOW);
        limiter.answered(now, headers("5:10:60", "5:10:0"));
        assert_eq!(limiter.wait(now), Duration::from_secs(12));
    }

    #[test]
    fn the_background_leaves_room_for_the_user() {
        let (mut limiter, now) = (RateLimiter::default(), NOW);
        limiter.answered(now, headers("5:10:60,30:300:300,600:21600:3600", "4:10:0,14:300:0,14:21600:0"));
        assert_eq!(limiter.background_wait(now), Duration::ZERO);
        limiter.sent(now);
        assert_eq!((limiter.wait(now), limiter.background_wait(now)), (Duration::from_secs(12), Duration::from_secs(302)));
        limiter.answered(now, headers("600:21600:3600", "399:21600:0"));
        assert_eq!(limiter.background_wait(now), Duration::ZERO);
        limiter.sent(now);
        assert_eq!((limiter.wait(now), limiter.background_wait(now)), (Duration::ZERO, Duration::from_secs(21602)));
    }

    #[test]
    fn a_price_check_of_the_user_fits_in_after_a_long_reading() {
        let mut limiter = RateLimiter::whole();
        // The stash sends as much as it may
        for now in (0..200).map(|second| NOW + second * 1000) {
            if limiter.background_wait(now).is_zero() {
                limiter.sent(now);
            }
        }
        // Nine checks of three requests over the next two minutes
        for now in (0..27).map(|n| NOW + 200_000 + n * 4500) {
            assert_eq!(limiter.wait(now), Duration::ZERO, "after {} s", (now - NOW) / 1000);
            limiter.sent(now);
        }
    }

    #[test]
    fn keeps_its_own_rules_for_all_requests() {
        let (mut old, now) = (RateLimiter { rules: vec![Rule::new(25, 65_000)], ..RateLimiter::default() }, NOW);
        (0..25).for_each(|n| old.sent(now + n));
        assert_eq!(old.wait(now + 70_000), Duration::ZERO);
        old.keep_rules(RateLimiter::whole());
        assert_eq!(old.wait(now + 50_000), Duration::from_millis(12_008));
        assert_eq!(old.background_wait(now + 50_000), Duration::from_millis(12_013));
        assert!(old.is_scarce(now + 50_000) && !old.is_scarce(now + 70_000));
        assert!(old.counts(now + 70_000).starts_with("0 in 30 s, 0 in 60 s, 25 in 120 s"));
        (0..30).for_each(|n| old.sent(now + 70_000 + n * 3000));
        assert_eq!(old.wait(now + 230_000), Duration::from_secs(72));
    }

    #[test]
    fn stays_silent_while_the_server_blocks() {
        let (mut limiter, now) = (RateLimiter::default(), NOW);
        limiter.answered(now, headers("5:10:60", "6:10:60"));
        assert_eq!(limiter.wait(now), Duration::from_secs(60));
        limiter.answered(now, |name| (name == "retry-after").then(|| "90".into()));
        assert_eq!(limiter.wait(now), Duration::from_secs(90));
    }

    #[test]
    fn a_very_long_block_still_blocks() {
        let mut limiter = RateLimiter::whole();
        limiter.answered(NOW, |name| (name == "retry-after").then(|| "90000".into()));
        assert_eq!(limiter.wait(NOW), Duration::from_millis(LONGEST_BLOCK));
    }

    #[test]
    fn a_changed_clock_does_not_block() {
        let mut limiter = RateLimiter::default();
        limiter.sent(NOW + 3_600_000);
        limiter.answered(NOW + 30 * LONGEST_BLOCK, |name| (name == "retry-after").then(|| "60".into()));
        assert_eq!(limiter.wait(NOW), Duration::ZERO);

        let mut ahead = RateLimiter::default();
        let retry = |name: &str| (name == "retry-after").then(|| "60".to_owned());
        ahead.answered(NOW + 7_200_000, retry);
        assert_eq!(ahead.wait(NOW + 7_200_000), Duration::from_secs(60));
        assert_eq!(ahead.wait(NOW), Duration::ZERO);
        ahead.follow_clock(NOW);
        assert_eq!(ahead.wait(NOW), Duration::from_secs(60), "the block goes on");
        ahead.answered(NOW, retry);
        assert_eq!(ahead.wait(NOW), Duration::from_secs(60));
    }

    #[test]
    fn a_damaged_file_is_not_trusted() {
        let read = |text: &str| serde_json::from_str::<RateLimiter>(text).unwrap();
        assert!(RateLimiter::default().is_sane());
        assert!(read(r#"{"rules":[{"max":5,"window":11000,"sent":[]}],"blocked_until":0}"#).is_sane());
        assert!(!read(r#"{"rules":[],"blocked_until":0}"#).is_sane());
        assert!(!read(r#"{"rules":[{"max":0,"window":11000,"sent":[1]}],"blocked_until":0}"#).is_sane());
        assert!(!read(r#"{"rules":[{"max":5,"window":18446744073709551615,"sent":[]}],"blocked_until":0}"#).is_sane());
    }

    #[test]
    fn waits_after_a_refusal_without_a_time() {
        let mut limiter = RateLimiter::default();
        limiter.sent(NOW);
        limiter.refused(NOW, true);
        assert_eq!(limiter.wait(NOW), Duration::from_secs(5));
        limiter.refused(NOW, false);
        assert_eq!(limiter.wait(NOW), Duration::from_secs(60));
        limiter.refused(NOW + 61_000, false);
        assert_eq!(limiter.wait(NOW + 61_000), Duration::from_secs(120));
        // Much later it counts as the first one again
        limiter.refused(NOW + 10_000_000, true);
        assert_eq!(limiter.wait(NOW + 10_000_000), Duration::from_secs(60));
        // What the site says goes first
        limiter.block(NOW + 20_000_000, 7);
        limiter.refused(NOW + 20_000_000, false);
        assert_eq!(limiter.wait(NOW + 20_000_000), Duration::from_secs(7));
    }

    #[test]
    fn leaves_out_rules_that_cannot_be_right() {
        let mut limiter = RateLimiter::default();
        for (limit, state) in [("1000000000000:10:60", "1000000000000:10:0"), ("0:10:60", "0:10:0"), ("5:99999999999:60", "5:99999999999:0")] {
            limiter.answered(NOW, headers(limit, state));
            assert_eq!((limiter.rules.len(), limiter.rules[0].max, limiter.wait(NOW)), (1, 1, Duration::ZERO));
        }
    }
}
