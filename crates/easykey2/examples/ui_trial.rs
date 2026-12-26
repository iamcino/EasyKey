//! Compares the two ways to draw the Settings window, on the computer it runs
//! on: the processor as in the release, and the card (`src/on_card.rs`).
//!
//! `ui_trial` does it all in about 14 minutes and leaves a folder with the
//! numbers of each run and a report. The material is Paper, or Glass with
//! `ui_trial glass`. `ui_trial paper 1 0` is a quick try: one run, and no wait
//! after the window closed.
//!
//! The window is the one of the app, without the keyboard hook, the tray icon
//! and the text service, so an installed EasyKey may keep running.

use easykey2::settings::{ColorMode, MaterialKind, Settings, ShortcutEntry};
use easykey2::{on_card, SettingsWindow};
use slint::{ComponentHandle, RenderingState, Timer};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::future::Future;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::rc::Rc;
use std::time::{Duration, Instant};

type Fallible<T> = Result<T, Box<dyn std::error::Error>>;

/// The names of the two ways, as `EASYKEY_DRAW` takes them.
const WAYS: [&str; 2] = ["cpu", "card"];
const RUNS: usize = 5;
/// A run says this when it is at rest and the next one may start.
const RESTS: &str = "at rest";

fn main() -> Fallible<()> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match arguments.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["measure", material, after] => measure(material, after.parse()?),
        [] => everything("paper", RUNS, 240),
        [material] => everything(material, RUNS, 240),
        [material, runs, after] => everything(material, runs.parse()?, after.parse()?),
        _ => Err("ui_trial [paper or glass] [runs seconds]".into()),
    }
}

// All of it, each part in a process of its own.

fn everything(material: &str, runs: usize, after: u64) -> Fallible<()> {
    let folder = PathBuf::from(format!("ui-trial-{material}"));
    std::fs::create_dir_all(&folder)?;
    let mut resting = Vec::new();
    for run in 1..=runs {
        for way in WAYS {
            println!("Đo lần {run}/{runs}: {way}. Đừng chạm vào máy.");
            let mut child = start(way, &["measure", material, &after.to_string()])
                .stdout(Stdio::piped())
                .spawn()?;
            let mut said = BufReader::new(child.stdout.take().ok_or("no output")?);
            let mut lines = String::new();
            while said.read_line(&mut lines)? > 0 && !lines.trim_end().ends_with(RESTS) {}
            resting.push((way, child, lines, said));
        }
    }
    println!("Chờ {after} giây để đo bộ nhớ sau khi đóng cửa sổ.");
    let mut all: BTreeMap<String, [Vec<f64>; 2]> = BTreeMap::new();
    let mut card = String::new();
    let mut log = String::new();
    for (way, child, lines, said) in resting {
        for line in (lines + &ends(child, said)?).lines() {
            log += &format!("{way}\t{line}\n");
            let Some((name, value)) = line.split_once('\t') else {
                continue;
            };
            if name == "card" {
                card = value.into();
            } else {
                all.entry(name.into()).or_default()[usize::from(way != WAYS[0])]
                    .push(value.parse()?);
            }
        }
    }
    std::fs::write(folder.join("runs.tsv"), log)?;
    let report = report(material, &card, runs, &all);
    std::fs::write(folder.join("report.md"), &report)?;
    println!(
        "\n{report}\nGửi lại cả thư mục {}",
        folder.canonicalize()?.display()
    );
    Ok(())
}

fn start(way: &str, arguments: &[&str]) -> Command {
    let mut command = Command::new(std::env::current_exe().unwrap_or_default());
    command.args(arguments).env("EASYKEY_DRAW", way);
    command
}

fn ends(mut child: Child, mut said: impl Read) -> Fallible<String> {
    let mut all = String::new();
    said.read_to_string(&mut all)?;
    let done = child.wait()?;
    if !done.success() {
        return Err(format!("a run failed: {done}").into());
    }
    Ok(all)
}

fn report(
    material: &str,
    card: &str,
    runs: usize,
    all: &BTreeMap<String, [Vec<f64>; 2]>,
) -> String {
    let mut text = format!(
        "Chất liệu: {material}\n\nCard: {card}\n\nGiá trị giữa của {runs} lần, trong ngoặc là thấp nhất và cao nhất.\n\n\
         | Số đo | Như bản phát hành (CPU vẽ) | Bản thử (card vẽ) |\n|---|---|---|\n"
    );
    let cell = |values: &Vec<f64>| {
        let mut values = values.clone();
        values.sort_by(f64::total_cmp);
        match (values.first(), values.last()) {
            (Some(least), Some(most)) => {
                format!("{:.1} ({least:.1} đến {most:.1})", at(&values, 0.5))
            }
            _ => "chưa đo".into(),
        }
    };
    for (name, [cpu, card]) in all {
        text += &format!("| {} | {} | {} |\n", &name[3..], cell(cpu), cell(card));
    }
    text
}

