//! On trial: the graphics card draws the surfaces of Glass and Paper instead of
//! the processor. The parts in `ui/` ask for the same pictures at the same
//! sizes, and get a texture that is already on the card.
//!
//! The other materials, the lines between rows and the scene at the foot stay on
//! the processor: the drawing core has no program for them and would paint them
//! there as well. So does everything until the programs are ready, and where
//! there is no card.

use crate::Material;
use cino_ui::draw::gpu::{Card, PICTURE};
use cino_ui::draw::window::{Ground, Item, Painter, What, Window};
use cino_ui::material::{slint_ground, slint_surface, Kind, Part, Surface, PAD};
use slint::wgpu_30::wgpu;
use slint::{ComponentHandle, Global, GraphicsAPI, Image, RenderingState, Timer, TimerMode};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};
use std::time::Duration;

/// The most that pictures at rest may take on the card, in bytes. As much as
/// the kit keeps of those from the processor.
const KEEP: usize = 24 << 20;
/// How soon to ask again whether the programs are ready.
const SOON: Duration = Duration::from_millis(15);
/// How long after the last picture the sheet it was drawn on goes.
const REST: Duration = Duration::from_millis(500);

/// Slint takes only pictures that could be drawn on.
#[cfg(not(test))]
const USES: wgpu::TextureUsages =
    wgpu::TextureUsages::TEXTURE_BINDING.union(wgpu::TextureUsages::RENDER_ATTACHMENT);
/// The test reads them as well.
#[cfg(test)]
const USES: wgpu::TextureUsages = wgpu::TextureUsages::TEXTURE_BINDING
    .union(wgpu::TextureUsages::RENDER_ATTACHMENT)
    .union(wgpu::TextureUsages::COPY_SRC);

/// Slint multiplies the colours of a texture by their cover. The painter has
/// done that already, so this takes it back.
const APART: &str = "
@group(0) @binding(0) var sheet: texture_2d<f32>;
@vertex
fn corner(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    return vec4f(f32(i & 1u) * 4.0 - 1.0, 1.0 - f32(i >> 1u) * 4.0, 0.0, 1.0);
}
@fragment
fn paint(@builtin(position) at: vec4f) -> @location(0) vec4f {
    let c = textureLoad(sheet, vec2i(at.xy), 0);
    return vec4f(c.rgb / max(c.a, 0.001), c.a);
}
";

/// All that a picture was drawn from.
type Key = [u32; 11];

struct Held {
    image: Image,
    bytes: usize,
    used: u64,
}

struct Drawing {
    card: Card,
    painter: Painter,
    apart: wgpu::RenderPipeline,
    /// Whether the card can draw a material, once that is known.
    ready: HashMap<Kind, bool>,
    /// Device pixels of the sheet that surfaces are drawn on.
    sheet: [u32; 2],
    held: HashMap<Key, Held>,
    bytes: usize,
    turn: u64,
}

impl Drawing {
    fn on(card: Card) -> Self {
        Self {
            painter: Painter::on(card.clone()),
            apart: apart(&card.device),
            card,
            ready: HashMap::new(),
            sheet: [0; 2],
            held: HashMap::new(),
            bytes: 0,
            turn: 0,
        }
    }

    /// Whether the programs are ready, and what they read is on the card.
    fn ready(&mut self, kind: Kind) -> Option<bool> {
        if let Some(known) = self.ready.get(&kind) {
            return Some(*known);
        }
        let ready = self.painter.ready(kind)? && self.rest(kind);
        self.ready.insert(kind, ready);
        Some(ready)
    }

    /// Shrinks what the painter draws on to one pixel. The painter lays the
    /// fibres of the paper on the card only together with a ground, and a
    /// surface cannot do without them, so this comes before the first one too.
    fn rest(&mut self, kind: Kind) -> bool {
        self.sheet = [0; 2];
        let window = Window {
            kind,
            dark: false,
            width: 1.,
            height: 1.,
            scale: 1.,
            ground: Ground::Solid,
            items: &[],
        };
        self.painter.draw(&window).is_some()
    }

