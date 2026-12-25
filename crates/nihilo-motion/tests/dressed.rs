//! Dressed links packed once across several films of a machine, and decoded by the player.

mod common;

use common::*;
use nihilo_motion::film::{PLAYER, STYLE, pack};
use nihilo_motion::space::*;
use nihilo_motion::*;
use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Stdio};

fn has_browser() -> bool {
    let ask = "process.exit(require('fs').existsSync(require('playwright').chromium.executablePath()) ? 0 : 1)";
    Command::new("node").args(["-e", ask]).output().is_ok_and(|o| o.status.success())
}

fn two_links() -> Bodies {
    read(
        r#"<mujoco model="dressed">
          <worldbody>
            <body name="base" pos="0 0 0.05">
              <geom type="box" size="0.04 0.04 0.02" mass="1"/>
              <body name="arm" pos="0 0 0.08">
                <joint type="hinge" axis="0 1 0"/>
                <geom type="cylinder" size="0.015 0.04" mass="1"/>
              </body>
            </body>
          </worldbody>
        </mujoco>"#,
    )
}

fn wedge() -> ([[f64; 3]; 4], [[u32; 3]; 4]) {
    ([[0.0, 0.0, 0.0], [60.0, 0.0, 0.0], [0.0, 40.0, 0.0], [0.0, 0.0, 90.0]], [[0, 2, 1], [0, 1, 3], [0, 3, 2], [1, 2, 3]])
}

fn slab() -> ([[f64; 3]; 8], [[u32; 3]; 12]) {
    let corners = [
        [-25.0, -15.0, 95.0],
        [25.0, -15.0, 95.0],
        [25.0, 15.0, 95.0],
        [-25.0, 15.0, 95.0],
        [-25.0, -15.0, 97.0],
        [25.0, -15.0, 97.0],
        [25.0, 15.0, 97.0],
        [-25.0, 15.0, 97.0],
    ];
    let triangles = [
        [0, 2, 1],
        [0, 3, 2],
        [4, 5, 6],
        [4, 6, 7],
        [0, 1, 5],
        [0, 5, 4],
        [2, 3, 7],
        [2, 7, 6],
        [1, 2, 6],
        [1, 6, 5],
        [3, 0, 4],
        [3, 4, 7],
    ];
    (corners, triangles)
}

fn motion_film(b: &Bodies, angle_scale: f64) -> Film {
    let pictures: Vec<Vec<Pose>> = (0..=40)
        .map(|i| {
            let t = f64::from(i) * 0.02;
            let base = b.links[0].pose;
            let q = angle_scale * (2.0 * t).sin();
            let arm = base.carry(b.links[1].pose).carry(Pose { at: [0.0; 3], turn: Turn::about([0.0, 1.0, 0.0], q) });
            vec![base, arm]
        })
        .collect();
    let mut film = Film::new(b, 0.02, &pictures);
    let (wc, wt) = wedge();
    let (sc, st) = slab();
    let arm = b.link("arm").unwrap();
    film.dress(arm, "#c04020", &wc, &wt);
    film.dress(arm, "#0a4b28", &sc, &st);
    film
}

#[test]
fn pack_stores_skins_once_for_several_films() {
    assert!(pack(&[]).is_empty());

    let b = two_links();
    let f0 = motion_film(&b, 0.6);
    let f1 = motion_film(&b, -0.5);
    let f2 = motion_film(&b, 0.9);
    let unpacked = serde_json::to_string(&[&f0, &f1, &f2]).unwrap();
    let packed = pack(&[&f0, &f1, &f2]);
    let text = serde_json::to_string(&packed).unwrap();

    assert_eq!(packed.len(), 3);
    assert!(packed[0].links[0].skins.is_empty());
    assert_eq!(packed[0].links[1].skins.len(), 2);
    assert_eq!(packed[0].links[1].skins[0].colour, "#c04020");
    assert_eq!(packed[0].links[1].skins[1].colour, "#0a4b28");
    for film in &packed[1..] {
        for link in &film.links {
            assert!(link.skins.is_empty(), "link skins must be stored only in the first film, not per film");
        }
    }
    let skins_bytes = serde_json::to_string(&packed[0].links[1].skins).unwrap().len();
    assert!(
        unpacked.len() - text.len() > skins_bytes,
        "packed JSON ({}) should avoid repeating {skins_bytes}-byte link skins across 3 films (unpacked {})",
        text.len(),
        unpacked.len()
    );
}

