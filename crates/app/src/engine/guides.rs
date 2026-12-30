//! The guide through the campaign, or one the user wrote, and how far the player is.

use super::{Engine, Event};
use devisio_core::guide::{built_in, campaign, AllProgress, Damage, Guide, Progress, Step, Words};
use devisio_core::store::{data_folder, private_folder};
use serde::Serialize;
use std::path::{Path, PathBuf};

const PROGRESS: &str = "guide.json";
const MOST_BYTES: u64 = 4 << 20;

#[derive(Default)]
pub struct Guides {
    /// The guide the user chose, or None for one of Devisio.
    own: Option<Guide>,
    progress: AllProgress,
    /// Where the player is, as the log names it.
    area: String,
}

#[derive(Debug, Serialize)]
pub struct GuideView<'a> {
    name: &'a str,
    about: &'a str,
    /// The files with own guides.
    files: Vec<String>,
    folder: String,
    steps: Vec<StepView<'a>>,
    /// The numbers of the steps to do now.
    now: Vec<usize>,
    /// The player is in an area of this guide.
    is_here: bool,
    /// The boss of the arena the player is in, beaten before or not, and whatever guide is chosen.
    arena: Option<StepView<'a>>,
    /// A guide to bosses, which come one at a time.
    has_bosses: bool,
}

#[derive(Debug, Serialize)]
struct StepView<'a> {
    id: &'a str,
    act: u32,
    place: &'a str,
    text: &'a str,
    reward: Option<&'a str>,
    optional: bool,
    done: bool,
    /// The name of a boss, or empty.
    boss: &'a str,
    damage: &'a [Damage],
    way: Vec<&'a str>,
    /// What the boss does and what to do then.
    moves: Vec<[&'a str; 2]>,
    loot: Vec<&'a str>,
}

impl<'a> StepView<'a> {
    fn of(step: &'a Step, language: &str, is_done: bool, is_collection: bool) -> Self {
        let words = |words: &'a [Words]| words.iter().map(|w| w.get(language)).collect();
        Self {
            id: &step.id,
            act: step.act,
            place: step.place.get(language),
            text: step.text.get(language),
            reward: step.reward.as_ref().map(|r| r.get(language)),
            optional: step.optional && !is_collection,
            done: is_done,
            boss: step.boss.as_ref().or(step.title.as_ref()).map_or("", |b| b.get(language)),
            damage: &step.damage,
            way: words(&step.way),
            moves: step.moves.iter().map(|m| [m.sign.get(language), m.answer.get(language)]).collect(),
            loot: words(&step.loot),
        }
    }
}

fn folder() -> PathBuf {
    data_folder().join("guides")
}

fn files() -> Vec<String> {
    let found = std::fs::read_dir(folder()).into_iter().flatten().flatten();
    let mut names: Vec<String> = found.filter_map(|f| f.file_name().into_string().ok()).filter(|n| n.ends_with(".json")).collect();
    names.sort_by_key(|name| name.to_lowercase());
    names
}

