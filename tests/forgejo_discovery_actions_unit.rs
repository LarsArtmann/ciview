//! Discovery leaves a Forgejo repository whose Actions unit is off out of the inventory: it can
//! hold no run, and every pass would ask the forge for its workflow directories and its runs. A
//! repository named in `repos` stays, whatever its units say.

mod common;

use app::ci::Config;
use app::dashboard::Dashboard;
use common::Upstream;
use serde_json::json;

fn repository(name: &str, actions: bool) -> String {
    format!(
        "{{\"archived\":false,\"default_branch\":\"main\",\"fork\":false,\"full_name\":\"acme/{name}\",\
         \"has_actions\":{actions},\"html_url\":\"http://forgejo.example.test/acme/{name}\",\"id\":1,\
         \"name\":\"{name}\",\"owner\":{{\"login\":\"acme\",\"username\":\"acme\"}}}}"
    )
}

fn config(selection: &str) -> Config {
    let text = format!(
        "[viewer]\nrefresh_interval = \"10m\"\nhistory_runs = 3\nhistory_pages = 2\nbranch = \"default\"\n\n\
         [[sources]]\nname = \"forge\"\nprovider = \"forgejo\"\nbase_url = \"http://forgejo.example.test\"\n{selection}\n"
    );
    Config::parse(&text).unwrap()
}

fn missing(path: String) -> serde_json::Value {
    json!({ "path": path, "status": 404, "body": "{\"message\":\"object does not exist\"}" })
}

fn directories(repository: &str) -> Vec<serde_json::Value> {
    [".forgejo/workflows", ".gitea/workflows", ".github/workflows"]
        .into_iter()
        .map(|directory| missing(format!("/api/v1/repos/{repository}/contents/{directory}")))
        .collect()
}

#[tokio::test]
async fn a_listed_repository_whose_actions_unit_is_off_is_left_out() {
    let upstream = Upstream::start().await;
    let dashboard = Dashboard::from_config(&config("users = [\"acme\"]\n"), &upstream.http(), &|_| None).unwrap();

    let mut routes = directories("acme/project");
    routes.insert(
        0,
        json!({
            "path": "/api/v1/users/acme/repos",
            "status": 200,
            "body": format!("[{}, {}]", repository("import", false), repository("project", true)),
        }),
    );
    routes.push(json!({ "path": "/api/v1/repos/acme/project/contents", "status": 200, "body": "[]" }));
    routes.push(json!({
        "path": "/api/v1/repos/acme/project/actions/runs",
        "status": 200,
        "body": "{\"workflow_runs\":[],\"total_count\":0}",
    }));
    upstream.set(&json!(routes));
    dashboard.refresh().await;

    let overview = dashboard.overview().unwrap();
    let source = &overview.sources[0];
    assert_eq!(source.repositories.len(), 1, "only the repository whose Actions unit is on");
    assert!(
        source.issues.len() == 1 && source.issues[0].kind == "no_observed_runs",
        "the repository left in reports that nothing ran: {:?}",
        source.issues
    );
    let asked = upstream.take();
    assert!(
        asked
            .iter()
            .any(|request| request["path"] == "/api/v1/repos/acme/project/actions/runs"),
        "the repository whose unit is on was read: {asked:?}"
    );
    assert!(
        !asked.iter().any(|request| request["path"]
            .as_str()
            .is_some_and(|path| path.starts_with("/api/v1/repos/acme/import"))),
        "the repository whose unit is off was never asked: {asked:?}"
    );
}

#[tokio::test]
async fn a_repository_named_in_repos_stays_without_its_actions_unit() {
    let upstream = Upstream::start().await;
    let dashboard = Dashboard::from_config(&config("repos = [\"acme/import\"]\n"), &upstream.http(), &|_| None).unwrap();

    let mut routes = vec![json!({
        "path": "/api/v1/repos/acme/import",
        "status": 200,
        "body": repository("import", false),
    })];
    routes.extend(directories("acme/import"));
    routes.push(json!({ "path": "/api/v1/repos/acme/import/contents", "status": 200, "body": "[]" }));
    routes.push(json!({
        "path": "/api/v1/repos/acme/import/actions/runs",
        "status": 404,
        "body": "{\"message\":\"workflow run not found\"}",
    }));
    upstream.set(&json!(routes));
    dashboard.refresh().await;

    let overview = dashboard.overview().unwrap();
    let source = &overview.sources[0];
    assert_eq!(source.repositories.len(), 1, "a repository named by hand is kept");
    assert!(source.issues.is_empty(), "{:?}", source.issues);
}
