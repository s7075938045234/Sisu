//! Loimun sovellustila, viestien kuljetus ja tapahtumien käsittely.
//! Käyttöliittymän tila on tilannekuva, jonka muutokset johtavat uuteen
//! asetteluun ja piirtoon. Syötekenttien keskeneräinen teksti säilytetään
//! erillään tilannekuvasta.

use crate::asettelu::{asettele, etsi_osuma, Aseteltu, AseteltuLaji, Osuma, Suorakaide};
use crate::piirto;
use loimu_nayttokoodi::{Nayttokoodi, Viesti};
use std::collections::BTreeMap;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::Duration;
use tiny_skia::Pixmap;

pub struct Vastaus {
    pub viesti: String,
    pub onnistui: bool,
    pub sisältö: String,
}

pub struct Sovellus {
    pub ohjelma: Nayttokoodi,
    pub tila: BTreeMap<String, String>,
    pub syotteet: BTreeMap<String, String>,
    pub fokus: Option<String>,
    pub leveys: f32,
    pub korkeus: f32,
    asettelu: Vec<Aseteltu>,
    lähettäjä: Sender<Vastaus>,
    vastaanottaja: Receiver<Vastaus>,
    odottavia: usize,
    julkinen_tila: String,
    muuttunut: bool,
    edellinen_tila: BTreeMap<String, String>,
    edellinen_syotteet: BTreeMap<String, String>,
    edellinen_fokus: Option<String>,
    likainen: Option<Suorakaide>,
    koko_likainen: bool,
    piirretty: bool,
}

fn kerää_alueet(
    solmut: &[Aseteltu],
    muuttuneet: &[String],
    ulos: &mut Vec<Suorakaide>,
    vanhempi: Option<Suorakaide>,
) {
    for solmu in solmut {
        let osuma = !matches!(solmu.laji, AseteltuLaji::Alue { .. })
            && solmu.avaimet.iter().any(|a| {
                muuttuneet
                    .iter()
                    .any(|k| a == k || a == &format!("syöte:{k}") || a == &format!("taulu:{k}"))
            });
        if osuma {
            ulos.push(solmu.suorakaide);
            if let Some(v) = vanhempi {
                ulos.push(v);
            }
        }
        kerää_alueet(&solmu.lapset, muuttuneet, ulos, Some(solmu.suorakaide));
    }
}

fn yhdistä_alueet(alueet: &[Suorakaide]) -> Option<Suorakaide> {
    let ensimmäinen = alueet.first()?;
    let mut x0 = ensimmäinen.x;
    let mut y0 = ensimmäinen.y;
    let mut x1 = ensimmäinen.oikea();
    let mut y1 = ensimmäinen.ala();
    for a in alueet.iter().skip(1) {
        x0 = x0.min(a.x);
        y0 = y0.min(a.y);
        x1 = x1.max(a.oikea());
        y1 = y1.max(a.ala());
    }
    Some(Suorakaide::uusi(
        (x0 - 2.0).max(0.0),
        (y0 - 2.0).max(0.0),
        (x1 - x0 + 4.0).max(0.0),
        (y1 - y0 + 4.0).max(0.0),
    ))
}

impl Sovellus {
    pub fn uusi(ohjelma: Nayttokoodi, leveys: Option<f32>, korkeus: Option<f32>) -> Self {
        let mut tila = BTreeMap::new();
        for (k, v) in &ohjelma.tila {
            tila.insert(k.clone(), v.clone());
        }
        let (lähettäjä, vastaanottaja) = channel();
        let leveys = leveys.unwrap_or(ohjelma.kentta.leveys);
        let korkeus = korkeus.unwrap_or(ohjelma.kentta.korkeus);
        let mut s = Self {
            ohjelma,
            tila,
            syotteet: BTreeMap::new(),
            fokus: None,
            leveys,
            korkeus,
            asettelu: Vec::new(),
            lähettäjä,
            vastaanottaja,
            odottavia: 0,
            julkinen_tila: "Valmis".into(),
            muuttunut: true,
            edellinen_tila: BTreeMap::new(),
            edellinen_syotteet: BTreeMap::new(),
            edellinen_fokus: None,
            likainen: None,
            koko_likainen: false,
            piirretty: false,
        };
        s.päivitä_asettelu();
        s
    }

