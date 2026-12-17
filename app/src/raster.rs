//! CPU rendering of egui's real tessellated UI for unattended Windows checks.
//! This path neither opens a desktop window nor captures the user's screen.
use crate::project::{err, Result};
use eframe::egui::{
    self,
    epaint::{ClippedPrimitive, Primitive, Vertex},
    Color32, TextureId, Vec2,
};
use std::{collections::HashMap, path::Path};
#[derive(Default)]
pub struct Raster {
    textures: HashMap<TextureId, ([usize; 2], Vec<Color32>)>,
}
impl Raster {
    pub fn update(&mut self, delta: &egui::TexturesDelta) {
        for (id, patch) in &delta.set {
            let pixels = match &patch.image {
                egui::ImageData::Color(img) => img.pixels.clone(),
                egui::ImageData::Font(img) => img.srgba_pixels(None).collect(),
            };
            let [w, h] = patch.image.size();
            if let Some([x, y]) = patch.pos {
                if let Some(([width, _], full)) = self.textures.get_mut(id) {
                    for j in 0..h {
                        let i = (y + j) * *width + x;
                        full[i..i + w].copy_from_slice(&pixels[j * w..(j + 1) * w]);
                    }
                }
            } else {
                self.textures.insert(*id, ([w, h], pixels));
            }
        }
    }
    pub fn save(&self, size: Vec2, shapes: Vec<ClippedPrimitive>, path: &Path) -> Result<()> {
        let w = size.x as u32;
        let h = size.y as u32;
        let mut data = vec![0u8; (w * h * 3) as usize];
        for primitive in shapes {
            let Primitive::Mesh(mesh) = primitive.primitive else {
                continue;
            };
            let clip = primitive.clip_rect;
            let Some(([tw, th], tex)) = self.textures.get(&mesh.texture_id) else {
                continue;
            };
            let texture = |u: f32, v: f32| {
                let x = (u * *tw as f32) as usize;
                let y = (v * *th as f32) as usize;
                tex[y.min(th - 1) * *tw + x.min(tw - 1)].to_array()
            };
            for triangle in mesh.indices.as_chunks::<3>().0 {
                let get = |i: u32| -> Vertex { mesh.vertices[i as usize] };
                let a = get(triangle[0]);
                let b = get(triangle[1]);
                let c = get(triangle[2]);
                let lo = a.pos.min(b.pos).min(c.pos).max(clip.min);
                let hi = a.pos.max(b.pos).max(c.pos).min(clip.max);
                let cross = |a: Vec2, b: Vec2| a.x * b.y - a.y * b.x;
                let ab = b.pos - a.pos;
                let ac = c.pos - a.pos;
                let det = cross(ab, ac);
                if det.abs() < 0.00001 {
                    continue;
                }
                for y in lo.y.floor() as u32..h.min(hi.y.ceil() as u32) {
                    for x in lo.x.floor() as u32..w.min(hi.x.ceil() as u32) {
                        let ap = egui::pos2(x as f32 + 0.5, y as f32 + 0.5) - a.pos;
                        let wb = cross(ap, ac) / det;
                        let wc = cross(ab, ap) / det;
                        let wa = 1. - wb - wc;
                        if wa < 0. || wb < 0. || wc < 0. {
                            continue;
                        }
                        let u = a.uv.x * wa + b.uv.x * wb + c.uv.x * wc;
                        let v = a.uv.y * wa + b.uv.y * wb + c.uv.y * wc;
                        let pixel = texture(u, v);
                        let interpolate = |i: usize| {
                            (a.color[i] as f32 * wa
                                + b.color[i] as f32 * wb
                                + c.color[i] as f32 * wc)
                                * pixel[i] as f32
                                / 255.
                        };
                        let alpha = interpolate(3) / 255.;
                        let base = ((y * w + x) * 3) as usize;
                        for i in 0..3 {
                            data[base + i] = (interpolate(i) + data[base + i] as f32 * (1. - alpha))
                                .round()
                                .clamp(0., 255.) as u8
                        }
                    }
                }
            }
        }
        image::save_buffer(path, &data, w, h, image::ColorType::Rgb8).map_err(err)
    }
}
