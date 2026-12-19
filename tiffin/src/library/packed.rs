use super::{Library, delete_resource, notes, small, store};
use crate::{
    Error, Installed, Value,
    pack::{Builder, Key, Kind, META, Metadata, Section, bad, code, unpack},
    read::Staged,
};
use std::collections::BTreeMap;

fn field(v: &Value) -> Option<String> {
    v.text().map(str::to_owned)
}
fn text(v: &Value) -> String {
    field(v).unwrap_or_default()
}

impl Library {
    /// One portable resource, including both parts of a combined resource.
    pub fn export_pack(&self, id: &str) -> Result<Vec<u8>, Error> {
        let r = self
            .resources()?
            .into_iter()
            .find(|r| r.id == id)
            .ok_or_else(|| Error::NoResource(id.into()))?;
        let rows = |sql: &str| self.db.rows(sql, &[id.into()]);
        let mut pack = Builder::default();
        for mut row in rows(
            "SELECT part,book,chunk,data FROM chunks WHERE resource=?1 ORDER BY part,book,chunk",
        )? {
            let section = if row[0].text() == Some("bible") {
                Section::Bible
            } else {
                Section::Notes
            };
            let book = code(&text(&row[1]))?.as_bytes();
            let data = row
                .pop()
                .and_then(Value::into_blob)
                .ok_or_else(|| bad("chunk"))?;
            let raw = store::inflate(&data)?;
            let chunk = row[2]
                .int()
                .and_then(|n| u32::try_from(n).ok())
                .ok_or_else(|| bad("chunk number"))?;
            let label = if chunk == 0 {
                None
            } else {
                let s = std::str::from_utf8(&raw).map_err(|_| bad("chapter UTF-8"))?;
                Some(
                    s.strip_prefix("\\c")
                        .and_then(|s| s.split_whitespace().next())
                        .unwrap_or_default(),
                )
            };
            pack.push(Key::bcv(section, book, chunk), label, raw.len(), &data)?;
        }
        let mut fields = BTreeMap::<String, Vec<_>>::new();
        for r in
            rows("SELECT book,fields FROM items WHERE resource=?1 ORDER BY book,body_start,item")?
        {
            fields.entry(text(&r[0])).or_default().push(field(&r[1]));
        }
        fields.retain(|_, v| v.iter().any(Option::is_some));
        let mut places = BTreeMap::<i64, Vec<i64>>::new();
        for r in rows(
            "SELECT s.key,r.place FROM senses s JOIN sense_refs r ON r.key=s.key WHERE s.resource=?1 ORDER BY s.key,r.place",
        )? {
            places
                .entry(r[0].int().unwrap())
                .or_default()
                .push(r[1].int().unwrap());
        }
        let mut senses = vec![];
        let strings = |v: &Value| {
            serde_json::from_str::<Vec<String>>(&text(v)).map_err(|e| bad(&e.to_string()))
        };
        for r in rows(
            "SELECT key,sense,article,code,part_of_speech,glosses,definition,domains FROM senses WHERE resource=?1 ORDER BY seq",
        )? {
            senses.push((
                r[1].int().unwrap() as u64,
                text(&r[2]),
                field(&r[3]),
                field(&r[4]),
                strings(&r[5])?,
                field(&r[6]),
                strings(&r[7])?,
                places.remove(&r[0].int().unwrap()).unwrap_or_default(),
            ));
        }
        let paths = rows("SELECT book,path FROM books WHERE resource=?1 ORDER BY book")?
            .iter()
            .map(|r| (text(&r[0]), text(&r[1])))
            .collect();
        let files = rows("SELECT path,bytes FROM files WHERE resource=?1 ORDER BY path")?
            .into_iter()
            .map(|mut r| (text(&r[0]), r.pop().and_then(Value::into_blob).unwrap()))
            .collect();
        let articles = rows("SELECT key,title,tiffin_inflate(body),fields FROM articles WHERE resource=?1 ORDER BY article")?
            .iter()
            .map(|r|(text(&r[0]),text(&r[1]),text(&r[2]),field(&r[3])))
            .collect();
        let refs = rows("SELECT article,kind,book,chapter,verse,to_chapter,to_verse FROM article_refs WHERE resource=?1 ORDER BY rowid")?
            .iter()
            .map(|r|(text(&r[0]),r[1].text()==Some("further"),text(&r[2]),small(&r[3]),small(&r[4]),small(&r[5]),small(&r[6])))
            .collect();
        let links = rows("SELECT book,chapter,verse,id,tags,quote,occurrence,article FROM word_links WHERE resource=?1 ORDER BY seq")?
            .iter()
            .map(|r|(text(&r[0]),small(&r[1]),small(&r[2]),field(&r[3]),field(&r[4]),field(&r[5]),r[6].int().map(|v|v as i32),text(&r[7])))
            .collect();
        let lexemes =
            rows("SELECT strong,lemma,article FROM lexemes WHERE resource=?1 ORDER BY rowid")?
                .iter()
                .map(|r| (field(&r[0]), text(&r[1]), text(&r[2])))
                .collect();
        let metadata: Metadata = (
            (
                r.title,
                r.language,
                r.direction,
                r.copyright,
                r.versification,
                r.notes_sha256.is_some(),
            ),
            paths,
            files,
            fields,
            articles,
            refs,
            links,
            lexemes,
            senses,
        );
        pack.add(
            META,
            &serde_json::to_vec(&metadata).map_err(|e| bad(&e.to_string()))?,
        )?;
        pack.finish(Kind::Resource)
    }

    pub(super) fn install_pack(
        &self,
        id: &str,
        bytes: &[u8],
        sha: &str,
    ) -> Result<Installed, Error> {
        let resource = unpack(bytes)?;
        let staged = resource.bible.as_ref().map(Staged::read).transpose()?;
        let p = &resource.parts;
        let problems = crate::notes::problems(p);
        if !problems.is_empty() {
            return Err(Error::Notes(problems));
        }
        self.transaction(|db| {
            delete_resource(db, id)?;
            if let Some(b) = &staged {
                b.write(db, id, sha)?
            }
            if resource.has_notes {
                notes::write(db, id, p, sha)?;
            }
            db.run(
                "UPDATE resources SET title=?2,language=?3,direction=?4,copyright=?5,
                 versification=?6 WHERE id=?1",
                &[
                    id.into(),
                    p.title.as_deref().into(),
                    p.language.as_deref().into(),
                    p.direction.as_deref().into(),
                    p.copyright.as_deref().into(),
                    resource.scheme.as_deref().into(),
                ],
            )
        })?;
        Ok(Installed {
            books: staged
                .iter()
                .flat_map(|s| s.books.iter().map(|b| b.code))
                .collect(),
            files: staged
                .iter()
                .flat_map(|s| s.files.iter().map(|(p, _)| p.clone()))
                .collect(),
            skipped: vec![],
        })
    }
}
