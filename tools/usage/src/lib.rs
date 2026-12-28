//! `usage`: the tokens each job spent, and their totals over a span, read for the owner's supervisors alone, acting
//! as the deployment (docs/tools.md, 「The usage tools」). Each call is one `GET /jobs` or `GET /usage` of agency's
//! server (docs/api.md, 「assignments and jobs」, 「accounts, rest and usage」), asked at home under agency's key with
//! its control token behind it.

use std::time::{SystemTime, UNIX_EPOCH};

use chrono::{DateTime, NaiveDate};
use reqwest::Method;
use schemars::JsonSchema;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};
use tool_call::{Agency, Answer, Control, Handed, Session};

/// The namespace the entries are shown under.
pub const NAMESPACE: &str = "agency";

/// The capability a session must hold to be shown them, which the records of the owner's supervisors alone hold
/// (docs/person-nodes.md, 「Who reaches a node」).
pub const CAPABILITY: &str = "usage.read";

/// What a session that is none of the owner's supervisors is answered, before agency is asked.
pub const NOT_THE_OWNERS: &str = "only the owner's supervisors read the deployment's token usage, and this session is none of them: ask the owner, or read the usage in the console";

/// The span `usage` totals where the call names no start: the thirty days before its end.
pub const DEFAULT_SPAN_MS: i64 = 30 * DAY_MS;

const DAY_MS: i64 = 86_400_000;

/// One entry: its name, title and description, and its input's schema file beside the manifest.
pub struct Entry {
  pub name: &'static str,
  pub title: &'static str,
  pub description: &'static str,
  pub input: &'static str,
}

/// The entries the manifest declares, in its order.
pub const ENTRIES: [Entry; 2] = [
  Entry {
    name: "job_usage",
    title: "Job token usage",
    description: "List jobs newest first, by room or item, each with the tokens it spent apart as input, output, cache read and cache write, and the page's total.",
    input: "job_usage.json",
  },
  Entry {
    name: "usage",
    title: "Token usage totals",
    description: "Total the tokens and cost the jobs started in a span spent, grouped by model, checkout, repository, holder, room, round, account or supply, with the span's total.",
    input: "usage.json",
  },
];

/// `job_usage`'s arguments, each narrowing the page or moving it.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct JobUsage {
  /// The room's chat id; the jobs of every room where none is named.
  #[serde(default)]
  pub room: Option<i64>,
  /// The item's number; the jobs of every item where none is named.
  #[serde(default)]
  pub item: Option<i64>,
  /// How many jobs the page holds, 1 to 500; 50 where none is named.
  #[serde(default)]
  #[schemars(range(min = 1, max = 500))]
  pub limit: Option<u16>,
  /// A job's id: the page holds the jobs before it, for the next page past one whose `more` is true.
  #[serde(default)]
  pub before: Option<i64>,
}

/// What `usage` groups the jobs by, the route's own words.
#[derive(Debug, Default, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum GroupBy {
  /// The model the job's send went out on.
  #[default]
  Model,
  /// The checkout the job ran in.
  Agent,
  /// The repository that checkout belongs to.
  Repository,
  /// The job's holder.
  User,
  /// The job's room.
  Room,
  /// The round a chat send named, over the chat sends' runs.
  Round,
  /// The person a run was for, `none` for the deployment's own.
  Account,
  /// The supply source a run went out on.
  Supply,
}

impl GroupBy {
  fn word(self) -> &'static str {
    match self {
      Self::Model => "model",
      Self::Agent => "agent",
      Self::Repository => "repository",
      Self::User => "user",
      Self::Room => "room",
      Self::Round => "round",
      Self::Account => "account",
      Self::Supply => "supply",
    }
  }
}

/// `usage`'s arguments.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Usage {
  /// What the jobs are grouped by; `model` where none is named.
  #[serde(default)]
  pub group_by: GroupBy,
  /// The span's first moment: a UTC day `YYYY-MM-DD` from its start, or an RFC 3339 time with its offset; thirty
  /// days before `to` where none is named.
  #[serde(default)]
  pub from: Option<String>,
  /// The span's last moment: a UTC day `YYYY-MM-DD` to its end, or an RFC 3339 time with its offset; now where none
  /// is named.
  #[serde(default)]
  pub to: Option<String>,
}

/// An entry's full name.
pub fn full_name(name: &str) -> String {
  format!("{NAMESPACE}/{name}")
}

/// One call against agency's server as the record's data root describes it.
pub async fn call(session: &Session, entry: &str, arguments: Value) -> Answer {
  let control = match Control::of(session) {
    Ok(control) => control,
    Err(why) => return Answer::failure(why),
  };

  call_with(&control, session, entry, arguments, now_ms()).await
}

