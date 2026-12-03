//! Fonttien lataus, tekstin mittaus ja ääriviivojen rasterointi.
//! Käytössä on järjestelmän fonttitiedostot ja ttf-parser. Loimu omistaa
//! tekstin asettelun, rivittyksen ja piirtokäskyjen muodostuksen.

use std::cell::RefCell;
use std::fs;
use tiny_skia::{Color, FillRule, Mask, Paint, Path, PathBuilder, Pixmap, Transform};

pub struct Fontti {
    face: ttf_parser::Face<'static>,
}

impl Fontti {
    fn lataa(polku: &str, perhe: &str, tyyli: &str) -> Option<Self> {
        let data: &'static [u8] = Box::leak(fs::read(polku).ok()?.into_boxed_slice());
        let maara = ttf_parser::fonts_in_collection(data).unwrap_or(1);
        for indeksi in 0..maara {
            let Ok(face) = ttf_parser::Face::parse(data, indeksi) else {
                continue;
            };
            let mut perhe_nimi = String::new();
            let mut tyyli_nimi = String::new();
            for nimi in face.names() {
                if nimi.name_id == 1 && perhe_nimi.is_empty() {
                    if let Some(s) = nimi.to_string() {
                        perhe_nimi = s;
                    }
                }
                if nimi.name_id == 2 && tyyli_nimi.is_empty() {
                    if let Some(s) = nimi.to_string() {
                        tyyli_nimi = s;
                    }
                }
            }
            if perhe_nimi.contains(perhe) && (tyyli_nimi == tyyli || tyyli_nimi.contains(tyyli)) {
                return Some(Self { face });
            }
        }
        None
    }

    fn lataa_indeksi(polku: &str, indeksi: u32) -> Option<Self> {
        let data: &'static [u8] = Box::leak(fs::read(polku).ok()?.into_boxed_slice());
        let face = ttf_parser::Face::parse(data, indeksi).ok()?;
        Some(Self { face })
    }

    fn on_glyyfi(&self, merkki: char) -> bool {
        self.face.glyph_index(merkki).is_some()
    }

    fn etäisyys(&self, merkki: char) -> f32 {
        self.face
            .glyph_index(merkki)
            .and_then(|g| self.face.glyph_hor_advance(g))
            .unwrap_or(0) as f32
            / self.face.units_per_em() as f32
    }

    fn ääriviiva(&self, merkki: char, koko: f32, x: f32, baseline: f32) -> Option<Path> {
        let glyph = self.face.glyph_index(merkki)?;
        let skaala = koko / self.face.units_per_em() as f32;
        let mut builder = PathBuilder::new();
        let mut polku = Polku {
            builder: &mut builder,
            skaala,
            x,
            baseline,
        };
        self.face.outline_glyph(glyph, &mut polku)?;
        builder.finish()
    }
}

struct Polku<'a> {
    builder: &'a mut PathBuilder,
    skaala: f32,
    x: f32,
    baseline: f32,
}

impl ttf_parser::OutlineBuilder for Polku<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        self.builder
            .move_to(self.x + x * self.skaala, self.baseline - y * self.skaala);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.builder
            .line_to(self.x + x * self.skaala, self.baseline - y * self.skaala);
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.builder.quad_to(
            self.x + x1 * self.skaala,
            self.baseline - y1 * self.skaala,
            self.x + x * self.skaala,
            self.baseline - y * self.skaala,
        );
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.builder.cubic_to(
            self.x + x1 * self.skaala,
            self.baseline - y1 * self.skaala,
            self.x + x2 * self.skaala,
            self.baseline - y2 * self.skaala,
            self.x + x * self.skaala,
            self.baseline - y * self.skaala,
        );
    }
    fn close(&mut self) {
        self.builder.close();
    }
}

pub struct Fontit {
    normaali: Fontti,
    vahva: Fontti,
    vara: Fontti,
    vara_vahva: Fontti,
}

thread_local! {
    static FONTIT: RefCell<Option<Fontit>> = const { RefCell::new(None) };
}

