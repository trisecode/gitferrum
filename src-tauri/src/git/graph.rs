use crate::error::AppError;
use crate::types::{CommitGraph, CommitNode, GraphEdge, RefKind, RefLabel};
use gix::bstr::ByteSlice;
use gix::ObjectId;
use parking_lot::Mutex;
use std::collections::{BinaryHeap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

/// Number of distinct lane colors the frontend palette provides.
const COLOR_COUNT: u8 = 8;

/// Return one page of the commit graph.
///
/// The whole history is walked and laid out once per repository and kept in a
/// cache keyed by the repository path. The cache is reused as long as HEAD and
/// every branch/tag tip are unchanged, so paging and refreshes after
/// working-tree-only changes cost nothing but slicing.
///
/// Rows and columns are global: page N continues exactly where page N-1 ended.
#[cfg(test)]
pub fn build_commit_graph(
    repo_path: &Path,
    skip: usize,
    limit: usize,
) -> Result<CommitGraph, AppError> {
    build_filtered_graph(repo_path, skip, limit, &GraphFilter::default())
}

/// What the graph shows. Hidden / solo refs change which history is walked;
/// author and dates only dim the commits that do not match.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GraphFilter {
    /// Full ref names (`refs/heads/x`, `refs/remotes/o/x`, `refs/tags/t`) left out.
    pub hidden: Vec<String>,
    /// When not empty, only these refs are walked (HEAD too if it is one of them).
    pub solo: Vec<String>,
    /// Dim commits whose author name or email does not contain this.
    pub author: Option<String>,
    /// Dim commits not authored by the repository's `user.email`.
    pub mine: bool,
    /// Dim commits authored before / after these Unix times.
    pub since: Option<i64>,
    pub until: Option<i64>,
}

impl GraphFilter {
    fn includes(&self, full_name: &str) -> bool {
        if self.solo.is_empty() {
            !self.hidden.iter().any(|h| h == full_name)
        } else {
            self.solo.iter().any(|s| s == full_name)
        }
    }

    fn walk_key(&self) -> (Vec<String>, Vec<String>) {
        let mut hidden = self.hidden.clone();
        let mut solo = self.solo.clone();
        hidden.sort();
        solo.sort();
        (hidden, solo)
    }
}

/// Decides which commits are dimmed.
struct Highlight {
    author: Option<String>,
    email: Option<String>,
    since: Option<i64>,
    until: Option<i64>,
}

impl Highlight {
    fn new(repo_path: &Path, filter: &GraphFilter) -> Self {
        let email = filter.mine.then(|| {
            std::process::Command::new("git")
                .current_dir(repo_path)
                .args(["config", "user.email"])
                .output()
                .ok()
                .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_lowercase())
                .unwrap_or_default()
        });
        Self {
            author: filter
                .author
                .as_deref()
                .map(|a| a.trim().to_lowercase())
                .filter(|a| !a.is_empty()),
            email,
            since: filter.since,
            until: filter.until,
        }
    }

    fn dims(&self, c: &LaidOutCommit) -> bool {
        let lower = |s: &str| s.to_lowercase();
        if let Some(a) = &self.author {
            if !lower(&c.author_name).contains(a) && !lower(&c.author_email).contains(a) {
                return true;
            }
        }
        if let Some(e) = &self.email {
            if e.is_empty() || lower(&c.author_email) != *e {
                return true;
            }
        }
        self.since.is_some_and(|t| c.author_timestamp < t)
            || self.until.is_some_and(|t| c.author_timestamp > t)
    }
}

/// One page of the graph as `filter` shows it.
pub fn build_filtered_graph(
    repo_path: &Path,
    skip: usize,
    limit: usize,
    filter: &GraphFilter,
) -> Result<CommitGraph, AppError> {
    let layout = layout_for(repo_path, filter)?;
    Ok(layout.page(skip, limit, &Highlight::new(repo_path, filter)))
}

/// The first `rows` rows again, unless the layout is still `known_version`
/// (`None`: what the caller has is current). Refreshes after working-tree
/// changes, which leave every ref alone, then send nothing.
pub fn refresh_graph(
    repo_path: &Path,
    rows: usize,
    filter: &GraphFilter,
    known_version: Option<u64>,
) -> Result<Option<CommitGraph>, AppError> {
    let layout = layout_for(repo_path, filter)?;
    // "Mine" depends on user.email, which is not part of the layout.
    if known_version == Some(layout.version) && !filter.mine {
        return Ok(None);
    }
    Ok(Some(layout.page(
        0,
        rows,
        &Highlight::new(repo_path, filter),
    )))
}

/// Most rows a search returns; enough to navigate, bounded for huge repos.
const MAX_SEARCH_RESULTS: usize = 10_000;

/// Find graph rows matching `query`, in ascending order.
///
/// - `path:<pathspec>`: commits touching that file or directory (git log).
/// - otherwise: case-insensitive match on subject, body, author name/email,
///   or a SHA prefix (4+ hex characters).
#[cfg(test)]
pub fn search(repo_path: &Path, query: &str) -> Result<Vec<u32>, AppError> {
    search_filtered(repo_path, query, &GraphFilter::default())
}

