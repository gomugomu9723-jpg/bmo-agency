use std::collections::BTreeMap;

use agency_server::lines::codex::*;
use indexmap::IndexMap;
use serde_json::{Value, json};

#[test]
fn a_chat_allowed_all_it_shows_puts_every_gate_aside_and_a_line_with_no_tools_reads_only() {
  let chat = Shape::of_line("chat", "m", "high", true, "/w", None, None, "Bash,Read", "Bash,Read,mcp__bmo");

  assert!(chat.has_tools && chat.may_write && chat.bypass && !chat.worker);
  assert_eq!((chat.sandbox(), chat.reasoning.as_str()), ("danger-full-access", "high"));

  let gate = Shape::of_line("gate", "m", "high", false, "/w", None, None, "", "");

  assert!(!gate.has_tools && !gate.bypass);
  assert_eq!((gate.sandbox(), gate.reasoning.as_str()), ("read-only", "low"));
}

// A job's run reaches Codex as the worker line names it to a road that is not Claude Code's own: shown
// nothing and allowed `Bash` (`lines::role`). Read as any other line, that was a line shown no tools, and the
// run went out with no shell in a read-only sandbox. The worker's line is the worker's whatever it shows: the
// shell, writing and every gate aside, since a job runs commands, commits and calls the deployment.
#[test]
fn a_job_on_codex_is_given_the_shell_and_every_gate_aside_whatever_its_line_shows() {
  let env: BTreeMap<String, String> = [("PATH".to_owned(), "/bin".to_owned())].into_iter().collect();
  let system = Some(std::path::PathBuf::from("/prompts/worker.md"));
  let worker = Shape::of_line("worker", "m", "high", true, "/w", system, None, "", "Bash");

  assert!(worker.worker && worker.has_tools && worker.may_write && worker.bypass);
  assert_eq!(worker.sandbox(), "danger-full-access");

  let standing = resident_command_of(&worker, None, &env, None).unwrap().args;
  let rows = standing.join(" ");

  assert!(standing.contains(&"--dangerously-bypass-approvals-and-sandbox".to_owned()), "{rows}");
  assert!(!standing.contains(&"--sandbox".to_owned()), "{rows}");
  assert!(rows.contains("sandbox_mode=\"danger-full-access\""), "{rows}");
  assert!(rows.contains("features.shell_tool=true"), "{rows}");
  assert!(rows.contains("model_instructions_file=\"/prompts/worker.md\""), "{rows}");
  assert!(rows.contains("project_doc_fallback_filenames=[\"CLAUDE.md\"]"), "{rows}");
  assert!(!rows.contains("project_doc_max_bytes"), "a job reads its checkout's documents: {rows}");
}

#[test]
fn a_bearer_header_names_the_variable_its_token_is_read_from() {
  let headers: IndexMap<String, Value> =
    [("Authorization".to_owned(), json!("Bearer ${BMO_TOOL_TOKEN}"))].into_iter().collect();
  let literal: IndexMap<String, Value> =
    [("Authorization".to_owned(), json!("Bearer abc"))].into_iter().collect();

  assert_eq!(bearer_variable(&headers).as_deref(), Some("BMO_TOOL_TOKEN"));
  assert_eq!(bearer_variable(&literal), None);
}

#[test]
fn a_server_is_handed_the_place_and_the_runs_own_variables_by_name() {
  let env: BTreeMap<String, String> = [("BMO_TURN_CHAT", "1"), ("PATH", "/bin"), ("BMO_DATA_DIR", "/d")]
    .into_iter()
    .map(|(name, value)| (name.to_owned(), value.to_owned()))
    .collect();

  assert_eq!(forwarded_names(&env), vec!["BMO_AGENT_PLACE", "BMO_DATA_DIR", "BMO_TURN_CHAT"]);
}