impl Fontit {
    fn lataa() -> Result<Self, String> {
        let normaali = Fontti::lataa(
            "/System/Library/Fonts/Avenir Next.ttc",
            "Avenir Next",
            "Regular",
        )
        .or_else(|| {
            Fontti::lataa(
                "/System/Library/Fonts/HelveticaNeue.ttc",
                "Helvetica Neue",
                "Regular",
            )
        })
        .ok_or_else(|| "järjestelmän normaalia fonttia ei löytynyt".to_string())?;
        let vahva = Fontti::lataa(
            "/System/Library/Fonts/Avenir Next.ttc",
            "Avenir Next",
            "Bold",
        )
        .or_else(|| {
            Fontti::lataa(
                "/System/Library/Fonts/HelveticaNeue.ttc",
                "Helvetica Neue",
                "Bold",
            )
        })
        .unwrap_or_else(|| {
            Fontti::lataa(
                "/System/Library/Fonts/Avenir Next.ttc",
                "Avenir Next",
                "Regular",
            )
            .unwrap()
        });
        let vara = Fontti::lataa_indeksi("/System/Library/Fonts/Hiragino Sans GB.ttc", 0)
            .or_else(|| {
                Fontti::lataa(
                    "/System/Library/Fonts/HelveticaNeue.ttc",
                    "Helvetica Neue",
                    "Regular",
                )
            })
            .unwrap();
        let vara_vahva = Fontti::lataa_indeksi("/System/Library/Fonts/Hiragino Sans GB.ttc", 2)
            .or_else(|| {
                Fontti::lataa(
                    "/System/Library/Fonts/Avenir Next.ttc",
                    "Avenir Next",
                    "Bold",
                )
            })
            .unwrap();
        Ok(Self {
            normaali,
            vahva,
            vara,
            vara_vahva,
        })
    }

    fn valitse(&self, merkki: char, vahva: bool) -> &Fontti {
        let ensisijainen = if vahva { &self.vahva } else { &self.normaali };
        if ensisijainen.on_glyyfi(merkki) {
            ensisijainen
        } else {
            let vara = if vahva { &self.vara_vahva } else { &self.vara };
            if vara.on_glyyfi(merkki) {
                vara
            } else {
                ensisijainen
            }
        }
    }

    fn rivin_leveys(&self, teksti: &str, koko: f32, vahva: bool) -> f32 {
        teksti
            .chars()
            .map(|m| self.valitse(m, vahva).etäisyys(m) * koko)
            .sum()
    }
}

fn fontit() -> Result<(), String> {
    FONTIT.with(|f| {
        if f.borrow().is_none() {
            *f.borrow_mut() = Some(Fontit::lataa()?);
        }
        Ok(())
    })
}

pub fn rivitä(
    teksti: &str,
    koko: f32,
    vahva: bool,
    enimmäisleveys: f32,
) -> Result<Vec<String>, String> {
    fontit()?;
    FONTIT.with(|f| {
        let f = f.borrow();
        let fontit = f.as_ref().unwrap();
        if enimmäisleveys <= 0.0 {
            return Ok(teksti.split('\n').map(|s| s.to_string()).collect());
        }
        let mut rivit = Vec::new();
        for kappale in teksti.split('\n') {
            if kappale.is_empty() {
                rivit.push(String::new());
                continue;
            }
            let mut rivi = String::new();
            for sana in kappale.split_whitespace() {
                let ehdokas = if rivi.is_empty() {
                    sana.to_string()
                } else {
                    format!("{rivi} {sana}")
                };
                if fontit.rivin_leveys(&ehdokas, koko, vahva) <= enimmäisleveys || rivi.is_empty()
                {
                    rivi = ehdokas;
                } else {
                    rivit.push(rivi);
                    rivi = sana.to_string();
                }
            }
            rivit.push(rivi);
        }
        Ok(rivit)
    })
}

pub fn rivin_leveys(teksti: &str, koko: f32, vahva: bool) -> Result<f32, String> {
    fontit()?;
    FONTIT.with(|f| {
        let f = f.borrow();
        Ok(f.as_ref().unwrap().rivin_leveys(teksti, koko, vahva))
    })
}

pub fn rivikorkeus(koko: f32) -> f32 {
    (koko * 1.38).max(koko + 6.0)
}

#[allow(clippy::too_many_arguments)]
pub fn piirrä_teksti(
    pixmap: &mut Pixmap,
    teksti: &str,
    x: f32,
    y: f32,
    koko: f32,
    vahva: bool,
    väri: Color,
    enimmäisleveys: f32,
    mask: Option<&Mask>,
) -> Result<(), String> {
    fontit()?;
    let rivit = rivitä(teksti, koko, vahva, enimmäisleveys)?;
    FONTIT.with(|f| {
        let f = f.borrow();
        let fontit = f.as_ref().unwrap();
        let mut paint = Paint::default();
        paint.set_color(väri);
        paint.anti_alias = true;
        let mut baseline = y + koko * 0.92;
        for rivi in &rivit {
            let mut x_kursori = x;
            for merkki in rivi.chars() {
                let fontti = fontit.valitse(merkki, vahva);
                if let Some(path) = fontti.ääriviiva(merkki, koko, x_kursori, baseline) {
                    pixmap.fill_path(
                        &path,
                        &paint,
                        FillRule::Winding,
                        Transform::identity(),
                        mask,
                    );
                }
                x_kursori += fontti.etäisyys(merkki) * koko;
            }
            baseline += rivikorkeus(koko);
        }
        Ok(())
    })
}

pub fn tekstin_korkeus(koko: f32, rivimäärä: usize) -> f32 {
    rivikorkeus(koko) * rivimäärä.max(1) as f32
}