    pub fn aloita(&mut self) {
        if let Some(aloitus) = self.ohjelma.kentta.aloitus.clone() {
            self.käynnistä_viesti(&aloitus);
        }
    }

    pub fn päivitä_asettelu(&mut self) {
        let vanha_asettelu = std::mem::take(&mut self.asettelu);
        let ensinmäinen = vanha_asettelu.is_empty();
        let koko = self.koko_likainen || ensinmäinen || !self.piirretty;
        let vanha_tila = std::mem::take(&mut self.edellinen_tila);
        let vanha_syotteet = std::mem::take(&mut self.edellinen_syotteet);
        let vanha_fokus = self.edellinen_fokus.clone();

        self.asettelu = asettele(
            &self.ohjelma,
            &self.tila,
            &self.syotteet,
            &self.fokus,
            self.leveys,
            self.korkeus,
        );
        self.muuttunut = true;

        if koko {
            self.likainen = Some(Suorakaide::uusi(0.0, 0.0, self.leveys, self.korkeus));
        } else {
            let mut muuttuneet = Vec::new();
            for (k, v) in &self.tila {
                if vanha_tila.get(k) != Some(v) {
                    muuttuneet.push(k.clone());
                }
            }
            for k in vanha_tila.keys() {
                if !self.tila.contains_key(k) {
                    muuttuneet.push(k.clone());
                }
            }
            for (k, v) in &self.syotteet {
                if vanha_syotteet.get(k) != Some(v) {
                    muuttuneet.push(k.clone());
                }
            }
            let fokus_muuttui = vanha_fokus != self.fokus;
            if fokus_muuttui {
                if let Some(f) = &vanha_fokus {
                    muuttuneet.push(f.clone());
                }
                if let Some(f) = &self.fokus {
                    muuttuneet.push(f.clone());
                }
            }
            let mut alueet = Vec::new();
            if muuttuneet.iter().any(|k| k == "tila" || k == "virhe") {
                self.likainen = Some(Suorakaide::uusi(0.0, 0.0, self.leveys, self.korkeus));
            } else {
                kerää_alueet(&vanha_asettelu, &muuttuneet, &mut alueet, None);
                kerää_alueet(&self.asettelu, &muuttuneet, &mut alueet, None);
                self.likainen = yhdistä_alueet(&alueet);
            }
        }
        self.koko_likainen = false;
        self.edellinen_tila = self.tila.clone();
        self.edellinen_syotteet = self.syotteet.clone();
        self.edellinen_fokus = self.fokus.clone();
    }

    pub fn muuta_koko(&mut self, leveys: f32, korkeus: f32) {
        if (leveys - self.leveys).abs() > 0.5 || (korkeus - self.korkeus).abs() > 0.5 {
            self.leveys = leveys.max(480.0);
            self.korkeus = korkeus.max(360.0);
            self.koko_likainen = true;
            self.päivitä_asettelu();
        }
    }

    pub fn klikkaa(&mut self, x: f32, y: f32) {
        match etsi_osuma(&self.asettelu, x, y) {
            Osuma::Painike { tapahtuma } => {
                self.fokus = None;
                self.käynnistä_viesti(&tapahtuma);
            }
            Osuma::Syöte { sidos } => {
                self.syotteet.entry(sidos.clone()).or_default();
                self.fokus = Some(sidos);
                self.päivitä_asettelu();
            }
            Osuma::Taulukko { .. } => {
                self.fokus = None;
                self.päivitä_asettelu();
            }
            Osuma::EiMitään => {
                self.fokus = None;
                self.päivitä_asettelu();
            }
        }
    }

