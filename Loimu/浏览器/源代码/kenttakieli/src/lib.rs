//! Loimu-kenttäkieli: itsenäinen visuaalisen kentän kieli.
//!
//! Jäsennin tuottaa Loimun oman visuaalisen rakenteen, jonka jälkeen
//! `loimu-nayttokoodi` sarjoittaa sen `.loimub`-tiedostoksi. Tässä ei ole
//! HTML-, CSS- eikä JavaScript-välivaihetta.

pub mod merkkijako;

use loimu_nayttokoodi::*;
use merkkijako::{jaa, Merkki, MerkkiSijainti};

pub struct Jäsennin {
    merkit: Vec<MerkkiSijainti>,
    kohta: usize,
    kentta: Option<Kentta>,
    juuri: Vec<Solmu>,
    aineet: Vec<Aine>,
    tila: Vec<(String, String)>,
    viestit: Vec<Viesti>,
}

impl Jäsennin {
    pub fn uusi(lähde: &str) -> Result<Self, Nayttovirhe> {
        Ok(Self {
            merkit: jaa(lähde)?,
            kohta: 0,
            kentta: None,
            juuri: Vec::new(),
            aineet: Vec::new(),
            tila: Vec::new(),
            viestit: Vec::new(),
        })
    }

    pub fn jäsennä(mut self) -> Result<Nayttokoodi, Nayttovirhe> {
        loop {
            self.ohita_rivit();
            if matches!(self.nykyinen().merkki, Merkki::Loppu) {
                break;
            }
            let sijainti = self.nykyinen().rivi;
            let avain = self.odota_nimi("ylätason rakenne")?;
            match avain.as_str() {
                "kenttä" => self.jasenna_kentta()?,
                "aine" => self.jasenna_aine()?,
                "tila" => self.jasenna_tila()?,
                "viesti" => self.jasenna_viesti()?,
                muu => {
                    return Err(Nayttovirhe::kohdassa(
                        format!("tuntematon ylätason rakenne ‘{muu}’"),
                        sijainti,
                    ))
                }
            }
        }
        let kentta = self
            .kentta
            .take()
            .ok_or_else(|| Nayttovirhe::uusi("Loimu-tiedostosta puuttuu kenttä-rakenne"))?;
        let ohjelma = Nayttokoodi {
            kentta,
            aineet: self.aineet,
            tila: self.tila,
            juuri: self.juuri,
            viestit: self.viestit,
        };
        tarkista(&ohjelma)?;
        Ok(ohjelma)
    }

    fn nykyinen(&self) -> &MerkkiSijainti {
        &self.merkit[self.kohta.min(self.merkit.len() - 1)]
    }

    fn etene(&mut self) -> MerkkiSijainti {
        let m = self.merkit[self.kohta.min(self.merkit.len() - 1)].clone();
        if self.kohta + 1 < self.merkit.len() {
            self.kohta += 1;
        }
        m
    }

    fn ohita_rivit(&mut self) {
        while matches!(self.nykyinen().merkki, Merkki::UusiRivi) {
            self.etene();
        }
    }

    fn virhe(&self, viesti: impl Into<String>) -> Nayttovirhe {
        Nayttovirhe::kohdassa(viesti, self.nykyinen().rivi)
    }

    fn odota_nimi(&mut self, selitys: &str) -> Result<String, Nayttovirhe> {
        let m = self.etene();
        match m.merkki {
            Merkki::Nimi(n) => Ok(n),
            _ => Err(Nayttovirhe::kohdassa(
                format!("odotettiin nimeä ({selitys})"),
                m.rivi,
            )),
        }
    }

    fn odota_teksti(&mut self, selitys: &str) -> Result<String, Nayttovirhe> {
        let m = self.etene();
        match m.merkki {
            Merkki::Teksti(s) => Ok(s),
            _ => Err(Nayttovirhe::kohdassa(
                format!("odotettiin merkkijonoa ({selitys})"),
                m.rivi,
            )),
        }
    }

