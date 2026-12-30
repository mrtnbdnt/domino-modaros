//! Runs the real window with made-up mouse and keyboard input and saves pictures of it, so it can
//! be compared with Modaris. The real mouse is not touched and no question boxes are opened.
//!
//! drive WIDTHxHEIGHT STEP...   steps: `open FILE`, `run COMMAND`, `click X,Y`, `move X,Y`,
//! `drag X,Y X,Y`, `key NAME`, `type TEXT`, `shot FILE`. Positions are inside the window.
use eframe::egui::{self, pos2, vec2, Event, Key, Modifiers, PointerButton, Pos2, ViewportCommand};
use modaros::app::{Answer, App, Ask};
use std::path::PathBuf;

struct Quiet;
impl Ask for Quiet {
    fn save_changes(&mut self, n: &str) -> Answer {
        println!("asked to save {n}: discard");
        Answer::Discard
    }
    fn yes_no(&mut self, t: &str) -> bool {
        println!("asked: {t}: yes");
        true
    }
    fn recover(&mut self, t: &str) -> Answer {
        println!("asked: {t}: later");
        Answer::Cancel
    }
    fn open_path(&mut self) -> Option<PathBuf> {
        None
    }
    fn save_path(&mut self, _: &str, _: bool) -> Option<PathBuf> {
        None
    }
    fn tell(&mut self, t: &str) {
        println!("told: {t}");
    }
}

struct Drive {
    app: App,
    steps: Vec<String>,
    /// Input waiting to be fed in, one entry per frame.
    input: Vec<Vec<Event>>,
    wait: u32,
    shot: Option<String>,
    slowest: f32,
}

fn at(s: &str) -> Pos2 {
    let (x, y) = s.split_once(',').expect("X,Y");
    pos2(x.parse().expect("X"), y.parse().expect("Y"))
}

impl eframe::App for Drive {
    fn raw_input_hook(&mut self, _: &egui::Context, raw: &mut egui::RawInput) {
        // Only the script's input counts, not the real mouse.
        raw.events.retain(|e| matches!(e, Event::Screenshot { .. }));
        raw.focused = true;
        if !self.input.is_empty() {
            raw.events.extend(self.input.remove(0));
        }
    }

    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        let t = std::time::Instant::now();
        self.app.update(ctx, frame);
        if self.wait == 0 {
            self.slowest = self.slowest.max(t.elapsed().as_secs_f32() * 1000.0);
        }
        ctx.request_repaint();
        let image = ctx.input(|i| i.events.iter().find_map(|e| if let Event::Screenshot { image, .. } = e { Some(image.clone()) } else { None }));
        if let Some((i, name)) = image.and_then(|i| Some((i, self.shot.take()?))) {
            let f = std::fs::File::create(&name).expect("picture file");
            let mut e = png::Encoder::new(f, i.size[0] as u32, i.size[1] as u32);
            e.set_color(png::ColorType::Rgba);
            e.write_header().and_then(|mut w| w.write_image_data(i.as_raw())).expect("picture written");
            println!("{name} {}x{}", i.size[0], i.size[1]);
            self.wait = 1;
        }
        if self.shot.is_some() || !self.input.is_empty() {
            return;
        }
        if self.wait > 0 {
            self.wait -= 1;
            return;
        }
        if self.app.quitting {
            return;
        }
        if self.steps.is_empty() {
            println!("slowest frame {:.1} ms", self.slowest);
            self.app.quitting = true;
            return;
        }
        let s = self.steps.remove(0);
        let (verb, rest) = s.split_once(' ').unwrap_or((&s, ""));
        let press = |p: Pos2, pressed: bool| Event::PointerButton { pos: p, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        match verb {
            "open" => self.app.open(rest.as_ref()),
            "run" => self.app.run(rest, "0"),
            "move" => self.input = vec![vec![Event::PointerMoved(at(rest))]],
            "click" => {
                let p = at(rest);
                self.input = vec![vec![Event::PointerMoved(p)], vec![], vec![press(p, true)], vec![press(p, false)]];
            }
            "drag" => {
                let (a, b) = rest.split_once(' ').expect("two points");
                let (a, b) = (at(a), at(b));
                let go = |t: f32| vec![Event::PointerMoved(a + (b - a) * t)];
                self.input = vec![go(0.0), vec![], vec![press(a, true)], go(0.2), go(0.6), go(1.0), vec![press(b, false)]];
            }
            "key" => {
                let mut m = Modifiers::NONE;
                let mut k = rest;
                while let Some((a, b)) = k.split_once('+') {
                    match a {
                        "ctrl" => (m.ctrl, m.command) = (true, true),
                        "alt" => m.alt = true,
                        _ => m.shift = true,
                    }
                    k = b;
                }
                let key = Key::from_name(k).expect("key name");
                let e = |pressed| Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: m };
                self.input = vec![vec![e(true)], vec![e(false)]];
            }
            "type" => self.input = vec![vec![Event::Text(rest.into())]],
            "shot" => {
                self.shot = Some(rest.into());
                ctx.send_viewport_cmd(ViewportCommand::Screenshot(Default::default()));
            }
            _ => panic!("unknown step {s}"),
        }
        self.wait = 3;
    }
}

fn main() -> eframe::Result {
    let mut a = std::env::args().skip(1);
    let size = a.next().expect("WIDTHxHEIGHT");
    let (w, h) = size.split_once('x').expect("WIDTHxHEIGHT");
    let size = vec2(w.parse().expect("width"), h.parse().expect("height"));
    let steps: Vec<String> = a.collect();
    let options = eframe::NativeOptions { viewport: egui::ViewportBuilder::default().with_decorations(false).with_position([0.0, 0.0]).with_inner_size(size), ..Default::default() };
    eframe::run_native(
        "Modaros test",
        options,
        Box::new(move |cc| {
            modaros::theme::apply(&cc.egui_ctx);
            let recovery = std::env::temp_dir().join(format!("modaros-drive-{}", std::process::id()));
            Ok(Box::new(Drive { app: App::new(Box::new(Quiet), recovery), steps, input: Vec::new(), wait: 5, shot: None, slowest: 0.0 }))
        }),
    )
}
