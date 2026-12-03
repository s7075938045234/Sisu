//! macOSin natiivin ikkunan ja tapahtumasilmukan käynnistys.
//! Ikkuna näyttää Loimun rasteroiman pikselipinnan; mukana ei ole
//! selainmoottoria eikä web-näkymää.

#[cfg(target_os = "macos")]
mod macos {
    use crate::sovellus::Sovellus;
    use block2::RcBlock;
    use objc2::rc::Retained;
    use objc2::runtime::{NSObject, ProtocolObject};
    use objc2::{define_class, msg_send, sel, AnyThread, MainThreadMarker, MainThreadOnly};
    use objc2_app_kit::{
        NSApplication, NSApplicationActivationPolicy, NSBackingStoreType, NSImage, NSMenu,
        NSMenuItem, NSView, NSWindow, NSWindowDelegate, NSWindowStyleMask,
    };
    use objc2_core_graphics::{
        CGBitmapInfo, CGColorRenderingIntent, CGColorSpace, CGDataProvider, CGImage,
        CGImageAlphaInfo, CGImageByteOrderInfo,
    };
    use objc2_foundation::{NSNotification, NSObjectProtocol, NSPoint, NSRect, NSSize, NSString};
    use std::ffi::c_void;
    use std::ptr;
    use std::sync::{Mutex, OnceLock};
    use tiny_skia::Pixmap;

    struct IkkunaTila {
        sovellus: Sovellus,
        pixmap: Pixmap,
        skaala: f32,
    }

    static TILA: OnceLock<Mutex<IkkunaTila>> = OnceLock::new();

