mod linalg;

use linalg::{trainer_can_see, Vec2};
use serde::{Deserialize, Serialize};
use wasm_bindgen::prelude::*;

const WIDTH: usize = 240;
const HEIGHT: usize = 160;
const BTN_UP: u8 = 1 << 0;
const BTN_DOWN: u8 = 1 << 1;
const BTN_LEFT: u8 = 1 << 2;
const BTN_RIGHT: u8 = 1 << 3;

// 0 = Rumput/Jalan Hutan, 1 = Pohon/Semak (Obstacle), 2 = Lantai Es Ajaib, 3 = Wind Zone / Arus Sungai
const MAP: [[u8; 15]; 10] = [
    [1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1],
    [1, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 1],
    [1, 0, 0, 3, 3, 3, 0, 0, 2, 2, 2, 0, 0, 0, 1],
    [1, 0, 0, 3, 3, 3, 0, 0, 2, 2, 2, 0, 1, 0, 1],
    [1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1],
    [1, 0, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1],
    [1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1],
    [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 1, 0, 0, 1],
    [1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1],
    [1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1],
];

#[allow(dead_code)]
#[derive(Serialize, Deserialize)]
pub struct SaveState {
    pub pos_x: f32,
    pub pos_y: f32,
    pub map_id: String,
}

#[wasm_bindgen]
pub struct GameEngine {
    buffer: Vec<u8>,
    player_pos: Vec2,
    player_vel: Vec2,
    trainer_pos: Vec2,
    trainer_dir: Vec2,
    patrol_p1: Vec2,
    patrol_p2: Vec2,
    patrol_to_p2: bool,
    patrol_speed: f32,
    carrots: Vec<(Vec2, bool)>,
    house_pos: Vec2,
    reached_home: bool,
    spotted: bool,
    input_mask: u8,
    tick: u32,
}

#[wasm_bindgen]
impl GameEngine {
    #[wasm_bindgen(constructor)]
    pub fn new(pos_x: f32, pos_y: f32) -> Self {
        let p1 = Vec2::new(96.0, 96.0);
        let p2 = Vec2::new(192.0, 96.0);
        let mut engine = Self {
            buffer: vec![0; WIDTH * HEIGHT * 4],
            player_pos: Vec2::new(pos_x, pos_y),
            player_vel: Vec2::new(0.0, 0.0),
            trainer_pos: p1,
            trainer_dir: Vec2::new(1.0, 0.0),
            patrol_p1: p1,
            patrol_p2: p2,
            patrol_to_p2: true,
            patrol_speed: 0.8,
            carrots: vec![
                (Vec2::new(64.0, 48.0), false),   // Wortel 1 (di area Wind Zone)
                (Vec2::new(144.0, 48.0), false),  // Wortel 2 (di area Lantai Es)
                (Vec2::new(160.0, 128.0), false), // Wortel 3 (dekat jalur patroli)
            ],
            house_pos: Vec2::new(208.0, 16.0),    // Rumah Kelinci (pojok kanan atas)
            reached_home: false,
            spotted: false,
            input_mask: 0,
            tick: 0,
        };
        engine.render();
        engine
    }

    pub fn set_input(&mut self, mask: u8) {
        self.input_mask = mask;
    }

    pub fn get_buffer_ptr(&self) -> *const u8 {
        self.buffer.as_ptr()
    }

    pub fn is_spotted(&self) -> bool {
        self.spotted
    }

    pub fn get_pos_x(&self) -> f32 {
        self.player_pos.x
    }

    pub fn get_pos_y(&self) -> f32 {
        self.player_pos.y
    }

    pub fn get_carrots_collected(&self) -> usize {
        self.carrots.iter().filter(|(_, collected)| *collected).count()
    }

    pub fn get_carrots_total(&self) -> usize {
        self.carrots.len()
    }

    pub fn has_reached_home(&self) -> bool {
        self.reached_home
    }

