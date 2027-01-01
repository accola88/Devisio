//! Asks the AI model the user chose. Off until the user picks one, and only asked when they press the button.

use anthropic::types::beta::messages::{
    BetaEffortLevel, BetaFallbacksParam, BetaJsonOutputFormat, BetaMessageParam, BetaOutputConfig, BetaStopReason, MessageCreateParams,
};
use anthropic::error::RequestError;
use anthropic::{ApiErrorKind, CallError, ClientBuilder};
use devisio_core::advice::{self, Advice, Known};
use devisio_core::config::{AiConfig, Provider};
use devisio_core::filters::StatFilter;
use devisio_core::item::Item;
use devisio_core::pricing::{find_advised, Results};
use devisio_core::store::private_folder;
use devisio_core::trade::{Search, TradeClient, TradeError};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const PATIENCE: Duration = Duration::from_secs(120);
/// Room for the thoughts of the model. The answer itself is short.
const MAX_TOKENS: i64 = 16_000;
const CLAUDE: &str = "claude-opus-5-6";
const CHATGPT: &str = "gpt-6.2-sol";
const OPENAI: &str = "https://api.openai.com/v1";
const LARGEST: u64 = 4 << 20;
const KEYS: &str = "ai-keys.json";

#[derive(Debug, thiserror::Error)]
pub enum AiError {
    #[error("no AI is chosen")]
    Off,
    #[error("there is no key")]
    NoKey,
    #[error("the key is not accepted")]
    BadKey,
    /// Without encryption everybody on the way could read the key.
    #[error("a key needs https")]
    OpenKey,
    #[error("Claude Code is not installed")]
    NotInstalled,
    #[error("no model is loaded")]
    NoModel,
    #[error("the model took too long")]
    Slow,
    #[error("the model did not want to answer")]
    Refused,
    #[error("{0}")]
    Failed(String),
    #[error(transparent)]
    Trade(#[from] TradeError),
}

impl AiError {
    /// The text the interface shows for it.
    pub fn name(&self) -> &'static str {
        match self {
            Self::Off => "ai_is_off",
            Self::NoKey => "ai_no_key",
            Self::BadKey => "ai_bad_key",
            Self::OpenKey => "ai_open_key",
            Self::NotInstalled => "ai_not_installed",
            Self::NoModel => "ai_no_model",
            Self::Slow => "ai_slow",
            Self::Refused => "ai_refused",
            Self::Failed(_) | Self::Trade(_) => "ai_failed",
        }
    }
}

/// The keys lie in their own file that only the user can read, so they never end up in a profile or a log.
#[derive(Default)]
pub struct Keys {
    folder: PathBuf,
    keys: BTreeMap<Provider, String>,
}

impl Keys {
    pub fn load(folder: &Path) -> Self {
        let text = std::fs::read_to_string(folder.join(KEYS)).unwrap_or_default();
        Self { folder: folder.to_owned(), keys: serde_json::from_str(&text).unwrap_or_default() }
    }

    /// An empty key removes the stored one.
    pub fn set(&mut self, provider: Provider, key: &str) -> std::io::Result<()> {
        let mut keys = self.keys.clone();
        match key.trim() {
            "" => drop(keys.remove(&provider)),
            key => drop(keys.insert(provider, key.to_owned())),
        }
        private_folder(&self.folder)?;
        let part = self.folder.join(format!("{KEYS}.part"));
        // An old one could have other rights
        let _ = std::fs::remove_file(&part);
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        // On Windows only the user can read their own folder
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let mut file = options.open(&part)?;
        file.write_all(&serde_json::to_vec(&keys)?)?;
        std::fs::rename(part, self.folder.join(KEYS))?;
        self.keys = keys;
        Ok(())
    }

    pub fn known(&self) -> Vec<Provider> {
        self.keys.keys().copied().collect()
    }

    pub fn get(&self, provider: Provider) -> Option<String> {
        self.keys.get(&provider).cloned()
    }
}