/// The value that this share of the sorted ones does not pass.
fn at(sorted: &[f64], share: f64) -> f64 {
    let last = sorted.len().saturating_sub(1);
    sorted
        .get((last as f64 * share).round() as usize)
        .copied()
        .unwrap_or(f64::NAN)
}

// The window.

/// The same content as `tests/pictures.rs`.
fn window(material: &str) -> Fallible<SettingsWindow> {
    #[cfg(windows)]
    let ui = easykey2::system_win::by_card(SettingsWindow::new)?;
    #[cfg(not(windows))]
    let ui = SettingsWindow::new()?;
    let settings = Settings {
        material: match material {
            "paper" => MaterialKind::Paper,
            "glass" => MaterialKind::Glass,
            _ => return Err("paper or glass".into()),
        },
        color_mode: ColorMode::Light,
        shortcuts: [("ko", "không"), ("dc", "được"), ("vn", "Việt Nam")]
            .map(|(short, full)| ShortcutEntry {
                trigger: short.into(),
                replacement: full.into(),
            })
            .to_vec(),
        switch_keys: "Ctrl+Alt+Shift".into(),
        ..Settings::default()
    };
    easykey2::apply_settings_to_window(&ui, &settings);
    ui.set_app_known(true);
    ui.set_active_app_name("Google Chrome".into());
    ui.set_input_path("TSF".into());
    Ok(ui)
}

fn select_backend() {
    #[cfg(windows)]
    easykey2::system_win::select_backend(false);
}

async fn sleep(time: Duration) {
    let done = Rc::new(Cell::new(false));
    let timer = Timer::default();
    std::future::poll_fn(|context| {
        if done.get() {
            return std::task::Poll::Ready(());
        }
        let (done, waker) = (done.clone(), context.waker().clone());
        if !timer.running() {
            timer.start(slint::TimerMode::SingleShot, time, move || {
                done.set(true);
                waker.wake_by_ref();
            });
        }
        std::task::Poll::Pending
    })
    .await;
}
async fn millis(time: u64) {
    sleep(Duration::from_millis(time)).await;
}

/// Runs the windows until `work` is done.
fn run(work: impl Future<Output = Fallible<()>> + 'static) -> Fallible<()> {
    let result = Rc::new(RefCell::new(Ok(())));
    let to = result.clone();
    slint::spawn_local(async move {
        *to.borrow_mut() = work.await;
        let _ = slint::quit_event_loop();
    })?;
    slint::run_event_loop_until_quit()?;
    result.replace(Ok(()))
}

// The numbers. The first two digits of a name are its place in the report.