    pub fn update(&mut self) {
        let mut input = Vec2::new(0.0, 0.0);
        if self.input_mask & BTN_UP != 0 {
            input.y -= 1.0;
        }
        if self.input_mask & BTN_DOWN != 0 {
            input.y += 1.0;
        }
        if self.input_mask & BTN_LEFT != 0 {
            input.x -= 1.0;
        }
        if self.input_mask & BTN_RIGHT != 0 {
            input.x += 1.0;
        }

        let tile = self.tile_at(self.player_pos.x + 8.0, self.player_pos.y + 8.0);
        if tile == 2 {
            if input.norm() > 0.0 {
                let target = input.normalize().scale(1.6);
                self.player_vel = self.player_vel.add(target.sub(self.player_vel).scale(0.1));
            }
        } else {
            self.player_vel = input.normalize().scale(1.5);
        }

        // Fitur 1 (Opsi 1): Wind Zone / Arus Sungai (penjumlahan vektor u + w)
        if tile == 3 {
            let wind = Vec2::new(0.7, 0.0); // vektor gaya dorong konstan ke kanan
            self.player_vel = self.player_vel.add(wind);
        }

        let mut next = self.player_pos.add(self.player_vel);
        if self.hits_wall(next.x, self.player_pos.y) {
            self.player_vel = self.player_vel.slide_along_wall(Vec2::new(1.0, 0.0));
            next.x = self.player_pos.x;
        }
        if self.hits_wall(next.x, next.y) {
            self.player_vel = self.player_vel.slide_along_wall(Vec2::new(0.0, 1.0));
            next.y = self.player_pos.y;
        }
        self.player_pos = next;

        self.tick = self.tick.wrapping_add(1);
        let target = if self.patrol_to_p2{
            self.patrol_p2
        } else{
            self.patrol_p1
        };
        let diff = target.sub(self.trainer_pos);
        let dist = diff.norm();

        if dist <= self.patrol_speed {
            self.trainer_pos = target;
            self.patrol_to_p2 = !self.patrol_to_p2;
        } else {
            let dir = diff.normalize();
            self.trainer_dir = dir;
            self.trainer_pos = self.trainer_pos.add(dir.scale(self.patrol_speed));
        }

        for (carrot_pos, collected) in &mut self.carrots {
            if !*collected && self.player_pos.sub(*carrot_pos).norm() < 12.0 {
                *collected = true;
            }
        }
        let all_collected = self.carrots.iter().all(|(_, collected)| *collected);
        if all_collected && self.player_pos.sub(self.house_pos).norm() < 14.0 {
            self.reached_home = true;
        }

        self.spotted = trainer_can_see(
            self.trainer_pos,
            self.trainer_dir,
            self.player_pos,
            72.0,
            60.0,
        );
        self.render();
    }

    fn tile_at(&self, px: f32, py: f32) -> u8 {
        let tx = (px.floor() as i32).div_euclid(16).clamp(0, 14) as usize;
        let ty = (py.floor() as i32).div_euclid(16).clamp(0, 9) as usize;
        MAP[ty][tx]
    }

    fn is_solid(&self, px: f32, py: f32) -> bool {
        self.tile_at(px, py) == 1
    }

    fn hits_wall(&self, x: f32, y: f32) -> bool {
        let min_x = x + 2.0;
        let max_x = x + 13.9;
        let min_y = y + 2.0;
        let max_y = y + 13.9;
        self.is_solid(min_x, min_y)
            || self.is_solid(max_x, min_y)
            || self.is_solid(min_x, max_y)
            || self.is_solid(max_x, max_y)
    }

    fn draw_rect(&mut self, x: i32, y: i32, w: i32, h: i32, rgba: [u8; 4]) {
        for dy in 0..h {
            for dx in 0..w {
                let (px, py) = (x + dx, y + dy);
                if px >= 0 && px < WIDTH as i32 && py >= 0 && py < HEIGHT as i32 {
                    let idx = ((py as usize) * WIDTH + (px as usize)) * 4;
                    self.buffer[idx..idx + 4].copy_from_slice(&rgba);
                }
            }
        }
    }