pub struct Advised {
    pub advice: Advice,
    /// All filters of the item, with those enabled that were searched.
    pub filters: Vec<StatFilter>,
    pub results: Result<Results, TradeError>,
}

/// Lets the model choose what to compare, and searches for it.
pub fn advise(
    config: &AiConfig,
    key: Option<String>,
    client: &TradeClient,
    item: &Item,
    search: &Search,
    filters: &[StatFilter],
    known: &Known,
    is_wanted: impl Fn() -> bool,
) -> Result<Advised, AiError> {
    let started = Instant::now();
    let answer = ask(config, key, &advice::question(item, filters, known))?;
    log::info!("the AI answered after {:.1} s", started.elapsed().as_secs_f64());
    let advice = advice::read(&answer, filters).map_err(AiError::Failed)?;
    if !is_wanted() {
        // The user looks at another item now, which needs the searches more
        return Err(AiError::Failed("no longer wanted".into()));
    }
    let (results, filters) = find_advised(client, &known.league, item, search, filters, &advice);
    Ok(Advised { advice, filters, results })
}

fn ask(config: &AiConfig, key: Option<String>, question: &str) -> Result<String, AiError> {
    match config.provider {
        Provider::Off => Err(AiError::Off),
        Provider::ClaudeCode => ask_claude_code(&config.model, question),
        Provider::Claude => ask_claude(None, &config.model, key, question),
        Provider::Chatgpt => {
            let set = |name| std::env::var(name).ok().filter(|v| !v.is_empty());
            // A key from the settings belongs to OpenAI, whatever address the system has for other programs
            let site = set("OPENAI_BASE_URL").filter(|_| key.is_none()).unwrap_or_else(|| OPENAI.into());
            ask_chatgpt(&site, &config.model, key.or_else(|| set("OPENAI_API_KEY")), question)
        }
        Provider::Local => ask_local(&config.url, &config.model, key, question),
    }
}

fn or<'a>(model: &'a str, usual: &'a str) -> &'a str {
    if model.trim().is_empty() { usual } else { model.trim() }
}

/// `site` replaces the address of the API in tests.
fn ask_claude(site: Option<&str>, model: &str, key: Option<String>, question: &str) -> Result<String, AiError> {
    // Also finds the sign-in of the `ant` program
    let mut builder = ClientBuilder::from_env().timeout(PATIENCE).max_retries(0).max_redirects(0);
    if let Some(key) = key {
        // A key from the settings belongs to Anthropic, whatever address the system has for other programs
        builder = builder.api_key(key).base_url(anthropic::Client::DEFAULT_BASE_URL);
    }
    if let Some(site) = site {
        builder = builder.base_url(site);
    }
    let client = builder.build().map_err(|e| AiError::Failed(short(&e.to_string())))?;
    let format = BetaJsonOutputFormat::new(advice::schema());
    let params = MessageCreateParams::new(or(model, CLAUDE), [BetaMessageParam::user(question)], MAX_TOKENS)
        .system(advice::INSTRUCTIONS)
        .output_config(BetaOutputConfig::new().format(format).effort(BetaEffortLevel::Medium))
        // When safety filters stop the model, another one answers
        .add_beta("server-side-fallback-2026-07-01")
        .fallbacks(BetaFallbacksParam::Default);
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| AiError::Failed(e.to_string()))?;
    let message = runtime.block_on(async { client.beta().messages().create(params).await }).map_err(|e| match e {
        CallError::Timeout(_) => AiError::Slow,
        CallError::Request(RequestError::MissingCredentials { .. }) => AiError::NoKey,
        CallError::Api(e) if matches!(e.kind(), ApiErrorKind::Authentication | ApiErrorKind::PermissionDenied) => AiError::BadKey,
        e => AiError::Failed(short(&e.to_string())),
    })?;
    match message.stop_reason {
        Some(BetaStopReason::Refusal) => Err(AiError::Refused),
        Some(BetaStopReason::EndTurn) => Ok(message.text()),
        other => Err(AiError::Failed(format!("the answer ended early: {other:?}"))),
    }
}