/// Like [`search`], with rows numbered as `filter` lays the graph out.
pub fn search_filtered(
    repo_path: &Path,
    query: &str,
    filter: &GraphFilter,
) -> Result<Vec<u32>, AppError> {
    let query = query.trim();
    if query.is_empty() {
        return Ok(Vec::new());
    }
    let layout = layout_for(repo_path, filter)?;

    if let Some(pathspec) = query.strip_prefix("path:") {
        return search_by_path(repo_path, &layout, pathspec.trim());
    }
    if let Some(text) = query.strip_prefix("code:") {
        return search_by_code(repo_path, &layout, text.trim());
    }

    let needle = query.to_lowercase();
    let sha_like = needle.len() >= 4 && needle.bytes().all(|b| b.is_ascii_hexdigit());
    let contains = |hay: &str| hay.to_lowercase().contains(&needle);

    Ok(layout
        .commits
        .iter()
        .enumerate()
        .filter(|(_, c)| {
            (sha_like && c.oid.to_string().starts_with(&needle))
                || contains(&c.subject)
                || contains(&c.author_name)
                || contains(&c.author_email)
                || (!c.body.is_empty() && contains(&c.body))
        })
        .map(|(row, _)| row as u32)
        .take(MAX_SEARCH_RESULTS)
        .collect())
}

/// The last code search per repository: running git's pickaxe again on
/// every graph refresh would read the whole history's diffs each time.
type CodeSearch = (String, u64, Vec<ObjectId>);

fn code_cache() -> &'static Mutex<HashMap<PathBuf, CodeSearch>> {
    static CACHE: OnceLock<Mutex<HashMap<PathBuf, CodeSearch>>> = OnceLock::new();
    CACHE.get_or_init(Default::default)
}

/// Commits whose changes add or remove `text` (git's pickaxe, `log -S`,
/// ignoring case): where a line, a function or a string came in or left.
fn search_by_code(
    repo_path: &Path,
    layout: &GraphLayout,
    text: &str,
) -> Result<Vec<u32>, AppError> {
    if text.is_empty() {
        return Ok(Vec::new());
    }
    let cached = code_cache()
        .lock()
        .get(repo_path)
        .filter(|(t, v, _)| t == text && *v == layout.version)
        .map(|(_, _, ids)| ids.clone());
    let ids = match cached {
        Some(ids) => ids,
        None => {
            let output = std::process::Command::new("git")
                .current_dir(repo_path)
                .args([
                    "log",
                    "--format=%H",
                    "-i",
                    "HEAD",
                    "--branches",
                    "--remotes",
                    "--tags",
                ])
                // One argument, so a text starting with "-" stays text.
                .arg(format!("-S{text}"))
                .arg("--")
                .output()?;
            if !output.status.success() {
                return Err(AppError::Git(
                    String::from_utf8_lossy(&output.stderr).trim().to_string(),
                ));
            }
            let ids: Vec<ObjectId> = String::from_utf8_lossy(&output.stdout)
                .lines()
                .filter_map(|l| ObjectId::from_hex(l.trim().as_bytes()).ok())
                .collect();
            code_cache().lock().insert(
                repo_path.to_path_buf(),
                (text.to_string(), layout.version, ids.clone()),
            );
            ids
        }
    };
    Ok(rows_of(layout, ids))
}

/// Rows of the given commits in the layout, top first.
fn rows_of(layout: &GraphLayout, ids: impl IntoIterator<Item = ObjectId>) -> Vec<u32> {
    let row_of: HashMap<ObjectId, u32> = layout
        .commits
        .iter()
        .enumerate()
        .map(|(i, c)| (c.oid, i as u32))
        .collect();
    let mut rows: Vec<u32> = ids
        .into_iter()
        .filter_map(|id| row_of.get(&id).copied())
        .collect();
    rows.sort_unstable();
    rows.truncate(MAX_SEARCH_RESULTS);
    rows
}

fn search_by_path(
    repo_path: &Path,
    layout: &GraphLayout,
    pathspec: &str,
) -> Result<Vec<u32>, AppError> {
    if pathspec.is_empty() {
        return Ok(Vec::new());
    }
    // Same starting points as the graph (HEAD, branches, remotes, tags).
    let output = std::process::Command::new("git")
        .current_dir(repo_path)
        .args([
            "log",
            "--format=%H",
            "HEAD",
            "--branches",
            "--remotes",
            "--tags",
            "--",
        ])
        .arg(pathspec)
        .output()?;
    if !output.status.success() {
        return Err(AppError::Git(
            String::from_utf8_lossy(&output.stderr).trim().to_string(),
        ));
    }

    Ok(rows_of(
        layout,
        String::from_utf8_lossy(&output.stdout)
            .lines()
            .filter_map(|l| ObjectId::from_hex(l.trim().as_bytes()).ok()),
    ))
}

/// Drop the cached layout for a repository (e.g. when it is closed).
pub fn invalidate_cache(repo_path: &Path) {
    cache().lock().remove(repo_path);
    code_cache().lock().remove(repo_path);
}

// ─── Cache ───────────────────────────────────────────────────────────────────

