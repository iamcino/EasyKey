use super::{present, Card, Frame, Ground, Item, Painter, What, Window};
use cino_ui::draw::{
    material::{self, Kind, Part, Surface, PAD},
    Pixels,
};
use std::{
    error::Error,
    time::{Duration, Instant},
};

#[derive(Clone, PartialEq)]
pub struct Canvas {
    pub scale: f32,
    pub text_scale: f32,
    pub clear: bool,
    pub tray: bool,
    pub content_only: bool,
    pub contrast: Option<[[u8; 3]; 4]>,
    pub width: u32,
    pub height: u32,
    pub dark: bool,
    pub kind: Kind,
    pub layers: Vec<([f32; 2], Surface)>,
    pub scene_opacity: f32,
    /// The scrollable body is composited into the fixed window on the GPU,
    /// not presented as a second transparent WinUI external surface.
    pub body: Option<(u32, Box<Canvas>)>,
}
impl Canvas {
    pub fn layer(&mut self, part: Part, [x, y, w, h]: [i32; 4], on: bool, press: bool) {
        if part == Part::Well && self.kind == Kind::Ink {
            return;
        }
        let [x, y, w, h] = [x, y, w, h].map(|v| (v as f32 * self.text_scale).round() as i32);
        let tokens = crate::theme::theme(self.kind, self.dark);
        self.layers.push((
            [x as f32, y as f32],
            Surface {
                kind: self.kind,
                part,
                width: w as f32,
                height: h as f32,
                radius: match part {
                    Part::Scene => 0.,
                    Part::Card | Part::Frame => tokens.radii[0],
                    Part::Well => tokens.radii[1],
                    _ => tokens.radii[2],
                },
                dark: self.dark,
                accent: tokens.fill,
                on: on as u8 as f32,
                press: press as u8 as f32,
                glow: 0.,
                touch: (w as f32 / 2., h as f32 / 2.),
                seed: (x + 31 * y) as u32,
            },
        ));
    }
    pub fn cpu(&self) -> Result<Vec<u8>, Box<dyn Error>> {
        let pixels = self.cpu_pixels();
        let mut bytes = Vec::new();
        let mut encoder = png::Encoder::new(&mut bytes, pixels.width, pixels.height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.write_header()?.write_image_data(pixels.data.as_flattened())?;
        Ok(bytes)
    }
    fn cpu_pixels(&self) -> Pixels {
        let mut pixels: Pixels = material::ground(
            self.kind,
            self.width as f32,
            self.height as f32,
            self.dark,
            self.scale,
        );
        if self.content_only || self.tray && self.clear {
            pixels.data.fill([0; 4]);
        }
        let framed = self.tray && self.layers.iter().any(|(_, q)| q.part == Part::Frame);
        for (at, shape) in &self.layers {
            if framed && shape.part == Part::Scene {
                continue;
            }
            let top: Pixels = material::surface(shape, self.scale);
            composite(
                &mut pixels,
                &top,
                [(at[0] - PAD) * self.scale, (at[1] - PAD) * self.scale],
                if shape.part == Part::Scene {
                    self.scene_opacity
                } else {
                    1.
                },
            );
            if framed && shape.part == Part::Frame {
                let ground = self.framed_ground(shape);
                composite(
                    &mut pixels,
                    &ground,
                    [at[0] * self.scale, at[1] * self.scale],
                    1.,
                );
            }
        }
        if let Some((header, body)) = &self.body {
            let body = body.cpu_pixels();
            composite(&mut pixels, &body, [0., *header as f32 * self.scale], 1.);
        }
        pixels
    }
    // The tray's Frame is just its shadow. Paint the material within the rounded
    // frame, including the scene and its opacity, then the one-DIP outline.
    fn framed_ground(&self, shape: &Surface) -> Pixels {
        // Tray is an opaque popup even for Glass; per-pixel alpha clips only
        // its rounded outer edge and shadow, not what is inside the panel.
        let mut p: Pixels =
            material::ground(self.kind, shape.width, shape.height, self.dark, self.scale);
        if let Some((_, scene)) = self.layers.iter().find(|(_, q)| q.part == Part::Scene) {
            let art: Pixels = material::surface(scene, self.scale);
            composite(
                &mut p,
                &art,
                [-PAD * self.scale, -PAD * self.scale],
                self.scene_opacity,
            );
        }
        let radius = shape.radius * self.scale;
        let w = p.width as f32;
        let h = p.height as f32;
        let theme = crate::theme::theme(self.kind, self.dark);
        let [r, g, b] = if self.kind == Kind::Glass {
            [255; 3]
        } else {
            theme.ink
        };
        let border_alpha = if self.kind == Kind::Glass {
            if self.dark {
                0.22
            } else {
                0.75
            }
        } else if self.dark {
            0.20
        } else {
            0.12
        };
        for (i, pixel) in p.data.iter_mut().enumerate() {
            let x = (i % p.width as usize) as f32 + 0.5;
            let y = (i / p.width as usize) as f32 + 0.5;
            let qx = (x - w / 2.).abs() - (w / 2. - radius);
            let qy = (y - h / 2.).abs() - (h / 2. - radius);
            let dist = qx.max(0.).hypot(qy.max(0.)) + qx.max(qy).min(0.) - radius;
            let coverage = (0.5 - dist).clamp(0., 1.);
            let edge = (coverage - (0.5 - dist - self.scale).clamp(0., 1.)).max(0.);
            blend(
                pixel,
                [r, g, b, (edge * border_alpha * 255.).round() as u8],
                1.,
            );
            pixel[3] = (pixel[3] as f32 * coverage).round() as u8;
        }
        p
    }
}

fn blend(dest: &mut [u8; 4], src: [u8; 4], opacity: f32) {
    let a = (src[3] as f32 * opacity).round() as u32;
    let da = u32::from(dest[3]);
    let alpha = a * 255 + da * (255 - a);
    if alpha != 0 {
        for c in 0..3 {
            dest[c] =
                ((u32::from(src[c]) * a * 255 + u32::from(dest[c]) * da * (255 - a) + alpha / 2)
                    / alpha) as u8;
        }
    }
    dest[3] = ((alpha + 127) / 255) as u8;
}
fn composite(dest: &mut Pixels, src: &Pixels, at: [f32; 2], opacity: f32) {
    let [x, y] = at.map(|v| v.round() as i32);
    for (j, row) in src.data.chunks_exact(src.width as usize).enumerate() {
        let dy = y + j as i32;
        if !(0..dest.height as i32).contains(&dy) {
            continue;
        }
        for (i, pixel) in row.iter().enumerate() {
            let dx = x + i as i32;
            if !(0..dest.width as i32).contains(&dx) {
                continue;
            }
            blend(
                &mut dest.data[dy as usize * dest.width as usize + dx as usize],
                *pixel,
                opacity,
            );
        }
    }
}

#[cfg(test)]
mod frame_tests {
    use super::*;
    #[test]
    fn body_composites_inside_fixed_viewport() {
        let mut base = Canvas {
            kind: Kind::Porcelain, dark: false, clear: false, tray: false,
            content_only: false, contrast: None, scale: 1., text_scale: 1.,
            width: 440, height: 528, layers: vec![], scene_opacity: 1., body: None,
        };
        let original = base.cpu_pixels();
        let mut body = base.clone();
        body.height = 456;
        body.content_only = true;
        // A card partially scrolled above the body must never cover the fixed header.
        body.layer(Part::Card, [24, -30, 392, 100], false, false);
        base.body = Some((72, Box::new(body)));
        let combined = base.cpu_pixels();
        assert_eq!(&combined.data[..72 * 440], &original.data[..72 * 440]);
        assert_ne!(combined.data[90 * 440 + 40], original.data[90 * 440 + 40]);
    }
    #[test]
    fn rounded_tray_ground_and_scene_opacity() {
        for kind in [Kind::Ink, Kind::Glass] {
            let mut canvas = Canvas {
                kind,
                dark: false,
                clear: true,
                tray: true,
                content_only: false,
                contrast: None,
                scale: 2.,
                text_scale: 1.,
                width: 368,
                height: 380,
                layers: vec![],
                scene_opacity: 1.,
                body: None,
            };
            canvas.layer(Part::Frame, [24, 24, 320, 316], false, false);
            canvas.layers[0].1.radius = 14.;
            canvas.layer(Part::Scene, [24, 24, 320, 75], false, false);
            let frame = canvas.layers[0].1;
            let full = canvas.framed_ground(&frame);
            canvas.scene_opacity = 0.45;
            let faded = canvas.framed_ground(&frame);
            assert_eq!((full.width, full.height), (640, 632));
            assert_eq!(full.data[0][3], 0);
            assert_eq!(full.data[(200 * 640 + 320) as usize][3], 255);
            assert_ne!(full.data, faded.data);
        }
    }
}

pub enum Paint {
    Pending,
    Presented(Option<Frame>),
}

pub struct Renderer {
    card: Card,
    painter: Painter,
    body_painter: Option<Painter>,
    chain: Option<(wgpu::Extent3d, super::IDXGISwapChain1)>,
    waiting: Option<(Kind, Instant)>,
    warmed: bool,
    tray_picture: Option<(Surface, f32, f32, bool, wgpu::Texture)>,
}
impl Renderer {
    pub fn new() -> Result<Self, Box<dyn Error>> {
        let card = super::open_card()?;
        Ok(Self {
            painter: Painter::on(card.clone()),
            body_painter: None,
            chain: None,
            waiting: None,
            warmed: false,
            tray_picture: None,
            card,
        })
    }
    pub fn invalidate_chain(&mut self) {
        self.chain = None;
    }
    pub fn paint(&mut self, canvas: &Canvas) -> Result<Paint, Box<dyn Error>> {
        let ready = self.painter.ready(canvas.kind);
        let body_ready = if canvas.body.is_some() {
            self.body_painter
                .get_or_insert_with(|| Painter::on(self.card.clone()))
                .ready(canvas.kind)
        } else {
            self.body_painter = None;
            Some(true)
        };
        match (ready, body_ready) {
            (Some(true), Some(true)) => {
                self.waiting = None;
                if !self.warmed {
                    self.warmed = true;
                    for kind in [
                        Kind::Porcelain,
                        Kind::Glass,
                        Kind::Paper,
                        Kind::Ink,
                        Kind::Christmas,
                        Kind::Tet,
                        Kind::Cinder,
                    ] {
                        let _ = self.painter.ready(kind);
                    }
                }
            }
            (Some(false), _) | (_, Some(false)) => return Err("material pipeline failed".into()),
            _ => {
                if self.waiting.is_none_or(|(kind, _)| kind != canvas.kind) {
                    self.waiting = Some((canvas.kind, Instant::now()));
                    // The caller may detach the old composition chain while
                    // showing the CPU picture. Return a fresh chain on readiness.
                    self.chain = None;
                }
                if self
                    .waiting
                    .is_some_and(|(_, since)| since.elapsed() >= Duration::from_secs(30))
                {
                    return Err("material pipeline timeout (asynchronous)".into());
                }
                return Ok(Paint::Pending);
            }
        }
        let frame = canvas
            .layers
            .iter()
            .find(|(_, q)| canvas.tray && q.part == Part::Frame);
        if let Some((_, q)) = frame {
            if self
                .tray_picture
                .as_ref()
                .is_none_or(|(old, scale, opacity, clear, _)| {
                    old != q
                        || *scale != canvas.scale
                        || *opacity != canvas.scene_opacity
                        || *clear != canvas.clear
                })
            {
                let mut image = canvas.framed_ground(q);
                for p in &mut image.data {
                    for c in 0..3 {
                        p[c] = ((u16::from(p[c]) * u16::from(p[3]) + 127) / 255) as u8;
                    }
                }
                let size = wgpu::Extent3d {
                    width: image.width,
                    height: image.height,
                    depth_or_array_layers: 1,
                };
                let texture = self.card.device.create_texture(&wgpu::TextureDescriptor {
                    label: Some("tray-rounded-ground"),
                    size,
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                });
                self.card.queue.write_texture(
                    texture.as_image_copy(),
                    image.data.as_flattened(),
                    wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(size.width * 4),
                        rows_per_image: Some(size.height),
                    },
                    size,
                );
                self.tray_picture = Some((
                    *q,
                    canvas.scale,
                    canvas.scene_opacity,
                    canvas.clear,
                    texture,
                ));
            }
        } else {
            self.tray_picture = None;
        }
        let mut items = Vec::new();
        for (at, q) in &canvas.layers {
            if frame.is_some() && q.part == Part::Scene {
                continue;
            }
            items.push(Item {
                at: *at,
                alpha: if q.part == Part::Scene {
                    canvas.scene_opacity
                } else {
                    1.
                },
                what: What::Surface(*q),
            });
            if q.part == Part::Frame {
                if let Some((_, _, _, _, texture)) = &self.tray_picture {
                    items.push(Item {
                        at: *at,
                        alpha: 1.,
                        what: What::Picture {
                            texture,
                            size: [q.width, q.height],
                        },
                    });
                }
            }
        }
        // A separate Painter keeps the clipped body texture alive while the
        // main painter composites it. Both use the same device/queue.
        let body_texture = if let Some((_, body)) = &canvas.body {
            let body_items: Vec<_> = body.layers.iter().map(|(at, q)| Item {
                at: *at,
                alpha: 1.,
                what: What::Surface(*q),
            }).collect();
            Some(self.body_painter.as_mut().unwrap().draw(&Window {
                kind: body.kind, dark: body.dark, width: body.width as f32,
                height: body.height as f32, scale: body.scale,
                ground: Ground::None, items: &body_items,
            }).ok_or("Body painter returned no texture")?)
        } else { None };
        if let (Some((header, body)), Some(texture)) = (&canvas.body, &body_texture) {
            items.push(Item {
                at: [0., *header as f32],
                alpha: 1.,
                what: What::Picture { texture, size: [body.width as f32, body.height as f32] },
            });
        }
        let texture = self
            .painter
            .draw(&Window {
                kind: canvas.kind,
                dark: canvas.dark,
                width: canvas.width as f32,
                height: canvas.height as f32,
                scale: canvas.scale,
                ground: if canvas.content_only || canvas.tray && canvas.clear {
                    Ground::None
                } else if canvas.clear {
                    Ground::Clear(0.5)
                } else {
                    Ground::Solid
                },
                items: &items,
            })
            .ok_or("Painter returned no texture")?;
        #[cfg(feature = "reference")]
        if let Some(path) = std::env::var_os("EASYKEY_REFERENCE_PNG") {
            reference(&self.card, &texture, path)?;
        }
        if let Some((_, chain)) = self
            .chain
            .as_ref()
            .filter(|(size, _)| *size == texture.size())
        {
            present(&self.card, &texture, chain)?;
            return Ok(Paint::Presented(None));
        }
        let chain = super::composition(&self.card, &texture)?;
        // Painter emits physical pixels. The panel applies its composition
        // scale after the chain, so present this texture in logical units.
        if canvas.scale != 1. {
            use windows::{core::Interface, Win32::Graphics::Dxgi::*};
            let matrix = DXGI_MATRIX_3X2_F {
                _11: canvas.scale.recip(),
                _22: canvas.scale.recip(),
                ..Default::default()
            };
            unsafe {
                chain
                    .cast::<IDXGISwapChain2>()?
                    .SetMatrixTransform(&matrix)?
            };
        }
        present(&self.card, &texture, &chain)?;
        self.chain = Some((texture.size(), chain.clone()));
        Ok(Paint::Presented(Some(Frame {
            chain,
            _card: self.card.clone(),
        })))
    }
}

