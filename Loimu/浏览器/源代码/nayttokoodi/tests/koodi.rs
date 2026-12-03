use loimu_nayttokoodi::*;

fn pieni() -> Nayttokoodi {
    Nayttokoodi {
        kentta: Kentta {
            nimi: "Koe".into(),
            leveys: 800.0,
            korkeus: 600.0,
            yhteys: "127.0.0.1:1".into(),
            aloitus: None,
            aine: None,
        },
        aineet: vec![],
        tila: vec![("viesti".into(), "".into())],
        juuri: vec![Solmu::Alue(Alue {
            nimi: "Juuri".into(),
            leveys: Koko::Täyttää,
            korkeus: Koko::Täyttää,
            suunta: Suunta::Pysty,
            väli: 0.0,
            sisennys: 0.0,
            aine: None,
            kerros: false,
            lapset: vec![Solmu::Teksti(Teksti {
                sidos: Sidos::Tila("viesti".into()),
                koko: 16.0,
                paino: Paino::Normaali,
                väri: None,
                aine: None,
            })],
        })],
        viestit: vec![],
    }
}

#[test]
fn edestakainen_koodaus_toimii() {
    let data = kirjoita(&pieni()).unwrap();
    let takaisin = lue(&data).unwrap();
    assert_eq!(takaisin.kentta.nimi, "Koe");
}

#[test]
fn tarkistussumma_virhe_hylataan() {
    let mut data = kirjoita(&pieni()).unwrap();
    let viimeinen = data.len() - 1;
    data[viimeinen] ^= 0xFF;
    assert!(lue(&data).is_err());
}

#[test]
fn tuntematon_versio_hylataan() {
    let mut data = kirjoita(&pieni()).unwrap();
    data[8] = 99;
    assert!(lue(&data).is_err());
}
