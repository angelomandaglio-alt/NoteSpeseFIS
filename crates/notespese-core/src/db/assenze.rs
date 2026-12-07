//! Ferie e permessi.

use super::*;

impl Archivio {
    // ------------------------------------------------------------------
    // assenze
    // ------------------------------------------------------------------

    pub fn assenze(&self, persona: &str, anno: i32) -> Result<Vec<Assenza>, String> {
        Ok(self
            .db
            .query(
                "SELECT uuid,persona,data,tipo,minuti,note FROM assenze
                 WHERE persona=?1 AND data LIKE ?2 AND cancellato=0 ORDER BY data",
                params![persona, format!("{anno:04}-%")],
            )?
            .iter()
            .map(|r| Assenza {
                uuid: s(r, 0),
                persona: s(r, 1),
                data: data(r, 2),
                tipo: s(r, 3),
                minuti: r[4].as_i64().max(0) as u32,
                note: s(r, 5),
            })
            .collect())
    }

    pub fn salva_assenza(&self, a: &mut Assenza) -> Result<(), String> {
        if a.minuti == 0 {
            return Err("indica le ore di assenza".into());
        }
        self.scrivi(
            "assenze",
            &mut a.uuid,
            &[
                ("persona", a.persona.as_str().into()),
                ("data", a.data.to_string().into()),
                ("tipo", a.tipo.as_str().into()),
                ("minuti", a.minuti.into()),
                ("note", a.note.as_str().into()),
            ],
        )
    }

    pub fn elimina_assenza(&self, uuid: &str) -> Result<(), String> {
        self.cancella("assenze", uuid)
    }
}
