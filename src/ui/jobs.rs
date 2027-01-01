//! Angenommene Arbeit, die beim Beenden nicht verloren gehen darf.

use std::cell::RefCell;
use std::rc::Rc;

use futures::channel::oneshot;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Job {
    Capture,
    Rename,
    Delete,
    Edit,
    Copy,
    /// Die Dateien zu einem Herausziehen.
    Drag,
    Settings,
}

/// Alle offenen Aufträge. Klone teilen sich denselben Stand.
#[derive(Clone, Default)]
pub struct Jobs(Rc<RefCell<Inner>>);

#[derive(Default)]
struct Inner {
    started: u64,
    open: Vec<(u64, Job)>,
    closed: bool,
    /// Wie oft schon geschlossen wurde.
    closings: u64,
    /// Seit dem letzten `close` ist ein Auftrag gescheitert.
    failed: bool,
    on_settled: Vec<oneshot::Sender<()>>,
    on_closed: Vec<oneshot::Sender<()>>,
}

impl Jobs {
    /// Meldet einen Auftrag an. Er endet, wenn der `JobGuard` verworfen wird.
    /// `None`, solange beendet wird: Dann darf die Arbeit nicht beginnen.
    pub fn start(&self, job: Job) -> Option<JobGuard> {
        let mut inner = self.0.borrow_mut();
        if inner.closed {
            return None;
        }
        inner.started += 1;
        let id = inner.started;
        inner.open.push((id, job));
        Some(JobGuard {
            jobs: self.clone(),
            id,
            closings: inner.closings,
        })
    }

    /// Wie viele Aufträge es insgesamt gab.
    pub(super) fn started(&self) -> u64 {
        self.0.borrow().started
    }

    /// Die offenen Aufträge, jede Art einmal.
    pub(super) fn pending(&self) -> Vec<Job> {
        let mut kinds = Vec::new();
        for (_, job) in &self.0.borrow().open {
            if !kinds.contains(job) {
                kinds.push(*job);
            }
        }
        kinds
    }

    /// Nimmt nichts Neues mehr an.
    pub(super) fn close(&self) {
        let mut inner = self.0.borrow_mut();
        inner.closed = true;
        inner.closings += 1;
        inner.failed = false;
        wake(&mut inner.on_closed);
    }

    /// Nimmt wieder Aufträge an, das Beenden ist abgeblasen.
    pub(super) fn reopen(&self) {
        self.0.borrow_mut().closed = false;
    }

    pub(super) fn is_closed(&self) -> bool {
        self.0.borrow().closed
    }

    /// Hält ein laufendes Beenden auf, damit eine Meldung noch zu sehen ist. Ohne
    /// eines hat es keine Wirkung.
    pub(super) fn fail(&self) {
        self.0.borrow_mut().failed = true;
    }

    pub(super) fn has_failed(&self) -> bool {
        self.0.borrow().failed
    }

    /// Wartet, bis kein Auftrag mehr offen ist.
    pub(super) async fn settled(&self) {
        loop {
            let ended = {
                let mut inner = self.0.borrow_mut();
                if inner.open.is_empty() {
                    return;
                }
                let (sender, receiver) = oneshot::channel();
                inner.on_settled.push(sender);
                receiver
            };
            ended.await.ok();
        }
    }
}

fn wake(waiting: &mut Vec<oneshot::Sender<()>>) {
    for sender in waiting.drain(..) {
        // Scheitert nur, wenn niemand mehr wartet.
        sender.send(()).ok();
    }
}

/// Ein offener Auftrag.
pub struct JobGuard {
    jobs: Jobs,
    id: u64,
    /// Stand von `Inner::closings` beim Anmelden.
    closings: u64,
}

impl JobGuard {
    /// Ob seit dem Anmelden beendet werden sollte. Das bleibt so, auch wenn das
    /// Beenden inzwischen abgeblasen ist.
    pub(super) fn is_cancelled(&self) -> bool {
        self.jobs.0.borrow().closings != self.closings
    }

    /// Wartet, bis `is_cancelled` gilt.
    pub(super) async fn cancelled(&self) {
        let closed = {
            let (sender, receiver) = oneshot::channel();
            if self.is_cancelled() {
                return;
            }
            self.jobs.0.borrow_mut().on_closed.push(sender);
            receiver
        };
        closed.await.ok();
    }

    /// Vermerkt, dass der Auftrag gescheitert ist.
    pub fn fail(&self) {
        self.jobs.fail();
    }
}

impl Drop for JobGuard {
    fn drop(&mut self) {
        let mut inner = self.jobs.0.borrow_mut();
        inner.open.retain(|(id, _)| *id != self.id);
        if inner.open.is_empty() {
            wake(&mut inner.on_settled);
        }
    }
}
