//! Loimun oma piirtokäskyjen muodostus ja rasterointi tiny-skian päälle.
//! Kaikki visuaalinen rakenne, mitoitus, värit ja kerrokset tulevat Loimusta.

use crate::asettelu::{Aseteltu, AseteltuLaji, Suorakaide};
use crate::fontti;
use loimu_nayttokoodi::{Aine, Nayttokoodi, Väri};
use tiny_skia::{Color, FillRule, Mask, Paint, PathBuilder, Pixmap, Rect, Stroke, Transform};

fn väri(v: Väri) -> Color {
    Color::from_rgba8(v.r, v.g, v.b, v.a)
}

fn aine<'a>(ohjelma: &'a Nayttokoodi, nimi: Option<&str>) -> Option<&'a Aine> {
    let nimi = nimi?;
    ohjelma.aineet.iter().find(|a| a.nimi == nimi)
}

fn tausta_väri(ohjelma: &Nayttokoodi, nimi: Option<&str>) -> Color {
    aine(ohjelma, nimi)
        .and_then(|a| a.tausta)
        .map(väri)
        .unwrap_or_else(|| Color::from_rgba8(255, 255, 255, 255))
}

fn teksti_väri(ohjelma: &Nayttokoodi, nimi: Option<&str>) -> Color {
    aine(ohjelma, nimi)
        .and_then(|a| a.teksti)
        .map(väri)
        .unwrap_or_else(|| Color::from_rgba8(27, 42, 36, 255))
}

fn reuna_väri(ohjelma: &Nayttokoodi, nimi: Option<&str>) -> Option<Color> {
    aine(ohjelma, nimi).and_then(|a| a.reuna).map(väri)
}

fn pyöreys(ohjelma: &Nayttokoodi, nimi: Option<&str>, varalla: f32) -> f32 {
    aine(ohjelma, nimi)
        .map(|a| a.pyöreys)
        .filter(|v| *v > 0.0)
        .unwrap_or(varalla)
}

fn pyoreä(rect: Suorakaide, s: f32, skaala: f32) -> Option<tiny_skia::Path> {
    let x = rect.x * skaala;
    let y = rect.y * skaala;
    let w = rect.leveys * skaala;
    let h = rect.korkeus * skaala;
    let r = (s * skaala).min(w / 2.0).min(h / 2.0).max(0.0);
    if w <= 0.0 || h <= 0.0 {
        return None;
    }
    let mut b = PathBuilder::new();
    b.move_to(x + r, y);
    b.line_to(x + w - r, y);
    b.quad_to(x + w, y, x + w, y + r);
    b.line_to(x + w, y + h - r);
    b.quad_to(x + w, y + h, x + w - r, y + h);
    b.line_to(x + r, y + h);
    b.quad_to(x, y + h, x, y + h - r);
    b.line_to(x, y + r);
    b.quad_to(x, y, x + r, y);
    b.close();
    b.finish()
}

fn täytä_pyoreä(
    pixmap: &mut Pixmap,
    rect: Suorakaide,
    s: f32,
    skaala: f32,
    color: Color,
    mask: Option<&Mask>,
) {
    if let Some(path) = pyoreä(rect, s, skaala) {
        let mut paint = Paint::default();
        paint.set_color(color);
        paint.anti_alias = true;
        pixmap.fill_path(
            &path,
            &paint,
            FillRule::Winding,
            Transform::identity(),
            mask,
        );
    }
}

fn reunusta_pyoreä(
    pixmap: &mut Pixmap,
    rect: Suorakaide,
    s: f32,
    skaala: f32,
    color: Color,
    leveys: f32,
    mask: Option<&Mask>,
) {
    if let Some(path) = pyoreä(rect, s, skaala) {
        let mut paint = Paint::default();
        paint.set_color(color);
        paint.anti_alias = true;
        let mut stroke = Stroke::default();
        stroke.width = leveys * skaala;
        pixmap.stroke_path(&path, &paint, &stroke, Transform::identity(), mask);
    }
}

fn lyhennä(teksti: &str, enimmäisleveys: f32, koko: f32, vahva: bool) -> String {
    if enimmäisleveys <= 0.0 {
        return teksti.to_string();
    }
    if fontti::rivin_leveys(teksti, koko, vahva).unwrap_or(0.0) <= enimmäisleveys {
        return teksti.to_string();
    }
    let mut ulos = String::new();
    for m in teksti.chars() {
        let ehdokas = format!("{ulos}{m}…");
        if fontti::rivin_leveys(&ehdokas, koko, vahva).unwrap_or(0.0) > enimmäisleveys {
            break;
        }
        ulos.push(m);
    }
    if ulos.is_empty() {
        "…".into()
    } else {
        format!("{ulos}…")
    }
}

