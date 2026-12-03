//! Loimun oma alueasettelu. Mitat lasketaan loogisissa pisteissä; piirto
//! skaalataan näytön DPI-kertoimella vasta rasterointivaiheessa.

use crate::fontti;
use loimu_nayttokoodi::*;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Suorakaide {
    pub x: f32,
    pub y: f32,
    pub leveys: f32,
    pub korkeus: f32,
}

impl Suorakaide {
    pub fn uusi(x: f32, y: f32, leveys: f32, korkeus: f32) -> Self {
        Self {
            x,
            y,
            leveys,
            korkeus,
        }
    }
    pub fn sisennä(self, n: f32) -> Self {
        Self {
            x: self.x + n,
            y: self.y + n,
            leveys: (self.leveys - n * 2.0).max(0.0),
            korkeus: (self.korkeus - n * 2.0).max(0.0),
        }
    }
    pub fn sisältää(self, x: f32, y: f32) -> bool {
        x >= self.x && y >= self.y && x <= self.x + self.leveys && y <= self.y + self.korkeus
    }
    pub fn oikea(self) -> f32 {
        self.x + self.leveys
    }
    pub fn ala(self) -> f32 {
        self.y + self.korkeus
    }
}

#[derive(Debug, Clone)]
pub enum AseteltuLaji {
    Alue {
        suunta: Suunta,
        kerros: bool,
    },
    Teksti {
        rivit: Vec<String>,
        koko: f32,
        vahva: bool,
        väri: Option<Väri>,
    },
    Syöte {
        sidos: String,
        vihje: String,
        arvo: String,
        fokus: bool,
        kursori: usize,
    },
    Painike {
        teksti: String,
        tapahtuma: String,
    },
    Taulukko {
        lähde: String,
        sarakkeet: Vec<Sarake>,
        rivit: Vec<Vec<String>>,
    },
}

#[derive(Debug, Clone)]
pub struct Aseteltu {
    pub suorakaide: Suorakaide,
    pub aine: Option<String>,
    pub laji: AseteltuLaji,
    pub lapset: Vec<Aseteltu>,
    pub avaimet: Vec<String>,
}

#[derive(Debug, Clone)]
pub enum Osuma {
    Painike { tapahtuma: String },
    Syöte { sidos: String },
    Taulukko { lähde: String },
    EiMitään,
}

fn aine<'a>(ohjelma: &'a Nayttokoodi, nimi: &Option<String>) -> Option<&'a Aine> {
    let nimi = nimi.as_ref()?;
    ohjelma.aineet.iter().find(|a| &a.nimi == nimi)
}

fn sisennys(ohjelma: &Nayttokoodi, nimi: &Option<String>, varalla: f32) -> f32 {
    aine(ohjelma, nimi)
        .map(|a| a.sisennys)
        .filter(|v| *v > 0.0)
        .unwrap_or(varalla)
}

