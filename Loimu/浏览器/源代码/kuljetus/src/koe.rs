#[cfg(test)]
mod kokeet {
    use crate::*;
    use std::io::Cursor;

    #[test]
    fn pyynto_ja_vastaus_kiertavat() {
        let mut puskuri = Vec::new();
        let argumentit = vec!["listaa".to_string(), "ä".to_string()];
        kirjoita_pyyntö(&mut puskuri, 7, &argumentit).unwrap();
        let (tunnus, luetut) = lue_pyyntö(&mut Cursor::new(&puskuri), 1024).unwrap();
        assert_eq!(tunnus, 7);
        assert_eq!(luetut, argumentit);

        let mut vastaus = Vec::new();
        kirjoita_vastaus(&mut vastaus, 7, true, "OK").unwrap();
        let (t, ok, viesti) = lue_vastaus(&mut Cursor::new(&vastaus)).unwrap();
        assert_eq!(t, 7);
        assert!(ok);
        assert_eq!(viesti, "OK");
    }

    #[test]
    fn vaara_taika_hylataan() {
        let mut puskuri = vec![0u8; 32];
        puskuri[..8].copy_from_slice(b"VAARA001");
        assert!(matches!(
            lue_pyyntö(&mut Cursor::new(&puskuri), 1024),
            Err(Kuljetusvirhe::VääräTaika)
        ));
    }
}