pub fn piirrä(
    pixmap: &mut Pixmap,
    ohjelma: &Nayttokoodi,
    aseteltu: &[Aseteltu],
    skaala: f32,
    raja: Option<Suorakaide>,
) -> Result<(), String> {
    let maski = raja.and_then(|r| {
        let mut m = Mask::new(pixmap.width(), pixmap.height())?;
        let rect = Rect::from_xywh(
            (r.x * skaala).max(0.0),
            (r.y * skaala).max(0.0),
            (r.leveys * skaala).max(0.0),
            (r.korkeus * skaala).max(0.0),
        )?;
        m.fill_path(
            &PathBuilder::from_rect(rect),
            FillRule::Winding,
            true,
            Transform::identity(),
        );
        Some(m)
    });
    let mask = maski.as_ref();
    let koko_leveys = pixmap.width() as f32;
    let koko_korkeus = pixmap.height() as f32;
    // Kentän tausta ja varjo.
    let kentta = Suorakaide::uusi(0.0, 0.0, koko_leveys / skaala, koko_korkeus / skaala);
    let tausta = aine(ohjelma, ohjelma.kentta.aine.as_deref())
        .and_then(|a| a.tausta)
        .map(väri)
        .unwrap_or_else(|| Color::from_rgba8(246, 242, 233, 255));
    let mut paint = Paint::default();
    paint.set_color(tausta);
    pixmap.fill_rect(
        Rect::from_xywh(0.0, 0.0, koko_leveys, koko_korkeus)
            .ok_or_else(|| "kentän suorakaide ei ole kelvollinen".to_string())?,
        &paint,
        Transform::identity(),
        mask,
    );

    for solmu in aseteltu {
        piirrä_solmu(pixmap, ohjelma, solmu, skaala, mask)?;
    }
    let _ = kentta;
    Ok(())
}