fn mittaa(
    ohjelma: &Nayttokoodi,
    solmu: &Solmu,
    saatavilla_leveys: f32,
    saatavilla_korkeus: f32,
    tila: &BTreeMap<String, String>,
    syotteet: &BTreeMap<String, String>,
) -> (f32, f32) {
    match solmu {
        Solmu::Alue(a) => {
            let s = sisennys(ohjelma, &a.aine, a.sisennys);
            let sisä_leveys = (saatavilla_leveys - s * 2.0).max(0.0);
            let sisä_korkeus = (saatavilla_korkeus - s * 2.0).max(0.0);
            let mut lapset_mitat = Vec::new();
            for lapsi in &a.lapset {
                lapset_mitat.push(mittaa(
                    ohjelma,
                    lapsi,
                    sisä_leveys,
                    sisä_korkeus,
                    tila,
                    syotteet,
                ));
            }
            let väli = a.väli.max(0.0);
            let (leveys, korkeus) = match a.suunta {
                Suunta::Vaaka => {
                    let mut w = 0.0f32;
                    let mut h = 0.0f32;
                    for ((lapsi, (cw, ch)), i) in a.lapset.iter().zip(lapset_mitat.iter()).zip(0..)
                    {
                        let k = match a.lapset[i] {
                            _ => (),
                        };
                        let _ = k;
                        let cw = match lapsi {
                            Solmu::Alue(x) if x.leveys == Koko::Täyttää => 0.0,
                            _ => *cw,
                        };
                        w += cw;
                        if i > 0 {
                            w += väli;
                        }
                        h = h.max(*ch);
                    }
                    (w, h)
                }
                Suunta::Pysty => {
                    let mut w = 0.0f32;
                    let mut h = 0.0f32;
                    for (i, (lapsi, (cw, ch))) in
                        a.lapset.iter().zip(lapset_mitat.iter()).enumerate()
                    {
                        let ch = match lapsi {
                            Solmu::Alue(x) if x.korkeus == Koko::Täyttää => 0.0,
                            _ => *ch,
                        };
                        h += ch;
                        if i > 0 {
                            h += väli;
                        }
                        w = w.max(*cw);
                    }
                    (w, h)
                }
                Suunta::Päällekkäin => {
                    let mut w = 0.0f32;
                    let mut h = 0.0f32;
                    for (cw, ch) in lapset_mitat {
                        w = w.max(cw);
                        h = h.max(ch);
                    }
                    (w, h)
                }
            };
            let leveys = match a.leveys {
                Koko::Kiinteä(n) => n,
                Koko::Täyttää => saatavilla_leveys,
                Koko::Auto => leveys + s * 2.0,
            };
            let korkeus = match a.korkeus {
                Koko::Kiinteä(n) => n,
                Koko::Täyttää => saatavilla_korkeus,
                Koko::Auto => korkeus + s * 2.0,
            };
            (leveys.max(0.0), korkeus.max(0.0))
        }
        Solmu::Teksti(t) => {
            let rivit = fontti::rivitä(
                match &t.sidos {
                    Sidos::Vakio(s) => s,
                    Sidos::Tila(k) => tila.get(k).map(String::as_str).unwrap_or(""),
                },
                t.koko,
                t.paino == Paino::Vahva,
                saatavilla_leveys,
            )
            .unwrap_or_default();
            let leveys = rivit
                .iter()
                .map(|r| fontti::rivin_leveys(r, t.koko, t.paino == Paino::Vahva).unwrap_or(0.0))
                .fold(0.0f32, f32::max);
            (
                leveys.min(saatavilla_leveys),
                fontti::tekstin_korkeus(t.koko, rivit.len()),
            )
        }
        Solmu::Syöte(s) => {
            let arvo = syotteet.get(&s.sidos).map(String::as_str).unwrap_or("");
            let tekstin_leveys = fontti::rivin_leveys(arvo, 15.0, false).unwrap_or(0.0);
            (s.leveys.max(tekstin_leveys + 28.0), 46.0)
        }
        Solmu::Painike(p) => {
            let tekstin_leveys = fontti::rivin_leveys(&p.teksti, 15.0, true).unwrap_or(0.0);
            (p.leveys.max(tekstin_leveys + 32.0), 46.0)
        }
        Solmu::Taulukko(t) => {
            let kiinteä: f32 = t
                .sarakkeet
                .iter()
                .map(|s| if s.leveys > 0.0 { s.leveys } else { 160.0 })
                .sum();
            (
                kiinteä.max(320.0).min(saatavilla_leveys),
                saatavilla_korkeus.max(180.0),
            )
        }
    }
}

