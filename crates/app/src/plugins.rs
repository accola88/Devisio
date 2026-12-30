//! Programs of the user or others that add something to Devisio. Each has a folder with a `plugin.json` and runs as a
//! process of its own. It gets events as lines of JSON on its input and answers with lines on its output, so it can be
//! written in any language and cannot stop Devisio. None runs until the user switches it on.

use devisio_core::store::data_folder;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{sync_channel, SyncSender, TrySendError};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// Rises when a plugin has to change for a new Devisio.
pub const VERSION: u32 = 1;
const LONGEST_LINE: u64 = 64 << 10;
const MOST_ROWS: usize = 60;
const LONGEST_TEXT: usize = 300;
/// More lines than this within `SPAN` would only slow down Devisio.
const MOST_LINES: usize = 100;
const SPAN: Duration = Duration::from_secs(10);
/// Events that wait for a plugin that is busy. More of them are lost.
const WAITING: usize = 32;
/// So long a plugin has to end by itself once its input ends.
const PATIENCE: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, Deserialize)]
struct Manifest {
    name: String,
    #[serde(default)]
    about: String,
    /// The program and its arguments. One with a slash is a file in the folder of the plugin.
    command: Vec<String>,
    /// What it wants to know: `item`, `prices` and `area`.
    #[serde(default)]
    events: BTreeSet<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Row {
    pub left: String,
    pub right: String,
    /// `good`, `warn`, `bad`, `bright` or `dim`.
    pub color: String,
}

/// What a plugin says.
#[derive(Debug, PartialEq, Deserialize)]
#[serde(tag = "show", rename_all = "snake_case")]
pub enum Answer {
    /// Below the price of the item with this number.
    Item { number: u64, rows: Vec<Row> },
    /// In the overview.
    Tab { rows: Vec<Row> },
    Notice { text: String },
}

pub enum Said {
    Answer(Answer),
    /// It ended, or was ended for this reason.
    Ended(&'static str),
}

struct Running {
    /// Tells the messages of this process from those of one before.
    start: u64,
    input: SyncSender<String>,
    child: Arc<Mutex<Child>>,
}

struct Plugin {
    folder: PathBuf,
    /// Or what is wrong with it.
    manifest: Result<Manifest, String>,
    running: Option<Running>,
    /// Why it does not run although it should, or empty.
    problem: &'static str,
    rows: Vec<Row>,
}

#[derive(Debug, Serialize)]
pub struct PluginView<'a> {
    id: &'a str,
    name: &'a str,
    about: &'a str,
    /// What Devisio would run, so that the user knows it before.
    command: String,
    wanted: bool,
    running: bool,
    problem: &'a str,
    detail: &'a str,
    rows: &'a [Row],
}

/// Those that run, so that none is left behind when Devisio ends.
static RUNNING: Mutex<Vec<Arc<Mutex<Child>>>> = Mutex::new(Vec::new());

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn end_all() {
    for child in lock(&RUNNING).drain(..) {
        let _ = lock(&child).kill();
    }
}

pub fn folder() -> PathBuf {
    data_folder().join("plugins")
}

fn read_manifest(folder: &Path) -> Result<Manifest, String> {
    let path = folder.join("plugin.json");
    let text = std::fs::File::open(&path).and_then(|file| {
        let mut text = String::new();
        file.take(LONGEST_LINE).read_to_string(&mut text)?;
        Ok(text)
    });
    let manifest: Manifest = serde_json::from_str(&text.map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    if manifest.name.trim().is_empty() || manifest.command.first().is_none_or(String::is_empty) {
        return Err("name, command?".into());
    }
    Ok(Manifest { name: cut(manifest.name), about: cut(manifest.about), ..manifest })
}

fn cut(text: String) -> String {
    if text.chars().count() <= LONGEST_TEXT { text } else { text.chars().take(LONGEST_TEXT).chain(['…']).collect() }
}

fn tidy(rows: Vec<Row>) -> Vec<Row> {
    rows.into_iter().take(MOST_ROWS).map(|r| Row { left: cut(r.left), right: cut(r.right), color: r.color }).collect()
}

fn read_answer(line: &str) -> Result<Answer, serde_json::Error> {
    Ok(match serde_json::from_str(line)? {
        Answer::Item { number, rows } => Answer::Item { number, rows: tidy(rows) },
        Answer::Tab { rows } => Answer::Tab { rows: tidy(rows) },
        Answer::Notice { text } => Answer::Notice { text: cut(text) },
    })
}

/// Reads what the plugin says until it ends, and returns why.
fn listen(output: impl Read, on_answer: impl Fn(Answer)) -> &'static str {
    let mut output = BufReader::new(output);
    let (mut since, mut lines) = (Instant::now(), 0);
    loop {
        let mut line = Vec::new();
        match (&mut output).take(LONGEST_LINE).read_until(b'\n', &mut line) {
            Ok(0) | Err(_) => return "plugin_ended",
            Ok(length) if length as u64 == LONGEST_LINE && line.last() != Some(&b'\n') => return "plugin_too_much",
            Ok(_) => {}
        }
        if since.elapsed() > SPAN {
            (since, lines) = (Instant::now(), 0);
        }
        lines += 1;
        if lines > MOST_LINES {
            return "plugin_too_much";
        }
        let line = String::from_utf8_lossy(&line);
        match read_answer(line.trim()) {
            _ if line.trim().is_empty() => {}
            Ok(answer) => on_answer(answer),
            Err(e) => log::warn!("a plugin said something unknown: {e}"),
        }
    }
}

#[derive(Default)]
pub struct Plugins {
    all: BTreeMap<String, Plugin>,
    starts: u64,
}

impl Plugins {
    /// Looks into the folder again, and starts and ends what the user wants.
    /// `approved` has the command that the user knew when switching a plugin on. None starts without that.
    pub fn update(
        &mut self,
        root: &Path,
        wanted: &BTreeSet<String>,
        approved: &BTreeMap<String, String>,
        hello: &Value,
        on_said: impl Fn(String, u64, Said) + Clone + Send + 'static,
    ) {
        let folders = std::fs::read_dir(root).into_iter().flatten().flatten().map(|f| f.path()).filter(|p| p.is_dir());
        let found: BTreeMap<String, PathBuf> = folders.filter_map(|p| Some((p.file_name()?.to_str()?.to_owned(), p))).collect();
        self.all.retain(|id, plugin| {
            let stays = found.contains_key(id);
            if !stays {
                stop(plugin);
            }
            stays
        });
        for (id, folder) in found {
            let plugin = self.all.entry(id.clone()).or_insert_with(|| Plugin { folder, manifest: Err(String::new()), running: None, problem: "", rows: Vec::new() });
            if !wanted.contains(&id) {
                stop(plugin);
                (plugin.problem, plugin.rows) = ("", Vec::new());
            }
            if plugin.running.is_some() {
                continue;
            }
            plugin.manifest = read_manifest(&plugin.folder);
            // One that ended waits for the user to switch it on again
            let Some(manifest) = plugin.manifest.as_ref().ok().filter(|_| wanted.contains(&id) && plugin.problem.is_empty()) else { continue };
            if approved.get(&id) != Some(&stored(&manifest.command)) {
                log::warn!("nobody agreed to this command of the plugin {}", manifest.name);
                plugin.problem = "plugin_changed";
                continue;
            }
            self.starts += 1;
            let (start, on_said) = (self.starts, on_said.clone());
            match run(&plugin.folder, manifest, start, move |said| on_said(id.clone(), start, said)) {
                Ok(running) => {
                    let _ = running.input.try_send(hello.to_string());
                    plugin.running = Some(running);
                }
                Err(e) => {
                    log::warn!("cannot start the plugin {}: {e}", manifest.name);
                    plugin.problem = "plugin_no_start";
                }
            }
        }
    }

