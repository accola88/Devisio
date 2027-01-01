//! What Devisio remembers for the user: sessions with their loot, wealth, watched items, gear, notes and profiles.

use crate::wealth::{Wealth, WealthView};
use devisio_core::atlas::{atlas, Arena, Atlas, Visit};
use devisio_core::pricing::{FilterEdit, Options};
use devisio_core::compare::Equipped;
use devisio_core::config::Config;
use devisio_core::history::{History, Point};
use devisio_core::lookup::Subject;
use devisio_core::sales::{self, Sale};
use devisio_core::session::{by_map, experience, highest_area, is_map, read_line, strategies, yields, Clock, LogEvent, Loot, MapValue, Place as Kind, Run, Strategy, Times, Tracker, Yield};
use devisio_core::stash::StashItem;
use devisio_core::store::Store;
use devisio_core::totals::Character;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const PRICES: &str = "prices.ndjson";
const RUNS: &str = "runs.ndjson";
const VISITS: &str = "bosses.ndjson";
const LOOT: &str = "loot.ndjson";
const WEALTH: &str = "wealth.json";
const SALES: &str = "sales.json";
const SESSION_TIMES: &str = "sessions.ndjson";
const STRATEGY: &str = "strategy.json";
const UNFINISHED: &str = "unfinished.json";
/// Marks the entry that takes another one back.
const UNDONE: &str = "↶ ";
/// When the game was closed for so long, a new session starts with it. A crash or an update takes less.
const NEW_SESSION_AFTER: Duration = Duration::from_secs(30 * 60);
/// A wrong portal is no map. In seconds.
const SHORTEST_MAP: u64 = 30;
const SHORTEST_FIGHT: u64 = 10;
/// A few minutes say nothing about an hour. In seconds.
const LEAST_TIME: u64 = 600;
/// Past sessions the interface shows.
const SESSIONS: usize = 30;
/// A shorter session without maps and loot is not worth keeping, in seconds.
const SHORTEST_SESSION: u64 = 60;
/// Sales the interface shows.
const SHOWN_SALES: usize = 500;

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// An item whose price the user wants to check again.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Watched {
    pub name: String,
    pub league: String,
    /// Empty for something the user looked up by its name.
    pub text: String,
    #[serde(default)]
    pub subject: Option<Subject>,
    /// Where the user sorted it in, or empty.
    #[serde(default)]
    pub folder: String,
    pub filters: Vec<FilterEdit>,
    pub options: Options,
    /// In Exalted Orbs.
    pub price: Option<f64>,
    /// The price of the check before.
    pub before: Option<f64>,
    /// The last price came from slightly other items, or from few sellers.
    #[serde(default)]
    pub is_rough: bool,
    pub time: u64,
}

impl Watched {
    /// Tells it from the others.
    pub fn key(&self) -> String {
        self.subject.as_ref().map_or_else(|| self.text.clone(), Subject::id)
    }
}

/// The items the user wears, from Path of Building or put on one by one.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Gear {
    pub worn: Vec<Equipped>,
    /// The class and level of an imported build.
    pub build: Option<(String, u32)>,
    #[serde(default)]
    pub unread: Vec<String>,
    /// What the build has besides the gear.
    #[serde(default)]
    pub character: Option<Character>,
    /// The user wears other items than in the build, so the damage it tells is no longer right.
    #[serde(default)]
    pub changed: bool,
}

/// The time of a session that is over.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Ended {
    session: u64,
    times: Times,
}

/// What is not over yet, kept in case that Devisio ends without a word, as with the end of the desktop session.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Unfinished {
    run: Option<Run>,
    visit: Option<Visit>,
    times: Option<Ended>,
}

/// What the items for sale are worth now, in Exalted Orbs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StashWorth {
    pub now: f64,
    /// What was there at the start of the session, at the prices of now. So a change of the market is no gain.
    pub start: Option<f64>,
}

#[derive(Debug, Serialize)]
struct StashGain {
    value: f64,
    /// The change since the start of the session, with what was sold and bought in between.
    gain: Option<f64>,
    per_hour: Option<f64>,
    per_map: Option<f64>,
}

