//! Draws every icon at twice its real size and saves the picture as `target/icons.png`.
use eframe::egui::{self, vec2, Align2, Color32, FontId, Rect, ViewportCommand};
use modaros::{catalog::*, glyph, layout::page_color};

fn main() -> eframe::Result {
    let c = Catalog::load();
    let mut frame = 0;
    let options = eframe::NativeOptions { viewport: egui::ViewportBuilder::default().with_inner_size([1880.0, 1000.0]), ..Default::default() };
    eframe::run_simple_native("Icons", options, move |ctx, _| {
        egui::CentralPanel::default().frame(egui::Frame::NONE.fill(Color32::from_rgb(60, 70, 84))).show(ctx, |ui| {
            let (mut x, mut y) = (4.0, 4.0);
            for page in 0..=9u8 {
                for p in c.page(page) {
                    for e in p.items {
                        let Entry::Command(k) = e else { continue };
                        let r = Rect::from_min_size(egui::pos2(x, y), vec2(150.0, 50.0));
                        ui.painter().rect_filled(r, 3.0, if page == 0 { Color32::from_gray(150) } else { page_color(page) });
                        glyph::paint(ui.painter(), r.shrink(1.0).with_max_y(r.bottom() - 10.0), &k.id);
                        ui.painter().text(r.center_bottom(), Align2::CENTER_BOTTOM, &k.label, FontId::proportional(9.0), Color32::BLACK);
                        y += 53.0;
                        if y > 950.0 {
                            (x, y) = (x + 154.0, 4.0);
                        }
                    }
                }
            }
        });
        frame += 1;
        if frame == 3 {
            ctx.send_viewport_cmd(ViewportCommand::Screenshot(Default::default()));
        }
        let shot = ctx.input(|i| i.events.iter().find_map(|e| if let egui::Event::Screenshot { image, .. } = e { Some(image.clone()) } else { None }));
        if let Some(i) = shot {
            let f = std::fs::File::create("target/icons.png").expect("target/icons.png");
            let mut e = png::Encoder::new(f, i.size[0] as u32, i.size[1] as u32);
            e.set_color(png::ColorType::Rgba);
            e.write_header().and_then(|mut w| w.write_image_data(i.as_raw())).expect("picture written");
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
        ctx.request_repaint();
    })
}
