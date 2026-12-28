//! The usage tools (docs/tools.md, 「The usage tools」): a session that is none of the owner's supervisors is refused
//! before agency is asked; `job_usage` asks `GET /jobs` with the filters the call names and totals the page, each
//! kind over the jobs that reported it; `usage` asks `GET /usage` over the span the call's dates name and totals the
//! groups; a misread date or a backward span is refused before agency is asked; a refusal is answered with agency's
//! status and code. The manifest is held to the tool, and each input schema to the type the tool reads.

use std::collections::BTreeSet;
use std::path::Path;

use axum::Json;
use axum::http::StatusCode;
use schemars::JsonSchema;
use serde_json::{Value, json};
use tool_call::Control;
use usage_tool::{CAPABILITY, ENTRIES, JobUsage, NAMESPACE, Usage, call_with, full_name};

use crate::support::tool_server::{Asked, owners, stand_in, text};

// 2026-12-15T00:00:00Z, the moment every call is made at.
const NOW: i64 = 1_797_292_800_000;

fn job(id: i64, tokens: i64, usage: Value) -> Value {
  json!({
    "id": id, "itemId": 49, "roleName": "coder", "agentName": "coder-01", "roomId": -100, "state": "done",
    "startedAt": 1, "endedAt": 2, "tokenCount": tokens, "usage": usage,
    "report": "the report", "prompt": "the prompt", "instruction": { "goal": "g" }, "roads": [],
  })
}

fn group(key: &str, tokens: i64, input: Option<i64>, cost: Option<f64>) -> Value {
  json!({
    "key": key, "tokens": tokens, "jobs": 2, "firstAt": 1, "lastAt": 2,
    "inputTokens": input, "outputTokens": input.map(|input| input / 2), "cacheReadTokens": null,
    "cacheWriteTokens": null, "unsplitJobs": 1, "unsplitTokens": 5, "contextTokens": null, "costUsd": cost,
  })
}

async fn agency(asked: Asked) -> Control {
  stand_in(asked, |method, path, query, _| match (method.as_str(), path) {
    ("GET", "/jobs") if query.contains("roomId=-404") => (
      StatusCode::BAD_REQUEST,
      Json(json!({ "code": "bad-request", "error": "the jobs are not narrowed by that" })),
    ),
    ("GET", "/jobs") => (
      StatusCode::OK,
      Json(json!({
        "items": [
          job(3, 100, json!({ "inputTokens": 60, "outputTokens": 30, "cacheReadTokens": null, "cacheWriteTokens": 10 })),
          job(2, 40, Value::Null),
          job(1, 50, json!({ "inputTokens": 20, "outputTokens": 25, "cacheReadTokens": null, "cacheWriteTokens": 5 })),
        ],
        "more": true,
      })),
    ),
    ("GET", "/usage") => (
      StatusCode::OK,
      Json(json!({
        "groups": [group("m-1", 300, Some(100), Some(0.1)), group("m-2", 200, None, Some(0.2)), group("", 10, Some(4), None)],
        "after": 0,
        "before": 0,
      })),
    ),
    _ => (StatusCode::NOT_FOUND, Json(json!({ "code": "not-found", "error": "no such route" }))),
  })
  .await
}

// The answer of a call that succeeded, read back as the JSON the tool wrote.
fn answered(answer: &tool_call::Answer) -> Value {
  let host: Value = serde_json::from_str(&text(answer)).unwrap();

  assert_ne!(host["isError"], json!(true), "{host}");
  serde_json::from_str(host["content"][0]["text"].as_str().unwrap()).unwrap()
}

// "only the owner's supervisors read the usage; every other session is refused before agency is asked"
#[tokio::test]
async fn a_session_without_the_usage_capability_is_refused_before_agency_is_asked() {
  let asked = Asked::default();
  let control = agency(asked.clone()).await;
  let unheld = tool_call::Session {
    capabilities: [CAPABILITY.to_owned()].into(),
    ..tool_call::Session::default()
  };

  for session in [owners(&["agents.manage"]), unheld] {
    for entry in ["job_usage", "usage"] {
      let refused = text(&call_with(&control, &session, &full_name(entry), json!({}), NOW).await);

      assert!(refused.contains("\"isError\":true") && refused.contains("ask the owner"), "{refused}");
    }
  }

  assert!(asked.lock().unwrap().is_empty(), "agency was not asked");
}