    pub fn näppäin(&mut self, merkki: Option<&str>, koodi: u16) {
        let joitain = match koodi {
            51 => {
                if let Some(f) = &self.fokus {
                    if let Some(arvo) = self.syotteet.get_mut(f) {
                        arvo.pop();
                        true
                    } else {
                        false
                    }
                } else {
                    false
                }
            }
            36 => false,
            48 => {
                self.seuraava_syote();
                true
            }
            53 => {
                self.fokus = None;
                true
            }
            _ => {
                if let (Some(f), Some(m)) = (&self.fokus, merkki) {
                    let hyväksytty: String = m
                        .chars()
                        .filter(|c| !c.is_control() && *c != '\t')
                        .collect();
                    if !hyväksytty.is_empty() {
                        self.syotteet
                            .entry(f.clone())
                            .or_default()
                            .push_str(&hyväksytty);
                        true
                    } else {
                        false
                    }
                } else {
                    false
                }
            }
        };
        if joitain {
            self.päivitä_asettelu();
        }
    }

    fn seuraava_syote(&mut self) {
        let mut syotteet = Vec::new();
        crate::asettelu::kerää_syotteet(&self.asettelu, &mut syotteet);
        if syotteet.is_empty() {
            self.fokus = None;
            return;
        }
        let seuraava = match &self.fokus {
            None => 0,
            Some(f) => syotteet
                .iter()
                .position(|s| s == f)
                .map(|i| (i + 1) % syotteet.len())
                .unwrap_or(0),
        };
        self.fokus = Some(syotteet[seuraava].clone());
        self.syotteet.entry(syotteet[seuraava].clone()).or_default();
    }

    fn viesti(&self, nimi: &str) -> Option<&Viesti> {
        self.ohjelma.viestit.iter().find(|v| v.nimi == nimi)
    }

    pub fn käynnistä_viesti(&mut self, nimi: &str) {
        let Some(viesti) = self.viesti(nimi).cloned() else {
            self.tila
                .insert("virhe".into(), format!("Tuntematon viesti: {nimi}"));
            self.päivitä_asettelu();
            return;
        };
        let Some(pyyntö) = viesti.pyyntö.clone() else {
            if let Some(sitten) = viesti.sitten.clone() {
                self.käynnistä_viesti(&sitten);
            }
            return;
        };
        let mut argumentit = Vec::with_capacity(viesti.syötteet.len() + 1);
        argumentit.push(pyyntö);
        for syote in &viesti.syötteet {
            argumentit.push(self.syotteet.get(syote).cloned().unwrap_or_default());
        }
        let osoite = self.ohjelma.kentta.yhteys.clone();
        if osoite.is_empty() {
            self.tila.insert(
                "virhe".into(),
                "Palvelinosoite puuttuu kenttämäärityksestä.".into(),
            );
            self.päivitä_asettelu();
            return;
        }
        let lähettäjä = self.lähettäjä.clone();
        let viesti_nimi = viesti.nimi.clone();
        self.odottavia += 1;
        self.julkinen_tila = format!("Yhdistetään… ({})", viesti.nimi);
        self.tila.insert("tila".into(), self.julkinen_tila.clone());
        self.tila.insert("virhe".into(), String::new());
        self.päivitä_asettelu();
        std::thread::spawn(move || {
            let tulos = yhteys_kuljetus::kutsu(&osoite, &argumentit, Duration::from_secs(6));
            let vastaus = match tulos {
                Ok((onnistui, sisältö)) => Vastaus {
                    viesti: viesti_nimi,
                    onnistui,
                    sisältö,
                },
                Err(v) => Vastaus {
                    viesti: viesti_nimi,
                    onnistui: false,
                    sisältö: v.to_string(),
                },
            };
            let _ = lähettäjä.send(vastaus);
        });
    }

    pub fn poll(&mut self) -> bool {
        let mut muuttui = false;
        loop {
            match self.vastaanottaja.try_recv() {
                Ok(vastaus) => {
                    muuttui = true;
                    self.odottavia = self.odottavia.saturating_sub(1);
                    self.käsittele_vastaus(vastaus);
                }
                Err(_) => break,
            }
        }
        if muuttui {
            self.päivitä_asettelu();
        }
        muuttui
    }

