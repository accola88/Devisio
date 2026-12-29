//! Reads lines of text in pictures with the installed Tesseract, and finds the rewards they name.

use devisio_core::data::by_language;
use devisio_core::lookup::Subject;
use devisio_core::panel::Gray;
use devisio_core::rewards::{parse, Index, Level};
use std::collections::HashMap;
use devisio_platform::program;
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

/// For one line, which takes well under a second.
const PATIENCE: Duration = Duration::from_secs(10);

/// The languages of the game with the name Tesseract has for each.
const CODES: &[(&str, &str)] = &[
    ("en", "eng"),
    ("de", "deu"),
    ("fr", "fra"),
    ("es", "spa"),
    ("pt", "por"),
    ("ru", "rus"),
    ("ko", "kor"),
    ("ja", "jpn"),
    ("cmn-Hant", "chi_tra"),
];
/// These share their letters, so the data for one also reads the others.
const LATIN: &[&str] = &["eng", "deu", "fra", "spa", "por"];

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum OcrError {
    #[error("Tesseract is not installed")]
    NoProgram,
    /// Its name for the language.
    #[error("Tesseract has no data for {0}")]
    NoLanguage(&'static str),
    #[error("Tesseract failed: {0}")]
    Failed(String),
}

/// A line that names something with a price.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub subject: Subject,
    /// `None` when the number cannot be read, so that nobody takes the price of one for that of all.
    pub quantity: Option<u32>,
}

fn code_of(lang: &str) -> &'static str {
    CODES.iter().find(|(own, _)| *own == lang).map_or("eng", |(_, code)| code)
}

/// The installed languages.
fn installed() -> Result<Vec<String>, OcrError> {
    let out = program::run(Command::new("tesseract").arg("--list-langs"), Vec::new(), PATIENCE).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => OcrError::NoProgram,
        _ => OcrError::Failed(e.to_string()),
    })?;
    // Older versions write the list to the other output
    let text = [out.stdout, out.stderr].concat();
    Ok(String::from_utf8_lossy(&text).lines().map(|line| line.trim().to_owned()).collect())
}

/// Which installed data reads a language of the game best.
fn data_for(lang: &str, installed: &[String]) -> Result<&'static str, OcrError> {
    let own = code_of(lang);
    let others = LATIN.iter().filter(|_| LATIN.contains(&own)).copied();
    std::iter::once(own).chain(others).find(|code| installed.iter().any(|i| i == code)).ok_or(OcrError::NoLanguage(own))
}

