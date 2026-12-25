use easykey_ui_winui3::Frame;
use windows_reactor::*;

struct Probe {
    panel: ElementRef<SwapChainPanel>,
}
impl Component for Probe {
    type Message = ();
    type Input = ();
    fn create(_: &(), _: &ComponentContext<Self>) -> Self {
        Self {
            panel: ElementRef::new(),
        }
    }
    fn update(&mut self, _: (), _: &ComponentContext<Self>) {}
    fn view(&self, _: &(), cx: &mut ViewContext<Self>) -> View {
        let panel = self.panel.clone();
        cx.use_effect_guard("scene", (), move || match Frame::render() {
            Ok(frame) => {
                let queued = panel.request_set_swap_chain(frame.attach(), |result| {
                    eprintln!("SetSwapChain {result:?}")
                });
                eprintln!("queued {queued}");
                Some(frame)
            }
            Err(e) => {
                eprintln!("render error {e}");
                None
            }
        });
        let input = TextBox::new()
            .width(260.)
            .vertical_alignment(VerticalAlignment::Center)
            .header("Gõ thử")
            .automation_name("Gõ thử");
        cx.window_frame(
            "EasyKey - WinUI 3",
            Grid::new()
                .width(440.)
                .height(290.)
                .children((SwapChainPanel::new().element_ref(&self.panel), input)),
        )
    }
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    if std::env::args().any(|s| s == "--frame") {
        Frame::render()?;
    } else {
        App::run_component::<Probe>(())?;
    }
    Ok(())
}
