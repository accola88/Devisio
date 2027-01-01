//! Follows maps, deaths and loot with the log the game writes. Chat lines in the log are never looked at.

use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq)]
pub enum LogEvent {
    /// The game was started, so the player is nowhere yet.
    Start,
    Area { id: String, level: u32, seed: String },
    /// The name of the area in the language of the game.
    Name(String),
    Level { character: String, level: u32 },
    Death { character: String },
}

/// Reads one line of `Client.txt` and the seconds of its local time.
pub fn read_line(line: &str) -> Option<(u64, LogEvent)> {
    let time = read_time(line.get(..19)?)?;
    if line.ends_with("LOG FILE OPENING *****") {
        return Some((time, LogEvent::Start));
    }
    let text = line.split_once("] ")?.1;
    if let Some(rest) = text.strip_prefix("Generating level ") {
        let (level, rest) = rest.split_once(" area \"")?;
        let (id, rest) = rest.split_once("\" with seed ")?;
        return Some((time, LogEvent::Area { id: id.into(), level: level.parse().ok()?, seed: rest.trim().into() }));
    }
    if let Some(name) = text.strip_prefix("[SCENE] Set Source [") {
        let name = name.trim().strip_suffix(']')?;
        return (!name.starts_with('(')).then(|| (time, LogEvent::Name(name.into())));
    }
    // Lines of the game itself start with a colon, those of players with their name
    let text = text.strip_prefix(": ")?.trim();
    if let Some(character) = ["has been slain.", "wurde getötet."].iter().find_map(|end| text.strip_suffix(end)) {
        return Some((time, LogEvent::Death { character: character.trim().into() }));
    }
    let (who, level) = LEVELS.iter().find_map(|(middle, end)| {
        let (who, level) = text.split_once(middle)?;
        Some((who, level.trim_end_matches('.').strip_suffix(end)?.parse().ok()?))
    })?;
    Some((time, LogEvent::Level { character: who.split_once(" (")?.0.into(), level }))
}

/// What stands before and after the new level in each language of the game, after the class in brackets.
const LEVELS: &[(&str, &str)] = &[
    (") is now level ", ""),
    (") ist jetzt Stufe ", ""),
    (") vient de passer au niveau ", ""),
    (") es ahora nivel ", ""),
    (") chegou ao nível ", ""),
    (") достигает ", " уровня"),
    (")의 레벨이 ", "이(가) 되었습니다"),
    (")は現在レベル", "です"),
    (") 現在等級 ", ""),
];

/// `2026/12/27 22:20:59` as seconds, only good for differences.
fn read_time(text: &str) -> Option<u64> {
    let number = |from: usize, to: usize| text.get(from..to)?.parse::<i64>().ok();
    let (year, month, day) = (number(0, 4)?, number(5, 7)?, number(8, 10)?);
    // Days since 1970 in the Gregorian calendar, with years that start in March
    let (y, m) = if month > 2 { (year, month - 3) } else { (year - 1, month + 9) };
    let days = 365 * y + y / 4 - y / 100 + y / 400 + (153 * m + 2) / 5 + day - 1 - 719_468;
    u64::try_from(days * 86_400 + number(11, 13)? * 3600 + number(14, 16)? * 60 + number(17, 19)?).ok()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Run {
    pub name: String,
    pub area: String,
    pub level: u32,
    pub seed: String,
    pub started: u64,
    /// Time in the map itself, without the hideout.
    pub seconds: u64,
    pub deaths: u32,
    /// In Exalted Orbs.
    pub loot: f64,
    /// When the session of the run began.
    pub session: u64,
    /// What the user calls the way they played, or empty.
    #[serde(default)]
    pub strategy: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Loot {
    pub time: u64,
    pub name: String,
    pub count: u32,
    /// The value of all of them in Exalted Orbs.
    pub value: f64,
    pub map: String,
    /// When the session began.
    pub session: u64,
    #[serde(default)]
    pub strategy: String,
}

/// What an area is for the player.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Place {
    /// Maps, the campaign and everything else with monsters.
    World,
    Town,
    Trial,
    Hideout,
}

impl Place {
    pub fn of(area: &str) -> Self {
        // The entrances of the trials belong to them
        const TRIALS: &[&str] = &["G2_13", "G3_10", "G3_10_Airlock"];
        if area.starts_with("Hideout") {
            Self::Hideout
        // Camps such as `Map_HildaCampsite`
        } else if area.to_ascii_lowercase().contains("town") || area.starts_with("Map_") {
            Self::Town
        } else if TRIALS.contains(&area) || area.starts_with("Sanctum") || area.starts_with("Ultimatum") {
            Self::Trial
        } else {
            Self::World
        }
    }
}

/// Where the time of a session went, in seconds.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Times {
    pub world: u64,
    pub town: u64,
    pub trial: u64,
    pub hideout: u64,
}

