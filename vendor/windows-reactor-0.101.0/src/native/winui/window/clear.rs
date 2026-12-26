// Narrow Clear implementation. The WinUI interface takes the Windows.UI (not
// Microsoft.UI) CompositionBrush; the IIDs and ABI below match Windows metadata.
use super::native;
use core::ffi::c_void;
use windows_core::{HRESULT, IInspectable, Interface, Result};

type Raw = *mut c_void;
windows_core::imp::define_winrt_interface!(
    IBackdropTarget,
    IBackdropTarget_Vtbl,
    0x397dafe4_b6c2_5bb9_951d_f5707de8b7bc
);
#[repr(C)]
pub struct IBackdropTarget_Vtbl {
    base__: windows_core::IInspectable_Vtbl,
    get: usize,
    set: unsafe extern "system" fn(Raw, Raw) -> HRESULT,
}
windows_core::imp::define_winrt_interface!(
    IOsCompositor,
    IOsCompositor_Vtbl,
    0xb403ca50_7f8c_4e83_985f_cc45060036d8
);
#[repr(C)]
pub struct IOsCompositor_Vtbl {
    base__: windows_core::IInspectable_Vtbl,
    create_animation: usize,
    create_brush: usize,
    create_color_brush: unsafe extern "system" fn(Raw, native::Color, *mut Raw) -> HRESULT,
}
windows_core::imp::define_winrt_interface!(
    IOsBrush,
    IOsBrush_Vtbl,
    0xab0d7608_30c0_40e9_b568_b60a6bd1fb46
);
#[repr(C)]
pub struct IOsBrush_Vtbl {
    base__: windows_core::IInspectable_Vtbl,
}
struct OsCompositor;
impl windows_core::RuntimeName for OsCompositor {
    const NAME: &'static str = "Windows.UI.Composition.Compositor";
}

// Windows.UI.Composition uses the OS dispatcher queue, not WinUI's
// Microsoft.UI.Dispatching queue. Retain a controller for the UI thread.
windows_core::imp::define_winrt_interface!(
    IOsQueueStatics,
    IOsQueueStatics_Vtbl,
    0xa96d83d7_9371_4517_9245_d0824ac12c74
);
#[repr(C)]
pub struct IOsQueueStatics_Vtbl {
    base__: windows_core::IInspectable_Vtbl,
    get_for_current_thread: unsafe extern "system" fn(Raw, *mut Raw) -> HRESULT,
}
struct OsQueue;
impl windows_core::RuntimeName for OsQueue {
    const NAME: &'static str = "Windows.System.DispatcherQueue";
}
#[repr(C)]
struct QueueOptions {
    size: u32,
    thread_type: i32,
    apartment_type: i32,
}
windows_core::link!("CoreMessaging.dll" "system" fn CreateDispatcherQueueController(options: QueueOptions, controller: *mut Raw) -> HRESULT);
thread_local! {
    static OS_QUEUE_CONTROLLER: std::cell::RefCell<Option<IInspectable>> =
        const { std::cell::RefCell::new(None) };
}
fn ensure_os_queue() -> Result<()> {
    OS_QUEUE_CONTROLLER.with(|slot| {
        let factory = windows_core::factory::<OsQueue, IOsQueueStatics>()?;
        let mut queue = core::ptr::null_mut();
        unsafe { (factory.vtable().get_for_current_thread)(factory.as_raw(), &mut queue).ok()? };
        if !queue.is_null() {
            drop(unsafe { IInspectable::from_raw(queue) });
            return Ok(());
        }
        let mut controller = core::ptr::null_mut();
        unsafe {
            CreateDispatcherQueueController(
                QueueOptions {
                    size: size_of::<QueueOptions>() as u32,
                    thread_type: 2,    // DQTYPE_THREAD_CURRENT
                    apartment_type: 2, // DQTAT_COM_STA
                },
                &mut controller,
            )
            .ok()?;
            *slot.borrow_mut() = Some(IInspectable::from_raw(controller));
        }
        Ok(())
    })
}

