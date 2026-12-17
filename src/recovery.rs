//! Recovery copies: while a plan has unsaved changes, a copy is kept in the app's own settings
//! folder, so that a crash or a power cut loses half a minute of work at most.
//!
//! Every window has a session: a lock file that it holds for as long as it runs, and beside it the
//! copy, if there is one. The system lets go of the lock when the program ends, however it ends. So
//! a copy whose lock is free was left behind, and one whose lock is held belongs to another window.

use crate::files::{read_limited, write_safely};
use crate::model::Plan;
use serde::{Deserialize, Serialize};
use std::fs::{self, File, OpenOptions};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime};

/// How often the copy is brought up to date.
pub const EVERY: Duration = Duration::from_secs(30);
/// Odds and ends from sessions that ended badly are cleared away after this long.
const STALE: Duration = Duration::from_secs(24 * 60 * 60);
const FORMAT: u32 = 1;

/// When a file was last changed (ms since 1970) and its size: enough to notice that it is different.
pub type Stamp = (u64, u64);

pub fn stamp(path: &Path) -> Option<Stamp> {
    let m = fs::metadata(path).ok()?;
    let at = m.modified().ok()?.duration_since(SystemTime::UNIX_EPOCH).ok()?;
    Some((at.as_millis() as u64, m.len()))
}

/// The plan file that a copy belongs to, as it was when the plan was opened or last saved.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Origin {
    pub path: Option<PathBuf>,
    pub stamp: Option<Stamp>,
}

/// What a recovery file holds.
#[derive(Serialize, Deserialize)]
struct Copy {
    recovery: u32,
    /// Local time, for people.
    saved: String,
    origin: Origin,
    plan: serde_json::Value,
}

/// A copy that some earlier session left behind. Its lock is held, so no other window offers it.
pub struct Found {
    file: PathBuf,
    lock_path: PathBuf,
    _lock: File,
    pub saved: String,
    pub origin: Origin,
    /// The plan, or why it cannot be read.
    pub plan: Result<Plan, String>,
}

impl Found {
    pub fn name(&self) -> String {
        let name = self.origin.path.as_ref().and_then(|p| p.file_name());
        name.map_or("Untitled plan".into(), |n| n.to_string_lossy().into_owned())
    }

    /// Delete the copy for good.
    pub fn delete(self) -> Result<(), String> {
        fs::remove_file(&self.file).map_err(|e| e.to_string())?;
        let _ = fs::remove_file(&self.lock_path);
        Ok(())
    }
}

enum Job {
    /// Write a copy, and once it is safely there delete the one it was recovered from.
    Write(Box<Plan>, Origin, Option<Box<Found>>),
    Clear,
}

/// This window's own copy.
pub struct Session {
    lock_path: PathBuf,
    _lock: File,
    jobs: Option<Sender<Job>>,
    errors: Receiver<String>,
    writer: Option<JoinHandle<()>>,
    /// The plan as last copied.
    copied: Option<Plan>,
    due: Option<Instant>,
}

impl Session {
    pub fn start(folder: &Path) -> Result<Session, String> {
        make_folder(folder).map_err(|e| e.to_string())?;
        let id = format!("{}-{}", chrono::Local::now().format("%Y%m%d-%H%M%S%3f"), std::process::id());
        let lock_path = folder.join(format!("{id}.lock"));
        let lock = OpenOptions::new().write(true).create_new(true).open(&lock_path).map_err(|e| e.to_string())?;
        lock.try_lock().map_err(|e| e.to_string())?;
        let file = folder.join(format!("{id}.json"));
        let (jobs, todo) = channel();
        let (failed, errors) = channel();
        // Writing waits for the disk, so it must not happen on the thread that draws the window.
        let writer = std::thread::spawn(move || {
            for job in todo {
                let done = match job {
                    Job::Write(plan, origin, from) => write(&file, &plan, origin).map(|()| {
                        if let Some(f) = from {
                            let _ = f.delete();
                        }
                    }),
                    Job::Clear => match fs::remove_file(&file) {
                        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
                        _ => Ok(()),
                    },
                };
                if let Err(e) = done {
                    let _ = failed.send(e);
                }
            }
        });
        Ok(Session { lock_path, _lock: lock, jobs: Some(jobs), errors, writer: Some(writer), copied: None, due: None })
    }

