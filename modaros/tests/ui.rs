//! The window itself, without a screen: what buttons and keys do in the very picture in which they are used.
use eframe::egui::{self, pos2, vec2, Event, Key, Modifiers, PointerButton, Pos2, RawInput, Rect};
use eframe::App as _;
use modaros::app::{Answer, App, Ask, Tool};

struct Nobody;
impl Ask for Nobody {
    fn save_changes(&mut self, _: &str) -> Answer { Answer::Cancel }
    fn yes_no(&mut self, _: &str) -> bool { false }
    fn recover(&mut self, _: &str) -> Answer { Answer::Cancel }
    fn open_path(&mut self) -> Option<std::path::PathBuf> { None }
    fn save_path(&mut self, _: &str, _: bool) -> Option<std::path::PathBuf> { None }
    fn tell(&mut self, _: &str) {}
}

struct Screen {
    app: App,
    ctx: egui::Context,
    frame: eframe::Frame,
    time: f64,
}

impl Screen {
    fn new(name: &str) -> Screen {
        let d = std::env::temp_dir().join(format!("modaros-ui-{}-{name}", std::process::id()));
        let mut s = Screen { app: App::new(Box::new(Nobody), d), ctx: egui::Context::default(), frame: eframe::Frame::_new_kittest(), time: 0.0 };
        s.app.run("new_sheet");
        s.app.run("page 1");
        (0..3).for_each(|_| s.show(vec![]));
        s
    }
    /// Draws one picture with this input.
    fn show(&mut self, events: Vec<Event>) {
        self.time += 0.016;
        let input = RawInput { screen_rect: Some(Rect::from_min_size(pos2(0., 0.), vec2(1400., 900.))), time: Some(self.time), events, ..Default::default() };
        let (app, frame) = (&mut self.app, &mut self.frame);
        let _ = self.ctx.run(input, |c| app.update(c, frame));
    }
    fn mouse(&mut self, at: Pos2, pressed: bool) {
        self.show(vec![Event::PointerMoved(at), Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }]);
    }
}

/// The button of Straight on page F1, and one of a tool that is not ready.
const STRAIGHT: Pos2 = pos2(1300., 448.);
const DIVISION: Pos2 = pos2(1300., 398.);

#[test]
fn a_tool_is_taken_up_when_the_mouse_goes_down() {
    let mut s = Screen::new("down");
    s.show(vec![Event::PointerMoved(STRAIGHT)]);
    s.mouse(STRAIGHT, true);
    assert_eq!(s.app.tool, Tool::Straight(None));
    // Once only: letting go does nothing more, also after a slide and a long wait.
    s.app.tool = Tool::Select;
    s.time += 2.0;
    s.show(vec![Event::PointerMoved(STRAIGHT + vec2(15., 5.))]);
    s.mouse(STRAIGHT + vec2(15., 5.), false);
    assert_eq!(s.app.tool, Tool::Select);
}

#[test]
fn a_very_quick_click_counts_too() {
    let mut s = Screen::new("quick");
    s.show(vec![Event::PointerMoved(STRAIGHT)]);
    let b = |pressed| Event::PointerButton { pos: STRAIGHT, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    s.show(vec![b(true), b(false)]);
    assert_eq!(s.app.tool, Tool::Straight(None));
}

#[test]
fn a_shortcut_works_in_the_same_picture() {
    let mut s = Screen::new("key");
    s.show(vec![Event::Key { key: Key::F3, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }]);
    assert_eq!(s.app.page, 3);
    s.show(vec![Event::Key { key: Key::R, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }]);
    assert_eq!(s.app.tool, Tool::Reshape);
}

#[test]
fn a_tool_that_is_not_ready_says_so_and_changes_nothing() {
    let mut s = Screen::new("later");
    s.show(vec![Event::PointerMoved(DIVISION)]);
    s.mouse(DIVISION, true);
    s.mouse(DIVISION, false);
    assert_eq!(s.app.tool, Tool::Select);
}