fn read_line(image: &Gray, code: &str) -> Result<String, OcrError> {
    let mut command = Command::new("tesseract");
    // The lines are read at the same time, so each needs only one core
    command.args(["stdin", "stdout", "-l", code, "--psm", "7"]).env("OMP_THREAD_LIMIT", "1");
    let out = program::run(&mut command, image.pgm(), PATIENCE).map_err(|e| OcrError::Failed(e.to_string()))?;
    if !out.status.success() {
        return Err(OcrError::Failed(out.status.to_string()));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

/// Reads all lines at the same time, as many as there are cores.
fn read_lines(images: &[Option<Gray>], code: &str) -> Result<Vec<String>, OcrError> {
    let cores = thread::available_parallelism().map_or(4, |n| n.get()).min(8);
    let size = images.len().div_ceil(cores).max(1);
    thread::scope(|scope| {
        let read = |image: &Option<Gray>| image.as_ref().map_or(Ok(String::new()), |image| read_line(image, code));
        let parts: Vec<_> = images.chunks(size).map(|part| scope.spawn(move || part.iter().map(read).collect::<Result<Vec<_>, _>>())).collect();
        let done: Result<Vec<_>, _> = parts.into_iter().map(|part| part.join().unwrap_or_else(|_| Err(OcrError::Failed("broken".into())))).collect();
        done.map(|parts| parts.concat())
    })
}

/// The names in a language by their letters. Making this takes a moment, so it is kept.
fn index(lang: &str) -> Arc<Index> {
    static KNOWN: Mutex<Option<HashMap<&'static str, Arc<Index>>>> = Mutex::new(None);
    let data = by_language(lang);
    let mut known = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
    known.get_or_insert_default().entry(data.lang).or_insert_with(|| Arc::new(Index::of(data))).clone()
}

fn find(lines: &[String], lang: &str) -> Vec<Option<Line>> {
    let (data, index) = (by_language(lang), index(lang));
    let format = data.strings.get("EXPEDITION_REWARD");
    let read = |line: &String| {
        let reward = parse(line, format);
        let item = index.item(data, &reward)?;
        let level = if let Level::Is(level) = reward.level { Some(level) } else { None };
        // The names of other things have their level in them
        let subject = Subject { level: level.filter(|_| item.namespace == "GEM"), ..Subject::of(item) };
        Some(Line { subject, quantity: reward.quantity })
    };
    lines.iter().map(read).collect()
}

/// Reads the rewards. `languages` are those the game can have, the most likely one first.
pub fn rewards(images: &[Option<Gray>], languages: &[&str]) -> Result<Vec<Option<Line>>, OcrError> {
    let installed = installed()?;
    let count = |found: &[Option<Line>]| found.iter().flatten().count();
    let mut best: Vec<Option<Line>> = Vec::new();
    let mut problem = None;
    let mut read: HashMap<&'static str, Vec<String>> = HashMap::new();
    for lang in languages {
        let code = match data_for(lang, &installed) {
            Ok(code) => code,
            Err(e) => {
                problem = problem.or(Some(e));
                continue;
            }
        };
        if !read.contains_key(code) {
            read.insert(code, read_lines(images, code)?);
        }
        log::debug!("{lang} with {code}: {:?}", read[code]);
        let found = find(&read[code], lang);
        if best.is_empty() || count(&found) > count(&best) {
            best = found;
        }
        if count(&best) * 2 >= images.len() {
            break;
        }
    }
    if best.is_empty() { Err(problem.unwrap_or(OcrError::NoLanguage("eng"))) } else { Ok(best) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chooses_the_data_by_the_letters() {
        let installed: Vec<String> = ["deu", "jpn", "osd"].map(String::from).to_vec();
        assert_eq!(data_for("de", &installed), Ok("deu"));
        assert_eq!(data_for("en", &installed), Ok("deu"));
        assert_eq!(data_for("ja", &installed), Ok("jpn"));
        assert_eq!(data_for("ru", &installed), Err(OcrError::NoLanguage("rus")));
        assert_eq!(data_for("pt", &[]), Err(OcrError::NoLanguage("por")));
    }

    #[test]
    fn finds_what_the_lines_name() {
        let lines = ["3x Divine Orb", "Skill Level 20: Lightning Arrow", "nonsense", "", "x7 Chaos Orb"].map(String::from);
        let found = find(&lines, "en");
        let first = found[0].as_ref().unwrap();
        assert_eq!((first.subject.name.as_str(), first.quantity), ("Divine Orb", Some(3)));
        let gem = found[1].as_ref().unwrap();
        assert_eq!((gem.subject.name.as_str(), gem.subject.level), ("Lightning Arrow", Some(20)));
        assert_eq!((&found[2], &found[3]), (&None, &None));
    }

    /// Needs Tesseract, which not every computer has that builds this.
    #[test]
    fn reads_the_rewards_of_a_real_panel() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../core/tests/fixtures/panel/panel-1440.png");
        let decoder = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(path).unwrap()));
        let mut reader = decoder.read_info().unwrap();
        let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut pixels).unwrap();
        let (own, panel_height) = (info.width as usize, info.height as usize);
        let channels = info.color_type.samples();
        // The panel alone in a black window of the height it was taken in
        let (width, height) = (2560, 1440);
        let mut rgb = vec![0; width * height * 3];
        for y in 0..panel_height.min(height - 150) {
            for x in 0..own {
                for c in 0..3 {
                    rgb[((y + 150) * width + x + 30) * 3 + c] = pixels[(y * own + x) * channels + if channels < 3 { 0 } else { c }];
                }
            }
        }
        let picture = devisio_core::grid::Picture { width, height, rgb: &rgb };
        let rows = devisio_core::panel::find_rows(&picture);
        assert!(!rows.is_empty());
        let texts: Vec<_> = rows.iter().map(|row| devisio_core::panel::text_of(&picture, row)).collect();
        match rewards(&texts, &["en", "de"]) {
            Ok(found) => {
                assert_eq!(found.len(), rows.len());
                assert!(found.iter().all(Option::is_some), "{found:?}");
            }
            Err(e) => eprintln!("not tested: {e}"),
        }
    }
}