    fn odota_luku(&mut self, selitys: &str) -> Result<f32, Nayttovirhe> {
        let m = self.etene();
        match m.merkki {
            Merkki::Luku(n) => Ok(n),
            _ => Err(Nayttovirhe::kohdassa(
                format!("odotettiin lukua ({selitys})"),
                m.rivi,
            )),
        }
    }

    fn odota_merkki(&mut self, odotettu: Merkki) -> Result<(), Nayttovirhe> {
        let m = self.etene();
        if m.merkki == odotettu {
            Ok(())
        } else {
            Err(Nayttovirhe::kohdassa(
                format!("odotettiin merkkiä {odotettu:?}"),
                m.rivi,
            ))
        }
    }

    fn odota_keskipiste(&mut self) -> Result<(), Nayttovirhe> {
        self.odota_merkki(Merkki::Keskipiste)
    }

    fn jasenna_kentta(&mut self) -> Result<(), Nayttovirhe> {
        if self.kentta.is_some() {
            return Err(self.virhe("kenttä on jo määritelty tässä tiedostossa"));
        }
        let nimi = self.odota_nimi("kentän nimi")?;
        self.odota_merkki(Merkki::KenttaAuki)?;
        let mut kentta = Kentta {
            nimi,
            leveys: 1100.0,
            korkeus: 760.0,
            yhteys: String::new(),
            aloitus: None,
            aine: None,
        };
        loop {
            self.ohita_rivit();
            if matches!(self.nykyinen().merkki, Merkki::KenttaKiinni) {
                self.etene();
                break;
            }
            if matches!(self.nykyinen().merkki, Merkki::Loppu) {
                return Err(self.virhe("kenttä päättyi kesken: puuttuva ⟧"));
            }
            if self.on_solmun_alku() {
                let solmu = self.jasenna_solmu()?;
                self.juuri.push(solmu);
                continue;
            }
            let avain = self.odota_nimi("kentän ominaisuus")?;
            self.odota_keskipiste()?;
            match avain.as_str() {
                "nimi" => kentta.nimi = self.odota_teksti("kentän nimi")?,
                "mitta" => {
                    kentta.leveys = self.odota_luku("leveys")?;
                    self.odota_merkki(Merkki::Kerto)?;
                    kentta.korkeus = self.odota_luku("korkeus")?;
                }
                "yhteys" => kentta.yhteys = self.odota_teksti("palvelinosoite")?,
                "aloitus" => kentta.aloitus = Some(self.odota_nimi("aloitusviesti")?),
                "aine" => kentta.aine = Some(self.odota_nimi("materiaali")?),
                muu => return Err(self.virhe(format!("tuntematon kentän ominaisuus ‘{muu}’"))),
            }
        }
        self.kentta = Some(kentta);
        Ok(())
    }

    fn on_solmun_alku(&self) -> bool {
        match &self.nykyinen().merkki {
            Merkki::Nimi(n) => matches!(
                n.as_str(),
                "alue" | "kerros" | "pinta" | "teksti" | "syöte" | "painike" | "taulukko"
            ),
            _ => false,
        }
    }

    fn jasenna_solmu(&mut self) -> Result<Solmu, Nayttovirhe> {
        let avain = self.odota_nimi("visuaalinen solmu")?;
        match avain.as_str() {
            "alue" => self.jasenna_alue(false),
            "kerros" => self.jasenna_kerros(),
            "pinta" => self.jasenna_pinta(),
            "teksti" => self.jasenna_teksti(),
            "syöte" => self.jasenna_syote(),
            "painike" => self.jasenna_painike(),
            "taulukko" => self.jasenna_taulukko(),
            muu => Err(self.virhe(format!("tuntematon visuaalinen solmu ‘{muu}’"))),
        }
    }

