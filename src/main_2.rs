use macroquad::audio::{load_sound_from_bytes, play_sound, set_sound_volume, stop_sound, PlaySoundParams, Sound};
use macroquad::prelude::*;
use std::f32::consts::PI;
use std::f32::consts::TAU;

// ---------- Geometria della strada (pseudo-3D a segmenti) ----------
const SEG_LEN: f32 = 200.0;
const ROAD_W: f32 = 2000.0;
const CAM_H: f32 = 1000.0;
const FOV_DEG: f32 = 100.0;
const FOREST_DENSITY: f32 = 1.0; // moltiplicatore alberi nei livelli bosco (0.5 = meta', piu' FPS)
const DRAW_DIST: usize = 110; // abbassalo (es. 80) se servono piu' FPS
const RUMBLE_LEN: usize = 2; // cigli/bande a terra piu' fitti
const LEN_MUL: usize = 2;

// ---------- Fisica ----------
const MAX_SPEED: f32 = 12000.0;
const CREDITS_START: u32 = 3; // continue disponibili per partita
const ACCEL: f32 = MAX_SPEED / 3.5;
const BRAKE: f32 = -MAX_SPEED * 0.9;
const COAST: f32 = -MAX_SPEED / 6.0;
const OFFROAD_DECEL: f32 = -MAX_SPEED / 2.0;
const OFFROAD_LIMIT: f32 = MAX_SPEED / 4.0;
const CENTRIFUGAL: f32 = 0.3;

// ---------- Meteo / effetti ----------
const RAIN_DROPS: usize = 200;
const HAIL_COUNT: usize = 220;
const SNOW_COUNT: usize = 240;
const LEAF_COUNT: usize = 90;
const STAR_COUNT: usize = 90;
const CLOUD_COUNT: usize = 20;
const SPRAY_MAX: usize = 160;

// ---------- Traffico ----------
const TRAFFIC_MAX: usize = 9;
const LANE_W: f32 = 0.45; // centro corsia in unita' di semilarghezza strada
const TRAFFIC_W_UNITS: f32 = 0.32; // larghezza sprite auto in unita' strada

// ---------- Audio ----------
const AUDIO_SR: u32 = 22050;

// =====================================================================
// Utilita' generiche
// =====================================================================
fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color::from_rgba(r, g, b, 255)
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn mix(a: Color, b: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    Color::new(
        a.r + (b.r - a.r) * t,
        a.g + (b.g - a.g) * t,
        a.b + (b.b - a.b) * t,
        a.a + (b.a - a.a) * t,
    )
}

fn shade(c: Color, k: f32) -> Color {
    Color::new(c.r * k, c.g * k, c.b * k, c.a)
}

fn clampc(c: Color) -> Color {
    Color::new(c.r.clamp(0.0, 1.0), c.g.clamp(0.0, 1.0), c.b.clamp(0.0, 1.0), c.a)
}

fn quad(a: (f32, f32), b: (f32, f32), c: (f32, f32), d: (f32, f32), col: Color) {
    draw_triangle(vec2(a.0, a.1), vec2(b.0, b.1), vec2(c.0, c.1), col);
    draw_triangle(vec2(a.0, a.1), vec2(c.0, c.1), vec2(d.0, d.1), col);
}

fn rnd(s: &mut u32) -> f32 {
    *s ^= *s << 13;
    *s ^= *s >> 17;
    *s ^= *s << 5;
    (*s & 0xFFFF) as f32 / 65535.0
}

fn ease_in(a: f32, b: f32, p: f32) -> f32 {
    a + (b - a) * p * p
}

fn ease_in_out(a: f32, b: f32, p: f32) -> f32 {
    a + (b - a) * (-(p * PI).cos() / 2.0 + 0.5)
}

/// Distanza con segno da `b` verso `a` sul tracciato circolare, in (-len/2, len/2].
fn signed_gap(a: f32, b: f32, len: f32) -> f32 {
    if len <= 0.0 {
        return 0.0;
    }
    let mut d = (a - b) % len;
    if d > len * 0.5 {
        d -= len;
    } else if d < -len * 0.5 {
        d += len;
    }
    d
}

fn fog_factor(n: usize, density: f32) -> f32 {
    let t = n as f32 / DRAW_DIST as f32;
    let a = 1.0 - (-(t * t) * density).exp();
    // raccordo morbido verso l'orizzonte: niente pop-in in fondo alla vista
    let b = sstep(0.68, 0.98, t);
    a + (1.0 - a) * b
}

/// Desatura un colore (k = 0 invariato, 1 grigio): toni piu' naturali.
fn natural(c: Color, k: f32) -> Color {
    let l = c.r * 0.30 + c.g * 0.59 + c.b * 0.11;
    mix(c, Color::new(l, l, l, c.a), k)
}

fn text_shadow(s: &str, x: f32, y: f32, size: f32, col: Color) {
    draw_text(s, x + 1.5, y + 1.5, size, BLACK);
    draw_text(s, x, y, size, col);
}

/// Sirena leggera stile Hot Pursuit: due lampi alternati, nessuna allocazione.
fn police_lights(x: f32, y: f32, dw: f32, alpha: f32, t: f32) {
    let bw = (dw * 0.20).max(2.0);
    let bh = (dw * 0.09).max(1.5);
    let flip = (t * 7.0).sin() > 0.0;
    let r = if flip { 1.0 } else { 0.25 };
    let b = if flip { 0.25 } else { 1.0 };
    draw_circle(x - bw * 0.5, y - bh * 0.5, bw * 1.7, Color::new(1.0, 0.12, 0.10, 0.24 * r * alpha));
    draw_circle(x + bw * 0.5, y - bh * 0.5, bw * 1.7, Color::new(0.14, 0.40, 1.0, 0.24 * b * alpha));
    draw_rectangle(x - bw, y - bh, bw, bh, Color::new(1.0, 0.14, 0.12, (0.45 + 0.55 * r) * alpha));
    draw_rectangle(x, y - bh, bw, bh, Color::new(0.14, 0.42, 1.0, (0.45 + 0.55 * b) * alpha));
}

fn sstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn gauss(d: f32, s: f32) -> f32 {
    (-(d / s) * (d / s)).exp()
}

fn lc(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let t = t.clamp(0.0, 1.0);
    [lerp(a[0], b[0], t), lerp(a[1], b[1], t), lerp(a[2], b[2], t)]
}

fn hash2(a: u32, b: u32) -> f32 {
    let mut h = a.wrapping_mul(0x85EB_CA6B) ^ b.wrapping_mul(0xC2B2_AE35) ^ 0x27D4_EB2F;
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297A_2D39);
    h ^= h >> 15;
    (h & 0x00FF_FFFF) as f32 / 16_777_215.0
}

fn noise(x: i32, y: i32, seed: u32) -> f32 {
    hash2(
        (x as u32).wrapping_add(seed.wrapping_mul(0x9E37_79B9)),
        (y as u32).wrapping_add(seed.wrapping_mul(0x7F4A_7C15)),
    )
}

fn vnoise(x: f32, y: f32, seed: u32) -> f32 {
    let xi = x.floor();
    let yi = y.floor();
    let fx = x - xi;
    let fy = y - yi;
    let ux = fx * fx * (3.0 - 2.0 * fx);
    let uy = fy * fy * (3.0 - 2.0 * fy);
    let ix = xi as i32;
    let iy = yi as i32;
    let a = noise(ix, iy, seed);
    let b = noise(ix + 1, iy, seed);
    let c = noise(ix, iy + 1, seed);
    let d = noise(ix + 1, iy + 1, seed);
    lerp(lerp(a, b, ux), lerp(c, d, ux), uy)
}

fn fbm(x: f32, y: f32, seed: u32, oct: u32) -> f32 {
    let mut s = 0.0;
    let mut a = 0.5;
    let mut f = 1.0;
    let mut tot = 0.0;
    for o in 0..oct {
        s += vnoise(x * f, y * f, seed + o * 13) * a;
        tot += a;
        a *= 0.5;
        f *= 2.0;
    }
    s / tot
}

/// fbm periodico in x: permette texture tileabili orizzontalmente senza giunture.
fn pfbm(x: f32, y: f32, period: i32, seed: u32, oct: u32) -> f32 {
    let mut s = 0.0;
    let mut a = 0.5;
    let mut f = 1.0;
    let mut p = period.max(1);
    let mut tot = 0.0;
    for o in 0..oct {
        s += pnoise(x * f, y * f, p, seed + o * 13) * a;
        tot += a;
        a *= 0.5;
        f *= 2.0;
        p *= 2;
    }
    s / tot
}

/// Rumore valore periodico in x: utile per texture tileabili senza cuciture.
fn pnoise(x: f32, y: f32, period: i32, seed: u32) -> f32 {
    let xi = x.floor();
    let yi = y.floor();
    let fx = x - xi;
    let fy = y - yi;
    let ux = fx * fx * (3.0 - 2.0 * fx);
    let uy = fy * fy * (3.0 - 2.0 * fy);
    let ix = xi as i32;
    let iy = yi as i32;
    let p = period.max(1);
    let x0 = ix.rem_euclid(p);
    let x1 = (ix + 1).rem_euclid(p);
    let a = noise(x0, iy, seed);
    let b = noise(x1, iy, seed);
    let c = noise(x0, iy + 1, seed);
    let d = noise(x1, iy + 1, seed);
    lerp(lerp(a, b, ux), lerp(c, d, ux), uy)
}

fn qbez(p0: (f32, f32), c: (f32, f32), p1: (f32, f32), steps: usize) -> Vec<(f32, f32)> {
    let mut v = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let a = (1.0 - t) * (1.0 - t);
        let b = 2.0 * (1.0 - t) * t;
        let d = t * t;
        v.push((a * p0.0 + b * c.0 + d * p1.0, a * p0.1 + b * c.1 + d * p1.1));
    }
    v
}

fn mirror(pts: &[(f32, f32)], w: f32) -> Vec<(f32, f32)> {
    pts.iter().rev().map(|&(x, y)| (w - x, y)).collect()
}

// =====================================================================
// Canvas CPU per le texture procedurali (RGBA8)
// colori: rgb 0..255, alpha 0..1
// =====================================================================
struct Canvas {
    w: usize,
    h: usize,
    px: Vec<u8>,
}

fn point_in_poly(px: f32, py: f32, pts: &[(f32, f32)]) -> bool {
    let mut inside = false;
    let n = pts.len();
    let mut j = n - 1;
    for i in 0..n {
        let (xi, yi) = pts[i];
        let (xj, yj) = pts[j];
        if (yi > py) != (yj > py) && px < (xj - xi) * (py - yi) / (yj - yi) + xi {
            inside = !inside;
        }
        j = i;
    }
    inside
}

impl Canvas {
    fn new(w: usize, h: usize) -> Self {
        Canvas { w, h, px: vec![0u8; w * h * 4] }
    }

    fn put(&mut self, x: i32, y: i32, c: [f32; 4]) {
        if x < 0 || y < 0 || x >= self.w as i32 || y >= self.h as i32 {
            return;
        }
        let a = c[3].clamp(0.0, 1.0);
        if a <= 0.0 {
            return;
        }
        let i = (y as usize * self.w + x as usize) * 4;
        let da = self.px[i + 3] as f32 / 255.0;
        let oa = a + da * (1.0 - a);
        for k in 0..3 {
            let d = self.px[i + k] as f32;
            let v = (c[k] * a + d * da * (1.0 - a)) / oa;
            self.px[i + k] = v.clamp(0.0, 255.0) as u8;
        }
        self.px[i + 3] = (oa * 255.0).clamp(0.0, 255.0) as u8;
    }

    fn fill_px<F: Fn(i32, i32) -> Option<[f32; 4]>>(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, f: F) {
        for y in y0..=y1 {
            for x in x0..=x1 {
                if let Some(c) = f(x, y) {
                    self.put(x, y, c);
                }
            }
        }
    }

    fn poly<F: Fn(f32, f32) -> [f32; 4]>(&mut self, pts: &[(f32, f32)], f: F) {
        let mut minx = f32::MAX;
        let mut miny = f32::MAX;
        let mut maxx = f32::MIN;
        let mut maxy = f32::MIN;
        for &(x, y) in pts {
            minx = minx.min(x);
            miny = miny.min(y);
            maxx = maxx.max(x);
            maxy = maxy.max(y);
        }
        let x0 = minx.floor() as i32;
        let x1 = maxx.ceil() as i32;
        let y0 = miny.floor() as i32;
        let y1 = maxy.ceil() as i32;
        let subs = [(0.25f32, 0.25f32), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)];
        for y in y0..=y1 {
            for x in x0..=x1 {
                let mut cnt = 0;
                for &(ox, oy) in subs.iter() {
                    if point_in_poly(x as f32 + ox, y as f32 + oy, pts) {
                        cnt += 1;
                    }
                }
                if cnt > 0 {
                    let mut c = f(x as f32 + 0.5, y as f32 + 0.5);
                    c[3] *= cnt as f32 / 4.0;
                    self.put(x, y, c);
                }
            }
        }
    }

    fn ellipse<F: Fn(f32, f32) -> [f32; 4]>(&mut self, cx: f32, cy: f32, rx: f32, ry: f32, f: F) {
        let x0 = (cx - rx - 1.0).floor() as i32;
        let x1 = (cx + rx + 1.0).ceil() as i32;
        let y0 = (cy - ry - 1.0).floor() as i32;
        let y1 = (cy + ry + 1.0).ceil() as i32;
        for y in y0..=y1 {
            for x in x0..=x1 {
                let px = x as f32 + 0.5;
                let py = y as f32 + 0.5;
                let dx = (px - cx) / rx;
                let dy = (py - cy) / ry;
                let d = (dx * dx + dy * dy).sqrt();
                if d <= 1.0 {
                    let cov = ((1.0 - d) * rx.min(ry)).clamp(0.0, 1.0);
                    let mut c = f(px, py);
                    c[3] *= cov;
                    self.put(x, y, c);
                }
            }
        }
    }

    fn line<F: Fn(f32, f32, f32) -> [f32; 4]>(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, r0: f32, r1: f32, f: F) {
        let dx = x1 - x0;
        let dy = y1 - y0;
        let steps = (dx.abs().max(dy.abs()) * 2.0).ceil().max(1.0) as i32;
        for s in 0..=steps {
            let t = s as f32 / steps as f32;
            let r = r0 + (r1 - r0) * t;
            let ff = &f;
            self.ellipse(x0 + dx * t, y0 + dy * t, r, r, |px, py| ff(px, py, t));
        }
    }

    /// Copia il colore dei pixel opachi nei pixel trasparenti adiacenti (evita aloni scuri col filtro lineare)
    fn dilate(&mut self) {
        for _ in 0..2 {
            let src = self.px.clone();
            for y in 0..self.h {
                for x in 0..self.w {
                    let i = (y * self.w + x) * 4;
                    if src[i + 3] == 0 {
                        for &(dx, dy) in [(1i32, 0i32), (-1, 0), (0, 1), (0, -1)].iter() {
                            let nx = x as i32 + dx;
                            let ny = y as i32 + dy;
                            if nx >= 0 && ny >= 0 && (nx as usize) < self.w && (ny as usize) < self.h {
                                let j = (ny as usize * self.w + nx as usize) * 4;
                                if src[j + 3] > 0 {
                                    self.px[i] = src[j];
                                    self.px[i + 1] = src[j + 1];
                                    self.px[i + 2] = src[j + 2];
                                    break;
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    fn copy_from(&mut self, src: &Canvas, dx: usize, dy: usize) {
        for y in 0..src.h {
            for x in 0..src.w {
                let si = (y * src.w + x) * 4;
                let di = ((dy + y) * self.w + dx + x) * 4;
                self.px[di..di + 4].copy_from_slice(&src.px[si..si + 4]);
            }
        }
    }

    fn to_texture(&self) -> Texture2D {
        let t = Texture2D::from_rgba8(self.w as u16, self.h as u16, &self.px);
        t.set_filter(FilterMode::Linear);
        t
    }
}

// =====================================================================
// Generatori di texture: vegetazione, rocce, segnaletica (organici)
// =====================================================================
struct TreeArt {
    base: Canvas,
    snow: Canvas,
}

#[derive(Clone, Copy)]
struct LeafPalette {
    dark: [f32; 3],
    mid: [f32; 3],
    light: [f32; 3],
}

/// Ramo con corteccia in rilievo: lato alto illuminato e lato basso in ombra.
fn bark_branch(c: &mut Canvas, x0: f32, y0: f32, x1: f32, y1: f32, r0: f32, r1: f32) {
    c.line(x0, y0, x1, y1, r0, r1, |_, _, t| {
        let l = 0.52 + 0.42 * t;
        [90.0 * l, 66.0 * l, 44.0 * l, 1.0]
    });
    c.line(x0 + 0.7, y0 - 0.7, x1 + 0.4, y1 - 0.4, r0 * 0.34, r1 * 0.26, |_, _, t| {
        let l = 0.80 + 0.20 * t;
        [146.0 * l, 116.0 * l, 84.0 * l, 0.62]
    });
    c.line(x0 - 0.4, y0 + 0.6, x1 - 0.2, y1 + 0.4, r0 * 0.30, r1 * 0.20, |_, _, _| {
        [34.0, 24.0, 16.0, 0.55]
    });
}

/// Ciuffo di foglie/aghi ritagliato a mano: bordo irregolare, luce dall'alto,
/// ombra profonda sotto e piccolo strato di neve sulle punte superiori.
fn tree_blob(
    c: &mut Canvas,
    snow: &mut Canvas,
    cx: f32,
    cy: f32,
    r: f32,
    seed: u32,
    pal: LeafPalette,
    spikes: usize,
    snow_amt: f32,
    bias: f32,
) {
    let mut s = seed.wrapping_mul(0x9E37_79B9) ^ 0xA53C_91E7;
    let n = 8 + (rnd(&mut s) * 5.0) as usize;
    let mut pts = Vec::with_capacity(n);
    for i in 0..n {
        let a = i as f32 / n as f32 * 2.0 * PI + (rnd(&mut s) - 0.5) * 0.22;
        let rad = r * (0.58 + 0.54 * rnd(&mut s));
        pts.push((cx + a.cos() * rad, cy + a.sin() * rad));
    }

    // massa d'ombra sotto il ciuffo: separa i rami e da' profondita' alla chioma
    let sh: Vec<(f32, f32)> = pts
        .iter()
        .map(|&(x, y)| (lerp(cx, x, 1.12), lerp(cy, y, 1.12) + r * 0.16))
        .collect();
    c.poly(&sh, |_, _| {
        [pal.dark[0] * 0.45, pal.dark[1] * 0.45, pal.dark[2] * 0.45, 1.0]
    });

    c.poly(&pts, |x, y| {
        let nx = (x - cx) / r;
        let ny = (y - cy) / r;
        let nz = (1.0 - nx * nx - ny * ny).max(0.0).sqrt();
        let mut lit = (nx * 0.42 - ny * 0.66 + nz * 0.52 + bias).clamp(0.0, 1.0);
        lit *= 0.66 + 0.34 * nz;
        lit += (noise((x * 1.4) as i32, (y * 1.4) as i32, seed & 0x7FFF) - 0.5) * 0.24;
        lit += (vnoise(x * 0.5, y * 0.5, seed.wrapping_add(17)) - 0.5) * 0.14;
        let lit = lit.clamp(0.0, 1.0);
        let rgb = if lit < 0.56 {
            lc(pal.dark, pal.mid, lit / 0.56)
        } else {
            lc(pal.mid, pal.light, (lit - 0.56) / 0.44)
        };
        [rgb[0], rgb[1], rgb[2], 1.0]
    });

    // punte sottili fuori dal ciuffo: silhouette frastagliata, non ellittica
    for _ in 0..spikes {
        let a = rnd(&mut s) * 2.0 * PI;
        let rr = r * (1.02 + 0.55 * rnd(&mut s));
        let l = 0.38 + 0.62 * rnd(&mut s);
        let lit = if a.sin() < 0.0 { pal.light } else { pal.mid };
        c.line(
            cx + a.cos() * r * 0.30,
            cy + a.sin() * r * 0.30,
            cx + a.cos() * rr,
            cy + a.sin() * rr,
            0.7,
            0.18,
            |_, _, _| [lit[0] * l, lit[1] * l, lit[2] * l, 0.9],
        );
    }

    // neve solo sui ciuffi alti, con bordo irregolare e qualche spiraglio
    if snow_amt > 0.02 {
        let mut ss = seed ^ 0x51ED_2701;
        if rnd(&mut ss) < 0.30 {
            return;
        }
        let nh = 5;
        let mut cap: Vec<(f32, f32)> = Vec::with_capacity((nh + 1) * 2);
        for i in 0..=nh {
            let t = i as f32 / nh as f32;
            let a = PI + t * PI;
            let rad = r * (0.78 + 0.20 * rnd(&mut ss));
            cap.push((cx + a.cos() * rad, cy + a.sin() * rad * 0.95));
        }
        for i in (0..=nh).rev() {
            let t = i as f32 / nh as f32;
            let a = PI + t * PI;
            let rad = r * (0.24 + 0.24 * rnd(&mut ss));
            cap.push((cx + a.cos() * rad, cy + a.sin() * rad * 0.55 + r * 0.11));
        }
        let base_a = (0.26 + 0.34 * snow_amt).clamp(0.0, 0.60);
        snow.poly(&cap, |x, y| {
            let n = vnoise(x * 0.8, y * 0.8, seed.wrapping_add(91));
            if n < 0.22 {
                [0.90, 0.94, 1.0, 0.0]
            } else {
                [0.93, 0.96, 1.0, base_a * (0.60 + 0.40 * n)]
            }
        });
    }
}

fn gen_pine(v: u32) -> TreeArt {
    let (w, h) = (96usize, 176usize);
    let mut c = Canvas::new(w, h);
    let mut sn = Canvas::new(w, h);
    let cx = 48.0f32;
    let pal = if v == 0 {
        LeafPalette { dark: [8.0, 26.0, 18.0], mid: [38.0, 74.0, 42.0], light: [122.0, 156.0, 82.0] }
    } else {
        LeafPalette { dark: [10.0, 30.0, 26.0], mid: [30.0, 78.0, 58.0], light: [98.0, 150.0, 112.0] }
    };

    // tronco con corteccia, crepe verticali e base allargata
    c.poly(
        &[(38.0, 176.0), (58.0, 176.0), (53.0, 128.0), (51.0, 96.0), (45.0, 96.0), (43.0, 128.0)],
        |x, y| {
            let u = ((x - 38.0) / 20.0).clamp(0.0, 1.0);
            let streak = vnoise(x * 0.95, y * 0.28, 171);
            let crack = if vnoise(x * 1.5, y * 0.22, 172) > 0.70 { 0.55 } else { 1.0 };
            let l = (0.22 + 0.68 * u) * (0.70 + 0.55 * streak) * crack;
            [102.0 * l, 74.0 * l, 48.0 * l, 1.0]
        },
    );
    for i in 0..5 {
        let x = 41.0 + i as f32 * 3.6;
        let y0 = 101.0 + noise(i, 1, 173) * 30.0;
        c.line(x, y0, x + (noise(i, 2, 174) - 0.5) * 3.0, 176.0, 0.6, 0.35, |_, _, _| {
            [22.0, 15.0, 10.0, 0.55]
        });
    }
    bark_branch(&mut c, 40.0, 170.0, 29.0, 176.0, 2.6, 1.0);
    bark_branch(&mut c, 56.0, 170.0, 67.0, 176.0, 2.6, 1.0);

    let mut seed: u32 = 0x51A3 + v * 97;
    let tiers = 14usize;
    for t in 0..tiers {
        let tf = t as f32 / (tiers - 1) as f32;
        let y = 9.0 + tf * 138.0;
        let len = 3.5 + tf * 41.0;
        for &side in [-1.0f32, 1.0f32].iter() {
            let r1 = rnd(&mut seed);
            let r2 = rnd(&mut seed);
            let droop = 0.18 + 0.32 * r1;
            let tipx = cx + side * len * (0.82 + 0.30 * r2);
            let tipy = y + len * droop + 2.0 * rnd(&mut seed);
            bark_branch(&mut c, cx + side * 2.0, y, tipx, tipy, 1.4 + tf * 0.9, 0.45);

            let nb = 3 + (len / 7.0).min(6.0) as usize;
            for b in 0..nb {
                let t2 = (b as f32 + 0.7) / (nb as f32 + 0.7);
                let bx = lerp(cx + side * 2.0, tipx, t2) + (rnd(&mut seed) - 0.5) * 2.4;
                let by = lerp(y - 1.0, tipy, t2) + (rnd(&mut seed) - 0.5) * 2.2;
                let rr = (1.6 + 3.4 * t2 + tf * 1.0) * (0.72 + 0.55 * rnd(&mut seed));
                if rnd(&mut seed) < 0.08 {
                    continue; // spiraglio di cielo tra le fronde
                }
                let snow_amt = if by < 112.0 {
                    ((112.0 - by) / 112.0).clamp(0.0, 1.0) * (0.35 + 0.65 * rnd(&mut seed))
                } else {
                    0.0
                };
                let bias = 0.15 * ((bx / w as f32) - 0.5) * 2.0
                    + 0.12 * (0.5 - by / h as f32) * 2.0;
                let spikes = 4 + (rnd(&mut seed) * 3.0) as usize;
                tree_blob(&mut c, &mut sn, bx, by, rr, seed, pal, spikes, snow_amt, bias);
            }
        }
    }

    // cima: piccoli ciuffi che chiudono la silhouette senza effetto "canna d'organo"
    for k in 0..7 {
        let y = 8.0 + k as f32 * 3.2;
        let r = 2.8 - k as f32 * 0.16;
        let bx = cx + (rnd(&mut seed) - 0.5) * 2.4;
        let snow_amt = (0.55 + 0.45 * rnd(&mut seed)).clamp(0.0, 1.0);
        tree_blob(&mut c, &mut sn, bx, y, r.max(1.4), seed, pal, 3, snow_amt, 0.20);
    }

    c.dilate();
    sn.dilate();
    TreeArt { base: c, snow: sn }
}

fn gen_oak(v: u32) -> TreeArt {
    let (w, h) = (128usize, 160usize);
    let mut c = Canvas::new(w, h);
    let mut sn = Canvas::new(w, h);
    let pal = if v == 0 {
        LeafPalette { dark: [12.0, 30.0, 17.0], mid: [48.0, 84.0, 36.0], light: [136.0, 158.0, 68.0] }
    } else {
        LeafPalette { dark: [14.0, 30.0, 24.0], mid: [42.0, 78.0, 48.0], light: [114.0, 152.0, 84.0] }
    };

    // tronco massiccio, corteccia e base allargata
    c.poly(
        &[(46.0, 160.0), (82.0, 160.0), (76.0, 142.0), (72.0, 112.0), (70.0, 96.0), (58.0, 96.0), (56.0, 112.0), (52.0, 142.0)],
        |x, y| {
            let u = ((x - 46.0) / 36.0).clamp(0.0, 1.0);
            let streak = vnoise(x * 0.9, y * 0.35, 181);
            let crack = if vnoise(x * 1.4, y * 0.20, 182) > 0.72 { 0.55 } else { 1.0 };
            let l = (0.26 + 0.62 * u) * (0.72 + 0.50 * streak) * crack;
            [96.0 * l, 70.0 * l, 46.0 * l, 1.0]
        },
    );
    for i in 0..6 {
        let x = 51.0 + i as f32 * 4.6;
        let y0 = 104.0 + noise(i, 3, 183) * 38.0;
        c.line(x, y0, x + (noise(i, 4, 184) - 0.5) * 4.0, 160.0, 0.7, 0.4, |_, _, _| {
            [24.0, 16.0, 10.0, 0.55]
        });
    }

    // rami principali visibili attraverso i vuoti della chioma
    let limbs = [
        (64.0f32, 110.0f32, 36.0f32, 78.0f32, 4.2f32, 1.7f32),
        (64.0, 108.0, 94.0, 74.0, 4.4, 1.7),
        (64.0, 104.0, 52.0, 52.0, 3.0, 1.2),
        (64.0, 102.0, 80.0, 50.0, 3.0, 1.2),
        (64.0, 100.0, 64.0, 42.0, 2.4, 1.0),
    ];
    for &(x0, y0, x1, y1, r0, r1) in limbs.iter() {
        bark_branch(&mut c, x0, y0, x1, y1, r0, r1);
    }
    bark_branch(&mut c, 50.0, 112.0, 26.0, 94.0, 2.4, 0.9);
    bark_branch(&mut c, 78.0, 110.0, 102.0, 92.0, 2.4, 0.9);

    let (ccx, ccy, rx, ry) = if v == 0 {
        (64.0f32, 58.0f32, 55.0f32, 45.0f32)
    } else {
        (64.0f32, 64.0f32, 58.0f32, 38.0f32)
    };
    let mut seed: u32 = 901 + v * 17;
    let n = if v == 0 { 138 } else { 122 };
    for i in 0..n {
        let ang = rnd(&mut seed) * 2.0 * PI;
        let rr = (0.12 + 0.88 * rnd(&mut seed).sqrt()).min(1.0);
        let bx = ccx + ang.cos() * rr * rx + (rnd(&mut seed) - 0.5) * 3.0;
        let by = ccy + ang.sin() * rr * ry * (0.92 + 0.12 * rnd(&mut seed)) + (rnd(&mut seed) - 0.5) * 2.0;
        if rnd(&mut seed) < 0.09 {
            continue; // piccoli spiragli di cielo
        }
        if by > ccy + ry * 0.52 && rnd(&mut seed) < 0.20 {
            continue; // sotto la chioma si intravedono i rami
        }
        let r = 2.8 + rnd(&mut seed) * 3.4;
        let up = ((ccy + ry * 0.35 - by) / ry).clamp(0.0, 1.0);
        let snow_amt = if by < ccy + ry * 0.65 { up * (0.35 + 0.65 * rnd(&mut seed)) } else { 0.0 };
        let bias = 0.15 * ((bx / w as f32) - 0.5) * 2.0
            + 0.12 * (0.5 - by / h as f32) * 2.0;
        let spikes = if i % 3 == 0 { 3 } else { 2 };
        tree_blob(&mut c, &mut sn, bx, by, r, seed, pal, spikes, snow_amt, bias);
    }

    c.dilate();
    sn.dilate();
    TreeArt { base: c, snow: sn }
}

fn gen_bush() -> Canvas {
    let mut c = Canvas::new(64, 40);
    let mut seed: u32 = 4321;
    let mut blobs: Vec<(f32, f32, f32)> = Vec::new();
    for _ in 0..26 {
        let ang = rnd(&mut seed) * 2.0 * PI;
        let rr = rnd(&mut seed).sqrt();
        blobs.push((32.0 + ang.cos() * rr * 26.0, 24.0 + ang.sin() * rr * 11.0, 4.5 + rnd(&mut seed) * 5.5));
    }
    blobs.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap());
    let dark = [13.0f32, 32.0, 18.0];
    let mid = [44.0f32, 74.0, 34.0];
    let light = [112.0f32, 136.0, 60.0];
    for &(bx, by, r) in blobs.iter() {
        c.ellipse(bx, by, r, r, |x, y| {
            let nx = (x - bx) / r;
            let ny = (y - by) / r;
            let nz = (1.0 - nx * nx - ny * ny).max(0.0).sqrt();
            let lit = (-nx * 0.35 - ny * 0.65 + nz * 0.65).clamp(0.0, 1.0);
            let top = 1.0 - ((by - 13.0) / 22.0).clamp(0.0, 1.0);
            let mut l = (0.12 + 0.88 * lit) * (0.35 + 0.65 * top);
            l += (noise((x / 1.5) as i32, (y / 1.5) as i32, 33) - 0.5) * 0.32;
            let l = (l * 1.3).clamp(0.0, 1.0);
            let c3 = if l < 0.5 { lc(dark, mid, l * 2.0) } else { lc(mid, light, (l - 0.5) * 2.0) };
            [c3[0], c3[1], c3[2], 1.0]
        });
    }
    c.dilate();
    c
}

fn gen_rock() -> Canvas {
    let mut c = Canvas::new(64, 48);
    let cx = 32.0f32;
    let cy = 28.0f32;
    let n = 13usize;
    let mut pts: Vec<(f32, f32)> = Vec::new();
    for i in 0..n {
        let a = i as f32 / n as f32 * 2.0 * PI;
        let r = 1.0 + (noise(i as i32, 3, 31) - 0.5) * 0.45;
        pts.push((cx + a.cos() * 25.0 * r, (cy + a.sin() * 17.0 * r).min(45.0)));
    }
    // base opaca per evitare giunzioni trasparenti tra le sfaccettature
    c.poly(&pts, |_, _| [86.0, 82.0, 76.0, 1.0]);
    for i in 0..n {
        let p0 = pts[i];
        let p1 = pts[(i + 1) % n];
        let facet = 0.28 + 0.62 * noise(i as i32, 5, 37);
        c.poly(&[(cx, cy - 3.0), p0, p1], |x, y| {
            let mut l = facet * (0.80 + 0.40 * noise((x / 1.6) as i32, (y / 1.6) as i32, 13));
            l *= 1.0 - 0.30 * ((y - 12.0) / 34.0).clamp(0.0, 1.0);
            let l = l.clamp(0.0, 1.0);
            let mut col = [38.0 + 125.0 * l, 36.0 + 118.0 * l, 32.0 + 108.0 * l];
            if y < 24.0 && noise((x / 2.0) as i32, (y / 2.0) as i32, 43) > 0.62 {
                col = [col[0] * 0.55 + 14.0, col[1] * 0.85 + 22.0, col[2] * 0.5];
            }
            [col[0], col[1], col[2], 1.0]
        });
    }
    for i in 0..n {
        if noise(i as i32, 9, 51) > 0.45 {
            let p = pts[i];
            c.line(p.0, p.1, lerp(p.0, cx, 0.55), lerp(p.1, cy, 0.55), 0.7, 0.4, |_, _, _| [20.0, 18.0, 16.0, 0.55]);
        }
    }
    c.dilate();
    c
}

fn gen_tuft() -> Canvas {
    let mut c = Canvas::new(32, 24);
    for i in 0..12 {
        let fi = i as f32;
        let bx = 4.0 + fi * 2.1 + (noise(i, 1, 41) - 0.5) * 1.5;
        let tipx = bx + (fi - 5.5) * 1.5 + (noise(i, 2, 41) - 0.5) * 3.0;
        let tipy = 23.0 - (8.0 + noise(i, 3, 41) * 12.0);
        let dry = noise(i, 4, 41) > 0.6;
        c.line(bx, 23.0, tipx, tipy, 1.3, 0.4, |_, _, t| {
            let c3 = if dry {
                lc([84.0, 70.0, 36.0], [180.0, 156.0, 88.0], t)
            } else {
                lc([34.0, 52.0, 22.0], [138.0, 146.0, 70.0], t)
            };
            [c3[0], c3[1], c3[2], 1.0]
        });
    }
    c.dilate();
    c
}

fn gen_pebbles() -> Canvas {
    let mut c = Canvas::new(32, 14);
    let st = [
        (6.0f32, 9.0f32, 4.0f32, 3.0f32),
        (13.0, 10.0, 5.0, 3.5),
        (21.0, 9.0, 4.0, 3.0),
        (27.0, 10.0, 3.0, 2.5),
        (17.0, 6.0, 3.0, 2.2),
        (9.0, 5.0, 2.5, 2.0),
    ];
    for &(px, py, rx, ry) in st.iter() {
        c.ellipse(px, py, rx, ry, |x, y| {
            let g = noise((x * 2.0) as i32, (y * 2.0) as i32, 55) - 0.5;
            let l = (0.5 - 0.5 * ((y - py) / ry) * 0.6 - 0.5 * ((x - px) / rx) * 0.4 + g * 0.25).clamp(0.0, 1.0);
            [58.0 + 112.0 * l, 55.0 + 108.0 * l, 50.0 + 98.0 * l, 1.0]
        });
    }
    c.dilate();
    c
}

fn gen_bamboo(v: u8) -> Canvas {
    let (w, h) = (96usize, 200usize);
    let mut c = Canvas::new(w, h);
    let mut seed: u32 = 0xBAB0 + (v as u32) * 131;
    let canes = 3usize + (v as usize % 3);
    let tall = 0.78 + (v as f32) * 0.07;
    for k in 0..canes {
        let fx = 12.0 + (k as f32 + 0.5) * (w as f32 - 24.0) / canes as f32 + (rnd(&mut seed) - 0.5) * 5.0;
        let lean = (fx - 48.0) * 0.16 + (rnd(&mut seed) - 0.5) * 12.0;
        let base_y = h as f32 - 2.0;
        let top_y = base_y - (base_y - 10.0) * (tall * (0.88 + rnd(&mut seed) * 0.18)).min(1.0);
        let width = 2.1 + rnd(&mut seed) * 1.5;
        let tone = 0.70 + rnd(&mut seed) * 0.30;
        let segs = 10usize;
        for s in 0..segs {
            let t0 = s as f32 / segs as f32;
            let t1 = (s + 1) as f32 / segs as f32;
            let x0 = fx + lean * t0;
            let x1 = fx + lean * t1;
            let y0 = base_y - (base_y - top_y) * t0;
            let y1 = base_y - (base_y - top_y) * t1;
            c.line(x0, y0, x1, y1, width, 0.35, |x, y, t| {
                let grain = (noise(x as i32, (y * 0.5) as i32, 610 + v as u32) - 0.5) * 0.28;
                let l = ((0.58 + 0.42 * t + grain) * tone).clamp(0.0, 1.25);
                [74.0 * l, 132.0 * l, 56.0 * l, 1.0]
            });
            let nx = lerp(x0, x1, 0.94);
            let ny = lerp(y0, y1, 0.94);
            c.ellipse(nx, ny, width * 0.82, 1.15, |_, _| [42.0 * tone, 84.0 * tone, 34.0 * tone, 1.0]);
            if t1 > 0.34 && rnd(&mut seed) < 0.78 {
                let side = if rnd(&mut seed) < 0.5 { -1.0 } else { 1.0 };
                let lx = nx + side * (5.0 + rnd(&mut seed) * 9.0);
                let ly = ny - 2.0 - rnd(&mut seed) * 7.0;
                let g = 0.72 + rnd(&mut seed) * 0.45;
                c.line(nx, ny, lx, ly, 1.2, 0.5, |_, _, t| {
                    let l = (0.60 + 0.45 * t) * g;
                    [58.0 * l, 118.0 * l, 40.0 * l, 1.0]
                });
                let lw = 4.5 + rnd(&mut seed) * 5.0;
                let lh = 1.4 + rnd(&mut seed) * 1.5;
                c.ellipse(lx, ly, lw * 0.62, lh, |_, y| {
                    let lit = 0.62 + 0.38 * (1.0 - ((y - ly) / lh).clamp(-1.0, 1.0).abs());
                    let l = (lit * g).clamp(0.0, 1.2);
                    [88.0 * l, 154.0 * l, 62.0 * l, 1.0]
                });
            }
        }
        let tx = fx + lean;
        for _ in 0..3 {
            let side = if rnd(&mut seed) < 0.5 { -1.0 } else { 1.0 };
            let lx = tx + side * (4.0 + rnd(&mut seed) * 8.0);
            let ly = top_y + rnd(&mut seed) * 5.0;
            c.line(tx, top_y + 2.0, lx, ly, 1.2, 0.5, |_, _, t| {
                let l = 0.75 + 0.30 * t;
                [96.0 * l, 160.0 * l, 66.0 * l, 1.0]
            });
        }
    }
    c.dilate();
    c
}

fn gen_waterfall(v: u8) -> Canvas {
    let (w, h) = if v % 2 == 0 { (48usize, 96usize) } else { (56usize, 110usize) };
    let mut c = Canvas::new(w, h);
    let cx = w as f32 * 0.5;
    let top = 14.0f32;
    let bot = h as f32 - 10.0;

    // acqua
// acqua: flusso verticale irregolare e bordi laterali sfumati
    c.poly(&[
        (cx - w as f32 * 0.18, top),
        (cx + w as f32 * 0.18, top),
        (cx + w as f32 * 0.34, bot),
        (cx - w as f32 * 0.34, bot),
    ], |x, y| {
        let t = ((y - top) / (bot - top)).clamp(0.0, 1.0);
        let fade_top = (t / 0.14).clamp(0.0, 1.0);
        let fade_bot = ((1.0 - t) / 0.12).clamp(0.0, 1.0);

        let n1 = noise((x * 0.55) as i32, (y * 0.75) as i32, 733u32 + v as u32);
        let n2 = noise((x * 1.1) as i32, (y * 0.35) as i32, 911u32 + v as u32);

        let sway = ((y * 0.16) + v as f32 * 0.7).sin() * 2.5 + (n2 - 0.5) * 4.0;
        let dx = x - cx + sway;
        let half_w = (w as f32 * (0.18 + 0.16 * t + (n1 - 0.5) * 0.06)).max(1.0);

        let edge_t = (dx.abs() / half_w).clamp(0.0, 1.0);
        let edge_fade = (1.0 - edge_t.powf(1.6)).clamp(0.0, 1.0);
        let edge_dark = (1.0 - edge_t * 0.25).clamp(0.70, 1.0);

        let streak = (0.5 + 0.5 * ((x * 0.55 + (n1 - 0.5) * 3.5) + y * 0.18).sin()) * 0.22;
        let spray = (0.5 + 0.5 * ((y * 0.45 - v as f32 * 1.8) + n2 * 3.0).sin()) * 0.18;

        let a = ((0.58 + 0.14 * t + streak + spray) * fade_top * fade_bot.max(0.45) * edge_fade)
            .clamp(0.0, 0.82);
        let l = (0.68 + 0.22 * n1 + streak + spray * 0.6) * edge_dark;

        [145.0 * l, 202.0 * l, 238.0 * l, a]
    });

    // schiuma e spruzzi alla base
    c.ellipse(cx, bot + 1.0, w as f32 * 0.38, 10.0, |x: f32, y: f32| {
        let n = noise((x * 0.65) as i32, (y * 0.8) as i32, 517u32 + v as u32);
        let dy = ((y - (bot + 1.0)).abs() / 10.0).clamp(0.0, 1.0);
        let dx = ((x - cx).abs() / (w as f32 * 0.38).max(1.0)).clamp(0.0, 1.0);
        let radial = ((1.0 - dx).max(0.0) * (1.0 - dy).max(0.0)).powf(0.8);
        let a = ((0.35 + 0.35 * n) * radial).clamp(0.0, 0.75);
        [225.0, 238.0, 248.0, a]
    });
    c
}

/// Cumulo basso e largo: bordi che si assottigliano a zero, cresta e base sfumate.
fn gen_mound(v: u8) -> Canvas {
    let (w, h) = (192usize, 96usize);
    let (wf, hf) = (w as f32, h as f32);
    let seed = 880u32 + v as u32 * 29;
    let mut c = Canvas::new(w, h);
    for x in 0..w {
        let u = x as f32 / wf;
        let e = (u * PI).sin().powf(0.9);
        let wob = 0.10 * (u * PI * 2.0 + v as f32).sin() + 0.06 * (vnoise(x as f32 * 0.05, 0.0, seed) - 0.5);
        let top = hf * (1.0 - (0.10 + 0.34 * e * (1.0 + wob)).clamp(0.0, 0.5));
        for y in top.floor() as usize..h {
            let yf = y as f32 + 0.5;
            let d = ((yf - top) / (hf - top).max(1.0)).clamp(0.0, 1.0);
            let grain = vnoise(x as f32 * 0.10, yf * 0.14, seed + 5);
            let l = (0.78 + 0.12 * (grain - 0.5) - 0.10 * d).clamp(0.3, 1.0);
            let a_top = ((yf - top) / 14.0).clamp(0.0, 1.0).powf(0.8);
            let a_base = 1.0 - 0.65 * ((yf - hf * 0.80) / (hf * 0.20)).clamp(0.0, 1.0);
            c.put(x as i32, y as i32, [222.0 * l, 206.0 * l, 176.0 * l, a_top * a_base * 0.92]);
        }
    }
    c.dilate();
    c
}

/// Duna laterale: creste arrotondate e sfumature di sabbia. I colori sono
/// neutri-caldi, così la luce del meteo e la palette del livello fanno il resto.
fn gen_dune(v: u8) -> Canvas {
    if v >= 2 { return gen_mound(v); }
    let (w, h) = (192usize, 96usize);
    let wf = w as f32;
    let hf = h as f32;
    let seed = 720u32 + v as u32 * 37;
    let mut crest = vec![0.0f32; w];
    for x in 0..w {
        let u = x as f32 / wf;
        let big = (u * PI * (if v % 2 == 0 { 1.0 } else { 1.5 })).sin().max(0.0).powf(1.6);
        let small = 0.35 * (u * PI * 3.0 + 0.8).sin().max(0.0).powf(2.0);
        let jitter = 0.05 * (noise((x / 8) as i32, 0, seed) - 0.5);
        crest[x] = hf * (0.16 + 0.66 * big + 0.12 * small + jitter).clamp(0.12, 0.98);
    }
    for _ in 0..3 {
        let src = crest.clone();
        for x in 0..w {
            let l = src[(x + w - 1) % w];
            let r = src[(x + 1) % w];
            crest[x] = (l + 2.0 * src[x] + r) * 0.25;
        }
    }
    let mut c = Canvas::new(w, h);
    for x in 0..w {
        let top = crest[x];
        let slope = (crest[(x + 4) % w] - crest[(x + w - 4) % w]) * 0.125;
        let edge = (x as f32 / 12.0).min((wf - x as f32) / 12.0).clamp(0.0, 1.0);
        for y in top.floor() as usize..h {
            let depth = ((y as f32 + 0.5 - top) / (hf - top).max(1.0)).clamp(0.0, 1.0);
            let grain = vnoise(x as f32 * 0.10, y as f32 * 0.14, seed + 5);
            let ripple = (x as f32 * 0.28 + y as f32 * 0.12).sin() * 0.5 + 0.5;
            let lit = (0.70 - 0.42 * slope + 0.16 * (grain - 0.5) + 0.06 * (ripple - 0.5)).clamp(0.25, 1.10);
            let l = lit * (1.0 - 0.20 * depth);
            let a = if y as f32 - top < 1.0 { edge.clamp(0.0, 1.0) } else { 1.0 };
            c.put(x as i32, y as i32, [222.0 * l, 206.0 * l, 176.0 * l, a]);
        }
    }
    c.dilate();
    c
}

/// Cammello in quattro fotogrammi di passo: zampe alternate e piccolo
/// sollevamento del corpo. La sagoma e' volutamente semplice e leggibile
/// anche quando il sprite e' lontano e offuscato dalla foschia.
fn gen_camel(frame: u8) -> Canvas {
    let mut c = Canvas::new(96, 96);
    let f = (frame % 4) as usize;
    let swing = [0.0f32, 4.5, 0.0, -4.5][f];
    let lift = [0.0f32, 2.0, 0.0, 2.0][f];
    let coat = |x: f32, y: f32| {
        let l = 0.80 + 0.20 * noise((x * 0.6) as i32, (y * 0.6) as i32, 617 + f as u32);
        [206.0 * l, 182.0 * l, 146.0 * l, 1.0]
    };
    // zampe posteriori e anteriori (fasi opposte per rendere il passo)
    for &(base, phase) in [(34.0f32, -1.0f32), (62.0f32, 1.0f32)].iter() {
        for &side in [-2.5f32, 2.5].iter() {
            let dx = base + side + swing * phase + (side.signum() * 1.0);
            let foot = 88.0 - lift * (if side > 0.0 { 1.0 } else { 0.4 });
            c.line(dx, 60.0, dx + swing * phase * 0.4, foot, 2.3, 1.5, |_, _, _| [148.0, 126.0, 96.0, 1.0]);
        }
    }
    // corpo e doppia gobba
    c.ellipse(47.0, 53.0 - lift * 0.4, 23.0, 10.0, coat);
    c.ellipse(38.0, 43.0 - lift * 0.5, 9.0, 10.0, coat);
    c.ellipse(56.0, 42.0 - lift * 0.5, 10.0, 11.0, coat);
    // coda
    c.line(25.0, 49.0 - lift * 0.4, 14.0, 60.0 - lift * 0.3, 1.8, 0.8, |_, _, _| [120.0, 100.0, 76.0, 1.0]);
    // collo e testa
    c.poly(
        &[(62.0, 56.0 - lift * 0.4), (68.0, 56.0 - lift * 0.4), (76.0, 24.0 - lift * 0.5), (68.0, 20.0 - lift * 0.5)],
        coat,
    );
    c.ellipse(76.0, 20.0 - lift * 0.5, 8.0, 5.5, coat);
    c.poly(
        &[(78.0, 23.0 - lift * 0.5), (88.0, 24.0 - lift * 0.5), (85.0, 28.0 - lift * 0.5), (77.0, 26.0 - lift * 0.5)],
        coat,
    );
    c.line(72.0, 15.0 - lift * 0.5, 70.0, 10.0 - lift * 0.5, 1.4, 0.9, |_, _, _| [120.0, 96.0, 72.0, 1.0]);
    // contorno scuro: la sagoma resta distinguibile controluce
    c.line(62.0, 55.0 - lift * 0.4, 68.0, 22.0 - lift * 0.5, 0.9, 0.7, |_, _, _| [70.0, 52.0, 36.0, 0.45]);
    c.dilate();
    c
}

fn gen_sign() -> Canvas {
    let mut c = Canvas::new(64, 112);
    // palo zincato con riflesso
    c.poly(&[(29.0, 112.0), (36.0, 112.0), (36.0, 50.0), (29.0, 50.0)], |x, y| {
        let u = ((x - 29.0) / 7.0).clamp(0.0, 1.0);
        let spec = gauss(u - 0.28, 0.12) * 0.5;
        let g = 0.92 + 0.16 * noise(x as i32, (y / 3.0) as i32, 91);
        let l = (0.38 + 0.50 * (1.0 - u)) * g + spec;
        [140.0 * l, 144.0 * l, 150.0 * l, 1.0]
    });
    // bordo scuro e fondo giallo opaco/sporco
    c.poly(&[(1.0, 3.0), (63.0, 3.0), (63.0, 55.0), (1.0, 55.0)], |_, _| [22.0, 22.0, 24.0, 1.0]);
    c.poly(&[(3.5, 5.5), (60.5, 5.5), (60.5, 52.5), (3.5, 52.5)], |x, y| {
        let dirt = fbm(x * 0.12, y * 0.12, 61, 3);
        let mut l = 1.0 - 0.30 * dirt - 0.16 * ((y - 5.5) / 47.0);
        if y < 7.0 || x < 5.0 {
            l += 0.08;
        }
        [214.0 * l, 164.0 * l, 30.0 * l, 1.0]
    });
    for &k in [6.0f32, 25.0f32].iter() {
        c.poly(
            &[
                (10.0 + k, 12.0),
                (20.0 + k, 12.0),
                (32.0 + k, 29.0),
                (20.0 + k, 46.0),
                (10.0 + k, 46.0),
                (22.0 + k, 29.0),
            ],
            |x, y| {
                let g = 0.9 + 0.2 * noise(x as i32, y as i32, 63);
                [26.0 * g, 26.0 * g, 28.0 * g, 1.0]
            },
        );
    }
    for &(bx, by) in [(6.5f32, 8.5f32), (57.5, 8.5), (6.5, 49.5), (57.5, 49.5)].iter() {
        c.ellipse(bx, by, 1.4, 1.4, |_, _| [150.0, 150.0, 156.0, 1.0]);
    }
    c.dilate();
    c
}

// ---------------------------------------------------------------------
// Ostacoli stradali: coni, barriere da cantiere, casse/pneumatici, cartelli
// ---------------------------------------------------------------------
fn gen_cone() -> Canvas {
    let mut c = Canvas::new(48, 64);
    // base nera piu' larga e "pesante" per contrasto a terra
    c.poly(&[(1.0, 54.0), (47.0, 54.0), (47.0, 63.0), (1.0, 63.0)], |x, y| {
        let u = ((x - 1.0) / 46.0).clamp(0.0, 1.0);
        let top = if y < 56.0 { 1.15 } else { 0.75 };
        let l = (0.35 + 0.45 * (1.0 - (u - 0.3).abs())) * top;
        [28.0 * l, 28.0 * l, 32.0 * l, 1.0]
    });
    // corpo arancione ad alto contrasto con bande bianche larghe
    c.poly(&[(18.0, 4.0), (30.0, 4.0), (42.0, 56.0), (6.0, 56.0)], |x, y| {
        let half = 6.0 + (y - 4.0) * 0.33;
        let u = ((x - 24.0) / half).clamp(-1.0, 1.0);
        let shade = 0.72 + 0.28 * (-u) + 0.22 * gauss(u + 0.35, 0.20);
        let band = (y > 18.0 && y < 28.0) || (y > 36.0 && y < 46.0);
        let edge = 1.0 - 0.18 * u.abs().powf(2.0);
        if band {
            [255.0 * shade * edge, 252.0 * shade * edge, 244.0 * shade * edge, 1.0]
        } else {
            [255.0 * shade * edge, 118.0 * shade * edge, 10.0 * shade * edge, 1.0]
        }
    });
    // bordo scuro sottile per staccare il cono dallo sfondo
    c.line(18.0, 4.0, 6.0, 56.0, 0.8, 0.8, |_, _, _| [35.0, 18.0, 8.0, 0.55]);
    c.line(30.0, 4.0, 42.0, 56.0, 0.8, 0.8, |_, _, _| [35.0, 18.0, 8.0, 0.45]);
    // tacca riflettente in cima
    c.poly(&[(21.5, 7.0), (26.5, 7.0), (27.5, 11.5), (20.5, 11.5)], |_, _| [255.0, 245.0, 235.0, 1.0]);
    c.dilate();
    c
}

fn gen_barrier() -> Canvas {
    let mut c = Canvas::new(128, 64);
    // gambe
    for &(a, b) in [(16.0f32, 26.0f32), (102.0f32, 112.0f32)].iter() {
        c.poly(&[(a, 40.0), (b, 40.0), (b + 3.0, 63.0), (a - 3.0, 63.0)], |x, _| {
            let l = 0.55 + 0.30 * ((x - a) / 10.0).clamp(0.0, 1.0);
            [92.0 * l, 94.0 * l, 100.0 * l, 1.0]
        });
    }
    // due traverse a strisce diagonali rosse e bianche
    for &(y0, y1) in [(6.0f32, 21.0f32), (24.0f32, 39.0f32)].iter() {
        c.poly(&[(3.0, y0), (125.0, y0), (125.0, y1), (3.0, y1)], |x, y| {
            let stripe = (((x + y * 1.2) / 11.0).floor() as i32) % 2 == 0;
            let edge = if y < y0 + 1.8 { 1.15 } else if y > y1 - 2.0 { 0.72 } else { 1.0 };
            if stripe {
                [226.0 * edge, 40.0 * edge, 36.0 * edge, 1.0]
            } else {
                [238.0 * edge, 238.0 * edge, 232.0 * edge, 1.0]
            }
        });
    }
    // lampeggiante ambra sul lato sinistro
    c.ellipse(11.0, 3.0, 5.0, 3.2, |_, _| [255.0, 176.0, 30.0, 1.0]);
    c.dilate();
    c
}

fn gen_crate(variant: u8) -> Canvas {
    let mut c = Canvas::new(80, 64);
    if variant == 0 {
        c.poly(&[(8.0, 10.0), (72.0, 10.0), (72.0, 61.0), (8.0, 61.0)], |x, y| {
            let g = 0.86 + 0.28 * noise(x as i32, (y / 2.0) as i32, 71);
            let plank = ((y - 10.0) / 12.7).fract();
            let l = g * if plank < 0.08 { 0.55 } else { 1.0 };
            [168.0 * l, 118.0 * l, 62.0 * l, 1.0]
        });
        for &(x0, x1) in [(8.0f32, 15.0f32), (65.0f32, 72.0f32)].iter() {
            c.poly(&[(x0, 10.0), (x1, 10.0), (x1, 61.0), (x0, 61.0)], |_, _| [110.0, 76.0, 38.0, 1.0]);
        }
        c.poly(&[(8.0, 12.0), (14.0, 10.0), (72.0, 59.0), (66.0, 61.0)], |_, _| [96.0, 66.0, 32.0, 1.0]);
    } else {
        // pila di pneumatici
        for &(cy, cxs) in [(50.0f32, 40.0f32), (36.0, 40.0), (22.0, 40.0)].iter() {
            c.ellipse(cxs, cy, 30.0, 13.0, |x, y| {
                let l = 0.35 + 0.35 * gauss((x - 24.0) / 30.0, 0.5) + 0.12 * noise(x as i32, y as i32, 73);
                [34.0 * l + 6.0, 34.0 * l + 6.0, 38.0 * l + 6.0, 1.0]
            });
            c.ellipse(cxs, cy - 1.0, 14.0, 5.0, |_, _| [12.0, 12.0, 14.0, 1.0]);
        }
    }
    c.dilate();
    c
}

/// Cartelli triangolari di pericolo: 0 lavori, 1 fondo scivoloso, 2 caduta massi.

fn gen_board(kind: u8) -> Canvas {
    let mut c = Canvas::new(96, 128);
    // palo
    c.poly(&[(43.0, 128.0), (53.0, 128.0), (53.0, 56.0), (43.0, 56.0)], |x, y| {
        let u = ((x - 43.0) / 10.0).clamp(0.0, 1.0);
        let l = (0.35 + 0.55 * (1.0 - u)) * (0.95 + 0.08 * noise(x as i32, (y / 3.0) as i32, 121));
        [150.0 * l, 154.0 * l, 160.0 * l, 1.0]
    });
    // pannello (verde info / blu ponte / giallo attenzione)
    let (bg0, bg1, edge, ink) = match kind {
        0 => ([42.0, 108.0, 168.0], [24.0, 74.0, 132.0], [228.0, 236.0, 244.0], [236.0, 244.0, 250.0]),
        1 => ([44.0, 126.0, 82.0], [28.0, 92.0, 58.0], [226.0, 238.0, 228.0], [236.0, 246.0, 238.0]),
        2 => ([214.0, 164.0, 34.0], [182.0, 126.0, 20.0], [40.0, 40.0, 38.0], [34.0, 34.0, 34.0]),
        _ => ([52.0, 132.0, 148.0], [30.0, 96.0, 118.0], [228.0, 240.0, 242.0], [236.0, 248.0, 250.0]),
    };
    c.poly(&[(6.0, 10.0), (90.0, 10.0), (90.0, 62.0), (6.0, 62.0)], |_, _| [edge[0], edge[1], edge[2], 1.0]);
    c.poly(&[(9.0, 13.0), (87.0, 13.0), (87.0, 59.0), (9.0, 59.0)], |x, y| {
        let t = ((y - 13.0) / 46.0).clamp(0.0, 1.0);
        let l = 1.0 - 0.16 * t - 0.08 * noise(x as i32, y as i32, 133);
        [lerp(bg0[0], bg1[0], t) * l, lerp(bg0[1], bg1[1], t) * l, lerp(bg0[2], bg1[2], t) * l, 1.0]
    });
    let px = |c: &mut Canvas, gx: i32, gy: i32, s: i32| {
        let x0 = 14.0 + gx as f32 * s as f32;
        let y0 = 20.0 + gy as f32 * s as f32;
        c.poly(&[(x0, y0), (x0 + s as f32, y0), (x0 + s as f32, y0 + s as f32), (x0, y0 + s as f32)], |_, _| [ink[0], ink[1], ink[2], 1.0]);
    };
    let draw = |c: &mut Canvas, rows: &[&str], s: i32, yoff: i32| {
        for (gy, row) in rows.iter().enumerate() {
            for (gx, ch) in row.chars().enumerate() {
                if ch == '#' { px(c, gx as i32, gy as i32 + yoff, s); }
            }
        }
    };
    match kind {
        0 => {
            // PONTE
            draw(&mut c, &["###..##..#..#.#.#.###","#..#.#.#.##.#.#.#.#..","###..#.#.#.##.#.#.##.","#....#.#.#..#.#.#.#..","#.....##.#..#..#..###"], 3, 0);
            // icona onda sotto
            for i in 0..11 { let x = 16.0 + i as f32 * 6.0; let y = 48.0 + if i%2==0 { -2.0 } else { 2.0 }; c.line(x, y, x+6.0, 48.0 + if i%2==0 {2.0} else {-2.0}, 1.4, 1.2, |_,_,_| [ink[0], ink[1], ink[2], 0.9]); }
        }
        1 => {
            // GALL
            draw(&mut c, &["###..##..#...#...","#...#..#.#...#...","#.#.#.##.#...#...","#.#.#..#.#...#...","###.#..#.###.###."], 3, 1);
        }
        2 => {
            // CURVA (freccia)
            draw(&mut c, &["..#..#..#.#.###...##.",".#.#.#..#.#.#..#.#..#","###..#..###.###..####","#..#.#..#.#.#.#..#..#","#..#..##.#.#.#..#.#..#"], 2, 1);
            c.poly(&[(66.0, 24.0), (82.0, 36.0), (66.0, 48.0), (66.0, 40.0), (48.0, 40.0), (48.0, 32.0), (66.0, 32.0)], |_, _| [34.0, 34.0, 34.0, 1.0]);
        }
        _ => {
            // COSTA
            draw(&mut c, &[".##..##...##.#.#.##.","#...#..#.#...#.#.#.#","#...#..#..#..#.#.##.","#...#..#...#.#.#.#.#",".##..##..##...#..#.#"], 2, 1);
            c.poly(&[(18.0, 46.0), (78.0, 46.0), (78.0, 54.0), (18.0, 54.0)], |_, _| [210.0, 232.0, 236.0, 0.9]);
        }
    }
    c.dilate();
    c
}

fn gen_lighthouse() -> Canvas {
    let mut c = Canvas::new(64, 192);
    // base rocciosa piu' scura (contrasto con la torre)
    c.poly(&[(6.0, 192.0), (58.0, 192.0), (50.0, 168.0), (14.0, 168.0)], |x, y| {
        let n = 0.78 + 0.28 * noise((x * 0.45) as i32, (y * 0.45) as i32, 211);
        [78.0 * n, 74.0 * n, 70.0 * n, 1.0]
    });
    // torre a tronco di cono con bande rosse/bianche piu' contrastate
    c.poly(&[(16.0, 172.0), (48.0, 172.0), (42.0, 46.0), (22.0, 46.0)], |x, y| {
        let u = ((x - 32.0) / 16.0).clamp(-1.0, 1.0);
        let shade = 0.68 + 0.32 * (1.0 - u.abs()) + 0.12 * (-u);
        let band = ((y / 20.0).floor() as i32) % 2 == 0;
        let (r, g, b) = if band { (248.0, 248.0, 242.0) } else { (224.0, 44.0, 34.0) };
        [r * shade, g * shade, b * shade, 1.0]
    });
    // bordo scuro per leggibilita' silhouette
    c.line(16.0, 172.0, 22.0, 46.0, 0.8, 0.7, |_, _, _| [28.0, 20.0, 18.0, 0.45]);
    c.line(48.0, 172.0, 42.0, 46.0, 0.8, 0.7, |_, _, _| [28.0, 20.0, 18.0, 0.35]);
    // balcone/ballatoio piu' marcato
    c.poly(&[(16.0, 52.0), (48.0, 52.0), (48.0, 45.0), (16.0, 45.0)], |_, _| [58.0, 60.0, 66.0, 1.0]);
    c.poly(&[(14.0, 45.0), (50.0, 45.0), (50.0, 40.0), (14.0, 40.0)], |_, _| [90.0, 92.0, 98.0, 1.0]);
    // lanterna piu' grande e luminosa
    c.poly(&[(22.0, 40.0), (42.0, 40.0), (42.0, 18.0), (22.0, 18.0)], |x, _y| {
        let l = 0.50 + 0.50 * gauss((x - 32.0) / 10.0, 0.5);
        [180.0 * l, 190.0 * l, 200.0 * l, 1.0]
    });
    c.poly(&[(24.0, 38.0), (40.0, 38.0), (40.0, 20.0), (24.0, 20.0)], |x, y| {
        let glow = 0.78 + 0.22 * gauss((x - 32.0) / 8.0, 0.45);
        let v = ((y - 20.0) / 18.0).clamp(0.0, 1.0);
        [255.0 * glow, (250.0 - 20.0 * v) * glow, (190.0 - 30.0 * v) * glow, 0.98]
    });
    // montanti lanterna
    for &xx in [24.0f32, 31.5, 40.0].iter() {
        c.line(xx, 20.0, xx, 38.0, 0.7, 0.7, |_, _, _| [70.0, 74.0, 82.0, 1.0]);
    }
    // tetto
    c.poly(&[(20.0, 20.0), (44.0, 20.0), (32.0, 4.0)], |x, y| {
        let l = 0.42 + 0.40 * (1.0 - ((x - 32.0).abs() / 12.0));
        let t = ((y - 4.0) / 16.0).clamp(0.0, 1.0);
        [132.0 * l * (0.82 + 0.18 * t), 44.0 * l, 38.0 * l, 1.0]
    });
    c.ellipse(32.0, 4.5, 2.6, 2.6, |_, _| [196.0, 184.0, 132.0, 1.0]);
    c.dilate();
    c
}
fn gen_warn(kind: u8) -> Canvas {
    let mut c = Canvas::new(64, 112);
    c.poly(&[(29.0, 112.0), (36.0, 112.0), (36.0, 52.0), (29.0, 52.0)], |x, _| {
        let l = 0.40 + 0.50 * (1.0 - ((x - 29.0) / 7.0).clamp(0.0, 1.0));
        [140.0 * l, 144.0 * l, 150.0 * l, 1.0]
    });
    // triangolo: bordo rosso, fondo bianco
    c.poly(&[(32.0, 2.0), (62.0, 54.0), (2.0, 54.0)], |_, _| [200.0, 24.0, 28.0, 1.0]);
    c.poly(&[(32.0, 11.0), (55.0, 50.0), (9.0, 50.0)], |x, y| {
        let l = 0.96 - 0.10 * noise(x as i32, y as i32, 75);
        [244.0 * l, 244.0 * l, 238.0 * l, 1.0]
    });
    let ink = |_: f32, _: f32| [24.0f32, 24.0, 28.0, 1.0];
    match kind {
        0 => {
            // omino con la pala e mucchio di terra
            c.ellipse(26.0, 24.0, 3.2, 3.2, ink);
            c.poly(&[(23.0, 28.0), (30.0, 28.0), (31.0, 38.0), (22.0, 38.0)], ink);
            c.poly(&[(22.0, 38.0), (25.0, 38.0), (24.0, 46.0), (21.0, 46.0)], ink);
            c.poly(&[(27.0, 38.0), (30.0, 38.0), (32.0, 46.0), (29.0, 46.0)], ink);
            c.poly(&[(30.0, 30.0), (33.0, 29.0), (41.0, 40.0), (38.0, 41.0)], ink);
            c.poly(&[(33.0, 45.0), (42.0, 36.0), (51.0, 45.0)], ink);
        }
        1 => {
            // auto con due righe ondulate sotto
            c.poly(&[(17.0, 29.0), (24.0, 22.0), (40.0, 22.0), (47.0, 29.0), (49.0, 29.0), (49.0, 37.0), (15.0, 37.0), (15.0, 29.0)], ink);
            c.ellipse(22.0, 38.0, 3.4, 3.4, ink);
            c.ellipse(42.0, 38.0, 3.4, 3.4, ink);
            for &yy in [43.0f32, 47.0f32].iter() {
                for k in 0..6 {
                    let x = 16.0 + k as f32 * 6.0;
                    let dy = if k % 2 == 0 { 0.0 } else { 1.8 };
                    c.poly(&[(x, yy + dy), (x + 6.0, yy + 1.8 - dy), (x + 6.0, yy + 3.2 - dy), (x, yy + 1.4 + dy)], ink);
                }
            }
        }
        _ => {
            // pendio con massi che rotolano
            c.poly(&[(14.0, 46.0), (14.0, 32.0), (50.0, 46.0)], ink);
            c.ellipse(30.0, 26.0, 4.6, 4.6, ink);
            c.ellipse(40.0, 33.0, 3.4, 3.4, ink);
            c.ellipse(24.0, 35.0, 2.6, 2.6, ink);
        }
    }
    c.dilate();
    c
}

/// Furgone/camion visti da dietro (stessa tela 160x96 delle auto, scalata in
/// larghezza/altezza dal tipo di veicolo). Il camion ha il telone a coste orizzontali.
fn gen_van(paint: [f32; 3], truck: bool) -> Canvas {
    let mut c = Canvas::new(160, 96);
    let (x0, x1, top, bot) = if truck { (14.0f32, 146.0f32, 5.0f32, 82.0f32) } else { (18.0, 142.0, 11.0, 82.0) };
    c.poly(&[(30.0, 80.0), (130.0, 80.0), (126.0, 94.0), (34.0, 94.0)], |_, _| [10.0, 10.0, 12.0, 1.0]);
    let body = [
        (x0 + 4.0, bot),
        (x1 - 4.0, bot),
        (x1, bot - 8.0),
        (x1, top + 6.0),
        (x1 - 6.0, top),
        (x0 + 6.0, top),
        (x0, top + 6.0),
        (x0, bot - 8.0),
    ];
    c.poly(&body, |x, y| {
        let u = (x - 80.0) / 66.0;
        let edge = 1.0 - 0.34 * u.abs().powf(2.5);
        let shade_y = 1.0 - 0.22 * ((y - top) / (bot - top)).clamp(0.0, 1.0);
        let ribs = if truck { 1.0 + 0.05 * (y * 0.62).sin() } else { 1.0 };
        let dirt = 0.94 + 0.10 * noise(x as i32, (y / 2.0) as i32, 77);
        let l = edge * shade_y * ribs * dirt;
        [paint[0] * l, paint[1] * l, paint[2] * l, 1.0]
    });
    // fessura delle due porte posteriori e maniglie
    c.poly(&[(79.0, top + 3.0), (81.0, top + 3.0), (81.0, bot - 4.0), (79.0, bot - 4.0)], |_, _| [18.0, 18.0, 20.0, 0.85]);
    for &hx in [74.0f32, 85.0f32].iter() {
        c.poly(&[(hx, 46.0), (hx + 2.5, 46.0), (hx + 2.5, 54.0), (hx, 54.0)], |_, _| [190.0, 190.0, 196.0, 1.0]);
    }
    if truck {
        // fascia chiara con righe: telone da bilico
        c.poly(&[(x0 + 6.0, 30.0), (x1 - 6.0, 30.0), (x1 - 6.0, 38.0), (x0 + 6.0, 38.0)], |_, _| [236.0, 236.0, 230.0, 0.92]);
    } else {
        // lunotti posteriori
        for &(a, b) in [(27.0f32, 76.0f32), (84.0f32, 133.0f32)].iter() {
            c.poly(&[(a, top + 6.0), (b, top + 6.0), (b - 3.0, top + 22.0), (a + 3.0, top + 22.0)], |x, y| {
                let g = 0.22 + 0.18 * gauss((x - a) / (b - a) - 0.2, 0.25) + 0.05 * (1.0 - (y - top) / 22.0);
                [30.0 * g * 3.0, 40.0 * g * 3.0, 52.0 * g * 3.0, 1.0]
            });
        }
    }
    // fanali verticali e paraurti
    for &fx in [x0 + 3.0, x1 - 11.0].iter() {
        c.poly(&[(fx, bot - 34.0), (fx + 8.0, bot - 34.0), (fx + 8.0, bot - 10.0), (fx, bot - 10.0)], |_, y| {
            let g = 0.8 + 0.4 * ((y - (bot - 34.0)) / 24.0);
            [200.0 * g, 20.0, 24.0, 1.0]
        });
    }
    c.poly(&[(x0 + 6.0, bot - 7.0), (x1 - 6.0, bot - 7.0), (x1 - 8.0, bot + 2.0), (x0 + 8.0, bot + 2.0)], |_, y| {
        let l = 0.7 - 0.25 * ((y - (bot - 7.0)) / 9.0);
        [150.0 * l, 152.0 * l, 158.0 * l, 1.0]
    });
    // targa
    c.poly(&[(66.0, bot - 18.0), (94.0, bot - 18.0), (94.0, bot - 9.0), (66.0, bot - 9.0)], |x, y| {
        let t = if (x as i32 % 4 == 0) && y > bot - 16.0 && y < bot - 11.0 { 0.2 } else { 1.0 };
        [236.0 * t, 236.0 * t, 224.0 * t, 1.0]
    });
    c.dilate();
    c
}

fn gen_pole() -> Canvas {
    let mut c = Canvas::new(12, 240);
    // palo in metallo con riflesso speculare
    c.poly(&[(3.0, 240.0), (9.0, 240.0), (9.0, 16.0), (3.0, 16.0)], |x, y| {
        let u = ((x - 3.0) / 6.0).clamp(0.0, 1.0);
        let spec = gauss(u - 0.25, 0.14) * 0.55;
        let dirt = 1.0 - 0.35 * sstep(150.0, 240.0, y);
        let g = 0.92 + 0.16 * noise(x as i32, (y / 4.0) as i32, 95);
        let l = ((0.34 + 0.55 * (1.0 - u)) * g + spec) * dirt;
        [170.0 * l, 174.0 * l, 180.0 * l, 1.0]
    });
    let bands = [
        (128.0f32, 144.0f32, [214.0f32, 56.0f32, 36.0f32]),
        (144.0, 160.0, [232.0, 232.0, 226.0]),
        (160.0, 176.0, [214.0, 56.0, 36.0]),
    ];
    for &(y0, y1, col) in bands.iter() {
        c.poly(&[(3.0, y0), (9.0, y0), (9.0, y1), (3.0, y1)], |x, _| {
            let u = ((x - 3.0) / 6.0).clamp(0.0, 1.0);
            let l = 0.55 + 0.45 * (1.0 - u);
            [col[0] * l, col[1] * l, col[2] * l, 1.0]
        });
    }
    c.poly(&[(0.0, 14.0), (12.0, 14.0), (11.0, 6.0), (1.0, 6.0)], |_, _| [150.0, 152.0, 158.0, 1.0]);
    c.ellipse(6.0, 11.0, 3.5, 2.5, |_, _| [240.0, 228.0, 176.0, 1.0]);
    c.dilate();
    c
}

fn gen_shadow() -> Canvas {
    let mut c = Canvas::new(64, 24);
    c.fill_px(0, 0, 63, 23, |x, y| {
        let dx = (x as f32 + 0.5 - 32.0) / 32.0;
        let dy = (y as f32 + 0.5 - 12.0) / 12.0;
        let d = (dx * dx + dy * dy).sqrt();
        if d >= 1.0 {
            None
        } else {
            Some([0.0, 0.0, 0.0, 0.6 * (1.0 - d).powf(0.8)])
        }
    });
    c.dilate();
    c
}

fn gen_glow() -> Canvas {
    let mut c = Canvas::new(32, 32);
    c.fill_px(0, 0, 31, 31, |x, y| {
        let dx = (x as f32 + 0.5 - 16.0) / 16.0;
        let dy = (y as f32 + 0.5 - 16.0) / 16.0;
        let d = (dx * dx + dy * dy).sqrt();
        if d >= 1.0 {
            None
        } else {
            Some([255.0, 255.0, 255.0, (1.0 - d) * (1.0 - d)])
        }
    });
    c.dilate();
    c
}

// =====================================================================
// Nuvole, sole, luna, grana del terreno
// =====================================================================
fn gen_clouds() -> Canvas {
    let (cw, chh) = (256usize, 96usize);
    let mut c = Canvas::new(cw, 3 * chh);
    for v in 0..3usize {
        let oy = (v * chh) as i32;
        let seed = 500 + v as u32 * 37;
        c.fill_px(0, oy, cw as i32 - 1, oy + chh as i32 - 1, |x, y| {
            let xf = x as f32;
            let yf = (y - oy) as f32;
            // base periodica su X: la tile si ripete senza giuntura verticale
            let px = xf / cw as f32 * 4.0; // 4 celle nel dominio periodico
            let dens_at = |p: f32, py: f32| -> f32 {
                let nx = (p - 2.0) / 1.875;
                let ny = (py - 48.0) / 38.0;
                let m = 1.0 - (nx * nx * 0.9 + ny * ny).sqrt();
                // periodo = 4 = larghezza della tile nel dominio (seamless su X)
                pfbm(p, py * 0.05, 4, seed, 5) * 0.75 + m * 0.9 - 0.30
            };
            let dens = dens_at(px, yf);
            if dens <= 0.0 {
                return None;
            }
            // finestra morbida e larga: alpha -> 0 gradualmente su TUTTI i bordi
            // (niente taglio rettangolare, nessun bleeding tra le varianti impilate)
            let u = xf / (cw as f32 - 1.0);
            let v = yf / (chh as f32 - 1.0);
            let win_x = sstep(0.0, 0.34, u) * sstep(1.0, 0.66, u);
            let win_y = sstep(0.0, 0.38, v) * sstep(1.0, 0.50, v);
            let edge = win_x * win_y;
            let a = (sstep(0.0, 0.22, dens) * edge).clamp(0.0, 1.0);
            if a <= 0.0 {
                return None;
            }
            // luce dall'alto a sinistra: confronto con la densita' verso la sorgente
            let d2 = dens_at(px - 0.05, yf - 4.0);
            let lit = (0.55 + (dens - d2) * 3.2).clamp(0.0, 1.0);
            let depth = (dens * 1.4).clamp(0.0, 1.0);
            let base = lerp(0.62, 1.0, lit) - 0.18 * depth + 0.10 * (1.0 - sstep(20.0, 70.0, yf));
            let sh = base.clamp(0.3, 1.0);
            Some([255.0 * sh, 255.0 * sh * 0.99, 255.0 * (sh * 0.97 + 0.03), a])
        });
    }
    c.dilate();
    c
}

fn gen_sun() -> Canvas {
    let mut c = Canvas::new(128, 128);
    c.fill_px(0, 0, 127, 127, |x, y| {
        let dx = (x as f32 + 0.5 - 64.0) / 64.0;
        let dy = (y as f32 + 0.5 - 64.0) / 64.0;
        let d = (dx * dx + dy * dy).sqrt();
        if d >= 1.0 {
            return None;
        }
        let ang = dy.atan2(dx);
        let ray = 0.5 + 0.5 * (ang * 10.0).cos();
        let glow = (-d * 4.2).exp();
        let core = (1.0 - d / 0.09).clamp(0.0, 1.0);
        let halo = (1.0 - d) * (1.0 - d) * 0.18;
        let a = ((glow * 0.75 + halo + 0.10 * ray * (-d * 3.0).exp() + core) * sstep(1.0, 0.82, d)).clamp(0.0, 1.0);
        Some([255.0, lerp(228.0, 250.0, core), lerp(170.0, 238.0, core), a])
    });
    c
}

fn gen_ring() -> Canvas {
    let mut c = Canvas::new(64, 64);
    c.fill_px(0, 0, 63, 63, |x, y| {
        let dx = (x as f32 + 0.5 - 32.0) / 32.0;
        let dy = (y as f32 + 0.5 - 32.0) / 32.0;
        let d = (dx * dx + dy * dy).sqrt();
        if d >= 1.0 {
            return None;
        }
        let a = ((-((d - 0.78) / 0.09).powi(2)).exp() * 0.8 + (1.0 - d) * 0.08) * sstep(1.0, 0.9, d);
        Some([255.0, 255.0, 255.0, a.clamp(0.0, 1.0)])
    });
    c
}

fn gen_disc() -> Canvas {
    let mut c = Canvas::new(32, 32);
    c.fill_px(0, 0, 31, 31, |x, y| {
        let dx = (x as f32 + 0.5 - 16.0) / 16.0;
        let dy = (y as f32 + 0.5 - 16.0) / 16.0;
        let d = (dx * dx + dy * dy).sqrt();
        if d >= 1.0 {
            None
        } else {
            Some([255.0, 255.0, 255.0, (1.0 - d).powf(0.8) * 0.9])
        }
    });
    c
}

/// Gradiente verticale trasparente (foschia all'orizzonte): stirato a schermo,
/// al posto delle 28 strisce che creavano bande visibili.
fn gen_haze() -> Canvas {
    let mut c = Canvas::new(4, 256);
    for y in 0..256usize {
        let t = (y as f32 + 0.5) / 256.0;
        let a = 0.94 * t.powf(1.7);
        for x in 0..4usize {
            c.put(x as i32, y as i32, [255.0, 255.0, 255.0, a]);
        }
    }
    c
}

fn gen_moon() -> Canvas {
    let mut c = Canvas::new(64, 64);
    let craters = [(40.0f32, 22.0f32, 6.0f32), (22.0, 38.0, 8.0), (44.0, 44.0, 5.0), (28.0, 18.0, 4.0)];
    c.fill_px(0, 0, 63, 63, |x, y| {
        let xf = x as f32 + 0.5;
        let yf = y as f32 + 0.5;
        let dx = (xf - 32.0) / 31.0;
        let dy = (yf - 32.0) / 31.0;
        let d = (dx * dx + dy * dy).sqrt();
        if d > 1.0 {
            return None;
        }
        let cov = sstep(1.0, 0.96, d);
        let mut l = 0.88 + (fbm(xf * 0.12, yf * 0.12, 311, 4) - 0.5) * 0.35;
        for &(px, py, r) in craters.iter() {
            let dd = ((xf - px) * (xf - px) + (yf - py) * (yf - py)).sqrt();
            if dd < r {
                l -= 0.12 * (1.0 - dd / r);
            } else if dd < r + 1.2 {
                l += 0.08;
            }
        }
        l *= 1.0 - 0.35 * d.powi(3);
        let l = l.clamp(0.0, 1.0);
        Some([240.0 * l, 242.0 * l, 236.0 * l, cov])
    });
    c.dilate();
    c
}

fn gen_grain_grass() -> Canvas {
    let mut c = Canvas::new(512, 32);
    c.fill_px(0, 0, 511, 31, |x, y| {
        let n = noise(x, y, 201);
        let b = noise(x, y / 5, 203);
        if n > 0.80 {
            Some([172.0, 164.0, 106.0, 0.42])
        } else if n < 0.14 {
            Some([12.0, 20.0, 8.0, 0.45])
        } else if b > 0.90 && n > 0.5 {
            Some([150.0, 160.0, 84.0, 0.35])
        } else {
            None
        }
    });
    c.dilate();
    c
}

fn gen_grain_road() -> Canvas {
    let mut c = Canvas::new(512, 32);
    c.fill_px(0, 0, 511, 31, |x, y| {
        let n = noise(x, y, 211);
        let n2 = noise(x / 2, y, 212);
        let fine = noise(x * 2, y * 2, 214);
        // crepe scure piu' marcate, giunte irregolari e usura dell'asfalto
        let crack = (vnoise(x as f32 * 0.18, y as f32 * 0.85, 215) - 0.5).abs();
        let crack2 = (vnoise(x as f32 * 0.07 + 17.0, y as f32 * 0.35, 216) - 0.5).abs();
        let wear = vnoise(x as f32 * 0.045, y as f32 * 0.30, 217);
        if crack < 0.028 || crack2 < 0.020 {
            Some([10.0, 10.0, 12.0, 0.72])
        } else if wear > 0.66 && n > 0.62 {
            Some([230.0, 222.0, 208.0, 0.40]) // strisciata chiara di gomme/usura
        } else if n > 0.78 {
            Some([214.0, 212.0, 206.0, 0.55])
        } else if n < 0.20 || fine < 0.14 {
            Some([0.0, 0.0, 0.0, 0.62])
        } else if n2 > 0.86 {
            Some([152.0, 148.0, 142.0, 0.36])
        } else if fine > 0.90 {
            Some([190.0, 188.0, 182.0, 0.28])
        } else {
            None
        }
    });
    c.dilate();
    c
}

/// Catena montuosa orizzontale (tileabile) con creste larghe, versanti
/// inclinati, luce calda sul lato esposto e ombra fredda sul lato opposto.
/// Catene montuose tileabili in orizzontale (1024x128), generate una volta sola.
/// `style`: 0 = alpina a creste, 1 = colline morbide, 2 = mesa/canyon a terrazze,
/// 3 = dune sabbioso (creste arrotondate e lumi senza neve).
///
/// Niente piu' colonne uniformi: l'illuminazione, i canaloni, la neve e la
/// foschia dipendono da (x, y) tramite rumore periodico in x con dominio
/// deformato lungo il pendio, quindi le sfumature scendono in diagonale dalle
/// creste come in un versante vero.
fn gen_mountain(seed: u32, rough: f32, snow: f32, base: f32, style: u8) -> Canvas {
    let (w, h) = (1024usize, 128usize);
    let hf = h as f32;
    let wf = w as f32;
    let mut raw = vec![0.0f32; w];

    // profilo della cresta: ottave periodiche (periodi interi => tile perfetta)
    let octaves = match style {
        1 => 3,
        0 => 5,
        3 => 2,
        _ => 4,
    };
    for x in 0..w {
        let mut s = 0.0f32;
        let mut amp = 1.0f32;
        let mut tot = 0.0f32;
        let mut period = 3i32;
        for _ in 0..octaves {
            let u = x as f32 / wf * period as f32;
            let v = pnoise(u, 0.65, period, seed);
            let ridge = 1.0 - (2.0 * v - 1.0).abs();
            let t = if style == 3 { v } else if style == 1 { 0.25 * ridge + 0.75 * v } else { ridge };
            s += t * amp;
            tot += amp;
            amp *= rough * 0.88;
            period *= 2;
        }
        raw[x] = s / tot;
    }
    let mut mn = f32::MAX;
    let mut mx = f32::MIN;
    for &v in raw.iter() {
        mn = mn.min(v);
        mx = mx.max(v);
    }
    let mut hp = vec![0.0f32; w];
    for x in 0..w {
        let norm = (raw[x] - mn) / (mx - mn).max(0.0001);
        let shaped = match style {
            1 => norm.powf(1.15),
            3 => norm.powf(0.78),
            2 => {
                // terrazze con pareti ripide e sommita' piatte
                let q = norm * 4.0;
                let fl = q.floor();
                let terr = (fl + sstep(0.62, 0.82, q - fl)) / 4.0;
                lerp(norm, terr, 0.85)
            }
            _ => norm.powf(0.90),
        };
        hp[x] = hf * (base + (0.97 - base) * shaped);
    }
    let passes = if style == 2 { 1 } else { 2 };
    for _ in 0..passes {
        let src = hp.clone();
        for x in 0..w {
            let l = src[(x + w - 1) % w];
            let r = src[(x + 1) % w];
            hp[x] = (l + 2.0 * src[x] + r) * 0.25;
        }
    }

    // pendenza su base larga: da' le grandi facce illuminate / in ombra
    let mut sw = vec![0.0f32; w];
    for x in 0..w {
        sw[x] = (hp[(x + 5) % w] - hp[(x + w - 5) % w]) / 10.0;
    }

    // ombra portata dalle cime vicine verso sinistra (luce bassa da destra)
    let mut cs = vec![0.0f32; w];
    for x in 0..w {
        let mut m = 0.0f32;
        for k in 1..=90usize {
            m = m.max(hp[(x + k) % w] - k as f32 * 0.55);
        }
        cs[x] = m;
    }

    // direzione di discesa, mediata su ~80 px: il cambio di segno alle vette e'
    // graduale, cosi' non nasce un cuneo verticale sotto ogni cima
    let mut sd = vec![0.0f32; w];
    for x in 0..w {
        let mut acc = 0.0f32;
        for k in -40i32..=40 {
            acc += sw[(x as i32 + k).rem_euclid(w as i32) as usize];
        }
        sd[x] = acc / 81.0;
    }

    let mut c = Canvas::new(w, h);
    for x in 0..w {
        let xf = x as f32;
        let top = hf - hp[x];
        let y0 = top.floor().max(0.0) as usize;
        let sdir = (sd[x] * 1.8).clamp(-1.0, 1.0);

        for y in y0..h {
            let yf = y as f32 + 0.5;
            let depth = (yf - top).max(0.0);
            let cov = (yf + 0.5 - top).clamp(0.0, 1.0);

            // deformazione del dominio: le creste "colano" in diagonale
            let wp = pnoise(xf / wf * 18.0, yf * 0.045, 18, seed.wrapping_add(11));
            let xs = xf + depth * 0.55 * sdir + (wp - 0.5) * (4.0 + depth * 0.7);
            let xi = (xs.round() as i32).rem_euclid(w as i32) as usize;
            let sl = sw[xi];
            let u = xs / wf;
            // canaloni allungati lungo il pendio (poca frequenza in y)
            let gully = pnoise(u * 64.0, yf * 0.032, 64, seed.wrapping_add(50));
            let grain = pnoise(u * 190.0, yf * 0.10, 190, seed.wrapping_add(60));
            let fine = pnoise(xf / wf * 400.0, yf * 0.26, 400, seed.wrapping_add(90));
            let ridged = sstep(0.25, 0.75, gully); // morbido: niente "curve di livello"

            // luce da destra: facce che scendono verso destra illuminate
            let lit = (0.5 - 0.70 * sl + 0.22 * (ridged - 0.5)).clamp(0.0, 1.0);
            let altn = ((hf - yf - hf * base) / (hf * (0.97 - base)).max(0.001)).clamp(0.0, 1.0);
            let mut lum = 0.60
                + 0.50 * (lit - 0.5)
                + 0.16 * (gully - 0.5)
                + 0.09 * (grain - 0.5)
                + 0.05 * (fine - 0.5)
                + 0.10 * altn;
            lum *= 0.78 + 0.22 * ridged; // i canaloni sono piu' scuri delle coste
            // ombra portata dalle cime sopravvento, con penombra irregolare
            let cast = sstep(0.0, 7.0, cs[x] - (hf - yf) + (grain - 0.5) * 7.0);
            lum *= 1.0 - 0.40 * cast;
            // bosco: macchie scure a bassa quota (colline piene, alpi solo in basso)
            let forest = (1.0 - sstep(0.15, 0.5, altn)) * if style == 1 { 1.0 } else if style == 0 { 0.6 } else { 0.0 };
            lum *= 1.0 - 0.24 * forest * (0.4 + 0.6 * fine);
            lum *= 1.0 - 0.22 * depth / hf;
            if style == 2 {
                lum *= 1.0 + 0.07 * ((yf + 7.0 * wp) * 0.75).sin(); // strati ondulati
            }
            if style == 3 {
                lum *= 1.0 + 0.06 * (xf * 0.9 + yf * 0.35 + wp * 12.0).sin(); // increspature del vento
            }
            lum = lum.max(0.05);

            let tint = if style == 3 {
                lc([0.74, 0.66, 0.48], [1.06, 1.00, 0.88], lit)
            } else {
                lc([0.60, 0.67, 0.82], [1.02, 0.99, 0.94], lit)
            };
            let mut r = (tint[0] * lum).clamp(0.0, 1.0);
            let mut g = (tint[1] * lum).clamp(0.0, 1.0);
            let mut b = (tint[2] * lum).clamp(0.0, 1.0);

            // neve: quota variabile, piu' bassa nei canaloni e sulle facce in luce
            if snow < 1.0 {
                let sn = pnoise(u * 28.0, yf * 0.012, 28, seed.wrapping_add(130));
                let line = hf * snow
                    + (sn - 0.5) * hf * 0.34
                    + (0.5 - lit) * hf * 0.10
                    + (pnoise(u * 64.0, yf * 0.008, 64, seed.wrapping_add(50)) - 0.5) * hf * 0.14
                    + sl.abs() * hf * 0.04;
                // sulle pareti ripide la neve non si ferma: resta la roccia nuda
                let amt = sstep(line - 2.0, line + 3.5, hf - yf) * 0.95 * (1.0 - 0.55 * sstep(0.7, 1.5, sl.abs())) * (1.0 - 0.45 * cast);
                if amt > 0.0 {
                    let sl_l = 0.72 + 0.28 * lit - 0.06 * (1.0 - gully);
                    let sc = [0.90 * sl_l, 0.94 * sl_l, 1.0 * (0.80 + 0.20 * lit)];
                    r = lerp(r, sc[0], amt);
                    g = lerp(g, sc[1], amt);
                    b = lerp(b, sc[2], amt);
                }
            }

            // foschia a banchi irregolari (non piu' una fascia orizzontale netta)
            let pos = yf / hf;
            let patch = pnoise(xf / wf * 9.0, yf * 0.035, 9, seed.wrapping_add(170));
            let haze = (sstep(0.40, 1.0, pos) * 0.50 + 0.22 * sstep(0.25, 0.8, pos) * patch).clamp(0.0, 0.7);
            r = lerp(r, 0.80, haze);
            g = lerp(g, 0.84, haze);
            b = lerp(b, 0.90, haze);

            let fade = 1.0 - sstep(0.0, 1.0, ((yf - hf * 0.68) / (hf * 0.32)).clamp(0.0, 1.0));
            c.put(x as i32, y as i32, [r * 255.0, g * 255.0, b * 255.0, cov * fade]);
        }
    }
    c.dilate();
    c
}

/// Skyline cittadino tileabile: (sagome, finestre accese). Le finestre sono su
/// una texture a parte cosi' di notte si accendono senza essere oscurate dalla tinta.
fn gen_skyline(seed: u32) -> (Canvas, Canvas) {
    let (w, h) = (1024usize, 128usize);
    let hf = h as f32;
    let mut body = Canvas::new(w, h);
    let mut win = Canvas::new(w, h);
    let mut s = seed.wrapping_mul(2_654_435_761).wrapping_add(7) | 1;
    let mut x = 0usize;
    while x < w {
        let mut bw = 14 + (rnd(&mut s) * 30.0) as usize;
        if x + bw + 12 > w {
            bw = w - x;
        }
        let tall = rnd(&mut s);
        let bh = if tall > 0.82 { 0.62 + rnd(&mut s) * 0.30 } else { 0.22 + rnd(&mut s) * 0.34 } * hf;
        let top = ((hf - bh) as usize).min(h - 8);
        let sh = 0.62 + rnd(&mut s) * 0.30;
        for xx in x..x + bw {
            let edge = if xx == x { 0.78 } else if xx + 1 == x + bw { 1.12 } else { 1.0 };
            for yy in top..h {
                let k = 1.0 - 0.30 * (yy - top) as f32 / bh.max(1.0);
                let v = (sh * edge * k * 255.0).clamp(0.0, 255.0);
                body.put(xx as i32, yy as i32, [v, v * 1.02, v * 1.08, 1.0]);
            }
        }
        if tall > 0.9 && bw > 6 {
            let ax = (x + bw / 2) as i32;
            for k in 1..=10 {
                body.put(ax, top as i32 - k, [90.0, 92.0, 100.0, 1.0]);
            }
        }
        let mut yy = top + 5;
        while yy + 4 < h {
            let mut xx = x + 3;
            while xx + 3 < x + bw {
                if rnd(&mut s) < 0.55 {
                    for dy in 0..3 {
                        for dx in 0..2 {
                            win.put((xx + dx) as i32, (yy + dy) as i32, [255.0, 214.0, 130.0, 0.95]);
                        }
                    }
                }
                xx += 5;
            }
            yy += 6;
        }
        x += bw;
    }
    (body, win)
}

// =====================================================================
// Supercar anni '90 vista da dietro (160x96, forme morbide)
// =====================================================================
const PLAYER_PAINT: [f32; 3] = [168.0, 22.0, 32.0];

fn car_paint(x: f32, y: f32, paint: [f32; 3]) -> [f32; 4] {
    let u = (x - 80.0) / 80.0;
    let edge = 1.0 - 0.60 * u.abs().powf(2.2);
    let base = 0.62 - 0.32 * sstep(14.0, 86.0, y);
    let sh = gauss(y - 47.0, 4.5);
    let roof = gauss(y - 12.0, 5.0);
    let hip = if y > 52.0 && y < 80.0 { 0.28 * gauss(u.abs() - 0.82, 0.09) } else { 0.0 };
    let grain = 0.94 + 0.12 * noise(x as i32, y as i32, 117);
    let lum = ((base + 0.75 * sh + 0.25 * roof + hip) * edge * grain).max(0.0);
    let mut r = paint[0] * lum;
    let mut g = paint[1] * lum;
    let mut b = paint[2] * lum;
    let spec = (0.65 * gauss(y - 47.0, 2.2) + 0.40 * gauss(y - 11.0, 1.8)) * edge;
    r += (255.0 - r) * spec;
    g += (255.0 - g) * spec;
    b += (255.0 - b) * spec;
    [r.clamp(0.0, 255.0), g.clamp(0.0, 255.0), b.clamp(0.0, 255.0), 1.0]
}

fn lamp_draw(c: &mut Canvas, m: bool, lamp: f32) {
    let mx = |x: f32| if m { 160.0 - x } else { x };
    let src = [
        (8.0f32, 60.0f32),
        (10.0, 53.0),
        (22.0, 48.0),
        (44.0, 48.0),
        (62.0, 52.0),
        (64.0, 58.0),
        (50.0, 62.0),
        (30.0, 64.0),
        (14.0, 66.0),
    ];
    let pts: Vec<(f32, f32)> = src.iter().map(|&(x, y)| (mx(x), y)).collect();
    let hous: Vec<(f32, f32)> = src.iter().map(|&(x, y)| (mx(x + (x - 36.0) * 0.06), y + (y - 57.0) * 0.10)).collect();
    c.poly(&hous, |_, _| [12.0, 9.0, 10.0, 1.0]);
    c.poly(&pts, |x, y| {
        let lx = if m { 160.0 - x } else { x };
        let u = ((lx - 8.0) / 56.0).clamp(0.0, 1.0);
        let v = ((y - 48.0) / 18.0).clamp(0.0, 1.0);
        let glow = 0.35 + 0.65 * lamp;
        let r = (96.0 + 130.0 * glow * (1.0 - 0.35 * v) + 30.0 * gauss(u - 0.5, 0.4) * lamp).min(255.0);
        let g = (10.0 + 40.0 * lamp * lamp + 12.0 * (1.0 - v)).min(255.0);
        let b = (14.0 + 30.0 * lamp * lamp).min(255.0);
        [r, g, b, 1.0]
    });
    for &(bx, by, rx, ry) in [(25.0f32, 57.0f32, 7.0f32, 5.8f32), (45.0, 56.0, 6.0, 5.0)].iter() {
        let px = mx(bx);
        c.ellipse(px, by, rx, ry, |x, y| {
            let d = ((x - px) / rx).hypot((y - by) / ry).min(1.0);
            let l = 0.25 + 0.55 * (1.0 - d) + 0.25 * (-(y - by) / ry).max(0.0);
            [150.0 * l + 30.0, 154.0 * l + 30.0, 160.0 * l + 30.0, 1.0]
        });
        c.ellipse(px, by, rx * 0.55, ry * 0.55, |_, _| {
            [140.0 + 115.0 * lamp, 22.0 + 170.0 * lamp * lamp, 20.0 + 130.0 * lamp * lamp, 1.0]
        });
        c.ellipse(px - rx * 0.25, by - ry * 0.3, rx * 0.18, ry * 0.14, |_, _| {
            [255.0, 255.0, 255.0, 0.35 + 0.5 * lamp]
        });
    }
    // riflesso diagonale sulla lente
    c.poly(
        &[(mx(15.0), 52.0), (mx(21.0), 52.0), (mx(33.0), 62.0), (mx(27.0), 62.0)],
        |_, _| [255.0, 255.0, 255.0, 0.13],
    );
}

/// lamp: 0 = luci spente, 0.5 = luci di posizione, 1.0 = stop
fn gen_car(lamp: f32) -> Canvas {
    gen_car_colored(lamp, PLAYER_PAINT)
}

fn gen_car_colored(lamp: f32, paint: [f32; 3]) -> Canvas {
    let mut c = Canvas::new(160, 96);

    // sotto-scocca centrale: lascia scoperti i lati bassi per i pneumatici
    c.poly(&[(50.0, 84.0), (110.0, 84.0), (106.0, 94.0), (54.0, 94.0)], |_, _| [10.0, 10.0, 12.0, 1.0]);

    // carrozzeria: spalle larghe, abitacolo rastremato e fondo laterale alto
    // (le ruote restano dietro la lamiera, sotto i passaruota)
    let mut left: Vec<(f32, f32)> = Vec::new();
    left.extend(qbez((15.0, 84.0), (3.0, 80.0), (4.0, 62.0), 8));
    left.extend(qbez((4.0, 62.0), (5.0, 48.0), (30.0, 44.0), 8));
    left.extend(qbez((30.0, 44.0), (42.0, 42.0), (47.0, 26.0), 8));
    left.extend(qbez((47.0, 26.0), (50.0, 12.0), (66.0, 10.0), 8));
    left.push((80.0, 8.5));
    let mut body = left.clone();
    body.extend(mirror(&left, 160.0));
    body.push((80.0, 91.0));
    c.poly(&body, |x, y| car_paint(x, y, paint));

    // passaruota in ombra, centrati esattamente sopra i pneumatici
    for &wx in [23.7f32, 136.3f32].iter() {
        c.ellipse(wx, 76.0, 18.5, 8.0, |x, y| {
            if y > 84.0 {
                return [0.0, 0.0, 0.0, 0.0];
            }
            let d = ((x - wx) / 18.5).powi(2) + ((y - 76.0) / 8.0).powi(2);
            let a = 0.36 * (1.0 - d).max(0.0).powf(0.65);
            [0.0, 0.0, 0.0, a]
        });
        // bordo del passaruota appena illuminato
        c.line(wx - 15.0, 82.8, wx + 15.0, 82.8, 1.0, 1.0, |_, _, t| {
            let a = 0.13 * (1.0 - (2.0 * t - 1.0).abs());
            [255.0, 210.0, 200.0, a]
        });
    }

    // lunotto scuro con riflesso del cielo
    let mut gl: Vec<(f32, f32)> = Vec::new();
    gl.extend(qbez((38.0, 44.0), (41.0, 33.0), (52.0, 23.0), 6));
    gl.extend(qbez((52.0, 23.0), (56.0, 16.0), (68.0, 15.0), 6));
    gl.push((80.0, 14.5));
    let mut glass = gl.clone();
    glass.extend(mirror(&gl, 160.0));
    c.poly(&glass, |x, y| {
        let t = ((y - 14.0) / 30.0).clamp(0.0, 1.0);
        let mut r = lerp(78.0, 14.0, t);
        let mut g = lerp(92.0, 18.0, t);
        let mut b = lerp(112.0, 24.0, t);
        if y > 36.0 && (y as i32) % 3 == 0 {
            r *= 0.55;
            g *= 0.55;
            b *= 0.55;
        }
        let d = x - 1.2 * y;
        let mut a = 0.0;
        if d > 18.0 && d < 32.0 {
            a = 0.22;
        }
        if d > 40.0 && d < 44.0 {
            a = 0.12;
        }
        r += (255.0 - r) * a;
        g += (255.0 - g) * a;
        b += (255.0 - b) * a;
        [r, g, b, 1.0]
    });

    // labbro dello spoiler
    c.poly(&[(34.0, 48.0), (126.0, 48.0), (122.0, 51.0), (38.0, 51.0)], |_, _| [0.0, 0.0, 0.0, 0.45]);

    // fanali
    lamp_draw(&mut c, false, lamp);
    lamp_draw(&mut c, true, lamp);

    // vano targa
    c.poly(&[(60.0, 60.0), (100.0, 60.0), (100.0, 76.0), (60.0, 76.0)], |_, y| {
        let l = 1.0 - 0.3 * ((y - 60.0) / 16.0);
        [20.0 * l, 20.0 * l, 24.0 * l, 1.0]
    });
    c.poly(&[(64.0, 63.0), (96.0, 63.0), (96.0, 73.0), (64.0, 73.0)], |_, _| [214.0, 214.0, 202.0, 1.0]);
    for i in 0..6 {
        let x0 = 67.0 + i as f32 * 4.6;
        c.poly(&[(x0, 66.0), (x0 + 2.4, 66.0), (x0 + 2.4, 70.5), (x0, 70.5)], |_, _| [34.0, 34.0, 44.0, 1.0]);
    }

    // diffusore posteriore con alette (centrale, senza coprire le ruote)
    c.poly(&[(43.0, 76.0), (117.0, 76.0), (111.0, 90.0), (49.0, 90.0)], |x, y| {
        let fin = ((x * 0.6) as i32) % 2 == 0;
        let l = if fin { 1.0 } else { 0.55 };
        let top = if y < 78.0 { 1.6 } else { 1.0 };
        [26.0 * l * top, 26.0 * l * top, 30.0 * l * top, 1.0]
    });

    // doppi scarichi cromati
    for &ex in [56.0f32, 104.0f32].iter() {
        c.ellipse(ex, 82.0, 7.0, 6.0, |x, y| {
            let l = (0.78 - ((y - 82.0) / 6.0) * 0.5 - ((x - ex) / 7.0) * 0.3).clamp(0.15, 1.0);
            [160.0 * l, 164.0 * l, 170.0 * l, 1.0]
        });
        c.ellipse(ex, 82.0, 4.4, 3.8, |_, _| [8.0, 8.0, 10.0, 1.0]);
        c.ellipse(ex - 2.0, 79.5, 1.6, 1.0, |_, _| [255.0, 255.0, 255.0, 0.5]);
    }

    // i passaruota e le ruote sono disegnati a parte (texture animata, vedi gen_wheels)

    c.dilate();
    c
}

/// Auto vista di fronte (per lo specchietto retrovisore): cofano basso,
/// fari a scomparsa, parabrezza inclinato e ruote gia' leggibili nella sagoma.
fn gen_car_front(paint: [f32; 3]) -> Canvas {
    let mut c = Canvas::new(160, 96);

    // pneumatici posteriori/ruote visibili sotto i parafanghi
    for &wx in [22.0f32, 138.0f32].iter() {
        c.ellipse(wx, 87.0, 12.5, 9.0, |x, y| {
            let d = ((x - wx) / 12.5).powi(2) + ((y - 87.0) / 9.0).powi(2);
            let nz = (1.0 - d).max(0.0).sqrt();
            let l = 0.14 + 0.30 * nz;
            [18.0 * l + 4.0, 18.0 * l + 4.0, 20.0 * l + 5.0, 1.0]
        });
        for g in 0..3 {
            let yy = 84.0 + g as f32 * 3.0;
            c.line(wx - 10.0, yy, wx + 10.0, yy, 0.7, 0.7, |_, _, _| [2.0, 2.0, 3.0, 0.7]);
        }
    }

    // sotto-scocca
    c.poly(&[(50.0, 82.0), (110.0, 82.0), (106.0, 94.0), (54.0, 94.0)], |_, _| [8.0, 8.0, 10.0, 1.0]);

    // carrozzeria: parafanghi larghi, cofano basso, abitacolo arrotondato
    let mut left: Vec<(f32, f32)> = Vec::new();
    left.extend(qbez((18.0, 84.0), (3.0, 80.0), (4.0, 64.0), 8));
    left.extend(qbez((4.0, 64.0), (5.0, 48.0), (26.0, 44.0), 8));
    left.extend(qbez((26.0, 44.0), (40.0, 41.0), (46.0, 32.0), 7));
    left.extend(qbez((46.0, 32.0), (52.0, 20.0), (66.0, 17.0), 7));
    left.extend(qbez((66.0, 17.0), (73.0, 14.5), (80.0, 14.0), 5));
    let mut body = left.clone();
    body.extend(mirror(&left, 160.0));
    body.push((80.0, 91.0));
    c.poly(&body, |x, y| car_paint(x, y, paint));

    // pieghe del cofano: luce sul lato sinistro, ombra a destra
    for &sgn in [-1.0f32, 1.0f32].iter() {
        c.line(80.0 + sgn * 11.0, 56.0, 80.0 + sgn * 22.0, 36.0, 1.0, 0.55, |_, _, _| {
            [255.0, 246.0, 236.0, 0.16]
        });
        c.line(80.0 + sgn * 31.0, 57.0, 80.0 + sgn * 40.0, 43.0, 0.9, 0.5, |_, _, _| {
            [8.0, 7.0, 8.0, 0.22]
        });
    }

    // parabrezza inclinato con riflesso del cielo
    let mut wl: Vec<(f32, f32)> = Vec::new();
    wl.extend(qbez((47.0, 34.0), (55.0, 20.0), (67.0, 18.0), 6));
    wl.push((80.0, 17.0));
    let mut glass = wl.clone();
    glass.extend(mirror(&wl, 160.0));
    c.poly(&glass, |x, y| {
        let t = ((y - 17.0) / 17.0).clamp(0.0, 1.0);
        let mut r = lerp(94.0, 18.0, t);
        let mut g = lerp(108.0, 24.0, t);
        let mut b = lerp(128.0, 32.0, t);
        let d = x - 0.8 * y;
        if d > 18.0 && d < 30.0 {
            r += 72.0;
            g += 70.0;
            b += 66.0;
        } else if d > 44.0 && d < 48.0 {
            r += 26.0;
            g += 26.0;
            b += 24.0;
        }
        [r, g, b, 1.0]
    });
    for &sgn in [-1.0f32, 1.0f32].iter() {
        c.line(80.0 + sgn * 3.0, 32.5, 80.0 + sgn * 19.0, 29.5, 0.9, 0.9, |_, _, _| {
            [8.0, 8.0, 10.0, 0.85]
        });
    }

    // fari a scomparsa stile anni '90: alloggiamento scuro, lente chiara
    for &sgn in [-1.0f32, 1.0f32].iter() {
        let cx = 80.0 + sgn * 49.0;
        c.poly(&[(cx - 21.0, 46.0), (cx + 21.0, 46.0), (cx + 18.0, 57.0), (cx - 18.0, 57.0)], |_, _| {
            [10.0, 10.0, 12.0, 1.0]
        });
        c.poly(&[(cx - 18.5, 47.5), (cx + 18.5, 47.5), (cx + 15.5, 55.5), (cx - 15.5, 55.5)], |x, y| {
            let v = ((y - 47.5) / 8.0).clamp(0.0, 1.0);
            let l = 0.58 + 0.42 * (1.0 - v);
            let spec = gauss(x - (cx - 6.0), 3.0) * 0.45;
            [206.0 * l + 42.0 + 40.0 * spec, 214.0 * l + 42.0 + 40.0 * spec, 226.0 * l + 38.0, 1.0]
        });
        c.poly(&[(cx - 20.0, 58.5), (cx - 7.0, 58.5), (cx - 7.0, 62.0), (cx - 19.0, 62.0)], |_, _| {
            [198.0, 116.0, 26.0, 1.0]
        });
    }

    // calandra a lamelle e paraurti
    c.poly(&[(54.0, 60.0), (106.0, 60.0), (104.0, 70.0), (56.0, 70.0)], |_, y| {
        let slat = ((y * 0.85) as i32) % 3 == 0;
        let l = if slat { 0.55 } else { 1.0 };
        [18.0 * l, 18.0 * l, 20.0 * l, 1.0]
    });
    c.poly(&[(46.0, 71.0), (114.0, 71.0), (110.0, 82.0), (50.0, 82.0)], |_, y| {
        let l = 0.88 - 0.24 * ((y - 71.0) / 11.0);
        [34.0 * l, 34.0 * l, 38.0 * l, 1.0]
    });

    // targa e fendinebbia
    c.poly(&[(66.0, 72.5), (94.0, 72.5), (94.0, 79.5), (66.0, 79.5)], |_, _| [214.0, 212.0, 198.0, 1.0]);
    for i in 0..5 {
        let x0 = 68.5 + i as f32 * 4.4;
        c.poly(&[(x0, 74.5), (x0 + 2.2, 74.5), (x0 + 2.2, 78.0), (x0, 78.0)], |_, _| [30.0, 30.0, 44.0, 1.0]);
    }
    for &sgn in [-1.0f32, 1.0f32].iter() {
        c.ellipse(80.0 + sgn * 36.0, 76.0, 4.5, 3.2, |_, _| [226.0, 206.0, 152.0, 1.0]);
    }

    // ombra del cofano sotto il paraurti
    c.poly(&[(43.0, 82.0), (117.0, 82.0), (113.0, 90.0), (47.0, 90.0)], |_, _| [12.0, 12.0, 14.0, 1.0]);

    c.dilate();
    c
}

/// Pneumatico realistico: spalla bombata, battistrada scuro e intagli che
/// scorrono con la rotazione. Il cerchio e' scuro, mai bianco.
fn gen_wheel(f: usize, front: bool) -> Canvas {
    let mut c = Canvas::new(64, 64);
    let (cx, cy) = (32.0f32, 32.0f32);
    let (rx, ry) = if front { (28.0f32, 29.5f32) } else { (29.0f32, 30.5f32) };
    let seed = if front { 403 } else { 401 };

    // gomma con spalla arrotondata e luce dall'alto
    c.ellipse(cx, cy, rx, ry, |x, y| {
        let lx = ((x - cx) / rx).clamp(-1.0, 1.0);
        let ly = ((y - cy) / ry).clamp(-1.0, 1.0);
        let d = (lx * lx + ly * ly).sqrt().min(1.0);
        let nz = (1.0 - lx * lx - ly * ly).max(0.0).sqrt();
        let lit = (-ly * 0.64 - lx * 0.10 + nz * 0.52).clamp(0.0, 1.0);
        let shoulder = if d > 0.78 { (1.0 - ((d - 0.89) / 0.11).abs()).max(0.0) } else { 0.0 };
        let groove = if d > 0.80 && d < 0.90 { 0.86 } else { 1.0 };
        let mut v = (7.0 + 37.0 * lit) * groove;
        v += 9.0 * shoulder;
        v *= 0.92 + 0.16 * vnoise(x * 0.8, y * 0.8, seed);
        [v * 0.93, v * 0.95, (v * 1.02).min(255.0), 1.0]
    });

    // intagli del battistrada, sfalsati di frame in frame
    let period = if front { 7.5 } else { 7.0 };
    let span = 2.0 * ry - 9.0;
    for g in 0..9 {
        let yy = cy - ry + 4.5 + ((g as f32 + f as f32 / 8.0) * period) % span;
        let dy = ((yy - cy) / ry).clamp(-1.0, 1.0);
        let hx = rx * (1.0 - dy * dy).max(0.0).sqrt() * 0.93;
        if hx > 4.5 {
            c.line(cx - hx, yy, cx + hx, yy, 1.35, 1.35, |_, _, _| [2.0, 2.0, 4.0, 0.82]);
            c.line(cx - hx * 0.97, yy - 1.15, cx + hx * 0.97, yy - 1.15, 0.6, 0.6, |_, _, _| {
                [78.0, 80.0, 88.0, 0.34]
            });
        }
    }

    // spalle: piccoli riflessi freddi ai lati, non un anello chiaro
    for &s in [-1.0f32, 1.0f32].iter() {
        let ex = cx + s * rx * 0.84;
        c.line(ex, cy - ry * 0.50, ex, cy + ry * 0.50, 1.2, 1.2, |_, y, _| {
            let ly = ((y - cy) / ry).clamp(-1.0, 1.0);
            [48.0, 50.0, 58.0, 0.20 * (1.0 - ly.abs())]
        });
    }

    if front {
        // cerchio in lega scuro, proporzionato e leggermente incassato
        let (rcx, rcy) = (cx, cy + 0.5);
        let (rrx, rry) = (13.2f32, 14.8f32);
        c.ellipse(rcx, rcy, rrx * 1.18, rry * 1.18, |_, _| [6.0, 6.0, 8.0, 0.55]);
        c.ellipse(rcx, rcy, rrx, rry, |x, y| {
            let lx = (x - rcx) / rrx;
            let ly = (y - rcy) / rry;
            let nz = (1.0 - lx * lx - ly * ly).max(0.0).sqrt();
            let lit = (lx * 0.32 - ly * 0.60 + nz * 0.58).clamp(0.0, 1.0);
            let v = 40.0 + 88.0 * lit;
            [v, v + 2.0, v + 7.0, 1.0]
        });
        for i in 0..5 {
            let a = f as f32 * 0.85 + i as f32 * 2.0 * PI / 5.0;
            let ex = rcx + a.cos() * rrx * 0.86;
            let ey = rcy + a.sin() * rry * 0.86;
            c.line(rcx, rcy, ex, ey, 2.3, 1.1, |_, _, t| {
                let l = 1.0 - 0.38 * t;
                [58.0 * l, 60.0 * l, 66.0 * l, 1.0]
            });
        }
        c.ellipse(rcx, rcy, rrx * 0.21, rry * 0.21, |x, y| {
            let lx = (x - rcx) / (rrx * 0.21);
            let ly = (y - rcy) / (rry * 0.21);
            let nz = (1.0 - lx * lx - ly * ly).max(0.0).sqrt();
            let v = 54.0 + 58.0 * nz;
            [v, v, v + 4.0, 1.0]
        });
    } else {
        // visto da dietro il cerchio e' quasi nascosto: solo carcassa scura
        c.ellipse(cx, cy, rx * 0.60, ry * 0.60, |_, _| [4.0, 4.0, 6.0, 0.55]);
    }

    c.dilate();
    c
}

fn gen_rear_wheel(f: usize) -> Canvas {
    gen_wheel(f, false)
}

fn gen_front_wheel(f: usize) -> Canvas {
    gen_wheel(f, true)
}

/// Atlas delle ruote: 8 frame posteriori (riga 0) e 8 anteriori (riga 1).
fn gen_wheels() -> Canvas {
    let mut c = Canvas::new(512, 128);
    for f in 0..8 {
        c.copy_from(&gen_rear_wheel(f), f * 64, 0);
        c.copy_from(&gen_front_wheel(f), f * 64, 64);
    }
    c
}

// =====================================================================
// Audio procedurale: WAV PCM 16-bit mono generati in memoria all'avvio
// =====================================================================
fn wav_pcm16(samples: &[f32]) -> Vec<u8> {
    let data_len = samples.len() * 2;
    let mut out = Vec::with_capacity(44 + data_len);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&((36 + data_len) as u32).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&AUDIO_SR.to_le_bytes());
    out.extend_from_slice(&(AUDIO_SR * 2).to_le_bytes()); // byte rate
    out.extend_from_slice(&2u16.to_le_bytes()); // block align
    out.extend_from_slice(&16u16.to_le_bytes()); // bit
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data_len as u32).to_le_bytes());
    for &s in samples {
        let v = (s.clamp(-1.0, 1.0) * 32767.0) as i16;
        out.extend_from_slice(&v.to_le_bytes());
    }
    out
}

/// Accorcia il materiale di `fade` campioni e incrocia la coda con la testa:
/// il loop non ha click ne' stacchi.
fn loop_crossfade(src: Vec<f32>, fade: usize) -> Vec<f32> {
    let n = src.len();
    if fade == 0 || fade * 2 > n {
        return src;
    }
    let m = n - fade;
    let mut out = src[..m].to_vec();
    for i in 0..fade {
        let t = i as f32 / fade as f32;
        out[i] = src[i] * t + src[m + i] * (1.0 - t);
    }
    out
}

/// Rombo morbido del motore: sole armoniche basse, senza rumore stridente.
fn gen_engine_sound() -> Vec<f32> {
    let sr = AUDIO_SR as usize;
    let fade = sr / 16;
    let n = sr * 2 + fade;
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let t = i as f32 / sr as f32;
        let ph = TAU * 60.0 * t;
        let v = ph.sin() * 0.55 + (ph * 2.0).sin() * 0.22 + (ph * 3.0).sin() * 0.08;
        out.push(v * (0.92 + 0.08 * (TAU * 0.5 * t).sin()) * 0.5);
    }
    loop_crossfade(out, fade)
}

fn gen_rain_sound() -> Vec<f32> {
    let sr = AUDIO_SR as usize;
    let fade = sr / 8;
    let n = sr * 3 + fade;
    let mut seed: u32 = 0x51A7_3C29;
    let mut out = Vec::with_capacity(n);
    let mut lp1 = 0.0f32;
    let mut lp2 = 0.0f32;
    for i in 0..n {
        let t = i as f32 / sr as f32;
        let w = rnd(&mut seed) * 2.0 - 1.0;
        lp1 += (w - lp1) * 0.22;
        lp2 += (lp1 - lp2) * 0.05;
        let hiss = w - lp1;
        let swell = 0.74 + 0.16 * (TAU * 0.31 * t).sin() + 0.10 * (TAU * 0.83 * t + 0.7).sin();
        out.push((lp1 * 0.45 + hiss * 0.22 + lp2 * 0.33) * swell * 0.85);
    }
    // gocce singole che battono su lamiera e asfalto
    for _ in 0..150 {
        let start = (rnd(&mut seed) * (n - 300) as f32) as usize;
        let amp = 0.05 + rnd(&mut seed) * 0.11;
        for k in 0..120 {
            let env = (-(k as f32) / 20.0).exp();
            out[start + k] += (rnd(&mut seed) * 2.0 - 1.0) * amp * env;
        }
    }
    loop_crossfade(out, fade)
}

fn gen_wind_sound() -> Vec<f32> {
    let sr = AUDIO_SR as usize;
    let fade = sr / 6;
    let n = sr * 4 + fade;
    let mut seed: u32 = 0x2B94_71EF;
    let mut out = Vec::with_capacity(n);
    let mut lp = 0.0f32;
    let mut phase = 0.0f32;
    for i in 0..n {
        let t = i as f32 / sr as f32;
        let w = rnd(&mut seed) * 2.0 - 1.0;
        lp += (w - lp) * 0.018;
        let hp = w - lp;
        let gust = 0.40
            + 0.30 * (TAU * 0.18 * t + 0.3).sin()
            + 0.22 * (TAU * 0.41 * t).sin() * (TAU * 0.07 * t + 1.1).sin();
        let f = lerp(290.0, 540.0, 0.5 + 0.5 * (TAU * 0.11 * t).sin());
        phase = (phase + TAU * f / sr as f32) % TAU;
        let whistle = phase.sin() * 0.045;
        out.push(((lp * 2.3 + hp * 0.14) * gust + whistle * gust) * 0.72);
    }
    loop_crossfade(out, fade)
}

fn gen_hail_sound() -> Vec<f32> {
    let sr = AUDIO_SR as usize;
    let fade = sr / 10;
    let n = sr * 2 + fade;
    let mut seed: u32 = 0x6D21_9B43;
    let mut out = Vec::with_capacity(n);
    let mut lp = 0.0f32;
    for _ in 0..n {
        let w = rnd(&mut seed) * 2.0 - 1.0;
        lp += (w - lp) * 0.35;
        out.push(lp * 0.10);
    }
    // ticchettio rapido: burst corti e secchi, con frequenze diverse
    for _ in 0..430 {
        let start = (rnd(&mut seed) * (n - 200) as f32) as usize;
        let amp = 0.10 + rnd(&mut seed) * 0.20;
        let f = 2400.0 + rnd(&mut seed) * 3400.0;
        for k in 0..90 {
            let e = (-(k as f32) / 16.0).exp();
            let body = (TAU * f * k as f32 / sr as f32).sin();
            let noise = rnd(&mut seed) * 2.0 - 1.0;
            out[start + k] += (body * 0.55 + noise * 0.45) * amp * e;
        }
    }
    loop_crossfade(out, fade)
}

fn gen_thunder_sound() -> Vec<f32> {
    let sr = AUDIO_SR as usize;
    let n = sr * 5;
    let mut seed: u32 = 0x7F3A_11C5;
    let mut out = Vec::with_capacity(n);
    let mut lp1 = 0.0f32;
    let mut lp2 = 0.0f32;
    let mut lp3 = 0.0f32;
    let mut phase = 0.0f32;
    for i in 0..n {
        let t = i as f32 / sr as f32;
        let w = rnd(&mut seed) * 2.0 - 1.0;
        lp1 += (w - lp1) * 0.24;
        lp2 += (lp1 - lp2) * 0.035;
        lp3 += (lp2 - lp3) * 0.004;
        let crack = if t < 0.35 {
            (rnd(&mut seed) * 2.0 - 1.0) * (-(t / 0.09)).exp() * 0.55
        } else {
            0.0
        };
        let env = (1.0 - (t / 5.0)).clamp(0.0, 1.0).powf(1.6) * (1.0 - (-t * 9.0).exp());
        let roll = 0.62 + 0.38 * (TAU * 0.55 * t + 0.4).sin() * (TAU * 0.21 * t).sin();
        let freq = 42.0 + 14.0 * (TAU * 0.17 * t).sin();
        phase = (phase + TAU * freq / sr as f32) % TAU;
        let sub = phase.sin() * 0.22;
        let s = crack + (lp2 * 2.6 + lp3 * 3.4 + sub) * env * roll * 0.9;
        out.push(s.clamp(-1.0, 1.0));
    }
    out
}

fn gen_crash_sound() -> Vec<f32> {
    let sr = AUDIO_SR as usize;
    let n = sr * 6 / 10;
    let mut seed: u32 = 0xC4A5_1F27;
    let mut lp = 0.0f32;
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let t = i as f32 / sr as f32;
        let w = rnd(&mut seed) * 2.0 - 1.0;
        lp += (w - lp) * 0.35;
        let thud = (TAU * (78.0 - 40.0 * t) * t).sin() * (-t * 9.0).exp();
        let crunch = lp * (-t * 14.0).exp();
        let click = if t < 0.012 { w * 0.8 } else { 0.0 };
        out.push((thud * 0.8 + crunch * 0.9 + click).clamp(-1.0, 1.0));
    }
    out
}

fn gen_tunnel_sound() -> Vec<f32> {
    let sr = AUDIO_SR as usize;
    let n = sr * 2;
    let mut seed: u32 = 0x2D7A_90B3;
    let mut lp = 0.0f32;
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let t = i as f32 / sr as f32;
        let w = rnd(&mut seed) * 2.0 - 1.0;
        lp += (w - lp) * 0.04;
        // rombo cupo + rumore filtrato: l'aria compressa del tunnel
        let hum = (TAU * 52.0 * t).sin() * 0.30 + (TAU * 104.0 * t).sin() * 0.10;
        out.push((hum + lp * 1.6).clamp(-1.0, 1.0));
    }
    loop_crossfade(out, sr / 8)
}

/// Clacson: doppio colpo a due note (auto) o suono basso e lungo (camion).
fn gen_horn_sound(truck: bool) -> Vec<f32> {
    let sr = AUDIO_SR as usize;
    let (f1, f2, dur, gap) = if truck { (178.0f32, 222.0f32, 0.85f32, 0.0f32) } else { (420.0, 528.0, 0.22, 0.12) };
    let total = if truck { dur } else { dur * 2.0 + gap };
    let n = (total * sr as f32) as usize;
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let t = i as f32 / sr as f32;
        let tt = if truck || t < dur { t } else { (t - dur - gap).max(-1.0) };
        if tt < 0.0 || tt > dur {
            out.push(0.0);
            continue;
        }
        let env = (tt / 0.012).min(1.0) * ((dur - tt) / 0.05).clamp(0.0, 1.0);
        // onda quasi quadra (armoniche dispari) per il timbro "elettrico"
        let sq = |f: f32| {
            let p = TAU * f * tt;
            p.sin() + (3.0 * p).sin() / 3.0 + (5.0 * p).sin() / 5.0
        };
        out.push(((sq(f1) + sq(f2)) * 0.32 * env).clamp(-1.0, 1.0));
    }
    out
}

fn gen_gravel_sound() -> Vec<f32> {
    let sr = AUDIO_SR as usize;
    let n = sr * 3 / 2;
    let mut seed: u32 = 0x91B3_55E1;
    let mut lp = 0.0f32;
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let w = rnd(&mut seed) * 2.0 - 1.0;
        lp += (w - lp) * 0.22;
        let crackle = if rnd(&mut seed) > 0.985 { (rnd(&mut seed) * 2.0 - 1.0) * 0.8 } else { 0.0 };
        let rumble = (TAU * 38.0 * i as f32 / sr as f32).sin() * 0.10;
        out.push((lp * 0.55 + crackle + rumble).clamp(-1.0, 1.0));
    }
    loop_crossfade(out, sr / 10)
}

fn gen_water_splash_sound() -> Vec<f32> {
    let sr = AUDIO_SR as usize;
    let n = sr * 2;
    let mut seed: u32 = 0x5A17_3C2D;
    let mut lp = 0.0f32;
    let mut bp = 0.0f32;
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let t = i as f32 / sr as f32;
        let w = rnd(&mut seed) * 2.0 - 1.0;
        // rumore d'acqua filtrato + piccoli "schizzi" tonali
        lp += (w - lp) * 0.10;
        bp += (w - bp) * 0.35;
        let hiss = (bp - lp) * 1.4;
        let slosh = (TAU * 95.0 * t).sin() * 0.08 + (TAU * 170.0 * t + (TAU * 7.0 * t).sin() * 0.8).sin() * 0.05;
        let droplet = if rnd(&mut seed) > 0.992 { (rnd(&mut seed) * 2.0 - 1.0) * 0.35 } else { 0.0 };
        out.push((lp * 0.55 + hiss * 0.55 + slosh + droplet).clamp(-1.0, 1.0));
    }
    loop_crossfade(out, sr / 8)
}

struct AudioBank {
    rain: Option<Sound>,
    wind: Option<Sound>,
    hail: Option<Sound>,
    thunder: Option<Sound>,
    crash: Option<Sound>,
    gravel: Option<Sound>,
    gravel_vol: f32,
    tunnel: Option<Sound>,
    tunnel_vol: f32,
    water: Option<Sound>,
    water_vol: f32,
    horn_car: Option<Sound>,
    horn_truck: Option<Sound>,
    engine: Option<Sound>,
    engine_vol: f32,
    rain_vol: f32,
    wind_vol: f32,
    hail_vol: f32,
    muted: bool,
}

impl AudioBank {
    async fn load() -> Self {
        let rain = load_sound_from_bytes(&wav_pcm16(&gen_rain_sound())).await.ok();
        let wind = load_sound_from_bytes(&wav_pcm16(&gen_wind_sound())).await.ok();
        let hail = load_sound_from_bytes(&wav_pcm16(&gen_hail_sound())).await.ok();
        let thunder = load_sound_from_bytes(&wav_pcm16(&gen_thunder_sound())).await.ok();
        let crash = load_sound_from_bytes(&wav_pcm16(&gen_crash_sound())).await.ok();
        let gravel = load_sound_from_bytes(&wav_pcm16(&gen_gravel_sound())).await.ok();
        let tunnel = load_sound_from_bytes(&wav_pcm16(&gen_tunnel_sound())).await.ok();
        let water = load_sound_from_bytes(&wav_pcm16(&gen_water_splash_sound())).await.ok();
        let horn_car = load_sound_from_bytes(&wav_pcm16(&gen_horn_sound(false))).await.ok();
        let horn_truck = load_sound_from_bytes(&wav_pcm16(&gen_horn_sound(true))).await.ok();
        let engine = load_sound_from_bytes(&wav_pcm16(&gen_engine_sound())).await.ok();

        // ambienti in loop a volume zero: il loop e' gia' pronto
        for s in [&rain, &wind, &hail, &gravel, &tunnel, &water, &engine].into_iter().flatten() {
            play_sound(s, PlaySoundParams { looped: true, volume: 0.0 });
        }

        AudioBank { rain, wind, hail, thunder, crash, gravel, gravel_vol: 0.0, tunnel, tunnel_vol: 0.0, water, water_vol: 0.0, horn_car, horn_truck, engine, engine_vol: 0.0, rain_vol: 0.0, wind_vol: 0.0, hail_vol: 0.0, muted: false }
    }

    fn toggle_mute(&mut self) {
        self.muted = !self.muted;
        if self.muted {
            if let Some(s) = &self.thunder {
                stop_sound(s);
            }
        }
    }

    fn update(&mut self, env: &Env, dt: f32) {
        let k = 1.0 - (-dt * 7.0).exp();
        self.rain_vol += (env.rain * 0.30 - self.rain_vol) * k;
        self.wind_vol += (env.wind * 0.24 - self.wind_vol) * k;
        self.hail_vol += (env.hail * 0.28 - self.hail_vol) * k;
        let m = if self.muted { 0.0 } else { 1.0 };
        if let Some(s) = &self.rain {
            set_sound_volume(s, self.rain_vol * m);
        }
        if let Some(s) = &self.wind {
            set_sound_volume(s, self.wind_vol * m);
        }
        if let Some(s) = &self.hail {
            set_sound_volume(s, self.hail_vol * m);
        }
    }

    /// Rumore di ghiaia/erba sotto le ruote: `target` 0..1, con inseguimento morbido.
    fn set_offroad(&mut self, target: f32, dt: f32) {
        let k = 1.0 - (-dt * 8.0).exp();
        self.gravel_vol += (target - self.gravel_vol) * k;
        let m = if self.muted { 0.0 } else { 1.0 };
        if let Some(s) = &self.gravel {
            set_sound_volume(s, self.gravel_vol.clamp(0.0, 1.0) * 0.6 * m);
        }
    }

    /// Rimbombo di galleria: sale con `t` (0..1).
    fn set_tunnel(&mut self, t: f32, dt: f32) {
        let k = 1.0 - (-dt * 6.0).exp();
        self.tunnel_vol += (t - self.tunnel_vol) * k;
        let m = if self.muted { 0.0 } else { 1.0 };
        if let Some(s) = &self.tunnel {
            set_sound_volume(s, self.tunnel_vol.clamp(0.0, 1.0) * 0.45 * m);
        }
    }

    /// Spruzzo d'acqua in pozzanghera: cresce con velocita' e copertura della chiazza.
    fn set_water_splash(&mut self, target: f32, dt: f32) {
        let k = 1.0 - (-dt * 10.0).exp();
        self.water_vol += (target - self.water_vol) * k;
        let m = if self.muted { 0.0 } else { 1.0 };
        if let Some(s) = &self.water {
            set_sound_volume(s, self.water_vol.clamp(0.0, 1.0) * 0.55 * m);
        }
    }

    /// Borbottio del motore: target 0..1, volume basso e inseguimento morbido.
    fn set_engine(&mut self, target: f32, dt: f32) {
        let k = 1.0 - (-dt * 4.5).exp();
        self.engine_vol += (target.clamp(0.0, 1.0) - self.engine_vol) * k;
        let m = if self.muted { 0.0 } else { 1.0 };
        if let Some(s) = &self.engine {
            set_sound_volume(s, self.engine_vol * 0.12 * m);
        }
    }

    /// Azzera i volumi degli effetti legati al livello prima di caricarne uno nuovo.
    fn reset_level_audio(&mut self) {
        self.rain_vol = 0.0;
        self.wind_vol = 0.0;
        self.hail_vol = 0.0;
        self.gravel_vol = 0.0;
        self.tunnel_vol = 0.0;
        self.water_vol = 0.0;
        self.engine_vol = 0.0;
        for s in [&self.rain, &self.wind, &self.hail, &self.gravel, &self.tunnel, &self.water, &self.engine]
            .into_iter()
            .flatten()
        {
            set_sound_volume(s, 0.0);
        }
    }

    fn horn(&self, truck: bool, volume: f32) {
        if self.muted {
            return;
        }
        let snd = if truck { &self.horn_truck } else { &self.horn_car };
        if let Some(s) = snd {
            play_sound(s, PlaySoundParams { looped: false, volume: volume.clamp(0.0, 1.0) });
        }
    }

    fn crash(&self, volume: f32) {
        if !self.muted {
            if let Some(s) = &self.crash {
                play_sound(s, PlaySoundParams { looped: false, volume: volume.clamp(0.0, 1.0) });
            }
        }
    }

    fn thunder(&self, volume: f32) {
        if !self.muted {
            if let Some(s) = &self.thunder {
                play_sound(s, PlaySoundParams { looped: false, volume: volume.clamp(0.0, 1.0) });
            }
        }
    }
}

// =====================================================================
// Atlanti di texture (poche chiamate di disegno)
// =====================================================================
struct Atlas {
    tex: Texture2D,
    pine: [Rect; 2],
    oak: [Rect; 2],
    pine_snow: [Rect; 2],
    oak_snow: [Rect; 2],
    bush: Rect,
    rock: Rect,
    tuft: Rect,
    pebbles: Rect,
    sign: Rect,
    pole: Rect,
    shadow: Rect,
    glow: Rect,
    cone: Rect,
    barrier: Rect,
    crates: [Rect; 2],
    warn: [Rect; 3],
    lighthouse: Rect,
    boards: [Rect; 4],
    waterfalls: [Rect; 2],
    dunes: [Rect; 4],
    camels: [Rect; 4],
    bamboo: [Rect; 4],
}

struct Fx {
    tex: Texture2D,
    sun: Rect,
    ring: Rect,
    disc: Rect,
    moon: Rect,
    grass: Rect,
    road: Rect,
    haze: Rect,
}

struct Packer {
    canvas: Canvas,
    x: usize,
    y: usize,
    row_h: usize,
}

impl Packer {
    fn add(&mut self, c: &Canvas) -> Rect {
        if self.x + c.w + 2 > self.canvas.w {
            self.x = 0;
            self.y += self.row_h + 2;
            self.row_h = 0;
        }
        let r = Rect::new(self.x as f32, self.y as f32, c.w as f32, c.h as f32);
        self.canvas.copy_from(c, self.x, self.y);
        self.x += c.w + 2;
        self.row_h = self.row_h.max(c.h);
        r
    }
}

fn build_atlas() -> Atlas {
    // atlante piu' largo: contiene anche le versioni innevate di pini e querce,
    // cosi' la neve sui rami non costa texture o draw call extra a runtime.
    let mut p = Packer { canvas: Canvas::new(1536, 1280), x: 0, y: 0, row_h: 0 };
    let pine0 = gen_pine(0);
    let pine1 = gen_pine(1);
    let oak0 = gen_oak(0);
    let oak1 = gen_oak(1);
    let pine0_r = p.add(&pine0.base);
    let pine1_r = p.add(&pine1.base);
    let oak0_r = p.add(&oak0.base);
    let oak1_r = p.add(&oak1.base);
    let pine0_s = p.add(&pine0.snow);
    let pine1_s = p.add(&pine1.snow);
    let oak0_s = p.add(&oak0.snow);
    let oak1_s = p.add(&oak1.snow);
    let sign = p.add(&gen_sign());
    let pole = p.add(&gen_pole());
    let bush = p.add(&gen_bush());
    let rock = p.add(&gen_rock());
    let tuft = p.add(&gen_tuft());
    let pebbles = p.add(&gen_pebbles());
    let shadow = p.add(&gen_shadow());
    let glow = p.add(&gen_glow());
    let cone = p.add(&gen_cone());
    let barrier = p.add(&gen_barrier());
    let crate0 = p.add(&gen_crate(0));
    let crate1 = p.add(&gen_crate(1));
    let warn0 = p.add(&gen_warn(0));
    let warn1 = p.add(&gen_warn(1));
    let warn2 = p.add(&gen_warn(2));
    let lighthouse = p.add(&gen_lighthouse());
    let board0 = p.add(&gen_board(0));
    let board1 = p.add(&gen_board(1));
    let board2 = p.add(&gen_board(2));
    let board3 = p.add(&gen_board(3));
    let waterfall0 = p.add(&gen_waterfall(0));
    let waterfall1 = p.add(&gen_waterfall(1));
    let dune0 = p.add(&gen_dune(0));
    let dune1 = p.add(&gen_dune(1));
    let dune2 = p.add(&gen_dune(2));
    let dune3 = p.add(&gen_dune(3));
    let camel0 = p.add(&gen_camel(0));
    let camel1 = p.add(&gen_camel(1));
    let camel2 = p.add(&gen_camel(2));
    let camel3 = p.add(&gen_camel(3));
    let bamboo0 = p.add(&gen_bamboo(0));
    let bamboo1 = p.add(&gen_bamboo(1));
    let bamboo2 = p.add(&gen_bamboo(2));
    let bamboo3 = p.add(&gen_bamboo(3));
    Atlas {
        tex: p.canvas.to_texture(),
        pine: [pine0_r, pine1_r],
        oak: [oak0_r, oak1_r],
        pine_snow: [pine0_s, pine1_s],
        oak_snow: [oak0_s, oak1_s],
        bush,
        rock,
        tuft,
        pebbles,
        sign,
        pole,
        shadow,
        glow,
        cone,
        barrier,
        crates: [crate0, crate1],
        warn: [warn0, warn1, warn2],
        lighthouse,
        boards: [board0, board1, board2, board3],
        waterfalls: [waterfall0, waterfall1],
        dunes: [dune0, dune1, dune2, dune3],
        camels: [camel0, camel1, camel2, camel3],
        bamboo: [bamboo0, bamboo1, bamboo2, bamboo3],
    }
}

fn build_fx() -> Fx {
    let mut p = Packer { canvas: Canvas::new(512, 460), x: 0, y: 0, row_h: 0 };
    let sun = p.add(&gen_sun());
    let ring = p.add(&gen_ring());
    let disc = p.add(&gen_disc());
    let moon = p.add(&gen_moon());
    let grass = p.add(&gen_grain_grass());
    let road = p.add(&gen_grain_road());
    let haze = p.add(&gen_haze());
    Fx { tex: p.canvas.to_texture(), sun, ring, disc, moon, grass, road, haze }
}

// =====================================================================
// Meteo (7 stati)
// =====================================================================
#[derive(Clone, Copy)]
struct Env {
    sky_top: Color,
    sky_mid: Color,
    fog: Color, // colore dell'orizzonte/nebbia
    grass_a: Color,
    grass_b: Color,
    road_a: Color,
    road_b: Color,
    rumble_a: Color,
    rumble_b: Color,
    lane: Color,
    hill_far: Color,
    hill_near: Color,
    cloud: Color,
    amb: Color, // tinta della luce ambiente
    fog_density: f32,
    light: f32,
    rain: f32,
    hail: f32,
    snowfall: f32,
    snow_cover: f32,
    stars: f32,
    sun: f32,
    lights: f32,
    grip: f32,
    wind: f32,
    cloud_cover: f32,
    cloud_a: f32,
    storm: f32, // 0..1: solo oltre 0.5 ci sono lampi e tuoni
}

fn with_storm(mut e: Env, s: f32) -> Env {
    e.storm = s;
    e
}

fn mk_env(c: [Color; 14], f: [f32; 13]) -> Env {
    Env {
        sky_top: c[0],
        sky_mid: c[1],
        fog: c[2],
        grass_a: c[3],
        grass_b: c[4],
        road_a: c[5],
        road_b: c[6],
        rumble_a: c[7],
        rumble_b: c[8],
        lane: c[9],
        hill_far: c[10],
        hill_near: c[11],
        cloud: c[12],
        amb: c[13],
        fog_density: f[0],
        light: f[1],
        rain: f[2],
        hail: f[3],
        snowfall: f[4],
        snow_cover: f[5],
        stars: f[6],
        sun: f[7],
        lights: f[8],
        grip: f[9],
        wind: f[10],
        cloud_cover: f[11],
        cloud_a: f[12],
        storm: 0.0,
    }
}

impl Env {
    fn lerp(&self, o: &Env, t: f32) -> Env {
        Env {
            sky_top: mix(self.sky_top, o.sky_top, t),
            sky_mid: mix(self.sky_mid, o.sky_mid, t),
            fog: mix(self.fog, o.fog, t),
            grass_a: mix(self.grass_a, o.grass_a, t),
            grass_b: mix(self.grass_b, o.grass_b, t),
            road_a: mix(self.road_a, o.road_a, t),
            road_b: mix(self.road_b, o.road_b, t),
            rumble_a: mix(self.rumble_a, o.rumble_a, t),
            rumble_b: mix(self.rumble_b, o.rumble_b, t),
            lane: mix(self.lane, o.lane, t),
            hill_far: mix(self.hill_far, o.hill_far, t),
            hill_near: mix(self.hill_near, o.hill_near, t),
            cloud: mix(self.cloud, o.cloud, t),
            amb: mix(self.amb, o.amb, t),
            fog_density: lerp(self.fog_density, o.fog_density, t),
            light: lerp(self.light, o.light, t),
            rain: lerp(self.rain, o.rain, t),
            hail: lerp(self.hail, o.hail, t),
            snowfall: lerp(self.snowfall, o.snowfall, t),
            snow_cover: lerp(self.snow_cover, o.snow_cover, t),
            stars: lerp(self.stars, o.stars, t),
            sun: lerp(self.sun, o.sun, t),
            lights: lerp(self.lights, o.lights, t),
            grip: lerp(self.grip, o.grip, t),
            wind: lerp(self.wind, o.wind, t),
            cloud_cover: lerp(self.cloud_cover, o.cloud_cover, t),
            cloud_a: lerp(self.cloud_a, o.cloud_a, t),
            storm: lerp(self.storm, o.storm, t),
        }
    }
}

impl Env {
    /// Interpolazione a due fasi: nuvole/luce/colori con `bc`, effetti con `bp`.
    fn staged(&self, o: &Env, bc: f32, bp: f32) -> Env {
        let mut e = self.lerp(o, bc);
        let q = self.lerp(o, bp);
        e.fog_density = q.fog_density;
        e.rain = q.rain;
        e.hail = q.hail;
        e.snowfall = q.snowfall;
        e.snow_cover = q.snow_cover;
        e.storm = q.storm;
        e.wind = q.wind;
        e.grip = q.grip;
        e.lights = q.lights;
        e
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Weather {
    Sun,
    Wind,
    Rain,
    Hail,
    Snow,
    Fog,
    Night,
    Cloudy,
    Storm,
}

impl Weather {
    fn name(self) -> &'static str {
        match self {
            Weather::Sun => "Sole",
            Weather::Wind => "Vento forte",
            Weather::Rain => "Pioggia",
            Weather::Hail => "Grandine",
            Weather::Snow => "Neve",
            Weather::Fog => "Nebbia",
            Weather::Night => "Notte",
            Weather::Cloudy => "Nuvoloso",
            Weather::Storm => "Temporale",
        }
    }

    fn env(self) -> Env {
        match self {
            Weather::Sun => mk_env(
                [
                    rgb(34, 58, 128),   // cielo alto più profondo (contrasto Hot Pursuit)
                    rgb(255, 132, 62),  // fascia tramonto calda
                    rgb(255, 176, 118), // foschia/orizzonte coerente col tramonto
                    rgb(70, 92, 42),
                    rgb(62, 84, 38),
                    rgb(52, 54, 60),    // asfalto più scuro
                    rgb(46, 48, 54),
                    rgb(214, 72, 46),   // rumble rosso acceso
                    rgb(236, 234, 224),
                    rgb(248, 236, 170), // segnaletica più leggibile
                    rgb(96, 78, 92),
                    rgb(54, 62, 58),
                    rgb(255, 246, 236),
                    rgb(255, 224, 186),
                ],
                [2.1, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 1.0, 0.05, 0.35, 0.95],
            ),
            Weather::Wind => mk_env(
                [
                    rgb(52, 74, 126),
                    rgb(232, 138, 84),  // crepuscolo caldo anche col vento
                    rgb(226, 170, 132),
                    rgb(88, 96, 48),
                    rgb(80, 88, 44),
                    rgb(54, 56, 62),
                    rgb(48, 50, 56),
                    rgb(210, 70, 50),
                    rgb(228, 226, 216),
                    rgb(244, 232, 168),
                    rgb(112, 96, 104),
                    rgb(68, 78, 62),
                    rgb(246, 236, 228),
                    rgb(255, 220, 188),
                ],
                [2.6, 0.95, 0.0, 0.0, 0.0, 0.0, 0.0, 0.75, 0.0, 0.97, 1.0, 0.6, 0.92],
            ),
            Weather::Rain => mk_env(
                [
                    rgb(58, 64, 74),
                    rgb(92, 100, 110),
                    rgb(128, 134, 136),
                    rgb(58, 72, 46),
                    rgb(54, 66, 42),
                    rgb(48, 50, 54),
                    rgb(44, 46, 50),
                    rgb(118, 58, 54),
                    rgb(150, 150, 148),
                    rgb(150, 150, 146),
                    rgb(92, 102, 114),
                    rgb(50, 64, 58),
                    rgb(96, 102, 112),
                    rgb(206, 220, 238),
                ],
                [4.5, 0.70, 0.90, 0.0, 0.0, 0.0, 0.0, 0.0, 0.35, 0.55, 0.35, 1.0, 0.97],
            ),
            Weather::Hail => with_storm(
                mk_env(
                [
                    rgb(40, 50, 50),
                    rgb(68, 82, 78),
                    rgb(100, 112, 106),
                    rgb(54, 70, 46),
                    rgb(50, 64, 42),
                    rgb(46, 48, 50),
                    rgb(42, 44, 46),
                    rgb(110, 56, 52),
                    rgb(140, 142, 138),
                    rgb(140, 142, 136),
                    rgb(74, 90, 88),
                    rgb(40, 56, 48),
                    rgb(70, 84, 78),
                    rgb(200, 222, 214),
                ],
                [5.5, 0.55, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.5, 0.38, 0.45, 1.0, 0.98],
            ),
                0.6,
            ),
            Weather::Snow => mk_env(
                [
                    rgb(168, 176, 188),
                    rgb(198, 204, 212),
                    rgb(224, 228, 232),
                    rgb(222, 228, 236),
                    rgb(214, 220, 230),
                    rgb(100, 102, 108),
                    rgb(96, 98, 104),
                    rgb(190, 170, 168),
                    rgb(220, 222, 226),
                    rgb(210, 210, 206),
                    rgb(196, 204, 214),
                    rgb(150, 162, 170),
                    rgb(226, 230, 236),
                    rgb(236, 242, 255),
                ],
                [6.0, 0.88, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 0.4, 0.30, 0.25, 1.0, 0.95],
            ),
            Weather::Fog => mk_env(
                [
                    rgb(176, 182, 186),
                    rgb(192, 197, 199),
                    rgb(205, 208, 208),
                    rgb(112, 122, 104),
                    rgb(106, 116, 98),
                    rgb(104, 106, 108),
                    rgb(100, 102, 104),
                    rgb(162, 110, 104),
                    rgb(200, 200, 198),
                    rgb(206, 206, 202),
                    rgb(190, 194, 196),
                    rgb(168, 176, 172),
                    rgb(214, 216, 218),
                    rgb(240, 242, 244),
                ],
                [16.0, 0.90, 0.0, 0.0, 0.0, 0.0, 0.0, 0.22, 0.45, 0.85, 0.0, 0.7, 0.5],
            ),
            Weather::Cloudy => mk_env(
                [
                    rgb(58, 62, 96),
                    rgb(196, 112, 86),  // tramonto caldo tra le nuvole
                    rgb(176, 126, 112),
                    rgb(72, 86, 46),
                    rgb(66, 80, 42),
                    rgb(50, 52, 58),
                    rgb(44, 46, 52),
                    rgb(206, 64, 52),
                    rgb(224, 222, 214),
                    rgb(244, 232, 170),
                    rgb(96, 92, 108),
                    rgb(58, 66, 60),
                    rgb(214, 204, 206),
                    rgb(255, 226, 204),
                ],
                [3.2, 0.82, 0.0, 0.0, 0.0, 0.0, 0.0, 0.15, 0.18, 0.98, 0.28, 1.0, 0.98],
            ),
            Weather::Storm => with_storm(
                mk_env(
                    [
                        rgb(30, 34, 44),
                        rgb(62, 70, 82),
                        rgb(96, 104, 112),
                        rgb(46, 60, 38),
                        rgb(42, 56, 35),
                        rgb(40, 42, 46),
                        rgb(37, 39, 43),
                        rgb(100, 48, 46),
                        rgb(120, 122, 122),
                        rgb(130, 132, 132),
                        rgb(62, 74, 88),
                        rgb(36, 50, 48),
                        rgb(64, 70, 80),
                        rgb(190, 204, 226),
                    ],
                    [6.5, 0.52, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.7, 0.45, 0.75, 1.0, 0.99],
                ),
                1.0,
            ),
            Weather::Night => mk_env(
                [
                    rgb(3, 5, 14),
                    rgb(8, 12, 28),
                    rgb(16, 20, 36),
                    rgb(14, 22, 14),
                    rgb(11, 18, 11),
                    rgb(30, 31, 36),
                    rgb(27, 28, 33),
                    rgb(74, 28, 26),
                    rgb(84, 84, 88),
                    rgb(112, 112, 108),
                    rgb(14, 18, 34),
                    rgb(7, 10, 18),
                    rgb(30, 36, 56),
                    rgb(140, 158, 255),
                ],
                [4.0, 0.20, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 1.0, 0.90, 0.08, 0.4, 0.85],
            ),
        }
    }
}

// =====================================================================
// Livelli (1..=LEVEL_COUNT): panorama, palette e parametri di guida
// =====================================================================
/// Numero reale dei livelli = lunghezza della tabella `LEVELS` (nessun numero fisso).
const LEVEL_COUNT: usize = LEVELS.len();

/// Dati statici di un panorama. Palette: cielo alto, cielo medio, nebbia/orizzonte,
/// terreno, asfalto, cordolo, monti lontani, monti vicini.
struct LevelData {
    name: &'static str,
    weather: u8, // 0 sole, 1 vento, 2 pioggia, 3 grandine, 4 neve, 5 nebbia, 6 notte, 7 nuvoloso, 8 temporale
    mount: u8,   // 0 alpino, 1 colline, 2 mesa/canyon
    city: bool,  // skyline al posto delle catene vicine
    pal: [[u8; 3]; 8],
    trees: f32,
    pines: f32,
    rocks: f32,
    fogm: f32,
    gripm: f32,
    curve: f32,
    hills: f32,
}

/// Sprite non vegetali di un segmento (cartelli, pali, ecc.): i boschi fitti
/// non devono impedire il posizionamento di cartelli e avvisi.
fn furniture_count(sprites: &[Sprite]) -> usize {
    sprites
        .iter()
        .filter(|sp| !matches!(sp.kind, Kind::Pine(_) | Kind::Oak(_) | Kind::Bamboo(_) | Kind::Bush | Kind::Tuft | Kind::Pebbles | Kind::Rock | Kind::Dune(_) | Kind::Camel(_) | Kind::Windmill))
        .count()
}

macro_rules! lvl {
    ($name:expr, $wx:expr, $m:expr, $city:expr, $pal:expr, $t:expr, $p:expr, $r:expr, $fog:expr, $grip:expr, $cv:expr, $hl:expr) => {
        LevelData {
            name: $name,
            weather: $wx,
            mount: $m,
            city: $city,
            pal: $pal,
            trees: $t,
            pines: $p,
            rocks: $r,
            fogm: $fog,
            gripm: $grip,
            curve: $cv,
            hills: $hl,
        }
    };
}

/// Tappa delle dune: panorama, dune laterali e carovane di cammelli.
const DUNE_LEVEL: &str = "Deserto di dune";
const RIDGE_LEVEL: &str = "Passo alpino sterrato";
const TREE_TUNNEL_LEVEL: &str = "Galleria di alberi";
const VOLCANO_LEVEL: &str = "Sentiero del vulcano";
const CANYON_LEVEL: &str = "Canyon al tramonto";
const COASTAL_LEVEL: &str = "Strada costiera";
const MISTY_FOREST_LEVEL: &str = "Foresta nebbiosa";
const ROCKY_PASS_LEVEL: &str = "Passo roccioso";
const HIGH_PEAKS_LEVEL: &str = "Gola delle vette";
const SNOWY_PEAKS_LEVEL: &str = "Vette innevate";
const SALT_FLAT_LEVEL: &str = "Salina al tramonto";
const LAKE_BRIDGE_LEVEL: &str = "Ponte sul lago";
const WINDMILL_PLATEAU_LEVEL: &str = "Altopiano dei mulini a vento";
const ROMAN_AQUEDUCT_LEVEL: &str = "Rovine / Acquedotto romano";
const NIGHT_AURORA_DESERT_LEVEL: &str = "Deserto notturno con aurora";
const TUSCAN_DAWN_VINEYARDS_LEVEL: &str = "Vigneti / Colline toscane all'alba";
const RED_SANDS_MINES_LEVEL: &str = "Sabbie rosse / Miniere abbandonate";
const BAMBOO_FOREST_LEVEL: &str = "Foresta di bambù";

/// Strada panoramica: mare a sinistra, parete di roccia chiara a destra.
const OCEAN_LEVEL: &str = "Grande strada oceanica";
/// Scalo merci al tramonto: capannone metallico a destra e container ai lati, asfalto ampio.
const INDUSTRIAL_HANGAR_LEVEL: &str = "Scalo merci / Capannone al tramonto";
/// Ponte sospeso di New York al crepuscolo: skyline, torri in pietra e cavi.
const BROOKLYN_BRIDGE_LEVEL: &str = "Ponte di Brooklyn";
/// Costa tropicale: palme e bancarelle a sinistra, mare turchese e faraglioni a destra.
const TROPICAL_COAST_LEVEL: &str = "Costa tropicale - Parrot Rock";

fn is_tropical_coast_level(d: &LevelData) -> bool {
    d.name == TROPICAL_COAST_LEVEL
}

fn is_brooklyn_bridge_level(d: &LevelData) -> bool {
    d.name == BROOKLYN_BRIDGE_LEVEL
}

fn is_ocean_level(d: &LevelData) -> bool {
    d.name == OCEAN_LEVEL
}

fn is_industrial_hangar_level(d: &LevelData) -> bool {
    d.name == INDUSTRIAL_HANGAR_LEVEL
}

fn is_dune_level(d: &LevelData) -> bool {
    d.name == DUNE_LEVEL
}

fn is_ridge_level(d: &LevelData) -> bool {
    d.name == RIDGE_LEVEL
}

fn is_tree_tunnel_level(d: &LevelData) -> bool {
    d.name == TREE_TUNNEL_LEVEL
}

fn is_volcano_level(d: &LevelData) -> bool {
    d.name == VOLCANO_LEVEL
}

fn is_canyon_level(d: &LevelData) -> bool {
    d.name == CANYON_LEVEL
}

fn is_coastal_level(d: &LevelData) -> bool {
    d.name == COASTAL_LEVEL
}

fn is_misty_forest_level(d: &LevelData) -> bool {
    d.name == MISTY_FOREST_LEVEL
}

fn is_rocky_pass_level(d: &LevelData) -> bool {
    d.name == ROCKY_PASS_LEVEL
}

fn is_windmill_plateau_level(d: &LevelData) -> bool {
    d.name == WINDMILL_PLATEAU_LEVEL
}

fn is_high_peaks_level(d: &LevelData) -> bool {
    d.name == HIGH_PEAKS_LEVEL
}

fn is_snowy_peaks_level(d: &LevelData) -> bool {
    d.name == SNOWY_PEAKS_LEVEL
}

fn is_salt_flat_level(d: &LevelData) -> bool {
    d.name == SALT_FLAT_LEVEL
}

fn is_lake_bridge_level(d: &LevelData) -> bool {
    d.name == LAKE_BRIDGE_LEVEL
}

fn is_roman_aqueduct_level(d: &LevelData) -> bool {
    d.name == ROMAN_AQUEDUCT_LEVEL
}

fn is_night_aurora_desert_level(d: &LevelData) -> bool {
    d.name == NIGHT_AURORA_DESERT_LEVEL
}

fn is_tuscan_dawn_vineyards_level(d: &LevelData) -> bool {
    d.name == TUSCAN_DAWN_VINEYARDS_LEVEL
}

fn is_red_sands_mines_level(d: &LevelData) -> bool {
    d.name == RED_SANDS_MINES_LEVEL
}

const DENSE_WOOD_LEVEL: &str = "Bosco fitto";

fn is_dense_wood_level(d: &LevelData) -> bool {
    d.name == DENSE_WOOD_LEVEL
}

const VILLAGE_LEVEL: &str = "Borgo sterrato";

fn is_village_level(d: &LevelData) -> bool {
    d.name == VILLAGE_LEVEL
}

const VALLEY_LEVEL: &str = "Valle sul lago - Sterrato";

fn is_valley_level(d: &LevelData) -> bool {
    d.name == VALLEY_LEVEL
}

const RALLY_LEVEL: &str = "Rally di campagna - Guadi e pozzanghere";

fn is_rally_level(d: &LevelData) -> bool {
    d.name == RALLY_LEVEL
}

const FORD_LEN: usize = 10; // segmenti di ogni guado
const SPLASH_TAIL: usize = 12; // segmenti per cui lo spruzzo resta visibile dopo l'acqua

/// Acqua sul rally al segmento `i`: (bordo sinistro, bordo destro, guado) in semilarghezze strada.
fn rally_water(i: usize, len: usize) -> Option<(f32, f32, bool)> {
    if (1..=3).any(|k| (len * k / 4..len * k / 4 + FORD_LEN).contains(&i)) {
        return Some((-1.10, 1.10, true)); // ruscello da una staccionata all'altra
    }
    if i > 20 && i % 29 < 3 {
        let c = [-0.45f32, 0.40, 0.0][(i / 29) % 3];
        return Some((c - 0.24, c + 0.24, false));
    }
    None
}

/// Spruzzo di un'auto in `x` al segmento `i`: (intensita' 0..1, guado).
fn rally_splash(i: usize, len: usize, x: f32) -> Option<(f32, bool)> {
    (0..SPLASH_TAIL).find_map(|back| {
        let (a, b, ford) = rally_water((i + len - back) % len, len)?;
        (x + 0.17 > a && x - 0.17 < b).then(|| (1.0 - back as f32 / SPLASH_TAIL as f32, ford))
    })
}

/// Chiazza organica: `s0..s1` e' il tratto (0..1) dell'intera chiazza coperto da questo segmento,
/// cosi' i segmenti consecutivi compongono un unico ovale irregolare in prospettiva.
/// `colors` = (bordo bagnato, interno, riflesso); `alpha` sfuma con la nebbia.
fn draw_puddle(p: &Proj, n: usize, c: f32, half: f32, (s0, s1): (f32, f32), seed: usize, colors: (Color, Color, Color), alpha: f32) {
    let fade = |k: Color| Color::new(k.r, k.g, k.b, k.a * alpha);
    let ph = (seed % 97) as f32;
    // (centro, semilarghezza interna, semilarghezza col bordo) alla posizione s
    let shape = |s: f32| {
        let oval = (4.0 * s * (1.0 - s)).max(0.0).sqrt();
        let lobes = 1.0 + 0.20 * (s * 11.0 + ph).sin() + 0.12 * (s * 23.0 + ph * 1.7).sin();
        let cx = c + half * 0.22 * (s * 6.3 + ph).sin();
        let w = half * oval * lobes;
        (cx, w * 0.86, w * 1.08 + 0.05 * oval.sqrt())
    };
    let at = |u: f32, t: f32| (lerp(p.x1 + u * p.w1, p.x2 + u * p.w2, t), lerp(p.y1, p.y2, t));
    let steps = if n < 20 { 4 } else if n < 45 { 2 } else { 1 };
    for k in 0..steps {
        let (t0, t1) = (k as f32 / steps as f32, (k + 1) as f32 / steps as f32);
        let (a, b) = (shape(lerp(s0, s1, t0)), shape(lerp(s0, s1, t1)));
        quad(at(a.0 - a.2, t0), at(a.0 + a.2, t0), at(b.0 + b.2, t1), at(b.0 - b.2, t1), fade(colors.0));
        quad(at(a.0 - a.1, t0), at(a.0 + a.1, t0), at(b.0 + b.1, t1), at(b.0 - b.1, t1), fade(colors.1));
        // riflessi spezzati: piccole schegge inclinate, non su tutte le fettine
        let h = (seed + k * 7 + (s0 * 31.0) as usize) % 5;
        if n < 45 && h < 2 {
            let w = a.1.min(b.1);
            let u = a.0 + w * (h as f32 * 0.7 - 0.55);
            let tm = lerp(t0, t1, 0.5);
            let th = (t1 - t0) * 0.12;
            let (l, r) = (at(u, tm - th), at(u + w * 0.42, tm + th));
            draw_triangle(vec2(l.0, l.1), vec2(r.0, r.1), vec2(lerp(l.0, r.0, 0.55), lerp(l.1, r.1, 0.55) - (p.y1 - p.y2) * 0.04), fade(colors.2));
        }
    }
}

fn water_colors() -> (Color, Color, Color) {
    (Color::new(0.13, 0.11, 0.09, 0.45), Color::new(0.38, 0.47, 0.56, 0.68), Color::new(0.84, 0.90, 0.96, 0.55))
}

/// Gocce dalle due ruote: pochi cerchi, nessuna particella in memoria. `cw` = larghezza auto a schermo.
fn draw_splash(cx: f32, by: f32, cw: f32, strength: f32, ford: bool, alpha: f32) {
    let (drops, size) = if ford { (8, 1.5f32) } else { (5, 1.0) };
    let t = get_time() as f32;
    for &side in [-1.0f32, 1.0].iter() {
        for k in 0..drops {
            let ph = (t * 2.3 + k as f32 / drops as f32).fract();
            let x = cx + side * cw * (0.36 + (0.10 + 0.04 * (k % 3) as f32) * ph * size);
            let y = by - cw * 0.34 * size * strength * (ph * (1.0 - ph) * 4.0) * (0.6 + 0.2 * (k % 3) as f32);
            let a = 0.75 * (1.0 - ph * 0.7) * strength * alpha;
            draw_circle(x, y, cw * 0.022 * size * (1.0 - ph * 0.4), Color::new(0.82, 0.90, 0.96, a));
        }
    }
}

/// Sterrati chiusi da muretti (strada stretta, niente mezzeria).
fn is_walled_dirt(d: &LevelData) -> bool {
    is_village_level(d) || is_valley_level(d) || is_rally_level(d)
}

/// Progressione di difficolta' (0..1): Bosco fitto e Borgo sterrato non spostano i livelli precedenti.
fn level_d(n: usize) -> f32 {
    let base = (LEVEL_COUNT - 5) as f32;
    if n == LEVEL_COUNT - 4 {
        (base - 0.5) / base // Bosco fitto: invariato
    } else if n == LEVEL_COUNT - 3 {
        (base - 0.25) / base // Borgo sterrato: invariato
    } else if n == LEVEL_COUNT - 2 {
        (base - 0.12) / base // Valle sul lago: invariato
    } else if n == LEVEL_COUNT - 1 {
        (base - 0.06) / base // Rally di campagna: appena prima del finale
    } else {
        (n - 1).min(LEVEL_COUNT - 5) as f32 / base
    }
}

/// Seme del tracciato: "Apex finale" conserva il suo anche dopo l'inserimento.
fn layout_id(n: usize) -> usize {
    if n == LEVEL_COUNT { n - 4 } else if n >= LEVEL_COUNT - 4 { n + 1 } else { n }
}

fn is_bamboo_forest_level(d: &LevelData) -> bool {
    d.name == BAMBOO_FOREST_LEVEL
}

/// Indice del set di catene montuose: il deserto usa il quarto set (dune).
fn scenery_set(d: &LevelData) -> usize {
    if is_dune_level(d) { 3 } else if is_snowy_peaks_level(d) { 4 } else { d.mount as usize }
}

const LEVELS: &[LevelData] = &[
    // Fase 1 (1-8): accessibili, meteo stabile, grip alto
    lvl!("Riviera al mattino",      0, 1, false, [[86,132,192],[142,178,208],[208,216,214],[96,112,58],[76,76,80],[170,60,54],[120,142,168],[70,96,64]], 0.5, 0.1, 0.2, 0.80, 1.00, 0.72, 0.65),
    lvl!("Colline verdi",           0, 1, false, [[78,128,188],[136,176,210],[206,216,214],[104,126,62],[80,80,84],[176,66,58],[122,146,166],[78,104,70]], 0.6, 0.2, 0.2, 0.82, 1.00, 0.76, 0.70),
    lvl!("Costa serena",            0, 1, false, [[60,140,205],[130,190,225],[220,228,225],[150,140,84],[84,82,84],[190,70,60],[120,160,180],[96,130,92]], 0.4, 0.1, 0.3, 0.82, 1.00, 0.80, 0.72),
    lvl!("Pianura assolata",        0, 1, false, [[74,136,200],[150,188,218],[224,226,216],[120,132,66],[82,80,82],[184,72,58],[126,152,170],[90,112,72]], 0.3, 0.1, 0.2, 0.84, 1.00, 0.84, 0.75),
    lvl!("Valle ventosa",           1, 1, false, [[96,128,168],[150,174,196],[198,204,202],[102,106,56],[76,76,80],[160,64,56],[130,146,162],[82,94,70]], 0.5, 0.2, 0.3, 0.88, 0.99, 0.88, 0.80),
    lvl!("Bosco chiaro",            0, 1, false, [[90,132,186],[148,178,206],[212,218,210],[88,118,58],[76,76,80],[168,68,58],[118,144,164],[68,96,62]], 1.6, 0.4, 0.2, 0.90, 1.00, 0.90, 0.82),
    lvl!("Deserto dorato",          0, 2, false, [[70,130,200],[170,200,220],[236,218,180],[206,170,102],[90,86,82],[200,90,60],[200,160,120],[176,120,76]], 0.0, 0.0, 0.5, 0.86, 0.97, 0.94, 0.80),
    lvl!("Tramonto in citta'",      7, 1, true,  [[52,60,128],[226,128,96],[250,182,128],[90,86,82],[58,58,64],[210,200,180],[150,90,110],[70,50,80]], 0.1, 0.0, 0.0, 0.92, 0.99, 0.96, 0.65),

    // Fase 2 (9-16): pioggia/nebbia/nuvole, difficoltà media
    lvl!("Nuvole in arrivo",        7, 1, false, [[92,104,122],[140,150,162],[176,182,188],[84,98,52],[70,72,76],[150,60,54],[118,130,146],[68,84,66]], 0.6, 0.3, 0.3, 0.98, 0.98, 1.00, 0.88),
    lvl!("Pioggia leggera",         2, 1, false, [[74,82,96],[112,122,132],[152,160,164],[70,90,56],[58,60,64],[146,66,60],[100,114,128],[58,78,64]], 0.7, 0.4, 0.4, 1.04, 0.93, 1.02, 0.92),
    lvl!("Foresta bagnata",         2, 1, false, [[70,76,88],[104,112,122],[140,146,148],[60,86,50],[52,54,58],[140,60,56],[96,110,124],[52,72,60]], 1.8, 0.5, 0.4, 1.08, 0.90, 1.04, 0.96),
    lvl!("Nebbia del lago",         5, 1, false, [[168,178,184],[190,198,202],[206,210,210],[100,120,98],[100,102,104],[170,120,110],[186,192,196],[150,164,160]], 0.6, 0.4, 0.2, 1.20, 0.96, 1.02, 0.82),
    lvl!("Costa nuvolosa",          7, 1, false, [[82,98,120],[132,148,164],[176,186,192],[96,110,72],[68,70,74],[160,76,66],[112,130,150],[74,96,82]], 0.5, 0.2, 0.5, 1.00, 0.96, 1.06, 0.94),
    lvl!("Pioggia in citta'",       2, 1, true,  [[44,50,64],[84,92,108],[122,130,140],[70,72,76],[40,42,46],[190,190,186],[90,96,112],[60,64,80]], 0.1, 0.0, 0.0, 1.10, 0.90, 1.08, 0.68),
    lvl!("Passo nebbioso",          5, 0, false, [[170,178,186],[192,198,204],[208,212,214],[140,150,140],[96,98,100],[190,170,160],[176,184,194],[140,152,164]], 0.5, 0.7, 0.6, 1.24, 0.93, 1.10, 1.04),
    lvl!("Temporale lontano",       8, 1, false, [[56,64,78],[96,106,118],[136,146,152],[70,90,58],[54,56,60],[150,86,72],[96,110,126],[58,78,70]], 0.6, 0.3, 0.5, 1.14, 0.87, 1.12, 1.00),

    // Fase 3 (17-24): neve/grandine/notte, trazione più difficile
    lvl!("Prime nevi",              4, 0, false, [[160,172,190],[198,208,220],[224,230,236],[210,220,228],[92,96,104],[170,120,120],[160,176,196],[120,140,160]], 0.4, 0.8, 0.5, 1.06, 0.84, 1.12, 1.00),
    lvl!("Notte di luna",           6, 1, false, [[6,10,28],[16,24,52],[40,44,64],[44,56,40],[34,36,42],[130,90,90],[34,42,70],[24,34,54]], 0.4, 0.5, 0.2, 1.10, 0.94, 1.14, 0.96),
    lvl!("Grandine improvvisa",     3, 1, false, [[58,66,72],[92,104,104],[126,136,132],[84,98,72],[54,56,60],[160,150,150],[94,108,112],[62,82,78]], 0.5, 0.4, 0.6, 1.12, 0.76, 1.16, 1.00),
    lvl!("Tundra ghiacciata",       4, 0, false, [[176,190,208],[210,220,232],[236,240,244],[214,224,236],[92,96,104],[150,70,70],[170,186,208],[140,158,180]], 0.2, 0.9, 0.7, 1.12, 0.74, 1.18, 1.06),
    lvl!("Citta' notturna",         6, 1, true,  [[4,6,20],[14,18,44],[36,30,56],[60,60,66],[40,40,46],[200,200,190],[30,30,60],[20,22,40]], 0.1, 0.0, 0.0, 1.08, 0.95, 1.16, 0.70),
    lvl!("Neve in montagna",        4, 0, false, [[150,168,196],[200,212,226],[232,236,240],[226,232,240],[96,98,104],[180,60,60],[150,170,200],[110,130,150]], 0.5, 0.9, 0.7, 1.14, 0.72, 1.20, 1.12),
    lvl!("Grandine sul passo",      3, 0, false, [[50,60,64],[80,94,92],[110,122,118],[90,104,88],[50,52,54],[160,160,160],[90,104,108],[60,78,76]], 0.4, 0.9, 0.8, 1.18, 0.70, 1.22, 1.16),
    lvl!("Notte artica",            6, 0, false, [[2,10,22],[8,40,56],[40,70,84],[196,210,224],[46,50,58],[220,80,80],[40,70,100],[28,50,76]], 0.3, 0.9, 0.6, 1.16, 0.80, 1.20, 1.14),

    // Fase 4 (25-32): intense, ma leggibili
    lvl!("Tempesta costiera",       8, 1, false, [[40,48,64],[78,92,108],[120,134,142],[80,92,70],[46,48,52],[150,150,150],[70,88,104],[48,64,72]], 0.4, 0.2, 0.7, 1.18, 0.78, 1.24, 1.08),
    lvl!("Canyon in tempesta",      8, 2, false, [[48,44,56],[96,82,86],[136,116,108],[120,66,48],[54,50,52],[200,190,180],[110,70,70],[78,50,48]], 0.0, 0.0, 0.9, 1.18, 0.77, 1.26, 1.18),
    lvl!("Bufera alpina",           4, 0, false, [[150,164,184],[194,206,220],[226,232,238],[220,228,236],[96,100,108],[176,110,110],[150,168,190],[118,136,156]], 0.3, 0.9, 0.8, 1.22, 0.66, 1.28, 1.22),
    lvl!("Grandine notturna",       3, 0, false, [[18,24,34],[44,56,64],[74,86,92],[72,84,78],[40,44,50],[150,150,150],[56,68,82],[38,50,62]], 0.3, 0.8, 0.8, 1.22, 0.68, 1.30, 1.20),
    lvl!("Temporale urbano",        8, 1, true,  [[30,36,48],[64,74,90],[98,108,120],[58,62,68],[36,38,44],[180,180,176],[72,80,96],[44,50,66]], 0.1, 0.0, 0.0, 1.22, 0.76, 1.28, 0.78),
    lvl!("Strada ghiacciata",       4, 0, false, [[132,150,176],[176,194,214],[214,224,234],[206,220,232],[88,94,104],[170,120,120],[138,156,182],[102,124,150]], 0.2, 0.9, 0.8, 1.20, 0.64, 1.32, 1.24),
    lvl!("Notte di tempesta",       8, 0, false, [[10,14,24],[28,36,50],[52,62,74],[56,64,60],[34,38,44],[160,120,120],[44,54,72],[28,38,54]], 0.2, 0.6, 0.6, 1.24, 0.74, 1.34, 1.20),
    lvl!("Gola delle cascate",      2, 0, false, [[62,90,128],[112,136,158],[168,184,194],[72,94,60],[64,66,70],[150,88,78],[86,110,140],[54,78,102]], 0.4, 0.2, 1.0, 1.10, 0.88, 1.30, 1.18),

    // Fase 5 (33-49): speciali, salita graduale verso finale
    lvl!("Deserto di dune",         1, 2, false, [[88,146,202],[178,204,224],[240,224,188],[212,176,108],[92,88,84],[202,92,60],[214,176,132],[180,128,84]], 0.0, 0.0, 0.3, 0.96, 0.90, 1.18, 1.10),
    lvl!("Passo alpino sterrato",   0, 0, false, [[96,132,176],[150,178,200],[204,214,214],[128,122,96],[86,82,78],[180,86,70],[136,154,170],[96,108,118]], 0.4, 0.8, 0.2, 1.00, 0.86, 1.20, 1.12),
    lvl!("Galleria di alberi",      0, 1, false, [[62,104,138],[120,156,170],[186,200,190],[62,92,54],[72,66,58],[156,70,58],[98,126,132],[56,82,58]], 2.0, 0.2, 0.3, 0.98, 0.96, 1.24, 1.14),
    lvl!("Sentiero del vulcano",    6, 0, false, [[26,18,24],[62,36,32],[104,78,66],[62,54,50],[44,40,42],[158,72,48],[74,56,52],[48,40,40]], 0.1, 0.0, 1.0, 1.10, 0.86, 1.26, 1.18),
    lvl!("Canyon al tramonto",      2, 2, false, [[196,96,62],[238,158,92],[250,196,120],[168,92,56],[58,40,38],[190,70,44],[210,120,84],[132,70,50]], 0.0, 0.0, 1.0, 1.08, 0.88, 1.26, 1.18),
    lvl!("Strada costiera",         0, 1, false, [[34,116,200],[104,176,224],[212,228,234],[122,130,108],[66,70,78],[170,172,176],[100,142,172],[58,88,108]], 0.1, 0.0, 0.6, 0.96, 0.92, 1.18, 0.80),
    lvl!("Foresta nebbiosa",        5, 0, false, [[214,150,110],[238,190,140],[246,214,170],[132,98,70],[72,60,50],[196,96,48],[176,150,120],[110,84,62]], 0.5, 0.4, 0.8, 1.16, 0.90, 1.20, 1.04),
    lvl!("Passo roccioso",          5, 0, false, [[48,128,214],[116,180,230],[214,230,238],[120,124,98],[84,82,80],[170,168,164],[136,150,168],[96,104,100]], 0.1, 0.1, 0.8, 1.10, 0.90, 1.24, 0.95),
    lvl!("Gola delle vette",        0, 0, false, [[52,132,218],[122,186,232],[210,226,238],[104,122,84],[88,88,86],[176,172,164],[132,148,168],[92,102,100]], 0.1, 0.3, 0.9, 0.90, 0.92, 1.28, 1.00),
    lvl!("Vette innevate",          4, 0, false, [[46,128,222],[128,192,240],[218,232,244],[100,116,84],[84,86,90],[150,146,140],[196,208,226],[150,164,186]], 0.1, 0.2, 0.9, 1.00, 0.86, 1.24, 1.02),
    lvl!("Salina al tramonto",      1, 1, false, [[206,98,138],[248,146,116],[255,196,150],[240,226,222],[78,62,72],[244,150,110],[196,118,140],[154,92,114]], 0.0, 0.0, 0.1, 0.90, 0.94, 1.10, 0.70),
    lvl!("Ponte sul lago",          7, 0, false, [[86,150,222],[158,204,236],[218,234,240],[62,138,176],[150,154,160],[226,230,234],[150,174,204],[102,132,160]], 0.0, 0.0, 0.1, 0.96, 0.94, 1.16, 0.78),
    lvl!("Altopiano dei mulini a vento", 1, 1, false, [[88,150,210],[152,196,224],[220,228,222],[130,150,76],[76,78,82],[178,78,62],[136,162,170],[92,118,84]], 0.3, 0.2, 0.2, 0.92, 0.96, 1.18, 0.90),
    // Rovine / Acquedotto romano: stretto ma scorrevole
    lvl!(ROMAN_AQUEDUCT_LEVEL, 0, 1, false, [[92,110,158],[226,158,104],[250,206,150],[150,132,86],[92,82,72],[196,152,104],[176,138,110],[112,112,78]], 0.4, 0.3, 0.2, 0.95, 0.97, 1.20, 0.95),
    // Deserto notturno con aurora: visibilità pulita, ritmo medio-alto
    lvl!(NIGHT_AURORA_DESERT_LEVEL, 6, 2, false, [[2,8,26],[10,22,52],[30,46,78],[54,44,44],[36,30,34],[70,60,58],[24,34,60],[40,34,36]], 0.0, 0.0, 0.2, 0.88, 0.92, 1.26, 0.90),
    // Vigneti / Colline toscane all'alba: tecnico ma guidabile
    lvl!(TUSCAN_DAWN_VINEYARDS_LEVEL, 0, 1, false, [[122,132,184],[246,186,128],[252,222,172],[146,140,78],[98,88,76],[208,162,110],[172,142,128],[98,112,64]], 0.3, 0.0, 0.1, 0.96, 0.96, 1.28, 0.96),
    // Sabbie rosse / Miniere abbandonate: penultimo, impegnativo
    lvl!(RED_SANDS_MINES_LEVEL, 1, 1, false, [[150,108,96],[236,150,96],[252,204,142],[160,74,42],[98,70,58],[196,112,70],[156,86,64],[112,70,46]], 0.0, 0.0, 0.3, 1.02, 0.90, 1.34, 1.10),
    // Grande strada oceanica: asfalto largo, sole, mare e scogliera
    lvl!(OCEAN_LEVEL, 0, 1, false, [[52,104,176],[128,176,224],[214,228,238],[176,150,112],[82,82,86],[196,170,130],[112,142,170],[92,104,78]], 0.0, 0.0, 0.0, 0.80, 0.97, 1.10, 0.75),
    // Scalo merci / Capannone al tramonto: penultimo, asfalto ampio e cielo nuvoloso radente
    lvl!(INDUSTRIAL_HANGAR_LEVEL, 7, 1, false, [[70,74,118],[206,132,110],[244,188,142],[118,112,104],[62,62,68],[188,156,120],[140,112,124],[84,78,86]], 0.0, 0.0, 0.0, 0.96, 0.94, 1.32, 0.88),
    // Foresta di bambù: corridoio fitto ai lati, luce filtrata e nebbia leggera
    lvl!(BAMBOO_FOREST_LEVEL, 0, 1, false, [[96,152,120],[176,206,160],[224,232,196],[74,112,58],[72,76,66],[150,132,90],[132,158,128],[72,104,66]], 2.6, 0.0, 0.1, 1.00, 0.96, 1.26, 1.06),
    // Ponte di Brooklyn: ponte sospeso sul fiume, luce crepuscolare e asfalto pulito
    lvl!(BROOKLYN_BRIDGE_LEVEL, 7, 1, false, [[52,64,124],[210,128,104],[250,190,144],[108,100,104],[74,72,80],[200,166,132],[144,112,132],[84,78,96]], 0.0, 0.0, 0.0, 0.96, 0.94, 1.30, 0.86),
    // Costa tropicale - Parrot Rock: leggero, giorno limpido, palme a sinistra e mare a destra
    lvl!(TROPICAL_COAST_LEVEL, 0, 1, false, [[48,140,222],[126,196,238],[224,240,238],[138,180,98],[148,150,154],[226,210,168],[128,174,196],[84,136,96]], 0.9, 0.0, 0.1, 0.80, 0.98, 1.14, 0.78),
    // Bosco fitto: subito prima del finale
    lvl!(DENSE_WOOD_LEVEL, 0, 1, false, [[104,138,168],[158,184,192],[196,208,190],[66,88,50],[70,70,68],[140,112,82],[104,128,120],[48,70,46]], 2.4, 0.55, 0.2, 1.04, 0.96, 1.30, 1.00),
    // Borgo sterrato: campagna inglese d'autunno, subito prima del finale
    lvl!(VILLAGE_LEVEL, 1, 1, false, [[96,128,166],[154,174,192],[210,208,194],[108,112,60],[118,98,74],[150,122,86],[126,138,152],[94,100,66]], 0.0, 0.0, 0.2, 0.92, 0.96, 1.24, 0.95),
    // Valle sul lago: sterrato chiaro, sole, lago a sinistra, muretti bassi
    lvl!(VALLEY_LEVEL, 0, 1, false, [[62,128,214],[140,190,236],[216,230,238],[92,138,56],[176,152,112],[196,176,136],[124,152,188],[74,116,74]], 0.0, 0.0, 0.2, 0.90, 0.96, 1.22, 0.90),
    // Rally di campagna: sterrato, guadi, pozzanghere, cielo parzialmente nuvoloso
    lvl!(RALLY_LEVEL, 7, 1, false, [[104,150,208],[166,196,226],[212,222,228],[84,132,50],[128,102,72],[158,132,96],[126,146,170],[78,112,68]], 0.0, 0.0, 0.2, 0.93, 0.96, 1.26, 1.05),
    lvl!("Apex finale",             6, 0, false, [[2,6,18],[10,16,34],[26,30,44],[74,76,84],[42,44,50],[210,70,70],[34,40,62],[20,26,42]], 0.2, 0.8, 0.6, 1.18, 0.82, 1.42, 1.28),
];

fn col3(c: [u8; 3]) -> Color {
    rgb(c[0], c[1], c[2])
}

fn weather_from_idx(i: u8) -> Weather {
    match i {
        0 => Weather::Sun,
        1 => Weather::Wind,
        2 => Weather::Rain,
        3 => Weather::Hail,
        4 => Weather::Snow,
        5 => Weather::Fog,
        7 => Weather::Cloudy,
        8 => Weather::Storm,
        _ => Weather::Night,
    }
}

fn smoothstep01(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Fasi del passaggio al livello successivo in funzione dell'avanzamento `p`:
/// prima (bc, ~28%..75%) arrivano nuvole, luce, colori e cielo; poi (bp, ~52%..98%)
/// partono gradualmente precipitazioni, nebbia, vento e temporale del prossimo meteo.
fn weather_phases(p: f32) -> (f32, f32) {
    (smoothstep01((p - 0.28) / 0.47), smoothstep01((p - 0.52) / 0.46))
}

fn lerp_u8(a: u8, b: u8, t: f32) -> u8 {
    (a as f32 + (b as f32 - a as f32) * t.clamp(0.0, 1.0)).round().clamp(0.0, 255.0) as u8
}

fn lerp_pal(a: &[[u8; 3]; 8], b: &[[u8; 3]; 8], t: f32) -> [[u8; 3]; 8] {
    let mut out = [[0u8; 3]; 8];
    let mut i = 0;
    while i < 8 {
        out[i] = [
            lerp_u8(a[i][0], b[i][0], t),
            lerp_u8(a[i][1], b[i][1], t),
            lerp_u8(a[i][2], b[i][2], t),
        ];
        i += 1;
    }
    out
}

fn day_band(hour: f32) -> &'static str {
    let h = ((hour % 24.0) + 24.0) % 24.0;
    if h >= 5.0 && h < 7.5 { "Alba" }
    else if h >= 7.5 && h < 18.0 { "Giorno" }
    else if h >= 18.0 && h < 20.5 { "Tramonto" }
    else { "Notte" }
}

/// Meteo dinamico: blend morbido tra tappa corrente e successiva.
#[derive(Clone, Copy)]
struct DynamicWeather {
    day: u32,
    day_frac: f32,      // ore 0..24
    road_wetness: f32,  // 0..1 (asciugatura lenta)
    precip_smooth: f32, // 0..1 precipitazioni/nuvole smorzate
    fog_mult: f32,      // moltiplicatore visibilità/nebbia
    grip_mult: f32,     // moltiplicatore aderenza
    blend: f32,         // 0..1 verso livello successivo
}

impl DynamicWeather {
    fn new(level_n: usize) -> Self {
        // punto di partenza coerente con la progressione
        let start_hour = 6.0 + (level_n as f32 * 0.55);
        let day = 1 + ((start_hour / 24.0) as u32);
        let day_frac = start_hour % 24.0;
        DynamicWeather {
            day,
            day_frac,
            road_wetness: 0.0,
            precip_smooth: 0.0,
            fog_mult: 1.0,
            grip_mult: 1.0,
            blend: 0.0,
        }
    }

    fn advance_time(&mut self, dt: f32) {
        // scorrimento tempo di gioco (ore/secondo): ritmo visibile ma non frenetico
        self.day_frac += dt * 0.18;
        while self.day_frac >= 24.0 {
            self.day_frac -= 24.0;
            self.day += 1;
        }
    }

    fn clock_text(&self) -> String {
        let h = self.day_frac.floor() as i32;
        let m = ((self.day_frac - h as f32) * 60.0).floor() as i32;
        format!("Giorno {}  {:02}:{:02}  {}", self.day, h.clamp(0,23), m.clamp(0,59), day_band(self.day_frac))
    }
}

/// Parametri risolti di un livello (difficolta' crescente con `n`).
#[derive(Clone, Copy)]
struct Level {
    n: usize,
    data: &'static LevelData,
    curve_mul: f32,
    hill_mul: f32,
    traffic_cap: usize,
    traffic_speed: f32,
    grip_mul: f32,
    laps: f32, // obiettivo: giri (frazionari) da percorrere
}

fn level_info(n: usize) -> Level {
    let n = n.clamp(1, LEVEL_COUNT);
    let data = &LEVELS[n - 1];
    let d = level_d(n);
    Level {
        n,
        data,
        curve_mul: (0.85 + 0.55 * d) * data.curve,
        hill_mul: (0.78 + 0.55 * d) * data.hills,
        traffic_cap: ((3.0 + 6.0 * d).round() as usize).clamp(3, TRAFFIC_MAX),
        traffic_speed: 1.02 - 0.34 * d,
        grip_mul: ((1.0 - 0.30 * d) * data.gripm).clamp(0.42, 1.0),
        laps: 0.9 + 0.9 * d,
    }
}

/// Sovrappone la palette del livello al meteo corrente. La luminosita' del
/// meteo scurisce la palette (notte, pioggia), cosi' i due livelli si fondono.
fn apply_level_pal(env: &mut Env, pal: &[[u8; 3]; 8], fogm: f32, grip_mul: f32) {
    let l = env.light.clamp(0.12, 1.0);
    let k = 0.85;
    let pick = |wc: Color, i: usize| mix(wc, shade(col3(pal[i]), l), k);
    env.sky_top = pick(env.sky_top, 0);
    env.sky_mid = pick(env.sky_mid, 1);
    env.fog = pick(env.fog, 2);
    env.grass_a = pick(env.grass_a, 3);
    env.grass_b = mix(env.grass_b, shade(col3(pal[3]), l * 0.93), k);
    env.road_a = pick(env.road_a, 4);
    env.road_b = mix(env.road_b, shade(col3(pal[4]), l * 0.95), k);
    env.rumble_a = pick(env.rumble_a, 5);
    env.hill_far = pick(env.hill_far, 6);
    env.hill_near = pick(env.hill_near, 7);
    for c in [&mut env.sky_top, &mut env.sky_mid, &mut env.fog, &mut env.hill_far, &mut env.hill_near] {
        *c = natural(*c, 0.12);
    }
    for c in [&mut env.grass_a, &mut env.grass_b, &mut env.rumble_a] {
        *c = natural(*c, 0.18);
    }
    env.road_a = shade(natural(env.road_a, 0.25), 0.80); // asfalto piu' scuro, contrasto con la segnaletica
    env.road_b = shade(natural(env.road_b, 0.25), 0.80);
    // foschia ancorata al cielo: orizzonte e nebbia condividono la stessa tinta calda
    if env.light > 0.5 && env.sun > 0.2 {
        env.fog = mix(env.fog, env.sky_mid, 0.28);
    }
    env.fog_density *= fogm;
    env.grip = (env.grip * grip_mul).clamp(0.15, 1.0);
}

fn apply_level(env: &mut Env, lv: &Level) {
    apply_level_pal(env, &lv.data.pal, lv.data.fogm, lv.grip_mul);
}

// =====================================================================
// Collisioni arcade (giocatore <-> traffico, traffico <-> traffico)
// =====================================================================
const CAR_W: f32 = 0.34; // larghezza d'urto, in unita' di semilarghezza strada
const CAR_LEN: f32 = 240.0; // lunghezza d'urto lungo il tracciato

/// Corpo 1D+1D: `z` lungo la pista (locale), `x` laterale. Le funzioni di
/// collisione non conoscono ne' il gioco ne' il tracciato: sono testabili.
#[derive(Clone, Copy, Debug)]
struct Body {
    z: f32,
    x: f32,
    vz: f32,
    vx: f32,
    mass: f32,
    damp: f32, // perdita extra di velocita' proporzionata all'urto
    xmin: f32,
    xmax: f32,
    w: f32,   // larghezza d'urto
    len: f32, // lunghezza d'urto
}

#[derive(Clone, Copy, Debug)]
struct Impact {
    strength: f32, // 0..1
    lateral: bool,
    nx: f32, // direzione da a verso b
    nz: f32,
}

/// Sposta due coordinate di `pen` in totale lungo `s`, rispettando i limiti: se
/// uno dei due e' contro il bordo, il resto della separazione va all'altro.
fn push_pair(pa: &mut f32, pb: &mut f32, s: f32, pen: f32, wa: f32, wb: f32, ra: (f32, f32), rb: (f32, f32)) {
    let mut ta = (*pa - s * pen * wa).clamp(ra.0, ra.1);
    let mut tb = (*pb + s * pen * wb).clamp(rb.0, rb.1);
    let done = (*pa - ta) * s + (tb - *pb) * s;
    let rest = pen - done;
    if rest > 1e-6 {
        let ta2 = (ta - s * rest).clamp(ra.0, ra.1);
        let rest2 = rest - (ta - ta2) * s;
        ta = ta2;
        if rest2 > 1e-6 {
            tb = (tb + s * rest2).clamp(rb.0, rb.1);
        }
    }
    *pa = ta;
    *pb = tb;
}

fn resolve_collision(a: &mut Body, b: &mut Body) -> Option<Impact> {
    let dx = b.x - a.x;
    let dz = b.z - a.z;
    let cw = (a.w + b.w) * 0.5;
    let cl = (a.len + b.len) * 0.5;
    let ox = cw - dx.abs();
    let oz = cl - dz.abs();
    if ox <= 0.0 || oz <= 0.0 {
        return None;
    }
    let (ma, mb) = (a.mass, b.mass);
    let inv = 1.0 / ma + 1.0 / mb;
    let wa = mb / (ma + mb);
    let wb = ma / (ma + mb);
    let rel_v = (a.vz - b.vz).abs() / MAX_SPEED;
    // si separa lungo l'asse di minima penetrazione relativa
    let lateral = ox / cw < oz / cl;
    let sx = if dx.abs() > 0.01 {
        dx.signum()
    } else if b.x >= 0.0 {
        1.0
    } else {
        -1.0
    };
    let sz = if dz.abs() > 1.0 {
        dz.signum()
    } else if a.vz >= b.vz {
        1.0
    } else {
        -1.0
    };
    let free_z = (-1.0e9f32, 1.0e9f32);
    let strength;
    if lateral {
        push_pair(&mut a.x, &mut b.x, sx, ox + 0.004, wa, wb, (a.xmin, a.xmax), (b.xmin, b.xmax));
        let vrel = (b.vx - a.vx) * sx; // <0: si stanno schiacciando
        let eff = if vrel < 0.3 { (-vrel).max(0.0).max(0.35 + 0.9 * rel_v) } else { 0.0 };
        if eff > 0.0 {
            let j = 1.45 * eff / inv;
            a.vx -= sx * j / ma;
            b.vx += sx * j / mb;
            // strisciata: le velocita' longitudinali si avvicinano (momento conservato)
            let dv = b.vz - a.vz;
            let fr = (0.10 + 0.12 * eff.min(1.5)).min(0.3);
            a.vz += dv * fr * wa;
            b.vz -= dv * fr * wb;
        }
        strength = (eff / 1.6 + rel_v * 0.6).clamp(0.05, 1.0);
    } else {
        push_pair(&mut a.z, &mut b.z, sz, oz + 1.0, wa, wb, free_z, free_z);
        let vrel = (b.vz - a.vz) * sz;
        let closing = (-vrel).max(0.0);
        if closing > 0.0 {
            let j = 1.30 * closing / inv;
            a.vz -= sz * j / ma;
            b.vz += sz * j / mb;
            // urto decentrato: componente laterale che fa deviare le due auto
            let off = (dx.abs() / cw).clamp(0.0, 1.0);
            let side = (0.25 + 1.1 * off) * (closing / (MAX_SPEED * 0.4)).clamp(0.15, 1.0);
            a.vx -= sx * side * wa;
            b.vx += sx * side * wb;
        }
        strength = (closing / (MAX_SPEED * 0.45)).clamp(0.05, 1.0);
    }
    a.vz = (a.vz * (1.0 - a.damp * strength)).max(0.0);
    b.vz = (b.vz * (1.0 - b.damp * strength)).max(0.0);
    Some(Impact { strength, lateral, nx: sx, nz: sz })
}

// =====================================================================
// Stati di gioco, sfida a tempo, superfici, urti con barriere
// =====================================================================
#[derive(Clone, Copy, PartialEq, Debug)]
enum Mode {
    Menu,
    Playing,
    LevelClear,
    Failed,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum MenuItem {
    Continue,
    NewGame,
    Resume, // riprende dal livello raggiunto completando i precedenti
    Quit,
}

/// Sottotitolo del menu iniziale: il conteggio viene sempre dalla tabella livelli.
fn menu_level_label() -> String {
    format!("ARCADE RACING  -  {} LIVELLI", LEVEL_COUNT)
}

fn menu_items(has_run: bool, saved: usize) -> ([MenuItem; 4], usize) {
    if has_run {
        ([MenuItem::Continue, MenuItem::NewGame, MenuItem::Quit, MenuItem::Quit], 3)
    } else if saved > 1 {
        ([MenuItem::Resume, MenuItem::NewGame, MenuItem::Quit, MenuItem::Quit], 3)
    } else {
        ([MenuItem::NewGame, MenuItem::Quit, MenuItem::Quit, MenuItem::Quit], 2)
    }
}

const SAVE_MAGIC: &str = "JRG1";

fn save_path() -> std::path::PathBuf {
    match std::env::var_os("HOME") {
        Some(h) => std::path::PathBuf::from(h).join(".xj_racer_save"),
        None => std::path::PathBuf::from("xj_racer.sav"),
    }
}

fn save_token(n: usize) -> String {
    let n = n.clamp(1, LEVEL_COUNT) as u32;
    let payload = n.wrapping_mul(97).wrapping_add(13);
    let chk = n
        .wrapping_mul(31)
        .wrapping_add(payload)
        .wrapping_add(7)
        & 0xFFFF;
    format!("{SAVE_MAGIC}.{payload:08x}.{chk:04x}")
}

fn parse_unlocked(s: &str) -> usize {
    let s = s.trim();
    let mut parts = s.split('.');
    let (Some(magic), Some(p_hex), Some(c_hex), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return 1;
    };
    if magic != SAVE_MAGIC {
        return 1;
    }
    let Ok(payload) = u32::from_str_radix(p_hex, 16) else {
        return 1;
    };
    let Ok(chk) = u32::from_str_radix(c_hex, 16) else {
        return 1;
    };
    if payload < 13 {
        return 1;
    }
    let n = (payload - 13) / 97;
    if n < 1 || n as usize > LEVEL_COUNT {
        return 1;
    }
    if (payload - 13) % 97 != 0 {
        return 1;
    }
    let expect = n
        .wrapping_mul(31)
        .wrapping_add(payload)
        .wrapping_add(7)
        & 0xFFFF;
    if chk != expect {
        return 1;
    }
    n as usize
}

fn load_unlocked() -> usize {
    std::fs::read_to_string(save_path())
        .map(|s| parse_unlocked(&s))
        .unwrap_or(1)
}

fn save_unlocked(n: usize) {
    let _ = std::fs::write(save_path(), save_token(n));
}

/// Piano della sfida di un livello: tempo iniziale, checkpoint e bonus.
/// La velocita' media di riferimento sale con il livello: chi va piano, o perde
/// tempo tra urti e uscite di strada, finisce il tempo e deve ripetere il livello.
#[derive(Clone, Copy, Debug)]
struct Challenge {
    interval: f32, // distanza tra due checkpoint
    n_cp: usize,   // numero di checkpoint (l'ultimo e' il traguardo)
    start_time: f32,
    cp_bonus: f32,
    v_ref: f32,
}

fn challenge_plan(lv: &Level, track_len: f32) -> Challenge {
    let d = level_d(lv.n);
    // velocita' media richiesta (frazione di MAX_SPEED): cresce con il livello
    let v_ref = MAX_SPEED * (0.42 + 0.28 * d);
    // Il piano dipende sempre dalla lunghezza reale del tracciato, anche per i
    // livelli extra in fondo o caricati da debug: mai tempi nulli o negativi.
    let track_len = track_len.max(1.0);
    let goal = track_len * lv.laps.max(0.25);
    let n_cp = ((lv.laps * 4.0).ceil() as usize).max(3);
    let interval = goal / n_cp as f32;
    // tempo di una tappa guidata esattamente alla velocita' media richiesta
    let leg = interval / v_ref;
    // margine sul tempo di tappa: ampio nei livelli 1-14, molto piu' stretto dal 15 in poi
    let n = layout_id(lv.n) as f32;
    let margin = if lv.n < 15 {
        lerp(0.12, 0.04, (n - 1.0) / 13.0)
    } else {
        lerp(0.0, -0.06, (n.min((LEVEL_COUNT - 4) as f32) - 15.0) / ((LEVEL_COUNT - 4) as f32 - 15.0))
    };
    // pavimento proporzionale al tratto: evita scadenze immediate su tracciati lunghi
    let bonus = (leg * (1.0 + margin)).max(interval / MAX_SPEED * 1.05);
    // partenza da fermo: qualche secondo per prendere velocita'
    let launch = 4.5 - 2.0 * d;
    Challenge { interval, n_cp, start_time: bonus + launch, cp_bonus: bonus, v_ref }
}

/// Secondi persi per un urto di intensita' `s` (0..1) a difficolta' `d` (0..1).
fn hit_time_penalty(s: f32, d: f32) -> f32 {
    (1.3 + 3.2 * s) * (0.9 + 1.1 * d)
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Surface {
    Grass,
    Sand,
    Snow,
    Concrete,
}

impl Surface {
    /// moltiplicatore della decelerazione fuori strada
    fn drag(self) -> f32 {
        match self {
            Surface::Grass => 1.0,
            Surface::Sand => 1.5,
            Surface::Snow => 1.15,
            Surface::Concrete => 0.45,
        }
    }
    /// aderenza residua (1 = come l'asfalto)
    fn grip(self) -> f32 {
        match self {
            Surface::Grass => 0.62,
            Surface::Sand => 0.50,
            Surface::Snow => 0.45,
            Surface::Concrete => 0.85,
        }
    }
    fn dust(self) -> [f32; 3] {
        match self {
            Surface::Grass => [0.42, 0.36, 0.22],
            Surface::Sand => [0.80, 0.68, 0.46],
            Surface::Snow => [0.95, 0.97, 1.0],
            Surface::Concrete => [0.55, 0.55, 0.56],
        }
    }
}

fn surface_of(lv: &Level, snow_cover: f32) -> Surface {
    let g = lv.data.pal[3];
    let lum = (g[0] as f32 + g[1] as f32 + g[2] as f32) / 765.0;
    if is_industrial_hangar_level(lv.data) || is_brooklyn_bridge_level(lv.data) {
        Surface::Concrete
    } else if lv.data.weather == 4 || snow_cover > 0.6 || lum > 0.75 {
        Surface::Snow
    } else if lv.data.city {
        Surface::Concrete
    } else if lv.data.mount == 2 {
        Surface::Sand
    } else {
        Surface::Grass
    }
}

/// Posizione laterale massima del CENTRO auto (semilarghezze strada), su tutti i livelli.
/// L'auto a schermo e' larga w/4: la sua semilarghezza vale 0,15-0,21 semilarghezze strada,
/// quindi oltre questo valore la carrozzeria esce dalla carreggiata (muri, transenne, acqua).
const EDGE_LIMIT: f32 = 0.82;

/// Riporta `x` entro la carreggiata; se era fuori restituisce anche il lato toccato.
fn keep_on_road(x: f32) -> (f32, Option<f32>) {
    let c = x.clamp(-EDGE_LIMIT, EDGE_LIMIT);
    (c, (c != x).then(|| x.signum()))
}

/// Risposta all'urto contro una barriera. `closing` e' la velocita' laterale (unita'
/// strada/s) con cui l'auto si sta avvicinando. Se non si sta avvicinando non c'e'
/// nessun impulso: niente spinte continue ne' incollamenti al guardrail.
/// Ritorna (intensita' 0..1, velocita' di rimbalzo, frazione di velocita' persa).
fn barrier_response(closing: f32, pct: f32) -> Option<(f32, f32, f32)> {
    if closing <= 0.15 {
        return None;
    }
    let s = (closing / 2.5 + pct * 0.5).clamp(0.1, 1.0);
    let bounce = 0.6 + 1.6 * s;
    let loss = (0.14 + 0.32 * s) * (0.5 + 0.5 * pct);
    Some((s, bounce, loss))
}

/// Impulso angolare (rad/s) dato all'auto: ruota via dal punto d'urto.
fn spin_kick(nx: f32, s: f32) -> f32 {
    let dir = if nx >= 0.0 { -1.0 } else { 1.0 };
    dir * (1.2 + 3.0 * s)
}

struct Debris {
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    grav: f32,
    life: f32,
    max_life: f32,
    size: f32,
    col: [f32; 3],
}

const DEBRIS_MAX: usize = 96;

/// Cono fisico: dopo l'impatto salta, rimbalza e si deposita ai lati della strada.
#[derive(Clone, Copy)]
struct ConeProp {
    z: f32,      // posizione lungo la pista
    x: f32,      // laterale in unita' strada (-1..1 = carreggiata)
    y: f32,      // altezza (0 = a terra)
    vx: f32,
    vy: f32,
    vz: f32,
    rot: f32,    // rotazione/rollio visivo (radianti)
    vr: f32,
    settled: bool,
}

const CONE_MAX: usize = 48;

/// Parametri d'urto di un oggetto sulla strada. `solid`: respinge l'auto e resta;
/// altrimenti (coni, casse) viene abbattuto/rotto e sparisce.
struct Obs {
    half: f32,
    strength: f32,
    cap: f32, // velocita' massima subito dopo l'urto (frazione di MAX_SPEED)
    mul: f32, // perdita di velocita' moltiplicativa
    dmg: f32,
    solid: bool,
}

fn obstacle_params(k: Kind) -> Option<Obs> {
    let solid = |half: f32, strength: f32, cap: f32, dmg: f32| Obs { half, strength, cap, mul: 1.0, dmg, solid: true };
    Some(match k {
        Kind::Pole => solid(0.04, 1.0, 0.12, 1.5),
        Kind::Sign(_) | Kind::Warn(_) | Kind::Board(_) => solid(0.09, 1.0, 0.12, 1.5),
        Kind::Lighthouse => solid(0.12, 1.0, 0.12, 1.2),
        Kind::Pine(_) => solid(0.08, 1.0, 0.12, 1.5),
        Kind::Oak(_) => solid(0.10, 1.0, 0.12, 1.5),
        Kind::Bush => solid(0.09, 1.0, 0.12, 1.5),
        Kind::Rock => solid(0.12, 1.0, 0.12, 1.5),
        Kind::Barrier => solid(0.24, 0.9, 0.18, 1.3),
        Kind::Cone => Obs { half: 0.06, strength: 0.2, cap: 1.0, mul: 0.93, dmg: 0.15, solid: false },
        Kind::Crate(_) => Obs { half: 0.10, strength: 0.6, cap: 0.6, mul: 0.72, dmg: 0.8, solid: false },
        Kind::Tuft | Kind::Pebbles | Kind::Waterfall(_) | Kind::Dune(_) | Kind::Camel(_) | Kind::Windmill | Kind::Bamboo(_) => return None,
    })
}

/// Aderenza e trascinamento per tipo di chiazza (1 olio, 2 fango, 3 ghiaccio, 4 pozza, 5 sabbia).
fn slick_params(kind: u8) -> (f32, f32) {
    match kind {
        1 => (0.45, 0.0),
        2 => (0.60, 0.5),
        3 => (0.25, 0.0),
        4 => (0.42, 0.28),
        5 => (0.60, 0.6),
        _ => (1.0, 0.0),
    }
}

fn slick_name(kind: u8) -> &'static str {
    match kind {
        1 => "CHIAZZA D'OLIO",
        2 => "FANGO",
        3 => "GHIACCIO",
        4 => "AQUAPLANING",
        _ => "SABBIA SULLA STRADA",
    }
}

/// Dentro la galleria la luce esterna sparisce: meno sole, pioggia, neve, vento,
/// lampi; fari accesi. `t` = 0 fuori, 1 dentro (transizione morbida).
fn tunnel_env(base: &Env, t: f32) -> Env {
    let mut e = *base;
    let k = 1.0 - t;
    e.light = base.light * (1.0 - 0.55 * t);
    e.lights = base.lights.max(0.8 * t);
    e.rain *= k;
    e.hail *= k;
    e.snowfall *= k;
    e.wind *= 1.0 - 0.9 * t;
    e.sun *= k;
    e.stars *= k;
    e.cloud_a *= k;
    e.storm *= k;
    e
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum VClass {
    Compact,
    Sedan,
    Sport,
    Van,
    Truck,
}

/// Sagoma, prestazioni e carattere di ogni classe di veicolo del traffico.
#[derive(Clone, Copy)]
struct VSpec {
    w: f32,    // larghezza relativa
    h: f32,    // altezza relativa
    v_lo: f32, // velocita' di crociera (frazione di MAX_SPEED)
    v_hi: f32,
    aggr: f32, // voglia di sorpassare (0..1)
    mass: f32,
    len: f32, // lunghezza d'urto
}

fn vspec(c: VClass) -> VSpec {
    match c {
        VClass::Compact => VSpec { w: 0.86, h: 0.88, v_lo: 0.40, v_hi: 0.55, aggr: 0.3, mass: 0.8, len: 200.0 },
        VClass::Sedan => VSpec { w: 1.0, h: 1.0, v_lo: 0.36, v_hi: 0.52, aggr: 0.5, mass: 1.0, len: 240.0 },
        VClass::Sport => VSpec { w: 1.04, h: 0.90, v_lo: 0.58, v_hi: 0.78, aggr: 0.95, mass: 0.95, len: 230.0 },
        VClass::Van => VSpec { w: 1.10, h: 1.28, v_lo: 0.28, v_hi: 0.40, aggr: 0.15, mass: 1.8, len: 300.0 },
        VClass::Truck => VSpec { w: 1.24, h: 1.75, v_lo: 0.20, v_hi: 0.30, aggr: 0.0, mass: 3.5, len: 380.0 },
    }
}

/// Un modello per ogni riga: classe + vernice. Le classi sono contigue.
const VARIANTS: [(VClass, [f32; 3]); 17] = [
    (VClass::Compact, [214.0, 98.0, 28.0]),
    (VClass::Compact, [236.0, 236.0, 232.0]),
    (VClass::Compact, [44.0, 130.0, 176.0]),
    (VClass::Compact, [112.0, 162.0, 48.0]),
    (VClass::Sedan, [34.0, 78.0, 142.0]),
    (VClass::Sedan, [186.0, 188.0, 192.0]),
    (VClass::Sedan, [28.0, 92.0, 60.0]),
    (VClass::Sedan, [24.0, 24.0, 28.0]),
    (VClass::Sedan, [208.0, 172.0, 48.0]),
    (VClass::Sport, [244.0, 208.0, 24.0]),
    (VClass::Sport, [236.0, 236.0, 240.0]),
    (VClass::Sport, [88.0, 36.0, 128.0]),
    (VClass::Van, [226.0, 226.0, 222.0]),
    (VClass::Van, [38.0, 70.0, 132.0]),
    (VClass::Van, [120.0, 124.0, 130.0]),
    (VClass::Truck, [212.0, 212.0, 208.0]),
    (VClass::Truck, [44.0, 96.0, 70.0]),
];

fn class_range(c: VClass) -> (usize, usize) {
    match c {
        VClass::Compact => (0, 4),
        VClass::Sedan => (4, 9),
        VClass::Sport => (9, 12),
        VClass::Van => (12, 15),
        VClass::Truck => (15, 17),
    }
}

/// Sceglie un modello: `behind` = auto che arrivano da dietro per sorpassare
/// (niente camion, rari i furgoni).
fn pick_variant(rng: &mut u32, behind: bool) -> usize {
    let r = rnd(rng);
    let cls = if behind {
        if r < 0.25 {
            VClass::Compact
        } else if r < 0.55 {
            VClass::Sedan
        } else if r < 0.90 {
            VClass::Sport
        } else {
            VClass::Van
        }
    } else if r < 0.24 {
        VClass::Compact
    } else if r < 0.54 {
        VClass::Sedan
    } else if r < 0.68 {
        VClass::Sport
    } else if r < 0.86 {
        VClass::Van
    } else {
        VClass::Truck
    };
    let (a, b) = class_range(cls);
    a + ((rnd(rng) * (b - a) as f32) as usize).min(b - a - 1)
}

fn cruise_speed(kind: usize, rng: &mut u32, lv: &Level) -> f32 {
    let sp = vspec(VARIANTS[kind].0);
    MAX_SPEED * (sp.v_lo + rnd(rng) * (sp.v_hi - sp.v_lo)) * lv.traffic_speed
}

const TRACK_SECTIONS: [(usize, usize, usize, f32, f32); 11] = [
    (25, 50, 25, 3.0, 20.0),
    (15, 30, 15, 0.0, 40.0),
    (25, 40, 25, -4.0, -20.0),
    (20, 40, 20, 0.0, -40.0),
    (25, 50, 25, 5.0, 0.0),
    (20, 20, 20, 0.0, 30.0),
    (15, 25, 15, -2.5, 15.0),
    (25, 60, 25, -5.0, -45.0),
    (25, 50, 25, 4.0, 20.0),
    (20, 30, 20, 0.0, 0.0),
    (20, 40, 20, -3.0, 0.0),
];

// =====================================================================
// Pista
// =====================================================================
#[derive(Clone, Copy)]
enum Kind {
    Pole,
    Sign(bool),
    Pine(u8),
    Oak(u8),
    Bush,
    Rock,
    Tuft,
    Pebbles,
    Cone,
    Barrier,
    Crate(u8),
    Warn(u8),
    Lighthouse,
    Board(u8), // 0 ponte, 1 galleria, 2 curva, 3 costa/uscita
    Waterfall(u8),
    Dune(u8),   // 0/1 variante del profilo sabbioso
    Camel(u8),  // variante/phase della camminata
    Windmill,   // pale eoliche lontane che ruotano lentamente
    Bamboo(u8), // variante di altezza/forma del ciuffo di bambù
}

#[derive(Clone, Copy)]
struct Sprite {
    kind: Kind,
    offset: f32,
    scale: f32,
}

/// Chiazza scivolosa sul fondo: 1 olio, 2 fango, 3 ghiaccio, 4 pozzanghera, 5 sabbia.
#[derive(Clone, Copy)]
struct Slick {
    kind: u8,
    c: f32,    // centro laterale (unita' strada)
    half: f32, // semilarghezza
}

const NO_SLICK: Slick = Slick { kind: 0, c: 0.0, half: 0.0 };

struct Seg {
    y1: f32,
    y2: f32,
    curve: f32,
    rail: i8, // -1/+1 un lato, 2 entrambi (ponti e gallerie)
    feat: u8, // 0 nulla, 1 ponte, 2 galleria
    block: i8, // corsia occupata da un ostacolo: -1 sinistra, 1 destra, 2 entrambe
    slick: Slick,
    sprites: Vec<Sprite>,
}

struct Builder {
    segs: Vec<Seg>,
    last_y: f32,
}

impl Builder {
    fn add_segment(&mut self, curve: f32, y: f32) {
        let y1 = self.last_y;
        self.segs.push(Seg { y1, y2: y, curve, rail: 0, feat: 0, block: 0, slick: NO_SLICK, sprites: Vec::new() });
        self.last_y = y;
    }

    fn add_road(&mut self, enter: usize, hold: usize, leave: usize, curve: f32, hill: f32) {
        let enter = enter * LEN_MUL;
        let hold = hold * LEN_MUL;
        let leave = leave * LEN_MUL;
        let start_y = self.last_y;
        let end_y = start_y + hill * SEG_LEN;
        let total = (enter + hold + leave) as f32;
        for n in 0..enter {
            let c = ease_in(0.0, curve, n as f32 / enter as f32);
            let y = ease_in_out(start_y, end_y, n as f32 / total);
            self.add_segment(c, y);
        }
        for n in 0..hold {
            let y = ease_in_out(start_y, end_y, (enter + n) as f32 / total);
            self.add_segment(curve, y);
        }
        for n in 0..leave {
            let c = ease_in_out(curve, 0.0, n as f32 / leave as f32);
            let y = ease_in_out(start_y, end_y, (enter + hold + n) as f32 / total);
            self.add_segment(c, y);
        }
    }

    fn feat_free(&self, a: usize, b: usize, margin: usize, max_c: f32) -> bool {
        let n = self.segs.len();
        let lo = a.saturating_sub(margin);
        let hi = (b + margin).min(n);
        self.segs[lo..hi].iter().all(|s| s.feat == 0) && self.segs[a..b].iter().all(|s| s.curve.abs() <= max_c)
    }

    /// Cerca una finestra libera (rettilineo o quasi) per ponte/galleria, riducendo
    /// la lunghezza se serve. Ritorna la lunghezza effettivamente piazzata.
    fn place_feature(&mut self, feat: u8, len: usize, min_len: usize, max_c: f32, seed: &mut u32) -> usize {
        let n = self.segs.len();
        let mut len = len;
        loop {
            let span = n.saturating_sub(300 + len + 160);
            if span > 0 {
                for _ in 0..90 {
                    let a = 300 + (rnd(seed) * span as f32) as usize;
                    if self.feat_free(a, a + len, 60, max_c) {
                        for i in a..a + len {
                            self.segs[i].feat = feat;
                        }
                        return len;
                    }
                }
            }
            if len * 4 / 5 < min_len {
                return 0;
            }
            len = len * 4 / 5;
        }
    }

    /// Gallerie (corte e lunghe) e ponti, variati da livello a livello.
    fn place_features(&mut self, lv: &Level) {
        let mut seed: u32 = (layout_id(lv.n) as u32).wrapping_mul(0x85EB_CA6B) ^ 0xA5A5_1234;
        if seed == 0 {
            seed = 1;
        }
        if is_dense_wood_level(lv.data) || is_walled_dirt(lv.data) {
            return; // bosco continuo / borgo: niente ponti ne' gallerie
        }
        let n = layout_id(lv.n);
        if n % 4 == 0 || n >= 25 {
            self.place_feature(2, 190, 120, 1.6, &mut seed); // galleria lunga
        }
        if n % 2 == 0 {
            self.place_feature(1, 110, 70, 1.6, &mut seed);
        }
        if n % 6 == 0 || n >= 28 {
            self.place_feature(1, 90, 60, 1.6, &mut seed); // ponti/costa piu' frequenti nei livelli finali
        }
        if n % 3 == 0 || n % 5 == 2 || n >= 25 {
            self.place_feature(2, 60, 40, 1.2, &mut seed); // galleria corta
        }
        if (n % 5 == 2 && n % 3 != 0 && n > 10) || n >= 27 {
            self.place_feature(2, 54, 40, 1.2, &mut seed);
        }
        self.place_coast_marks();
    }

    /// Segnaletica leggibile e fari costieri vicino a ponti/uscite e tratti panoramici.
    fn place_coast_marks(&mut self) {
        let n = self.segs.len();
        let mut i = 0usize;
        while i < n {
            let feat = self.segs[i].feat;
            if feat == 0 {
                i += 1;
                continue;
            }
            let start = i;
            while i < n && self.segs[i].feat == feat {
                i += 1;
            }
            let end = i;
            let len = end - start;
            let side = if (start / 37) % 2 == 0 { -1.0f32 } else { 1.0f32 };
            let board_kind = if feat == 1 { 0u8 } else { 1u8 };
            // cartello di preavviso prima dell'ingresso (solo se lo spazio e' libero)
            if start > 40 {
                let a = start - 28;
                let free = (a.saturating_sub(6)..start).all(|j| self.segs[j].feat == 0 && furniture_count(&self.segs[j].sprites) < 7);
                if free {
                    self.segs[a].sprites.push(Sprite { kind: Kind::Board(board_kind), offset: side * 1.75, scale: 1.0 });
                }
            }
            // uscita ponte: richiamo costa/terraferma e faro visibile (non sul ponte)
            if feat == 1 && end + 6 < n {
                let a = end + 4;
                let free = (end..(end + 12).min(n)).all(|j| self.segs[j].feat == 0);
                if free && furniture_count(&self.segs[a].sprites) < 8 {
                    self.segs[a].sprites.push(Sprite { kind: Kind::Board(3), offset: -side * 1.75, scale: 1.0 });
                    let coast_side = side;
                    let off = coast_side * (2.4 + ((start % 3) as f32) * 0.25);
                    self.segs[(a + 10).min(n - 1)].sprites.push(Sprite { kind: Kind::Lighthouse, offset: off, scale: 1.15 });
                    // seconda/terza sagoma a distanza media per profondita' (resta leggibile)
                    if len > 80 && a + 26 < n {
                        self.segs[a + 26].sprites.push(Sprite { kind: Kind::Lighthouse, offset: coast_side * (3.6), scale: 0.95 });
                    }
                    if a + 44 < n {
                        self.segs[a + 44].sprites.push(Sprite { kind: Kind::Lighthouse, offset: -coast_side * (3.1), scale: 0.88 });
                    }
                    // punti costieri ben visibili: rocce/scogliere e cespugli a riva
                    let shore = [(a + 2, coast_side * 2.0, 0.70), (a + 18, coast_side * 2.7, 0.92), (a + 34, coast_side * 4.1, 1.08)];
                    for (j, off2, sc) in shore {
                        if j < n && self.segs[j].feat == 0 && furniture_count(&self.segs[j].sprites) < 8 {
                            self.segs[j].sprites.push(Sprite { kind: Kind::Rock, offset: off2, scale: sc });
                            if j + 6 < n && self.segs[j + 6].feat == 0 {
                                self.segs[j + 6].sprites.push(Sprite { kind: Kind::Bush, offset: off2 * 0.92, scale: 0.95 });
                            }
                        }
                    }
                }
            }
        }
        // cartelli di curva leggibili nei tratti guida (non in galleria/ponte), distanziati
        let mut last_curve_sign: isize = -999;
        for i in 80..n.saturating_sub(80) {
            let s = &self.segs[i];
            if s.feat != 0 || furniture_count(&s.sprites) > 7 {
                continue;
            }
            let c = s.curve;
            if c.abs() < 2.4 {
                continue;
            }
            if (i as isize - last_curve_sign) < 120 {
                continue;
            }
            // evita di piazzare sopra hazard/cartelli ravvicinati
            let crowded = (i.saturating_sub(8)..(i + 8).min(n)).any(|j| self.segs[j].sprites.iter().any(|sp| matches!(sp.kind, Kind::Warn(_) | Kind::Board(_))));
            if crowded {
                continue;
            }
            let side = if c > 0.0 { -1.0 } else { 1.0 };
            self.segs[i].sprites.push(Sprite { kind: Kind::Board(2), offset: side * 1.72, scale: 1.0 });
            last_curve_sign = i as isize;
        }
    }

    fn put(&mut self, i: usize, kind: Kind, offset: f32, scale: f32) {
        if i >= self.segs.len() {
            return;
        }
        self.segs[i].sprites.push(Sprite { kind, offset, scale });
        if matches!(kind, Kind::Cone | Kind::Barrier | Kind::Crate(_) | Kind::Rock) && offset.abs() < 0.95 {
            let side: i8 = if offset < 0.0 { -1 } else { 1 };
            let b = self.segs[i].block;
            self.segs[i].block = if b == 0 || b == side { side } else { 2 };
        }
    }

    fn slick(&mut self, s: usize, len: usize, sl: Slick) {
        for i in s..(s + len).min(self.segs.len()) {
            self.segs[i].slick = sl;
        }
    }

    /// Ostacoli e fondi scivolosi coerenti con il panorama, sempre preceduti da un
    /// cartello (o ben visibili) e con densita' crescente al salire dei livelli.
    fn place_hazards(&mut self, lv: &Level) {
        let n = self.segs.len();
        let d = level_d(lv.n);
        let mut seed: u32 = (layout_id(lv.n) as u32).wrapping_mul(0xC2B2_AE35) ^ 0x1B87_3593;
        if seed == 0 {
            seed = 1;
        }
        let pool = hazard_pool(lv);
        let events = (2.0 + 10.0 * d).round() as usize;
        let slot = ((n.saturating_sub(520)) / events.max(1)).max(90);
        for k in 0..events {
            let s = 280 + k * slot + (rnd(&mut seed) * slot as f32 * 0.35) as usize;
            if s + 60 >= n {
                break;
            }
            let free = (s.saturating_sub(30)..(s + 60).min(n)).all(|i| self.segs[i].feat == 0);
            if !free {
                continue;
            }
            let mut code = pool[(rnd(&mut seed) * pool.len() as f32) as usize % pool.len()];
            if code == 9 && d < 0.45 {
                code = 3;
            }
            if code == 1 && is_lake_bridge_level(lv.data) {
                code = 3; // niente caduta massi sul ponte/lago
            }
            let side = if rnd(&mut seed) < 0.5 { -1.0f32 } else { 1.0 };
            match code {
                0 => {
                    // cassa o pila di gomme in corsia (+ un secondo ostacolo nei livelli alti)
                    self.put(s, Kind::Crate((rnd(&mut seed) * 2.0) as u8 % 2), side * (0.40 + rnd(&mut seed) * 0.12), 1.0);
                    if d > 0.5 {
                        self.put(s + 7, Kind::Crate(0), -side * 0.45, 1.0);
                    }
                }
                1 => {
                    // masso sulla carreggiata, annunciato da "caduta massi"
                    self.put(s - 24, Kind::Warn(2), side * 1.6, 1.0);
                    self.put(s, Kind::Rock, side * 0.45, 0.55);
                }
                2 => self.ev_taper(s, side),
                3 => self.ev_work(s, side, d),
                9 => self.ev_chicane(s, side, d),
                c => {
                    let kind = match c {
                        4 => 1u8,
                        5 => 2,
                        6 => 3,
                        7 => 4,
                        _ => 5,
                    };
                    let puddle = kind == 4;
                    let len = if puddle { 14 + (rnd(&mut seed) * 10.0) as usize } else { 12 + (rnd(&mut seed) * 7.0) as usize };
                    let full = (d > 0.5 && rnd(&mut seed) < 0.5) || (puddle && rnd(&mut seed) < 0.65);
                    let half = if puddle { if full { 0.98 } else { 0.55 } } else { if full { 0.95 } else { 0.42 } };
                    let sl = if full { Slick { kind, c: 0.0, half } } else { Slick { kind, c: side * (if puddle { 0.35 } else { 0.45 }), half } };
                    self.put(s - 22, Kind::Warn(1), side * 1.6, 1.0);
                    self.slick(s, len, sl);
                    // Livello 31: pozzanghere "a specchio" aggiuntive attorno a quella principale.
                    if puddle && lv.n == 31 && s + len + 20 < n {
                        let sl2 = Slick { kind: 4, c: -side * 0.30, half: 0.46 };
                        self.slick(s + len / 2 + 8, 10 + (rnd(&mut seed) * 6.0) as usize, sl2);
                    }
                }
            }
        }
    }

    /// Coni che stringono la corsia verso il centro.
    fn ev_taper(&mut self, s: usize, side: f32) {
        for k in 0..5 {
            // piu' verso il centro strada (ben visibili in traiettoria)
            self.put(s + k * 2, Kind::Cone, side * (0.78 - 0.10 * k as f32), 1.0);
        }
        for k in 0..5 {
            self.put(s + 10 + k * 2, Kind::Cone, side * 0.30, 1.0);
        }
    }

    /// Cantiere: cartello, imbuto di coni, barriera e coni lungo la corsia chiusa.
    fn ev_work(&mut self, s: usize, side: f32, d: f32) {
        self.put(s - 24, Kind::Warn(0), side * 1.6, 1.0);
        for k in 0..5 {
            // imbuto piu' centrale, cosi' si legge bene prima del cantiere
            self.put(s + k * 2, Kind::Cone, side * (0.80 - 0.11 * k as f32), 1.0);
        }
        self.put(s + 12, Kind::Barrier, side * 0.50, 1.0);
        for k in 0..4 {
            // fila in corsia (non sul bordo estremo)
            self.put(s + 12 + k * 3, Kind::Cone, side * 0.22, 1.0);
        }
        self.put(s + 26, Kind::Barrier, side * 0.50, 1.0);
        for k in 0..4 {
            self.put(s + 28 + k * 2, Kind::Cone, side * (0.30 + 0.12 * k as f32), 1.0);
        }
        if d > 0.7 {
            self.put(s + 38, Kind::Crate(0), -side * 0.45, 1.0);
        }
    }

    /// Restringimento alternato: barriere a destra e a sinistra, da slalomare.
    fn ev_chicane(&mut self, s: usize, side: f32, d: f32) {
        self.put(s - 24, Kind::Warn(0), side * 1.6, 1.0);
        let n_bar = if d > 0.75 { 3 } else { 2 };
        for b in 0..n_bar {
            let sd = if b % 2 == 0 { side } else { -side };
            let at = s + b * 14;
            // coni piu' in vista sulla traiettoria
            self.put(at, Kind::Cone, sd * 0.78, 1.0);
            self.put(at + 2, Kind::Cone, sd * 0.52, 1.0);
            self.put(at + 4, Kind::Barrier, sd * 0.50, 1.0);
        }
        // uscita: corridoio stretto di coni
        let out = s + n_bar * 14;
        for k in 0..4 {
            self.put(out + k * 2, Kind::Cone, side * 0.28, 1.0);
            self.put(out + k * 2, Kind::Cone, -side * 0.28, 1.0);
        }
    }

    /// Piccole variazioni di scala/offset contro l'effetto clone. L'offset si
    /// sposta solo verso l'esterno; ponti e gallerie restano invariati.
    fn vary_scenery(&mut self) {
        for (i, seg) in self.segs.iter_mut().enumerate() {
            if seg.feat != 0 {
                continue;
            }
            for (k, sp) in seg.sprites.iter_mut().enumerate() {
                if matches!(sp.kind, Kind::Pine(_) | Kind::Oak(_) | Kind::Bush | Kind::Rock | Kind::Bamboo(_)) && sp.offset.abs() >= 1.2 {
                    sp.scale *= 0.92 + 0.16 * hash2(i as u32, k as u32 + 31);
                    sp.offset *= 1.0 + 0.07 * hash2(i as u32, k as u32 + 57);
                }
            }
        }
    }

    fn decorate(&mut self, lv: &Level) {
        let d = lv.data;
        let mut seed: u32 = 2463534242u32 ^ (layout_id(lv.n) as u32).wrapping_mul(0x9E37_79B1);
        if seed == 0 {
            seed = 1;
        }
        let n = self.segs.len();
        let gorge = d.name == "Gola delle cascate";
        for i in 0..n {
            let c = self.segs[i].curve;
            if self.segs[i].feat != 0 {
                self.segs[i].rail = 2;
            } else if c.abs() >= 2.2 {
                self.segs[i].rail = if c > 0.0 { -1 } else { 1 };
            } else if gorge {
                // gola stretta: guardrail su entrambi i lati
                self.segs[i].rail = 2;
            }
            if (is_ridge_level(d) || is_tree_tunnel_level(d) || is_volcano_level(d) || is_canyon_level(d) || is_coastal_level(d) || is_misty_forest_level(d) || is_rocky_pass_level(d) || is_high_peaks_level(d) || is_snowy_peaks_level(d) || is_salt_flat_level(d) || is_lake_bridge_level(d) || is_roman_aqueduct_level(d) || is_night_aurora_desert_level(d) || is_tuscan_dawn_vineyards_level(d) || is_red_sands_mines_level(d) || is_bamboo_forest_level(d) || is_brooklyn_bridge_level(d) || is_dense_wood_level(d) || is_village_level(d))
                && (self.segs[i].feat == 0 || is_brooklyn_bridge_level(d))
            {
                self.segs[i].rail = 0; // sentiero naturale: nessun guardrail
            }
            if is_valley_level(d) || is_rally_level(d) {
                self.segs[i].rail = 2; // muretti/staccionate veri su entrambi i lati: urto e rimbalzo
            }
            if is_windmill_plateau_level(d) && self.segs[i].feat == 0 {
                self.segs[i].rail = 0; // altopiano: sentiero stretto senza cordoli
            }
        }
        for i in 0..n {
            let c = self.segs[i].curve;
            match self.segs[i].feat {
                2 => continue, // in galleria niente scenografia
                1 => {
                    // ponte: solo lampioni sul bordo dell'impalcato (non sul Ponte di Brooklyn)
                    if !is_brooklyn_bridge_level(d) && i % 6 == 0 {
                        let side = if (i / 6) % 2 == 0 { -1.0 } else { 1.0 };
                        self.segs[i].sprites.push(Sprite { kind: Kind::Pole, offset: side * 1.12, scale: 1.0 });
                    }
                    continue;
                }
                _ => {}
            }
            let mut add: Vec<Sprite> = Vec::new();
            if is_tropical_coast_level(d) {
                // solo cespugli a sinistra: il lato destro resta aperto sul mare
                if i % 7 == 2 {
                    add.push(Sprite { kind: Kind::Bush, offset: -(1.6 + rnd(&mut seed) * 0.9), scale: 0.60 + rnd(&mut seed) * 0.40 });
                }
                self.segs[i].sprites = add;
                continue;
            }
            if is_ocean_level(d) {
                // guardrail solo lato mare; querce lato mare, cespugli ai piedi della parete
                self.segs[i].rail = -1;
                if i % 23 == 5 || i % 23 == 7 {
                    let off = 1.75 + rnd(&mut seed) * 0.45;
                    add.push(Sprite { kind: Kind::Oak((i % 4) as u8), offset: -off, scale: 0.80 + rnd(&mut seed) * 0.35 });
                }
                if i % 8 == 3 {
                    add.push(Sprite { kind: Kind::Bush, offset: 1.48 + rnd(&mut seed) * 0.15, scale: 0.55 + rnd(&mut seed) * 0.35 });
                }
                if i % 26 == 0 {
                    add.push(Sprite { kind: Kind::Pole, offset: 1.38, scale: 1.45 });
                }
                if i % 90 < 18 && i % 3 == 0 {
                    add.push(Sprite { kind: Kind::Cone, offset: 1.20, scale: 1.0 });
                }
                self.segs[i].sprites = add;
                continue;
            }
            if is_ridge_level(d) {
                // Passo alpino sterrato: sentiero di montagna, senza guardrail/pali, rocce basse e pini radi.
                for &side in [-1.0f32, 1.0].iter() {
                    if i % 7 == 0 && rnd(&mut seed) < 0.72 {
                        let off = 1.62 + rnd(&mut seed) * 1.25;
                        add.push(Sprite { kind: Kind::Pine(((i / 7) % 4) as u8), offset: side * off, scale: 0.74 + rnd(&mut seed) * 0.38 });
                    } else if i % 5 == 0 && rnd(&mut seed) < 0.55 {
                        let off = 1.40 + rnd(&mut seed) * 0.95;
                        add.push(Sprite { kind: Kind::Rock, offset: side * off, scale: 0.52 + rnd(&mut seed) * 0.38 });
                    }
                    if i % 4 == 0 && rnd(&mut seed) < 0.55 {
                        let off = 1.18 + rnd(&mut seed) * 0.65;
                        add.push(Sprite { kind: Kind::Tuft, offset: side * off, scale: 0.78 + rnd(&mut seed) * 0.35 });
                    }
                    // fila di cespugli bassi vicina al ciglio per dare velocita'
                    if i % 3 == 0 && rnd(&mut seed) < 0.45 {
                        let off = 1.10 + rnd(&mut seed) * 0.35;
                        add.push(Sprite { kind: Kind::Bush, offset: side * off, scale: 0.55 + rnd(&mut seed) * 0.35 });
                    }
                }
                self.segs[i].sprites = add;
                continue;
            }
            if is_tree_tunnel_level(d) {
                // Galleria di alberi: sentiero stretto senza guardrail, alberi alti e vegetazione fitta ai lati.
                let dense = ((i as f32 * 0.13).sin() * 0.5 + 0.5) * 0.7 + ((i as f32 * 0.031 + 0.8).cos() * 0.5 + 0.5) * 0.3;
                for &side in [-1.0f32, 1.0].iter() {
                    // Nei tratti più fitti gli alberi più alti/chiome si avvicinano leggermente al centro,
                    // ma restano ben fuori dalla carreggiata (bordo pista = 1.0, margine sicurezza ampio).
                    let off = (1.54 - dense * 0.12) + rnd(&mut seed) * 0.26;
                    let var = ((i / 2 + (side > 0.0) as usize) % 4) as u8; // Pine/Oak hanno varianti 0..3
                    let sc = 1.10 + rnd(&mut seed) * 0.34 + dense * 0.08;
                    let kind = if rnd(&mut seed) < d.pines { Kind::Pine(var) } else { Kind::Oak(var) };
                    add.push(Sprite { kind, offset: side * off, scale: sc });

                    // seconda fila quasi sempre presente per infittire il tunnel
                    if i % 2 == 0 || rnd(&mut seed) < 0.35 {
                        let off2 = 2.05 + rnd(&mut seed) * 1.25;
                        let var2 = ((i / 3 + 1 + (side > 0.0) as usize) % 4) as u8;
                        let sc2 = 0.98 + rnd(&mut seed) * 0.48;
                        let kind2 = if rnd(&mut seed) < d.pines * 0.8 { Kind::Pine(var2) } else { Kind::Oak(var2) };
                        add.push(Sprite { kind: kind2, offset: side * off2, scale: sc2 });
                    }
                    if i % 2 == 0 {
                        add.push(Sprite { kind: Kind::Bush, offset: side * (1.16 + rnd(&mut seed) * 0.32), scale: 1.0 + rnd(&mut seed) * 0.50 });
                    }
                    // ciuffi/cespugli bassi al ciglio: piu' frequenti per senso di velocita'
                    if i % 2 == 1 || rnd(&mut seed) < 0.30 {
                        add.push(Sprite { kind: Kind::Tuft, offset: side * (1.08 + rnd(&mut seed) * 0.18), scale: 0.95 + rnd(&mut seed) * 0.55 });
                    }
                    if i % 3 == 0 {
                        add.push(Sprite { kind: Kind::Bush, offset: side * (1.32 + rnd(&mut seed) * 0.40), scale: 0.75 + rnd(&mut seed) * 0.40 });
                    }
                }
                self.segs[i].sprites = add;
                continue;
            }
            if is_windmill_plateau_level(d) {
                // Altopiano dei mulini a vento: prati giallastri aperti, sentiero stretto senza cordoli.
                // Sei mulini ben visibili (offset >= 9, quindi lontani dalla carreggiata).
                for &side in [-1.0f32, 1.0].iter() {
                    if i % 34 == 0 {
                        add.push(Sprite { kind: Kind::Windmill, offset: side * (9.0 + rnd(&mut seed) * 2.5), scale: 1.5 + rnd(&mut seed) * 0.5 });
                    }
                    if i % 12 == 3 {
                        add.push(Sprite { kind: Kind::Tuft, offset: side * (1.45 + rnd(&mut seed) * 0.45), scale: 0.65 + rnd(&mut seed) * 0.45 });
                    }
                }
                self.segs[i].sprites = add;
                continue;
            }
            if is_night_aurora_desert_level(d) {
                // Deserto notturno: rocce scure e dune basse ben fuori dalla carreggiata (varianti Dune 0..3 valide)
                for &side in [-1.0f32, 1.0].iter() {
                    if i % 11 == 4 {
                        add.push(Sprite { kind: Kind::Rock, offset: side * (3.40 + rnd(&mut seed) * 1.60), scale: 0.50 + rnd(&mut seed) * 0.60 });
                    }
                    if i % 40 == 17 {
                        let v = (((i / 40) + (side > 0.0) as usize) % 4) as u8;
                        add.push(Sprite { kind: Kind::Dune(v), offset: side * (6.00 + rnd(&mut seed) * 1.50), scale: 1.30 + rnd(&mut seed) * 0.50 });
                    }
                }
                self.segs[i].sprites = add;
                continue;
            }
            if is_industrial_hangar_level(d) {
                // Scalo merci: pali bianco-rossi solo ai varchi del capannone (ogni 30 segmenti).
                if i % 30 == 20 {
                    add.push(Sprite { kind: Kind::Pole, offset: 1.62 + rnd(&mut seed) * 0.08, scale: 1.50 + rnd(&mut seed) * 0.15 });
                }
                self.segs[i].sprites = add;
                continue;
            }
            if is_red_sands_mines_level(d) {
                // Sabbie rosse: solo qualche sasso rossastro lontano (sprite esistente); rocce e tralicci sono procedurali in draw_world
                for &side in [-1.0f32, 1.0].iter() {
                    if i % 17 == 6 {
                        add.push(Sprite { kind: Kind::Rock, offset: side * (6.50 + rnd(&mut seed) * 2.00), scale: 0.50 + rnd(&mut seed) * 0.40 });
                    }
                }
                self.segs[i].sprites = add;
                continue;
            }
            if is_tuscan_dawn_vineyards_level(d) {
                // Vigneti toscani: filari e cipressi sono procedurali in draw_world; qui solo qualche sasso lontano
                for &side in [-1.0f32, 1.0].iter() {
                    if i % 29 == 9 {
                        add.push(Sprite { kind: Kind::Rock, offset: side * (7.00 + rnd(&mut seed) * 1.50), scale: 0.40 + rnd(&mut seed) * 0.30 });
                    }
                }
                self.segs[i].sprites = add;
                continue;
            }
            if is_roman_aqueduct_level(d) {
                // Rovine / Acquedotto romano: solo frammenti di pietra (sprite). Cipressi e acquedotto
                // sono disegnati proceduralmente in draw_world per forma/archi corretti e nessun indice sprite extra.
                for &side in [-1.0f32, 1.0].iter() {
                    if i % 13 == 5 {
                        add.push(Sprite { kind: Kind::Rock, offset: side * (3.20 + rnd(&mut seed) * 0.80), scale: 0.45 + rnd(&mut seed) * 0.35 });
                    }
                    if i % 26 == 11 {
                        add.push(Sprite { kind: Kind::Rock, offset: side * (6.20 + rnd(&mut seed) * 1.20), scale: 1.40 + rnd(&mut seed) * 0.50 });
                    }
                }
                self.segs[i].sprites = add;
                continue;
            }
            if is_volcano_level(d) {
                // Sentiero del vulcano: carreggiata stretta, nessun guardrail/palo,
                // massi vulcanici fuori dal ciglio e cenere sparsa; ogni tanto un
                // grande cumulo di cenere (Dune, varianti 0..3) profila il vulcano
                // in lontananza.
                for &side in [-1.0f32, 1.0].iter() {
                    if i % 5 == 0 && rnd(&mut seed) < 0.65 {
                        let off = 1.60 + rnd(&mut seed) * 1.20;
                        add.push(Sprite { kind: Kind::Rock, offset: side * off, scale: 0.55 + rnd(&mut seed) * 0.55 });
                    }
                    if i % 9 == 0 && rnd(&mut seed) < 0.50 {
                        let off = 2.60 + rnd(&mut seed) * 1.80;
                        add.push(Sprite { kind: Kind::Rock, offset: side * off, scale: 1.10 + rnd(&mut seed) * 0.90 });
                    }
                    if i % 7 == 3 {
                        let off = 1.30 + rnd(&mut seed) * 0.35;
                        add.push(Sprite { kind: Kind::Pebbles, offset: side * off, scale: 0.85 + rnd(&mut seed) * 0.45 });
                    }
                    if i % 64 == 0 {
                        let v = (((i / 64) + (side > 0.0) as usize) % 4) as u8; // Dune: 0..3
                        add.push(Sprite { kind: Kind::Dune(v), offset: side * (5.6 + rnd(&mut seed) * 1.2), scale: 1.5 + rnd(&mut seed) * 0.5 });
                    }
                }
                self.segs[i].sprites = add;
                continue;
            }
            if is_misty_forest_level(d) {
                // Foresta nebbiosa: sentiero stretto; alberi e rocce ben fuori dalla carreggiata.
                for &side in [-1.0f32, 1.0].iter() {
                    let var = ((i / 2 + (side > 0.0) as usize) % 4) as u8; // Pine/Oak: varianti 0..3
                    let kind = if rnd(&mut seed) < d.pines { Kind::Pine(var) } else { Kind::Oak(var) };
                    add.push(Sprite { kind, offset: side * (1.90 + rnd(&mut seed) * 0.60), scale: 1.10 + rnd(&mut seed) * 0.35 });
                    if i % 2 == 1 {
                        add.push(Sprite { kind: Kind::Pine(((i / 3) % 4) as u8), offset: side * (3.00 + rnd(&mut seed) * 1.60), scale: 1.20 + rnd(&mut seed) * 0.40 });
                    }
                    if i % 4 == 1 {
                        add.push(Sprite { kind: Kind::Bush, offset: side * (1.65 + rnd(&mut seed) * 0.40), scale: 0.80 + rnd(&mut seed) * 0.40 });
                    }
                    if i % 6 == 3 {
                        add.push(Sprite { kind: Kind::Rock, offset: side * (2.60 + rnd(&mut seed) * 0.80), scale: 0.90 + rnd(&mut seed) * 0.60 });
                    }
                    if i % 9 == 5 {
                        add.push(Sprite { kind: Kind::Pebbles, offset: side * (1.55 + rnd(&mut seed) * 0.35), scale: 0.80 + rnd(&mut seed) * 0.40 });
                    }
                }
                self.segs[i].sprites = add;
                continue;
            }
            if is_valley_level(d) {
                // lago a sinistra (pochi cespugli sulla riva), bosco fitto a destra
                if i % 4 == 1 {
                    add.push(Sprite { kind: Kind::Bush, offset: -(1.40 + rnd(&mut seed) * 0.18), scale: 0.60 + rnd(&mut seed) * 0.30 });
                }
                if i % 3 == 0 {
                    add.push(Sprite { kind: Kind::Oak(((i / 3) % 4) as u8), offset: 1.65 + rnd(&mut seed) * 0.45, scale: 0.80 + rnd(&mut seed) * 0.35 });
                    add.push(Sprite { kind: Kind::Oak(((i / 3 + 2) % 4) as u8), offset: 2.60 + rnd(&mut seed) * 1.10, scale: 0.90 + rnd(&mut seed) * 0.35 });
                }
                if i % 3 == 2 {
                    add.push(Sprite { kind: Kind::Bush, offset: 1.38 + rnd(&mut seed) * 0.20, scale: 0.75 + rnd(&mut seed) * 0.35 });
                }
                self.segs[i].sprites = add;
                continue;
            }
            if is_rally_level(d) {
                for &side in [-1.0f32, 1.0].iter() {
                    if i % 4 == 1 {
                        add.push(Sprite { kind: Kind::Bush, offset: side * (1.40 + rnd(&mut seed) * 0.25), scale: 0.65 + rnd(&mut seed) * 0.35 });
                    }
                    if i % 7 == if side < 0.0 { 0 } else { 3 } {
                        add.push(Sprite { kind: Kind::Oak(((i / 7) % 4) as u8), offset: side * (1.90 + rnd(&mut seed) * 1.10), scale: 0.80 + rnd(&mut seed) * 0.40 });
                    }
                }
                self.segs[i].sprites = add;
                continue;
            }
            if is_village_level(d) {
                // Borgo sterrato: muretti, alberi e casolari sono in draw_world; qui pochi dettagli bassi
                for &side in [-1.0f32, 1.0].iter() {
                    if i % 5 == 2 {
                        add.push(Sprite { kind: Kind::Tuft, offset: side * (1.18 + rnd(&mut seed) * 0.16), scale: 0.70 + rnd(&mut seed) * 0.35 });
                    }
                    if i % 11 == 6 {
                        add.push(Sprite { kind: Kind::Pebbles, offset: side * (1.15 + rnd(&mut seed) * 0.20), scale: 0.70 + rnd(&mut seed) * 0.30 });
                    }
                }
                self.segs[i].sprites = add;
                continue;
            }
            if is_dense_wood_level(d) {
                // chiome a tre strati + sottobosco; bordo interno sempre oltre il ciglio
                for &side in [-1.0f32, 1.0].iter() {
                    let sbit = (side > 0.0) as usize;
                    // (passo, offset min, ampiezza, scala min)
                    for (k, &(step, off, spread, sc)) in [(2usize, 2.0f32, 0.5f32, 0.75f32), (3, 3.1, 1.2, 1.05), (4, 5.2, 2.4, 1.35)].iter().enumerate() {
                        if (i + sbit + k) % step == 0 {
                            let var = (rnd(&mut seed) * 4.0) as u8 % 4;
                            let kind = if rnd(&mut seed) < d.pines { Kind::Pine(var) } else { Kind::Oak(var) };
                            let scale = sc + rnd(&mut seed) * 0.35;
                            add.push(Sprite { kind, offset: side * (off + rnd(&mut seed) * spread), scale });
                        }
                    }
                    if (i + sbit) % 2 == 1 {
                        add.push(Sprite { kind: Kind::Bush, offset: side * (1.45 + rnd(&mut seed) * 0.45), scale: 0.55 + rnd(&mut seed) * 0.40 });
                    }
                }
                self.segs[i].sprites = add;
                continue;
            }
            if is_bamboo_forest_level(d) {
                // Foresta di bambù: corridoio fitto su entrambi i lati, con canne di
                // altezza e offset variati. Il bordo interno resta sempre oltre il
                // ciglio della carreggiata (offset minimo >= 1.4), quindi nessun ostacolo in pista.
                for &side in [-1.0f32, 1.0].iter() {
                    let sbit = (side > 0.0) as usize;
                    // fila vicina: densa, alternata per mantenere leggibile il bordo strada
                    if (i + sbit) % 2 == 0 || rnd(&mut seed) < 0.35 {
                        let v = ((i / 2 + sbit) % 4) as u8;
                        let off = 1.42 + rnd(&mut seed) * 0.30;
                        let sc = 0.90 + rnd(&mut seed) * 0.34;
                        add.push(Sprite { kind: Kind::Bamboo(v), offset: side * off, scale: sc });
                    }
                    // fila intermedia: canne più alte che chiudono il corridoio
                    if i % 2 == sbit || rnd(&mut seed) < 0.25 {
                        let v = ((i / 3 + 1 + sbit) % 4) as u8;
                        let off = 2.00 + rnd(&mut seed) * 0.60;
                        let sc = 1.05 + rnd(&mut seed) * 0.38;
                        add.push(Sprite { kind: Kind::Bamboo(v), offset: side * off, scale: sc });
                    }
                    // fila esterna: sagome alte e lontane per dare profondità
                    if i % 3 == sbit && rnd(&mut seed) < 0.65 {
                        let v = ((i / 5 + 2 + sbit) % 4) as u8;
                        let off = 3.00 + rnd(&mut seed) * 1.30;
                        let sc = 1.20 + rnd(&mut seed) * 0.50;
                        add.push(Sprite { kind: Kind::Bamboo(v), offset: side * off, scale: sc });
                    }
                    // sottobosco basso ai margini, mai in carreggiata
                    if i % 5 == 2 {
                        add.push(Sprite { kind: Kind::Tuft, offset: side * (1.16 + rnd(&mut seed) * 0.20), scale: 0.85 + rnd(&mut seed) * 0.45 });
                    }
                    if i % 9 == 5 {
                        add.push(Sprite { kind: Kind::Pebbles, offset: side * (1.55 + rnd(&mut seed) * 0.40), scale: 0.75 + rnd(&mut seed) * 0.35 });
                    }
                }
                self.segs[i].sprites = add;
                continue;
            }
            if is_snowy_peaks_level(d) {
                // Vette innevate: sentiero stretto, niente guardrail/neve a bordo strada; solo rocce nude ben fuori carreggiata.
                for &side in [-1.0f32, 1.0].iter() {
                    add.push(Sprite { kind: Kind::Rock, offset: side * (3.20 + rnd(&mut seed) * 0.40), scale: 3.60 + rnd(&mut seed) * 1.00 });
                    if i % 2 == 0 {
                        add.push(Sprite { kind: Kind::Rock, offset: side * (4.80 + rnd(&mut seed) * 1.20), scale: 4.60 + rnd(&mut seed) * 1.30 });
                    }
                    if i % 9 == 4 {
                        add.push(Sprite { kind: Kind::Pebbles, offset: side * (1.50 + rnd(&mut seed) * 0.35), scale: 0.80 + rnd(&mut seed) * 0.40 });
                    }
                }
                self.segs[i].sprites = add;
                continue;
            }
            if is_high_peaks_level(d) {
                // Gola delle vette: sentiero stretto senza guardrail; pareti rocciose alte e vicine, ben fuori carreggiata.
                for &side in [-1.0f32, 1.0].iter() {
                    add.push(Sprite { kind: Kind::Rock, offset: side * (3.10 + rnd(&mut seed) * 0.40), scale: 4.60 + rnd(&mut seed) * 1.40 });
                    if i % 2 == 0 {
                        add.push(Sprite { kind: Kind::Rock, offset: side * (4.60 + rnd(&mut seed) * 1.20), scale: 5.80 + rnd(&mut seed) * 1.80 });
                    }
                    if i % 6 == 2 && rnd(&mut seed) < 0.50 {
                        add.push(Sprite { kind: Kind::Rock, offset: side * (2.20 + rnd(&mut seed) * 0.50), scale: 0.60 + rnd(&mut seed) * 0.40 });
                    }
                    if i % 9 == 4 {
                        add.push(Sprite { kind: Kind::Pebbles, offset: side * (1.50 + rnd(&mut seed) * 0.35), scale: 0.80 + rnd(&mut seed) * 0.40 });
                    }
                }
                self.segs[i].sprites = add;
                continue;
            }
            if is_rocky_pass_level(d) {
                // Passo roccioso: tracciato stretto; pareti e picchi alti ben fuori dalla carreggiata.
                for &side in [-1.0f32, 1.0].iter() {
                    add.push(Sprite { kind: Kind::Rock, offset: side * (3.40 + rnd(&mut seed) * 0.50), scale: 4.20 + rnd(&mut seed) * 1.20 });
                    if i % 2 == 0 {
                        add.push(Sprite { kind: Kind::Rock, offset: side * (5.00 + rnd(&mut seed) * 1.20), scale: 5.20 + rnd(&mut seed) * 1.60 });
                    }
                    if i % 6 == 2 && rnd(&mut seed) < 0.50 {
                        add.push(Sprite { kind: Kind::Rock, offset: side * (2.20 + rnd(&mut seed) * 0.50), scale: 0.60 + rnd(&mut seed) * 0.40 });
                    }
                    if i % 9 == 4 {
                        add.push(Sprite { kind: Kind::Pebbles, offset: side * (1.50 + rnd(&mut seed) * 0.35), scale: 0.80 + rnd(&mut seed) * 0.40 });
                    }
                }
                self.segs[i].sprites = add;
                continue;
            }
            if is_coastal_level(d) {
                // Strada costiera: scogliere scure e rocce a picco ben fuori dalla carreggiata.
                for &side in [-1.0f32, 1.0].iter() {
                    add.push(Sprite { kind: Kind::Rock, offset: side * (3.00 + rnd(&mut seed) * 0.40), scale: 3.40 + rnd(&mut seed) * 1.00 });
                    if i % 3 == 0 {
                        add.push(Sprite { kind: Kind::Rock, offset: side * (4.40 + rnd(&mut seed) * 1.00), scale: 4.20 + rnd(&mut seed) * 1.20 });
                    }
                    if i % 5 == 2 && rnd(&mut seed) < 0.50 {
                        add.push(Sprite { kind: Kind::Rock, offset: side * (2.10 + rnd(&mut seed) * 0.60), scale: 0.70 + rnd(&mut seed) * 0.40 });
                    }
                    if i % 9 == 4 {
                        add.push(Sprite { kind: Kind::Pebbles, offset: side * (1.50 + rnd(&mut seed) * 0.35), scale: 0.80 + rnd(&mut seed) * 0.40 });
                    }
                }
                self.segs[i].sprites = add;
                continue;
            }
            if is_lake_bridge_level(d) {
                // Ponte sul lago: parapetti, cavi e piloni ben fuori carreggiata (offset >= 1.6), isolotti lontani.
                for &side in [-1.0f32, 1.0].iter() {
                    if i % 16 == 0 {
                        add.push(Sprite { kind: Kind::Barrier, offset: side * 1.62, scale: 0.80 });
                    }
                    if i % 12 == 3 {
                        add.push(Sprite { kind: Kind::Pole, offset: side * 1.72, scale: 1.30 });
                    }
                    if i % 48 == 0 {
                        add.push(Sprite { kind: Kind::Pole, offset: side * 1.95, scale: 3.40 });
                    }
                    if i % 70 == 11 {
                        add.push(Sprite { kind: Kind::Rock, offset: side * (6.0 + rnd(&mut seed) * 3.0), scale: 1.3 + rnd(&mut seed) * 0.5 });
                    }
                }
                self.segs[i].sprites = add;
                continue;
            }
            if is_salt_flat_level(d) {
                // Salina al tramonto: distesa aperta, nessun guardrail/palo; solo rari sassi e
                // dune lontane ben fuori carreggiata (offset >= 3.0); Dune(v) con v in 0..4.
                for &side in [-1.0f32, 1.0].iter() {
                    if i % 9 == 4 {
                        add.push(Sprite { kind: Kind::Pebbles, offset: side * (3.00 + rnd(&mut seed) * 1.50), scale: 0.70 + rnd(&mut seed) * 0.40 });
                    }
                    if i % 40 == 7 && rnd(&mut seed) < 0.50 {
                        add.push(Sprite { kind: Kind::Rock, offset: side * (4.00 + rnd(&mut seed) * 2.00), scale: 0.80 + rnd(&mut seed) * 0.60 });
                    }
                    if i % 64 == 0 {
                        let v = (((i / 64) + (side > 0.0) as usize) % 4) as u8;
                        add.push(Sprite { kind: Kind::Dune(v), offset: side * (8.0 + rnd(&mut seed) * 2.0), scale: 1.2 + rnd(&mut seed) * 0.4 });
                    }
                }
                self.segs[i].sprites = add;
                continue;
            }
            if is_canyon_level(d) {
                // Canyon al tramonto: sentiero stretto, nessun guardrail/palo; pareti e rocce
                // ben fuori dal ciglio (offset >= 1.6); Dune(0..3) come speroni lontani.
                for &side in [-1.0f32, 1.0].iter() {
                    add.push(Sprite { kind: Kind::Rock, offset: side * (2.30 + rnd(&mut seed) * 0.30), scale: 2.40 + rnd(&mut seed) * 0.80 });
                    if i % 3 == 0 {
                        add.push(Sprite { kind: Kind::Rock, offset: side * (3.20 + rnd(&mut seed) * 0.80), scale: 3.20 + rnd(&mut seed) * 1.00 });
                    }
                    if i % 4 == 1 && rnd(&mut seed) < 0.60 {
                        add.push(Sprite { kind: Kind::Rock, offset: side * (1.65 + rnd(&mut seed) * 0.80), scale: 0.60 + rnd(&mut seed) * 0.50 });
                    }
                    if i % 7 == 3 {
                        add.push(Sprite { kind: Kind::Pebbles, offset: side * (1.30 + rnd(&mut seed) * 0.35), scale: 0.85 + rnd(&mut seed) * 0.45 });
                    }
                    if i % 48 == 0 {
                        let v = (((i / 48) + (side > 0.0) as usize) % 4) as u8; // Dune: 0..3
                        add.push(Sprite { kind: Kind::Dune(v), offset: side * (5.8 + rnd(&mut seed) * 1.2), scale: 1.6 + rnd(&mut seed) * 0.5 });
                    }
                }
                self.segs[i].sprites = add;
                continue;
            }
            if i % 6 == 0 {
                let side = if (i / 6) % 2 == 0 { -1.0 } else { 1.0 };
                add.push(Sprite { kind: Kind::Pole, offset: side * 1.42, scale: 1.0 });
            }
            if c.abs() >= 2.0 && i % 14 == 0 {
                let side = if c > 0.0 { -1.0 } else { 1.0 };
                add.push(Sprite { kind: Kind::Sign(c > 0.0), offset: side * 1.75, scale: 1.0 });
            }

            // Gola delle cascate: pareti montuose altissime vicinissime e cascate ai lati.
if gorge {
    for &side in [-1.0f32, 1.0].iter() {
        let rel = (i % 120) as i32 - if side < 0.0 { 10 } else { 70 }; // <0 piu' vicino al giocatore, >0 piu' lontano
        let j = (i as f32 * 0.11 + if side < 0.0 { 0.7 } else { 0.0 }).sin() * 0.12;
        // parete dedicata dietro e sui fianchi: pushata PRIMA della cascata (disegnata sotto)
        // i massi dei segmenti subito davanti non devono coprire la cascata
        let base = if (-2..=-1).contains(&rel) { 2.9 } else { 1.55 };
        add.push(Sprite { kind: Kind::Rock, offset: side * (base + j.abs()), scale: 2.35 + (j * 0.6).abs() });
        add.push(Sprite { kind: Kind::Rock, offset: side * (2.25 + (i % 5) as f32 * 0.10), scale: 3.10 });
        if i % 9 == 0 {
            add.push(Sprite { kind: Kind::Rock, offset: side * (3.2 + (i % 3) as f32 * 0.15), scale: 3.8 });
        }
        if rel == 0 {
    add.push(Sprite { kind: Kind::Waterfall(((i / 120) % 2) as u8), offset: side * 1.95, scale: 1.3 + ((i % 17) as f32) * 0.01 });
}
        if i % 11 == 0 {
            add.push(Sprite { kind: Kind::Tuft, offset: side * 1.18, scale: 0.9 });
        }
    }
    self.segs[i].sprites = add;
    continue;
}

            // Deserto di dune: banchi sabbiosi ai lati, dune basse in lontananza
            // e carovane in camminata. Gli offset mantengono il bordo interno
            // di ogni sprite ben oltre il ciglio della carreggiata.
            if is_dune_level(d) {
for &side in [-1.0f32, 1.0].iter() {
    let sd: u32 = if side < 0.0 { 11 } else { 53 };
    let ii = i as i32;
    let h = |j: i32, k: u32| noise(j, k as i32, 4100 + sd * 7 + k);
    let wave = |f: f32| (ii as f32 * f + sd as f32).sin() * 0.5 + 0.5;
    let vv = |k: u32| ((h(ii, k) * 2.0) as u8) % 2;
    // fascia lontana: dune grandi che si fondono con lo sfondo (spawn per primo = disegnato sotto)
    let df = 0.04 + 0.05 * wave(0.013);
    if h(ii, 9) < df && h(ii - 1, 9) >= df {
        let sc = 1.6 + 1.0 * h(ii, 10);
        let off = 6.8 + 1.8 * sc + h(ii, 11) * 2.5;
        add.push(Sprite { kind: Kind::Dune(vv(12)), offset: side * off, scale: sc });
    }
    // fascia media: cumuli bassi e radi
    let dm = 0.04 + 0.06 * wave(0.021);
    if h(ii, 6) < dm && h(ii - 1, 6) >= dm && h(ii - 2, 6) >= dm {
        let sc = 0.9 + 0.7 * h(ii, 7);
        let off = 3.4 + 1.8 * sc + h(ii, 8) * 3.0;
        add.push(Sprite { kind: Kind::Dune(2 + vv(13)), offset: side * off, scale: sc });
    }
    // fascia vicina: cumuli larghi e bassi, mai consecutivi
    let dn = 0.06 + 0.12 * wave(0.037);
    if h(ii, 1) < dn && h(ii - 1, 1) >= dn && h(ii - 2, 1) >= dn {
        let g = h(ii, 2);
        let sc = 0.55 + 0.6 * g * g + 0.2 * h(ii, 3);
        let off = 1.45 + 1.8 * sc + h(ii, 4) * 1.8;
        add.push(Sprite { kind: Kind::Dune(2 + vv(5)), offset: side * off, scale: sc });
    }
}
                if i % 96 == 24 || i % 96 == 70 {
                    let side = if (i / 96) % 2 == 0 { -1.0 } else { 1.0 };
                    let near = i % 96 == 24;
                    let count = if near { 2 } else { 3 };
                    for k in 0..count {
                        let sc = if near { 0.85 + rnd(&mut seed) * 0.35 } else { 0.55 + rnd(&mut seed) * 0.25 };
                        let off = if near {
                            1.55 + 0.63 * sc + k as f32 * 0.85
                        } else {
                            5.0 + k as f32 * 1.1 + rnd(&mut seed) * 0.8
                        };
                        add.push(Sprite { kind: Kind::Camel(((i / 96 + k) % 4) as u8), offset: side * off, scale: sc });
                    }
                }
                self.segs[i].sprites = add;
                continue;
            }

            // foresta fitta: piu' fasce laterali, piu' densita' e profondita' naturale
            let forest = d.trees;
            let bands: &[(f32, f32, f32, f32)] = &[
                (1.85, 0.95, 0.70, 0.95), // vicino strada
                (2.9, 1.4, 0.72, 1.00),
                (4.4, 1.8, 0.56, 1.08),
                (6.4, 2.4, 0.42, 1.18),
                (9.0, 3.0, 0.30, 1.30),
            ];
            let lanes = if forest > 1.15 { 5 } else if forest > 0.7 { 4 } else { 3 };
            let dense = forest >= 1.5;
            if dense {
                // BOSCO FITTO: alberi su entrambi i lati in ogni segmento, 6 fasce di profondita'
                let dbands: [(f32, f32, f32, f32); 6] = [
                    (1.8, 0.7, 0.85, 0.95),
                    (2.6, 1.0, 0.92, 1.00),
                    (3.7, 1.4, 0.92, 1.05),
                    (5.2, 1.9, 0.88, 1.12),
                    (7.2, 2.6, 0.84, 1.22),
                    (10.0, 3.5, 0.78, 1.35),
                ];
                for (bi, &(base_off, spread, prob, boost)) in dbands.iter().enumerate() {
                    for &side in [-1.0f32, 1.0].iter() {
                        // fascia vicina alla strada: alternata, cosi' la pista resta leggibile
                        if bi == 0 && (i + (side > 0.0) as usize) % 2 != 0 {
                            continue;
                        }
                        if rnd(&mut seed) < (prob * FOREST_DENSITY).min(1.0) {
                            let off = base_off + rnd(&mut seed) * spread;
                            let var = if rnd(&mut seed) < 0.5 { 0u8 } else { 1u8 };
                            let sc = (0.75 + rnd(&mut seed) * 0.5) * boost;
                            let kind = if rnd(&mut seed) < d.pines { Kind::Pine(var) } else { Kind::Oak(var) };
                            add.push(Sprite { kind, offset: side * off, scale: sc });
                        }
                    }
                }
            }
            for (bi, band) in bands.iter().take(if dense { 0 } else { lanes }).enumerate() {
                let (base_off, spread, prob, scale_boost) = *band;
                let pmod = if bi <= 1 { 3 } else { 4 };
                let pphase = (bi % 3) as usize;
                if i % pmod == pphase && rnd(&mut seed) < prob * forest {
                    let side = if rnd(&mut seed) < 0.5 { -1.0 } else { 1.0 };
                    let off = base_off + rnd(&mut seed) * spread;
                    let var = if rnd(&mut seed) < 0.5 { 0u8 } else { 1u8 };
                    let sc = (0.75 + rnd(&mut seed) * 0.45) * scale_boost;
                    let kind = if rnd(&mut seed) < d.pines { Kind::Pine(var) } else { Kind::Oak(var) };
                    add.push(Sprite { kind, offset: side * off, scale: sc });
                }
                // secondo albero nella stessa fascia per foreste davvero fitte
                if forest > 1.0 && i % (pmod + 2) == pphase && rnd(&mut seed) < 0.35 * forest {
                    let side = if rnd(&mut seed) < 0.5 { -1.0 } else { 1.0 };
                    let off = base_off + 0.4 + rnd(&mut seed) * spread;
                    let var = if rnd(&mut seed) < 0.5 { 0u8 } else { 1u8 };
                    let sc = (0.72 + rnd(&mut seed) * 0.40) * scale_boost;
                    let kind = if rnd(&mut seed) < d.pines { Kind::Pine(var) } else { Kind::Oak(var) };
                    add.push(Sprite { kind, offset: side * off, scale: sc });
                }
            }

            // cespugli/rocce piu' frequenti nei boschi, ma la pista resta leggibile
            if i % 4 == 0 && rnd(&mut seed) < 0.65 * (0.35 + 0.8 * forest.max(d.rocks * 0.5)) {
                let side = if rnd(&mut seed) < 0.5 { -1.0 } else { 1.0 };
                let off = 1.45 + rnd(&mut seed) * 0.9;
                add.push(Sprite { kind: Kind::Bush, offset: side * off, scale: 0.85 + rnd(&mut seed) * 0.55 });
            }
            if i % 7 == 2 && rnd(&mut seed) < 0.55 * d.rocks {
                let side = if rnd(&mut seed) < 0.5 { -1.0 } else { 1.0 };
                let off = 1.8 + rnd(&mut seed) * 2.2;
                add.push(Sprite { kind: Kind::Rock, offset: side * off, scale: 0.75 + rnd(&mut seed) * 0.75 });
            }
            if i % 4 == 0 {
                add.push(Sprite { kind: Kind::Tuft, offset: -(1.16 + rnd(&mut seed) * 0.25), scale: 0.8 + rnd(&mut seed) * 0.6 });
            }
            if i % 4 == 2 {
                add.push(Sprite { kind: Kind::Tuft, offset: 1.16 + rnd(&mut seed) * 0.25, scale: 0.8 + rnd(&mut seed) * 0.6 });
            }
            if i % 3 == 1 {
                let side = if rnd(&mut seed) < 0.5 { -1.0 } else { 1.0 };
                add.push(Sprite { kind: Kind::Pebbles, offset: side * (1.15 + rnd(&mut seed) * 0.3), scale: 0.8 + rnd(&mut seed) * 0.6 });
            }
            self.segs[i].sprites = add;
        }
    }
}

/// Tipi di imprevisto che hanno senso nel panorama del livello.
/// 0 cassa/gomme, 1 masso, 2 coni, 3 cantiere, 4 olio, 5 fango, 6 ghiaccio,
/// 7 pozzanghera, 8 sabbia, 9 chicane.
fn hazard_pool(lv: &Level) -> Vec<u8> {
    let mut v: Vec<u8> = match surface_of(lv, 0.0) {
        Surface::Concrete => vec![0, 2, 3, 4, 9],
        Surface::Sand => vec![1, 0, 8, 2, 3],
        Surface::Snow => vec![6, 6, 0, 2, 1],
        Surface::Grass => vec![2, 0, 5, 3, 1],
    };
    // Livello 31: strada post-temporale, molte pozzanghere evidenti.
    if lv.n == 31 {
        return vec![7, 7, 7, 5, 2, 0, 9, 7];
    }
    match lv.data.weather {
        2 | 3 | 8 => v.extend_from_slice(&[7, 7, 5]),
        5 => v.extend_from_slice(&[0, 2]),
        _ => {}
    }
    v
}

fn build_track(lv: &Level) -> Vec<Seg> {
    let mut t = Builder { segs: Vec::new(), last_y: 0.0 };
    t.add_road(25, 25, 25, 0.0, 0.0);
    // ogni livello ruota l'ordine delle sezioni e a volte specchia le curve
    let rot = ((layout_id(lv.n) - 1) * 5) % TRACK_SECTIONS.len();
    let mirror = if layout_id(lv.n) % 2 == 0 { -1.0 } else { 1.0 };
    for k in 0..TRACK_SECTIONS.len() {
        let (e, h, l, c, hill) = TRACK_SECTIONS[(k + rot) % TRACK_SECTIONS.len()];
        t.add_road(e, h, l, c * lv.curve_mul * mirror, hill * lv.hill_mul);
    }
    let back = -t.last_y / SEG_LEN;
    t.add_road(30, 40, 30, 0.0, back);
    if let Some(last) = t.segs.last_mut() {
        last.y2 = 0.0;
    }
    if is_brooklyn_bridge_level(lv.data) {
        // L'intero tracciato e' un ponte sospeso: niente gallerie ne' tratti sterrati.
        for s in t.segs.iter_mut() {
            s.feat = 1;
        }
    } else {
        t.place_features(lv);
    }
    t.decorate(lv);
    t.vary_scenery();
    t.place_hazards(lv);
    t.segs
}

/// Altezza del cavo principale del Ponte di Brooklyn (unita' mondo sopra l'impalcato):
/// massima alle due torri (n/4 e 3n/4), minima a meta' campata.
fn brooklyn_cable_h(idx: usize, n: usize) -> f32 {
    let nf = n.max(1) as f32;
    let span = nf * 0.5;
    let phase = ((idx as f32 + nf * 0.25).rem_euclid(span)) / span;
    let k = (phase * TAU).cos() * 0.5 + 0.5;
    lerp(520.0, 2180.0, k)
}

// =====================================================================
// Gioco
// =====================================================================
struct Flake {
    x: f32,
    y: f32,
    spd: f32,
    len: f32,
    phase: f32,
    gy: f32,
    t: f32,
}

struct Leaf {
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    rot: f32,
    spin: f32,
    size: f32,
    kind: u8, // 0 foglia, 1 polvere
}

struct Cloud {
    x: f32,
    y: f32,
    scale: f32,
    variant: usize,
    layer: f32,
}

struct Spray {
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    life: f32,
    max_life: f32,
    size: f32,
}

struct TrafficCar {
    pos: f32,       // posizione assoluta sul tracciato (mod track_len)
    lane: f32,      // corsia attuale, in unita' di semilarghezza strada
    lane_target: f32,
    speed: f32,
    kind: usize,    // indice della texture/colore
    behind: bool,   // generata dietro: deve sorpassare il giocatore
    indicator: f32, // lampeggio freccia di avvicinamento
    hit_cd: f32,    // pausa del feedback (scintille/shake), non della fisica
    cruise: f32,    // velocita' di crociera: dopo un urto ci torna gradualmente
    lat_v: f32,     // velocita' laterale impressa dagli urti
    honk_t: f32,    // clacson in corso (feedback visivo)
    honk_cd: f32,
}

fn traffic_body(car: &TrafficCar) -> Body {
    let sp = vspec(VARIANTS[car.kind].0);
    Body {
        z: 0.0,
        x: car.lane,
        vz: car.speed,
        vx: car.lat_v + (car.lane_target - car.lane) * 2.8,
        mass: sp.mass,
        damp: 0.05,
        xmin: -0.85,
        xmax: 0.85,
        w: CAR_W * sp.w,
        len: sp.len,
    }
}

/// Distanza longitudinale effettiva per il test d'urto. Se a frame lunghi le
/// auto si sono "attraversate", ricostruisce il lato da cui arrivavano.
fn contact_dz(dz: f32, dx: f32, va: f32, vb: f32, dt: f32, cw: f32, cl: f32) -> Option<f32> {
    if dx.abs() >= cw {
        return None;
    }
    if dz.abs() < cl {
        return Some(dz);
    }
    let step = (vb - va) * dt;
    if dz.abs() < cl + step.abs() + 1.0 {
        let prev = dz - step;
        if prev.signum() != dz.signum() {
            return Some(prev.signum() * cl * 0.9);
        }
    }
    None
}

fn apply_traffic(car: &mut TrafficCar, nb: &Body, old_z: f32, old_vx: f32, len: f32) {
    car.pos = (car.pos + (nb.z - old_z)).rem_euclid(len);
    car.lane = nb.x;
    car.speed = nb.vz.clamp(0.0, MAX_SPEED * 1.2);
    car.lat_v = (car.lat_v + (nb.vx - old_vx)).clamp(-3.0, 3.0);
}

struct Spark {
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    life: f32,
    max_life: f32,
}

const SPARK_MAX: usize = 64;

fn level_title(lv: &Level) -> String {
    format!("LIVELLO {}/{}  -  {}", lv.n, LEVEL_COUNT, lv.data.name)
}

#[derive(Clone, Copy, Default)]
struct Proj {
    x1: f32,
    y1: f32,
    w1: f32,
    x2: f32,
    y2: f32,
    w2: f32,
    scale: f32,
    s2: f32,
    ok: bool,
    valid: bool,
}

struct Game {
    track: Vec<Seg>,
    track_len: f32,
    depth: f32,
    player_z: f32,

    position: f32,
    speed: f32,
    player_x: f32,
    lat_v: f32,
    braking: bool,
    shake: f32,
    rpm: f32,
    gear: i32,
    gust: f32,
    steer_vis: f32,
    wheel_phase: f32,

    weather: Weather,
    env: Env,
    time: f32,

    bg_scroll: f32,
    rain: Vec<Flake>,
    hail: Vec<Flake>,
    snow: Vec<Flake>,
    leaves: Vec<Leaf>,
    stars: Vec<(f32, f32, f32)>,
    clouds: Vec<Cloud>,
    spray: Vec<Spray>,
    spray_head: usize,
    spray_acc: f32,
    rng: u32,

    atlas: Atlas,
    fx: Fx,
    car_tex: [Texture2D; 3],
    cloud_tex: Texture2D,
    mount_tex: [[Texture2D; 4]; 5], // [stile][remoto, lontano, medio, vicino]; stile 3 = dune
    skyline_tex: Texture2D,
    skyline_win: Texture2D,
    wheel_tex: Texture2D,

    // traffico
    traffic: Vec<TrafficCar>,
    traffic_spawn: f32,
    traffic_tex: Vec<Texture2D>,
    traffic_front: Vec<Texture2D>,

    // audio e fulmini
    audio: AudioBank,
    lightning_cd: f32,
    flash: f32,
    bolt: Vec<(f32, f32)>,
    bolt_life: f32,
    thunder_timer: f32,

    // coni fisici (volano via all'impatto)
    cones: Vec<ConeProp>,
    cone_head: usize,

    // livelli
    level: usize,
    lv: Level,
    level_dist: f32,
    level_goal: f32,
    banner: f32,
    banner_sub: &'static str,
    hud_title: String,
    mount_cur: usize,
    mount_prev: usize,
    city_cur: bool,
    city_prev: bool,
    mount_fade: f32,

    // collisioni: rimbalzo laterale, lampo rosso e scintille (pool fisso)
    bump_v: f32,
    hit_flash: f32,
    sparks: Vec<Spark>,
    spark_head: usize,

    // stati di gioco e sfida
    mode: Mode,
    paused_mode: Mode,
    has_run: bool,
    menu_sel: usize,
    #[cfg(debug_assertions)]
    debug_level: usize,
    #[cfg(debug_assertions)]
    debug_freeze_timer: bool,
    #[cfg(debug_assertions)]
    debug_no_timer: bool,
    unlocked: usize,
    quit: bool,
    chal: Challenge,
    time_left: f32,
    cp_idx: usize,
    cp_flash: f32,
    cp_added: f32,
    level_time: f32,
    fail_reason: &'static str,
    credits: u32,
    game_over: bool,
    fail_timer: f32,
    clear_timer: f32,
    clear_bonus: u32,
    score: u32,

    // auto: danni, sbandata, fuori strada
    damage: f32,
    yaw: f32,
    yaw_v: f32,
    skid: f32,
    off_t: f32,
    barrier_cd: f32,
    obstacle_cd: f32,
    hit_stun: f32, // ripresa ridotta dopo urti (decade col tempo)
    debris: Vec<Debris>,
    debris_head: usize,
    debris_acc: f32,

    // gallerie, ponti, chiazze, traffico
    env_base: Env,
    tun_t: f32,
    cur_feat: u8,
    cur_slick: Slick,
    slick_t: f32,
    slick_kind: u8,
    horn_cd: f32,
    bridge_col: Color,

    // meteo dinamico / progressione
    dyn_weather: DynamicWeather,
}

fn blit(tex: &Texture2D, src: Rect, cx: f32, by: f32, dw: f32, dh: f32, clip: f32, tint: Color, flip: bool, rot: f32) {
    if dw < 1.0 || dh < 1.0 {
        return;
    }
    let top = by - dh;
    let vb = by.min(clip);
    if vb <= top {
        return;
    }
    let frac = (vb - top) / dh;
    draw_texture_ex(
        tex,
        cx - dw * 0.5,
        top,
        tint,
        DrawTextureParams {
            dest_size: Some(vec2(dw, dh * frac)),
            source: Some(Rect::new(src.x, src.y, src.w, src.h * frac)),
            flip_x: flip,
            rotation: rot,
            pivot: if rot.abs() > 0.001 { Some(vec2(cx, by)) } else { None },
            ..Default::default()
        },
    );
}

fn dot(fx: &Fx, x: f32, y: f32, r: f32, col: Color) {
    draw_texture_ex(
        &fx.tex,
        x - r,
        y - r,
        col,
        DrawTextureParams { dest_size: Some(vec2(r * 2.0, r * 2.0)), source: Some(fx.disc), ..Default::default() },
    );
}

/// (rettangolo nell'atlante, larghezza mondo, altezza mondo, larghezza ombra mondo)
fn sprite_geom(a: &Atlas, s: &Sprite) -> (Rect, f32, f32, f32) {
    let sc = s.scale;
    match s.kind {
        Kind::Pole => (a.pole, 75.0 * sc, 1500.0 * sc, 0.0),
        Kind::Sign(_) => (a.sign, 880.0 * sc, 1520.0 * sc, 0.0),
        Kind::Pine(v) => (a.pine[v as usize % a.pine.len()], 1745.0 * sc, 3200.0 * sc, 1500.0 * sc),
        Kind::Oak(v) => (a.oak[v as usize % a.oak.len()], 2080.0 * sc, 2600.0 * sc, 2100.0 * sc),
        Kind::Bush => (a.bush, 832.0 * sc, 520.0 * sc, 800.0 * sc),
        Kind::Rock => (a.rock, 900.0 * sc, 675.0 * sc, 900.0 * sc),
        Kind::Tuft => (a.tuft, 300.0 * sc, 225.0 * sc, 0.0),
        Kind::Pebbles => (a.pebbles, 360.0 * sc, 158.0 * sc, 0.0),
        Kind::Cone => (a.cone, 420.0 * sc, 560.0 * sc, 340.0 * sc),
        Kind::Barrier => (a.barrier, 1000.0 * sc, 500.0 * sc, 900.0 * sc),
        Kind::Crate(v) => (a.crates[v as usize % a.crates.len()], 480.0 * sc, 384.0 * sc, 420.0 * sc),
        Kind::Warn(k) => (a.warn[k as usize % a.warn.len()], 830.0 * sc, 1450.0 * sc, 0.0),
        Kind::Lighthouse => (a.lighthouse, 860.0 * sc, 4300.0 * sc, 980.0 * sc),
        Kind::Board(k) => (a.boards[k as usize % a.boards.len()], 880.0 * sc, 1460.0 * sc, 0.0),
        Kind::Waterfall(v) => (a.waterfalls[v as usize % a.waterfalls.len()], 1100.0 * sc, 1800.0 * sc, 420.0 * sc),
        Kind::Dune(v) => (a.dunes[v as usize % a.dunes.len()], 3600.0 * sc, 1700.0 * sc, 0.0),
        Kind::Camel(_) => (a.camels[0], 1250.0 * sc, 1150.0 * sc, 1100.0 * sc),
        Kind::Windmill => (a.lighthouse, 520.0 * sc, 2900.0 * sc, 0.0),
        Kind::Bamboo(v) => (a.bamboo[v as usize % a.bamboo.len()], 1080.0 * sc, 3600.0 * sc, 0.0),
    }
}

impl Game {
    fn level_progress(&self) -> f32 {
        (self.level_dist / self.level_goal.max(1.0)).clamp(0.0, 1.0)
    }

    fn blended_level_env(&mut self, dt: f32) -> Env {
        let p = self.level_progress();
        let cur = &LEVELS[self.level - 1];
        let sunny = is_valley_level(&LEVELS[self.level - 1]) || is_rally_level(&LEVELS[self.level - 1]); // meteo fisso
        let next_idx = if self.level < LEVEL_COUNT && !sunny { self.level + 1 } else { self.level };
        let next = &LEVELS[next_idx - 1];

        let (bc, bp) = weather_phases(p);
        let b = bp;
        self.dyn_weather.blend = b;

        let mut env_cur = weather_from_idx(cur.weather).env();
        let mut env_next = weather_from_idx(next.weather).env();

        let pal = lerp_pal(&cur.pal, &next.pal, bc);
        let d_cur = level_d(self.level);
        let d_next = level_d(next_idx);
        let fogm = lerp(cur.fogm, next.fogm, bp);
        let grip_next = if (LEVEL_COUNT - 5..=LEVEL_COUNT - 2).contains(&self.level) { &LEVELS[LEVEL_COUNT - 1] } else { next };
        let grip_level = lerp((1.0 - 0.18 * d_cur) * cur.gripm, (1.0 - 0.18 * d_next) * grip_next.gripm, bp).clamp(0.5, 1.0);

        apply_level_pal(&mut env_cur, &pal, fogm, grip_level);
        apply_level_pal(&mut env_next, &pal, fogm, grip_level);
        let mut env = env_cur.staged(&env_next, bc, bp);

        // precipitazioni/nuvole smorzate: transizione morbida
        let precip_target = env.rain.max(env.hail).max(env.snowfall).clamp(0.0, 1.0);
        let k_prec = 1.0 - (-dt * 1.8).exp();
        self.dyn_weather.precip_smooth = lerp(self.dyn_weather.precip_smooth, precip_target, k_prec);
        let sm = self.dyn_weather.precip_smooth;
        let scale = if precip_target > 0.001 { (sm / precip_target).clamp(0.20, 1.0) } else { 0.25 + 0.75 * (1.0 - k_prec) };
        env.rain *= scale;
        env.hail *= scale;
        env.snowfall *= scale;
        env.cloud_cover = env.cloud_cover.max(0.18 + 0.62 * sm);
        env.cloud_a = (env.cloud_a * (0.70 + 0.30 * scale)).clamp(0.0, 1.0);
        env.storm *= scale;

        // visibilità/nebbia graduale
        let fog_target = (1.0 + 0.60 * sm + 0.30 * (1.0 - env.light)).clamp(0.85, 1.9);
        let k_fog = 1.0 - (-dt * 0.8).exp();
        self.dyn_weather.fog_mult = lerp(self.dyn_weather.fog_mult, fog_target, k_fog);
        env.fog_density *= self.dyn_weather.fog_mult;

        // asfalto bagnato: si bagna più in fretta di quanto asciughi
        let wet_target = (env.rain + env.hail * 0.7 + env.snowfall * 0.35).clamp(0.0, 1.0);
        let wet_rate = if wet_target > self.dyn_weather.road_wetness { 0.45 } else { 0.06 };
        let k_wet = 1.0 - (-dt * wet_rate).exp();
        self.dyn_weather.road_wetness = lerp(self.dyn_weather.road_wetness, wet_target, k_wet);

        // aderenza influenzata da bagnato/neve su asfalto (smorzata)
        let grip_loss = (self.dyn_weather.road_wetness * 0.22 + env.snow_cover * 0.16 + sm * 0.06).clamp(0.0, 0.42);
        let gm_target = (1.0 - grip_loss).clamp(0.58, 1.0);
        let k_g = 1.0 - (-dt * 0.9).exp();
        self.dyn_weather.grip_mult = lerp(self.dyn_weather.grip_mult, gm_target, k_g);
        env.grip = (env.grip * self.dyn_weather.grip_mult).clamp(0.15, 1.0);

        self.weather = if b < 0.5 { weather_from_idx(cur.weather) } else { weather_from_idx(next.weather) };
        env
    }

    fn sync_dynamic_weather(&mut self, hard: bool) {
        let p = self.level_progress();
        let cur = &LEVELS[self.level - 1];
        let sunny = is_valley_level(&LEVELS[self.level - 1]) || is_rally_level(&LEVELS[self.level - 1]); // meteo fisso
        let next_idx = if self.level < LEVEL_COUNT && !sunny { self.level + 1 } else { self.level };
        let next = &LEVELS[next_idx - 1];
        let (bc, bp) = weather_phases(p);
        let b = bp;
        self.dyn_weather.blend = b;
        let env_cur = weather_from_idx(cur.weather).env();
        let env_next = weather_from_idx(next.weather).env();
        let env_mix = env_cur.staged(&env_next, bc, bp);
        let wet_target = (env_mix.rain + env_mix.hail * 0.7 + env_mix.snowfall * 0.35).clamp(0.0, 1.0);
        let precip_target = env_mix.rain.max(env_mix.hail).max(env_mix.snowfall).clamp(0.0, 1.0);
        if hard {
            self.dyn_weather.road_wetness = wet_target;
            self.dyn_weather.precip_smooth = precip_target;
            self.dyn_weather.fog_mult = 1.0;
            self.dyn_weather.grip_mult = 1.0;
        } else {
            self.dyn_weather.road_wetness = lerp(self.dyn_weather.road_wetness, wet_target, 0.35);
            self.dyn_weather.precip_smooth = lerp(self.dyn_weather.precip_smooth, precip_target, 0.35);
        }
        self.weather = if b < 0.5 { weather_from_idx(cur.weather) } else { weather_from_idx(next.weather) };
    }

    fn new(audio: AudioBank) -> Self {
        let lv = level_info(1);
        let track = build_track(&lv);
        let n = track.len();
        let track_len = n as f32 * SEG_LEN;
        let depth = 1.0 / ((FOV_DEG * 0.5).to_radians().tan());
        let player_z = CAM_H * depth;
        let mut rng: u32 = 0x9E37_79B9;

        let mut rain = Vec::with_capacity(RAIN_DROPS);
        for _ in 0..RAIN_DROPS {
            rain.push(Flake {
                x: rnd(&mut rng),
                y: rnd(&mut rng),
                spd: 0.9 + rnd(&mut rng) * 0.6,
                len: 0.02 + rnd(&mut rng) * 0.03,
                phase: 0.0,
                gy: 1.0,
                t: -1.0,
            });
        }
        let mut hail = Vec::with_capacity(HAIL_COUNT);
        for _ in 0..HAIL_COUNT {
            hail.push(Flake {
                x: rnd(&mut rng),
                y: rnd(&mut rng),
                spd: 1.7 + rnd(&mut rng) * 0.9,
                len: 0.03 + rnd(&mut rng) * 0.02,
                phase: 0.0,
                gy: 0.56 + rnd(&mut rng) * 0.42,
                t: -1.0,
            });
        }
        let mut snow = Vec::with_capacity(SNOW_COUNT);
        for _ in 0..SNOW_COUNT {
            snow.push(Flake {
                x: rnd(&mut rng),
                y: rnd(&mut rng),
                spd: 0.07 + rnd(&mut rng) * 0.20,
                len: 1.0 + rnd(&mut rng) * 2.6,
                phase: rnd(&mut rng) * 6.28,
                gy: 1.0,
                t: -1.0,
            });
        }
        let mut leaves = Vec::with_capacity(LEAF_COUNT);
        for _ in 0..LEAF_COUNT {
            leaves.push(Leaf {
                x: rnd(&mut rng),
                y: 0.5 + rnd(&mut rng) * 0.45,
                vx: 0.0,
                vy: 0.02 + rnd(&mut rng) * 0.05,
                rot: rnd(&mut rng) * 360.0,
                spin: (rnd(&mut rng) - 0.5) * 500.0,
                size: 2.5 + rnd(&mut rng) * 3.0,
                kind: if rnd(&mut rng) < 0.55 { 0 } else { 1 },
            });
        }
        let mut stars = Vec::with_capacity(STAR_COUNT);
        for _ in 0..STAR_COUNT {
            stars.push((rnd(&mut rng), rnd(&mut rng) * 0.48, 0.4 + rnd(&mut rng) * 0.6));
        }
        let mut clouds = Vec::with_capacity(CLOUD_COUNT);
        for _ in 0..CLOUD_COUNT {
            clouds.push(Cloud {
                x: rnd(&mut rng),
                y: 0.03 + rnd(&mut rng) * 0.33,
                scale: 0.6 + rnd(&mut rng) * 0.9,
                variant: ((rnd(&mut rng) * 3.0) as usize).min(2),
                layer: 0.3 + rnd(&mut rng) * 0.7,
            });
        }

        // texture procedurali (generate una sola volta all'avvio)
        let atlas = build_atlas();
        let fx = build_fx();
        let car_tex = [gen_car(0.0).to_texture(), gen_car(0.5).to_texture(), gen_car(1.0).to_texture()];
        let cloud_tex = gen_clouds().to_texture();
        let wheel_tex = gen_wheels().to_texture();
        // 4 stili x 4 livelli di parallasse + skyline: generati una volta sola.
        // Il quarto stile e' il deserto di dune; il cambio livello sceglie solo
        // l'indice, nessuna texture viene rigenerata.
        let mk = |style: u8| {
            let sn = |v: f32| if style == 0 { v } else { 5.0 };
            let o = style as u32 * 1000;
            [
                gen_mountain(50 + o, 0.66, sn(0.50), 0.40, style).to_texture(),
                gen_mountain(100 + o, 0.58, sn(0.62), 0.30, style).to_texture(),
                gen_mountain(200 + o, 0.55, sn(0.80), 0.24, style).to_texture(),
                gen_mountain(300 + o, 0.50, 5.0, 0.18, style).to_texture(),
            ]
        };
        // quinto set: catene lontane coperte di neve sulle vette (Vette innevate)
        let mk_snowy = || {
            [
                gen_mountain(4050, 0.66, 0.38, 0.40, 0).to_texture(),
                gen_mountain(4100, 0.58, 0.42, 0.30, 0).to_texture(),
                gen_mountain(4200, 0.55, 0.50, 0.24, 0).to_texture(),
                gen_mountain(4300, 0.50, 5.0, 0.18, 0).to_texture(),
            ]
        };
        let mount_tex = [mk(0), mk(1), mk(2), mk(3), mk_snowy()];
        let (sky_body, sky_win) = gen_skyline(77);
        let skyline_tex = sky_body.to_texture();
        let skyline_win = sky_win.to_texture();

        // rivali: la stessa carrozzeria anni '90 in cinque colori, piu' la
        // vista frontale usata dallo specchietto per le auto in avvicinamento.
        let mut traffic_tex = Vec::with_capacity(VARIANTS.len());
        let mut traffic_front = Vec::with_capacity(VARIANTS.len());
        for (cls, paint) in VARIANTS.iter() {
            let body = match cls {
                VClass::Van => gen_van(*paint, false),
                VClass::Truck => gen_van(*paint, true),
                _ => gen_car_colored(0.5, *paint),
            };
            traffic_tex.push(body.to_texture());
            traffic_front.push(gen_car_front(*paint).to_texture());
        }

        let traffic = Vec::with_capacity(TRAFFIC_MAX);
        let wx0 = weather_from_idx(lv.data.weather);
        let mut env0 = wx0.env();
        apply_level(&mut env0, &lv);
        let level_goal = track_len * lv.laps;
        let hud_title = level_title(&lv);
        let chal = challenge_plan(&lv, track_len);
        let unlocked = load_unlocked();

        let mut game = Game {
            track,
            track_len,
            depth,
            player_z,
            position: 0.0,
            speed: 0.0,
            player_x: 0.0,
            lat_v: 0.0,
            braking: false,
            shake: 0.0,
            rpm: 0.2,
            gear: 1,
            gust: 0.0,
            steer_vis: 0.0,
            wheel_phase: 0.0,
            weather: wx0,
            env: env0,
            time: 0.0,
            bg_scroll: 0.0,
            rain,
            hail,
            snow,
            leaves,
            stars,
            clouds,
            spray: Vec::with_capacity(SPRAY_MAX),
            spray_head: 0,
            spray_acc: 0.0,
            rng,
            atlas,
            fx,
            car_tex,
            cloud_tex,
            mount_tex,
            skyline_tex,
            skyline_win,
            wheel_tex,
            traffic,
            traffic_spawn: 2.0,
            traffic_tex,
            traffic_front,
            audio,
            lightning_cd: 2.5,
            flash: 0.0,
            bolt: Vec::with_capacity(12),
            bolt_life: 0.0,
            thunder_timer: 0.0,
            level: 1,
            lv,
            level_dist: 0.0,
            level_goal,
            banner: 3.5,
            banner_sub: "",
            hud_title,
            mount_cur: scenery_set(lv.data),
            mount_prev: scenery_set(lv.data),
            city_cur: lv.data.city,
            city_prev: lv.data.city,
            mount_fade: 1.0,
            bump_v: 0.0,
            hit_flash: 0.0,
            sparks: Vec::with_capacity(SPARK_MAX),
            spark_head: 0,
            mode: Mode::Menu,
            paused_mode: Mode::Playing,
            has_run: false,
            menu_sel: 0,
            #[cfg(debug_assertions)]
            debug_level: 1,
            #[cfg(debug_assertions)]
            debug_freeze_timer: false,
            #[cfg(debug_assertions)]
            debug_no_timer: false,
            unlocked,
            quit: false,
            chal,
            time_left: chal.start_time,
            cp_idx: 0,
            cp_flash: 0.0,
            cp_added: 0.0,
            level_time: 0.0,
            fail_reason: "",
            credits: CREDITS_START,
            game_over: false,
            fail_timer: 0.0,
            clear_timer: 0.0,
            clear_bonus: 0,
            score: 0,
            damage: 0.0,
            yaw: 0.0,
            yaw_v: 0.0,
            skid: 0.0,
            off_t: 0.0,
            barrier_cd: 0.0,
            obstacle_cd: 0.0,
            hit_stun: 0.0,
            debris: Vec::with_capacity(DEBRIS_MAX),
            debris_head: 0,
            debris_acc: 0.0,
            cones: Vec::with_capacity(CONE_MAX),
            cone_head: 0,
            env_base: env0,
            tun_t: 0.0,
            cur_feat: 0,
            cur_slick: NO_SLICK,
            slick_t: 0.0,
            slick_kind: 0,
            horn_cd: 3.0,
            bridge_col: rgb(46, 88, 104),
            dyn_weather: DynamicWeather::new(1),
        };
        // inizializza stato bagnato/visibilità in base al meteo di partenza
        game.sync_dynamic_weather(true);
        game.seed_traffic();
        game
    }

    fn seed_traffic(&mut self) {
        self.traffic.clear();
        let n = self.lv.traffic_cap.min(4);
        for i in 0..n {
            let lane = if i % 2 == 0 { -LANE_W } else { LANE_W };
            let gap = 6500.0 + i as f32 * 5600.0 + rnd(&mut self.rng) * 1300.0;
            let pos = (self.position + self.player_z + gap).rem_euclid(self.track_len);
            let kind = pick_variant(&mut self.rng, false);
            let speed = cruise_speed(kind, &mut self.rng, &self.lv);
            self.traffic.push(TrafficCar {
                pos,
                lane,
                lane_target: lane,
                speed,
                kind,
                behind: false,
                indicator: 0.0,
                hit_cd: 0.0,
                cruise: speed,
                lat_v: 0.0,
                honk_t: 0.0,
                honk_cd: 0.0,
            });
        }
    }

    /// Cambio livello: nuova pista, palette e meteo di partenza. Le texture sono
    /// gia' in memoria: costa una ricostruzione del tracciato e nulla di piu'.
    fn set_level(&mut self, n: usize, sub: &'static str) {
        let lv = level_info(n);
        if scenery_set(lv.data) != scenery_set(self.lv.data) || lv.data.city != self.lv.data.city {
            self.mount_prev = self.mount_cur;
            self.city_prev = self.city_cur;
            self.mount_fade = 0.0;
        }
        self.mount_cur = scenery_set(lv.data);
        self.city_cur = lv.data.city;
        self.lv = lv;
        self.level = lv.n;
        self.track = build_track(&lv);
        self.track_len = self.track.len() as f32 * SEG_LEN;
        self.position = 0.0;
        self.level_dist = 0.0;
        self.level_goal = self.track_len * lv.laps;
        self.weather = weather_from_idx(lv.data.weather);
        self.lightning_cd = 2.5;
        self.hud_title = level_title(&lv);
        self.banner = 3.5;
        self.banner_sub = sub;
        self.traffic_spawn = 1.5;
        self.seed_traffic();
        self.bridge_col = match surface_of(&lv, 0.0) {
            Surface::Sand => rgb(112, 86, 62),
            Surface::Snow => rgb(150, 178, 198),
            Surface::Concrete => rgb(52, 86, 108),
            Surface::Grass => rgb(46, 88, 104),
        };
        self.chal = challenge_plan(&lv, self.track_len);
        self.time_left = self.chal.start_time;
        self.cp_idx = 0;
        self.cp_flash = 0.0;
        self.cp_added = 0.0;
        self.level_time = 0.0;
        self.hit_flash = 0.0;
        self.flash = 0.0;
        self.fail_timer = 0.0;
        self.game_over = false;
        self.player_x = 0.0;
        self.lat_v = 0.0;
        self.bump_v = 0.0;
        self.off_t = 0.0;
        self.yaw = 0.0;
        self.yaw_v = 0.0;
        self.skid = 0.0;
        self.shake = 0.0;
        self.hit_stun = 0.0;
        self.barrier_cd = 0.0;
        self.obstacle_cd = 0.0;
        self.spark_head = 0;
        self.sparks.clear();
        self.spray_head = 0;
        self.spray.clear();
        self.spray_acc = 0.0;
        self.debris_head = 0;
        self.debris.clear();
        self.debris_acc = 0.0;
        self.cone_head = 0;
        self.cones.clear();
        self.cur_feat = 0;
        self.cur_slick = NO_SLICK;
        self.slick_t = 0.0;
        self.slick_kind = 0;
        self.tun_t = 0.0;
        self.audio.reset_level_audio();
        // mantieni il clock cumulativo, ma riallinea la dinamica meteo al livello
        self.sync_dynamic_weather(false);
        // reimposta base env al meteo corrente del livello (il blend evolve durante la corsa)
        let mut env0 = self.weather.env();
        apply_level(&mut env0, &self.lv);
        self.env_base = env0;
    }

    fn difficulty(&self) -> f32 {
        level_d(self.level)
    }

    fn reset_car(&mut self) {
        self.speed = 0.0;
        self.player_x = 0.0;
        self.lat_v = 0.0;
        self.bump_v = 0.0;
        self.damage = 0.0;
        self.off_t = 0.0;
    }

    /// Reset completo di partita e livello (tracciato, timer, checkpoint,
    /// ostacoli/chiazze e audio), condiviso da avvio normale e debug.
    fn start_level_run(&mut self, level: usize) {
        let level = level.clamp(1, LEVEL_COUNT);
        self.has_run = true;
        self.score = 0;
        self.credits = CREDITS_START;
        self.game_over = false;
        self.reset_car();
        self.dyn_weather = DynamicWeather::new(level);
        self.mode = Mode::Playing;
        self.set_level(level, "");
    }

    /// Nuova partita dal livello scelto (limitato ai livelli gia' sbloccati).
    fn start_run(&mut self, level: usize) {
        #[cfg(debug_assertions)]
        {
            self.debug_no_timer = false;
        }
        self.start_level_run(level.clamp(1, self.unlocked));
    }

    #[cfg(debug_assertions)]
    fn start_debug_level(&mut self, level: usize) {
        self.debug_freeze_timer = false;
        self.debug_no_timer = true;
        self.start_level_run(level.clamp(1, LEVEL_COUNT));
    }


    fn retry_level(&mut self) {
        self.reset_car();
        self.game_over = false;
        self.fail_timer = 0.0;
        self.mode = Mode::Playing;
        let n = self.level;
        self.set_level(n, "Riprova!");
    }

    fn advance_level(&mut self) {
        if self.level >= LEVEL_COUNT {
            // campionato finito: si torna al menu, la partita e' conclusa
            self.has_run = false;
            self.mode = Mode::Menu;
            self.menu_sel = 0;
            return;
        }
        self.damage *= 0.75; // officina tra un livello e l'altro
        self.speed = 0.0;
        self.mode = Mode::Playing;
        let n = self.level + 1;
        self.set_level(n, "");
    }

    /// Sconfitta del livello. Con crediti > 0 se ne consuma uno e il livello
    /// riparte da capo (timer e checkpoint freschi); a 0 crediti e' Game Over.
    /// Chiamata ignorata se non si sta giocando: nessun doppio addebito, nessun loop.
    fn fail_level(&mut self, reason: &'static str) {
        if self.mode != Mode::Playing {
            return;
        }
        self.fail_reason = reason;
        self.fail_timer = 0.0;
        self.speed = 0.0;
        if self.credits > 0 {
            self.credits -= 1;
            self.game_over = false;
        } else {
            self.game_over = true;
        }
        self.mode = Mode::Failed;
    }

    /// Fine partita (Game Over): si torna al menu; la prossima partita riparte con crediti pieni.
    fn end_run(&mut self) {
        self.has_run = false;
        self.game_over = false;
        self.mode = Mode::Menu;
        self.menu_sel = 0;
    }

    fn finish_level(&mut self) {
        self.mode = Mode::LevelClear;
        self.clear_timer = 0.0;
        self.clear_bonus = (self.time_left.max(0.0) * 100.0) as u32 + 1000 * self.level as u32;
        self.score += self.clear_bonus;
        let next = (self.level + 1).min(LEVEL_COUNT);
        if next > self.unlocked {
            self.unlocked = next;
            save_unlocked(next);
        }
    }

    /// Timer, checkpoint e condizioni di sconfitta (solo in partita vera).
    fn update_challenge(&mut self, dt: f32) {
        self.level_time += dt;
        self.cp_flash = (self.cp_flash - dt).max(0.0);
        #[cfg(debug_assertions)]
        if is_key_pressed(KeyCode::T) {
            self.time_left += 30.0;
        }
        #[cfg(debug_assertions)]
        if is_key_pressed(KeyCode::F6) {
            self.debug_freeze_timer = !self.debug_freeze_timer;
        }
        // fuori strada il tempo scorre piu' in fretta; molto fuori, ancora di piu'
        let deep = ((self.player_x.abs() - 2.0) / 0.8).clamp(0.0, 1.0);
        #[cfg(debug_assertions)]
        let drain = if self.debug_freeze_timer || self.debug_no_timer { 0.0 } else { dt * (1.0 + self.off_t * (0.8 + deep)) };
        #[cfg(not(debug_assertions))]
        let drain = dt * (1.0 + self.off_t * (0.8 + deep));
        self.time_left -= drain;
        if deep > 0.0 {
            self.damage = (self.damage + 0.02 * deep * dt).min(1.0);
        }
        let next_d = (self.cp_idx + 1) as f32 * self.chal.interval;
        if self.level_dist >= next_d {
            self.cp_idx += 1;
            if self.cp_idx >= self.chal.n_cp {
                self.finish_level();
                return;
            }
            self.time_left += self.chal.cp_bonus;
            self.cp_added = self.chal.cp_bonus;
            self.cp_flash = 2.5;
            self.damage = (self.damage - 0.08).max(0.0);
            self.score += 250;
        }
        #[cfg(debug_assertions)]
        let time_expired = !self.debug_no_timer && self.time_left <= 0.0;
        #[cfg(not(debug_assertions))]
        let time_expired = self.time_left <= 0.0;
        if time_expired {
            self.time_left = 0.0;
            self.fail_level("TEMPO SCADUTO");
        } else if self.damage >= 1.0 {
            self.fail_level("AUTO DISTRUTTA");
        }
    }

    fn on_escape(&mut self) {
        match self.mode {
            Mode::Menu => {
                if self.has_run {
                    self.mode = self.paused_mode;
                }
            }
            m => {
                self.paused_mode = m;
                self.mode = Mode::Menu;
                self.menu_sel = 0;
            }
        }
    }

    fn update_menu(&mut self) {
        let (items, count) = menu_items(self.has_run, self.unlocked);
        #[cfg(debug_assertions)]
        let total = count + 1;
        #[cfg(not(debug_assertions))]
        let total = count;
        let up = is_key_pressed(KeyCode::Up) || is_key_pressed(KeyCode::W);
        let down = is_key_pressed(KeyCode::Down) || is_key_pressed(KeyCode::S);
        if up {
            self.menu_sel = (self.menu_sel + total - 1) % total;
        }
        if down {
            self.menu_sel = (self.menu_sel + 1) % total;
        }
        self.menu_sel = self.menu_sel.min(total - 1);
        #[cfg(debug_assertions)]
        if self.menu_sel == count {
            // Voce debug: frecce sinistra/destra (o A/D) cambiano il livello.
            let prev = is_key_pressed(KeyCode::Left) || is_key_pressed(KeyCode::A);
            let next = is_key_pressed(KeyCode::Right) || is_key_pressed(KeyCode::D);
            if prev {
                self.debug_level = if self.debug_level <= 1 { LEVEL_COUNT } else { self.debug_level - 1 };
            }
            if next {
                self.debug_level = if self.debug_level >= LEVEL_COUNT { 1 } else { self.debug_level + 1 };
            }
        }
        if is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::Space) {
            #[cfg(debug_assertions)]
            if self.menu_sel == count {
                let lvl = self.debug_level.clamp(1, LEVEL_COUNT);
                self.start_debug_level(lvl);
                self.audio.set_offroad(0.0, get_frame_time());
                return;
            }
            let item = items[self.menu_sel];
            match item {
                MenuItem::Continue => self.mode = self.paused_mode,
                MenuItem::NewGame => self.start_run(1),
                MenuItem::Resume => self.start_run(self.unlocked),
                MenuItem::Quit => self.quit = true,
            }
        }
        self.audio.set_offroad(0.0, get_frame_time());
    }

    /// (centro x, base y, larghezza, altezza) dell'auto a schermo
    fn car_geom(w: f32, h: f32) -> (f32, f32, f32, f32) {
        let cw = w * 0.25;
        let ch = cw * 96.0 / 160.0;
        (w * 0.5, h * 0.925, cw, ch)
    }

    // -----------------------------------------------------------------
    fn try_spawn_traffic(&mut self, behind: bool) {
        if self.traffic.len() >= self.lv.traffic_cap {
            return;
        }
        let len = self.track_len;
        let player_front = (self.position + self.player_z) % len;
        let gap = if behind {
            -(4200.0 + rnd(&mut self.rng) * 4800.0)
        } else {
            6500.0 + rnd(&mut self.rng) * 24000.0
        };
        let pos = (player_front + gap).rem_euclid(len);
        let lane = if behind {
            let side = if self.player_x >= 0.0 { -LANE_W } else { LANE_W };
            let taken = self
                .traffic
                .iter()
                .any(|c| (c.lane - side).abs() < 0.35 && signed_gap(c.pos, pos, len).abs() < 2400.0);
            if taken {
                -side
            } else {
                side
            }
        } else if rnd(&mut self.rng) < 0.5 {
            -LANE_W
        } else {
            LANE_W
        };
        let blocked = self
            .traffic
            .iter()
            .any(|c| (c.lane - lane).abs() < 0.35 && signed_gap(c.pos, pos, len).abs() < 2200.0);
        if blocked {
            return;
        }
        let kind = pick_variant(&mut self.rng, behind);
        let speed = if behind {
            (self.speed + 1500.0 + rnd(&mut self.rng) * 1800.0).min(MAX_SPEED * 1.15)
        } else {
            cruise_speed(kind, &mut self.rng, &self.lv)
        };
        self.traffic.push(TrafficCar {
            pos,
            lane,
            lane_target: lane,
            speed,
            kind,
            behind,
            indicator: if behind { 0.25 } else { 0.0 },
            hit_cd: 0.0,
            cruise: speed,
            lat_v: 0.0,
            honk_t: 0.0,
            honk_cd: 0.0,
        });
    }

    fn resolve_collisions(&mut self, dt: f32) {
        let len = self.track_len;
        let n = self.traffic.len();

        // ---- traffico <-> traffico ----
        for i in 0..n {
            for j in (i + 1)..n {
                let mut a = traffic_body(&self.traffic[i]);
                let mut b = traffic_body(&self.traffic[j]);
                let dz = signed_gap(self.traffic[j].pos, self.traffic[i].pos, len);
                let (cw, cl) = ((a.w + b.w) * 0.5, (a.len + b.len) * 0.5);
                let Some(dz) = contact_dz(dz, b.x - a.x, a.vz, b.vz, dt, cw, cl) else {
                    continue;
                };
                b.z = dz;
                let (avx, bvx) = (a.vx, b.vx);
                if resolve_collision(&mut a, &mut b).is_some() {
                    apply_traffic(&mut self.traffic[i], &a, 0.0, avx, len);
                    apply_traffic(&mut self.traffic[j], &b, dz, bvx, len);
                }
            }
        }

        // ---- giocatore <-> traffico ----
        let pz = (self.position + self.player_z) % len;
        for i in 0..n {
            let mut a = Body {
                z: 0.0,
                x: self.player_x,
                vz: self.speed,
                vx: self.lat_v + self.bump_v,
                mass: 1.25,
                damp: 0.32,
                xmin: -EDGE_LIMIT,
                xmax: EDGE_LIMIT,
                w: CAR_W,
                len: CAR_LEN,
            };
            let mut b = traffic_body(&self.traffic[i]);
            let dz = signed_gap(self.traffic[i].pos, pz, len);
            let (cw, cl) = ((a.w + b.w) * 0.5, (a.len + b.len) * 0.5);
            let Some(dz) = contact_dz(dz, b.x - a.x, a.vz, b.vz, dt, cw, cl) else {
                continue;
            };
            b.z = dz;
            let (avx, bvx) = (a.vx, b.vx);
            if let Some(imp) = resolve_collision(&mut a, &mut b) {
                self.position = (self.position + a.z).rem_euclid(len);
                self.speed = a.vz.clamp(0.0, MAX_SPEED);
                self.player_x = a.x;
                self.bump_v = (self.bump_v + (a.vx - avx) * (1.0 + 1.5 * imp.strength)).clamp(-4.0, 4.0);
                apply_traffic(&mut self.traffic[i], &b, dz, bvx, len);
                if self.traffic[i].hit_cd <= 0.0 {
                    self.traffic[i].hit_cd = 0.30;
                    self.on_player_hit(&imp, 1.0);
                }
            }
        }
    }

    /// Effetti di un urto contro auto, guardrail o ostacoli: vibrazione, lampo ai
    /// bordi, scintille, sbandata con perdita di controllo, danni e penalita' di
    /// tempo (solo in partita vera). `dmg_k` scala i danni per tipo di urto.
    fn on_player_hit(&mut self, imp: &Impact, dmg_k: f32) {
        let s = imp.strength;
        let (cx, by, cw, ch) = Game::car_geom(screen_width(), screen_height());
        self.shake = self.shake.max(0.25 + 0.65 * s);
        self.hit_flash = self.hit_flash.max(0.35 + 0.65 * s);
        self.yaw_v += spin_kick(imp.nx, s);
        self.skid = self.skid.max(0.35 + 0.9 * s);
        self.audio.crash(0.35 + 0.6 * s);
        if self.mode == Mode::Playing {
            // urti ravvicinati si sommano: stordimento ancora attivo = effetto maggiorato
            let rep = 1.0 + (self.hit_stun / 2.5).clamp(0.0, 1.0);
            self.hit_stun = (self.hit_stun + (1.2 + 1.5 * s) * dmg_k).min(4.0);
            self.damage = (self.damage + (0.08 + 0.18 * s) * dmg_k * rep).min(1.0);
            let dd = self.difficulty();
            // taglio netto di velocita' + contraccolpo laterale + sbandata extra
            let cut = ((0.28 + 0.45 * s) * (0.9 + 0.5 * dd) * dmg_k * rep).clamp(0.0, 0.85);
            self.speed *= 1.0 - cut;
            self.lat_v -= imp.nx * (0.8 + 1.8 * s) * dmg_k;
            self.yaw_v += spin_kick(imp.nx, s) * 0.6 * dmg_k;
            let penalty = hit_time_penalty(s, self.difficulty()) * dmg_k * rep;
            #[cfg(debug_assertions)]
            if !self.debug_freeze_timer && !self.debug_no_timer {
                self.time_left -= penalty;
            }
            #[cfg(not(debug_assertions))]
            {
                self.time_left -= penalty;
            }
        }
        let count = 5 + (22.0 * s) as usize;
        for _ in 0..count {
            let side = if imp.lateral {
                imp.nx
            } else if rnd(&mut self.rng) < 0.5 {
                -1.0
            } else {
                1.0
            };
            let life = 0.25 + rnd(&mut self.rng) * 0.35;
            let k = 0.5 + s;
            // tamponati da dietro le scintille schizzano piu' in alto
            let up = if !imp.lateral && imp.nz < 0.0 { 1.4 } else { 1.0 };
            let sp = Spark {
                x: cx + side * cw * 0.40 + (rnd(&mut self.rng) - 0.5) * cw * 0.14,
                y: by - ch * (0.10 + rnd(&mut self.rng) * 0.25),
                vx: side * (60.0 + rnd(&mut self.rng) * 220.0) * k,
                vy: -(40.0 + rnd(&mut self.rng) * 240.0) * k * up,
                life,
                max_life: life,
            };
            if self.sparks.len() < SPARK_MAX {
                self.sparks.push(sp);
            } else {
                self.sparks[self.spark_head] = sp;
                self.spark_head = (self.spark_head + 1) % SPARK_MAX;
            }
        }
    }

    fn strike_lightning(&mut self) {
        let mut s = self.rng ^ 0x5EED_1234;
        self.bolt.clear();
        let mut x = 0.18 + rnd(&mut s) * 0.62;
        let mut y = 0.03;
        self.bolt.push((x, y));
        for _ in 0..9 {
            x = (x + (rnd(&mut s) - 0.5) * 0.15).clamp(0.02, 0.98);
            y += 0.05 + rnd(&mut s) * 0.028;
            self.bolt.push((x, y));
        }
        self.flash = 1.0;
        self.bolt_life = 0.30;
        self.thunder_timer = 0.4 + rnd(&mut self.rng) * 0.8;
        self.lightning_cd = 3.5 + rnd(&mut self.rng) * 8.0;
    }

    fn update_traffic(&mut self, dt: f32) {
        let len = self.track_len;
        let player_front = (self.position + self.player_z) % len;
        let player_speed = self.speed;
        let player_x = self.player_x;
        let n = self.traffic.len();
        let nseg = self.track.len();
        self.horn_cd = (self.horn_cd - dt).max(0.0);

        for i in 0..n {
            let spec = vspec(VARIANTS[self.traffic[i].kind].0);
            let pos_i = self.traffic[i].pos;
            let lane_i = self.traffic[i].lane;
            let mut leader_gap = f32::MAX;
            let mut leader_speed = 0.0;
            let mut other_gap = f32::MAX;
            for j in 0..n {
                if i == j {
                    continue;
                }
                let other = &self.traffic[j];
                let g = signed_gap(other.pos, pos_i, len);
                if g > 40.0 {
                    let dl = (other.lane - lane_i).abs();
                    if dl < 0.35 {
                        if g < leader_gap {
                            leader_gap = g;
                            leader_speed = other.speed;
                        }
                    } else if dl < 1.2 && g < other_gap {
                        other_gap = g;
                    }
                }
            }

            let car = &mut self.traffic[i];
            car.hit_cd = (car.hit_cd - dt).max(0.0);
            let gap = signed_gap(car.pos, player_front, len);
            // dopo un urto la velocita' torna gradualmente a quella di crociera
            let mut target_speed = if car.behind {
                car.speed
            } else {
                car.speed + (car.cruise - car.speed) * (1.0 - (-0.8 * dt).exp())
            };

            if car.behind {
                let desired = (player_speed + 1100.0).max(car.speed).min(MAX_SPEED * 1.15);
                if car.speed < desired {
                    target_speed = (car.speed + ACCEL * 0.55 * dt).min(desired);
                }
                if gap > -3600.0 {
                    let side = if player_x > 0.08 {
                        -LANE_W
                    } else if player_x < -0.08 {
                        LANE_W
                    } else if car.lane >= 0.0 {
                        LANE_W
                    } else {
                        -LANE_W
                    };
                    car.lane_target = side;
                    car.indicator = (car.indicator + dt * 2.0).min(1.0);
                }
                if gap > 1000.0 {
                    car.behind = false;
                    car.indicator = 0.0;
                }
            }

            // sorpasso o frenata: i piu' aggressivi superano se la corsia accanto e' libera
            let lane_free = other_gap > 2600.0;
            let trigger = 1700.0 + spec.aggr * 1800.0;
            if leader_gap < trigger {
                let other_lane = if lane_i >= 0.0 { -LANE_W } else { LANE_W };
                if lane_free && (spec.aggr > 0.2 || leader_gap < 1700.0) {
                    car.lane_target = other_lane;
                    if leader_gap < 650.0 {
                        target_speed = target_speed.min(leader_speed * 0.96);
                    }
                } else if leader_gap < 1700.0 {
                    target_speed = target_speed.min(leader_speed * 0.96);
                }
            }

            // ostacoli in corsia: cambia corsia in anticipo, se non puo' rallenta
            let si = (car.pos / SEG_LEN) as usize % nseg;
            let sgn: i8 = if car.lane_target < 0.0 { -1 } else { 1 };
            let (mut blk, mut blk_other) = (false, false);
            for k in 1..=14usize {
                let b = self.track[(si + k) % nseg].block;
                if b == 2 || b == sgn {
                    blk = true;
                }
                if b == 2 || b == -sgn {
                    blk_other = true;
                }
            }
            if blk {
                if !blk_other && lane_free {
                    car.lane_target = if sgn < 0 { LANE_W } else { -LANE_W };
                } else {
                    target_speed = target_speed.min(2600.0);
                }
            }

            // clacson di chi sta per sorpassare (raro, con pausa globale: niente spam)
            car.honk_t = (car.honk_t - dt).max(0.0);
            car.honk_cd = (car.honk_cd - dt).max(0.0);
            if car.behind
                && gap > -3300.0
                && gap < -800.0
                && (car.lane - player_x).abs() < 0.9
                && car.honk_cd <= 0.0
                && self.horn_cd <= 0.0
                && rnd(&mut self.rng) < dt * 1.6
            {
                car.honk_t = 1.0;
                car.honk_cd = 12.0;
                self.horn_cd = 5.0 + rnd(&mut self.rng) * 5.0;
                let near = ((3300.0 + gap) / 2500.0).clamp(0.0, 1.0);
                self.audio.horn(spec.mass > 1.5, 0.35 + 0.45 * near);
            }

            car.speed = target_speed.clamp(0.0, MAX_SPEED * 1.2);
            car.pos = (car.pos + car.speed * dt).rem_euclid(len);
            car.lane += car.lat_v * dt + (car.lane_target - car.lane) * (1.0 - (-2.8 * dt).exp());
            car.lat_v *= (-5.0 * dt).exp();
            car.lane = car.lane.clamp(-0.85, 0.85);

        }

        // urti giocatore <-> traffico e traffico <-> traffico
        self.resolve_collisions(dt);

        // riciclo: le auto troppo lontane spariscono, il Vec mantiene la capacita'
        self.traffic.retain(|c| {
            let g = signed_gap(c.pos, player_front, len);
            g > -8000.0 && g < 52000.0
        });

        self.traffic_spawn -= dt;
        if self.traffic_spawn <= 0.0 {
            self.traffic_spawn = 2.0 + rnd(&mut self.rng) * 3.2;
            let count = self.traffic.len();
            if count < self.lv.traffic_cap {
                let ahead = self
                    .traffic
                    .iter()
                    .filter(|c| signed_gap(c.pos, player_front, len) >= 0.0)
                    .count();
                let behind = count - ahead;
                let want_behind = player_speed > 2600.0 && behind < 3 && rnd(&mut self.rng) < 0.5;
                if want_behind {
                    self.try_spawn_traffic(true);
                } else if ahead < 6 {
                    self.try_spawn_traffic(false);
                }
            }
        }
    }

    // -----------------------------------------------------------------
    fn update(&mut self, dt: f32) {
        match self.mode {
            Mode::Failed => {
                let ok = is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::Space);
                if self.game_over {
                    if ok {
                        self.end_run();
                    }
                } else {
                    self.fail_timer += dt;
                    // riparte da solo dopo qualche secondo (o subito con INVIO)
                    if ok || self.fail_timer > 3.0 {
                        self.retry_level();
                    }
                }
            }
            Mode::LevelClear => {
                self.clear_timer += dt;
                if is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::Space) || self.clear_timer > 2.0 {
                    self.advance_level();
                }
            }
            _ => {}
        }
        let live = self.mode == Mode::Playing;
        let n = self.track.len();
        self.time += dt;
        let tt = self.time;

        // ---- meteo dinamico: progressione tappa + blend morbido verso il prossimo livello ----
        self.dyn_weather.advance_time(dt);
        let target = self.blended_level_env(dt);
        self.env_base = self.env_base.lerp(&target, 1.0 - (-dt * 1.2).exp());
        let tun_target = if self.cur_feat == 2 { 1.0 } else { 0.0 };
        self.tun_t += (tun_target - self.tun_t) * (1.0 - (-dt * 6.0).exp());
        let mut env = tunnel_env(&self.env_base, self.tun_t);
        // asfalto bagnato persistente (asciugatura lenta) anche se la pioggia cala
        let wet = self.dyn_weather.road_wetness;
        env.road_a = mix(env.road_a, shade(env.road_a, 0.62), wet * 0.55);
        env.road_b = mix(env.road_b, shade(env.road_b, 0.58), wet * 0.60);
        env.rumble_a = mix(env.rumble_a, shade(env.rumble_a, 0.82), wet * 0.30);
        env.rumble_b = mix(env.rumble_b, shade(env.rumble_b, 0.82), wet * 0.30);
        self.env = env;
        self.audio.set_tunnel(self.tun_t, dt);
        self.mount_fade = (self.mount_fade + dt * 0.8).min(1.0);
        self.banner = (self.banner - dt).max(0.0);
        self.hit_flash = (self.hit_flash - dt * 3.0).max(0.0);

        // ---- audio: mute rapido e volumi degli eventi atmosferici ----
        if is_key_pressed(KeyCode::N) {
            self.audio.toggle_mute();
        }
        self.audio.update(&self.env, dt);

        // ---- fulmini: lampo, poi tuono grave dopo un breve ritardo ----
        if self.env.storm > 0.5 {
            self.lightning_cd -= dt;
            if self.lightning_cd <= 0.0 {
                self.strike_lightning();
            }
        }
        if self.flash > 0.0 {
            self.flash = (self.flash - dt * 5.0).max(0.0);
        }
        if self.bolt_life > 0.0 {
            self.bolt_life = (self.bolt_life - dt).max(0.0);
        }
        if self.thunder_timer > 0.0 {
            self.thunder_timer -= dt;
            if self.thunder_timer <= 0.0 {
                self.audio.thunder(0.70 + rnd(&mut self.rng) * 0.30);
            }
        }

        // ---- raffiche di vento (con direzione che cambia lentamente) ----
        let gsin = 0.75 * (tt * 0.21 + 0.7).sin() + 0.35 * (tt * 1.3).sin() * (tt * 0.37).sin();
        self.gust = (self.env.wind * gsin).clamp(-1.0, 1.0);
        let gust = self.gust;

        // ---- input ----
        // a livello finito/fallito i comandi si spengono e l'auto frena da sola
        let up = live && (is_key_down(KeyCode::Up) || is_key_down(KeyCode::W));
        let down = !live || is_key_down(KeyCode::Down) || is_key_down(KeyCode::S);
        let left = live && (is_key_down(KeyCode::Left) || is_key_down(KeyCode::A));
        let right = live && (is_key_down(KeyCode::Right) || is_key_down(KeyCode::D));

        let pz_prev = (self.position + self.player_z) % self.track_len;
        let prev_idx = ((pz_prev / SEG_LEN) as usize) % n;

        // fuori strada l'aderenza crolla in fretta e torna con calma sull'asfalto
        let off = self.cur_feat == 0 && self.player_x.abs() > 1.0;
        let surf = surface_of(&self.lv, self.env.snow_cover);
        let off_rate = if off { 7.0 } else { 1.1 };
        self.off_t += ((if off { 1.0 } else { 0.0 }) - self.off_t) * (1.0 - (-off_rate * dt).exp());
        // chiazze scivolose: l'effetto entra in fretta e passa con calma
        let sk = self.cur_slick;
        let over = sk.kind != 0 && (self.player_x - sk.c).abs() < sk.half + 0.08;
        if over {
            self.slick_kind = sk.kind;
        }
        let sk_rate = if over { 9.0 } else { 1.6 };
        self.slick_t += ((if over { 1.0 } else { 0.0 }) - self.slick_t) * (1.0 - (-sk_rate * dt).exp());
        let (sk_grip, sk_drag) = slick_params(self.slick_kind);
        let grip = (self.env.grip * (1.0 - self.off_t * (1.0 - surf.grip())) * (1.0 - self.slick_t * (1.0 - sk_grip))).clamp(0.10, 1.0);
        // Aquaplaning leggero e recuperabile ad alta velocità (soprattutto sulle pozze).
        let aqua = if self.slick_kind == 4 && self.slick_t > 0.02 {
            let speed_k = ((self.speed - MAX_SPEED * 0.45) / (MAX_SPEED * 0.55)).clamp(0.0, 1.0);
            self.slick_t * speed_k
        } else {
            0.0
        };
        let grip = (grip * (1.0 - 0.28 * aqua)).clamp(0.10, 1.0);
        // guado: aderenza e velocita' leggermente ridotte
        let ford = is_rally_level(&self.lv.data) && matches!(rally_water(prev_idx, n), Some((_, _, true)));
        let grip = if ford { (grip * 0.82).max(0.10) } else { grip };
        if ford {
            self.speed -= self.speed * 0.12 * dt;
        }
        let x_prev = self.player_x;
        self.barrier_cd = (self.barrier_cd - dt).max(0.0);
        self.obstacle_cd = (self.obstacle_cd - dt).max(0.0);
        self.hit_stun = (self.hit_stun - dt * 0.8).max(0.0);
        let pct = (self.speed / MAX_SPEED).clamp(0.0, 1.0);

        // ---- velocita' (poca aderenza = accelerazione e frenata peggiori) ----
        if up {
            self.speed += ACCEL * (0.5 + 0.5 * grip) * (1.0 - 0.75 * (self.hit_stun / 2.5).clamp(0.0, 1.0)) * (1.0 - 0.4 * self.damage) * dt;
        } else if down {
            self.speed += BRAKE * (0.35 + 0.65 * grip) * dt;
        } else {
            self.speed += COAST * dt;
        }
        self.braking = down && self.speed > 100.0;

        // ---- sterzo: inerzia laterale, sovrasterzo, vento ----
        let steer = (right as i32 - left as i32) as f32;
        self.steer_vis += (steer - self.steer_vis) * (1.0 - (-14.0 * dt).exp());
        let ctrl = 1.0 - 0.8 * (self.skid / 0.9).clamp(0.0, 1.0); // controllo ridotto in sbandata
        let target_lat = steer * 2.6 * pct * ctrl;
        let rate = 1.5 + 14.0 * grip * grip * grip;
        self.lat_v += (target_lat - self.lat_v) * (1.0 - (-rate * dt).exp());

        let over = (1.0 - grip).powi(2);
        let wobble = (tt * 2.7).sin() * (tt * 1.3).sin();
        let seg_curve = self.track[prev_idx].curve;
        let centr = CENTRIFUGAL * (1.8 - 0.8 * grip);
        self.player_x += (self.lat_v
            + steer * pct * over * 1.4
            + wobble * over * pct * 0.8
            + gust * 0.7 * pct
            - pct * pct * 2.0 * seg_curve * centr)
            * dt;
        self.speed -= self.speed * self.lat_v.abs() * 0.04 * (1.6 - grip) * dt;
        // rimbalzo laterale dopo un urto: decade in fretta, niente spinta infinita
        self.player_x += self.bump_v * dt;
        self.bump_v *= (-6.0 * dt).exp();
        // sbandata: l'auto ruota, scivola nel verso del muso e perde velocita'
        self.yaw_v += (-self.yaw * 20.0 - self.yaw_v * 3.2) * dt;
        self.yaw = (self.yaw + self.yaw_v * dt).clamp(-0.55, 0.55);
        self.skid = (self.skid - dt).max(0.0);
        self.player_x += self.yaw * 1.6 * pct * dt;
        if self.slick_t > 0.02 {
            let drag = sk_drag * (1.0 + 0.8 * aqua);
            self.speed -= self.speed * drag * self.slick_t * dt;
            match self.slick_kind {
                3 => self.bump_v += (tt * 3.1).sin() * 1.6 * self.slick_t * pct * dt,
                1 => {
                    self.yaw_v += (tt * 5.0).sin() * 2.5 * self.slick_t * pct * dt;
                    if steer.abs() > 0.1 {
                        self.skid = self.skid.max(0.3 * self.slick_t);
                    }
                }
                4 => {
                    // Aquaplaning: galleggiamento laterale recuperabile, più forte ad alta velocità.
                    let aq = (self.slick_t * (0.4 + 0.9 * aqua)).clamp(0.0, 1.0);
                    self.yaw_v += (tt * 4.2).sin() * 1.8 * aq * pct * dt;
                    self.bump_v += (tt * 2.3).sin() * 0.9 * aq * pct * dt;
                    self.speed -= self.speed * 0.10 * aqua * dt;
                    if steer.abs() > 0.05 || pct > 0.55 {
                        self.skid = self.skid.max(0.45 * aq);
                    }
                }
                _ => {}
            }
        }
        // suono spruzzo acqua in pozzanghera (proporzionale a velocita' e immersione)
        let water_target = if self.slick_kind == 4 { (self.slick_t * pct * (0.55 + 0.7 * aqua)).clamp(0.0, 1.0) } else { 0.0 };
        self.audio.set_water_splash(water_target, dt);
        self.speed -= self.speed * self.yaw.abs() * 0.9 * dt;

        // ---- fuori strada: rallentamento secondo la superficie e profondita' ----
        let depth = ((self.player_x.abs() - 1.0) / 1.8).clamp(0.0, 1.0);
        if off && self.speed > OFFROAD_LIMIT * 0.6 {
            self.speed += OFFROAD_DECEL * surf.drag() * (0.5 + 0.7 * depth) * dt;
        }
        // bordo carreggiata: invalicabile ovunque, indipendentemente da rail / feat / scenografia
        let (x, side) = keep_on_road(self.player_x);
        if let Some(side) = side {
            let closing = (self.player_x - x_prev) * side / dt.max(1e-3);
            self.player_x = x;
            if self.lat_v * side > 0.0 {
                self.lat_v *= -0.35;
            }
            self.bump_v = -side * (0.25 + 0.45 * pct);
            self.speed -= self.speed * 0.35 * dt; // strisciata
            let rail = self.track[prev_idx].rail;
            if rail == 2 || rail as f32 == side {
                if let Some((st, bounce, loss)) = barrier_response(closing, pct) {
                    self.bump_v = -side * bounce;
                    self.speed *= 1.0 - loss;
                    self.shake = self.shake.max(0.2 + 0.4 * st);
                    if self.barrier_cd <= 0.0 {
                        self.barrier_cd = 0.35;
                        let imp = Impact { strength: st, lateral: true, nx: side, nz: 0.0 };
                        self.on_player_hit(&imp, 0.5);
                    }
                }
            }
        }
        let vmax = MAX_SPEED * (1.0 - 0.45 * self.damage.powf(1.1)); // un'auto danneggiata e' piu' lenta
        self.speed = self.speed.clamp(0.0, vmax);

        // ---- avanzamento ----
        self.position = (self.position + self.speed * dt) % self.track_len;
        self.level_dist += self.speed * dt;
        if self.mode == Mode::Playing {
            self.update_challenge(dt);
        }

        // ---- traffico: auto davanti e rivali che sorpassano da dietro ----
        self.update_traffic(dt);

        // ---- collisioni: oggetti e guardrail ----
        let pz = (self.position + self.player_z) % self.track_len;
        let idx = ((pz / SEG_LEN) as usize) % n;
        let steps = ((idx + n - prev_idx) % n).min(8);
        let mut obstacle_hit: Option<(Impact, f32)> = None;
        for k in 0..=steps {
            let i = (prev_idx + k) % n;
            let mut remove: Option<usize> = None;
            let mut cone_spawn: Option<(usize, f32, f32, f32)> = None;
            for (j, s) in self.track[i].sprites.iter().enumerate() {
                let Some(ob) = obstacle_params(s.kind) else {
                    continue;
                };
                if (self.player_x - s.offset).abs() < 0.14 + ob.half {
                    let sign = if self.player_x >= s.offset { 1.0 } else { -1.0 };
                    self.speed = (self.speed * ob.mul).min(MAX_SPEED * ob.cap);
                    // urto laterale: spinta + imbardata recuperabile (yaw) proporzionale a velocita' e lato
                    let pct_hit = (self.speed / MAX_SPEED).clamp(0.0, 1.0);
                    let kick = (0.45 + 1.8 * pct_hit) * ob.strength;
                    self.lat_v += sign * kick * 0.45;
                    self.bump_v = sign * (0.7 + 1.2 * pct_hit) * (0.5 + 0.5 * ob.strength);
                    self.yaw_v += -sign * (1.4 + 2.6 * pct_hit) * ob.strength;
                    self.skid = self.skid.max(0.20 + 0.55 * pct_hit * ob.strength);
                    self.shake = self.shake.max(0.25 + 0.25 * ob.strength);
                    if ob.solid {
                        let gap = 0.14 + ob.half + 0.02;
                        let out = s.offset + sign * gap;
                        self.player_x = if out.abs() > EDGE_LIMIT { s.offset - sign * gap } else { out };
                    } else {
                        if matches!(s.kind, Kind::Cone) {
                            cone_spawn = Some((i, s.offset, sign, self.speed));
                        }
                        remove = Some(j); // abbattuto: sparisce dalla pista e diventa fisico
                    }
                    if self.obstacle_cd <= 0.0 {
                        self.obstacle_cd = 0.35;
                        obstacle_hit = Some((Impact { strength: ob.strength, lateral: true, nx: -sign, nz: 0.0 }, ob.dmg));
                    }
                    if remove.is_some() {
                        break;
                    }
                }
            }
            if let Some(j) = remove {
                self.track[i].sprites.swap_remove(j);
            }
            if let Some((si, off, side, spd)) = cone_spawn {
                self.spawn_cone_hit(si, off, side, spd);
            }
            if let Some((imp, dk)) = obstacle_hit.take() {
                self.on_player_hit(&imp, dk);
            }
        }
        self.shake = (self.shake - dt * 1.5).max(0.0);
        self.player_x = keep_on_road(self.player_x).0; // anche dopo ostacoli e traffico

        self.cur_feat = self.track[idx].feat;
        self.cur_slick = self.track[idx].slick;

        // ---- sfondo (parallasse) ----
        let pct_now = (self.speed / MAX_SPEED).clamp(0.0, 1.0);
        self.bg_scroll += self.track[idx].curve * pct_now * dt * 50.0;

        // ---- giri motore / marcia ----
        let gears = 5.0f32;
        let throttle = if up { 1.0 } else { 0.0 };
        let gear = (pct_now * gears).floor().min(gears - 1.0);
        let within = pct_now * gears - gear;
        let target_rpm = if pct_now < 0.02 {
            0.22 + 0.60 * throttle
        } else {
            0.32 + 0.60 * within + 0.06 * throttle
        };
        self.rpm += (target_rpm.clamp(0.0, 1.0) - self.rpm) * (1.0 - (-9.0 * dt).exp());
        self.gear = gear as i32 + 1;
        let engine_target = if live { pct_now * 0.70 + self.rpm * 0.20 + throttle * 0.10 } else { 0.0 };
        self.audio.set_engine(engine_target, dt);

        // ---- pioggia ----
        if self.env.rain > 0.02 {
            for d in self.rain.iter_mut() {
                d.y += d.spd * dt;
                if d.y > 1.05 {
                    d.y = -0.05 - rnd(&mut self.rng) * 0.1;
                    d.x = rnd(&mut self.rng);
                }
            }
        }

        // ---- grandine: caduta veloce e rimbalzo sull'asfalto ----
        if self.env.hail > 0.02 {
            for p in self.hail.iter_mut() {
                if p.t < 0.0 {
                    p.y += p.spd * dt;
                    p.x += gust * 0.2 * dt;
                    if p.y >= p.gy {
                        p.t = 0.0;
                    }
                } else {
                    p.t += dt * 3.2;
                    if p.t >= 1.0 {
                        p.t = -1.0;
                        p.y = -0.05 - rnd(&mut self.rng) * 0.3;
                        p.x = rnd(&mut self.rng);
                        p.gy = 0.56 + rnd(&mut self.rng) * 0.42;
                    }
                }
            }
        }

        // ---- neve: fiocchi che fluttuano ----
        if self.env.snowfall > 0.02 && !is_snowy_peaks_level(&LEVELS[self.level - 1]) {
            for p in self.snow.iter_mut() {
                p.phase += dt * (0.8 + p.spd * 2.0);
                p.y += p.spd * dt;
                p.x += (p.phase.sin() * 0.03 + gust * 0.12) * dt;
                if p.x < -0.02 {
                    p.x += 1.04;
                } else if p.x > 1.02 {
                    p.x -= 1.04;
                }
                if p.y > 1.05 {
                    p.y = -0.05 - rnd(&mut self.rng) * 0.1;
                    p.x = rnd(&mut self.rng);
                }
            }
        }

        // ---- foglie secche e polvere (vento forte) ----
        let lw = ((self.env.wind - 0.4) / 0.6).clamp(0.0, 1.0);
        if lw > 0.01 {
            for lf in self.leaves.iter_mut() {
                let tvx = gust * 0.9 * (0.7 + 0.6 * lf.size / 5.5);
                lf.vx += (tvx - lf.vx) * (1.0 - (-2.0 * dt).exp());
                lf.x += lf.vx * dt;
                lf.y += (lf.vy + (lf.rot * 0.05).sin() * 0.01) * dt;
                lf.rot += lf.spin * dt;
                if lf.x > 1.1 {
                    lf.x = -0.1;
                    lf.y = 0.5 + rnd(&mut self.rng) * 0.45;
                } else if lf.x < -0.1 {
                    lf.x = 1.1;
                    lf.y = 0.5 + rnd(&mut self.rng) * 0.45;
                }
                if lf.y > 1.02 {
                    lf.y = 0.48;
                }
            }
        }

        // ---- spruzzi dalle ruote (acqua, grandine, neve) ----
        let wetness = self.env.rain.max(self.env.hail * 0.6).max(self.env.snow_cover * 0.5);
        let (cx, by, cw, ch) = Game::car_geom(screen_width(), screen_height());
        if wetness > 0.15 && self.speed > 1500.0 {
            self.spray_acc += wetness * pct_now * 110.0 * dt;
            while self.spray_acc >= 1.0 {
                self.spray_acc -= 1.0;
                let side = if rnd(&mut self.rng) < 0.5 { -1.0 } else { 1.0 };
                let life = 0.35 + rnd(&mut self.rng) * 0.4;
                let jx = (rnd(&mut self.rng) - 0.5) * cw * 0.12;
                let vx = side * (30.0 + rnd(&mut self.rng) * 110.0) * (0.5 + pct_now);
                let vy = -(40.0 + rnd(&mut self.rng) * 150.0) * (0.4 + pct_now);
                let size = 2.0 + rnd(&mut self.rng) * 3.5;
                let sp = Spray { x: cx + side * cw * 0.36 + jx, y: by - ch * 0.04, vx, vy, life, max_life: life, size };
                if self.spray.len() < SPRAY_MAX {
                    self.spray.push(sp);
                } else {
                    self.spray[self.spray_head] = sp;
                    self.spray_head = (self.spray_head + 1) % SPRAY_MAX;
                }
            }
        }
        for s in self.spray.iter_mut() {
            if s.life > 0.0 {
                s.life -= dt;
                s.x += s.vx * dt;
                s.y += s.vy * dt;
                s.vy += 260.0 * dt;
                s.vx *= 1.0 - 1.2 * dt;
            }
        }

        // ---- polvere/detriti fuori strada e fumo del motore danneggiato ----
        if off && self.speed > 1200.0 {
            let k = if surf == Surface::Concrete { 0.25 } else { 1.0 };
            self.debris_acc += pct_now * self.off_t * 70.0 * k * dt;
            let c = surf.dust();
            while self.debris_acc >= 1.0 {
                self.debris_acc -= 1.0;
                let side = if rnd(&mut self.rng) < 0.5 { -1.0 } else { 1.0 };
                let life = 0.5 + rnd(&mut self.rng) * 0.6;
                let d = Debris {
                    x: cx + side * cw * 0.36 + (rnd(&mut self.rng) - 0.5) * cw * 0.1,
                    y: by - ch * 0.03,
                    vx: side * (20.0 + rnd(&mut self.rng) * 120.0) * (0.4 + pct_now),
                    vy: -(30.0 + rnd(&mut self.rng) * 160.0) * (0.4 + pct_now),
                    grav: 220.0,
                    life,
                    max_life: life,
                    size: 2.0 + rnd(&mut self.rng) * 4.0,
                    col: c,
                };
                self.push_debris(d);
            }
        }
        if self.damage > 0.45 && self.mode != Mode::Menu {
            self.debris_acc += (self.damage - 0.4) * 40.0 * dt;
            while self.debris_acc >= 1.0 {
                self.debris_acc -= 1.0;
                let life = 0.7 + rnd(&mut self.rng) * 0.6;
                let d = Debris {
                    x: cx + (rnd(&mut self.rng) - 0.5) * cw * 0.25,
                    y: by - ch * 0.78,
                    vx: (rnd(&mut self.rng) - 0.5) * 30.0,
                    vy: -(40.0 + rnd(&mut self.rng) * 50.0),
                    grav: -20.0,
                    life,
                    max_life: life,
                    size: 3.0 + rnd(&mut self.rng) * 4.0,
                    col: [0.28, 0.28, 0.30],
                };
                self.push_debris(d);
            }
        }
        for d in self.debris.iter_mut() {
            if d.life > 0.0 {
                d.life -= dt;
                d.x += d.vx * dt;
                d.y += d.vy * dt;
                d.vy += d.grav * dt;
                d.vx *= 1.0 - 1.5 * dt;
            }
        }
        let gtarget = if off && self.speed > 800.0 { (self.off_t * pct_now * 0.7 * surf.drag().min(1.2)).min(1.0) } else { 0.0 };
        self.audio.set_offroad(gtarget, dt);

        // coni fisici abbattuti
        self.update_cones(dt);

        // rotazione delle ruote (frame del battistrada)
        self.wheel_phase = (self.wheel_phase + self.speed * dt * 0.00032) % 1.0;

        // ---- scintille ----
        for p in self.sparks.iter_mut() {
            if p.life > 0.0 {
                p.life -= dt;
                p.x += p.vx * dt;
                p.y += p.vy * dt;
                p.vy += 520.0 * dt;
            }
        }

    }

    fn push_debris(&mut self, d: Debris) {
        if self.debris.len() < DEBRIS_MAX {
            self.debris.push(d);
        } else {
            self.debris[self.debris_head] = d;
            self.debris_head = (self.debris_head + 1) % DEBRIS_MAX;
        }
    }

    fn push_cone(&mut self, c: ConeProp) {
        if self.cones.len() < CONE_MAX {
            self.cones.push(c);
        } else {
            self.cones[self.cone_head] = c;
            self.cone_head = (self.cone_head + 1) % CONE_MAX;
        }
    }

    fn spawn_cone_hit(&mut self, seg_idx: usize, offset: f32, side: f32, speed: f32) {
        let pct = (speed / MAX_SPEED).clamp(0.0, 1.0);
        let z = (seg_idx as f32 + 0.5) * SEG_LEN;
        let c = ConeProp {
            z,
            x: offset,
            y: 0.0,
            vx: side * (2.2 + 4.5 * pct) + self.lat_v * 0.4,
            vy: 520.0 + 900.0 * pct,
            vz: speed * (0.10 + 0.08 * pct),
            rot: side * 0.35,
            vr: side * (4.0 + 8.0 * pct),
            settled: false,
        };
        self.push_cone(c);
    }

    fn update_cones(&mut self, dt: f32) {
        let len = self.track_len;
        for c in self.cones.iter_mut() {
            if c.settled {
                continue;
            }
            c.vy -= 2200.0 * dt; // gravita'
            c.x += c.vx * dt;
            c.y += c.vy * dt;
            c.z = (c.z + c.vz * dt).rem_euclid(len);
            c.rot += c.vr * dt;
            // attrito aria/suolo leggero
            c.vx *= (-0.9 * dt).exp();
            c.vz *= (-0.8 * dt).exp();
            if c.y <= 0.0 {
                c.y = 0.0;
                if c.vy < -80.0 {
                    c.vy = -c.vy * 0.28; // rimbalzo
                    c.vr *= 0.45;
                    c.vx *= 0.72;
                    c.vz *= 0.72;
                    // se rimbalza poco si sdraia/inclina
                    if c.vy < 120.0 {
                        c.vy = 0.0;
                    }
                } else {
                    c.vy = 0.0;
                }
                // si deposita ai lati, inclinato come un birillo caduto
                let target_rot = if c.x >= 0.0 { 1.25 } else { -1.25 };
                if c.vy == 0.0 && c.vx.abs() < 0.25 && c.vz.abs() < 35.0 {
                    c.vx = 0.0;
                    c.vz = 0.0;
                    c.vr = 0.0;
                    c.rot = lerp(c.rot, target_rot, 0.35);
                    if (c.rot - target_rot).abs() < 0.03 || c.rot.abs() > 1.0 {
                        c.rot = target_rot;
                        c.settled = true;
                    }
                } else {
                    c.rot += c.vr * dt;
                }
            }
            // ai bordi strada: rotolano fuori e restano sul ciglio
            let limit = 1.55;
            if c.x.abs() > limit {
                c.x = c.x.signum() * limit;
                c.vx *= -0.25;
            }
            c.rot = c.rot.clamp(-1.7, 1.7);
        }
    }

    fn draw_cones(&self, w: f32, h: f32, proj: &[Proj; DRAW_DIST]) {
        let env = &self.env;
        let a = &self.atlas;
        let player_front = (self.position + self.player_z) % self.track_len;
        let seg_off = (self.position % SEG_LEN) / SEG_LEN;
        let mut order = [(0.0f32, usize::MAX); CONE_MAX];
        let mut count = 0usize;
        for (i, c) in self.cones.iter().enumerate() {
            if count >= CONE_MAX {
                break;
            }
            let gap = signed_gap(c.z, player_front, self.track_len);
            if gap < -120.0 {
                continue;
            }
            let rel = self.player_z + gap;
            if rel < 30.0 || rel > (DRAW_DIST as f32 - 2.0) * SEG_LEN {
                continue;
            }
            order[count] = (rel, i);
            count += 1;
        }
        order[..count].sort_by(|p, q| q.0.partial_cmp(&p.0).unwrap_or(std::cmp::Ordering::Equal));
        for &(rel, ci) in order[..count].iter() {
            let c = &self.cones[ci];
            let rel_seg = rel + seg_off * SEG_LEN;
            let n = (rel_seg / SEG_LEN) as usize;
            if n + 1 >= DRAW_DIST {
                continue;
            }
            let p0 = proj[n];
            let p1 = proj[n + 1];
            if !p0.valid || !p1.valid {
                continue;
            }
            let t = (rel_seg - n as f32 * SEG_LEN) / SEG_LEN;
            let rw = lerp(p0.w1, p0.w2, t);
            let sx = lerp(p0.x1, p0.x2, t) + c.x * rw;
            let by = lerp(p0.y1, p0.y2, t);
            let sc = lerp(p0.scale, p0.s2, t);
            let dw = 420.0 * sc * w * 0.5;
            let dh = 560.0 * sc * h * 0.5;
            if dw < 1.5 || dh < 1.5 {
                continue;
            }
            let lift = c.y * sc * h * 0.0018;
            let f = fog_factor(n, env.fog_density);
            let alpha = (1.0 - f).clamp(0.0, 1.0);
            let k = (0.72 + 0.28 * env.light).min(1.0);
            let tint = Color::new(k * env.amb.r, k * env.amb.g, k * env.amb.b, alpha);
            // ombra a terra (piu' netta per leggibilita')
            let shw = dw * 0.9;
            let shh = (dh * 0.18).max(1.0);
            draw_texture_ex(
                &a.tex,
                sx - shw * 0.5,
                by - shh * 0.5,
                Color::new(0.0, 0.0, 0.0, 0.58 * alpha),
                DrawTextureParams { dest_size: Some(vec2(shw, shh)), source: Some(a.shadow), ..Default::default() },
            );
            draw_texture_ex(
                &a.tex,
                sx - dw * 0.5,
                by - dh - lift,
                tint,
                DrawTextureParams {
                    dest_size: Some(vec2(dw, dh)),
                    source: Some(a.cone),
                    rotation: c.rot,
                    pivot: Some(vec2(sx, by - lift)),
                    ..Default::default()
                },
            );
        }
    }

    // -----------------------------------------------------------------
    fn render(&self) {
        let w = screen_width();
        let h = screen_height();
        let pct = (self.speed / MAX_SPEED).clamp(0.0, 1.0);

        clear_background(self.env.fog);
        self.draw_background(w, h);
        self.draw_lightning(w, h);
        self.draw_world(w, h);
        self.draw_weather_fx(w, h, pct);
        self.draw_car(w, h, pct);
        if self.mode == Mode::Menu {
            self.draw_overlays(w, h);
            return;
        }
        self.draw_mirror(w, h);
        self.draw_gauge(w, h);

        let kmh = (self.speed / MAX_SPEED * 280.0).round() as i32;
        draw_rectangle(4.0, 4.0, 340.0, 150.0, Color::new(0.0, 0.0, 0.0, 0.38));
        // tachimetro digitale ad alto contrasto + marcia in evidenza (stile arcade)
        draw_rectangle(8.0, 8.0, 132.0, 36.0, Color::new(0.0, 0.0, 0.0, 0.58));
        draw_rectangle(8.0, 8.0, 4.0, 36.0, rgb(230, 60, 40));
        text_shadow(&format!("{:>3}", kmh), 18.0, 35.0, 34.0, WHITE);
        text_shadow("KM/H", 86.0, 34.0, 16.0, rgb(255, 200, 70));
        draw_rectangle(146.0, 8.0, 38.0, 36.0, Color::new(0.0, 0.0, 0.0, 0.62));
        text_shadow(&format!("G{}", self.gear), 152.0, 35.0, 26.0, rgb(255, 206, 56));
        // mostra meteo in evoluzione (corrente -> prossimo)
        let next_name = if self.level < LEVEL_COUNT { weather_from_idx(LEVELS[self.level].weather).name() } else { self.weather.name() };
        let wx = format!("Meteo: {} -> {}  ({:.0}%)", self.weather.name(), next_name, self.dyn_weather.blend * 100.0);
        text_shadow(&wx, 12.0, 56.0, 24.0, WHITE);
        text_shadow(&self.dyn_weather.clock_text(), 12.0, 80.0, 20.0, rgb(220, 232, 255));
        let grip_pct = (self.env.grip * 100.0).round() as i32;
        let wet_pct = (self.dyn_weather.road_wetness * 100.0).round() as i32;
        text_shadow(&format!("Aderenza {}%  Asfalto bagnato {}%", grip_pct, wet_pct), 12.0, 102.0, 18.0, rgb(200, 220, 210));
        text_shadow(&format!("FPS {}", get_fps()), 12.0, 124.0, 18.0, WHITE);
        let audio_col = if self.audio.muted { rgb(255, 190, 90) } else { rgb(190, 230, 200) };
        text_shadow(
            if self.audio.muted { "Audio OFF (N)" } else { "Audio ON (N)" },
            12.0,
            144.0,
            18.0,
            audio_col,
        );
        self.draw_help(w, h);

        // sparks degli urti e lampo rosso ai bordi
        for p in self.sparks.iter() {
            if p.life > 0.0 {
                let t = (p.life / p.max_life).clamp(0.0, 1.0);
                draw_rectangle(p.x, p.y, 2.5, 2.5, Color::new(1.0, 0.55 + 0.4 * t, 0.2 + 0.5 * t * t, t));
            }
        }
        if self.hit_flash > 0.02 {
            let a = 0.30 * self.hit_flash;
            let th = h * 0.07;
            let c = Color::new(0.9, 0.1, 0.05, a);
            draw_rectangle(0.0, 0.0, w, th, c);
            draw_rectangle(0.0, h - th, w, th, c);
            draw_rectangle(0.0, th, th, h - 2.0 * th, c);
            draw_rectangle(w - th, th, th, h - 2.0 * th, c);
        }

        // livello: titolo, barra obiettivo e banner di inizio livello
        // sotto lo specchietto retrovisore (stessa geometria di draw_mirror)
        let mirror_h = (w * 0.30).clamp(190.0, 340.0) * 0.26;
        let hy = 8.0 + mirror_h + 3.0 + 40.0; // sotto anche l'avviso "AUTO DIETRO" dello specchietto
        let tw = measure_text(&self.hud_title, None, 24, 1.0).width;
        text_shadow(&self.hud_title, (w - tw) * 0.5, hy, 24.0, rgb(255, 236, 170));
        let bw = (w * 0.30).clamp(160.0, 360.0);
        let bx = (w - bw) * 0.5;
        let prog = (self.level_dist / self.level_goal.max(1.0)).clamp(0.0, 1.0);
        draw_rectangle(bx, hy + 8.0, bw, 8.0, Color::new(0.0, 0.0, 0.0, 0.45));
        draw_rectangle(bx + 1.0, hy + 9.0, (bw - 2.0) * prog, 6.0, rgb(255, 200, 60));
        {
            for k in 1..self.chal.n_cp {
                let tx = bx + bw * k as f32 / self.chal.n_cp as f32;
                draw_line(tx, hy + 6.0, tx, hy + 18.0, 2.0, Color::new(1.0, 1.0, 1.0, 0.8));
            }
        }
        if self.banner > 0.0 {
            let a = (self.banner / 0.8).min(1.0);
            let lines = [
                (format!("LIVELLO {}/{}", self.level, LEVEL_COUNT), 56.0f32, h * 0.30),
                (self.lv.data.name.to_string(), 30.0, h * 0.30 + 40.0),
                (self.banner_sub.to_string(), 24.0, h * 0.30 + 72.0),
                (
                    if self.mode == Mode::Playing {
                        format!("Media richiesta: {} km/h", (self.chal.v_ref / MAX_SPEED * 280.0).round() as i32)
                    } else {
                        String::new()
                    },
                    22.0,
                    h * 0.30 + 100.0,
                ),
            ];
            for (txt, size, y) in lines.iter() {
                if txt.is_empty() {
                    continue;
                }
                let dw = measure_text(txt, None, *size as u16, 1.0).width;
                let x = (w - dw) * 0.5;
                draw_text(txt, x + 2.0, y + 2.0, *size, Color::new(0.0, 0.0, 0.0, a));
                draw_text(txt, x, *y, *size, Color::new(1.0, 0.95, 0.70, a));
            }
        }
        if self.slick_t > 0.4 && self.mode == Mode::Playing {
            self.center_text(slick_name(self.slick_kind), w, h * 0.60, 28.0, rgb(255, 210, 60));
        }
        self.draw_hud_right(w, h);
        self.draw_overlays(w, h);
    }

    fn draw_logo(&self, x: f32, y: f32, size: f32, title: &str) -> f32 {
        let tw = measure_text(title, None, size as u16, 1.0).width;
        let dark = Color::new(0.12, 0.0, 0.0, 0.95);
        for &(dx, dy) in [(-2.0f32, 0.0f32), (2.0, 0.0), (0.0, -2.0), (0.0, 2.0), (2.0, 2.0)].iter() {
            draw_text(title, x + dx, y + dy, size, dark);
        }
        draw_text(title, x, y, size, rgb(255, 214, 40));
        let bar = (size * 0.07).max(2.0);
        draw_rectangle(x, y + 5.0, tw, bar, rgb(214, 40, 40));
        draw_rectangle(x, y + 5.0 + bar, tw, bar * 0.6, rgb(240, 240, 240));
        tw
    }

    /// Colonna in alto a destra: titolo del gioco, tempo, checkpoint e stato auto.
    fn draw_hud_right(&self, w: f32, h: f32) {
        if self.mode == Mode::Menu {
            return;
        }
        let size = (h * 0.075).clamp(24.0, 44.0);
        let tw = measure_text("XJ RACER", None, size as u16, 1.0).width;
        let rx = w - 14.0;
        let y = 14.0 + size * 0.8;
        self.draw_logo(rx - tw, y, size, "XJ RACER");
        let mut yy = y + 34.0;
        let right = |txt: &str, y: f32, sz: f32, col: Color| {
            let d = measure_text(txt, None, sz as u16, 1.0).width;
            text_shadow(txt, rx - d, y, sz, col);
        };
        let t = self.time_left.max(0.0);
        let blink = ((get_time() * 6.0) as i64) % 2 == 0;
        let col = if t < 8.0 && blink {
            rgb(255, 70, 60)
        } else if t < 15.0 {
            rgb(255, 210, 60)
        } else {
            WHITE
        };
        right("TEMPO", yy, 18.0, rgb(200, 200, 210));
        yy += 36.0;
        right(&format!("{:.1}", t), yy, 42.0, col);
        yy += 24.0;
        #[cfg(debug_assertions)]
        if self.debug_no_timer {
            right("NO TIMER", yy, 16.0, rgb(255, 190, 80));
            yy += 20.0;
        }
        let km_left = (self.level_goal - self.level_dist).max(0.0) * 0.00648 / 1000.0;
        right(&format!("CP {}/{}   {:.1} km", self.cp_idx + 1, self.chal.n_cp, km_left), yy, 20.0, WHITE);
        yy += 24.0;
        // stato dell'auto
        let integ = (1.0 - self.damage).clamp(0.0, 1.0);
        let bw = 150.0;
        let bx = rx - bw;
        right("AUTO", yy, 18.0, rgb(200, 200, 210));
        draw_rectangle(bx, yy + 6.0, bw, 10.0, Color::new(0.0, 0.0, 0.0, 0.5));
        let bc = if integ > 0.6 {
            rgb(60, 210, 90)
        } else if integ > 0.3 {
            rgb(240, 200, 50)
        } else {
            rgb(230, 60, 50)
        };
        draw_rectangle(bx + 1.0, yy + 7.0, (bw - 2.0) * integ, 8.0, bc);
        yy += 38.0;
        right(&format!("PUNTI {}", self.score), yy, 20.0, rgb(255, 236, 170));
        yy += 24.0;
        let ccol = if self.credits == 0 { rgb(255, 90, 80) } else { rgb(150, 235, 255) };
        right(&format!("CREDITI {}", self.credits), yy, 20.0, ccol);
        yy += 24.0;
        // badge d'inseguimento: lampeggio rosso/blu, due rettangoli
        let pulse = (self.time * 7.0).sin() > 0.0;
        draw_rectangle(rx - 149.0, yy - 5.0, 22.0, 20.0, Color::new(0.0, 0.0, 0.0, 0.65));
        draw_rectangle(rx - 148.0, yy - 4.0, 10.0, 18.0, if pulse { rgb(255, 60, 55) } else { rgb(170, 55, 65) });
        draw_rectangle(rx - 138.0, yy - 4.0, 10.0, 18.0, if pulse { rgb(65, 65, 175) } else { rgb(55, 115, 255) });
        right("HOT PURSUIT", yy + 12.0, 16.0, rgb(255, 210, 90));

        if self.cp_flash > 0.0 {
            let a = (self.cp_flash / 0.6).min(1.0);
            let msg = format!("CHECKPOINT  +{:.0} s", self.cp_added);
            let dw = measure_text(&msg, None, 38, 1.0).width;
            draw_text(&msg, (w - dw) * 0.5 + 2.0, h * 0.46 + 2.0, 38.0, Color::new(0.0, 0.0, 0.0, a));
            draw_text(&msg, (w - dw) * 0.5, h * 0.46, 38.0, Color::new(0.4, 1.0, 0.5, a));
        }
    }

    fn center_text(&self, txt: &str, w: f32, y: f32, size: f32, col: Color) {
        let d = measure_text(txt, None, size as u16, 1.0).width;
        text_shadow(txt, (w - d) * 0.5, y, size, col);
    }

    fn draw_overlays(&self, w: f32, h: f32) {
        match self.mode {
            Mode::Menu => self.draw_menu(w, h),
            Mode::Failed => {
                draw_rectangle(0.0, 0.0, w, h, Color::new(0.0, 0.0, 0.0, 0.55));
                if self.game_over {
                    self.center_text("GAME OVER", w, h * 0.38, (h * 0.14).clamp(44.0, 100.0), rgb(255, 60, 50));
                    self.center_text(self.fail_reason, w, h * 0.38 + 40.0, 28.0, WHITE);
                    self.center_text(&format!("Punti {}   Livello {}", self.score, self.level), w, h * 0.38 + 76.0, 28.0, rgb(255, 214, 40));
                    self.center_text("INVIO: menu", w, h * 0.38 + 120.0, 24.0, rgb(255, 236, 170));
                } else {
                    self.center_text(self.fail_reason, w, h * 0.38, (h * 0.12).clamp(40.0, 90.0), rgb(255, 80, 70));
                    self.center_text(&format!("Livello {} non superato", self.level), w, h * 0.38 + 40.0, 28.0, WHITE);
                    self.center_text(&format!("Crediti rimasti: {}", self.credits), w, h * 0.38 + 76.0, 28.0, rgb(150, 235, 255));
                    self.center_text("INVIO: riparti ora    ESC: menu", w, h * 0.38 + 120.0, 24.0, rgb(255, 236, 170));
                }
            }
            Mode::LevelClear => {
                draw_rectangle(0.0, 0.0, w, h, Color::new(0.0, 0.0, 0.0, 0.45));
                let last = self.level >= LEVEL_COUNT;
                let head = if last { "CAMPIONATO COMPLETATO!" } else { "LIVELLO COMPLETATO!" };
                self.center_text(head, w, h * 0.34, (h * 0.10).clamp(34.0, 76.0), rgb(120, 255, 150));
                self.center_text(
                    &format!("Tempo residuo {:.1} s   Bonus +{}", self.time_left.max(0.0), self.clear_bonus),
                    w,
                    h * 0.34 + 40.0,
                    26.0,
                    WHITE,
                );
                self.center_text(&format!("PUNTI {}", self.score), w, h * 0.34 + 74.0, 30.0, rgb(255, 214, 40));

            }
            _ => {}
        }
    }

    fn draw_menu(&self, w: f32, h: f32) {
        draw_rectangle(0.0, 0.0, w, h, Color::new(0.0, 0.0, 0.0, 0.68));
        let tsize = (h * 0.13).clamp(44.0, 96.0);
        let ty = h * 0.24;
        let title = "XJ RACER: APEX HORIZON";
        let _tw = self.draw_logo((w - measure_text(title, None, tsize as u16, 1.0).width) * 0.5, ty, tsize, title);
        let sub = menu_level_label();
        self.center_text(&sub, w, ty + tsize * 0.55 + 18.0, 22.0, rgb(190, 220, 255));

        let (items, count) = menu_items(self.has_run, self.unlocked);
        let size = (h * 0.06).clamp(24.0, 40.0);
        let mut y = h * 0.52;
        let pulse = 0.75 + 0.25 * ((get_time() * 5.0).sin() as f32);
        for (i, it) in items.iter().take(count).enumerate() {
            let label = match it {
                MenuItem::Continue => "CONTINUA".to_string(),
                MenuItem::NewGame => {
                    if self.has_run { "NUOVA PARTITA (dal livello 1)".to_string() } else { "INIZIA PARTITA".to_string() }
                }
                MenuItem::Resume => format!("RIPRENDI DAL LIVELLO {}", self.unlocked),
                MenuItem::Quit => "ESCI DAL GIOCO".to_string(),
            };
            let sel = i == self.menu_sel;
            let col = if sel { Color::new(1.0, 0.84 * pulse, 0.16, 1.0) } else { rgb(205, 208, 216) };
            let txt = if sel { format!("> {} <", label) } else { label };
            self.center_text(&txt, w, y, size, col);
            y += size * 1.45;
        }
        #[cfg(debug_assertions)]
        {
            let dbg_sel = self.menu_sel == count;
            let dbg_size = (size * 0.72).clamp(18.0, 28.0);
            let label = format!("DEBUG  LIVELLO {} / {}", self.debug_level, LEVEL_COUNT);
            let col = if dbg_sel { Color::new(1.0, 0.84 * pulse, 0.16, 1.0) } else { rgb(150, 215, 255) };
            let txt = if dbg_sel { format!("> < {} > <", label) } else { label };
            self.center_text(&txt, w, y, dbg_size, col);
            if dbg_sel {
                self.center_text(
                    "SINISTRA/DESTRA scegli livello   INVIO avvia",
                    w,
                    y + dbg_size + 4.0,
                    15.0,
                    rgb(170, 220, 245),
                );
            }
        }
        let hint = "Su/Giu scegli   Invio conferma   Esc indietro";
        self.center_text(hint, w, h - 46.0, 18.0, rgb(170, 176, 190));
        self.center_text(&format!("Progresso: livello {}/{}", self.unlocked, LEVEL_COUNT), w, h - 22.0, 18.0, rgb(255, 214, 40));
        // credito discreto in basso a destra (non invade il blocco centrale)
        let credit = "Sviluppato con IA - www.andrealinux.it";
        let hw = measure_text(hint, None, 18, 1.0).width;
        let avail = (w * 0.5 - hw * 0.5 - 24.0).max(60.0);
        let mut cs = 13.0f32;
        while cs > 8.0 && measure_text(credit, None, cs as u16, 1.0).width > avail {
            cs -= 1.0;
        }
        let cw = measure_text(credit, None, cs as u16, 1.0).width;
        text_shadow(credit, w - cw - 12.0, h - 10.0, cs, rgb(150, 156, 170));
    }

    /// Barra dei comandi: occupa solo lo spazio a sinistra del contagiri.
    /// Se il testo non ci sta, il corpo si riduce e va su due righe.
    fn draw_help(&self, w: f32, h: f32) {
        let r = (h * 0.18).max(60.0);
        let avail = (w - 2.22 * r - 24.0).max(120.0);
        let lines: [&str; 2] = ["Frecce/WASD guida | N audio", "Esc menu"];
        let mut size = 18.0f32;
        for l in lines.iter() {
            while size > 11.0 && measure_text(l, None, size as u16, 1.0).width > avail {
                size -= 1.0;
            }
        }
        text_shadow(lines[1], 12.0, h - 10.0, size, WHITE);
        text_shadow(lines[0], 12.0, h - 10.0 - size - 4.0, size, WHITE);
    }

    // -----------------------------------------------------------------
    fn draw_lightning(&self, w: f32, h: f32) {
        if self.flash <= 0.01 && self.bolt_life <= 0.0 {
            return;
        }
        // lampo diffuso su cielo e montagne
        if self.flash > 0.01 {
            draw_rectangle(
                0.0,
                0.0,
                w,
                h * 0.62,
                Color::new(0.88, 0.92, 1.0, self.flash * 0.42),
            );
        }
        // ramo principale del fulmine, con alone azzurro
        if self.bolt_life > 0.0 && self.bolt.len() > 1 {
            let a = (self.bolt_life / 0.30).clamp(0.0, 1.0);
            let top = h * 0.02;
            let sky = h * 0.46;
            for i in 0..self.bolt.len() - 1 {
                let (x0, y0) = self.bolt[i];
                let (x1, y1) = self.bolt[i + 1];
                let p0 = (x0 * w, top + y0 * sky);
                let p1 = (x1 * w, top + y1 * sky);
                draw_line(p0.0, p0.1, p1.0, p1.1, 5.0, Color::new(0.55, 0.70, 1.0, a * 0.28));
                draw_line(p0.0, p0.1, p1.0, p1.1, 1.8, Color::new(0.95, 0.97, 1.0, a * 0.95));
            }
        }
    }

    // -----------------------------------------------------------------
    fn draw_range(&self, tex: &Texture2D, w: f32, h: f32, off: f32, dh: f32, tint: Color) {
        let dw = dh * 8.0;
        let y = h * 0.5 + h * 0.02 - dh;
        let mut x = -off.rem_euclid(dw);
        while x < w {
            draw_texture_ex(
                tex,
                x,
                y,
                tint,
                DrawTextureParams { dest_size: Some(vec2(dw + 1.0, dh)), ..Default::default() },
            );
            x += dw;
        }
    }

    /// Colori dei 4 piani (remoto..vicino): ogni piano e' piu' sbiadito verso la
    /// nebbia, e la nebbia/pioggia/neve del meteo corrente li inghiotte ancora di piu'.
    fn mountain_tints(&self) -> [Color; 4] {
        let env = &self.env;
        let gain = 1.45;
        let weather_haze = (((env.fog_density - 1.8) / 14.0).clamp(0.0, 1.0)).max(env.rain * 0.22).max(env.snowfall * 0.25);
        let base = [0.72f32, 0.55, 0.34, 0.14];
        let cols = [
            mix(env.hill_far, env.sky_mid, 0.35),
            env.hill_far,
            mix(env.hill_far, env.hill_near, 0.5),
            env.hill_near,
        ];
        let mut out = [WHITE; 4];
        for i in 0..4 {
            // la nebbia pesa di piu' sui piani lontani (profondita' coerente)
            let m = base[i] + (1.0 - base[i]) * weather_haze * (0.55 + 0.15 * (3 - i) as f32).min(0.95);
            let c = if i == 0 { cols[i] } else { clampc(shade(cols[i], gain)) };
            out[i] = mix(c, env.fog, m.clamp(0.0, 0.97));
        }
        out
    }

    fn draw_scenery(&self, set: usize, city: bool, alpha: f32, w: f32, h: f32, cols: [Color; 4]) {
        if alpha < 0.01 {
            return;
        }
        let fade = |c: Color| Color::new(c.r, c.g, c.b, c.a * alpha);
        let t = &self.mount_tex[set];
        // nelle citta' le catene sono piu' basse: lo skyline resta protagonista
        let k = if city { 0.62 } else { 1.0 };
        self.draw_range(&t[0], w, h, self.bg_scroll * 0.12, h * 0.22 * k, fade(cols[0]));
        self.draw_range(&t[1], w, h, self.bg_scroll * 0.25 + 150.0, h * 0.27 * k, fade(cols[1]));
        if city {
            let back = mix(cols[3], self.env.fog, 0.35);
            let front = shade(cols[3], 0.9);
            let st = &self.env.sky_top;
            let lum = (st.r + st.g + st.b) / 3.0;
            let lights = ((0.50 - lum) * 3.0).clamp(0.0, 0.95) * alpha;
            let layers = [(0.55f32, 120.0f32, 0.15f32, back, 0.5f32), (0.90, 700.0, 0.11, front, 1.0)];
            for &(par, off, hk, tint, wk) in layers.iter() {
                let sc = self.bg_scroll * par + off;
                self.draw_range(&self.skyline_tex, w, h, sc, h * hk, fade(tint));
                if lights > 0.02 {
                    let wc = Color::new(1.0, 0.86, 0.55, lights * wk);
                    self.draw_range(&self.skyline_win, w, h, sc, h * hk, wc);
                }
            }
        } else {
            self.draw_range(&t[2], w, h, self.bg_scroll * 0.50 + 300.0, h * 0.20, fade(cols[2]));
            self.draw_range(&t[3], w, h, self.bg_scroll * 0.90 + 700.0, h * 0.13, fade(cols[3]));
        }
    }

    fn draw_background(&self, w: f32, h: f32) {
        let env = &self.env;
        let fx = &self.fx;
        let hh = h * 0.5;

        // cielo: gradiente atmosferico a tre punti (bande da 2 px, senza stacchi)
        let bands = (hh / 2.0).ceil() as i32;
        let bhh = hh / bands as f32;
        for i in 0..bands {
            let t = (i as f32 + 0.5) / bands as f32;
            let c = if t < 0.55 {
                mix(env.sky_top, env.sky_mid, sstep(0.0, 1.0, t / 0.55))
            } else {
                mix(env.sky_mid, env.fog, sstep(0.0, 1.0, (t - 0.55) / 0.45).powf(1.3))
            };
            draw_rectangle(0.0, i as f32 * bhh, w, bhh + 1.0, c);
        }

        // tramonto a piu' strati: bagliore caldo che sfuma nella foschia dell'orizzonte
        let dusk = env.sun * (env.light - 0.30).clamp(0.0, 1.0);
        if dusk > 0.02 {
            let glow = mix(env.sky_mid, rgb(255, 122, 54), 0.55);
            for &(y0, y1, a) in [(0.40f32, 0.22f32, 0.18f32), (0.56, 0.26, 0.26), (0.74, 0.26, 0.22)].iter() {
                draw_rectangle(0.0, hh * y0, w, hh * y1, Color::new(glow.r, glow.g, glow.b, a * dusk));
            }
        }

        // stelle
        if env.stars > 0.02 {
            for (i, s) in self.stars.iter().enumerate() {
                let tw = 0.7 + 0.3 * (self.time * 3.0 + i as f32 * 1.7).sin();
                draw_rectangle(s.0 * w, s.1 * h, 2.0, 2.0, Color::new(1.0, 1.0, 1.0, env.stars * s.2 * tw));
            }
            if is_night_aurora_desert_level(&LEVELS[self.level - 1]) {
                let k = sstep(0.02, 0.5, env.stars);
                // stelle extra piu' grandi e luminose (posizioni da hash, costo fisso)
                for i in 0..70u32 {
                    let sx = hash2(i, 11) * w;
                    let sy = hash2(i, 23) * hh * 0.85;
                    let sz = 2.0 + (hash2(i, 37) * 2.0).floor();
                    let tw = 0.75 + 0.25 * (self.time * 2.0 + i as f32 * 2.3).sin();
                    draw_rectangle(sx, sy, sz, sz, Color::new(0.92, 0.95, 1.0, k * tw));
                }
                // bande d'aurora: strisce verticali morbide che ondeggiano
                let strips = 28usize;
                let sw = w / strips as f32;
                for b in 0..3usize {
                    let bf = b as f32;
                    let (cr, cg, cb) = if b == 1 { (0.45, 0.35, 0.95) } else { (0.20, 1.0, 0.55) };
                    for i in 0..strips {
                        let u = i as f32 / strips as f32;
                        let wave = (u * 5.0 + self.time * 0.35 + bf * 1.9).sin() * 0.5 + (u * 11.0 - self.time * 0.2 + bf).sin() * 0.25;
                        let yc = hh * (0.34 + 0.20 * bf) + wave * hh * 0.14;
                        let bh = hh * (0.34 - 0.04 * bf);
                        let a = k * (0.10 + 0.07 * (u * 7.0 + self.time * 0.5 + bf * 2.0).sin().abs());
                        draw_rectangle(i as f32 * sw, yc - bh * 0.5, sw + 1.0, bh * 0.5, Color::new(cr, cg, cb, a * 0.5));
                        draw_rectangle(i as f32 * sw, yc, sw + 1.0, bh * 0.5, Color::new(cr, cg, cb, a));
                    }
                }
                // stella cadente occasionale con scia luminosa (ogni ~9 s, dura ~1 s)
                let cyc = (self.time + 3.0) % 9.0;
                if cyc < 1.0 {
                    let seed_i = ((self.time + 3.0) / 9.0) as u32;
                    let x0 = w * (0.15 + 0.55 * hash2(seed_i, 5));
                    let y0 = hh * (0.05 + 0.25 * hash2(seed_i, 9));
                    let (vx, vy) = (w * 0.30, hh * 0.22);
                    let t = cyc;
                    let (hx, hy) = (x0 + vx * t, y0 + vy * t);
                    let fade = (1.0 - t).max(0.0) * k;
                    for j in 0..10 {
                        let f0 = j as f32 / 10.0;
                        let f1 = (j + 1) as f32 / 10.0;
                        let tl = 0.28;
                        draw_line(hx - vx * tl * f0, hy - vy * tl * f0, hx - vx * tl * f1, hy - vy * tl * f1, 3.0 - 2.0 * f0, Color::new(0.85, 0.95, 1.0, fade * (1.0 - f0)));
                    }
                    draw_rectangle(hx - 2.0, hy - 2.0, 4.0, 4.0, Color::new(1.0, 1.0, 1.0, fade));
                }
            }
        }

        // copertura / precipitazioni / nebbia: attenuano o nascondono sole e luna
        let precip = env.rain.max(env.hail).max(env.snowfall).max(env.storm).clamp(0.0, 1.0);
        let fogk = 1.0 - sstep(2.5, 5.0, env.fog_density);
        let hour = self.dyn_weather.day_frac;

        // sole: arco da est a ovest (05:30 -> 18:30), altezza = sin(pi * t)
        let st = (hour - 5.5) / 13.0;
        if st > 0.0 && st < 1.0 && env.sun > 0.02 && !is_high_peaks_level(&LEVELS[self.level - 1]) {
            let alt = (st * PI).sin();
            let clear = (1.0 - sstep(0.50, 0.95, env.cloud_cover)) * (1.0 - precip) * fogk;
            let sv = env.sun * clear * sstep(0.0, 0.10, alt);
            if sv > 0.02 {
                let coast = is_tropical_coast_level(&LEVELS[self.level - 1]);
                let sx = if coast { w * 0.72 } else { w * (0.10 + 0.80 * st) };
                let sy = if coast { hh * 0.30 } else { hh * 0.74 - alt * hh * 0.60 };
                let warm = sstep(0.0, 0.45, alt);
                let gc = mix(Color::new(1.0, 0.62, 0.34, 1.0), Color::new(1.0, 0.94, 0.80, 1.0), warm);
                let cc = mix(Color::new(1.0, 0.78, 0.50, 1.0), Color::new(1.0, 0.98, 0.90, 1.0), warm);
                let d1 = h * 0.95;
                draw_texture_ex(
                    &fx.tex,
                    sx - d1 * 0.5,
                    sy - d1 * 0.5,
                    Color::new(gc.r, gc.g, gc.b, 0.75 * sv),
                    DrawTextureParams { dest_size: Some(vec2(d1, d1)), source: Some(fx.sun), ..Default::default() },
                );
                let d2 = h * 0.30;
                draw_texture_ex(
                    &fx.tex,
                    sx - d2 * 0.5,
                    sy - d2 * 0.5,
                    Color::new(cc.r, cc.g, cc.b, sv),
                    DrawTextureParams { dest_size: Some(vec2(d2, d2)), source: Some(fx.sun), ..Default::default() },
                );
                if sv > 0.5 && alt > 0.25 {
                    let vx = w * 0.5 - sx;
                    let vy = h * 0.5 - sy;
                    let ghosts = [(0.55f32, 0.06f32, true), (0.90, 0.035, false), (1.30, 0.05, true), (1.70, 0.09, false)];
                    for &(t, sz, ring) in ghosts.iter() {
                        let gx = sx + vx * t;
                        let gy = sy + vy * t;
                        let r = h * sz;
                        let src = if ring { fx.ring } else { fx.disc };
                        let col = if ring { Color::new(1.0, 0.85, 0.6, 0.10 * sv) } else { Color::new(0.7, 0.85, 1.0, 0.09 * sv) };
                        draw_texture_ex(
                            &fx.tex,
                            gx - r,
                            gy - r,
                            col,
                            DrawTextureParams { dest_size: Some(vec2(r * 2.0, r * 2.0)), source: Some(src), ..Default::default() },
                        );
                    }
                }
            }
        }

        // Passo roccioso: sole sempre visibile e pochi uccelli in volo (solo rettangoli/linee)
        if is_rocky_pass_level(&LEVELS[self.level - 1]) {
            let (sx, sy) = (w * 0.72, hh * 0.30);
            for &(d, a) in [(h * 0.80f32, 0.55f32), (h * 0.26, 1.0)].iter() {
                draw_texture_ex(
                    &fx.tex,
                    sx - d * 0.5,
                    sy - d * 0.5,
                    Color::new(1.0, 0.95, 0.80, a),
                    DrawTextureParams { dest_size: Some(vec2(d, d)), source: Some(fx.sun), ..Default::default() },
                );
            }
            for k in 0..6 {
                let kf = k as f32;
                let bx = (self.time * (0.018 + kf * 0.004) + kf * 0.17).fract() * (w + 80.0) - 40.0;
                let by = hh * (0.20 + 0.45 * ((kf * 0.37).fract())) + (self.time * 1.3 + kf).sin() * 5.0;
                let fl = (self.time * (6.0 + kf * 0.5) + kf * 2.0).sin() * 3.5;
                let sz = 5.0 + (k % 3) as f32 * 2.0;
                let bc = Color::new(0.10, 0.10, 0.12, 0.85);
                draw_line(bx - sz, by - fl, bx, by, 1.5, bc);
                draw_line(bx, by, bx + sz, by - fl, 1.5, bc);
            }
        }

        // Gola delle vette: sole sempre visibile, uccelli, piovigginata intermittente e arcobaleno morbido
        if is_high_peaks_level(&LEVELS[self.level - 1]) {
            let (sx, sy) = (w * 0.74, hh * 0.28);
            for &(d, a) in [(h * 0.80f32, 0.50f32), (h * 0.26, 1.0)].iter() {
                draw_texture_ex(
                    &fx.tex,
                    sx - d * 0.5,
                    sy - d * 0.5,
                    Color::new(1.0, 0.95, 0.80, a),
                    DrawTextureParams { dest_size: Some(vec2(d, d)), source: Some(fx.sun), ..Default::default() },
                );
            }
            // intensita' piovigginata: onda lenta (~52 s), l'arcobaleno la segue con un leggero ritardo
            let drz = sstep(0.30, 0.80, (self.time * 0.12).sin() * 0.5 + 0.5) * (1.0 - self.tun_t);
            let rb = drz * drz;
            if rb > 0.01 {
                let (cx, by) = (w * 0.30, hh * 0.80);
                let (rx0, ry0) = (w * 0.27, hh * 0.62);
                let bw = (w * 0.011).max(4.0);
                let cols = [(0.92f32, 0.22f32, 0.22f32), (0.96, 0.56, 0.16), (0.98, 0.88, 0.28), (0.36, 0.78, 0.38), (0.26, 0.62, 0.92), (0.32, 0.36, 0.82), (0.56, 0.32, 0.76)];
                const SEG: usize = 24;
                for (j, c) in cols.iter().enumerate() {
                    let (rx, ry) = (rx0 - j as f32 * bw, ry0 - j as f32 * bw);
                    for &(th, al) in [(bw * 2.0, 0.14f32), (bw * 1.05, 0.30)].iter() {
                        let col = Color::new(c.0, c.1, c.2, al * rb);
                        let mut px = cx + rx;
                        let mut py = by;
                        for k in 1..=SEG {
                            let a = PI * k as f32 / SEG as f32;
                            let (nx, ny) = (cx + rx * a.cos(), by - ry * a.sin());
                            draw_line(px, py, nx, ny, th, col);
                            px = nx;
                            py = ny;
                        }
                    }
                }
            }
            for k in 0..6 {
                let kf = k as f32;
                let bx = (self.time * (0.018 + kf * 0.004) + kf * 0.17).fract() * (w + 80.0) - 40.0;
                let by = hh * (0.18 + 0.40 * ((kf * 0.37).fract())) + (self.time * 1.3 + kf).sin() * 5.0;
                let fl = (self.time * (6.0 + kf * 0.5) + kf * 2.0).sin() * 3.5;
                let sz = 5.0 + (k % 3) as f32 * 2.0;
                let bc = Color::new(0.10, 0.10, 0.12, 0.85);
                draw_line(bx - sz, by - fl, bx, by, 1.5, bc);
                draw_line(bx, by, bx + sz, by - fl, 1.5, bc);
            }
        }

        // nuvole stratificate (ripetizione orizzontale continua, senza taglio netto)
        let tc = env.cloud;
        for (i, cl) in self.clouds.iter().enumerate() {
            let fade = (env.cloud_cover * CLOUD_COUNT as f32 - i as f32).clamp(0.0, 1.0);
            if fade <= 0.0 {
                break;
            }
            let span = w * 1.6;
            let off = self.time * 4.0 * cl.layer + self.bg_scroll * 0.2 * cl.layer + self.gust * 30.0 * cl.layer;
            let base = (cl.x * span + off).rem_euclid(span) - w * 0.3;
            let persp = 0.55 + 0.75 * (1.0 - cl.y / 0.36);
            let dw = w * 0.34 * cl.scale * persp;
            let dh = dw * 96.0 / 256.0;
            let y = cl.y * h;
            // copie sfalsate per coprire tutta la larghezza schermo (nessun fade ai bordi schermo:
            // il bordo morbido e' gia' nella texture su tutti e 4 i lati)
            let mut k = -1.0f32;
            while k * span + base < w + dw {
                let x = base + k * span;
                if x + dw >= -dw * 0.1 {
                    let a = env.cloud_a * fade;
                    if a > 0.001 {
                        draw_texture_ex(
                            &self.cloud_tex,
                            x,
                            y,
                            Color::new(tc.r, tc.g, tc.b, a),
                            DrawTextureParams {
                                dest_size: Some(vec2(dw, dh)),
                                source: Some(Rect::new(0.0, cl.variant as f32 * 96.0, 256.0, 96.0)),
                                ..Default::default()
                            },
                        );
                    }
                }
                k += 1.0;
                if k > 4.0 { break; }
            }
        }
        // cielo coperto: velo uniforme
        let over = ((env.cloud_cover - 0.75) / 0.25).clamp(0.0, 1.0);
        if over > 0.01 {
            let va = 0.28 * over * env.cloud_a;
            let solid = hh * 0.40;
            // strisce adiacenti SENZA sovrapposizione (con alpha < 1 una sovrapposizione
            // di 1 px raddoppierebbe l'opacita' e disegnerebbe righe orizzontali)
            draw_rectangle(0.0, 0.0, w, solid, Color::new(tc.r, tc.g, tc.b, va));
            let n = 32;
            for i in 0..n {
                let y0 = solid + (hh - solid) * i as f32 / n as f32;
                let y1 = solid + (hh - solid) * (i + 1) as f32 / n as f32;
                let f = 1.0 - (i as f32 + 0.5) / n as f32;
                draw_rectangle(0.0, y0, w, y1 - y0, Color::new(tc.r, tc.g, tc.b, va * f * f * (3.0 - 2.0 * f)));
            }
        }

        // luna: sempre quando il cielo e' notte, in alto a sinistra (indipendente dall'ora)
        if env.stars > 0.02 {
            let cover = ((1.0 - sstep(0.60, 1.0, env.cloud_cover)) * (1.0 - precip) * fogk).max(0.6);
            let mv = sstep(0.02, 0.30, env.stars) * cover;
            if mv > 0.02 {
                let mx = w * 0.30;
                let my = hh * 0.30;
                let hs = h * 0.30;
                draw_texture_ex(&fx.tex, mx - hs * 0.5, my - hs * 0.5, Color::new(0.70, 0.78, 1.0, 0.30 * mv),
                    DrawTextureParams { dest_size: Some(vec2(hs, hs)), source: Some(fx.sun), ..Default::default() });
                let ms = h * 0.11;
                draw_texture_ex(&fx.tex, mx - ms * 0.5, my - ms * 0.5, Color::new(1.0, 1.0, 1.0, mv),
                    DrawTextureParams { dest_size: Some(vec2(ms, ms)), source: Some(fx.moon), ..Default::default() });
            }
        }

        // catene montuose (o skyline) con foschia e parallasse; al cambio di
        // livello la scenografia precedente sfuma nella nuova
        let tints = self.mountain_tints();
        let brooklyn = is_brooklyn_bridge_level(&LEVELS[self.level - 1]);
        let tropical = is_tropical_coast_level(&LEVELS[self.level - 1]);
        // sulla strada oceanica, sul Ponte di Brooklyn e sulla costa tropicale niente catene montuose
        let open_sky = is_ocean_level(&LEVELS[self.level - 1]) || brooklyn || tropical;
        if !open_sky && self.mount_fade < 1.0 {
            self.draw_scenery(self.mount_prev, self.city_prev, 1.0, w, h, tints);
        }
        if !open_sky {
            self.draw_scenery(self.mount_cur, self.city_cur, self.mount_fade, w, h, tints);
        }

        // Ponte di Brooklyn: skyline di New York al crepuscolo (silhouette di
        // grattacieli con qualche finestra accesa) e leggera parallasse sulle curve.
        if brooklyn {
            let horizon = hh * 1.04;
            let light = env.light.clamp(0.35, 1.0);
            for layer in 0..2usize {
                let (par, hmax, base, alpha) = if layer == 0 {
                    (0.10f32, hh * 0.58, mix(rgb(78, 82, 124), env.fog, 0.42), 0.90f32)
                } else {
                    (0.18f32, hh * 0.82, mix(rgb(34, 36, 60), env.fog, 0.18), 1.0f32)
                };
                let body = mix(shade(base, light), env.fog, 0.08);
                let col = Color::new(body.r, body.g, body.b, alpha);
                let off = self.bg_scroll * par + if layer == 0 { 80.0 } else { 460.0 };
                let cycle = w.max(640.0) * 1.35;
                let start = -off.rem_euclid(cycle);
                let nb = if layer == 0 { 20usize } else { 15usize };
                let slot = cycle / nb as f32;
                let base_col = mix(col, env.fog, 0.16);
                draw_rectangle(0.0, horizon - hh * 0.045, w, hh * 0.14, base_col);
                for copy in -1..=1 {
                    let cx0 = start + copy as f32 * cycle;
                    for j in 0..nb {
                        let id = (j as u32).wrapping_mul(37).wrapping_add(layer as u32 * 503);
                        let r1 = hash2(id, 5);
                        let r2 = hash2(id, 11);
                        let bw = slot * (0.72 + 0.52 * r1);
                        let x = cx0 + j as f32 * slot + (r2 - 0.5) * slot * 0.10;
                        if x + bw < -4.0 || x > w + 4.0 {
                            continue;
                        }
                        let tall = if layer == 1 && r2 > 0.82 { 0.88 } else { 0.34 + 0.54 * hash2(id, 17) };
                        let bh = hmax * tall;
                        let top = horizon - bh;
                        draw_rectangle(x, top, bw, bh + hh * 0.16, col);
                        if r1 > 0.72 {
                            let cw = bw * (0.42 + 0.20 * r2);
                            let ch = bh * (0.14 + 0.10 * r1);
                            draw_rectangle(x + (bw - cw) * 0.5, top - ch, cw, ch + 1.0, col);
                            if r2 > 0.55 {
                                let sw = (bw * 0.08).max(1.5);
                                draw_rectangle(x + bw * 0.5 - sw * 0.5, top - ch - bh * 0.12, sw, bh * 0.12 + 1.0, col);
                            }
                        }
                        if layer == 1 {
                            let cols = ((bw / 9.0) as usize).clamp(2, 4);
                            let rows = ((bh / 14.0) as usize).clamp(2, 6);
                            let ww = (bw / cols as f32 * 0.34).clamp(1.5, 4.0);
                            let wh = (bh / rows as f32 * 0.36).clamp(1.5, 3.5);
                            for r in 0..rows {
                                for c in 0..cols {
                                    if hash2(id.wrapping_add(r as u32 * 29 + c as u32 * 67), 23) < 0.70 {
                                        continue;
                                    }
                                    let wx = x + (c as f32 + 0.34) * bw / cols as f32;
                                    let wy = top + (r as f32 + 0.32) * bh / rows as f32;
                                    let wc = Color::new(1.0, 0.78, 0.44, 0.72 * alpha * (0.75 + 0.25 * r2));
                                    draw_rectangle(wx, wy, ww, wh, wc);
                                }
                            }
                        }
                    }
                }
            }
        }

        // Grande strada oceanica: orizzonte marino
        if is_ocean_level(&LEVELS[self.level - 1]) {
            let top = hh * 0.93;
            let sea = mix(rgb(46, 118, 168), env.fog, 0.10);
            draw_rectangle(0.0, top, w, hh - top + h * 0.03, sea);
            draw_rectangle(0.0, top, w, 2.0, mix(sea, env.fog, 0.6));
        }

        // Costa tropicale - Parrot Rock: solo forme 2D procedurali (nessuna texture extra)
        if tropical {
            let horizon = hh * 0.93;
            // cielo limpido: nuvole bianche morbide
            let drift = self.time * 5.0 + self.bg_scroll * 0.025;
            for ci in 0..3usize {
                let cf = ci as f32;
                let cx = (w * (0.14 + 0.29 * cf) + drift * (0.45 + 0.10 * cf)).rem_euclid(w * 1.30) - w * 0.15;
                let cy = hh * (0.15 + 0.08 * ((cf * 0.37 + 0.2).fract()));
                let cs = h * (0.045 + 0.012 * cf);
                for pi in 0..5usize {
                    let pf = pi as f32;
                    let px = cx + (pf - 2.0) * cs * 0.78;
                    let py = cy + (pf * 1.7).sin() * cs * 0.18;
                    let pr = cs * (0.78 + 0.30 * (pf * 2.3).sin().abs());
                    draw_texture_ex(
                        &self.atlas.tex,
                        px - pr,
                        py - pr * 0.55,
                        Color::new(1.0, 1.0, 1.0, 0.72),
                        DrawTextureParams { dest_size: Some(vec2(pr * 2.0, pr * 1.1)), source: Some(self.atlas.glow), ..Default::default() },
                    );
                }
            }
            // mare turchese a destra con riva diagonale e schiuma chiara
            let sea_col = mix(rgb(30, 172, 176), env.fog, 0.05);
            let sea_light = mix(rgb(88, 214, 204), env.fog, 0.08);
            quad((w * 0.50, horizon), (w, horizon), (w, hh * 1.20), (w * 0.62, hh * 1.20), sea_col);
            quad((w * 0.57, horizon), (w * 0.82, horizon), (w * 0.90, hh * 1.20), (w * 0.66, hh * 1.20), sea_light);
            draw_rectangle(w * 0.50, horizon - 1.0, w * 0.50, 2.0, mix(sea_col, env.fog, 0.62));
            let foam = rgb(238, 252, 248);
            for fi in 0..3usize {
                let ff = fi as f32;
                let wob = (self.time * 0.8 + ff * 1.3).sin() * w * 0.006;
                let x0 = w * (0.500 - ff * 0.010) + wob;
                let x1 = w * (0.620 - ff * 0.012) + wob * 0.7;
                draw_line(x0, horizon + 3.0, x1, hh * 1.20, 3.2 - ff as f32 * 0.7,
                    Color::new(foam.r, foam.g, foam.b, 0.80 - ff as f32 * 0.20));
            }
            // faraglioni arancione-rossastri su due piani (lontano velato, vicino stratificato)
            let stack_cycle = w * 0.72;
            for &(scale, haze, speed, shift) in [(0.62f32, 0.45f32, 0.045f32, 0.5f32), (1.0, 0.08, 0.07, 0.0)].iter() {
                let stack_off = (self.bg_scroll * speed).rem_euclid(stack_cycle);
                for copy in 0..2usize {
                    let base = w * 0.52 - stack_off + copy as f32 * stack_cycle;
                    for si in 0..3usize {
                        let x = base + (si as f32 + shift) * stack_cycle / 3.0 + w * 0.03;
                        if x < w * 0.50 || x > w * 1.08 {
                            continue;
                        }
                        let hgt = hh * (0.11 + 0.06 * (((si * 7 + 3) % 5) as f32) / 4.0) * scale;
                        let wid = hgt * (1.70 + 0.30 * (si % 2) as f32);
                        let by = horizon + 6.0;
                        let col_a = mix(rgb(188, 84, 46), env.fog, haze);
                        let col_b = mix(rgb(226, 128, 68), env.fog, haze);
                        let col_c = mix(rgb(128, 52, 36), env.fog, haze);
                        let band = mix(rgb(244, 178, 116), env.fog, haze);
                        let slices = 12usize;
                        for k in 0..slices {
                            let tm = (k as f32 + 0.5) / slices as f32;
                            let prof = (1.0 - 0.40 * tm * tm * tm) * (0.90 + 0.10 * (tm * 9.0 + si as f32 * 1.7).sin().abs());
                            let half = wid * 0.5 * prof.max(0.20);
                            let bh = hgt / slices as f32 + 1.0;
                            let y = by - hgt * tm - bh;
                            draw_rectangle(x - half, y, half * 2.0, bh, col_a);
                            draw_rectangle(x - half, y, half * 0.9, bh, mix(col_a, col_b, 0.58));
                            draw_rectangle(x + half * 0.15, y, half * 0.85, bh, col_c);
                            if k % 4 == 2 {
                                draw_rectangle(x - half, y, half * 1.6, bh * 0.30, band);
                            }
                        }
                        draw_rectangle(x - wid * 0.62, by - 2.0, wid * 1.24, 4.0, Color::new(foam.r, foam.g, foam.b, 0.80));
                        draw_rectangle(x - wid * 0.40, by + 2.0, wid * 0.80, 2.0, Color::new(foam.r, foam.g, foam.b, 0.55));
                    }
                }
            }
            // banchina erbosa/sabbiosa a sinistra
            let bank_grass = mix(rgb(112, 172, 86), env.fog, 0.06);
            let bank_dark = mix(rgb(74, 140, 70), env.fog, 0.08);
            let sand_col = mix(rgb(232, 214, 170), env.fog, 0.06);
            quad((0.0, horizon), (w * 0.46, horizon), (w * 0.30, hh * 1.20), (0.0, hh * 1.20), bank_grass);
            quad((w * 0.30, horizon), (w * 0.46, horizon), (w * 0.30, hh * 1.20), (w * 0.22, hh * 1.20), sand_col);
            for k in 0..7usize {
                let kf = k as f32;
                let gx = w * (0.01 + 0.05 * kf);
                let gy = horizon + hh * 0.25 * (0.18 + 0.11 * kf);
                let gw = w * (0.05 + 0.012 * ((k % 3) as f32));
                let c = if k % 2 == 0 { bank_dark } else { bank_grass };
                draw_rectangle(gx, gy, gw, hh * 0.035, c);
            }
            // sporadiche bancarelle/tettoie in legno con tetto verde-acqua
            for (bi, (sx, sy, ss)) in [(w * 0.075, hh * 1.00, 1.0f32), (w * 0.255, hh * 1.00, 0.72f32)].iter().enumerate() {
                let wood = rgb(136, 92, 56);
                let wood_d = rgb(102, 68, 44);
                let roof_a = rgb(48, 164, 148);
                let roof_b = rgb(82, 198, 176);
                let hw = w * 0.075 * ss;
                let hh2 = hh * 0.17 * ss;
                let post_w = (w * 0.008 * ss).max(2.0);
                let sway = (self.time * 0.6 + bi as f32 * 1.9).sin() * 1.2;
                draw_rectangle(*sx - hw * 0.78, *sy - hh2 * 0.72, post_w, hh2 * 0.72, wood_d);
                draw_rectangle(*sx + hw * 0.78 - post_w, *sy - hh2 * 0.72, post_w, hh2 * 0.72, wood_d);
                draw_rectangle(*sx - hw * 0.86, *sy - hh2 * 0.40, hw * 1.72, hh2 * 0.16, wood);
                draw_rectangle(*sx - hw * 0.86, *sy - hh2 * 0.40, hw * 1.72, hh2 * 0.045, mix(wood, rgb(200, 160, 110), 0.5));
                let rx = *sx + sway;
                quad((rx - hw * 1.05, *sy - hh2 * 0.68), (rx - hw * 0.70, *sy - hh2 * 0.98),
                    (rx + hw * 0.70, *sy - hh2 * 0.98), (rx + hw * 1.05, *sy - hh2 * 0.68), roof_a);
                quad((rx - hw * 1.05, *sy - hh2 * 0.68), (rx + hw * 1.05, *sy - hh2 * 0.68),
                    (rx + hw * 0.95, *sy - hh2 * 0.58), (rx - hw * 0.95, *sy - hh2 * 0.58), roof_b);
                for st in 0..3usize {
                    let t = (st as f32 + 0.5) / 3.0;
                    let lx = rx - hw * 0.98 + hw * 1.96 * t;
                    draw_line(lx, *sy - hh2 * 0.68, rx + (lx - rx) * 0.72, *sy - hh2 * 0.96, 1.5,
                        Color::new(0.86, 0.98, 0.94, 0.50));
                }
            }
            // cartello stradale verde a bordo strada (non bloccante, sfondo)
            let sign_x = w * 0.160;
            let sign_y = hh * 0.845;
            let sign_w = w * 0.100;
            let sign_h = hh * 0.085;
            draw_rectangle(sign_x + sign_w * 0.47, sign_y + sign_h * 0.85, (w * 0.008).max(2.0), hh * 0.17, rgb(118, 122, 120));
            draw_rectangle(sign_x, sign_y, sign_w, sign_h, rgb(28, 128, 68));
            let sign_white = rgb(240, 248, 240);
            draw_rectangle(sign_x + 2.0, sign_y + 2.0, sign_w - 4.0, 2.0, sign_white);
            draw_rectangle(sign_x + 2.0, sign_y + sign_h - 4.0, sign_w - 4.0, 2.0, sign_white);
            draw_rectangle(sign_x + 2.0, sign_y + 2.0, 2.0, sign_h - 4.0, sign_white);
            draw_rectangle(sign_x + sign_w - 4.0, sign_y + 2.0, 2.0, sign_h - 4.0, sign_white);
            draw_rectangle(sign_x + sign_w * 0.16, sign_y + sign_h * 0.30, sign_w * 0.50, 2.0, sign_white);
            draw_rectangle(sign_x + sign_w * 0.16, sign_y + sign_h * 0.56, sign_w * 0.36, 2.0, sign_white);
            draw_line(sign_x + sign_w * 0.68, sign_y + sign_h * 0.26, sign_x + sign_w * 0.84, sign_y + sign_h * 0.42, 2.0, sign_white);
            draw_line(sign_x + sign_w * 0.84, sign_y + sign_h * 0.42, sign_x + sign_w * 0.68, sign_y + sign_h * 0.58, 2.0, sign_white);
            // cespugli fitti alla base delle palme
            let bush_cols = [rgb(28, 116, 68), rgb(40, 142, 78), rgb(62, 164, 92), rgb(22, 96, 64)];
            for bi in 0..18usize {
                let bf = bi as f32;
                let bx = w * (0.005 + 0.018 * bf) + (bf * 1.7).sin() * w * 0.008;
                if bx > w * 0.36 {
                    continue;
                }
                let base_y = horizon + hh * (0.06 + 0.025 * bf) + (bf * 2.3).sin() * hh * 0.015;
                let bw = w * (0.036 + 0.010 * ((bi * 5) % 3) as f32);
                let bh = hh * (0.050 + 0.020 * ((bi * 3) % 4) as f32);
                let c = bush_cols[bi % bush_cols.len()];
                draw_rectangle(bx, base_y - bh, bw, bh, c);
                draw_rectangle(bx + bw * 0.18, base_y - bh * 1.32, bw * 0.62, bh * 0.42, mix(c, rgb(110, 190, 100), 0.35));
            }
            // palme alte a sinistra con altezze, offset e inclinazioni variati
            let palms: [(f32, f32, f32, f32, f32); 5] = [
                (0.035, 0.510, 0.21, 0.3, 0.035),
                (0.105, 0.505, 0.19, 1.7, -0.030),
                (0.185, 0.500, 0.18, 3.1, 0.028),
                (0.255, 0.505, 0.22, 4.4, -0.038),
                (0.315, 0.500, 0.15, 5.6, 0.022),
            ];
            for &(pxf, pyf, phf, ph, lean) in palms.iter() {
                let base_x = w * pxf;
                let base_y = h * pyf;
                let height = h * phf;
                let bend = lean * height * 2.0;
                let sway = (self.time * 1.05 + ph).sin() * height * 0.012;
                let crown_x = base_x + bend + sway;
                let crown_y = base_y - height;
                let trunk = rgb(122, 88, 54);
                let trunk_hi = rgb(162, 122, 78);
                let segs = 8usize;
                let mut prev_x = base_x;
                let mut prev_y = base_y;
                for si in 1..=segs {
                    let t = si as f32 / segs as f32;
                    let nx = base_x + (bend + sway) * t * t;
                    let ny = base_y - height * t;
                    let th = lerp(9.0 * (h / 900.0).max(0.55), 4.0, t);
                    draw_line(prev_x, prev_y, nx, ny, th, trunk);
                    draw_line(prev_x - th * 0.22, prev_y, nx - th * 0.22, ny, th * 0.30, trunk_hi);
                    prev_x = nx;
                    prev_y = ny;
                }
                let frond_dark = rgb(22, 104, 66);
                let frond_mid = rgb(36, 146, 82);
                let frond_hi = rgb(88, 188, 104);
                for fi in 0..7usize {
                    let a = -PI + 0.38 + fi as f32 * (PI - 0.76) / 6.0;
                    let flen = height * 0.30 * (0.84 + 0.16 * (fi as f32 * 1.9).sin().abs());
                    let tip_x = crown_x + a.cos() * flen + sway * 0.5;
                    let tip_y = crown_y + a.sin() * flen * 0.55 + flen * 0.44;
                    let mid_x = crown_x + a.cos() * flen * 0.55;
                    let mid_y = crown_y + a.sin() * flen * 0.62 - flen * 0.06;
                    let fth = lerp(6.0 * (h / 900.0).max(0.55), 2.2, phf);
                    draw_line(crown_x, crown_y, mid_x, mid_y, fth, frond_dark);
                    draw_line(mid_x, mid_y, tip_x, tip_y, fth * 0.72, frond_mid);
                    draw_line(crown_x, crown_y, mid_x, mid_y, fth * 0.34, frond_hi);
                }
                let nut = rgb(98, 68, 42);
                draw_rectangle(crown_x - 4.0, crown_y + 2.0, 4.0, 4.0, nut);
                draw_rectangle(crown_x + 2.0, crown_y + 3.0, 4.0, 4.0, nut);
            }
        }

        // Sentiero del vulcano: sagoma naturale, cratere piatto, base sotto l'orizzonte
        if is_volcano_level(&LEVELS[self.level - 1]) {
            let vx = w * 0.72;
            let by = hh * 1.06;
            let top = hh * 0.46;
            let col = mix(rgb(34, 26, 30), env.fog, 0.28);
            let col2 = mix(rgb(52, 36, 38), env.fog, 0.22);
            // stratovulcano: profilo concavo (stile Fuji), cresta rocciosa irregolare, 1 colonna ogni 2 px
            let half = w * 0.40;
            let n = (half).max(40.0) as i32;
            let cw = half * 2.0 / n as f32;
            let rim = 0.055;
            let prof = |a: f32, sg: f32| -> f32 {
                let f = (1.0 - (-3.4 * a).exp()) / (1.0 - (-3.4f32).exp());
                let mid = (a * 3.14).sin().max(0.0);
                let rough = (a * 23.0 + sg * 1.7).sin() * 0.016 + (a * 57.0 + sg * 4.1).sin() * 0.010 + (a * 38.0 + sg * 0.6).sin().powi(3) * 0.018 * mid + (a * 83.0 - sg * 2.2).sin() * 0.005
                    + (a * 9.0 - sg * 2.0).sin() * 0.022 * mid + (a * 131.0).sin() * 0.003;
                let notch = if a < rim { -((1.0 - a / rim) * 0.035) } else { 0.0 };
                let asym = if sg > 0.0 { 0.015 * a } else { -0.010 * a };
                top + (by - top) * (f * 0.97 + rough + notch + asym).clamp(0.0, 1.2)
            };
            for i in 0..n {
                let x = vx - half + i as f32 * cw;
                let xc = x + cw * 0.5;
                let sg = if xc < vx { -1.0 } else { 1.0 };
                let a = ((xc - vx).abs() / half).min(1.0);
                let y = prof(a, sg);
                let shade = 0.5 + 0.5 * (a * 9.0 + sg * 0.7).sin().abs();
                let c = mix(col, col2, if sg < 0.0 { 0.55 } else { 0.15 } * shade);
                let hz = hh * 1.0;
                let vh = (hz - y).max(1.0);
                let sl = 6;
                for q in 0..sl {
                    let y0 = y + vh * q as f32 / sl as f32;
                    let t = (q as f32 + 0.5) / sl as f32;
                    let fg = (a * 0.2 + t.powf(2.2) * 0.75).min(0.9);
                    draw_rectangle(x, y0, cw + 1.0, vh / sl as f32 + 1.0, mix(c, env.fog, fg));
                }
                draw_rectangle(x, hz, cw + 1.0, by - hz + 1.0, mix(c, env.fog, 0.9));
            }
            // colate di lava sui fianchi alti
            let lglow = (1.0 - env.rain.min(1.0)) * 0.6;
            for k in 0..4 {
                let sgn = if k % 2 == 0 { -1.0 } else { 1.0 };
                let a0 = 0.03 + 0.012 * k as f32;
                let a1 = a0 + 0.07 + 0.02 * k as f32;
                let (x0, x1) = (vx + sgn * a0 * half, vx + sgn * (a1 + 0.01 * (k as f32 * 2.3).sin()) * half);
                draw_line(x0, prof(a0, sgn) + 1.0, x1, prof(a1, sgn) + 2.0, 2.0, Color::new(1.0, 0.38, 0.10, 0.55 * lglow));
            }
            // cratere piatto + bagliore lavico interno
            quad((vx-w*0.024,top+hh*0.035),(vx-w*0.018,top+hh*0.018),(vx+w*0.018,top+hh*0.018),(vx+w*0.024,top+hh*0.035), mix(rgb(70,34,28), env.fog, 0.18));
            let glow = (1.0 - env.rain.min(1.0)) * (1.0 - env.storm.min(1.0) * 0.5);
            let pulse = 0.75 + 0.25 * (self.time * 2.2).sin();
            let lava = Color::new(1.0, 0.42, 0.14, 0.55 * glow * pulse);
            draw_texture_ex(&self.atlas.tex, vx-w*0.09, top-hh*0.03, lava,
                DrawTextureParams { dest_size: Some(vec2(w*0.18, hh*0.12)), source: Some(self.atlas.glow), ..Default::default() });
            draw_texture_ex(&self.atlas.tex, vx-w*0.018, top+hh*0.005, Color::new(1.0,0.62,0.22,0.70*glow*pulse),
                DrawTextureParams { dest_size: Some(vec2(w*0.036, hh*0.03)), source: Some(self.atlas.glow), ..Default::default() });
            // fumo morbido che sale (alone sfumato, no cerchi netti)
            for i in 0..8 {
                let t = i as f32;
                let ph = (self.time * 0.10 + t * 0.19).fract();
                let drift = (self.time * 0.35 + t * 0.8).sin() * w * (0.006 + ph * 0.018);
                let x = vx + drift + ph * w * 0.012;
                let y = top - ph * hh * 0.30;
                let sz = w * (0.030 + ph * 0.055);
                let a = (1.0 - ph) * 0.30 * glow;
                draw_texture_ex(&self.atlas.tex, x-sz, y-sz*0.55, Color::new(0.72,0.70,0.70,a),
                    DrawTextureParams { dest_size: Some(vec2(sz*2.0, sz*1.1)), source: Some(self.atlas.glow), ..Default::default() });
            }
        }

        // foschia graduale all'orizzonte: fonde montagne e cielo con un gradiente
        // continuo (una sola chiamata, nessuna banda orizzontale)
        let y0 = hh * 0.68;
        let y1 = hh * 1.10;
        draw_texture_ex(
            &fx.tex,
            0.0,
            y0,
            env.fog,
            DrawTextureParams {
                dest_size: Some(vec2(w, y1 - y0)),
                source: Some(fx.haze),
                ..Default::default()
            },
        );
        // velo di nebbia lungo il percorso (solo Foresta nebbiosa): due passate
        // del gradiente, una a meta' strada e una piu' vicina, a bassa opacita'
        if is_misty_forest_level(&LEVELS[self.level - 1]) {
            let vy0 = hh * 0.55;
            let vy1 = hh * 1.02;
            let mut vc = env.fog;
            vc.a = 0.75;
            draw_texture_ex(
                &fx.tex,
                0.0,
                vy0,
                vc,
                DrawTextureParams {
                    dest_size: Some(vec2(w, vy1 - vy0)),
                    source: Some(fx.haze),
                    ..Default::default()
                },
            );
        }
        if is_dense_wood_level(&LEVELS[self.level - 1]) {
            // foschia verde-oro e due lame di luce tra le chiome
            let vy0 = hh * 0.55;
            let mut vc = mix(env.fog, rgb(196, 204, 164), 0.30);
            vc.a = 0.28;
            draw_texture_ex(
                &fx.tex,
                0.0,
                vy0,
                vc,
                DrawTextureParams { dest_size: Some(vec2(w, hh * 1.03 - vy0)), source: Some(fx.haze), ..Default::default() },
            );
            for k in 0..2 {
                let x = w * (0.22 + 0.46 * k as f32) + (self.time * 0.10 + k as f32 * 2.0).sin() * w * 0.02;
                let a = 0.040 * env.light;
                quad((x, 0.0), (x + w * 0.05, 0.0), (x + w * 0.16, hh * 0.98), (x + w * 0.09, hh * 0.98), Color::new(1.0, 0.95, 0.76, a));
            }
            // stormi: lontano (piccolo, lento) e vicino; ali a 3 fotogrammi
            for &(period, cross, size, y0, count) in [(17.0f32, 12.0f32, 0.006f32, 0.10f32, 5), (11.0, 7.0, 0.010, 0.17, 7)].iter() {
                let t = (self.time + period * 0.8) % period;
                if t > cross {
                    continue;
                }
                let lead = -0.15 * w + 1.3 * w * t / cross;
                let r = w * size;
                for b in 0..count {
                    let rank = ((b + 1) / 2) as f32;
                    let side = if b % 2 == 0 { 1.0 } else { -1.0 };
                    let x = lead - rank * r * 2.6;
                    let y = h * y0 + side * rank * r * 1.3 + (self.time * 2.0 + b as f32).sin() * r * 0.3;
                    let wing = [-0.7f32, 0.0, 0.6][((self.time * 9.0) as usize + b) % 3] * r;
                    let col = Color::new(0.14, 0.17, 0.18, 0.85);
                    draw_line(x - r, y + wing, x, y, 1.6, col);
                    draw_line(x, y, x + r, y + wing, 1.6, col);
                }
            }
        }
        // Foresta di bambù: nebbia leggera e fasci di luce filtrata tra le canne
        if is_bamboo_forest_level(&LEVELS[self.level - 1]) {
            let vy0 = hh * 0.50;
            let vy1 = hh * 1.04;
            let mut vc = mix(env.fog, rgb(198, 222, 184), 0.28);
            vc.a = 0.34;
            draw_texture_ex(
                &fx.tex,
                0.0,
                vy0,
                vc,
                DrawTextureParams {
                    dest_size: Some(vec2(w, vy1 - vy0)),
                    source: Some(fx.haze),
                    ..Default::default()
                },
            );
            for k in 0..4 {
                let kf = k as f32;
                let sway = (self.time * 0.12 + kf * 1.7).sin() * w * 0.022;
                let x = w * (0.10 + 0.24 * kf) + sway;
                let a = (0.035 + 0.020 * (self.time * 0.55 + kf * 2.1).sin()).max(0.0);
                quad(
                    (x, 0.0),
                    (x + w * 0.055, 0.0),
                    (x + w * 0.150, hh * 0.98),
                    (x + w * 0.085, hh * 0.98),
                    Color::new(0.96, 1.0, 0.80, a),
                );
            }
        }
    }

    /// Nebbia di livello: nella "Foresta nebbiosa" la foschia cresce piu' in fretta
    /// con la profondita' (carreggiata e alberi), lasciando limpido il primo piano.
    fn fogf(&self, n: usize, density: f32) -> f32 {
        let f = fog_factor(n, density);
        if is_misty_forest_level(&LEVELS[self.level - 1]) {
            let t = n as f32 / DRAW_DIST as f32;
            let boost = sstep(0.02, 0.38, t) * 0.93;
            return (f + (1.0 - f) * boost).min(0.995);
        }
        if is_dense_wood_level(&LEVELS[self.level - 1]) {
            let boost = sstep(0.12, 0.65, n as f32 / DRAW_DIST as f32) * 0.22;
            return (f + (1.0 - f) * boost).min(0.995);
        }
        if is_bamboo_forest_level(&LEVELS[self.level - 1]) {
            // nebbia leggera tra le canne, più morbida rispetto alla foresta nebbiosa
            let t = n as f32 / DRAW_DIST as f32;
            let boost = sstep(0.04, 0.55, t) * 0.30;
            return (f + (1.0 - f) * boost).min(0.995);
        }
        f
    }

    /// Scostamento laterale dei cammelli: passo lento e limitato, così anche
    /// quelli vicini restano sempre oltre il ciglio della strada.
    fn sprite_offset(&self, s: &Sprite, idx: usize) -> f32 {
        if let Kind::Camel(seed) = s.kind {
            let t = self.time * 0.22 + seed as f32 * 0.9 + idx as f32 * 0.017;
            s.offset + t.sin() * 0.26
        } else {
            s.offset
        }
    }

    /// Fase della camminata: quattro fotogrammi di zampe in movimento.
    fn camel_phase(&self, s: &Sprite, idx: usize) -> f32 {
        let seed = if let Kind::Camel(v) = s.kind { v as f32 } else { 0.0 };
        self.time * 2.1 + seed * 0.8 + idx as f32 * 0.23
    }

    /// Mulini a vento dell'altopiano: torre chiara ancorata ai prati e tre pale
    /// che ruotano lentamente con il tempo. Chiamata dopo sfondo/montagne/foschia.
    fn draw_windmills(&self, w: f32, h: f32, base_idx: usize, proj: &[Proj; DRAW_DIST], clip: &[f32; DRAW_DIST]) {
        let hw = w * 0.5;
        let hh = h * 0.5;
        let fogc = self.env_base.fog;
        for n in (0..DRAW_DIST).rev() {
            if n < 20 {
                continue; // niente mulini giganti in primo piano: restano ai lati/all'orizzonte
            }
            let p = proj[n];
            if !p.ok || p.scale <= 0.0 {
                continue;
            }
            let idx = (base_idx + n) % self.track.len();
            for s in &self.track[idx].sprites {
                if !matches!(s.kind, Kind::Windmill) {
                    continue;
                }
                let by = p.y1;
                if by < clip[n] {
                    continue; // coperto da un rilievo più vicino
                }
                let kx = p.scale * hw;
                let ky = p.scale * hh;
                let x = p.x1 + s.offset * p.w1;
                let th = 3100.0 * s.scale * ky;
                if th < 8.0 {
                    continue;
                }
                let bw = 620.0 * s.scale * kx;
                let tw = 340.0 * s.scale * kx;

                // più la scena è lontana, più il mulino si fonde con la foschia,
                // ma resta sempre leggibile (non sparisce come i vecchi sprite).
                let f = (self.fogf(n, self.env_base.fog_density) * 0.70).min(0.78);
                let mut tc = mix(rgb(232, 226, 206), fogc, f);
                tc.a = 1.0;
                let mut bc = mix(rgb(245, 239, 220), fogc, f * 0.85);
                bc.a = 1.0;
                let mut hc = mix(rgb(110, 112, 118), fogc, f);
                hc.a = 1.0;
                let basec = mix(rgb(92, 94, 98), fogc, f);

                // torre trapezoidale: base larga sui prati giallastri
                quad((x - bw * 0.5, by), (x + bw * 0.5, by), (x + tw * 0.5, by - th), (x - tw * 0.5, by - th), tc);
                quad((x, by), (x + bw * 0.5, by), (x + tw * 0.5, by - th), (x, by - th), mix(tc, rgb(112, 108, 96), 0.24));
                quad((x - bw * 0.52, by), (x + bw * 0.52, by), (x + bw * 0.46, by - th * 0.08), (x - bw * 0.46, by - th * 0.08), basec);

                // tre pale che ruotano lentamente con il tempo
                let hub_y = by - th * 0.92;
                let r = th * 0.44;
                let phase = self.time * 0.12 + s.offset * 0.13 + idx as f32 * 0.017;
                for j in 0..3 {
                    let ang = phase + j as f32 * (2.0 * std::f32::consts::PI / 3.0);
                    let dx = ang.sin();
                    let dy = -ang.cos();
                    let px = -dy;
                    let py = dx;
                    let w0 = r * 0.10;
                    let w1 = r * 0.17;
                    let i0 = r * 0.16;
                    let tip = (x + dx * r, hub_y + dy * r);
                    let a = (x + dx * i0 + px * w0, hub_y + dy * i0 + py * w0);
                    let b = (x + dx * i0 - px * w0, hub_y + dy * i0 - py * w0);
                    let c = (x + dx * r * 0.86 - px * w1, hub_y + dy * r * 0.86 - py * w1);
                    let d = (x + dx * r * 0.86 + px * w1, hub_y + dy * r * 0.86 + py * w1);
                    quad(a, b, c, d, bc);
                    quad(a, (a.0 - px * w0, a.1 - py * w0), (c.0 - px * w1, c.1 - py * w1), c, mix(bc, hc, 0.28));
                    draw_triangle(vec2(c.0, c.1), vec2(d.0, d.1), vec2(tip.0, tip.1), mix(bc, hc, 0.18));
                }
                draw_circle(x, hub_y, (r * 0.11).max(1.5), hc);
            }
        }
    }

    // -----------------------------------------------------------------
    /// Grande strada oceanica: a sinistra ciglio e mare, a destra la parete
    /// di terra e roccia chiara con ciuffi di macchia mediterranea.
    fn draw_ocean_sides(&self, w: f32, idx: usize, p: &Proj, f: f32, fogc: Color) {
        let alt = (idx / RUMBLE_LEN) % 2 == 0;
        // mare oltre il ciglio
        let sea = mix(if alt { rgb(36, 112, 160) } else { rgb(40, 120, 168) }, fogc, f * 0.85);
        quad((0.0, p.y1), (p.x1 - p.w1 * 2.7, p.y1), (p.x2 - p.w2 * 2.7, p.y2), (0.0, p.y2), sea);
        let foam = mix(rgb(226, 238, 240), fogc, f);
        quad((p.x1 - p.w1 * 2.82, p.y1), (p.x1 - p.w1 * 2.7, p.y1), (p.x2 - p.w2 * 2.7, p.y2), (p.x2 - p.w2 * 2.82, p.y2), foam);
        if hash2(idx as u32, 91) > 0.82 {
            let x = p.x1 - p.w1 * (3.2 + 4.0 * hash2(idx as u32, 17));
            draw_rectangle(x, p.y1 - 1.0, p.w1 * 0.25, 2.0, foam);
        }

        // altezza della parete: onda continua, richiude il giro senza scalini
        let n = self.track.len();
        let height = |i: usize| {
            let a = (i % n) as f32 / n as f32 * PI * 2.0;
            1.45 + 0.45 * (a * 9.0).sin() + 0.22 * (a * 31.0).sin() + 0.14 * hash2((i % n) as u32 / 3, 5)
        };
        let (h1, h2) = (height(idx), height(idx + 1));
        // (distanza laterale, frazione di altezza) dei gradoni, dal piede alla cresta
        let prof = [(1.62f32, 0.0f32), (2.05, 0.34), (2.35, 0.62), (3.10, 1.0)];
        let cols = [rgb(150, 118, 84), rgb(188, 158, 116), rgb(166, 138, 102)];
        for k in 0..3 {
            let (a, ha) = prof[k];
            let (b, hb) = prof[k + 1];
            let shade_k = 0.94 + 0.12 * hash2((idx / 2) as u32, k as u32 + 40);
            let col = mix(clampc(shade(cols[k], shade_k)), fogc, f);
            quad(
                (p.x1 + p.w1 * a, p.y1 - p.w1 * h1 * ha),
                (p.x1 + p.w1 * b, p.y1 - p.w1 * h1 * hb),
                (p.x2 + p.w2 * b, p.y2 - p.w2 * h2 * hb),
                (p.x2 + p.w2 * a, p.y2 - p.w2 * h2 * ha),
                col,
            );
            // stratificazione rocciosa orizzontale (stile NFS anni '90)
            let bands = 4 + (k as i32);
            for s in 0..bands {
                let t0 = (s as f32 + 0.15 + 0.25 * hash2(idx as u32, 200 + s as u32 + k as u32 * 10)) / bands as f32;
                let t1 = (t0 + 0.06).min(0.98);
                let ha0 = lerp(ha, hb, t0);
                let ha1 = lerp(ha, hb, t1);
                let aa0 = lerp(a, b, t0);
                let aa1 = lerp(a, b, t1);
                let dark_band = mix(shade(col, 0.72), fogc, f);
                quad(
                    (p.x1 + p.w1 * aa0, p.y1 - p.w1 * h1 * ha0),
                    (p.x1 + p.w1 * aa1, p.y1 - p.w1 * h1 * ha1),
                    (p.x2 + p.w2 * aa1, p.y2 - p.w2 * h2 * ha1),
                    (p.x2 + p.w2 * aa0, p.y2 - p.w2 * h2 * ha0),
                    dark_band,
                );
            }
            // crepe diagonali leggere
            if hash2(idx as u32, 300 + k as u32) > 0.45 {
                let t = 0.2 + 0.6 * hash2(idx as u32, 310 + k as u32);
                let x0 = lerp(p.x1 + p.w1 * lerp(a, b, t), p.x2 + p.w2 * lerp(a, b, t), 0.1);
                let y0 = lerp(p.y1 - p.w1 * h1 * lerp(ha, hb, t), p.y2 - p.w2 * h2 * lerp(ha, hb, t), 0.1);
                let x1 = lerp(p.x1 + p.w1 * lerp(a, b, t + 0.08), p.x2 + p.w2 * lerp(a, b, t + 0.08), 0.85);
                let y1 = lerp(p.y1 - p.w1 * h1 * lerp(ha, hb, t + 0.18), p.y2 - p.w2 * h2 * lerp(ha, hb, t + 0.18), 0.85);
                draw_line(x0, y0, x1, y1, 1.0, Color::new(0.12, 0.10, 0.08, 0.18 * (1.0 - f)));
            }
        }
        // pianoro oltre la cresta, fino al bordo dello schermo
        let (c1, c2) = (p.x1 + p.w1 * 3.10, p.x2 + p.w2 * 3.10);
        let (t1, t2) = (p.y1 - p.w1 * h1, p.y2 - p.w2 * h2);
        if c2 < w {
            let top = mix(rgb(140, 124, 88), fogc, f);
            quad((c1, t1), (w.max(c1), t1), (w.max(c1), t2), (c2, t2), top);
            quad((c1, t1), (w.max(c1), t1), (w.max(c1), p.y1), (c1, p.y1), top);
        }
        // cespugli aggrappati al pendio (piu' fitti per senso di velocita')
        if idx % 2 == 0 {
            let r = hash2(idx as u32, 71);
            let k = if r > 0.66 { 1 } else if r > 0.33 { 2 } else { 0 };
            let (a, ha) = prof[k];
            let base = (p.w1 * (0.06 + 0.08 * hash2(idx as u32, 72))).max(1.0);
            let (bx, by) = (p.x1 + p.w1 * a, p.y1 - p.w1 * h1 * ha);
            draw_circle(bx, by, base, mix(rgb(52, 76, 38), fogc, f));
            draw_circle(bx - base * 0.25, by - base * 0.35, base * 0.65, mix(rgb(90, 118, 56), fogc, f));
            // secondo cespuglio vicino per infittire il ciglio
            let bbx = bx + base * (0.9 + 0.4 * hash2(idx as u32, 73));
            let bby = by + base * 0.15;
            draw_circle(bbx, bby, base * 0.75, mix(rgb(44, 70, 34), fogc, f));
            draw_circle(bbx + base * 0.15, bby - base * 0.25, base * 0.45, mix(rgb(104, 136, 66), fogc, f));
        }
    }

    /// Borgo sterrato: solchi, pozzanghere, foglie secche, muretti a secco, alberi autunnali e casolari.
    fn draw_village_seg(&self, idx: usize, n: usize, p: &Proj, f: f32, fogc: Color) {
        let col = |r: u8, g: u8, b: u8| mix(rgb(r, g, b), fogc, f);
        let hs = |k: f32| {
            let v = (idx as f32 * 12.9898 + k * 78.233).sin() * 43758.547;
            v - v.floor()
        };
        // punto a terra: u in semilarghezze strada, t tra bordo vicino (0) e lontano (1)
        let at = |u: f32, t: f32| (lerp(p.x1 + u * p.w1, p.x2 + u * p.w2, t), lerp(p.y1, p.y2, t));
        let patch = |u0: f32, u1: f32, t0: f32, t1: f32, c: Color| quad(at(u0, t0), at(u1, t0), at(u1, t1), at(u0, t1), c);

        // solchi dei carri
        for &u in [-0.48f32, 0.34].iter() {
            patch(u, u + 0.14, 0.0, 1.0, col(98, 80, 60));
        }
        // pozzanghere leggere (solo estetiche)
        if idx % 17 < 2 {
            let u = if (idx / 17) % 2 == 0 { -0.44 } else { 0.42 };
            let k = (idx % 17) as f32;
            draw_puddle(p, n, u, 0.19, (k * 0.5, (k + 1.0) * 0.5), idx - idx % 17, water_colors(), 1.0 - f);
        }
        // foglie secche a terra
        if n < 40 {
            for k in 0..5 {
                let (r, t) = (hs(k as f32), hs(k as f32 + 9.0));
                let u = if k < 3 { -1.35 + r * 0.6 } else { 0.75 + r * 0.6 };
                let c = [col(176, 110, 40), col(146, 82, 34), col(190, 146, 56)][k % 3];
                patch(u, u + 0.06, t * 0.7, t * 0.7 + 0.25, c);
            }
        }
        for &side in [-1.0f32, 1.0].iter() {
            // casolari in pietra con tetto in ardesia e camino (sfondo)
            if idx % 46 == if side < 0.0 { 8 } else { 31 } {
                let cx = p.x1 + side * p.w1 * (4.6 + hs(side) * 1.2);
                let (bw, bh, y) = (p.w1 * 1.15, p.w1 * 0.55, p.y1);
                draw_rectangle(cx - bw * 0.5, y - bh, bw, bh, col(164, 152, 130));
                draw_rectangle(cx + bw * 0.22, y - bh - bw * 0.34, bw * 0.10, bw * 0.24, col(120, 102, 88));
                draw_triangle(vec2(cx - bw * 0.58, y - bh), vec2(cx + bw * 0.58, y - bh), vec2(cx, y - bh - bw * 0.36), col(86, 84, 90));
                draw_rectangle(cx - bw * 0.07, y - bh * 0.55, bw * 0.14, bh * 0.55, col(82, 56, 40));
                for &k in [-0.32f32, 0.22].iter() {
                    draw_rectangle(cx + bw * k, y - bh * 0.70, bw * 0.12, bh * 0.28, col(58, 66, 78));
                }
            }
            // alberi autunnali: tronco e pochi ciuffi
            if (idx + if side > 0.0 { 3 } else { 0 }) % 6 == 0 {
                let j = hs(side * 2.0);
                let cx = p.x1 + side * p.w1 * (2.35 + j * 1.1);
                let r = p.w1 * (0.30 + 0.12 * j);
                let y = p.y1;
                draw_rectangle(cx - r * 0.12, y - r * 1.7, r * 0.24, r * 1.7, col(84, 60, 42));
                let (dk, lt) = [((128, 62, 30), (184, 96, 36)), ((150, 104, 30), (208, 158, 48)), ((104, 76, 34), (156, 122, 46))]
                    [(hs(side * 5.0) * 3.0) as usize % 3];
                let dark = col(dk.0, dk.1, dk.2);
                let light = col(lt.0, lt.1, lt.2);
                draw_circle(cx - r * 0.65, y - r * 1.85, r * 0.75, dark);
                draw_circle(cx + r * 0.65, y - r * 1.95, r * 0.72, dark);
                draw_circle(cx, y - r * 2.45, r * 0.92, dark);
                draw_circle(cx - side * r * 0.25, y - r * 2.65, r * 0.60, light);
                draw_circle(cx - side * r * 0.70, y - r * 2.00, r * 0.42, light);
            }
            // muretto a secco continuo: faccia, giunti sfalsati e copertina
            let (ua, ub) = (side * 1.52, side * 1.66);
            let (ha, hb) = (p.w1 * 0.21, p.w2 * 0.21);
            let (xa, xb) = (p.x1 + ua * p.w1, p.x2 + ua * p.w2);
            let stone = if idx % 2 == 0 { col(142, 136, 120) } else { col(126, 120, 108) };
            quad((xa, p.y1), (xa, p.y1 - ha), (xb, p.y2 - hb), (xb, p.y2), stone);
            if n < 45 {
                let dark = col(86, 80, 70);
                draw_line(xa, p.y1 - ha * 0.5, xb, p.y2 - hb * 0.5, 1.0, dark);
                let low = idx % 2 == 0;
                let (a, b) = if low { (0.0, 0.5) } else { (0.5, 1.0) };
                draw_line(xa, p.y1 - ha * a, xa, p.y1 - ha * b, 1.0, dark);
            }
            quad((xa, p.y1 - ha), (p.x1 + ub * p.w1, p.y1 - ha * 1.08), (p.x2 + ub * p.w2, p.y2 - hb * 1.08), (xb, p.y2 - hb), col(170, 164, 146));
        }
    }

    /// Valle sul lago: acqua a sinistra oltre la riva e muretti bassi in pietra sui due lati.
    fn draw_valley_seg(&self, idx: usize, n: usize, p: &Proj, f: f32, fogc: Color) {
        let col = |r: u8, g: u8, b: u8| mix(rgb(r, g, b), fogc, f);
        let (s1, s2) = (p.x1 - 1.75 * p.w1, p.x2 - 1.75 * p.w2);
        if s1 > 0.0 || s2 > 0.0 {
            let water = if idx % 8 < 4 { col(54, 128, 194) } else { col(62, 138, 202) };
            quad((-20.0, p.y1), (s1.max(-20.0), p.y1), (s2.max(-20.0), p.y2), (-20.0, p.y2), water);
            quad((s1.max(-20.0), p.y1), ((s1 + p.w1 * 0.10).max(-20.0), p.y1), ((s2 + p.w2 * 0.10).max(-20.0), p.y2), (s2.max(-20.0), p.y2), col(204, 196, 160));
            if idx % 5 == 0 && n < 70 {
                let x = s1 - p.w1 * (0.5 + ((idx * 37) % 23) as f32 * 0.12);
                draw_rectangle(x, lerp(p.y1, p.y2, 0.5), p.w1 * 0.30, 2.0, col(196, 226, 244));
            }
        }
        for &side in [-1.0f32, 1.0].iter() {
            let (xa, xb) = (p.x1 + side * 1.10 * p.w1, p.x2 + side * 1.10 * p.w2);
            let (ta, tb) = (p.x1 + side * 1.24 * p.w1, p.x2 + side * 1.24 * p.w2);
            let (ha, hb) = (p.w1 * 0.13, p.w2 * 0.13);
            let stone = if idx % 2 == 0 { col(170, 164, 150) } else { col(150, 144, 132) };
            quad((xa, p.y1), (xa, p.y1 - ha), (xb, p.y2 - hb), (xb, p.y2), stone);
            quad((xa, p.y1 - ha), (ta, p.y1 - ha), (tb, p.y2 - hb), (xb, p.y2 - hb), col(204, 198, 182));
            if n < 40 {
                draw_line(xa, p.y1, xa, p.y1 - ha, 1.0, col(96, 90, 78));
            }
        }
    }

    /// Rally di campagna: pozzanghere, guadi trasversali e staccionate basse.
    fn draw_rally_seg(&self, idx: usize, n: usize, p: &Proj, f: f32, fogc: Color) {
        let col = |r: u8, g: u8, b: u8| mix(rgb(r, g, b), fogc, f);
        let at = |u: f32, t: f32| (lerp(p.x1 + u * p.w1, p.x2 + u * p.w2, t), lerp(p.y1, p.y2, t));
        // il guado si disegna anche nei 4 segmenti prima e dopo (solo grafica: sterrato umido)
        let ford_rel = (1..=3).find_map(|q| {
            let rel = idx as isize - (self.track.len() * q / 4) as isize;
            (-4..FORD_LEN as isize + 4).contains(&rel).then_some(rel)
        });
        if let Some(rel) = ford_rel {
                // Guado in coordinate continue: z = segmenti dall'inizio (0..FORD_LEN), u = laterale.
                // Rive, fasce e schiuma attraversano piu' segmenti, quindi il bordo non segue le loro righe.
                let ph = (idx as isize - rel) as f32;
                let wave = |u: f32, o: f32| 0.55 * (u * 2.1 + ph + o).sin() + 0.28 * (u * 5.3 + ph * 2.0 + o).sin();
                // oltre la carreggiata l'alveo si stringe e le sponde si allargano
                let pinch = |u: f32| 0.9 * ((u.abs() - 1.0) / 1.2).clamp(0.0, 1.0);
                let near = |u: f32| 1.45 + wave(u, 0.0) + pinch(u);
                let far = |u: f32| FORD_LEN as f32 - 1.45 + wave(u, 2.6) - pinch(u);
                // colonne fitte sulla carreggiata, larghe nei prati
                let step = |u: f32| if u.abs() < 1.9 { if n < 45 { 0.25 } else { 0.5 } } else { 1.0 };
                // disegna la porzione di [lo(u), hi(u)] che cade in questo segmento
                let strip = |lo: &dyn Fn(f32) -> f32, hi: &dyn Fn(f32) -> f32, u0: f32, u1: f32, gaps: bool, c: Color| {
                    let c = Color::new(c.r, c.g, c.b, c.a * (1.0 - f));
                    let clip = |z: f32| (z - rel as f32).clamp(0.0, 1.0);
                    let (mut a, mut col) = (u0, 0usize);
                    while a < u1 {
                        let b = (a + step(a)).min(u1);
                        let (la, lb) = (clip(lo(a)), clip(lo(b)));
                        let (ha, hb) = (clip(hi(a)).max(la), clip(hi(b)).max(lb));
                        if (ha - la) + (hb - lb) > 0.001 && !(gaps && col % 3 == 0) {
                            quad(at(a, la), at(b, lb), at(b, hb), at(a, ha), c);
                        }
                        a = b;
                        col += 1;
                    }
                };
                // sterrato umido a sfumatura lunga: tre veli sovrapposti, ognuno con margine diverso
                for (layer, &(reach, alpha)) in [(4.6f32, 0.20f32), (2.7, 0.24), (1.2, 0.34)].iter().enumerate() {
                    let o = layer as f32 * 1.9;
                    let c = Color::new(0.17, 0.12, 0.07, alpha);
                    let ragged = |u: f32| reach * (0.80 + 0.20 * (u * 2.9 + o).sin()) + 0.18 * (u * 7.1 + o).sin();
                    strip(&|u| near(u) - ragged(u), &near, -6.0, 6.0, false, c);
                    strip(&far, &|u| far(u) + ragged(u + 1.3), -6.0, 6.0, false, c);
                }
                // sponde di terra ai lati, che legano il ruscello ai bordi strada
                let bank = Color::new(0.22, 0.16, 0.09, 0.42);
                for &(u0, u1) in [(-2.6f32, -0.82f32), (0.82, 2.6)].iter() {
                    let soft = |u: f32| (((u - u0) * (u1 - u)).max(0.0) * 2.0).min(1.0) * (1.0 + 0.35 * (u * 6.0 + ph).sin());
                    strip(&|u| near(u) - 0.3, &|u| near(u) + 1.5 * soft(u), u0, u1, false, bank);
                    strip(&|u| far(u) - 1.5 * soft(u), &|u| far(u) + 0.3, u0, u1, false, bank);
                }
                // velo d'acqua leggerissimo
                strip(&near, &far, -6.0, 6.0, false, Color::new(0.30, 0.48, 0.60, 0.30));
                // chiazze a lente, chiare e scure: trasparenza variabile senza righe continue
                let drift = get_time() as f32 * 0.9;
                let hash = |g: usize, m: f32| ((ph + g as f32 * 17.3) * m).sin().abs();
                for g in 0..9usize {
                    let z = 2.3 + (g % 5) as f32 * 1.25 + 0.5 * hash(g, 1.3);
                    let u0 = -2.4 + hash(g, 2.1) * 3.6;
                    let u1 = u0 + 0.7 + hash(g, 3.7) * 1.3;
                    let lens = |u: f32| (0.22 + 0.28 * hash(g, 5.9)) * (((u - u0) * (u1 - u)).max(0.0) * 3.0).sqrt().min(1.0);
                    let mid = |u: f32| z + 0.25 * (u * 2.3 + z - drift).sin();
                    let c = if g % 2 == 0 { Color::new(0.62, 0.78, 0.88, 0.17) } else { Color::new(0.08, 0.20, 0.30, 0.20) };
                    strip(&|u| (mid(u) - lens(u)).max(near(u)), &|u| (mid(u) + lens(u)).min(far(u)), u0, u1, false, c);
                }
                // brevi riflessi inclinati che scorrono di traverso
                let glint = Color::new(0.86, 0.94, 0.98, 0.55);
                for g in 0..11usize {
                    let u0 = (hash(g, 4.3) * 3.6 + drift * 0.3).rem_euclid(3.6) - 1.9;
                    let z = 2.4 + (g as f32 * 1.7).rem_euclid(5.2) + 0.3 * hash(g, 6.1);
                    let line = |u: f32| z + (u - u0) * 0.8;
                    strip(&line, &|u| line(u) + 0.09, u0, u0 + 0.12 + 0.14 * hash(g, 8.7), false, glint);
                }
                // schiuma sottile e interrotta solo sui bordi
                let foam = Color::new(0.90, 0.95, 0.97, 0.60);
                strip(&near, &|u| near(u) + 0.13, -2.4, 2.4, true, foam);
                strip(&|u| far(u) - 0.13, &far, -2.4, 2.4, true, foam);
        }
        if let Some((a, b, ford)) = rally_water(idx, self.track.len()) {
            if ford {
                // gia' disegnato sopra
            } else {
                let k = (idx % 29) as f32;
                let span = (k / 3.0, (k + 1.0) / 3.0);
                draw_puddle(p, n, (a + b) * 0.5, (b - a) * 0.5, span, idx - idx % 29, water_colors(), 1.0 - f);
            }
        }
        for &side in [-1.0f32, 1.0].iter() {
            let u = side * 1.14;
            let (xa, ya) = at(u, 0.0);
            let (xb, yb) = at(u, 1.0);
            let (ha, hb) = (p.w1 * 0.17, p.w2 * 0.17);
            for &(lo, hi) in [(0.45f32, 0.62f32), (0.80, 0.97)].iter() {
                quad((xa, ya - ha * lo), (xa, ya - ha * hi), (xb, yb - hb * hi), (xb, yb - hb * lo), col(150, 112, 72));
            }
            let pw = (p.w1 * 0.035).max(1.0);
            draw_rectangle(xa - pw * 0.5, ya - ha * 1.08, pw, ha * 1.08, col(104, 74, 48));
        }
    }

    fn draw_world(&self, w: f32, h: f32) {
        let hw = w * 0.5;
        let hh = h * 0.5;
        let env = &self.env;
        let fx = &self.fx;
        let n_segs = self.track.len();
        let ridge = is_ridge_level(&LEVELS[self.level - 1]);
        let tree_tunnel = is_tree_tunnel_level(&LEVELS[self.level - 1]);
        let volcano = is_volcano_level(&LEVELS[self.level - 1]);
        let canyon = is_canyon_level(&LEVELS[self.level - 1]);
        let salt = is_salt_flat_level(&LEVELS[self.level - 1]);
        let lake = is_lake_bridge_level(&LEVELS[self.level - 1]);
        let windmill_plateau = is_windmill_plateau_level(&LEVELS[self.level - 1]);
        let roman_aqueduct = is_roman_aqueduct_level(&LEVELS[self.level - 1]);
        let night_desert = is_night_aurora_desert_level(&LEVELS[self.level - 1]);
        let tuscan = is_tuscan_dawn_vineyards_level(&LEVELS[self.level - 1]);
        let red_sands = is_red_sands_mines_level(&LEVELS[self.level - 1]);
        let industrial = is_industrial_hangar_level(&LEVELS[self.level - 1]);
        let bamboo = is_bamboo_forest_level(&LEVELS[self.level - 1]);
        let coastal = is_coastal_level(&LEVELS[self.level - 1])
            || is_misty_forest_level(&LEVELS[self.level - 1])
            || is_rocky_pass_level(&LEVELS[self.level - 1])
            || is_high_peaks_level(&LEVELS[self.level - 1])
            || is_snowy_peaks_level(&LEVELS[self.level - 1]);
        let road_w = if ridge || tree_tunnel || volcano || canyon || coastal || salt || lake || windmill_plateau || roman_aqueduct || night_desert || tuscan || red_sands || bamboo || is_walled_dirt(&LEVELS[self.level - 1]) { ROAD_W * 0.72 } else { ROAD_W };

        let base_idx = ((self.position / SEG_LEN) as usize) % n_segs;
        let base_pct = (self.position % SEG_LEN) / SEG_LEN;
        let pz = (self.position + self.player_z) % self.track_len;
        let pidx = ((pz / SEG_LEN) as usize) % n_segs;
        let ppct = (pz % SEG_LEN) / SEG_LEN;
        let ps = &self.track[pidx];
        let cam_y = CAM_H + lerp(ps.y1, ps.y2, ppct);
        let cam_x = self.player_x * road_w;

        let mut x = 0.0f32;
        let mut dx = -(self.track[base_idx].curve * base_pct);
        let mut proj = [Proj::default(); DRAW_DIST];
        let mut clip = [h; DRAW_DIST];
        let mut maxy = h;

        // ---- proiezione (dal vicino al lontano) ----
        for n in 0..DRAW_DIST {
            let idx = (base_idx + n) % n_segs;
            let seg = &self.track[idx];
            let looped = base_idx + n >= n_segs;
            let cam_z = self.position - if looped { self.track_len } else { 0.0 };
            let z1 = idx as f32 * SEG_LEN - cam_z;
            let z2 = z1 + SEG_LEN;
            clip[n] = maxy;
            if z1 > 40.0 {
                let s1 = self.depth / z1;
                let s2 = self.depth / z2;
                let cx1 = -(cam_x - x);
                let cx2 = -(cam_x - x - dx);
                let x1 = hw + s1 * cx1 * hw;
                let y1 = hh - s1 * (seg.y1 - cam_y) * hh;
                let w1 = s1 * road_w * hw;
                let x2 = hw + s2 * cx2 * hw;
                let y2 = hh - s2 * (seg.y2 - cam_y) * hh;
                let w2 = s2 * road_w * hw;
                let vis = y2 < y1 && y2 < maxy;
                proj[n] = Proj { x1, y1, w1, x2, y2, w2, scale: s1, s2, ok: vis, valid: true };
                if vis {
                    maxy = y2;
                }
            }
            x += dx;
            dx += seg.curve;
        }

        let wet = env.rain.max(env.hail * 0.8);
        let snowc = if is_snowy_peaks_level(&LEVELS[self.level - 1]) { 0.0 } else { env.snow_cover };

        let ocean = is_ocean_level(&LEVELS[self.level - 1]);
        let tropical = is_tropical_coast_level(&LEVELS[self.level - 1]);

        // ---- PASSATA A: terreno, strada, guardrail, coni dei fari (dal fondo) ----
        for n in (0..DRAW_DIST).rev() {
            let p = proj[n];
            if !p.ok {
                continue;
            }
            let idx = (base_idx + n) % n_segs;
            let seg = &self.track[idx];
            // fuori dalla galleria il mondo ha la luce "esterna" (si vede l'uscita luminosa)
            let tun = seg.feat == 2;
            let env = if tun { &self.env } else { &self.env_base };
            let f = if tun { fog_factor(n, 5.0) } else { self.fogf(n, env.fog_density) };
            let fogc = if tun { rgb(12, 14, 18) } else { env.fog };
            let alt = (idx / RUMBLE_LEN) % 2 == 0;

            let mut grass = mix(if alt { env.grass_a } else { env.grass_b }, fogc, f);
            let mut road = mix(if alt { env.road_a } else { env.road_b }, fogc, f);
            if tun {
                road = shade(road, 0.85);
            }
            if tree_tunnel {
                // leggere chiazze di ombra/luce sotto la chioma, modulate lungo il percorso:
                // più scuro dove gli alberi sono più fitti, con sprazzi di luce più chiara tra i tratti.
                let patch = ((idx as f32 * 0.11).sin() * 0.5 + 0.5) * 0.55 + ((idx as f32 * 0.037 + 1.2).cos() * 0.5 + 0.5) * 0.45;
                let dense = ((idx as f32 * 0.13).sin() * 0.5 + 0.5) * 0.7 + ((idx as f32 * 0.031 + 0.8).cos() * 0.5 + 0.5) * 0.3;
                let light_gap = ((idx as f32 * 0.021 - 0.6).sin() * 0.5 + 0.5).powf(2.2); // rari sprazzi più luminosi
                let shade_k = (lerp(0.66, 1.12, patch) + light_gap * 0.10 - dense * 0.10) * (1.0 - 0.16 * f);
                road = clampc(shade(road, shade_k));
                grass = clampc(shade(grass, (lerp(0.80, 1.04, patch) + light_gap * 0.06 - dense * 0.06) * (1.0 - 0.10 * f)));
            }
            if bamboo {
                // luce filtrata dal bambù: ombra verde fresca e sprazzi di sole tra le canne
                let patch = ((idx as f32 * 0.105).sin() * 0.5 + 0.5) * 0.55 + ((idx as f32 * 0.041 + 0.7).cos() * 0.5 + 0.5) * 0.45;
                let ray = ((idx as f32 * 0.023 - 0.4).sin() * 0.5 + 0.5).powf(2.6);
                let dense = ((idx as f32 * 0.12).sin() * 0.5 + 0.5) * 0.6 + ((idx as f32 * 0.029 + 1.1).cos() * 0.5 + 0.5) * 0.4;
                let shade_k = (lerp(0.72, 1.08, patch) + ray * 0.12 - dense * 0.08) * (1.0 - 0.12 * f);
                road = clampc(mix(shade(road, shade_k), rgb(214, 230, 160), ray * 0.10 * (1.0 - f)));
                grass = clampc(mix(shade(grass, (lerp(0.82, 1.05, patch) + ray * 0.08 - dense * 0.05) * (1.0 - 0.08 * f)), rgb(104, 148, 74), 0.16 + 0.08 * patch));
            }
            if lake {
                // lago: acqua chiara con scintillii a bande lungo il percorso
                let sh = (idx as f32 * 0.09).sin() * 0.5 + 0.5;
                let band = if (idx / 3) % 2 == 0 { 0.06 } else { 0.0 };
                grass = clampc(mix(grass, rgb(120, 196, 220), 0.30 + 0.25 * sh + band));
            }
            if salt {
                // distesa di sale riflettente: bagliore rosato che varia lungo il percorso
                let sh = (idx as f32 * 0.07).sin() * 0.5 + 0.5;
                grass = clampc(mix(grass, rgb(255, 226, 208), 0.25 + 0.20 * sh));
            }
            if windmill_plateau {
                // prati aperti giallastri ai lati del sentiero
                let sh = (idx as f32 * 0.075).sin() * 0.5 + 0.5;
                grass = clampc(mix(grass, rgb(214, 198, 112), 0.42 + 0.18 * sh));
            }
            if night_desert {
                // sabbia scura con leggere ondulazioni lungo il percorso
                let sh = (idx as f32 * 0.05).sin() * 0.5 + 0.5;
                grass = clampc(mix(grass, rgb(44, 38, 46), 0.35 + 0.15 * sh));
            }
            if roman_aqueduct {
                // luce calda tardo pomeridiana su terreno mediterraneo
                let sh = (idx as f32 * 0.060).sin() * 0.5 + 0.5;
                grass = clampc(mix(grass, rgb(206, 172, 112), 0.30 + 0.14 * sh));
                road = clampc(mix(road, rgb(228, 190, 136), 0.06));
            }
            if red_sands {
                // terra ferrosa: sabbia rossa a chiazze, strada polverosa
                let sh = (idx as f32 * 0.052).sin() * 0.5 + 0.5;
                grass = clampc(mix(grass, rgb(176, 84, 46), 0.30 + 0.20 * sh));
                road = clampc(mix(road, rgb(150, 98, 72), 0.10));
            }
            if industrial {
                // piazzale in cemento/asfalto: terreno grigio e asfalto ampio leggermente brunito dal tramonto
                let sh = (idx as f32 * 0.043).sin() * 0.5 + 0.5;
                grass = clampc(mix(grass, rgb(104, 98, 94), 0.62 + 0.10 * sh));
                road = clampc(mix(road, rgb(58, 58, 64), 0.12));
            }
            if tuscan {
                // erba dorata dall'alba su colline dolci
                let sh = (idx as f32 * 0.045).sin() * 0.5 + 0.5;
                grass = clampc(mix(grass, rgb(190, 176, 98), 0.32 + 0.16 * sh));
                road = clampc(mix(road, rgb(232, 196, 148), 0.07));
            }
            if tuscan && seg.feat == 0 {
                // Filari bassi di vite: bande di chioma + ciuffi tondi irregolari, fuori dalla carreggiata
                let soil = mix(rgb(150, 118, 78), fogc, f);
                let vd = mix(rgb(52, 92, 40), fogc, f);
                let vl = mix(rgb(108, 142, 56), fogc, f);
                if idx % 2 == 0 {
                    for &side in [-1.0f32, 1.0].iter() {
                        for r in 0..3usize {
                            let a = 2.45 + 0.62 * r as f32;
                            let b = a + 0.30;
                            quad((p.x1 + side * p.w1 * (a - 0.10), p.y1), (p.x1 + side * p.w1 * (b + 0.10), p.y1), (p.x2 + side * p.w2 * (b + 0.10), p.y2), (p.x2 + side * p.w2 * (a - 0.10), p.y2), soil);
                            quad((p.x1 + side * p.w1 * a, p.y1), (p.x1 + side * p.w1 * b, p.y1), (p.x2 + side * p.w2 * b, p.y2), (p.x2 + side * p.w2 * a, p.y2), vd);
                            let hs = (idx as f32 * 12.9898 + r as f32 * 78.233 + side * 3.7).sin() * 43758.547;
                            let r1 = hs - hs.floor();
                            let rad = (p.w1 * (0.055 + 0.03 * r1)).max(1.0);
                            let cx = p.x1 + side * p.w1 * (a + 0.15 + (r1 - 0.5) * 0.10);
                            draw_circle(cx, p.y1 - rad * 0.4, rad, vd);
                            draw_circle(cx - side * rad * 0.25, p.y1 - rad * 0.8, rad * 0.55, vl);
                        }
                    }
                }
            }
            if (roman_aqueduct || tuscan) && seg.feat == 0 {
                let warm_stone = mix(rgb(220, 198, 156), fogc, f);
                let warm_sh = mix(rgb(168, 142, 108), fogc, f);
                let warm_dark = mix(rgb(98, 82, 64), fogc, f);
                let moss = mix(rgb(96, 110, 72), fogc, f);
                // Acquedotto romano a campate (archi aperti), ben fuori dalla carreggiata.
                if roman_aqueduct && idx % 24 == 0 {
                    for &side in [-1.0f32, 1.0].iter() {
                        let cx = p.x1 + side * p.w1 * 3.20;
                        let pw = (p.w1 * 0.15).max(1.0);
                        let ph = p.w1 * 1.95;
                        let top = p.y1 - ph;
                        // due pilastri + apertura ad arco (vano scuro visibile)
                        for &k in [-1.0f32, 1.0].iter() {
                            let px0 = cx + k * pw * 1.35 - pw * 0.45;
                            draw_rectangle(px0, top + pw * 1.00, pw * 0.90, (ph - pw * 1.00).max(1.0), warm_stone);
                            draw_rectangle(px0 + pw * 0.58, top + pw * 1.00, pw * 0.18, (ph - pw * 1.00).max(1.0), warm_sh);
                        }
                        quad((cx - pw * 0.85, p.y1), (cx - pw * 0.85, top + pw * 1.18), (cx + pw * 0.85, top + pw * 1.18), (cx + pw * 0.85, p.y1), warm_dark);
                        // archivolto / arco
                        quad((cx - pw * 1.95, top + pw * 1.00), (cx - pw * 1.05, top + pw * 0.10), (cx + pw * 1.05, top + pw * 0.10), (cx + pw * 1.95, top + pw * 1.00), warm_stone);
                        quad((cx - pw * 1.05, top + pw * 0.10), (cx, top - pw * 0.58), (cx + pw * 1.05, top + pw * 0.10), (cx + pw * 0.35, top + pw * 0.45), warm_sh);
                        // canale/specus superiore
                        draw_rectangle(cx - pw * 2.10, top - pw * 0.20, pw * 4.20, pw * 0.38, warm_sh);
                        draw_rectangle(cx - pw * 2.10, top - pw * 0.20, pw * 4.20, pw * 0.10, warm_stone);
                        draw_rectangle(cx - pw * 0.70, top - pw * 0.48, pw * 1.40, pw * 0.30, mix(warm_stone, moss, 0.15));
                    }
                }
                // Cipressi mediterranei: forma organica irregolare (ciuffi/rami sovrapposti, bordi mossi).
                if idx % (if tuscan { 7 } else { 5 }) == 0 {
                    for &side in [-1.0f32, 1.0].iter() {
                        let j = (idx as f32 * 0.37 + if side > 0.0 { 1.7 } else { 0.0 }).sin() * 0.5 + 0.5;
                        let off = if tuscan { 5.60 + j * 1.40 } else { 4.70 + j * 1.20 };
                        let cx = p.x1 + side * p.w1 * off;
                        let trunk_h = p.w1 * (0.18 + 0.05 * j);
                        let trunk_w = (p.w1 * 0.038).max(1.0);
                        let fol_h = p.w1 * (1.30 + 0.32 * j);
                        let fol_w = p.w1 * (0.24 + 0.04 * j);
                        let by = p.y1;
                        let top = by - trunk_h - fol_h;
                        let lean = side * p.w1 * 0.04 * ((idx as f32 * 0.21).sin() * 0.6 + j - 0.5);
                        let trunk = mix(rgb(72, 52, 36), fogc, f);
                        let fol_d = mix(rgb(24, 54, 30), fogc, f);
                        let fol_m = mix(rgb(44, 86, 44), fogc, f);
                        let fol_l = mix(rgb(78, 126, 62), fogc, f);
                        let fol_tip = mix(rgb(104, 150, 82), fogc, f);
                        draw_rectangle(cx - trunk_w * 0.5, by - trunk_h, trunk_w, trunk_h, trunk);
                        // chioma colonnare organica: molti ciuffi tondeggianti sovrapposti (niente poligoni rigidi)
                        let sun = -side; // lato illuminato verso il centro strada
                        let nb = 16usize;
                        for pass in 0..3 {
                            for k in 0..nb {
                                let t = (k as f32 + 0.5) / nb as f32; // 0 base -> 1 cima
                                let hs = (idx as f32 * 12.9898 + k as f32 * 78.233 + pass as f32 * 37.7 + side * 5.1).sin() * 43758.547;
                                let r1 = hs - hs.floor();
                                let hs2 = (idx as f32 * 4.1 + k as f32 * 9.7 + pass as f32 * 1.3).sin() * 24634.635;
                                let r2 = hs2 - hs2.floor();
                                // profilo affusolato: massimo ~30% altezza, punta sottile
                                let prof = (t * 3.14159).sin().powf(0.75) * (1.0 - t * 0.35);
                                let wmax = fol_w * (0.30 + 0.70 * prof);
                                let jx = (r1 - 0.5) * wmax * 0.9;
                                let x = cx + lean * t + jx;
                                let y = by - trunk_h - t * fol_h;
                                let rad = (wmax * (0.55 + 0.35 * r2) * (1.0 - t * 0.25)).max(1.0);
                                match pass {
                                    0 => draw_circle(x, y, rad * 1.05, fol_d),
                                    1 => draw_circle(x + sun * rad * 0.12, y - rad * 0.10, rad * 0.78, if k % 2 == 0 { fol_m } else { fol_d }),
                                    _ => {
                                        if r2 > 0.30 {
                                            let c = if t > 0.7 { fol_tip } else { fol_l };
                                            draw_circle(x + sun * rad * 0.30, y - rad * 0.22, rad * (0.30 + 0.22 * r1), c);
                                        }
                                    }
                                }
                            }
                        }
                        // punta morbida
                        draw_circle(cx + lean, top + fol_h * 0.04, (fol_w * 0.20).max(1.0), fol_m);
                        draw_circle(cx + lean + sun * fol_w * 0.04, top + fol_h * 0.02, (fol_w * 0.11).max(1.0), fol_tip);
                    }
                }
            }
            let rumble0 = if volcano {
                if alt { rgb(108, 78, 62) } else { rgb(80, 60, 54) } // bordo roccioso/cenere
            } else if canyon {
                if alt { rgb(176, 104, 66) } else { rgb(142, 82, 54) } // bordo terracotta
            } else if night_desert {
                if alt { rgb(58, 48, 48) } else { rgb(48, 40, 42) } // bordo sabbia scura
            } else if ridge || tree_tunnel || coastal || roman_aqueduct || tuscan || red_sands || bamboo || is_dense_wood_level(&LEVELS[self.level - 1]) || is_walled_dirt(&LEVELS[self.level - 1]) {
                if alt { rgb(150, 128, 96) } else { rgb(118, 100, 74) } // bordo naturale/terroso
            } else if industrial {
                if alt { rgb(166, 146, 122) } else { rgb(130, 114, 96) } // cordolo del piazzale
            } else if alt {
                env.rumble_a
            } else {
                env.rumble_b
            };
            let rumble = mix(mix(rumble0, rgb(226, 230, 236), snowc * 0.75), fogc, f);
            // segnaletica piu' luminosa quando la strada curva, per leggerla in anticipo
            let curve_boost = seg.curve.abs().min(6.0) / 6.0;
            let lane = mix(mix(env.lane, WHITE, 0.18 + 0.28 * curve_boost), fogc, f * (0.85 - 0.15 * curve_boost));

            match seg.feat {
                0 => {
                    draw_rectangle(0.0, p.y2, w, p.y1 - p.y2 + 1.0, grass);
                    if !(ridge || tree_tunnel || volcano || canyon || coastal || salt || lake || windmill_plateau || roman_aqueduct || night_desert || tuscan || red_sands || bamboo || is_walled_dirt(&LEVELS[self.level - 1])) {
                        let r1 = p.w1 * 0.12;
                        let r2 = p.w2 * 0.12;
                        quad((p.x1 - p.w1 - r1, p.y1), (p.x1 - p.w1, p.y1), (p.x2 - p.w2, p.y2), (p.x2 - p.w2 - r2, p.y2), rumble);
                        quad((p.x1 + p.w1, p.y1), (p.x1 + p.w1 + r1, p.y1), (p.x2 + p.w2 + r2, p.y2), (p.x2 + p.w2, p.y2), rumble);
                    }
                }
                1 => self.draw_bridge_seg(w, h, idx, &p, f),
                _ => self.draw_tunnel_seg(w, h, n, idx, &p),
            }
            if ocean && seg.feat == 0 {
                self.draw_ocean_sides(w, idx, &p, f, fogc);
            }
            if tropical && seg.feat == 0 {
                // a destra: spiaggia, schiuma e mare turchese
                for &(k, col) in [(1.55f32, rgb(232, 214, 170)), (2.15, rgb(238, 252, 248)), (2.28, if alt { rgb(30, 172, 176) } else { rgb(36, 180, 182) })].iter() {
                    quad((p.x1 + p.w1 * k, p.y1), (w.max(p.x1 + p.w1 * k), p.y1), (w.max(p.x2 + p.w2 * k), p.y2), (p.x2 + p.w2 * k, p.y2), mix(col, fogc, f));
                }
            }
            quad((p.x1 - p.w1, p.y1), (p.x1 + p.w1, p.y1), (p.x2 + p.w2, p.y2), (p.x2 - p.w2, p.y2), road);

            if seg.feat == 0 && n < 90 && is_village_level(&LEVELS[self.level - 1]) {
                self.draw_village_seg(idx, n, &p, f, fogc);
            }

            if seg.feat == 0 && n < 110 && is_valley_level(&LEVELS[self.level - 1]) {
                self.draw_valley_seg(idx, n, &p, f, fogc);
            }

            if seg.feat == 0 && n < 110 && is_rally_level(&LEVELS[self.level - 1]) {
                self.draw_rally_seg(idx, n, &p, f, fogc);
            }

            if industrial && seg.feat == 0 && n < 78 {
                // Pareti di capannoni/container a lato strada, sempre fuori dalla carreggiata
                // (offset >= 2.2 unita' di semilarghezza strada, quindi oltre il bordo a 1.0).
                let corr_d = mix(rgb(54, 64, 74), fogc, f);
                let corr_m = mix(rgb(86, 98, 108), fogc, f);
                let corr_l = mix(rgb(126, 138, 146), fogc, f);
                let rust = mix(rgb(142, 82, 56), fogc, f);
                let ochre = mix(rgb(178, 132, 68), fogc, f);
                let teal = mix(rgb(58, 106, 108), fogc, f);
                let roof = mix(rgb(40, 46, 54), fogc, f);
                // Capannone metallico a destra: modulo continuo, stessa quota e altezza
                let off = 2.28;
                let (xa, xb) = (p.x1 + off * p.w1, p.x2 + off * p.w2);
                let (ha, hb) = (p.w1 * 1.72, p.w2 * 1.72);
                let (ta, tb) = (p.y1 - ha, p.y2 - hb);
                quad((xa, p.y1), (xa, ta), (xb, tb), (xb, p.y2), corr_m);
                if idx % 5 == 0 {
                    let (ra, rb) = (p.w1 * 0.035, p.w2 * 0.035);
                    quad((xa - ra, p.y1), (xa - ra, ta), (xb - rb, tb), (xb - rb, p.y2), corr_l);
                }
                let (ea, eb) = (p.w1 * 0.08, p.w2 * 0.08);
                quad((xa - ea, ta), (xa + ea, ta), (xb + eb, tb), (xb - eb, tb), roof);
                quad((xa - ea, p.y1 - ha * 0.97), (xa - ea, p.y1 - ha * 0.90), (xb - eb, p.y2 - hb * 0.90), (xb - eb, p.y2 - hb * 0.97), corr_l);
                // finestre scure continue lungo la facciata
                let glass = mix(rgb(24, 30, 38), fogc, f);
                if idx % 6 < 2 {
                    let (l0, l1) = (0.36, 0.66);
                    quad((xa, p.y1 - ha * l0), (xa, p.y1 - ha * l1), (xb, p.y2 - hb * l1), (xb, p.y2 - hb * l0), glass);
                }
                // portone di carico in corrispondenza dei varchi (ogni 30 segmenti)
                if idx % 30 == 20 || idx % 30 == 21 {
                    quad((xa, p.y1), (xa, p.y1 - ha * 0.72), (xb, p.y2 - hb * 0.72), (xb, p.y2), roof);
                }
                if idx % 16 < 9 {
                    // Container bassi e ravvicinati a sinistra, senza impilamenti isolati
                    let off = -2.22;
                    let (xa, xb) = (p.x1 + off * p.w1, p.x2 + off * p.w2);
                    let col = match (idx / 16) % 4 {
                        0 => rust,
                        1 => teal,
                        2 => ochre,
                        _ => corr_m,
                    };
                    let (ha, hb) = (p.w1 * 0.58, p.w2 * 0.58);
                    let (ta, tb) = (p.y1 - ha, p.y2 - hb);
                    quad((xa, p.y1), (xa, ta), (xb, tb), (xb, p.y2), col);
                    if idx % 4 == 0 {
                        quad((xa, p.y1), (xa, ta), (xb, tb), (xb, p.y2), mix(col, roof, 0.30));
                    }
                    let (ea, eb) = (p.w1 * 0.05, p.w2 * 0.05);
                    quad((xa - ea, ta), (xa + ea, ta), (xb + eb, tb), (xb - eb, tb), roof);
                } else if idx % 16 < 14 {
                    // sagome basse di mezzi tra i container
                    let off = -2.30;
                    let (xa, xb) = (p.x1 + off * p.w1, p.x2 + off * p.w2);
                    let (ha, hb) = (p.w1 * 0.34, p.w2 * 0.34);
                    let (ta, tb) = (p.y1 - ha, p.y2 - hb);
                    quad((xa, p.y1), (xa, ta), (xb, tb), (xb, p.y2), corr_d);
                    let (ea, eb) = (p.w1 * 0.04, p.w2 * 0.04);
                    quad((xa - ea, ta), (xa + ea, ta), (xb + eb, tb), (xb - eb, tb), corr_m);
                }
            }

            if red_sands && seg.feat == 0 && n < 70 {
                // Rocce rossastre: ammassi di sfere ombreggiate sovrapposte (forma irregolare, niente blocchi piatti)
                if idx % 6 == 0 {
                    for &side in [-1.0f32, 1.0].iter() {
                        let hs = (idx as f32 * 12.9898 + side * 3.7).sin() * 43758.547;
                        let r1 = hs - hs.floor();
                        let cx = p.x1 + side * p.w1 * (3.60 + r1 * 2.40);
                        let rad = (p.w1 * (0.16 + 0.22 * r1)).max(1.5);
                        let dk = mix(rgb(86, 40, 30), fogc, f);
                        let md = mix(rgb(150, 70, 44), fogc, f);
                        let lt = mix(rgb(204, 112, 70), fogc, f);
                        draw_circle(cx, p.y1 - rad * 0.55, rad, dk);
                        draw_circle(cx - side * rad * 0.85, p.y1 - rad * 0.38, rad * 0.62, dk);
                        draw_circle(cx - side * rad * 0.15, p.y1 - rad * 0.70, rad * 0.82, md);
                        draw_circle(cx - side * rad * 0.35, p.y1 - rad * 0.92, rad * 0.42, lt);
                    }
                }
                // Tralicci in legno scuro (stile miniera): gambe leggermente inclinate, traverse e trave sommitale
                if idx % 11 == 4 {
                    let side = if (idx / 11) % 2 == 0 { -1.0f32 } else { 1.0 };
                    let j = (idx as f32 * 0.37).sin() * 0.5 + 0.5;
                    let cx = p.x1 + side * p.w1 * (5.40 + j * 1.60);
                    let th = p.w1 * (1.05 + 0.25 * j);
                    let tw = p.w1 * 0.34;
                    let lw = (p.w1 * 0.045).max(1.0);
                    let by = p.y1;
                    let wd = mix(rgb(52, 36, 26), fogc, f);
                    let wl = mix(rgb(86, 60, 40), fogc, f);
                    quad((cx - tw * 0.5 - lw, by), (cx - tw * 0.5, by), (cx - tw * 0.38, by - th), (cx - tw * 0.38 - lw, by - th), wd);
                    quad((cx + tw * 0.5, by), (cx + tw * 0.5 + lw, by), (cx + tw * 0.38 + lw, by - th), (cx + tw * 0.38, by - th), wl);
                    quad((cx - tw * 0.52, by - th * 0.55), (cx + tw * 0.52, by - th * 0.55), (cx + tw * 0.50, by - th * 0.55 - lw), (cx - tw * 0.50, by - th * 0.55 - lw), wd);
                    quad((cx - tw * 0.62, by - th), (cx + tw * 0.62, by - th), (cx + tw * 0.62, by - th - lw * 1.4), (cx - tw * 0.62, by - th - lw * 1.4), wl);
                    quad((cx - tw * 0.46, by - th * 0.55), (cx - tw * 0.34, by - th * 0.55), (cx + tw * 0.46, by - th), (cx + tw * 0.34, by - th), wd);
                }
            }

            // chiazze sul fondo: olio, fango, ghiaccio, pozze, sabbia
            if seg.slick.kind != 0 && n < 95 && !volcano {
                let sl = seg.slick;
                let colors = match sl.kind {
                    1 => (Color::new(0.05, 0.04, 0.04, 0.45), Color::new(0.04, 0.04, 0.06, 0.85), Color::new(0.42, 0.34, 0.56, 0.50)),
                    2 => (Color::new(0.22, 0.15, 0.08, 0.60), Color::new(0.33, 0.23, 0.12, 0.90), Color::new(0.55, 0.42, 0.26, 0.45)),
                    3 => (Color::new(0.48, 0.56, 0.64, 0.45), Color::new(0.74, 0.86, 0.94, 0.62), Color::new(1.0, 1.0, 1.0, 0.60)),
                    4 => water_colors(),
                    _ => (Color::new(0.64, 0.52, 0.34, 0.45), Color::new(0.84, 0.72, 0.48, 0.82), Color::new(0.94, 0.85, 0.64, 0.45)),
                };
                // estensione della chiazza: segmenti consecutivi uguali prima e dopo questo
                let len = self.track.len();
                let same = |j: usize| {
                    let o = self.track[j % len].slick;
                    o.kind == sl.kind && (o.c - sl.c).abs() < 0.01
                };
                let back = (1..40).take_while(|&k| same(idx + len - k)).count();
                let ahead = (1..40).take_while(|&k| same(idx + k)).count();
                let total = (back + ahead + 1) as f32;
                let span = (back as f32 / total, (back + 1) as f32 / total);
                draw_puddle(&p, n, sl.c, sl.half, span, (idx + len - back) % len, colors, 1.0 - f);
            }

            // tracce di gomme
            let tm = (0.08 + 0.10 * noise(idx as i32, 5, 3)) * (1.0 - f);
            for &(a, b) in [(-0.68f32, -0.36f32), (0.36f32, 0.68f32)].iter() {
                quad(
                    (p.x1 + a * p.w1, p.y1),
                    (p.x1 + b * p.w1, p.y1),
                    (p.x2 + b * p.w2, p.y2),
                    (p.x2 + a * p.w2, p.y2),
                    Color::new(0.0, 0.0, 0.0, tm),
                );
            }

            // grana/crepe asfalto procedurali (piu' leggere in lontananza)
            if n < 72 && !volcano && !is_walled_dirt(&LEVELS[self.level - 1]) {
                let near = 1.0 - n as f32 / 72.0;
                let h1 = hash2(idx as u32, 41);
                let h2 = hash2(idx as u32, 43);
                let h3 = hash2(idx as u32, 47);
                // toppa rappezzata piu' scura
                if h1 > 0.72 {
                    let a0 = -0.82 + h2 * 0.95;
                    let b0 = a0 + 0.18 + h3 * 0.26;
                    let y0 = 0.15 + h3 * 0.20;
                    let y1 = y0 + 0.35 + h2 * 0.35;
                    quad(
                        (lerp(p.x1, p.x2, y0) + a0 * lerp(p.w1, p.w2, y0), lerp(p.y1, p.y2, y0)),
                        (lerp(p.x1, p.x2, y0) + b0 * lerp(p.w1, p.w2, y0), lerp(p.y1, p.y2, y0)),
                        (lerp(p.x1, p.x2, y1) + b0 * lerp(p.w1, p.w2, y1), lerp(p.y1, p.y2, y1)),
                        (lerp(p.x1, p.x2, y1) + a0 * lerp(p.w1, p.w2, y1), lerp(p.y1, p.y2, y1)),
                        Color::new(0.0, 0.0, 0.0, 0.11 * near),
                    );
                }
                // crepe/giunte irregolari
                for k in 0..3 {
                    let kk = k as f32;
                    let x0 = -0.78 + hash2(idx as u32, 51 + k) * 1.45;
                    let x1 = x0 + (hash2(idx as u32, 61 + k) - 0.5) * 0.55;
                    let y0 = kk * 0.28 + hash2(idx as u32, 71 + k) * 0.10;
                    let y1 = y0 + 0.22 + hash2(idx as u32, 81 + k) * 0.18;
                    let ccol = if hash2(idx as u32, 91 + k) > 0.5 {
                        Color::new(0.02, 0.02, 0.02, 0.26 * near)
                    } else {
                        Color::new(0.95, 0.95, 0.92, 0.10 * near)
                    };
                    draw_line(
                        lerp(p.x1, p.x2, y0) + x0 * lerp(p.w1, p.w2, y0),
                        lerp(p.y1, p.y2, y0),
                        lerp(p.x1, p.x2, y1) + x1 * lerp(p.w1, p.w2, y1),
                        lerp(p.y1, p.y2, y1),
                        (0.8 + hash2(idx as u32, 101 + k) * 0.8).max(0.6),
                        ccol,
                    );
                }
            }

            // asfalto bagnato lucido
            if wet > 0.05 {
                let a = 0.12 * wet * (1.0 - f);
                quad(
                    (p.x1 - p.w1, p.y1),
                    (p.x1 + p.w1, p.y1),
                    (p.x2 + p.w2, p.y2),
                    (p.x2 - p.w2, p.y2),
                    Color::new(0.78, 0.84, 0.94, a),
                );
            }

            // neve sull'asfalto: bordi piu' bianchi, tracce centrali piu' libere
            if snowc > 0.02 {
                let nz = noise(idx as i32, 8, 5);
                let a_edge = snowc * (0.55 + 0.35 * nz) * (1.0 - f * 0.5);
                let a_mid = snowc * 0.26 * (0.4 + nz) * (1.0 - f * 0.5);
                let sn = |a: f32| Color::new(0.93, 0.95, 0.99, a);
                quad((p.x1 - p.w1, p.y1), (p.x1 - 0.60 * p.w1, p.y1), (p.x2 - 0.60 * p.w2, p.y2), (p.x2 - p.w2, p.y2), sn(a_edge));
                quad((p.x1 + 0.60 * p.w1, p.y1), (p.x1 + p.w1, p.y1), (p.x2 + p.w2, p.y2), (p.x2 + 0.60 * p.w2, p.y2), sn(a_edge));
                quad((p.x1 - 0.60 * p.w1, p.y1), (p.x1 + 0.60 * p.w1, p.y1), (p.x2 + 0.60 * p.w2, p.y2), (p.x2 - 0.60 * p.w2, p.y2), sn(a_mid));
            }

            // linee di margine continue (su sterrato diventano bordo terra battuta/ghiaia)
            let edge_col = if volcano {
                mix(rgb(132, 92, 70), fogc, f)
            } else if salt {
                mix(rgb(244, 196, 170), fogc, f)
            } else if canyon {
                mix(rgb(196, 138, 92), fogc, f)
            } else if ridge {
                mix(rgb(170, 150, 118), fogc, f)
            } else {
                lane
            };
            for &sgn in [-1.0f32, 1.0f32].iter() {
                quad(
                    (p.x1 + sgn * 0.880 * p.w1, p.y1),
                    (p.x1 + sgn * 0.945 * p.w1, p.y1),
                    (p.x2 + sgn * 0.945 * p.w2, p.y2),
                    (p.x2 + sgn * 0.880 * p.w2, p.y2),
                    edge_col,
                );
            }
            if lake {
                // bordo impalcato del ponte in cemento chiaro, sopra l'acqua
                for &sgn in [-1.0f32, 1.0f32].iter() {
                    quad(
                        (p.x1 + sgn * 0.935 * p.w1, p.y1),
                        (p.x1 + sgn * 1.10 * p.w1, p.y1),
                        (p.x2 + sgn * 1.10 * p.w2, p.y2),
                        (p.x2 + sgn * 0.935 * p.w2, p.y2),
                        mix(rgb(196, 200, 206), fogc, f),
                    );
                }
            }
            // mezzeria tratteggiata (assente sul sentiero sterrato)
            if ocean {
                // doppia linea gialla continua
                let yellow = mix(rgb(232, 184, 40), fogc, f);
                for &(a, b) in [(-0.045f32, -0.017f32), (0.017, 0.045)].iter() {
                    quad((p.x1 + a * p.w1, p.y1), (p.x1 + b * p.w1, p.y1), (p.x2 + b * p.w2, p.y2), (p.x2 + a * p.w2, p.y2), yellow);
                }
            }
            if alt && !ridge && !volcano && !ocean && !is_walled_dirt(&LEVELS[self.level - 1]) {
                let l1 = p.w1 * 0.042;
                let l2 = p.w2 * 0.042;
                quad((p.x1 - l1, p.y1), (p.x1 + l1, p.y1), (p.x2 + l2, p.y2), (p.x2 - l2, p.y2), lane);
            }

            // guardrail metallico con riflessi e catarifrangenti
            for &side in [-1.0f32, 1.0f32].iter() {
                if seg.rail == 0 || is_valley_level(&LEVELS[self.level - 1]) || is_rally_level(&LEVELS[self.level - 1]) || tun || n >= 90 || (seg.rail != 2 && side != seg.rail as f32) {
                    continue;
                }
                let lat = 1.22 * side;
                let xa = p.x1 + lat * p.w1;
                let xb = p.x2 + lat * p.w2;
                let ky1 = p.scale * hh;
                let ky2 = p.s2 * hh;
                let kx1 = p.scale * hw;
                let lit = (1.0 - n as f32 / 40.0).max(0.0);
                let k = (env.light + env.lights * lit * 0.9).min(1.0);
                let hi = mix(shade(rgb(236, 240, 246), k), env.fog, f);
                let top = mix(shade(rgb(190, 196, 204), k), env.fog, f);
                let midc = mix(shade(rgb(138, 144, 154), k), env.fog, f);
                let low = mix(shade(rgb(84, 88, 96), k), env.fog, f);
                quad((xa, p.y1 - 650.0 * ky1), (xb, p.y2 - 650.0 * ky2), (xb, p.y2 - 620.0 * ky2), (xa, p.y1 - 620.0 * ky1), hi);
                quad((xa, p.y1 - 620.0 * ky1), (xb, p.y2 - 620.0 * ky2), (xb, p.y2 - 540.0 * ky2), (xa, p.y1 - 540.0 * ky1), top);
                quad((xa, p.y1 - 540.0 * ky1), (xb, p.y2 - 540.0 * ky2), (xb, p.y2 - 420.0 * ky2), (xa, p.y1 - 420.0 * ky1), midc);
                quad((xa, p.y1 - 420.0 * ky1), (xb, p.y2 - 420.0 * ky2), (xb, p.y2 - 395.0 * ky2), (xa, p.y1 - 395.0 * ky1), low);
                if idx % 2 == 0 {
                    let pw = 55.0 * kx1;
                    draw_rectangle(xa - pw * 0.5, p.y1 - 430.0 * ky1, pw, 430.0 * ky1, low);
                    // catarifrangente: si accende sotto i fari
                    let rb = (0.45 + 0.9 * env.lights * lit).min(1.0);
                    let rc = mix(shade(rgb(255, 150, 40), rb), env.fog, f);
                    draw_rectangle(xa - pw * 0.55, p.y1 - 600.0 * ky1, pw * 1.1, 45.0 * ky1, rc);
                }
            }

            // coni luminosi dei fari
            if env.lights > 0.02 && n >= 1 && n < 48 {
                let tn = 1.0 - (n as f32 + 0.5) / 48.0;
                let a = env.lights * 0.34 * tn.powf(1.4);
                let beam = Color::new(1.0, 0.93, 0.6, a);
                for &c in [-0.14f32, 0.14f32].iter() {
                    let lc2 = self.player_x + c;
                    let hw1 = 0.16 + 0.012 * n as f32;
                    let hw2 = 0.16 + 0.012 * (n + 1) as f32;
                    quad(
                        (p.x1 + (lc2 - hw1) * p.w1, p.y1),
                        (p.x1 + (lc2 + hw1) * p.w1, p.y1),
                        (p.x2 + (lc2 + hw2) * p.w2, p.y2),
                        (p.x2 + (lc2 - hw2) * p.w2, p.y2),
                        beam,
                    );
                }
            }
        }

        // ---- PASSATA A2: grana su erba e asfalto (texture granulare) ----
        for n in (0..DRAW_DIST.min(58)).rev() {
            let p = proj[n];
            if !p.ok {
                continue;
            }
            let idx = (base_idx + n) % n_segs;
            if self.track[idx].feat != 0 {
                continue;
            }
            let f = self.fogf(n, env.fog_density);
            let al = (1.0 - f).clamp(0.0, 1.0);
            if al < 0.05 {
                continue;
            }
            let yb = p.y1.min(clip[n]);
            let hgt = yb - p.y2;
            if hgt < 0.5 {
                continue;
            }
            let h1 = hash2(idx as u32, 7);
            let h2 = hash2(idx as u32, 9);
            let left_end = (p.x1 - p.w1 * 1.13).min(p.x2 - p.w2 * 1.13);
            let right_start = (p.x1 + p.w1 * 1.13).max(p.x2 + p.w2 * 1.13);
            let ga = Color::new(1.0, 1.0, 1.0, al * 0.58 * (1.0 - 0.7 * snowc));
            if left_end > 2.0 {
                let le = left_end.min(w);
                let sw = (le / w * 256.0).max(2.0);
                draw_texture_ex(
                    &fx.tex,
                    0.0,
                    p.y2,
                    ga,
                    DrawTextureParams {
                        dest_size: Some(vec2(le, hgt)),
                        source: Some(Rect::new(fx.grass.x + h1 * (512.0 - sw), fx.grass.y + h2 * 16.0, sw, 16.0)),
                        ..Default::default()
                    },
                );
            }
            if right_start < w - 2.0 {
                let rs = right_start.max(0.0);
                let sw = ((w - rs) / w * 256.0).max(2.0);
                draw_texture_ex(
                    &fx.tex,
                    rs,
                    p.y2,
                    ga,
                    DrawTextureParams {
                        dest_size: Some(vec2(w - rs, hgt)),
                        source: Some(Rect::new(fx.grass.x + h1 * (512.0 - sw), fx.grass.y + h2 * 16.0, sw, 16.0)),
                        ..Default::default()
                    },
                );
            }
            if n < 46 {
                let half = (p.w2 * 0.94 - (p.x1 - p.x2).abs() * 0.5).max(1.0);
                let xc = (p.x1 + p.x2) * 0.5;
                let sw = 192.0f32;
                draw_texture_ex(
                    &fx.tex,
                    xc - half,
                    p.y2,
                    Color::new(1.0, 1.0, 1.0, al * 0.82),
                    DrawTextureParams {
                        dest_size: Some(vec2(half * 2.0, hgt)),
                        source: Some(Rect::new(fx.road.x + h1 * (512.0 - sw), fx.road.y + h2 * 16.0, sw, 16.0)),
                        ..Default::default()
                    },
                );
            }
        }

        // gallerie visibili: gli sprite esterni stanno dietro le pareti e si vedono
        // solo attraverso le aperture (imbocco/sbocco) -> scissor sul rettangolo comune
        let mut tun_runs: Vec<(usize, usize)> = Vec::new();
        {
            let mut n = 0;
            while n < DRAW_DIST {
                if proj[n].valid && self.track[(base_idx + n) % n_segs].feat == 2 {
                    let st = n;
                    while n < DRAW_DIST && proj[n].valid && self.track[(base_idx + n) % n_segs].feat == 2 {
                        n += 1;
                    }
                    tun_runs.push((st, n));
                } else {
                    n += 1;
                }
            }
        }
        let dpi = screen_dpi_scale();
        let mut scissored = false;
        // mulini dopo sfondo, montagne, fascia di foschia e terreno: non restano coperti
        if windmill_plateau {
            self.draw_windmills(w, h, base_idx, &proj, &clip);
        }
        // ---- PASSATA B: oggetti di scena (un solo atlante = poche chiamate GPU) ----
        let a = &self.atlas;
        for n in (0..DRAW_DIST).rev() {
            if scissored {
                unsafe { get_internal_gl() }.quad_gl.scissor(None);
                scissored = false;
            }
            let p = proj[n];
            if !p.valid {
                continue;
            }
            let idx = (base_idx + n) % n_segs;
            let seg = &self.track[idx];
            if seg.sprites.is_empty() {
                continue;
            }
            let env = if seg.feat == 2 { &self.env } else { &self.env_base };
            let f = self.fogf(n, env.fog_density);
            if f > 0.97 {
                continue;
            }
            let kx = p.scale * hw;
            let ky = p.scale * hh;
            let by = p.y1;
            let cl = clip[n];
            let lit = (1.0 - n as f32 / 40.0).max(0.0);
            let alpha = 1.0 - f;

            // occlusione galleria
            let mut open: Option<(f32, f32, f32, f32)> = None; // x0, x1, y0, y1
            for &(st, en) in &tun_runs {
                if st < n && n >= en {
                    let mut ends = vec![en];
                    if st > 0 {
                        ends.push(st);
                    }
                    for e in ends {
                        if e >= DRAW_DIST || !proj[e].valid {
                            continue;
                        }
                        let q = proj[e];
                        let (x0, x1) = (q.x1 - 1.12 * q.w1, q.x1 + 1.12 * q.w1);
                        let (y0, y1) = (q.y1 - 2300.0 * q.scale * hh, q.y1);
                        open = Some(match open {
                            None => (x0, x1, y0, y1),
                            Some((a0, a1, b0, b1)) => (a0.max(x0), a1.min(x1), b0.max(y0), b1.min(y1)),
                        });
                    }
                }
            }
            if let Some((x0, x1, y0, y1)) = open {
                if x1 - x0 < 1.0 || y1 - y0 < 1.0 {
                    continue;
                }
                let sx0 = (x0.max(0.0) * dpi).floor() as i32;
                let sx1 = (x1.min(w) * dpi).ceil() as i32;
                let sy0 = (y0.max(0.0) * dpi).floor() as i32;
                let sy1 = (y1.min(h) * dpi).ceil() as i32;
                if sx1 <= sx0 || sy1 <= sy0 {
                    continue;
                }
                let fb_h = (h * dpi) as i32;
                unsafe { get_internal_gl() }.quad_gl.scissor(Some((sx0, fb_h - sy1, sx1 - sx0, sy1 - sy0)));
                scissored = true;
            }

            // ombre ovali a terra
            for s in &seg.sprites {
                let so = self.sprite_offset(s, idx);
                let (_, _, _, sw_world) = sprite_geom(a, s);
                if sw_world <= 0.0 {
                    continue;
                }
                let maxn = match s.kind {
                    Kind::Bush => 70,
                    Kind::Rock => 80,
                    Kind::Lighthouse => 90,
                    Kind::Board(_) => 70,
                    _ => DRAW_DIST,
                };
                if n >= maxn {
                    continue;
                }
                let sx = p.x1 + so * p.w1;
                let sw = sw_world * kx;
                let sh = (sw * 0.14).max(2.0);
                if sx + sw * 0.5 < 0.0 || sx - sw * 0.5 > w || by - sh * 0.5 > cl {
                    continue;
                }
                draw_texture_ex(
                    &a.tex,
                    sx - sw * 0.5,
                    by - sh * 0.5,
                    Color::new(0.0, 0.0, 0.0, 0.85 * alpha),
                    DrawTextureParams { dest_size: Some(vec2(sw, sh)), source: Some(a.shadow), ..Default::default() },
                );
            }

            // oggetti
            for s in &seg.sprites {
                if matches!(s.kind, Kind::Windmill) {
                    continue; // disegnato sopra la foschia da draw_windmills
                }
                let so = self.sprite_offset(s, idx);
                let maxn = match s.kind {
                    Kind::Tuft | Kind::Pebbles => 36,
                    Kind::Bush => 70,
                    Kind::Rock => 80,
                    Kind::Lighthouse => 95,
                    Kind::Board(_) => 72,
                    Kind::Waterfall(_) => 95,
                    Kind::Pine(_) | Kind::Oak(_) | Kind::Bamboo(_) => 100,
                    _ => DRAW_DIST,
                };
                if n >= maxn {
                    continue;
                }
                let (base_src, ww, wh, _) = sprite_geom(a, s);
                // cartelli e avvisi restano leggibili anche in curva e nella foschia
                let is_sign = matches!(s.kind, Kind::Sign(_) | Kind::Warn(_) | Kind::Board(_));
                let curve_k = seg.curve.abs().min(6.0) / 6.0;
                let alpha = if is_sign { (1.0 - f * (0.62 - 0.16 * curve_k)).clamp(0.0, 1.0) } else { 1.0 - f };
                let camel_ph = self.camel_phase(s, idx);
                let src = match s.kind {
                    Kind::Camel(_) => a.camels[(camel_ph as usize) % a.camels.len()],
                    // l'ala del mulino ruota lenta: 4 fotogrammi, indice sempre valido
                    Kind::Windmill => a.lighthouse,
                    _ => base_src,
                };
                // passo: piccolo rimbalzo verticale, piu' visibile da vicino
                let bob = if matches!(s.kind, Kind::Camel(_)) {
                    (camel_ph * 2.0).sin().max(0.0) * 12.0
                } else {
                    0.0
                };
                let sx = p.x1 + so * p.w1;
                let sy = by - bob * ky;
                let dw = ww * kx;
                let dh = wh * ky;
                if sx + dw * 0.5 < 0.0 || sx - dw * 0.5 > w {
                    continue;
                }
                let cone = if (so - self.player_x).abs() < 0.9 + 0.06 * n as f32 { 1.0 } else { 0.4 };
                let k = (env.light + env.lights * lit * cone * 0.9).min(1.0);
                let mut tint = Color::new(k * env.amb.r, k * env.amb.g, k * env.amb.b, alpha);
                if is_sign {
                    let b = 0.88 + 0.12 * curve_k;
                    tint = Color::new(tint.r.max(b), tint.g.max(b), tint.b.max(b), alpha);
                }
                // dune e cammelli si dissolvono nella foschia dell'orizzonte
if matches!(s.kind, Kind::Dune(_) | Kind::Camel(_)) {
    let t = n as f32 / DRAW_DIST as f32;
    let lat = ((so.abs() - 1.5) / 10.0).clamp(0.0, 1.0);
    let fogk = (env.fog_density / 12.0).clamp(0.0, 1.0);
    let mound = if let Kind::Dune(v) = s.kind { if v >= 2 { 0.18 } else { 0.0 } } else { 0.0 };
    let hz = (t.powf(0.8) * 0.55 + lat * 0.22 + fogk * 0.25 * t + env.wind * 0.06 + mound).clamp(0.0, 0.8);
    tint = mix(tint, Color::new(env.fog.r, env.fog.g, env.fog.b, alpha), hz);
}

    if let Kind::Waterfall(_) = s.kind {
    let fogk = (env.fog_density / 12.0).clamp(0.0, 1.0);
    let kb = (k.max(0.78) + 0.12 * env.rain + 0.10 * fogk).min(1.15);
    tint = Color::new(kb * env.amb.r.max(0.85), kb * env.amb.g.max(0.88), kb * env.amb.b.max(0.92), alpha);
}

                let flip = match s.kind {
                    Kind::Sign(right) => !right,
                    Kind::Camel(_) => so > 0.0,
                    _ => false,
                };
                // vegetazione inclinata dal vento
                let tilt = match s.kind {
                    Kind::Pine(_) | Kind::Oak(_) => 0.05,
                    Kind::Bamboo(_) => 0.07,
                    Kind::Bush => 0.08,
                    Kind::Tuft => 0.22,
                    _ => 0.0,
                };
                let rot = if matches!(s.kind, Kind::Windmill) {
                    // rotazione lenta delle pale, sfumata dalla foschia dell'orizzonte
                    self.time * 0.12 + s.offset * 0.05 + idx as f32 * 0.002
                } else if tilt > 0.0 {
                    self.gust * tilt + (self.time * 2.3 + s.offset * 7.0 + idx as f32 * 0.37).sin() * 0.012 * (0.3 + env.wind)
                } else {
                    0.0
                };
                if !matches!(s.kind, Kind::Waterfall(_)) {
                    blit(&a.tex, src, sx, sy, dw, dh, cl, tint, flip, rot);
                }

if let Kind::Dune(_) = s.kind {
    if env.wind > 0.25 && n < 80 {
        let seed = idx as f32 * 0.31 + s.offset * 3.0;
        for k in 0..3 {
            let ph = (self.time * (0.10 + 0.25 * env.wind) + k as f32 * 0.33 + seed).fract();
            let yy = sy - dh * (0.15 + 0.45 * (((k as f32) * 0.37 + seed).fract()));
            if yy > cl { continue; }
            let a2 = (ph * (1.0 - ph) * 4.0).min(1.0) * 0.20 * env.wind * alpha;
            draw_rectangle(sx - dw * 0.5 + ph * dw * 0.9, yy, dw * 0.14, 1.0 + dh * 0.004, Color::new(0.93 * tint.r, 0.84 * tint.g, 0.66 * tint.b, a2));
        }
    }
}

// cascata procedurale: montagna dedicata (ancorata al segmento) + acqua che scende dalla parete
if let Kind::Waterfall(v) = s.kind {
    if n < 95 {
        let t = self.time;
        let sd = if so < 0.0 { -1.0f32 } else { 1.0 };
        let fogk = (env.fog_density / 12.0).clamp(0.0, 1.0);
        let vis = 1.0 + 0.5 * env.rain + 0.5 * fogk;
        let seed = idx as f32 * 0.37 + v as f32 * 1.3;
        let sdu = idx as u32 % 997;
        let yb = by.min(cl);
        let fg = Color::new(env.fog.r, env.fog.g, env.fog.b, 1.0);
        let hz = ((n as f32 / 95.0).powf(1.2) * 0.35 + fogk * 0.10).clamp(0.0, 0.40);
        let lt = Color::new(tint.r.max(0.62), tint.g.max(0.62), tint.b.max(0.68), 1.0);
        let gl = |cx: f32, cy: f32, gw: f32, gh: f32, c: Color| {
            draw_texture_ex(&a.tex, cx - gw * 0.5, cy - gh * 0.5, c,
                DrawTextureParams { dest_size: Some(vec2(gw, gh)), source: Some(a.glow), ..Default::default() });
        };
        let trap = |xlt: f32, xrt: f32, yt: f32, xlb: f32, xrb: f32, yb2: f32, c: Color| {
            if yt < yb2 { quad((xlt, yt), (xrt, yt), (xrb, yb2), (xlb, yb2), c); }
        };
        // --- montagna: profilo irregolare, opaca, la cascata e' sul suo fianco interno ---
        let mw = dw * 3.2;
        let mh = dh * 2.2;
        let xin = sx - sd * 0.2 * mw;
        let nn = 18i32;
        let prof = |u: f32, k: i32| -> f32 {
            let b = (std::f32::consts::PI * (u * 0.9 + 0.05)).sin().max(0.0).powf(0.6);
            mh * b * (0.80 + 0.30 * noise(k, 7, 5100 + sdu))
        };
        let mut hl = prof(0.0, 0);
        for k in 0..nn {
            let u0 = k as f32 / nn as f32;
            let u1 = (k + 1) as f32 / nn as f32;
            let h1 = prof(u1, k + 1);
            let xa = xin + sd * u0 * mw;
            let xb = xin + sd * u1 * mw;
            let ya = (by - hl).min(yb);
            let yb2 = (by - h1).min(yb);
            if ya < yb || yb2 < yb {
                let sh = 0.72 + 0.30 * noise(k, 3, 5200 + sdu) - if k % 2 == 0 { 0.0 } else { 0.08 };
                let base = Color::new(0.46 * sh * lt.r, 0.41 * sh * lt.g, 0.38 * sh * lt.b, 1.0);
                let mut col = mix(base, fg, hz);
                col.a = alpha;
                quad((xa, ya), (xb, yb2), (xb, yb), (xa, yb), col);
                // faccia illuminata sulla cresta
                let lc = Color::new((col.r * 1.55).min(1.0), (col.g * 1.5).min(1.0), (col.b * 1.4).min(1.0), 0.55 * alpha);
                draw_triangle(vec2(xa, ya), vec2(xb, yb2), vec2(xa.min(xb) + (xb - xa) * 0.5, ya.min(yb2) + (yb - ya.min(yb2)) * 0.35), lc);
                draw_line(xa, ya, xb, yb2, 2.0, Color::new(0.08 * lt.r, 0.08 * lt.g, 0.10 * lt.b, 0.65 * alpha));
            }
            hl = h1;
        }
        // crepacci scuri verticali
        for k in (1..nn).step_by(3) {
            let u = k as f32 / nn as f32;
            let x = xin + sd * u * mw;
            let ytop = (by - prof(u, k)).min(yb);
            let lw = dw * 0.03;
            trap(x - lw * 0.3, x + lw * 0.3, ytop, x - lw, x + lw, yb, Color::new(0.10 * lt.r, 0.10 * lt.g, 0.13 * lt.b, 0.45 * alpha));
        }
        // --- acqua: nastro stretto che parte dal fianco della montagna ---
        let hwat = (prof(3.0 / 18.0, 3) * 0.6 + prof(4.0 / 18.0, 4) * 0.4) * 0.92;
        let (wtop, wbot) = (dw * 0.10, dw * 0.22);
        let y0 = by - hwat;
        let y1 = by - dh * 0.02;
        let y1c = y1.min(cl);
        if y1c > y0 + 4.0 {
            for l in 0..3 {
                let f = 1.0 - 0.25 * l as f32;
                trap(sx - wtop * 0.5 * f, sx + wtop * 0.5 * f, y0, sx - wbot * 0.5 * f, sx + wbot * 0.5 * f, y1c,
                    Color::new(0.70 * tint.r, 0.86 * tint.g, 0.98 * tint.b, (0.20 * vis * alpha).min(1.0)));
            }
            for k in 0..14 {
                let kf = k as f32;
                let ph = (t * (0.6 + 0.08 * (k % 4) as f32) + kf * 0.0714 + seed).fract();
                let y = y0 + (y1 - y0) * ph;
                let y2 = (y + (y1 - y0) * 0.18).min(y1c);
                if y2 <= y + 2.0 { continue; }
                let wd = wtop + (wbot - wtop) * ph;
                let x = sx + (((kf * 0.618 + seed).fract()) - 0.5) * wd * 0.8 + (t * 2.0 + kf).sin() * dw * 0.003;
                let lw = dw * (0.006 + 0.004 * (k % 3) as f32);
                let a2 = ((ph * (1.0 - ph) * 4.0).min(1.0) * 0.55 * vis * alpha).min(1.0);
                let col = if k % 3 == 0 {
                    Color::new(0.55 * tint.r, 0.72 * tint.g, 0.90 * tint.b, a2 * 0.6)
                } else {
                    Color::new(0.97 * tint.r, 0.99 * tint.g, tint.b, a2)
                };
                trap(x - lw * 0.3, x + lw * 0.3, y, x - lw, x + lw, y2, col);
            }
            gl(sx, y0, dw * 0.30, dw * 0.12, Color::new(tint.r, tint.g, tint.b, (0.30 * vis * alpha).min(1.0)));
        }
        // --- schiuma, spruzzi e foschia alla base ---
        if y1 <= cl {
            let fw = dw * 0.45 * (1.0 + 0.06 * (t * 4.0 + seed).sin());
            gl(sx, y1, fw * 1.3, dw * 0.16, Color::new(0.97 * tint.r, 0.99 * tint.g, tint.b, (0.55 * vis * alpha).min(1.0)));
            for k in 0..10 {
                let kf = k as f32;
                let ph = (t * 1.3 + kf * 0.1 + seed).fract();
                let px = sx + (((kf * 0.37 + seed).fract()) - 0.5) * dw * 0.45 + (ph - 0.5) * dw * 0.12;
                let py = y1 - ph * dw * 0.30 + ph * ph * dw * 0.16;
                let r = (dw * 0.05 * (1.0 - ph * 0.6)).max(2.0);
                gl(px, py, r, r, Color::new(tint.r, tint.g, tint.b, ((1.0 - ph) * 0.35 * vis * alpha).min(1.0)));
            }
            for k in 0..4 {
                let ph = (t * 0.3 + k as f32 * 0.25 + seed).fract();
                let r = dw * (0.20 + 0.20 * ph);
                gl(sx + ((k as f32 * 0.7 + seed).sin()) * dw * 0.14, y1 - ph * dw * 0.40, r, r,
                    Color::new(tint.r, tint.g, tint.b, (1.0 - ph) * 0.14 * vis * alpha));
            }
        }
    }
}

                // faro costiero: lampo/fascio visibile al tramonto/notte/nebbia o pioggia
                if let Kind::Lighthouse = s.kind {
                    let dusk = (1.0 - env.light).clamp(0.0, 1.0);
                    let foggy = ((env.fog_density - 2.0) / 10.0).clamp(0.0, 1.0);
                    let active = (dusk * 0.75 + env.rain * 0.20 + foggy * 0.35).clamp(0.0, 1.0);
                    if active > 0.05 && n < 95 {
                        let phase = (self.time * 0.45 + idx as f32 * 0.17).fract();
                        let blink = sstep(0.0, 0.06, phase) * (1.0 - sstep(0.26, 0.46, phase));
                        // leggero alone di base + picco quando il fascio "punta" verso la strada
                        let beam_a = (0.08 + 0.70 * blink) * active * alpha;
                        let top_y = by - dh * 0.86;
                        let gw = (dw * 5.6).clamp(14.0, 140.0);
                        // alone lanterna (sempre un minimo visibile)
                        draw_texture_ex(
                            &a.tex,
                            sx - gw * 0.5,
                            top_y - gw * 0.45,
                            Color::new(1.0, 0.95, 0.70, (0.05 + beam_a) * 0.95),
                            DrawTextureParams { dest_size: Some(vec2(gw, gw * 0.9)), source: Some(a.glow), ..Default::default() },
                        );
                        // fascio rotante verso la strada, piu' largo e leggibile
                        if blink > 0.12 && n < 90 {
                            let dir = if s.offset < 0.0 { 1.0 } else { -1.0 };
                            let len = dw * (3.8 + 1.6 * blink);
                            let y0 = top_y + dh * 0.015;
                            let y1b = y0 + dh * 0.13;
                            let x0 = sx + dir * dw * 0.04;
                            let x1 = sx + dir * len;
                            let bc = Color::new(1.0, 0.97, 0.78, beam_a * 0.34);
                            quad((x0, y0), (x1, y0 - dh * 0.05), (x1, y1b + dh * 0.05), (x0, y1b), bc);
                            // nucleo del fascio
                            let core = Color::new(1.0, 0.99, 0.90, beam_a * 0.22);
                            quad((x0, y0 + dh * 0.02), (x1 - len * 0.15, y0 - dh * 0.01), (x1 - len * 0.15, y1b - dh * 0.01), (x0, y1b - dh * 0.02), core);
                        }
                    }
                }

                // catarifrangenti di pali e cartelli sotto i fari
                let ri = env.lights * lit * cone;
                if ri > 0.05 && n < 48 {
                    match s.kind {
                        Kind::Pole => {
                            let gw = dw * 5.0;
                            draw_texture_ex(
                                &a.tex,
                                sx - gw * 0.5,
                                by - dh * 0.37 - gw * 0.4,
                                Color::new(1.0, 0.65, 0.45, 0.75 * ri * alpha),
                                DrawTextureParams { dest_size: Some(vec2(gw, gw * 0.8)), source: Some(a.glow), ..Default::default() },
                            );
                        }
                        Kind::Sign(_) | Kind::Board(_) => {
                            draw_texture_ex(
                                &a.tex,
                                sx - dw * 0.5,
                                by - dh * 0.73 - dw * 0.4,
                                Color::new(1.0, 0.90, 0.45, 0.45 * ri * alpha),
                                DrawTextureParams { dest_size: Some(vec2(dw, dw * 0.8)), source: Some(a.glow), ..Default::default() },
                            );
                        }
                        _ => {}
                    }
                }

                // neve su chiome, cespugli e rocce
                if snowc > 0.05 && n < 60 && by <= cl + 1.0 {
                    let kb = 0.55 + 0.45 * k;
                    let tree_snow = match s.kind {
                        Kind::Pine(vv) => Some(a.pine_snow[vv as usize]),
                        Kind::Oak(vv) => Some(a.oak_snow[vv as usize]),
                        _ => None,
                    };
                    if let Some(ssrc) = tree_snow {
                        // overlay generato insieme alla chioma: stessa geometria,
                        // quindi la neve resta perfettamente allineata ai rami.
                        let sc = Color::new(0.94 * kb, 0.97 * kb, 1.0 * kb, 0.88 * snowc * alpha);
                        blit(&a.tex, ssrc, sx, sy, dw, dh, cl, sc, flip, rot);
                    } else {
                        let cap = match s.kind {
                            Kind::Bush => Some((0.55, 0.75, 0.40)),
                            Kind::Rock => Some((0.62, 0.80, 0.40)),
                            _ => None,
                        };
                        if let Some((hy, cwf, chf)) = cap {
                            let sc = Color::new(0.95 * kb, 0.97 * kb, kb, 0.62 * snowc * alpha);
                            let cw2 = dw * cwf;
                            let ch2 = dh * chf;
                            draw_texture_ex(
                                &a.tex,
                                sx - cw2 * 0.5,
                                by - dh * hy - ch2 * 0.5,
                                sc,
                                DrawTextureParams { dest_size: Some(vec2(cw2, ch2)), source: Some(a.glow), ..Default::default() },
                            );
                        }
                    }
                }
            }
        }

        unsafe { get_internal_gl() }.quad_gl.scissor(None);
        // ---- auto del traffico davanti, dalla piu' lontana alla piu' vicina ----
        self.draw_traffic_world(w, h, &proj);
        // ---- coni fisici (abbattuti, rimbalzano ai lati) ----
        self.draw_cones(w, h, &proj);

        // ---- eruzione vulcano (lontana, su orizzonte/montagne) ----
        if volcano {
            let t = self.time;
            // posizione apparente: sulla sagoma delle montagne di sfondo
            let vx = hw + (-cam_x * 0.010) * hw * 0.35;
            let vy = hh - h * 0.11;
            let glow = |cx: f32, cy: f32, gw: f32, gh: f32, c: Color| {
                draw_texture_ex(&a.tex, cx - gw * 0.5, cy - gh * 0.5, c,
                    DrawTextureParams { dest_size: Some(vec2(gw, gh)), source: Some(a.glow), ..Default::default() });
            };
            // bagliore bocca sul cratere (orizzonte)
            let pulse = 0.75 + 0.25 * (t * 2.6).sin();
            glow(vx, vy + h * 0.008, w * 0.16, h * 0.06, Color::new(1.0, 0.30, 0.06, 0.12 * pulse));
            glow(vx, vy + h * 0.002, w * 0.07, h * 0.03, Color::new(1.0, 0.62, 0.18, 0.18 * pulse));
            // pennacchio di fumo/cenere che sale dietro l'orizzonte
            for i in 0..10 {
                let k = i as f32;
                let ph = (t * 0.12 + k * 0.11).fract();
                let y = vy - ph * h * 0.26;
                let drift = (t * 0.25 + k * 0.7).sin() * w * (0.008 + ph * 0.02);
                let sz = w * (0.018 + ph * 0.050);
                let a0 = (1.0 - ph) * 0.11;
                let c = if i % 3 == 0 { Color::new(0.55, 0.24, 0.16, a0) } else { Color::new(0.36, 0.34, 0.36, a0 * 0.9) };
                glow(vx + drift, y, sz * 1.8, sz, c);
            }
            // faville/braci leggere sopra il cratere
            for i in 0..8 {
                let ph = (t * 0.55 + i as f32 * 0.137).fract();
                let ang = (i as f32 * 2.1 + (t * 0.2).sin() * 0.4).sin();
                let x = vx + ang * w * (0.01 + ph * 0.03);
                let y = vy - ph * h * 0.10 - (ph * ph) * h * 0.02;
                let a0 = (1.0 - ph) * 0.32 * (0.6 + 0.4 * ((t * 9.0 + i as f32).sin() * 0.5 + 0.5));
                glow(x, y, w * 0.005, w * 0.005, Color::new(1.0, 0.55, 0.15, a0));
            }
        }
    }

    /// Distanza (in segmenti) dal bordo ponte piu' vicino; grande = pieno ponte.
    fn bridge_edge_dist(&self, idx: usize) -> usize {
        let n = self.track.len();
        if self.track[idx].feat != 1 {
            return 0;
        }
        let mut fwd = 0usize;
        for k in 1..=14 {
            let j = (idx + k) % n;
            if self.track[j].feat == 1 {
                fwd = k;
            } else {
                break;
            }
        }
        let mut bwd = 0usize;
        for k in 1..=14 {
            let j = (idx + n - (k % n)) % n;
            if self.track[j].feat == 1 {
                bwd = k;
            } else {
                break;
            }
        }
        fwd.min(bwd)
    }

    /// Ponte: mare/costa sotto l'impalcato con profondita' prospettica, onde leggere,
    /// riflessi, navi lontane opzionali e sponda che rientra gradualmente in uscita.
    fn draw_bridge_seg(&self, w: f32, h: f32, idx: usize, p: &Proj, f: f32) {
        const DROP: f32 = 2000.0;
        let env = &self.env_base;
        let hh = h * 0.5;
        let ky1 = p.scale * hh;
        let ky2 = p.s2 * hh;
        let l = env.light.max(0.28);
        let brooklyn = is_brooklyn_bridge_level(&LEVELS[self.level - 1]);
        let edge = self.bridge_edge_dist(idx) as f32;
        let mid = (edge / 10.0).clamp(0.0, 1.0); // 0 bordo, 1 pieno ponte
        // in uscita/ingresso il mare si abbassa un po' e la sponda sale gradualmente
        let drop = DROP * (0.35 + 0.65 * mid);
        let y1w = p.y1 + drop * ky1;
        let y2w = p.y2 + drop * ky2;
        let alt = if idx % 2 == 0 { 1.0 } else { 1.04 };
        let water = mix(shade(self.bridge_col, (l * alt * 0.95).min(1.15)), env.fog, f * 0.35);

        if y2w < h {
            // mare sotto/sui lati: fascia piena, ampia e ben visibile
            draw_rectangle(0.0, y2w, w, (y1w - y2w + 2.0).max(0.0), water);
            // leggera variazione laterale per dare ampiezza ai lati del ponte
            let side_tint = Color::new(0.05, 0.16, 0.22, 0.10 * (1.0 - f) * (0.4 + 0.6 * mid));
            draw_rectangle(0.0, y2w, w * 0.22, (y1w - y2w + 2.0).max(0.0), side_tint);
            draw_rectangle(w * 0.78, y2w, w * 0.22, (y1w - y2w + 2.0).max(0.0), side_tint);
            // foschia/aria sul fondo valle per profondita'
            let sky = env.sky_mid;
            let haze_a = (0.08 + 0.10 * (1.0 - f)) * (0.4 + 0.6 * mid);
            draw_rectangle(0.0, y2w, w, (y1w - y2w + 2.0).max(0.0), Color::new(sky.r, sky.g, sky.b, haze_a));

            // orizzonte mare + navi lontane (solo segmenti lontani e in pieno ponte) - economico
            let far = (idx as f32 * 0.13 + self.time * 0.02).sin() * 0.5 + 0.5;
            let hor_y = y2w + (y1w - y2w) * (0.18 + 0.06 * far);
            if mid > 0.45 && f > 0.18 && hor_y < h {
                let hc = mix(shade(rgb(170, 205, 225), l * 0.9), env.fog, (f * 0.85).min(1.0));
                let fog_vis = 1.0 - ((env.fog_density - 2.0) / 10.0).clamp(0.0, 1.0);
                draw_rectangle(0.0, hor_y - 1.0, w, 2.0, Color::new(hc.r, hc.g, hc.b, 0.18 * fog_vis));
                // due piccole navi/velieri all'orizzonte, mosse lente
                for k in 0..2 {
                    let base = if k == 0 { 0.28 } else { 0.68 };
                    let drift = (self.time * 0.008 + k as f32 * 1.7).sin() * 0.06;
                    let sx = w * (base + drift);
                    let sw = (10.0 + 8.0 * k as f32) * (0.7 + 0.3 * (1.0 - f));
                    let sh = (3.0 + 2.0 * k as f32) * (0.7 + 0.3 * (1.0 - f));
                    let ship = mix(shade(rgb(40, 48, 58), 0.9), env.fog, (f * 0.9).min(1.0));
                    draw_rectangle(sx - sw * 0.5, hor_y - sh, sw, sh, Color::new(ship.r, ship.g, ship.b, 0.55 * fog_vis));
                    draw_rectangle(sx - 1.0, hor_y - sh * 2.2, 2.0, sh * 1.3, Color::new(ship.r, ship.g, ship.b, 0.45 * fog_vis));
                }
            }

            // onde orizzontali prospettiche (poche, solo vicino)
            if f < 0.75 {
                let wave_a = (1.0 - f) * 0.18 * (0.4 + 0.6 * mid);
                let t = self.time * 22.0;
                let bands = 3;
                for i in 0..bands {
                    let tt = (i as f32 + ((t * 0.04 + idx as f32 * 0.11) % 1.0)) / bands as f32;
                    let yy = y2w + (y1w - y2w) * (0.25 + 0.70 * tt);
                    if yy > h || yy < y2w {
                        continue;
                    }
                    let ww2 = w * (0.30 + 0.50 * tt);
                    let x0 = (w - ww2) * 0.5 + (idx as f32 * 0.7 + t * 0.6).sin() * 6.0;
                    let c = mix(shade(rgb(210, 235, 245), l), env.fog, f);
                    draw_rectangle(x0, yy, ww2, 1.0 + (1.0 - tt) * 1.5, Color::new(c.r, c.g, c.b, wave_a * (0.5 + 0.5 * (1.0 - tt))));
                }
            }

            // cascate laterali leggibili (montagne/scogliere): colonna + schiuma alla base
            if !brooklyn && f < 0.82 {
                let coast = (1.0 - mid).max(0.0);
                let vis = ((1.0 - f) * (0.35 + 0.65 * coast)).clamp(0.0, 1.0);
                let t = self.time * (1.6 + 0.4 * (idx % 3) as f32);
                for (side, phase) in [(-1.0f32, 0.0f32), (1.0f32, 0.7f32)] {
                    let sway = (t * 0.9 + phase + idx as f32 * 0.03).sin() * w * 0.01;
                    let x = if side < 0.0 { w * (0.10 + 0.03 * phase) + sway } else { w * (0.90 - 0.03 * phase) + sway };
                    let top = y2w + (y1w - y2w) * (0.06 + 0.05 * phase);
                    let bot = y2w + (y1w - y2w) * (0.82 - 0.06 * coast);
                    let ww0 = (2.0 + 6.0 * (1.0 - f)).max(2.0);
                    let col = Color::new(0.78, 0.90, 0.98, 0.16 * vis);
                    draw_rectangle(x - ww0 * 0.5, top, ww0, (bot - top).max(0.0), col);
                    let streaks = 3;
                    for s in 0..streaks {
                        let tt = ((t * 0.35 + s as f32 * 0.27 + phase) % 1.0).max(0.0);
                        let yy = top + (bot - top) * tt;
                        let seg_h = ((bot - top) * 0.18).clamp(6.0, 28.0);
                        let a = (1.0 - tt) * 0.22 * vis;
                        draw_rectangle(x - ww0 * 0.25, yy, (ww0 * 0.55).max(1.5), seg_h, Color::new(0.90, 0.96, 1.0, a));
                    }
                    // schiuma alla base: ben visibile
                    let foam_y = bot - 2.0;
                    let fw = ww0 * (2.8 + 1.2 * ((t * 1.7 + phase).sin() * 0.5 + 0.5));
                    draw_rectangle(x - fw * 0.5, foam_y, fw, 3.0 + 2.0 * (1.0 - f), Color::new(0.92, 0.97, 1.0, 0.24 * vis));
                    draw_rectangle(x - fw * 0.25, foam_y - 3.0, fw * 0.5, 2.0, Color::new(0.96, 0.99, 1.0, 0.18 * vis));
                }
            }

            // riflesso verticale sotto l'impalcato (leggero, no strisce verticali ripetute)
            if !brooklyn && f < 0.6 {
                let refl_a = (1.0 - f) * 0.10 * mid;
                let rc = mix(shade(rgb(230, 210, 170), l), env.fog, f);
                let rw1 = p.w1 * 0.55;
                let rw2 = p.w2 * 0.45;
                quad(
                    (p.x1 - rw1, p.y1),
                    (p.x1 + rw1, p.y1),
                    (p.x2 + rw2, p.y2 + (y2w - p.y2) * 0.35),
                    (p.x2 - rw2, p.y2 + (y2w - p.y2) * 0.35),
                    Color::new(rc.r, rc.g, rc.b, refl_a),
                );
            }
        }

        // Ponte di Brooklyn: parapetti metallici bassi, cavi verticali regolari,
        // cavo portante, torri in pietra grigio-bruna a doppio arco ogivale,
        // portale superiore e cavi a raggiera dai piloni alla carreggiata.
        if brooklyn {
            let n_segs = self.track.len();
            let fogc = env.fog;
            let deck_d = mix(shade(rgb(58, 60, 70), l * 0.82), fogc, f);
            let metal = mix(shade(rgb(126, 132, 144), l * 0.92), fogc, f);
            let metal_d = mix(shade(rgb(66, 70, 82), l * 0.88), fogc, f);
            let metal_hi = mix(shade(rgb(196, 198, 206), l * 0.96), fogc, f * 0.8);
            let stone = mix(shade(rgb(132, 120, 112), l * 0.95), fogc, f * 0.75);
            let stone_l = mix(shade(rgb(174, 160, 148), l), fogc, f * 0.75);
            let stone_m = mix(shade(rgb(110, 100, 96), l * 0.92), fogc, f * 0.77);
            let stone_d = mix(shade(rgb(76, 68, 68), l * 0.88), fogc, f * 0.78);
            let arch = mix(shade(rgb(46, 40, 46), l * 0.82), fogc, f * 0.55);
            let cable_c = mix(shade(rgb(60, 62, 76), l * 0.9), fogc, f * 0.7);
            let cable_hi = mix(shade(rgb(154, 150, 158), l), fogc, f * 0.65);
            let ybase = p.y1 + drop * ky1;
            let ph = 58.0;
            let draw_ogive = |cx: f32, half_w: f32, bot: f32, apex: f32, col: Color| {
                let apex = apex.min(bot - 1.0);
                let spring = bot - (bot - apex) * 0.44;
                draw_rectangle(cx - half_w, spring, half_w * 2.0, (bot - spring).max(1.0), col);
                let steps = 16usize;
                for k in 0..steps {
                    let t0 = k as f32 / steps as f32;
                    let t1 = (k + 1) as f32 / steps as f32;
                    let tm = (t0 + t1) * 0.5;
                    let y0 = spring + (apex - spring) * t0;
                    let y1 = spring + (apex - spring) * t1;
                    let hw = half_w * (((4.0 - 3.0 * tm * tm).max(1.0)).sqrt() - 1.0).max(0.0);
                    if hw > 0.35 {
                        draw_rectangle(cx - hw, y1 - 0.5, hw * 2.0, (y0 - y1) + 1.0, col);
                    }
                }
            };
            for &side in [-1.0f32, 1.0].iter() {
                let xa0 = p.x1 + side * p.w1;
                let xa1 = p.x1 + side * p.w1 * 1.115;
                let xb0 = p.x2 + side * p.w2;
                let xb1 = p.x2 + side * p.w2 * 1.115;
                // spalla e fianco dell'impalcato
                quad((xa0, p.y1), (xa1, p.y1), (xb1, p.y2), (xb0, p.y2), deck_d);
                quad((xa1, p.y1), (xb1, p.y2), (xb1, p.y2 + 32.0 * ky2), (xa1, p.y1 + 32.0 * ky1), deck_d);
                // parapetto metallico basso con corrimano chiaro
                quad((xa1, p.y1), (xa1, p.y1 - ph * ky1), (xb1, p.y2 - ph * ky2), (xb1, p.y2), metal_d);
                quad((xa1, p.y1 - ph * ky1), (xa1, p.y1 - (ph + 9.0) * ky1), (xb1, p.y2 - (ph + 9.0) * ky2), (xb1, p.y2 - ph * ky2), metal_hi);
                if idx % 4 == 0 {
                    let pw = (p.w1 * 0.030).max(1.0);
                    draw_rectangle(xa1 - pw * 0.5, p.y1 - (ph + 10.0) * ky1, pw, (ph + 16.0) * ky1, metal);
                }
                // cavo portante continuo e tiranti verticali puliti a passo regolare
                let ch1 = brooklyn_cable_h(idx, n_segs);
                let ch2 = brooklyn_cable_h((idx + 1) % n_segs, n_segs);
                let xc1 = p.x1 + side * p.w1 * 1.18;
                let xc2 = p.x2 + side * p.w2 * 1.18;
                let yc1 = p.y1 - ch1 * ky1;
                let yc2 = p.y2 - ch2 * ky2;
                let cth = (p.w1 * 0.020).clamp(1.0, 5.0);
                draw_line(xc1, yc1 + 1.0, xc2, yc2 + 1.0, cth * 1.35, cable_c);
                draw_line(xc1, yc1, xc2, yc2, cth, cable_hi);
                if idx % 3 == 0 {
                    let hth = (p.w1 * 0.010).clamp(1.0, 2.6);
                    let yrail = p.y1 - (ph + 10.0) * ky1;
                    draw_line(xc1, yc1, xc1, yrail, hth, cable_c);
                    draw_line(xc1 + hth * 0.35, yc1, xc1 + hth * 0.35, yrail, hth * 0.45, cable_hi);
                }
            }
            // due grandi torri in pietra a doppio arco ogivale, a intervalli lunghi sul giro
            let a0 = n_segs / 4;
            let a1 = n_segs * 3 / 4;
            if n_segs > 8 && (idx == a0 || idx == a1) {
                let tw = p.w1 * 0.34;
                let top = p.y1 - 2600.0 * ky1;
                let base = ybase + 20.0 * ky1;
                let th = (base - top).max(1.0);
                let rail_y1 = p.y1 - (ph + 10.0) * ky1;
                let rail_y2 = p.y2 - (ph + 10.0) * ky2;
                let pylon_top = p.y1 - 2180.0 * ky1;
                let mut anchors = [(0.0f32, 0.0f32); 2];
                for (si, &side) in [-1.0f32, 1.0].iter().enumerate() {
                    let cx = p.x1 + side * p.w1 * 1.28;
                    let x0 = cx - tw * 0.5;
                    let x1 = cx + tw * 0.5;
                    anchors[si] = (cx, pylon_top);
                    draw_rectangle(x0, top, tw, th, stone);
                    draw_rectangle(x0, top, tw * 0.28, th, stone_d);
                    draw_rectangle(x0 + tw * 0.28, top, tw * 0.10, th, stone_m);
                    draw_rectangle(x1 - tw * 0.22, top, tw * 0.22, th, stone_l);
                    // ricorsi e giunti della muratura in pietra
                    let courses = 7usize;
                    for kc in 1..courses {
                        let yy = top + th * kc as f32 / courses as f32;
                        draw_rectangle(x0, yy, tw, (3.0 * ky1).clamp(1.0, 4.0), stone_d);
                        if kc % 2 == 0 {
                            let jx = x0 + tw * (0.48 + 0.16 * ((kc % 3) as f32 - 1.0));
                            draw_rectangle(jx, yy, (2.0 * ky1).clamp(1.0, 3.0), (th / courses as f32 * 0.45).max(1.0), stone_d);
                        }
                    }
                    // base e cornice sommitale
                    draw_rectangle(x0 - tw * 0.12, base - 140.0 * ky1, tw * 1.24, 160.0 * ky1, stone_d);
                    draw_rectangle(x0 - tw * 0.12, base - 140.0 * ky1, tw * 1.24, 24.0 * ky1, stone_l);
                    draw_rectangle(x0 - tw * 0.10, top - 20.0 * ky1, tw * 1.20, 60.0 * ky1, stone_l);
                    draw_rectangle(x0 - tw * 0.06, top - 46.0 * ky1, tw * 1.12, 26.0 * ky1, stone);
                    draw_rectangle(x0, top + 60.0 * ky1, tw, 18.0 * ky1, stone_d);
                    // doppio arco ogivale ben spaziato (due passaggi per torre)
                    let arch_w = tw * 0.28;
                    let arch_top = p.y1 - 1320.0 * ky1;
                    let arch_bot = p.y1 - 120.0 * ky1;
                    for &ax in [-tw * 0.23, tw * 0.23].iter() {
                        let acx = cx + ax;
                        let r = arch_w * 0.5;
                        draw_ogive(acx, r + tw * 0.045, arch_bot, arch_top - tw * 0.05, stone_l);
                        draw_ogive(acx, r + tw * 0.02, arch_bot, arch_top - tw * 0.01, stone_m);
                        draw_ogive(acx, r, arch_bot, arch_top, arch);
                    }
                    // ghiera/chiave superiore dei due archi
                    draw_rectangle(x0 - tw * 0.02, arch_top - tw * 0.06, tw * 1.04, tw * 0.04, stone_l);
                }
                // portale/arco superiore: solo nel segmento di attraversamento della torre
                let cx_road = p.x1;
                let half_span = p.w1 * 1.10;
                let p_spring = p.y1 - 1720.0 * ky1;
                let p_h = 720.0 * ky1;
                let p_thick = (p.w1 * 0.10).clamp(2.0, 90.0);
                let psegs = 14usize;
                for &side in [-1.0f32, 1.0].iter() {
                    let mut px = cx_road + side * half_span;
                    let mut py = p_spring;
                    for k in 1..=psegs {
                        let q = 1.0 - k as f32 / psegs as f32;
                        let rise = p_h * ((4.0 - (q + 1.0) * (q + 1.0)).max(0.0)).sqrt() / 3.0f32.sqrt();
                        let nx = cx_road + side * half_span * q;
                        let ny = p_spring - rise;
                        draw_line(px, py + 2.0, nx, ny + 2.0, p_thick * 1.15, stone_d);
                        draw_line(px, py, nx, ny, p_thick, stone);
                        draw_line(px, py - p_thick * 0.25, nx, ny - p_thick * 0.25, p_thick * 0.28, stone_l);
                        px = nx;
                        py = ny;
                    }
                }
                let apex_y = p_spring - p_h;
                draw_rectangle(cx_road - p.w1 * 0.09, apex_y - p_thick * 0.35, p.w1 * 0.18, p_thick * 1.35, stone_l);
                draw_rectangle(cx_road - p.w1 * 0.055, apex_y - p_thick * 0.15, p.w1 * 0.11, p_thick * 0.95, stone_m);
                // cavi diagonali/a raggiera dai piloni ai bordi della carreggiata
                let fan_th = (p.w1 * 0.012).clamp(1.0, 2.8);
                for &(ax, ay) in anchors.iter() {
                    for &edge_side in [-1.0f32, 1.0].iter() {
                        for &t in [0.02f32, 0.28, 0.55, 0.82, 1.08].iter() {
                            let ex_center = p.x1 + (p.x2 - p.x1) * t;
                            let ew = p.w1 + (p.w2 - p.w1) * t;
                            let ey = rail_y1 + (rail_y2 - rail_y1) * t;
                            let ex = ex_center + edge_side * ew * 1.12;
                            draw_line(ax, ay + 1.0, ex, ey + 1.0, fan_th * 1.35, cable_c);
                            draw_line(ax, ay, ex, ey, fan_th, cable_hi);
                        }
                    }
                }
            }
            return;
        }

        // sponda/costa: entra gradualmente verso l'uscita/ingresso del ponte
        let next_is_bridge = self.track[(idx + 1) % self.track.len()].feat == 1;
        let prev_is_bridge = self.track[(idx + self.track.len() - 1) % self.track.len()].feat == 1;
        let shore_t = (1.0 - mid).powf(1.4);
        if shore_t > 0.01 {
            let bank = mix(shade(env.grass_a, 0.58), env.fog, f);
            let sand = mix(shade(rgb(196, 176, 128), l * 0.8), env.fog, f);
            let by = p.y2 + (y2w - p.y2) * (0.15 + 0.75 * (1.0 - shore_t));
            let by = by.clamp(p.y2, y1w);
            draw_rectangle(0.0, by, w, (y1w - by + 2.0).max(0.0), bank);
            // striscia sabbia/costa vicino al bordo acqua
            let sy = by + (y1w - by) * 0.55;
            if sy < y1w {
                draw_rectangle(0.0, sy, w, (y1w - sy + 1.0).max(0.0), Color::new(sand.r, sand.g, sand.b, 0.55 * shore_t));
            }
            // bordo sponda piu' netto proprio al termine del ponte
            if !next_is_bridge || !prev_is_bridge {
                let edge_bank = mix(shade(env.grass_b, 0.62), env.fog, f);
                draw_rectangle(0.0, p.y2, w, (by - p.y2 + 2.0).max(0.0), edge_bank);
            }
        }

        // fianco dell'impalcato (essenziale)
        let deck = mix(shade(rgb(120, 124, 132), l * 0.82), env.fog, f);
        let curb = mix(shade(rgb(205, 70, 55), l * 0.82), env.fog, f);
        let railc = mix(shade(rgb(170, 176, 184), l * 0.9), env.fog, f);
        let x1l = p.x1 - p.w1 * 1.10;
        let x1r = p.x1 + p.w1 * 1.10;
        let x2l = p.x2 - p.w2 * 1.10;
        let x2r = p.x2 + p.w2 * 1.10;
        let dy = 32.0;
        quad((x1l, p.y1), (x2l, p.y2), (x2l, p.y2 + dy * ky2), (x1l, p.y1 + dy * ky1), deck);
        quad((x1r, p.y1), (x2r, p.y2), (x2r, p.y2 + dy * ky2), (x1r, p.y1 + dy * ky1), deck);
        // parapetto sottile + corrimano
        quad((x1l, p.y1 - 18.0 * ky1), (x2l, p.y2 - 18.0 * ky2), (x2l, p.y2), (x1l, p.y1), curb);
        quad((x1r, p.y1 - 18.0 * ky1), (x2r, p.y2 - 18.0 * ky2), (x2r, p.y2), (x1r, p.y1), curb);
        quad((x1l, p.y1 - 46.0 * ky1), (x2l, p.y2 - 46.0 * ky2), (x2l, p.y2 - 42.0 * ky2), (x1l, p.y1 - 42.0 * ky1), railc);
        quad((x1r, p.y1 - 46.0 * ky1), (x2r, p.y2 - 46.0 * ky2), (x2r, p.y2 - 42.0 * ky2), (x1r, p.y1 - 42.0 * ky1), railc);
        // montanti verticali solo a intervalli (pochi) per evitare effetto "strisce"
        if idx % 4 == 0 {
            let px1 = 6.0 * p.scale.max(0.001) * (w * 0.5 / 640.0).max(0.4);
            for &(xa, _) in &[(x1l, x2l), (x1r, x2r)] {
                draw_rectangle(xa - px1 * 0.5, p.y1 - 44.0 * ky1, px1.max(1.0), 44.0 * ky1, railc);
            }
        }
    }

    /// Galleria: pareti, soffitto, cordoli, banda catarifrangente e lampade; imbocco
    /// e sbocco con facciata di roccia e cornice in cemento.
    fn draw_tunnel_seg(&self, w: f32, h: f32, n: usize, idx: usize, p: &Proj) {
        const TH: f32 = 2300.0;
        let n_segs = self.track.len();
        let hh = h * 0.5;
        let ky1 = p.scale * hh;
        let ky2 = p.s2 * hh;
        let ft = fog_factor(n, 5.0);
        let dark = rgb(10, 12, 16);
        let lat = 1.12;
        let (xl1, xr1) = (p.x1 - lat * p.w1, p.x1 + lat * p.w1);
        let (xl2, xr2) = (p.x2 - lat * p.w2, p.x2 + lat * p.w2);
        let top1 = p.y1 - TH * ky1;
        let top2 = p.y2 - TH * ky2;
        // roccia attorno alla galleria (solo le righe di questo segmento)
        draw_rectangle(0.0, p.y2, w, p.y1 - p.y2 + 1.0, { let c = mix(rgb(26, 26, 28), dark, ft); Color::new(c.r, c.g, c.b, 1.0) });
        let lk = [1.0f32, 0.97, 0.94, 0.95, 0.98][idx % 5];
        let opq = |c: Color| Color::new(c.r, c.g, c.b, 1.0);
        let wall = opq(mix(shade(rgb(112, 114, 118), lk), dark, ft));
        let ceil = opq(mix(shade(rgb(84, 86, 92), lk), dark, ft));
        let curb = opq(mix(shade(rgb(150, 150, 154), lk), dark, ft));
        quad((xl1, p.y1), (xl2, p.y2), (xl2, top2), (xl1, top1), wall);
        quad((xr1, p.y1), (xr2, p.y2), (xr2, top2), (xr1, top1), opq(shade(wall, 0.92)));
        quad((xl1, top1), (xr1, top1), (xr2, top2), (xl2, top2), ceil);
        for &sd in [-1.0f32, 1.0f32].iter() {
            let (a, b) = (1.0 * sd, lat * sd);
            quad((p.x1 + a * p.w1, p.y1), (p.x1 + b * p.w1, p.y1), (p.x2 + b * p.w2, p.y2), (p.x2 + a * p.w2, p.y2), curb);
        }
        if n < 75 {
            // banda catarifrangente sulle pareti
            let band = Color::new(1.0, 0.68, 0.16, 0.85 * (1.0 - ft));
            for &sd in [-1.0f32, 1.0f32].iter() {
                let xa1 = p.x1 + lat * sd * p.w1;
                let xa2 = p.x2 + lat * sd * p.w2;
                quad((xa1, p.y1 - 880.0 * ky1), (xa2, p.y2 - 880.0 * ky2), (xa2, p.y2 - 960.0 * ky2), (xa1, p.y1 - 960.0 * ky1), band);
            }
            // lampade a soffitto e relativo cono di luce sull'asfalto
            if idx % 5 == 0 {
                let la = 1.0 - ft;
                let lamp = Color::new(1.0, 0.94, 0.74, la);
                quad((p.x1 - 0.22 * p.w1, top1), (p.x1 + 0.22 * p.w1, top1), (p.x2 + 0.22 * p.w2, top2), (p.x2 - 0.22 * p.w2, top2), lamp);
                let pool = Color::new(1.0, 0.92, 0.65, 0.13 * la);
                quad((p.x1 - 0.8 * p.w1, p.y1), (p.x1 + 0.8 * p.w1, p.y1), (p.x2 + 0.8 * p.w2, p.y2), (p.x2 - 0.8 * p.w2, p.y2), pool);
            }
        }
        // portali: facciata in roccia con cornice di cemento attorno all'apertura
        let rock = mix(rgb(86, 82, 74), self.env_base.grass_a, 0.25);
        let frame = rgb(168, 168, 164);
        let prev_out = self.track[(idx + n_segs - 1) % n_segs].feat != 2;
        let next_out = self.track[(idx + 1) % n_segs].feat != 2;
        let facade = |x: f32, y: f32, wd: f32, ky: f32| {
            let top = y - TH * ky;
            let hill = y - (TH + 3400.0) * ky;
            let (xl, xr) = (x - lat * wd, x + lat * wd);
            let fc = mix(rock, self.env_base.fog, fog_factor(n, self.env_base.fog_density));
            let fc = Color::new(fc.r, fc.g, fc.b, 1.0);
            quad((0.0, hill), (xl, hill), (xl, y), (0.0, y), fc);
            quad((xr, hill), (w, hill), (w, y), (xr, y), fc);
            quad((xl, hill), (xr, hill), (xr, top), (xl, top), fc);
            let fw = 0.10 * wd;
            let fh = 170.0 * ky;
            let fcl = mix(frame, self.env_base.fog, fog_factor(n, self.env_base.fog_density));
            quad((xl - fw, top - fh), (xr + fw, top - fh), (xr + fw, top), (xl - fw, top), fcl);
            quad((xl - fw, y), (xl, y), (xl, top), (xl - fw, top - fh), fcl);
            quad((xr, y), (xr + fw, y), (xr + fw, top - fh), (xr, top), fcl);
        };
        if prev_out {
            facade(p.x1, p.y1, p.w1, ky1);
        }
        if next_out {
            facade(p.x2, p.y2, p.w2, ky2);
        }
    }

    // -----------------------------------------------------------------
    fn draw_traffic_world(&self, w: f32, h: f32, proj: &[Proj; DRAW_DIST]) {
        let env = &self.env;
        let a = &self.atlas;
        let player_front = (self.position + self.player_z) % self.track_len;
        // la camera sta a meta' segmento: proj[0] non parte da position ma da
        // base_pct segmenti prima, quindi la distanza va compensata.
        let seg_off = (self.position % SEG_LEN) / SEG_LEN;
        let mut order = [(0.0f32, 0usize); TRAFFIC_MAX];
        let mut count = 0;
        for (i, car) in self.traffic.iter().enumerate() {
            if count >= TRAFFIC_MAX {
                break;
            }
            let gap = signed_gap(car.pos, player_front, self.track_len);
            if gap < 0.0 {
                continue;
            }
            let rel = self.player_z + gap;
            if rel < 60.0 {
                continue;
            }
            order[count] = (rel, i);
            count += 1;
        }
        order[..count].sort_by(|p, q| q.0.partial_cmp(&p.0).unwrap_or(std::cmp::Ordering::Equal));

        for &(rel, ci) in order[..count].iter() {
            let car = &self.traffic[ci];
            let rel_seg = rel + seg_off * SEG_LEN;
            let n = (rel_seg / SEG_LEN) as usize;
            if n + 1 >= DRAW_DIST {
                continue;
            }
            let p0 = proj[n];
            let p1 = proj[n + 1];
            if !p0.valid || !p1.valid || !p0.ok {
                continue;
            }
            let t = (rel_seg - n as f32 * SEG_LEN) / SEG_LEN;
            let rw = lerp(p0.w1, p0.w2, t);
            let x = lerp(p0.x1, p0.x2, t) + car.lane * rw;
            let by = lerp(p0.y1, p0.y2, t);
            let spec = vspec(VARIANTS[car.kind].0);
            let base_w = TRAFFIC_W_UNITS * rw;
            let dw = base_w * spec.w;
            let dh = base_w * 0.6 * spec.h;
            if dw < 2.0 {
                continue;
            }
            if x + dw * 0.5 < 0.0 || x - dw * 0.5 > w || by - dh > h + 40.0 || by < -40.0 {
                continue;
            }
            let f = fog_factor(n, env.fog_density);
            if f > 0.985 {
                continue;
            }
            let alpha = (1.0 - f).clamp(0.0, 1.0);
            let k = 0.55 + 0.45 * env.light;
            let tint = Color::new(k * env.amb.r, k * env.amb.g, k * env.amb.b, alpha);

            // ombra a terra
            let shw = dw * 1.05;
            let shh = (dh * 0.22).max(1.0);
            draw_texture_ex(
                &a.tex,
                x - shw * 0.5,
                by - shh * 0.5,
                Color::new(0.0, 0.0, 0.0, 0.60 * alpha),
                DrawTextureParams { dest_size: Some(vec2(shw, shh)), source: Some(a.shadow), ..Default::default() },
            );

            // ruote posteriori, poi carrozzeria sopra (come per l'auto del giocatore)
            let ww = dw * 0.195;
            let wh = dw * 0.204;
            let wf = ((car.pos * 0.00032) as usize) % 8;
            let wsrc = Rect::new(wf as f32 * 64.0, 0.0, 64.0, 64.0);
            let wtint = tint;
            for &side in [-1.0f32, 1.0f32].iter() {
                let wx = x + side * dw * 0.352;
                draw_texture_ex(
                    &self.wheel_tex,
                    wx - ww * 0.5,
                    by - wh - dh * 0.003,
                    wtint,
                    DrawTextureParams { dest_size: Some(vec2(ww, wh)), source: Some(wsrc), ..Default::default() },
                );
            }
            draw_texture_ex(
                &self.traffic_tex[car.kind],
                x - dw * 0.5,
                by - dh,
                tint,
                DrawTextureParams { dest_size: Some(vec2(dw, dh)), ..Default::default() },
            );
            // una volante di pattuglia nel traffico (solo rendering, nessuna modifica alla fisica)
            if ci == 0 && dw > 5.0 && f < 0.85 {
                police_lights(x, by - dh * 0.94, dw, alpha, self.time);
            }

            if is_valley_level(&LEVELS[self.level - 1]) {
                for k in 0..4 {
                    let ph = (get_time() as f32 * 1.7 + k as f32 * 0.25 + ci as f32 * 0.31).fract();
                    let dx = (k as f32 - 1.5) * dw * 0.26;
                    draw_circle(x + dx, by - dh * 0.10 * ph, dw * (0.07 + 0.13 * ph), Color::new(0.82, 0.73, 0.56, 0.45 * (1.0 - ph) * alpha));
                }
            }

            if is_rally_level(&LEVELS[self.level - 1]) && n < 60 {
                let len = self.track.len();
                let ci_seg = (car.pos / SEG_LEN) as usize % len;
                if let Some((st, ford)) = rally_splash(ci_seg, len, car.lane) {
                    draw_splash(x, by, dw, st, ford, alpha);
                }
            }

            // fanalini accesi di notte o sul bagnato
            let glow_a = env.lights * alpha;
            if glow_a > 0.05 && f < 0.80 {
                let (la, lb, lyf) = match VARIANTS[car.kind].0 {
                    VClass::Van => (27.0f32, 133.0f32, 0.70f32),
                    VClass::Truck => (22.0, 138.0, 0.68),
                    _ => (36.0, 124.0, 57.0 / 96.0),
                };
                let ly = by - dh + dh * lyf;
                for &lx_ in [la, lb].iter() {
                    let lx = x - dw * 0.5 + dw * (lx_ / 160.0);
                    draw_texture_ex(
                        &a.tex,
                        lx - dw * 0.21,
                        ly - dw * 0.11,
                        Color::new(1.0, 0.12, 0.08, 0.42 * glow_a),
                        DrawTextureParams { dest_size: Some(vec2(dw * 0.42, dw * 0.22)), source: Some(a.glow), ..Default::default() },
                    );
                }
            }
            // clacson: onde discrete accanto all'auto
            if car.honk_t > 0.0 {
                let fs = (dw * 0.35).clamp(14.0, 44.0);
                draw_text(")))", x + dw * 0.52, by - dh * 1.02, fs, Color::new(1.0, 0.85, 0.2, car.honk_t.min(1.0)));
            }
        }
    }

    // -----------------------------------------------------------------
    fn draw_weather_fx(&self, w: f32, h: f32, pct: f32) {
        let env = &self.env;
        let fx = &self.fx;
        let gust = self.gust;
        let sc = w / 800.0;

        // Gola delle vette: piovigginata leggera davanti a montagne e sentiero (stessa onda dell'arcobaleno)
        if is_high_peaks_level(&LEVELS[self.level - 1]) {
            let drz = sstep(0.30, 0.80, (self.time * 0.12).sin() * 0.5 + 0.5) * (1.0 - self.tun_t);
            if drz > 0.02 {
                let col = Color::new(0.90, 0.94, 1.0, 0.55 * drz);
                for k in 0..100 {
                    let kf = k as f32;
                    let x0 = ((kf * 0.6180339).fract()) * (w + 60.0);
                    let sp = 0.55 + ((kf * 0.37).fract()) * 0.45;
                    let ph = (self.time * sp * 0.9 + kf * 0.173).fract();
                    let (x, y) = (x0 - ph * 40.0, ph * h);
                    draw_line(x, y, x - 4.0 * sc, y + 18.0 * sc, 1.5, col);
                }
            }
        }

        // --- gruppo senza texture: strisce di pioggia, grandine, polvere, foglie ---
        if env.rain > 0.02 {
            let cnt = (env.rain * RAIN_DROPS as f32) as usize;
            let col = Color::new(0.78, 0.84, 0.95, 0.35);
            let slant = 3.0 + 10.0 * pct + gust * 22.0;
            for d in self.rain.iter().take(cnt) {
                let px = d.x * w;
                let py = d.y * h;
                draw_line(px, py, px - slant, py + d.len * h, 1.0, col);
            }
        }
        if env.hail > 0.02 {
            let cnt = (env.hail * HAIL_COUNT as f32) as usize;
            let col = Color::new(0.95, 0.98, 1.0, 0.85);
            for p in self.hail.iter().take(cnt) {
                if p.t < 0.0 {
                    let px = p.x * w;
                    let py = p.y * h;
                    draw_line(px, py, px - 4.0 - gust * 10.0, py + p.len * h * 1.4, 2.0, col);
                }
            }
        }
        let lw = ((env.wind - 0.4) / 0.6).clamp(0.0, 1.0);
        if lw > 0.01 {
            let cnt = (lw * LEAF_COUNT as f32) as usize;
            let dir = if gust >= 0.0 { 1.0f32 } else { -1.0 };
            for (i, lf) in self.leaves.iter().take(cnt).enumerate() {
                let px = lf.x * w;
                let py = lf.y * h;
                if lf.kind == 0 {
                    // foglia: rombo allungato orientato lungo la traiettoria, con
                    // svolazzo (si "gira" di taglio mentre ruota)
                    let ang = (lf.vy * h).atan2(lf.vx * w + 0.0001) + 0.6 * (lf.rot.to_radians() * 0.5).sin();
                    let (ca, sa) = (ang.cos(), ang.sin());
                    let flutter = 0.30 + 0.70 * lf.rot.to_radians().cos().abs();
                    let half_l = lf.size * 2.4 * sc;
                    let half_w = lf.size * 1.1 * sc * flutter;
                    let tip = vec2(px + ca * half_l, py + sa * half_l);
                    let tail = vec2(px - ca * half_l * 0.9, py - sa * half_l * 0.9);
                    let s1 = vec2(px - sa * half_w, py + ca * half_w);
                    let s2 = vec2(px + sa * half_w, py - ca * half_w);
                    let base = match i % 4 {
                        0 => Color::new(0.55, 0.38, 0.16, 0.92),
                        1 => Color::new(0.42, 0.40, 0.17, 0.92),
                        2 => Color::new(0.64, 0.42, 0.14, 0.92),
                        _ => Color::new(0.36, 0.30, 0.14, 0.92),
                    };
                    let dark = Color::new(base.r * 0.78, base.g * 0.78, base.b * 0.78, base.a);
                    draw_triangle(tip, s1, s2, base);
                    draw_triangle(tail, s1, s2, dark);
                    draw_line(tail.x, tail.y, tip.x, tip.y, 1.0, Color::new(base.r * 0.55, base.g * 0.55, base.b * 0.55, 0.8));
                } else {
                    // raffica: striscia affusolata inclinata nel verso del vento
                    let len = ((gust.abs() * 90.0 * (lf.size / 4.0)) + 14.0) * sc;
                    let tail = vec2(px - dir * len, py - len * 0.07);
                    let mid = vec2(px - dir * len * 0.45, py - len * 0.03);
                    let a = 0.16 * lw;
                    draw_line(tail.x, tail.y, mid.x, mid.y, 1.0, Color::new(0.86, 0.84, 0.76, a * 0.35));
                    draw_line(mid.x, mid.y, px, py, 1.6, Color::new(0.9, 0.88, 0.8, a));
                }
            }
        }

        // --- gruppo con texture: rimbalzi di grandine, fiocchi di neve ---
        if env.hail > 0.02 {
            let cnt = (env.hail * HAIL_COUNT as f32) as usize;
            for p in self.hail.iter().take(cnt) {
                let px = p.x * w;
                if p.t < 0.0 {
                    dot(fx, px, p.y * h + p.len * h * 1.4, 2.2 * sc, Color::new(1.0, 1.0, 1.0, 0.9));
                } else {
                    let t = p.t;
                    let height = 4.0 * t * (1.0 - t) * 26.0 * sc;
                    dot(fx, px, p.gy * h - height, 2.4 * sc * (1.0 - 0.4 * t), Color::new(0.95, 0.98, 1.0, 0.8 * (1.0 - t)));
                }
            }
        }
        if env.snowfall > 0.02 && !is_snowy_peaks_level(&LEVELS[self.level - 1]) {
            let cnt = (env.snowfall * SNOW_COUNT as f32) as usize;
            for p in self.snow.iter().take(cnt) {
                let a = 0.5 + 0.12 * p.len;
                dot(fx, p.x * w, p.y * h, p.len * sc, Color::new(1.0, 1.0, 1.0, a.min(0.9)));
            }
        }
    }

    // -----------------------------------------------------------------
    fn draw_car(&self, w: f32, h: f32, pct: f32) {
        let env = &self.env;
        let a = &self.atlas;
        let (cx, by0, cw, ch) = Game::car_geom(w, h);
        let t = get_time() as f32;
        let offroad = self.player_x.abs() > 1.0 && self.speed > 500.0;
        if is_valley_level(&LEVELS[self.level - 1]) && self.speed > 500.0 {
            for k in 0..6 {
                let ph = (t * 1.9 + k as f32 / 6.0).fract();
                let side = if k % 2 == 0 { -1.0 } else { 1.0 };
                let x = cx + side * cw * (0.34 + 0.22 * ph);
                draw_circle(x, by0 + ch * 0.05 * ph, cw * (0.05 + 0.10 * ph), Color::new(0.82, 0.73, 0.56, 0.40 * (1.0 - ph) * pct));
            }
        }
        let jolt = (t * 45.0).sin() * (if offroad { 3.0 } else { 0.5 * pct }) + (t * 60.0).sin() * self.shake * 10.0;
        let by = by0 + jolt;

        let lamp_idx = if self.braking {
            2
        } else if env.lights > 0.25 {
            1
        } else {
            0
        };
        let lamp = [0.0f32, 0.5, 1.0][lamp_idx];

        // ombra sotto l'auto
        draw_texture_ex(
            &a.tex,
            cx - cw * 0.62,
            by - ch * 0.10,
            Color::new(0.0, 0.0, 0.0, 0.7),
            DrawTextureParams { dest_size: Some(vec2(cw * 1.24, ch * 0.26)), source: Some(a.shadow), ..Default::default() },
        );

        // riflessi rossi dei fanali sull'asfalto bagnato
        let wet = env.rain.max(env.hail * 0.8);
        if wet > 0.05 && lamp > 0.0 {
            let streak_top = by - ch * 0.12;
            let streak_h = (h - streak_top) * 1.05;
            for &sx in [-0.22f32, 0.22f32].iter() {
                let rx = cx + sx * cw;
                draw_texture_ex(
                    &a.tex,
                    rx - cw * 0.09,
                    streak_top,
                    Color::new(1.0, 0.12, 0.08, (0.45 * wet * lamp).min(0.6)),
                    DrawTextureParams { dest_size: Some(vec2(cw * 0.18, streak_h)), source: Some(a.glow), ..Default::default() },
                );
            }
            draw_texture_ex(
                &a.tex,
                cx - cw * 0.55,
                by - ch * 0.20,
                Color::new(1.0, 0.10, 0.08, 0.22 * wet * lamp),
                DrawTextureParams { dest_size: Some(vec2(cw * 1.1, ch * 0.7)), source: Some(a.glow), ..Default::default() },
            );
        }

        // inclinazione della carrozzeria in curva + luce ambiente
        let rot = (self.lat_v * 0.018).clamp(-0.05, 0.05) + self.yaw;
        let k = 0.55 + 0.45 * env.light;
        let wcol = Color::new(k * env.amb.r * 0.92, k * env.amb.g * 0.92, k * env.amb.b * 0.92, 1.0);
        let wf = ((self.wheel_phase * 8.0) as usize).min(7);
        let rear_src = Rect::new(wf as f32 * 64.0, 0.0, 64.0, 64.0);
        let front_src = Rect::new(wf as f32 * 64.0, 64.0, 64.0, 64.0);
        let sv = (self.steer_vis.abs() * (0.35 + 0.65 * pct)).clamp(0.0, 1.0);
        // le ruote seguono la rotazione dell'auto in sbandata (stesso perno)
        let (ysn, ycs) = (self.yaw.sin(), self.yaw.cos());
        let rotc = |px: f32, py: f32| -> (f32, f32) {
            let (dx, dy) = (px - cx, py - by);
            (cx + dx * ycs - dy * ysn, by + dx * ysn + dy * ycs)
        };

        // Ruote anteriori: piu' lontane, quindi il punto di contatto e' piu' in
        // alto e il pneumatico resta quasi tutto dietro la lamiera. Lo sterzo
        // non le fa scivolare verso l'esterno: nessun salto laterale.
        if sv > 0.06 {
            let fa = ((sv - 0.06) / 0.30).clamp(0.0, 1.0);
            let fw = cw * 0.105;
            let fh = ch * 0.215;
            let fby = by - ch * 0.085;
            for &side in [-1.0f32, 1.0f32].iter() {
                let wx = cx + side * cw * 0.292;
                let (rx, ry) = rotc(wx, fby - fh * 0.5);
                draw_texture_ex(
                    &self.wheel_tex,
                    rx - fw * 0.5,
                    ry - fh * 0.5,
                    Color::new(wcol.r * 0.70, wcol.g * 0.70, wcol.b * 0.70, fa),
                    DrawTextureParams {
                        dest_size: Some(vec2(fw, fh)),
                        source: Some(front_src),
                        rotation: self.yaw,
                        ..Default::default()
                    },
                );
            }
        }

        // Ruote posteriori: disegnate prima della lamiera, cosi' il passaruota
        // le copre sopra e resta visibile solo il contatto con l'asfalto.
        let rw = cw * 0.195;
        let rh = ch * 0.34;
        let rby = by - ch * 0.003;
        for &side in [-1.0f32, 1.0f32].iter() {
            let wx = cx + side * cw * 0.352;
            let (rx, ry) = rotc(wx, rby - rh * 0.5);
            draw_texture_ex(
                &self.wheel_tex,
                rx - rw * 0.5,
                ry - rh * 0.5,
                wcol,
                DrawTextureParams {
                    dest_size: Some(vec2(rw, rh)),
                    source: Some(rear_src),
                    rotation: self.yaw,
                    ..Default::default()
                },
            );
        }

        // carrozzeria (inclinata leggermente in curva) sopra le ruote
        draw_texture_ex(
            &self.car_tex[lamp_idx],
            cx - cw * 0.5,
            by - ch,
            Color::new(k * env.amb.r, k * env.amb.g, k * env.amb.b, 1.0),
            DrawTextureParams {
                dest_size: Some(vec2(cw, ch)),
                rotation: rot,
                pivot: Some(vec2(cx, by)),
                ..Default::default()
            },
        );

        // alone dei fanalini
        if lamp > 0.0 {
            let ga = if self.braking { 0.55 } else { 0.28 };
            let ly = by - ch + ch * (57.0 / 96.0);
            for &fx_ in [36.0f32, 124.0f32].iter() {
                let lx = cx - cw * 0.5 + cw * (fx_ / 160.0);
                draw_texture_ex(
                    &a.tex,
                    lx - cw * 0.21,
                    ly - cw * 0.11,
                    Color::new(1.0, 0.15, 0.10, ga),
                    DrawTextureParams { dest_size: Some(vec2(cw * 0.42, cw * 0.22)), source: Some(a.glow), ..Default::default() },
                );
            }
        }

        // spruzzi d'acqua / neve dalle ruote
        let snow_mix = env.snow_cover;
        for s in &self.spray {
            if s.life > 0.0 {
                let f = (s.life / s.max_life).clamp(0.0, 1.0);
                let col = Color::new(lerp(0.85, 0.97, snow_mix), lerp(0.9, 0.98, snow_mix), lerp(0.98, 1.0, snow_mix), f * 0.45);
                dot(&self.fx, s.x, s.y, s.size * (1.4 - 0.4 * f), col);
            }
        }
        // polvere/detriti fuori strada e fumo del motore
        for d in &self.debris {
            if d.life > 0.0 {
                let f = (d.life / d.max_life).clamp(0.0, 1.0);
                dot(&self.fx, d.x, d.y, d.size * (1.7 - 0.7 * f), Color::new(d.col[0], d.col[1], d.col[2], f * 0.55));
            }
        }
        if is_rally_level(&LEVELS[self.level - 1]) && self.speed > 500.0 {
            let len = self.track.len();
            let pz = (self.position + self.player_z) % self.track_len;
            if let Some((st, ford)) = rally_splash((pz / SEG_LEN) as usize % len, len, self.player_x) {
                draw_splash(cx, by, cw, st, ford, 1.0);
            }
        }
    }

    // -----------------------------------------------------------------
    fn draw_mirror(&self, w: f32, _h: f32) {
        let mw = (w * 0.30).clamp(190.0, 340.0);
        let mh = mw * 0.26;
        let mx = (w - mw) * 0.5;
        let my = 8.0;
        let cx = mx + mw * 0.5;

        // cornice e vetro
        draw_rectangle(mx - 3.0, my - 3.0, mw + 6.0, mh + 6.0, Color::new(0.04, 0.04, 0.05, 0.90));
        let sky = mix(self.env.sky_mid, self.env.fog, 0.35);
        draw_rectangle(mx, my, mw, mh * 0.34, sky);
        draw_rectangle(mx, my + mh * 0.34, mw, mh * 0.66, Color::new(0.22, 0.23, 0.25, 1.0));
        quad(
            (cx - mw * 0.045, my + mh * 0.34),
            (cx + mw * 0.045, my + mh * 0.34),
            (cx + mw * 0.42, my + mh * 0.99),
            (cx - mw * 0.42, my + mh * 0.99),
            Color::new(0.17, 0.17, 0.19, 1.0),
        );
        for &s in [-1.0f32, 1.0f32].iter() {
            draw_line(
                cx + s * mw * 0.045,
                my + mh * 0.35,
                cx + s * mw * 0.40,
                my + mh * 0.99,
                1.0,
                Color::new(0.72, 0.72, 0.68, 0.32),
            );
        }

        let player_front = (self.position + self.player_z) % self.track_len;
        let mut warn = false;
        let mut honk_any = false;

        // auto dietro ordinate dalla piu' lontana alla piu' vicina: nessuna
        // sovrapposizione sbagliata nello specchietto
        let mut order = [(0.0f32, 0usize); TRAFFIC_MAX];
        let mut count = 0;
        for (i, car) in self.traffic.iter().enumerate() {
            if count >= TRAFFIC_MAX {
                break;
            }
            let gap = signed_gap(car.pos, player_front, self.track_len);
            if gap >= -220.0 {
                continue;
            }
            let d = -gap;
            if d > 7200.0 {
                continue;
            }
            order[count] = (d, i);
            count += 1;
        }
        order[..count].sort_by(|p, q| q.0.partial_cmp(&p.0).unwrap_or(std::cmp::Ordering::Equal));

        for &(d, ci) in order[..count].iter() {
            let car = &self.traffic[ci];
            let t = (d / 7200.0).clamp(0.0, 1.0);
            let sc = lerp(1.0, 0.14, t);
            let spec = vspec(VARIANTS[car.kind].0);
            let cw = mw * 0.19 * sc * spec.w;
            let ch = mw * 0.19 * sc * 0.6 * spec.h;
            let spread = mw * (0.20 + 0.18 * (1.0 - t));
            let xx = cx + car.lane * spread;
            let by = my + mh * (0.42 + 0.55 * (1.0 - t));
            let fade = (1.0 - t * 0.55).clamp(0.0, 1.0);

            if car.speed > self.speed && d < 4200.0 {
                warn = true;
            }
            if car.honk_t > 0.0 {
                honk_any = true;
                let fs = (cw * 0.55).clamp(11.0, 26.0);
                draw_text(")))", xx + cw * 0.55, by - ch * 0.9, fs, Color::new(1.0, 0.85, 0.2, car.honk_t.min(1.0)));
            }

            // ombra e ruote sono gia' nella sagoma frontale; aggiungiamo
            // l'ombra a terra e i fari accesi
            draw_texture_ex(
                &self.atlas.tex,
                xx - cw * 0.58,
                by - ch * 0.06,
                Color::new(0.0, 0.0, 0.0, 0.55 * fade),
                DrawTextureParams {
                    dest_size: Some(vec2(cw * 1.16, ch * 0.24)),
                    source: Some(self.atlas.shadow),
                    ..Default::default()
                },
            );
            let tint = Color::new(0.92, 0.92, 0.92, fade);
            draw_texture_ex(
                &self.traffic_front[car.kind],
                xx - cw * 0.5,
                by - ch,
                tint,
                DrawTextureParams { dest_size: Some(vec2(cw, ch)), ..Default::default() },
            );
            if ci == 0 && cw > 5.0 {
                police_lights(xx, by - ch * 0.98, cw, fade, self.time);
            }
            let la = (0.45 + 0.55 * (1.0 - t)) * fade;
            for &side in [-1.0f32, 1.0f32].iter() {
                let lx = xx + side * cw * 0.31;
                let ly = by - ch * 0.46;
                draw_texture_ex(
                    &self.atlas.tex,
                    lx - cw * 0.20,
                    ly - cw * 0.12,
                    Color::new(1.0, 0.97, 0.82, 0.75 * la),
                    DrawTextureParams { dest_size: Some(vec2(cw * 0.40, cw * 0.24)), source: Some(self.atlas.glow), ..Default::default() },
                );
            }

            // freccia lampeggiante di chi sta per sorpassare
            if car.indicator > 0.05 && car.behind && d < 3800.0 {
                let blink = (self.time * 9.0).sin() > -0.2;
                if blink {
                    let side = if car.lane >= 0.0 { 1.0 } else { -1.0 };
                    let ax = cx + side * mw * 0.46;
                    let ay = my + mh * 0.56;
                    draw_triangle(
                        vec2(ax, ay),
                        vec2(ax - side * 8.0, ay - 5.0),
                        vec2(ax - side * 8.0, ay + 5.0),
                        Color::new(1.0, 0.72, 0.15, 0.90),
                    );
                }
            }
        }

        draw_rectangle_lines(mx, my, mw, mh, 2.0, Color::new(0.72, 0.76, 0.80, 0.85));

        if honk_any {
            draw_rectangle_lines(mx - 3.0, my - 3.0, mw + 6.0, mh + 6.0, 3.0, Color::new(1.0, 0.82, 0.2, 0.9));
        }
        if warn {
            let a = 0.55 + 0.45 * ((self.time * 6.0).sin() * 0.5 + 0.5);
            let txt = "AUTO DIETRO";
            let fs = 15.0;
            let dim = measure_text(txt, None, fs as u16, 1.0);
            text_shadow(txt, cx - dim.width * 0.5, my + mh + 18.0, fs, Color::new(1.0, 0.76, 0.25, a));
        }
    }

    // -----------------------------------------------------------------
    fn draw_gauge(&self, w: f32, h: f32) {
        let r = (h * 0.18).max(60.0);
        let cx = w - r * 1.12;
        let cy = h - 10.0;

        draw_circle(cx, cy, r * 1.10, Color::new(0.0, 0.0, 0.0, 0.50));
        draw_circle_lines(cx, cy, r * 1.10, 2.0, Color::new(0.8, 0.8, 0.85, 0.8));

        let segs = 26;
        for i in 0..segs {
            let t0 = i as f32 / segs as f32;
            let ang = PI * (1.0 - (t0 + 0.5 / segs as f32));
            let (c, s) = (ang.cos(), ang.sin());
            let col_on = if t0 < 0.62 {
                rgb(40, 200, 80)
            } else if t0 < 0.82 {
                rgb(230, 190, 40)
            } else {
                rgb(220, 50, 40)
            };
            let on = t0 < self.rpm;
            let col = if on { col_on } else { Color::new(col_on.r * 0.18, col_on.g * 0.18, col_on.b * 0.18, 1.0) };
            draw_line(cx + c * r * 0.72, cy - s * r * 0.72, cx + c * r * 0.96, cy - s * r * 0.96, r * 0.075, col);
        }
        for k in 0..=8 {
            let ang = PI * (1.0 - k as f32 / 8.0);
            let tx = cx + ang.cos() * r * 0.56 - 4.0;
            let ty = cy - ang.sin() * r * 0.56 + 5.0;
            draw_text(&k.to_string(), tx, ty, 16.0, Color::new(0.85, 0.85, 0.9, 0.9));
        }
        let an = PI * (1.0 - self.rpm);
        draw_line(cx, cy, cx + an.cos() * r * 0.86, cy - an.sin() * r * 0.86, 3.0, rgb(255, 240, 240));
        draw_circle(cx, cy, r * 0.07, rgb(200, 200, 205));

        let kmh = (self.speed / MAX_SPEED * 280.0).round() as i32;
        let txt = format!("{}", kmh);
        let fs = r * 0.62;
        let d = measure_text(&txt, None, fs as u16, 1.0);
        draw_rectangle(cx - d.width * 0.5 - 6.0, cy - r * 0.86, d.width + 12.0, r * 0.72, Color::new(0.0, 0.0, 0.0, 0.55));
        text_shadow(&txt, cx - d.width * 0.5, cy - r * 0.22, fs, WHITE);
        let unit = "KM/H";
        let du = measure_text(unit, None, 18, 1.0);
        text_shadow(unit, cx - du.width * 0.5, cy - r * 0.06, 18.0, rgb(180, 220, 255));
        draw_rectangle(cx - r * 0.88, cy - r * 0.38, r * 0.42, r * 0.34, Color::new(0.0, 0.0, 0.0, 0.65));
        text_shadow(&format!("G{}", self.gear), cx - r * 0.80, cy - r * 0.10, r * 0.28, rgb(255, 206, 56));
    }
}

// =====================================================================
fn window_conf() -> Conf {
    Conf {
        window_title: "XJ RACER".to_string(),
        window_width: 800,
        window_height: 450,
        window_resizable: true,
        ..Default::default()
    }
}

#[macroquad::main(window_conf)]
async fn main() {
    let audio = AudioBank::load().await;
    let mut game = Game::new(audio);
    loop {
        let dt = get_frame_time().min(0.05);
        // Esc non chiude piu' la partita: apre il menu (e dal menu riprende)
        if is_key_pressed(KeyCode::Escape) {
            game.on_escape();
        }
        if game.mode == Mode::Menu {
            game.update_menu();
            game.audio.set_engine(0.0, dt);
        } else {
            game.update(dt);
        }
        game.render();
        if game.quit {
            break;
        }
        next_frame().await;
    }
}

// =====================================================================
// Test
// =====================================================================
#[cfg(test)]
mod tests {
    use super::*;

    fn px(c: &Canvas, x: usize, y: usize) -> [f32; 4] {
        let i = (y * c.w + x) * 4;
        [c.px[i] as f32, c.px[i + 1] as f32, c.px[i + 2] as f32, c.px[i + 3] as f32]
    }

    fn lum(p: [f32; 4]) -> f32 {
        (p[0] + p[1] + p[2]) / 3.0
    }

    fn mountains() -> Vec<(u8, Canvas)> {
        vec![
            (0, gen_mountain(100, 0.58, 0.62, 0.30, 0)),
            (1, gen_mountain(1100, 0.58, 5.0, 0.30, 1)),
            (2, gen_mountain(2100, 0.58, 5.0, 0.30, 2)),
            (3, gen_mountain(3100, 0.58, 5.0, 0.30, 3)),
        ]
    }

    #[test]
    fn mountain_tiles_horizontally() {
        for (style, c) in mountains() {
            let mut seam = 0.0f32;
            let mut inner = 0.0f32;
            let mut n = 0.0f32;
            for y in 0..c.h {
                let (a, b) = (px(&c, c.w - 1, y), px(&c, 0, y));
                if a[3] > 250.0 && b[3] > 250.0 {
                    seam += (lum(a) - lum(b)).abs();
                    let (p, q) = (px(&c, 511, y), px(&c, 512, y));
                    inner += (lum(p) - lum(q)).abs();
                    n += 1.0;
                }
            }
            if n > 0.0 {
                // la giunzione non deve essere piu' evidente di un normale passo interno
                assert!(seam / n <= inner / n + 6.0, "stile {} giunzione {} interno {}", style, seam / n, inner / n);
            }
            // anche l'alfa del profilo deve combaciare ai bordi
            let ca = (0..c.h).map(|y| (px(&c, 0, y)[3] - px(&c, c.w - 1, y)[3]).abs()).fold(0.0f32, f32::max);
            assert!(ca <= 140.0, "stile {} alfa bordo {}", style, ca);
        }
    }

    /// Una texture "a strisce verticali" ha variazione verticale molto minore di
    /// quella orizzontale: qui pretendiamo che i versanti varino anche lungo Y.
    #[test]
    fn mountain_has_no_vertical_streaks() {
        for (style, c) in mountains() {
            let (mut v, mut hz, mut n) = (0.0f32, 0.0f32, 0.0f32);
            for y in 40..100 {
                for x in 0..c.w - 1 {
                    let (p, r, d) = (px(&c, x, y), px(&c, x + 1, y), px(&c, x, y + 1));
                    if p[3] > 250.0 && r[3] > 250.0 && d[3] > 250.0 {
                        hz += (lum(p) - lum(r)).abs();
                        v += (lum(p) - lum(d)).abs();
                        n += 1.0;
                    }
                }
            }
            assert!(n > 1000.0, "stile {}: troppi pochi pixel pieni", style);
            let ratio = v / hz.max(0.0001);
            println!("stile {} v/h = {:.2}", style, ratio);
            assert!(ratio > 0.45, "stile {}: strisce verticali (v/h = {})", style, ratio);
        }
    }

    #[test]
    fn dump_mountains_ppm() {
        if let Ok(dir) = std::env::var("XJ_DUMP") {
            for (style, c) in mountains() {
                let mut out = format!("P6\n{} {}\n255\n", c.w, c.h).into_bytes();
                for y in 0..c.h {
                    for x in 0..c.w {
                        let p = px(&c, x, y);
                        let a = p[3] / 255.0;
                        for k in 0..3 {
                            out.push((p[k] * a + 150.0 * (1.0 - a)) as u8);
                        }
                    }
                }
                std::fs::write(format!("{}/m{}.ppm", dir, style), out).unwrap();
            }
            let (b, wn) = gen_skyline(77);
            let mut out = format!("P6\n{} {}\n255\n", b.w, b.h).into_bytes();
            for y in 0..b.h {
                for x in 0..b.w {
                    let (p, q) = (px(&b, x, y), px(&wn, x, y));
                    let a = p[3] / 255.0;
                    let mut v = [p[0] * a + 40.0 * (1.0 - a), p[1] * a + 40.0 * (1.0 - a), p[2] * a + 60.0 * (1.0 - a)];
                    let qa = q[3] / 255.0;
                    for k in 0..3 {
                        v[k] = v[k] * (1.0 - qa) + q[k] * qa;
                    }
                    out.extend_from_slice(&[v[0] as u8, v[1] as u8, v[2] as u8]);
                }
            }
            std::fs::write(format!("{}/sky.ppm", dir), out).unwrap();
        }
    }

    #[test]
    fn skyline_tiles() {
        let (b, w) = gen_skyline(77);
        assert_eq!((b.w, b.h), (w.w, w.h));
        // l'ultima e la prima colonna sono edifici pieni (nessun buco alla giunzione)
        assert!(px(&b, 0, 127)[3] > 250.0 && px(&b, b.w - 1, 127)[3] > 250.0);
    }

    #[test]
    fn levels_table_is_consistent() {
        assert_eq!(LEVELS.len(), LEVEL_COUNT);
        let mut names = std::collections::HashSet::new();
        let mut prev_cap = 0;
        for n in 1..=LEVEL_COUNT {
            let lv = level_info(n);
            assert!(names.insert(lv.data.name), "nome duplicato {}", lv.data.name);
            assert!(lv.data.weather < 9 && lv.data.mount < 3);
            assert!(lv.traffic_cap >= prev_cap && lv.traffic_cap <= TRAFFIC_MAX);
            prev_cap = lv.traffic_cap;
            assert!(lv.grip_mul > 0.4 && lv.grip_mul <= 1.0);
            assert!(lv.laps >= 0.9 && lv.laps <= 1.8 + 1e-3);
        }
        assert_eq!(level_info(0).n, 1);
        assert_eq!(level_info(99).n, LEVEL_COUNT);
    }

    #[test]
    fn level_palette_blends_into_valid_env() {
        for n in 1..=LEVEL_COUNT {
            let lv = level_info(n);
            for wi in 0..9u8 {
                let mut env = weather_from_idx(wi).env();
                apply_level(&mut env, &lv);
                for c in [env.sky_top, env.sky_mid, env.fog, env.grass_a, env.road_a, env.hill_far, env.hill_near] {
                    assert!(c.r.is_finite() && c.g.is_finite() && c.b.is_finite());
                    assert!(c.r >= 0.0 && c.r <= 1.3 && c.g >= 0.0 && c.g <= 1.3 && c.b >= 0.0 && c.b <= 1.3);
                }
                assert!(env.grip > 0.1 && env.grip <= 1.0);
            }
        }
    }

    #[test]
    fn every_level_builds_a_closed_track() {
        let base = build_track(&level_info(1)).len();
        for n in 1..=LEVEL_COUNT {
            let t = build_track(&level_info(n));
            assert_eq!(t.len(), base);
            assert!(t.last().unwrap().y2.abs() < 1e-3, "livello {} non chiude", n);
            assert!(t.iter().all(|s| s.curve.is_finite() && s.y1.is_finite() && s.y2.is_finite()));
            let maxc = t.iter().map(|s| s.curve.abs()).fold(0.0f32, f32::max);
            assert!(maxc < 10.0, "curva eccessiva {}", maxc);
        }
        // i livelli alti sono piu' impegnativi di quelli bassi
        let c1 = build_track(&level_info(1)).iter().map(|s| s.curve.abs()).fold(0.0f32, f32::max);
        let c30 = build_track(&level_info(LEVEL_COUNT)).iter().map(|s| s.curve.abs()).fold(0.0f32, f32::max);
        assert!(c30 > c1);
    }

    fn car(z: f32, x: f32, vz: f32, vx: f32) -> Body {
        Body { z, x, vz, vx, mass: 1.0, damp: 0.05, xmin: -0.85, xmax: 0.85, w: CAR_W, len: CAR_LEN }
    }

    fn overlaps(a: &Body, b: &Body) -> bool {
        (b.x - a.x).abs() < CAR_W && (b.z - a.z).abs() < CAR_LEN
    }

    #[test]
    fn rear_end_separates_and_exchanges_speed() {
        let mut a = car(0.0, 0.0, 9000.0, 0.0); // dietro e veloce
        let mut b = car(150.0, 0.02, 4000.0, 0.0);
        let (pa, pb) = (a.vz * 1.0 + b.vz, 0.0);
        let _ = pb;
        let imp = resolve_collision(&mut a, &mut b).expect("deve urtare");
        assert!(!imp.lateral && imp.nz > 0.0 && imp.strength > 0.3);
        assert!(!overlaps(&a, &b), "ancora sovrapposte");
        assert!(a.vz < 9000.0 && b.vz > 4000.0, "scambio di velocita'");
        assert!(a.vz <= b.vz + 1.0, "chi segue non deve restare piu' veloce");
        assert!(a.vz + b.vz <= pa + 1.0, "l'energia non deve aumentare");
        // un secondo passaggio non spinge ancora: niente incollamenti
        let (va, vb) = (a.vz, b.vz);
        assert!(resolve_collision(&mut a, &mut b).is_none());
        assert_eq!((va, vb), (a.vz, b.vz));
    }

    #[test]
    fn side_swipe_pushes_apart_and_scrapes() {
        let mut a = car(0.0, -0.1, 8000.0, 0.4);
        let mut b = car(20.0, 0.12, 6000.0, -0.3);
        let imp = resolve_collision(&mut a, &mut b).expect("deve urtare");
        assert!(imp.lateral);
        assert!(!overlaps(&a, &b));
        assert!(a.x < b.x);
        assert!(a.vx < 0.0 && b.vx > 0.0, "rimbalzo laterale verso l'esterno");
        assert!(a.vz < 8000.0 && b.vz > 6000.0, "lo sfregamento avvicina le velocita'");
    }

    #[test]
    fn same_lane_same_spot_does_not_stick() {
        let mut a = car(0.0, 0.3, 5000.0, 0.0);
        let mut b = car(0.0, 0.3, 5000.0, 0.0);
        assert!(resolve_collision(&mut a, &mut b).is_some());
        assert!(!overlaps(&a, &b));
        assert!(a.z.is_finite() && b.z.is_finite() && a.x.is_finite() && b.x.is_finite());
    }

    #[test]
    fn wall_clamp_gives_remaining_push_to_the_other_car() {
        let mut a = car(0.0, 0.85, 6000.0, 0.0);
        let mut b = car(10.0, 0.85, 6000.0, 0.0);
        a.xmax = 0.85;
        resolve_collision(&mut a, &mut b);
        assert!(a.x <= 0.85 + 1e-6 && b.x <= 0.85 + 1e-6);
        assert!(!overlaps(&a, &b));
    }

    #[test]
    fn fast_frames_do_not_tunnel() {
        // a 10 fps (dt = 0.1 s) auto da 12000 vs 3000 si attraversano in un frame
        let (va, vb, dt) = (12000.0f32, 3000.0f32, 0.1f32);
        let dz_before = 400.0; // b davanti ad a, ancora fuori contatto
        let dz_after = dz_before + (vb - va) * dt; // = -500: a ha superato b
        let eff = contact_dz(dz_after, 0.0, va, vb, dt, CAR_W, CAR_LEN).expect("attraversamento rilevato");
        assert!(eff > 0.0 && eff < CAR_LEN, "ricostruito il lato di provenienza");
        assert!(contact_dz(dz_after, 0.9, va, vb, dt, CAR_W, CAR_LEN).is_none(), "corsie lontane: nessun urto");
        assert!(contact_dz(5000.0, 0.0, va, vb, dt, CAR_W, CAR_LEN).is_none());
    }

    #[test]
    fn heavy_player_hit_loses_proportional_speed() {
        let player = |vz: f32| Body { z: 0.0, x: 0.0, vz, vx: 0.0, mass: 1.25, damp: 0.16, xmin: -2.8, xmax: 2.8, w: CAR_W, len: CAR_LEN };
        let loss = |closing: f32| {
            let mut a = player(10000.0);
            let mut b = car(100.0, 0.0, 10000.0 - closing, 0.0);
            resolve_collision(&mut a, &mut b);
            10000.0 - a.vz
        };
        assert!(loss(5000.0) > loss(1500.0) && loss(1500.0) > 0.0);
        assert!(loss(5000.0) < 10000.0, "non azzera mai la velocita' da solo");
    }

    /// Stress: molte auto casuali, mille passi. Niente NaN, niente velocita'
    /// fuori scala, e dopo ogni risoluzione nessuna sovrapposizione residua.
    #[test]
    fn stress_random_traffic_never_sticks() {
        let mut seed = 12345u32;
        let mut cars: Vec<Body> = (0..9)
            .map(|i| car(i as f32 * 90.0, -0.8 + 0.2 * i as f32, 3000.0 + rnd(&mut seed) * 8000.0, 0.0))
            .collect();
        for _ in 0..1000 {
            for c in cars.iter_mut() {
                c.z += c.vz * 0.016;
                c.x = (c.x + c.vx * 0.016).clamp(c.xmin, c.xmax);
                c.vx *= 0.9;
            }
            for i in 0..cars.len() {
                for j in (i + 1)..cars.len() {
                    let (mut a, mut b) = (cars[i], cars[j]);
                    if resolve_collision(&mut a, &mut b).is_some() {
                        cars[i] = a;
                        cars[j] = b;
                    }
                }
            }
            for c in cars.iter() {
                assert!(c.z.is_finite() && c.x.is_finite() && c.vz.is_finite() && c.vx.is_finite());
                assert!(c.vz >= 0.0 && c.vz < MAX_SPEED * 1.6 && c.vx.abs() < 20.0, "vz {} vx {}", c.vz, c.vx);
            }
        }
    }

    // ---------------- sfida a tempo ----------------
    /// Simula un pilota a velocita' costante (frazione di MAX_SPEED): true se arriva al traguardo.
    fn drive_constant(lv: &Level, frac: f32, track_len: f32) -> bool {
        let c = challenge_plan(lv, track_len);
        let mut t = c.start_time;
        for k in 1..=c.n_cp {
            t -= c.interval / (frac * MAX_SPEED);
            if t <= 0.0 {
                return false;
            }
            if k < c.n_cp {
                t += c.cp_bonus;
            }
        }
        true
    }

    #[test]
    fn challenge_has_real_risk_of_losing() {
        let len = build_track(&level_info(1)).len() as f32 * SEG_LEN;
        let (l1, l30) = (level_info(1), level_info(LEVEL_COUNT));
        assert!(drive_constant(&l1, 0.55, len), "il livello 1 deve essere superabile");
        assert!(!drive_constant(&l1, 0.20, len), "andare troppo piano deve far perdere");
        assert!(!drive_constant(&l30, 0.45, len), "l'ultimo livello non si vince piano");
        assert!(!drive_constant(&l30, 0.58, len));
        assert!(drive_constant(&l30, 0.90, len), "ma resta possibile guidando bene");
        // difficolta' crescente: la media richiesta sale con il livello
        let mut prev = 0.0;
        for n in 1..=LEVEL_COUNT {
            let c = challenge_plan(&level_info(n), len);
            assert!(c.v_ref > prev && c.n_cp >= 3 && c.start_time > 5.0 && c.cp_bonus > 0.0);
            prev = c.v_ref;
        }
    }

    #[test]
    fn crashes_cost_time_proportionally() {
        assert!(hit_time_penalty(1.0, 0.0) > hit_time_penalty(0.2, 0.0));
        assert!(hit_time_penalty(0.5, 1.0) > hit_time_penalty(0.5, 0.0));
        assert!(hit_time_penalty(0.0, 0.0) > 0.0);
    }

    #[test]
    fn progression_cannot_be_skipped() {
        // Il salvataggio e' offuscato e con checksum: niente numero in chiaro,
        // e qualsiasi modifica non valida viene scartata in sicurezza.
        for n in 1..=LEVEL_COUNT {
            let tok = save_token(n);
            assert!(!tok.trim().parse::<usize>().is_ok(), "non deve essere un numero in chiaro: {tok}");
            assert_eq!(parse_unlocked(&tok), n);
        }
        // plaintext / valori fuori range / vuoti -> livello 1
        assert_eq!(parse_unlocked("7"), 1);
        assert_eq!(parse_unlocked(" 99 "), 1);
        assert_eq!(parse_unlocked("0"), 1);
        assert_eq!(parse_unlocked("boh"), 1);
        assert_eq!(parse_unlocked(""), 1);
        // token manomesso (payload o checksum alterati) -> livello 1
        let mut bad = save_token(12);
        bad.pop();
        bad.push(if bad.ends_with('0') { '1' } else { '0' });
        assert_eq!(parse_unlocked(&bad), 1);
        let token5 = save_token(5);
        let parts: Vec<&str> = token5.split('.').collect();
        let tampered = format!("{}.ffffffff.{}", parts[0], parts[2]);
        assert_eq!(parse_unlocked(&tampered), 1);

        // senza partita: si puo' solo iniziare dal livello 1 (niente anteprima ne' scelta livello)
        let (a, n) = menu_items(false, 1);
        assert_eq!((a[0], n), (MenuItem::NewGame, 2));
        assert!(!a[..n].contains(&MenuItem::Continue) && !a[..n].contains(&MenuItem::Resume));
        // con progresso salvato: si riprende solo dal livello gia' raggiunto
        let (r, m) = menu_items(false, 7);
        assert_eq!((r[0], m), (MenuItem::Resume, 3));
        let (b, k) = menu_items(true, 30);
        assert_eq!((b[0], k), (MenuItem::Continue, 3));
        assert!(b[..k].contains(&MenuItem::Quit) && b[..k].contains(&MenuItem::NewGame));
    }

    // ---------------- fuori strada, barriere, sbandata ----------------
    #[test]
    fn surfaces_are_sane_and_distinct() {
        for sf in [Surface::Grass, Surface::Sand, Surface::Snow, Surface::Concrete] {
            assert!(sf.grip() > 0.2 && sf.grip() < 1.0);
            assert!(sf.drag() > 0.2 && sf.drag() < 2.0);
            assert!(sf.dust().iter().all(|c| *c >= 0.0 && *c <= 1.0));
        }
        assert!(Surface::Sand.drag() > Surface::Grass.drag());
        assert!(Surface::Concrete.grip() > Surface::Grass.grip());
        let mut seen = std::collections::HashSet::new();
        for n in 1..=LEVEL_COUNT {
            seen.insert(format!("{:?}", surface_of(&level_info(n), 0.0)));
        }
        assert!(seen.len() >= 4, "tutte le superfici compaiono nei livelli: {:?}", seen);
        let at = |name: &str| level_info(LEVELS.iter().position(|l| l.name == name).unwrap() + 1);
        assert_eq!(surface_of(&at("Prime nevi"), 0.0), Surface::Snow);
        assert_eq!(surface_of(&at("Deserto dorato"), 0.0), Surface::Sand);
        assert_eq!(surface_of(&level_info(1), 1.0), Surface::Snow);
    }

    #[test]
    fn barrier_has_no_infinite_push() {
        assert!(barrier_response(0.0, 1.0).is_none());
        assert!(barrier_response(-1.0, 1.0).is_none());
        assert!(barrier_response(0.1, 1.0).is_none());
        let (s1, b1, l1) = barrier_response(0.5, 0.3).unwrap();
        let (s2, b2, l2) = barrier_response(3.0, 1.0).unwrap();
        assert!(s2 > s1 && b2 > b1 && l2 > l1);
        assert!(b2 < 3.0 && l2 < 0.5, "rimbalzo e perdita restano limitati");
    }

    #[test]
    fn spin_goes_away_from_impact_and_grows() {
        assert!(spin_kick(1.0, 0.5) < 0.0 && spin_kick(-1.0, 0.5) > 0.0);
        assert!(spin_kick(1.0, 1.0).abs() > spin_kick(1.0, 0.1).abs());
        // con molla e smorzamento l'oscillazione rientra: niente rotazione infinita
        let (mut yaw, mut yv) = (0.0f32, spin_kick(1.0, 1.0));
        for _ in 0..180 {
            let dt = 1.0 / 60.0;
            yv += (-yaw * 20.0 - yv * 3.2) * dt;
            yaw = (yaw + yv * dt).clamp(-0.55, 0.55);
        }
        assert!(yaw.abs() < 0.05 && yv.abs() < 0.2, "yaw {} yv {}", yaw, yv);
    }

    // ---------------- meteo ----------------
    #[test]
    fn weather_catalog_is_complete_and_balanced() {
        let mut names = std::collections::HashSet::new();
        for i in 0..9u8 {
            let w = weather_from_idx(i);
            assert!(names.insert(w.name()), "duplicato {}", w.name());
            let e = w.env();
            assert!(e.grip > 0.2 && e.grip <= 1.0 && e.light > 0.1);
        }
        assert_eq!(names.len(), 9);
        // lampi solo nel temporale (e un po' nella grandine), non nella pioggia normale
        assert!(Weather::Storm.env().storm > 0.5 && Weather::Hail.env().storm > 0.5);
        assert!(Weather::Rain.env().storm < 0.5 && Weather::Sun.env().storm < 0.5);
        // bagnato = meno aderenza; temporale peggio di pioggia peggio di sole
        let g = |w: Weather| w.env().grip;
        assert!(g(Weather::Storm) < g(Weather::Rain) && g(Weather::Rain) < g(Weather::Sun));
        assert!(Weather::Snow.env().grip < Weather::Rain.env().grip);
        // vento forte e temporale spingono lateralmente, il sole no
        assert!(Weather::Wind.env().wind > 0.6 && Weather::Storm.env().wind > 0.6 && Weather::Sun.env().wind < 0.2);
        // nebbia: visibilita' molto bassa; nuvoloso: piu' cupo del sole ma asciutto
        assert!(Weather::Fog.env().fog_density > 10.0);
        assert!(Weather::Cloudy.env().light < Weather::Sun.env().light && Weather::Cloudy.env().rain == 0.0);
    }

    #[test]
    fn extra_mountain_layer_styles_render() {
        let far = gen_mountain(50, 0.66, 0.50, 0.40, 0);
        let near = gen_mountain(300, 0.50, 5.0, 0.18, 1);
        for c in [&far, &near] {
            let filled = (0..c.w).filter(|&x| px(c, x, 100)[3] > 5.0).count();
            assert!(filled > c.w / 2);
        }
    }

    // ---------------- ponti, gallerie, ostacoli ----------------
    fn runs(segs: &[Seg], feat: u8) -> Vec<usize> {
        let mut out = Vec::new();
        let mut cur = 0;
        for sg in segs {
            if sg.feat == feat {
                cur += 1;
            } else if cur > 0 {
                out.push(cur);
                cur = 0;
            }
        }
        if cur > 0 {
            out.push(cur);
        }
        out
    }

    #[test]
    fn tunnels_and_bridges_vary_across_levels() {
        let (mut short, mut long, mut bridges) = (0, 0, 0);
        for n in 1..=LEVEL_COUNT {
            let lv = level_info(n);
            if is_brooklyn_bridge_level(lv.data) {
                // tutto ponte e "asfalto pulito" per progetto: nessun ostacolo o chiazza
                let t = build_track(&lv);
                assert!(t.iter().all(|s| s.feat == 1 && s.slick.kind == 0 && s.block == 0));
                continue;
            }
            let t = build_track(&lv);
            for r in runs(&t, 2) {
                if r >= 120 {
                    long += 1;
                } else {
                    assert!(r >= 40 && r <= 70, "galleria corta fuori misura: {}", r);
                    short += 1;
                }
            }
            for r in runs(&t, 1) {
                assert!(r >= 60 && r <= 110, "ponte fuori misura: {}", r);
                bridges += 1;
            }
            // niente ponti/gallerie nel rettilineo di partenza o a ridosso del traguardo
            assert!(t[..260].iter().all(|s| s.feat == 0));
            assert!(t[t.len() - 120..].iter().all(|s| s.feat == 0));
            for sg in t.iter().filter(|s| s.feat != 0) {
                assert_eq!(sg.rail, 2, "livello {}: ponte/galleria senza sponde", n);
                assert!(sg.slick.kind == 0 && sg.block == 0, "niente ostacoli dentro ponti e gallerie");
                if sg.feat == 2 {
                    assert!(sg.sprites.is_empty(), "scenografia dentro la galleria");
                }
            }
        }
        assert!(short >= 5 && long >= 4 && bridges >= 10, "short {} long {} bridges {}", short, long, bridges);
        let l1 = build_track(&level_info(1));
        assert!(l1.iter().all(|s| s.feat == 0), "il livello 1 resta semplice");
    }

    fn hazard_counts(t: &[Seg]) -> (usize, usize) {
        let obst = t
            .iter()
            .flat_map(|s| s.sprites.iter())
            .filter(|sp| matches!(sp.kind, Kind::Cone | Kind::Barrier | Kind::Crate(_)) || (matches!(sp.kind, Kind::Rock) && sp.offset.abs() < 0.95))
            .count();
        let slick = t.iter().filter(|s| s.slick.kind != 0).count();
        (obst, slick)
    }

    #[test]
    fn hazards_grow_with_level_and_are_announced() {
        let (o1, s1) = hazard_counts(&build_track(&level_info(1)));
        // media su 8 livelli: il singolo tracciato dipende troppo dal seme
        let sum = |from: usize| {
            (from..from + 8)
                .map(|n| hazard_counts(&build_track(&level_info(n))))
                .fold(0, |a, (o, s)| a + o + s)
        };
        let (low, high) = (sum(1), sum(LEVEL_COUNT - 7));
        assert!(high > 2 * low, "pochi imprevisti ai livelli alti: {} vs {}", high, low);
        assert!(o1 + s1 > 0, "anche il livello 1 ha qualche imprevisto");
        for n in 1..=LEVEL_COUNT {
            let t = build_track(&level_info(n));
            for (i, sg) in t.iter().enumerate() {
                // ogni chiazza e' preceduta da un cartello "fondo scivoloso" nei 30 segmenti prima
                if sg.slick.kind != 0 && (i == 0 || t[i - 1].slick.kind == 0) {
                    let warned = (i.saturating_sub(30)..i).any(|j| t[j].sprites.iter().any(|sp| matches!(sp.kind, Kind::Warn(1))));
                    assert!(warned, "livello {}: chiazza senza cartello al segmento {}", n, i);
                }
                // mai due ostacoli solidi su lati opposti nello stesso segmento
                let solid = |sp: &&Sprite| matches!(sp.kind, Kind::Barrier | Kind::Crate(_)) && sp.offset.abs() < 0.95;
                let l = sg.sprites.iter().filter(solid).filter(|sp| sp.offset < 0.0).count();
                let r = sg.sprites.iter().filter(solid).filter(|sp| sp.offset > 0.0).count();
                assert!(!(l > 0 && r > 0), "livello {}: strada chiusa al segmento {}", n, i);
            }
        }
    }

    #[test]
    fn hazards_match_the_scenery() {
        let has = |name: &str, c: u8| {
            let n = LEVELS.iter().position(|l| l.name == name).unwrap() + 1;
            hazard_pool(&level_info(n)).contains(&c)
        };
        assert!(has("Prime nevi", 6) && !has("Prime nevi", 8), "neve: ghiaccio si', sabbia no");
        assert!(has("Deserto dorato", 8) && !has("Deserto dorato", 6), "deserto: sabbia si', ghiaccio no");
        assert!(has("Pioggia leggera", 7), "pioggia: pozzanghere");
        assert!(has("Tramonto in citta'", 4) && has("Tramonto in citta'", 3), "citta': olio e cantieri");
        assert!(!has("Riviera al mattino", 6), "prateria senza ghiaccio");
    }

    #[test]
    fn industrial_hangar_level_is_concrete_and_precedes_apex() {
        let n = LEVELS.iter().position(|l| l.name == INDUSTRIAL_HANGAR_LEVEL).unwrap() + 1;
        let tail: Vec<&str> = LEVELS[n..].iter().map(|l| l.name).collect();
        assert_eq!(tail, [BAMBOO_FOREST_LEVEL, BROOKLYN_BRIDGE_LEVEL, TROPICAL_COAST_LEVEL, DENSE_WOOD_LEVEL, VILLAGE_LEVEL, VALLEY_LEVEL, RALLY_LEVEL, "Apex finale"]);
        let lv = level_info(n);
        assert!(is_industrial_hangar_level(lv.data));
        assert_eq!(lv.data.weather, 7);
        assert_eq!(surface_of(&lv, 0.0), Surface::Concrete);
        let t = build_track(&lv);
        assert!(t
            .iter()
            .flat_map(|s| s.sprites.iter())
            .filter(|sp| matches!(sp.kind, Kind::Pole))
            .all(|sp| sp.offset.abs() >= 1.1)); // lampioni dei ponti a 1.12, fuori carreggiata
    }

    #[test]
    fn car_never_leaves_the_road() {
        for x in [-9.0f32, -2.8, -1.0, 1.0, 1.12, 2.8, 9.0] {
            let (c, side) = keep_on_road(x);
            assert_eq!(c, EDGE_LIMIT * x.signum());
            assert_eq!(side, Some(x.signum()));
        }
        assert_eq!(keep_on_road(0.5), (0.5, None));
        // bordo esterno dell'auto (strade strette comprese) entro carreggiata + cordolo
        assert!(EDGE_LIMIT + 0.125 / (0.85 * 0.72) < 1.05);
    }

    #[test]
    fn valley_has_real_walls_everywhere() {
        let n = LEVELS.iter().position(|l| l.name == VALLEY_LEVEL).unwrap() + 1;
        assert_eq!(n, LEVEL_COUNT - 2);
        assert!(build_track(&level_info(n)).iter().all(|s| s.rail == 2 && s.feat == 0));
    }

    #[test]
    fn rally_has_walls_fords_and_obstacles() {
        let n = LEVELS.iter().position(|l| l.name == RALLY_LEVEL).unwrap() + 1;
        assert_eq!(n, LEVEL_COUNT - 1);
        let tr = build_track(&level_info(n));
        let len = tr.len();
        assert!(tr.iter().all(|s| s.rail == 2 && s.feat == 0));
        let fords = (1..len)
            .filter(|&i| matches!(rally_water(i, len), Some((_, _, true))) && !matches!(rally_water(i - 1, len), Some((_, _, true))))
            .count();
        assert_eq!(fords, 3);
        assert!((0..len).any(|i| matches!(rally_water(i, len), Some((_, _, false)))));
        let (o, s) = hazard_counts(&tr);
        assert!(o + s > 0, "rally senza ostacoli");
    }

    #[test]
    fn last_level_is_apex_finale() {
        let lv = level_info(LEVEL_COUNT);
        assert_eq!(lv.n, LEVEL_COUNT);
        assert_eq!(lv.data.name, "Apex finale");
    }

    #[test]
    fn dune_level_is_counted_before_apex_and_uses_dune_scenery() {
        assert_eq!(LEVEL_COUNT, LEVELS.len());
        assert_eq!(LEVEL_COUNT, 59);
        assert_eq!(menu_level_label(), "ARCADE RACING  -  59 LIVELLI");
        let n = LEVELS.iter().position(|l| l.name == DUNE_LEVEL).unwrap() + 1;
        let ridge_n = LEVELS.iter().position(|l| l.name == RIDGE_LEVEL).unwrap() + 1;
        assert_eq!(ridge_n, n + 1);
        let tail: Vec<&str> = LEVELS[n - 1..].iter().map(|l| l.name).collect();
        assert_eq!(tail, [
            DUNE_LEVEL, RIDGE_LEVEL, TREE_TUNNEL_LEVEL, VOLCANO_LEVEL, CANYON_LEVEL, COASTAL_LEVEL,
            MISTY_FOREST_LEVEL, ROCKY_PASS_LEVEL, HIGH_PEAKS_LEVEL, SNOWY_PEAKS_LEVEL, SALT_FLAT_LEVEL,
            LAKE_BRIDGE_LEVEL, WINDMILL_PLATEAU_LEVEL, ROMAN_AQUEDUCT_LEVEL, NIGHT_AURORA_DESERT_LEVEL,
            TUSCAN_DAWN_VINEYARDS_LEVEL, RED_SANDS_MINES_LEVEL, OCEAN_LEVEL, INDUSTRIAL_HANGAR_LEVEL,
            BAMBOO_FOREST_LEVEL, BROOKLYN_BRIDGE_LEVEL, TROPICAL_COAST_LEVEL, DENSE_WOOD_LEVEL,
            VILLAGE_LEVEL, VALLEY_LEVEL, RALLY_LEVEL, "Apex finale",
        ]);
        let lv = level_info(n);
        assert!(is_dune_level(lv.data));
        assert_eq!(scenery_set(lv.data), 3);
        assert_eq!(surface_of(&lv, 0.0), Surface::Sand);
        let ridge = level_info(ridge_n);
        assert!(is_ridge_level(ridge.data));
    }

    #[test]
    fn dunes_and_camels_stay_outside_the_road() {
        let n = LEVELS.iter().position(|l| l.name == DUNE_LEVEL).unwrap() + 1;
        let t = build_track(&level_info(n));
        let (mut dunes, mut camels, mut near, mut far) = (0, 0, 0, 0);
        for sg in &t {
            for sp in &sg.sprites {
                match sp.kind {
                    Kind::Dune(_) => {
                        dunes += 1;
                        assert!(sp.offset.abs() >= 1.45, "duna sulla carreggiata");
                    }
                    Kind::Camel(_) => {
                        camels += 1;
                        assert!(sp.offset.abs() >= 1.55, "cammello sulla carreggiata");
                        if sp.offset.abs() < 4.0 { near += 1; } else { far += 1; }
                    }
                    _ => {}
                }
            }
        }
        assert!(dunes > 200, "poche dune: {dunes}");
        assert!(camels >= 20, "pochi cammelli: {camels}");
        assert!(near > 0 && far > 0, "servono cammelli vicini e in lontananza");
        assert!(obstacle_params(Kind::Dune(0)).is_none() && obstacle_params(Kind::Camel(0)).is_none() && obstacle_params(Kind::Windmill).is_none());
    }

    #[test]
    fn camel_gait_has_distinct_frames_and_dunes_are_solid() {
        let a = gen_camel(0);
        let b = gen_camel(2);
        assert_eq!((a.w, a.h), (b.w, b.h));
        let diff = a.px.iter().zip(b.px.iter()).filter(|(x, y)| x != y).count();
        assert!(diff > 100, "passo del cammello non animato: {diff}");
        let d = gen_dune(0);
        let filled = (0..d.w).filter(|&x| px(&d, x, 80)[3] > 250.0).count();
        assert!(filled > d.w / 2, "duna troppo sottile");
    }

    #[test]
    fn waterfall_gorge_level_has_close_walls_and_waterfalls() {
        let n = LEVELS.iter().position(|l| l.name == "Gola delle cascate").unwrap() + 1;
        let lv = level_info(n);
        let t = build_track(&lv);
        let mut walls = 0usize;
        let mut falls = 0usize;
        let mut near_wall = 0usize;
        for sg in &t {
            for sp in &sg.sprites {
                match sp.kind {
                    Kind::Rock => { walls += 1; if sp.offset.abs() < 2.2 { near_wall += 1; } }
                    Kind::Waterfall(_) => { falls += 1; assert!(sp.offset.abs() < 2.8 && sp.offset.abs() > 1.2); }
                    _ => {}
                }
            }
            // nessuna cascata invade la carreggiata
            for sp in &sg.sprites {
                if matches!(sp.kind, Kind::Waterfall(_)) {
                    assert!(sp.offset.abs() >= 1.2);
                }
            }
        }
        assert!(walls >= 120, "poche pareti rocciose: {walls}");
        assert!(near_wall >= 60, "pareti non abbastanza vicine: {near_wall}");
        assert!(falls >= 20, "poche cascate: {falls}");
    }

    #[test]
    fn obstacles_are_clear_about_what_they_do() {
        let cone = obstacle_params(Kind::Cone).unwrap();
        let barrier = obstacle_params(Kind::Barrier).unwrap();
        let crate_ = obstacle_params(Kind::Crate(0)).unwrap();
        assert!(!cone.solid && cone.mul > 0.85 && cone.dmg < 0.3, "il cono si abbatte quasi senza danni");
        assert!(barrier.solid && barrier.half > 0.2 && barrier.cap < 0.3, "la barriera ferma l'auto");
        assert!(!crate_.solid && crate_.mul < cone.mul && crate_.dmg > cone.dmg);
        assert!(obstacle_params(Kind::Tuft).is_none() && obstacle_params(Kind::Pebbles).is_none());
        for k in [Kind::Cone, Kind::Barrier, Kind::Crate(1), Kind::Warn(0), Kind::Rock, Kind::Oak(0)] {
            assert!(obstacle_params(k).is_some());
        }
        // chiazze: il ghiaccio e' il peggiore, l'olio scivola, il fango frena
        let g = |k: u8| slick_params(k).0;
        assert!(g(3) < g(1) && g(3) < g(4) && g(3) < g(2) && g(3) < g(5));
        assert!(slick_params(2).1 > 0.0 && slick_params(5).1 > 0.0 && slick_params(1).1 == 0.0);
        assert_eq!(slick_params(0), (1.0, 0.0));
    }

    #[test]
    fn tunnel_dims_the_outside_world() {
        let base = Weather::Storm.env();
        let out = tunnel_env(&base, 0.0);
        let inn = tunnel_env(&base, 1.0);
        assert_eq!((out.rain, out.light, out.storm), (base.rain, base.light, base.storm));
        assert!(inn.rain < 0.01 && inn.storm < 0.01 && inn.wind < base.wind * 0.2, "niente pioggia, lampi e vento dentro");
        assert!(inn.light < base.light && inn.lights >= 0.8, "piu' scuro ma con i fari accesi");
        let snow = tunnel_env(&Weather::Snow.env(), 1.0);
        assert!(snow.snowfall < 0.01);
        let sun = tunnel_env(&Weather::Sun.env(), 1.0);
        assert!(sun.sun < 0.01 && sun.cloud_a < 0.01);
        let (a, b) = (tunnel_env(&base, 0.3), tunnel_env(&base, 0.7));
        assert!(a.rain > b.rain && a.light > b.light, "transizione monotona");
    }

    // ---------------- traffico variegato ----------------
    #[test]
    fn traffic_is_varied_and_overtakers_behave() {
        assert_eq!(VARIANTS.len(), 17);
        let mut seen = std::collections::HashSet::new();
        let mut seed = 99u32;
        for _ in 0..600 {
            let k = pick_variant(&mut seed, false);
            assert!(k < VARIANTS.len());
            seen.insert(format!("{:?}", VARIANTS[k].0));
            let kb = pick_variant(&mut seed, true);
            assert!(VARIANTS[kb].0 != VClass::Truck, "i camion non sorpassano da dietro");
        }
        assert_eq!(seen.len(), 5, "tutte le classi compaiono: {:?}", seen);
        // gli intervalli per classe coprono la tabella e corrispondono
        for c in [VClass::Compact, VClass::Sedan, VClass::Sport, VClass::Van, VClass::Truck] {
            let (a, b) = class_range(c);
            assert!(a < b && (a..b).all(|i| VARIANTS[i].0 == c));
        }
        let (sport, truck, van, comp) = (vspec(VClass::Sport), vspec(VClass::Truck), vspec(VClass::Van), vspec(VClass::Compact));
        assert!(sport.v_lo > truck.v_hi && sport.aggr > van.aggr && truck.aggr == 0.0);
        assert!(truck.mass > van.mass && van.mass > comp.mass);
        assert!(truck.h > van.h && van.h > comp.h && truck.w > comp.w);
        // velocita' di crociera dentro i limiti della classe
        let lv = level_info(10);
        let mut sd = 7u32;
        for k in 0..VARIANTS.len() {
            let sp = vspec(VARIANTS[k].0);
            let v = cruise_speed(k, &mut sd, &lv);
            assert!(v >= MAX_SPEED * sp.v_lo * lv.traffic_speed - 1.0 && v <= MAX_SPEED * sp.v_hi * lv.traffic_speed + 1.0);
        }
    }

    #[test]
    fn ramming_a_truck_hurts_more_than_a_compact() {
        let mk = |cls: VClass, z: f32, vz: f32| {
            let sp = vspec(cls);
            Body { z, x: 0.0, vz, vx: 0.0, mass: sp.mass, damp: 0.05, xmin: -0.85, xmax: 0.85, w: CAR_W * sp.w, len: sp.len }
        };
        let player = || Body { z: 0.0, x: 0.0, vz: 10000.0, vx: 0.0, mass: 1.25, damp: 0.16, xmin: -2.8, xmax: 2.8, w: CAR_W, len: CAR_LEN };
        let hit = |cls: VClass| {
            let mut a = player();
            let mut b = mk(cls, 150.0, 3000.0);
            resolve_collision(&mut a, &mut b).expect("urto");
            (a.vz, b.vz)
        };
        let (pa_truck, tr) = hit(VClass::Truck);
        let (pa_comp, co) = hit(VClass::Compact);
        assert!(pa_truck < pa_comp, "contro un camion si perde piu' velocita'");
        assert!(tr < co, "il camion viene spinto meno");
    }

    #[test]
    fn horn_and_tunnel_sounds_are_sane() {
        let car = gen_horn_sound(false);
        let truck = gen_horn_sound(true);
        assert!(!car.is_empty() && truck.len() > car.len(), "il camion suona piu' a lungo");
        assert!(car.iter().chain(truck.iter()).all(|v| v.abs() <= 1.0 && v.is_finite()));
        assert!(car.iter().any(|v| v.abs() > 0.2));
        let t = gen_tunnel_sound();
        assert!(t.len() > 10000 && t.iter().all(|v| v.abs() <= 1.0));
        // il clacson e' raro: pausa globale piu' lunga della durata del suono
        assert!(car.len() < AUDIO_SR as usize);
    }
}
