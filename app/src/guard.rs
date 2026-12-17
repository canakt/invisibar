//! Protects against a crash loop. If a Windows update ever makes Explorer crash because of our DLL, Windows
//! restarts Explorer, we would load the DLL again, and so on. So give up when that happens repeatedly.
use std::time::{Duration, Instant};

const TOO_SOON: Duration = Duration::from_secs(30);
const MAX_CRASHES: u32 = 2;

#[derive(Default)]
pub struct CrashGuard {
    last: Option<(u32, Instant)>,
    crashes: u32,
}

impl CrashGuard {
    /// Call before touching the Explorer process `pid`. Returns false if it should be left alone.
    pub fn allows(&mut self, pid: u32, now: Instant) -> bool {
        match self.last {
            Some((last, _)) if last == pid => return true,
            Some((_, at)) if now.duration_since(at) < TOO_SOON => self.crashes += 1,
            _ => self.crashes = 0,
        }
        self.last = Some((pid, now));
        if self.crashes < MAX_CRASHES {
            return true;
        }
        self.crashes = 0;
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(steps: &[(u32, u64)]) -> Vec<bool> {
        let start = Instant::now();
        let mut guard = CrashGuard::default();
        steps.iter().map(|&(pid, seconds)| guard.allows(pid, start + Duration::from_secs(seconds))).collect()
    }

    #[test]
    fn gives_up_when_explorer_keeps_dying_right_away() {
        assert_eq!(run(&[(1, 0), (2, 5), (3, 10)]), [true, true, false]);
    }

    #[test]
    fn occasional_restarts_are_fine() {
        assert_eq!(run(&[(1, 0), (2, 5), (3, 100), (4, 105), (5, 500)]), [true; 5]);
    }

    #[test]
    fn repeated_changes_in_the_same_explorer_are_fine() {
        assert_eq!(run(&[(1, 0), (1, 1), (1, 2), (1, 3), (1, 4)]), [true; 5]);
    }

    #[test]
    fn can_be_switched_on_again_by_hand() {
        assert_eq!(run(&[(1, 0), (2, 5), (3, 10), (3, 60)]), [true, true, false, true]);
    }
}