    fn surface(&mut self, q: Surface, scale: f32) -> Option<Image> {
        let size = [q.width, q.height].map(|side| pixels(side + 2. * PAD, scale));
        // One sheet for all sizes: a new one for each would be made anew all
        // the time.
        self.sheet = [0, 1].map(|i| self.sheet[i].max(size[i]));
        let sheet = self.painter.draw(&Window {
            kind: q.kind,
            dark: q.dark,
            width: self.sheet[0] as f32 / scale,
            height: self.sheet[1] as f32 / scale,
            scale,
            ground: Ground::None,
            items: &[Item {
                at: [PAD; 2],
                alpha: 1.,
                what: What::Surface(q),
            }],
        })?;
        self.cut(&sheet, size)
    }

    fn ground(&mut self, kind: Kind, side: [f32; 2], dark: bool, scale: f32) -> Option<Image> {
        let sheet = self.painter.draw(&Window {
            kind,
            dark,
            width: side[0],
            height: side[1],
            scale,
            ground: Ground::Solid,
            items: &[],
        })?;
        let image = self.cut(&sheet, side.map(|side| pixels(side, scale)));
        // The painter would keep this large picture a second time.
        self.rest(kind);
        image
    }

    /// The upper left part of the sheet as a picture of its own: the painter
    /// draws everything on the same one.
    fn cut(&self, sheet: &wgpu::Texture, [width, height]: [u32; 2]) -> Option<Image> {
        let size = wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        let device = &self.card.device;
        let picture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("easykey"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: PICTURE,
            usage: USES,
            view_formats: &[],
        });
        let view = |of: &wgpu::Texture| of.create_view(&wgpu::TextureViewDescriptor::default());
        let from = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("easykey"),
            layout: &self.apart.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view(sheet)),
            }],
        });
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("easykey"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view(&picture),
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&self.apart);
        pass.set_bind_group(0, &from, &[]);
        pass.draw(0..3, 0..1);
        drop(pass);
        self.card.queue.submit([encoder.finish()]);
        Image::try_from(picture).ok()
    }

    fn held(&mut self, key: &Key) -> Option<Image> {
        self.turn += 1;
        let held = self.held.get_mut(key)?;
        held.used = self.turn;
        Some(held.image.clone())
    }

    fn hold(&mut self, key: Key, image: &Image) {
        let size = image.size();
        let bytes = size.width as usize * size.height as usize * 4;
        let (image, used) = (image.clone(), self.turn);
        self.held.insert(key, Held { image, bytes, used });
        self.bytes += bytes;
        while self.bytes > KEEP && self.held.len() > 1 {
            let oldest = self.held.iter().min_by_key(|(_, held)| held.used);
            let Some(key) = oldest.map(|(key, _)| *key) else {
                return;
            };
            self.bytes -= self.held.remove(&key).map_or(0, |held| held.bytes);
        }
    }
}

fn apart(device: &wgpu::Device) -> wgpu::RenderPipeline {
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("easykey"),
        source: wgpu::ShaderSource::Wgsl(APART.into()),
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("easykey"),
        layout: None,
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("corner"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[],
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some("paint"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(PICTURE.into())],
        }),
        multiview_mask: None,
        cache: None,
    })
}

/// What one window has on the card.
struct OnCard {
    drawing: RefCell<Option<Drawing>>,
    /// The material whose programs are not ready yet.
    awaited: Cell<Kind>,
    waiting: Timer,
    resting: Timer,
    /// Has the window ask for all its pictures again.
    renew: Box<dyn Fn()>,
}