#[repr(C)]
struct BlurBehind {
    flags: u32,
    enable: i32,
    region: Raw,
    transition_maximized: i32,
}
#[repr(C)]
struct Margins {
    left: i32,
    right: i32,
    top: i32,
    bottom: i32,
}
type Subclass = unsafe extern "system" fn(Raw, u32, usize, isize, usize, usize) -> isize;
windows_core::link!("dwmapi.dll" "system" fn DwmEnableBlurBehindWindow(hwnd: Raw, blur: *const BlurBehind) -> HRESULT);
windows_core::link!("dwmapi.dll" "system" fn DwmExtendFrameIntoClientArea(hwnd: Raw, margins: *const Margins) -> HRESULT);
windows_core::link!("gdi32.dll" "system" fn CreateRectRgn(left: i32, top: i32, right: i32, bottom: i32) -> Raw);
windows_core::link!("gdi32.dll" "system" fn DeleteObject(object: Raw) -> i32);
windows_core::link!("gdi32.dll" "system" fn GetStockObject(index: i32) -> Raw);
windows_core::link!("user32.dll" "system" fn GetClientRect(hwnd: Raw, rect: *mut native::RECT) -> i32);
windows_core::link!("user32.dll" "system" fn FillRect(dc: Raw, rect: *const native::RECT, brush: Raw) -> i32);
windows_core::link!("user32.dll" "system" fn InvalidateRect(hwnd: Raw, rect: *const native::RECT, erase: i32) -> i32);
windows_core::link!("comctl32.dll" "system" fn SetWindowSubclass(hwnd: Raw, proc: Subclass, id: usize, data: usize) -> i32);
windows_core::link!("comctl32.dll" "system" fn RemoveWindowSubclass(hwnd: Raw, proc: Subclass, id: usize) -> i32);
windows_core::link!("comctl32.dll" "system" fn DefSubclassProc(hwnd: Raw, msg: u32, w: usize, l: isize) -> isize);

// Cino UI ClearGlass (WCA_ACCENT_POLICY / ACCENT_ENABLE_BLURBEHIND).
// Keep the existing WinUI transparent brush/per-pixel alpha; only the
// main/welcome request the unbiased DWM desktop blur. Tray stays Clear.
#[repr(C)]
struct AccentPolicy {
    state: i32,
    flags: i32,
    gradient: u32,
    animation: i32,
}
#[repr(C)]
struct CompositionAttribute {
    attrib: u32,
    data: Raw,
    size: usize,
}
windows_core::link!("kernel32.dll" "system" fn GetModuleHandleW(name:*const u16) -> Raw);
windows_core::link!("kernel32.dll" "system" fn GetProcAddress(module:Raw, name:*const u8) -> Raw);
unsafe fn accent(hwnd: Raw, enabled: bool) -> Result<()> {
    type SetWca = unsafe extern "system" fn(Raw, *mut CompositionAttribute) -> i32;
    let lib: Vec<u16> = "user32.dll\0".encode_utf16().collect();
    let module = unsafe { GetModuleHandleW(lib.as_ptr()) };
    if module.is_null() {
        return Err(windows_core::Error::from_thread());
    }
    let proc = unsafe { GetProcAddress(module, c"SetWindowCompositionAttribute".as_ptr().cast()) };
    if proc.is_null() {
        return Err(windows_core::Error::from_thread());
    }
    let call: SetWca = unsafe { core::mem::transmute(proc) };
    let mut policy = AccentPolicy {
        state: if enabled { 3 } else { 0 },
        flags: 0,
        gradient: 0,
        animation: 0,
    };
    let mut data = CompositionAttribute {
        attrib: 19,
        data: (&mut policy as *mut AccentPolicy).cast(),
        size: size_of::<AccentPolicy>(),
    };
    if unsafe { call(hwnd, &mut data) } == 0 {
        Err(windows_core::Error::from_thread())
    } else {
        Ok(())
    }
}
const SUBCLASS_ID: usize = 0x434c4541;
unsafe fn configure(hwnd: Raw, enable: bool, glass: bool) -> Result<()> {
    let disable = if !enable && glass {
        unsafe { accent(hwnd, false) }
    } else {
        Ok(())
    };
    let mut region = core::ptr::null_mut();
    if enable {
        unsafe {
            DwmExtendFrameIntoClientArea(
                hwnd,
                &Margins {
                    left: 0,
                    right: 0,
                    top: 0,
                    bottom: 0,
                },
            )
            .ok()?;
            region = CreateRectRgn(-2, -2, -1, -1);
        }
        if region.is_null() {
            return Err(windows_core::Error::from_thread());
        }
    }
    let result = unsafe {
        DwmEnableBlurBehindWindow(
            hwnd,
            &BlurBehind {
                flags: if enable { 3 } else { 1 },
                enable: i32::from(enable),
                region,
                transition_maximized: 0,
            },
        )
        .ok()
    };
    if !region.is_null() {
        unsafe {
            DeleteObject(region);
        }
    }
    if enable && glass {
        result.and_then(|_| unsafe { accent(hwnd, true) })
    } else {
        result.and(disable)
    }
}

