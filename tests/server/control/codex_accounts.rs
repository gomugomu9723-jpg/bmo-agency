//! Codex holds logins of its own, as Claude Code does (docs/cache-fallback.md, 「A provider that holds
//! logins」): as many accounts as the owner registers, each a home of its own; a road of one provider walks
//! that provider's accounts alone; a full window closes one account and the walk carries the run to the next;
//! a kind Codex does not take is refused; and a deployment that has registered none goes out on the login the
//! machine itself holds, as every run of it did before.

use agency_server::control::claude_account_changes::{BasePromptGiven, CredentialGiven, Owning, add_owned};
use agency_server::control::claude_accounts::{
  Credential, CredentialKind, Judging, accounts, any_registered, walk_for_user,
};
use agency_server::now_ms;
use cache_siren::{Slot, Window};

use crate::support::grounds::{SEED_OWNER, ground_on, seeded};
use crate::support::scratch::Scratch;

/// The model the walks' runs go out on.
const MODEL: &str = "gpt-5.6-sol";

const CODEX: &str = "codex";
const CLAUDE: &str = "claude-code";

/// A Codex account's home, signed in: the folder with the sign-in file the CLI writes there. What the file
/// holds is the program's own and nothing here reads it.
fn signed_in_home(root: &std::path::Path, name: &str) -> std::path::PathBuf {
  let home = root.join(name);

  std::fs::create_dir_all(&home).unwrap();
  std::fs::write(home.join("auth.json"), r#"{"tokens":{"access_token":"x"}}"#).unwrap();

  home
}

/// One Codex account of the test's person, added as the owner's own hand adds one.
async fn add_codex(
  db: &sea_orm::DatabaseConnection,
  name: &str,
  home: &std::path::Path,
) -> Result<String, agency_server::control::Refused> {
  add_owned(
    db,
    CODEX,
    name,
    &CredentialGiven {
      kind: Some(CredentialKind::Directory),
      path: Some(home.to_string_lossy().into_owned()),
      ..Default::default()
    },
    BasePromptGiven::Keep,
    &Owning {
      owner_account: Some(SEED_OWNER),
      ..Default::default()
    },
  )
  .await
}

// As many Codex accounts as the owner registers stand side by side with the Claude ones, each known by its own
// provider: the walk of one road's provider offers that provider's accounts alone, in the owner's order.
#[tokio::test]
async fn codex_accounts_are_registered_without_limit_and_walked_apart_from_the_claude_ones() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = seeded(scratch.db(), home.path()).await;
  let dir = tempfile::tempdir().unwrap();
  let judging = Judging::of(&ground);

  assert!(
    !any_registered(scratch.db(), CODEX).await.unwrap(),
    "a fresh store holds no Codex account"
  );

  // Five, and nothing in the account layer counts to five: a sixth goes in beside them.
  let mut ids = Vec::new();

  for at in 1..=6 {
    let name = format!("codex-{at:02}");

    ids.push(add_codex(scratch.db(), &name, &signed_in_home(dir.path(), &name)).await.unwrap());
  }

  assert!(any_registered(scratch.db(), CODEX).await.unwrap());

  let walked: Vec<String> = walk_for_user(judging, CODEX, Some(SEED_OWNER), Some(MODEL))
    .await
    .unwrap()
    .into_iter()
    .map(|account| account.id)
    .collect();

  assert_eq!(walked, ids, "every Codex account the owner registered, in the order they were added");

  // The Claude walk is its own: the seeded Claude login, and no Codex account among them.
  let claude: Vec<String> = walk_for_user(judging, CLAUDE, Some(SEED_OWNER), None)
    .await
    .unwrap()
    .into_iter()
    .map(|account| account.id)
    .collect();

  assert!(!claude.is_empty(), "the seeded Claude login still answers its own road");
  assert!(
    claude.iter().all(|id| !ids.contains(id)),
    "no Codex account is offered to a Claude road: {claude:?}"
  );

  // And each account is known by the provider whose logins it is one of.
  let held = accounts(scratch.db()).await.unwrap();

  for id in &ids {
    let account = held.iter().find(|one| one.id == *id).unwrap();

    assert_eq!(account.provider, CODEX);
    assert_eq!(
      account.home_variable(),
      "CODEX_HOME",
      "a run is handed its home in Codex's own variable"
    );
    assert_eq!(account.credential_file_name(), "auth.json");
    assert!(account.login_held(), "its sign-in stands in its own home");
  }
}