// "job_usage hands the route the filters the call names, keeps each job's own fields and totals the page, each kind
// over the jobs that reported it and null where none did"
#[tokio::test]
async fn job_usage_passes_the_filters_and_totals_each_kind_over_the_jobs_that_reported_it() {
  let asked = Asked::default();
  let control = agency(asked.clone()).await;
  let owner = owners(&[CAPABILITY]);
  let arguments = json!({ "room": -100, "item": 49, "limit": 3, "before": 9 });
  let page = answered(&call_with(&control, &owner, &full_name("job_usage"), arguments, NOW).await);

  assert_eq!(page["more"], json!(true));
  assert_eq!(page["jobs"].as_array().unwrap().len(), 3);
  assert_eq!(page["jobs"][0]["usage"]["inputTokens"], json!(60));
  for kept_out in ["report", "prompt", "instruction", "roads"] {
    assert!(page["jobs"][0].get(kept_out).is_none(), "{kept_out} is kept out: {page}");
  }
  assert_eq!(
    page["total"],
    json!({
      "jobs": 3, "tokenCount": 190, "inputTokens": 80, "outputTokens": 55, "cacheReadTokens": null,
      "cacheWriteTokens": 15,
    })
  );

  let bare = answered(&call_with(&control, &owner, &full_name("job_usage"), Value::Null, NOW).await);

  assert_eq!(bare["total"]["jobs"], json!(3));

  let asked = asked.lock().unwrap();

  assert_eq!((asked[0].0.as_str(), asked[0].1.as_str()), ("GET", "/jobs"));
  assert_eq!(asked[0].2, "roomId=-100&itemId=49&limit=3&before=9");
  assert_eq!(asked[1].2, "", "a call naming no filter narrows nothing");
  assert!(asked.iter().all(|asked| asked.4 == "Bearer control"), "{asked:?}");
}

// "usage reads a UTC day from its start or to its end, or an RFC 3339 time with its offset, as epoch milliseconds;
// thirty days to now where none is named; and totals the groups"
#[tokio::test]
async fn usage_turns_both_date_forms_into_the_span_s_milliseconds_and_totals_the_groups() {
  let asked = Asked::default();
  let control = agency(asked.clone()).await;
  let owner = owners(&[CAPABILITY]);
  let call = |arguments: Value| {
    let (control, owner) = (&control, &owner);

    async move { answered(&call_with(control, owner, &full_name("usage"), arguments, NOW).await) }
  };

  let days = call(json!({ "groupBy": "room", "from": "2026-12-01", "to": "2026-12-31" })).await;

  assert_eq!(
    days["total"],
    json!({
      "jobs": 6, "sends": null, "tokens": 510, "inputTokens": 104, "outputTokens": 52, "cacheReadTokens": null,
      "cacheWriteTokens": null, "unsplitJobs": 3, "unsplitTokens": 15, "costUsd": 0.3,
    })
  );
  assert_eq!(
    days["groups"].as_array().unwrap().len(),
    3,
    "the route's groups stand as it answered them"
  );

  call(json!({ "from": "2026-12-01T00:00:00+09:00", "to": "2026-12-15T00:00:00Z" })).await;
  call(json!({})).await;

  let asked = asked.lock().unwrap();
  let queries: Vec<&str> = asked.iter().map(|asked| asked.2.as_str()).collect();

  assert!(asked.iter().all(|asked| asked.1 == "/usage"), "{asked:?}");
  assert_eq!(
    queries,
    [
      "groupBy=room&after=1796083200000&before=1798761599999",
      "groupBy=model&after=1796050800000&before=1797292800000",
      "groupBy=model&after=1794700800000&before=1797292800000",
    ]
  );
}