fn cache() -> &'static Mutex<HashMap<PathBuf, Arc<GraphLayout>>> {
    static CACHE: OnceLock<Mutex<HashMap<PathBuf, Arc<GraphLayout>>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn layout_for(repo_path: &Path, filter: &GraphFilter) -> Result<Arc<GraphLayout>, AppError> {
    let repo = super::open_repo(repo_path)?;
    let tips = collect_tips(&repo, filter)?;
    let walk_key = filter.walk_key();

    if let Some(cached) = cache().lock().get(repo_path) {
        if cached.signature == tips.signature && cached.walk_key == walk_key {
            return Ok(Arc::clone(cached));
        }
    }

    // Computed outside the lock: other repositories stay responsive.
    let layout = Arc::new(GraphLayout::compute(&repo, tips, walk_key)?);
    cache()
        .lock()
        .insert(repo_path.to_path_buf(), Arc::clone(&layout));
    Ok(layout)
}

// ─── Ref tips ────────────────────────────────────────────────────────────────

struct Tips {
    /// Commits to start the walk from.
    ids: Vec<ObjectId>,
    /// Labels to show next to each commit.
    labels: HashMap<ObjectId, Vec<RefLabel>>,
    /// Everything that, if changed, invalidates the layout.
    signature: Vec<(String, ObjectId)>,
}

/// Collect HEAD plus every local branch, remote branch and tag that points to
/// a commit. Other refs (stash, notes, ...) are skipped on purpose: they would
/// pull internal commits into the graph.
fn collect_tips(repo: &gix::Repository, filter: &GraphFilter) -> Result<Tips, AppError> {
    let mut ids = Vec::new();
    let mut labels: HashMap<ObjectId, Vec<RefLabel>> = HashMap::new();
    let mut signature = Vec::new();

    let head_name = repo
        .head_name()
        .ok()
        .flatten()
        .map(|n| n.as_bstr().to_string());

    // HEAD is always walked, unless only other branches are soloed.
    let head_walked = filter.solo.is_empty()
        || head_name
            .as_deref()
            .is_some_and(|n| filter.solo.iter().any(|s| s == n));
    if let Ok(head_id) = repo.head_id() {
        let id = head_id.detach();
        if head_walked {
            ids.push(id);
        }
        signature.push((format!("HEAD:{}", head_name.as_deref().unwrap_or("")), id));
    }

    let platform = repo
        .references()
        .map_err(|e| AppError::Git(e.to_string()))?;
    let all = platform.all().map_err(|e| AppError::Git(e.to_string()))?;

    for reference in all.flatten() {
        let full_name = reference.name().as_bstr().to_string();
        let (short, kind) = if let Some(n) = full_name.strip_prefix("refs/heads/") {
            (n.to_string(), RefKind::LocalBranch)
        } else if let Some(n) = full_name.strip_prefix("refs/remotes/") {
            // "origin/HEAD" is a symbolic pointer, not a branch of its own.
            if n.ends_with("/HEAD") {
                continue;
            }
            (n.to_string(), RefKind::RemoteBranch)
        } else if let Some(n) = full_name.strip_prefix("refs/tags/") {
            (n.to_string(), RefKind::Tag)
        } else {
            continue;
        };

        let Ok(peeled) = reference.into_fully_peeled_id() else {
            continue;
        };
        let id = peeled.detach();

        // Tags may point to trees or blobs; those cannot be walked.
        let is_commit = repo
            .find_header(id)
            .map(|h| h.kind() == gix::object::Kind::Commit)
            .unwrap_or(false);
        if !is_commit {
            continue;
        }

        let is_head = head_name.as_deref() == Some(full_name.as_str());
        // Labels stay for every ref: a hidden branch on a shown commit is
        // still worth seeing.
        if filter.includes(&full_name) || (is_head && head_walked) {
            ids.push(id);
        }
        signature.push((full_name, id));
        labels.entry(id).or_default().push(RefLabel {
            name: short,
            kind,
            is_head,
        });
    }

    ids.sort();
    ids.dedup();
    signature.sort();

    Ok(Tips {
        ids,
        labels,
        signature,
    })
}

// ─── Layout ──────────────────────────────────────────────────────────────────

struct LaidOutCommit {
    oid: ObjectId,
    parents: Vec<ObjectId>,
    subject: String,
    body: String,
    author_name: String,
    author_email: String,
    author_timestamp: i64,
    /// Carries a signature (not verified).
    signed: bool,
    column: u32,
    color: u8,
    edges: Vec<LaidOutEdge>,
}

struct LaidOutEdge {
    to_oid: ObjectId,
    to_row: u32,
    to_column: u32,
    /// Column the line travels in between the two commits.
    lane: u32,
    color: u8,
}

struct GraphLayout {
    signature: Vec<(String, ObjectId)>,
    /// Hidden and solo refs this layout was walked with.
    walk_key: (Vec<String>, Vec<String>),
    labels: HashMap<ObjectId, Vec<RefLabel>>,
    commits: Vec<LaidOutCommit>,
    max_column: u32,
    /// Unique per computed layout.
    version: u64,
}

fn next_version() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

struct RawCommit {
    oid: ObjectId,
    parents: Vec<ObjectId>,
    subject: String,
    body: String,
    author_name: String,
    author_email: String,
    author_timestamp: i64,
    commit_time: i64,
    signed: bool,
}