#[derive(Debug, Serialize)]
pub struct JournalView<'a> {
    watched: &'a [Watched],
    gear: &'a Gear,
    session: SessionView<'a>,
    /// A session that is over, which the user looks at.
    opened: Option<SessionView<'a>>,
    past: Vec<PastView>,
    yields: Vec<Yield>,
    atlas: Atlas,
    /// How the user plays now, by a name of their own, or empty.
    strategy: &'a str,
    strategies: Vec<Strategy>,
    wealth: WealthView<'a>,
    /// The newest first, each with its number for a request.
    sales: Vec<(usize, &'a Sale)>,
    notes: &'a [Note],
    profiles: Vec<&'a String>,
}

#[derive(Debug, Serialize)]
struct SessionView<'a> {
    /// When it began, or 0.
    started: u64,
    /// The time in the game.
    seconds: u64,
    times: Times,
    /// Where the time runs now. `None` while the game is closed.
    running: Option<Kind>,
    maps: usize,
    /// How many of them count for the averages.
    #[serde(skip)]
    whole: usize,
    maps_per_hour: Option<f64>,
    /// The average of the maps that are over, in seconds.
    map_seconds: Option<f64>,
    loot_per_map: Option<f64>,
    stash: Option<StashGain>,
    /// The maps that are over, the newest first.
    runs: Vec<&'a Run>,
    deaths: u32,
    loot: f64,
    per_hour: Option<f64>,
    by_map: Vec<MapValue>,
    current: Option<&'a Run>,
    entries: Vec<&'a Loot>,
    character: Option<(&'a str, u32)>,
    /// Whoever got a level lately, the player and others.
    characters: Vec<&'a str>,
    /// The share of the experience in the current map, in percent.
    experience: Option<f64>,
    /// Where the player is and what the character gets there. `None` in towns and before the log tells both.
    place: Option<Place>,
    /// The experience in the areas around the level of the character, in percent.
    table: Vec<(u32, f64)>,
}

#[derive(Debug, Serialize)]
struct Place {
    level: u32,
    /// In percent.
    experience: f64,
    /// The highest area level without a penalty.
    highest: u32,
}

#[derive(Debug, Serialize)]
struct PastView {
    started: u64,
    /// `None` for sessions from before Devisio measured it.
    seconds: Option<u64>,
    maps: usize,
    deaths: u32,
    loot: f64,
    best: Option<String>,
}

/// Too short a time says nothing.
fn per_hour(amount: f64, seconds: u64) -> Option<f64> {
    (seconds >= LEAST_TIME).then(|| amount / seconds as f64 * 3600.0)
}

impl<'a> SessionView<'a> {
    /// What each session has, with the newest maps and loot first.
    fn of(started: u64, times: Times, runs: Vec<&'a Run>, current: Option<&'a Run>, entries: Vec<&'a Loot>) -> Self {
        let whole: Vec<u64> = runs.iter().map(|r| r.seconds).filter(|s| *s >= SHORTEST_MAP).collect();
        let per_map = |amount: f64| (!whole.is_empty()).then(|| amount / whole.len() as f64);
        let loot = entries.iter().map(|l| l.value).sum::<f64>();
        let seconds = times.total();
        let oldest_first: Vec<Run> = runs.iter().rev().map(|r| (*r).clone()).collect();
        Self {
            started,
            seconds,
            times,
            running: None,
            maps: runs.len() + usize::from(current.is_some()),
            whole: whole.len(),
            maps_per_hour: per_hour(whole.len() as f64, seconds).filter(|_| !whole.is_empty()),
            map_seconds: per_map(whole.iter().sum::<u64>() as f64),
            loot_per_map: per_map(loot),
            stash: None,
            deaths: runs.iter().copied().chain(current).map(|r| r.deaths).sum(),
            loot,
            per_hour: per_hour(loot, seconds),
            by_map: by_map(&oldest_first),
            runs,
            current,
            entries,
            character: None,
            characters: Vec::new(),
            experience: None,
            place: None,
            table: Vec::new(),
        }
    }
}

/// Leaves out entries that the user took back, together with the entries that say so.
fn without_undone(all: Vec<Loot>) -> Vec<Loot> {
    let mut kept: Vec<Loot> = Vec::new();
    for loot in all {
        let undone = loot.name.strip_prefix(UNDONE);
        if undone.is_some_and(|name| kept.last().is_some_and(|l| l.name == name && l.session == loot.session)) {
            kept.pop();
        } else {
            kept.push(loot);
        }
    }
    kept
}

