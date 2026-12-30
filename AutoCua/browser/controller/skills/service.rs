//! The `skills` tool, the <skills> block and the <domain_knowledge> block,
//! both inside <persistent_memory>. Two different things:
//!
//! - skills (default_skills/browser/skills): listed by id with their size, loaded
//!   and removed again only when the agent asks (a run_script scrape loads the
//!   scraping skill when it opens scrape mode, and a 3D skill takes the place of
//!   the 3D skill of another site). A loaded skill's text stands ONCE in the
//!   history, where the provider caches it, never in the live message: under the
//!   call that loaded it (main_driver place_skills). The history itself keeps
//!   only the call's short result, so removing the skill drops its text, a
//!   compression never gets it, and a saved chat does not carry it;
//! - domain knowledge (default_skills/browser/domain_skill, tied to sites by
//!   skills.json: {"docs.google.com/spreadsheets": "google_sheets.md"}): no
//!   ids, no tool; it comes with the current tab's site and goes with it,
//!   on its own (`follow_url`).
//!
//! The state is the run's, not the history's: it survives scrape mode's
//! history retirement and a compression. A run that goes on from a history
//! takes its loaded skills from there (`resume`).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde_json::{json, Value};

use crate::browser::agent::main_driver::view::py_str_of;
use crate::browser::controller::service::{err, py_int_value, ActErr, ActResult};

/// The skill a scrape read needs, loaded as the mode opens (`load_named`).
pub const SCRAPING_SKILL: &str = "scraping.md";

struct Skill {
    name: String,
    path: PathBuf,
    /// About what its text costs, shown on the skill's line so it is known before a load.
    tokens: usize,
    /// The file's text while the skill is loaded, read once: the history it
    /// stands in must not change under the cache.
    text: Option<String>,
}

impl Skill {
    fn load(&mut self) {
        self.text = Some(std::fs::read_to_string(&self.path).unwrap_or_default().trim().to_string());
    }
}

struct Domain {
    name: String,
    path: PathBuf,
    /// The sites it belongs to: url prefixes without a scheme.
    sites: Vec<String>,
    /// The current tab is on one of its sites.
    on_site: bool,
}

static SKILLS: Mutex<Vec<Skill>> = Mutex::new(Vec::new());
static DOMAIN: Mutex<Vec<Domain>> = Mutex::new(Vec::new());

/// A run starts with the skill files of `dir` (in name order), none loaded,
/// and the domain knowledge `domain_dir`/skills.json names, none on.
pub fn new_run(dir: &Path, domain_dir: &Path) {
    let mut paths: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|x| x == "md"))
                .collect()
        })
        .unwrap_or_default();
    paths.sort();
    let skills = paths
        .into_iter()
        .map(|path| {
            let name = file_name(&path);
            let tokens = tokens(&std::fs::read_to_string(&path).unwrap_or_default());
            Skill { name, path, tokens, text: None }
        })
        .collect();
    if let Ok(mut s) = SKILLS.lock() {
        *s = skills;
    }
    // skills.json: site -> file. One file can serve several sites.
    let manifest: BTreeMap<String, String> = std::fs::read_to_string(domain_dir.join("skills.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    let mut by_file: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (site, file) in manifest {
        by_file.entry(file).or_default().push(bare(&site).to_string());
    }
    let domain = by_file
        .into_iter()
        .map(|(file, sites)| Domain { name: file.clone(), path: domain_dir.join(&file), sites, on_site: false })
        .filter(|d| d.path.is_file())
        .collect();
    if let Ok(mut d) = DOMAIN.lock() {
        *d = domain;
    }
}

