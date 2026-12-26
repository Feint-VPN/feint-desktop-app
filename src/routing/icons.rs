//! Fetch only visible executable icons, off the window thread.
use crate::ui::prelude::*;
#[cfg(windows)]
use std::ptr::null_mut;
use std::{
    path::PathBuf,
    sync::{Arc, mpsc},
};
#[cfg(windows)]
use windows_sys::Win32::{
    Foundation::CloseHandle,
    Graphics::Gdi::*,
    System::Threading::{
        OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
    },
    UI::{Shell::ExtractIconExW, WindowsAndMessaging::*},
};
use zgx::image::ImageData;
type Icon = Arc<ImageData>;
#[derive(Clone)]
pub enum Source {
    #[cfg(windows)]
    Pid(u32),
    File(PathBuf),
}
type Request = (Source, futures_channel::oneshot::Sender<Option<Icon>>);
#[derive(Clone)]
pub struct Icons(mpsc::SyncSender<Request>);
impl Icons {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::sync_channel::<Request>(8);
        let _ = std::thread::Builder::new()
            .name("file-icons".into())
            .spawn(move || {
                for (source, reply) in rx {
                    if !reply.is_canceled() {
                        let _ = reply.send(extract(source));
                    }
                }
            });
        Self(tx)
    }
    pub fn view(&self, source: Option<Source>, size: f32) -> View {
        let Some(source) = source else {
            return icon("desktop", DIM, size);
        };
        let tx = self.0.clone();
        component(move |cx| {
            let (send, recv) = futures_channel::oneshot::channel();
            let ready = cx.state(false);
            let image = std::rc::Rc::new(std::cell::RefCell::new(None));
            if tx.try_send((source, send)).is_ok() {
                let pixels = image.clone();
                let loaded = ready.clone();
                cx.tasks().spawn(async move {
                    if let Ok(Some(value)) = recv.await {
                        pixels.replace(Some(value));
                        loaded.set(true);
                    }
                });
            }
            morph(
                move || ready.get(),
                move |_, _| {
                    if let Some(value) = image.borrow().clone() {
                        zgx::compose::image("", value).size(size, size)
                    } else {
                        icon("desktop", DIM, size)
                    }
                },
            )
        })
    }
}
#[cfg(unix)]
fn extract(Source::File(path): Source) -> Option<Icon> {
    let data = super::programs::artwork(&path)?;
    let mut image = image::ImageReader::new(std::io::Cursor::new(data))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(512);
    limits.max_image_height = Some(512);
    image.limits(limits);
    let rgba = image
        .decode()
        .ok()?
        .resize_exact(36, 36, image::imageops::FilterType::Triangle)
        .into_rgba8();
    ImageData::new(36, 36, rgba.into_raw()).ok().map(Arc::new)
}
#[cfg(windows)]
fn extract(source: Source) -> Option<Icon> {
    use std::os::windows::ffi::OsStrExt;
    // SAFETY: path is a terminated local UTF-16 buffer, no executable is
    // launched. Each process, image, DC and bitmap handle has one owner.
    unsafe {
        let path = match source {
            Source::File(p) => p.as_os_str().encode_wide().chain([0]).collect::<Vec<_>>(),
            Source::Pid(pid) => {
                let proc = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
                if proc.is_null() {
                    return None;
                }
                let mut buf = vec![0u16; 32768];
                let mut len = buf.len() as u32 - 1;
                let ok = QueryFullProcessImageNameW(proc, 0, buf.as_mut_ptr(), &mut len);
                CloseHandle(proc);
                if ok == 0 {
                    return None;
                }
                buf.truncate(len as usize + 1);
                buf
            }
        };
        if path.get(1) != Some(&(b':' as u16)) {
            return None;
        }
        let mut handle = null_mut();
        if ExtractIconExW(path.as_ptr(), 0, &mut handle, null_mut(), 1) != 1 || handle.is_null() {
            return None;
        }
        let dc = CreateCompatibleDC(null_mut());
        if dc.is_null() {
            DestroyIcon(handle);
            return None;
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: 32,
                biHeight: -32,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = null_mut();
        let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        let mut pixels = None;
        if !bitmap.is_null() {
            let old = SelectObject(dc, bitmap);
            if !old.is_null() && !bits.is_null() {
                std::ptr::write_bytes(bits.cast::<u8>(), 0, 4096);
                if DrawIconEx(dc, 0, 0, handle, 32, 32, 0, null_mut(), DI_NORMAL) != 0
                    && GdiFlush() != 0
                {
                    let mut data = std::slice::from_raw_parts(bits.cast::<u8>(), 4096).to_vec();
                    let mut visible = false;
                    for p in data.chunks_exact_mut(4) {
                        p.swap(0, 2);
                        visible |= p[3] > 0;
                    }
                    if visible {
                        pixels = ImageData::new_premultiplied(32, 32, data)
                            .ok()
                            .map(Arc::new);
                    }
                }
                SelectObject(dc, old);
            }
            DeleteObject(bitmap);
        }
        DeleteDC(dc);
        DestroyIcon(handle);
        pixels
    }
}