fn sijoita(
    ohjelma: &Nayttokoodi,
    solmu: &Solmu,
    suorakaide: Suorakaide,
    tila: &BTreeMap<String, String>,
    syotteet: &BTreeMap<String, String>,
    fokus: &Option<String>,
) -> Aseteltu {
    match solmu {
        Solmu::Alue(a) => {
            let s = sisennys(ohjelma, &a.aine, a.sisennys);
            let sisä = suorakaide.sisennä(s);
            let lapsia = a.lapset.len();
            let väli = a.väli.max(0.0);
            let käytettävissä = match a.suunta {
                Suunta::Vaaka => (sisä.leveys - väli * (lapsia.saturating_sub(1) as f32)).max(0.0),
                Suunta::Pysty => (sisä.korkeus - väli * (lapsia.saturating_sub(1) as f32)).max(0.0),
                Suunta::Päällekkäin => 0.0,
            };
            let mut mitat = Vec::new();
            for lapsi in &a.lapset {
                mitat.push(mittaa(
                    ohjelma,
                    lapsi,
                    sisä.leveys,
                    sisä.korkeus,
                    tila,
                    syotteet,
                ));
            }
            let mut täyttävät = 0usize;
            let mut kiinteät = 0.0f32;
            for (lapsi, (w, h)) in a.lapset.iter().zip(mitat.iter()) {
                match (a.suunta, lapsi) {
                    (Suunta::Vaaka, Solmu::Alue(x)) => match x.leveys {
                        Koko::Täyttää => täyttävät += 1,
                        Koko::Kiinteä(n) => kiinteät += n,
                        Koko::Auto => kiinteät += *w,
                    },
                    (Suunta::Vaaka, _) => kiinteät += *w,
                    (Suunta::Pysty, Solmu::Alue(x)) => match x.korkeus {
                        Koko::Täyttää => täyttävät += 1,
                        Koko::Kiinteä(n) => kiinteät += n,
                        Koko::Auto => kiinteät += *h,
                    },
                    (Suunta::Pysty, _) => kiinteät += *h,
                    (Suunta::Päällekkäin, _) => {}
                }
            }
            let jaettava = if täyttävät > 0 {
                ((käytettävissä - kiinteät) / täyttävät as f32).max(0.0)
            } else {
                0.0
            };
            let mut sijainti = match a.suunta {
                Suunta::Vaaka => sisä.x,
                Suunta::Pysty => sisä.y,
                Suunta::Päällekkäin => 0.0,
            };
            let mut lapset = Vec::new();
            for (i, (lapsi, (mw, mh))) in a.lapset.iter().zip(mitat.iter()).enumerate() {
                let (leveys, korkeus) = match a.suunta {
                    Suunta::Vaaka => {
                        let w = match lapsi {
                            Solmu::Alue(x) => match x.leveys {
                                Koko::Kiinteä(n) => n,
                                Koko::Täyttää => jaettava,
                                Koko::Auto => *mw,
                            },
                            _ => *mw,
                        };
                        let h = match lapsi {
                            Solmu::Alue(x) => match x.korkeus {
                                Koko::Kiinteä(n) => n.min(sisä.korkeus),
                                Koko::Täyttää => sisä.korkeus,
                                Koko::Auto => *mh,
                            },
                            _ => sisä.korkeus,
                        };
                        (w.min(sisä.leveys), h)
                    }
                    Suunta::Pysty => {
                        let h = match lapsi {
                            Solmu::Alue(x) => match x.korkeus {
                                Koko::Kiinteä(n) => n,
                                Koko::Täyttää => jaettava,
                                Koko::Auto => *mh,
                            },
                            _ => *mh,
                        };
                        let w = match lapsi {
                            Solmu::Alue(x) => match x.leveys {
                                Koko::Kiinteä(n) => n.min(sisä.leveys),
                                Koko::Täyttää => sisä.leveys,
                                Koko::Auto => sisä.leveys,
                            },
                            _ => sisä.leveys,
                        };
                        (w, h.min(sisä.korkeus))
                    }
                    Suunta::Päällekkäin => (sisä.leveys, sisä.korkeus),
                };
                let rect = match a.suunta {
                    Suunta::Vaaka => Suorakaide::uusi(sijainti, sisä.y, leveys, korkeus),
                    Suunta::Pysty => Suorakaide::uusi(sisä.x, sijainti, leveys, korkeus),
                    Suunta::Päällekkäin => sisä,
                };
                lapset.push(sijoita(ohjelma, lapsi, rect, tila, syotteet, fokus));
                if i + 1 < a.lapset.len() {
                    match a.suunta {
                        Suunta::Vaaka => sijainti += leveys + väli,
                        Suunta::Pysty => sijainti += korkeus + väli,
                        Suunta::Päällekkäin => {}
                    }
                }
            }
            let mut avaimet = Vec::new();
            for lapsi in &lapset {
                avaimet.extend(lapsi.avaimet.iter().cloned());
            }
            Aseteltu {
                suorakaide,
                aine: a.aine.clone(),
                laji: AseteltuLaji::Alue {
                    suunta: a.suunta,
                    kerros: a.kerros,
                },
                lapset,
                avaimet,
            }
        }
        Solmu::Teksti(t) => {
            let (sisalto, avain) = match &t.sidos {
                Sidos::Vakio(s) => (s.clone(), None),
                Sidos::Tila(k) => (tila.get(k).cloned().unwrap_or_default(), Some(k.clone())),
            };
            let rivit =
                fontti::rivitä(&sisalto, t.koko, t.paino == Paino::Vahva, suorakaide.leveys)
                    .unwrap_or_else(|_| vec![sisalto]);
            Aseteltu {
                suorakaide,
                aine: t.aine.clone(),
                laji: AseteltuLaji::Teksti {
                    rivit,
                    koko: t.koko,
                    vahva: t.paino == Paino::Vahva,
                    väri: t.väri,
                },
                lapset: Vec::new(),
                avaimet: avain.into_iter().collect(),
            }
        }
        Solmu::Syöte(s) => {
            let arvo = syotteet.get(&s.sidos).cloned().unwrap_or_default();
            Aseteltu {
                suorakaide,
                aine: None,
                laji: AseteltuLaji::Syöte {
                    sidos: s.sidos.clone(),
                    vihje: s.vihje.clone(),
                    arvo,
                    fokus: fokus.as_deref() == Some(s.sidos.as_str()),
                    kursori: syotteet
                        .get(&s.sidos)
                        .map(|a| a.chars().count())
                        .unwrap_or(0),
                },
                lapset: Vec::new(),
                avaimet: vec![format!("syöte:{}", s.sidos)],
            }
        }
        Solmu::Painike(p) => Aseteltu {
            suorakaide,
            aine: None,
            laji: AseteltuLaji::Painike {
                teksti: p.teksti.clone(),
                tapahtuma: p.tapahtuma.clone(),
            },
            lapset: Vec::new(),
            avaimet: Vec::new(),
        },
        Solmu::Taulukko(t) => {
            let (rivit, avain) = match tila.get(&t.lähde) {
                Some(arvo) => (jaa_rivit(arvo), Some(format!("taulu:{}", t.lähde))),
                None => (Vec::new(), Some(format!("taulu:{}", t.lähde))),
            };
            Aseteltu {
                suorakaide,
                aine: None,
                laji: AseteltuLaji::Taulukko {
                    lähde: t.lähde.clone(),
                    sarakkeet: t.sarakkeet.clone(),
                    rivit,
                },
                lapset: Vec::new(),
                avaimet: avain.into_iter().collect(),
            }
        }
    }
}

