//! A job's logins (docs/cache-fallback.md, 「A run goes out on one road's account」, 「A job keeps its login」): a
//! provider whose run carries one turn on one login walks that login alone, a job that left it goes on on the next
//! open login of the same provider and only once none is left does the provider close to it; and a job's turn walks
//! the Claude login its session was opened on first while that login is open.

use std::collections::BTreeMap;
use std::os::unix::fs::PermissionsExt;

use agency_server::control::claude_account_changes::{BasePromptGiven, CredentialGiven, Owning, add_owned};
use agency_server::control::claude_accounts::{Account, Carrying, CredentialKind};
use agency_server::job_run::claude::failure::Failure;
use agency_server::job_run::claude::renewal::Renewing;
use agency_server::job_run::claude::walk::{Attempt, Walking, on_accounts};
use agency_server::order::Entry;
use agency_server::road::{Answer, Closed, Resolution, Road, Step, for_job};

use crate::support::grounds::{SEED_OWNER, seeded, seeded_with, signed_in};
use crate::support::scratch::Scratch;

const CODEX_MODEL: &str = "gpt-5.6-sol";
const CLAUDE_MODEL: &str = "claude-opus-5-5";

fn owner() -> agency_server::role_agents::Taker {
  agency_server::role_agents::Taker::of_account(Some(SEED_OWNER.to_string()))
}

fn codex_entry(account: Option<&str>) -> Entry {
  Entry {
    provider: "codex".to_owned(),
    account: account.map(str::to_owned),
    model: CODEX_MODEL.to_owned(),
    effort: None,
    thinking: None,
    thinking_budget: None,
    answer_tokens: None,
    advisor: None,
    subagent_model: None,
  }
}

fn codex_step(entry: Entry, answer: Answer) -> Step {
  Step {
    provider: "codex".to_owned(),
    entry,
    answer,
  }
}

fn on_codex(account: Option<&str>) -> Answer {
  Answer::Can(Road {
    provider: "codex".to_owned(),
    model: CODEX_MODEL.to_owned(),
    account: account.map(str::to_owned),
  })
}

fn resolution(steps: Vec<Step>) -> Resolution {
  Resolution {
    row: "worker".to_owned(),
    supervisor: false,
    steps,
    fixed: false,
    chosen_by: None,
    no_road: None,
  }
}

#[test]
fn a_codex_run_walks_the_one_login_its_road_went_out_on() {
  // Two roads naming a Codex login each: the run carries its turn on the first alone, so a limit there leaves that
  // login and not the second.
  let named = resolution(vec![
    codex_step(codex_entry(Some("codex-1")), on_codex(Some("codex-1"))),
    codex_step(codex_entry(Some("codex-2")), on_codex(Some("codex-2"))),
  ]);

  assert_eq!(named.walked_accounts(), ["codex-1"]);

  // A road naming none goes out on the login its walk chose, and walks that one.
  let chosen = resolution(vec![codex_step(codex_entry(None), on_codex(Some("codex-2")))]);

  assert_eq!(chosen.walked_accounts(), ["codex-2"]);

  // A road on the machine's own login, no account registered, walks none: the provider is left whole.
  let machine = resolution(vec![codex_step(codex_entry(None), on_codex(None))]);

  assert!(machine.walked_accounts().is_empty());
}

// A ground whose machine holds the Codex program, with two Codex logins of the seeded owner, in their order, and the
// worker role's seats on Codex naming no login.
async fn codex_ground(
  scratch: &Scratch,
  home: &std::path::Path,
) -> (agency_server::places::Ground, Vec<String>) {
  let bin = home.join("bin");

  std::fs::create_dir_all(&bin).unwrap();
  std::fs::write(bin.join("codex"), "#!/bin/sh\nexit 0\n").unwrap();
  std::fs::set_permissions(bin.join("codex"), std::fs::Permissions::from_mode(0o700)).unwrap();

  let more = BTreeMap::from([("PATH".to_owned(), format!("{}:/usr/bin:/bin", bin.display()))]);
  let ground = seeded_with(scratch.db(), home, &more).await;
  let mut ids = vec![];

  for name in ["codex-first", "codex-second"] {
    let dir = home.join(name);

    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("auth.json"), r#"{"tokens":{"access_token":"test"}}"#).unwrap();

    let id = add_owned(
      scratch.db(),
      "codex",
      name,
      &CredentialGiven {
        kind: Some(CredentialKind::Directory),
        path: Some(dir.to_string_lossy().into_owned()),
        ..Default::default()
      },
      BasePromptGiven::Keep,
      &Owning {
        owner_account: Some(SEED_OWNER),
        ..Default::default()
      },
    )
    .await
    .unwrap();

    ids.push(id);
  }

  crate::support::rows::seats(scratch.db(), "worker", &[("codex", CODEX_MODEL)]).await;

  (ground, ids)
}

