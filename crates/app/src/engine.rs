//! What Devisio does, without its interface: takes items from the game, asks the trade site and works out prices.

mod addons;
mod fortune;
pub mod gear;
mod guides;
mod pages;
mod recent;
mod spots;
mod tags;
mod things;
mod waystones;

pub use tags::CheckedItem;

use crate::ai::{advise, Advised, AiError, Keys};
use crate::instance;
use crate::journal::{now, Journal, JournalView, StashWorth, Watched};
use crate::ocr::{Line, OcrError};
use crate::plugins::{PluginView, Plugins, Row, Said};
use crate::quotes::{QuoteView, Quotes};
use crate::stash::{Job, MarksView, Stash, StashView};
use crate::update::{self, Release, State, Update, UpdateError, UpdateView};
use gear::GearView;
use fortune::Counted;
use guides::{GuideView, Guides};
use spots::{Spots, SpotsView};
use pages::Pages;
use tags::{Checked, Sight, TagView, Tags, Value};
use waystones::{DangerMark, Waystone};
use things::{AnointView, FittedView, Related, ReworkChoices, ReworkedView, ThingView};
use devisio_core::pricing::{apply, filter_view, find, price_in, read_options, read_sellers, reliability_name, FilterEdit, FilterView, Fit, Options, Price, Results};
use devisio_core::compare::{compare, Difference};
use devisio_core::advice::{self, Known};
use devisio_core::config::{self, Config, Provider, SearchText, TextKind};
use devisio_core::craft::{craft, Craft};
use devisio_core::danger::{self, danger, Danger, Rating};
use devisio_core::data::by_language;
use devisio_core::estimate::Reliability;
use devisio_core::exchange::{self, Exchange, Hour};
use devisio_core::filters::{stat_filters, StatFilter};
use devisio_core::grid::{self, Layout};
use devisio_core::history::{Point, Trend};
use devisio_core::import::{Report, Source};
use devisio_core::item::{is_weapon, Item, Rarity, ARMOUR};
use devisio_core::links::{links, Link as Page};
use devisio_core::lists::TradeLists;
use devisio_core::lookup::Subject;
use devisio_core::parser::{parse, ParseError};
use devisio_core::rework::Change;
use devisio_core::sales::Sale;
use devisio_core::session::{is_safe, read_line, LogEvent};
use devisio_core::stash::{self as tabs, Asked, Found, NotShown, StashItem, Worth};
use devisio_core::suggest;
use devisio_core::store::{data_folder, private_folder, Store};
use devisio_core::totals::{Change as TotalChange, Sums};
use devisio_core::learned::Learned;
use devisio_core::trade::{Search, TradeClient, TradeError};
use devisio_platform::{follow, set_autostart, Action, Chord, Follower, GameEvent, Link, Overlay, Picture, Typing, Watch};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

const LEARNED: &str = "learned.json";
const KEEP_LEARNED: Duration = Duration::from_secs(120);
const LISTS_AGE: Duration = Duration::from_secs(24 * 3600);
/// How often to look whether the lists are too old.
const LISTS_PAUSE: Duration = Duration::from_secs(3600);
const TICK: Duration = Duration::from_secs(60);
/// Between two tries to load what the server refuses.
const LONGEST_PAUSE: Duration = Duration::from_secs(6 * 3600);
/// Up to so many seconds a price check waits for the trade site and then goes on by itself.
const PATIENCE: u64 = 300;
const MOST_TRIES: usize = 3;
/// So long after its last use Devisio still loads new prices.
const INTEREST: Duration = Duration::from_secs(20 * 60);
/// The leagues are asked for again after so many seconds.
pub const LEAGUES_AGE: u64 = 6 * 3600;
/// Stored ones count for so many seconds.
const LEAGUES_KEPT: u64 = 3 * 24 * 3600;
const LEAGUES: &str = "leagues.json";
/// After a failed try, or when the newest hour is not there yet.
const EXCHANGE_PAUSE: Duration = Duration::from_secs(5 * 60);
/// How often Devisio looks for a newer version.
const UPDATE_EVERY: Duration = Duration::from_secs(24 * 3600);
/// Shown by the preview, which works without the game.
const SAMPLE: &str = include_str!("sample.txt");

/// The text of the item that was checked last, for `devisio mcp`.
pub const LAST_ITEM: &str = "last-item.json";

/// What the interface asks for.
/// Has no `Debug`, since one of them carries a key.
#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Request {
    Search {
        filters: Vec<FilterEdit>,
        options: Options,
        /// The user left the search to Devisio.
        #[serde(default)]
        is_suggested: bool,
    },
    /// Asks the AI what to compare with.
    Advise { options: Options },
    AiKey { provider: Provider, key: String },
    Save { config: Config },
    Preview,
    /// Searches the current item without one of its filters, to tell what that one is worth.
    ValueOf { index: usize, filters: Vec<FilterEdit>, options: Options },
    /// Makes sure the folder for the user's pictures exists, and lists them.
    Pictures,
    /// Off, there is no link to the game and no hotkey is taken.
    Power { on: bool },
    /// Looks for a newer version now.
    LookForUpdate,
    /// Installs the version that was found, and goes on as that one.
    InstallUpdate,
    /// The companion window opened and needs its data.
    Companion,
    /// The current item was found, so it counts for the session.
    Loot,
    /// Something that is not from a price check. Below 0 it was spent.
    AddLoot { name: String, value: f64 },
    UndoLoot,
    EndSession,
    /// Shows a session that is over, by its start, or the current one again.
    OpenSession { started: Option<u64> },
    /// How the user plays from now on, or empty.
    SetStrategy { name: String },
    /// How many of a currency the user has, by its English name.
    Hold { counts: BTreeMap<String, u32> },
    /// The same for the current stack.
    HoldItem,
    /// An item that the user no longer has, with its price on it.
    ForgetItem { id: u64 },
    /// What the user sold or bought in another way.
    AddSale { name: String, amount: f64, currency: String, is_purchase: bool },
    /// The number of an entry that was no sale.
    RemoveSale { index: usize },
    /// The current item with its filters goes to the watch list.
    Watch { filters: Vec<FilterEdit>, options: Options },
    Recheck { index: usize },
    Unwatch { index: usize },
    /// The price check for a watched item, with its filters.
    OpenWatched { index: usize },
    SortWatched { index: usize, name: String, folder: String },
    /// The user wears the current item.
    Equip,
    Unequip { index: usize },
    /// Searches items at least as good as a worn one.
    FindUpgrade { index: usize },
    ImportBuild { code: String },
    /// Changes a sheet of the notes, or begins one with a new id.
    Note { id: u32, name: Option<String>, text: Option<String> },
    DropNote { id: u32 },
    SaveProfile { name: String },
    LoadProfile { name: String },
    DeleteProfile { name: String },
    /// The price history of goods, by their English name.
    PriceHistory { name: String },
    /// The program ends, so what is only in memory has to be stored. `Event::Command` answers.
    Quit,
    /// Reads the user's public stash tabs again.
    ReadStash,
    /// The price check for an item of the stash.
    CheckStash { index: usize },
    /// Looks for things with such a name.
    Find { text: String },
    /// The price check for the text of an item that the user pasted.
    CheckText { text: String },
    ForgetRecent,
    /// The price of the waystone whose dangers are shown.
    PriceMap,
    /// The price check for something the user does not have.
    CheckThing { subject: Subject },
    /// Asks for the prices of these things in a list.
    Quote { subjects: Vec<Subject> },
    /// What the current item would be after a change.
    Rework { change: Change },
    /// A text for the search field in the game, which the user pastes.
    Copy { text: String },
    /// The price of the item that lies there, to show it again.
    Remember { x: f64, y: f64, price: Price, is_rough: bool, league: Option<String> },
    /// The user closed the price window.
    Closed,
    /// Types one of the user's texts into the game, by its number. For a click of the user.
    Type { index: usize },
    /// Drops the prices of all checked items.
    ForgetTags,
    /// Looks for the settings of similar programs.
    FindSettings,
    ImportSettings { path: PathBuf },
    /// Ticks a step of the guide, or takes the tick away.
    GuideStep { id: String, done: bool },
    /// The player is at this step, so all before it are done.
    GuideFrom { id: String },
    GuideReset,
    ImportGuide { path: String },
    ExportGuide,
    /// Looks for new plugins, and starts those again that ended.
    ReadPlugins,
}