    fn send(&self, job: Job) {
        if let Some(jobs) = &self.jobs {
            let _ = jobs.send(job);
        }
    }

    /// Call often. Keeps the copy up to date while the plan has unsaved changes and deletes it once
    /// it has none. Returns how long until there is something to do again.
    pub fn keep(&mut self, plan: &Plan, origin: &Origin, unsaved: bool, now: Instant) -> Option<Duration> {
        if !unsaved {
            self.due = None;
            if self.copied.take().is_some() {
                self.send(Job::Clear);
            }
            return None;
        }
        let due = *self.due.get_or_insert(now + EVERY);
        if now >= due {
            self.due = Some(now + EVERY);
            if self.copied.as_ref() != Some(plan) {
                self.send(Job::Write(Box::new(plan.clone()), origin.clone(), None));
                self.copied = Some(plan.clone());
            }
        }
        self.due.map(|d| d.saturating_duration_since(now))
    }

    /// Take over a copy that was recovered: it is written as this window's own straight away.
    pub fn adopt(&mut self, plan: &Plan, found: Found) {
        self.send(Job::Write(Box::new(plan.clone()), found.origin.clone(), Some(Box::new(found))));
        self.copied = Some(plan.clone());
    }

    /// Why the latest copy could not be written, if that went wrong.
    pub fn error(&mut self) -> Option<String> {
        let e = self.errors.try_iter().last()?;
        // Try again when the next one is due.
        self.copied = self.copied.take().map(|_| Plan::default());
        Some(e)
    }

    /// The window closes normally and nothing is left to recover.
    pub fn finish(mut self) {
        self.send(Job::Clear);
        self.wait();
        let _ = fs::remove_file(&self.lock_path);
    }

    fn wait(&mut self) {
        self.jobs = None;
        if let Some(w) = self.writer.take() {
            let _ = w.join();
        }
    }
}

impl Drop for Session {
    /// Without `finish` (after a crash in the program, say) the copy stays for the next start.
    fn drop(&mut self) {
        self.wait();
    }
}

/// The folder is for this user only, where the system can be told so.
fn make_folder(folder: &Path) -> std::io::Result<()> {
    let mut b = fs::DirBuilder::new();
    b.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        b.mode(0o700);
    }
    b.create(folder)
}

fn write(file: &Path, plan: &Plan, origin: Origin) -> Result<(), String> {
    let plan = serde_json::from_str(&plan.to_json()?).map_err(|e| e.to_string())?;
    // A path that is not valid text cannot be stored; the plan matters more than its name.
    let origin = if origin.path.as_ref().is_some_and(|p| p.to_str().is_none()) { Origin::default() } else { origin };
    let saved = chrono::Local::now().format("%Y-%m-%d %H:%M").to_string();
    let text = serde_json::to_string(&Copy { recovery: FORMAT, saved, origin, plan }).map_err(|e| e.to_string())?;
    write_safely(file, text)
}

/// The copies that earlier sessions left behind, newest first.
pub fn left_behind(folder: &Path) -> Vec<Found> {
    let Ok(entries) = fs::read_dir(folder) else { return Vec::new() };
    let mut files: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    // Names start with the time.
    files.sort();
    files.reverse();
    let mut found = Vec::new();
    for file in files {
        match file.extension().and_then(|e| e.to_str()) {
            Some("json") => found.extend(claim(file)),
            Some("lock") if is_stale(&file) && !file.with_extension("json").exists() && free(&file).is_some() => {
                let _ = fs::remove_file(&file);
            }
            Some("tmp") if is_stale(&file) => {
                let _ = fs::remove_file(&file);
            }
            _ => {}
        }
    }
    found
}

fn is_stale(file: &Path) -> bool {
    let age = fs::metadata(file).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok());
    age.is_some_and(|a| a > STALE)
}

/// The lock, if no running window holds it.
fn free(lock: &Path) -> Option<File> {
    let f = OpenOptions::new().write(true).create(true).truncate(false).open(lock).ok()?;
    f.try_lock().ok()?;
    Some(f)
}