    fn lue_koko(&mut self, oletus: Koko) -> Result<Koko, Nayttovirhe> {
        if !matches!(self.nykyinen().merkki, Merkki::KulmaAuki) {
            return Ok(oletus);
        }
        self.etene();
        let m = self.nykyinen().clone();
        let koko = match m.merkki {
            Merkki::Nimi(ref n) if n == "täytä" => {
                self.etene();
                Koko::Täyttää
            }
            Merkki::Nimi(ref n) if n == "auto" => {
                self.etene();
                Koko::Auto
            }
            Merkki::Luku(n) => {
                self.etene();
                Koko::Kiinteä(n)
            }
            _ => return Err(self.virhe("alueen koko: odotettiin lukua, täytä tai auto")),
        };
        self.odota_merkki(Merkki::KulmaKiinni)?;
        Ok(koko)
    }

    fn jasenna_alue(&mut self, kerros: bool) -> Result<Solmu, Nayttovirhe> {
        let nimi = self.odota_nimi("alueen nimi")?;
        let koko = self.lue_koko(if kerros { Koko::Täyttää } else { Koko::Auto })?;
        let mut alue = Alue {
            nimi,
            leveys: if kerros { Koko::Täyttää } else { Koko::Auto },
            korkeus: koko,
            suunta: Suunta::Pysty,
            väli: 12.0,
            sisennys: 0.0,
            aine: None,
            kerros,
            lapset: Vec::new(),
        };
        loop {
            self.ohita_rivit();
            match self.nykyinen().merkki {
                Merkki::Piste => {
                    self.etene();
                    break;
                }
                Merkki::KenttaKiinni | Merkki::Loppu => {
                    return Err(self.virhe("alue päättyi kesken: puuttuva piste"));
                }
                _ => {}
            }
            if self.on_solmun_alku() {
                let lapsi = self.jasenna_solmu()?;
                alue.lapset.push(lapsi);
                continue;
            }
            let avain = self.odota_nimi("alueen ominaisuus")?;
            self.odota_keskipiste()?;
            match avain.as_str() {
                "jako" => {
                    let arvo = self.odota_nimi("jakotapa")?;
                    alue.suunta = match arvo.as_str() {
                        "pystysuora" | "pysty" => Suunta::Pysty,
                        "rinnakkain" | "vaaka" => Suunta::Vaaka,
                        "päällekkäin" => Suunta::Päällekkäin,
                        muu => return Err(self.virhe(format!("tuntematon jakotapa ‘{muu}’"))),
                    };
                }
                "väli" => alue.väli = self.odota_luku("väli")?,
                "sisennys" => alue.sisennys = self.odota_luku("sisennys")?,
                "aine" => alue.aine = Some(self.odota_nimi("materiaali")?),
                muu => return Err(self.virhe(format!("tuntematon alueen ominaisuus ‘{muu}’"))),
            }
        }
        Ok(Solmu::Alue(alue))
    }

    fn jasenna_kerros(&mut self) -> Result<Solmu, Nayttovirhe> {
        self.jasenna_alue(true)
    }

    fn jasenna_pinta(&mut self) -> Result<Solmu, Nayttovirhe> {
        let nimi = self.odota_nimi("pinnan nimi")?;
        let koko = self.lue_koko(Koko::Auto)?;
        let _ = koko;
        let mut alue = Alue {
            nimi,
            leveys: Koko::Auto,
            korkeus: Koko::Auto,
            suunta: Suunta::Vaaka,
            väli: 8.0,
            sisennys: 10.0,
            aine: None,
            kerros: false,
            lapset: Vec::new(),
        };
        loop {
            self.ohita_rivit();
            match self.nykyinen().merkki {
                Merkki::Piste => {
                    self.etene();
                    break;
                }
                Merkki::KenttaKiinni | Merkki::Loppu => {
                    return Err(self.virhe("pinta päättyi kesken: puuttuva piste"));
                }
                _ => {}
            }
            if self.on_solmun_alku() {
                let lapsi = self.jasenna_solmu()?;
                alue.lapset.push(lapsi);
                continue;
            }
            let avain = self.odota_nimi("pinnan ominaisuus")?;
            self.odota_keskipiste()?;
            match avain.as_str() {
                "aine" => alue.aine = Some(self.odota_nimi("materiaali")?),
                "jako" => {
                    let arvo = self.odota_nimi("jakotapa")?;
                    alue.suunta = match arvo.as_str() {
                        "rinnakkain" | "vaaka" => Suunta::Vaaka,
                        "pystysuora" | "pysty" => Suunta::Pysty,
                        _ => return Err(self.virhe("tuntematon jakotapa")),
                    };
                }
                "väli" => alue.väli = self.odota_luku("väli")?,
                "leveys" => {
                    let n = self.odota_luku("leveys")?;
                    alue.leveys = Koko::Kiinteä(n);
                }
                muu => return Err(self.virhe(format!("tuntematon pinnan ominaisuus ‘{muu}’"))),
            }
        }
        Ok(Solmu::Alue(alue))
    }