    fn käsittele_vastaus(&mut self, vastaus: Vastaus) {
        let viesti = self.viesti(&vastaus.viesti).cloned();
        if vastaus.onnistui {
            if let Some(viesti) = &viesti {
                if let Some(avain) = &viesti.vastaus {
                    self.tila.insert(avain.clone(), vastaus.sisältö.clone());
                }
                for syote in &viesti.syötteet {
                    if let Some(arvo) = self.syotteet.get_mut(syote) {
                        arvo.clear();
                    }
                }
                self.tila.insert("virhe".into(), String::new());
            }
            self.julkinen_tila = "Valmis".into();
            self.tila.insert("tila".into(), self.julkinen_tila.clone());
            if self.odottavia == 0 {
                if let Some(viesti) = viesti {
                    if let Some(sitten) = viesti.sitten {
                        self.käynnistä_viesti(&sitten);
                    }
                }
            }
        } else {
            self.julkinen_tila = "Virhe".into();
            self.tila.insert("tila".into(), self.julkinen_tila.clone());
            let avain = viesti
                .as_ref()
                .and_then(|v| v.virhe.clone())
                .unwrap_or_else(|| "virhe".into());
            self.tila.insert(avain, vastaus.sisältö);
        }
    }

    pub fn piirrä(&mut self, pixmap: &mut Pixmap, skaala: f32) -> Result<(), String> {
        piirto::piirrä(pixmap, &self.ohjelma, &self.asettelu, skaala, None)?;
        self.likainen = None;
        self.piirretty = true;
        self.edellinen_tila = self.tila.clone();
        self.edellinen_syotteet = self.syotteet.clone();
        self.edellinen_fokus = self.fokus.clone();
        Ok(())
    }

    pub fn piirrä_alue(
        &mut self,
        pixmap: &mut Pixmap,
        skaala: f32,
        raja: Option<Suorakaide>,
    ) -> Result<(), String> {
        piirto::piirrä(pixmap, &self.ohjelma, &self.asettelu, skaala, raja)
    }

    pub fn likainen_alue(&self) -> Option<Suorakaide> {
        self.likainen
    }

    pub fn kuittaa_likainen(&mut self) {
        self.likainen = None;
        self.piirretty = true;
    }

    pub fn rakenna_pikselipinta(&self, skaala: f32) -> Result<Pixmap, String> {
        let w = (self.leveys * skaala).round().max(1.0) as u32;
        let h = (self.korkeus * skaala).round().max(1.0) as u32;
        Pixmap::new(w, h).ok_or_else(|| "pikselipinnan luonti epäonnistui".to_string())
    }

    pub fn kuva_png(&mut self, polku: &std::path::Path, skaala: f32) -> Result<(), String> {
        let mut pixmap = self.rakenna_pikselipinta(skaala)?;
        self.piirrä(&mut pixmap, skaala)?;
        crate::piirto::vie_png(&pixmap, polku)
    }

    pub fn asettelu(&self) -> &[Aseteltu] {
        &self.asettelu
    }

    pub fn odottaa(&self) -> usize {
        self.odottavia
    }
}

impl Sovellus {
    /// Testi- ja automaatiorajapinta: asettaa syötekentän arvon.
    pub fn aseta_syote(&mut self, avain: &str, arvo: &str) {
        self.syotteet.insert(avain.to_string(), arvo.to_string());
        self.päivitä_asettelu();
    }

    /// Testi- ja automaatiorajapinta: lukee tila-avaimen.
    pub fn tila_arvo(&self, avain: &str) -> Option<&str> {
        self.tila.get(avain).map(String::as_str)
    }
}

impl Sovellus {
    /// Testirajapinta: asettaa tila-avaimen ja päivittää asettelun.
    pub fn aseta_tila(&mut self, avain: &str, arvo: &str) {
        self.tila.insert(avain.to_string(), arvo.to_string());
        self.päivitä_asettelu();
    }
}
