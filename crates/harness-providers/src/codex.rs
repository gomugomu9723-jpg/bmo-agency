//! Codex: present where its executable stands on the asking process's PATH and an account is signed in to
//! it, and its catalogue the one bundled with that executable (docs/provider-presence.md). Its program is
//! the installed CLI, which goes out on the login `codex login` left on this machine; agency stores and
//! passes no key of its own.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use policy::providers::Declared;
use policy::providers::codex::CODEX;
use serde::Serialize;
use serde_json::{Value, json};
use tokio::process::Command;

use crate::{
  Headline, Machine, Offered, OfferedModel, Offering, PlaceCache, Provider, Reading, Reason, Window,
};

pub struct Codex;

/// The reasoning effort of a Codex run that does not think.
const NO_THINKING: &str = "none";

/// The effort a Codex run whose road turns thinking off goes out at (docs/provider-order.md, 「Effort and
/// thinking」).
const THINKING_OFF: &str = "low";

impl Provider for Codex {
  fn name(&self) -> &'static str {
    "codex"
  }

  // Codex names the thread it opened once, on the event that opens it.
  fn session_of_event(&self, event: &serde_json::Value) -> Option<String> {
    (event.get("type").and_then(serde_json::Value::as_str) == Some("thread.started"))
      .then(|| event.get("thread_id").and_then(serde_json::Value::as_str).map(str::to_owned))
      .flatten()
  }

  // What it said, and the commands it ran.
  fn progress_of(&self, line: &str) -> Option<String> {
    let event: serde_json::Value = serde_json::from_str(line.trim()).ok()?;
    let item = event
      .get("item")
      .filter(|_| event.get("type").and_then(serde_json::Value::as_str) == Some("item.completed"))?;
    let text = |key: &str| item.get(key).and_then(serde_json::Value::as_str).map(str::to_owned);

    match item.get("type").and_then(serde_json::Value::as_str)? {
      "agent_message" => text("text"),
      "command_execution" => text("command").map(|command| format!("$ {command}")),
      _ => None,
    }
  }

  fn declared(&self) -> &'static Declared {
    &CODEX.declared
  }

  // A pin names one model its CLI's catalogue names.
  fn pins_models(&self) -> bool {
    true
  }

  // What one turn of it spent is its last request alone: the program counts its requests one by one.
  fn spends_by_last_request(&self) -> bool {
    true
  }

  fn cache_minutes(&self, model: &str) -> Option<i64> {
    CODEX.cache.of(model).map(|entry| entry.ttl_minutes)
  }

  fn place_cache(&self, model: &str, _upstream: Option<&str>) -> Result<PlaceCache, String> {
    CODEX
      .cache
      .of(model)
      .map(|entry| PlaceCache {
        ttl_minutes: entry.ttl_minutes,
        idle_minutes: entry.keepalive_idle_minutes,
      })
      .ok_or_else(|| format!("Codex publishes no cache lifetime for {model}."))
  }

  // The executable alone: every run of it stands on the program, whatever login it goes out on. Whether a
  // login answers is the account judgement's where accounts are registered, and `machine_login_missing`'s
  // while none is.
  fn missing(&self, machine: &Machine) -> Option<Reason> {
    machine
      .program(&CODEX.presence.program)
      .is_none()
      .then(|| Reason::new(&CODEX.presence.missing_code, &CODEX.presence.missing))
  }

  // The login this machine holds of its own, which a run takes while no account of Codex is registered: a
  // signed-out Codex would take such a run and fail it mid-turn, so the road says so before one is sent
  // there.
  fn machine_login_missing(&self, machine: &Machine) -> Option<Reason> {
    (!signed_in(machine)).then(|| Reason::new(&CODEX.presence.logged_out_code, &CODEX.presence.logged_out))
  }

  fn catalogue<'a>(&'a self, machine: &'a Machine, _config_dir: Option<&'a Path>) -> Reading<'a> {
    Box::pin(async move { Ok(json!({ "models": models(machine).await? })) })
  }

  // The standard windows where any is held, the legacy ones otherwise; each slot is the window of its
  // length, or the one named for it where the reading gave no length.
  fn headline(&self, windows: &[Window]) -> Headline {
    let under = |prefix: &str| -> Vec<usize> {
      (0..windows.len()).filter(|&at| windows[at].name.starts_with(prefix)).collect()
    };
    let standard = under("codex:codex:");
    let held = if standard.is_empty() { under("codex:default:") } else { standard };
    let preferred = |slot: &str, minutes: i64| {
      let named = format!(":{slot}");

      held
        .iter()
        .copied()
        .find(|&at| windows[at].duration_minutes == Some(minutes))
        .or_else(|| {
          held
            .iter()
            .copied()
            .find(|&at| windows[at].duration_minutes.is_none() && windows[at].name.ends_with(&named))
        })
    };

    Headline {
      session: preferred("primary", 5 * 60),
      week: preferred("secondary", 7 * 24 * 60),
    }
  }

  // A mapping of a model takes the efforts the catalogue says it supports.
  fn offered<'a>(
    &'a self,
    machine: &'a Machine,
    _config_dir: Option<&'a Path>,
    _now_ms: f64,
  ) -> Offering<'a> {
    Box::pin(async move {
      let models = models(machine).await?.into_iter().map(|model| OfferedModel {
        efforts: model.supported_reasoning_efforts.into_iter().map(Some).collect(),
        id: model.id,
        free: None,
        in_service: None,
      });

      Ok(Offered {
        models: models.collect(),
        stale_read_at: None,
      })
    })
  }

  // A run whose road turns thinking off goes out at `low`; a level the run chose reaches it where its model takes
  // it, and the mapping's word otherwise.
  fn run_effort(
    &self,
    mapped: Option<&str>,
    thinking: Option<bool>,
    level: Option<&str>,
    levels: &[String],
  ) -> Option<String> {
    if thinking == Some(false) {
      return Some(THINKING_OFF.to_owned());
    }

    match level {
      Some(level) if levels.iter().any(|one| one == level) => Some(level.to_owned()),
      _ => mapped.map(str::to_owned),
    }
  }

  // `none` is the reasoning effort of a Codex run that does not think, as its catalogue gives a model that thinks
  // by no default.
  fn run_thinks(&self, switch: Option<bool>, effort: &str, held: Option<bool>) -> bool {
    switch.unwrap_or_else(|| effort != NO_THINKING && crate::level_thinks(effort, held))
  }

  // Its logins are the Codex accounts, each a home of its own, walked as Claude Code's are.
  fn holds_logins(&self) -> bool {
    true
  }

  // A deployment that has registered no account of it goes out on the login `codex login` left on this
  // machine, as every run of it did before agency held accounts for it.
  fn runs_on_machine_login(&self) -> bool {
    true
  }

  // One run of it carries one turn on one login: its program reads the sign-in off the home it was started
  // under, so a turn that met a limit cannot change homes under itself. The login is rested as the road is
  // left instead, and the next road of the row's list goes out on another.
  fn walks_accounts_in_turn(&self) -> bool {
    false
  }

  // The span its policy names for a login that refused a run or met a limit whose reset nothing states.
  fn login_rest_minutes(&self) -> Option<i64> {
    Some(CODEX.login.refused_rest_minutes)
  }

  // A login home holds the sign-in itself, as its policy file names it.
  fn login_home_mark(&self) -> Option<&'static str> {
    Some(CODEX.login.home_mark.as_str())
  }

  // The program's own home, which a run that names no login writes under.
  fn machine_login_home(&self, machine: &Machine) -> Option<PathBuf> {
    Some(machine_home(machine))
  }

  // A run is handed the login's home in the variable the CLI reads its own home from, which carries the
  // sign-in, the sessions and the settings of that login together.
  fn login_home_var(&self) -> Option<&'static str> {
    Some(CODEX.login.home_variable.as_str())
  }

  // The CLI keeps the sign-in in one file under its home.
  fn login_credential_file(&self) -> Option<&'static str> {
    Some(CODEX.login.credential_file.as_str())
  }

  // A login of it is a ChatGPT sign-in standing in a home of its own, and nothing else: agency holds no key
  // of its, and the CLI takes no endpoint of another provider's.
  fn credential_kinds(&self) -> &'static [&'static str] {
    &["directory"]
  }

  // An account is signed in by the CLI's own login under that account's home, and no other kind is held.
  fn sign_in_command(&self, kind: &str, path: &str) -> Option<String> {
    (kind == "directory").then(|| CODEX.login.sign_in_command.replace("{path}", path))
  }

  // The sign-in states its moments inside the access token it carries, a JSON web token whose middle part
  // holds them, so they are read from there rather than from a field of the file's own. What renews it is the
  // refresh token beside it, which states no end of its own.
  fn login_moments(&self, held: &Value) -> crate::LoginMoments {
    let tokens = held.get("tokens");
    let claim = |name: &str| {
      tokens
        .and_then(|tokens| tokens.get("access_token"))
        .and_then(Value::as_str)
        .and_then(|token| token_claim(token, name))
    };

    crate::LoginMoments {
      expires_at: claim("exp").map(|seconds| seconds * 1000.0),
      renewal_ends_at: None,
      renews: tokens
        .and_then(|tokens| tokens.get("refresh_token"))
        .and_then(Value::as_str)
        .is_some_and(|token| !token.is_empty()),
    }
  }
}