/// One sheet of the user's notes.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Note {
    /// Never used again for another one, since a widget can show it.
    pub id: u32,
    pub name: String,
    pub text: String,
}

#[derive(Default, Deserialize)]
#[serde(untagged)]
enum StoredNotes {
    Sheets(Vec<Note>),
    /// From before there were several.
    Single(String),
    #[default]
    None,
}

impl StoredNotes {
    /// There is always at least one.
    fn sheets(self) -> Vec<Note> {
        let first = |text| vec![Note { id: 1, name: String::new(), text }];
        match self {
            Self::Sheets(all) if !all.is_empty() => all,
            Self::Single(text) => first(text),
            Self::Sheets(_) | Self::None => first(String::new()),
        }
    }
}

pub struct Journal {
    store: Store,
    pub history: History,
    pub watched: Vec<Watched>,
    pub gear: Gear,
    pub notes: Vec<Note>,
    pub profiles: BTreeMap<String, Config>,
    pub wealth: Wealth,
    sales: Vec<Sale>,
    strategy: String,
    tracker: Tracker,
    runs: Vec<Run>,
    arena: Arena,
    visits: Vec<Visit>,
    loot: Vec<Loot>,
    /// When the session began, or 0 before its first map or loot.
    session: u64,
    clock: Clock,
    ended: Vec<Ended>,
    /// One that is over, while the user looks at it.
    opened: Option<u64>,
    /// When the game was closed.
    closed: Option<Instant>,
    /// When the last new line of the log came.
    heard: Option<Instant>,
    /// What the file about it has.
    unfinished: Unfinished,
}

impl Journal {
    pub fn new(store: Store) -> Self {
        Self {
            history: History::new(store.list::<Point>(PRICES)),
            watched: store.load("watched.json"),
            gear: store.load("gear.json"),
            notes: store.load::<StoredNotes>("notes.json").sheets(),
            profiles: store.load("profiles.json"),
            wealth: store.load(WEALTH),
            sales: store.load(SALES),
            strategy: store.load(STRATEGY),
            tracker: Tracker::default(),
            runs: store.list(RUNS),
            arena: Arena::default(),
            visits: store.list(VISITS),
            loot: without_undone(store.list(LOOT)),
            session: 0,
            clock: Clock::default(),
            ended: store.list(SESSION_TIMES),
            opened: None,
            closed: None,
            heard: None,
            unfinished: store.load(UNFINISHED),
            store,
        }
    }

    fn keep(result: std::io::Result<()>) {
        if let Err(e) = result {
            log::error!("cannot store the journal: {e}");
        }
    }

    pub fn save_watched(&self) {
        Self::keep(self.store.save("watched.json", &self.watched));
    }

    pub fn save_wealth(&self) {
        Self::keep(self.store.save_small(WEALTH, &self.wealth));
    }

    pub fn save_gear(&self) {
        Self::keep(self.store.save("gear.json", &self.gear));
    }

    pub fn save_profiles(&self) {
        Self::keep(self.store.save("profiles.json", &self.profiles));
    }

    /// Changes a sheet, or makes one with a new id.
    pub fn set_note(&mut self, id: u32, name: Option<String>, text: Option<String>) {
        let at = self.notes.iter().position(|n| n.id == id).unwrap_or_else(|| {
            self.notes.push(Note { id, ..Note::default() });
            self.notes.len() - 1
        });
        let note = &mut self.notes[at];
        note.name = name.unwrap_or_else(|| std::mem::take(&mut note.name));
        note.text = text.unwrap_or_else(|| std::mem::take(&mut note.text));
        self.save_notes();
    }

    /// The last one only gets empty.
    pub fn drop_note(&mut self, id: u32) {
        if let [only] = self.notes.as_mut_slice() {
            (only.name, only.text) = (String::new(), String::new());
        } else {
            self.notes.retain(|n| n.id != id);
        }
        self.save_notes();
    }

    fn save_notes(&self) {
        Self::keep(self.store.save("notes.json", &self.notes));
    }

    pub fn add_price(&mut self, point: &Point) {
        if self.history.add(point) {
            Self::keep(self.store.append(PRICES, point));
        }
    }

