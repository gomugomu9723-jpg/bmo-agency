//! Codex: its executable and its login, the catalogue bundled with that executable, its windows and its
//! failures.

use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use harness_providers::codex::*;
use harness_providers::{Headline, Machine, PlaceCache, Provider, Window};

/// A machine holding a `codex` that prints `catalogue`, and a home signed in where `login` says.
fn machine_with(dir: &Path, catalogue: &str, login: bool) -> Machine {
  let program = dir.join("codex");

  // Written with the shell's own `printf`, since the machine's PATH is this directory alone.
  std::fs::write(
    &program,
    format!("#!/bin/sh\n[ \"$*\" = \"debug models --bundled\" ] || exit 2\nprintf '%s' '{catalogue}'\n"),
  )
  .unwrap();
  std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();

  if login {
    let home = dir.join(".codex");

    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(home.join("auth.json"), "{\"auth_mode\":\"chatgpt\"}\n").unwrap();
  }

  Machine::with_env(
    [
      ("PATH".to_owned(), dir.display().to_string()),
      ("HOME".to_owned(), dir.display().to_string()),
    ],
    dir,
  )
}

/// The account's primary and secondary windows, by length where the reading gave one and by name otherwise.
#[test]
fn the_headline_windows_are_the_primary_and_the_secondary() {
  let window = |name, duration_minutes| Window {
    name,
    duration_minutes,
  };

  assert_eq!(
    Codex
      .headline(&[window("codex:codex:primary", Some(300)), window("codex:codex:secondary", Some(10080)),]),
    Headline {
      session: Some(0),
      week: Some(1),
    }
  );
  assert_eq!(
    Codex.headline(&[window("codex:default:secondary", None), window("codex:default:primary", None)]),
    Headline {
      session: Some(1),
      week: Some(0),
    },
    "the legacy windows stand by name where no length was read"
  );
  assert_eq!(Codex.headline(&[]), Headline::default());
}

/// keeps visible chooser fields and leaves hidden compatibility slugs out
#[test]
fn keeps_visible_chooser_fields_and_leaves_hidden_compatibility_slugs_out() {
  let read = read_models(
    r#"{"models":[
      {"slug":"gpt-6-astra","display_name":"GPT-6-Astra","description":"Most capable","context_window":1050000,
       "default_reasoning_level":"low","supported_reasoning_levels":[{"effort":"low"},{"effort":"medium"},{"other":1}],"visibility":"list"},
      {"slug":"old-alias","visibility":"hide"},{"slug":""},{"display_name":"no slug"},{"slug":"bare"}]}"#,
  )
  .unwrap();

  assert_eq!(
    read,
    [
      Model {
        id: "gpt-6-astra".into(),
        name: "GPT-6-Astra".into(),
        description: "Most capable".into(),
        context_length: Some(1_050_000),
        default_reasoning_effort: "low".into(),
        supported_reasoning_efforts: vec!["low".into(), "medium".into()],
      },
      Model {
        id: "bare".into(),
        name: "bare".into(),
        description: String::new(),
        context_length: None,
        default_reasoning_effort: "medium".into(),
        supported_reasoning_efforts: vec![],
      },
    ]
  );
}

/// refuses an output with no catalogue rather than showing an empty lie
#[test]
fn refuses_an_output_with_no_catalogue_rather_than_showing_an_empty_lie() {
  assert_eq!(read_models("{}").unwrap_err(), "codex models: the CLI returned no model list");
}

#[test]
fn a_failure_names_the_last_error_reported_then_the_last_word_said() {
  assert_eq!(
    failure(
      "{\"type\":\"error\",\"message\":\"one\"}\n{\"type\":\"turn.failed\",\"error\":{\"message\":\"two\"}}",
      "x",
      Some(1)
    ),
    "two"
  );
  assert_eq!(failure("", "first\nlast\n\n", Some(1)), "last");
  assert_eq!(failure("", "", Some(3)), "exit 3");
}

#[tokio::test]
async fn the_catalogue_is_the_one_the_installed_executable_bundles() {
  let dir = tempfile::tempdir().unwrap();
  let machine = machine_with(
    dir.path(),
    r#"{"models":[{"slug":"gpt-5.6-sol","supported_reasoning_levels":[{"effort":"low"},{"effort":"max"}]},{"slug":"gpt-5.6-terra"}]}"#,
    true,
  );

  assert_eq!(models(&machine).await.unwrap()[0].id, "gpt-5.6-sol");

  let catalogue = Codex.catalogue(&machine, None).await.unwrap();
  let ids: Vec<&str> = catalogue["models"]
    .as_array()
    .unwrap()
    .iter()
    .filter_map(|one| one["id"].as_str())
    .collect();

  assert_eq!(ids, ["gpt-5.6-sol", "gpt-5.6-terra"]);

  let offered = Codex.offered(&machine, None, 0.0).await.unwrap();

  assert_eq!(offered.models[0].id, "gpt-5.6-sol");
  assert_eq!(
    offered.models[0].efforts,
    [Some("low".to_owned()), Some("max".to_owned())],
    "a model takes the efforts its own entry names"
  );
}