// One claim of a JSON web token, where it states a number: its middle part read as unpadded URL-safe base64
// and that one name taken out of it. Nothing else of the token is read, and none of it is kept.
fn token_claim(token: &str, name: &str) -> Option<f64> {
  use base64::Engine;

  let claims = token.split('.').nth(1)?;
  let decoded = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(claims).ok()?;
  let held: Value = serde_json::from_slice(&decoded).ok()?;

  held.get(name)?.as_f64()
}

/// The login file the installed program goes out on, under the asking process's home.
pub fn login_file(machine: &Machine) -> PathBuf {
  PathBuf::from(machine.var("HOME").unwrap_or_default()).join(&CODEX.presence.login_file)
}

/// The program's own home on this machine, which a run naming no login of agency's writes under: the folder
/// the machine's own login file stands in.
pub fn machine_home(machine: &Machine) -> PathBuf {
  login_file(machine).parent().map_or_else(|| PathBuf::from("."), Path::to_path_buf)
}

/// Whether an account is signed in to the installed program: its login file stands and holds something.
/// What it holds is the program's own and is never read here.
fn signed_in(machine: &Machine) -> bool {
  std::fs::metadata(login_file(machine)).is_ok_and(|meta| meta.is_file() && meta.len() > 0)
}

/// One model the installed CLI offers a chooser.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Model {
  pub id: String,
  pub name: String,
  pub description: String,
  pub context_length: Option<i64>,
  pub default_reasoning_effort: String,
  pub supported_reasoning_efforts: Vec<String>,
}