impl GraphLayout {
    fn compute(
        repo: &gix::Repository,
        tips: Tips,
        walk_key: (Vec<String>, Vec<String>),
    ) -> Result<Self, AppError> {
        if tips.ids.is_empty() {
            return Ok(Self {
                signature: tips.signature,
                walk_key,
                labels: tips.labels,
                commits: Vec::new(),
                max_column: 0,
                version: next_version(),
            });
        }

        let raw = walk_all(repo, tips.ids.clone())?;
        let ordered = date_order(raw);
        let (commits, max_column) = assign_lanes(ordered);

        Ok(Self {
            signature: tips.signature,
            walk_key,
            labels: tips.labels,
            commits,
            max_column,
            version: next_version(),
        })
    }

    fn page(&self, skip: usize, limit: usize, highlight: &Highlight) -> CommitGraph {
        let start = skip.min(self.commits.len());
        let end = skip.saturating_add(limit).min(self.commits.len());

        let mut nodes = Vec::with_capacity(end - start);
        let mut edges = Vec::new();

        for (offset, c) in self.commits[start..end].iter().enumerate() {
            let row = (start + offset) as u32;
            let oid = c.oid.to_string();

            for e in &c.edges {
                edges.push(GraphEdge {
                    from_oid: oid.clone(),
                    to_oid: e.to_oid.to_string(),
                    color_index: e.color,
                    from_row: row,
                    from_column: c.column,
                    to_row: e.to_row,
                    to_column: e.to_column,
                    lane: e.lane,
                });
            }

            nodes.push(CommitNode {
                short_oid: oid[..7].to_string(),
                oid,
                message: c.subject.clone(),
                body: c.body.clone(),
                author_name: c.author_name.clone(),
                author_email: c.author_email.clone(),
                author_timestamp: c.author_timestamp,
                parents: c.parents.iter().map(|p| p.to_string()).collect(),
                refs: self.labels.get(&c.oid).cloned().unwrap_or_default(),
                column: c.column,
                row,
                color_index: c.color,
                dimmed: highlight.dims(c),
                signed: c.signed,
            });
        }

        CommitGraph {
            nodes,
            edges,
            total_count: self.commits.len(),
            max_column: self.max_column,
            version: self.version,
        }
    }
}

/// Read every commit reachable from the tips.
fn walk_all(repo: &gix::Repository, tips: Vec<ObjectId>) -> Result<Vec<RawCommit>, AppError> {
    let walk = repo
        .rev_walk(tips)
        .all()
        .map_err(|e| AppError::Git(e.to_string()))?;

    let mut out = Vec::new();
    for info in walk {
        let info = info.map_err(|e| AppError::Git(e.to_string()))?;
        let commit = info
            .id()
            .object()
            .map_err(|e| AppError::Git(e.to_string()))?
            .into_commit();

        let author = commit.author().map_err(|e| AppError::Git(e.to_string()))?;
        let committer = commit
            .committer()
            .map_err(|e| AppError::Git(e.to_string()))?;

        let message = commit.message_raw_sloppy().to_str_lossy();
        let (subject, body) = match message.split_once('\n') {
            Some((s, b)) => (s.trim_end().to_string(), b.trim().to_string()),
            None => (message.trim_end().to_string(), String::new()),
        };

        out.push(RawCommit {
            oid: info.id,
            parents: commit.parent_ids().map(|id| id.detach()).collect(),
            subject,
            body,
            author_name: author.name.to_str_lossy().to_string(),
            author_email: author.email.to_str_lossy().to_string(),
            author_timestamp: author.time.seconds,
            commit_time: committer.time.seconds,
            // A gpgsig header: GPG, SSH or X.509 signature.
            signed: commit
                .decode()
                .map(|c| c.extra_headers().pgp_signature().is_some())
                .unwrap_or(false),
        });
    }
    Ok(out)
}

/// Order commits like `git log --date-order`: newest first by committer date,
/// but a parent is never shown before all of its children. Plain time order
/// breaks the graph when clocks are skewed (a parent "newer" than its child).
fn date_order(raw: Vec<RawCommit>) -> Vec<RawCommit> {
    let index: HashMap<ObjectId, usize> = raw.iter().enumerate().map(|(i, c)| (c.oid, i)).collect();

    let mut pending_children = vec![0u32; raw.len()];
    for c in &raw {
        for p in &c.parents {
            if let Some(&pi) = index.get(p) {
                pending_children[pi] += 1;
            }
        }
    }

    // Max-heap on (time, reverse index) → newest first, stable on ties.
    let mut ready: BinaryHeap<(i64, std::cmp::Reverse<usize>)> = raw
        .iter()
        .enumerate()
        .filter(|(i, _)| pending_children[*i] == 0)
        .map(|(i, c)| (c.commit_time, std::cmp::Reverse(i)))
        .collect();

    let mut order = Vec::with_capacity(raw.len());
    while let Some((_, std::cmp::Reverse(i))) = ready.pop() {
        order.push(i);
        for p in &raw[i].parents {
            if let Some(&pi) = index.get(p) {
                pending_children[pi] -= 1;
                if pending_children[pi] == 0 {
                    ready.push((raw[pi].commit_time, std::cmp::Reverse(pi)));
                }
            }
        }
    }

    let mut slots: Vec<Option<RawCommit>> = raw.into_iter().map(Some).collect();
    order.into_iter().filter_map(|i| slots[i].take()).collect()
}