    fn draw_grass_tile(&mut self, x: i32, y: i32, tx: usize, ty: usize) {
        // Rumput pastel sage bergantian lembut
        let base = if (tx + ty) % 2 == 0 {
            [170, 214, 162, 255]
        } else {
            [162, 208, 154, 255]
        };
        self.draw_rect(x, y, 16, 16, base);

        // Jalan setapak hutan warna cream hangat (jalur utama & jalur patroli)
        let on_main_path = (ty == 4 && (2..=12).contains(&tx))
            || (tx == 2 && (4..=7).contains(&ty))
            || (ty == 6 && (6..=12).contains(&tx));
        if on_main_path {
            self.draw_rect(x + 1, y + 1, 14, 14, [218, 202, 172, 255]);
            self.draw_rect(x + 2, y + 2, 12, 12, [238, 226, 198, 255]);
            // Batu kerikil lembut di jalan setapak
            if (tx * 3 + ty) % 2 == 0 {
                self.draw_rect(x + 4, y + 5, 2, 1, [214, 198, 168, 255]);
                self.draw_rect(x + 10, y + 11, 2, 1, [214, 198, 168, 255]);
            }
            return;
        }

        // Bunga liar pastel yang bergoyang pelan di atas rumput
        let sway = ((self.tick / 24) % 2) as i32;
        match (tx * 7 + ty * 13) % 5 {
            0 => {
                // Bunga soft pink
                self.draw_rect(x + 4 + sway, y + 6, 1, 3, [118, 174, 126, 255]);
                self.draw_rect(x + 3 + sway, y + 4, 3, 2, [247, 178, 200, 255]);
                self.draw_rect(x + 4 + sway, y + 5, 1, 1, [255, 240, 165, 255]);
            }
            1 => {
                // Bunga cream & kuning mentega
                self.draw_rect(x + 10, y + 10, 1, 3, [118, 174, 126, 255]);
                self.draw_rect(x + 9 + sway, y + 8, 3, 2, [255, 249, 232, 255]);
                self.draw_rect(x + 10 + sway, y + 9, 1, 1, [252, 224, 126, 255]);
            }
            2 => {
                // Helai rumput kecil
                self.draw_rect(x + 6, y + 10, 1, 2, [136, 186, 130, 255]);
                self.draw_rect(x + 8, y + 9, 1, 3, [136, 186, 130, 255]);
            }
            _ => {}
        }
    }

    fn draw_obstacle_tile(&mut self, x: i32, y: i32, tx: usize, ty: usize) {
        // Dasar rumput sage
        self.draw_rect(x, y, 16, 16, [154, 198, 148, 255]);
        let is_border = tx == 0 || tx == 14 || ty == 0 || ty == 9;

        if is_border || (tx + ty) % 2 == 0 {
            // Pohon hutan fantasi rimbun & berbunga
            self.draw_rect(x + 4, y + 13, 8, 2, [126, 172, 122, 255]); // bayangan
            self.draw_rect(x + 6, y + 10, 4, 5, [168, 124, 92, 255]);  // batang
            self.draw_rect(x + 7, y + 10, 1, 4, [192, 148, 114, 255]); // highlight batang
            self.draw_rect(x + 2, y + 3, 12, 8, [86, 142, 98, 255]);   // daun gelap
            self.draw_rect(x + 3, y + 2, 10, 7, [106, 166, 116, 255]); // daun utama
            self.draw_rect(x + 5, y + 1, 6, 3, [132, 190, 138, 255]);  // puncak terang
            // Bunga pastel di tajuk pohon
            self.draw_rect(x + 4, y + 4, 2, 2, [247, 178, 200, 255]);
            self.draw_rect(x + 10, y + 6, 2, 2, [255, 246, 224, 255]);
        } else {
            // Semak berry & batu kecil lucu (variasi obstacle dalam hutan)
            self.draw_rect(x + 3, y + 12, 10, 2, [126, 172, 122, 255]); // bayangan
            self.draw_rect(x + 2, y + 5, 12, 8, [92, 152, 106, 255]);   // semak
            self.draw_rect(x + 4, y + 4, 8, 6, [118, 178, 128, 255]);   // puncak semak
            // Berry soft pink / coral
            self.draw_rect(x + 4, y + 7, 2, 2, [242, 132, 158, 255]);
            self.draw_rect(x + 9, y + 6, 2, 2, [242, 132, 158, 255]);
            self.draw_rect(x + 7, y + 10, 2, 1, [255, 224, 150, 255]);
        }
    }

