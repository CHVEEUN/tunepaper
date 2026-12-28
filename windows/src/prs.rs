//! Reads open pull requests through GitHub CLI (gh). gh handles the sign-in token; this app never reads or stores it. Read only.
use serde_json::{json, Value};

#[cfg(windows)]
const QUERY: &str = "query { mine: search(query: \"is:open is:pr author:@me archived:false sort:updated-desc\", type: ISSUE, first: 20) { issueCount nodes { ...p } }
 review: search(query: \"is:open is:pr review-requested:@me archived:false sort:updated-desc\", type: ISSUE, first: 20) { issueCount nodes { ...p } } }
fragment p on PullRequest { title url number isDraft reviewDecision mergeable repository { name nameWithOwner }
 commits(last: 1) { nodes { commit { statusCheckRollup { state } } } } }";

/// Opens https addresses on github.com only.
pub fn is_link(s: &str) -> bool {
    s.strip_prefix("https://github.com/").is_some_and(|r| r.bytes().all(|b| b.is_ascii_graphic() && !b"\"'<>\\^`{|}".contains(&b)))
}
pub fn parse(data: &[u8]) -> Option<Value> {
    let o: Value = serde_json::from_slice(data).ok()?;
    let (mine, n) = list(&o["data"]["mine"])?;
    let (review, r) = list(&o["data"]["review"])?;
    Some(json!({"type": "prs", "state": "ok", "stale": false, "mine": mine, "mineCount": n, "review": review, "reviewCount": r}))
}
fn list(s: &Value) -> Option<(Vec<Value>, usize)> {
    let rows: Vec<Value> = s["nodes"].as_array()?.iter().filter_map(|n| {
        let (title, url, number) = (n["title"].as_str()?, n["url"].as_str()?, n["number"].as_i64()?);
        if !is_link(url) {
            return None;
        }
        let status = if n["isDraft"] == true { "prDraft" } else if n["mergeable"] == "CONFLICTING" { "prConflict" } else {
            match n["reviewDecision"].as_str() { Some("CHANGES_REQUESTED") => "prChanges", Some("APPROVED") => "prApproved", Some("REVIEW_REQUIRED") => "prWaiting", _ => "" }
        };
        let ci = match n["commits"]["nodes"][0]["commit"]["statusCheckRollup"]["state"].as_str() {
            Some("SUCCESS") => "ciOK", Some("FAILURE" | "ERROR") => "ciFail", Some("PENDING" | "EXPECTED") => "ciRun", _ => "ciNone",
        };
        Some(json!({"title": title.chars().take(300).collect::<String>(), "url": url, "number": number, "status": status, "ci": ci,
            "repo": n["repository"]["name"].as_str().unwrap_or(""), "full": n["repository"]["nameWithOwner"].as_str().unwrap_or("")}))
    }).collect();
    let n = rows.len().max(s["issueCount"].as_u64().unwrap_or(0) as usize);
    Some((rows, n))
}

#[cfg(windows)]
pub fn load() -> Value {
    use std::{io::Read, os::windows::process::CommandExt, process::{Command, Stdio}, time::{Duration, Instant}};
    let state = |s: &str| json!({"type": "prs", "state": s});
    let Some(gh) = find() else { return state("missing") };
    let child = Command::new(gh).args(["api", "graphql", "-f", &format!("query={QUERY}")])
        .env("GH_PROMPT_DISABLED", "1").env("GH_NO_UPDATE_NOTIFIER", "1").env("NO_COLOR", "1")
        .stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).creation_flags(0x0800_0000 /* no console window */).spawn();
    let Ok(mut c) = child else { return state("error") };
    let mut out = c.stdout.take().unwrap();
    let reader = std::thread::spawn(move || { let mut v = Vec::new(); out.read_to_end(&mut v).ok(); v });
    let begun = Instant::now();
    let code = loop {
        match c.try_wait() {
            Ok(Some(s)) => break s.code(),
            Ok(None) if begun.elapsed() < Duration::from_secs(20) => std::thread::sleep(Duration::from_millis(100)),
            _ => { c.kill().ok(); c.wait().ok(); break None }
        }
    };
    match code {
        Some(0) => reader.join().ok().and_then(|d| parse(&d)).unwrap_or_else(|| state("error")),
        Some(4) => state("login"),
        _ => state("error"),
    }
}
#[cfg(windows)]
fn find() -> Option<std::path::PathBuf> {
    let var = |v: &str, rest: &str| std::env::var_os(v).map(|p| std::path::Path::new(&p).join(rest));
    let known = [var("ProgramFiles", r"GitHub CLI\gh.exe"), var("LOCALAPPDATA", r"Microsoft\WinGet\Links\gh.exe"), var("LOCALAPPDATA", r"Programs\GitHub CLI\gh.exe"), var("USERPROFILE", r"scoop\shims\gh.exe")];
    let path = std::env::var_os("PATH").unwrap_or_default();
    let on_path: Vec<_> = std::env::split_paths(&path).filter(|p| p.is_absolute()).map(|p| p.join("gh.exe")).collect();
    known.into_iter().flatten().chain(on_path).find(|p| p.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_the_answer_and_drops_foreign_links() {
        let p = |url: &str| json!({"title": "Fix", "url": url, "number": 3, "isDraft": false, "reviewDecision": "APPROVED", "mergeable": "MERGEABLE",
            "repository": {"name": "r", "nameWithOwner": "o/r"}, "commits": {"nodes": [{"commit": {"statusCheckRollup": {"state": "FAILURE"}}}]}});
        let d = json!({"data": {"mine": {"issueCount": 30, "nodes": [p("https://github.com/o/r/pull/3"), p("https://evil.example/")]}, "review": {"issueCount": 0, "nodes": []}}});
        let v = parse(d.to_string().as_bytes()).unwrap();
        assert_eq!((v["mine"].as_array().unwrap().len(), v["mineCount"].as_u64()), (1, Some(30)));
        assert_eq!((v["mine"][0]["ci"].as_str(), v["mine"][0]["status"].as_str()), (Some("ciFail"), Some("prApproved")));
        assert!(parse(b"{}").is_none() && !is_link("https://github.com.evil.example/") && !is_link("https://github.com/a b"));
    }
}
