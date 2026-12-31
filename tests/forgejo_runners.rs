//! The runners of a Forgejo instance: a `global:` scope reads the endpoint of the
//! administrators with the source's own client, and a runner the forge names active is a busy
//! one. The forge's state vocabulary (idle, active, offline) is mapped onto the overview's
//! contract of online and offline, which is what the page's reader validates, with busy
//! carrying whether a job is running. A refusal of the forge leaves the scope without runners
//! and says why, and a `global:` scope is refused on a source that cannot read instance runners.

mod common;

use app::ci::{Config, parse_runner_scope};
use app::dashboard::Dashboard;
use common::Upstream;
use serde_json::json;

fn runner(id: i64, name: &str, status: &str) -> serde_json::Value {
    json!({
        "id": id,
        "name": name,
        "status": status,
        "labels": ["native:host"],
        "version": "6.3.1",
    })
}

fn config(scope: &str, provider: &str) -> Config {
    let text = format!(
        "[viewer]\nrefresh_interval = \"10m\"\nhistory_runs = 3\nhistory_pages = 2\nbranch = \"default\"\n\n\
         [[sources]]\nname = \"forge\"\nprovider = \"{provider}\"\nbase_url = \"http://forgejo.example.test\"\nusers = [\"acme\"]\n\n\
         [[runners]]\nsource = \"forge\"\nscope = \"{scope}\"\n"
    );
    Config::parse(&text).unwrap()
}

#[tokio::test]
async fn a_global_scope_reads_the_instance_runners() {
    let target = parse_runner_scope("global:").expect("the instance scope parses");
    assert!(target.org.is_empty() && target.repo.is_empty());

    let upstream = Upstream::start().await;
    let dashboard = Dashboard::from_config(&config("global:", "forgejo"), &upstream.http(), &|_| None).unwrap();
    upstream.set(&json!([
        {
            "path": "/api/v1/admin/actions/runners",
            "status": 200,
            "body": format!(
                "[{},{},{}]",
                runner(1, "evo-x2", "idle"),
                runner(2, "broadwell", "active"),
                runner(3, "third", "offline")
            ),
        },
    ]));
    dashboard.refresh().await;

    let overview = dashboard.overview().unwrap();
    assert_eq!(overview.runners.len(), 1, "the one scope configured");
    let scope = &overview.runners[0];
    assert_eq!(scope.scope, "global:");
    assert_eq!(scope.state, "healthy", "{scope:?}");
    assert_eq!(scope.runners.len(), 3, "{scope:?}");

    let busy = &scope.runners[0];
    assert_eq!(busy.name, "broadwell");
    assert!(busy.busy, "a runner the forge names active is busy: {busy:?}");
    assert_eq!(busy.status, "online", "{busy:?}");
    assert_eq!(busy.id, "2");
    assert_eq!(busy.labels, ["native:host"]);
    assert_eq!(busy.version, "6.3.1");

    let idle = &scope.runners[1];
    assert_eq!(idle.name, "evo-x2");
    assert!(!idle.busy);
    assert_eq!(idle.status, "online", "idle of the forge reads online: {idle:?}");
    assert!(idle.os.is_empty(), "Forgejo sends no operating system");

    let offline = &scope.runners[2];
    assert_eq!(offline.status, "offline", "{offline:?}");
    assert!(!offline.busy);

    let asked = upstream.take();
    let call = asked
        .iter()
        .find(|request| request["path"] == "/api/v1/admin/actions/runners")
        .expect("the instance endpoint was asked");
    let query = call["query"].as_str().unwrap_or_default();
    assert!(query.contains("page=1"), "{call}");
}

#[tokio::test]
async fn a_refused_runner_list_leaves_the_scope_unavailable() {
    let upstream = Upstream::start().await;
    let dashboard = Dashboard::from_config(&config("global:", "forgejo"), &upstream.http(), &|_| None).unwrap();
    upstream.set(&json!([
        {
            "path": "/api/v1/admin/actions/runners",
            "status": 403,
            "body": "{\"message\":\"token does not have at least one of required scope(s): [read:admin]\"}",
        },
    ]));
    dashboard.refresh().await;

    let overview = dashboard.overview().unwrap();
    let scope = &overview.runners[0];
    assert_eq!(scope.state, "unavailable", "{scope:?}");
    assert_eq!(scope.kind, "permission", "{scope:?}");
    assert_eq!(scope.message, "The token cannot list runners for this scope");
    assert!(scope.runners.is_empty(), "{scope:?}");
}

#[test]
fn a_global_scope_needs_a_forgejo_source() {
    let text = "[viewer]\nhistory_runs = 3\nhistory_pages = 2\n\n\
         [[sources]]\nname = \"hub\"\nprovider = \"github\"\nbase_url = \"https://github.com\"\nusers = [\"acme\"]\n\n\
         [[runners]]\nsource = \"hub\"\nscope = \"global:\"\n";
    let refused = Config::parse(text).expect_err("GitHub reads no instance runners");
    assert!(refused.0.contains("global: needs a forgejo source"), "{refused}");

    let org = "[viewer]\nhistory_runs = 3\nhistory_pages = 2\n\n\
         [[sources]]\nname = \"hub\"\nprovider = \"github\"\nbase_url = \"https://github.com\"\nusers = [\"acme\"]\n\n\
         [[runners]]\nsource = \"hub\"\nscope = \"org:acme\"\n";
    assert!(
        Config::parse(org).is_ok(),
        "the org scope of a github source stays valid"
    );
}
