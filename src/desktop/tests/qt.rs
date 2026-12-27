//! Run against a standalone QTextEdit, without opening Telegram or using an account.
use super::*;
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdout, Command, Stdio};

const EDITOR: &str = r#"
import sys, json, threading
from PySide6.QtWidgets import QApplication, QTextEdit, QWidget, QVBoxLayout
from PySide6.QtCore import QObject, QTimer, Signal
from PySide6.QtGui import QTextCursor
class Compose(QTextEdit):
    pass
class Feed(QObject):
    command=Signal(str)
app=QApplication([])
host=QWidget()
host.resize(540,115)
host.setWindowTitle("Sloga - Qt input test")
edit=Compose(host)
QVBoxLayout(host).addWidget(edit)
edit.setAcceptRichText(False)
host.show()
host.activateWindow()
edit.setFocus()
feed=Feed()
def update(line):
    if line=='quit':
        app.quit()
        return
    value=json.loads(line)
    if value is not None:
        edit.setPlainText(value)
        edit.moveCursor(QTextCursor.MoveOperation.End)
    print(json.dumps(edit.toPlainText()),flush=True)
feed.command.connect(update)
def read():
    for line in sys.stdin:
        feed.command.emit(line.strip())
    feed.command.emit('quit')
threading.Thread(target=read,daemon=True).start()
QTimer.singleShot(40000,app.quit)
app.exec()
"#;

struct Fixture {
    child: Child,
    out: BufReader<ChildStdout>,
}
impl Drop for Fixture {
    fn drop(&mut self) {
        self.child.stdin.take();
        let _ = self.child.wait();
    }
}
impl Fixture {
    fn line(&mut self, text: Option<&str>) -> String {
        writeln!(
            self.child.stdin.as_mut().unwrap(),
            "{}",
            serde_json::to_string(&text).unwrap()
        )
        .unwrap();
        let mut data = String::new();
        self.out.read_line(&mut data).unwrap();
        serde_json::from_str(&data).expect("Qt did not report its own value")
    }
    fn focused(&self) -> Option<HWND> {
        let mut pid = 0;
        unsafe {
            let hwnd = GetForegroundWindow();
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            (pid == self.child.id()).then_some(hwnd)
        }
    }
}

