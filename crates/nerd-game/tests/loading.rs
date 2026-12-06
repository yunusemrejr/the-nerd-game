//! The loading screen is up from `new_game` until "Ready": HUD frames carry `load` while it is,
//! and no loading step arrives after the first HUD frame without `load`.

use nerd_game::Game;

const DT_MS: f32 = 16.667;
const FRAME_BUDGET: u32 = 1800;

fn drain(g: &mut Game) -> Vec<String> {
    let mut out = Vec::new();
    while g.ui_poll() != 0 {
        let bytes = g.ui.current_bytes();
        out.push(String::from_utf8(bytes.to_vec()).expect("UI message is UTF-8"));
    }
    out
}

fn is_loading(msg: &str) -> bool {
    msg.starts_with("{\"t\":\"loading\"")
}

fn is_hud(msg: &str) -> bool {
    msg.starts_with("{\"t\":\"hud\"")
}

#[test]
fn hud_frames_hold_the_loading_screen_until_ready() {
    let mut g = Game::new(7, 2);
    g.resize(390, 800, 1000);
    g.new_game(7);
    let mut messages = drain(&mut g);
    for frame in 0..FRAME_BUDGET {
        g.frame(f64::from(frame) * f64::from(DT_MS), DT_MS);
        messages.extend(drain(&mut g));
    }

    let first = messages
        .iter()
        .position(|m| is_loading(m))
        .expect("new_game sends the first loading step");
    let ready = messages
        .iter()
        .position(|m| is_loading(m) && m.contains("\"step\":4"))
        .expect("the loading steps reach Ready");
    let dismissed = messages
        .iter()
        .position(|m| is_hud(m) && !m.contains("\"load\""))
        .expect("a HUD frame without load ends the loading screen");

    assert!(
        !messages[..first].iter().any(|m| is_hud(m)),
        "the loading screen opens before any HUD frame"
    );
    assert!(
        dismissed > ready,
        "the loading screen ended at message {dismissed} before Ready at {ready}"
    );
    assert!(
        messages[first..dismissed]
            .iter()
            .filter(|m| is_hud(m))
            .all(|m| m.contains("\"load\"")),
        "a HUD frame without load arrived while the loading screen was up"
    );
    assert!(
        !messages[dismissed..].iter().any(|m| is_loading(m)),
        "a loading step arrived after the loading screen ended"
    );
}