/// The same call against the server the caller names, at the moment it names, for a test of the refusals and the
/// round trip.
pub async fn call_with(
  control: &Control,
  session: &Session,
  entry: &str,
  arguments: Value,
  now: i64,
) -> Answer {
  // The tool host shows the entries to a record holding the capability alone; a session that reaches the
  // executable without it, or a record held by nobody, is refused before agency is asked.
  if session.holder_name.trim().is_empty() || !session.capabilities.contains(CAPABILITY) {
    return Answer::failure(NOT_THE_OWNERS);
  }

  let Some(name) = entry.strip_prefix(&format!("{NAMESPACE}/")) else {
    return Answer::failure(format!("this executable holds no entry {entry}"));
  };
  let request = match name {
    "job_usage" => match read::<JobUsage>(arguments) {
      Ok(asked) => Asked::Jobs(asked),
      Err(refused) => return refused,
    },
    "usage" => match read::<Usage>(arguments).and_then(|asked| span(&asked, now).map(|span| (asked, span)))
    {
      Ok((asked, (after, before))) => Asked::Usage {
        group_by: asked.group_by,
        after,
        before,
      },
      Err(refused) => return refused,
    },
    _ => return Answer::failure(format!("this executable holds no entry {entry}")),
  };
  let agency = match Agency::new(control) {
    Ok(agency) => agency,
    Err(why) => return Answer::failure(format!("agency's server cannot be named: {why}")),
  };

  match request.answered(&agency).await {
    Ok(answer) => Answer::text(answer.to_string()),
    Err(refusal) => Answer::failure(refusal.rendered(next)),
  }
}

// A call read whole, before agency is asked.
enum Asked {
  Jobs(JobUsage),
  Usage {
    group_by: GroupBy,
    after: i64,
    before: i64,
  },
}

impl Asked {
  async fn answered(self, agency: &Agency) -> Result<Value, tool_call::Refusal> {
    match self {
      Self::Jobs(asked) => {
        let query: Vec<(&str, String)> = [
          ("roomId", asked.room.map(|room| room.to_string())),
          ("itemId", asked.item.map(|item| item.to_string())),
          ("limit", asked.limit.map(|limit| limit.to_string())),
          ("before", asked.before.map(|before| before.to_string())),
        ]
        .into_iter()
        .filter_map(|(name, value)| Some((name, value?)))
        .collect();
        let page = agency.answered(agency.request(Method::GET, &["jobs"]).query(&query)).await?;

        Ok(jobs_page(&page))
      }
      Self::Usage {
        group_by,
        after,
        before,
      } => {
        let query = [
          ("groupBy", group_by.word().to_owned()),
          ("after", after.to_string()),
          ("before", before.to_string()),
        ];
        let usage = agency.answered(agency.request(Method::GET, &["usage"]).query(&query)).await?;

        Ok(usage_totalled(usage))
      }
    }
  }
}

// The fields of a job the page keeps: what names it and what it spent, never its report, prompt, instruction or
// roads.
const JOB_FIELDS: [&str; 10] = [
  "id",
  "itemId",
  "roleName",
  "agentName",
  "roomId",
  "state",
  "startedAt",
  "endedAt",
  "tokenCount",
  "usage",
];

// The four kinds a job's send reports apart, as `usage` names them.
const KINDS: [&str; 4] = ["inputTokens", "outputTokens", "cacheReadTokens", "cacheWriteTokens"];

// The jobs' page as `job_usage` answers it: each job's own fields, `more`, and the page's total.
fn jobs_page(page: &Value) -> Value {
  let items = page["items"].as_array().map(Vec::as_slice).unwrap_or_default();
  let jobs: Vec<Value> = items
    .iter()
    .map(|job| {
      let kept: Map<String, Value> =
        JOB_FIELDS.iter().map(|field| ((*field).to_owned(), job[*field].clone())).collect();

      Value::Object(kept)
    })
    .collect();
  let mut total = Map::new();

  total.insert("jobs".to_owned(), json!(jobs.len()));
  total.insert(
    "tokenCount".to_owned(),
    json!(jobs.iter().filter_map(|job| job["tokenCount"].as_i64()).sum::<i64>()),
  );
  for kind in KINDS {
    total.insert(kind.to_owned(), json!(summed(jobs.iter().map(|job| &job["usage"][kind]))));
  }

  json!({ "jobs": jobs, "more": page["more"].as_bool().unwrap_or(false), "total": total })
}

