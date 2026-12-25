//! Step 5 slice 2: existence-only installed-browser detection.
//!
//! Privacy contract (non-negotiable): this module performs path
//! existence checks only — it never reads bookmark/cookie/history/
//! password files, never lists directories, never touches the
//! registry, SQLite, or the network. A non-empty `profile_dir` means
//! "a directory with this path exists", nothing more.

use std::path::{Path, PathBuf};

use crate::core::settings::BrowserOrigin;

/// Profile storage family for a detected browser (static spec tag,
/// not evidence): selects which snapshot readers the importer uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BrowserKind {
    /// Chrome / Edge / Brave / Vivaldi (`Bookmarks` JSON + `History`).
    Chromium,
    /// Firefox / Floorp / Zen (`places.sqlite`).
    Firefox,
}

/// Stable per-browser id for a detected browser (exact import
/// source): unique per display name, across origin groups.
pub fn stable_id_for(display_name: &str) -> &'static str {
    match display_name {
        "Zen Browser" => "zen",
        "Google Chrome" => "chrome",
        "Microsoft Edge" => "edge",
        "Brave" => "brave",
        "Firefox" => "firefox",
        "Floorp" => "floorp",
        "Vivaldi" => "vivaldi",
        _ => "",
    }
}

/// Grouped origin id for a browser origin (familiar-layout packs):
/// several exact browsers can share one group.
pub const fn origin_group_id(origin: BrowserOrigin) -> &'static str {
    match origin {
        BrowserOrigin::ArcZen => "arczen",
        BrowserOrigin::ChromeEdge => "chromeedge",
        BrowserOrigin::FirefoxFloorp => "firefoxfloorp",
        BrowserOrigin::Vivaldi => "vivaldi",
        BrowserOrigin::BravePrivacy => "braveprivacy",
    }
}

/// One detected browser (existence evidence only).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DetectedBrowser {
    pub origin: BrowserOrigin,
    pub display_name: &'static str,
    pub exe_found: bool,
    /// Existence-checked path only; never read here.
    pub profile_dir: Option<PathBuf>,
    /// Static profile family for this browser (importer dispatch).
    pub kind: BrowserKind,
}

impl DetectedBrowser {
    /// Exact stable id for this browser (see [`stable_id_for`]).
    #[must_use]
    pub fn stable_id(&self) -> &'static str {
        stable_id_for(self.display_name)
    }
}

fn existing(candidate: &Path) -> Option<PathBuf> {
    candidate.exists().then(|| candidate.to_path_buf())
}

fn first_existing(candidates: &[PathBuf]) -> Option<PathBuf> {
    candidates.iter().find_map(|path| existing(path))
}

fn exe_candidates(program_files: &Path, relative: &str) -> Vec<PathBuf> {
    let primary = program_files.join(relative);
    let mut candidates = vec![primary];
    // 32-bit installs live under the sibling root next to the
    // resolved Program Files dir (only when it really is named
    // "Program Files", e.g. C:\Program Files).
    if program_files
        .file_name()
        .is_some_and(|name| name == "Program Files")
    {
        if let Some(parent) = program_files.parent() {
            candidates.push(parent.join("Program Files (x86)").join(relative));
        }
    }
    candidates
}