/// The catalogue as the CLI prints it. Hidden compatibility aliases stay hidden: a chooser offers the
/// models the CLI offers a person, not every slug its parser still understands.
pub fn read_models(text: &str) -> Result<Vec<Model>, String> {
  let payload: Value = serde_json::from_str(text).map_err(|error| format!("codex models: {error}"))?;
  let rows = payload
    .get("models")
    .and_then(Value::as_array)
    .ok_or("codex models: the CLI returned no model list")?;

  Ok(
    rows
      .iter()
      .filter(|row| row.get("visibility").and_then(Value::as_str) != Some("hide"))
      .filter_map(|row| {
        let id = row.get("slug")?.as_str().filter(|slug| !slug.is_empty())?;
        let text = |name: &str| row.get(name).and_then(Value::as_str).map(str::to_owned);

        Some(Model {
          id: id.to_owned(),
          name: text("display_name").unwrap_or_else(|| id.to_owned()),
          description: text("description").unwrap_or_default(),
          context_length: row.get("context_window").and_then(Value::as_f64).map(|length| length as i64),
          default_reasoning_effort: text("default_reasoning_level").unwrap_or_else(|| "medium".to_owned()),
          supported_reasoning_efforts: row
            .get("supported_reasoning_levels")
            .and_then(Value::as_array)
            .map(|levels| {
              levels
                .iter()
                .filter_map(|level| level.get("effort")?.as_str().map(str::to_owned))
                .collect()
            })
            .unwrap_or_default(),
        })
      })
      .collect(),
  )
}

/// What a failed run of the CLI said: the last error its event stream reported, or else the last line
/// of its standard error, or else its exit status.
pub fn failure(stdout: &str, stderr: &str, status: Option<i32>) -> String {
  let mut reported = stdout
    .lines()
    .filter_map(|line| serde_json::from_str::<Value>(line.trim()).ok())
    .filter_map(|event| {
      let message = match event.get("type").and_then(Value::as_str) {
        Some("error") => event.get("message"),
        Some("turn.failed") => event.pointer("/error/message"),
        _ => None,
      };

      message.and_then(Value::as_str).filter(|message| !message.is_empty()).map(str::to_owned)
    });

  reported
    .next_back()
    .or_else(|| stderr.lines().map(str::trim).rfind(|line| !line.is_empty()).map(str::to_owned))
    .unwrap_or_else(|| {
      format!("exit {}", status.map_or_else(|| "null".to_owned(), |code| code.to_string()))
    })
}

/// Every model the installed executable offers, asked within the seconds the policy gives it.
pub async fn models(machine: &Machine) -> Result<Vec<Model>, String> {
  let program = machine.program(&CODEX.presence.program).ok_or_else(|| CODEX.presence.missing.clone())?;
  let mut command = Command::new(program);

  command
    .args(&CODEX.catalogue.args)
    .stdin(Stdio::null())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped())
    .kill_on_drop(true);

  if let Some(path) = machine.var("PATH") {
    command.env("PATH", path);
  }

  let child = command.spawn().map_err(|error| format!("codex models: {error}"))?;
  let output = tokio::time::timeout(Duration::from_secs(CODEX.catalogue.seconds), child.wait_with_output())
    .await
    .map_err(|_| format!("codex models: no answer within {} seconds", CODEX.catalogue.seconds))?
    .map_err(|error| format!("codex models: {error}"))?;
  let stdout = String::from_utf8_lossy(&output.stdout);

  if !output.status.success() {
    return Err(failure(&stdout, &String::from_utf8_lossy(&output.stderr), output.status.code()));
  }

  read_models(&stdout)
}