fn measure(material: &str, after: u64) -> Fallible<()> {
    select_backend();
    let frames: Rc<RefCell<Vec<Instant>>> = Rc::default();
    let card = Rc::new(RefCell::new(String::from("không có")));
    let (to, named) = (frames.clone(), card.clone());
    on_card::watch(move |state, api| match (state, api) {
        (RenderingState::RenderingSetup, slint::GraphicsAPI::WGPU30 { device, .. }) => {
            let info = device.adapter_info();
            *named.borrow_mut() = format!("{} ({:?})", info.name, info.backend);
        }
        (RenderingState::AfterRendering, _) => to.borrow_mut().push(Instant::now()),
        _ => {}
    });
    let ui = window(material)?;
    run(async move {
        let say = |name: &str, value: f64| println!("{name}\t{value:.3}");
        millis(500).await;
        say("01 Bộ nhớ riêng trước khi mở, MB", private_memory());

        for time in 1..=5 {
            frames.borrow_mut().clear();
            let start = Instant::now();
            ui.show()?;
            while frames.borrow().is_empty() {
                if start.elapsed() > Duration::from_secs(20) {
                    return Err("the window does not draw".into());
                }
                millis(1).await;
            }
            let took = (frames.borrow()[0] - start).as_secs_f64() * 1000.;
            match time {
                1 => say("02 Mở lần đầu, ms", took),
                5 => say("03 Mở lần thứ năm, ms", took),
                _ => {}
            }
            millis(1000).await;
            if time < 5 {
                ui.hide()?;
                millis(300).await;
            }
        }
        say("04 Bộ nhớ riêng khi đang mở, MB", private_memory());

        // Every frame counts, also where nothing moves.
        let moving = Rc::new(Timer::default());
        let weak = ui.as_weak();
        moving.start(
            slint::TimerMode::Repeated,
            Duration::from_millis(1),
            move || {
                if let Some(ui) = weak.upgrade() {
                    ui.window().request_redraw();
                }
            },
        );
        for (names, pages) in [
            (
                [
                    "05 Đổi chế độ, trung vị, ms",
                    "06 Đổi chế độ, 1% chậm nhất, ms",
                    "07 Đổi chế độ, số lần quá 34 ms",
                    "08 Đổi chế độ, CPU, ms mỗi giây",
                ],
                false,
            ),
            (
                [
                    "09 Đổi trang, trung vị, ms",
                    "10 Đổi trang, 1% chậm nhất, ms",
                    "11 Đổi trang, số lần quá 34 ms",
                    "12 Đổi trang, CPU, ms mỗi giây",
                ],
                true,
            ),
        ] {
            ui.set_page(0);
            millis(500).await;
            frames.borrow_mut().clear();
            let (start, busy) = (Instant::now(), processor_time());
            let mut step = 0;
            while start.elapsed() < Duration::from_secs(7) {
                step += 1;
                if pages {
                    ui.set_page([0, 9, 4, 5][step % 4]);
                } else {
                    ui.set_mode((step % 3) as i32);
                }
                millis(350).await;
            }
            let busy = (processor_time() - busy) / start.elapsed().as_secs_f64();
            let mut gaps: Vec<f64> = frames
                .borrow()
                .windows(2)
                .map(|two| (two[1] - two[0]).as_secs_f64() * 1000.)
                .collect();
            gaps.sort_by(f64::total_cmp);
            say(names[0], at(&gaps, 0.5));
            say(names[1], at(&gaps, 0.99));
            say(
                names[2],
                gaps.iter().filter(|gap| **gap > 34.).count() as f64,
            );
            say(names[3], busy);
        }
        moving.stop();
        ui.set_page(0);
        ui.set_mode(0);
        millis(2000).await;

        let busy = processor_time();
        sleep(Duration::from_secs(20)).await;
        say(
            "13 CPU trong 20 giây lúc nghỉ, cửa sổ mở, ms",
            processor_time() - busy,
        );
        ui.hide()?;
        let closed = Instant::now();
        millis(1000).await;
        println!("card\t{}", card.borrow());
        say("18 Số hình do card vẽ", on_card::drawn().into());
        println!("{RESTS}");
        std::io::stdout().flush()?;
        let busy = processor_time();
        sleep(Duration::from_secs(20)).await;
        say(
            "14 CPU trong 20 giây lúc nghỉ, đã đóng, ms",
            processor_time() - busy,
        );
        for (name, seconds) in [
            ("15 Bộ nhớ riêng 1 phút sau khi đóng, MB", 60),
            ("16 Bộ nhớ riêng 4 phút sau khi đóng, MB", 240),
        ] {
            if seconds <= after {
                sleep(Duration::from_secs(seconds).saturating_sub(closed.elapsed())).await;
                say(name, private_memory());
            }
        }
        Ok(())
    })
}

/// Memory that only this process has, in MB.
#[cfg(windows)]
fn private_memory() -> f64 {
    use windows_sys::Win32::System::ProcessStatus::{
        K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
    };
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    // SAFETY: plain numbers, and the size says how many there is room for.
    unsafe {
        let mut memory: PROCESS_MEMORY_COUNTERS_EX = std::mem::zeroed();
        let size = std::mem::size_of_val(&memory) as u32;
        let to = (&raw mut memory).cast::<PROCESS_MEMORY_COUNTERS>();
        if K32GetProcessMemoryInfo(GetCurrentProcess(), to, size) == 0 {
            return f64::NAN;
        }
        memory.PrivateUsage as f64 / f64::from(1 << 20)
    }
}
#[cfg(not(windows))]
fn private_memory() -> f64 {
    let all = std::fs::read_to_string("/proc/self/smaps_rollup").unwrap_or_default();
    let of = |name| {
        let line = all.lines().find_map(|line| line.strip_prefix(name))?;
        line.split_whitespace().next()?.parse::<f64>().ok()
    };
    of("Private_Dirty:").unwrap_or(f64::NAN) / 1024.
}

/// Processor time of this process so far, in milliseconds.
#[cfg(windows)]
fn processor_time() -> f64 {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
    // SAFETY: four places for four times.
    unsafe {
        let mut times: [FILETIME; 4] = std::mem::zeroed();
        let [made, gone, kernel, user] = &mut times;
        if GetProcessTimes(GetCurrentProcess(), made, gone, kernel, user) == 0 {
            return f64::NAN;
        }
        let millis = |time: &FILETIME| {
            (f64::from(time.dwHighDateTime) * 4_294_967_296. + f64::from(time.dwLowDateTime)) / 1e4
        };
        millis(kernel) + millis(user)
    }
}
#[cfg(not(windows))]
fn processor_time() -> f64 {
    let all = std::fs::read_to_string("/proc/self/stat").unwrap_or_default();
    // After the name, which may have spaces: ticks of 10 ms.
    let ticks = all.rsplit(')').next().map(|rest| {
        let rest: Vec<f64> = rest
            .split_whitespace()
            .map(|word| word.parse().unwrap_or(0.))
            .collect();
        rest.get(11).unwrap_or(&0.) + rest.get(12).unwrap_or(&0.)
    });
    ticks.unwrap_or(0.) * 10.
}