#[test]
fn packed_films_decode_and_draw_in_page() {
    let b = two_links();
    let f0 = motion_film(&b, 0.6);
    let f1 = motion_film(&b, -0.7);
    let packed = pack(&[&f0, &f1]);
    let data = serde_json::to_string(&packed).unwrap();
    let (wc, _) = wedge();
    let (sc, _) = slab();
    let expected_mm: Vec<Vec<[f64; 3]>> = vec![wc.into(), sc.into()];

    // Check unpacking, corner decoding, normal smoothing, bounding spheres and colours directly in Node.
    let node_check = r#"
const vm = require("vm");
const input = JSON.parse(require("fs").readFileSync(0, "utf8"));
const ctx = vm.createContext({ Math, Map, Set, Array, Object, Number, Float32Array, parseInt, isFinite, console });
vm.runInContext(input.player + "\nthis.__exports = { filmSkin, filmSkinBall, filmChannels };", ctx);
const { filmSkin, filmSkinBall, filmChannels } = ctx.__exports;
const films = JSON.parse(input.data);
if (films.length !== 2) throw new Error("expected 2 films");
if (films[0].links[1].skins.length !== 2) throw new Error("expected skins on first film");
if (films[1].links[1].skins.length !== 0) throw new Error("expected empty skins on subsequent film before unpack");
const skins = films[0]?.links.map((l) => l.skins) ?? [];
films.forEach((film, i) => {
  if (i > 0) film.links.forEach((link, j) => { if (!link.skins.length && skins[j]?.length) link.skins = skins[j]; });
});
for (const [fi, film] of films.entries()) {
  if (film.links[0].skins.length !== 0) throw new Error(`film ${fi} undressed link got skins`);
  if (film.links[1].skins.length !== 2) throw new Error(`film ${fi} arm missing skins`);
  film.links[1].skins.forEach((skin, si) => {
    const rgb = filmChannels(skin.colour);
    if (rgb.some((c) => !Number.isFinite(c) || c < 0 || c > 1)) throw new Error(`bad colour ${skin.colour}`);
    const verts = filmSkin(skin);
    if (verts.length === 0 || verts.length % 18 !== 0) throw new Error(`bad vertex count ${verts.length}`);
    for (let k = 0; k < verts.length; k += 6) {
      const n = Math.hypot(verts[k + 3], verts[k + 4], verts[k + 5]);
      if (!Number.isFinite(n) || Math.abs(n - 1) > 1e-4) throw new Error(`bad normal length ${n}`);
    }
    const [mid, r] = filmSkinBall(skin);
    if (!Number.isFinite(r) || r <= 0) throw new Error(`bad ball radius ${r}`);
    for (const c of input.expected_mm[si]) {
      const p = c.map((x) => x * 1e-3);
      const d = Math.hypot(p[0] - mid[0], p[1] - mid[1], p[2] - mid[2]);
      if (d > r + 2e-5) throw new Error(`corner ${c} outside skin ball: ${d} > ${r}`);
      let best = Infinity;
      for (let k = 0; k < verts.length; k += 6) {
        best = Math.min(best, Math.hypot(verts[k] - p[0], verts[k + 1] - p[1], verts[k + 2] - p[2]));
      }
      if (best > 2e-5) throw new Error(`corner ${c} off by ${best}`);
    }
  });
}
"#;
    let payload = serde_json::json!({ "player": PLAYER, "data": data, "expected_mm": expected_mm }).to_string();
    let mut child =
        Command::new("node").args(["-e", node_check]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let out = std::thread::scope(|s| {
        s.spawn(move || stdin.write_all(payload.as_bytes()));
        child.wait_with_output().unwrap()
    });
    assert!(out.status.success(), "{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));

    if !has_browser() {
        println!("Playwright Chromium is not installed: headless browser draw check skipped after Node verification");
        return;
    }

    // When Chromium is available, verify both films on one packed page draw the dressed link where its skins sit.
    let start = r#"
const films = JSON.parse(document.getElementById("data").textContent);
const skins = films[0]?.links.map((l) => l.skins) ?? [];
window.players = films.map((film, i) => {
  if (i > 0) film.links.forEach((link, j) => { if (!link.skins.length && skins[j]?.length) link.skins = skins[j]; });
  const player = filmPlayer(film, "en");
  document.getElementById(`film-${i}`).replaceChildren(player.node);
  return player;
});
"#;
    let html = format!(
        "<!DOCTYPE html><html><head><meta charset=\"utf-8\"><style>{STYLE}</style></head>\
         <body><div id=\"film-0\"></div><div id=\"film-1\"></div>\
         <script id=\"data\" type=\"application/json\">{}</script>\
         <script>{PLAYER}{start}</script></body></html>",
        data.replace('<', "\\u003c")
    );
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("dressed-page");
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("packed.html");
    std::fs::write(&file, html).unwrap();
    let all_m: Vec<V3> = wc.iter().chain(&sc).map(|c| c.map(|x| x * 1e-3)).collect();
    let times = [0.0, 0.4, 0.8];
    let boxes: Vec<Vec<Vec<V3>>> =
        [&f0, &f1].iter().map(|f| times.iter().map(|&t| all_m.iter().map(|&c| f.poses(t)[1].apply(c)).collect()).collect()).collect();
    let job = serde_json::json!({ "file": file, "times": times, "boxes": boxes }).to_string();
    let browser_check = r#"
const { chromium } = require("playwright");
const job = JSON.parse(require("fs").readFileSync(0, "utf8"));
const GL = ["--use-angle=swiftshader", "--enable-unsafe-swiftshader", "--ignore-gpu-blocklist"];
(async () => {
  const browser = await chromium.launch({ args: GL });
  const page = await browser.newPage({ viewport: { width: 900, height: 900 } });
  const problems = [];
  page.on("pageerror", (e) => problems.push(String(e)));
  page.on("console", (m) => ["error", "warning"].includes(m.type()) && !/GPU stall|GL Driver/.test(m.text()) && problems.push(m.text()));
  await page.goto(`file://${job.file}`);
  for (let fi = 0; fi < 2; fi++) {
    for (let ti = 0; ti < job.times.length; ti++) {
      const res = await page.evaluate(([fi, t, points]) => {
        const p = window.players[fi];
        p.show(t);
        p.alone(1);
        const { gl } = p.stage;
        const [w, h] = [p.canvas.width, p.canvas.height];
        const bytes = new Uint8Array(w * h * 4);
        gl.readPixels(0, 0, w, h, gl.RGBA, gl.UNSIGNED_BYTE, bytes);
        const seen = [w, h, -1, -1];
        for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
          if (!bytes[4 * (y * w + x) + 3]) continue;
          const down = h - 1 - y;
          seen[0] = Math.min(seen[0], x); seen[1] = Math.min(seen[1], down);
          seen[2] = Math.max(seen[2], x + 1); seen[3] = Math.max(seen[3], down + 1);
        }
        p.alone(null);
        const at = points.map((pt) => p.project(pt));
        const xs = at.map((q) => q[0]), ys = at.map((q) => q[1]);
        return { seen, box: [Math.min(...xs), Math.min(...ys), Math.max(...xs), Math.max(...ys)] };
      }, [fi, job.times[ti], job.boxes[fi][ti]]);
      const out = Math.max(res.box[0] - res.seen[0], res.box[1] - res.seen[1], res.seen[2] - res.box[2], res.seen[3] - res.box[3]);
      const missing = Math.max(res.seen[0] - res.box[0], res.seen[1] - res.box[1], res.box[2] - res.seen[2], res.box[3] - res.seen[3]);
      if (out > 1.5 || missing > 1.5) problems.push(`film ${fi} at ${job.times[ti]}s: drawn ${res.seen}, expected ${res.box}`);
    }
  }
  await browser.close();
  if (problems.length) { console.error(problems.join("\n")); process.exit(1); }
})().catch((e) => { console.error(e); process.exit(1); });
"#;
    let mut child = Command::new("node")
        .args(["-e", browser_check])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let out = std::thread::scope(|s| {
        s.spawn(move || stdin.write_all(job.as_bytes()));
        child.wait_with_output().unwrap()
    });
    assert!(out.status.success(), "{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
}
