//! What the maps and the fights against the great bosses say about the player, from the log of the game.

use crate::guide::built_in;
use crate::session::{LogEvent, Place, Run};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A wrong portal is no map. In seconds.
const SHORTEST_MAP: u64 = 30;

/// One fight against a boss: all portals into the same arena.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Visit {
    /// The id of the arena.
    pub area: String,
    pub seed: String,
    pub started: u64,
    /// The time in the arena.
    pub seconds: u64,
    pub deaths: u32,
}

/// The name of the boss of an arena.
pub fn boss_of(area: &str, language: &str) -> Option<String> {
    let step = built_in("bosses")?.steps.iter().find(|s| s.area == area && s.boss.is_some())?;
    Some(step.boss.as_ref()?.get(language).to_owned())
}

/// Follows the log for the arenas of the bosses.
#[derive(Debug, Default, Clone)]
pub struct Arena {
    current: Option<Visit>,
    /// When the player entered it, while they are inside.
    inside: Option<u64>,
    last: u64,
}

impl Arena {
    /// The fight that is not over yet.
    pub fn current(&self) -> Option<&Visit> {
        self.current.as_ref()
    }

    fn leave(&mut self, time: u64) {
        if let (Some(since), Some(visit)) = (self.inside.take(), &mut self.current) {
            visit.seconds += time.saturating_sub(since);
        }
    }

    /// Returns the fight that is over. `character` is the player, if known.
    pub fn take(&mut self, time: u64, event: &LogEvent, character: Option<&str>) -> Option<Visit> {
        let before = std::mem::replace(&mut self.last, time);
        match event {
            LogEvent::Start => self.leave(before),
            LogEvent::Area { id, seed, .. } => {
                self.leave(time);
                if boss_of(id, "en").is_some() {
                    let is_same = self.current.as_ref().is_some_and(|v| v.area == *id && v.seed == *seed);
                    let done = if is_same { None } else { self.current.take() };
                    self.current.get_or_insert_with(|| Visit { area: id.clone(), seed: seed.clone(), started: time, ..Visit::default() });
                    self.inside = Some(time);
                    return done;
                }
                // Another map or a trial: no portal leads back
                if Place::of(id) == Place::Trial || crate::session::is_map(id) {
                    return self.current.take();
                }
            }
            LogEvent::Death { character: dead } if self.inside.is_some() && character.is_none_or(|own| own == dead) => {
                self.current.as_mut()?.deaths += 1;
            }
            _ => {}
        }
        None
    }

    /// The game was closed so many seconds after its last line.
    pub fn stop(&mut self, seconds: u64) {
        self.leave(self.last + seconds);
    }