fn read(path: &Path) -> Result<Guide, String> {
    let is_small = path.metadata().is_ok_and(|m| m.is_file() && m.len() <= MOST_BYTES);
    if !is_small {
        return Err(path.display().to_string());
    }
    Guide::read(&std::fs::read_to_string(path).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}

/// The path in what the user pasted. From a file manager it can come as an address, and from the one of Windows in quotes.
fn file_of(text: &str) -> &str {
    let path = text.trim().trim_matches('"').trim_start_matches("file://");
    // `file:///C:/…`
    path.strip_prefix('/').filter(|rest| cfg!(windows) && rest.as_bytes().get(1) == Some(&b':')).unwrap_or(path)
}

impl Engine {
    fn guide(&self) -> &Guide {
        self.guides.own.as_ref().or_else(|| built_in(&self.config.guide.name)).unwrap_or(campaign())
    }

    pub(super) fn load_guide(&mut self) {
        self.guides.progress = self.data.load(PROGRESS);
        self.choose_guide();
    }

    pub(super) fn choose_guide(&mut self) {
        let name = &self.config.guide.name;
        self.guides.own = None;
        // The name is a file of that folder and never a path
        if built_in(name).is_none() && !name.contains(['/', '\\']) {
            match read(&folder().join(name)) {
                Ok(guide) => self.guides.own = Some(guide),
                Err(detail) => (self.emit)(Event::Notice { notice: "bad_guide", detail }),
            }
        }
    }

    pub(super) fn show_guide(&self) {
        if !self.is_on("guide") {
            return;
        }
        let (guide, language, area) = (self.guide(), self.config.language.as_str(), &self.guides.area);
        let none = Progress::default();
        let progress = self.guides.progress.get(&self.config.guide.name).unwrap_or(&none);
        let with_optional = self.config.guide.optional || guide.is_collection();
        let now: Vec<&str> = guide.now(progress, area, with_optional).iter().map(|s| s.id.as_str()).collect();
        let is_collection = guide.is_collection();
        let steps = guide.steps.iter().map(|step| StepView::of(step, language, progress.done.contains(&step.id), is_collection));
        let is_here = |step: &&Step| !area.is_empty() && step.area == *area;
        let own = guide.steps.iter().find(is_here);
        // The fight in an arena matters more than the way through the campaign, but a guide of the user goes first
        let arena = own.or_else(|| built_in("bosses")?.steps.iter().find(is_here)).filter(|step| !step.moves.is_empty());
        (self.emit)(Event::Guide(Box::new(GuideView {
            name: guide.name.get(language),
            about: guide.about.get(language),
            files: files(),
            folder: folder().display().to_string(),
            steps: steps.collect(),
            now: guide.steps.iter().enumerate().filter(|(_, s)| now.contains(&s.id.as_str())).map(|(i, _)| i).collect(),
            is_here: own.is_some(),
            arena: arena.map(|step| StepView::of(step, language, false, true)),
            has_bosses: guide.steps.iter().any(|s| !s.moves.is_empty()),
        })));
    }

    /// Changes how far the player is in the chosen guide.
    pub(super) fn progress(&mut self, change: impl FnOnce(&mut Progress, &Guide)) {
        let name = self.config.guide.name.clone();
        let mut progress = self.guides.progress.remove(&name).unwrap_or_default();
        change(&mut progress, self.guide());
        self.guides.progress.insert(name, progress);
        if let Err(e) = self.data.save(PROGRESS, &self.guides.progress) {
            log::error!("cannot store the progress: {e}");
        }
        self.show_guide();
    }

    /// `is_new` is false for what the log told before Devisio started.
    pub(super) fn enter_area(&mut self, area: String, is_new: bool) {
        if !self.is_on("guide") || self.guides.area == area {
            return;
        }
        self.guides.area.clone_from(&area);
        if is_new && self.guide().steps.iter().any(|s| s.area == area) {
            self.progress(|progress, guide| { progress.enter(guide, &area); });
        } else {
            self.show_guide();
        }
    }

    /// The hotkey ticks the step that is shown over the game.
    pub(super) fn finish_step(&mut self) {
        let (area, with_optional) = (self.guides.area.clone(), self.config.guide.optional || self.guide().is_collection());
        self.progress(|progress, guide| {
            if let Some(id) = guide.now(progress, &area, with_optional).first().map(|s| s.id.clone()) {
                progress.set(&id, true);
            }
        });
    }

    /// Copies the file to the others, so that it stays when the user moves the original.
    pub(super) fn import_guide(&mut self, path: &str) {
        let path = Path::new(file_of(path));
        let work = || -> Result<String, String> {
            let guide = read(path)?;
            let name = path.file_stem().and_then(|n| n.to_str()).filter(|n| !n.is_empty()).ok_or("?")?;
            let mut file = format!("{name}.json");
            let mut number = 2;
            while folder().join(&file).exists() && path.canonicalize().ok() != folder().join(&file).canonicalize().ok() {
                file = format!("{name}-{number}.json");
                number += 1;
            }
            private_folder(&folder()).map_err(|e| e.to_string())?;
            let text = serde_json::to_string_pretty(&guide).map_err(|e| e.to_string())?;
            std::fs::write(folder().join(&file), text).map_err(|e| e.to_string())?;
            Ok(file)
        };
        match work() {
            Ok(file) => {
                let mut config = self.config.clone();
                config.guide.name = file;
                self.save(config.clone());
                (self.emit)(Event::Config { config, first_start: false });
            }
            Err(detail) => (self.emit)(Event::Notice { notice: "bad_guide", detail }),
        }
    }

    /// Writes the chosen guide of Devisio as a file the user can change.
    pub(super) fn export_guide(&self) {
        let name = self.config.guide.name.as_str();
        let (name, guide) = built_in(name).filter(|_| !name.is_empty()).map_or(("campaign", campaign()), |guide| (name, guide));
        let path = folder().join(format!("{name}.json"));
        let write = || {
            private_folder(&folder())?;
            let text = serde_json::to_string_pretty(guide)?;
            // Never over what the user changed
            std::io::Write::write_all(&mut std::fs::File::create_new(&path)?, text.as_bytes())
        };
        match write() {
            Err(e) if e.kind() != std::io::ErrorKind::AlreadyExists => (self.emit)(Event::SaveFailed { detail: e.to_string() }),
            _ => (self.emit)(Event::Notice { notice: "guide_written", detail: path.display().to_string() }),
        }
        self.show_guide();
    }
}

#[cfg(test)]
mod tests {
    use super::file_of;

    #[test]
    fn takes_a_path_as_file_managers_give_it() {
        assert_eq!(file_of(" file:///home/a/b.json\n"), "/home/a/b.json");
        assert_eq!(file_of(r#""C:\Users\a\b.json""#), r"C:\Users\a\b.json");
        assert_eq!(file_of("file:///C:/a/b.json"), if cfg!(windows) { "C:/a/b.json" } else { "/C:/a/b.json" });
    }
}