// The route's usage with the total of its groups beside them.
fn usage_totalled(mut usage: Value) -> Value {
  let groups = usage["groups"].as_array().map(Vec::as_slice).unwrap_or_default();
  let figure = |field: &str| groups.iter().filter_map(|group| group[field].as_i64()).sum::<i64>();
  let mut total = Map::new();

  total.insert("jobs".to_owned(), json!(figure("jobs")));
  total.insert("sends".to_owned(), json!(summed(groups.iter().map(|group| &group["sends"]))));
  total.insert("tokens".to_owned(), json!(figure("tokens")));
  for kind in KINDS {
    total.insert(kind.to_owned(), json!(summed(groups.iter().map(|group| &group[kind]))));
  }
  total.insert("unsplitJobs".to_owned(), json!(figure("unsplitJobs")));
  total.insert("unsplitTokens".to_owned(), json!(figure("unsplitTokens")));
  total.insert("costUsd".to_owned(), json!(cost(groups)));
  usage["total"] = Value::Object(total);
  usage
}

// A sum over the values that report it, none where none does.
fn summed<'a>(values: impl Iterator<Item = &'a Value>) -> Option<i64> {
  values.filter_map(Value::as_i64).fold(None, |sum, value| Some(sum.unwrap_or(0) + value))
}

// The groups' cost in US dollars, summed in micro-dollars so the total carries no float drift; none where no group
// reported one.
fn cost(groups: &[Value]) -> Option<f64> {
  let micros = groups
    .iter()
    .filter_map(|group| group["costUsd"].as_f64())
    .fold(None, |sum: Option<i64>, usd| Some(sum.unwrap_or(0) + (usd * 1e6).round() as i64));

  micros.map(|micros| micros as f64 / 1e6)
}

// The span `usage` asks, in epoch milliseconds, both ends inclusive, or a failed call saying why.
fn span(asked: &Usage, now: i64) -> Result<(i64, i64), Answer> {
  let before = match &asked.to {
    Some(to) => moment(to, "to", Edge::End)?,
    None => now,
  };
  let after = match &asked.from {
    Some(from) => moment(from, "from", Edge::Start)?,
    None => before - DEFAULT_SPAN_MS,
  };

  if after > before {
    return Err(Answer::failure(format!(
      "`from` ({}) is later than `to` ({}): name a span whose start comes first",
      asked.from.as_deref().unwrap_or("thirty days before `to`"),
      asked.to.as_deref().unwrap_or("now"),
    )));
  }

  Ok((after, before))
}

// Which end of a UTC day a date names.
#[derive(Clone, Copy)]
enum Edge {
  Start,
  End,
}

// One end of the span: a UTC day's first or last millisecond, or an RFC 3339 time's own.
fn moment(text: &str, field: &str, edge: Edge) -> Result<i64, Answer> {
  if let Ok(day) = NaiveDate::parse_from_str(text, "%Y-%m-%d") {
    let start = day.and_hms_opt(0, 0, 0).map(|start| start.and_utc().timestamp_millis());

    return match (start, edge) {
      (Some(start), Edge::Start) => Ok(start),
      (Some(start), Edge::End) => Ok(start + DAY_MS - 1),
      (None, _) => Err(misread(text, field)),
    };
  }

  DateTime::parse_from_rfc3339(text)
    .map(|time| time.timestamp_millis())
    .map_err(|_| misread(text, field))
}

fn misread(text: &str, field: &str) -> Answer {
  Answer::failure(format!(
    "`{field}` is {text:?}, neither a day `YYYY-MM-DD` nor an RFC 3339 time with its offset, such as 2026-12-01 or 2026-12-01T00:00:00+09:00"
  ))
}

// The arguments as the entry takes them, or a failed call saying why they do not fit; a call handed none reads as
// one handed an empty object.
fn read<T: DeserializeOwned>(arguments: Value) -> Result<T, Answer> {
  let arguments = if arguments.is_null() { json!({}) } else { arguments };

  serde_json::from_value(arguments)
    .map_err(|why| Answer::failure(format!("the arguments are not the shape this tool takes: {why}")))
}

// The step past a refusal of the route an entry asks.
fn next(status: u16, _code: Option<&str>) -> &'static str {
  match status {
    400 => "Fix the argument the sentence names and call again.",
    401 => "Agency's server refused the tool's credential; tell the owner.",
    403 => "Agency's server refused this read; tell the owner.",
    _ => "Act on what the sentence says, or tell the owner.",
  }
}

fn now_ms() -> i64 {
  SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_millis() as i64)
}

pub async fn answer(handed: Handed) -> Result<Value, String> {
  tool_call::answer_calls(handed, call).await
}