    /// The command that the list shows for a plugin, to agree to it.
    pub fn command(&self, id: &str) -> Option<String> {
        Some(stored(&self.all.get(id)?.manifest.as_ref().ok()?.command))
    }

    pub fn stop_all(&mut self) {
        self.all.values_mut().for_each(stop);
    }

    pub fn wants(&self, event: &str) -> bool {
        self.all.values().any(|p| p.running.is_some() && p.manifest.as_ref().is_ok_and(|m| m.events.contains(event)))
    }

    /// Tells all that want to know. One that does not read its input misses it.
    pub fn tell(&self, event: &str, mut value: Value) {
        value["event"] = event.into();
        let line = value.to_string();
        for plugin in self.all.values().filter(|p| p.manifest.as_ref().is_ok_and(|m| m.events.contains(event))) {
            if let Some(Err(TrySendError::Full(_))) = plugin.running.as_ref().map(|r| r.input.try_send(line.clone())) {
                log::warn!("the plugin {} is too slow", plugin.folder.display());
            }
        }
    }

    /// Takes what a plugin said. Returns its name with what is not for the overview.
    pub fn said(&mut self, id: &str, start: u64, said: Said) -> Option<(String, Answer)> {
        let plugin = self.all.get_mut(id).filter(|p| p.running.as_ref().is_some_and(|r| r.start == start))?;
        match said {
            Said::Answer(Answer::Tab { rows }) => plugin.rows = rows,
            Said::Answer(answer) => return Some((plugin.manifest.as_ref().map_or_else(|_| id.to_owned(), |m| m.name.clone()), answer)),
            Said::Ended(problem) => {
                log::warn!("the plugin {id} ended: {problem}");
                stop(plugin);
                plugin.problem = problem;
            }
        }
        None
    }