pub fn asettele(
    ohjelma: &Nayttokoodi,
    tila: &BTreeMap<String, String>,
    syotteet: &BTreeMap<String, String>,
    fokus: &Option<String>,
    leveys: f32,
    korkeus: f32,
) -> Vec<Aseteltu> {
    let s = aine(ohjelma, &ohjelma.kentta.aine)
        .map(|a| a.sisennys)
        .filter(|v| *v > 0.0)
        .unwrap_or(28.0);
    let sisä = Suorakaide::uusi(0.0, 0.0, leveys, korkeus).sisennä(s);
    let lapsia = ohjelma.juuri.len();
    let väli = 18.0;
    let käytettävissä = (sisä.korkeus - väli * (lapsia.saturating_sub(1) as f32)).max(0.0);
    let mut mitat = Vec::new();
    for solmu in &ohjelma.juuri {
        mitat.push(mittaa(
            ohjelma,
            solmu,
            sisä.leveys,
            sisä.korkeus,
            tila,
            syotteet,
        ));
    }
    let mut täyttävät = 0usize;
    let mut kiinteät = 0.0f32;
    for (solmu, (_, h)) in ohjelma.juuri.iter().zip(mitat.iter()) {
        match solmu {
            Solmu::Alue(a) => match a.korkeus {
                Koko::Täyttää => täyttävät += 1,
                Koko::Kiinteä(n) => kiinteät += n,
                Koko::Auto => kiinteät += *h,
            },
            _ => kiinteät += *h,
        }
    }
    let jaettava = if täyttävät > 0 {
        ((käytettävissä - kiinteät) / täyttävät as f32).max(0.0)
    } else {
        0.0
    };
    let mut y = sisä.y;
    let mut ulos = Vec::new();
    for (i, (solmu, (_, mh))) in ohjelma.juuri.iter().zip(mitat.iter()).enumerate() {
        let korkeus = match solmu {
            Solmu::Alue(a) => match a.korkeus {
                Koko::Kiinteä(n) => n,
                Koko::Täyttää => jaettava,
                Koko::Auto => *mh,
            },
            _ => *mh,
        };
        let korkeus = korkeus.min(sisä.ala() - y).max(0.0);
        let rect = Suorakaide::uusi(sisä.x, y, sisä.leveys, korkeus);
        ulos.push(sijoita(ohjelma, solmu, rect, tila, syotteet, fokus));
        y += korkeus;
        if i + 1 < ohjelma.juuri.len() {
            y += väli;
        }
    }
    ulos
}

