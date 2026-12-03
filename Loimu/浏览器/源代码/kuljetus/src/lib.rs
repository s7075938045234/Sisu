//! Yhteys-kuljetus: Sisu-palvelimen ja Loimu-selaimen välinen oma binäärikehys.
//!
//! Kehys ei ole HTTP eikä JSON. Se kuljettaa tyypitetyn kutsun argumentit
//! UTF-8-merkkijonoina. Kaikki pituudet ovat tavuja ja verkkojärjestyksessä.

use std::io::{self, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

pub const TAIKA: &[u8; 8] = b"SISUYHT1";
pub const VERSIO: u8 = 1;
pub const VIRHEEN_ENIMMÄINEN_KOKO: usize = 1 << 20;
pub const VASTAUKSEN_ENIMMÄINEN_KOKO: usize = 8 << 20;
pub const ARGUMENTTEJA_ENINTÄÄN: usize = 16;

#[derive(Debug)]
pub enum Kuljetusvirhe {
    Io(io::Error),
    VääräTaika,
    VääräVersio(u8),
    LiianSuuri,
    LiianMontaArgumenttia,
    VirheellinenKehys(&'static str),
    Palvelinvirhe(String),
    Aikakatkaisu,
}

impl std::fmt::Display for Kuljetusvirhe {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Kuljetusvirhe::Io(v) => write!(f, "siirtovirhe: {v}"),
            Kuljetusvirhe::VääräTaika => write!(f, "yhteyskehyksen taika ei täsmää"),
            Kuljetusvirhe::VääräVersio(v) => {
                write!(f, "yhteyskehyksen versio {v} ei ole tuettu")
            }
            Kuljetusvirhe::LiianSuuri => write!(f, "yhteyskehyksen koko ylittää rajan"),
            Kuljetusvirhe::LiianMontaArgumenttia => write!(f, "liian monta argumenttia"),
            Kuljetusvirhe::VirheellinenKehys(s) => write!(f, "virheellinen yhteyskehys: {s}"),
            Kuljetusvirhe::Palvelinvirhe(s) => write!(f, "palvelin palautti virheen: {s}"),
            Kuljetusvirhe::Aikakatkaisu => write!(f, "yhteys aikakatkaistiin"),
        }
    }
}

impl std::error::Error for Kuljetusvirhe {}

impl From<io::Error> for Kuljetusvirhe {
    fn from(v: io::Error) -> Self {
        if v.kind() == io::ErrorKind::TimedOut || v.kind() == io::ErrorKind::WouldBlock {
            Kuljetusvirhe::Aikakatkaisu
        } else {
            Kuljetusvirhe::Io(v)
        }
    }
}

pub type Tulos<T> = Result<T, Kuljetusvirhe>;

fn kirjoita_merkkijono<W: Write>(w: &mut W, s: &str) -> Tulos<()> {
    let tavut = s.as_bytes();
    if tavut.len() > VASTAUKSEN_ENIMMÄINEN_KOKO {
        return Err(Kuljetusvirhe::LiianSuuri);
    }
    w.write_all(&(tavut.len() as u32).to_be_bytes())?;
    w.write_all(tavut)?;
    Ok(())
}

fn lue_merkkijono<R: Read>(r: &mut R, enimmäispituus: usize) -> Tulos<String> {
    let mut pituus = [0u8; 4];
    r.read_exact(&mut pituus)?;
    let n = u32::from_be_bytes(pituus) as usize;
    if n > enimmäispituus {
        return Err(Kuljetusvirhe::LiianSuuri);
    }
    let mut tavut = vec![0u8; n];
    r.read_exact(&mut tavut)?;
    String::from_utf8(tavut)
        .map_err(|_| Kuljetusvirhe::VirheellinenKehys("argumentti ei ole UTF-8"))
}

/// Kirjoittaa pyyntökehyksen. Ensimmäinen argumentti on toiminto.
pub fn kirjoita_pyyntö<W: Write>(w: &mut W, tunnus: u32, argumentit: &[String]) -> Tulos<()> {
    if argumentit.len() > ARGUMENTTEJA_ENINTÄÄN {
        return Err(Kuljetusvirhe::LiianMontaArgumenttia);
    }
    w.write_all(TAIKA)?;
    w.write_all(&[VERSIO, 1])?;
    w.write_all(&tunnus.to_be_bytes())?;
    w.write_all(&(argumentit.len() as u16).to_be_bytes())?;
    for a in argumentit {
        kirjoita_merkkijono(w, a)?;
    }
    w.flush()?;
    Ok(())
}