impl Times {
    pub fn total(&self) -> u64 {
        self.world + self.town + self.trial + self.hideout
    }
}

/// Measures the time in each kind of area while the game is open.
#[derive(Debug, Default)]
pub struct Clock {
    place: Option<Place>,
    /// Since when the player is there. `None` while the game is closed or the place is unknown.
    since: Option<Instant>,
    is_open: bool,
    spent: [Duration; 4],
}

impl Clock {
    fn count(&mut self, at: Instant) {
        if let (Some(since), Some(place)) = (self.since.take(), self.place) {
            self.spent[place as usize] += at.saturating_duration_since(since);
        }
        self.since = (self.is_open && self.place.is_some()).then_some(at);
    }

    /// The player is somewhere else, or nowhere in the menu of the game.
    pub fn enter(&mut self, place: Option<Place>, at: Instant) {
        self.count(at);
        self.place = place;
        self.count(at);
    }

    pub fn open(&mut self, at: Instant) {
        self.is_open = true;
        self.count(at);
    }

    pub fn close(&mut self, at: Instant) {
        self.is_open = false;
        self.count(at);
    }

    /// Starts again at zero, wherever the player is.
    pub fn reset(&mut self, at: Instant) {
        self.count(at);
        self.spent = [Duration::ZERO; 4];
    }

    /// Where the time runs now.
    pub fn running(&self) -> Option<Place> {
        self.place.filter(|_| self.since.is_some())
    }

    pub fn times(&self, at: Instant) -> Times {
        let of = |place: Place| {
            let open = self.since.filter(|_| self.place == Some(place)).map_or(Duration::ZERO, |since| at.saturating_duration_since(since));
            (self.spent[place as usize] + open).as_secs()
        };
        Times { world: of(Place::World), town: of(Place::Town), trial: of(Place::Trial), hideout: of(Place::Hideout) }
    }
}

pub fn is_map(area: &str) -> bool {
    area.starts_with("Map") && Place::of(area) == Place::World
}

pub fn is_safe(area: &str) -> bool {
    area.starts_with("Hideout") || area.to_ascii_lowercase().contains("town")
}

/// So many levels tell who the player is. With more of them a new character would be found late.
const RECENT: usize = 9;

/// Turns the events of the log into map runs.
#[derive(Default, Clone)]
pub struct Tracker {
    pub current: Option<Run>,
    /// Since when the player is in the map, or None outside.
    inside: Option<u64>,
    area: String,
    area_level: u32,
    /// The last level of each character in the log, which has the members of a party too.
    levels: HashMap<String, u32>,
    /// Who got the last levels, the latest at the end.
    recent: VecDeque<String>,
    /// The character that the user chose, or empty to find it.
    pub chosen: String,
    last: u64,
}

impl Tracker {
    /// The character of the player, once the log shows one.
    pub fn character(&self) -> Option<(&str, u32)> {
        let count = |name: &String| self.recent.iter().filter(|r| *r == name).count();
        // Of equal ones the latest
        let likely = || self.recent.iter().max_by_key(|name| count(name));
        let name = self.levels.get_key_value(&self.chosen).map(|(name, _)| name).or_else(likely)?;
        Some((name, self.levels[name]))
    }

    /// Whoever got a level lately, so that the user can choose.
    pub fn characters(&self) -> Vec<&str> {
        let mut names: Vec<&str> = Vec::new();
        self.recent.iter().rev().for_each(|name| if !names.contains(&name.as_str()) { names.push(name) });
        names
    }

    /// The level of the area the player is in, unless that is a town or a hideout.
    pub fn area_level(&self) -> Option<u32> {
        (self.area_level > 0 && !is_safe(&self.area)).then_some(self.area_level)
    }

    fn pause(&mut self, time: u64) {
        if let (Some(since), Some(run)) = (self.inside.take(), &mut self.current) {
            run.seconds += time.saturating_sub(since);
        }
    }