impl OnCard {
    /// The picture from the card, once it can draw. Without a key it is a step
    /// of a change, which nothing asks for twice.
    fn picture(
        self: &Rc<Self>,
        kind: Kind,
        key: Option<Key>,
        draw: impl FnOnce(&mut Drawing) -> Option<Image>,
    ) -> Option<Image> {
        let mut drawing = self.drawing.borrow_mut();
        let drawing = drawing.as_mut()?;
        match drawing.ready(kind) {
            Some(true) => {}
            Some(false) => return None,
            None => {
                self.wait(kind);
                return None;
            }
        }
        if let Some(image) = key.and_then(|key| drawing.held(&key)) {
            return Some(image);
        }
        let image = draw(drawing)?;
        DRAWN.set(DRAWN.get() + 1);
        if let Some(key) = key {
            drawing.hold(key, &image);
        }
        let on = Rc::downgrade(self);
        self.resting.start(TimerMode::SingleShot, REST, move || {
            if let Some(on) = on.upgrade() {
                if let Some(drawing) = on.drawing.borrow_mut().as_mut() {
                    drawing.rest(kind);
                }
            }
        });
        Some(image)
    }

    fn wait(self: &Rc<Self>, kind: Kind) {
        self.awaited.set(kind);
        if self.waiting.running() {
            return;
        }
        let on = Rc::downgrade(self);
        self.waiting.start(TimerMode::Repeated, SOON, move || {
            if let Some(on) = on.upgrade() {
                on.look();
            }
        });
    }

    fn look(&self) {
        let kind = self.awaited.get();
        let ready = match self.drawing.borrow_mut().as_mut() {
            Some(drawing) => drawing.ready(kind),
            None => Some(false),
        };
        if ready.is_some() {
            self.waiting.stop();
        }
        if ready == Some(true) {
            (self.renew)();
        }
    }

    fn hear(&self, state: RenderingState, api: &GraphicsAPI) {
        match (state, api) {
            (RenderingState::RenderingSetup, GraphicsAPI::WGPU30 { device, queue, .. }) => {
                let card = Card {
                    device: device.clone(),
                    queue: queue.clone(),
                };
                self.drawing.replace(Some(Drawing::on(card)));
                (self.renew)();
            }
            (RenderingState::RenderingTeardown, _) => {
                self.waiting.stop();
                self.resting.stop();
                // The next card cannot show the pictures of this one.
                if self.drawing.take().is_some() {
                    (self.renew)();
                }
            }
            _ => {}
        }
    }
}

type Watch = Box<dyn Fn(&RenderingState, &GraphicsAPI)>;
thread_local! {
    static WATCH: RefCell<Option<Watch>> = const { RefCell::new(None) };
    static DRAWN: Cell<u32> = const { Cell::new(0) };
}

/// Hears of every frame of the windows, to measure them. A window has one
/// rendering notifier only, and that is taken here.
pub fn watch(watch: impl Fn(&RenderingState, &GraphicsAPI) + 'static) {
    WATCH.set(Some(Box::new(watch)));
}

/// How many pictures the card has drawn.
pub fn drawn() -> u32 {
    DRAWN.get()
}

/// The materials that the drawing core has programs for.
fn by_card(kind: i32) -> Option<Kind> {
    let kind = Kind::from_index(kind);
    matches!(kind, Kind::Glass | Kind::Paper).then_some(kind)
}

