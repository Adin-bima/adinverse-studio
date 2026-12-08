use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

pub const STATE_FILE: &str = "state.json";
/// Most `seen` entries (all sessions together) kept on save.
pub const MAX_SEEN: usize = 500;
/// Cap on stored group sort entries (all sessions together).
pub const MAX_GROUP_SORT: usize = 500;
/// Cap on stored sidebar mode entries (one per session).
pub const MAX_SIDEBAR_MODE: usize = 200;
const MAX_COLOR: u8 = 7;

/// Bad entries are skipped; a value of the wrong shape gives an empty map.
fn lenient_colors<'de, D: serde::Deserializer<'de>>(d: D) -> Result<HashMap<String, u8>, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    Ok(v.as_object()
        .into_iter()
        .flatten()
        .filter_map(|(k, v)| {
            let n = u8::try_from(v.as_u64()?).ok().filter(|n| *n <= MAX_COLOR)?;
            Some((k.clone(), n))
        })
        .collect())
}

/// String values only; bad entries are skipped, a value of the wrong shape gives an empty map.
fn lenient_strings<'de, D: serde::Deserializer<'de>>(d: D) -> Result<HashMap<String, String>, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    Ok(v.as_object()
        .into_iter()
        .flatten()
        .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string())))
        .collect())
}

/// Only the value `"studio"` is kept; other entries are skipped, a value of the wrong shape gives an empty map.
fn lenient_sidebar_mode<'de, D: serde::Deserializer<'de>>(d: D) -> Result<HashMap<String, String>, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    Ok(v.as_object()
        .into_iter()
        .flatten()
        .filter(|(_, v)| v.as_str() == Some("studio"))
        .map(|(k, _)| (k.clone(), "studio".to_string()))
        .collect())
}

/// Per session, pane id to counter; bad sessions or entries are skipped.
fn lenient_seen<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<HashMap<String, HashMap<String, u64>>, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    Ok(v.as_object()
        .into_iter()
        .flatten()
        .filter_map(|(name, panes)| {
            let panes = panes
                .as_object()?
                .iter()
                .filter_map(|(id, n)| Some((id.clone(), n.as_u64()?)))
                .collect();
            Some((name.clone(), panes))
        })
        .collect())
}

/// Bad entries are skipped; a value that is not a list gives an empty list.
fn lenient_vec<'de, D, T>(d: D) -> Result<Vec<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::de::DeserializeOwned,
{
    let v = serde_json::Value::deserialize(d)?;
    Ok(v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|e| serde_json::from_value(e.clone()).ok())
        .collect())
}

/// Sidebar group sort modes other than the default "herdr" (spec point 29).
const GROUP_SORTS: &[&str] = &["name", "activity", "status"];

/// Per session, group key to a sort mode; unknown modes, "herdr" and bad shapes are skipped.
fn lenient_group_sort<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<HashMap<String, HashMap<String, String>>, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    Ok(v.as_object()
        .into_iter()
        .flatten()
        .filter_map(|(session, groups)| {
            let groups: HashMap<String, String> = groups
                .as_object()?
                .iter()
                .filter_map(|(k, m)| {
                    let m = m.as_str().filter(|m| GROUP_SORTS.contains(m))?;
                    Some((k.clone(), m.to_string()))
                })
                .collect();
            (!groups.is_empty()).then(|| (session.clone(), groups))
        })
        .collect())
}

/// Keeps at most `MAX_SEEN` entries: open and favorite sessions first, then by name.
fn prune_seen(p: &Persisted) -> HashMap<String, HashMap<String, u64>> {
    let total: usize = p.seen.values().map(HashMap::len).sum();
    if total <= MAX_SEEN {
        return p.seen.clone();
    }
    let preferred: Vec<&String> = p.open_tabs.iter().chain(p.favorite_sessions.iter().map(|f| &f.name)).collect();
    let mut names: Vec<&String> = p.seen.keys().collect();
    names.sort_by_key(|n| (!preferred.contains(n), n.as_str()));
    let mut out = HashMap::new();
    let mut left = MAX_SEEN;
    for name in names {
        if left == 0 {
            break;
        }
        let mut panes: Vec<(&String, &u64)> = p.seen[name].iter().collect();
        panes.sort();
        let keep: HashMap<String, u64> = panes.into_iter().take(left).map(|(k, v)| (k.clone(), *v)).collect();
        left -= keep.len();
        out.insert(name.clone(), keep);
    }
    out
}