/// Detects installed browsers from explicit roots (testable without
/// touching the real user profile). Inclusion rule: exe found OR
/// profile dir exists. Deterministic spec order.
pub fn detect_installed_browsers(
    local_app_data: &Path,
    app_data: &Path,
    program_files: &Path,
) -> Vec<DetectedBrowser> {
    let specs: &[(
        &'static str,
        BrowserOrigin,
        BrowserKind,
        Vec<PathBuf>,
        PathBuf,
    )] = &[
        (
            "Zen Browser",
            BrowserOrigin::ArcZen,
            BrowserKind::Firefox,
            exe_candidates(program_files, r"Zen Browser\zen.exe"),
            app_data.join("zen"),
        ),
        (
            "Google Chrome",
            BrowserOrigin::ChromeEdge,
            BrowserKind::Chromium,
            exe_candidates(program_files, r"Google\Chrome\Application\chrome.exe"),
            local_app_data.join(r"Google\Chrome\User Data"),
        ),
        (
            "Microsoft Edge",
            BrowserOrigin::ChromeEdge,
            BrowserKind::Chromium,
            exe_candidates(program_files, r"Microsoft\Edge\Application\msedge.exe"),
            local_app_data.join(r"Microsoft\Edge\User Data"),
        ),
        (
            "Brave",
            BrowserOrigin::BravePrivacy,
            BrowserKind::Chromium,
            exe_candidates(
                program_files,
                r"BraveSoftware\Brave-Browser\Application\brave.exe",
            ),
            local_app_data.join(r"BraveSoftware\Brave-Browser\User Data"),
        ),
        (
            "Firefox",
            BrowserOrigin::FirefoxFloorp,
            BrowserKind::Firefox,
            exe_candidates(program_files, r"Mozilla Firefox\firefox.exe"),
            app_data.join(r"Mozilla\Firefox"),
        ),
        (
            "Floorp",
            BrowserOrigin::FirefoxFloorp,
            BrowserKind::Firefox,
            exe_candidates(program_files, r"Floorp\floorp.exe"),
            app_data.join("Floorp"),
        ),
        (
            "Vivaldi",
            BrowserOrigin::Vivaldi,
            BrowserKind::Chromium,
            {
                let mut candidates =
                    exe_candidates(program_files, r"Vivaldi\Application\vivaldi.exe");
                candidates.push(local_app_data.join(r"Vivaldi\Application\vivaldi.exe"));
                candidates
            },
            local_app_data.join(r"Vivaldi\User Data"),
        ),
    ];

    specs
        .iter()
        .filter_map(|(name, origin, kind, exe_paths, profile)| {
            let exe = first_existing(exe_paths);
            let profile_dir = existing(profile);
            if exe.is_some() || profile_dir.is_some() {
                Some(DetectedBrowser {
                    origin: *origin,
                    display_name: name,
                    exe_found: exe.is_some(),
                    profile_dir,
                    kind: *kind,
                })
            } else {
                None
            }
        })
        .collect()
}

