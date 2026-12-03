//! Yhteyssopimus: Sisu-taustan ja Loimu-asiakkaan välinen tyypitetty
//! rajapintasopimus. Muoto on oma binäärinen `.yhteys`-resurssi, ei
//! JSON, eikä se sisällä toisen kielen lähdekoodia.

use std::fmt;

pub const TAIKA: &[u8; 8] = b"SISUSOP1";
pub const VERSIO: u16 = 1;
pub const SUURIN_MÄÄRÄ: usize = 4096;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sopimus {
    pub nimi: String,
    pub toiminnot: Vec<Toiminto>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Toiminto {
    pub nimi: String,
    pub parametrit: Vec<Parametri>,
    pub tulos: Tyyppi,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parametri {
    pub nimi: String,
    pub tyyppi: Tyyppi,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Tyyppi {
    Kokonaisluku,
    Luonnollinen,
    Desimaali,
    Teksti,
    Totuus,
    Tyhjä,
    Lista(Box<Tyyppi>),
    Valinnainen(Box<Tyyppi>),
    Tulos(Box<Tyyppi>),
    Tietue(String),
    Tuntematon(String),
}

impl Tyyppi {
    pub fn nimi(&self) -> String {
        match self {
            Tyyppi::Kokonaisluku => "Kokonaisluku".into(),
            Tyyppi::Luonnollinen => "Luonnollinen".into(),
            Tyyppi::Desimaali => "Desimaali".into(),
            Tyyppi::Teksti => "Teksti".into(),
            Tyyppi::Totuus => "Totuus".into(),
            Tyyppi::Tyhjä => "Tyhjä".into(),
            Tyyppi::Lista(t) => format!("Lista⟨{}⟩", t.nimi()),
            Tyyppi::Valinnainen(t) => format!("Valinnainen⟨{}⟩", t.nimi()),
            Tyyppi::Tulos(t) => format!("Tulos⟨{}⟩", t.nimi()),
            Tyyppi::Tietue(n) => format!("Tietue {n}"),
            Tyyppi::Tuntematon(n) => n.clone(),
        }
    }

    pub fn on_tuettu(&self) -> bool {
        match self {
            Tyyppi::Tuntematon(_) => false,
            Tyyppi::Lista(t) | Tyyppi::Valinnainen(t) | Tyyppi::Tulos(t) => t.on_tuettu(),
            _ => true,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Sopimusvirhe {
    pub viesti: String,
}

impl Sopimusvirhe {
    pub fn uusi(viesti: impl Into<String>) -> Self {
        Self {
            viesti: viesti.into(),
        }
    }
}

impl fmt::Display for Sopimusvirhe {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Yhteyssopimusvirhe: {}", self.viesti)
    }
}

impl std::error::Error for Sopimusvirhe {}

pub type Tulos<T> = Result<T, Sopimusvirhe>;

#[derive(Default)]
struct Kirjoittaja {
    tavut: Vec<u8>,
}

impl Kirjoittaja {
    fn u8(&mut self, v: u8) {
        self.tavut.push(v);
    }
    fn u16(&mut self, v: u16) {
        self.tavut.extend_from_slice(&v.to_le_bytes());
    }
    fn u32(&mut self, v: u32) {
        self.tavut.extend_from_slice(&v.to_le_bytes());
    }
    fn merkkijono(&mut self, s: &str) -> Tulos<()> {
        if s.len() > 1 << 20 {
            return Err(Sopimusvirhe::uusi("sopimuksen merkkijono on liian pitkä"));
        }
        self.u32(s.len() as u32);
        self.tavut.extend_from_slice(s.as_bytes());
        Ok(())
    }
    fn tyyppi(&mut self, t: &Tyyppi) -> Tulos<()> {
        match t {
            Tyyppi::Kokonaisluku => self.u8(0),
            Tyyppi::Luonnollinen => self.u8(1),
            Tyyppi::Desimaali => self.u8(2),
            Tyyppi::Teksti => self.u8(3),
            Tyyppi::Totuus => self.u8(4),
            Tyyppi::Tyhjä => self.u8(5),
            Tyyppi::Lista(sisempi) => {
                self.u8(6);
                self.tyyppi(sisempi)?;
            }
            Tyyppi::Valinnainen(sisempi) => {
                self.u8(7);
                self.tyyppi(sisempi)?;
            }
            Tyyppi::Tulos(sisempi) => {
                self.u8(8);
                self.tyyppi(sisempi)?;
            }
            Tyyppi::Tietue(nimi) => {
                self.u8(9);
                self.merkkijono(nimi)?;
            }
            Tyyppi::Tuntematon(nimi) => {
                self.u8(10);
                self.merkkijono(nimi)?;
            }
        }
        Ok(())
    }
}

struct Lukija<'a> {
    tavut: &'a [u8],
    kohta: usize,
}

impl<'a> Lukija<'a> {
    fn u8(&mut self) -> Tulos<u8> {
        let v = *self
            .tavut
            .get(self.kohta)
            .ok_or_else(|| Sopimusvirhe::uusi("sopimus päättyi kesken"))?;
        self.kohta += 1;
        Ok(v)
    }
    fn u16(&mut self) -> Tulos<u16> {
        let a = self.u8()?;
        let b = self.u8()?;
        Ok(u16::from_le_bytes([a, b]))
    }
    fn u32(&mut self) -> Tulos<u32> {
        let a = self.u8()?;
        let b = self.u8()?;
        let c = self.u8()?;
        let d = self.u8()?;
        Ok(u32::from_le_bytes([a, b, c, d]))
    }
    fn merkkijono(&mut self) -> Tulos<String> {
        let n = self.u32()? as usize;
        if n > 1 << 20 {
            return Err(Sopimusvirhe::uusi("sopimuksen merkkijono on liian pitkä"));
        }
        let loppu = self
            .kohta
            .checked_add(n)
            .ok_or_else(|| Sopimusvirhe::uusi("sopimuksen pituus ylittyi"))?;
        let tavut = self
            .tavut
            .get(self.kohta..loppu)
            .ok_or_else(|| Sopimusvirhe::uusi("sopimus päättyi kesken"))?;
        self.kohta = loppu;
        String::from_utf8(tavut.to_vec())
            .map_err(|_| Sopimusvirhe::uusi("sopimuksen merkkijono ei ole UTF-8:aa"))
    }
    fn tyyppi(&mut self, syvyys: usize) -> Tulos<Tyyppi> {
        if syvyys > 32 {
            return Err(Sopimusvirhe::uusi("sopimuksen tyyppi on liian syvä"));
        }
        Ok(match self.u8()? {
            0 => Tyyppi::Kokonaisluku,
            1 => Tyyppi::Luonnollinen,
            2 => Tyyppi::Desimaali,
            3 => Tyyppi::Teksti,
            4 => Tyyppi::Totuus,
            5 => Tyyppi::Tyhjä,
            6 => Tyyppi::Lista(Box::new(self.tyyppi(syvyys + 1)?)),
            7 => Tyyppi::Valinnainen(Box::new(self.tyyppi(syvyys + 1)?)),
            8 => Tyyppi::Tulos(Box::new(self.tyyppi(syvyys + 1)?)),
            9 => Tyyppi::Tietue(self.merkkijono()?),
            10 => Tyyppi::Tuntematon(self.merkkijono()?),
            muu => {
                return Err(Sopimusvirhe::uusi(format!(
                    "tuntematon tyyppitunniste {muu}"
                )))
            }
        })
    }
}

pub fn crc32(tavut: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in tavut {
        crc ^= b as u32;
        for _ in 0..8 {
            let maski = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & maski);
        }
    }
    !crc
}

pub fn kirjoita(sopimus: &Sopimus) -> Tulos<Vec<u8>> {
    if sopimus.nimi.trim().is_empty() {
        return Err(Sopimusvirhe::uusi("sopimuksella täytyy olla nimi"));
    }
    if sopimus.toiminnot.len() > SUURIN_MÄÄRÄ {
        return Err(Sopimusvirhe::uusi("liian monta toimintoa sopimuksessa"));
    }
    let mut k = Kirjoittaja::default();
    k.tavut.extend_from_slice(TAIKA);
    k.u16(VERSIO);
    k.u16(0);
    k.merkkijono(&sopimus.nimi)?;
    k.u16(sopimus.toiminnot.len() as u16);
    for t in &sopimus.toiminnot {
        k.merkkijono(&t.nimi)?;
        k.u16(t.parametrit.len() as u16);
        for p in &t.parametrit {
            k.merkkijono(&p.nimi)?;
            k.tyyppi(&p.tyyppi)?;
        }
        k.tyyppi(&t.tulos)?;
    }
    let summa = crc32(&k.tavut);
    k.u32(summa);
    Ok(k.tavut)
}

pub fn lue(tavut: &[u8]) -> Tulos<Sopimus> {
    if tavut.len() < 12 {
        return Err(Sopimusvirhe::uusi("sopimustiedosto on liian lyhyt"));
    }
    let (runko, summa) = tavut.split_at(tavut.len() - 4);
    let odotettu = u32::from_le_bytes([summa[0], summa[1], summa[2], summa[3]]);
    if crc32(runko) != odotettu {
        return Err(Sopimusvirhe::uusi("sopimuksen CRC32 ei täsmää"));
    }
    if &runko[..8] != TAIKA {
        return Err(Sopimusvirhe::uusi("tiedosto ei ole Yhteyssopimus"));
    }
    let mut r = Lukija {
        tavut: runko,
        kohta: 8,
    };
    let versio = r.u16()?;
    if versio != VERSIO {
        return Err(Sopimusvirhe::uusi(format!(
            "sopimuksen versio {versio} ei ole tuettu"
        )));
    }
    let _liput = r.u16()?;
    let nimi = r.merkkijono()?;
    let n = r.u16()? as usize;
    if n > SUURIN_MÄÄRÄ {
        return Err(Sopimusvirhe::uusi("liian monta toimintoa sopimuksessa"));
    }
    let mut toiminnot = Vec::with_capacity(n);
    for _ in 0..n {
        let nimi = r.merkkijono()?;
        let pn = r.u16()? as usize;
        if pn > 64 {
            return Err(Sopimusvirhe::uusi("liian monta parametria toiminnossa"));
        }
        let mut parametrit = Vec::with_capacity(pn);
        for _ in 0..pn {
            parametrit.push(Parametri {
                nimi: r.merkkijono()?,
                tyyppi: r.tyyppi(0)?,
            });
        }
        toiminnot.push(Toiminto {
            nimi,
            parametrit,
            tulos: r.tyyppi(0)?,
        });
    }
    if r.kohta != runko.len() {
        return Err(Sopimusvirhe::uusi("sopimuksessa on ylimääräistä dataa"));
    }
    Ok(Sopimus { nimi, toiminnot })
}

impl Sopimus {
    pub fn toiminto(&self, nimi: &str) -> Option<&Toiminto> {
        self.toiminnot.iter().find(|t| t.nimi == nimi)
    }

    pub fn tarkista(&self) -> Tulos<()> {
        if self.nimi.trim().is_empty() {
            return Err(Sopimusvirhe::uusi("sopimuksen nimi puuttuu"));
        }
        let mut nimet = Vec::new();
        for t in &self.toiminnot {
            if t.nimi.trim().is_empty() {
                return Err(Sopimusvirhe::uusi("toiminnon nimi puuttuu"));
            }
            if nimet.contains(&t.nimi.as_str()) {
                return Err(Sopimusvirhe::uusi(format!(
                    "toiminto ‘{}’ on määritelty kahdesti",
                    t.nimi
                )));
            }
            nimet.push(t.nimi.as_str());
            if !t.tulos.on_tuettu() {
                return Err(Sopimusvirhe::uusi(format!(
                    "toiminnon ‘{}’ tulos on tuntematon",
                    t.nimi
                )));
            }
            for p in &t.parametrit {
                if p.nimi.trim().is_empty() {
                    return Err(Sopimusvirhe::uusi(format!(
                        "toiminnon ‘{}’ parametrilta puuttuu nimi",
                        t.nimi
                    )));
                }
                if !p.tyyppi.on_tuettu() {
                    return Err(Sopimusvirhe::uusi(format!(
                        "toiminnon ‘{}’ parametrin ‘{}’ tyyppi on tuntematon",
                        t.nimi, p.nimi
                    )));
                }
            }
        }
        Ok(())
    }
}

/// Tarkistaa yhden kutsun sopimusta vasten. Palauttaa toiminnon, jos
/// toimintotunniste ja parametrien nimet täsmäävät.
pub fn tarkista_kutsu<'a>(
    sopimus: &'a Sopimus,
    toiminto: &str,
    syotteet: &[String],
) -> Tulos<&'a Toiminto> {
    let t = sopimus
        .toiminto(toiminto)
        .ok_or_else(|| Sopimusvirhe::uusi(format!("toimintoa ‘{toiminto}’ ei ole sopimuksessa")))?;
    if t.parametrit.len() != syotteet.len() {
        return Err(Sopimusvirhe::uusi(format!(
            "toiminto ‘{toiminto}’ odottaa {} parametria, käyttö antaa {}",
            t.parametrit.len(),
            syotteet.len()
        )));
    }
    for (p, s) in t.parametrit.iter().zip(syotteet.iter()) {
        if &p.nimi != s {
            return Err(Sopimusvirhe::uusi(format!(
                "toiminnon ‘{toiminto}’ parametri ‘{}’ ei vastaa käyttöä ‘{s}’",
                p.nimi
            )));
        }
    }
    Ok(t)
}

#[cfg(test)]
mod kokeet {
    use super::*;

    fn sopimus() -> Sopimus {
        Sopimus {
            nimi: "Varasto".into(),
            toiminnot: vec![Toiminto {
                nimi: "lisaa".into(),
                parametrit: vec![
                    Parametri {
                        nimi: "tunnus".into(),
                        tyyppi: Tyyppi::Teksti,
                    },
                    Parametri {
                        nimi: "maara".into(),
                        tyyppi: Tyyppi::Kokonaisluku,
                    },
                ],
                tulos: Tyyppi::Teksti,
            }],
        }
    }

    #[test]
    fn edestakainen_koodaus() {
        let data = kirjoita(&sopimus()).unwrap();
        let takaisin = lue(&data).unwrap();
        assert_eq!(takaisin, sopimus());
    }

    #[test]
    fn crc_virhe_hylataan() {
        let mut data = kirjoita(&sopimus()).unwrap();
        let v = data.len() - 1;
        data[v] ^= 0xFF;
        assert!(lue(&data).is_err());
    }

    #[test]
    fn kutsu_tarkistetaan() {
        let s = sopimus();
        let ok = ["tunnus".to_string(), "maara".to_string()];
        assert!(tarkista_kutsu(&s, "lisaa", &ok).is_ok());
        let vaara = ["tunnus".to_string(), "nimi".to_string()];
        assert!(tarkista_kutsu(&s, "lisaa", &vaara).is_err());
    }
}