/// What the interface gets to know.
#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Event<'a> {
    Config { config: Config, first_start: bool },
    Leagues { leagues: Vec<String> },
    System(SystemView),
    /// The files with the pictures of the currencies.
    Icons { files: BTreeMap<&'static str, PathBuf> },
    Update(UpdateView),
    Game { connected: bool, link: String },
    /// The price that is shown is for the league before.
    LeagueChanged,
    /// A new item.
    Item { item: Box<ItemView>, filters: Vec<FilterView>, options: Options, insight: Box<Insight>, cursor: Option<Cursor> },
    /// New prices of the exchange for the item that is shown.
    Insight { insight: Box<Insight> },
    Map(Box<MapView>),
    /// How dangerous the checked waystones in sight are, with their places.
    Waystones { marks: Vec<DangerMark> },
    /// The text that was copied is no item Devisio knows.
    BadItem { problem: &'static str, detail: String, cursor: Option<Cursor> },
    Searching,
    Advising,
    Advice { action: advice::Action, reason: String, next: String, filters: Vec<FilterView> },
    /// The providers with a stored key. The keys themselves stay here.
    AiKeys { providers: Vec<Provider> },
    /// The search found too many items with the filters that are shown, so it went on with these.
    Narrowed { filters: Vec<FilterView> },
    Results(Box<Results>),
    SearchFailed { problem: &'static str, detail: String },
    /// What the filter adds to the price. Without a price there was too little to compare with.
    Value { index: usize, price: Option<Price>, is_sure: bool, with: Option<Price>, without: Option<Price> },
    Pictures { folder: String, files: Vec<String> },
    /// What the user checked last, the newest first.
    Recent { items: Vec<recent::Checked> },
    HotkeyProblem { hotkey: String, problem: &'static str },
    SaveFailed { detail: String },
    Command { command: String },
    Journal(Box<JournalView<'a>>),
    Market(Box<MarketView>),
    PriceHistory { name: String, points: Vec<(u64, f64)> },
    Stash(Box<StashView>),
    /// The prices on the items of the open stash tab, or why there are none.
    Marks(MarksView),
    /// The known prices of the items in the picture the user asked for. `off` hides all.
    Tags { tags: Vec<TagView>, off: bool },
    /// The user went on playing. `at` tells of a click on an item, which leaves the others in place. With `stays` all of
    /// them do, and otherwise nothing that lies on the game is sure to fit any more.
    Touched { at: Option<(f64, f64)>, stays: bool },
    /// The items of a Ritual or the rewards of an Expedition, where the game shows them.
    Spots(SpotsView<'a>),
    /// Texts for the game that the user may want.
    Suggestions { texts: Vec<SearchText> },
    /// The user took over the tab for currency: how many kinds, and the names of those that could not be read. `None` stands
    /// for something unknown.
    TabCounted { taken: usize, unread: Vec<Option<String>> },
    /// The game did not take a text, so it is only in the clipboard.
    NotTyped,
    /// All known prices of single things, by their id.
    Quotes { quotes: HashMap<&'a str, QuoteView> },
    /// The next search for one of them has to wait.
    QuotesWait { problem: &'static str, detail: String },
    Found { text: String, things: Vec<ThingView>, anoints: Vec<AnointView> },
    Reworked(Box<ReworkedView>),
    ImportSources { sources: Vec<Source> },
    /// What was taken over, with the number of each. With a problem that is nothing.
    Imported { report: Report, problem: Option<&'static str> },
    Gear(Box<GearView>),
    Guide(Box<GuideView<'a>>),
    Plugins { folder: String, plugins: Vec<PluginView<'a>> },
    /// What a plugin tells about the item that is shown.
    PluginRows { id: String, name: String, rows: Vec<Row> },
    /// The answer to an action in the companion window.
    Notice { notice: &'static str, detail: String },
}

/// What Devisio knows about an item without asking the trade site.
#[derive(Debug, Default, Serialize)]
pub struct Insight {
    traded: Option<TradedView>,
    trend: Option<Trend>,
    danger: Option<Danger>,
    craft: Option<Craft>,
    /// The currencies for the next step of crafting with their price.
    steps: Vec<Step>,
    compare: Vec<Comparison>,
    can_equip: bool,
    /// Whether the stack counts for the wealth. `None` when it is not one in the stash.
    counts: Option<bool>,
    /// The uniques that an unidentified one can be.
    candidates: Vec<ThingView>,
    related: Option<Related>,
    rework: Option<ReworkChoices>,
    /// What is in the sockets.
    fitted: Option<FittedView>,
    links: Vec<Page>,
}

#[derive(Debug, Serialize)]
struct TradedView {
    price: Price,
    /// The whole stack.
    stack: Option<Price>,
    /// The cheapest and the most expensive hour of the last day.
    low: Price,
    high: Price,
    per_hour: f64,
    reliability: &'static str,
    time: u64,
}

#[derive(Debug, Serialize)]
struct Step {
    name: String,
    /// The name that the trade site has for it.
    kind: Option<&'static str>,
    cost: Option<f64>,
}

#[derive(Debug, Serialize)]
struct Comparison {
    name: String,
    differences: Vec<Difference>,
    /// What the whole character has afterwards.
    totals: Vec<TotalChange>,
    /// The totals are those of the gear alone.
    is_partial: bool,
}

#[derive(Debug, Serialize)]
pub struct MarketView {
    league: String,
    /// The start of the newest hour, or 0 without data.
    time: u64,
    loading: bool,
    divine: Option<f64>,
    /// The worth of a Chaos Orb.
    chaos: Option<f64>,
    goods: Vec<GoodsView>,
    ratings: Vec<RatingView>,
}

#[derive(Debug, Serialize)]
struct GoodsView {
    /// The English name.
    id: String,
    name: String,
    price: Price,
    per_hour: f64,
    /// So few trades that one mistake can make the price.
    is_rough: bool,
    /// In percent since the day before. Only for goods with much trade.
    change: Option<f64>,
}

/// A waystone modifier the user can rate.
#[derive(Debug, Serialize)]
struct RatingView {
    id: String,
    text: String,
    usual: Rating,
}

/// Where the item lay in the game.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct Cursor {
    /// From 0 to 1.
    x: f64,
    y: f64,
    /// The width of the picture of the game, divided by its height.
    aspect: f64,
    /// Over the stash, and not over the character.
    in_stash: bool,
    /// Which `Engine::round` it was.
    #[serde(skip)]
    round: u32,
}

/// What a waystone brings, for a look before the player opens it.
#[derive(Debug, Serialize)]
pub struct MapView {
    name: String,
    tier: Option<u32>,
    /// The lines about more monsters and loot, as the game shows them.
    props: Vec<String>,
    /// The lines Devisio does not know, so nobody judged them.
    unknown: Vec<String>,
    danger: Danger,
    cursor: Cursor,
    /// The user pressed the key, and did not just change a rating.
    is_new: bool,
}

#[derive(Debug, Serialize)]
pub struct SystemView {
    desktop: String,
    overlay: &'static str,
    folder: Option<String>,
    proton: Option<String>,
    /// Such as `3840×2160`, empty without a size.
    gamescope: Option<String>,
    gamescope_mode: Option<&'static str>,
    /// The picture of the game fills the window even when that distorts it.
    stretched: bool,
    display: Option<&'static str>,
    resolution: Option<String>,
    /// The path of this program.
    program: Option<String>,
    /// The keys the game uses, with the names of their actions.
    used_keys: Vec<(String, String)>,
}

#[derive(Debug, Serialize)]
pub struct ItemView {
    name: String,
    base: String,
    rarity: &'static str,
    item_level: Option<u32>,
    quality: Option<i32>,
    gem_level: Option<u32>,
    sockets: Option<u32>,
    map_tier: Option<u32>,
    stack: Option<u32>,
    corrupted: bool,
    unidentified: bool,
    mirrored: bool,
    /// Traded on the currency exchange instead of with single listings.
    is_goods: bool,
    can_any_base: bool,
    category: Option<String>,
    unknown: Vec<String>,
    /// The user looked it up by its name and does not have it.
    is_looked_up: bool,
}

pub enum Message {
    Request(Request),
    Game(GameEvent),
    Lists(Box<TradeLists>),
    /// The pictures of the currencies, and whether none is missing.
    Icons(BTreeMap<&'static str, PathBuf>, bool),
    /// The leagues and when the site named them.
    Leagues(Vec<String>, u64),
    Command(String),
    /// `again` when the search goes on by itself after a limit of the trade site.
    /// `again` is what to search later, when the site lets Devisio wait and that is short enough.
    Answer { number: u64, answer: Result<Box<Results>, TradeError>, again: Option<Box<Retry>> },
    Advised { number: u64, answer: Result<Box<Advised>, AiError> },
    Valued { number: u64, index: usize, answer: Result<Box<Results>, TradeError> },
    WatchAnswer { key: String, price: Option<f64>, is_rough: bool, problem: Option<String> },
    Hour { league: String, hour: u64, trades: Hour },
    HoursDone { league: String },
    Log(Vec<String>, bool),
    StashRead(Result<Found, TradeError>),
    StashPriced { text: String, worth: Result<Option<Worth>, TradeError> },
    RewardsRead { number: u64, answer: Result<Vec<Option<Line>>, OcrError> },
    Quoted { id: String, worth: Result<Option<Worth>, TradeError> },
    Plugin { id: String, start: u64, said: Said },
    /// The user asked, or it was time to look.
    Looked { is_asked: bool, answer: Result<Option<Release>, UpdateError> },
    Installed(Result<(), UpdateError>),
}

/// How the price window opens for an item.
#[derive(Default)]
struct Opening {
    tolerance: f64,
    /// Instead of what the settings say, for a watched item.
    saved: Option<(Vec<FilterEdit>, Options)>,
    /// In Exalted Orbs.
    max_price: Option<f64>,
}

impl Opening {
    fn with(tolerance: f64) -> Self {
        Self { tolerance, ..Self::default() }
    }
}

type Emit = Arc<dyn Fn(Event) + Send + Sync>;

struct Engine {
    folder: PathBuf,
    config: Config,
    lists: TradeLists,
    has_icons: bool,
    /// When to look for the missing pictures again, unless they are loading, and how long to wait after that.
    icons_at: Option<Instant>,
    icons_pause: Duration,
    leagues: Vec<String>,
    /// When the site told them, or 0.
    leagues_at: u64,
    client: Arc<TradeClient>,
    /// When it last stored what the offers told.
    kept_learned: Instant,
    /// None while Devisio is switched off.
    /// The waystone that was checked last for its dangers.
    map: Option<(Item, Cursor)>,
    /// The checked waystones that still lie where they were.
    waystones: Vec<Waystone>,
    link: Option<Link>,
    current: Option<(Item, Vec<StatFilter>)>,
    /// The current item without the changes the user tries out.
    original: Option<Item>,
    /// What the user looked up, when the current item is not one they have.
    subject: Option<Subject>,
    /// Counts the items, so that a plugin can say which one it means.
    items: u64,
    /// What the current item is worth, with its stack.
    worth: Option<f64>,
    /// The worth is what players paid, which counts more than what sellers ask.
    is_paid: bool,
    is_rough: bool,
    /// The fair price of the last search for the current item and its number of sellers.
    found: Option<(f64, usize)>,
    recent: Vec<recent::Checked>,
    /// The next price is that of the item as it is.
    notes_price: bool,
    keys: Keys,
    /// Counts the searches, so that a slow answer never replaces a newer one.
    newest: Arc<AtomicU64>,
    /// The search that waits for the trade site.
    retry: Option<Retry>,
    journal: Journal,
    /// The character is where no stash is, as far as the log tells.
    is_away: bool,
    /// What was in the tabs when a session started, with the number of the session.
    stash_start: Option<(u64, Vec<StashItem>)>,
    stash: Stash,
    /// What is marked in the game besides a stash tab.
    spots: Option<Spots>,
    /// Counts the panels that were read, so that a slow answer never marks another one.
    panels: u64,
    tags: Tags,
    /// How many of them are on their items now.
    shown_tags: usize,
    sight: Sight,
    /// The tabs that a picture showed, and where the user clicked to open them.
    pages: Pages,
    /// The user knows by now that prices need the hotkey once for each tab.
    asked_for_picture: bool,
    watched: Watch,
    /// How the cells lay in the last picture of the stash.
    layout: Option<Layout>,
    checked: Option<Checked>,
    counted: Option<Counted>,
    /// Counts what the user does in the game, since a price from before can belong to something that is gone.
    round: u32,
    quotes: Quotes,
    /// What each worn item gives, in the order of the journal.
    worn: Vec<Sums>,
    guides: Guides,
    plugins: Plugins,
    /// The command of each plugin when the user switched it on.
    approved: BTreeMap<String, String>,
    is_connected: bool,
    /// GNOME wants a permission before a program may press keys in a window of X11.
    may_ask_for_keys: bool,
    data: Store,
    cache: Store,
    exchange: Exchange,
    exchange_league: String,
    is_loading: bool,
    /// No new prices are loaded before this.
    next_load: Instant,
    last_use: Instant,
    /// When the leagues and the lists of the site were asked for.
    last_try: Instant,
    next_lists: Instant,
    log: Option<Follower>,
    update: Update,
    /// When to look for a newer version again.
    next_look: Instant,
    messages: Sender<Message>,
    emit: Emit,
}

/// A search that the trade site lets Devisio make later.
pub struct Retry {
    at: Instant,
    search: Search,
    is_suggested: bool,
    tries: usize,
}

pub fn start(emit: impl Fn(Event) + Send + Sync + 'static) -> Sender<Message> {
    let (messages, receiver) = channel();
    let emit: Emit = Arc::new(emit);
    let own = messages.clone();
    std::thread::Builder::new()
        .name("engine".into())
        .spawn(move || Engine::new(own, emit).run(receiver))
        .expect("the system can start a thread");
    messages
}

impl Engine {
    fn new(messages: Sender<Message>, emit: Emit) -> Self {
        let folder = config::folder();
        let first_start = !folder.join("config.json").exists();
        let config = Config::load(&folder).unwrap_or_else(|e| {
            // Kept, so that the next save does not destroy what the user can still repair
            log::error!("{e}; using the default settings");
            let _ = std::fs::rename(folder.join("config.json"), folder.join("config.broken.json"));
            Config::default()
        });
        emit(Event::Config { config: config.clone(), first_start });

        emit(Event::System(system_view()));
        emit(Event::Suggestions { texts: suggest::texts(&config.language) });

        let keys = Keys::load(&folder);
        emit(Event::AiKeys { providers: keys.known() });

        let client = Arc::new(TradeClient::of_user());
        client.set_account(&config.stash.account);
        load_lists(client.clone(), messages.clone(), false);
        let stored = stored_leagues(&Store::new(cache_folder()), now());
        let is_fresh = stored.as_ref().is_some_and(|(at, _)| now().saturating_sub(*at) < LEAGUES_AGE);
        if let Some((at, leagues)) = stored {
            let _ = messages.send(Message::Leagues(leagues, at));
        }
        if !is_fresh {
            load_leagues(client.clone(), messages.clone());
        }
        let to_self = messages.clone();
        instance::listen(move |command| drop(to_self.send(Message::Command(command))));
        let to_self = messages.clone();
        crate::run::watch(move || drop(to_self.send(Message::Command("quit".into()))));
        let link = Some(connect(&config, &emit, &messages));
        Self {
            folder,
            config,
            lists: TradeLists::default(),
            has_icons: false,
            icons_at: None,
            icons_pause: TICK,
            leagues: Vec::new(),
            leagues_at: 0,
            client,
            map: None,
            waystones: Vec::new(),
            link,
            current: None,
            original: None,
            subject: None,
            items: 0,
            worth: None,
            is_paid: false,
            is_rough: false,
            found: None,
            recent: Vec::new(),
            notes_price: false,
            kept_learned: Instant::now(),
            keys,
            newest: Arc::default(),
            retry: None,
            journal: Journal::new(Store::of_user()),
            is_away: false,
            stash_start: None,
            stash: Stash::load(&Store::new(cache_folder())),
            spots: None,
            panels: 0,
            tags: Tags::default(),
            shown_tags: 0,
            sight: Sight::default(),
            pages: Pages::default(),
            asked_for_picture: false,
            watched: Watch::Off,
            layout: None,
            checked: None,
            counted: None,
            round: 0,
            quotes: Quotes::default(),
            worn: Vec::new(),
            guides: Guides::default(),
            plugins: Plugins::default(),
            approved: BTreeMap::new(),
            is_connected: false,
            may_ask_for_keys: false,
            data: Store::of_user(),
            cache: Store::new(cache_folder()),
            exchange: Exchange::default(),
            exchange_league: String::new(),
            is_loading: false,
            next_load: Instant::now(),
            last_use: Instant::now(),
            last_try: Instant::now(),
            next_lists: Instant::now() + LISTS_PAUSE,
            log: None,
            update: Update::default(),
            next_look: Instant::now(),
            messages,
            emit,
        }
    }

    fn run(mut self, receiver: Receiver<Message>) {
        self.journal.recover();
        self.journal.choose_character(&self.config.hud.character);
        self.renew_gear();
        self.load_tags();
        self.load_recent();
        self.start_learning();
        self.approved = self.data.load("plugins.json");
        self.load_guide();
        self.follow_log();
        self.apply_autostart();
        self.update_plugins();
        self.show_update();
        load_icons(self.messages.clone());
        loop {
            let wait = if self.can_work_on_stash() && self.quotes.is_idle() { self.stash.wait(self.config.stash.prices) } else { None };
            let retry = self.retry.as_ref().map(|retry| retry.at.saturating_duration_since(Instant::now()));
            let wait = [wait, self.quotes.wait(self.is_loading), retry].into_iter().flatten().fold(TICK, Duration::min);
            let message = match receiver.recv_timeout(wait) {
                Ok(message) => Some(message),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return,
            };
            if let Some(message) = message {
                survives(|| self.take(message));
            }
            if !survives(|| self.work()) {
                // It can fail again at once
                std::thread::sleep(Duration::from_secs(1));
            }
        }
    }

    /// Devisio is about to end.
    fn end(&mut self) {
        self.journal.close();
        self.keep_learned();
        // The next start must wait for the end of this one, not hand its command to it
        instance::stop_listening();
    }

    /// What is to do by itself, after each message and at least once in a tick.
    fn work(&mut self) {
        // Without a network at the start. A busy log brings messages all the time, so the time counts
        if self.last_try.elapsed() >= TICK {
            self.last_try = Instant::now();
            if self.leagues.is_empty() || self.last_use.elapsed() < INTEREST {
                self.renew_leagues();
            }
            self.renew_lists();
            if !self.has_icons && self.icons_at.is_some_and(|at| at <= Instant::now()) {
                self.icons_at = None;
                load_icons(self.messages.clone());
            }
        }
        if self.kept_learned.elapsed() >= KEEP_LEARNED {
            self.keep_learned();
            self.journal.keep_open();
        }
        self.load_exchange();
        if let Some(retry) = self.retry.take_if(|retry| retry.at <= Instant::now()) {
            self.search_now(retry.search, retry.is_suggested, retry.tries);
        }
        self.work_on_quotes();
        self.work_on_stash();
        if self.config.updates && Instant::now() >= self.next_look {
            self.look_for_update(false);
        }
    }

    /// The lists can be old because the site did not answer at the start, or because Devisio runs for days.
    fn renew_lists(&mut self) {
        let is_wanted = self.lists.is_empty() || self.last_use.elapsed() < INTEREST && self.next_lists <= Instant::now();
        if is_wanted {
            self.next_lists = Instant::now() + LISTS_PAUSE;
            load_lists(self.client.clone(), self.messages.clone(), !self.lists.is_empty());
        }
    }

    /// The offers of the user's own searches tell what modifiers are worth. This belongs to the prices that Devisio notes.
    fn start_learning(&mut self) {
        let learned = self.is_on("market").then(|| self.data.load::<Learned>(LEARNED)).map(|l| if l.is_sane() { l } else { Learned::default() });
        self.client.set_learned(learned);
    }

    fn keep_learned(&mut self) {
        self.kept_learned = Instant::now();
        if let Some(learned) = self.client.newly_learned() {
            if let Err(e) = self.data.save_small(LEARNED, &learned) {
                log::warn!("cannot store what the offers told: {e}");
            }
        }
    }

    fn show_update(&self) {
        (self.emit)(Event::Update(self.update.view()));
    }

    fn look_for_update(&mut self, is_asked: bool) {
        if self.update.is_busy() {
            return;
        }
        self.next_look = Instant::now() + UPDATE_EVERY;
        self.update.state = State::Checking;
        self.show_update();
        let messages = self.messages.clone();
        let work = move || drop(messages.send(Message::Looked { is_asked, answer: update::look() }));
        std::thread::Builder::new().name("update".into()).spawn(work).expect("the system can start a thread");
    }

    fn looked_for_update(&mut self, is_asked: bool, answer: Result<Option<Release>, UpdateError>) {
        match answer {
            Ok(release) => {
                self.update.state = if release.is_some() { State::Found } else { State::Newest };
                self.update.release = release;
            }
            Err(e) => {
                log::warn!("cannot look for a newer version: {e}");
                // Nobody waits for an answer that Devisio wanted by itself, and a version that was found is still there
                self.update.state = if is_asked { State::Failed } else if self.update.release.is_some() { State::Found } else { State::Unknown };
                self.update.detail = e.to_string();
            }
        }
        self.show_update();
    }

    fn install_update(&mut self) {
        let Some(release) = self.update.installable().filter(|_| !self.update.is_busy()) else { return };
        log::info!("installing version {}", release.version);
        self.update.state = State::Installing;
        self.show_update();
        let messages = self.messages.clone();
        let work = move || drop(messages.send(Message::Installed(update::install(&release))));
        std::thread::Builder::new().name("update".into()).spawn(work).expect("the system can start a thread");
    }

    fn take(&mut self, message: Message) {
        match message {
            Message::Request(request) => {
                self.last_use = Instant::now();
                self.request(request);
            }
            // Sent before the link ended
            Message::Game(_) if self.link.is_none() => {}
            Message::Game(event) => {
                self.last_use = Instant::now();
                self.game_event(event);
            }
            Message::Lists(lists) => {
                self.lists = *lists;
                self.renew_gear();
                self.show_gear();
            }
            Message::Icons(files, is_complete) => {
                self.has_icons = is_complete;
                self.icons_at = Some(Instant::now() + self.icons_pause);
                self.icons_pause = (self.icons_pause * 2).min(LONGEST_PAUSE);
                (self.emit)(Event::Icons { files });
            }
            Message::Leagues(leagues, at) => {
                (self.leagues, self.leagues_at) = (leagues.clone(), at);
                (self.emit)(Event::Leagues { leagues });
            }
            Message::Command(command) if command == "preview" => self.price_check(SAMPLE, None),
            Message::Command(command) => {
                if command == "quit" {
                    self.end();
                }
                (self.emit)(Event::Command { command });
            }
            Message::Answer { number, answer: Err(TradeError::Limited(seconds)), again: Some(retry) } if self.is_newest(number) => {
                self.retry = Some(*retry);
                (self.emit)(Event::SearchFailed { problem: "limited_again", detail: seconds.to_string() });
            }
            Message::Answer { number, answer, .. } if self.is_newest(number) => self.answer(answer),
            Message::Advised { number, answer } if self.is_newest(number) => self.advised(answer),
            Message::Valued { number, index, answer } if self.is_newest(number) => self.valued(index, answer),
            Message::Answer { .. } | Message::Advised { .. } | Message::Valued { .. } => {}
            Message::WatchAnswer { key, price, is_rough, problem } => self.watch_answer(&key, price, is_rough, problem),
            Message::Plugin { id, start, said } => self.plugin_said(&id, start, said),
            Message::Hour { league, hour, trades } if league == self.exchange_league => {
                let was_current = self.exchange.is_current(now());
                self.exchange.add(hour, trades);
                self.share_rates();
                if !was_current && self.exchange.is_current(now()) {
                    self.show_market();
                    self.renew_insight();
                    self.show_quotes();
                }
            }
            Message::Hour { .. } => {}
            Message::HoursDone { league } if league != self.exchange_league => self.is_loading = false,
            Message::HoursDone { .. } => {
                self.is_loading = false;
                self.next_load = Instant::now() + EXCHANGE_PAUSE;
                if let Err(e) = self.cache.save_small(&exchange_file(&self.exchange_league), &self.exchange) {
                    log::warn!("cannot store the exchange prices: {e}");
                }
                self.show_market();
                self.note_wealth();
                self.show_journal();
            }
            Message::RewardsRead { number, answer } => self.rewards_read(number, answer),
            Message::Looked { is_asked, answer } => self.looked_for_update(is_asked, answer),
            // The new version starts when this one ends
            Message::Installed(Ok(())) => {
                self.end();
                (self.emit)(Event::Command { command: "quit".into() });
            }
            Message::Installed(Err(e)) => {
                log::error!("the update failed: {e}");
                (self.update.state, self.update.detail) = (State::Failed, e.to_string());
                self.show_update();
            }
            Message::Quoted { id, worth } => self.quoted(&id, worth),
            // What was asked for another league or account
            Message::StashRead(_) | Message::StashPriced { .. } if self.stash.drops_late() => {}
            Message::StashRead(Ok(mut found)) => {
                log::info!("{} of {} items in the stash", found.items.len(), found.total);
                if self.is_on("sales") {
                    for item in &mut found.gone {
                        item.name = item.goods.as_deref().map_or_else(|| item.name.clone(), |goods| self.local_name(goods));
                    }
                    let league = self.stash.league().to_owned();
                    let rates = self.current_exchange().filter(|_| self.exchange_league == league).map(Exchange::rates).unwrap_or_default();
                    let rate = |currency: &str| if currency == "exalted" { Some(1.0) } else { rates.get(currency).copied() };
                    if self.journal.read_stash(&found.gone, &found.items, &league, self.stash.read_at(), rate) {
                        self.show_journal();
                    }
                }
                let is_whole = !found.is_partial;
                self.stash.was_read(found);
                self.stash.save(&self.cache);
                if is_whole {
                    self.note_stash();
                }
                self.show_stash();
                self.note_wealth();
                self.show_journal();
            }
            Message::StashPriced { text, worth: Ok(worth) } => {
                self.stash.was_priced(text, worth);
                self.stash.save(&self.cache);
                self.show_stash();
                self.show_journal();
            }
            // Asking again changes nothing, and the other items wait
            Message::StashPriced { text, worth: Err(TradeError::Refused(why)) } => {
                log::warn!("no price for an item of the stash: {why}");
                self.stash.was_priced(text, None);
                self.show_stash();
            }
            Message::StashRead(Err(e)) | Message::StashPriced { worth: Err(e), .. } => {
                log::warn!("the stash waits: {e}");
                let (problem, detail) = problem_of(&e);
                let pause = if let TradeError::Limited(seconds) = e { Some(Duration::from_secs(seconds + 5)) } else { None };
                self.stash.failed(problem, detail, pause);
                self.show_stash();
            }
            Message::Log(lines, is_new) => {
                let areas = lines.iter().filter_map(|line| match read_line(line)?.1 {
                    LogEvent::Area { id, level, .. } => Some((id, level)),
                    _ => None,
                });
                for (area, level) in areas.collect::<Vec<_>>() {
                    self.is_away = !is_safe(&area);
                    if is_new {
                        // The stash is closed now
                        self.hide_marks();
                        if is_safe(&area) {
                            self.stash.visit();
                        }
                        self.plugins.tell("area", serde_json::json!({ "id": area, "level": level }));
                    }
                    self.enter_area(area, is_new);
                }
                // Without the module nothing is written down
                if self.journal.read_log(&lines, is_new && self.is_on("session")) {
                    self.show_journal();
                }
            }
        }
    }

    fn request(&mut self, request: Request) {
        match request {
            Request::Search { filters, options, is_suggested } => self.search_again(&filters, &options, is_suggested),
            Request::Advise { options } => self.advise(&options),
            Request::AiKey { provider, key } => self.set_key(provider, &key),
            Request::Save { config } => self.save(config),
            Request::Preview => self.price_check(SAMPLE, None),
            Request::Quit => {
                self.end();
                (self.emit)(Event::Command { command: "quit".into() });
            }
            Request::ValueOf { index, filters, options } => self.value_of_filter(index, &filters, &options),
            Request::Pictures => {
                if let Err(e) = private_folder(&pictures_folder()) {
                    log::warn!("cannot make the folder for pictures: {e}");
                }
                self.show_pictures();
            }
            Request::Power { on: false } => {
                self.link = None;
                self.is_connected = false;
                self.give_up_waiting();
                self.hide_marks();
                log::info!("switched off");
                (self.emit)(Event::Game { connected: false, link: String::new() });
            }
            Request::Power { on: true } => {
                if self.link.is_none() {
                    log::info!("switched on");
                    self.link = Some(connect(&self.config, &self.emit, &self.messages));
                }
            }
            Request::Companion => {
                self.journal.open_session(None);
                self.show_market();
                self.show_journal();
                self.show_stash();
                self.show_pictures();
                self.show_recent();
                self.show_gear();
                self.show_guide();
                self.show_plugins();
            }
            Request::LookForUpdate => self.look_for_update(true),
            Request::InstallUpdate => self.install_update(),
            Request::ReadStash => {
                self.stash.refresh();
                self.show_stash();
            }
            Request::CheckStash { index } => {
                let Some(text) = self.stash.items().get(index).map(|i| i.text.clone()).filter(|t| !t.is_empty()) else { return };
                self.check(&text, None, self.config.tolerance);
            }
            Request::Loot => {
                if let (Some((item, _)), Some(worth)) = (&self.current, self.worth) {
                    let count = item.stack.map_or(1, |(count, _)| count);
                    self.journal.add_loot(item.name.clone(), count, worth);
                    self.show_journal();
                }
            }
            Request::AddLoot { name, value } => {
                self.journal.add_loot(name, 1, value);
                self.show_journal();
            }
            Request::UndoLoot => {
                self.journal.undo_loot();
                self.show_journal();
            }
            Request::SetStrategy { name } => {
                self.journal.set_strategy(&name);
                self.show_journal();
            }
            Request::EndSession => {
                let over = self.journal.end_session();
                self.journal.open_session(over);
                // The tabs were read in this session already, so what is there now is the start of the next one
                if self.stash_start.is_some() {
                    self.note_stash();
                }
                self.show_journal();
            }
            Request::OpenSession { started } => {
                self.journal.open_session(started);
                self.show_journal();
            }
            Request::Hold { counts } => self.hold(counts),
            Request::HoldItem => {
                if let Some(counted) = &self.counted {
                    self.count_stack(counted.before.is_none());
                    self.renew_insight();
                } else if let Some((item, _)) = &self.current {
                    let count = item.stack.map_or(1, |(count, _)| count);
                    self.hold(BTreeMap::from([(item.info.ref_name.clone(), count)]));
                }
            }
            Request::AddSale { name, amount, currency, is_purchase } => {
                let Some(league) = self.league().filter(|_| amount > 0.0 && !name.trim().is_empty()) else { return };
                let (exalted, price) = (self.rate(&currency).map(|rate| rate * amount), Asked { amount, currency });
                let (time, name) = (now(), name.trim().to_owned());
                self.journal.add_sale(Sale { league, time, after: time, name, count: 1, price, exalted, divine: self.rate("divine"), is_purchase, ..Sale::default() });
                self.show_journal();
            }
            Request::RemoveSale { index } => {
                self.journal.remove_sale(index);
                self.show_journal();
            }
            Request::Watch { filters, options } => {
                let Some((item, _)) = &self.current else { return };
                let watched = Watched {
                    name: item.name.clone(),
                    league: self.league().unwrap_or_default(),
                    text: item.raw_text.clone(),
                    subject: self.subject.clone(),
                    folder: String::new(),
                    filters,
                    options,
                    price: self.worth.map(|w| w / f64::from(item.stack.map_or(1, |(count, _)| count.max(1)))),
                    before: None,
                    is_rough: self.is_rough,
                    time: now(),
                };
                let mut watched = watched;
                // It stays where the user sorted it in
                if let Some(at) = self.journal.watched.iter().position(|w| w.key() == watched.key()) {
                    let old = self.journal.watched.remove(at);
                    (watched.name, watched.folder) = (old.name, old.folder);
                }
                self.journal.watched.insert(0, watched);
                self.journal.save_watched();
                self.show_journal();
            }
            Request::Recheck { index } => self.recheck(index),
            Request::Unwatch { index } if index < self.journal.watched.len() => {
                self.journal.watched.remove(index);
                self.journal.save_watched();
                self.show_journal();
            }
            Request::Unwatch { .. } => {}
            Request::OpenWatched { index } => self.open_watched(index),
            Request::SortWatched { index, name, folder } => {
                let Some(watched) = self.journal.watched.get_mut(index) else { return };
                if !name.trim().is_empty() {
                    name.trim().clone_into(&mut watched.name);
                }
                folder.trim().clone_into(&mut watched.folder);
                self.journal.save_watched();
                self.show_journal();
            }
            Request::Equip => self.wear(),
            Request::Unequip { index } => self.take_off(index),
            Request::FindUpgrade { index } => self.find_upgrade(index),
            Request::ImportBuild { code } => self.import_build(&code),
            Request::Note { id, name, text } => {
                self.journal.set_note(id, name, text);
                self.show_journal();
            }
            Request::DropNote { id } => {
                self.journal.drop_note(id);
                self.show_journal();
            }
            Request::SaveProfile { name } => {
                self.journal.profiles.insert(name, self.config.clone());
                self.journal.save_profiles();
                self.show_journal();
            }
            Request::LoadProfile { name } => {
                let Some(mut config) = self.journal.profiles.get(&name).cloned() else { return };
                // Who may see something is no matter of taste that changes with a profile
                (config.ai, config.mcp) = (self.config.ai.clone(), self.config.mcp);
                (config.read_log, config.updates) = (self.config.read_log, self.config.updates);
                config.off.remove("plugins");
                config.off.extend(self.config.off.get("plugins").cloned());
                config.stash.account.clone_from(&self.config.stash.account);
                config.plugins.clone_from(&self.config.plugins);
                // What the user wrote since then would be lost
                (config.texts, config.alarms) = (self.config.texts.clone(), self.config.alarms.clone());
                // A profile from before the three sets of ratings has none
                for (kept, own) in [
                    (&mut config.map_ratings, &self.config.map_ratings),
                    (&mut config.map_ratings_2, &self.config.map_ratings_2),
                    (&mut config.map_ratings_3, &self.config.map_ratings_3),
                ] {
                    if kept.is_empty() {
                        kept.clone_from(own);
                    }
                }
                self.save(config.clone());
                (self.emit)(Event::Config { config, first_start: false });
            }
            Request::DeleteProfile { name } => {
                self.journal.profiles.remove(&name);
                self.journal.save_profiles();
                self.show_journal();
            }
            Request::PriceHistory { name } => {
                let points = self.exchange.history(&name);
                (self.emit)(Event::PriceHistory { name, points });
            }
            Request::Find { text } => self.find_things(text),
            Request::PriceMap => {
                if let Some((map, cursor)) = self.map.take() {
                    self.price_check(&map.raw_text, Some(cursor));
                }
            }
            Request::CheckText { text } => self.price_check(&text, None),
            Request::ForgetRecent => self.forget_recent(),
            Request::CheckThing { subject } => self.check_thing(&subject),
            Request::Quote { subjects } => self.quote(subjects),
            Request::Rework { change } => self.rework(&change),
            // The answer can still be one for the league before
            Request::Remember { league, .. } if league.is_some() && league != self.league() => {}
            Request::Remember { x, y, price, is_rough, .. } => self.remember((x, y), Value { price, is_rough }),
            // Nobody waits for the price any more
            Request::Closed => self.give_up_waiting(),
            Request::ForgetTags => self.forget_tags(),
            Request::ForgetItem { id } => self.forget_item_of_wealth(id),
            Request::Copy { text } => {
                if let Some(link) = &self.link {
                    link.copy(text);
                }
            }
            Request::Type { index } => self.type_text(index),
            Request::FindSettings => self.find_settings(),
            Request::ImportSettings { path } => self.import_settings(&path),
            Request::GuideStep { id, done } => self.progress(|progress, _| progress.set(&id, done)),
            Request::GuideFrom { id } => self.progress(|progress, guide| progress.up_to(guide, &id)),
            Request::GuideReset => self.progress(|progress, _| *progress = Default::default()),
            Request::ImportGuide { path } => self.import_guide(&path),
            Request::ExportGuide => self.export_guide(),
            Request::ReadPlugins => {
                self.plugins.forgive();
                self.update_plugins();
            }
        }
    }

    fn set_key(&mut self, provider: Provider, key: &str) {
        if key.is_empty() && self.keys.get(provider).is_none() {
            return;
        }
        if let Err(e) = self.keys.set(provider, key) {
            (self.emit)(Event::SaveFailed { detail: e.to_string() });
        }
        (self.emit)(Event::AiKeys { providers: self.keys.known() });
    }

    fn is_on(&self, module: &str) -> bool {
        !self.config.off.contains(module)
    }

    /// The league the user chose, or the current one.
    fn league(&self) -> Option<String> {
        Some(self.config.league.clone()).filter(|l| !l.is_empty()).or(self.leagues.first().cloned())
    }

    /// Asks for the leagues again after a while, since a new one can begin while Devisio runs.
    fn renew_leagues(&self) {
        if now().saturating_sub(self.leagues_at) >= LEAGUES_AGE {
            load_leagues(self.client.clone(), self.messages.clone());
        }
    }

    /// The price in the window, and one that is searched now, are for the league before.
    fn leave_league(&mut self) {
        self.next_number();
        (self.worth, self.found, self.is_paid) = (None, None, false);
        (self.emit)(Event::LeagueChanged);
    }

    /// Loads the trades of the hours that are missing, while Devisio is in use.
    fn load_exchange(&mut self) {
        let Some(league) = self.league() else { return };
        if self.exchange_league != league {
            if !self.exchange_league.is_empty() {
                self.leave_league();
            }
            self.exchange = self.cache.load(&exchange_file(&league));
            self.exchange_league = league.clone();
            self.next_load = Instant::now();
            self.share_rates();
            self.show_market();
            // The price window and the lists can still show the prices of the other league
            self.renew_insight();
            self.quotes.belong_to(&league);
            self.show_quotes();
        }
        let is_wanted = self.is_on("market") && self.last_use.elapsed() < INTEREST;
        if self.is_loading || !is_wanted || Instant::now() < self.next_load {
            return;
        }
        let hours = self.exchange.missing(now());
        if hours.is_empty() {
            return;
        }
        self.is_loading = true;
        log::info!("loading {} hours of exchange trades", hours.len());
        let (client, messages) = (self.client.clone(), self.messages.clone());
        let work = move || {
            let mut has_failed = false;
            for (number, hour) in hours.into_iter().enumerate() {
                if number > 0 {
                    std::thread::sleep(Duration::from_millis(500));
                }
                match guarded(|| Ok(exchange::read_hour(&client.public(&exchange::url(hour))?, hour, &league))) {
                    Ok(Some(trades)) => drop(messages.send(Message::Hour { league: league.clone(), hour, trades })),
                    Ok(None) => log::info!("the site has no trades of the hour {hour} yet"),
                    Err(e) => {
                        log::warn!("no exchange trades: {e}");
                        // A single hour can be broken, and the others are still of use
                        let is_single = matches!(e, TradeError::Site(_) | TradeError::Refused(_)) && !std::mem::replace(&mut has_failed, true);
                        if !is_single {
                            break;
                        }
                    }
                }
            }
            let _ = messages.send(Message::HoursDone { league });
        };
        std::thread::Builder::new().name("exchange".into()).spawn(work).expect("the system can start a thread");
    }

    /// What a currency of the trade site is worth in Exalted Orbs now.
    fn rate(&self, currency: &str) -> Option<f64> {
        if currency == "exalted" { Some(1.0) } else { self.current_exchange()?.rates().get(currency).copied() }
    }

    fn uses_stash(&self) -> bool {
        self.is_on("stash") && tabs::is_account(&self.config.stash.account) && self.link.is_some()
    }

    /// Without the lists of the site some items cannot be read, so those come first.
    fn can_work_on_stash(&self) -> bool {
        let is_in_use = self.is_connected || self.last_use.elapsed() < INTEREST;
        self.uses_stash() && is_in_use && !self.lists.is_empty() && self.league().is_some()
    }

    /// Starts the next search for the stash when its time has come.
    fn work_on_stash(&mut self) {
        let Some(league) = self.league().filter(|_| self.can_work_on_stash() && self.quotes.is_idle()) else { return };
        let account = self.config.stash.account.trim().to_owned();
        self.stash.belong_to(&league, &account);
        if self.stash.read_at() == 0 {
            // Another league or account, whose items are no gain
            self.stash_start = None;
        }
        let Some(job) = self.stash.next(self.config.stash.prices) else { return };
        self.share_rates();
        let (client, messages, lists) = (self.client.background(), self.messages.clone(), self.lists.clone());
        let work: Box<dyn FnOnce() + Send> = match &job {
            Job::Read => {
                // Also without the list of sales, since a large stash needs several readings
                let before = self.stash.items().to_vec();
                Box::new(move || {
                    let _ = messages.send(Message::StashRead(guarded(|| tabs::load(&client, &league, &account, &lists, &before))));
                })
            }
            Job::Price(text) => {
                let (text, sellers, tolerance) = (text.clone(), read_sellers(&self.config.sellers), self.config.tolerance);
                Box::new(move || {
                    let worth = guarded(|| tabs::price(&client, &league, &text, &lists, sellers, tolerance));
                    let _ = messages.send(Message::StashPriced { text, worth });
                })
            }
        };
        self.stash.busy = Some(job);
        self.show_stash();
        std::thread::Builder::new().name("stash".into()).spawn(work).expect("the system can start a thread");
    }

    fn show_stash(&self) {
        if !self.is_on("stash") {
            return;
        }
        let (exchange, is_current) = (&self.exchange, self.current_exchange().is_some());
        (self.emit)(Event::Stash(Box::new(self.stash.view_by(exchange, is_current, |name| self.local_name(name)))));
    }

    fn hide_marks(&mut self) {
        self.hide_waystones();
        self.hide_tags();
        if self.stash.shown.take().is_some() {
            (self.emit)(Event::Marks(self.stash.marks(0.0, None)));
        }
        if let Some(spots) = self.spots.take() {
            self.quotes.drop_waiting(&spots.ids());
            self.show_spots(None);
        }
    }

    /// The user pressed the hotkey for the prices in the game.
    fn toggle_marks(&mut self) {
        // After a click in the stash the marks can be old, so the key renews them
        // Without kept prices there is no picture that could be old
        let is_current = self.sight.is_there() || !self.keeps_prices();
        if is_current && (self.stash.shown.is_some() || self.shown_tags > 0) || self.spots.is_some() {
            return self.hide_marks();
        }
        if let Some(link) = &self.link {
            link.take_picture();
        }
    }

    /// Types one of the user's texts into the game: one message, or one search.
    fn type_text(&self, index: usize) {
        let (Some(text), Some(link)) = (self.config.texts.get(index), &self.link) else { return };
        let body = text.text.clone();
        link.type_text(match text.kind {
            TextKind::Search => Typing::Search { text: body },
            TextKind::Chat => Typing::Chat { text: body, send: true },
            TextKind::Draft => Typing::Chat { text: body, send: false },
        });
    }

    /// Asks to be told when the user goes on playing.
    fn watch(&mut self, what: Watch) {
        self.watched = what;
        if let Some(link) = &self.link {
            link.watch(what);
        }
    }

    /// Finds out what the game shows and marks the prices there.
    fn mark_picture(&mut self, picture: Option<Picture>, (width, height): (u16, u16)) {
        let (width, height) = (f64::from(width), f64::from(height.max(1)));
        let aspect = width / height;
        self.watch(Watch::All);
        let (settings, uses_stash) = (&self.config.stash, self.uses_stash());
        let items = if uses_stash { self.stash.items() } else { &[] };
        // All black when a Vulkan program gives its pictures to someone else
        let picture = picture.filter(|p| p.rgb.iter().any(|c| *c > 8));
        let shown = match &picture {
            Some(p) => {
                let view = grid::Picture { width: p.width, height: p.height, rgb: &p.rgb };
                let shown = if self.is_on("stash") { tabs::find_shown(&view, items, settings.correction) } else { Err(NotShown::NoStash) };
                if let Some(told) = shown.is_err().then(|| self.count_tab(&view)).flatten() {
                    self.asked_for_picture = false;
                    self.show_no_marks(aspect);
                    // Prices of single stacks that the user checked can still lie there
                    self.sees(picture.expect("it was read just now"));
                    return (self.emit)(told);
                }
                if matches!(shown, Err(NotShown::NoStash)) && self.mark_spots(&view) {
                    return;
                }
                shown
            }
            None if !uses_stash => return self.show_note("no_picture", aspect),
            None => {
                log::warn!("no picture of the game, so the prices go where the settings say");
                tabs::assume_shown((width, height), items, &settings.tab, settings.layout, settings.correction).ok_or(NotShown::OtherTab)
            }
        };
        log::info!("stash: {shown:?}");
        // They need no public tab
        self.asked_for_picture = false;
        if picture.map_or(0, |p| self.sees(p)) > 0 && shown.is_err() {
            return self.show_no_marks(aspect);
        }
        if !uses_stash && matches!(shown, Err(NotShown::OtherTab)) {
            return self.show_note("marks_no_account", aspect);
        }
        if shown.is_err() && !matches!(shown, Err(NotShown::OtherTab)) && (self.is_on("ritual") || self.is_on("expedition")) {
            return self.show_note("marks_nothing", aspect);
        }
        let problem = shown.as_ref().err().copied();
        self.stash.shown = shown.ok();
        self.pages.set_shown(self.stash.shown.clone());
        let is_old = self.stash.shown.as_ref().is_some_and(|s| s.is_old);
        if is_old || problem == Some(NotShown::OtherTab) {
            self.stash.visit();
        }
        self.show_stash();
        (self.emit)(Event::Marks(self.stash.marks(aspect, problem)));
    }

    fn show_no_marks(&mut self, aspect: f64) {
        self.stash.shown = None;
        self.pages.set_shown(None);
        (self.emit)(Event::Marks(self.stash.marks(aspect, None)));
    }

    pub(crate) fn show_note(&self, note: &'static str, aspect: f64) {
        log::info!("nothing to mark: {note}");
        (self.emit)(Event::Marks(MarksView { note: Some(note), ..self.stash.marks(aspect, None) }));
    }

    /// Lets the price check convert currencies without asking the trade site for their rates.
    fn share_rates(&self) {
        // Without current ones the trade site tells the rates
        self.client.set_traded(&self.exchange_league, self.current_exchange().map(Exchange::rates).unwrap_or_default());
    }

    fn show_journal(&self) {
        let is_current = self.current_exchange().is_some();
        let stash = (self.is_on("stash") && self.stash.read_at() > 0).then(|| {
            let start = self.stash_start.as_ref().filter(|(session, _)| *session == self.journal.session());
            let worth = |items: &[StashItem]| self.stash.worth_of(items, &self.exchange, is_current);
            // Without the sales each sold item would look like a loss
            StashWorth { now: worth(self.stash.items()), start: start.filter(|_| self.is_on("sales")).map(|(_, items)| worth(items)) }
        });
        (self.emit)(Event::Journal(Box::new(self.journal.view(self.wealth(), stash, &self.config.language))));
    }

    /// Notes what is in the tabs at the start of a session, to tell the gain later.
    fn note_stash(&mut self) {
        let session = self.journal.session();
        if session != 0 && self.stash_start.as_ref().is_none_or(|(of, _)| *of != session) {
            self.stash_start = Some((session, self.stash.items().to_vec()));
        }
    }

    fn show_market(&self) {
        let changes: HashMap<String, f64> = self.exchange.movers().into_iter().map(|(name, _, change)| (name, change)).collect();
        let goods = self.exchange.names().into_iter().filter_map(|id| {
            let traded = self.exchange.price(&id)?;
            Some(GoodsView {
                name: self.local_name(&id),
                price: self.price(&id, traded.price),
                per_hour: traded.per_hour,
                is_rough: traded.reliability == Reliability::Low,
                change: changes.get(&id).copied(),
                id,
            })
        });
        let data = by_language(&self.config.language);
        // What the user rated on a waystone can be changed in the list too
        let mut rated: Vec<&str> = danger::known().collect();
        rated.extend(self.config.ratings().keys().map(String::as_str).filter(|id| !danger::known().any(|known| known == *id)));
        let rating = |id: &str| RatingView { id: id.to_owned(), text: danger::text(data, id), usual: danger::usual(id) };
        (self.emit)(Event::Market(Box::new(MarketView {
            league: self.exchange_league.clone(),
            time: self.exchange.newest().unwrap_or(0),
            loading: self.is_loading,
            divine: value_of(&self.exchange, "Divine Orb"),
            chaos: value_of(&self.exchange, "Chaos Orb"),
            goods: goods.collect(),
            ratings: rated.into_iter().map(rating).collect(),
        })));
    }

    /// The name of goods in the language of the interface.
    fn local_name(&self, name: &str) -> String {
        name_in(&self.config.language, name).unwrap_or_else(|| name.to_owned())
    }

    /// The price of goods. That of a Divine Orb is not told in Divine Orbs.
    fn price(&self, name: &str, exalted: f64) -> Price {
        price_in(exalted, value_of(&self.exchange, "Divine Orb").filter(|_| name != "Divine Orb"))
    }

    fn current_exchange(&self) -> Option<&Exchange> {
        Some(&self.exchange).filter(|e| e.is_current(now()))
    }

    /// Shows the prices that arrived after the item.
    fn renew_insight(&mut self) {
        let Some((item, _)) = &self.current else { return };
        let insight = self.insight(item);
        if let Some(traded) = &insight.traded {
            self.is_paid = traded.reliability != "low";
            self.is_rough = !self.is_paid;
            if self.is_paid || self.worth.is_none() {
                self.worth = Some(traded.stack.unwrap_or(traded.price).exalted);
            }
        }
        (self.emit)(Event::Insight { insight: Box::new(insight) });
    }

    fn insight(&self, item: &Item) -> Insight {
        let counts = self.counted.as_ref().map(|c| c.before.is_some());
        let mut insight = Insight { can_equip: can_equip(item), counts, ..Insight::default() };
        if self.is_on("market") {
            let name = &item.info.ref_name;
            if let Some(traded) = self.current_exchange().filter(|_| item.is_goods()).and_then(|e| e.price(name)) {
                let points = self.exchange.history(name);
                let day = points.iter().filter(|(time, _)| *time + 24 * 3600 >= traded.time).map(|(_, price)| *price);
                let count = item.stack.map(|(count, _)| count).filter(|count| *count > 1);
                insight.traded = Some(TradedView {
                    price: self.price(name, traded.price),
                    stack: count.map(|count| self.price(name, traded.price * f64::from(count))),
                    low: self.price(name, day.clone().fold(traded.price, f64::min)),
                    high: self.price(name, day.fold(traded.price, f64::max)),
                    per_hour: traded.per_hour,
                    reliability: reliability_name(traded.reliability),
                    time: traded.time,
                });
                insight.trend = self.exchange.trend(name);
            }
        }
        if self.is_on("maps") {
            insight.danger = danger(item, self.config.ratings());
        }
        if self.is_on("craft") {
            insight.craft = craft(item).filter(|_| insight.can_equip);
            let step = |name: &&'static str| Step { name: self.local_name(name), kind: devisio_core::data::english().goods().find(|b| b.ref_name == **name).and_then(|b| b.trade_tag.as_deref()), cost: self.current_exchange().and_then(|e| value_of(e, name)) };
            insight.steps = insight.craft.iter().flat_map(|c| &c.steps).map(step).collect();
        }
        if self.is_on("gear") {
            let worn_gear = &self.journal.gear;
            let others = worn_gear.worn.iter().enumerate().filter(|(_, w)| Some(&w.category) == item.category.as_ref() && w.text != item.raw_text);
            let old = |(place, worn): (usize, &devisio_core::compare::Equipped)| {
                let old = parse(&worn.text, &self.lists).ok()?;
                let differences = compare(item, &old);
                Some(Comparison { name: worn.name.clone(), differences, totals: gear::changes_with(item, place, &self.worn, worn_gear, self.config.gear.penalty), is_partial: worn_gear.character.is_none() })
            };
            // For jewels every one would be a guess
            insight.compare = others.take(3).filter_map(old).collect();
        }
        if self.is_on("links") {
            insight.links = links(item);
        }
        self.add_things(item, &mut insight);
        insight
    }

    fn recheck(&mut self, index: usize) {
        let Some(watched) = self.journal.watched.get(index).cloned() else { return };
        let Some(item) = self.watched_item(&watched) else { return };
        let mut filters = stat_filters(&item, self.config.tolerance, self.config.select_valuable);
        apply(&mut filters, &watched.filters);
        let search = read_options(&watched.options);
        self.share_rates();
        let (client, messages) = (self.client.clone(), self.messages.clone());
        let work = move || {
            let answer = guarded(|| find(&client, &watched.league, &item, &search, &filters, Fit::Wider));
            let (price, is_rough, problem) = match answer {
                Ok(results) => (results.fair.map(|p| p.exalted), results.reliability == "low", None),
                Err(e) => (None, false, Some(e.to_string())),
            };
            let _ = messages.send(Message::WatchAnswer { key: watched.key(), price, is_rough, problem });
        };
        std::thread::Builder::new().name("watch".into()).spawn(work).expect("the system can start a thread");
    }

    fn watched_item(&self, watched: &Watched) -> Option<Item> {
        match &watched.subject {
            Some(subject) => subject.item(&self.config.language),
            None => parse(&watched.text, &self.lists).ok(),
        }
    }

    fn open_watched(&mut self, index: usize) {
        let Some(watched) = self.journal.watched.get(index).cloned() else { return };
        let Some(item) = self.watched_item(&watched) else { return };
        self.open(item, None, Opening { saved: Some((watched.filters, watched.options)), ..Opening::with(self.config.tolerance) });
        self.subject = watched.subject;
    }

    fn watch_answer(&mut self, key: &str, price: Option<f64>, is_rough: bool, problem: Option<String>) {
        if let Some(detail) = problem {
            return (self.emit)(Event::Notice { notice: "site", detail });
        }
        // The user can have changed the list meanwhile
        if let Some(watched) = self.journal.watched.iter_mut().find(|w| w.key() == key) {
            // A price of slightly other items tells no change
            watched.before = watched.price.filter(|_| !watched.is_rough && !is_rough);
            watched.is_rough = is_rough;
            watched.price = price;
            watched.time = now();
        }
        self.journal.save_watched();
        self.show_journal();
    }

    fn follow_log(&mut self) {
        self.log = None;
        if !self.config.read_log || !["session", "hud", "guide"].iter().any(|m| self.is_on(m)) {
            return;
        }
        let Some(game) = devisio_platform::system().game else { return };
        let messages = self.messages.clone();
        let send = move |lines, is_new| drop(messages.send(Message::Log(lines, is_new)));
        self.log = Some(follow(game.folder.join("logs/Client.txt"), send));
    }

    fn apply_autostart(&self) {
        if let Err(e) = set_autostart(self.config.autostart) {
            log::warn!("cannot change the autostart: {e}");
            (self.emit)(Event::SaveFailed { detail: e.to_string() });
        }
    }

    fn game_event(&mut self, event: GameEvent) {
        match event {
            GameEvent::Connected { link } => {
                log::info!("game found: {link}");
                // Now the options of the running gamescope are known
                let system = system_view();
                self.may_ask_for_keys = system.desktop == "GNOME (Wayland)" && link.starts_with("Xwayland");
                (self.emit)(Event::System(system));
                self.is_connected = true;
                self.renew_leagues();
                self.stash.visit();
                if self.config.read_log && self.is_on("session") {
                    self.journal.game_opened();
                    self.show_journal();
                }
                (self.emit)(Event::Game { connected: true, link });
            }
            GameEvent::Lost => {
                log::info!("game closed");
                self.is_connected = false;
                self.journal.game_closed();
                self.hide_marks();
                (self.emit)(Event::Game { connected: false, link: String::new() });
            }
            GameEvent::Touched(touch) => {
                self.touched_waystones(touch);
                self.touched(touch);
            }
            GameEvent::Item(copied) => {
                self.watch(Watch::All);
                let (width, height) = copied.size;
                let ((x, y), aspect) = (copied.cursor, f64::from(width) / f64::from(height.max(1)));
                let cursor = Cursor { x, y, aspect, in_stash: self.is_in_stash(x, y, aspect), round: self.round };
                if copied.action == Action::MapCheck && self.check_map(&copied.text, cursor) {
                    return;
                }
                self.checked(&copied.text, cursor);
                if !self.price_spot(&copied.text, cursor) {
                    self.price_check(&copied.text, Some(cursor));
                    if let Some(item) = self.original.clone().filter(|_| self.is_on("maps")) {
                        self.mark_waystone(item, cursor);
                    }
                }
            }
            GameEvent::NothingCopied if self.spots.as_ref().is_some_and(Spots::is_ritual) => self.show_spots(Some("nothing_copied")),
            GameEvent::NothingCopied => {
                self.watch(Watch::All);
                self.forget_item();
                let problem = if self.may_ask_for_keys { "nothing_copied_gnome" } else { "nothing_copied" };
                (self.emit)(Event::BadItem { problem, detail: String::new(), cursor: None });
            }
            GameEvent::Pressed(action) => {
                self.watch(Watch::All);
                let command = match action {
                    Action::OneWidget(number) => match self.config.widgets.keys().nth(number.into()) {
                        Some(name) => return (self.emit)(Event::Command { command: format!("widget:{name}") }),
                        None => return,
                    },
                    Action::PriceCheck | Action::MapCheck => return,
                    Action::Prices => return self.toggle_marks(),
                    Action::ToggleOverlay => "toggle",
                    Action::Overview => "overview",
                    Action::Picture => {
                        self.show_pictures();
                        "picture"
                    }
                    Action::Stopwatch => "stopwatch",
                    Action::ResetStopwatch => "reset_stopwatch",
                    Action::Texts => "texts",
                    Action::Widgets => "widgets",
                    Action::GuideStep => return self.finish_step(),
                    Action::Type(index) => return self.type_text(index.into()),
                };
                (self.emit)(Event::Command { command: command.into() });
            }
            GameEvent::Picture { picture, size } => self.mark_picture(picture, size),
            GameEvent::Typed(true) => {}
            GameEvent::Typed(false) => (self.emit)(Event::NotTyped),
            GameEvent::HotkeyTaken(action) => {
                let hotkey = match action {
                    Action::PriceCheck => &self.config.price_check_key,
                    Action::MapCheck => &self.config.maps_key,
                    Action::ToggleOverlay => &self.config.toggle_key,
                    Action::Overview => &self.config.companion_key,
                    Action::Prices => &self.config.stash.key,
                    Action::Picture => &self.config.pictures.key,
                    Action::Stopwatch => &self.config.hud.stopwatch_key,
                    Action::ResetStopwatch => &self.config.hud.reset_key,
                    Action::Texts => &self.config.texts_key,
                    Action::Widgets => &self.config.widgets_key,
                    Action::OneWidget(number) => match self.config.widgets.values().nth(number.into()) {
                        Some(widget) => &widget.key,
                        None => return,
                    },
                    Action::GuideStep => &self.config.guide.key,
                    Action::Type(index) => match self.config.texts.get(usize::from(index)) {
                        Some(text) => &text.key,
                        None => return,
                    },
                };
                log::warn!("the hotkey {hotkey} is taken");
                (self.emit)(Event::HotkeyProblem { hotkey: hotkey.clone(), problem: "taken" });
            }
        }
    }

    fn is_newest(&self, number: u64) -> bool {
        self.newest.load(Ordering::Relaxed) == number
    }

    /// The number for a new search. The answers to all before it no longer count.
    fn next_number(&mut self) -> u64 {
        self.retry = None;
        self.newest.fetch_add(1, Ordering::Relaxed) + 1
    }

    /// Its prices must not show up later under something else.
    fn forget_item(&mut self) {
        self.next_number();
        (self.current, self.original, self.subject, self.worth, self.found) = (None, None, None, None, None);
        self.counted = None;
    }

    fn price_check(&mut self, text: &str, cursor: Option<Cursor>) {
        self.check(text, cursor, self.config.tolerance);
    }

    fn check(&mut self, text: &str, cursor: Option<Cursor>, tolerance: f64) {
        self.check_with(text, cursor, Opening::with(tolerance));
    }

    fn check_with(&mut self, text: &str, cursor: Option<Cursor>, opening: Opening) {
        let item = match parse(text, &self.lists) {
            Ok(item) => item,
            Err(e) => {
                log::warn!("no price check: {e}");
                let (problem, detail) = match e {
                    ParseError::NotAnItem => ("not_an_item", String::new()),
                    ParseError::UnknownItem(name) => ("unknown_item", name),
                    ParseError::NoDetails => ("no_details", String::new()),
                };
                self.forget_item();
                return (self.emit)(Event::BadItem { problem, detail, cursor });
            }
        };
        if self.config.mcp && text != SAMPLE {
            if let Err(e) = self.cache.save(LAST_ITEM, &item.raw_text) {
                log::warn!("cannot store the item: {e}");
            }
        }
        self.open(item, cursor, opening);
    }

    /// Shows the price window for an item.
    fn open(&mut self, item: Item, cursor: Option<Cursor>, opening: Opening) {
        let mut filters = stat_filters(&item, opening.tolerance, self.config.select_valuable);
        self.counted = self.find_stack(&item, cursor);
        self.count_stack(self.config.count_currency);
        let insight = self.insight(&item);
        let related = insight.related.iter().flat_map(|r| r.all());
        self.ask_for_goods(related);
        self.show_quotes();
        // What players paid is better than what they ask, and spares the trade site a search
        let is_priced = insight.traded.as_ref().is_some_and(|t| t.reliability != "low");
        self.worth = insight.traded.as_ref().map(|t| t.stack.unwrap_or(t.price).exalted);
        self.is_paid = is_priced;
        self.is_rough = !is_priced;
        let is_suggested = opening.saved.is_none();
        let (search, options) = match opening.saved {
            Some((edits, options)) => {
                apply(&mut filters, &edits);
                (read_options(&options), options)
            }
            None => {
                let sellers = read_sellers(&self.config.sellers);
                let search = Search { sellers, max_price: opening.max_price, ..Search::for_item(&item) };
                let options = self.options(&search);
                (search, options)
            }
        };
        (self.emit)(Event::Item {
            item: Box::new(view(&item)),
            filters: filters.iter().map(filter_view).collect(),
            options,
            insight: Box::new(insight),
            cursor,
        });
        self.items += 1;
        self.tell_item(&item);
        self.note_checked(&item);
        self.original = Some(item.clone());
        self.current = Some((item, filters));
        (self.subject, self.found) = (None, None);
        // The answer to the search before must not show up here
        self.next_number();
        if !is_priced {
            self.search(search, is_suggested);
        }
    }

    fn options(&self, search: &Search) -> Options {
        Options {
            sellers: self.config.sellers.clone(),
            any_base: search.any_base,
            corrupted: search.corrupted.clone(),
            rarity: search.rarity.clone(),
            min_item_level: search.min_item_level,
            min_quality: search.min_quality,
            min_gem_level: search.min_gem_level,
            min_sockets: search.min_sockets,
            max_price: search.max_price,
            listed: search.listed.clone(),
            paid_with: search.paid_with.clone(),
        }
    }

    fn search_again(&mut self, edits: &[FilterEdit], options: &Options, is_suggested: bool) {
        let Some((_, filters)) = &mut self.current else { return };
        apply(filters, edits);
        // The user can have changed what it looks for
        self.notes_price = false;
        self.search(read_options(options), is_suggested);
    }

    /// The window can come back, and then it must not promise a search.
    fn give_up_waiting(&mut self) {
        if let Some(retry) = self.retry.take() {
            let left = retry.at.saturating_duration_since(Instant::now()).as_secs();
            (self.emit)(Event::SearchFailed { problem: "limited", detail: left.to_string() });
        }
    }

    /// What the user chose is searched just so. Else Devisio may add modifiers when it finds too many items.
    fn search(&mut self, search: Search, is_suggested: bool) {
        self.search_now(search, is_suggested, 0);
    }

    fn search_now(&mut self, search: Search, is_suggested: bool, tries: usize) {
        let Some((item, filters)) = self.current.clone() else { return };
        self.stash.make_room();
        (self.emit)(Event::Searching);
        self.share_rates();
        let (number, league) = (self.next_number(), self.league());
        let (client, messages) = (self.client.clone(), self.messages.clone());
        let fit = if is_suggested && self.config.select_valuable { Fit::Both } else { Fit::Wider };
        let work = move || {
            let answer = guarded(|| {
                let league = known_league(league, &client, &messages)?;
                find(&client, &league, &item, &search, &filters, fit).map(Box::new)
            });
            let again = match answer {
                Err(TradeError::Limited(seconds)) if tries < MOST_TRIES && seconds <= PATIENCE => {
                    let at = Instant::now() + Duration::from_secs(seconds + 1);
                    Some(Box::new(Retry { at, search, is_suggested, tries: tries + 1 }))
                }
                _ => None,
            };
            let _ = messages.send(Message::Answer { number, answer, again });
        };
        std::thread::Builder::new().name("search".into()).spawn(work).expect("the system can start a thread");
    }

    /// The search that is shown stays the newest one, so its next change also stops this.
    fn value_of_filter(&mut self, index: usize, edits: &[FilterEdit], options: &Options) {
        let Some((item, mut filters)) = self.current.clone().filter(|(_, f)| index < f.len()) else { return };
        apply(&mut filters, edits);
        filters[index].enabled = false;
        self.stash.make_room();
        self.share_rates();
        let (number, league, search) = (self.newest.load(Ordering::Relaxed), self.league(), read_options(options));
        let (client, messages) = (self.client.clone(), self.messages.clone());
        let work = move || {
            let answer = guarded(|| {
                let league = known_league(league, &client, &messages)?;
                find(&client, &league, &item, &search, &filters, Fit::Exact).map(Box::new)
            });
            let _ = messages.send(Message::Valued { number, index, answer });
        };
        std::thread::Builder::new().name("value".into()).spawn(work).expect("the system can start a thread");
    }

    fn valued(&self, index: usize, answer: Result<Box<Results>, TradeError>) {
        let without = match answer {
            Ok(results) => results,
            Err(e) => {
                log::warn!("no value of a modifier: {e}");
                let (problem, detail) = problem_of(&e);
                return (self.emit)(Event::SearchFailed { problem, detail });
            }
        };
        let divine = value_of(&self.exchange, "Divine Orb");
        // Prices of the same search already differ by a few percent from hour to hour
        let added = |with: f64, without: f64| if with - without < 0.05 * with { 0.0 } else { with - without };
        let price = self.found.zip(without.fair).map(|((with, _), fair)| price_in(added(with, fair.exalted), divine));
        let is_sure = without.reliability != "low" && self.found.is_some_and(|(_, sellers)| sellers >= 5);
        let with = self.found.map(|(with, _)| price_in(with, divine));
        (self.emit)(Event::Value { index, price, is_sure, with, without: without.fair });
    }

    fn show_pictures(&self) {
        if !self.is_on("pictures") {
            return;
        }
        let folder = pictures_folder();
        let is_picture = |name: &String| {
            let end = name.rsplit_once('.').map(|(_, end)| end.to_ascii_lowercase()).unwrap_or_default();
            // Qt for Windows comes without WebP
            ["png", "jpg", "jpeg", "gif", "bmp", "svg"].contains(&end.as_str()) || end == "webp" && !cfg!(windows)
        };
        let found = std::fs::read_dir(&folder).into_iter().flatten().flatten();
        let mut files: Vec<String> = found.filter_map(|f| f.file_name().into_string().ok()).filter(is_picture).collect();
        files.sort_by_key(|name| name.to_lowercase());
        (self.emit)(Event::Pictures { folder: folder.display().to_string(), files });
    }

    /// Asks the AI which modifiers make the price, and searches for those.
    fn advise(&mut self, options: &Options) {
        let Some((item, _)) = self.current.clone() else { return };
        // What the user changed does not say what the item is worth
        let filters = stat_filters(&item, self.config.tolerance, self.config.select_valuable);
        self.stash.make_room();
        (self.emit)(Event::Advising);
        self.share_rates();
        let (number, league, ai) = (self.next_number(), self.league(), self.config.ai.clone());
        let newest = self.newest.clone();
        let mut known = Known {
            league: String::new(),
            language: self.config.language.clone(),
            divine: self.current_exchange().and_then(|e| value_of(e, "Divine Orb")),
            normal: self.found,
        };
        let (key, search) = (self.keys.get(ai.provider), read_options(options));
        let (client, messages) = (self.client.clone(), self.messages.clone());
        let work = move || {
            let is_wanted = || newest.load(Ordering::Relaxed) == number;
            let answer = guarded(|| {
                known.league = known_league(league, &client, &messages)?;
                advise(&ai, key, &client, &item, &search, &filters, &known, is_wanted).map(Box::new)
            });
            let _ = messages.send(Message::Advised { number, answer });
        };
        std::thread::Builder::new().name("ai".into()).spawn(work).expect("the system can start a thread");
    }

    fn advised(&mut self, answer: Result<Box<Advised>, AiError>) {
        let Advised { advice, filters, results } = match answer {
            Ok(advised) => *advised,
            Err(AiError::Trade(e)) => return self.answer(Err(e)),
            Err(e) => {
                log::warn!("no advice: {e}");
                return (self.emit)(Event::SearchFailed { problem: e.name(), detail: e.to_string() });
            }
        };
        (self.emit)(Event::Advice {
            action: advice.action,
            reason: advice.reason,
            next: advice.next,
            filters: filters.iter().map(filter_view).collect(),
        });
        if let Some((_, current)) = &mut self.current {
            *current = filters;
        }
        self.answer(results.map(Box::new));
    }

    fn answer(&mut self, answer: Result<Box<Results>, TradeError>) {
        let mut results = match answer {
            Ok(results) => results,
            Err(e) => {
                log::warn!("{e}");
                let (problem, detail) = problem_of(&e);
                return (self.emit)(Event::SearchFailed { problem, detail });
            }
        };
        if let Some(filters) = results.narrowed.take() {
            (self.emit)(Event::Narrowed { filters: filters.iter().map(filter_view).collect() });
            if let Some((_, current)) = &mut self.current {
                *current = filters;
            }
        }
        if let (Some(fair), false) = (results.fair, results.limit.is_some()) {
            self.note_price(fair, results.reliability == "low");
        }
        self.found = results.fair.map(|fair| (fair.exalted, results.sellers));
        self.tell_results(&results);
        if let (Some(fair), false) = (results.fair, self.is_paid) {
            self.worth = Some(results.stack.unwrap_or(fair).exalted);
            self.is_rough = results.reliability == "low";
        }
        if let (Some(key), Some(fair), true) = (results.key.clone(), results.fair, self.is_on("market") && !results.similar) {
            let league = results.league.clone();
            self.journal.add_price(&Point { time: now(), league, key: key.clone(), fair: fair.exalted, sellers: results.sellers });
            results.trend = self.journal.history.trend(&results.league, &key);
        }
        (self.emit)(Event::Results(results));
    }

    fn save(&mut self, config: Config) {
        if let Err(e) = config.save(&self.folder) {
            log::error!("{e}");
            (self.emit)(Event::SaveFailed { detail: e.to_string() });
        }
        if wanted_hotkeys(&config) != wanted_hotkeys(&self.config) {
            if let Some(link) = &self.link {
                link.set_hotkeys(hotkeys(&config, &self.emit));
            }
        }
        let old = std::mem::replace(&mut self.config, config);
        if old.ratings() != self.config.ratings() {
            self.show_map(false);
            self.show_waystones();
            self.show_market();
        }
        if let Some(link) = self.link.as_ref().filter(|_| old.stash.wheel != self.config.stash.wheel) {
            link.set_wheel(self.config.stash.wheel);
        }
        if old.language != self.config.language {
            (self.emit)(Event::Suggestions { texts: suggest::texts(&self.config.language) });
        }
        self.client.set_account(&self.config.stash.account);
        if self.config.ai.provider == Provider::Local && self.config.ai.url != old.ai.url {
            // The key was meant for the address before
            self.set_key(Provider::Local, "");
        }
        let follows = |config: &Config| (config.read_log, ["session", "hud", "guide"].map(|m| config.off.contains(m)));
        if follows(&old) != follows(&self.config) {
            self.follow_log();
            match self.config.read_log && self.is_on("session") {
                true if self.is_connected => self.journal.game_opened(),
                true => {}
                false => self.journal.game_closed(),
            }
            self.show_journal();
        }
        if old.hud.character != self.config.hud.character {
            self.journal.choose_character(&self.config.hud.character);
            self.show_journal();
        }
        if old.gear != self.config.gear {
            self.show_gear();
        }
        if old.guide.name != self.config.guide.name {
            self.choose_guide();
        }
        if (&old.guide, &old.language, &old.off) != (&self.config.guide, &self.config.language, &self.config.off) {
            self.show_guide();
        }
        for id in self.config.plugins.difference(&old.plugins) {
            // Switched on with the command that the list shows now
            self.approved.extend(self.plugins.command(id).map(|command| (id.clone(), command)));
        }
        if self.config.plugins != old.plugins {
            if let Err(e) = self.data.save_small("plugins.json", &self.approved) {
                log::warn!("cannot store the commands of the plugins: {e}");
            }
        }
        if (&old.plugins, old.off.contains("plugins")) != (&self.config.plugins, self.config.off.contains("plugins")) {
            self.plugins.forgive();
            self.update_plugins();
        }
        if old.autostart != self.config.autostart {
            self.apply_autostart();
        }
        if old.off.contains("market") != self.config.off.contains("market") {
            self.keep_learned();
            self.start_learning();
        }
        if (old.language, old.off) != (self.config.language.clone(), self.config.off.clone()) {
            self.show_market();
        }
        if old.stash != self.config.stash {
            self.show_stash();
        }
        if !self.uses_stash() && self.stash.shown.is_some() {
            self.hide_marks();
        }
    }
}

/// How the interface names an error of the trade site.
fn problem_of(error: &TradeError) -> (&'static str, String) {
    match error {
        TradeError::Limited(seconds) => ("limited", seconds.to_string()),
        TradeError::Site(text) | TradeError::Refused(text) => ("site", text.clone()),
        TradeError::Network(text) => ("network", text.clone()),
    }
}

pub fn cache_folder() -> PathBuf {
    let dirs = directories::ProjectDirs::from("", "", "devisio");
    dirs.map_or_else(|| PathBuf::from("."), |d| d.cache_dir().to_owned())
}

/// A text that breaks the reader must not end the whole program. Returns whether the work was done.
fn survives(work: impl FnOnce()) -> bool {
    let is_done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)).is_ok();
    if !is_done {
        log::error!("this failed, Devisio goes on");
    }
    is_done
}

/// Without an answer the window would wait forever, so a search that breaks counts as a failed one.
fn guarded<T, E: From<TradeError>>(work: impl FnOnce() -> Result<T, E>) -> Result<T, E> {
    let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(work));
    done.unwrap_or_else(|_| Err(TradeError::Refused("internal error".into()).into()))
}

/// The league to search in. Right after the start the list of leagues can still be missing.
fn known_league(league: Option<String>, client: &TradeClient, messages: &Sender<Message>) -> Result<String, TradeError> {
    match league {
        Some(league) => Ok(league),
        None => {
            let leagues = client.leagues()?;
            let _ = messages.send(Message::Leagues(leagues.clone(), now()));
            leagues.into_iter().next().ok_or_else(|| TradeError::Site("no leagues".into()))
        }
    }
}

/// Where the user puts pictures to show over the game.
fn pictures_folder() -> PathBuf {
    data_folder().join("pictures")
}

pub fn exchange_file(league: &str) -> String {
    let name: String = league.chars().map(|c| if c.is_alphanumeric() { c } else { '-' }).collect();
    format!("exchange-{name}.json")
}

pub fn value_of(exchange: &Exchange, name: &str) -> Option<f64> {
    if name == "Exalted Orb" {
        return Some(1.0);
    }
    exchange.price(name).map(|traded| traded.price)
}

/// The name of goods or a gem in a language of the game.
pub fn name_in(language: &str, name: &str) -> Option<String> {
    let find = |space| by_language(language).items_by_ref(space, name).first().map(|base| base.name.clone());
    find("ITEM").or_else(|| find("GEM"))
}

fn can_equip(item: &Item) -> bool {
    let worn = ["Ring", "Amulet", "Belt", "Jewel", "Charm", "Quiver", "Focus"];
    item.category.as_deref().is_some_and(|c| is_weapon(c) || item.in_category(ARMOUR) || worn.contains(&c)) && !item.unidentified && !item.raw_text.is_empty()
}

fn system_view() -> SystemView {
    let system = devisio_platform::system();
    // The options that start the game can hold anything, so only what Devisio works with goes to the log
    let game = system.game.as_ref().map(|g| (&g.proton, g.display, &g.resolution));
    log::info!("{} ({}), overlay {:?}, game {game:?}, {:?}", system.desktop, system.session, system.overlay, system.gamescope);
    let (game, scope) = (system.game, system.gamescope);
    SystemView {
        desktop: format!("{} ({})", if system.desktop.is_empty() { "?" } else { &system.desktop }, system.session),
        overlay: match system.overlay {
            Overlay::Layer => "layer",
            Overlay::X11 => "x11",
            // Windows can keep a normal window above the game
            Overlay::Window if cfg!(windows) => "windows",
            Overlay::Window => "window",
        },
        folder: game.as_ref().map(|g| g.folder.display().to_string()),
        proton: game.as_ref().and_then(|g| g.proton.clone()),
        gamescope: scope.as_ref().map(|s| s.output.map_or(String::new(), |(w, h)| format!("{w}×{h}"))),
        gamescope_mode: scope.as_ref().map(|s| s.mode),
        stretched: scope.is_some_and(|s| matches!(s.scaler.as_deref(), Some("stretch" | "fill"))),
        display: game.as_ref().and_then(|g| g.display),
        used_keys: game.as_ref().map(|g| g.used_keys.clone()).unwrap_or_default(),
        resolution: game.and_then(|g| g.resolution),
        program: std::env::current_exe().ok().map(|p| p.display().to_string()),
    }
}

fn connect(config: &Config, emit: &Emit, messages: &Sender<Message>) -> Link {
    let messages = messages.clone();
    let link = devisio_platform::start(hotkeys(config, emit), move |event| drop(messages.send(Message::Game(event))));
    link.set_wheel(config.stash.wheel);
    link
}

/// A key that does nothing stays with the game.
fn wanted_hotkeys(config: &Config) -> Vec<(Action, &String)> {
    let mut keys = vec![(Action::PriceCheck, &config.price_check_key), (Action::ToggleOverlay, &config.toggle_key)];
    let is_on = |module: &str| !config.off.contains(module);
    let uses_stash = is_on("stash") && tabs::is_account(&config.stash.account);
    let others = [
        (Action::Overview, &config.companion_key, true),
        (Action::Prices, &config.stash.key, uses_stash || ["ritual", "expedition", "wealth"].into_iter().any(is_on)),
        (Action::Picture, &config.pictures.key, is_on("pictures")),
        (Action::Stopwatch, &config.hud.stopwatch_key, is_on("widgets")),
        (Action::ResetStopwatch, &config.hud.reset_key, is_on("widgets")),
        (Action::Texts, &config.texts_key, is_on("texts")),
        (Action::Widgets, &config.widgets_key, is_on("widgets")),
        (Action::MapCheck, &config.maps_key, is_on("maps")),
        (Action::GuideStep, &config.guide.key, is_on("guide")),
    ];
    keys.extend(others.into_iter().filter(|(_, key, is_wanted)| *is_wanted && !key.is_empty()).map(|(action, key, _)| (action, key)));
    if is_on("widgets") {
        // Each shows a module, and only the stopwatch is one by itself
        let is_there = |name: &str| match name {
            "overview" => is_on("session"),
            name if name.starts_with("notes") => is_on("notes"),
            name => is_on(name),
        };
        let widgets = config.widgets.iter().zip(0u8..).filter(|((name, widget), _)| widget.shown && !widget.key.is_empty() && is_there(name));
        keys.extend(widgets.map(|((_, widget), number)| (Action::OneWidget(number), &widget.key)));
    }
    if is_on("texts") {
        let texts = config.texts.iter().zip(0u8..).filter(|(text, _)| !text.key.is_empty());
        keys.extend(texts.map(|(text, number)| (Action::Type(number), &text.key)));
    }
    keys
}

fn hotkeys(config: &Config, emit: &Emit) -> Vec<(Action, Chord)> {
    let read = |(action, text): (Action, &String)| match text.parse() {
        Ok(chord) => Some((action, chord)),
        Err(e) => {
            log::warn!("hotkey {text}: {e}");
            emit(Event::HotkeyProblem { hotkey: text.clone(), problem: "unreadable" });
            None
        }
    };
    wanted_hotkeys(config).into_iter().filter_map(read).collect()
}

pub fn view(item: &Item) -> ItemView {
    ItemView {
        name: item.name.clone(),
        base: item.base_type.clone().unwrap_or_default(),
        rarity: item.rarity.map_or("", Rarity::as_str),
        item_level: item.item_level,
        quality: item.quality,
        gem_level: item.gem_level,
        sockets: item.sockets,
        map_tier: item.map_tier,
        stack: item.stack.map(|(count, _)| count),
        corrupted: item.corrupted,
        unidentified: item.unidentified,
        mirrored: item.mirrored,
        is_goods: item.is_goods(),
        can_any_base: Search::for_item(item).any_base || item.rarity == Some(Rarity::Normal),
        category: item.category.clone(),
        unknown: item.unknown.clone(),
        is_looked_up: item.raw_text.is_empty(),
    }
}

fn load_leagues(client: Arc<TradeClient>, messages: Sender<Message>) {
    std::thread::spawn(move || match client.leagues() {
        Ok(leagues) => {
            if let Err(e) = Store::new(cache_folder()).save(LEAGUES, &(now(), &leagues)) {
                log::warn!("cannot store the leagues: {e}");
            }
            let _ = messages.send(Message::Leagues(leagues, now()));
        }
        Err(e) => log::warn!("no leagues: {e}"),
    });
}

/// Those of the last start, so that Devisio works at once even while the site refuses requests.
fn stored_leagues(cache: &Store, now: u64) -> Option<(u64, Vec<String>)> {
    let (at, leagues) = cache.load::<(u64, Vec<String>)>(LEAGUES);
    let is_usable = !leagues.is_empty() && at <= now && now - at < LEAGUES_KEPT;
    is_usable.then_some((at, leagues))
}

fn load_icons(messages: Sender<Message>) {
    std::thread::spawn(move || {
        let (files, is_complete) = crate::icons::files(&cache_folder());
        let _ = messages.send(Message::Icons(files, is_complete));
    });
}

/// Gets the lists of the trade site, at most once a day. With `has_them` only newer ones are of use.
fn load_lists(client: Arc<TradeClient>, messages: Sender<Message>, has_them: bool) {
    std::thread::spawn(move || {
        let path = cache_folder().join("trade-lists.json");
        let stored = stored_lists(&path);
        let is_fresh = stored.as_ref().is_some_and(|(_, fresh)| *fresh);
        if let Some((lists, _)) = stored.filter(|_| !has_them) {
            let _ = messages.send(Message::Lists(Box::new(lists)));
        }
        if is_fresh {
            return;
        }
        match client.lists() {
            Ok(lists) if lists.is_empty() => log::warn!("the trade site sent empty lists"),
            Ok(lists) => {
                if let Err(e) = Store::new(cache_folder()).save("trade-lists.json", &lists) {
                    log::warn!("cannot store the trade lists: {e}");
                }
                let _ = messages.send(Message::Lists(Box::new(lists)));
            }
            Err(e) => log::warn!("no trade lists, new items may be unknown: {e}"),
        }
    });
}

pub fn stored_lists(path: &Path) -> Option<(TradeLists, bool)> {
    let changed = path.metadata().ok()?.modified().ok()?;
    let lists = serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()?;
    Some((lists, changed.elapsed().is_ok_and(|age| age < LISTS_AGE)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remembers_the_leagues_for_some_days() {
        let folder = std::env::temp_dir().join(format!("devisio-leagues-{}", std::process::id()));
        let cache = Store::new(folder.clone());
        assert_eq!(stored_leagues(&cache, 1000), None);
        let leagues = vec!["New".to_owned(), "Standard".to_owned()];
        cache.save(LEAGUES, &(1000, &leagues)).unwrap();
        assert_eq!(stored_leagues(&cache, 1000 + LEAGUES_AGE), Some((1000, leagues)));
        assert_eq!(stored_leagues(&cache, 1000 + LEAGUES_KEPT), None);
        // From a clock that was set back
        assert_eq!(stored_leagues(&cache, 999), None);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn texts_have_their_own_hotkeys() {
        let text = |text: &str, key: &str| SearchText { text: text.into(), key: key.into(), ..SearchText::default() };
        let mut config = Config { texts: vec![text("a", ""), text("b", "F5"), text("c", "F7")], ..Config::default() };
        let keys = |config: &Config| -> Vec<(Action, String)> {
            let all = wanted_hotkeys(config).into_iter();
            all.filter(|(action, _)| matches!(action, Action::Type(_))).map(|(action, key)| (action, key.clone())).collect()
        };
        assert_eq!(keys(&config), [(Action::Type(1), "F5".into()), (Action::Type(2), "F7".into())]);
        config.off.insert("texts".into());
        assert!(keys(&config).is_empty());
    }

    #[test]
    fn no_key_is_taken_without_a_use() {
        let mut config = Config { widgets_key: "F8".into(), ..Config::default() };
        config.hud.stopwatch_key = "F9".into();
        let uses = |config: &Config, action| wanted_hotkeys(config).iter().any(|(a, _)| *a == action);
        // The stopwatch is a widget
        assert!(uses(&config, Action::Widgets) && uses(&config, Action::Stopwatch));
        assert!(!uses(&config, Action::Texts) && !uses(&config, Action::ResetStopwatch));
        config.off.insert("widgets".into());
        assert!(!uses(&config, Action::Widgets) && !uses(&config, Action::Stopwatch));
    }

    #[test]
    fn a_widget_has_its_key_once_the_user_has_it() {
        let mut config = Config::default();
        let keys = |config: &Config| -> Vec<(String, String)> {
            let all = wanted_hotkeys(config).into_iter();
            let name = |number: u8| config.widgets.keys().nth(number.into()).unwrap().clone();
            all.filter_map(|(action, key)| if let Action::OneWidget(number) = action { Some((name(number), key.clone())) } else { None }).collect()
        };
        for (name, key) in [("overview", "F7"), ("stopwatch", "F8"), ("notes", "F9")] {
            config.widgets.get_mut(name).unwrap().key = key.into();
        }
        assert_eq!(keys(&config), []);
        for name in ["overview", "stopwatch", "notes", "wealth"] {
            config.widgets.get_mut(name).unwrap().shown = true;
        }
        // The key brings back what it hides
        config.widgets.get_mut("notes").unwrap().hidden = true;
        let pair = |name: &str, key: &str| (name.to_owned(), key.to_owned());
        assert_eq!(keys(&config), [pair("notes", "F9"), pair("overview", "F7"), pair("stopwatch", "F8")]);
        config.off.insert("session".into());
        assert_eq!(keys(&config), [pair("notes", "F9"), pair("stopwatch", "F8")]);
    }

    /// Grinding Gear Games allows one picture of the game for each key press, so nothing else may ask for one.
    #[test]
    fn only_the_hotkey_takes_a_picture() {
        fn sources(folder: &std::path::Path, found: &mut Vec<String>) {
            for entry in std::fs::read_dir(folder).unwrap().flatten() {
                if entry.path().is_dir() {
                    sources(&entry.path(), found);
                } else if entry.path().extension().is_some_and(|e| e == "rs") {
                    found.push(std::fs::read_to_string(entry.path()).unwrap());
                }
            }
        }
        let mut found = Vec::new();
        sources(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut found);
        // In two parts, so that this test does not find itself
        let call = concat!(".take_", "picture(");
        assert_eq!(found.iter().map(|text| text.matches(call).count()).sum::<usize>(), 1);
        let engine = found.iter().find(|text| text.contains(call)).unwrap();
        let (before, _) = engine.split_once(call).unwrap();
        assert!(before.rsplit_once("    fn ").unwrap().1.starts_with("toggle_marks("));
        let toggle = concat!("self.toggle_", "marks()");
        assert_eq!(found.iter().map(|text| text.matches(toggle).count()).sum::<usize>(), 1);
    }
}
