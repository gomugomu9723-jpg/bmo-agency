//! What Codex declares (docs/provider-presence.md).

use std::collections::BTreeMap;

use serde::Deserialize;

use super::Declared;

#[derive(Debug, Deserialize)]
pub struct Codex {
  #[serde(flatten)]
  pub declared: Declared,
  pub features: Features,
  pub settings: Settings,
  pub presence: Presence,
  pub login: Login,
  pub catalogue: Catalogue,
  pub cache: Cache,
  pub usage: Usage,
  /// How long a supplied chat prompt may wait for its first task record, in seconds.
  pub chat_start_seconds: u64,
}

/// Codex's own features, by the names its `features list` prints, each written on every launch so a switch
/// the program would otherwise read from the service answers to the deployment alone
/// (docs/launch-lines.md, 「What Codex is pinned to」).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Features {
  /// Switched off on every line.
  pub off: Vec<String>,
  /// Switched on where the line is shown tools, off where it is shown none.
  pub with_tools: Vec<String>,
  /// Switched off besides those in the program that stands in a pane.
  pub resident_off: Vec<String>,
}

impl Features {
  /// Every feature a line is launched with and what it is set to: those switched off on every line, and the
  /// shell where the line is shown tools.
  pub fn rows(&self, has_tools: bool) -> Vec<(&str, bool)> {
    self
      .off
      .iter()
      .map(|name| (name.as_str(), false))
      .chain(self.with_tools.iter().map(|name| (name.as_str(), has_tools)))
      .collect()
  }
}

/// Codex's own settings beyond its features, by the dotted keys its configuration names them with, each
/// written on every launch (docs/launch-lines.md, 「What Codex is pinned to」).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
  /// Written on every line.
  pub every: BTreeMap<String, toml::Value>,
  /// Written besides those in the program that stands in a pane.
  pub resident: BTreeMap<String, toml::Value>,
}

/// How the subscription's windows are read on a clock (docs/usage-windows.md, 「The Codex reader」).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Usage {
  pub pass_seconds: u64,
  pub fresh_passes: u32,
  pub rollout_fresh_seconds: i64,
  pub rollout_days: usize,
  pub app_server_args: Vec<String>,
}

/// How long a prefix its models hold stays cached, by the model names they begin.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cache {
  pub models: Vec<ModelCache>,
}

/// One entry of the cache's lifetimes: the start of the model names it covers, the minutes a prefix
/// stays cached and the minutes a thread may stand idle before a ping warms it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelCache {
  pub prefix: String,
  pub ttl_minutes: i64,
  pub keepalive_idle_minutes: i64,
}

impl Cache {
  /// The lifetime a model is given: the entry with the longest start the model begins with, and none
  /// where no entry's start begins it.
  pub fn of(&self, model: &str) -> Option<&ModelCache> {
    self
      .models
      .iter()
      .filter(|entry| model.starts_with(&entry.prefix))
      .max_by_key(|entry| entry.prefix.len())
  }
}

/// The executable this machine holds for it, looked up on the asking process's PATH, and the login file
/// its account is signed in to, under the asking process's home.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Presence {
  pub program: String,
  pub missing_code: String,
  pub missing: String,
  pub login_file: String,
  pub logged_out_code: String,
  pub logged_out: String,
}

/// How each account of it holds its own sign-in (docs/cache-fallback.md, 「A provider that holds logins」).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Login {
  /// The variable a run on a login is handed that login's home in.
  pub home_variable: String,
  /// The file under a login home the sign-in itself stands in.
  pub credential_file: String,
  /// The entry a login home holds, by which a folder of saved values is told as one.
  pub home_mark: String,
  /// The one command a person runs to sign an account in again, its home standing in for `{path}`.
  pub sign_in_command: String,
  /// How long a login rests once a run came back with its own refusal, or met a limit whose reset nothing
  /// states, in minutes.
  pub refused_rest_minutes: i64,
}

/// How the catalogue bundled with the executable is asked for, and how long it is given.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Catalogue {
  pub args: Vec<String>,
  pub seconds: u64,
}

crate::part!(pub CODEX: Codex = "providers/codex.toml");