    fn jasenna_teksti(&mut self) -> Result<Solmu, Nayttovirhe> {
        self.odota_keskipiste()?;
        let m = self.etene();
        let sidos = match m.merkki {
            Merkki::Teksti(s) => Sidos::Vakio(s),
            Merkki::Nimi(n) => Sidos::Tila(n),
            _ => {
                return Err(Nayttovirhe::kohdassa(
                    "teksti odottaa merkkijonoa tai tilan nimeä",
                    m.rivi,
                ))
            }
        };
        let mut teksti = Teksti {
            sidos,
            koko: 16.0,
            paino: Paino::Normaali,
            väri: None,
            aine: None,
        };
        loop {
            let tallennettu = self.kohta;
            self.ohita_rivit();
            let Merkki::Nimi(avain) = self.nykyinen().merkki.clone() else {
                self.kohta = tallennettu;
                break;
            };
            if !matches!(avain.as_str(), "koko" | "paino" | "väri" | "aine") {
                self.kohta = tallennettu;
                break;
            }
            self.etene();
            self.odota_keskipiste()?;
            match avain.as_str() {
                "koko" => teksti.koko = self.odota_luku("tekstin koko")?,
                "paino" => {
                    let arvo = self.odota_nimi("paino")?;
                    teksti.paino = match arvo.as_str() {
                        "vahva" => Paino::Vahva,
                        "normaali" => Paino::Normaali,
                        muu => return Err(self.virhe(format!("tuntematon paino ‘{muu}’"))),
                    };
                }
                "väri" => teksti.väri = Some(self.lue_väri()?),
                "aine" => teksti.aine = Some(self.odota_nimi("materiaali")?),
                _ => unreachable!(),
            }
        }
        Ok(Solmu::Teksti(teksti))
    }

    fn jasenna_syote(&mut self) -> Result<Solmu, Nayttovirhe> {
        self.odota_keskipiste()?;
        let sidos = self.odota_nimi("syötteen sidos")?;
        let mut syote = Syöte {
            sidos,
            vihje: String::new(),
            leveys: 220.0,
        };
        loop {
            let tallennettu = self.kohta;
            self.ohita_rivit();
            let Merkki::Nimi(avain) = self.nykyinen().merkki.clone() else {
                self.kohta = tallennettu;
                break;
            };
            if !matches!(avain.as_str(), "vihje" | "leveys") {
                self.kohta = tallennettu;
                break;
            }
            self.etene();
            self.odota_keskipiste()?;
            match avain.as_str() {
                "vihje" => syote.vihje = self.odota_teksti("vihje")?,
                "leveys" => syote.leveys = self.odota_luku("syötteen leveys")?,
                _ => unreachable!(),
            }
        }
        Ok(Solmu::Syöte(syote))
    }