async fn job_on(ground: &agency_server::places::Ground, left: &[Closed]) -> Resolution {
  for_job(ground, None, None, None, left, None, Carrying::Own(SEED_OWNER), &owner())
    .await
    .unwrap()
}

fn left_on(account: &str) -> Closed {
  Closed {
    account: Some(account.to_owned()),
    ..Closed::plain("codex", "Codex login at its usage limit")
  }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_job_that_left_one_codex_login_goes_on_on_the_next_and_closes_codex_only_once_none_is_left() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (ground, ids) = codex_ground(&scratch, home.path()).await;
  let account =
    |walked: &Resolution| walked.road().map(|road| (road.provider.clone(), road.account.clone()));

  // The job goes out on the first login, and walks that one alone.
  let first = job_on(&ground, &[]).await;

  assert_eq!(account(&first), Some(("codex".to_owned(), Some(ids[0].clone()))), "{first:?}");
  assert_eq!(first.walked_accounts(), [ids[0].clone()]);

  // The turn on it stopped on its limit: the job goes on on the second login of the same road.
  let second = job_on(&ground, &[left_on(&ids[0])]).await;

  assert_eq!(account(&second), Some(("codex".to_owned(), Some(ids[1].clone()))), "{second:?}");
  assert_eq!(second.walked_accounts(), [ids[1].clone()]);

  // Both left: Codex cannot carry the job, for the reason the last was left.
  let none = job_on(&ground, &[left_on(&ids[0]), left_on(&ids[1])]).await;

  assert!(none.road().is_none(), "{none:?}");
  assert!(
    none.closed().iter().any(|closed| closed.provider == "codex"
      && closed.account.is_none()
      && closed.reason.contains("usage limit")),
    "{none:?}"
  );
}

// A Codex login's five-hour window read now at `used`, resetting in an hour.
async fn codex_used(ground: &agency_server::places::Ground, account: &str, used: f64) -> i64 {
  let now = agency_server::now_ms() / 1000;

  ground
    .windows
    .replace(
      usage_windows::Slot {
        mode: "codex",
        account,
      },
      &[usage_windows::Window {
        name: "codex:primary".into(),
        utilization: used,
        resets_at: Some(now + 3_600),
        duration_minutes: Some(300),
        limit_name: None,
      }],
      now,
    )
    .await
    .unwrap();

  now
}

// What a provider has left is read over the logins it is handed alone, in their order: the road judgement hands it
// the logins a job has not left, so a login the job left lends no room to the rest and is never the one chosen.
#[tokio::test(flavor = "multi_thread")]
async fn what_codex_has_left_is_read_over_the_logins_it_is_handed_alone() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (ground, ids) = codex_ground(&scratch, home.path()).await;
  let logins: Vec<Account> = agency_server::control::claude_accounts::accounts(scratch.db())
    .await
    .unwrap()
    .into_iter()
    .filter(|account| account.provider == "codex")
    .collect();
  let (first, second) = (
    logins.iter().find(|one| one.id == ids[0]).unwrap().clone(),
    logins.iter().find(|one| one.id == ids[1]).unwrap().clone(),
  );

  codex_used(&ground, &ids[0], 1.0).await;
  let now = codex_used(&ground, &ids[1], 0.4).await;

  // Both handed: the full first is passed over for the second, which has room.
  let both =
    agency_server::order::quota_over(&ground, "codex", &[first.clone(), second.clone()], now).await;

  assert!(both.has, "{both:?}");
  assert_eq!(both.account.as_deref(), Some(ids[1].as_str()));

  // The second left, the first alone is handed: nothing is left, until the first's window resets.
  let alone = agency_server::order::quota_over(&ground, "codex", std::slice::from_ref(&first), now).await;

  assert!(!alone.has, "{alone:?}");
  assert_eq!(alone.window.as_deref(), Some("codex:primary"));
  assert_eq!(alone.resets_at, Some(now + 3_600));

  // None handed has nothing left.
  assert!(!agency_server::order::quota_over(&ground, "codex", &[], now).await.has);
}