unsafe extern "system" fn clear_proc(
    hwnd: Raw,
    msg: u32,
    w: usize,
    l: isize,
    _: usize,
    glass: usize,
) -> isize {
    // Paint HWND background black (zero alpha); XAML text/content are separate.
    if msg == 0x0014 {
        let mut rect = native::RECT::default();
        if unsafe { GetClientRect(hwnd, &mut rect) } != 0 {
            unsafe {
                FillRect(w as Raw, &rect, GetStockObject(4));
            }
            return 1;
        }
    } else if msg == 0x031e {
        let _ = unsafe { configure(hwnd, true, glass != 0) };
    } else if msg == 0x0082 {
        unsafe {
            RemoveWindowSubclass(hwnd, clear_proc, SUBCLASS_ID);
        }
    }
    unsafe { DefSubclassProc(hwnd, msg, w, l) }
}

pub(super) struct ClearBackdrop {
    target: IBackdropTarget,
    _compositor: IOsCompositor,
    _brush: IOsBrush,
    hwnd: Raw,
    glass: bool,
}
impl ClearBackdrop {
    pub(super) fn attach(window: &native::Window, hwnd: Raw, glass: bool) -> Result<Self> {
        ensure_os_queue()?;
        let target = window.cast::<IBackdropTarget>()?;
        let factory = windows_core::factory::<OsCompositor, windows_core::imp::IGenericFactory>()?;
        let compositor = factory.ActivateInstance::<IOsCompositor>()?;
        let mut raw = core::ptr::null_mut();
        let color = native::Color {
            a: 0,
            r: 0,
            g: 0,
            b: 0,
        };
        unsafe {
            (compositor.vtable().create_color_brush)(compositor.as_raw(), color, &mut raw).ok()?;
        }
        let color_brush = unsafe { IInspectable::from_raw(raw) };
        let brush = color_brush.cast::<IOsBrush>()?;
        unsafe {
            if let Err(e) = configure(hwnd, true, glass) {
                let _ = configure(hwnd, false, glass);
                return Err(e);
            }
            if SetWindowSubclass(hwnd, clear_proc, SUBCLASS_ID, usize::from(glass)) == 0 {
                let _ = configure(hwnd, false, glass);
                return Err(windows_core::Error::from_thread());
            }
            if let Err(error) = (target.vtable().set)(target.as_raw(), brush.as_raw()).ok() {
                RemoveWindowSubclass(hwnd, clear_proc, SUBCLASS_ID);
                let _ = configure(hwnd, false, glass);
                return Err(error);
            }
            InvalidateRect(hwnd, core::ptr::null(), 1);
        }
        Ok(Self {
            target,
            _compositor: compositor,
            _brush: brush,
            hwnd,
            glass,
        })
    }
    pub(super) fn detach(self) -> Result<()> {
        unsafe {
            RemoveWindowSubclass(self.hwnd, clear_proc, SUBCLASS_ID);
            let result =
                (self.target.vtable().set)(self.target.as_raw(), core::ptr::null_mut()).ok();
            let dwm = configure(self.hwnd, false, self.glass);
            InvalidateRect(self.hwnd, core::ptr::null(), 1);
            result.and(dwm)
        }
    }
}