    /// Returns a run that is over.
    pub fn take(&mut self, time: u64, event: LogEvent) -> Option<Run> {
        let before = std::mem::replace(&mut self.last, time);
        match event {
            LogEvent::Start => {
                // After a crash nobody told when the map ended
                self.pause(before);
                (self.area, self.area_level) = (String::new(), 0);
            }
            LogEvent::Area { id, level, seed } => {
                self.area_level = level;
                let mut done = None;
                if Place::of(&id) != Place::World {
                    self.pause(time);
                } else if is_map(&id) {
                    self.pause(time);
                    let is_same = self.current.as_ref().is_some_and(|run| run.seed == seed && run.area == id);
                    if !is_same {
                        done = self.current.take();
                        self.current = Some(Run { area: id.clone(), level, seed, started: time, ..Run::default() });
                    }
                    self.inside = Some(time);
                } else if self.inside.is_none() && self.current.is_some() && !id.starts_with('G') && !id.starts_with('P') {
                    // Back into a part of the map such as an abyss
                    self.inside = Some(time);
                }
                self.area = id;
                return done;
            }
            LogEvent::Name(name) => {
                let area = &self.area;
                if let Some(run) = self.current.as_mut().filter(|run| run.name.is_empty() && run.area == *area) {
                    run.name = name;
                }
            }
            LogEvent::Level { character, level } => {
                self.recent.push_back(character.clone());
                if self.recent.len() > RECENT {
                    self.recent.pop_front();
                }
                self.levels.insert(character, level);
            }
            LogEvent::Death { character } => {
                let is_own = self.character().is_none_or(|own| own.0 == character);
                if let Some(run) = self.current.as_mut().filter(|_| is_own && self.inside.is_some()) {
                    run.deaths += 1;
                }
            }
        }
        None
    }

    /// The game was closed so many seconds after the last line of the log. A new area can go on with the run.
    pub fn stop(&mut self, seconds: u64) {
        self.pause(self.last + seconds);
    }

    /// Ends the run, when Devisio ends or the user starts a new session.
    pub fn finish(&mut self) -> Option<Run> {
        self.pause(self.last);
        self.current.take()
    }
}

/// The share of the experience a character gets in an area, in percent. The formula is the one of Exiled Exchange 2,
/// which players measured up to area level 70, so above that it is an estimate.
pub fn experience(character: u32, area: u32) -> f64 {
    let (character, area) = (f64::from(character), f64::from(area));
    let safe = if area > character { (character / 16.0).floor() + 3.0 } else { 0.0 };
    let difference = ((area - character).abs() - safe).max(0.0);
    let share = ((character + 5.0) / (character + 5.0 + difference.powf(2.5))).powf(1.3);
    share.max(0.01) * 100.0
}

/// The highest area level that gives a character its full experience.
pub fn highest_area(character: u32) -> u32 {
    character + character / 16 + 3
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MapValue {
    pub name: String,
    pub runs: usize,
    pub loot: f64,
    pub minutes: f64,
}

/// The average loot and time of each map, the best first.
pub fn by_map(runs: &[Run]) -> Vec<MapValue> {
    let mut maps: HashMap<&str, Vec<&Run>> = HashMap::new();
    for run in runs {
        let name = if run.name.is_empty() { &run.area } else { &run.name };
        maps.entry(name).or_default().push(run);
    }
    let average = |runs: &[&Run], value: fn(&Run) -> f64| runs.iter().map(|r| value(r)).sum::<f64>() / runs.len() as f64;
    let mut out: Vec<MapValue> = maps
        .into_iter()
        .map(|(name, runs)| MapValue {
            name: name.into(),
            runs: runs.len(),
            loot: average(&runs, |r| r.loot),
            minutes: average(&runs, |r| r.seconds as f64 / 60.0),
        })
        .collect();
    out.sort_by(|a, b| b.loot.total_cmp(&a.loot).then_with(|| a.name.cmp(&b.name)));
    out
}

/// What an area gave at one level, over all sessions.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Yield {
    pub name: String,
    pub level: u32,
    pub runs: usize,
    /// In Exalted Orbs, for an hour in the area itself.
    pub per_hour: f64,
}