// A turn that records the logins it went out on and answers on the first, walking `first` first where it names one.
struct Recording {
  first: Option<&'static str>,
  tried: Vec<String>,
}

impl Renewing for Recording {}

impl Attempt<String> for Recording {
  async fn attempt(&mut self, account: Option<Account>) -> Result<String, Failure> {
    let id = account.map(|account| account.id).unwrap_or_default();

    self.tried.push(id.clone());
    Ok(id)
  }

  fn first(&self) -> Option<&str> {
    self.first
  }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_job_s_turn_walks_the_claude_login_its_session_was_opened_on_first_while_it_is_open() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = seeded(scratch.db(), home.path()).await;
  let second = home.path().join("second-login");

  signed_in(&second);
  scratch
    .run(
      r#"INSERT INTO "claude_accounts"
           ("id", "name", "place", "enabled", "credential_kind", "credential_path", "added_at", "owner_account")
         VALUES ('second', 'claude-02', 2, 1, 'directory', $1, 0, $2)"#,
      vec![second.to_string_lossy().into_owned().into(), SEED_OWNER.into()],
    )
    .await;

  let walk = |first: Option<&'static str>| {
    let ground = &ground;

    async move {
      let mut turn = Recording {
        first,
        tried: vec![],
      };
      let walking = Walking {
        ground,
        model: CLAUDE_MODEL,
        accounts: &[],
      };
      let answered = on_accounts(&walking, "bmo", Some(SEED_OWNER), &mut turn).await;

      (answered, turn.tried)
    }
  };

  // Walked in its own order, the seeded login comes first.
  assert_eq!(walk(None).await.0, Ok("default".to_owned()));

  // The job's session stands on the second: the turn goes out there.
  assert_eq!(walk(Some("second")).await, (Ok("second".to_owned()), vec!["second".to_owned()]));

  // A login the walk does not offer, closed or not the run's, adds nothing: the walk keeps its order.
  assert_eq!(walk(Some("nobody")).await.0, Ok("default".to_owned()));

  let until = (agency_server::now_ms() / 1000 + 3_600).to_string();

  scratch
    .run(
      r#"INSERT INTO "settings" ("key", "value") VALUES ('rest_until:second', $1)"#,
      vec![until.into()],
    )
    .await;

  // The second rests: the turn goes on on the next open login.
  assert_eq!(walk(Some("second")).await.0, Ok("default".to_owned()));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_job_s_session_login_is_read_off_the_session_its_row_keeps_on_that_provider() {
  let scratch = Scratch::new().await;
  let kept = serde_json::json!({
    "provider": "claude-code",
    "account": "second",
    "model": CLAUDE_MODEL,
    "session": "11111111-2222-3333-4444-555555555555",
  });

  scratch
    .run(
      r#"INSERT INTO "jobs" ("id", "item_id", "lease_id", "holder_name", "assignment_id", "worker_name", "state",
           "started_at", "prompt", "review_session")
         VALUES (7, 30, 1, 'runner', 1, 'worker-one', 'running', 1000, 'the work', $1),
                (8, 31, 2, 'runner', 2, 'worker-two', 'running', 1000, 'the work', NULL)"#,
      vec![kept.to_string().into()],
    )
    .await;

  let read = |job: i64, provider: &'static str| {
    let db = scratch.db().clone();

    async move { agency_server::job_facts::session_account(&db, job, provider).await.unwrap() }
  };

  assert_eq!(read(7, "claude-code").await.as_deref(), Some("second"));
  assert_eq!(read(7, "codex").await, None, "a session of another provider names no login of this one");
  assert_eq!(read(8, "claude-code").await, None, "a row keeping no session names none");
  assert_eq!(read(9, "claude-code").await, None, "no row names none");
}