    fn tila() -> &'static Mutex<IkkunaTila> {
        TILA.get().expect("Loimu-ikkunan tila puuttuu")
    }

    define_class!(
        #[unsafe(super(NSView))]
        #[name = "LoimuNakyma"]
        struct LoimuNakyma;

        impl LoimuNakyma {
            #[unsafe(method(acceptsFirstResponder))]
            fn hyvaksy_ensimmainen_vastaaja(&self) -> bool {
                true
            }

            #[unsafe(method(drawRect:))]
            fn piirra(&self, _dirty: NSRect) {
                let Ok(mut t) = tila().lock() else { return };
                let b = self.bounds();
                let skaala = self
                    .window()
                    .map(|w| w.backingScaleFactor() as f32)
                    .unwrap_or(1.0)
                    .max(1.0);
                t.sovellus.muuta_koko(b.size.width as f32, b.size.height as f32);
                let haluttu_w = (b.size.width as f32 * skaala).round().max(1.0) as u32;
                let haluttu_h = (b.size.height as f32 * skaala).round().max(1.0) as u32;
                let pinta_uusi = t.pixmap.width() != haluttu_w || t.pixmap.height() != haluttu_h;
                if pinta_uusi {
                    if let Some(p) = Pixmap::new(haluttu_w, haluttu_h) {
                        t.pixmap = p;
                    }
                }
                t.skaala = skaala;
                let raja = if pinta_uusi {
                    None
                } else {
                    t.sovellus.likainen_alue()
                }
                .or_else(|| {
                    Some(crate::asettelu::Suorakaide::uusi(
                        0.0,
                        0.0,
                        b.size.width as f32,
                        b.size.height as f32,
                    ))
                });
                let IkkunaTila { sovellus, pixmap, .. } = &mut *t;
                if sovellus.piirrä_alue(pixmap, skaala, raja).is_err() { return; }
                sovellus.kuittaa_likainen();
                let Some(cs) = CGColorSpace::new_device_rgb() else { return };
                let data = t.pixmap.data();
                let Some(provider) = (unsafe {
                    CGDataProvider::with_data(
                        ptr::null_mut(),
                        data.as_ptr() as *const c_void,
                        data.len(),
                        None,
                    )
                }) else {
                    return;
                };
                let info = CGBitmapInfo(
                    CGImageAlphaInfo::PremultipliedLast.0 | CGImageByteOrderInfo::Order32Big.0,
                );
                let Some(img) = (unsafe {
                    CGImage::new(
                        t.pixmap.width() as usize,
                        t.pixmap.height() as usize,
                        8,
                        32,
                        t.pixmap.width() as usize * 4,
                        Some(&cs),
                        info,
                        Some(&provider),
                        ptr::null(),
                        false,
                        CGColorRenderingIntent::RenderingIntentDefault,
                    )
                }) else {
                    return;
                };
                let nsimg = objc2_app_kit::NSImage::initWithCGImage_size(
                    NSImage::alloc(),
                    &img,
                    NSSize::new(b.size.width, b.size.height),
                );
                nsimg.drawInRect(b);
            }

            #[unsafe(method(mouseDown:))]
            fn hiiri_alas(&self, event: &objc2_app_kit::NSEvent) {
                let p = event.locationInWindow();
                let p = self.convertPoint_fromView(p, None);
                let b = self.bounds();
                let y = b.size.height - p.y;
                if let Ok(mut t) = tila().lock() {
                    t.sovellus.klikkaa(p.x as f32, y as f32);
                }
                self.setNeedsDisplay(true);
            }

            #[unsafe(method(keyDown:))]
            fn nappain(&self, event: &objc2_app_kit::NSEvent) {
                let koodi = event.keyCode();
                let merkit = event.characters();
                let merkit = merkit.as_deref().map(|s| s.to_string());
                if let Ok(mut t) = tila().lock() {
                    t.sovellus.näppäin(merkit.as_deref(), koodi);
                }
                self.setNeedsDisplay(true);
            }
        }
    );

    define_class!(
        #[unsafe(super(NSObject))]
        #[thread_kind = MainThreadOnly]
        #[name = "LoimuIkkunavastaava"]
        struct Ikkunavastaava;

        unsafe impl NSObjectProtocol for Ikkunavastaava {}

        unsafe impl NSWindowDelegate for Ikkunavastaava {
            #[unsafe(method(windowWillClose:))]
            fn sulkeutuu(&self, _ilmoitus: &NSNotification) {
                if let Some(mtm) = MainThreadMarker::new() {
                    let app = NSApplication::sharedApplication(mtm);
                    app.terminate(None);
                }
            }
        }
    );

    impl Ikkunavastaava {
        fn uusi(mtm: MainThreadMarker) -> Retained<Self> {
            let this: Retained<Self> = unsafe { msg_send![Self::alloc(mtm), init] };
            this
        }
    }

    fn asenna_valikko(app: &NSApplication, mtm: MainThreadMarker) {
        let valikko = NSMenu::new(mtm);
        let sovellus_nimi = NSString::from_str("Loimu");
        let sovellus_valikko = NSMenu::initWithTitle(NSMenu::alloc(mtm), &sovellus_nimi);
        let lopeta = unsafe {
            NSMenuItem::initWithTitle_action_keyEquivalent(
                NSMenuItem::alloc(mtm),
                &NSString::from_str("Lopeta Loimu"),
                Some(sel!(terminate:)),
                &NSString::from_str("q"),
            )
        };
        sovellus_valikko.addItem(&lopeta);
        let paa = NSMenuItem::new(mtm);
        paa.setSubmenu(Some(&sovellus_valikko));
        valikko.addItem(&paa);
        app.setMainMenu(Some(&valikko));
    }

    pub fn käynnistä(sovellus: Sovellus) {
        let mtm = MainThreadMarker::new().expect("Loimu vaatii pääsäikeen");
        let koko = (sovellus.leveys.max(640.0), sovellus.korkeus.max(480.0));
        let pixmap = Pixmap::new(koko.0 as u32, koko.1 as u32).expect("pikselipinta");
        let _ = TILA.set(Mutex::new(IkkunaTila {
            sovellus,
            pixmap,
            skaala: 1.0,
        }));

        let app = NSApplication::sharedApplication(mtm);
        app.setActivationPolicy(NSApplicationActivationPolicy::Regular);
        asenna_valikko(&app, mtm);

        let rect = NSRect::new(
            NSPoint::new(120.0, 120.0),
            NSSize::new(koko.0 as f64, koko.1 as f64),
        );
        let tyyli = NSWindowStyleMask::Titled
            | NSWindowStyleMask::Closable
            | NSWindowStyleMask::Miniaturizable
            | NSWindowStyleMask::Resizable;
        let ikkuna = unsafe {
            NSWindow::initWithContentRect_styleMask_backing_defer(
                NSWindow::alloc(mtm),
                rect,
                tyyli,
                NSBackingStoreType::Buffered,
                false,
            )
        };
        ikkuna.setTitle(&NSString::from_str(&format!("{} — Loimu", {
            let t = tila().lock().unwrap();
            t.sovellus.ohjelma.kentta.nimi.clone()
        })));
        ikkuna.setMinSize(NSSize::new(640.0, 480.0));
        let näkymä: Retained<LoimuNakyma> =
            unsafe { msg_send![LoimuNakyma::alloc(mtm), initWithFrame: rect] };
        ikkuna.setContentView(Some(&näkymä));
        let vastaava = Ikkunavastaava::uusi(mtm);
        let protokolla: &ProtocolObject<dyn NSWindowDelegate> =
            ProtocolObject::from_ref(&*vastaava);
        ikkuna.setDelegate(Some(protokolla));
        std::mem::forget(vastaava);
        ikkuna.center();
        ikkuna.makeKeyAndOrderFront(None);
        ikkuna.makeFirstResponder(Some(&näkymä));
        app.activate();

        if let Ok(mut t) = tila().lock() {
            t.sovellus.aloita();
        }

        let heikko_nakyma = näkymä.clone();
        let ajastin = RcBlock::new(
            move |_ajastin: std::ptr::NonNull<objc2_foundation::NSTimer>| {
                let (muuttui, alue) = if let Ok(mut t) = tila().lock() {
                    let muuttui = t.sovellus.poll();
                    let alue = if muuttui {
                        t.sovellus.likainen_alue()
                    } else {
                        None
                    };
                    (muuttui, alue)
                } else {
                    (false, None)
                };
                if let Some(a) = alue {
                    let b = heikko_nakyma.bounds();
                    let rect = NSRect::new(
                        NSPoint::new(a.x as f64, b.size.height - (a.y + a.korkeus) as f64),
                        NSSize::new(a.leveys as f64, a.korkeus as f64),
                    );
                    heikko_nakyma.setNeedsDisplayInRect(rect);
                } else if muuttui {
                    heikko_nakyma.setNeedsDisplay(true);
                }
            },
        );
        let _ajastin = unsafe {
            objc2_foundation::NSTimer::scheduledTimerWithTimeInterval_repeats_block(
                0.08, true, &ajastin,
            )
        };

        app.run();
    }
}

#[cfg(target_os = "macos")]
pub fn käynnistä(sovellus: crate::sovellus::Sovellus) {
    macos::käynnistä(sovellus);
}

#[cfg(not(target_os = "macos"))]
pub fn käynnistä(_sovellus: crate::sovellus::Sovellus) {
    eprintln!("Loimu-ikkuna on toistaiseksi toteutettu macOSille.");
}