    /// The user switched it on or off, so what happened before no longer counts.
    pub fn forgive(&mut self) {
        self.all.values_mut().for_each(|p| p.problem = "");
    }

    pub fn view<'a>(&'a self, wanted: &BTreeSet<String>) -> Vec<PluginView<'a>> {
        let one = |(id, plugin): (&'a String, &'a Plugin)| {
            let manifest = plugin.manifest.as_ref();
            PluginView {
                id,
                name: manifest.map_or(id, |m| &m.name),
                about: manifest.map_or("", |m| &m.about),
                command: manifest.map_or(String::new(), |m| written(&m.command)),
                wanted: wanted.contains(id),
                running: plugin.running.is_some(),
                problem: if manifest.is_err() { "plugin_bad" } else { plugin.problem },
                detail: manifest.err().map_or("", String::as_str),
                rows: &plugin.rows,
            }
        };
        self.all.iter().map(one).collect()
    }
}

/// Stands for a command in the list of those the user agreed to.
fn stored(command: &[String]) -> String {
    serde_json::to_string(command).expect("texts can be stored")
}

/// A command with every part in quotes, so that the user sees all of it before trusting it.
fn written(command: &[String]) -> String {
    command.iter().map(|part| format!("{part:?}")).collect::<Vec<_>>().join(" ")
}

fn run(folder: &Path, manifest: &Manifest, start: u64, on_said: impl Fn(Said) + Send + 'static) -> std::io::Result<Running> {
    let (program, args) = manifest.command.split_first().expect("the manifest was checked");
    let program = if program.contains('/') { folder.join(program) } else { PathBuf::from(program) };
    let mut command = Command::new(program);
    // Else a black window opens over the game
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000);
    let mut child = command.args(args).current_dir(folder).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn()?;
    let (mut stdin, stdout) = (child.stdin.take().expect("it is piped"), child.stdout.take().expect("it is piped"));
    let child = Arc::new(Mutex::new(child));
    lock(&RUNNING).push(child.clone());
    let (input, lines) = sync_channel::<String>(WAITING);
    let write = move || {
        // Ends when the plugin is stopped or no longer reads
        lines.into_iter().take_while(|line| stdin.write_all(format!("{line}\n").as_bytes()).is_ok()).for_each(drop);
    };
    std::thread::Builder::new().name("plugin-in".into()).spawn(write)?;
    let read = move || {
        let reason = listen(stdout, |answer| on_said(Said::Answer(answer)));
        on_said(Said::Ended(reason));
    };
    std::thread::Builder::new().name("plugin-out".into()).spawn(read)?;
    Ok(Running { start, input, child })
}