// A Codex account whose window is full is closed, and the walk carries the run to the next account that has
// room — the rotation the roads make, with nothing choosing or keeping an account (docs/cache-fallback.md,
// 「The accounts are registered, never walked」).
#[tokio::test]
async fn a_codex_account_whose_window_is_full_is_passed_over_for_the_next_with_room() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = seeded(scratch.db(), home.path()).await;
  let dir = tempfile::tempdir().unwrap();
  let now = now_ms() / 1000;
  let first = add_codex(scratch.db(), "codex-01", &signed_in_home(dir.path(), "one")).await.unwrap();
  let second = add_codex(scratch.db(), "codex-02", &signed_in_home(dir.path(), "two")).await.unwrap();
  let read = |account: String, used: f64| {
    let ground = &ground;

    async move {
      ground
        .windows
        .replace(
          Slot {
            mode: CODEX,
            account: &account,
          },
          &[Window {
            name: "codex:codex:primary".into(),
            utilization: used,
            resets_at: Some(now + 3_600),
            duration_minutes: Some(300),
            limit_name: None,
          }],
          now,
        )
        .await
        .unwrap();
    }
  };

  read(first.clone(), 0.5).await;
  read(second.clone(), 0.5).await;

  async fn walked(judging: Judging<'_>) -> Vec<String> {
    walk_for_user(judging, CODEX, Some(SEED_OWNER), Some(MODEL))
      .await
      .unwrap()
      .into_iter()
      .map(|account| account.id)
      .collect()
  }

  assert_eq!(
    walked(Judging::of(&ground)).await,
    [first.clone(), second.clone()],
    "both have room, so both are offered"
  );

  // The first is spent: it is closed until its window resets, and the second carries the work.
  read(first.clone(), 1.0).await;

  assert_eq!(
    walked(Judging::of(&ground)).await,
    std::slice::from_ref(&second),
    "the full account is passed over and the next one answers"
  );

  // One account's window says nothing about another's: the second filling closes the road for both.
  read(second.clone(), 1.0).await;

  assert!(walked(Judging::of(&ground)).await.is_empty(), "every account spent leaves none open");
}

// Each provider answers which kinds of credential its own program takes: Codex takes a home holding its
// sign-in and nothing else, since agency holds no key of OpenAI's.
#[tokio::test]
async fn codex_takes_a_directory_account_alone_and_refuses_every_other_kind() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let _ground = ground_on(scratch.db().clone(), home.path());
  let dir = tempfile::tempdir().unwrap();

  for kind in [CredentialKind::Token, CredentialKind::Endpoint, CredentialKind::ApiKey] {
    let refused = add_owned(
      scratch.db(),
      CODEX,
      &format!("codex-{}", kind.word()),
      &CredentialGiven {
        kind: Some(kind),
        path: Some(dir.path().to_string_lossy().into_owned()),
        endpoint: Some("https://example.invalid/v1".to_owned()),
        key_file: Some(dir.path().join("key").to_string_lossy().into_owned()),
        ..Default::default()
      },
      BasePromptGiven::Keep,
      &Owning {
        owner_account: Some(SEED_OWNER),
        ..Default::default()
      },
    )
    .await
    .expect_err("Codex takes no account of this kind");

    assert!(
      refused.error.contains("codex takes no"),
      "the refusal names the provider and the kind: {}",
      refused.error
    );
  }

  // The kind it does take goes in.
  assert!(add_codex(scratch.db(), "codex-01", &signed_in_home(dir.path(), "one")).await.is_ok());
}

// A provider holds no account of a provider that holds no logins, and none of one this build does not carry.
#[tokio::test]
async fn an_account_is_refused_for_a_provider_that_holds_no_logins() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let _ground = ground_on(scratch.db().clone(), home.path());
  let dir = tempfile::tempdir().unwrap();
  let add = |provider: &'static str| {
    let db = scratch.db().clone();
    let path = dir.path().to_string_lossy().into_owned();

    async move {
      add_owned(
        &db,
        provider,
        "spare",
        &CredentialGiven {
          kind: Some(CredentialKind::Directory),
          path: Some(path),
          ..Default::default()
        },
        BasePromptGiven::Keep,
        &Owning {
          owner_account: Some(SEED_OWNER),
          ..Default::default()
        },
      )
      .await
    }
  };

  assert!(add("deepseek").await.is_err(), "a road that goes out on a key holds no account");
  assert!(add("nowhere").await.is_err(), "a provider this build does not carry holds none");
}

