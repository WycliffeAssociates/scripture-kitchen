//! The tiffin_ SQL functions the tiffin_ views call; each is pure, reading only its arguments.
//!
//! ```text
//! tiffin_inflate(articles.body)                       → the article's USFM
//! tiffin_slice(chunks.data, chunks.start, 9617, 11420) → the part of bytes 9617..11420 the chunk holds
//! tiffin_text(note usfm)                              → its words, every one (preset 'all')
//! tiffin_text('\v 1 In the \w beginning|…\w* …', 'reader') → 'In the beginning …'
//! tiffin_markdown(…), tiffin_html(…)                  → a note or article body rendered
//! tiffin_snippet(text, 'melchizedek'[, 12])           → '…priest of [Melchizedek] king…'
//! tiffin_words(verse usfm)                            → '[{"seq":1,"strong":"G1063",…,"text":"For","targets":[0]}]'
//! tiffin_lemma_token('θεός')                          → 'l…': the lemma's token in word_text
//! tiffin_lemma_key('θεὸς')                            → 'θεο\u{301}σ': lexemes.lemma, as compared
//! ```

use rusqlite::Connection;
use rusqlite::functions::{Context, FunctionFlags};

use super::store;

fn flags() -> FunctionFlags {
    FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC
}

fn text(ctx: &Context<'_>, at: usize) -> rusqlite::Result<Option<String>> {
    ctx.get::<Option<String>>(at)
}

fn bytes(ctx: &Context<'_>, at: usize) -> rusqlite::Result<Option<Vec<u8>>> {
    ctx.get::<Option<Vec<u8>>>(at)
}

fn inflated(data: &[u8]) -> rusqlite::Result<Vec<u8>> {
    store::inflate(data)
        .map_err(|error| rusqlite::Error::UserFunctionError(error.to_string().into()))
}

/// Registers every tiffin_ function on `conn`; [`super::Library::open`] does this itself.
pub fn register(conn: &Connection) -> rusqlite::Result<()> {
    conn.create_scalar_function("tiffin_inflate", 1, flags(), |ctx| {
        bytes(ctx, 0)?
            .map(|data| Ok(String::from_utf8_lossy(&inflated(&data)?).into_owned()))
            .transpose()
    })?;
    conn.create_scalar_function("tiffin_slice", 4, flags(), |ctx| {
        let Some(data) = bytes(ctx, 0)? else {
            return Ok(None);
        };
        let start = ctx.get::<i64>(1)?;
        let (from, to) = (ctx.get::<i64>(2)?, ctx.get::<i64>(3)?);
        let chunk = inflated(&data)?;
        let clamp = |at: i64| usize::try_from(at - start).unwrap_or(0).min(chunk.len());
        let (from, to) = (clamp(from), clamp(to));
        Ok(Some(
            String::from_utf8_lossy(&chunk[from..to.max(from)]).into_owned(),
        ))
    })?;
    type Render = fn(&str) -> String;
    let render: [(&str, Render); 3] = [
        ("tiffin_text", crate::notes::text),
        ("tiffin_markdown", crate::notes::markdown),
        ("tiffin_html", crate::notes::html),
    ];
    for (name, render) in render {
        conn.create_scalar_function(name, 1, flags(), move |ctx| {
            Ok(text(ctx, 0)?.map(|usfm| render(&usfm)))
        })?;
    }
    conn.create_scalar_function("tiffin_text", 2, flags(), |ctx| {
        let preset = text(ctx, 1)?
            .unwrap_or_else(|| "all".into())
            .parse::<crate::Preset>()
            .map_err(|error| rusqlite::Error::UserFunctionError(error.into()))?;
        Ok(text(ctx, 0)?.map(|usfm| crate::text(&usfm, &preset.filter())))
    })?;
    conn.create_scalar_function("tiffin_words", 1, flags(), |ctx| {
        Ok(text(ctx, 0)?.map(|usfm| {
            crate::words_json(&crate::read::words::at(
                &usfm,
                reference::BookKey::new(*b"GEN"),
                0,
                0,
            ))
        }))
    })?;
    conn.create_scalar_function("tiffin_lemma_token", 1, flags(), |ctx| {
        Ok(text(ctx, 0)?.map(|lemma| crate::read::words::lemma_token(&lemma)))
    })?;
    conn.create_scalar_function("tiffin_lemma_key", 1, flags(), |ctx| {
        Ok(text(ctx, 0)?.map(|lemma| crate::read::words::lemma_key(&lemma)))
    })?;
    for arity in [2, 3] {
        conn.create_scalar_function("tiffin_snippet", arity, flags(), |ctx| {
            let words = if ctx.len() > 2 {
                usize::try_from(ctx.get::<i64>(2)?).unwrap_or(12)
            } else {
                12
            };
            Ok(text(ctx, 0)?
                .zip(text(ctx, 1)?)
                .map(|(text, query)| crate::snippet(&text, &query, words)))
        })?;
    }
    Ok(())
}