// Diagnostic builds only. Read the Painter result before DXGI and WinUI text.
#[cfg(feature = "reference")]
fn reference(
    card: &Card,
    t: &wgpu::Texture,
    path: std::ffi::OsString,
) -> Result<(), Box<dyn Error>> {
    use wgpu::*;
    let pitch = (t.width() * 4).next_multiple_of(COPY_BYTES_PER_ROW_ALIGNMENT);
    let buffer = card.device.create_buffer(&BufferDescriptor {
        label: Some("reference"),
        size: pitch as u64 * t.height() as u64,
        usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut encoder = card.device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        t.as_image_copy(),
        TexelCopyBufferInfo {
            buffer: &buffer,
            layout: TexelCopyBufferLayout {
                bytes_per_row: Some(pitch),
                ..Default::default()
            },
        },
        t.size(),
    );
    card.queue.submit([encoder.finish()]);
    let (tx, rx) = std::sync::mpsc::channel();
    buffer.slice(..).map_async(MapMode::Read, move |res| {
        let _ = tx.send(res);
    });
    card.device.poll(PollType::wait_indefinitely())?;
    rx.recv()??;
    let data = buffer.slice(..).get_mapped_range()?;
    let mut pixels = Vec::new();
    for row in data.chunks_exact(pitch as usize) {
        pixels.extend_from_slice(&row[..t.width() as usize * 4]);
    }
    let mut png = png::Encoder::new(std::fs::File::create(path)?, t.width(), t.height());
    png.set_color(png::ColorType::Rgba);
    png.set_depth(png::BitDepth::Eight);
    png.write_header()?.write_image_data(&pixels)?;
    Ok(())
}
