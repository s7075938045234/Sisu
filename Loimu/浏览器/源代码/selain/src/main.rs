//! Loimu-selain ja komentorivityökalu.
//!
//! Selain avaa `.loimu`- tai `.loimub`-tiedoston, rakentaa visuaalisen
//! kentän, laskee alueet ja piirtää ne natiiville pikselipinnalle.
//! Se ei käytä HTML:ää, CSS:ää, JavaScriptiä eikä web-näkymää.

use loimu_kenttakieli::jäsennä;
use loimu_nayttokoodi::Nayttokoodi;
use loimu_piirtomoottori::asettelu::{Aseteltu, AseteltuLaji};
use loimu_piirtomoottori::Sovellus;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

fn ohje() {
    println!(
        "Loimu 0.1.0 — visuaalisen kentän kieli\n\
         \n\
         Käyttö:\n\
           loimu avaa <sivu.loimu|sivu.loimub>\n\
           loimu tarkista <sivu.loimu>\n\
           loimu käännä <sivu.loimu> [-o sivu.loimub] [--sopimus sivu.yhteys]\n\
           loimu kuvaa <sivu.loimu> [-o sivu.png] [--leveys N] [--korkeus N] [--skaala N] [--sopimus sivu.yhteys]\n\
           loimu tutki <sivu.loimu>\n\
           loimu versio\n\
           loimu ohje\n\
         \n\
         Loimu piirtää oman pikselipintansa; kuvaa ei ottaa selaimella."
    );
}

fn lue_lähde(polku: &Path) -> Result<Nayttokoodi, String> {
    let data = fs::read(polku).map_err(|v| format!("tiedoston luku epäonnistui: {v}"))?;
    if data.starts_with(loimu_nayttokoodi::TAIKA) {
        loimu_nayttokoodi::lue(&data).map_err(|v| v.to_string())
    } else {
        let lähde = String::from_utf8(data)
            .map_err(|_| "lähdetiedosto ei ole kelvollista UTF-8:aa".to_string())?;
        jäsennä(&lähde).map_err(|v| v.to_string())
    }
}

fn lue_tarkistettu(polku: &Path, sopimus: Option<&Path>) -> Result<Nayttokoodi, String> {
    let ohjelma = lue_lähde(polku)?;
    if let Some(sopimus_polku) = sopimus {
        let data =
            fs::read(sopimus_polku).map_err(|v| format!("sopimuksen luku epäonnistui: {v}"))?;
        let sopimus = yhteys_sopimukset::lue(&data).map_err(|v| v.to_string())?;
        loimu_kenttakieli::tarkista_sopimus(&ohjelma, &sopimus).map_err(|v| v.to_string())?;
    }
    Ok(ohjelma)
}

fn sopimus_argumenteista(argumentit: &[String], alku: usize) -> Option<PathBuf> {
    let mut i = alku;
    while i < argumentit.len() {
        if argumentit[i] == "--sopimus" {
            return argumentit.get(i + 1).map(PathBuf::from);
        }
        i += 1;
    }
    None
}

fn käännä(polku: &Path, kohde: &Path, sopimus: Option<&Path>) -> Result<(), String> {
    let ohjelma = lue_tarkistettu(polku, sopimus)?;
    let data = loimu_nayttokoodi::kirjoita(&ohjelma).map_err(|v| v.to_string())?;
    if let Some(parent) = kohde.parent() {
        fs::create_dir_all(parent).map_err(|v| format!("kohdehakemisto: {v}"))?;
    }
    fs::write(kohde, data).map_err(|v| format!("näyttökoodin kirjoitus: {v}"))?;
    Ok(())
}