    fn begin(&mut self) {
        if self.session == 0 {
            // The second tells a session from the others, so two of them must not have the same one
            let newest = self.runs.iter().map(|r| r.session).chain(self.loot.iter().map(|l| l.session)).max().unwrap_or(0);
            self.session = now().max(newest + 1);
        }
    }

    /// The number of the session, or 0. It is another one after each start.
    pub fn session(&self) -> u64 {
        self.session
    }

    /// The game is open, so the time runs as soon as the log tells where the player is.
    pub fn game_opened(&mut self) {
        let at = Instant::now();
        if self.closed.take().is_some_and(|closed| at.saturating_duration_since(closed) > NEW_SESSION_AFTER) {
            self.end_session();
        }
        self.clock.open(at);
        if self.clock.running().is_some() {
            self.begin();
        }
    }

    /// Empty to find it in the log.
    pub fn choose_character(&mut self, name: &str) {
        name.clone_into(&mut self.tracker.chosen);
    }

    /// Takes lines of the log. Returns whether something changed that the interface shows.
    pub fn read_log(&mut self, lines: &[String], is_new: bool) -> bool {
        let events: Vec<(u64, LogEvent)> = lines.iter().filter_map(|line| read_line(line)).collect();
        for (time, event) in events.iter().cloned() {
            let starts_map = matches!(&event, LogEvent::Area { id, .. } if is_map(id));
            match &event {
                LogEvent::Start => self.clock.enter(None, Instant::now()),
                LogEvent::Area { id, .. } => self.clock.enter(Some(Kind::of(id)), Instant::now()),
                _ => {}
            }
            let own = self.tracker.character().map(|(name, _)| name);
            let visit = self.arena.take(time, &event, own);
            let done = self.tracker.take(time, event);
            if is_new {
                self.end_visit(visit);
                self.end_run(done);
                if starts_map {
                    self.begin();
                }
            }
        }
        if self.clock.running().is_some() {
            self.begin();
        }
        if is_new && !events.is_empty() {
            self.heard = Some(Instant::now());
        }
        if !is_new {
            // Whether this map still runs is unknown, so it does not count
            self.tracker.finish();
            self.arena.finish();
        }
        !events.is_empty()
    }

    fn end_visit(&mut self, visit: Option<Visit>) {
        // A few seconds are a wrong portal or a walk back to the loot
        let Some(visit) = visit.filter(|v| v.seconds >= SHORTEST_FIGHT || v.deaths > 0) else { return };
        Self::keep(self.store.append(VISITS, &visit));
        self.visits.push(visit);
    }

    fn end_run(&mut self, run: Option<Run>) {
        let Some(mut run) = run else { return };
        run.session = self.session;
        run.strategy.clone_from(&self.strategy);
        Self::keep(self.store.append(RUNS, &run));
        self.runs.push(run);
    }

    /// What follows counts for this one. Empty for none.
    pub fn set_strategy(&mut self, name: &str) {
        name.trim().clone_into(&mut self.strategy);
        Self::keep(self.store.save(STRATEGY, &self.strategy));
    }

    /// The clock of the map stops, since the log tells nothing about the end of the game.
    pub fn game_closed(&mut self) {
        let since = self.heard.take().map_or(0, |at| at.elapsed().as_secs());
        self.tracker.stop(since);
        self.arena.stop(since);
        let at = Instant::now();
        self.clock.close(at);
        self.closed.get_or_insert(at);
    }

    /// Writes down the time of a session with maps or loot, or of one that was longer than a look into the game. Returns the
    /// session if there is something to look at.
    fn end_times(&mut self) -> Option<u64> {
        let session = std::mem::take(&mut self.session);
        let ended = Ended { session, times: self.clock.times(Instant::now()) };
        self.clock.reset(Instant::now());
        if session == 0 {
            return None;
        }
        let has_more = self.runs.iter().any(|r| r.session == session) || self.loot.iter().any(|l| l.session == session);
        let seconds = ended.times.total();
        if seconds >= SHORTEST_SESSION || has_more && seconds > 0 {
            Self::keep(self.store.append(SESSION_TIMES, &ended));
            self.ended.push(ended);
        }
        (seconds >= SHORTEST_SESSION || has_more).then_some(session)
    }