    fn draw_ice_tile(&mut self, x: i32, y: i32, tx: usize, ty: usize) {
        // Lantai Es Ajaib (pastel ice blue + tepi kristal)
        self.draw_rect(x, y, 16, 16, [192, 234, 254, 255]);
        self.draw_rect(x, y, 16, 1, [224, 246, 255, 255]);
        self.draw_rect(x + 2, y + 12, 5, 1, [166, 218, 246, 255]);
        // Kilauan es berkedip halus
        let phase = ((self.tick / 18) as usize + tx + ty) % 3;
        if phase == 0 {
            self.draw_rect(x + 4, y + 4, 2, 2, [255, 255, 255, 255]);
            self.draw_rect(x + 11, y + 9, 1, 1, [255, 255, 255, 255]);
        } else if phase == 1 {
            self.draw_rect(x + 10, y + 5, 2, 2, [255, 255, 255, 255]);
            self.draw_rect(x + 3, y + 10, 1, 1, [255, 255, 255, 255]);
        }
    }

    fn draw_wind_tile(&mut self, x: i32, y: i32) {
        // Dasar Wind Zone / Arus Sungai (sky blue pastel)
        self.draw_rect(x, y, 16, 16, [142, 208, 248, 255]);
        self.draw_rect(x, y, 16, 1, [176, 226, 252, 255]);
        self.draw_rect(x, y + 15, 16, 1, [120, 190, 236, 255]);

        // Animasi garis arus angin mengalir ke kanan (sesuai vektor w = (0.7, 0.0))
        let shift = ((self.tick / 3) % 16) as i32;
        for i in 0..6 {
            let sx = (2 + shift + i) % 16;
            self.draw_rect(x + sx, y + 4, 1, 1, [242, 252, 255, 255]);
        }
        // Kepala panah kecil baris atas
        let tip1 = (7 + shift) % 16;
        self.draw_rect(x + tip1, y + 3, 1, 1, [242, 252, 255, 255]);
        self.draw_rect(x + tip1, y + 5, 1, 1, [242, 252, 255, 255]);

        for i in 0..7 {
            let sx = (9 + shift + i) % 16;
            self.draw_rect(x + sx, y + 11, 1, 1, [230, 246, 255, 255]);
        }
        // Kepala panah kecil baris bawah
        let tip2 = (15 + shift) % 16;
        self.draw_rect(x + tip2, y + 10, 1, 1, [230, 246, 255, 255]);
        self.draw_rect(x + tip2, y + 12, 1, 1, [230, 246, 255, 255]);
    }

    fn draw_bunny(&mut self, x: i32, y: i32) {
        // Animasi hop lucu saat kelinci bergerak
        let is_moving = self.player_vel.norm() > 0.05;
        let hop = if is_moving && (self.tick / 7) % 2 == 1 { -1 } else { 0 };
        let by = y + hop;

        // Bayangan lembut di tanah (tetap di bawah walau kelinci melompat)
        self.draw_rect(x + 4, y + 14, 8, 2, [120, 158, 118, 255]);

        // Outline lembut telinga & badan agar kontras jelas di semua tile
        self.draw_rect(x + 3, by + 0, 5, 6, [186, 168, 152, 255]);
        self.draw_rect(x + 8, by + 0, 5, 6, [186, 168, 152, 255]);
        self.draw_rect(x + 2, by + 5, 12, 10, [186, 168, 152, 255]);

        // Telinga panjang (cream + dalam soft pink)
        self.draw_rect(x + 4, by + 1, 3, 5, [255, 250, 240, 255]);
        self.draw_rect(x + 9, by + 1, 3, 5, [255, 250, 240, 255]);
        self.draw_rect(x + 5, by + 2, 1, 3, [247, 176, 198, 255]);
        self.draw_rect(x + 10, by + 2, 1, 3, [247, 176, 198, 255]);

        // Kepala & badan kelinci fluffy
        self.draw_rect(x + 3, by + 6, 10, 8, [255, 250, 240, 255]);
        self.draw_rect(x + 4, by + 13, 8, 1, [238, 228, 212, 255]);

        // Mata imut dengan kilau putih
        self.draw_rect(x + 5, by + 8, 2, 2, [54, 42, 52, 255]);
        self.draw_rect(x + 9, by + 8, 2, 2, [54, 42, 52, 255]);
        self.draw_rect(x + 5, by + 8, 1, 1, [255, 255, 255, 255]);
        self.draw_rect(x + 9, by + 8, 1, 1, [255, 255, 255, 255]);

        // Pipi soft pink & hidung mungil
        self.draw_rect(x + 4, by + 10, 1, 1, [247, 170, 194, 255]);
        self.draw_rect(x + 11, by + 10, 1, 1, [247, 170, 194, 255]);
        self.draw_rect(x + 7, by + 10, 2, 1, [236, 132, 158, 255]);
    }
    fn draw_fox_guardian(&mut self, x: i32, y: i32) {
        // Telinga rubah runcing
        self.draw_rect(x + 3, y + 1, 3, 3, [216, 118, 66, 255]);
        self.draw_rect(x + 10, y + 1, 3, 3, [216, 118, 66, 255]);
        self.draw_rect(x + 4, y + 2, 1, 1, [252, 238, 218, 255]);
        self.draw_rect(x + 11, y + 2, 1, 1, [252, 238, 218, 255]);
        // Kepala & badan rubah hangat
        self.draw_rect(x + 2, y + 4, 12, 10, [224, 128, 72, 255]);
        // Pipi/dada cream
        self.draw_rect(x + 4, y + 10, 8, 4, [252, 238, 218, 255]);
        // Mata penjaga
        self.draw_rect(x + 4, y + 7, 2, 2, [45, 35, 40, 255]);
        self.draw_rect(x + 10, y + 7, 2, 2, [45, 35, 40, 255]);
    }