fn is_this_computer(url: &str) -> bool {
    let host = url.split_once("://").map_or(url, |(_, rest)| rest).split('/').next().unwrap_or_default();
    // An address with a user name could hide the real host
    let host = if host.contains('@') { "" } else { host };
    let host = match host.strip_prefix('[') {
        Some(rest) => rest.split(']').next().unwrap_or_default(),
        None => host.split(':').next().unwrap_or_default(),
    };
    host == "localhost" || host.parse::<std::net::IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

fn agent(url: &str) -> ureq::Agent {
    let mut config = ureq::Agent::config_builder().timeout_global(Some(PATIENCE)).http_status_as_error(false);
    if is_this_computer(url) {
        // What stays on this computer must not take a way around it
        config = config.proxy(None);
    }
    // A redirect could carry the key to another place
    config.max_redirects(0).build().into()
}

fn send(url: &str, key: Option<&str>, body: Option<&Value>) -> Result<Value, AiError> {
    let read = |e: ureq::Error| match e {
        ureq::Error::Timeout(_) => AiError::Slow,
        e => AiError::Failed(e.to_string()),
    };
    if key.is_some() && !url.starts_with("https://") && !is_this_computer(url) {
        return Err(AiError::OpenKey);
    }
    let bearer = key.map(|key| format!("Bearer {key}"));
    let answer = match body {
        Some(body) => {
            let request = agent(url).post(url);
            bearer.iter().fold(request, |r, b| r.header("Authorization", b)).send_json(body)
        }
        None => bearer.iter().fold(agent(url).get(url), |r, b| r.header("Authorization", b)).call(),
    };
    let mut answer = answer.map_err(read)?;
    let status = answer.status();
    let body = answer.body_mut().with_config().limit(LARGEST).read_json::<Value>();
    if matches!(status.as_u16(), 401 | 403) {
        return Err(AiError::BadKey);
    }
    if !status.is_success() {
        let body = body.unwrap_or_default();
        let message = body["error"]["message"].as_str().or(body["error"].as_str()).unwrap_or_default();
        return Err(AiError::Failed(short(&format!("HTTP {} {message}", status.as_u16()))));
    }
    body.map_err(read)
}

/// OpenAI's Responses API.
fn ask_chatgpt(site: &str, model: &str, key: Option<String>, question: &str) -> Result<String, AiError> {
    let key = key.ok_or(AiError::NoKey)?;
    let body = json!({
        "model": or(model, CHATGPT),
        "instructions": advice::INSTRUCTIONS,
        "input": question,
        "store": false,
        "max_output_tokens": MAX_TOKENS,
        "text": { "format": { "type": "json_schema", "name": "advice", "strict": true, "schema": advice::schema() } },
    });
    let answer = send(&format!("{}/responses", site.trim_end_matches('/')), Some(&key), Some(&body))?;
    let parts = answer["output"].as_array().into_iter().flatten().filter(|o| o["type"] == "message");
    let parts: Vec<&Value> = parts.flat_map(|o| o["content"].as_array().into_iter().flatten()).collect();
    if parts.iter().any(|p| p["type"] == "refusal") {
        return Err(AiError::Refused);
    }
    if answer["status"] != "completed" {
        return Err(AiError::Failed(format!("the answer ended early: {}", answer["incomplete_details"]["reason"])));
    }
    Ok(parts.iter().filter_map(|p| p["text"].as_str()).collect())
}

/// Ollama, LM Studio, llama.cpp and others that speak the older OpenAI interface.
fn ask_local(url: &str, model: &str, key: Option<String>, question: &str) -> Result<String, AiError> {
    let site = or(url, AiConfig::LOCAL).trim_end_matches('/');
    let key = key.as_deref();
    let first;
    let model = match model.trim() {
        "" => {
            let models = send(&format!("{site}/models"), key, None)?;
            first = models["data"][0]["id"].as_str().ok_or(AiError::NoModel)?.to_owned();
            &first
        }
        model => model,
    };
    // Some of these programs ignore the format, so the instructions have it too
    let rules = format!("{}\n\nAnswer only with JSON of this schema:\n{}", advice::INSTRUCTIONS, advice::schema());
    let body = json!({
        "model": model,
        "messages": [{ "role": "system", "content": rules }, { "role": "user", "content": question }],
        "response_format": { "type": "json_schema", "json_schema": { "name": "advice", "strict": true, "schema": advice::schema() } },
        "stream": false,
    });
    let answer = send(&format!("{site}/chat/completions"), key, Some(&body))?;
    let text = answer["choices"][0]["message"]["content"].as_str();
    // Some put the thoughts of the model in front
    let text = text.map(|t| t.rsplit("</think>").next().unwrap_or(t).trim()).filter(|t| !t.is_empty());
    text.map(str::to_owned).ok_or_else(|| AiError::Failed("the answer is empty".into()))
}

/// A program that the desktop started does not always have the folder of Claude Code in its path.
fn claude_code() -> PathBuf {
    let paths = std::env::var_os("PATH").unwrap_or_default();
    let own = directories::BaseDirs::new().map(|dirs| dirs.home_dir().join(".local/bin"));
    let names: &[&str] = if cfg!(windows) { &["claude.exe", "claude.cmd"] } else { &["claude"] };
    let folders: Vec<PathBuf> = std::env::split_paths(&paths).chain(own).collect();
    // The program itself first, in whichever folder it is: a batch file takes no line breaks
    let found = names.iter().flat_map(|name| folders.iter().map(move |folder| folder.join(name))).find(|path| path.is_file());
    found.unwrap_or_else(|| "claude".into())
}

/// Uses the sign-in of Claude Code, so that a subscription is enough. Without tools it can only answer.
fn ask_claude_code(model: &str, question: &str) -> Result<String, AiError> {
    let schema = advice::schema().to_string();
    let program = claude_code();
    let is_batch = program.extension().is_some_and(|e| e.eq_ignore_ascii_case("cmd"));
    let rules = if is_batch { advice::INSTRUCTIONS.split_whitespace().collect::<Vec<_>>().join(" ") } else { advice::INSTRUCTIONS.to_owned() };
    let mut command = Command::new(program);
    command
        .args(["-p", "--output-format", "json", "--json-schema", &schema, "--tools", "", "--strict-mcp-config"])
        .args(["--no-session-persistence", "--disable-slash-commands", "--setting-sources", ""])
        .args(["--system-prompt", &rules, "--model", or(model, CLAUDE)])
        // Nothing of a project is to end up in the question
        .current_dir(std::env::var_os("XDG_RUNTIME_DIR").map_or_else(std::env::temp_dir, PathBuf::from))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    // Else a black window opens over the game
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000);
    let mut child = command.spawn().map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => AiError::NotInstalled,
        _ => AiError::Failed(e.to_string()),
    })?;
    let mut input = child.stdin.take().expect("it is a pipe");
    let mut output = child.stdout.take().expect("it is a pipe");
    let question = question.to_owned();
    std::thread::spawn(move || input.write_all(question.as_bytes()));
    let (send, answer) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut text = String::new();
        let read = output.by_ref().take(LARGEST).read_to_string(&mut text);
        let _ = send.send(read.map(|_| text));
    });
    let text = answer.recv_timeout(PATIENCE);
    // It has answered or took too long
    let _ = child.kill();
    let _ = child.wait();
    let text = text.map_err(|_| AiError::Slow)?.map_err(|e| AiError::Failed(e.to_string()))?;
    let answer: Value = serde_json::from_str(&text).map_err(|_| AiError::Failed(short(&text)))?;
    if answer["is_error"] == true {
        return Err(AiError::Failed(short(answer["result"].as_str().unwrap_or("Claude Code reports an error"))));
    }
    match &answer["structured_output"] {
        Value::Null => Ok(answer["result"].as_str().unwrap_or_default().to_owned()),
        output => Ok(output.to_string()),
    }
}