    /// Devisio ends, and the open map is only in memory.
    pub fn close(&mut self) {
        self.game_closed();
        let (run, visit) = (self.tracker.finish(), self.arena.finish());
        self.end_run(run);
        self.end_visit(visit);
        self.end_times();
        self.keep_open();
    }

    /// Writes down what only the memory knows.
    pub fn keep_open(&mut self) {
        let since = self.heard.map_or(0, |at| at.elapsed().as_secs());
        let (mut tracker, mut arena) = (self.tracker.clone(), self.arena.clone());
        tracker.stop(since);
        arena.stop(since);
        let run = tracker.finish().map(|run| Run { session: self.session, strategy: self.strategy.clone(), ..run });
        let times = Some(Ended { session: self.session, times: self.clock.times(Instant::now()) });
        let unfinished = Unfinished { run, visit: arena.finish(), times: times.filter(|t| t.session > 0 && t.times.total() > 0) };
        if unfinished != self.unfinished {
            Self::keep(self.store.save_small(UNFINISHED, &unfinished));
            self.unfinished = unfinished;
        }
    }

    /// Takes over what the last run of Devisio could not finish.
    pub fn recover(&mut self) {
        let Unfinished { run, visit, times } = self.unfinished.clone();
        if let Some(run) = run.filter(|run| !self.runs.iter().any(|r| (r.started, &r.area) == (run.started, &run.area))) {
            Self::keep(self.store.append(RUNS, &run));
            self.runs.push(run);
        }
        self.end_visit(visit.filter(|visit| !self.visits.iter().any(|v| (v.started, &v.area) == (visit.started, &visit.area))));
        if let Some(ended) = times.filter(|times| !self.ended.iter().any(|e| e.session == times.session)) {
            let has_more = self.runs.iter().any(|r| r.session == ended.session) || self.loot.iter().any(|l| l.session == ended.session);
            if has_more || ended.times.total() >= SHORTEST_SESSION {
                Self::keep(self.store.append(SESSION_TIMES, &ended));
                self.ended.push(ended);
            }
        }
        self.keep_open();
    }

    /// The next session starts at once while the game is open. Returns the one that is over, if it had anything to show.
    pub fn end_session(&mut self) -> Option<u64> {
        // The log told nothing since the map began
        self.tracker.stop(self.heard.map_or(0, |at| at.elapsed().as_secs()));
        let run = self.tracker.finish();
        self.end_run(run);
        let over = self.end_times();
        if self.clock.running().is_some() {
            self.begin();
        }
        over
    }

    /// Shows a session that is over, or the current one again.
    pub fn open_session(&mut self, session: Option<u64>) {
        self.opened = session;
    }

