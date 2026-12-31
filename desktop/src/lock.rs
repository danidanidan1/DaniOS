//! The picture on the lock screen: the same sky and waves as the desktop, drawn once per theme. Locking itself, password and all, stays with Windows.
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use windows::core::{s, HSTRING, Result};
use windows::Storage::StorageFile;
use windows::System::UserProfile::LockScreen;
use windows::Win32::Foundation::{GENERIC_WRITE, HMODULE};
use windows::Win32::Graphics::{Direct3D::*, Direct3D11::*, Dxgi::Common::*, Imaging::*};
use windows::Win32::System::Com::*;

/// Draws one still picture of the background and saves it as PNG.
pub unsafe fn picture(file: &str, size: (u32, u32)) -> Result<()> { still(file, size, crate::look::get().snow && !crate::look::quick()) }
pub unsafe fn still(file: &str, (w, h): (u32, u32), snow: bool) -> Result<()> {
    let (mut dev, mut ctx) = (None, None); D3D11CreateDevice(None, crate::hard::driver(), HMODULE::default(), D3D11_CREATE_DEVICE_SINGLETHREADED, None, D3D11_SDK_VERSION, Some(&mut dev), None, Some(&mut ctx))?; let (dev, x) = (dev.unwrap(), ctx.unwrap());
    let mut d = D3D11_TEXTURE2D_DESC { Width: w, Height: h, MipLevels: 1, ArraySize: 1, Format: DXGI_FORMAT_B8G8R8A8_UNORM, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, Usage: D3D11_USAGE_DEFAULT, BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32, ..Default::default() };
    let (mut t, mut st, mut rtv, mut cb, mut vs, mut ps) = (None, None, None, None, None, None); dev.CreateTexture2D(&d, None, Some(&mut t))?; let t = t.unwrap(); d.Usage = D3D11_USAGE_STAGING; d.BindFlags = 0; d.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32; dev.CreateTexture2D(&d, None, Some(&mut st))?; let st = st.unwrap();
    dev.CreateRenderTargetView(&t, None, Some(&mut rtv))?; dev.CreateBuffer(&D3D11_BUFFER_DESC { ByteWidth: 144, Usage: D3D11_USAGE_DEFAULT, BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32, ..Default::default() }, None, Some(&mut cb))?; let cb = cb.unwrap();
    dev.CreateVertexShader(&crate::wall::code(s!("vs"), s!("vs_4_0"))?, None, Some(&mut vs))?; dev.CreatePixelShader(&crate::wall::code(s!("ps"), s!("ps_4_0"))?, None, Some(&mut ps))?;
    let l = crate::look::get(); let mut a = [0f32; 36]; a[..8].copy_from_slice(&[w as f32, h as f32, 21.0, 0.12, 0.0, 0.0, 40.0, if snow { crate::widgets::snow() } else { 0.0 }]); a[8..].copy_from_slice(&crate::look::colours(&l)); x.UpdateSubresource(&cb, 0, None, a.as_ptr() as _, 0, 0);
    x.OMSetRenderTargets(Some(&[rtv]), None); x.RSSetViewports(Some(&[D3D11_VIEWPORT { Width: w as f32, Height: h as f32, MaxDepth: 1.0, ..Default::default() }])); x.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST); x.VSSetShader(vs.as_ref(), None); x.PSSetShader(ps.as_ref(), None); x.PSSetConstantBuffers(0, Some(&[Some(cb.clone())])); x.Draw(3, 0); x.CopyResource(&st, &t);
    let mut m = D3D11_MAPPED_SUBRESOURCE::default(); x.Map(&st, 0, D3D11_MAP_READ, 0, Some(&mut m))?; let mut px = Vec::with_capacity((w * h * 3) as usize); for y in 0..h as usize { for p in std::slice::from_raw_parts((m.pData as *const u8).add(y * m.RowPitch as usize), w as usize * 4).chunks_exact(4) { px.extend_from_slice(&p[..3]); } } x.Unmap(&st, 0);
    let f: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_ALL)?; let s = f.CreateStream()?; s.InitializeFromFilename(&HSTRING::from(file), GENERIC_WRITE.0)?; let e = f.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?; e.Initialize(&s, WICBitmapEncoderNoCache)?;
    let mut fr = None; let mut bag = None; e.CreateNewFrame(&mut fr, &mut bag)?; let fr = fr.unwrap(); fr.Initialize(None)?; fr.SetSize(w, h)?; let mut fmt = GUID_WICPixelFormat24bppBGR; fr.SetPixelFormat(&mut fmt)?; fr.WritePixels(h, w * 3, &px)?; fr.Commit()?; e.Commit()
}
static BUSY: AtomicBool = AtomicBool::new(false);
/// Brings the lock screen in line with the theme. The name of the last picture is remembered, so nothing happens when it already fits.
pub fn follow() { if !crate::flag("lock") || BUSY.swap(true, Relaxed) { return; } std::thread::spawn(|| { unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); } loop { let l = crate::look::get(); let snow = l.snow && !crate::look::quick() && crate::widgets::snow() > 0.0; let name = format!("lock-{}{}.png", l.theme, if snow { "-snow" } else { "" }); let mark = crate::conf().with_file_name("lock.txt");
        if std::fs::read_to_string(&mark).unwrap_or_default() == name { break; } let r = unsafe { apply(&name) }; let _ = std::fs::write(&mark, match &r { Ok(_) => name.clone(), Err(e) => format!("error {e:?}") }); if r.is_err() { break; } } BUSY.store(false, Relaxed); }); }
unsafe fn apply(name: &str) -> Result<()> { use windows::Win32::UI::WindowsAndMessaging::*; let f = crate::conf().with_file_name(name).to_string_lossy().to_string(); picture(&f, (GetSystemMetrics(SM_CXSCREEN).max(1920) as u32, GetSystemMetrics(SM_CYSCREEN).max(1080) as u32))?; keep_old()?; let s = StorageFile::GetFileFromPathAsync(&HSTRING::from(f.as_str()))?.get()?; LockScreen::SetImageFileAsync(&s)?.get()?; let _ = std::fs::remove_file(&f); Ok(()) }
/// The picture that was there before us is saved once, before the first change; without that copy nothing is changed.
fn keep_old() -> Result<()> { let f = crate::conf().with_file_name("lock-before.png"); if f.exists() { return Ok(()); } let s = LockScreen::GetImageStream()?; let n = s.Size()? as u32; let r = windows::Storage::Streams::DataReader::CreateDataReader(&s.GetInputStreamAt(0)?)?; r.LoadAsync(n)?.get()?; let mut b = vec![0u8; n as usize]; r.ReadBytes(&mut b)?; std::fs::write(&f, b).map_err(|_| windows::core::Error::from_win32()) }