// A Codex account carries its own everything: the credential it names is its own home, and two accounts never
// stand on one.
#[tokio::test]
async fn each_codex_account_names_a_home_of_its_own() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let _ground = ground_on(scratch.db().clone(), home.path());
  let dir = tempfile::tempdir().unwrap();
  let one = signed_in_home(dir.path(), "one");
  let two = signed_in_home(dir.path(), "two");

  add_codex(scratch.db(), "codex-01", &one).await.unwrap();
  add_codex(scratch.db(), "codex-02", &two).await.unwrap();

  let held = accounts(scratch.db()).await.unwrap();
  let homes: Vec<std::path::PathBuf> = held
    .iter()
    .filter(|account| account.provider == CODEX)
    .map(|account| match &account.credential {
      Credential::Directory { home } => home.clone(),
      other => panic!("a Codex account is a directory account, not {other:?}"),
    })
    .collect();

  assert_eq!(homes, [one, two]);
}

// A deployment that has registered no Codex account goes out on the login the machine itself holds, as every
// run of it did before one was added: its quota is the one slot that login's windows stand in, and the road
// names no account. Registering one puts the road on the accounts instead.
#[tokio::test]
async fn a_provider_with_no_account_registered_reads_the_machine_s_own_window() {
  use agency_server::order::quota;

  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = seeded(scratch.db(), home.path()).await;
  let dir = tempfile::tempdir().unwrap();
  let codex = harness_providers::provider(CODEX).unwrap();
  let now = now_ms() / 1000;
  let read = |account: &'static str, used: f64| {
    let ground = &ground;

    async move {
      ground
        .windows
        .replace(
          Slot {
            mode: CODEX,
            account,
          },
          &[Window {
            name: "codex:codex:primary".into(),
            utilization: used,
            resets_at: Some(now + 3_600),
            duration_minutes: Some(300),
            limit_name: None,
          }],
          now,
        )
        .await
        .unwrap();
    }
  };

  // The machine's own window, under the empty account, is what the road reads while no account is registered.
  read("", 0.25).await;

  let machine = quota(&ground, codex, Some(SEED_OWNER), Some(MODEL)).await;

  assert!(machine.has, "the machine's own login carries the road: {machine:?}");
  assert_eq!(machine.left, Some(0.75));
  assert_eq!(machine.account, None, "no account is named while none is registered");

  // Once an account is registered the road reads that account's window, not the machine's.
  let id = add_codex(scratch.db(), "codex-01", &signed_in_home(dir.path(), "one")).await.unwrap();

  read("", 0.25).await;

  let registered = quota(&ground, codex, Some(SEED_OWNER), Some(MODEL)).await;

  assert_eq!(
    registered.account.as_deref(),
    Some(id.as_str()),
    "the registered account carries the road: {registered:?}"
  );
}