fn piirrä_solmu(
    pixmap: &mut Pixmap,
    ohjelma: &Nayttokoodi,
    solmu: &Aseteltu,
    skaala: f32,
    mask: Option<&Mask>,
) -> Result<(), String> {
    let rect = solmu.suorakaide;
    match &solmu.laji {
        AseteltuLaji::Alue { .. } => {
            if let Some(aine) = aine(ohjelma, solmu.aine.as_deref()) {
                if aine.tausta.is_some() || aine.reuna.is_some() {
                    let s = pyöreys(ohjelma, solmu.aine.as_deref(), 0.0);
                    if aine.tausta.is_some() {
                        // Pehmeä varjo antaa kortille syvyyttä ilman raskasta efektiä.
                        täytä_pyoreä(
                            pixmap,
                            Suorakaide::uusi(rect.x, rect.y + 3.0, rect.leveys, rect.korkeus),
                            s,
                            skaala,
                            Color::from_rgba8(30, 40, 35, 16),
                            mask,
                        );
                        täytä_pyoreä(
                            pixmap,
                            rect,
                            s,
                            skaala,
                            tausta_väri(ohjelma, solmu.aine.as_deref()),
                            mask,
                        );
                    }
                    if let Some(reuna) = reuna_väri(ohjelma, solmu.aine.as_deref()) {
                        reunusta_pyoreä(
                            pixmap,
                            rect,
                            s,
                            skaala,
                            reuna,
                            aine.reunuksen_leveys.max(1.0),
                            mask,
                        );
                    }
                }
            }
            for lapsi in &solmu.lapset {
                piirrä_solmu(pixmap, ohjelma, lapsi, skaala, mask)?;
            }
        }
        AseteltuLaji::Teksti {
            rivit,
            koko,
            vahva,
            väri: väri_opt,
        } => {
            let color = väri_opt
                .as_ref()
                .map(|v| väri(*v))
                .unwrap_or_else(|| teksti_väri(ohjelma, solmu.aine.as_deref()));
            let tekstin_korkeus = fontti::tekstin_korkeus(*koko, rivit.len());
            let y = if rivit.len() == 1 {
                rect.y + (rect.korkeus - tekstin_korkeus) / 2.0
            } else {
                rect.y
            };
            let sisalto = rivit.join("\n");
            let lyhyt = lyhennä(&sisalto, rect.leveys, *koko, *vahva);
            fontti::piirrä_teksti(
                pixmap,
                &lyhyt,
                rect.x * skaala,
                y * skaala,
                *koko * skaala,
                *vahva,
                color,
                rect.leveys * skaala,
                mask,
            )?;
        }
        AseteltuLaji::Syöte {
            vihje, arvo, fokus, ..
        } => {
            let s = 10.0;
            täytä_pyoreä(
                pixmap,
                rect,
                s,
                skaala,
                Color::from_rgba8(255, 255, 255, 255),
                mask,
            );
            let reunaväri = if *fokus {
                Color::from_rgba8(15, 107, 85, 255)
            } else {
                Color::from_rgba8(205, 199, 186, 255)
            };
            reunusta_pyoreä(
                pixmap,
                rect,
                s,
                skaala,
                reunaväri,
                if *fokus { 2.0 } else { 1.0 },
                mask,
            );
            let sisennys = 14.0;
            let koko = 15.0;
            let (näytettävä, väri) = if arvo.is_empty() {
                (vihje.clone(), Color::from_rgba8(150, 146, 136, 255))
            } else {
                (arvo.clone(), Color::from_rgba8(27, 42, 36, 255))
            };
            let näytettävä = lyhennä(
                &näytettävä,
                rect.leveys - sisennys * 2.0 - 10.0,
                koko,
                false,
            );
            let korkeus = fontti::tekstin_korkeus(koko, 1);
            let y = rect.y + (rect.korkeus - korkeus) / 2.0;
            fontti::piirrä_teksti(
                pixmap,
                &näytettävä,
                (rect.x + sisennys) * skaala,
                y * skaala,
                koko * skaala,
                false,
                väri,
                (rect.leveys - sisennys * 2.0) * skaala,
                mask,
            )?;
            if *fokus {
                let x = rect.x
                    + sisennys
                    + fontti::rivin_leveys(arvo, koko, false).unwrap_or(0.0)
                    + 1.0;
                let mut p = Paint::default();
                p.set_color(Color::from_rgba8(15, 107, 85, 255));
                if let Some(recti) = Rect::from_xywh(
                    x * skaala,
                    (rect.y + 12.0) * skaala,
                    1.5 * skaala,
                    (rect.korkeus - 24.0) * skaala,
                ) {
                    pixmap.fill_rect(recti, &p, Transform::identity(), mask);
                }
            }
        }
        AseteltuLaji::Painike { teksti, .. } => {
            let s = 12.0;
            täytä_pyoreä(
                pixmap,
                Suorakaide::uusi(rect.x, rect.y + 2.0, rect.leveys, rect.korkeus),
                s,
                skaala,
                Color::from_rgba8(15, 107, 85, 28),
                mask,
            );
            täytä_pyoreä(
                pixmap,
                rect,
                s,
                skaala,
                Color::from_rgba8(15, 107, 85, 255),
                mask,
            );
            let koko = 15.0;
            let lyhyt = lyhennä(teksti, rect.leveys - 24.0, koko, true);
            let leveys = fontti::rivin_leveys(&lyhyt, koko, true).unwrap_or(0.0);
            let korkeus = fontti::tekstin_korkeus(koko, 1);
            fontti::piirrä_teksti(
                pixmap,
                &lyhyt,
                (rect.x + (rect.leveys - leveys) / 2.0) * skaala,
                (rect.y + (rect.korkeus - korkeus) / 2.0) * skaala,
                koko * skaala,
                true,
                Color::from_rgba8(255, 255, 255, 255),
                rect.leveys * skaala,
                mask,
            )?;
        }
        AseteltuLaji::Taulukko {
            sarakkeet, rivit, ..
        } => {
            let s = 16.0;
            täytä_pyoreä(
                pixmap,
                rect,
                s,
                skaala,
                Color::from_rgba8(255, 255, 255, 255),
                mask,
            );
            let otsake_korkeus = 42.0;
            let rivi_korkeus = 44.0;
            let sisennys = 16.0;
            let käytettävä = rect.leveys - sisennys * 2.0;
            let kiinteät: f32 = sarakkeet.iter().map(|s| s.leveys).sum();
            let joustavat = sarakkeet.iter().filter(|s| s.leveys <= 0.0).count();
            let joustava_leveys = if joustavat > 0 {
                ((käytettävä - kiinteät) / joustavat as f32).max(80.0)
            } else {
                0.0
            };
            let mut x = rect.x + sisennys;
            let mut sarake_x = Vec::new();
            for sarake in sarakkeet {
                let w = if sarake.leveys > 0.0 {
                    sarake.leveys
                } else {
                    joustava_leveys
                };
                sarake_x.push((x, w));
                x += w;
            }
            // Otsakerivi.
            let mut p = Paint::default();
            p.set_color(Color::from_rgba8(243, 238, 228, 255));
            if let Some(r) = Rect::from_xywh(
                rect.x * skaala,
                rect.y * skaala,
                rect.leveys * skaala,
                otsake_korkeus * skaala,
            ) {
                pixmap.fill_rect(r, &p, Transform::identity(), mask);
            }
            for (i, sarake) in sarakkeet.iter().enumerate() {
                let (sx, sw) = sarake_x[i];
                let teksti = lyhennä(&sarake.otsikko, sw - 12.0, 13.0, true);
                let kh = fontti::tekstin_korkeus(13.0, 1);
                fontti::piirrä_teksti(
                    pixmap,
                    &teksti,
                    sx * skaala,
                    (rect.y + (otsake_korkeus - kh) / 2.0) * skaala,
                    13.0 * skaala,
                    true,
                    Color::from_rgba8(95, 92, 84, 255),
                    (sw - 10.0) * skaala,
                    mask,
                )?;
            }
            let alkaa = rect.y + otsake_korkeus;
            let näkyviä = ((rect.korkeus - otsake_korkeus) / rivi_korkeus)
                .floor()
                .max(0.0) as usize;
            if rivit.is_empty() {
                let teksti = "暂无记录";
                let kh = fontti::tekstin_korkeus(15.0, 1);
                fontti::piirrä_teksti(
                    pixmap,
                    teksti,
                    (rect.x + sisennys) * skaala,
                    (alkaa + (rect.korkeus - otsake_korkeus - kh) / 2.0) * skaala,
                    15.0 * skaala,
                    false,
                    Color::from_rgba8(140, 136, 126, 255),
                    (rect.leveys - sisennys * 2.0) * skaala,
                    mask,
                )?;
            }
            for (r, rivi) in rivit.iter().take(näkyviä).enumerate() {
                let ry = alkaa + r as f32 * rivi_korkeus;
                if r % 2 == 1 {
                    let mut p = Paint::default();
                    p.set_color(Color::from_rgba8(250, 248, 243, 255));
                    if let Some(rr) = Rect::from_xywh(
                        rect.x * skaala,
                        ry * skaala,
                        rect.leveys * skaala,
                        rivi_korkeus * skaala,
                    ) {
                        pixmap.fill_rect(rr, &p, Transform::identity(), mask);
                    }
                }
                for (i, __sarake) in sarakkeet.iter().enumerate() {
                    let (sx, sw) = sarake_x[i];
                    let arvo = rivi.get(i).map(String::as_str).unwrap_or("");
                    let teksti = lyhennä(arvo, sw - 12.0, 15.0, false);
                    let kh = fontti::tekstin_korkeus(15.0, 1);
                    fontti::piirrä_teksti(
                        pixmap,
                        &teksti,
                        sx * skaala,
                        (ry + (rivi_korkeus - kh) / 2.0) * skaala,
                        15.0 * skaala,
                        false,
                        Color::from_rgba8(35, 45, 40, 255),
                        (sw - 10.0) * skaala,
                        mask,
                    )?;
                }
                let mut p = Paint::default();
                p.set_color(Color::from_rgba8(238, 233, 224, 255));
                if let Some(rr) = Rect::from_xywh(
                    (rect.x + sisennys) * skaala,
                    (ry + rivi_korkeus - 1.0) * skaala,
                    (rect.leveys - sisennys * 2.0) * skaala,
                    skaala,
                ) {
                    pixmap.fill_rect(rr, &p, Transform::identity(), mask);
                }
            }
        }
    }
    Ok(())
}

pub fn vie_png(pixmap: &Pixmap, polku: &std::path::Path) -> Result<(), String> {
    let data = pixmap
        .encode_png()
        .map_err(|v| format!("PNG-koodaus epäonnistui: {v}"))?;
    std::fs::write(polku, data).map_err(|v| format!("PNG-kirjoitus epäonnistui: {v}"))?;
    Ok(())
}