pub fn lue_pyyntö<R: Read>(r: &mut R, enimmäispituus: usize) -> Tulos<(u32, Vec<String>)> {
    let mut taika = [0u8; 8];
    r.read_exact(&mut taika)?;
    if &taika != TAIKA {
        return Err(Kuljetusvirhe::VääräTaika);
    }
    let mut otsake = [0u8; 2];
    r.read_exact(&mut otsake)?;
    if otsake[0] != VERSIO {
        return Err(Kuljetusvirhe::VääräVersio(otsake[0]));
    }
    if otsake[1] != 1 {
        return Err(Kuljetusvirhe::VirheellinenKehys("odettiin pyyntöä"));
    }
    let mut tunnus = [0u8; 4];
    r.read_exact(&mut tunnus)?;
    let mut maara = [0u8; 2];
    r.read_exact(&mut maara)?;
    let n = u16::from_be_bytes(maara) as usize;
    if n == 0 || n > ARGUMENTTEJA_ENINTÄÄN {
        return Err(Kuljetusvirhe::LiianMontaArgumenttia);
    }
    let mut argumentit = Vec::with_capacity(n);
    for _ in 0..n {
        argumentit.push(lue_merkkijono(r, enimmäispituus)?);
    }
    Ok((u32::from_be_bytes(tunnus), argumentit))
}

pub fn kirjoita_vastaus<W: Write>(
    w: &mut W,
    tunnus: u32,
    onnistui: bool,
    viesti: &str,
) -> Tulos<()> {
    w.write_all(TAIKA)?;
    w.write_all(&[VERSIO, 2, if onnistui { 0 } else { 1 }])?;
    w.write_all(&tunnus.to_be_bytes())?;
    kirjoita_merkkijono(w, viesti)?;
    w.flush()?;
    Ok(())
}

pub fn lue_vastaus<R: Read>(r: &mut R) -> Tulos<(u32, bool, String)> {
    let mut taika = [0u8; 8];
    r.read_exact(&mut taika)?;
    if &taika != TAIKA {
        return Err(Kuljetusvirhe::VääräTaika);
    }
    let mut otsake = [0u8; 3];
    r.read_exact(&mut otsake)?;
    if otsake[0] != VERSIO {
        return Err(Kuljetusvirhe::VääräVersio(otsake[0]));
    }
    if otsake[1] != 2 {
        return Err(Kuljetusvirhe::VirheellinenKehys("odettiin vastausta"));
    }
    let mut tunnus = [0u8; 4];
    r.read_exact(&mut tunnus)?;
    let viesti = lue_merkkijono(r, VASTAUKSEN_ENIMMÄINEN_KOKO)?;
    Ok((u32::from_be_bytes(tunnus), otsake[2] == 0, viesti))
}

/// Suorittaa yhden tyypitetyn kutsun. Kutsu on estävä ja tarkoitettu
/// taustasäikeeseen; käyttöliittymän tapahtumasäiettä ei saa pysäyttää.
pub fn kutsu(osoite: &str, argumentit: &[String], aikakatkaisu: Duration) -> Tulos<(bool, String)> {
    let mut virta = TcpStream::connect(osoite)?;
    virta.set_read_timeout(Some(aikakatkaisu))?;
    virta.set_write_timeout(Some(aikakatkaisu))?;
    let tunnus = 1u32;
    kirjoita_pyyntö(&mut virta, tunnus, argumentit)?;
    let (saapunut, onnistui, viesti) = lue_vastaus(&mut virta)?;
    if saapunut != tunnus {
        return Err(Kuljetusvirhe::VirheellinenKehys(
            "vastauksen tunnus ei täsmää",
        ));
    }
    Ok((onnistui, viesti))
}

/// Palvelinkahva: kuuntelee ja kutsuu annettua käsittelijää jokaiselle pyynnölle.
pub struct Palvelin {
    osoite: String,
}

impl Palvelin {
    pub fn käynnistä<F>(osoite: &str, käsittelijä: F) -> Tulos<Self>
    where
        F: Fn(u32, Vec<String>) -> (bool, String) + Send + Sync + 'static,
    {
        let kuuntelija = TcpListener::bind(osoite)?;
        let osoite = kuuntelija.local_addr()?.to_string();
        let käsittelijä = Arc::new(käsittelijä);
        thread::spawn(move || {
            for yhteys in kuuntelija.incoming() {
                let Ok(mut virta) = yhteys else { continue };
                let käsittelijä = Arc::clone(&käsittelijä);
                thread::spawn(move || {
                    let _ = virta.set_read_timeout(Some(Duration::from_secs(30)));
                    let _ = virta.set_write_timeout(Some(Duration::from_secs(30)));
                    let vastaus = lue_pyyntö(&mut virta, VASTAUKSEN_ENIMMÄINEN_KOKO)
                        .map(|(tunnus, argumentit)| {
                            let (onnistui, viesti) = käsittelijä(tunnus, argumentit);
                            (tunnus, onnistui, viesti)
                        })
                        .unwrap_or_else(|v| (0, false, v.to_string()));
                    let _ = kirjoita_vastaus(&mut virta, vastaus.0, vastaus.1, &vastaus.2);
                });
            }
        });
        Ok(Self { osoite })
    }

    pub fn osoite(&self) -> &str {
        &self.osoite
    }
}

#[cfg(test)]
mod koe;