    pub fn finish(&mut self) -> Option<Visit> {
        self.leave(self.last);
        self.current.take()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LevelRow {
    /// The level of the area.
    pub level: u32,
    pub runs: usize,
    pub deaths: u32,
    /// The average, as below.
    pub seconds: f64,
    /// In Exalted Orbs.
    pub loot: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BossRow {
    pub name: String,
    pub fights: usize,
    /// Those without a death. The log does not tell who won.
    pub clean: usize,
    pub deaths: u32,
    pub seconds: f64,
    /// When the last one began.
    pub last: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Default)]
pub struct Atlas {
    pub maps: usize,
    pub seconds: u64,
    pub deaths: u32,
    /// The maps without a death.
    pub clean: usize,
    pub levels: Vec<LevelRow>,
    pub bosses: Vec<BossRow>,
}

/// Sums up all maps and fights. The highest levels and the latest bosses come first.
pub fn atlas<'v>(runs: &[Run], visits: impl IntoIterator<Item = &'v Visit>, language: &str) -> Atlas {
    let maps: Vec<&Run> = runs.iter().filter(|r| r.seconds >= SHORTEST_MAP && boss_of(&r.area, "en").is_none()).collect();
    let mut levels: BTreeMap<u32, Vec<&Run>> = BTreeMap::new();
    for run in &maps {
        levels.entry(run.level).or_default().push(run);
    }
    let average = |sum: f64, count: usize| sum / count.max(1) as f64;
    let levels = levels.into_iter().rev().map(|(level, runs)| LevelRow {
        level,
        runs: runs.len(),
        deaths: runs.iter().map(|r| r.deaths).sum(),
        seconds: average(runs.iter().map(|r| r.seconds as f64).sum(), runs.len()),
        loot: average(runs.iter().map(|r| r.loot).sum(), runs.len()),
    });
    let mut arenas: BTreeMap<&str, Vec<&Visit>> = BTreeMap::new();
    for visit in visits {
        arenas.entry(&visit.area).or_default().push(visit);
    }
    let mut bosses: Vec<BossRow> = arenas
        .into_iter()
        .map(|(area, visits)| BossRow {
            name: boss_of(area, language).unwrap_or_else(|| area.to_owned()),
            fights: visits.len(),
            clean: visits.iter().filter(|v| v.deaths == 0).count(),
            deaths: visits.iter().map(|v| v.deaths).sum(),
            seconds: average(visits.iter().map(|v| v.seconds as f64).sum(), visits.len()),
            last: visits.iter().map(|v| v.started).max().unwrap_or(0),
        })
        .collect();
    bosses.sort_by(|a, b| b.last.cmp(&a.last).then_with(|| a.name.cmp(&b.name)));
    Atlas {
        maps: maps.len(),
        seconds: maps.iter().map(|r| r.seconds).sum(),
        deaths: maps.iter().map(|r| r.deaths).sum(),
        clean: maps.iter().filter(|r| r.deaths == 0).count(),
        levels: levels.collect(),
        bosses,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(id: &str, seed: &str) -> LogEvent {
        LogEvent::Area { id: id.into(), level: 80, seed: seed.into() }
    }

    fn death(name: &str) -> LogEvent {
        LogEvent::Death { character: name.into() }
    }

    #[test]
    fn counts_all_portals_as_one_fight() {
        let mut arena = Arena::default();
        let ash = area("MapUberBoss_Monolith", "7");
        assert_eq!(arena.take(100, &ash, Some("Hero")), None);
        arena.take(130, &death("Friend"), Some("Hero"));
        arena.take(140, &death("Hero"), Some("Hero"));
        arena.take(150, &area("HideoutShoreline", "1"), Some("Hero"));
        arena.take(160, &death("Hero"), Some("Hero"));
        assert_eq!(arena.take(200, &ash, Some("Hero")), None);
        arena.take(260, &area("HideoutShoreline", "1"), Some("Hero"));
        let done = arena.take(300, &area("MapUberBoss_Monolith", "8"), Some("Hero")).unwrap();
        assert_eq!((done.started, done.seconds, done.deaths), (100, 110, 1));
        // A map ends it, and a crash stops its time
        arena.take(310, &LogEvent::Start, None);
        assert_eq!(arena.take(900, &area("MapSavannah", "3"), None).unwrap().seconds, 0);
        assert_eq!(arena.finish(), None);
        arena.take(1000, &area("RitualLeagueBoss", "9"), None);
        arena.stop(25);
        assert_eq!(arena.finish().unwrap().seconds, 25);
    }

    #[test]
    fn sums_up_maps_and_bosses() {
        let run = |area: &str, level, seconds, deaths, loot| Run { area: area.into(), level, seconds, deaths, loot, ..Run::default() };
        let runs = [
            run("MapSavannah", 80, 200, 1, 10.0),
            run("MapMineshaft", 80, 400, 0, 30.0),
            run("MapSavannah", 79, 300, 0, 0.0),
            run("MapSavannah", 79, 5, 0, 0.0),
            run("MapUberBoss_Monolith", 80, 90, 3, 0.0),
        ];
        let visit = |area: &str, started, deaths| Visit { area: area.into(), started, seconds: 60, deaths, ..Visit::default() };
        let visits = [visit("MapUberBoss_Monolith", 5, 3), visit("MapUberBoss_Monolith", 9, 0), visit("RitualLeagueBoss", 7, 0)];
        let all = atlas(&runs, &visits, "de");
        assert_eq!((all.maps, all.seconds, all.deaths, all.clean), (3, 900, 1, 2));
        assert_eq!(all.levels[0], LevelRow { level: 80, runs: 2, deaths: 1, seconds: 300.0, loot: 20.0 });
        assert_eq!(all.levels[1].runs, 1);
        assert_eq!(all.bosses[0], BossRow { name: "Der Richter der Asche".into(), fights: 2, clean: 1, deaths: 3, seconds: 60.0, last: 9 });
        assert_eq!(all.bosses[1].name, "Der König in den Nebeln");
        assert_eq!(atlas(&[], [], "en"), Atlas::default());
    }
}