    fn jasenna_painike(&mut self) -> Result<Solmu, Nayttovirhe> {
        self.odota_keskipiste()?;
        let teksti = self.odota_teksti("painikkeen teksti")?;
        let mut painike = Painike {
            teksti,
            tapahtuma: String::new(),
            leveys: 150.0,
        };
        loop {
            let tallennettu = self.kohta;
            self.ohita_rivit();
            let Merkki::Nimi(avain) = self.nykyinen().merkki.clone() else {
                self.kohta = tallennettu;
                break;
            };
            if !matches!(avain.as_str(), "kosketus" | "leveys") {
                self.kohta = tallennettu;
                break;
            }
            self.etene();
            let m = self.etene();
            if m.merkki != Merkki::Keskipiste && m.merkki != Merkki::Nuoli {
                return Err(Nayttovirhe::kohdassa(
                    "painikkeen tapahtuma odottaa ·- tai ⇒-merkkiä",
                    m.rivi,
                ));
            }
            match avain.as_str() {
                "kosketus" => painike.tapahtuma = self.odota_nimi("tapahtuma")?,
                "leveys" => painike.leveys = self.odota_luku("painikkeen leveys")?,
                _ => unreachable!(),
            }
        }
        if painike.tapahtuma.is_empty() {
            return Err(self.virhe("painikkeelta puuttuu kosketus ⇒ tapahtuma"));
        }
        Ok(Solmu::Painike(painike))
    }

    fn jasenna_taulukko(&mut self) -> Result<Solmu, Nayttovirhe> {
        let _nimi = self.odota_nimi("taulukon nimi")?;
        let mut lähde = String::new();
        let mut sarakkeet = Vec::new();
        loop {
            self.ohita_rivit();
            match self.nykyinen().merkki {
                Merkki::Piste => {
                    self.etene();
                    break;
                }
                Merkki::KenttaKiinni | Merkki::Loppu => {
                    return Err(self.virhe("taulukko päättyi kesken: puuttuva piste"));
                }
                _ => {}
            }
            let avain = self.odota_nimi("taulukon ominaisuus")?;
            self.odota_keskipiste()?;
            match avain.as_str() {
                "lähde" => lähde = self.odota_nimi("taulukon lähde")?,
                "sarake" => {
                    let avain = self.odota_nimi("sarakkeen avain")?;
                    let otsikko = self.odota_teksti("sarakkeen otsikko")?;
                    let leveys = if matches!(self.nykyinen().merkki, Merkki::Luku(_)) {
                        self.odota_luku("sarakkeen leveys")?
                    } else {
                        0.0
                    };
                    sarakkeet.push(Sarake {
                        avain,
                        otsikko,
                        leveys,
                    });
                }
                muu => return Err(self.virhe(format!("tuntematon taulukon ominaisuus ‘{muu}’"))),
            }
        }
        if lähde.is_empty() {
            return Err(self.virhe("taulukolta puuttuu lähde"));
        }
        if sarakkeet.is_empty() {
            return Err(self.virhe("taulukossa täytyy olla vähintään yksi sarake"));
        }
        Ok(Solmu::Taulukko(Taulukko { lähde, sarakkeet }))
    }

    fn lue_väri(&mut self) -> Result<Väri, Nayttovirhe> {
        let nimi = self.odota_nimi("väri")?;
        if nimi != "sävy" {
            return Err(self.virhe("väri kirjoitetaan muodossa sävy⟨r; g; b⟩"));
        }
        self.odota_merkki(Merkki::KulmaAuki)?;
        let r = self.odota_luku("punainen")?.clamp(0.0, 255.0) as u8;
        self.odota_merkki(Merkki::Puolipiste)?;
        let g = self.odota_luku("vihreä")?.clamp(0.0, 255.0) as u8;
        self.odota_merkki(Merkki::Puolipiste)?;
        let b = self.odota_luku("sininen")?.clamp(0.0, 255.0) as u8;
        let a = if matches!(self.nykyinen().merkki, Merkki::Puolipiste) {
            self.etene();
            self.odota_luku("peittävyys")?.clamp(0.0, 255.0) as u8
        } else {
            255
        };
        self.odota_merkki(Merkki::KulmaKiinni)?;
        Ok(Väri::uusi(r, g, b, a))
    }