pub fn etsi_osuma(aseteltu: &[Aseteltu], x: f32, y: f32) -> Osuma {
    for solmu in aseteltu.iter().rev() {
        if let Some(o) = etsi_solmusta(solmu, x, y) {
            return o;
        }
    }
    Osuma::EiMitään
}

fn etsi_solmusta(solmu: &Aseteltu, x: f32, y: f32) -> Option<Osuma> {
    if !solmu.suorakaide.sisältää(x, y) {
        return None;
    }
    for lapsi in solmu.lapset.iter().rev() {
        if let Some(o) = etsi_solmusta(lapsi, x, y) {
            return Some(o);
        }
    }
    match &solmu.laji {
        AseteltuLaji::Painike { tapahtuma, .. } => Some(Osuma::Painike {
            tapahtuma: tapahtuma.clone(),
        }),
        AseteltuLaji::Syöte { sidos, .. } => Some(Osuma::Syöte {
            sidos: sidos.clone(),
        }),
        AseteltuLaji::Taulukko { lähde, .. } => Some(Osuma::Taulukko {
            lähde: lähde.clone(),
        }),
        _ => None,
    }
}

pub fn jaa_rivit(teksti: &str) -> Vec<Vec<String>> {
    let mut rivit = Vec::new();
    for rivi in teksti.split('\n') {
        if rivi.is_empty() {
            continue;
        }
        let mut kentät = Vec::new();
        for kentta in rivi.split('\t') {
            kentät.push(pura_kentta(kentta));
        }
        rivit.push(kentät);
    }
    rivit
}

fn pura_kentta(teksti: &str) -> String {
    let mut ulos = String::with_capacity(teksti.len());
    let mut pako = false;
    for m in teksti.chars() {
        if pako {
            match m {
                't' => ulos.push('\t'),
                'n' => ulos.push('\n'),
                'r' => ulos.push('\r'),
                '\\' => ulos.push('\\'),
                muu => {
                    ulos.push('\\');
                    ulos.push(muu);
                }
            }
            pako = false;
        } else if m == '\\' {
            pako = true;
        } else {
            ulos.push(m);
        }
    }
    if pako {
        ulos.push('\\');
    }
    ulos
}

pub fn kerää_syotteet(aseteltu: &[Aseteltu], ulos: &mut Vec<String>) {
    for s in aseteltu {
        match &s.laji {
            AseteltuLaji::Syöte { sidos, .. } => ulos.push(sidos.clone()),
            _ => {}
        }
        kerää_syotteet(&s.lapset, ulos);
    }
}
