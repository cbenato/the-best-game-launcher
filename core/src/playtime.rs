//! Play time: recognizes the process of a game opened by the launcher.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq)]
pub struct Process {
    pub pid: u32,
    pub parent: u32,
    pub exe: PathBuf,
}

/// What to look for after opening an item.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Watch {
    /// Program opened directly.
    pub exe: Option<PathBuf>,
    /// Game folder, when the store is what opens it.
    pub dir: Option<PathBuf>,
    /// Processes that existed before opening: not from this game.
    pub before: HashSet<u32>,
}

/// Programs that live in the game folder but are not the game.
const NOT_GAME: &[&str] = &["crash", "report", "service", "anticheat", "easyanti", "unins", "redist"];

/// Folders with programs of all kinds: being in them says nothing.
const SHARED: &[&str] =
    &["downloads", "desktop", "documents", "program files", "program files (x86)", "games", "jogos", "bin", "applications"];

fn lower(path: &Path) -> String {
    path.to_string_lossy().to_lowercase().replace('/', "\\").trim_end_matches('\\').into()
}

fn is_shared(dir: &str) -> bool {
    !dir.contains('\\') || dir.contains(r":\windows") || dir.rsplit('\\').next().is_some_and(|d| SHARED.contains(&d))
}

fn is_helper(p: &Process) -> bool {
    let name = p.exe.file_stem().unwrap_or_default().to_string_lossy().to_lowercase();
    NOT_GAME.iter().any(|w| name.contains(w))
}

impl Watch {
    pub fn can_track(&self) -> bool {
        self.exe.is_some() || self.dir.is_some()
    }

    /// Game processes: the program, whatever is in its folder and the children of both.
    pub fn running(&self, all: &[Process]) -> HashSet<u32> {
        let exe = self.exe.as_deref().map(lower);
        let dir = self
            .dir
            .as_deref()
            .or_else(|| self.exe.as_deref()?.parent())
            .map(lower)
            .filter(|d| !is_shared(d))
            .map(|d| d + "\\");
        let fresh: Vec<&Process> = all.iter().filter(|p| !self.before.contains(&p.pid)).collect();
        let mut found: HashSet<u32> = fresh
            .iter()
            .filter(|p| {
                let path = lower(&p.exe);
                exe.as_ref() == Some(&path) || (dir.as_ref().is_some_and(|d| path.starts_with(d)) && !is_helper(p))
            })
            .map(|p| p.pid)
            .collect();
        loop {
            let children: Vec<u32> = fresh
                .iter()
                .filter(|p| found.contains(&p.parent) && !found.contains(&p.pid) && !is_helper(p))
                .map(|p| p.pid)
                .collect();
            if children.is_empty() {
                return found;
            }
            found.extend(children);
        }
    }

    /// What has to end to close the game: its processes and everything they opened, helpers included.
    pub fn tree(&self, all: &[Process]) -> HashSet<u32> {
        let mut found = self.running(all);
        loop {
            let before = found.len();
            let children = all.iter().filter(|p| found.contains(&p.parent) && !self.before.contains(&p.pid)).map(|p| p.pid);
            found.extend(children.collect::<Vec<_>>());
            if found.len() == before {
                return found;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(pid: u32, parent: u32, exe: &str) -> Process {
        Process { pid, parent, exe: exe.into() }
    }

    #[test]
    fn finds_game_started_by_a_store() {
        let watch = Watch { dir: Some(r"D:\Steam\common\Game".into()), before: HashSet::from([9]), ..Watch::default() };
        let all = [
            p(1, 0, r"C:\Steam\steam.exe"),
            p(2, 1, r"d:\steam\common\game\bin\game.exe"),
            p(3, 2, r"D:\Steam\common\Game\UnityCrashHandler64.exe"),
            p(4, 1, r"D:\Steam\common\Game 2\other.exe"),
            p(9, 1, r"D:\Steam\common\Game\old.exe"),
        ];
        assert_eq!(watch.running(&all), HashSet::from([2]));
    }

    #[test]
    fn follows_children_of_a_program() {
        let watch = Watch { exe: Some(r"C:\Windows\System32\starter.exe".into()), ..Watch::default() };
        let all = [
            p(1, 0, r"C:\Windows\System32\starter.exe"),
            p(2, 1, r"D:\Game\game.exe"),
            p(3, 2, r"D:\Game\render.exe"),
            p(4, 0, r"C:\Windows\System32\other.exe"),
        ];
        assert_eq!(watch.running(&all), HashSet::from([1, 2, 3]), "the Windows folder does not count");
        assert_eq!(watch.running(&all[1..]), HashSet::new());
    }

    #[test]
    fn closing_takes_the_helpers_of_the_game_only() {
        let watch = Watch { dir: Some(r"D:\Games\Game".into()), before: HashSet::from([1, 9]), ..Watch::default() };
        let all = [
            p(1, 0, r"C:\Steam\steam.exe"),
            p(2, 1, r"D:\Games\Game\game.exe"),
            p(3, 2, r"D:\Games\Game\CrashHandler.exe"),
            p(4, 3, r"C:\Windows\System32\conhost.exe"),
            p(5, 1, r"C:\Other\other.exe"),
            // Already open before the game, which got the number of its old parent.
            p(9, 2, r"C:\Other\old.exe"),
        ];
        assert_eq!(watch.tree(&all), HashSet::from([2, 3, 4]));
        assert_eq!(watch.tree(&all[..1]), HashSet::new(), "a closed game has nothing to end");
    }

    #[cfg(windows)]
    #[test]
    fn launcher_that_closes_after_opening_the_game() {
        let watch = Watch { exe: Some(r"C:\Local\Tibia\Tibia.exe".into()), ..Watch::default() };
        assert_eq!(watch.running(&[p(7, 99, r"C:\Local\Tibia\packages\bin\client.exe")]), HashSet::from([7]));
        assert!(!Watch::default().can_track());
    }
}
