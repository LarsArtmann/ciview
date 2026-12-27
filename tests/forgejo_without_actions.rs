//! A Forgejo repository whose Actions unit is off answers 404 to its runs, on every pass. That
//! is an empty history, not a failed read: nothing is reported and the source keeps no issue.

mod common;

use app::ci::Config;
use app::dashboard::Dashboard;
use common::Upstream;
use serde_json::json;

const CONFIG: &str = "
[viewer]
refresh_interval = \"10m\"
history_runs = 3
history_pages = 2
branch = \"default\"

[[sources]]
name = \"forge\"
provider = \"forgejo\"
base_url = \"http://forgejo.example.test\"
repos = [\"acme/import\"]
";

fn routes() -> serde_json::Value {
    json!([
        {
            "path": "/api/v1/repos/acme/import",
            "status": 200,
            "body": "{\"archived\":false,\"default_branch\":\"main\",\"fork\":false,\"full_name\":\"acme/import\",\"html_url\":\"http://forgejo.example.test/acme/import\",\"id\":7,\"name\":\"import\",\"owner\":{\"login\":\"acme\"}}"
        },
        { "path": "/api/v1/repos/acme/import/contents/.forgejo/workflows", "status": 404, "body": "{\"message\":\"object does not exist\"}" },
        { "path": "/api/v1/repos/acme/import/contents/.gitea/workflows", "status": 404, "body": "{\"message\":\"object does not exist\"}" },
        { "path": "/api/v1/repos/acme/import/contents/.github/workflows", "status": 404, "body": "{\"message\":\"object does not exist\"}" },
        { "path": "/api/v1/repos/acme/import/contents", "status": 200, "body": "[]" },
        { "path": "/api/v1/repos/acme/import/actions/runs", "status": 404, "body": "{\"message\":\"workflow run not found\"}" }
    ])
}

#[tokio::test]
async fn a_repository_without_actions_is_an_empty_history() {
    let upstream = Upstream::start().await;
    let config = Config::parse(CONFIG).unwrap();
    let dashboard = Dashboard::from_config(&config, &upstream.http(), &|_| None).unwrap();

    upstream.set(&routes());
    dashboard.refresh().await;

    let overview = dashboard.overview().unwrap();
    let source = &overview.sources[0];
    assert_eq!(source.repositories.len(), 1);
    assert!(source.issues.is_empty(), "{:?}", source.issues);
    assert!(overview.workflows.is_empty(), "{:?}", overview.workflows);
    assert!(
        upstream.take().iter().any(|request| request["path"] == "/api/v1/repos/acme/import/actions/runs"),
        "the runs were asked for"
    );

    // A later pass reads the runs again and reaches the same verdict.
    upstream.set(&routes());
    dashboard.refresh().await;

    let overview = dashboard.overview().unwrap();
    assert!(overview.sources[0].issues.is_empty(), "{:?}", overview.sources[0].issues);
}