/// Assign a column to every commit and route every parent edge.
///
/// `lanes[i]` holds the commit that lane `i` is waiting for. A commit takes
/// the leftmost lane waiting for it; other lanes waiting for it converge into
/// it and are freed. The first parent continues in the commit's lane, extra
/// (merge) parents reuse the lane already waiting for them or open a new one.
fn assign_lanes(ordered: Vec<RawCommit>) -> (Vec<LaidOutCommit>, u32) {
    let row_of: HashMap<ObjectId, u32> = ordered
        .iter()
        .enumerate()
        .map(|(i, c)| (c.oid, i as u32))
        .collect();

    let mut lanes: Vec<Option<ObjectId>> = Vec::new();
    let mut lane_color: Vec<u8> = Vec::new();
    let mut next_color: u8 = 0;
    let mut max_column: u32 = 0;

    let mut new_color = || {
        let c = next_color;
        next_color = (next_color + 1) % COLOR_COUNT;
        c
    };

    fn free_lane(lanes: &mut Vec<Option<ObjectId>>, lane_color: &mut Vec<u8>) -> usize {
        if let Some(i) = lanes.iter().position(|l| l.is_none()) {
            i
        } else {
            lanes.push(None);
            lane_color.push(0);
            lanes.len() - 1
        }
    }

    let mut out: Vec<LaidOutCommit> = Vec::with_capacity(ordered.len());

    for c in ordered {
        let waiting: Vec<usize> = lanes
            .iter()
            .enumerate()
            .filter(|(_, l)| **l == Some(c.oid))
            .map(|(i, _)| i)
            .collect();

        let column = match waiting.first() {
            Some(&i) => i,
            None => {
                let i = free_lane(&mut lanes, &mut lane_color);
                lane_color[i] = new_color();
                i
            }
        };
        for &i in waiting.iter().skip(1) {
            lanes[i] = None;
        }
        let color = lane_color[column];

        // Parents outside the walked set (shallow clones) get no edge.
        let known_parents: Vec<ObjectId> = c
            .parents
            .iter()
            .copied()
            .filter(|p| row_of.contains_key(p))
            .collect();

        let mut edges = Vec::with_capacity(known_parents.len());
        match known_parents.split_first() {
            None => lanes[column] = None,
            Some((first, rest)) => {
                lanes[column] = Some(*first);
                edges.push((*first, column, color));

                for p in rest {
                    let (lane, lane_c) = match lanes.iter().position(|l| *l == Some(*p)) {
                        Some(j) => (j, lane_color[j]),
                        None => {
                            let j = free_lane(&mut lanes, &mut lane_color);
                            lanes[j] = Some(*p);
                            lane_color[j] = new_color();
                            (j, lane_color[j])
                        }
                    };
                    edges.push((*p, lane, lane_c));
                }
            }
        }

        max_column = max_column.max(lanes.len().saturating_sub(1) as u32);

        out.push(LaidOutCommit {
            oid: c.oid,
            parents: c.parents,
            subject: c.subject,
            body: c.body,
            author_name: c.author_name,
            author_email: c.author_email,
            author_timestamp: c.author_timestamp,
            signed: c.signed,
            column: column as u32,
            color,
            edges: edges
                .into_iter()
                .map(|(to, lane, color)| LaidOutEdge {
                    to_oid: to,
                    to_row: row_of[&to],
                    to_column: 0, // filled once the parent is laid out
                    lane: lane as u32,
                    color,
                })
                .collect(),
        });
    }

    // Parents come after their children, so columns are known only now.
    let columns: Vec<u32> = out.iter().map(|c| c.column).collect();
    for c in &mut out {
        for e in &mut c.edges {
            e.to_column = columns[e.to_row as usize];
        }
    }

    (out, max_column)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn fixture_path() -> PathBuf {
        crate::test_support::fixture_repo().to_path_buf()
    }

    #[test]
    fn refresh_sends_nothing_until_a_ref_moves() {
        use crate::git::operation::tests::{commit_file, new_repo};
        let dir = new_repo();
        let repo = dir.path();
        commit_file(repo, "a.txt", "a", "first");
        let filter = GraphFilter::default();
        let first = refresh_graph(repo, 100, &filter, None).unwrap().unwrap();
        assert_eq!(first.nodes.len(), 1);

        // Working-tree edits leave the layout as it was.
        std::fs::write(repo.join("a.txt"), "edited").unwrap();
        assert!(refresh_graph(repo, 100, &filter, Some(first.version))
            .unwrap()
            .is_none());

        commit_file(repo, "a.txt", "b", "second");
        let second = refresh_graph(repo, 100, &filter, Some(first.version))
            .unwrap()
            .unwrap();
        assert_ne!(second.version, first.version);
        assert_eq!(second.nodes.len(), 2);
        // "Mine" reads user.email each time.
        let mine = GraphFilter {
            mine: true,
            ..Default::default()
        };
        let v = refresh_graph(repo, 100, &mine, None)
            .unwrap()
            .unwrap()
            .version;
        assert!(refresh_graph(repo, 100, &mine, Some(v)).unwrap().is_some());
        invalidate_cache(repo);
    }

    #[test]
    fn test_build_commit_graph_returns_commits() {
        let path = fixture_path();
        let graph = build_commit_graph(&path, 0, 100).unwrap();

        // We created 6 commits in the fixture (initial, file1, feature, file2, merge, post-merge)
        assert_eq!(graph.total_count, 6, "Expected 6 commits in fixture repo");
        assert_eq!(graph.nodes.len(), 6, "All 6 should be in the first page");
    }

    #[test]
    fn test_commit_graph_pagination() {
        let path = fixture_path();

        // Get first 3 commits
        let page1 = build_commit_graph(&path, 0, 3).unwrap();
        assert_eq!(page1.nodes.len(), 3);
        assert_eq!(page1.total_count, 6);

        // Get next 3 commits
        let page2 = build_commit_graph(&path, 3, 3).unwrap();
        assert_eq!(page2.nodes.len(), 3);

        // Verify no overlap
        let oids1: Vec<&str> = page1.nodes.iter().map(|n| n.oid.as_str()).collect();
        let oids2: Vec<&str> = page2.nodes.iter().map(|n| n.oid.as_str()).collect();
        for oid in &oids2 {
            assert!(!oids1.contains(oid), "Pages should not overlap");
        }
    }

    #[test]
    fn test_commit_graph_has_edges() {
        let path = fixture_path();
        let graph = build_commit_graph(&path, 0, 100).unwrap();

        // Every non-root commit should have at least one edge
        assert!(!graph.edges.is_empty(), "Graph should have edges");

        // The merge commit should create an extra edge
        let merge_commit = graph
            .nodes
            .iter()
            .find(|n| n.message == "Merge feature-branch");
        assert!(merge_commit.is_some(), "Should find merge commit");
        let merge = merge_commit.unwrap();
        assert_eq!(merge.parents.len(), 2, "Merge commit should have 2 parents");
    }

    #[test]
    fn test_commit_graph_has_ref_labels() {
        let path = fixture_path();
        let graph = build_commit_graph(&path, 0, 100).unwrap();

        // HEAD/main should point to the latest commit
        let head_commit = graph
            .nodes
            .iter()
            .find(|n| n.refs.iter().any(|r| r.is_head));
        assert!(head_commit.is_some(), "Should find HEAD commit");

        // Tag v0.1.0 should exist
        let tagged = graph
            .nodes
            .iter()
            .find(|n| n.refs.iter().any(|r| r.name == "v0.1.0"));
        assert!(tagged.is_some(), "Should find tagged commit");
    }

    #[test]
    fn test_commit_graph_lane_assignment() {
        let path = fixture_path();
        let graph = build_commit_graph(&path, 0, 100).unwrap();

        // All nodes should have valid column assignments
        for node in &graph.nodes {
            // Columns should be small (we only have 2 lanes at most)
            assert!(
                node.column < 10,
                "Column {} is unreasonably large for a small repo",
                node.column
            );
        }

        // Row indices should be sequential
        for (i, node) in graph.nodes.iter().enumerate() {
            assert_eq!(node.row, i as u32, "Row should match index");
        }
    }

    #[test]
    fn test_commit_node_fields() {
        let path = fixture_path();
        let graph = build_commit_graph(&path, 0, 1).unwrap();
        let node = &graph.nodes[0];

        assert_eq!(node.oid.len(), 40, "OID should be 40 hex chars");
        assert_eq!(node.short_oid.len(), 7, "Short OID should be 7 chars");
        assert_eq!(node.author_name, "Test User");
        assert_eq!(node.author_email, "test@test.com");
        assert!(node.author_timestamp > 0, "Timestamp should be positive");
        assert!(!node.message.is_empty(), "Message should not be empty");
    }

    #[test]
    fn test_pages_use_global_rows_and_columns() {
        let path = fixture_path();
        let full = build_commit_graph(&path, 0, 100).unwrap();
        let page2 = build_commit_graph(&path, 3, 3).unwrap();

        for (i, node) in page2.nodes.iter().enumerate() {
            let same = &full.nodes[3 + i];
            assert_eq!(node.oid, same.oid);
            assert_eq!(node.row, (3 + i) as u32, "Rows must continue across pages");
            assert_eq!(
                node.column, same.column,
                "Columns must not depend on the page"
            );
        }
        assert_eq!(page2.max_column, full.max_column);
    }

    #[test]
    fn test_edges_point_at_parent_rows() {
        let path = fixture_path();
        let graph = build_commit_graph(&path, 0, 100).unwrap();
        for e in &graph.edges {
            let parent = &graph.nodes[e.to_row as usize];
            assert_eq!(parent.oid, e.to_oid);
            assert_eq!(parent.column, e.to_column);
            assert!(e.to_row > e.from_row, "Parents must come after children");
        }
    }

    #[test]
    fn test_skip_past_end_returns_empty_page() {
        let path = fixture_path();
        let graph = build_commit_graph(&path, 1000, 10).unwrap();
        assert!(graph.nodes.is_empty());
        assert_eq!(graph.total_count, 6);
    }

    #[test]
    fn test_stash_is_not_part_of_the_graph() {
        let tmp = tempfile::tempdir().unwrap();
        let repo = tmp.path();
        let git = |args: &[&str]| {
            let out = std::process::Command::new("git")
                .current_dir(repo)
                .args(args)
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "{}",
                String::from_utf8_lossy(&out.stderr)
            );
        };
        git(&["clone", "-q", fixture_path().to_str().unwrap(), "."]);
        git(&["config", "user.name", "Test User"]);
        git(&["config", "user.email", "test@test.com"]);
        std::fs::write(repo.join("README.md"), "changed").unwrap();
        git(&["stash", "push", "-q"]);

        let graph = build_commit_graph(repo, 0, 100).unwrap();
        assert!(
            graph
                .nodes
                .iter()
                .all(|n| !n.message.starts_with("WIP on") && !n.message.starts_with("index on")),
            "Stash commits must not appear in the graph"
        );
    }

    /// Manual benchmark: `GF_BENCH_REPO=/path/to/big/repo cargo test --release bench_ -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn bench_large_repo_graph() {
        let Ok(path) = std::env::var("GF_BENCH_REPO") else {
            return;
        };
        let path = PathBuf::from(path);
        let t = std::time::Instant::now();
        let first = build_commit_graph(&path, 0, 200).unwrap();
        let cold = t.elapsed();
        let t = std::time::Instant::now();
        let _ = build_commit_graph(&path, 50_000, 200).unwrap();
        let warm = t.elapsed();
        let t = std::time::Instant::now();
        let hits = search(&path, "fix").unwrap().len();
        println!("search 'fix': {hits} hits in {:?}", t.elapsed());
        println!(
            "commits={} lanes={} cold={:?} warm_page={:?}",
            first.total_count,
            first.max_column + 1,
            cold,
            warm
        );
    }

    // ── Pure layout tests on synthetic histories ──

    fn oid(n: u8) -> ObjectId {
        ObjectId::from_bytes_or_panic(&[n; 20])
    }

    fn raw(n: u8, parents: &[u8], time: i64) -> RawCommit {
        RawCommit {
            oid: oid(n),
            parents: parents.iter().map(|p| oid(*p)).collect(),
            subject: format!("c{n}"),
            body: String::new(),
            author_name: String::new(),
            author_email: String::new(),
            author_timestamp: time,
            commit_time: time,
            signed: false,
        }
    }

    #[test]
    fn test_date_order_never_puts_parent_before_child() {
        // Child 2 has an older timestamp than its parent 1 (clock skew).
        let ordered = date_order(vec![raw(1, &[], 200), raw(2, &[1], 100), raw(3, &[2], 300)]);
        let names: Vec<_> = ordered.iter().map(|c| c.subject.as_str()).collect();
        assert_eq!(names, ["c3", "c2", "c1"]);
    }

    #[test]
    fn test_lanes_are_released_after_branches_converge() {
        // Many short branches forking from and merging back into a main line:
        //   m_k = merge(m_{k-1}, f_k), f_k child of m_{k-1}
        let mut commits = vec![raw(1, &[], 0)];
        let mut prev = 1u8;
        let mut t = 1;
        for k in 0..20u8 {
            let feature = 100 + k;
            let merge = 200 + k;
            commits.push(raw(feature, &[prev], t));
            commits.push(raw(merge, &[prev, feature], t + 1));
            prev = merge;
            t += 2;
        }
        let ordered = date_order(commits);
        let (laid, max_column) = assign_lanes(ordered);
        assert_eq!(laid.len(), 41);
        assert!(
            max_column <= 1,
            "Expected at most 2 lanes, got {}",
            max_column + 1
        );
    }

    #[test]
    fn test_merge_edge_travels_in_second_lane() {
        // 3 = merge(1, 2); 2 and 1 both children of 0
        let ordered = date_order(vec![
            raw(0, &[], 0),
            raw(1, &[0], 1),
            raw(2, &[0], 2),
            raw(3, &[1, 2], 3),
        ]);
        let (laid, _) = assign_lanes(ordered);
        let merge = &laid[0];
        assert_eq!(merge.edges.len(), 2);
        assert_eq!(merge.edges[0].lane, merge.column);
        assert_ne!(merge.edges[1].lane, merge.column);
        // The fork point (0) ends up in one column; the other lane converges.
        let root = laid.last().unwrap();
        assert!(root.edges.is_empty());
    }

    #[test]
    fn test_search_by_message_author_and_sha() {
        let path = fixture_path();
        let graph = build_commit_graph(&path, 0, 100).unwrap();

        let rows = search(&path, "ADD FILE").unwrap();
        let msgs: Vec<_> = rows
            .iter()
            .map(|r| graph.nodes[*r as usize].message.as_str())
            .collect();
        assert_eq!(msgs, ["Add file2", "Add file1"]);

        assert_eq!(search(&path, "test user").unwrap().len(), 6);

        let target = &graph.nodes[3];
        assert_eq!(search(&path, &target.oid[..8]).unwrap(), vec![3]);

        assert!(search(&path, "   ").unwrap().is_empty());
        assert!(search(&path, "no such text").unwrap().is_empty());
    }

    #[test]
    fn test_search_by_path() {
        let path = fixture_path();
        let graph = build_commit_graph(&path, 0, 100).unwrap();
        let rows = search(&path, "path:feature.txt").unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(graph.nodes[rows[0] as usize].message, "Add feature");
    }

    #[test]
    fn searches_the_code_commits_add_or_remove() {
        use crate::git::operation::tests::{commit_file, new_repo};
        let tmp = new_repo();
        let r = tmp.path();
        commit_file(r, "a.rs", "fn main() {}\n", "base");
        commit_file(
            r,
            "a.rs",
            "fn main() {}\nfn parse_Config() {}\n",
            "add parser",
        );
        commit_file(r, "b.rs", "// calls parse_config\n", "mention it");
        commit_file(
            r,
            "a.rs",
            "fn main() {}\nfn parse_Config() { todo!() }\n",
            "edit body",
        );
        commit_file(r, "a.rs", "fn main() {}\n", "remove parser");

        let subjects = |q: &str| {
            let graph = build_commit_graph(r, 0, 100).unwrap();
            let mut v: Vec<String> = search(r, q)
                .unwrap()
                .into_iter()
                .map(|row| graph.nodes[row as usize].message.clone())
                .collect();
            v.sort();
            v
        };
        // Where the text came in or left (any case); "edit body" keeps
        // the count the same, so it is not a match.
        assert_eq!(
            subjects("code:PARSE_config"),
            ["add parser", "mention it", "remove parser"]
        );
        assert_eq!(subjects("code: todo!()"), ["edit body", "remove parser"]);
        assert!(subjects("code:--output=x").is_empty());
        assert!(subjects("code:").is_empty());
        // Cached: the same answer for the same layout.
        assert_eq!(subjects("code:todo!()"), ["edit body", "remove parser"]);
    }

    #[test]
    fn filters_hide_and_solo_branches() {
        use crate::git::operation::tests::{commit_file, new_repo, run};
        let tmp = new_repo();
        let r = tmp.path();
        commit_file(r, "a.txt", "1\n", "base");
        run(r, &["switch", "-q", "-c", "side"]);
        commit_file(r, "s.txt", "s\n", "on side");
        run(r, &["switch", "-q", "-c", "other", "main"]);
        commit_file(r, "o.txt", "o\n", "on other");
        run(r, &["switch", "-q", "main"]);
        commit_file(r, "m.txt", "m\n", "on main");

        let subjects = |f: &GraphFilter| {
            let mut v: Vec<String> = build_filtered_graph(r, 0, 100, f)
                .unwrap()
                .nodes
                .into_iter()
                .map(|n| n.message)
                .collect();
            v.sort();
            v
        };
        assert_eq!(subjects(&GraphFilter::default()).len(), 4);

        let hide = GraphFilter {
            hidden: vec!["refs/heads/side".into()],
            ..Default::default()
        };
        assert_eq!(subjects(&hide), ["base", "on main", "on other"]);

        let solo = GraphFilter {
            solo: vec!["refs/heads/side".into()],
            ..Default::default()
        };
        assert_eq!(subjects(&solo), ["base", "on side"]);

        // Hiding the checked-out branch keeps it: HEAD is always walked.
        let hide_head = GraphFilter {
            hidden: vec!["refs/heads/main".into()],
            ..Default::default()
        };
        assert_eq!(subjects(&hide_head).len(), 4);

        // Rows in search follow the filtered layout.
        let rows = search_filtered(r, "on side", &solo).unwrap();
        assert_eq!(rows.len(), 1);
        assert!(search_filtered(r, "on side", &hide).unwrap().is_empty());
    }

    #[test]
    fn filters_dim_by_author_mine_and_date() {
        use crate::git::operation::tests::{new_repo, run};
        let tmp = new_repo();
        let r = tmp.path();
        let commit = |name: &str, email: &str, date: &str, msg: &str| {
            std::fs::write(r.join(format!("{msg}.txt")), msg).unwrap();
            run(r, &["add", "."]);
            std::process::Command::new("git")
                .current_dir(r)
                .args(["commit", "-q", "-m", msg])
                .env("GIT_AUTHOR_NAME", name)
                .env("GIT_AUTHOR_EMAIL", email)
                .env("GIT_AUTHOR_DATE", date)
                .status()
                .unwrap();
        };
        commit("Ana", "ana@example.com", "@1000000000 +0000", "old by ana");
        commit("Bo", "bo@example.com", "@1500000000 +0000", "mid by bo");
        commit("Ana", "ana@example.com", "@1700000000 +0000", "new by ana");
        run(r, &["config", "user.email", "bo@example.com"]);

        let dimmed = |f: &GraphFilter| {
            let g = build_filtered_graph(r, 0, 100, f).unwrap();
            let mut v: Vec<String> = g
                .nodes
                .into_iter()
                .filter(|n| !n.dimmed)
                .map(|n| n.message)
                .collect();
            v.sort();
            v
        };
        assert_eq!(dimmed(&GraphFilter::default()).len(), 3);
        let by_ana = GraphFilter {
            author: Some(" ANA ".into()),
            ..Default::default()
        };
        assert_eq!(dimmed(&by_ana), ["new by ana", "old by ana"]);
        let mine = GraphFilter {
            mine: true,
            ..Default::default()
        };
        assert_eq!(dimmed(&mine), ["mid by bo"]);
        let range = GraphFilter {
            since: Some(1_200_000_000),
            until: Some(1_600_000_000),
            ..Default::default()
        };
        assert_eq!(dimmed(&range), ["mid by bo"]);
    }
}