/// The loot of each area and level, the best area first. Runs of a few seconds, such as a wrong portal, do not count.
pub fn yields(runs: &[Run]) -> Vec<Yield> {
    let mut areas: HashMap<(&str, u32), (usize, f64, u64)> = HashMap::new();
    for run in runs.iter().filter(|r| r.seconds >= 30) {
        let name = if run.name.is_empty() { &run.area } else { &run.name };
        let sum = areas.entry((name, run.level)).or_default();
        *sum = (sum.0 + 1, sum.1 + run.loot, sum.2 + run.seconds);
    }
    let one = |((name, level), (runs, loot, seconds)): ((&str, u32), (usize, f64, u64))| Yield {
        name: name.into(),
        level,
        runs,
        per_hour: loot / seconds as f64 * 3600.0,
    };
    let mut out: Vec<Yield> = areas.into_iter().map(one).collect();
    out.sort_by(|a, b| b.per_hour.total_cmp(&a.per_hour).then_with(|| (&a.name, a.level).cmp(&(&b.name, b.level))));
    out
}

/// How a way to play did over all sessions, with what it cost.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Strategy {
    pub name: String,
    pub runs: usize,
    pub deaths: u32,
    /// Time in the maps.
    pub seconds: u64,
    /// In Exalted Orbs, as all other values here.
    pub earned: f64,
    pub spent: f64,
    pub per_map: Option<f64>,
    pub per_hour: Option<f64>,
}