#[test]
#[ignore = "set SLOGA_QT_PYTHON to a Python with PySide6 and use an interactive Windows desktop"]
fn qt_compose() {
    let Ok(python) = std::env::var("SLOGA_QT_PYTHON") else {
        return;
    };
    wait_for_idle_desktop();
    let mut child = Command::new(python)
        .args(["-u", "-c", EDITOR])
        .env("PYTHONIOENCODING", "utf-8")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let out = BufReader::new(child.stdout.take().unwrap());
    let mut qt = Fixture { child, out };
    let app = App::new(None).unwrap();
    let mut cfg = app.config();
    cfg.motion = false;
    cfg.switch_layout = false;
    app.set(cfg).unwrap();
    let _com = TestCom::start();
    let uia: IUIAutomation =
        unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).unwrap() };
    for (input, job, expected) in [
        ("привет ", Job::Boundary, "Привет "),
        ("что то не то ", Job::Boundary, "Что-то не то "),
        ("а ну ка покажи", Job::Pause, "А ну-ка покажи"),
        ("привет кто то есть", Job::Pause, "Привет, кто-то есть"),
        ("xnj nj yt nj ", Job::Boundary, "Что-то не то "),
        ("Z nt,z k.,k. ", Job::Boundary, "Я тебя люблю "),
        ("рщц фку нщг ", Job::Boundary, "How are you "),
        ("ривет ", Job::Boundary, "Привет "),
        ("мы поехал домой ", Job::Boundary, "Мы поехали домой "),
        ("я хочу написат ", Job::Boundary, "Я хочу написать "),
        ("она пришл домой", Job::Pause, "Она пришла домой"),
        ("Привет мир как дела", Job::Pause, "Привет, мир! Как дела?"),
        (
            "Привет, мир ка кдела?",
            Job::Pause,
            "Привет, мир! Как дела?",
        ),
        (
            "Привет, мир ка кдела ",
            Job::Boundary,
            "Привет, мир как дела ",
        ),
        ("Я сегодян ", Job::Boundary, "Я сегодня "),
        (
            "Я думаю что сегодян всё получится",
            Job::Pause,
            "Я думаю, что сегодня всё получится",
        ),
        ("првет кка длеа ", Job::Boundary, "Привет как дела "),
        (
            "В тг прохо работает пунктуция",
            Job::Pause,
            "В тг плохо работает пунктуация",
        ),
        (
            "Привет как дела что делаешь",
            Job::Pause,
            "Привет, как дела? Что делаешь?",
        ),
        (
            "Привет как дела\nя думаю что сегодян всё получится",
            Job::Pause,
            "Привет как дела\nЯ думаю, что сегодня всё получится",
        ),
        ("👋 привет как дела", Job::Pause, "👋 Привет, как дела?"),
        (
            "Саша \u{fffc} я сегодян дома",
            Job::Pause,
            "Саша \u{fffc} я сегодня дома",
        ),
    ] {
        assert_eq!(qt.line(Some(input)), input);
        let hwnd = (0..60)
            .find_map(|_| {
                std::thread::sleep(Duration::from_millis(45));
                qt.focused()
            })
            .expect("Qt test window is not active");
        let el = unsafe { uia.GetFocusedElement() }.unwrap();
        assert_eq!(
            unsafe { el.CurrentProcessId().unwrap() } as u32,
            qt.child.id()
        );
        // Emulate an overrun: the only notification left concerns the final keystroke.
        let mut session = Session {
            hwnd: hwnd.0 as isize,
            count: 1,
            ..Default::default()
        };
        let result = session.apply_in(&app, &uia, job, TELEGRAM, |_| {});
        assert_eq!(qt.line(None), expected, "Qt edit: {input}");
        result.expect("Qt verification failed");
        assert_eq!(qt.focused(), Some(hwnd));
        session
            .apply_in(&app, &uia, Job::Undo, TELEGRAM, |_| {})
            .expect("Qt undo failed");
        assert_eq!(qt.line(None), input, "Qt undo: {input}");
    }
    // A shifted key is a timing hint. The actual punctuation must come from Qt.
    {
        let hwnd = qt.focused().unwrap();
        qt.line(Some("превет "));
        let mut session = Session::default();
        let now = Instant::now();
        session.signal(
            Signal {
                action: Action::PossibleEnd,
                hwnd: hwnd.0 as isize,
                stamp: 0,
                now,
            },
            app.state(true).1,
        );
        let (_, job) = session.pending.take().unwrap();
        assert!(
            session
                .apply_in(&app, &uia, job, TELEGRAM, |_| {})
                .is_none()
        );
        assert_eq!(qt.line(None), "превет ");
        session.follow_up(job);
        let (due, job) = session.pending.take().unwrap();
        assert!(matches!(job, Job::Pause));
        assert_eq!(due.duration_since(now).as_millis(), 180);
    }
    // Exercise the real UI Automation read, write and confirmation path.
    // Time only the interval from a populated field to the verified result.
    if std::env::var("SLOGA_MEASURE").as_deref() == Ok("1") {
        use crate::tests::cpu_time;
        use crate::timing::Speed;
        let hwnd = qt.focused().unwrap();
        let start = Instant::now();
        let cpu = cpu_time();
        let mut edits = 0;
        for speed in [
            Speed::Adaptive,
            Speed::Fast,
            Speed::Instant,
            Speed::Calm,
            Speed::Manual,
        ] {
            let mut cfg = app.config();
            cfg.speed = speed;
            app.set(cfg).unwrap();
            let timing = app.state(true).1;
            for (action, raw, fixed) in [
                (Action::Space, "превет ", "Привет "),
                (Action::PossibleEnd, "превет как дела?", "Привет, как дела?"),
                (
                    Action::Edit,
                    "я думаю что всё получится",
                    "Я думаю, что всё получится",
                ),
            ] {
                let mut samples = Vec::new();
                let mut planned = 0;
                for _ in 0..5 {
                    assert_eq!(qt.focused(), Some(hwnd));
                    qt.line(Some(raw));
                    let mut session = Session::default();
                    let now = Instant::now();
                    session.signal(
                        Signal {
                            action,
                            hwnd: hwnd.0 as isize,
                            stamp: 0,
                            now,
                        },
                        timing,
                    );
                    let (at, job) = session.pending.take().unwrap();
                    planned = at.duration_since(now).as_millis();
                    std::thread::sleep(at.saturating_duration_since(Instant::now()));
                    session
                        .apply_in(&app, &uia, job, TELEGRAM, |_| {})
                        .expect("timed correction");
                    edits += 1;
                    samples.push(now.elapsed().as_millis());
                    assert_eq!(qt.line(None), fixed);
                }
                samples.sort_unstable();
                eprintln!(
                    "{speed:?} {action:?} scheduled={planned}ms median={}ms",
                    samples[2]
                );
            }
        }
        let elapsed = start.elapsed().as_secs_f64();
        let processor = (cpu_time() - cpu).as_secs_f64();
        let cores = std::thread::available_parallelism().unwrap().get();
        eprintln!(
            "{edits} replacements in {elapsed:.2}s, engine CPU {processor:.3}s / {cores} logical processors = {:.3}%",
            processor * 100. / elapsed / cores as f64
        );
        let mut cfg = app.config();
        cfg.speed = Speed::Adaptive;
        app.set(cfg).unwrap();
    }
    // Consecutive edits in one draft, followed by two Shift taps.
    let hwnd = qt.focused().unwrap();
    let mut session = Session::default();
    let delay = app.state(true).1;
    for (text, action, expected) in [
        ("привет ", Action::Space, "Привет "),
        (
            "Привет саша я сегодян ",
            Action::Space,
            "Привет Саша я сегодня ",
        ),
        (
            "Привет Саша я сегодня думаю что всё получится",
            Action::Edit,
            "Привет, Саша, я сегодня думаю, что всё получится",
        ),
    ] {
        assert_eq!(qt.focused(), Some(hwnd));
        qt.line(Some(text));
        let now = Instant::now();
        session.signal(
            Signal {
                action,
                hwnd: hwnd.0 as isize,
                stamp: 0,
                now,
            },
            delay,
        );
        let (due, job) = session.pending.take().unwrap();
        std::thread::sleep(due.saturating_duration_since(Instant::now()));
        assert_eq!(qt.focused(), Some(hwnd));
        session
            .apply_in(&app, &uia, job, TELEGRAM, |_| {})
            .expect("Correction during continuous typing");
        assert_eq!(qt.line(None), expected);
    }
    for action in [
        Action::ShiftDown,
        Action::ShiftUp,
        Action::ShiftDown,
        Action::ShiftUp,
    ] {
        session.signal(
            Signal {
                action,
                hwnd: hwnd.0 as isize,
                stamp: 0,
                now: Instant::now(),
            },
            delay,
        );
    }
    assert_eq!(qt.focused(), Some(hwnd));
    let (_, job) = session.pending.take().unwrap();
    assert!(job == Job::Undo);
    session
        .apply_in(&app, &uia, job, TELEGRAM, |_| {})
        .expect("Shift twice in a draft");
    assert_eq!(
        qt.line(None),
        "Привет Саша я сегодня думаю что всё получится"
    );
    assert!(
        session
            .apply_in(&app, &uia, Job::Pause, TELEGRAM, |_| {})
            .is_none()
    );
}