/// Takes the place of what `bind_materials!` connected. A window that the
/// processor draws keeps that, and so does every window with `EASYKEY_DRAW=cpu`,
/// to compare the two.
pub fn bind<C: ComponentHandle + 'static>(ui: &C)
where
    for<'a> Material<'a>: Global<'a, C>,
{
    let wanted = std::env::var("EASYKEY_DRAW").map_or(true, |by| by != "cpu");
    let window = ui.as_weak();
    let on = Rc::new(OnCard {
        drawing: RefCell::default(),
        awaited: Cell::new(Kind::Paper),
        waiting: Timer::default(),
        resting: Timer::default(),
        renew: Box::new(move || {
            let Some(ui) = window.upgrade() else { return };
            // Every picture depends on the material. Nothing is drawn between
            // these two, so no other material shows.
            let material = ui.global::<Material>();
            let kind = material.get_kind();
            if by_card(kind).is_some() {
                material.set_kind(0);
                material.set_kind(kind);
                ui.window().request_redraw();
            }
        }),
    });

    let hears: Weak<OnCard> = Rc::downgrade(&on);
    let notified = ui.window().set_rendering_notifier(move |state, api| {
        WATCH.with_borrow(|watch| {
            if let Some(watch) = watch {
                watch(&state, api);
            }
        });
        if let Some(on) = hears.upgrade() {
            on.hear(state, api);
        }
    });
    // The processor draws this window.
    if notified.is_err() || !wanted {
        return;
    }

    let material = ui.global::<Material>();
    let from = on.clone();
    #[rustfmt::skip]
    material.on_surface(move |kind, part, width, height, radius, dark, colour, on, press, glow, x, y, seed, scale| {
        let [of_on, of_press, of_glow] = [on, press, glow].map(settled);
        let still = of_on.fract() == 0. && of_press.fract() == 0. && of_glow == 0.;
        let q = by_card(kind).map(|kind| Surface {
            kind,
            part: Part::from_index(part),
            width,
            height,
            radius,
            dark,
            accent: [colour.red(), colour.green(), colour.blue()],
            on: of_on,
            press: of_press,
            glow: of_glow,
            touch: if still { (width / 2., height / 2.) } else { (x, y) },
            seed: seed.unsigned_abs(),
        });
        q.filter(|q| q.part != Part::Scene && drawable([width, height], scale))
            .and_then(|q| {
                from.picture(q.kind, still.then(|| key(&q, scale)), |drawing| {
                    drawing.surface(q, scale)
                })
            })
            .unwrap_or_else(|| {
                slint_surface(kind, part, width, height, radius, dark, colour, on, press, glow, x, y, seed, scale)
            })
    });
    material.on_ground(move |kind, width, height, dark, scale| {
        by_card(kind)
            .filter(|_| drawable([width, height], scale))
            .and_then(|kind| {
                let mut key = [0; 11];
                key[1..6].copy_from_slice(&[
                    kind as u32,
                    width.to_bits(),
                    height.to_bits(),
                    u32::from(dark),
                    scale.to_bits(),
                ]);
                on.picture(kind, Some(key), |drawing| {
                    drawing.ground(kind, [width, height], dark, scale)
                })
            })
            .unwrap_or_else(|| slint_ground(kind, width, height, dark, scale))
    });
}

/// Of a surface at rest. The first number tells it from a ground.
fn key(q: &Surface, scale: f32) -> Key {
    let [r, g, b] = q.accent;
    [
        1 + q.part as u32,
        q.kind as u32,
        q.width.to_bits(),
        q.height.to_bits(),
        q.radius.to_bits(),
        u32::from(q.dark),
        u32::from_be_bytes([0, r, g, b]),
        q.on.to_bits(),
        q.press.to_bits(),
        q.seed,
        scale.to_bits(),
    ]
}

/// As the kit rounds it.
fn pixels(side: f32, scale: f32) -> u32 {
    (side * scale).round() as u32
}

/// The sizes that the kit draws, at the scales that it does not change.
fn drawable(size: [f32; 2], scale: f32) -> bool {
    size.iter().all(|side| *side > 0. && *side <= 4000.) && (0.5..=4.).contains(&scale)
}