/// The executable answers first, and the login after it: a Codex installed but signed in to no account is
/// named apart, since a run sent there would fail mid-turn.
#[test]
fn the_executable_and_the_login_are_each_named_where_they_are_missing() {
  let dir = tempfile::tempdir().unwrap();
  let bare = Machine::with_env(
    [
      ("PATH".to_owned(), dir.path().display().to_string()),
      ("HOME".to_owned(), dir.path().display().to_string()),
    ],
    dir.path(),
  );

  assert_eq!(Codex.missing(&bare).unwrap().code, "codex-missing");

  let signed_out = machine_with(dir.path(), r#"{"models":[]}"#, false);

  assert_eq!(Codex.missing(&signed_out).unwrap().code, "codex-logged-out");

  std::fs::create_dir_all(dir.path().join(".codex")).unwrap();
  std::fs::write(dir.path().join(".codex").join("auth.json"), "").unwrap();

  assert_eq!(
    Codex.missing(&signed_out).unwrap().code,
    "codex-logged-out",
    "an empty login file holds no account"
  );

  let signed_in = machine_with(dir.path(), r#"{"models":[]}"#, true);

  assert_eq!(Codex.missing(&signed_in), None);
}

/// Its models are its own and its program is its own, so no member of the gateway serves it and a pin may
/// name one of its models (docs/providers.md).
#[test]
fn its_models_are_its_own_rather_than_the_gateways() {
  assert!(!Codex.models_on_gateway());
  assert!(Codex.pins_models());
  assert!(Codex.spends_by_last_request());
}

/// The lifetime a model is given, and the idle span after which its thread is warmed again.
#[test]
fn a_model_that_announces_a_lifetime_is_cached_and_warmed_by_it() {
  assert_eq!(Codex.cache_minutes("gpt-5.6-sol"), Some(30));
  assert_eq!(Codex.cache_minutes("gpt-5.5"), None);
  assert_eq!(
    Codex.place_cache("gpt-5.6-sol", None),
    Ok(PlaceCache {
      ttl_minutes: 30,
      idle_minutes: 20,
    })
  );
  assert!(Codex.place_cache("gpt-5.5", None).is_err());
}

/// The thread one event names, and what a watcher is shown of a line the program printed.
#[test]
fn the_thread_and_the_progress_are_read_out_of_the_programs_own_events() {
  let started = serde_json::json!({ "type": "thread.started", "thread_id": "t-1" });

  assert_eq!(Codex.session_of_event(&started), Some("t-1".to_owned()));
  assert_eq!(Codex.session_of_event(&serde_json::json!({ "type": "item.completed" })), None);

  assert_eq!(
    Codex.progress_of(r#"{"type":"item.completed","item":{"type":"agent_message","text":"done"}}"#),
    Some("done".to_owned())
  );
  assert_eq!(
    Codex.progress_of(r#"{"type":"item.completed","item":{"type":"command_execution","command":"ls"}}"#),
    Some("$ ls".to_owned())
  );
  assert_eq!(Codex.progress_of("not json"), None);
}

// A Codex run whose road turns thinking off goes out at `low`, as its row of the effort table says; otherwise a level
// the run chose reaches it where its model takes it, and the mapping's word stands (docs/provider-order.md, 「Effort
// and thinking」).
#[test]
fn a_codex_run_that_must_not_think_goes_out_at_low() {
  let levels = vec!["low".to_owned(), "medium".to_owned(), "high".to_owned()];

  assert_eq!(Codex.run_effort(Some("high"), Some(false), Some("medium"), &levels), Some("low".into()));
  assert_eq!(
    Codex.run_effort(Some("high"), Some(true), Some("medium"), &levels),
    Some("medium".into())
  );
  assert_eq!(Codex.run_effort(Some("high"), None, Some("max"), &levels), Some("high".into()));
  assert!(
    !Codex.run_thinks(None, "none", None),
    "`none` is the effort of a run that does not think"
  );
  assert!(Codex.run_thinks(None, "low", None));
}