/// Keeps at most `MAX_GROUP_SORT` entries: open and favorite sessions first, then by name.
fn prune_group_sort(p: &Persisted) -> HashMap<String, HashMap<String, String>> {
    let total: usize = p.group_sort.values().map(HashMap::len).sum();
    if total <= MAX_GROUP_SORT {
        return p.group_sort.clone();
    }
    let preferred: Vec<&String> = p.open_tabs.iter().chain(p.favorite_sessions.iter().map(|f| &f.name)).collect();
    let mut names: Vec<&String> = p.group_sort.keys().collect();
    names.sort_by_key(|n| (!preferred.contains(n), n.as_str()));
    let mut out = HashMap::new();
    let mut left = MAX_GROUP_SORT;
    for name in names {
        if left == 0 {
            break;
        }
        let mut groups: Vec<(&String, &String)> = p.group_sort[name].iter().collect();
        groups.sort();
        let keep: HashMap<String, String> =
            groups.into_iter().take(left).map(|(k, v)| (k.clone(), v.clone())).collect();
        left -= keep.len();
        out.insert(name.clone(), keep);
    }
    out
}

/// Keeps at most `MAX_SIDEBAR_MODE` entries: open and favorite sessions first, then by name.
fn prune_sidebar_mode(p: &Persisted) -> HashMap<String, String> {
    if p.sidebar_mode.len() <= MAX_SIDEBAR_MODE {
        return p.sidebar_mode.clone();
    }
    let preferred: Vec<&String> = p.open_tabs.iter().chain(p.favorite_sessions.iter().map(|f| &f.name)).collect();
    let mut names: Vec<&String> = p.sidebar_mode.keys().collect();
    names.sort_by_key(|n| (!preferred.contains(n), n.as_str()));
    names.into_iter().take(MAX_SIDEBAR_MODE).map(|n| (n.clone(), p.sidebar_mode[n].clone())).collect()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Persisted {
    pub open_tabs: Vec<String>,
    pub active: Option<String>,
    pub collapsed: HashMap<String, Vec<String>>,
    pub sidebar_width: u32,
    pub sidebar_open: bool,
    /// Key `repo:<repoKey>` or `ws:<session>:<workspaceId>`, value a palette index 0..=7.
    #[serde(deserialize_with = "lenient_colors")]
    pub colors: HashMap<String, u8>,
    /// Folder of each `ws:` color key; a color is dropped when the space id names another folder.
    #[serde(deserialize_with = "lenient_strings")]
    pub color_paths: HashMap<String, String>,
    #[serde(deserialize_with = "lenient_vec")]
    pub favorite_spaces: Vec<FavSpace>,
    #[serde(deserialize_with = "lenient_vec")]
    pub favorite_sessions: Vec<FavSession>,
    /// Session, then pane id, to the `state_change_seq` the user has seen.
    #[serde(deserialize_with = "lenient_seen")]
    pub seen: HashMap<String, HashMap<String, u64>>,
    #[serde(deserialize_with = "lenient_vec")]
    pub layouts: Vec<SavedLayout>,
    #[serde(deserialize_with = "lenient_bool")]
    pub mirrored: bool,
    #[serde(deserialize_with = "lenient_bool")]
    pub explorer_open: bool,
    #[serde(deserialize_with = "tree_width_de")]
    pub tree_width: u32,
    #[serde(deserialize_with = "viewer_width_de")]
    pub viewer_width: u32,
    #[serde(deserialize_with = "lenient_bool")]
    pub show_ignored: bool,
    /// Viewer split direction: "row" or "column".
    #[serde(deserialize_with = "viewer_split_de")]
    pub viewer_split: String,
    /// Share of the first viewer group, 0.2–0.8; `null` or junk becomes 0.5.
    #[serde(deserialize_with = "ratio_de")]
    pub viewer_ratio: f32,
    /// Mentions include the selected lines.
    #[serde(deserialize_with = "lenient_bool")]
    pub mention_include_lines: bool,
    /// Mention reference format: "path" or "at".
    #[serde(deserialize_with = "mention_format_de")]
    pub mention_format: String,
    /// Sidebar sort per session and group key ("" = "Space lain"); absent = herdr order.
    #[serde(deserialize_with = "lenient_group_sort")]
    pub group_sort: HashMap<String, HashMap<String, String>>,
    /// Sidebar mode per session; only `"studio"` is stored, absent = default.
    #[serde(deserialize_with = "lenient_sidebar_mode")]
    pub sidebar_mode: HashMap<String, String>,
    /// Terminal shrunk to a strip while a file is open in the viewer.
    #[serde(deserialize_with = "lenient_bool")]
    pub terminal_minimized: bool,
    /// File viewer collapsed so the terminal takes the full width.
    #[serde(deserialize_with = "lenient_bool")]
    pub viewer_hidden: bool,
    /// Whole-window zoom factor, 0.5–2.0.
    #[serde(deserialize_with = "zoom_de")]
    pub ui_zoom: f32,
    /// Viewer-area zoom factor, 0.5–2.0.
    #[serde(deserialize_with = "zoom_de")]
    pub viewer_zoom: f32,
    /// Linux WebKitGTK compatibility: "default", "no-dmabuf", "cpu" or "no-compositing".
    #[serde(deserialize_with = "render_mode_de")]
    pub render_mode: String,
    /// Terminal renderer: "auto", "webgl" or "dom".
    #[serde(deserialize_with = "terminal_renderer_de")]
    pub terminal_renderer: String,
    /// Linux WebKitGTK animated wheel scrolling; off by default because it feels like lag.
    #[serde(deserialize_with = "lenient_bool")]
    pub smooth_scroll: bool,
    /// Viewer editor: run the project's Prettier before each save.
    #[serde(deserialize_with = "lenient_bool")]
    pub format_on_save: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FavSpace {
    pub session: String,
    pub workspace_id: String,
    /// Last label seen, shown while the session is not open.
    #[serde(default)]
    pub label: String,
    /// Folder of the space when saved; herdr may reuse a workspace id after a restart.
    /// Missing in older entries (filled on the first match).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// The agent marked the work in this space done; until then the space is locked
    /// against close and worktree removal. Written only when true.
    #[serde(default, deserialize_with = "lenient_bool", skip_serializing_if = "std::ops::Not::not")]
    pub done: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FavSession {
    pub name: String,
    #[serde(default)]
    pub auto_open: bool,
}

/// A layout tree without pane ids.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedLayout {
    pub name: String,
    pub root: serde_json::Value,
}

impl Default for Persisted {
    fn default() -> Self {
        Persisted {
            open_tabs: Vec::new(),
            active: None,
            collapsed: HashMap::new(),
            sidebar_width: 250,
            sidebar_open: true,
            colors: HashMap::new(),
            color_paths: HashMap::new(),
            favorite_spaces: Vec::new(),
            favorite_sessions: Vec::new(),
            seen: HashMap::new(),
            layouts: Vec::new(),
            mirrored: false,
            explorer_open: false,
            tree_width: 260,
            viewer_width: 520,
            show_ignored: false,
            viewer_split: "row".into(),
            viewer_ratio: 0.5,
            mention_include_lines: false,
            mention_format: "path".into(),
            group_sort: HashMap::new(),
            sidebar_mode: HashMap::new(),
            terminal_minimized: false,
            viewer_hidden: false,
            ui_zoom: 1.0,
            viewer_zoom: 1.0,
            render_mode: "default".into(),
            terminal_renderer: "auto".into(),
            smooth_scroll: false,
            format_on_save: false,
        }
    }
}

/// `<path>.bad`: where a state file that cannot be parsed is kept.
pub fn bad_path(path: &Path) -> std::path::PathBuf {
    let mut p = path.as_os_str().to_owned();
    p.push(".bad");
    std::path::PathBuf::from(p)
}

/// Missing or unreadable file gives the defaults. A file that cannot be parsed
/// is copied to `<path>.bad` first, so the next save does not lose it for good.
pub fn load(path: &Path) -> Persisted {
    let Ok(text) = std::fs::read_to_string(path) else { return Persisted::default() };
    match serde_json::from_str(&text) {
        Ok(p) => Persisted::sanitized(p),
        Err(e) => {
            eprintln!("{}: {e}; copy kept as .bad", path.display());
            if let Err(e) = std::fs::write(bad_path(path), &text) {
                eprintln!("{}: {e}", bad_path(path).display());
            }
            Persisted::default()
        }
    }
}

pub fn clamp_ratio(r: f32) -> f32 {
    if r.is_finite() { r.clamp(0.2, 0.8) } else { 0.5 }
}

/// Zoom factor in 0.5–2.0; non-finite gives 1.0.
pub fn clamp_zoom(z: f32) -> f32 {
    if z.is_finite() { z.clamp(0.5, 2.0) } else { 1.0 }
}

fn zoom_de<'de, D: serde::Deserializer<'de>>(d: D) -> Result<f32, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    Ok(v.as_f64().map_or(1.0, |f| clamp_zoom(f as f32)))
}

fn ratio_de<'de, D: serde::Deserializer<'de>>(d: D) -> Result<f32, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    Ok(v.as_f64().map_or(0.5, |f| clamp_ratio(f as f32)))
}

