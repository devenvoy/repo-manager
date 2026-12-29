pub(crate) struct PorcelainV2Summary {
    pub(crate) head_sha: Option<String>,
    pub(crate) branch: Option<String>,
    pub(crate) detached: bool,
    pub(crate) upstream: Option<String>,
    pub(crate) ab: Option<(u32, u32)>,
    pub(crate) dirty_tracked: bool,
    pub(crate) dirty_any: bool,
    pub(crate) dirty_tracked_count: usize,
    pub(crate) dirty_untracked_count: usize,
    pub(crate) sample_dirty_paths: Vec<String>,
}

impl PorcelainV2Summary {
    pub(crate) fn parse(text: &str) -> Self {
        let mut out = Self {
            head_sha: None,
            branch: None,
            detached: false,
            upstream: None,
            ab: None,
            dirty_tracked: false,
            dirty_any: false,
            dirty_tracked_count: 0,
            dirty_untracked_count: 0,
            sample_dirty_paths: Vec::new(),
        };
        for line in text.lines() {
            if let Some(rest) = line.strip_prefix("# branch.oid ") {
                let sha = rest.trim();
                if sha != "(initial)" && !sha.is_empty() {
                    out.head_sha = Some(sha.to_string());
                }
            } else if let Some(rest) = line.strip_prefix("# branch.head ") {
                let head = rest.trim();
                if head == "(detached)" {
                    out.detached = true;
                } else if !head.is_empty() {
                    out.branch = Some(head.to_string());
                }
            } else if let Some(rest) = line.strip_prefix("# branch.upstream ") {
                let up = rest.trim();
                if !up.is_empty() {
                    out.upstream = Some(up.to_string());
                }
            } else if let Some(rest) = line.strip_prefix("# branch.ab ") {
                let mut parts = rest.split_whitespace();
                let ahead = parts
                    .next()
                    .and_then(|s| s.strip_prefix('+'))
                    .and_then(|s| s.parse::<u32>().ok());
                let behind = parts
                    .next()
                    .and_then(|s| s.strip_prefix('-'))
                    .and_then(|s| s.parse::<u32>().ok());
                if let (Some(a), Some(b)) = (ahead, behind) {
                    out.ab = Some((a, b));
                }
            } else if !line.is_empty() && !line.starts_with('#') {
                if !line.starts_with("! ") {
                    out.dirty_any = true;
                }
                if line.starts_with("1 ") || line.starts_with("2 ") || line.starts_with("u ") {
                    out.dirty_tracked = true;
                    out.dirty_tracked_count += 1;
                    if out.sample_dirty_paths.len() < 3
                        && let Some(path) = line.split('\t').next().and_then(|head| {
                            if line.starts_with("2 ") {
                                head.splitn(10, ' ').nth(9)
                            } else if line.starts_with("u ") {
                                head.splitn(11, ' ').nth(10)
                            } else {
                                head.splitn(9, ' ').nth(8)
                            }
                        })
                        && !path.is_empty()
                    {
                        out.sample_dirty_paths.push(path.to_string());
                    }
                } else if let Some(path) = line.strip_prefix("? ") {
                    out.dirty_untracked_count += 1;
                    if out.sample_dirty_paths.len() < 3 && !path.is_empty() {
                        out.sample_dirty_paths.push(path.to_string());
                    }
                }
            }
        }
        out
    }

    pub(crate) fn dirty_detail_message(&self, orig_head_present: bool) -> String {
        let mut parts = Vec::new();
        if self.dirty_tracked_count > 0 {
            let noun = if self.dirty_tracked_count == 1 {
                "tracked file"
            } else {
                "tracked files"
            };
            parts.push(format!(
                "{} modified/deleted {noun}",
                self.dirty_tracked_count
            ));
        }
        if self.dirty_untracked_count > 0 {
            let noun = if self.dirty_untracked_count == 1 {
                "untracked file"
            } else {
                "untracked files"
            };
            parts.push(format!("{} {noun}", self.dirty_untracked_count));
        }
        let mut msg = if parts.is_empty() {
            "Commit or stash local modifications before pulling updates.".to_string()
        } else if self.sample_dirty_paths.is_empty() {
            format!("{} in working tree.", parts.join(", "))
        } else {
            format!(
                "{} (e.g. {}).",
                parts.join(", "),
                self.sample_dirty_paths.join(", ")
            )
        };
        if orig_head_present && self.dirty_tracked_count >= 10 {
            msg.push_str(
                " Interrupted merge/checkout detected (ORIG_HEAD present; working tree differs from HEAD).",
            );
        }
        msg
    }
}