fn avaa(polku: &Path, tausta: Option<&Path>) -> Result<(), String> {
    let ohjelma = lue_lähde(polku)?;
    let osoite = ohjelma.kentta.yhteys.clone();
    let mut lapsi = None;
    if let Some(tausta) = tausta {
        let datahakemisto = std::env::var("HOME")
            .map(|h| {
                PathBuf::from(h)
                    .join("Library/Application Support/Loimu")
                    .join(&ohjelma.kentta.nimi)
            })
            .unwrap_or_else(|_| PathBuf::from("."));
        std::fs::create_dir_all(&datahakemisto).map_err(|v| format!("tietohakemisto: {v}"))?;
        let child = std::process::Command::new(tausta)
            .env("SISU_DATAHAKEMISTO", &datahakemisto)
            .spawn()
            .map_err(|v| format!("taustapalvelimen käynnistys epäonnistui: {v}"))?;
        lapsi = Some(child);
        if !osoite.is_empty() {
            let alku = std::time::Instant::now();
            loop {
                if std::net::TcpStream::connect(&osoite).is_ok() {
                    break;
                }
                if alku.elapsed() > std::time::Duration::from_secs(6) {
                    eprintln!("Taustapalvelin ei vastannut osoitteessa {osoite}.");
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(80));
            }
        }
    }
    let sovellus = Sovellus::uusi(ohjelma, None, None);
    loimu_piirtomoottori::ikkuna::käynnistä(sovellus);
    if let Some(mut c) = lapsi {
        let _ = c.kill();
        let _ = c.wait();
    }
    Ok(())
}

fn automaattinen() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|v| format!("ohjelman polku: {v}"))?;
    let resources = exe
        .parent()
        .and_then(|p| p.parent())
        .map(|p| p.join("Resources"));
    let Some(resources) = resources else {
        return Err("sovelluksen resurssihakemistoa ei löytynyt".into());
    };
    let sivu = resources.join("sivu.loimub");
    if !sivu.exists() {
        ohje();
        return Ok(());
    }
    let tausta = resources.join("tausta");
    let tausta = if tausta.exists() { Some(tausta) } else { None };
    avaa(&sivu, tausta.as_deref())
}

fn kuvaa(
    polku: &Path,
    kohde: &Path,
    leveys: Option<f32>,
    korkeus: Option<f32>,
    skaala: f32,
    sopimus: Option<&Path>,
) -> Result<(), String> {
    let ohjelma = lue_tarkistettu(polku, sopimus)?;
    let mut sovellus = Sovellus::uusi(ohjelma, leveys, korkeus);
    sovellus.kuva_png(kohde, skaala)?;
    Ok(())
}

fn tutki(polku: &Path, sopimus: Option<&Path>) -> Result<(), String> {
    let ohjelma = lue_tarkistettu(polku, sopimus)?;
    let sovellus = Sovellus::uusi(ohjelma, None, None);
    println!(
        "Kenttä: {} ({} × {})",
        sovellus.ohjelma.kentta.nimi,
        sovellus.ohjelma.kentta.leveys,
        sovellus.ohjelma.kentta.korkeus
    );
    println!("Yhteys: {}", sovellus.ohjelma.kentta.yhteys);
    println!("Materiaalit: {}", sovellus.ohjelma.aineet.len());
    println!("Viestit: {}", sovellus.ohjelma.viestit.len());
    fn tulosta(solmu: &Aseteltu, syvyys: usize) {
        let r = solmu.suorakaide;
        let laji = match &solmu.laji {
            AseteltuLaji::Alue { .. } => "alue".to_string(),
            AseteltuLaji::Teksti { .. } => "teksti".to_string(),
            AseteltuLaji::Syöte { sidos, .. } => format!("syöte {sidos}"),
            AseteltuLaji::Painike { tapahtuma, .. } => format!("painike {tapahtuma}"),
            AseteltuLaji::Taulukko { lähde, .. } => format!("taulukko {lähde}"),
        };
        println!(
            "{:indent$}{} [{:.0},{:.0} {:.0}×{:.0}]",
            "",
            laji,
            r.x,
            r.y,
            r.leveys,
            r.korkeus,
            indent = syvyys * 2
        );
        for lapsi in &solmu.lapset {
            tulosta(lapsi, syvyys + 1);
        }
    }
    for solmu in sovellus.asettelu() {
        tulosta(solmu, 0);
    }
    Ok(())
}