// A full window a Codex turn met rests the login as its road is left, under that login's own name, so the
// next road of the row's list finds it closed and the work goes out on another account — the rotation a
// provider whose run carries one turn on one login makes. Claude Code rests none there: its own walk rested
// the login it met the limit on inside the turn (docs/cache-fallback.md, 「A provider that holds logins」).
#[tokio::test]
async fn a_codex_login_that_met_a_limit_rests_as_its_road_is_left_and_the_next_account_answers() {
  use agency_server::road::{Road, leave};

  // What the Codex executable itself says when a window is spent (tests/server/job_run/claude/failure.rs).
  const SPENT: &str = "You've hit your usage limit.";

  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = seeded(scratch.db(), home.path()).await;
  let dir = tempfile::tempdir().unwrap();
  let first = add_codex(scratch.db(), "codex-01", &signed_in_home(dir.path(), "one")).await.unwrap();
  let second = add_codex(scratch.db(), "codex-02", &signed_in_home(dir.path(), "two")).await.unwrap();
  let road = |account: &str| Road {
    provider: CODEX.into(),
    model: MODEL.into(),
    account: Some(account.to_owned()),
  };
  let walked = |judging| async move {
    walk_for_user(judging, CODEX, Some(SEED_OWNER), Some(MODEL))
      .await
      .unwrap()
      .into_iter()
      .map(|account| account.id)
      .collect::<Vec<String>>()
  };

  assert_eq!(
    walked(Judging::of(&ground)).await,
    [first.clone(), second.clone()],
    "both logins stand before anything was met on either"
  );

  // A road of a provider that holds logins is never itself blocked: the failure is its login's.
  assert_eq!(leave(&ground, &road(&first), SPENT).await, None);

  assert_eq!(
    walked(Judging::of(&ground)).await,
    std::slice::from_ref(&second),
    "the login the limit was met on rests, and the next one carries the work"
  );

  let rests: i64 = scratch
    .count(
      r#"SELECT COUNT(*) FROM "settings" WHERE "key" = 'rest_until:' || $1"#,
      vec![first.clone().into()],
    )
    .await;

  assert_eq!(rests, 1, "the rest stands under the login's own name");

  // Claude Code's walk rests the login it met a limit on inside the turn, so its road leaves no rest here.
  assert_eq!(
    leave(
      &ground,
      &Road {
        provider: CLAUDE.into(),
        model: "claude-opus-5".into(),
        account: Some("default".into()),
      },
      SPENT,
    )
    .await,
    None
  );

  let claude: i64 = scratch
    .count(r#"SELECT COUNT(*) FROM "settings" WHERE "key" = 'rest_until:default'"#, vec![])
    .await;

  assert_eq!(claude, 0, "Claude Code's road rests no login as it is left");
}

// The last account of a provider whose runs never go out on the login the machine itself holds stays: every
// road of it needs an account to name. A provider whose runs do fall back there lets its last account go, and
// the accounts of one provider never count for another's (docs/cache-fallback.md, 「A provider that holds
// logins」).
#[tokio::test]
async fn the_last_account_is_held_for_the_provider_that_carries_no_run_without_one() {
  use agency_server::control::claude_account_changes::{remove, set_order, update};

  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let _ground = seeded(scratch.db(), home.path()).await;
  let dir = tempfile::tempdir().unwrap();
  let db = scratch.db();
  let codex = add_codex(db, "codex-01", &signed_in_home(dir.path(), "one")).await.unwrap();
  let seeded_claude = accounts(db)
    .await
    .unwrap()
    .into_iter()
    .find(|account| account.provider == CLAUDE)
    .expect("the fresh store holds the machine's own Claude login");

  // Registering Codex accounts does not make the one Claude login removable or switchable off.
  assert!(
    update(db, &seeded_claude.id, None, None, Some(false), BasePromptGiven::Keep)
      .await
      .is_err(),
    "the last Claude login that is on stays on, whatever stands under another provider"
  );
  assert!(remove(db, &seeded_claude.id).await.is_err(), "and the last one is not removed");

  // The order the owner saves is judged the same way, provider by provider: it may leave every Codex account
  // off, and never the one Claude login.
  let order = |codex_on: bool, claude_on: bool| {
    vec![(codex.clone(), codex_on), (seeded_claude.id.clone(), claude_on)]
  };

  assert!(set_order(db, &order(false, true)).await.is_ok());
  assert!(
    set_order(db, &order(true, false)).await.is_err(),
    "an order leaving no Claude login on is refused, whatever stands under another provider"
  );

  // Codex falls back to the login the machine itself holds, so its last account may go both ways.
  assert!(update(db, &codex, None, None, Some(false), BasePromptGiven::Keep).await.is_ok());
  assert!(remove(db, &codex).await.is_ok());

  assert!(
    !any_registered(db, CODEX).await.unwrap(),
    "with none registered the Codex road goes out on the machine's own login again"
  );
}

// A turn in a place of its own — a job's turn on a road other than Claude Code's, a role's session turn —
// goes out on the login its road named, so the run stands under that login's own home and its windows are
// kept under it. The road's own order is walked: the login it names first where that one is open, the next
// where it is spent, and the refusal where every login it names is closed, which no run of a registered
// provider falls back from. A provider that holds no logins of agency's offers none
// (docs/cache-fallback.md, 「A run goes out on one road's account」).
#[tokio::test]
async fn a_turn_in_a_place_of_its_own_goes_out_on_the_login_its_road_named() {
  use agency_server::lines::pieces::turn_login;

  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = seeded(scratch.db(), home.path()).await;
  let dir = tempfile::tempdir().unwrap();
  let now = now_ms() / 1000;
  let first = add_codex(scratch.db(), "codex-01", &signed_in_home(dir.path(), "one")).await.unwrap();
  let second = add_codex(scratch.db(), "codex-02", &signed_in_home(dir.path(), "two")).await.unwrap();
  let full = |account: String| {
    let ground = &ground;

    async move {
      ground
        .windows
        .replace(
          Slot {
            mode: CODEX,
            account: &account,
          },
          &[Window {
            name: "codex:codex:primary".into(),
            utilization: 1.0,
            resets_at: Some(now + 3_600),
            duration_minutes: Some(300),
            limit_name: None,
          }],
          now,
        )
        .await
        .unwrap();
    }
  };
  // The road names the second account first, so that is the one its turns go out on.
  let named = [second.clone(), first.clone()];
  let login = || turn_login(&ground, CODEX, "codex-seat", &named, MODEL, false);

  assert_eq!(
    login().await.unwrap().map(|account| account.id),
    Some(second.clone()),
    "the login its road names first carries the turn, whatever order they were registered in"
  );

  full(second.clone()).await;

  assert_eq!(
    login().await.unwrap().map(|account| account.id),
    Some(first.clone()),
    "its window full, the next login its road names carries the turn"
  );

  full(first.clone()).await;

  assert!(
    login().await.is_err(),
    "with every login its road names closed the turn is refused, never sent to the machine's own login"
  );

  assert!(
    turn_login(&ground, "deepseek", "codex-seat", &[], MODEL, false)
      .await
      .unwrap()
      .is_none(),
    "a provider that holds no logins of agency's offers none"
  );
  assert!(
    turn_login(&ground, CLAUDE, "codex-seat", &[], MODEL, false).await.unwrap().is_none(),
    "and a provider whose run walks its own accounts inside the turn is handed them there"
  );
}

// An account registered before its sign-in stands carries nothing, so it takes the login the machine itself
// holds away from no road: the roads of a provider whose runs fall back there go out on that login until one
// of its accounts is on and signed in, and so the owner registers them one at a time without closing
// anything (docs/cache-fallback.md, 「A provider that holds logins」).
#[tokio::test]
async fn an_account_registered_before_its_sign_in_leaves_the_road_on_the_machines_own_login() {
  use agency_server::control::claude_account_changes::update;

  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let _ground = seeded(scratch.db(), home.path()).await;
  let dir = tempfile::tempdir().unwrap();
  let db = scratch.db();
  let bare = dir.path().join("codex-01");

  std::fs::create_dir_all(&bare).unwrap();

  let id = add_codex(db, "codex-01", &bare).await.unwrap();

  assert!(
    !any_registered(db, CODEX).await.unwrap(),
    "a home with no sign-in in it holds no login for a road to go out on"
  );

  // The sign-in written where that account's own home names it.
  std::fs::write(bare.join("auth.json"), r#"{"tokens":{"access_token":"x"}}"#).unwrap();

  assert!(any_registered(db, CODEX).await.unwrap(), "signed in, it carries the provider's roads");

  update(db, &id, None, None, Some(false), BasePromptGiven::Keep).await.unwrap();

  assert!(
    !any_registered(db, CODEX).await.unwrap(),
    "turned off it carries nothing again, and the road goes back to the machine's own login"
  );
}

// The deployment's rest is read off Claude Code's own logins, since that rest is what closes Claude Code's
// route and no other: a Codex login with room left carries no run of Claude Code's, so it must not hold that
// route open while every Claude login rests (docs/api.md, 「The fallback」).
#[tokio::test]
async fn a_codex_login_with_room_left_does_not_hold_claude_code_s_route_open() {
  use agency_server::rest::rest_until;

  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = seeded(scratch.db(), home.path()).await;
  let dir = tempfile::tempdir().unwrap();
  let now = now_ms() / 1000;
  let resets_at = now + 3_600;
  let claude = accounts(scratch.db())
    .await
    .unwrap()
    .into_iter()
    .find(|account| account.provider == CLAUDE)
    .expect("the fresh store holds the machine's own Claude login");

  add_codex(scratch.db(), "codex-01", &signed_in_home(dir.path(), "one")).await.unwrap();

  assert_eq!(
    rest_until(Judging::of(&ground), now).await.unwrap(),
    None,
    "with its login open the deployment does not rest"
  );

  ground
    .windows
    .replace(
      Slot {
        mode: CLAUDE,
        account: &claude.id,
      },
      &[Window {
        name: "five_hour".into(),
        utilization: 1.0,
        resets_at: Some(resets_at),
        duration_minutes: Some(300),
        limit_name: None,
      }],
      now,
    )
    .await
    .unwrap();

  assert_eq!(
    rest_until(Judging::of(&ground), now).await.unwrap(),
    Some(resets_at),
    "every Claude login spent, the deployment rests, whatever room a Codex login still has"
  );
}