#[test]
fn a_turn_is_the_requests_its_rollout_counted_since_it_began() {
  let sessions = tempfile::tempdir().unwrap();
  let day = sessions.path().join("2026").join("10");
  let count = |input: i64, cached: i64| {
    json!({ "type": "event_msg", "payload": { "type": "token_count", "info": { "last_token_usage": {
      "input_tokens": input, "cached_input_tokens": cached, "output_tokens": 3 } } } })
    .to_string()
  };
  let started = json!({ "type": "event_msg", "payload": { "type": "task_started" } }).to_string();

  std::fs::create_dir_all(&day).unwrap();
  std::fs::write(
    day.join("rollout-thread-9.jsonl"),
    [
      count(50, 0),
      started,
      count(1200, 1000),
      count(0, 0),
      count(1300, 1200),
      "{\"cut".to_owned(),
    ]
    .join("\n"),
  )
  .unwrap();

  let requests = turn_requests(sessions.path(), "thread-9").unwrap();

  assert_eq!(
    requests.iter().map(|one| (one.input_tokens, one.cache_read_tokens)).collect::<Vec<_>>(),
    vec![(200, 1000), (100, 1200)]
  );
  assert!(turn_requests(sessions.path(), "thread-8").is_none());
}

#[test]
fn only_a_missing_rollout_loses_the_thread() {
  assert!(lost_thread("Error: No rollout found for thread id 019a"));
  assert!(!lost_thread("You've hit your usage limit"));
}

// A run goes out on the login its road's walk chose, so one account's sign-in never answers for another's
// road (docs/cache-fallback.md, 「A provider that holds logins」). A program standing in a pane is told that
// login by its file, and the home it runs under is agency's own for it, which the door names as it stands
// the program; a run of `exec` stands under the login's home itself. A run naming no login is told none, and
// takes the machine's own home as every Codex run did before any account was registered.
#[test]
fn a_run_goes_out_on_the_login_its_road_chose() {
  use std::path::Path;

  let env: BTreeMap<String, String> = [("PATH".to_owned(), "/bin".to_owned())].into_iter().collect();
  let shape = Shape::of_line("chat", "gpt-5.6-sol", "high", true, "/w", None, None, "", "");
  let home = Path::new("/logins/codex-01");

  let named = resident_command_of(&shape, None, &env, Some(home)).unwrap();

  assert_eq!(named.login_file.as_deref(), Some(Path::new("/logins/codex-01/auth.json")));
  assert_eq!(
    named.env.get("CODEX_HOME"),
    None,
    "the pane's home is the door's to name, not the command's"
  );

  let unnamed = resident_command_of(&shape, None, &env, None).unwrap();

  assert_eq!(unnamed.login_file, None, "a run naming no login is told none");

  // A run of `exec` stands under the login's own home, and carried no home at all before.
  let worker = Shape::of_line("worker", "gpt-5.6-sol", "high", true, "/w", None, None, "", "");
  let run = exec_command_of(&worker, true, None, "say", &env, Some(home)).unwrap();

  assert_eq!(run.env.get("CODEX_HOME").map(String::as_str), Some("/logins/codex-01"));
  assert_eq!(
    exec_command_of(&worker, true, None, "say", &env, None).unwrap().env.get("CODEX_HOME"),
    None
  );
}

