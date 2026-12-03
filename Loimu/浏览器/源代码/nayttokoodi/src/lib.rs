//! Loimu-näyttökoodi: oma visuaalinen komentojoukko ja `.loimub`-binääri.
//!
//! Tiedosto ei sisällä HTML:ää, CSS:ää eikä JavaScriptiä. Se sisältää
//! Loimun omia visuaalisia käskyjä, jotka selain tulkitsee ja joista se
//! rakentaa visuaalisen puun, laskee alueet ja tuottaa piirtokäskyt.

use std::fmt;

pub const TAIKA: &[u8; 8] = b"LOIMUB01";
pub const VERSIO: u16 = 1;
pub const SUURIN_SYVYYS: usize = 128;
pub const SUURIN_MÄÄRÄ: usize = 100_000;

#[derive(Debug, Clone)]
pub struct Nayttokoodi {
    pub kentta: Kentta,
    pub aineet: Vec<Aine>,
    pub tila: Vec<(String, String)>,
    pub juuri: Vec<Solmu>,
    pub viestit: Vec<Viesti>,
}

#[derive(Debug, Clone)]
pub struct Kentta {
    pub nimi: String,
    pub leveys: f32,
    pub korkeus: f32,
    pub yhteys: String,
    pub aloitus: Option<String>,
    pub aine: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Aine {
    pub nimi: String,
    pub tausta: Option<Väri>,
    pub teksti: Option<Väri>,
    pub reuna: Option<Väri>,
    pub reunuksen_leveys: f32,
    pub pyöreys: f32,
    pub sisennys: f32,
}

impl Aine {
    pub fn oletus() -> Self {
        Self {
            nimi: "Oletus".into(),
            tausta: None,
            teksti: None,
            reuna: None,
            reunuksen_leveys: 0.0,
            pyöreys: 0.0,
            sisennys: 0.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Väri {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Väri {
    pub const fn uusi(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }
    pub fn tumma(self, kerroin: f32) -> Self {
        Self {
            r: (self.r as f32 * kerroin).clamp(0.0, 255.0) as u8,
            g: (self.g as f32 * kerroin).clamp(0.0, 255.0) as u8,
            b: (self.b as f32 * kerroin).clamp(0.0, 255.0) as u8,
            a: self.a,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Suunta {
    Pysty,
    Vaaka,
    Päällekkäin,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Koko {
    Auto,
    Täyttää,
    Kiinteä(f32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Paino {
    Normaali,
    Vahva,
}

#[derive(Debug, Clone)]
pub enum Solmu {
    Alue(Alue),
    Teksti(Teksti),
    Syöte(Syöte),
    Painike(Painike),
    Taulukko(Taulukko),
}

#[derive(Debug, Clone)]
pub struct Alue {
    pub nimi: String,
    pub leveys: Koko,
    pub korkeus: Koko,
    pub suunta: Suunta,
    pub väli: f32,
    pub sisennys: f32,
    pub aine: Option<String>,
    pub kerros: bool,
    pub lapset: Vec<Solmu>,
}

#[derive(Debug, Clone)]
pub struct Teksti {
    pub sidos: Sidos,
    pub koko: f32,
    pub paino: Paino,
    pub väri: Option<Väri>,
    pub aine: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Sidos {
    Vakio(String),
    Tila(String),
}

#[derive(Debug, Clone)]
pub struct Syöte {
    pub sidos: String,
    pub vihje: String,
    pub leveys: f32,
}

#[derive(Debug, Clone)]
pub struct Painike {
    pub teksti: String,
    pub tapahtuma: String,
    pub leveys: f32,
}

#[derive(Debug, Clone)]
pub struct Taulukko {
    pub lähde: String,
    pub sarakkeet: Vec<Sarake>,
}

#[derive(Debug, Clone)]
pub struct Sarake {
    pub avain: String,
    pub otsikko: String,
    pub leveys: f32,
}

#[derive(Debug, Clone)]
pub struct Viesti {
    pub nimi: String,
    pub pyyntö: Option<String>,
    pub syötteet: Vec<String>,
    pub vastaus: Option<String>,
    pub virhe: Option<String>,
    pub sitten: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Nayttovirhe {
    pub viesti: String,
    pub kohta: Option<usize>,
}

impl Nayttovirhe {
    pub fn uusi(viesti: impl Into<String>) -> Self {
        Self {
            viesti: viesti.into(),
            kohta: None,
        }
    }
    pub fn kohdassa(viesti: impl Into<String>, kohta: usize) -> Self {
        Self {
            viesti: viesti.into(),
            kohta: Some(kohta),
        }
    }
}

impl fmt::Display for Nayttovirhe {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.kohta {
            Some(k) => write!(f, "Loimu-näyttökoodivirhe kohdassa {k}: {}", self.viesti),
            None => write!(f, "Loimu-näyttökoodivirhe: {}", self.viesti),
        }
    }
}

impl std::error::Error for Nayttovirhe {}

pub type Tulos<T> = Result<T, Nayttovirhe>;

// ------------------------- binäärikirjoitus -------------------------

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
    fn f32(&mut self, v: f32) {
        self.tavut.extend_from_slice(&v.to_le_bytes());
    }
    fn merkkijono(&mut self, s: &str) -> Tulos<()> {
        let tavut = s.as_bytes();
        if tavut.len() > 1 << 20 {
            return Err(Nayttovirhe::uusi(
                "merkkijono on liian pitkä näyttökoodissa",
            ));
        }
        self.u32(tavut.len() as u32);
        self.tavut.extend_from_slice(tavut);
        Ok(())
    }
    fn valinnainen_merkkijono(&mut self, s: &Option<String>) -> Tulos<()> {
        match s {
            Some(v) => {
                self.u8(1);
                self.merkkijono(v)?;
            }
            None => self.u8(0),
        }
        Ok(())
    }
    fn väri(&mut self, v: Option<Väri>) {
        match v {
            Some(v) => {
                self.u8(1);
                self.u8(v.r);
                self.u8(v.g);
                self.u8(v.b);
                self.u8(v.a);
            }
            None => self.u8(0),
        }
    }
    fn koko(&mut self, k: Koko) {
        match k {
            Koko::Auto => self.u8(0),
            Koko::Täyttää => self.u8(1),
            Koko::Kiinteä(v) => {
                self.u8(2);
                self.f32(v);
            }
        }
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
            .ok_or_else(|| Nayttovirhe::uusi("näyttökoodi päättyi kesken"))?;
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
    fn f32(&mut self) -> Tulos<f32> {
        Ok(f32::from_bits(self.u32()?))
    }
    fn merkkijono(&mut self) -> Tulos<String> {
        let n = self.u32()? as usize;
        if n > 1 << 20 {
            return Err(Nayttovirhe::uusi(
                "merkkijono on liian pitkä näyttökoodissa",
            ));
        }
        let loppu = self.kohta.saturating_add(n);
        let tavut = self
            .tavut
            .get(self.kohta..loppu)
            .ok_or_else(|| Nayttovirhe::uusi("merkkijono ylittää näyttökoodin rajan"))?;
        self.kohta = loppu;
        String::from_utf8(tavut.to_vec())
            .map_err(|_| Nayttovirhe::uusi("näyttökoodin merkkijono ei ole UTF-8:aa"))
    }
    fn valinnainen_merkkijono(&mut self) -> Tulos<Option<String>> {
        if self.u8()? == 0 {
            Ok(None)
        } else {
            Ok(Some(self.merkkijono()?))
        }
    }
    fn väri(&mut self) -> Tulos<Option<Väri>> {
        if self.u8()? == 0 {
            return Ok(None);
        }
        Ok(Some(Väri::uusi(
            self.u8()?,
            self.u8()?,
            self.u8()?,
            self.u8()?,
        )))
    }
    fn koko(&mut self) -> Tulos<Koko> {
        match self.u8()? {
            0 => Ok(Koko::Auto),
            1 => Ok(Koko::Täyttää),
            2 => Ok(Koko::Kiinteä(self.f32()?)),
            _ => Err(Nayttovirhe::uusi("tuntematon kokokoodi")),
        }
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

fn kirjoita_solmu(k: &mut Kirjoittaja, solmu: &Solmu) -> Tulos<()> {
    match solmu {
        Solmu::Alue(a) => {
            k.u8(1);
            k.merkkijono(&a.nimi)?;
            k.koko(a.leveys);
            k.koko(a.korkeus);
            k.u8(match a.suunta {
                Suunta::Pysty => 0,
                Suunta::Vaaka => 1,
                Suunta::Päällekkäin => 2,
            });
            k.f32(a.väli);
            k.f32(a.sisennys);
            k.valinnainen_merkkijono(&a.aine)?;
            k.u8(u8::from(a.kerros));
            k.u32(a.lapset.len() as u32);
            for lapsi in &a.lapset {
                kirjoita_solmu(k, lapsi)?;
            }
        }
        Solmu::Teksti(t) => {
            k.u8(2);
            match &t.sidos {
                Sidos::Vakio(s) => {
                    k.u8(0);
                    k.merkkijono(s)?;
                }
                Sidos::Tila(s) => {
                    k.u8(1);
                    k.merkkijono(s)?;
                }
            }
            k.f32(t.koko);
            k.u8(match t.paino {
                Paino::Normaali => 0,
                Paino::Vahva => 1,
            });
            k.väri(t.väri);
            k.valinnainen_merkkijono(&t.aine)?;
        }
        Solmu::Syöte(s) => {
            k.u8(3);
            k.merkkijono(&s.sidos)?;
            k.merkkijono(&s.vihje)?;
            k.f32(s.leveys);
        }
        Solmu::Painike(p) => {
            k.u8(4);
            k.merkkijono(&p.teksti)?;
            k.merkkijono(&p.tapahtuma)?;
            k.f32(p.leveys);
        }
        Solmu::Taulukko(t) => {
            k.u8(5);
            k.merkkijono(&t.lähde)?;
            k.u32(t.sarakkeet.len() as u32);
            for s in &t.sarakkeet {
                k.merkkijono(&s.avain)?;
                k.merkkijono(&s.otsikko)?;
                k.f32(s.leveys);
            }
        }
    }
    Ok(())
}

fn lue_solmu(r: &mut Lukija<'_>, syvyys: usize) -> Tulos<Solmu> {
    if syvyys > SUURIN_SYVYYS {
        return Err(Nayttovirhe::uusi("visuaalinen puu on liian syvä"));
    }
    match r.u8()? {
        1 => {
            let nimi = r.merkkijono()?;
            let leveys = r.koko()?;
            let korkeus = r.koko()?;
            let suunta = match r.u8()? {
                0 => Suunta::Pysty,
                1 => Suunta::Vaaka,
                2 => Suunta::Päällekkäin,
                _ => return Err(Nayttovirhe::uusi("tuntematon alueen suunta")),
            };
            let väli = r.f32()?;
            let sisennys = r.f32()?;
            let aine = r.valinnainen_merkkijono()?;
            let kerros = r.u8()? != 0;
            let n = r.u32()? as usize;
            if n > SUURIN_MÄÄRÄ {
                return Err(Nayttovirhe::uusi("liian monta aluetta"));
            }
            let mut lapset = Vec::with_capacity(n);
            for _ in 0..n {
                lapset.push(lue_solmu(r, syvyys + 1)?);
            }
            Ok(Solmu::Alue(Alue {
                nimi,
                leveys,
                korkeus,
                suunta,
                väli,
                sisennys,
                aine,
                kerros,
                lapset,
            }))
        }
        2 => {
            let sidos = match r.u8()? {
                0 => Sidos::Vakio(r.merkkijono()?),
                1 => Sidos::Tila(r.merkkijono()?),
                _ => return Err(Nayttovirhe::uusi("tuntematon tekstin sidos")),
            };
            let koko = r.f32()?;
            let paino = match r.u8()? {
                0 => Paino::Normaali,
                1 => Paino::Vahva,
                _ => return Err(Nayttovirhe::uusi("tuntematon tekstin paino")),
            };
            let väri = r.väri()?;
            let aine = r.valinnainen_merkkijono()?;
            Ok(Solmu::Teksti(Teksti {
                sidos,
                koko,
                paino,
                väri,
                aine,
            }))
        }
        3 => Ok(Solmu::Syöte(Syöte {
            sidos: r.merkkijono()?,
            vihje: r.merkkijono()?,
            leveys: r.f32()?,
        })),
        4 => Ok(Solmu::Painike(Painike {
            teksti: r.merkkijono()?,
            tapahtuma: r.merkkijono()?,
            leveys: r.f32()?,
        })),
        5 => {
            let lähde = r.merkkijono()?;
            let n = r.u32()? as usize;
            if n > 64 {
                return Err(Nayttovirhe::uusi("liian monta taulukon saraketta"));
            }
            let mut sarakkeet = Vec::with_capacity(n);
            for _ in 0..n {
                sarakkeet.push(Sarake {
                    avain: r.merkkijono()?,
                    otsikko: r.merkkijono()?,
                    leveys: r.f32()?,
                });
            }
            Ok(Solmu::Taulukko(Taulukko { lähde, sarakkeet }))
        }
        _ => Err(Nayttovirhe::uusi("tuntematon visuaalinen käsky")),
    }
}

pub fn kirjoita(ohjelma: &Nayttokoodi) -> Tulos<Vec<u8>> {
    let mut k = Kirjoittaja::default();
    k.tavut.extend_from_slice(TAIKA);
    k.u16(VERSIO);
    k.u16(0);
    k.merkkijono(&ohjelma.kentta.nimi)?;
    k.f32(ohjelma.kentta.leveys);
    k.f32(ohjelma.kentta.korkeus);
    k.merkkijono(&ohjelma.kentta.yhteys)?;
    k.valinnainen_merkkijono(&ohjelma.kentta.aloitus)?;
    k.valinnainen_merkkijono(&ohjelma.kentta.aine)?;

    k.u32(ohjelma.aineet.len() as u32);
    for a in &ohjelma.aineet {
        k.merkkijono(&a.nimi)?;
        k.väri(a.tausta);
        k.väri(a.teksti);
        k.väri(a.reuna);
        k.f32(a.reunuksen_leveys);
        k.f32(a.pyöreys);
        k.f32(a.sisennys);
    }

    k.u32(ohjelma.tila.len() as u32);
    for (nimi, arvo) in &ohjelma.tila {
        k.merkkijono(nimi)?;
        k.merkkijono(arvo)?;
    }

    k.u32(ohjelma.juuri.len() as u32);
    for s in &ohjelma.juuri {
        kirjoita_solmu(&mut k, s)?;
    }

    k.u32(ohjelma.viestit.len() as u32);
    for v in &ohjelma.viestit {
        k.merkkijono(&v.nimi)?;
        k.valinnainen_merkkijono(&v.pyyntö)?;
        k.u32(v.syötteet.len() as u32);
        for s in &v.syötteet {
            k.merkkijono(s)?;
        }
        k.valinnainen_merkkijono(&v.vastaus)?;
        k.valinnainen_merkkijono(&v.virhe)?;
        k.valinnainen_merkkijono(&v.sitten)?;
    }

    let tarkistussumma = crc32(&k.tavut);
    k.u32(tarkistussumma);
    Ok(k.tavut)
}

pub fn lue(tavut: &[u8]) -> Tulos<Nayttokoodi> {
    if tavut.len() < 16 {
        return Err(Nayttovirhe::uusi("näyttökooditiedosto on liian lyhyt"));
    }
    let (runko, summa_tavut) = tavut.split_at(tavut.len() - 4);
    let odotettu = u32::from_le_bytes([
        summa_tavut[0],
        summa_tavut[1],
        summa_tavut[2],
        summa_tavut[3],
    ]);
    if crc32(runko) != odotettu {
        return Err(Nayttovirhe::uusi("näyttökoodin tarkistussumma ei täsmää"));
    }
    if &runko[..8] != TAIKA {
        return Err(Nayttovirhe::uusi("tiedosto ei ole Loimu-näyttökoodia"));
    }
    let mut r = Lukija {
        tavut: runko,
        kohta: 8,
    };
    let versio = r.u16()?;
    if versio != VERSIO {
        return Err(Nayttovirhe::uusi(format!(
            "näyttökoodin versio {versio} ei ole tuettu (tuettu: {VERSIO})"
        )));
    }
    let _liput = r.u16()?;
    let nimi = r.merkkijono()?;
    let leveys = r.f32()?;
    let korkeus = r.f32()?;
    if !(1.0..=100_000.0).contains(&leveys) || !(1.0..=100_000.0).contains(&korkeus) {
        return Err(Nayttovirhe::uusi("kentän mitat eivät ole kelvollisia"));
    }
    let yhteys = r.merkkijono()?;
    let aloitus = r.valinnainen_merkkijono()?;
    let aine = r.valinnainen_merkkijono()?;

    let aineiden_maara = r.u32()? as usize;
    if aineiden_maara > 4096 {
        return Err(Nayttovirhe::uusi("liian monta visuaalista materiaalia"));
    }
    let mut aineet = Vec::with_capacity(aineiden_maara);
    for _ in 0..aineiden_maara {
        aineet.push(Aine {
            nimi: r.merkkijono()?,
            tausta: r.väri()?,
            teksti: r.väri()?,
            reuna: r.väri()?,
            reunuksen_leveys: r.f32()?,
            pyöreys: r.f32()?,
            sisennys: r.f32()?,
        });
    }

    let tilan_maara = r.u32()? as usize;
    if tilan_maara > SUURIN_MÄÄRÄ {
        return Err(Nayttovirhe::uusi("liian monta tilan arvoa"));
    }
    let mut tila = Vec::with_capacity(tilan_maara);
    for _ in 0..tilan_maara {
        tila.push((r.merkkijono()?, r.merkkijono()?));
    }

    let solmujen_maara = r.u32()? as usize;
    if solmujen_maara > SUURIN_MÄÄRÄ {
        return Err(Nayttovirhe::uusi("liian monta juurisolmua"));
    }
    let mut juuri = Vec::with_capacity(solmujen_maara);
    for _ in 0..solmujen_maara {
        juuri.push(lue_solmu(&mut r, 0)?);
    }

    let viestien_maara = r.u32()? as usize;
    if viestien_maara > 4096 {
        return Err(Nayttovirhe::uusi("liian monta viestiä"));
    }
    let mut viestit = Vec::with_capacity(viestien_maara);
    for _ in 0..viestien_maara {
        let nimi = r.merkkijono()?;
        let pyyntö = r.valinnainen_merkkijono()?;
        let n = r.u32()? as usize;
        if n > 64 {
            return Err(Nayttovirhe::uusi("liian monta syötettä viestissä"));
        }
        let mut syötteet = Vec::with_capacity(n);
        for _ in 0..n {
            syötteet.push(r.merkkijono()?);
        }
        viestit.push(Viesti {
            nimi,
            pyyntö,
            syötteet,
            vastaus: r.valinnainen_merkkijono()?,
            virhe: r.valinnainen_merkkijono()?,
            sitten: r.valinnainen_merkkijono()?,
        });
    }

    if r.kohta != runko.len() {
        return Err(Nayttovirhe::uusi("näyttökoodissa on ylimääräistä dataa"));
    }

    let kentta = Kentta {
        nimi,
        leveys,
        korkeus,
        yhteys,
        aloitus,
        aine,
    };
    Ok(Nayttokoodi {
        kentta,
        aineet,
        tila,
        juuri,
        viestit,
    })
}
