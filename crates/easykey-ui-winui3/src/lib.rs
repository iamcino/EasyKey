#![cfg(feature = "winui3")]
use cino_ui::draw::{
    gpu::{Card, PICTURE},
    material::Kind,
    scene::{cpu::Pictures, gpu::Gpu, mark::Mark, story::Pose, Look},
    window::{Ground, Item, Painter, What, Window},
};
use std::{
    error::Error,
    time::{Duration, Instant},
};
use wgpu::{hal::api::Dx12, *};
use windows::{
    core::Interface,
    Win32::Graphics::Dxgi::{Common::*, *},
};

pub struct Frame {
    chain: IDXGISwapChain1,
    _card: Card,
}

impl Frame {
    pub fn attach(&self) -> windows_core::IUnknown {
        // wgpu uses windows 0.62, Reactor 0.101. Transfer one owned COM reference.
        let unknown: windows::core::IUnknown = self.chain.clone().into();
        unsafe { <windows_core::IUnknown as windows_core::Interface>::from_raw(unknown.into_raw()) }
    }

    /// Small Clear backdrop probe. Run before starting the XAML loop, so its
    /// diagnostic initialization cannot stall foreground control updates.
    pub fn render_glass(dark: bool) -> Result<Self, Box<dyn Error>> {
        let card = open_card()?;
        let mut painter = Painter::on(card.clone());
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            match painter.ready(Kind::Glass) {
                Some(true) => break,
                Some(false) => return Err("core Glass pipeline failed".into()),
                None if Instant::now() > deadline => return Err("Glass probe timeout".into()),
                None => std::thread::sleep(Duration::from_millis(5)),
            }
        }
        let texture = painter
            .draw(&Window {
                width: 440.,
                height: 290.,
                scale: 1.,
                ground: Ground::Clear(0.5),
                kind: Kind::Glass,
                dark,
                items: &[],
            })
            .ok_or("Glass probe texture unavailable")?;
        let chain = composition(&card, &texture)?;
        present(&card, &texture, &chain)?;
        Ok(Self { chain, _card: card })
    }

    pub fn render() -> Result<Self, Box<dyn Error>> {
        let card = open_card()?;
        let mut painter = Painter::on(card.clone());
        let mut scene = Gpu::on(card.clone());
        let mark = Mark::default();
        let pictures = Pictures::paint(Look::Paper, false, 1., &mark);
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            match (painter.ready(Kind::Paper), scene.ready()) {
                (Some(true), Some(true)) => break,
                (Some(false), _) | (_, Some(false)) => return Err("core pipeline failed".into()),
                _ if Instant::now() > deadline => return Err("pipeline timeout".into()),
                _ => std::thread::sleep(Duration::from_millis(5)),
            }
        }
        let picture = scene
            .draw(
                [440, 290],
                &Pose::finished(Look::Paper, false),
                &pictures,
                &mark,
                None,
            )
            .ok_or("scene failed")?;
        let items = [Item {
            at: [0., 0.],
            alpha: 1.,
            what: What::Picture {
                texture: &picture,
                size: [440., 290.],
            },
        }];
        let texture = painter
            .draw(&Window {
                width: 440.,
                height: 290.,
                scale: 1.,
                ground: Ground::Solid,
                kind: Kind::Paper,
                dark: false,
                items: &items,
            })
            .ok_or("window failed")?;
        eprintln!("Painter {:?}", texture.size());
        let chain = composition(&card, &texture)?;
        present(&card, &texture, &chain)?;
        Ok(Self { chain, _card: card })
    }
}

fn composition(card: &Card, texture: &Texture) -> Result<IDXGISwapChain1, Box<dyn Error>> {
    let size = texture.size();
    let desc = DXGI_SWAP_CHAIN_DESC1 {
        Width: size.width,
        Height: size.height,
        Format: DXGI_FORMAT_R8G8B8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
        BufferCount: 2,
        Scaling: DXGI_SCALING_STRETCH,
        SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
        AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
        ..Default::default()
    };
    // The composition chain and the imported back buffer belong to this exact queue.
    let chain = unsafe {
        let factory: IDXGIFactory2 = CreateDXGIFactory2(Default::default())?;
        let hal = card.device.as_hal::<Dx12>().ok_or("DX12 unavailable")?;
        factory.CreateSwapChainForComposition(hal.raw_queue(), &desc, None)?
    };
    Ok(chain)
}
fn present(card: &Card, texture: &Texture, chain: &IDXGISwapChain1) -> Result<(), Box<dyn Error>> {
    let size = texture.size();
    let target = TextureDescriptor {
        label: Some("WinUI back buffer"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: TextureDimension::D2,
        format: PICTURE,
        usage: TextureUsages::COPY_DST,
        view_formats: &[],
    };
    // Each flip advances the buffer. Return it in PRESENT state before handing it back to DXGI.
    let back = unsafe {
        let raw = hal::dx12::Device::texture_from_raw(
            chain.GetBuffer(chain.cast::<IDXGISwapChain3>()?.GetCurrentBackBufferIndex())?,
            PICTURE,
            target.dimension,
            size,
            1,
            1,
        );
        card.device
            .create_texture_from_hal::<Dx12>(raw, &target, TextureUses::PRESENT)
    };
    let mut commands = card.device.create_command_encoder(&Default::default());
    commands.copy_texture_to_texture(texture.as_image_copy(), back.as_image_copy(), size);
    commands.transition_resources(
        std::iter::empty(),
        std::iter::once(TextureTransition {
            texture: &back,
            selector: None,
            state: TextureUses::PRESENT,
        }),
    );
    card.queue.submit([commands.finish()]);
    unsafe { chain.Present(0, DXGI_PRESENT(0)).ok()? };
    // Keep the old diagnostic marker opt-in only: logging every frame can
    // itself perturb the UI thread and the measurements.
    static LOG_PRESENT: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if *LOG_PRESENT.get_or_init(|| std::env::var_os("EASYKEY_LOG_PRESENT").is_some()) {
        eprintln!("Present OK");
    }
    Ok(())
}
mod canvas;
mod ui;
pub use ui::{run, Action, Handle, Page, State};
fn open_card() -> Result<Card, Box<dyn Error>> {
    let mut descriptor = InstanceDescriptor::new_without_display_handle();
    descriptor.backends = Backends::DX12;
    let instance = Instance::new(descriptor);
    let adapter = pollster::block_on(
        instance.request_adapter(&RequestAdapterOptions {
            force_fallback_adapter: std::env::var_os("EASYKEY_TEST_WARP").is_some()
                && std::env::current_exe()
                    .ok()
                    .and_then(|p| p.file_stem().map(|s| s == "screens"))
                    .unwrap_or(false),
            ..Default::default()
        }),
    )?;
    eprintln!("DX12 {:?}", adapter.get_info());
    let (device, queue) = pollster::block_on(adapter.request_device(&Default::default()))?;
    let card = Card { device, queue };
    Ok(card)
}

#[cfg(test)]
mod tests;
mod theme;
