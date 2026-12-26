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
}
impl Canvas {
    pub fn layer(&mut self, part: Part, [x, y, w, h]: [i32; 4], on: bool, press: bool) {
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
                    Part::Card => tokens.radii[0],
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
        for ([x, y], shape) in &self.layers {
            let top: Pixels = material::surface(shape, self.scale);
            for (j, row) in top.data.chunks_exact(top.width as usize).enumerate() {
                let dy = ((*y - PAD) * self.scale).round() as i32 + j as i32;
                if !(0..pixels.height as i32).contains(&dy) {
                    continue;
                }
                for (i, src) in row.iter().enumerate() {
                    let dx = ((*x - PAD) * self.scale).round() as i32 + i as i32;
                    if !(0..pixels.width as i32).contains(&dx) {
                        continue;
                    }
                    let dest = &mut pixels.data[dy as usize * pixels.width as usize + dx as usize];
                    let a = u32::from(src[3]);
                    // The core's CPU pixels are straight alpha. Preserve the
                    // coverage of the card/shadow when compositing onto a clear edge.
                    let da = u32::from(dest[3]);
                    let alpha = a * 255 + da * (255 - a);
                    if alpha != 0 {
                        for c in 0..3 {
                            dest[c] = ((u32::from(src[c]) * a * 255
                                + u32::from(dest[c]) * da * (255 - a)
                                + alpha / 2)
                                / alpha) as u8;
                        }
                    }
                    dest[3] = ((alpha + 127) / 255) as u8;
                }
            }
        }
        let mut bytes = Vec::new();
        let mut encoder = png::Encoder::new(&mut bytes, pixels.width, pixels.height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder
            .write_header()?
            .write_image_data(pixels.data.as_flattened())?;
        Ok(bytes)
    }
}

pub enum Paint {
    Pending,
    Presented(Option<Frame>),
}

pub struct Renderer {
    card: Card,
    painter: Painter,
    chain: Option<(wgpu::Extent3d, super::IDXGISwapChain1)>,
    waiting: Option<(Kind, Instant)>,
    warmed: bool,
}
impl Renderer {
    pub fn new() -> Result<Self, Box<dyn Error>> {
        let card = super::open_card()?;
        Ok(Self {
            painter: Painter::on(card.clone()),
            chain: None,
            waiting: None,
            warmed: false,
            card,
        })
    }
    /// Independent texture/swap chain, same D3D12 device; the fixed ground
    /// does not allocate a second adapter or prewarm duplicate materials.
    pub fn fork(&self) -> Self {
        Self {
            card: self.card.clone(),
            painter: Painter::on(self.card.clone()),
            chain: None,
            waiting: None,
            warmed: true,
        }
    }
    pub fn paint(&mut self, canvas: &Canvas) -> Result<Paint, Box<dyn Error>> {
        match self.painter.ready(canvas.kind) {
            Some(true) => {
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
            Some(false) => return Err("material pipeline failed".into()),
            None => {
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
        let items: Vec<_> = canvas
            .layers
            .iter()
            .map(|(at, q)| Item {
                at: *at,
                alpha: 1.,
                what: What::Surface(*q),
            })
            .collect();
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