/// The named strategies, the best hour first. Below ten minutes an hour is a guess, so there is none.
pub fn strategies(runs: &[Run], loot: &[Loot]) -> Vec<Strategy> {
    let mut all: HashMap<&str, Strategy> = HashMap::new();
    fn of<'a, 'm>(all: &'m mut HashMap<&'a str, Strategy>, name: &'a str) -> &'m mut Strategy {
        let empty = Strategy { name: name.into(), runs: 0, deaths: 0, seconds: 0, earned: 0.0, spent: 0.0, per_map: None, per_hour: None };
        all.entry(name).or_insert(empty)
    }
    for run in runs.iter().filter(|r| !r.strategy.is_empty()) {
        let sum = of(&mut all, &run.strategy);
        // A wrong portal is no map, but its time counts
        (sum.runs, sum.deaths, sum.seconds) = (sum.runs + usize::from(run.seconds >= 30), sum.deaths + run.deaths, sum.seconds + run.seconds);
    }
    for entry in loot.iter().filter(|l| !l.strategy.is_empty()) {
        let sum = of(&mut all, &entry.strategy);
        if entry.value < 0.0 { sum.spent -= entry.value } else { sum.earned += entry.value }
    }
    let mut out: Vec<Strategy> = all.into_values().collect();
    for one in &mut out {
        let profit = one.earned - one.spent;
        one.per_map = (one.runs > 0).then(|| profit / one.runs as f64);
        one.per_hour = (one.seconds >= 600).then(|| profit / one.seconds as f64 * 3600.0);
    }
    let rank = |s: &Strategy| s.per_hour.unwrap_or(f64::NEG_INFINITY);
    out.sort_by(|a, b| rank(b).total_cmp(&rank(a)).then_with(|| a.name.cmp(&b.name)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOG: &str = "2026/12/27 22:00:00 1 2caa061b [DEBUG Client 328] Generating level 80 area \"MapRiverside\" with seed 11
2026/12/27 22:00:01 1 775ae813 [INFO Client 328] [SCENE] Set Source [(null)]
2026/12/27 22:00:01 1 775ae813 [INFO Client 328] [SCENE] Set Source [Riverside]
2026/12/27 22:01:00 1 3ef23181 [INFO Client 328] : Hero (Master at Arms) is now level 89
2026/12/27 22:02:00 1 3ef23181 [INFO Client 328] : Friend has been slain.
2026/12/27 22:03:00 1 3ef23181 [INFO Client 328] : Hero has been slain.
2026/12/27 22:03:10 1 3ef23181 [INFO Client 328] Someone: Hero has been slain.
2026/12/27 22:05:00 1 2caa061b [DEBUG Client 328] Generating level 65 area \"HideoutShoreline\" with seed 1
2026/12/27 22:05:01 1 775ae813 [INFO Client 328] [SCENE] Set Source [Shoreline Hideout]
2026/12/27 22:15:00 1 2caa061b [DEBUG Client 328] Generating level 80 area \"MapRiverside\" with seed 11
2026/12/27 22:16:00 1 2caa061b [DEBUG Client 328] Generating level 81 area \"Abyss_Depths3\" with seed 12
2026/12/27 22:17:00 1 2caa061b [DEBUG Client 328] Generating level 65 area \"HideoutShoreline\" with seed 1
2026/12/28 00:00:00 1 2caa061b [DEBUG Client 328] Generating level 79 area \"MapMineshaft\" with seed 13";

    #[test]
    fn knows_the_kind_of_an_area() {
        let of = |ids: &[&str]| ids.iter().map(|id| Place::of(id)).collect::<Vec<_>>();
        assert_eq!(of(&["HideoutShoreline", "G1_town", "G_Endgame_Town", "P3_Town"]), [Place::Hideout, Place::Town, Place::Town, Place::Town]);
        assert_eq!(of(&["Sanctum_4_Foyer_1", "G2_13", "G3_10"]), [Place::Trial; 3]);
        assert_eq!(of(&["MapSavanna", "G1_7", "Abyss_Depths3", "G2_1", "G3_1"]), [Place::World; 5]);
        assert!(is_map("MapSavanna") && !is_map("Map_HildaCampsite"));
    }

    #[test]
    fn measures_the_time_in_each_place() {
        let start = Instant::now();
        let at = |seconds| start + Duration::from_secs(seconds);
        let mut clock = Clock::default();
        // The last area of an old log tells nothing before the game is open
        clock.enter(Some(Place::Hideout), at(0));
        assert_eq!((clock.times(at(50)).total(), clock.running()), (0, None));
        clock.open(at(100));
        clock.open(at(110));
        clock.enter(Some(Place::World), at(160));
        clock.enter(Some(Place::Trial), at(460));
        clock.close(at(480));
        clock.close(at(490));
        assert_eq!(clock.times(at(9000)), Times { world: 300, town: 0, trial: 20, hideout: 60 });
        clock.open(at(9000));
        // The game starts again and shows its menu
        clock.enter(None, at(9002));
        assert_eq!((clock.times(at(9100)).trial, clock.running()), (22, None));
        clock.enter(Some(Place::Town), at(9100));
        clock.reset(at(9200));
        assert_eq!(clock.times(at(9205)), Times { town: 5, ..Times::default() });
    }

    #[test]
    fn a_trial_or_a_crash_ends_the_time_in_the_map() {
        let area = |minute, id: &str| read_line(&format!("2026/12/27 22:{minute:02}:00 1 2caa061b [DEBUG Client 328] Generating level 80 area \"{id}\" with seed 4")).unwrap();
        let mut tracker = Tracker::default();
        let mut take = |(time, event)| tracker.take(time, event);
        take(area(0, "MapRiverside"));
        take(area(2, "Sanctum_1_Foyer_1"));
        take(area(12, "MapRiverside"));
        take(read_line("2026/12/27 22:13:00 1 3ef23181 [INFO Client 328] : Hero has been slain.").unwrap());
        take(read_line("2026/12/27 22:40:00 ***** LOG FILE OPENING *****").unwrap());
        assert_eq!(tracker.area_level(), None);
        assert_eq!(tracker.finish().unwrap().seconds, 180);
    }

    #[test]
    fn compares_strategies() {
        let run = |strategy: &str, seconds, deaths| Run { strategy: strategy.into(), seconds, deaths, ..Run::default() };
        let loot = |strategy: &str, value| Loot { time: 0, name: "x".into(), count: 1, value, map: String::new(), session: 1, strategy: strategy.into() };
        let runs = [run("Breach", 600, 1), run("Breach", 1200, 0), run("Breach", 5, 0), run("Ritual", 400, 0), run("", 9000, 3)];
        let all = strategies(&runs, &[loot("Breach", 100.0), loot("Breach", -40.0), loot("Ritual", 500.0), loot("", 9000.0)]);
        assert_eq!(all.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["Breach", "Ritual"]);
        assert_eq!((all[0].runs, all[0].deaths, all[0].earned, all[0].spent, all[0].per_map), (2, 1, 100.0, 40.0, Some(30.0)));
        assert!((all[0].per_hour.unwrap() - 60.0 / 1805.0 * 3600.0).abs() < 1e-9);
        assert_eq!((all[1].per_hour, all[1].per_map), (None, Some(500.0)));
    }

    #[test]
    fn the_clock_stops_with_the_game() {
        let area = |minute, id: &str| read_line(&format!("2026/12/27 22:{minute:02}:00 1 2caa061b [DEBUG Client 328] Generating level 80 area \"{id}\" with seed 4")).unwrap();
        let mut tracker = Tracker::default();
        let (time, event) = area(0, "MapRiverside");
        tracker.take(time, event);
        tracker.stop(120);
        tracker.stop(9000);
        // Back an hour later, in the same map for five minutes
        let (time, event) = area(50, "MapRiverside");
        assert_eq!(tracker.take(time, event), None);
        let (time, event) = area(55, "HideoutShoreline");
        tracker.take(time, event);
        assert_eq!(tracker.finish().unwrap().seconds, 420);
    }

    #[test]
    fn follows_a_map_run() {
        let mut tracker = Tracker::default();
        let done: Vec<Run> = LOG.lines().filter_map(read_line).filter_map(|(t, e)| tracker.take(t, e)).collect();
        assert_eq!(done.len(), 1);
        let run = &done[0];
        assert_eq!((run.name.as_str(), run.level, run.deaths, run.seconds), ("Riverside", 80, 1, 420));
        assert_eq!(tracker.character(), Some(("Hero", 89)));
        assert_eq!(tracker.finish().unwrap().area, "MapMineshaft");
    }

    #[test]
    fn finds_the_character_of_the_player() {
        let mut tracker = Tracker::default();
        let mut level = |name: &str, level| {
            tracker.take(0, LogEvent::Level { character: name.into(), level });
            tracker.character().map(|(name, level)| (name.to_owned(), level)).unwrap()
        };
        for own in 60..91 {
            assert_eq!(level("Old", own), ("Old".into(), own));
        }
        // Someone in the party
        assert_eq!(level("Friend", 40).0, "Old");
        for own in 2..7 {
            level("New", own);
        }
        assert_eq!(level("New", 7), ("New".into(), 7));
        assert_eq!(tracker.characters(), ["New", "Friend", "Old"]);
        tracker.chosen = "Old".into();
        assert_eq!(tracker.character(), Some(("Old", 90)));
        tracker.chosen = "Unknown".into();
        assert_eq!(tracker.character(), Some(("New", 7)));
    }

    #[test]
    fn works_out_the_experience() {
        assert_eq!(experience(80, 80), 100.0);
        assert_eq!(experience(80, 88), 100.0);
        assert!(experience(90, 80) < 60.0 && experience(20, 80) >= 1.0);
    }

    #[test]
    fn reads_the_time() {
        assert_eq!(read_time("1970/01/02 00:00:01"), Some(86_401));
        assert_eq!(read_time("2024/03/01 00:00:00").unwrap() - read_time("2024/02/28 00:00:00").unwrap(), 2 * 86_400);
        assert_eq!(read_time("not a time at all!!"), None);
    }

    #[test]
    fn reads_a_level_in_every_language() {
        for text in [
            "Hero (Witch) is now level 42",
            "Hero (Hexe) ist jetzt Stufe 42",
            "Hero (Sorcière) vient de passer au niveau 42.",
            "Hero (Bruja) es ahora nivel 42",
            "Hero (Bruxa) chegou ao nível 42",
            "Hero (Ведьма) достигает 42 уровня",
            "Hero (위치)의 레벨이 42이(가) 되었습니다",
            "Hero (ウィッチ)は現在レベル42です",
            "Hero (女巫) 現在等級 42",
        ] {
            let read = read_line(&format!("2026/12/27 22:01:00 1 3ef23181 [INFO Client 328] : {text}"));
            assert_eq!(read.map(|r| r.1), Some(LogEvent::Level { character: "Hero".into(), level: 42 }), "{text}");
        }
    }

    #[test]
    fn knows_the_highest_area_with_full_experience() {
        for level in 1..=100 {
            let highest = highest_area(level);
            assert_eq!(experience(level, highest), 100.0);
            assert!(experience(level, highest + 1) < 100.0);
        }
    }

    #[test]
    fn compares_areas_by_level() {
        let run = |name: &str, level, loot, seconds| Run { area: name.into(), level, loot, seconds, ..Run::default() };
        let all = yields(&[run("A", 79, 10.0, 600), run("A", 79, 20.0, 1200), run("A", 80, 5.0, 60), run("B", 79, 900.0, 5)]);
        assert_eq!(all.len(), 2);
        assert_eq!((all[0].level, all[0].runs, all[0].per_hour), (80, 1, 300.0));
        assert_eq!((all[1].level, all[1].runs, all[1].per_hour), (79, 2, 60.0));
    }

    #[test]
    fn sorts_maps_by_loot() {
        let run = |name: &str, loot| Run { name: name.into(), loot, seconds: 60, ..Run::default() };
        let maps = by_map(&[run("A", 1.0), run("B", 5.0), run("A", 3.0)]);
        assert_eq!((maps[0].name.as_str(), maps[1].loot, maps[1].runs), ("B", 2.0, 2));
    }
}
