//! The test mode (DANI_TEST=<folder>): draws every page off screen with made-up data and saves PNG
//! files. No window is made and nothing is changed; only the read-only tweak list is asked from the script.
use crate::app::{Act, App, Ask, Checked, Overlay, Page, Progress, PAGES};
use crate::data::{self, Json, Run};
use crate::run::{self, End, Task};
use crate::sys::{Desk, Pc};
use crate::ui::Gfx;
use crate::words;
use std::path::Path;
use windows::core::{Result, HSTRING};
use windows::Win32::Foundation::{E_FAIL, GENERIC_WRITE};
use windows::Win32::Graphics::Direct2D::{Common::*, *};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_UNKNOWN;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::*;

fn demo(root: Option<std::path::PathBuf>, tweaks: &str, applied: bool) -> App {
    let mut a = App::new(0, root, false);
    a.pc = Pc { windows: "Windows 11 Home 25H2 (build 26200)".into(), ram_total: 15.9, ram_used: 4.2, processes: 132, cpu: "Intel Core i5-10400".into(), gpu: "NVIDIA GeForce GTX 1650".into() };
    a.desk = Desk { installed: applied, autostart: applied, has_dist: true, look_now: 2, has_look: true, has_no_tasks: true, tasks_now: true, has_browser: true, elevated: false };
    a.restore = Some(false);
    if let Some(t) = data::tweaks(tweaks) {
        a.set_tweaks(t);
    } else {
        a.list_error = Some("no list".into());
    }
    a.runs = Some(if applied { vec![Run { id: "20261229-181200".into(), profile: "Safe".into(), changes: 41, undone: 41, failed: 0, in_place: 0 }, Run { id: "20261231-154210".into(), profile: "Gaming".into(), changes: 47, undone: 0, failed: 1, in_place: 46 }] } else { vec![] });
    a
}

pub fn all(dir: &Path) -> Result<()> {
    std::fs::create_dir_all(dir).map_err(|_| windows::core::Error::from(E_FAIL))?;
    let root = run::find_root();
    let mut tweaks = String::new();
    if let Some(r) = &root {
        run::run(r, &Task::List, 0, &mut |s| tweaks = s.to_string());
    }
    // name, size of the window in logical points, scale
    let sizes: [(&str, f32, f32, f32); 3] = [("", 1084.0, 721.0, 1.0), ("-1366x768-150", 910.0, 473.0, 1.5), ("-tall", 1084.0, 1500.0, 1.0)];
    for ro in [false, true] {
        words::set_ro(ro);
        let lang = if ro { "ro" } else { "en" };
        for (suffix, width, height, scale) in sizes {
            let save = |name: &str, a: &mut App| picture(&dir.join(format!("{name}-{lang}{suffix}.png")), a, width, height, scale);
            for (i, page) in PAGES.iter().enumerate() {
                let mut a = demo(root.clone(), &tweaks, true);
                a.page = *page;
                a.drivers = Some("Every connected device has a working driver.\nAsking Windows Update for drivers ...\n  NVIDIA - Display - 32.0.15.6094, up to 650 MB\n  Realtek - Net - 10.68.615.2023, under 1 MB\nRun again with -Install as administrator to install them.\nGraphics card: NVIDIA GeForce GTX 1650, driver 32.0.15.6094. Newest game driver from NVIDIA".into());
                a.iso = "D:\\Downloads\\Win11_25H2_English_x64.iso".into();
                a.out = "D:\\Downloads\\DaniOS.iso".into();
                let m = |ram: u32, p: u32| Json::parse(&format!("{{\"ramInUseMB\":{ram},\"processes\":{p},\"threads\":{},\"servicesRunning\":{},\"diskUsedGB\":41.2,\"idleCpuPercent\":1.5}}", p * 14, p / 2));
                a.measured = [m(3900, 151), m(2900, 112)];
                let names = ["home", "optimize", "desktop", "drivers", "iso", "undo"];
                save(names[i], &mut a)?;
            }
            if suffix == "-tall" {
                continue;
            }
            let mut a = demo(root.clone(), &tweaks, false);
            save("home-clean", &mut a)?;
            a.blocked = true;
            a.focus = Some(Act::Quit);
            save("elevated", &mut a)?;
            a.blocked = false;
            a.focus = None;
            a.page = Page::Optimize;
            a.act(Act::Profile(3));
            a.focus = Some(Act::Profile(3));
            save("optimize-lite", &mut a)?;
            a.overlay = Some(Overlay::Ask(Ask::Apply));
            a.focus = Some(Act::Close);
            save("confirm", &mut a)?;
            a.overlay = Some(Overlay::Ask(Ask::Browser));
            a.remove_edge = true;
            save("browser", &mut a)?;
            a.overlay = Some(Overlay::Preview(data::whatif("start-suggestions - No suggestions and account nags in Start  [risk: none]\n  may break: Nothing.\n    change: registry HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\ContentDeliveryManager : SubscribedContent-338388Enabled: not set -> 0 (DWord)\n\n1 change(s) in 1 tweak(s).\n")));
            save("preview", &mut a)?;
            a.overlay = Some(Overlay::Progress(Progress { title: words::t(words::APPLY), text: "Run 20261231-154210, profile 'Safe'.\nSystem restore point created.\n  ok   start-suggestions: registry HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\ContentDeliveryManager : SubscribedContent-338388Enabled\n\nDone. 0 tweak(s) had a failure.".into(), end: Some(End::Code(0)), then: vec![], checked: Some(Checked::Run("20261231-154210".into(), 39, 40, 1)), task: Task::Apply { profile: 0, include: vec![], exclude: vec![] }, problems: false }));
            a.follow = true;
            save("done", &mut a)?;
        }
    }
    Ok(())
}