    fn draw_carrot(&mut self, x: i32, y: i32) {
        // Daun wortel hijau
        self.draw_rect(x + 6, y + 3, 4, 2, [90, 175, 95, 255]);
        self.draw_rect(x + 7, y + 2, 2, 1, [115, 200, 115, 255]);
        // Badan wortel oranye cerah
        self.draw_rect(x + 6, y + 5, 4, 4, [245, 140, 55, 255]);
        self.draw_rect(x + 7, y + 9, 2, 3, [235, 120, 45, 255]);
    }

    fn draw_bunny_house(&mut self, x: i32, y: i32) {
        // Atap pastel soft pink
        self.draw_rect(x + 1, y + 4, 14, 4, [242, 156, 182, 255]);
        self.draw_rect(x + 3, y + 2, 10, 2, [245, 176, 196, 255]);
        self.draw_rect(x + 5, y + 1, 6, 1, [245, 176, 196, 255]);
        // Dinding rumah cream
        self.draw_rect(x + 2, y + 8, 12, 7, [252, 245, 232, 255]);
        // Pintu kayu coklat muda
        self.draw_rect(x + 6, y + 10, 4, 5, [168, 124, 92, 255]);
        // Jendela kecil sky blue
        self.draw_rect(x + 11, y + 10, 2, 2, [145, 206, 245, 255]);
    }

    fn render(&mut self) {
        for ty in 0..10 {
            for tx in 0..15 {
                let px = tx as i32 * 16;
                let py = ty as i32 * 16;
                match MAP[ty][tx] {
                    1 => self.draw_obstacle_tile(px, py, tx, ty),
                    2 => self.draw_ice_tile(px, py, tx, ty),
                    3 => self.draw_wind_tile(px, py),
                    _ => self.draw_grass_tile(px, py, tx, ty),
                }
            }
        }

        // Rumah Kelinci (tujuan akhir)
        self.draw_bunny_house(self.house_pos.x as i32, self.house_pos.y as i32);

        // Wortel yang belum diambil
        let pending_carrots: Vec<(i32, i32)> = self
            .carrots
            .iter()
            .filter(|&&(_, collected)| !collected)
            .map(|&(carrot_pos, _)| (carrot_pos.x as i32, carrot_pos.y as i32))
            .collect();
        for (cx, cy) in pending_carrots {
            self.draw_carrot(cx, cy);
        }

        // NPC Penjaga Hutan (sementara masih kotak biru — nanti diupdate Sahla di Tahap 2)
        let (tx, ty) = (self.trainer_pos.x as i32, self.trainer_pos.y as i32);
        self.draw_fox_guardian(tx, ty);
        let face_x = tx + 7 + (self.trainer_dir.x * 5.0) as i32;
        let face_y = ty + 7 + (self.trainer_dir.y * 5.0) as i32;
        self.draw_rect(face_x, face_y, 2, 2, [255, 240, 130, 255]);

        if self.spotted {
            self.draw_rect(tx + 6, ty - 12, 4, 8, [255, 65, 85, 255]);
            self.draw_rect(tx + 6, ty - 2, 4, 2, [255, 65, 85, 255]);
        }

        // Karakter utama: Kelinci Kecil
        self.draw_bunny(self.player_pos.x as i32, self.player_pos.y as i32);
    }
}