fn file_name(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// A url without its scheme.
fn bare(url: &str) -> &str {
    url.trim().trim_start_matches("https://").trim_start_matches("http://")
}

/// The current tab's url: the domain knowledge of its site comes on, the
/// rest goes off. Called every step before the blocks are rendered.
pub fn follow_url(url: &str) {
    let url = bare(url);
    if let Ok(mut domain) = DOMAIN.lock() {
        for d in domain.iter_mut() {
            d.on_site = d.sites.iter().any(|site| on_site(url, site));
        }
    }
}

/// `url` (without its scheme) is on `site` when it starts with it, or with a
/// subdomain of it ("www.skyscanner.com/..." is on "skyscanner.com").
fn on_site(url: &str, site: &str) -> bool {
    if url.starts_with(site) {
        return true;
    }
    let host_end = url.find('/').unwrap_or(url.len());
    let (host, rest) = url.split_at(host_end);
    match site.split_once('/') {
        None => host.ends_with(&format!(".{site}")),
        Some((shost, spath)) => host.ends_with(&format!(".{shost}")) && rest.trim_start_matches('/').starts_with(spath),
    }
}

/// The `skills` tool: `kind` is "load" or "remove", `raw_id` the skill's [id].
/// The result names the file in `skill`: that is how its text finds its place
/// in the history (`loaded_by`), and how a run that goes on from that history
/// knows what is loaded (`resume`).
pub fn run(kind: &Value, raw_id: &Value) -> ActResult<Value> {
    let kind = if kind.is_null() { String::new() } else { py_str_of(kind).trim().to_lowercase() };
    if kind != "load" && kind != "remove" {
        return err("skills' `type` is \"load\" (its text comes into your history) or \"remove\" (its text leaves it)");
    }
    let id = match py_int_value(raw_id) {
        Ok(i) => i,
        Err(_) => return err(format!("'{}' is not a skill id", py_str_of(raw_id))),
    };
    let mut skills = SKILLS.lock().map_err(|_| ActErr::Msg("skills state poisoned".into()))?;
    if skills.is_empty() {
        return err("there are no skills to load");
    }
    let n = skills.len();
    let Some(at) = usize::try_from(id - 1).ok().filter(|at| *at < n) else {
        return err(format!("there is no skill [{id}] - <skills> lists [1] to [{n}]"));
    };
    let name = skills[at].name.clone();
    let mut result = json!({"status": "success", "tool": "skills", "type": kind, "id": id});
    let message = match (kind.as_str(), skills[at].text.is_some()) {
        // No `skill` here: the text stays where the first load put it.
        ("load", true) => format!("skill [{id}] {name} is already loaded: its text stands above, in your history"),
        ("load", false) => {
            let out = load(&mut skills, at);
            result["skill"] = json!(name);
            let mut message = format!("skill [{id}] {name} loaded ({})", size(skills[at].tokens));
            if !out.is_empty() {
                message += &format!(". One 3D skill at a time: {} removed", out.join(", "));
            }
            message
        }
        ("remove", false) => format!("skill [{id}] {name} is not loaded"),
        _ => {
            skills[at].text = None;
            result["skill"] = json!(name);
            format!("skill [{id}] {name} removed: its text has left your history")
        }
    };
    result["message"] = json!(message);
    Ok(result)
}

/// Loads the skill at `at`. A 3D skill takes the place of the 3D skill of
/// another site, its parts with it: the names of those, removed by this.
fn load(skills: &mut [Skill], at: usize) -> Vec<String> {
    skills[at].load();
    let Some(site) = site_3d(&skills[at].name).map(str::to_string) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for s in skills.iter_mut().filter(|s| s.text.is_some()) {
        if site_3d(&s.name).is_some_and(|other| other != site) {
            s.text = None;
            out.push(s.name.clone());
        }
    }
    out
}

/// The site a 3D skill is for: "Threejs" for "3d_Threejs.md" and for its parts,
/// "3d_Threejs_kits.md". None for every other skill.
fn site_3d(name: &str) -> Option<&str> {
    name.strip_prefix("3d_")?.split(['_', '.']).next()
}

/// Load the skill called `name`, if there is one and it is not loaded yet.
pub fn load_named(name: &str) {
    if let Ok(mut skills) = SKILLS.lock() {
        if let Some(at) = skills.iter().position(|s| s.name == name && s.text.is_none()) {
            load(&mut skills, at);
        }
    }
}

/// The loaded skills, each with its text as it stands in the history.
pub fn loaded() -> Vec<(String, String)> {
    let Ok(skills) = SKILLS.lock() else {
        return Vec::new();
    };
    skills
        .iter()
        .filter_map(|s| s.text.as_ref().map(|t| (s.name.clone(), format!("<skill name=\"{}\">\n{t}\n</skill>", s.name))))
        .collect()
}

/// About how many tokens of a request the loaded skills are.
pub fn loaded_tokens() -> usize {
    SKILLS.lock().map(|skills| skills.iter().filter(|s| s.text.is_some()).map(|s| s.tokens).sum()).unwrap_or(0)
}

/// The `skills` calls whose results stand in `content`, one result of the
/// history (or a batch's envelope), in order: (loaded or removed, the file).
fn calls_in(content: &str) -> Vec<(bool, String)> {
    if !content.contains("\"skills\"") {
        return Vec::new();
    }
    let Ok(result) = serde_json::from_str::<Value>(content) else {
        return Vec::new();
    };
    let batch = result.get("results").and_then(Value::as_array).cloned();
    let call = |r: &Value| {
        let field = |k: &str| r.get(k).and_then(Value::as_str);
        let name = field("skill").filter(|_| field("tool") == Some("skills"))?;
        Some((field("type") == Some("load"), name.to_string()))
    };
    batch.unwrap_or_else(|| vec![result]).iter().filter_map(call).collect()
}

/// The skills the calls in `content` loaded: their texts stand under it.
pub fn loaded_by(content: &str) -> Vec<String> {
    calls_in(content).into_iter().filter(|(loaded, _)| *loaded).map(|(_, name)| name).collect()
}

/// Before the names of the skills that were loaded when a stretch of the
/// history was compressed, on a line of that stretch's slot (view.rs
/// compression_slot): the calls that loaded them are gone with it.
const LOADED_LINE: &str = "skills loaded: ";

/// That line, None while nothing is loaded.
pub fn loaded_line() -> Option<String> {
    let names: Vec<String> = loaded().into_iter().map(|(name, _)| name).collect();
    (!names.is_empty()).then(|| format!("{LOADED_LINE}{}", names.join(", ")))
}

/// A run goes on from a history: what is loaded at its end is loaded again.
/// `results`: its tool results, in order.
pub fn resume<'a>(results: impl Iterator<Item = &'a str>) {
    let Ok(mut skills) = SKILLS.lock() else {
        return;
    };
    for content in results {
        let kept = content.lines().find_map(|l| l.strip_prefix(LOADED_LINE)).filter(|_| content.starts_with("<history_compressed"));
        let calls = match kept {
            Some(names) => names.split(", ").map(|n| (true, n.trim().to_string())).collect(),
            None => calls_in(content),
        };
        for (loads, name) in calls {
            let Some(at) = skills.iter().position(|s| s.name == name) else { continue };
            if loads {
                load(&mut skills, at);
            } else {
                skills[at].text = None;
            }
        }
    }
}