    fn jasenna_aine(&mut self) -> Result<(), Nayttovirhe> {
        let nimi = self.odota_nimi("materiaalin nimi")?;
        self.odota_merkki(Merkki::KenttaAuki)?;
        let mut aine = Aine::oletus();
        aine.nimi = nimi;
        loop {
            self.ohita_rivit();
            if matches!(self.nykyinen().merkki, Merkki::KenttaKiinni) {
                self.etene();
                break;
            }
            let avain = self.odota_nimi("materiaalin ominaisuus")?;
            self.odota_keskipiste()?;
            match avain.as_str() {
                "tausta" => aine.tausta = Some(self.lue_väri()?),
                "teksti" => aine.teksti = Some(self.lue_väri()?),
                "reuna" => aine.reuna = Some(self.lue_väri()?),
                "reunuksen_leveys" => {
                    aine.reunuksen_leveys = self.odota_luku("reunuksen leveys")?
                }
                "pyöreys" => aine.pyöreys = self.odota_luku("pyöreys")?,
                "sisennys" => aine.sisennys = self.odota_luku("sisennys")?,
                muu => return Err(self.virhe(format!("tuntematon materiaalin ominaisuus ‘{muu}’"))),
            }
        }
        self.aineet.push(aine);
        Ok(())
    }

    fn jasenna_tila(&mut self) -> Result<(), Nayttovirhe> {
        let _nimi = self.odota_nimi("tilan nimi")?;
        self.odota_merkki(Merkki::KenttaAuki)?;
        loop {
            self.ohita_rivit();
            if matches!(self.nykyinen().merkki, Merkki::KenttaKiinni) {
                self.etene();
                break;
            }
            let avain = self.odota_nimi("tilan avain")?;
            self.odota_keskipiste()?;
            let arvo = self.odota_teksti("tilan alkuarvo")?;
            self.tila.push((avain, arvo));
        }
        Ok(())
    }

    fn jasenna_viesti(&mut self) -> Result<(), Nayttovirhe> {
        let nimi = self.odota_nimi("viestin nimi")?;
        let mut viesti = Viesti {
            nimi,
            pyyntö: None,
            syötteet: Vec::new(),
            vastaus: None,
            virhe: None,
            sitten: None,
        };
        loop {
            self.ohita_rivit();
            if matches!(self.nykyinen().merkki, Merkki::Piste) {
                self.etene();
                break;
            }
            if matches!(self.nykyinen().merkki, Merkki::Loppu) {
                return Err(self.virhe("viesti päättyi kesken: puuttuva piste"));
            }
            let avain = self.odota_nimi("viestin ominaisuus")?;
            self.odota_keskipiste()?;
            match avain.as_str() {
                "pyyntö" => viesti.pyyntö = Some(self.odota_teksti("pyynnön toiminto")?),
                "syöte" => loop {
                    viesti.syötteet.push(self.odota_nimi("syötteen nimi")?);
                    if matches!(self.nykyinen().merkki, Merkki::Pilkku) {
                        self.etene();
                    } else {
                        break;
                    }
                },
                "vastaus" => viesti.vastaus = Some(self.odota_nimi("vastauksen tila-avain")?),
                "virhe" => viesti.virhe = Some(self.odota_nimi("virheen tila-avain")?),
                "sitten" => viesti.sitten = Some(self.odota_nimi("seuraava viesti")?),
                muu => return Err(self.virhe(format!("tuntematon viestin ominaisuus ‘{muu}’"))),
            }
        }
        self.viestit.push(viesti);
        Ok(())
    }
}