/// A value of the wrong shape gives `false`.
fn lenient_bool<'de, D: serde::Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    Ok(serde_json::Value::deserialize(d)?.as_bool().unwrap_or(false))
}

fn width_or<'de, D: serde::Deserializer<'de>>(d: D, fallback: u32) -> Result<u32, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    Ok(v.as_u64().and_then(|n| u32::try_from(n).ok()).unwrap_or(fallback))
}

fn tree_width_de<'de, D: serde::Deserializer<'de>>(d: D) -> Result<u32, D::Error> {
    width_or(d, Persisted::default().tree_width)
}

fn viewer_width_de<'de, D: serde::Deserializer<'de>>(d: D) -> Result<u32, D::Error> {
    width_or(d, Persisted::default().viewer_width)
}

/// `value` when it is one of `allowed`, else the first of `allowed`.
fn one_of<'de, D: serde::Deserializer<'de>>(d: D, allowed: &[&str]) -> Result<String, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    let s = v.as_str().filter(|s| allowed.contains(s)).unwrap_or(allowed[0]);
    Ok(s.to_string())
}

fn viewer_split_de<'de, D: serde::Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    one_of(d, &["row", "column"])
}

fn mention_format_de<'de, D: serde::Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    one_of(d, &["path", "at"])
}

fn render_mode_de<'de, D: serde::Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    one_of(d, &["default", "no-dmabuf", "cpu", "no-compositing"])
}