    /// What a session that is over had.
    fn past_session(&self, session: u64) -> Option<SessionView<'_>> {
        let runs: Vec<&Run> = self.runs.iter().rev().filter(|r| r.session == session).collect();
        let entries: Vec<&Loot> = self.loot.iter().rev().filter(|l| l.session == session).collect();
        let times = self.ended.iter().find(|e| e.session == session).map(|e| e.times);
        if session == self.session || runs.is_empty() && entries.is_empty() && times.is_none() {
            return None;
        }
        Some(SessionView::of(session, times.unwrap_or_default(), runs, None, entries))
    }

    /// `value` is what all of them are worth, and below 0 for what the user spent.
    pub fn add_loot(&mut self, name: String, count: u32, value: f64) {
        self.begin();
        let map = match &mut self.tracker.current {
            Some(run) => {
                run.loot += value;
                run.name.clone()
            }
            None => String::new(),
        };
        let loot = Loot { time: now(), name, count, value, map, session: self.session, strategy: self.strategy.clone() };
        Self::keep(self.store.append(LOOT, &loot));
        self.loot.push(loot);
    }

    /// Takes the last entry of this session back.
    pub fn undo_loot(&mut self) {
        if self.session == 0 || self.loot.last().is_none_or(|l| l.session != self.session) {
            return;
        }
        let last = self.loot.pop().expect("there is a last one");
        if let Some(run) = self.tracker.current.as_mut().filter(|run| run.name == last.map) {
            run.loot -= last.value;
        }
        // The opposite entry, since a list on disk only grows
        let back = Loot { value: -last.value, name: format!("{UNDONE}{}", last.name), ..last };
        Self::keep(self.store.append(LOOT, &back));
    }

    /// Notes what is gone from the tabs, and takes back what is there again. Returns whether something changed.
    pub fn read_stash(&mut self, gone: &[StashItem], items: &[StashItem], league: &str, after: u64, rate: impl Fn(&str) -> Option<f64>) -> bool {
        let is_back = sales::take_back(&mut self.sales, items);
        sales::add(&mut self.sales, gone, league, (after, now()), rate);
        if is_back || !gone.is_empty() {
            Self::keep(self.store.save(SALES, &self.sales));
        }
        is_back || !gone.is_empty()
    }

    pub fn add_sale(&mut self, sale: Sale) {
        self.sales.push(sale);
        Self::keep(self.store.save(SALES, &self.sales));
    }

    pub fn remove_sale(&mut self, index: usize) {
        if index < self.sales.len() {
            self.sales.remove(index);
            Self::keep(self.store.save(SALES, &self.sales));
        }
    }

    /// What the sales of this session brought, without what the user bought. In Exalted Orbs.
    fn sold(&self) -> f64 {
        let own = self.sales.iter().filter(|s| self.session != 0 && s.time >= self.session);
        own.filter_map(|s| s.exalted.map(|e| if s.is_purchase { -e } else { e })).sum()
    }

    pub fn view<'a>(&'a self, wealth: WealthView<'a>, stash: Option<StashWorth>, language: &str) -> JournalView<'a> {
        let is_now = |session: u64| self.session != 0 && session == self.session;
        let entries: Vec<&Loot> = self.loot.iter().rev().filter(|l| is_now(l.session)).collect();
        let runs: Vec<&Run> = self.runs.iter().rev().filter(|r| is_now(r.session)).collect();
        let current = self.tracker.current.as_ref();
        let session = SessionView::of(self.session, self.clock.times(Instant::now()), runs, current, entries);
        let character = self.tracker.character();
        let mut starts: Vec<u64> = self.runs.iter().map(|r| r.session).chain(self.loot.iter().map(|l| l.session)).collect();
        starts.extend(self.ended.iter().map(|e| e.session));
        starts.sort_unstable();
        starts.dedup();
        let past = starts.iter().rev().filter(|s| !is_now(**s)).take(SESSIONS).map(|start| {
            let runs: Vec<&Run> = self.runs.iter().filter(|r| r.session == *start).collect();
            let loot: Vec<&Loot> = self.loot.iter().filter(|l| l.session == *start).collect();
            let best = loot.iter().max_by(|a, b| a.value.total_cmp(&b.value)).filter(|l| l.value > 0.0);
            PastView {
                started: *start,
                seconds: self.ended.iter().find(|e| e.session == *start).map(|e| e.times.total()),
                maps: runs.len(),
                deaths: runs.iter().map(|r| r.deaths).sum(),
                loot: loot.iter().map(|l| l.value).sum(),
                best: best.map(|l| l.name.clone()),
            }
        });
        JournalView {
            watched: &self.watched,
            gear: &self.gear,
            session: SessionView {
                running: self.clock.running(),
                stash: stash.map(|worth| {
                    let gain = worth.start.map(|start| worth.now - start + self.sold());
                    let per_map = gain.filter(|_| session.whole > 0).map(|gain| gain / session.whole as f64);
                    StashGain { value: worth.now, gain, per_hour: gain.and_then(|gain| per_hour(gain, session.seconds)), per_map }
                }),
                character,
                characters: self.tracker.characters(),
                experience: current.zip(character).map(|(run, (_, level))| experience(level, run.level)),
                place: self.tracker.area_level().zip(character).map(|(level, (_, own))| Place {
                    level,
                    experience: experience(own, level),
                    highest: highest_area(own),
                }),
                table: character.map_or(Vec::new(), |(_, own)| {
                    let first = own.saturating_sub(5).max(1);
                    (first..first + 24).map(|area| (area, experience(own, area))).collect()
                }),
                ..session
            },
            opened: self.opened.and_then(|session| self.past_session(session)),
            past: past.collect(),
            yields: yields(&self.runs),
            atlas: atlas(&self.runs, self.visits.iter().chain(self.arena.current()), language),
            strategy: &self.strategy,
            strategies: strategies(&self.runs, &self.loot),
            wealth,
            sales: self.sales.iter().enumerate().rev().take(SHOWN_SALES).collect(),
            notes: &self.notes,
            profiles: self.profiles.keys().collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wealth::Others;

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(str::to_owned).collect()
    }

    fn wealth(journal: &Journal) -> WealthView<'_> {
        journal.wealth.view("Standard", |_| Some(300.0), Others::default(), 0, now())
    }

    #[test]
    fn goes_on_after_an_end_without_a_word() {
        let folder = std::env::temp_dir().join(format!("devisio-unfinished-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let open = || Journal::new(Store::new(folder.clone()));
        let area = |minute: u32, id: &str, seed: u32| {
            format!("2026/12/27 22:{minute:02}:00 1 2caa061b [DEBUG Client 328] Generating level 80 area \"{id}\" with seed {seed}")
        };
        let mut journal = open();
        journal.recover();
        journal.game_opened();
        journal.read_log(&[area(0, "MapSavannah", 5), area(6, "HideoutShoreline", 1)], true);
        journal.keep_open();
        assert!(journal.runs.is_empty());
        // The computer went off
        drop(journal);
        let mut next = open();
        next.recover();
        assert_eq!(next.runs.iter().map(|r| (r.area.as_str(), r.seconds)).collect::<Vec<_>>(), [("MapSavannah", 360)]);
        // And only once
        drop(next);
        let mut last = open();
        last.recover();
        assert_eq!(last.runs.len(), 1);
        // A proper end leaves nothing over
        last.read_log(&[area(10, "MapCrypt", 6), area(15, "HideoutShoreline", 1)], true);
        last.keep_open();
        last.close();
        let mut again = open();
        assert_eq!(again.unfinished, Unfinished::default());
        again.recover();
        assert_eq!(again.runs.len(), 2);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn keeps_several_notes() {
        let folder = std::env::temp_dir().join(format!("devisio-notes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let open = || Journal::new(Store::new(folder.clone()));
        let note = |id, name: &str, text: &str| Note { id, name: name.into(), text: text.into() };
        assert_eq!(open().notes, [note(1, "", "")]);
        std::fs::write(folder.join("notes.json"), "\"from before\"").unwrap();
        let mut journal = open();
        assert_eq!(journal.notes, [note(1, "", "from before")]);
        journal.set_note(2, Some("Atlas".into()), Some("left".into()));
        journal.set_note(2, None, Some("right".into()));
        assert_eq!(open().notes, [note(1, "", "from before"), note(2, "Atlas", "right")]);
        journal.drop_note(1);
        journal.drop_note(2);
        assert_eq!(open().notes, [note(2, "", "")], "one always stays");
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn ends_a_session_without_maps() {
        let folder = std::env::temp_dir().join(format!("devisio-journal-end-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let mut journal = Journal::new(Store::new(folder.clone()));
        let area = |minute: u32, id: &str| format!("2026/12/27 22:{minute:02}:00 1 2caa061b [DEBUG Client 328] Generating level 12 area \"{id}\" with seed 5");
        journal.game_opened();
        journal.read_log(&[area(0, "G1_4")], true);
        assert_eq!(journal.end_session(), None, "nothing happened yet");
        let first = journal.session();
        // Five minutes in the campaign
        journal.clock.close(Instant::now() + Duration::from_secs(300));
        assert_eq!(journal.end_session(), Some(first));
        journal.open_session(Some(first));
        let view = journal.view(wealth(&journal), None, "en");
        assert_eq!((view.session.seconds, view.session.maps), (0, 0), "the next one starts at zero");
        assert_eq!((view.past.len(), view.past[0].seconds, view.past[0].maps), (1, Some(300), 0));
        let opened = view.opened.unwrap();
        assert_eq!((opened.started, opened.seconds, opened.times.world, opened.running), (first, 300, 300, None));
        journal.open_session(None);
        assert!(journal.view(wealth(&journal), None, "en").opened.is_none());
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn keeps_a_session() {
        let folder = std::env::temp_dir().join(format!("devisio-journal-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let mut journal = Journal::new(Store::new(folder.clone()));
        let area = |minute: u32, id: &str, seed: u32| {
            format!("2026/12/27 22:{minute:02}:00 1 2caa061b [DEBUG Client 328] Generating level 80 area \"{id}\" with seed {seed}")
        };
        // Maps from before the start do not count
        journal.read_log(&[area(0, "MapOld", 1)], false);
        journal.game_opened();
        assert_eq!(journal.view(wealth(&journal), None, "en").session.maps, 0);

        journal.set_strategy(" Breach ");
        journal.read_log(&lines(&format!("{}\n2026/12/27 22:05:01 1 7 [INFO Client 328] [SCENE] Set Source [Savannah]", area(5, "MapSavannah", 2))), true);
        journal.add_loot("Divine Orb".into(), 1, 300.0);
        journal.add_loot("Mistake".into(), 1, 5000.0);
        journal.undo_loot();
        journal.read_log(&[area(12, "MapMineshaft", 3)], true);
        // The first map is still too short a time for an hour, but not for the average
        journal.clock.close(Instant::now() + Duration::from_secs(420));
        let stash = StashWorth { now: 50.0, start: Some(80.0) };
        journal.add_sale(Sale { time: now() + 5, exalted: Some(40.0), ..Sale::default() });
        journal.add_sale(Sale { time: 5, exalted: Some(4000.0), ..Sale::default() });
        let view = journal.view(wealth(&journal), Some(stash), "en");
        assert_eq!((view.session.map_seconds, view.session.loot_per_map, view.session.per_hour), (Some(420.0), Some(300.0), None));
        assert_eq!((view.session.times.world, view.session.running, view.session.runs.len()), (420, None, 1));
        let gain = view.session.stash.as_ref().unwrap();
        assert_eq!((gain.value, gain.gain, gain.per_map, gain.per_hour), (50.0, Some(10.0), Some(10.0), None));
        assert_eq!((view.session.maps, view.session.loot, view.session.entries.len()), (2, 300.0, 1));
        assert_eq!((view.session.by_map[0].name.as_str(), view.session.by_map[0].loot), ("Savannah", 300.0));

        let strategy = &view.strategies[0];
        assert_eq!((strategy.name.as_str(), strategy.runs, strategy.per_map), ("Breach", 1, Some(300.0)));

        let over = journal.end_session();
        journal.open_session(over);
        let view = journal.view(wealth(&journal), None, "en");
        let opened = view.opened.unwrap();
        assert_eq!((opened.maps, opened.loot, opened.map_seconds, opened.entries.len(), opened.runs.len()), (2, 300.0, Some(420.0), 1, 2));
        assert_eq!((opened.by_map[0].name.as_str(), opened.seconds), ("Savannah", 420));
        journal.wealth.set("Standard", [("Divine Orb".into(), 3)].into(), now());
        journal.save_wealth();
        let again = Journal::new(Store::new(folder.clone()));
        let view = again.view(wealth(&again), None, "en");
        assert_eq!(view.past[0].seconds, Some(420));
        assert_eq!((view.strategy, view.strategies[0].runs), ("Breach", 1));
        assert_eq!((view.session.maps, view.past.len(), view.past[0].maps, view.past[0].loot), (0, 1, 2, 300.0));
        assert_eq!(serde_json::to_value(&view.wealth).unwrap()["total"], 900.0);
        assert_eq!(view.past[0].best.as_deref(), Some("Divine Orb"));

        // The end of Devisio stores the open map and the open fight
        let mut last = Journal::new(Store::new(folder.clone()));
        last.read_log(&[area(20, "MapSavannah", 9), area(24, "HideoutShoreline", 1), area(25, "RitualLeagueBoss", 10), area(27, "HideoutShoreline", 1)], true);
        assert_eq!(last.view(wealth(&last), None, "en").atlas.bosses[0].fights, 1);
        last.close();
        let again = Journal::new(Store::new(folder.clone()));
        let view = again.view(wealth(&again), None, "en");
        assert_eq!(view.past.iter().map(|p| p.maps).collect::<Vec<_>>(), [1, 2]);
        assert_eq!((view.atlas.bosses[0].name.as_str(), view.atlas.bosses[0].seconds), ("The King in the Mists", 120.0));
        std::fs::remove_dir_all(folder).unwrap();
    }
}