/// <skills>: one line per skill, [id] name (size), and whether it is loaded.
/// Empty when there are no skill files.
pub fn block() -> String {
    let Ok(skills) = SKILLS.lock() else {
        return String::new();
    };
    if skills.is_empty() {
        return String::new();
    }
    let line = |(i, s): (usize, &Skill)| {
        format!("[{}] {} ({}){}", i + 1, s.name, size(s.tokens), if s.text.is_some() { " - loaded" } else { "" })
    };
    let lines: Vec<String> = skills.iter().enumerate().map(line).collect();
    format!("<skills>\n{}\n</skills>", lines.join("\n"))
}

/// <domain_knowledge>: the files of the current tab's site, each named with
/// its site and given in full. Empty when the tab is on no known site.
pub fn domain_block() -> String {
    let Ok(domain) = DOMAIN.lock() else {
        return String::new();
    };
    let shown: Vec<String> = domain
        .iter()
        .filter(|d| d.on_site)
        .map(|d| {
            let content = std::fs::read_to_string(&d.path).unwrap_or_default();
            format!("{} - {}\n{}", d.name, d.sites.join(", "), content.trim())
        })
        .collect();
    if shown.is_empty() {
        String::new()
    } else {
        format!("<domain_knowledge>\n{}\n</domain_knowledge>", shown.join("\n\n"))
    }
}

/// About how many tokens a text is: four to five letters make one, every digit
/// and every sign is one of its own, so code costs twice what prose does.
fn tokens(text: &str) -> usize {
    let letters = text.chars().filter(|c| c.is_alphabetic()).count();
    let signs = text.chars().filter(|c| !c.is_alphabetic() && !c.is_whitespace()).count();
    letters * 2 / 9 + signs
}

fn size(tokens: usize) -> String {
    format!("{:.1}k tokens", tokens as f64 / 1000.0)
}
