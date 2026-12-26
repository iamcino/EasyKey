use easykey_ui_winui3::Frame;
use windows_reactor::*;

use std::rc::Rc;

#[derive(Clone)]
struct ProbeInput {
    frame: Rc<Frame>,
    glass: bool,
    dark: bool,
}
impl PartialEq for ProbeInput {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.frame, &other.frame)
    }
}
struct Probe {
    panel: ElementRef<SwapChainPanel>,
}
impl Component for Probe {
    type Message = ();
    type Input = ProbeInput;
    fn create(_: &ProbeInput, _: &ComponentContext<Self>) -> Self {
        Self {
            panel: ElementRef::new(),
        }
    }
    fn update(&mut self, _: (), _: &ComponentContext<Self>) {}
    fn view(&self, input: &ProbeInput, cx: &mut ViewContext<Self>) -> View {
        let panel = self.panel.clone();
        let frame = input.frame.clone();
        cx.use_effect_guard("scene", (), move || {
            let queued = panel.request_set_swap_chain(frame.attach(), |result| {
                eprintln!("SetSwapChain {result:?}")
            });
            eprintln!("queued {queued}");
            frame
        });
        cx.window_visuals(
            WindowVisuals::new()
                .backdrop(if input.glass {
                    SystemBackdrop::Clear
                } else {
                    SystemBackdrop::None
                })
                .theme(if input.dark {
                    WindowTheme::Dark
                } else {
                    WindowTheme::Light
                })
                .client_size(440., 290.),
        );
        let control: View = if input.glass {
            TextBlock::new()
                .text("Clear · Kính")
                .font_size(24.)
                .foreground(if input.dark {
                    Color::rgb(255, 255, 255)
                } else {
                    Color::rgb(0, 0, 0)
                })
                .horizontal_alignment(HorizontalAlignment::Center)
                .vertical_alignment(VerticalAlignment::Center)
                .into()
        } else {
            TextBox::new()
                .width(260.)
                .vertical_alignment(VerticalAlignment::Center)
                .header("Gõ thử")
                .automation_name("Gõ thử")
                .into()
        };
        cx.window_frame(
            "EasyKey - WinUI 3",
            Grid::new()
                .width(440.)
                .height(290.)
                .children((SwapChainPanel::new().element_ref(&self.panel), control)),
        )
    }
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let glass = std::env::args().any(|s| s == "--glass");
    let dark = std::env::args().any(|s| s == "--dark");
    let frame = Rc::new(if glass {
        Frame::render_glass(dark)?
    } else {
        Frame::render()?
    });
    if !std::env::args().any(|s| s == "--frame") {
        App::run_component::<Probe>(ProbeInput { frame, glass, dark })?;
    }
    Ok(())
}