fn claim(file: PathBuf) -> Option<Found> {
    let lock_path = file.with_extension("lock");
    let lock = free(&lock_path)?;
    // Its window may have closed normally just now.
    if !file.exists() {
        let _ = fs::remove_file(&lock_path);
        return None;
    }
    let copy = read_limited(&file).and_then(|t| serde_json::from_str::<Copy>(&t).map_err(|e| e.to_string()));
    let (saved, origin, plan) = match copy {
        Ok(c) if c.recovery > FORMAT => (c.saved, c.origin, Err("it was made by a newer version".into())),
        // The same checks as for any plan file.
        Ok(c) => (c.saved, c.origin, Plan::from_json(&c.plan.to_string())),
        Err(e) => (String::new(), Origin::default(), Err(e)),
    };
    Some(Found { file, lock_path, _lock: lock, saved, origin, plan })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::tests::folder;

    fn names(dir: &Path) -> Vec<String> {
        fs::read_dir(dir).expect("lists").map(|e| e.expect("entry").file_name().to_string_lossy().into_owned()).collect()
    }

    /// A session that ended without closing normally, with a copy of the model home.
    fn crash(dir: &Path, origin: &Origin) {
        let mut s = Session::start(dir).expect("starts");
        let now = Instant::now();
        s.keep(&Plan::sample(), origin, true, now);
        s.keep(&Plan::sample(), origin, true, now + EVERY);
    }

    #[test]
    fn a_copy_left_by_a_crash_is_found_with_its_plan_and_name() {
        let dir = folder("recovery-crash");
        let origin = Origin { path: Some(dir.join("home.fplan")), stamp: Some((5, 6)) };
        crash(&dir, &origin);
        let found = left_behind(&dir);
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].name().as_str(), &found[0].origin), ("home.fplan", &origin));
        assert_eq!(found[0].plan.as_ref().expect("reads"), &Plan::sample());
        assert!(left_behind(&dir).is_empty(), "a second window does not offer it at the same time");
        drop(found);
        assert_eq!(left_behind(&dir).len(), 1, "deciding later keeps it");
        left_behind(&dir).remove(0).delete().expect("deletes");
        assert!(names(&dir).is_empty());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_window_that_is_still_open_is_left_alone() {
        let dir = folder("recovery-two");
        let mut a = Session::start(&dir).expect("starts");
        let now = Instant::now();
        a.keep(&Plan::sample(), &Origin::default(), true, now);
        a.keep(&Plan::sample(), &Origin::default(), true, now + EVERY);
        a.wait();
        assert_eq!(names(&dir).len(), 2, "its lock and its copy");
        assert!(left_behind(&dir).is_empty());
        let b = Session::start(&dir).expect("starts beside it");
        b.finish();
        assert_eq!(names(&dir).len(), 2, "closing one window does not touch the other's copy");
        drop(a);
        assert_eq!(left_behind(&dir).len(), 1);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn saving_or_closing_removes_the_copy() {
        let dir = folder("recovery-clear");
        let (plan, origin, now) = (Plan::sample(), Origin::default(), Instant::now());
        let mut s = Session::start(&dir).expect("starts");
        assert_eq!(s.keep(&plan, &origin, true, now), Some(EVERY), "nothing is written before it is due");
        s.keep(&plan, &origin, true, now + EVERY);
        assert_eq!(s.keep(&plan, &origin, false, now + EVERY), None);
        s.wait();
        assert_eq!(names(&dir).len(), 1, "only the lock");
        drop(s);

        let mut s = Session::start(&dir).expect("starts");
        s.keep(&plan, &origin, true, now);
        s.keep(&plan, &origin, true, now + EVERY);
        s.finish();
        assert!(left_behind(&dir).is_empty());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_recovered_copy_is_replaced_by_the_new_windows_own() {
        let dir = folder("recovery-adopt");
        crash(&dir, &Origin::default());
        let found = left_behind(&dir).remove(0);
        let mut s = Session::start(&dir).expect("starts");
        s.adopt(&Plan::sample(), found);
        // A second crash straight after recovering still leaves exactly one copy.
        drop(s);
        assert_eq!(left_behind(&dir).len(), 1);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_damaged_copy_is_listed_as_one() {
        let dir = folder("recovery-damaged");
        fs::write(dir.join("20260101-1.json"), "{ not finis").expect("writes");
        let found = left_behind(&dir);
        assert!(found[0].plan.is_err());
        let _ = fs::remove_dir_all(dir);
    }
}