fn tarkista(ohjelma: &Nayttokoodi) -> Result<(), Nayttovirhe> {
    if ohjelma.kentta.leveys <= 0.0 || ohjelma.kentta.korkeus <= 0.0 {
        return Err(Nayttovirhe::uusi(
            "kentän mittojen täytyy olla positiivisia",
        ));
    }
    let mut aineet: Vec<&str> = ohjelma.aineet.iter().map(|a| a.nimi.as_str()).collect();
    aineet.sort_unstable();
    for ikkuna in aineet.windows(2) {
        if ikkuna[0] == ikkuna[1] {
            return Err(Nayttovirhe::uusi(format!(
                "materiaali ‘{}’ on määritelty kahdesti",
                ikkuna[0]
            )));
        }
    }
    let mut tila: Vec<&str> = ohjelma.tila.iter().map(|(n, _)| n.as_str()).collect();
    tila.sort_unstable();
    for ikkuna in tila.windows(2) {
        if ikkuna[0] == ikkuna[1] {
            return Err(Nayttovirhe::uusi(format!(
                "tila-avain ‘{}’ on määritelty kahdesti",
                ikkuna[0]
            )));
        }
    }
    let mut viestit: Vec<&str> = ohjelma.viestit.iter().map(|v| v.nimi.as_str()).collect();
    viestit.sort_unstable();
    for ikkuna in viestit.windows(2) {
        if ikkuna[0] == ikkuna[1] {
            return Err(Nayttovirhe::uusi(format!(
                "viesti ‘{}’ on määritelty kahdesti",
                ikkuna[0]
            )));
        }
    }
    if let Some(aloitus) = &ohjelma.kentta.aloitus {
        if !viestit.iter().any(|v| v == aloitus) {
            return Err(Nayttovirhe::uusi(format!(
                "aloitusviestiä ‘{aloitus}’ ei ole määritelty"
            )));
        }
    }
    for v in &ohjelma.viestit {
        if let Some(s) = &v.sitten {
            if !viestit.iter().any(|n| n == s) {
                return Err(Nayttovirhe::uusi(format!(
                    "viestin ‘{}’ seuraajaa ‘{s}’ ei ole määritelty",
                    v.nimi
                )));
            }
        }
        if let Some(k) = &v.vastaus {
            if !tila.iter().any(|t| t == k) {
                return Err(Nayttovirhe::uusi(format!(
                    "vastausavainta ‘{k}’ ei ole tila-rakenteessa"
                )));
            }
        }
        if let Some(k) = &v.virhe {
            if !tila.iter().any(|t| t == k) {
                return Err(Nayttovirhe::uusi(format!(
                    "virheavainta ‘{k}’ ei ole tila-rakenteessa"
                )));
            }
        }
    }
    if let Some(k) = &ohjelma.kentta.aine {
        if !aineet.iter().any(|a| a == k) {
            return Err(Nayttovirhe::uusi(format!(
                "kentän materiaalia ‘{k}’ ei ole määritelty"
            )));
        }
    }
    fn tarkista_solmu(
        solmu: &Solmu,
        tila: &[&str],
        viestit: &[&str],
        aineet: &[&str],
        syötteet: &mut Vec<String>,
    ) -> Result<(), Nayttovirhe> {
        match solmu {
            Solmu::Alue(a) => {
                if let Some(aine) = &a.aine {
                    if !aineet.contains(&aine.as_str()) {
                        return Err(Nayttovirhe::uusi(format!(
                            "alueen ‘{}’ materiaalia ‘{aine}’ ei ole määritelty",
                            a.nimi
                        )));
                    }
                }
                for lapsi in &a.lapset {
                    tarkista_solmu(lapsi, tila, viestit, aineet, syötteet)?;
                }
            }
            Solmu::Teksti(t) => {
                if let Sidos::Tila(k) = &t.sidos {
                    if !tila.contains(&k.as_str()) {
                        return Err(Nayttovirhe::uusi(format!(
                            "tekstin tila-avainta ‘{k}’ ei ole määritelty"
                        )));
                    }
                }
                if let Some(aine) = &t.aine {
                    if !aineet.contains(&aine.as_str()) {
                        return Err(Nayttovirhe::uusi(format!(
                            "tekstin materiaalia ‘{aine}’ ei ole määritelty"
                        )));
                    }
                }
            }
            Solmu::Syöte(s) => {
                syötteet.push(s.sidos.clone());
            }
            Solmu::Painike(p) => {
                if !viestit.contains(&p.tapahtuma.as_str()) {
                    return Err(Nayttovirhe::uusi(format!(
                        "painikkeen tapahtumaa ‘{}’ ei ole määritelty",
                        p.tapahtuma
                    )));
                }
            }
            Solmu::Taulukko(t) => {
                if !tila.contains(&t.lähde.as_str()) {
                    return Err(Nayttovirhe::uusi(format!(
                        "taulukon lähdettä ‘{}’ ei ole tila-rakenteessa",
                        t.lähde
                    )));
                }
            }
        }
        Ok(())
    }
    let mut syotteet = Vec::new();
    for s in &ohjelma.juuri {
        tarkista_solmu(s, &tila, &viestit, &aineet, &mut syotteet)?;
    }
    for v in &ohjelma.viestit {
        for s in &v.syötteet {
            if !syotteet.contains(s) {
                return Err(Nayttovirhe::uusi(format!(
                    "viestin ‘{}’ syöte ‘{s}’ ei vastaa yhtään syötekenttää",
                    v.nimi
                )));
            }
        }
    }
    Ok(())
}