fn picture(path: &Path, a: &mut App, width: f32, height: f32, scale: f32) -> Result<()> {
    unsafe {
        let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let (pw, ph) = ((width * scale).round() as u32, (height * scale).round() as u32);
        let bitmap = wic.CreateBitmap(pw, ph, &GUID_WICPixelFormat32bppPBGRA, WICBitmapCacheOnLoad)?;
        let d2: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
        let p = D2D1_RENDER_TARGET_PROPERTIES { r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE, pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_UNKNOWN, alphaMode: D2D1_ALPHA_MODE_UNKNOWN }, dpiX: 96.0 * scale, dpiY: 96.0 * scale, ..Default::default() };
        let rt = d2.CreateWicBitmapRenderTarget(&bitmap, &p)?;
        let g = Gfx::new(&rt)?;
        rt.BeginDraw();
        pages::draw(a, &g, width, height);
        rt.EndDraw(None, None)?;
        let stream = wic.CreateStream()?;
        stream.InitializeFromFilename(&HSTRING::from(path.as_os_str()), GENERIC_WRITE.0)?;
        let enc = wic.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
        enc.Initialize(&stream, WICBitmapEncoderNoCache)?;
        let mut frame = None;
        enc.CreateNewFrame(&mut frame, std::ptr::null_mut())?;
        let frame = frame.ok_or(windows::core::Error::from(E_FAIL))?;
        frame.Initialize(None)?;
        frame.WriteSource(&bitmap, std::ptr::null())?;
        frame.Commit()?;
        enc.Commit()
    }
}
use crate::pages;

#[cfg(test)]
mod tests {
    use super::*;

    /// What can be clicked on a drawn page, and that a dialog shuts everything behind it.
    #[test]
    fn apply_flow() {
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap() };
        let list = r#"[{"id":"a","group":"apps","title":"A","why":"w","breaks":"b","risk":"medium","profiles":["Safe"],"actions":[{"type":"registry"}]},
            {"id":"b","group":"apps","title":"B","why":"w","breaks":"b","risk":"low","profiles":[],"actions":[{"type":"appx","name":"X"}]}]"#;
        let mut a = demo(None, list, false);
        a.page = Page::Optimize;
        let hits = |a: &mut App| {
            unsafe {
                let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).unwrap();
                let bitmap = wic.CreateBitmap(1084, 721, &GUID_WICPixelFormat32bppPBGRA, WICBitmapCacheOnLoad).unwrap();
                let d2: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None).unwrap();
                let rt = d2.CreateWicBitmapRenderTarget(&bitmap, &D2D1_RENDER_TARGET_PROPERTIES::default()).unwrap();
                let g = Gfx::new(&rt).unwrap();
                rt.BeginDraw();
                let h = pages::draw(a, &g, 1084.0, 721.0);
                rt.EndDraw(None, None).unwrap();
                h.into_iter().map(|h| h.a).collect::<Vec<_>>()
            }
        };
        let h = hits(&mut a);
        for need in [Act::Profile(0), Act::Profile(3), Act::Search, Act::Toggle(0), Act::Toggle(1), Act::Preview, Act::AskApply, Act::Lang] {
            assert!(h.contains(&need), "{need:?}");
        }
        assert_eq!(a.on, [true, false], "only the profile is preselected");
        a.act(Act::AskApply);
        let h = hits(&mut a);
        assert!(h.contains(&Act::Yes) && h.contains(&Act::Close) && h.contains(&Act::Toggle(0)));
        assert!(!h.iter().any(|x| matches!(x, Act::Go(_) | Act::AskApply | Act::Lang)));
        // the medium risk setting is left out right there: nothing selected, so no Yes
        a.act(Act::Toggle(0));
        assert!(!hits(&mut a).contains(&Act::Yes));
        a.act(Act::Close);
        assert!(a.overlay.is_none());
    }
}