/// Environment-rooted detection for the shell. Returns an empty list
/// when any root cannot be resolved (never guesses paths).
pub fn detect_installed_browsers_env() -> Vec<DetectedBrowser> {
    let Some(local_app_data) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) else {
        return Vec::new();
    };
    let Some(app_data) = std::env::var_os("APPDATA").map(PathBuf::from) else {
        return Vec::new();
    };
    let Some(program_files) = std::env::var_os("ProgramFiles").map(PathBuf::from) else {
        return Vec::new();
    };
    detect_installed_browsers(&local_app_data, &app_data, &program_files)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    struct TempRoots {
        root: PathBuf,
        local: PathBuf,
        app: PathBuf,
        program_files: PathBuf,
    }

    impl TempRoots {
        fn new(name: &str) -> Self {
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("clock after epoch")
                .as_nanos();
            let root = std::env::temp_dir().join(format!(
                "tessera-detect-test-{}-{name}-{nanos}",
                std::process::id()
            ));
            let roots = Self {
                local: root.join("local"),
                app: root.join("app"),
                program_files: root.join("Program Files"),
                root,
            };
            for dir in [&roots.local, &roots.app, &roots.program_files] {
                std::fs::create_dir_all(dir).expect("temp root");
            }
            roots
        }

        fn detect(&self) -> Vec<DetectedBrowser> {
            detect_installed_browsers(&self.local, &self.app, &self.program_files)
        }

        fn touch(&self, path: &Path) {
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent).expect("parent dir");
            }
            std::fs::write(path, b"marker").expect("marker file");
        }
    }

    impl Drop for TempRoots {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    #[test]
    fn empty_roots_detect_nothing_and_create_nothing() {
        let roots = TempRoots::new("empty");
        assert!(roots.detect().is_empty());
        // Existence-only: no files were created by detection.
        assert_eq!(std::fs::read_dir(&roots.local).expect("list").count(), 0);
        assert_eq!(std::fs::read_dir(&roots.app).expect("list").count(), 0);
    }

    #[test]
    fn exe_only_and_profile_only_are_both_included() {
        let roots = TempRoots::new("mixed");
        roots.touch(
            &roots
                .program_files
                .join(r"Google\Chrome\Application\chrome.exe"),
        );
        std::fs::create_dir_all(roots.app.join(r"Mozilla\Firefox")).expect("profile dir");
        let found = roots.detect();
        assert_eq!(found.len(), 2);
        let chrome = found
            .iter()
            .find(|b| b.display_name == "Google Chrome")
            .expect("chrome");
        assert!(chrome.exe_found);
        assert!(chrome.profile_dir.is_none());
        let firefox = found
            .iter()
            .find(|b| b.display_name == "Firefox")
            .expect("firefox");
        assert!(!firefox.exe_found);
        assert_eq!(
            firefox.profile_dir,
            Some(roots.app.join(r"Mozilla\Firefox"))
        );
    }

    #[test]
    fn x86_sibling_exe_is_found() {
        let roots = TempRoots::new("x86");
        // Only the sibling exists; primary Program Files path absent.
        roots.touch(
            &roots
                .root
                .join(r"Program Files (x86)\BraveSoftware\Brave-Browser\Application\brave.exe"),
        );
        let found = roots.detect();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].display_name, "Brave");
        assert!(found[0].exe_found);
        assert_eq!(found[0].origin, BrowserOrigin::BravePrivacy);
    }

    #[test]
    fn all_seven_specs_detectable_in_order() {
        let roots = TempRoots::new("all");
        for rel in [
            r"Zen Browser\zen.exe",
            r"Google\Chrome\Application\chrome.exe",
            r"Microsoft\Edge\Application\msedge.exe",
            r"BraveSoftware\Brave-Browser\Application\brave.exe",
            r"Mozilla Firefox\firefox.exe",
            r"Floorp\floorp.exe",
        ] {
            roots.touch(&roots.program_files.join(rel));
        }
        roots.touch(&roots.local.join(r"Vivaldi\Application\vivaldi.exe"));
        let names: Vec<&str> = roots.detect().iter().map(|b| b.display_name).collect();
        assert_eq!(
            names,
            [
                "Zen Browser",
                "Google Chrome",
                "Microsoft Edge",
                "Brave",
                "Firefox",
                "Floorp",
                "Vivaldi"
            ]
        );
    }

    #[test]
    fn stable_ids_and_origin_groups_are_exact_per_browser() {
        let roots = TempRoots::new("stable");
        for rel in [
            r"Zen Browser\zen.exe",
            r"Google\Chrome\Application\chrome.exe",
            r"Microsoft\Edge\Application\msedge.exe",
            r"BraveSoftware\Brave-Browser\Application\brave.exe",
            r"Mozilla Firefox\firefox.exe",
            r"Floorp\floorp.exe",
        ] {
            roots.touch(&roots.program_files.join(rel));
        }
        roots.touch(&roots.local.join(r"Vivaldi\Application\vivaldi.exe"));
        let found = roots.detect();
        let ids: Vec<&str> = found.iter().map(|b| b.stable_id()).collect();
        assert_eq!(
            ids,
            ["zen", "chrome", "edge", "brave", "firefox", "floorp", "vivaldi"],
            "each detected browser carries its own stable id"
        );
        let groups: Vec<&str> = found.iter().map(|b| origin_group_id(b.origin)).collect();
        assert_eq!(
            groups,
            [
                "arczen",
                "chromeedge",
                "chromeedge",
                "braveprivacy",
                "firefoxfloorp",
                "firefoxfloorp",
                "vivaldi"
            ],
            "grouped origin mapping stays available for familiar-layout purposes"
        );
        // Ids are unique per browser within one detection.
        let mut sorted = ids.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), ids.len(), "stable ids never collide: {ids:?}");
    }

    #[test]
    fn marker_profile_contents_stay_untouched() {
        let roots = TempRoots::new("untouched");
        let profile = roots.local.join(r"Google\Chrome\User Data");
        std::fs::create_dir_all(&profile).expect("profile");
        let precious = profile.join("Bookmarks");
        std::fs::write(&precious, b"do-not-read-or-modify").expect("marker");
        let found = roots.detect();
        assert_eq!(found.len(), 1);
        assert_eq!(
            std::fs::read(&precious).expect("still readable"),
            b"do-not-read-or-modify"
        );
    }
}
