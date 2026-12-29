use eframe::egui::{vec2, Color32, Painter, Pos2, Rect, Stroke};
pub(super) fn detect(name: &str) -> Option<&'static str> {
    let s = name.to_lowercase();
    [
        ("IN", "india|индия|mumbai|delhi|bangalore|мумбаи|дели"),
        ("DE", "germany|германия|berlin|frankfurt"),
        ("NL", "netherlands|нидерланды|амстердам|amsterdam|holland"),
        ("FI", "finland|финляндия|helsinki"),
        ("RU", "russia|россия|москва|moscow"),
        ("US", "united states|сша|usa|new york"),
        ("GB", "united kingdom|великобритания|london|england|uk"),
        ("JP", "japan|япония|tokyo"),
        ("FR", "france|франция|paris"),
        ("IT", "italy|италия"),
        ("PL", "poland|польша|warsaw"),
        ("SE", "sweden|швеция|stockholm"),
        ("CH", "switzerland|швейцария|zurich"),
        ("TR", "turkey|türkiye|турция|istanbul"),
        ("AT", "austria|австрия|vienna"),
        ("ES", "spain|испания|madrid"),
        ("BE", "belgium|бельгия"),
        ("DK", "denmark|дания"),
        ("UA", "ukraine|украина"),
        ("NO", "norway|норвегия"),
        ("EE", "estonia|эстония"),
        ("LV", "latvia|латвия"),
        ("LT", "lithuania|литва"),
        ("IE", "ireland|ирландия"),
        ("RO", "romania|румыния"),
        ("BG", "bulgaria|болгария"),
        ("HU", "hungary|венгрия"),
        ("AM", "armenia|армения"),
        ("LU", "luxembourg|люксембург"),
        ("ID", "indonesia|индонезия"),
    ]
    .into_iter()
    .find(|(_, words)| {
        words.split('|').any(|w| {
            s.starts_with(w)
                && s[w.len()..]
                    .chars()
                    .next()
                    .is_none_or(|c| !c.is_alphabetic())
        })
    })
    .map(|(code, _)| code)
}
pub(super) fn draw(p: &Painter, at: Pos2, id: &str) -> bool {
    let r = Rect::from_center_size(at, vec2(24., 16.));
    let white = Color32::WHITE;
    let red = Color32::from_rgb(220, 35, 54);
    let blue = Color32::from_rgb(26, 69, 151);
    let gold = Color32::from_rgb(255, 201, 23);
    let green = Color32::from_rgb(16, 151, 87);
    let orange = Color32::from_rgb(245, 124, 20);
    let black = Color32::BLACK;
    let tricolor = |colors: &[Color32], vertical: bool| {
        for (i, color) in colors.iter().enumerate() {
            let a = i as f32 / colors.len() as f32;
            let b = (i + 1) as f32 / colors.len() as f32;
            let rect = if vertical {
                Rect::from_min_max(
                    r.left_top() + vec2(a * 24., 0.),
                    r.left_bottom() + vec2(b * 24., 0.),
                )
            } else {
                Rect::from_min_max(
                    r.left_top() + vec2(0., a * 16.),
                    r.right_top() + vec2(0., b * 16.),
                )
            };
            p.rect_filled(rect, 0., *color);
        }
    };
    let cross = |x: f32, width: f32, color: Color32| {
        p.hline(r.x_range(), at.y, Stroke::new(width, color));
        p.vline(at.x + x, r.y_range(), Stroke::new(width, color));
    };
    match id {
        "IN" => {
            tricolor(&[orange, white, green], false);
            p.circle_filled(at, 2.4, blue);
        }
        "DE" => tricolor(&[black, red, gold], false),
        "NL" => tricolor(&[red, white, blue], false),
        "RU" => tricolor(&[white, blue, red], false),
        "FR" => tricolor(&[blue, white, red], true),
        "IT" => tricolor(&[green, white, red], true),
        "IE" => tricolor(&[green, white, orange], true),
        "RO" => tricolor(&[blue, gold, red], true),
        "BE" => tricolor(&[black, gold, red], true),
        "BG" => tricolor(&[white, green, red], false),
        "EE" => tricolor(&[blue, black, white], false),
        "LT" => tricolor(&[gold, green, red], false),
        "HU" => tricolor(&[red, white, green], false),
        "LV" => tricolor(&[red, red, white, red, red], false),
        "AM" => tricolor(&[red, blue, orange], false),
        "LU" => tricolor(&[red, white, Color32::LIGHT_BLUE], false),
        "AT" => tricolor(&[red, white, red], false),
        "PL" => tricolor(&[white, red], false),
        "UA" => tricolor(&[blue, gold], false),
        "ID" => tricolor(&[red, white], false),
        "ES" => tricolor(&[red, gold, gold, red], false),
        "FI" => {
            p.rect_filled(r, 0., white);
            cross(-3., 4., blue);
        }
        "SE" => {
            p.rect_filled(r, 0., blue);
            cross(-3., 3., gold);
        }
        "NO" | "DK" => {
            p.rect_filled(r, 0., red);
            cross(-3., 4., white);
            if id == "NO" {
                cross(-3., 2., blue);
            }
        }
        "CH" => {
            p.rect_filled(Rect::from_center_size(at, vec2(16., 16.)), 0., red);
            p.hline(at.x - 5.0..=at.x + 5., at.y, Stroke::new(3_f32, white));
            p.vline(at.x, at.y - 5.0..=at.y + 5., Stroke::new(3_f32, white));
        }
        "JP" => {
            p.rect_filled(r, 0., white);
            p.circle_filled(at, 4.7, red);
        }
        "TR" => {
            p.rect_filled(r, 0., red);
            p.circle_filled(at - vec2(3., 0.), 5., white);
            p.circle_filled(at - vec2(1.4, 0.), 4., red);
            p.circle_filled(at + vec2(4., 0.), 1.6, white);
        }
        "GB" | "UK" => {
            p.rect_filled(r, 0., blue);
            for (w, col) in [(3_f32, white), (1_f32, red)] {
                for pair in [
                    [r.left_top(), r.right_bottom()],
                    [r.left_bottom(), r.right_top()],
                ] {
                    p.line_segment(pair, Stroke::new(w, col));
                }
            }
            cross(0., 5., white);
            cross(0., 3., red);
        }
        "US" => {
            tricolor(
                &(0..13)
                    .map(|i| if i % 2 == 0 { red } else { white })
                    .collect::<Vec<_>>(),
                false,
            );
            p.rect_filled(Rect::from_min_size(r.min, vec2(11., 9.)), 0., blue);
            for i in 0..4 {
                for j in 0..3 {
                    p.circle_filled(
                        r.min + vec2(1.7 + i as f32 * 2.5, 1.8 + j as f32 * 2.5),
                        0.65,
                        white,
                    );
                }
            }
        }
        _ => return false,
    }
    true
}