// "a date that reads as neither form, a backward span and an unknown grouping are refused before agency is asked"
#[tokio::test]
async fn a_misread_date_or_a_backward_span_is_refused_before_agency_is_asked() {
  let asked = Asked::default();
  let control = agency(asked.clone()).await;
  let owner = owners(&[CAPABILITY]);

  for (arguments, says) in [
    (json!({ "from": "2026-13-01" }), "`from`"),
    (json!({ "to": "yesterday" }), "`to`"),
    (json!({ "from": "2026-12-01T00:00:00" }), "RFC 3339"),
    (json!({ "from": "2026-12-02", "to": "2026-12-01" }), "later than"),
    (json!({ "groupBy": "week" }), "not the shape"),
  ] {
    let refused = text(&call_with(&control, &owner, &full_name("usage"), arguments, NOW).await);

    assert!(refused.contains("\"isError\":true") && refused.contains(says), "{refused}");
  }

  assert!(asked.lock().unwrap().is_empty(), "agency was not asked");
}

// "a refusal of the route is answered with agency's status and code"
#[tokio::test]
async fn a_refusal_of_agency_is_answered_with_its_status_and_code() {
  let asked = Asked::default();
  let control = agency(asked.clone()).await;
  let owner = owners(&[CAPABILITY]);
  let refused =
    text(&call_with(&control, &owner, &full_name("job_usage"), json!({ "room": -404 }), NOW).await);

  assert!(refused.contains("\"isError\":true"), "{refused}");
  assert!(refused.contains("400") && refused.contains("bad-request"), "{refused}");

  let other = text(&call_with(&control, &owner, "bmo/usage", json!({}), NOW).await);

  assert!(other.contains("holds no entry bmo/usage"), "{other}");
}

// The property names a schema declares, and those it requires.
fn shape(schema: &Value) -> (BTreeSet<String>, BTreeSet<String>) {
  let names = |value: &Value| -> BTreeSet<String> {
    value.as_object().map(|object| object.keys().cloned().collect()).unwrap_or_default()
  };
  let required = schema["required"]
    .as_array()
    .into_iter()
    .flatten()
    .filter_map(|name| name.as_str().map(str::to_owned))
    .collect();

  (names(&schema["properties"]), required)
}

fn generated<T: JsonSchema>() -> Value {
  schemars::SchemaGenerator::default().into_root_schema_for::<T>().to_value()
}

#[test]
fn the_manifest_declares_each_entry_as_the_tool_answers_it_and_each_schema_is_its_type_s() {
  let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tools").join("usage");
  let manifest: toml::Value =
    toml::from_str(&std::fs::read_to_string(folder.join("tool.toml")).unwrap()).unwrap();
  let entries = manifest["entry"].as_array().unwrap();

  assert_eq!(entries.len(), ENTRIES.len());
  assert!(
    policy::person_nodes::PERSON_NODES
      .administrator_capabilities
      .iter()
      .any(|held| held == CAPABILITY),
    "the owner's supervisors' records hold the capability the entries declare"
  );

  for (declared, entry) in entries.iter().zip(ENTRIES) {
    assert_eq!(declared["namespace"].as_str(), Some(NAMESPACE));
    assert_eq!(declared["name"].as_str(), Some(entry.name));
    assert_eq!(declared["title"].as_str(), Some(entry.title));
    assert_eq!(declared["description"].as_str(), Some(entry.description));
    assert_eq!(declared["input"].as_str(), Some(entry.input));
    assert_eq!(declared["capabilities"].as_array().unwrap(), &[toml::Value::from(CAPABILITY)]);
    assert_eq!(declared["hints"]["read_only"].as_bool(), Some(true), "{}", entry.name);
  }

  let file = |name: &str| -> Value {
    serde_json::from_str(&std::fs::read_to_string(folder.join(name)).unwrap()).unwrap()
  };

  for (name, schema) in [("job_usage.json", generated::<JobUsage>()), ("usage.json", generated::<Usage>())]
  {
    let (properties, required) = shape(&file(name));
    let (typed, typed_required) = shape(&schema);

    assert_eq!(properties, typed, "{name} declares the properties its type reads");
    assert!(required.is_subset(&typed_required), "{name} requires only what its type requires");
    assert_eq!(file(name)["additionalProperties"], json!(false), "{name}");
  }

  let words: Vec<Value> = ["model", "agent", "repository", "user", "room", "round", "account", "supply"]
    .into_iter()
    .map(Value::from)
    .collect();

  assert_eq!(
    file("usage.json")["properties"]["groupBy"]["enum"],
    json!(words),
    "the route's own words"
  );
}