/// A change that is as good as over, the same as in the kit.
fn settled(step: f32) -> f32 {
    if step <= 0.004 {
        0.
    } else if step >= 0.996 {
        1.
    } else {
        step
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::future::Future;
    use std::pin::pin;
    use std::task::{Context, Poll, Waker};

    fn now<T>(work: impl Future<Output = T>) -> Option<T> {
        match pin!(work).poll(&mut Context::from_waker(Waker::noop())) {
            Poll::Ready(value) => Some(value),
            Poll::Pending => None,
        }
    }

    /// Any card, a computed one too.
    fn card() -> Option<Card> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: if cfg!(windows) {
                wgpu::Backends::DX12
            } else {
                wgpu::Backends::PRIMARY
            },
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        let adapter = now(instance.request_adapter(&Default::default()))?.ok()?;
        let (device, queue) = now(adapter.request_device(&Default::default()))?.ok()?;
        Some(Card { device, queue })
    }

    fn read(card: &Card, image: &Image) -> Vec<[u8; 4]> {
        let texture = image.to_wgpu_30_texture().unwrap();
        let row = (texture.width() * 4).next_multiple_of(256);
        let buffer = card.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: u64::from(row * texture.height()),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = card.device.create_command_encoder(&Default::default());
        let to = wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(row),
                rows_per_image: None,
            },
        };
        encoder.copy_texture_to_buffer(texture.as_image_copy(), to, texture.size());
        card.queue.submit([encoder.finish()]);
        buffer
            .slice(..)
            .map_async(wgpu::MapMode::Read, |done| done.unwrap());
        card.device
            .poll(wgpu::PollType::wait_indefinitely())
            .unwrap();
        let bytes = buffer.slice(..).get_mapped_range().unwrap().to_vec();
        bytes
            .chunks(row as usize)
            .flat_map(|line| line[..texture.width() as usize * 4].as_chunks().0.to_vec())
            .collect()
    }

    /// The share of pixels whose cover, or whose colour as far as it shows, is
    /// more than six steps of 255 away.
    fn apart(card: &[[u8; 4]], processor: &[slint::Rgba8Pixel]) -> f32 {
        assert_eq!(card.len(), processor.len());
        let far = card.iter().zip(processor).filter(|(a, b)| {
            let b = [b.r, b.g, b.b, b.a];
            let shown = |c: &[u8; 4], i: usize| i32::from(c[i]) * i32::from(c[3]) / 255;
            a[3].abs_diff(b[3]) > 6 || (0..3).any(|i| (shown(a, i) - shown(&b, i)).abs() > 6)
        });
        far.count() as f32 / card.len() as f32
    }

    #[test]
    fn the_card_gives_slint_what_the_processor_gives_it() {
        let Some(card) = card() else {
            println!("no card here, not even a computed one");
            return;
        };
        let mut drawing = Drawing::on(card.clone());
        for (kind, dark) in [
            (Kind::Paper, false),
            (Kind::Paper, true),
            (Kind::Glass, false),
            (Kind::Glass, true),
        ] {
            while drawing.ready(kind).is_none() {
                std::thread::sleep(SOON);
            }
            assert_eq!(drawing.ready(kind), Some(true));
            // The large one last: the small ones come from a corner of its sheet
            // when they are asked for again.
            for (part, [width, height], on) in [
                (Part::Key, [48., 46.], 0.),
                (Part::Key, [48., 46.], 0.4),
                (Part::Well, [166., 60.], 0.),
                (Part::Card, [392., 270.], 0.),
                (Part::Key, [48., 46.], 1.),
            ] {
                let q = Surface {
                    kind,
                    part,
                    width,
                    height,
                    radius: 8.,
                    dark,
                    accent: [180, 50, 30],
                    on,
                    press: 0.,
                    glow: 0.,
                    touch: (width / 2., height / 2.),
                    seed: 3,
                };
                let from_card = read(&card, &drawing.surface(q, 2.).unwrap());
                let from_processor = cino_ui::material::surface(&q, 2.);
                let share = apart(&from_card, from_processor.as_slice());
                assert!(
                    share < 0.01,
                    "{kind:?} dark {dark} {part:?} on {on}: {share}"
                );
            }
            let from_card = drawing.ground(kind, [440., 528.], dark, 2.).unwrap();
            let from_processor = cino_ui::material::ground(kind, 440., 528., dark, 2.);
            let share = apart(&read(&card, &from_card), from_processor.as_slice());
            assert!(share < 0.01, "ground of {kind:?} dark {dark}: {share}");
        }
    }
}