/// Errors can carry whole pages.
fn short(text: &str) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    text.chars().take(200).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;
    use std::sync::mpsc::{channel, Receiver};

    const ANSWER: &str = r#"{"required":[0],"wanted":[],"tolerance":10,"action":"sell","reason":"a","next":"b"}"#;

    /// Gives the answers one after another, and tells what was asked.
    fn site(answers: Vec<(u16, Value)>) -> (String, Receiver<(String, Value)>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let (asked, requests) = channel();
        std::thread::spawn(move || {
            for (status, answer) in answers {
                let (stream, _) = listener.accept().unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let (mut head, mut length) = (String::new(), 0);
                loop {
                    let mut line = String::new();
                    reader.read_line(&mut line).unwrap();
                    if let Some(value) = line.to_lowercase().strip_prefix("content-length:") {
                        length = value.trim().parse().unwrap();
                    }
                    if line.trim().is_empty() {
                        break;
                    }
                    head += &line;
                }
                let mut body = vec![0; length];
                reader.read_exact(&mut body).unwrap();
                let _ = asked.send((head, serde_json::from_slice(&body).unwrap_or_default()));
                let answer = answer.to_string();
                let head = format!("HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nLocation: /other\r\nConnection: close\r\nContent-Length: {}", answer.len());
                write!(&stream, "{head}\r\n\r\n{answer}").unwrap();
            }
        });
        (address, requests)
    }

    fn key() -> Option<String> {
        Some("secret".into())
    }

    #[test]
    fn asks_chatgpt() {
        let part = |part: Value| json!({ "status": "completed", "output": [{ "type": "reasoning" }, { "type": "message", "content": [part] }] });
        let ask = |status, answer| {
            let (address, asked) = site(vec![(status, answer)]);
            (ask_chatgpt(&address, "", key(), "question"), asked)
        };
        let (answer, asked) = ask(200, part(json!({ "type": "output_text", "text": ANSWER })));
        assert_eq!(answer.unwrap(), ANSWER);
        let (head, body) = asked.recv().unwrap();
        assert!(head.starts_with("POST /responses") && head.contains("Bearer secret"), "{head}");
        assert_eq!((&body["model"], &body["store"], &body["input"]), (&json!(CHATGPT), &json!(false), &json!("question")));

        assert!(matches!(ask(200, part(json!({ "type": "refusal", "refusal": "no" }))).0, Err(AiError::Refused)));
        let cut = json!({ "status": "incomplete", "incomplete_details": { "reason": "max_output_tokens" }, "output": [] });
        assert!(matches!(ask(200, cut).0, Err(AiError::Failed(text)) if text.contains("max_output_tokens")));
        assert!(matches!(ask(401, json!({})).0, Err(AiError::BadKey)));
        assert!(matches!(ask(429, json!({ "error": { "message": "no quota" } })).0, Err(AiError::Failed(text)) if text == "HTTP 429 no quota"));
        // The key must not follow to another place
        assert!(ask(307, json!({})).0.is_err());
        assert!(matches!(ask_chatgpt("http://127.0.0.1:1", "", None, ""), Err(AiError::NoKey)));
        assert!(matches!(ask_chatgpt("http://127.0.0.1:1", "", key(), ""), Err(AiError::Failed(_))));
    }

    #[test]
    fn asks_a_local_model() {
        let said = |text: &str| json!({ "choices": [{ "message": { "content": text } }] });
        let (address, asked) = site(vec![(200, json!({ "data": [{ "id": "first" }] })), (200, said(&format!("<think>{{}}</think>{ANSWER}")))]);
        assert_eq!(ask_local(&format!("{address}/"), " ", None, "question").unwrap(), ANSWER);
        assert!(asked.recv().unwrap().0.starts_with("GET /models"));
        let (head, body) = asked.recv().unwrap();
        assert!(head.starts_with("POST /chat/completions") && !head.to_lowercase().contains("authorization"), "{head}");
        assert_eq!(body["model"], "first");

        let (address, _asked) = site(vec![(200, json!({ "data": [] }))]);
        assert!(matches!(ask_local(&address, "", None, ""), Err(AiError::NoModel)));
        let (address, _asked) = site(vec![(200, said(" ")), (500, json!({ "error": "out of memory" }))]);
        assert!(matches!(ask_local(&address, "own", None, ""), Err(AiError::Failed(_))));
        assert!(matches!(ask_local(&address, "own", None, ""), Err(AiError::Failed(text)) if text == "HTTP 500 out of memory"));
    }

    #[test]
    fn asks_claude() {
        let said = |reason: &str| {
            json!({
                "id": "msg_1", "type": "message", "role": "assistant", "model": CLAUDE, "content": [{ "type": "text", "text": ANSWER }],
                "stop_reason": reason, "stop_sequence": null, "usage": { "input_tokens": 1, "output_tokens": 1 },
            })
        };
        let ask = |status, answer| {
            let (address, asked) = site(vec![(status, answer)]);
            (ask_claude(Some(&address), "", key(), "question"), asked)
        };
        let (answer, asked) = ask(200, said("end_turn"));
        assert_eq!(answer.unwrap(), ANSWER);
        let (head, body) = asked.recv().unwrap();
        assert!(head.starts_with("POST /v1/messages") && head.contains("secret") && head.contains("server-side-fallback"), "{head}");
        assert_eq!((&body["model"], &body["fallbacks"]), (&json!(CLAUDE), &json!("default")));
        assert_eq!(body["output_config"]["format"]["type"], "json_schema");

        assert!(matches!(ask(200, said("refusal")).0, Err(AiError::Refused)));
        assert!(matches!(ask(200, said("max_tokens")).0, Err(AiError::Failed(_))));
        let error = |kind: &str| json!({ "type": "error", "error": { "type": kind, "message": "no" } });
        assert!(matches!(ask(401, error("authentication_error")).0, Err(AiError::BadKey)));
        assert!(matches!(ask(400, error("invalid_request_error")).0, Err(AiError::Failed(_))));
    }

    #[test]
    fn knows_this_computer() {
        for url in ["http://127.0.0.1:11434/v1", "http://localhost/v1", "http://[::1]:80/v1", "127.0.0.2"] {
            assert!(is_this_computer(url), "{url}");
        }
        for url in ["http://192.168.0.2/v1", "https://localhost.example.com", "http://127.0.0.1@example.com/", "http://127.0.0.1.example.com", ""] {
            assert!(!is_this_computer(url), "{url}");
        }
    }

    #[test]
    fn keeps_keys_private() {
        let folder = std::env::temp_dir().join(format!("devisio-keys-{}", std::process::id()));
        let mut keys = Keys::load(&folder);
        assert!(keys.known().is_empty());
        keys.set(Provider::Claude, " one\n").unwrap();
        keys.set(Provider::Local, "two").unwrap();
        #[cfg(unix)]
        assert_eq!(std::os::unix::fs::PermissionsExt::mode(&folder.join(KEYS).metadata().unwrap().permissions()) & 0o777, 0o600);
        let mut again = Keys::load(&folder);
        assert_eq!((again.get(Provider::Claude), again.get(Provider::Chatgpt)), (Some("one".into()), None));
        again.set(Provider::Claude, "").unwrap();
        assert_eq!(Keys::load(&folder).known(), [Provider::Local]);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