fn main() -> ExitCode {
    let argumentit: Vec<String> = env::args()
        .skip(1)
        .filter(|a| !a.starts_with("-psn_"))
        .collect();
    if argumentit.is_empty() {
        return match automaattinen() {
            Ok(()) => ExitCode::SUCCESS,
            Err(v) => {
                eprintln!("{v}");
                ExitCode::FAILURE
            }
        };
    }
    let tulos: Result<(), String> = match argumentit[0].as_str() {
        "versio" | "--versio" | "-V" => {
            println!("Loimu 0.1.0 (esiversio, oma näyttökoodi ja rasterointi)");
            Ok(())
        }
        "ohje" | "--ohje" | "-h" => {
            ohje();
            Ok(())
        }
        "tarkista" => {
            let Some(p) = argumentit.get(1) else {
                return virhe("tarkista tarvitsee tiedoston");
            };
            let sopimus = sopimus_argumenteista(&argumentit, 2);
            match lue_tarkistettu(Path::new(p), sopimus.as_deref()) {
                Ok(o) => {
                    println!(
                        "Tarkistus onnistui: kenttä ‘{}’, {} solmua, {} viestiä.",
                        o.kentta.nimi,
                        o.juuri.len(),
                        o.viestit.len()
                    );
                    Ok(())
                }
                Err(v) => Err(v),
            }
        }
        "käännä" | "kaanna" => {
            let Some(p) = argumentit.get(1) else {
                return virhe("käännä tarvitsee tiedoston");
            };
            let mut kohde = PathBuf::from(p).with_extension("loimub");
            let mut i = 2;
            while i < argumentit.len() {
                if argumentit[i] == "-o" {
                    if let Some(k) = argumentit.get(i + 1) {
                        kohde = PathBuf::from(k);
                        i += 2;
                        continue;
                    }
                }
                i += 1;
            }
            match käännä(
                Path::new(p),
                &kohde,
                sopimus_argumenteista(&argumentit, 2).as_deref(),
            ) {
                Ok(()) => {
                    println!("Valmis: {}", kohde.display());
                    Ok(())
                }
                Err(v) => Err(v),
            }
        }
        "avaa" => {
            let Some(p) = argumentit.get(1) else {
                return virhe("avaa tarvitsee tiedoston");
            };
            let mut tausta = None;
            let mut i = 2;
            while i < argumentit.len() {
                if argumentit[i] == "--tausta" {
                    tausta = argumentit.get(i + 1).map(PathBuf::from);
                    i += 2;
                } else {
                    i += 1;
                }
            }
            avaa(Path::new(p), tausta.as_deref())
        }
        "kuvaa" => {
            let Some(p) = argumentit.get(1) else {
                return virhe("kuvaa tarvitsee tiedoston");
            };
            let mut kohde = PathBuf::from(p).with_extension("png");
            let mut leveys = None;
            let mut korkeus = None;
            let mut skaala = 2.0f32;
            let mut i = 2;
            while i < argumentit.len() {
                match argumentit[i].as_str() {
                    "-o" => {
                        if let Some(k) = argumentit.get(i + 1) {
                            kohde = PathBuf::from(k);
                        }
                        i += 2;
                    }
                    "--leveys" => {
                        leveys = argumentit.get(i + 1).and_then(|v| v.parse().ok());
                        i += 2;
                    }
                    "--korkeus" => {
                        korkeus = argumentit.get(i + 1).and_then(|v| v.parse().ok());
                        i += 2;
                    }
                    "--skaala" | "--dpi-kerroin" => {
                        if let Some(v) = argumentit.get(i + 1).and_then(|v| v.parse().ok()) {
                            skaala = v;
                        }
                        i += 2;
                    }
                    _ => i += 1,
                }
            }
            match kuvaa(
                Path::new(p),
                &kohde,
                leveys,
                korkeus,
                skaala.max(1.0),
                sopimus_argumenteista(&argumentit, 2).as_deref(),
            ) {
                Ok(()) => {
                    println!("Kuva: {}", kohde.display());
                    Ok(())
                }
                Err(v) => Err(v),
            }
        }
        "tutki" => {
            let Some(p) = argumentit.get(1) else {
                return virhe("tutki tarvitsee tiedoston");
            };
            tutki(
                Path::new(p),
                sopimus_argumenteista(&argumentit, 2).as_deref(),
            )
        }
        muu => Err(format!("tuntematon komento ‘{muu}’. Katso: loimu ohje")),
    };
    match tulos {
        Ok(()) => ExitCode::SUCCESS,
        Err(v) => {
            eprintln!("{v}");
            ExitCode::FAILURE
        }
    }
}

fn virhe(viesti: &str) -> ExitCode {
    eprintln!("{viesti}");
    ExitCode::FAILURE
}