fn terminal_renderer_de<'de, D: serde::Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    one_of(d, &["auto", "webgl", "dom"])
}

impl Persisted {
    fn sanitized(mut self) -> Self {
        self.viewer_ratio = clamp_ratio(self.viewer_ratio);
        self.ui_zoom = clamp_zoom(self.ui_zoom);
        self.viewer_zoom = clamp_zoom(self.viewer_zoom);
        self
    }
}

/// Sets only `renderMode` in the state file, keeping every other field as written (the tray
/// menu uses this so a pick survives a dead webview). A missing file is created; an
/// unreadable or non-object one is left alone.
pub fn set_render_mode(path: &Path, mode: &str) -> std::io::Result<()> {
    let mut root = match std::fs::read_to_string(path) {
        Ok(text) => match serde_json::from_str::<serde_json::Value>(&text) {
            Ok(serde_json::Value::Object(o)) => o,
            _ => return Err(std::io::Error::other("state file is not a JSON object")),
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => serde_json::Map::new(),
        Err(e) => return Err(e),
    };
    root.insert("renderMode".into(), mode.into());
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = std::path::PathBuf::from(tmp);
    let json = serde_json::to_vec_pretty(&serde_json::Value::Object(root)).map_err(std::io::Error::other)?;
    let mut f = std::fs::File::create(&tmp)?;
    std::io::Write::write_all(&mut f, &json)?;
    f.sync_all()?;
    drop(f);
    std::fs::rename(&tmp, path)
}

/// Writes `<path>.tmp` then renames it over `path`.
pub fn save(path: &Path, p: &Persisted) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = std::path::PathBuf::from(tmp);
    let pruned;
    let too_many_seen = p.seen.values().map(HashMap::len).sum::<usize>() > MAX_SEEN;
    let too_many_sorts = p.group_sort.values().map(HashMap::len).sum::<usize>() > MAX_GROUP_SORT;
    let too_many_modes = p.sidebar_mode.len() > MAX_SIDEBAR_MODE;
    let p = if too_many_seen || too_many_sorts || too_many_modes {
        pruned = Persisted {
            seen: prune_seen(p),
            group_sort: prune_group_sort(p),
            sidebar_mode: prune_sidebar_mode(p),
            ..p.clone()
        };
        &pruned
    } else {
        p
    };
    // A NaN would be written as null; keep the file valid.
    let json = serde_json::to_vec_pretty(&p.clone().sanitized()).map_err(std::io::Error::other)?;
    let mut f = std::fs::File::create(&tmp)?;
    std::io::Write::write_all(&mut f, &json)?;
    f.sync_all()?;
    drop(f);
    std::fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn persisted_terminal_minimized_defaults_false() {
        let p: Persisted = serde_json::from_str(r#"{"openTabs":["x"]}"#).unwrap();
        assert!(!p.terminal_minimized);
        let p: Persisted = serde_json::from_str(r#"{"terminalMinimized":true}"#).unwrap();
        assert!(p.terminal_minimized);
        let v = serde_json::to_value(&p).unwrap();
        assert_eq!(v["terminalMinimized"], true);
    }

    #[test]
    fn persisted_viewer_hidden_defaults_false_and_is_lenient() {
        let p: Persisted = serde_json::from_str(r#"{"openTabs":["x"]}"#).unwrap();
        assert!(!p.viewer_hidden);
        let p: Persisted = serde_json::from_str(r#"{"viewerHidden":true}"#).unwrap();
        assert!(p.viewer_hidden);
        let p: Persisted = serde_json::from_str(r#"{"viewerHidden":"x"}"#).unwrap();
        assert!(!p.viewer_hidden);
        assert_eq!(serde_json::to_value(&p).unwrap()["viewerHidden"], false);
    }

    #[test]
    fn zoom_is_lenient_and_clamped() {
        let p: Persisted = serde_json::from_str(r#"{"openTabs":[]}"#).unwrap();
        assert_eq!((p.ui_zoom, p.viewer_zoom), (1.0, 1.0));
        let p: Persisted = serde_json::from_str(r#"{"uiZoom":9,"viewerZoom":0.1}"#).unwrap();
        assert_eq!((p.ui_zoom, p.viewer_zoom), (2.0, 0.5));
        let p: Persisted = serde_json::from_str(r#"{"uiZoom":"big","viewerZoom":null}"#).unwrap();
        assert_eq!((p.ui_zoom, p.viewer_zoom), (1.0, 1.0));
        assert_eq!(clamp_zoom(f32::NAN), 1.0);
        assert_eq!(clamp_zoom(f32::INFINITY), 1.0);
        assert_eq!(serde_json::to_value(&p).unwrap()["uiZoom"], 1.0);
    }

    #[test]
    fn viewer_ratio_is_clamped_on_load_and_save() {
        assert_eq!(clamp_ratio(f32::NAN), 0.5);
        assert_eq!(clamp_ratio(f32::INFINITY), 0.5);
        assert_eq!(clamp_ratio(0.05), 0.2);
        assert_eq!(clamp_ratio(0.95), 0.8);
        assert_eq!(clamp_ratio(0.3), 0.3);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(STATE_FILE);
        std::fs::write(&path, r#"{"openTabs":["x"],"viewerRatio":null}"#).unwrap();
        let p = load(&path);
        assert_eq!((p.viewer_ratio, p.open_tabs.len()), (0.5, 1));
        std::fs::write(&path, r#"{"viewerRatio":3.0}"#).unwrap();
        assert_eq!(load(&path).viewer_ratio, 0.8);
        let p = Persisted { viewer_ratio: f32::NAN, ..Persisted::default() };
        save(&path, &p).unwrap();
        assert!(std::fs::read_to_string(&path).unwrap().contains("\"viewerRatio\": 0.5"));
    }

    #[test]
    fn persisted_roundtrip_and_corrupt_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sub").join(STATE_FILE);
        assert_eq!(load(&path), Persisted::default());
        let p = Persisted {
            open_tabs: vec!["a".into(), "b".into()],
            active: Some("b".into()),
            collapsed: HashMap::from([("a".into(), vec!["repo1".into()])]),
            sidebar_width: 300,
            sidebar_open: false,
            colors: HashMap::from([("repo:k".into(), 3), ("ws:s:w2".into(), 1)]),
            color_paths: HashMap::from([("ws:s:w2".into(), "/p".into())]),
            favorite_spaces: vec![FavSpace {
                session: "s".into(),
                workspace_id: "w1".into(),
                label: "L".into(),
                path: Some("/k".into()),
                done: false,
            }],
            favorite_sessions: vec![FavSession { name: "s".into(), auto_open: true }],
            seen: HashMap::from([("s".into(), HashMap::from([("w1:p1".into(), 7)]))]),
            layouts: vec![SavedLayout { name: "two".into(), root: serde_json::json!({"split": "right"}) }],
            mirrored: true,
            explorer_open: true,
            tree_width: 300,
            viewer_width: 600,
            show_ignored: true,
            viewer_split: "column".into(),
            viewer_ratio: 0.65,
            mention_include_lines: true,
            mention_format: "at".into(),
            group_sort: HashMap::from([("s".into(), HashMap::from([("".into(), "name".into())]))]),
            sidebar_mode: HashMap::from([("s".into(), "studio".into())]),
            terminal_minimized: true,
            viewer_hidden: true,
            ui_zoom: 1.25,
            viewer_zoom: 0.75,
            render_mode: "cpu".into(),
            terminal_renderer: "dom".into(),
            smooth_scroll: true,
            format_on_save: true,
        };
        save(&path, &p).unwrap();
        assert_eq!(load(&path), p);
        assert!(!path.with_extension("json.tmp").exists());
        std::fs::write(&path, "{oops").unwrap();
        assert_eq!(load(&path), Persisted::default());
        assert_eq!(std::fs::read_to_string(bad_path(&path)).unwrap(), "{oops", "bad file kept");
        save(&path, &p).unwrap();
        assert_eq!(std::fs::read_to_string(bad_path(&path)).unwrap(), "{oops", "save keeps .bad");
    }

    #[test]
    fn bad_entries_of_newer_fields_are_skipped() {
        let p: Persisted = serde_json::from_str(
            r#"{"sidebarWidth":300,
                "favoriteSessions":[{"name":"a","autoOpen":true},{"name":2},"x",{"name":"b"}],
                "layouts":[{"name":"two","root":{"split":"right"}},{"root":1},{"name":"one","root":null}],
                "seen":{"s":{"p1":3,"p2":"x","p3":-1},"t":[1],"u":{}}}"#,
        )
        .unwrap();
        assert_eq!(p.sidebar_width, 300);
        assert_eq!(
            p.favorite_sessions,
            vec![FavSession { name: "a".into(), auto_open: true }, FavSession { name: "b".into(), auto_open: false }]
        );
        assert_eq!(p.layouts.iter().map(|l| l.name.as_str()).collect::<Vec<_>>(), vec!["two", "one"]);
        assert_eq!(p.seen.get("s"), Some(&HashMap::from([("p1".into(), 3)])));
        assert!(!p.seen.contains_key("t"));
        assert_eq!(p.seen.get("u"), Some(&HashMap::new()));
        let p: Persisted = serde_json::from_str(r#"{"favoriteSessions":{},"layouts":"x","seen":[]}"#).unwrap();
        assert!(p.favorite_sessions.is_empty() && p.layouts.is_empty() && p.seen.is_empty());
    }

    #[test]
    fn persisted_is_camel_case_with_defaults() {
        let v = serde_json::to_value(Persisted::default()).unwrap();
        assert_eq!(v["sidebarWidth"], 250);
        assert_eq!(v["sidebarOpen"], true);
        assert!(v.get("openTabs").is_some());
        let p: Persisted = serde_json::from_str(r#"{"openTabs":["x"]}"#).unwrap();
        assert_eq!(p.open_tabs, vec!["x".to_string()]);
        assert_eq!(p.sidebar_width, 250);
        assert!(p.sidebar_open);
    }

    #[test]
    fn old_state_json_still_loads() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("state.json");
        std::fs::write(
            &p,
            r#"{"openTabs":["a"],"active":"a","collapsed":{"a":["r"]},"sidebarWidth":300,"sidebarOpen":false}"#,
        )
        .unwrap();
        let s = load(&p);
        assert_eq!(s.open_tabs, vec!["a"]);
        assert_eq!(s.sidebar_width, 300);
        assert!(s.favorite_spaces.is_empty());
        assert!(!s.mirrored);
        assert!(s.layouts.is_empty());
    }

    #[test]
    fn new_prefs_are_camel_case() {
        let mut p = Persisted::default();
        p.favorite_sessions.push(FavSession { name: "s".into(), auto_open: true });
        p.favorite_spaces.push(FavSpace { session: "s".into(), workspace_id: "w".into(), label: "L".into(), path: None, done: false });
        let v = serde_json::to_value(&p).unwrap();
        assert_eq!(v["favoriteSessions"][0]["autoOpen"], true);
        assert_eq!(v["favoriteSpaces"][0]["workspaceId"], "w");
        assert_eq!(v["mirrored"], false);
        assert!(v["colors"].is_object() && v["seen"].is_object() && v["layouts"].is_array());
    }

    #[test]
    fn bad_colors_and_favorite_spaces_entries_are_skipped() {
        let p: Persisted = serde_json::from_str(
            r#"{"openTabs":["a"],"sidebarWidth":300,
                "colors":{"repo:a":3,"repo:b":9,"repo:c":"x","ws:s:w1":0},
                "favoriteSpaces":[{"session":"s","workspaceId":"w1","label":"L"},{"session":1},{"session":"s","workspaceId":"w2"}]}"#,
        )
        .unwrap();
        assert_eq!(p.open_tabs, vec!["a"]);
        assert_eq!(p.sidebar_width, 300);
        assert_eq!(p.colors, HashMap::from([("repo:a".into(), 3), ("ws:s:w1".into(), 0)]));
        assert_eq!(p.favorite_spaces.len(), 2);
        assert_eq!(p.favorite_spaces[1].label, "");
        let p: Persisted = serde_json::from_str(r#"{"colors":[1],"favoriteSpaces":{"x":1},"sidebarWidth":301}"#).unwrap();
        assert!(p.colors.is_empty() && p.favorite_spaces.is_empty());
        assert_eq!(p.sidebar_width, 301);
    }

    #[test]
    fn fav_done_is_lenient_and_skipped_when_false() {
        let p: Persisted = serde_json::from_str(
            r#"{"favoriteSpaces":[{"session":"s","workspaceId":"w1","done":"x"},
                                  {"session":"s","workspaceId":"w2","done":true}]}"#,
        )
        .unwrap();
        assert!(!p.favorite_spaces[0].done);
        assert!(p.favorite_spaces[1].done);
        let v = serde_json::to_value(&p).unwrap();
        assert!(v["favoriteSpaces"][0].get("done").is_none(), "false is not written");
        assert_eq!(v["favoriteSpaces"][1]["done"], true);
    }

    #[test]
    fn favorite_path_and_color_paths_are_lenient() {
        let p: Persisted = serde_json::from_str(
            r#"{"favoriteSpaces":[{"session":"s","workspaceId":"w1","label":"L","path":"/k"},
                                  {"session":"s","workspaceId":"w2","label":"M"}],
                "colorPaths":{"ws:s:w1":"/k","ws:s:w2":3}}"#,
        )
        .unwrap();
        assert_eq!(p.favorite_spaces[0].path.as_deref(), Some("/k"));
        assert_eq!(p.favorite_spaces[1].path, None);
        assert_eq!(p.color_paths, HashMap::from([("ws:s:w1".into(), "/k".into())]));
        let v = serde_json::to_value(&p).unwrap();
        assert_eq!(v["favoriteSpaces"][0]["path"], "/k");
        assert!(v["favoriteSpaces"][1].get("path").is_none(), "no null for old entries");
        assert!(v["colorPaths"].is_object());
    }

    #[test]
    fn terminal_renderer_is_lenient() {
        assert_eq!(load_str("{}").terminal_renderer, "auto");
        assert_eq!(load_str(r#"{"terminalRenderer":"dom"}"#).terminal_renderer, "dom");
        assert_eq!(load_str(r#"{"terminalRenderer":"webgl"}"#).terminal_renderer, "webgl");
        assert_eq!(load_str(r#"{"terminalRenderer":"canvas"}"#).terminal_renderer, "auto");
        assert_eq!(load_str(r#"{"terminalRenderer":7}"#).terminal_renderer, "auto");
    }

    #[test]
    fn smooth_scroll_defaults_off_and_is_lenient() {
        assert!(!load_str("{}").smooth_scroll);
        assert!(load_str(r#"{"smoothScroll":true}"#).smooth_scroll);
        assert!(!load_str(r#"{"smoothScroll":"yes"}"#).smooth_scroll);
        assert!(!load_str(r#"{"smoothScroll":null}"#).smooth_scroll);
        assert!(!load_str("{}").format_on_save);
        assert!(load_str(r#"{"formatOnSave":true}"#).format_on_save);
    }

    fn load_str(s: &str) -> Persisted {
        serde_json::from_str(s).unwrap()
    }

    #[test]
    fn set_render_mode_keeps_other_fields() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(STATE_FILE);
        std::fs::write(&path, r#"{"sidebarWidth":311,"renderMode":"default","future":{"a":1}}"#).unwrap();
        set_render_mode(&path, "cpu").unwrap();
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!((v["renderMode"].as_str(), v["sidebarWidth"].as_u64()), (Some("cpu"), Some(311)));
        assert_eq!(v["future"]["a"], 1);
        assert_eq!(load(&path).render_mode, "cpu");
        // a missing file is created, a corrupt one is not touched
        let fresh = dir.path().join("new").join(STATE_FILE);
        set_render_mode(&fresh, "no-dmabuf").unwrap();
        assert_eq!(load(&fresh).render_mode, "no-dmabuf");
        let bad = dir.path().join("bad.json");
        std::fs::write(&bad, "{oops").unwrap();
        assert!(set_render_mode(&bad, "cpu").is_err());
        assert_eq!(std::fs::read_to_string(&bad).unwrap(), "{oops");
    }

    #[test]
    fn group_sort_is_pruned_on_save_keeping_open_sessions() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(STATE_FILE);
        let many = |n: usize| -> HashMap<String, String> {
            (0..n).map(|i| (format!("g{i}"), "name".to_string())).collect()
        };
        let mut p = Persisted::default();
        p.open_tabs = vec!["open".into()];
        p.group_sort.insert("open".into(), many(10));
        p.group_sort.insert("gone".into(), many(600));
        save(&path, &p).unwrap();
        let back = load(&path);
        let total: usize = back.group_sort.values().map(HashMap::len).sum();
        assert!(total <= MAX_GROUP_SORT, "{total}");
        assert_eq!(back.group_sort["open"].len(), 10);
        let small = Persisted { group_sort: HashMap::from([("x".into(), many(3))]), ..Persisted::default() };
        save(&path, &small).unwrap();
        assert_eq!(load(&path), small);
    }

    #[test]
    fn seen_is_pruned_on_save_keeping_open_and_favorite_sessions() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(STATE_FILE);
        let many = |prefix: &str, n: usize| -> HashMap<String, u64> {
            (0..n).map(|i| (format!("{prefix}:p{i}"), i as u64)).collect()
        };
        let mut p = Persisted::default();
        p.open_tabs = vec!["open".into()];
        p.favorite_sessions = vec![FavSession { name: "fav".into(), auto_open: false }];
        p.seen.insert("open".into(), many("o", 10));
        p.seen.insert("fav".into(), many("f", 10));
        p.seen.insert("gone".into(), many("g", 600));
        save(&path, &p).unwrap();
        let back = load(&path);
        let total: usize = back.seen.values().map(HashMap::len).sum();
        assert!(total <= MAX_SEEN, "{total}");
        assert_eq!(back.seen["open"].len(), 10);
        assert_eq!(back.seen["fav"].len(), 10);
        let small = Persisted { seen: HashMap::from([("x".into(), many("x", 3))]), ..Persisted::default() };
        save(&path, &small).unwrap();
        assert_eq!(load(&path), small);
    }

    #[test]
    fn persisted_older_state_gets_explorer_defaults() {
        let old = r#"{"openTabs":["a"],"active":"a","collapsed":{},"sidebarWidth":300,"sidebarOpen":false,"mirrored":true}"#;
        let p: Persisted = serde_json::from_str(old).unwrap();
        assert_eq!(p.sidebar_width, 300);
        assert!(!p.explorer_open);
        assert_eq!(p.tree_width, 260);
        assert_eq!(p.viewer_width, 520);
        assert!(!p.show_ignored);
        assert_eq!(p.viewer_split, "row");
        assert_eq!(p.viewer_ratio, 0.5);
        assert!(!p.mention_include_lines);
        assert_eq!(p.mention_format, "path");
        let v = serde_json::to_value(&p).unwrap();
        assert_eq!(v["treeWidth"], 260);
        assert_eq!(v["explorerOpen"], false);
        assert_eq!(v["showIgnored"], false);
        assert_eq!(v["mentionIncludeLines"], false);
        assert_eq!(v["mentionFormat"], "path");
    }

    #[test]
    fn explorer_fields_of_the_wrong_shape_keep_the_rest() {
        let p: Persisted = serde_json::from_str(
            r#"{"openTabs":["a"],"mirrored":"yes","explorerOpen":1,"treeWidth":-5,"viewerWidth":"x",
                "viewerSplit":"diagonal","mentionFormat":7,"mentionIncludeLines":null,"showIgnored":true,
                "favoriteSessions":[{"name":"s"}]}"#,
        )
        .unwrap();
        assert_eq!(p.open_tabs, vec!["a"]);
        assert!(!p.mirrored && !p.explorer_open && !p.mention_include_lines);
        assert!(p.show_ignored);
        assert_eq!((p.tree_width, p.viewer_width), (260, 520));
        assert_eq!((p.viewer_split.as_str(), p.mention_format.as_str()), ("row", "path"));
        assert_eq!(p.favorite_sessions.len(), 1);
        let p: Persisted = serde_json::from_str(r#"{"viewerSplit":"column","mentionFormat":"at","treeWidth":333}"#).unwrap();
        assert_eq!((p.viewer_split.as_str(), p.mention_format.as_str(), p.tree_width), ("column", "at", 333));
    }

    #[test]
    fn sidebar_mode_is_lenient_and_pruned() {
        let p: Persisted = serde_json::from_str(r#"{"sidebarMode":{"kerja":"studio","lain":"x","dua":3}}"#).unwrap();
        assert_eq!(p.sidebar_mode, HashMap::from([("kerja".to_string(), "studio".to_string())]));
        let p: Persisted = serde_json::from_str(r#"{"openTabs":["a"]}"#).unwrap();
        assert!(p.sidebar_mode.is_empty());
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(STATE_FILE);
        let mut p = Persisted::default();
        p.open_tabs = vec!["s249".into()];
        p.sidebar_mode = (0..250).map(|i| (format!("s{i}"), "studio".to_string())).collect();
        save(&path, &p).unwrap();
        let back = load(&path);
        assert_eq!(back.sidebar_mode.len(), MAX_SIDEBAR_MODE);
        assert!(back.sidebar_mode.contains_key("s249"));
    }

    #[test]
    fn group_sort_is_lenient() {
        let p: Persisted = serde_json::from_str(
            r#"{"groupSort":{"s":{"rk":"name","":"status","x":"bogus","y":"herdr","z":3},"t":"no","u":{}}}"#,
        )
        .unwrap();
        assert_eq!(p.group_sort.len(), 1);
        let s = &p.group_sort["s"];
        assert_eq!((s["rk"].as_str(), s[""].as_str(), s.len()), ("name", "status", 2));
        let p: Persisted = serde_json::from_str(r#"{"groupSort":[1],"openTabs":["a"]}"#).unwrap();
        assert!(p.group_sort.is_empty());
        assert_eq!(p.open_tabs, vec!["a"]);
        let v = serde_json::to_value(Persisted {
            group_sort: HashMap::from([("s".into(), HashMap::from([("rk".into(), "activity".into())]))]),
            ..Persisted::default()
        })
        .unwrap();
        assert_eq!(v["groupSort"]["s"]["rk"], "activity");
    }

    #[test]
    fn render_mode_is_lenient() {
        let mode = |j: &str| serde_json::from_str::<Persisted>(j).unwrap().render_mode;
        assert_eq!(mode("{}"), "default");
        assert_eq!(mode(r#"{"renderMode":"cpu"}"#), "cpu");
        assert_eq!(mode(r#"{"renderMode":"no-dmabuf"}"#), "no-dmabuf");
        assert_eq!(mode(r#"{"renderMode":"warp"}"#), "default");
        assert_eq!(mode(r#"{"renderMode":null}"#), "default");
    }
}
