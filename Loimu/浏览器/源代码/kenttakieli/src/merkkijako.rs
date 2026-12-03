//! Loimu-kielen oma merkkijako. Tämä ei ole Sisu-jäsentimen uudelleenkäyttö:
//! Loimulla on eri merkit, eri avainsanat ja eri visuaalinen kielioppi.

use loimu_nayttokoodi::Nayttovirhe;

#[derive(Debug, Clone, PartialEq)]
pub enum Merkki {
    Nimi(String),
    Luku(f32),
    Teksti(String),
    Keskipiste,
    KulmaAuki,
    KulmaKiinni,
    KenttaAuki,
    KenttaKiinni,
    Kerto,
    Nuoli,
    Pilkku,
    Puolipiste,
    Piste,
    Kaksoispiste,
    UusiRivi,
    Loppu,
}

#[derive(Debug, Clone)]
pub struct MerkkiSijainti {
    pub merkki: Merkki,
    pub rivi: usize,
    pub sarake: usize,
}

pub fn jaa(lähde: &str) -> Result<Vec<MerkkiSijainti>, Nayttovirhe> {
    let merkit: Vec<char> = lähde.chars().collect();
    let mut ulos = Vec::new();
    let mut i = 0;
    let mut rivi = 1;
    let mut sarake = 1;
    while i < merkit.len() {
        let c = merkit[i];
        if c == '\n' {
            if !matches!(
                ulos.last().map(|m: &MerkkiSijainti| &m.merkki),
                Some(Merkki::UusiRivi)
            ) {
                ulos.push(MerkkiSijainti {
                    merkki: Merkki::UusiRivi,
                    rivi,
                    sarake,
                });
            }
            i += 1;
            rivi += 1;
            sarake = 1;
            continue;
        }
        if c == '\r' {
            i += 1;
            continue;
        }
        if c == ' ' || c == '\t' {
            i += 1;
            sarake += 1;
            continue;
        }
        if c == '#' {
            while i < merkit.len() && merkit[i] != '\n' {
                i += 1;
                sarake += 1;
            }
            continue;
        }
        let alku_rivi = rivi;
        let alku_sarake = sarake;
        if c == '"' || c == '”' || c == '“' {
            let lainaus = c;
            i += 1;
            sarake += 1;
            let mut sisalto = String::new();
            let mut suljettu = false;
            while i < merkit.len() {
                let m = merkit[i];
                if m == lainaus {
                    i += 1;
                    sarake += 1;
                    suljettu = true;
                    break;
                }
                if m == '\n' {
                    return Err(Nayttovirhe::kohdassa(
                        "merkkijono ei sulkeutunut ennen rivinvaihtoa",
                        alku_rivi,
                    ));
                }
                if m == '\\' {
                    i += 1;
                    sarake += 1;
                    let pako = *merkit.get(i).ok_or_else(|| {
                        Nayttovirhe::kohdassa("merkkijono päättyi kesken", alku_rivi)
                    })?;
                    match pako {
                        'n' => sisalto.push('\n'),
                        't' => sisalto.push('\t'),
                        'r' => sisalto.push('\r'),
                        '\\' => sisalto.push('\\'),
                        '"' => sisalto.push('"'),
                        _ => {
                            return Err(Nayttovirhe::kohdassa(
                                format!("tuntematon merkkijonopako \\{pako}"),
                                rivi,
                            ))
                        }
                    }
                    i += 1;
                    sarake += 1;
                    continue;
                }
                sisalto.push(m);
                i += 1;
                sarake += 1;
            }
            if !suljettu {
                return Err(Nayttovirhe::kohdassa(
                    "merkkijono ei sulkeutunut",
                    alku_rivi,
                ));
            }
            ulos.push(MerkkiSijainti {
                merkki: Merkki::Teksti(sisalto),
                rivi: alku_rivi,
                sarake: alku_sarake,
            });
            continue;
        }
        if c.is_ascii_digit() {
            let mut s = String::new();
            while i < merkit.len() && (merkit[i].is_ascii_digit() || merkit[i] == '_') {
                if merkit[i] != '_' {
                    s.push(merkit[i]);
                }
                i += 1;
                sarake += 1;
            }
            if i + 1 < merkit.len() && merkit[i] == '.' && merkit[i + 1].is_ascii_digit() {
                s.push('.');
                i += 1;
                sarake += 1;
                while i < merkit.len() && merkit[i].is_ascii_digit() {
                    s.push(merkit[i]);
                    i += 1;
                    sarake += 1;
                }
            }
            let luku = s
                .parse::<f32>()
                .map_err(|_| Nayttovirhe::kohdassa("luku ei ole kelvollinen", alku_rivi))?;
            ulos.push(MerkkiSijainti {
                merkki: Merkki::Luku(luku),
                rivi: alku_rivi,
                sarake: alku_sarake,
            });
            continue;
        }
        if c.is_alphabetic() || c == '_' {
            let mut s = String::new();
            while i < merkit.len() && (merkit[i].is_alphanumeric() || merkit[i] == '_') {
                s.push(merkit[i]);
                i += 1;
                sarake += 1;
            }
            ulos.push(MerkkiSijainti {
                merkki: Merkki::Nimi(s),
                rivi: alku_rivi,
                sarake: alku_sarake,
            });
            continue;
        }
        let merkki = match c {
            '⟦' => Merkki::KenttaAuki,
            '⟧' => Merkki::KenttaKiinni,
            '⟨' => Merkki::KulmaAuki,
            '⟩' => Merkki::KulmaKiinni,
            '·' => Merkki::Keskipiste,
            '×' => Merkki::Kerto,
            '⇒' => Merkki::Nuoli,
            ',' => Merkki::Pilkku,
            ';' => Merkki::Puolipiste,
            '.' => Merkki::Piste,
            ':' => Merkki::Kaksoispiste,
            _ => {
                return Err(Nayttovirhe::kohdassa(
                    format!("tuntematon merkki ‘{c}’"),
                    rivi,
                ))
            }
        };
        ulos.push(MerkkiSijainti {
            merkki,
            rivi: alku_rivi,
            sarake: alku_sarake,
        });
        i += 1;
        sarake += 1;
    }
    ulos.push(MerkkiSijainti {
        merkki: Merkki::Loppu,
        rivi,
        sarake,
    });
    Ok(ulos)
}