/// Ends its input, and the process itself when that is not enough.
fn stop(plugin: &mut Plugin) {
    let Some(Running { input, child, .. }) = plugin.running.take() else { return };
    drop(input);
    let wait = move || {
        let until = Instant::now() + PATIENCE;
        while matches!(lock(&child).try_wait(), Ok(None)) {
            if Instant::now() > until {
                let _ = lock(&child).kill();
                let _ = lock(&child).wait();
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        lock(&RUNNING).retain(|c| !Arc::ptr_eq(c, &child));
    };
    if let Err(e) = std::thread::Builder::new().name("plugin-end".into()).spawn(wait) {
        log::warn!("cannot wait for a plugin: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::mpsc::{channel, Receiver};

    type Messages = Receiver<(String, u64, Said)>;

    struct Place(PathBuf);

    impl Place {
        fn new(name: &str) -> Self {
            let folder = std::env::temp_dir().join(format!("devisio-plugins-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&folder);
            Self(folder)
        }

        fn add(&self, id: &str, script: &str) {
            std::fs::create_dir_all(self.0.join(id)).unwrap();
            std::fs::write(self.0.join(id).join("run.sh"), script).unwrap();
            let manifest = json!({ "name": format!("The {id}"), "command": ["sh", "run.sh"], "events": ["item"] });
            std::fs::write(self.0.join(id).join("plugin.json"), manifest.to_string()).unwrap();
        }
    }

    impl Drop for Place {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn start(place: &Place, wanted: &[&str]) -> (Plugins, Messages) {
        let command = |id: &&str| Some((id.to_string(), stored(&read_manifest(&place.0.join(id)).ok()?.command)));
        start_approved(place, wanted, &wanted.iter().filter_map(command).collect())
    }

    fn start_approved(place: &Place, wanted: &[&str], approved: &BTreeMap<String, String>) -> (Plugins, Messages) {
        let (send, messages) = channel();
        let mut plugins = Plugins::default();
        let wanted = wanted.iter().map(|w| (*w).to_owned()).collect();
        plugins.update(&place.0, &wanted, approved, &json!({ "event": "hello", "version": VERSION }), move |id, start, said| drop(send.send((id, start, said))));
        (plugins, messages)
    }

    fn next(plugins: &mut Plugins, messages: &Messages) -> Option<(String, Answer)> {
        let (id, start, said) = messages.recv_timeout(Duration::from_secs(10)).expect("the plugin says something");
        plugins.said(&id, start, said)
    }

    #[test]
    fn the_example_in_the_docs_works() {
        let manifest = read_manifest(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/example-plugin")).unwrap();
        assert_eq!((manifest.name.as_str(), manifest.events.len()), ("Example", 3));
        let docs = include_str!("../../../docs/PLUGINS.md");
        let line = docs.lines().find(|line| line.starts_with("{\"show\"")).unwrap();
        assert!(matches!(read_answer(line), Ok(Answer::Item { number: 7, rows }) if rows[0].color == "good"));
    }

    // Its plugins are shell scripts
    #[cfg(unix)]
    #[test]
    fn talks_with_a_plugin() {
        let place = Place::new("talk");
        place.add("echo", r#"read hello; echo '{"show":"tab","rows":[{"left":"ready","right":"1","color":"good"}]}'
            read item; echo 'no json'; echo '{"show":"item","number":7,"rows":[{"left":"seen"}]}'; read end; exit 0"#);
        place.add("other", "echo '{\"show\":\"notice\",\"text\":\"never\"}'");
        std::fs::create_dir_all(place.0.join("broken")).unwrap();
        let (mut plugins, messages) = start(&place, &["echo"]);
        assert_eq!(next(&mut plugins, &messages), None);
        assert!(plugins.wants("item") && !plugins.wants("area"));
        let wanted = BTreeSet::from(["echo".to_owned()]);
        {
            let view = plugins.view(&wanted);
            let states: Vec<_> = view.iter().map(|v| (v.id, v.running, v.problem)).collect();
            assert_eq!(states, [("broken", false, "plugin_bad"), ("echo", true, ""), ("other", false, "")]);
            assert_eq!((view[1].name, view[1].rows[0].left.as_str()), ("The echo", "ready"));
        }
        plugins.tell("item", json!({ "number": 7 }));
        let rows = vec![Row { left: "seen".into(), ..Row::default() }];
        assert_eq!(next(&mut plugins, &messages), Some(("The echo".into(), Answer::Item { number: 7, rows })));
        plugins.stop_all();
        assert!(!plugins.wants("item"));
    }

    // Its plugins are shell scripts
    #[cfg(unix)]
    #[test]
    fn another_command_needs_a_new_yes() {
        let place = Place::new("changed");
        place.add("echo", "read hello; read end");
        let (plugins, _messages) = start_approved(&place, &["echo"], &BTreeMap::new());
        assert!(plugins.all["echo"].running.is_none(), "nobody agreed yet");
        let approved = BTreeMap::from([("echo".to_owned(), plugins.command("echo").unwrap())]);
        let (mut plugins, _messages) = start_approved(&place, &["echo"], &approved);
        assert!(plugins.all["echo"].running.is_some());
        plugins.stop_all();
        let changed = json!({ "name": "The echo", "command": ["sh", "-c", "sleep 60"] });
        std::fs::write(place.0.join("echo/plugin.json"), changed.to_string()).unwrap();
        let (plugins, _messages) = start_approved(&place, &["echo"], &approved);
        assert!(plugins.all["echo"].running.is_none());
        assert_eq!(plugins.all["echo"].problem, "plugin_changed");
        assert_ne!(stored(&["a b".into()]), stored(&["a".into(), "b".into()]));
    }

    // Its plugins are shell scripts
    #[cfg(unix)]
    #[test]
    fn ends_one_that_says_too_much() {
        let place = Place::new("much");
        place.add("loud", "while true; do echo '{\"show\":\"tab\",\"rows\":[]}'; done");
        place.add("long", "head -c 200000 /dev/zero; sleep 60");
        let (mut plugins, messages) = start(&place, &["loud", "long"]);
        while plugins.all.values().any(|p| p.running.is_some()) {
            next(&mut plugins, &messages);
        }
        assert!(plugins.all.values().all(|p| p.problem == "plugin_too_much"));
        // It does not come back by itself, only when the user asks for it
        let (send, _messages) = channel();
        plugins.update(&place.0, &BTreeSet::from(["loud".into()]), &BTreeMap::from([("loud".into(), stored(&read_manifest(&place.0.join("loud")).unwrap().command))]), &json!({}), move |id, start, said| drop(send.send((id, start, said))));
        assert!(plugins.all["loud"].running.is_none());
    }

    // Its plugins are shell scripts
    #[cfg(unix)]
    #[test]
    fn ends_one_that_does_not_listen() {
        let place = Place::new("deaf");
        place.add("deaf", "trap '' TERM; while true; do sleep 1; done");
        let (mut plugins, _messages) = start(&place, &["deaf"]);
        let child = plugins.all["deaf"].running.as_ref().unwrap().child.clone();
        for _ in 0..WAITING * 3 {
            plugins.tell("item", json!({ "text": "x".repeat(10_000) }));
        }
        plugins.stop_all();
        std::thread::sleep(PATIENCE + Duration::from_millis(700));
        assert!(lock(&child).try_wait().unwrap().is_some());
    }

    #[test]
    fn hides_nothing_of_a_command() {
        let command = ["sh", "-c", "a\n b\u{202e}c"].map(String::from);
        assert_eq!(written(&command), r#""sh" "-c" "a\n b\u{202e}c""#);
    }

    #[test]
    fn cuts_what_is_too_long() {
        let rows: Vec<Row> = (0..500).map(|_| Row { left: "ä".repeat(5000), ..Row::default() }).collect();
        let Answer::Tab { rows } = read_answer(&json!({ "show": "tab", "rows": rows }).to_string()).unwrap() else { panic!() };
        assert_eq!((rows.len(), rows[0].left.chars().count()), (MOST_ROWS, LONGEST_TEXT + 1));
    }
}