pub fn jäsennä(lähde: &str) -> Result<Nayttokoodi, Nayttovirhe> {
    Jäsennin::uusi(lähde)?.jäsennä()
}

pub fn käännä_binääriksi(lähde: &str) -> Result<Vec<u8>, Nayttovirhe> {
    let ohjelma = jäsennä(lähde)?;
    loimu_nayttokoodi::kirjoita(&ohjelma)
}

#[cfg(test)]
mod kokeet {
    use super::*;

    #[test]
    fn varasto_jasentyy() {
        let lähde = std::fs::read_to_string("../koe/varasto.loimu").unwrap();
        let ohjelma = jäsennä(&lähde).unwrap();
        assert_eq!(ohjelma.kentta.nimi, "Varastonhallinta");
        assert!(ohjelma.juuri.len() >= 4);
        let binääri = loimu_nayttokoodi::kirjoita(&ohjelma).unwrap();
        assert_eq!(&binääri[..8], loimu_nayttokoodi::TAIKA);
        let takaisin = loimu_nayttokoodi::lue(&binääri).unwrap();
        assert_eq!(takaisin.kentta.leveys, 1180.0);
    }
}

/// Tarkistaa Loimu-viestien `pyyntö`-kentät Yhteyssopimusta vasten.
/// Tämä on käännösaikainen tyyppisopimuksen tarkistus, ei ajonaikainen arvaus.
pub fn tarkista_sopimus(
    ohjelma: &Nayttokoodi,
    sopimus: &yhteys_sopimukset::Sopimus,
) -> Result<(), Nayttovirhe> {
    sopimus
        .tarkista()
        .map_err(|v| Nayttovirhe::uusi(v.to_string()))?;
    for viesti in &ohjelma.viestit {
        match &viesti.pyyntö {
            Some(toiminto) => {
                yhteys_sopimukset::tarkista_kutsu(sopimus, toiminto, &viesti.syötteet).map_err(
                    |v| {
                        Nayttovirhe::uusi(format!(
                            "viestin ‘{}’ sopimustarkistus epäonnistui: {v}",
                            viesti.nimi
                        ))
                    },
                )?;
            }
            None => {
                if !viesti.syötteet.is_empty() {
                    return Err(Nayttovirhe::uusi(format!(
                        "viestillä ‘{}’ on syötteitä ilman pyyntöä",
                        viesti.nimi
                    )));
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod sopimuskoe {
    use super::*;

    #[test]
    fn vaara_parametrinimi_hylataan() {
        let lähde = std::fs::read_to_string("../koe/varasto.loimu").unwrap();
        let ohjelma = jäsennä(&lähde).unwrap();
        let sopimus = yhteys_sopimukset::Sopimus {
            nimi: "Varasto".into(),
            toiminnot: vec![yhteys_sopimukset::Toiminto {
                nimi: "lisaa".into(),
                parametrit: vec![yhteys_sopimukset::Parametri {
                    nimi: "vaara".into(),
                    tyyppi: yhteys_sopimukset::Tyyppi::Teksti,
                }],
                tulos: yhteys_sopimukset::Tyyppi::Teksti,
            }],
        };
        assert!(tarkista_sopimus(&ohjelma, &sopimus).is_err());
    }
}
