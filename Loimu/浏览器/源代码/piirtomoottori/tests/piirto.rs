use loimu_kenttakieli::jäsennä;
use loimu_piirtomoottori::Sovellus;

#[test]
fn offscreen_png_syntyy_omasta_rasteroinnista() {
    let lähde = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../koe/varasto.loimu"
    ))
    .unwrap();
    let ohjelma = jäsennä(&lähde).unwrap();
    let mut sovellus = Sovellus::uusi(ohjelma, Some(900.0), Some(620.0));
    sovellus.aseta_tila("tuotteet", "T001\tMittari\t120\nT002\t中文测试\t4\n");
    let polku = std::env::temp_dir().join("loimu-piirto-testi.png");
    sovellus.kuva_png(&polku, 2.0).unwrap();
    let data = std::fs::read(&polku).unwrap();
    assert_eq!(&data[..8], b"\x89PNG\r\n\x1a\n");
    let leveys = u32::from_be_bytes([data[16], data[17], data[18], data[19]]);
    let korkeus = u32::from_be_bytes([data[20], data[21], data[22], data[23]]);
    assert_eq!(leveys, 1800);
    assert_eq!(korkeus, 1240);
    let _ = std::fs::remove_file(polku);
}

#[test]
fn syotekentan_tila_sailyy_piirron_yli() {
    let lähde = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../koe/varasto.loimu"
    ))
    .unwrap();
    let ohjelma = jäsennä(&lähde).unwrap();
    let mut sovellus = Sovellus::uusi(ohjelma, None, None);
    sovellus.aseta_syote("nimi", "Keskeneräinen teksti");
    sovellus.näppäin(Some("ä"), 0);
    assert_eq!(
        sovellus.tila_arvo("virhe"),
        Some(""),
        "syöte ei saa muuttaa virhetilaa"
    );
    let mut pixmap = sovellus.rakenna_pikselipinta(1.0).unwrap();
    sovellus.piirrä(&mut pixmap, 1.0).unwrap();
    assert_eq!(pixmap.width(), 1180);
}

#[test]
fn syotemuutos_merkitsee_vain_kentan_alueen() {
    let lähde = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../koe/varasto.loimu"
    ))
    .unwrap();
    let ohjelma = jäsennä(&lähde).unwrap();
    let mut sovellus = Sovellus::uusi(ohjelma, None, None);
    let mut pixmap = sovellus.rakenna_pikselipinta(1.0).unwrap();
    sovellus.piirrä(&mut pixmap, 1.0).unwrap();
    assert!(sovellus.likainen_alue().is_none());
    sovellus.aseta_syote("nimi", "Koe");
    let alue = sovellus
        .likainen_alue()
        .expect("muutoksen pitää merkitä alue");
    assert!(alue.leveys < sovellus.leveys);
    assert!(alue.korkeus < sovellus.korkeus);
    assert!(
        alue.leveys <= 400.0,
        "syötekentän alue ei saa olla koko ikkuna"
    );
}

#[test]
fn osittainen_piirto_ei_muuta_alueen_ulkopuolta() {
    let lähde = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../koe/varasto.loimu"
    ))
    .unwrap();
    let ohjelma = jäsennä(&lähde).unwrap();
    let mut sovellus = Sovellus::uusi(ohjelma, Some(900.0), Some(620.0));
    let mut pixmap = sovellus.rakenna_pikselipinta(1.0).unwrap();
    sovellus.piirrä(&mut pixmap, 1.0).unwrap();
    let ennen = pixmap.data().to_vec();
    sovellus.aseta_syote("nimi", "Osittainen");
    let alue = sovellus.likainen_alue().unwrap();
    sovellus.piirrä_alue(&mut pixmap, 1.0, Some(alue)).unwrap();
    let jälkeen = pixmap.data();
    let w = pixmap.width() as usize;
    for y in 0..pixmap.height() as usize {
        for x in 0..w {
            let i = (y * w + x) * 4;
            let sisällä = x as f32 >= alue.x
                && x as f32 <= alue.x + alue.leveys
                && y as f32 >= alue.y
                && y as f32 <= alue.y + alue.korkeus;
            if !sisällä {
                assert_eq!(
                    &ennen[i..i + 4],
                    &jälkeen[i..i + 4],
                    "pikseli ({x},{y}) muuttui osittaisen piirron ulkopuolella"
                );
            }
        }
    }
}

#[test]
fn pitka_tila_puhdistuu() {
    let lähde = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../koe/varasto.loimu"
    ))
    .unwrap();
    let ohjelma = jäsennä(&lähde).unwrap();
    let mut sovellus = Sovellus::uusi(ohjelma, None, None);
    let mut pixmap = sovellus.rakenna_pikselipinta(1.0).unwrap();
    sovellus.aseta_tila("tila", "Yhdistetään… (LisaaTuote)");
    sovellus.piirrä(&mut pixmap, 1.0).unwrap();
    sovellus.aseta_tila("tila", "Virhe");
    let a = sovellus.likainen_alue().unwrap();
    assert!(
        a.leveys > 200.0,
        "vanha pitkä teksti pitää sisällyttää vaurioon"
    );
}

#[test]
fn osittainen_ja_taysi_piirto_tuottavat_saman_tilan() {
    let lähde = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../koe/varasto.loimu"
    ))
    .unwrap();
    let ohjelma = jäsennä(&lähde).unwrap();
    let mut osittainen = Sovellus::uusi(ohjelma.clone(), Some(900.0), Some(620.0));
    let mut p1 = osittainen.rakenna_pikselipinta(1.0).unwrap();
    osittainen.aseta_tila("tila", "Yhdistetään… (LisaaTuote)");
    osittainen.piirrä(&mut p1, 1.0).unwrap();
    osittainen.aseta_tila("tila", "Virhe");
    let a = osittainen.likainen_alue().unwrap();
    osittainen.piirrä_alue(&mut p1, 1.0, Some(a)).unwrap();

    let mut täysi = Sovellus::uusi(ohjelma, Some(900.0), Some(620.0));
    let mut p2 = täysi.rakenna_pikselipinta(1.0).unwrap();
    täysi.aseta_tila("tila", "Virhe");
    täysi.piirrä(&mut p2, 1.0).unwrap();
    let a_data = p1.data();
    let b_data = p2.data();
    let w = p1.width() as usize;
    for i in (0..a_data.len()).step_by(4) {
        let ero = (0..4)
            .map(|k| (a_data[i + k] as i16 - b_data[i + k] as i16).abs())
            .max()
            .unwrap_or(0);
        if ero > 2 {
            let x = (i / 4) % w;
            let y = (i / 4) / w;
            panic!(
                "ero kohdassa ({x},{y}): osittainen {:?}, täysi {:?}",
                &a_data[i..i + 4],
                &b_data[i..i + 4]
            );
        }
    }
}