// Codex reads a switch from its own service for each of its features where a launch names none, so a run
// would hold one tool set today and another tomorrow. Every one agency pins is written on every launch:
// its app store and the plugins installed from it, each of which reaches a run as an MCP server of
// Codex's own, and its managed worktrees, which would take a job's work out of its checkout.
#[test]
fn every_launch_pins_codex_s_own_features_and_no_app_of_its_own_reaches_a_run() {
  use std::path::Path;

  let env: BTreeMap<String, String> = [("PATH".to_owned(), "/bin".to_owned())].into_iter().collect();
  let worker = Shape::of_line("worker", "m", "high", true, "/w", None, None, "Bash", "Bash");
  let gate = Shape::of_line("gate", "m", "high", false, "/w", None, None, "", "");
  let rows = |shape: &Shape| exec_command_of(shape, true, None, "say", &env, None).unwrap().args.join(" ");
  let worker_rows = rows(&worker);
  let gate_rows = rows(&gate);

  for name in [
    "apps",
    "plugins",
    "remote_plugin",
    "tui_workspace",
    "memories",
    "goals",
    "multi_agent",
    "multi_agent_v2",
    "sleep_tool",
    "image_generation",
  ] {
    assert!(worker_rows.contains(&format!("features.{name}=false")), "{name}: {worker_rows}");
    assert!(gate_rows.contains(&format!("features.{name}=false")), "{name}: {gate_rows}");
  }

  assert!(worker_rows.contains("features.shell_tool=true"));
  assert!(gate_rows.contains("features.shell_tool=false"));

  // A model's catalogue entry hands a run co-workers whatever its features say, and the question tool asks a
  // person nobody is: both are switched off on every line too.
  for rows in [&worker_rows, &gate_rows] {
    assert!(rows.contains("agents.enabled=false"), "{rows}");
    assert!(rows.contains("tools.experimental_request_user_input.enabled=false"), "{rows}");
    assert!(rows.contains("skills.bundled.enabled=false"), "{rows}");
  }

  // The program standing in a pane answers no review screen of its own, and the pinning stands there too.
  let standing = resident_command_of(&worker, None, &env, Some(Path::new("/logins/codex-01")))
    .unwrap()
    .args
    .join(" ");

  assert!(standing.contains("features.hooks=false"));
  assert!(standing.contains("features.plugins=false"));
  assert!(standing.contains("features.tui_workspace=false"));

  // The screen registers a task server of its own, whose tools open and message other tasks, unless its name
  // is already taken: a server switched off takes it.
  assert!(standing.contains("mcp_servers.codex_tui.enabled=false"), "{standing}");
  assert!(standing.contains("mcp_servers.codex_tui.command=\"true\""), "{standing}");
  assert!(!worker_rows.contains("codex_tui"), "a run of `exec` raises no screen: {worker_rows}");
}

// A job's shell is the one its program opens, so what the deployment hands a run has to stand in the
// program's own environment: `bmo job done` reads the job service's token out of the file named there.
// Only a turn's own variables are kept out, since the program stands across many turns. Codex's shell
// inherits the whole of it, the variables naming a token's file among them, whatever its default becomes.
#[test]
fn the_standing_program_keeps_what_a_jobs_shell_calls_the_deployment_with() {
  let env: BTreeMap<String, String> = [
    ("PATH", "/bin"),
    ("BMO_JOB_URL", "http://127.0.0.1:1"),
    ("BMO_JOB_TOKEN_FILE", "/secrets/BMO_JOB_TOKEN"),
    ("BMO_DATA_DIR", "/data"),
    ("BMO_RUN_NAME", "a-run"),
    ("BMO_TURN_CHAT", "1"),
  ]
  .into_iter()
  .map(|(name, value)| (name.to_owned(), value.to_owned()))
  .collect();
  let worker = Shape::of_line("worker", "m", "high", true, "/w", None, None, "Bash", "Bash");
  let standing = resident_command_of(&worker, None, &env, None).unwrap().env;

  assert_eq!(standing.get("BMO_JOB_TOKEN_FILE").map(String::as_str), Some("/secrets/BMO_JOB_TOKEN"));
  assert_eq!(standing.get("BMO_JOB_URL").map(String::as_str), Some("http://127.0.0.1:1"));
  assert_eq!(standing.get("BMO_DATA_DIR").map(String::as_str), Some("/data"));
  assert_eq!(standing.get("BMO_RUN_NAME"), None, "a turn's own variables are the place's");
  assert_eq!(standing.get("BMO_TURN_CHAT"), None);

  let rows = resident_command_of(&worker, None, &env, None).unwrap().args.join(" ");

  assert!(rows.contains("shell_environment_policy.inherit=\"all\""), "{rows}");
  assert!(rows.contains("shell_environment_policy.ignore_default_excludes=true"), "{rows}");
}
