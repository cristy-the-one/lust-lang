// Rewrites for rejects: concrete edits that turn valid Rust lust refuses
// into Rust it accepts.
//
// A reject is not an error in the user's program. Where the accepted form
// follows from the text of the rejected one, the diagnostic carries the
// edit (`Diag::edits`), `lust check --json` prints it, and `lust fix`
// applies it (src/fix.rs). The edited program is plain Rust, so rule zero
// holds: rustc builds it too, and both give the same output.
//
// The edits here need the source text, which the passes that find these
// rejects do not hold (lowering, the body checker). So `attach` runs where
// the driver renders diagnostics, with the session's source map, and adds
// the edit to each diagnostic it knows by code and message. A site whose
// text is not the plain written form gets no edit: a call inside a user
// macro, a comment between the arguments, a format string that is not a
// plain literal.
//
// Most of these are not `auto`: they change something a program can
// observe (the text of a panic message, how many `write` calls a writer
// sees) or add an item of their own, which is why lust rejects the original
// rather than rewrite it silently. `lust fix --all` applies them. Taking
// out a lifetime argument is `auto`: it changes nothing a program does.

use crate::diag::{CtxtId, Diag, Edit, FileId, SourceMap, Span};

/// The message of the long `assert!` reject (expand/builtin.rs).
pub const ASSERT_LONG: &str = "`assert!` with no message on a long or item-holding condition is not supported yet";
/// The message of the user-writer `write!` reject (check/platform.rs).
pub const WRITE_USER: &str = "`write!` into a user-defined `std::io::Write` type is not supported yet";

/// Adds the rewrite edit to each diagnostic that has one. `root_src` is the
/// text of the map's first file; other files' texts are in the map.
pub fn attach(diags: &mut [Diag], map: &SourceMap, root_src: &str) {
    let mut hoists = hoists_of(diags, map, root_src);
    for (idx, d) in diags.iter_mut().enumerate() {
        if !d.edits.is_empty() {
            continue;
        }
        // The site as written: one inside a user macro's body or arguments
        // has no text of its own to edit.
        let written = d.span.ctxt == CtxtId::ROOT;
        let hi = d.span.hi as usize;
        let edits: Option<Vec<Edit>> = match (d.code, d.message.as_str()) {
            ("L0809", ASSERT_LONG) if written => site(map, root_src, d.span).and_then(|(text, lo)| assert_message(text, lo)).map(|e| vec![e]),
            ("L0641", WRITE_USER) => site(map, root_src, d.span).and_then(|(text, lo)| write_all(text, lo)).map(|e| vec![e]),
            ("L0731", LIFETIME_ARG) if written => site(map, root_src, d.span).and_then(|(text, lo)| drop_lifetime_arg(text, lo, hi)).map(|e| vec![e]),
            ("L0522", NO_PRELUDE) if written => site(map, root_src, d.span).and_then(|(text, lo)| drop_attr(text, lo, hi)).map(|e| vec![e]),
            ("L0630", CLOSURE_CONST) if written => site(map, root_src, d.span).and_then(|(text, lo)| closure_to_fn(text, lo, hi)),
            ("L0303" | "L0304", _) => hoists[idx].take().map(|(_, h)| h.edits),
            _ => None,
        };
        d.edits.extend(edits.into_iter().flatten());
    }
}

/// The message of the lifetime turbofish reject (check/mod.rs).
pub const LIFETIME_ARG: &str = "explicit lifetime arguments on a fn are not supported";
/// The message of the `#[no_implicit_prelude]` reject (resolve/worklist.rs).
pub const NO_PRELUDE: &str = "`#[no_implicit_prelude]` is not supported yet";
/// The message of a closure in a const or static initializer (ty/consteval.rs).
pub const CLOSURE_CONST: &str = "a closure is outside the bounded const evaluator";

/// `f::<'a, T>` loses its lifetime argument, and `f::<'a>` its whole
/// turbofish: Rust infers the lifetime. This one is `auto`: a lifetime
/// argument changes nothing a program does.
fn drop_lifetime_arg(text: &str, lo: usize, hi: usize) -> Option<Edit> {
    let s = text.as_bytes();
    if s.get(lo) != Some(&b'\'') || hi > s.len() {
        return None;
    }
    let mut a = lo;
    while a > 0 && s[a - 1].is_ascii_whitespace() {
        a -= 1;
    }
    let mut b = hi;
    while s.get(b).is_some_and(u8::is_ascii_whitespace) {
        b += 1;
    }
    let (prev, next) = (*s.get(a.checked_sub(1)?)?, *s.get(b)?);
    let (start, end) = match (prev, next) {
        // The only argument: the turbofish goes with it.
        (b'<', b'>') => (text[..a - 1].strip_suffix("::")?.len(), b + 1),
        (_, b',') => {
            let mut e = b + 1;
            while s.get(e) == Some(&b' ') {
                e += 1;
            }
            (lo, e)
        }
        (b',', b'>') => (a - 1, hi),
        _ => return None,
    };
    Some(Edit { start: start as u32, end: end as u32, replacement: String::new(), auto: true })
}

/// An attribute goes, with its line when it has the line to itself.
fn drop_attr(text: &str, lo: usize, hi: usize) -> Option<Edit> {
    let s = text.as_bytes();
    if s.get(lo) != Some(&b'#') || hi > s.len() {
        return None;
    }
    // The attribute's span can stop before its closing bracket.
    let hi = if s.get(hi) == Some(&b']') && !text[lo..hi].ends_with(']') { hi + 1 } else { hi };
    let line_start = text[..lo].rfind('\n').map_or(0, |i| i + 1);
    let line_end = text[hi..].find('\n').map_or(s.len(), |i| hi + i + 1);
    let alone = text[line_start..lo].trim().is_empty() && text[hi..line_end].trim().is_empty();
    let (start, end) = if alone { (line_start, line_end) } else { (lo, hi) };
    Some(Edit { start: start as u32, end: end as u32, replacement: String::new(), auto: false })
}

/// The parts of a comma list in type text, at the top level of `()`, `[]`
/// and `<>` (a `->` is not a `>`).
fn split_types(list: &str) -> Vec<&str> {
    let s = list.as_bytes();
    let (mut depth, mut from, mut out) = (0i32, 0, Vec::new());
    for i in 0..s.len() {
        match s[i] {
            b'(' | b'[' | b'<' => depth += 1,
            b'>' if i > 0 && s[i - 1] == b'-' => {}
            b')' | b']' | b'>' => depth -= 1,
            b',' if depth == 0 => {
                out.push(list[from..i].trim());
                from = i + 1;
            }
            _ => {}
        }
    }
    out.push(list[from..].trim());
    out.retain(|p| !p.is_empty());
    out
}

/// The one `fn(A, B) -> R` type in type text `ty`: its parameter types and
/// its return type. None when there is none, more than one, or a form
/// a plain fn item cannot repeat (`unsafe`, `extern`, `for<..>`, named
/// parameters).
fn one_fn_type(ty: &str) -> Option<(Vec<&str>, Option<&str>)> {
    let s = ty.as_bytes();
    let starts: Vec<usize> = ty.match_indices("fn(").map(|(i, _)| i).filter(|&i| i == 0 || !ident_byte(s[i - 1])).collect();
    let [at] = starts[..] else { return None };
    if ["unsafe", "extern", "for<"].iter().any(|w| ty.contains(w)) {
        return None;
    }
    let open = at + 2;
    let (mut depth, mut close) = (0i32, None);
    for i in open..s.len() {
        match s[i] {
            b'(' => depth += 1,
            b')' => {
                depth -= 1;
                if depth == 0 {
                    close = Some(i);
                    break;
                }
            }
            _ => {}
        }
    }
    let close = close?;
    let params = split_types(&ty[open + 1..close]);
    // `x: T` names a parameter; `a::T` is a path.
    if params.iter().any(|p| p.replace("::", "").contains(':')) {
        return None;
    }
    let after = ty[close + 1..].trim_start();
    let ret = match after.strip_prefix("->") {
        None => None,
        Some(r) => {
            // The return type ends where the type around the fn type goes on.
            let b = r.as_bytes();
            let (mut depth, mut end) = (0i32, b.len());
            for i in 0..b.len() {
                match b[i] {
                    b'(' | b'[' | b'<' => depth += 1,
                    b'>' if i > 0 && b[i - 1] == b'-' => {}
                    b')' | b']' | b'>' | b',' | b';' if depth == 0 => {
                        end = i;
                        break;
                    }
                    b')' | b']' | b'>' => depth -= 1,
                    _ => {}
                }
            }
            Some(r[..end].trim()).filter(|r| !r.is_empty())
        }
    };
    Some((params, ret))
}

/// A closure in the initializer of a top-level `const` or `static` becomes
/// a named fn next to the item, and the closure its name:
///
///     static T: &[(&str, fn(u32) -> u32)] = &[("inc", |x| x + 1)];
///     static T: &[(&str, fn(u32) -> u32)] = &[("inc", t_fn)];
///
///     fn t_fn(x: u32) -> u32 { x + 1 }
///
/// The fn's parameter and return types are those of the one `fn(..)` type
/// the item's written type holds. No edit for an item that is not at the
/// start of a line (one in an `impl` or a fn body), a type with another
/// number of `fn(..)` types, or a closure with typed parameters.
fn closure_to_fn(text: &str, lo: usize, hi: usize) -> Option<Vec<Edit>> {
    let clo = text.get(lo..hi)?;
    let clo = clo.strip_prefix("move").map_or(clo, str::trim_start);
    let inner = clo.strip_prefix('|')?;
    // The parameter list ends at the next `|` outside a group.
    let (mut depth, mut bar) = (0i32, None);
    for (i, b) in inner.bytes().enumerate() {
        match b {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth -= 1,
            b'|' if depth == 0 => {
                bar = Some(i);
                break;
            }
            _ => {}
        }
    }
    let bar = bar?;
    let pats = split_types(&inner[..bar]);
    let body = inner[bar + 1..].trim();
    if pats.iter().any(|p| p.contains(':')) || body.starts_with("->") || body.is_empty() {
        return None;
    }
    // The item: the last `const` or `static` that starts a line before the closure.
    let mut item = None;
    let mut at = 0;
    for line in text[..lo].split_inclusive('\n') {
        let mut rest = line;
        if let Some(r) = rest.strip_prefix("pub") {
            let r = if r.starts_with('(') { r.split_once(')')?.1 } else { r };
            rest = r.trim_start();
        }
        if let Some(r) = rest.strip_prefix("static ").or_else(|| rest.strip_prefix("const ")) {
            let r = r.trim_start();
            let r = r.strip_prefix("mut ").map_or(r, str::trim_start);
            let name_len = r.bytes().take_while(|&b| ident_byte(b)).count();
            if name_len > 0 && r[name_len..].trim_start().starts_with(':') {
                let colon = at + (line.len() - r.len()) + name_len + r[name_len..].find(':')?;
                item = Some((&r[..name_len], colon));
            }
        }
        at += line.len();
    }
    let (item_name, colon) = item?;
    // The written type runs to the `=`, the initializer to its `;`.
    let eq = colon + 1 + text[colon + 1..].find('=')?;
    let (semi, _) = scan(text, eq + 1, Some(b';'))?;
    if lo <= eq || hi > semi {
        return None;
    }
    let (params, ret) = one_fn_type(text[colon + 1..eq].trim())?;
    if params.len() != pats.len() {
        return None;
    }
    let base = format!("{}_fn", item_name.to_lowercase());
    let name = std::iter::once(base.clone()).chain((2..100).map(|n| format!("{base}{n}"))).find(|n| !text.contains(n.as_str()))?;
    let sig: Vec<String> = pats.iter().zip(&params).map(|(p, t)| format!("{p}: {t}")).collect();
    let ret = ret.map_or(String::new(), |r| format!(" -> {r}"));
    let body = if body.starts_with('{') { body.to_string() } else { format!("{{ {body} }}") };
    Some(vec![
        Edit { start: lo as u32, end: hi as u32, replacement: name.clone(), auto: false },
        Edit { start: semi as u32 + 1, end: semi as u32 + 1, replacement: format!("\n\nfn {name}({}){ret} {body}", sig.join(", ")), auto: false },
    ])
}

/// The text of the file `span` reports in and the offset the reported site
/// starts at (its expansion call site).
fn site<'a>(map: &'a SourceMap, root_src: &'a str, span: Span) -> Option<(&'a str, usize)> {
    let at = map.call_site(span);
    if at.ctxt != CtxtId::ROOT {
        return None;
    }
    let text = map.text(at.file).or((at.file == FileId(0)).then_some(root_src))?;
    ((at.lo as usize) < text.len() && text.is_char_boundary(at.lo as usize)).then_some((text, at.lo as usize))
}

/// A macro call `name!(a, b, ..)` in source text, by byte offsets.
struct Call {
    /// The opening and the closing delimiter.
    open: usize,
    close: usize,
    /// The commas between the arguments (not inside a nested group).
    commas: Vec<usize>,
}

fn ident_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b >= 0x80
}

/// The end of the string literal whose opening `"` is at `i`: the offset
/// of its closing `"`.
fn str_end(s: &[u8], i: usize) -> Option<usize> {
    let mut j = i + 1;
    while j < s.len() {
        match s[j] {
            b'\\' => j += 2,
            b'"' => return Some(j),
            _ => j += 1,
        }
    }
    None
}

/// The call of one of `names` that starts at `lo`, with which name it is.
/// None when the text there is not such a call, or holds a comment (the
/// edits move argument text, and a comment may not move with it).
fn scan_call(text: &str, lo: usize, names: &[&str]) -> Option<(usize, Call)> {
    let s = text.as_bytes();
    let which = names.iter().position(|n| text[lo..].starts_with(n) && !s.get(lo + n.len()).copied().is_some_and(ident_byte))?;
    let mut i = lo + names[which].len();
    let skip_ws = |mut i: usize| {
        while s.get(i).is_some_and(u8::is_ascii_whitespace) {
            i += 1;
        }
        i
    };
    i = skip_ws(i);
    if s.get(i) != Some(&b'!') {
        return None;
    }
    i = skip_ws(i + 1);
    if !matches!(s.get(i), Some(b'(' | b'[' | b'{')) {
        return None;
    }
    let open = i;
    let (close, commas) = scan(text, open + 1, None)?;
    Some((which, Call { open, close, commas }))
}

/// Scans code from `from` to where its group ends: with `stop` None, the
/// delimiter that closes the group `from` is inside; else the first `stop`
/// byte outside any nested group. Gives that offset and the commas passed
/// outside nested groups. String, char and raw string literals are stepped
/// over. None for text that ends first, or holds a comment (the edits move
/// text, and a comment may not move with it).
fn scan(text: &str, from: usize, stop: Option<u8>) -> Option<(usize, Vec<usize>)> {
    let s = text.as_bytes();
    let (mut depth, mut commas) = (0usize, Vec::new());
    let mut i = from;
    while i < s.len() {
        let b = s[i];
        match b {
            b'"' => i = str_end(s, i)?,
            b'/' if matches!(s.get(i + 1), Some(b'/' | b'*')) => return None,
            b'\'' => {
                // A char literal ends at a `'` one char (or one escape)
                // later; anything else is a lifetime or a label.
                if s.get(i + 1) == Some(&b'\\') {
                    let mut j = i + 2;
                    while j < s.len() && s[j] != b'\'' {
                        j += 1;
                    }
                    i = j;
                } else if let Some(c) = text[i + 1..].chars().next()
                    && s.get(i + 1 + c.len_utf8()) == Some(&b'\'')
                {
                    i += 1 + c.len_utf8();
                }
            }
            _ if ident_byte(b) => {
                // A whole word at once, so an `r` inside one never looks
                // like a raw string's. `r"`, `r#"`, `br"` open one.
                let start = i;
                while i < s.len() && ident_byte(s[i]) {
                    i += 1;
                }
                let word = &text[start..i];
                let mut j = i;
                while s.get(j) == Some(&b'#') {
                    j += 1;
                }
                if matches!(word, "r" | "br" | "cr") && s.get(j) == Some(&b'"') {
                    let close: String = std::iter::once('"').chain(std::iter::repeat_n('#', j - i)).collect();
                    i = j + 1 + text[j + 1..].find(&close)? + close.len();
                }
                continue;
            }
            _ if depth == 0 && stop == Some(b) => return Some((i, commas)),
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => {
                if depth == 0 {
                    return stop.is_none().then_some((i, commas));
                }
                depth -= 1;
            }
            b',' if depth == 0 => commas.push(i),
            _ => {}
        }
        i += 1;
    }
    None
}

/// A call argument hoisted into a `let`: the offset of the call's `(`, the
/// index of the hoisted argument, and the edits.
struct Hoist {
    paren: usize,
    k: usize,
    edits: Vec<Edit>,
}

/// The hoist of each L0303/L0304 diagnostic that has one, with its file.
/// One call gets one hoist per pass: a second conflicting argument (`put2(&mut
/// s, s.len(), s.len())`) would insert at the same offset, so only the
/// diagnostic with the lowest argument index keeps its edits, and `lust fix`
/// hoists the next one in its next round (which names it `arg2`). The L0303
/// and the L0304 that borrowck reports on one site (`s.bump()`) hoist the same
/// argument, so both keep the same edits; fix.rs applies identical edits once.
fn hoists_of(diags: &[Diag], map: &SourceMap, root_src: &str) -> Vec<Option<(u32, Hoist)>> {
    let mut out: Vec<Option<(u32, Hoist)>> = diags.iter().map(|d| if d.edits.is_empty() && !d.no_hoist && matches!(d.code, "L0303" | "L0304") { hoist_call_arg(d, map, root_src) } else { None }).collect();
    let keys: Vec<Option<(u32, usize, usize)>> = out.iter().map(|h| h.as_ref().map(|(f, h)| (*f, h.paren, h.k))).collect();
    for (i, key) in keys.iter().enumerate() {
        if let Some((f, paren, k)) = *key
            && keys.iter().flatten().any(|&(f2, p2, k2)| f2 == f && p2 == paren && k2 < k)
        {
            out[i] = None;
        }
    }
    out
}

/// The text and byte range of a span that is written in a file as it stands
/// (not from a macro's expansion), with the file's id.
fn written<'a>(map: &'a SourceMap, root_src: &'a str, span: Span) -> Option<(&'a str, usize, usize, u32)> {
    if span.ctxt != CtxtId::ROOT {
        return None;
    }
    let at = map.call_site(span);
    if at.ctxt != CtxtId::ROOT {
        return None;
    }
    let text = map.text(at.file).or((at.file == FileId(0)).then_some(root_src))?;
    let (lo, hi) = (span.lo as usize, span.hi as usize);
    (lo <= hi && hi <= text.len() && text.is_char_boundary(lo) && text.is_char_boundary(hi)).then_some((text, lo, hi, at.file.0))
}

/// `put(&mut s, s.len())` is rejected for the conflict between the `&mut s`
/// and the later `s.len()`. Evaluating that argument first, in a `let`, ends
/// the conflict and is plain Rust. The diagnostic's span is the conflict
/// (just `len`) and its one label is the loan (`&mut s`).
fn hoist_call_arg(d: &Diag, map: &SourceMap, root_src: &str) -> Option<(u32, Hoist)> {
    let label = d.labels.iter().find(|l| l.text == "mutably borrowed here")?;
    let (text, clo, chi, file) = written(map, root_src, d.span)?;
    let (ltext, llo, lhi, lfile) = written(map, root_src, label.span)?;
    if lfile != file || !std::ptr::eq(text, ltext) {
        return None;
    }
    hoist(text, (llo, lhi), (clo, chi)).map(|h| (file, h))
}

/// The split of a call's argument list.
struct ArgList {
    /// The closing `)`.
    close: usize,
    /// Each argument's range, trimmed (an empty one at the end, after a
    /// trailing comma, is left out).
    args: Vec<(usize, usize)>,
    /// The comments inside.
    comments: Vec<(usize, usize)>,
    /// A `<` or `|` outside literals: generics or a closure, where a comma
    /// is not an argument separator, so the split cannot be trusted.
    unsure: bool,
}

/// The argument list whose `(` is at `open`: where it closes and where its
/// arguments are. Aware of nested groups, strings, raw strings, char
/// literals (a lifetime is not one) and comments.
fn arg_list(text: &str, open: usize) -> Option<ArgList> {
    let s = text.as_bytes();
    if s.get(open) != Some(&b'(') {
        return None;
    }
    let (mut depth, mut from, mut i) = (0usize, open + 1, open + 1);
    let (mut args, mut comments, mut unsure) = (Vec::new(), Vec::new(), false);
    let push = |args: &mut Vec<(usize, usize)>, lo: usize, hi: usize| {
        let part = &text[lo..hi];
        let t = part.trim_start();
        let lo = lo + (part.len() - t.len());
        let t = t.trim_end();
        if !t.is_empty() {
            args.push((lo, lo + t.len()));
        }
    };
    while i < s.len() {
        let b = s[i];
        match b {
            b'"' => i = str_end(s, i)?,
            b'/' if s.get(i + 1) == Some(&b'/') => {
                let end = text[i..].find('\n').map_or(s.len(), |n| i + n);
                comments.push((i, end));
                i = end;
                continue;
            }
            b'/' if s.get(i + 1) == Some(&b'*') => {
                let (mut j, mut nest) = (i + 2, 1);
                while nest > 0 {
                    match text.get(j..j + 2)? {
                        "/*" => nest += 1,
                        "*/" => nest -= 1,
                        _ => {
                            j += 1;
                            continue;
                        }
                    }
                    j += 2;
                }
                comments.push((i, j));
                i = j;
                continue;
            }
            b'\'' => {
                if s.get(i + 1) == Some(&b'\\') {
                    let mut j = i + 2;
                    while j < s.len() && s[j] != b'\'' {
                        j += 1;
                    }
                    i = j;
                } else if let Some(c) = text[i + 1..].chars().next()
                    && s.get(i + 1 + c.len_utf8()) == Some(&b'\'')
                {
                    i += 1 + c.len_utf8();
                }
            }
            _ if ident_byte(b) => {
                // A whole word at once, so an `r` inside one never looks
                // like a raw string's.
                let start = i;
                while i < s.len() && ident_byte(s[i]) {
                    i += 1;
                }
                let mut j = i;
                while s.get(j) == Some(&b'#') {
                    j += 1;
                }
                if matches!(&text[start..i], "r" | "br" | "cr") && s.get(j) == Some(&b'"') {
                    let close: String = std::iter::once('"').chain(std::iter::repeat_n('#', j - i)).collect();
                    i = j + 1 + text[j + 1..].find(&close)? + close.len();
                }
                continue;
            }
            b'<' | b'|' => unsure = true,
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => {
                if depth == 0 {
                    if b != b')' {
                        return None;
                    }
                    push(&mut args, from, i);
                    return Some(ArgList { close: i, args, comments, unsure });
                }
                depth -= 1;
            }
            b',' if depth == 0 => {
                push(&mut args, from, i);
                from = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    None
}

/// `a`, `a.b.c` (with `sep` ".") or `a::b` (with `sep` "::"): identifier
/// segments only, so no call, index, turbofish or operator.
fn plain_path(s: &str, sep: &str) -> bool {
    !s.is_empty() && s.split(sep).all(|seg| !seg.is_empty() && seg.bytes().all(ident_byte) && !seg.as_bytes()[0].is_ascii_digit())
}

fn is_place(s: &str) -> bool {
    plain_path(s, ".")
}

/// An argument whose evaluation has no effect and reads nothing a later
/// argument could change: a borrow of a place, a literal, a path.
/// `allow_mut` permits `&mut place` (safe as an earlier argument of the
/// outer call, which only takes the borrow; not as an argument of the
/// hoisted call, which could mutate a place an earlier argument read).
fn inert(a: &str, allow_mut: bool) -> bool {
    if let Some(r) = a.strip_prefix("&mut").filter(|r| r.starts_with(char::is_whitespace)) {
        return allow_mut && is_place(r.trim_start());
    }
    if let Some(r) = a.strip_prefix('&') {
        return is_place(r.trim_start()) && r.trim_start() != "mut";
    }
    let b = a.as_bytes();
    let number = b.first().is_some_and(u8::is_ascii_digit) && b.iter().all(|&c| c.is_ascii_alphanumeric() || c == b'_' || c == b'.');
    let string = b.first() == Some(&b'"') && str_end(b, 0) == Some(b.len() - 1);
    number || string || plain_path(a, "::")
}

/// A place, or `place.method(inert args)`: one method call, so the argument's
/// temporaries and effects are those of that call alone, and none of its
/// arguments is a `&mut` borrow that could mutate an earlier-read place.
fn simple_arg(text: &str, (lo, hi): (usize, usize)) -> bool {
    let a = &text[lo..hi];
    if is_place(a) {
        return true;
    }
    let Some(p) = a.find('(') else { return false };
    let head = &a[..p];
    if !head.contains('.') || !is_place(head) {
        return false;
    }
    arg_list(text, lo + p).is_some_and(|l| l.close + 1 == hi && !l.unsure && l.comments.is_empty() && l.args.iter().all(|&(x, y)| inert(&text[x..y], false)))
}

/// Whether `name` is in `text` as a whole identifier.
fn has_word(text: &str, name: &str) -> bool {
    let s = text.as_bytes();
    text.match_indices(name).any(|(i, _)| (i == 0 || !ident_byte(s[i - 1])) && !s.get(i + name.len()).copied().is_some_and(ident_byte))
}

const NOT_A_CALLEE: &[&str] = &["if", "while", "match", "return", "for", "in", "let", "else", "fn", "loop", "unsafe", "move", "as", "mut", "ref", "break", "continue"];

/// The hoist for the call argument that holds the conflict at `conflict`,
/// when `loan` is an earlier `&mut` argument of the same call:
///
///     put(&mut s, s.len());
///     let arg = s.len();
///     put(&mut s, arg);
///
/// Only a call that is a whole statement, the initializer of a `let`, the
/// value of a plain assignment or a `return` qualifies: inside `a && put(..)`,
/// a loop condition or another call's arguments, a `let` before the
/// statement would run at another time or in another count. The edit is
/// `auto` only where nothing a program can see moves: the arguments before
/// the hoisted one are inert, and the hoisted one is a place or one method
/// call on one with inert arguments. Else it moves a side effect or a
/// temporary's drop and `lust fix --all` applies it.
fn hoist(text: &str, loan: (usize, usize), conflict: (usize, usize)) -> Option<Hoist> {
    let s = text.as_bytes();
    if loan.1 > conflict.0 || !text[loan.0..loan.1].starts_with("&mut") {
        return None;
    }
    // The call: the nearest `(` before the loan whose argument list holds
    // the loan as an argument of its own and the conflict in a later one.
    let mut tried = 0;
    let (paren, list, i, k) = 'found: {
        for p in (0..loan.0).rev().filter(|&p| s[p] == b'(') {
            tried += 1;
            if tried > 16 {
                return None;
            }
            // A call has a name before its `(`.
            let before = text[..p].trim_end();
            if !before.as_bytes().last().copied().is_some_and(ident_byte) {
                continue;
            }
            let Some(list) = arg_list(text, p) else { continue };
            let Some(i) = list.args.iter().position(|&(lo, _)| lo == loan.0) else { continue };
            if list.args[i].1 < loan.1 {
                continue;
            }
            let Some(k) = list.args.iter().position(|&(lo, hi)| lo <= conflict.0 && conflict.1 <= hi) else { continue };
            if k > i {
                break 'found (p, list, i, k);
            }
        }
        return None;
    };
    let _ = i;
    let (alo, ahi) = list.args[k];
    // A comment in the moved argument would stay behind; the split is not
    // sure where a closure or generics hide a comma.
    if list.unsure || list.comments.iter().any(|&(c, e)| c < ahi && alo < e) {
        return None;
    }
    // The callee: a path or a method path, directly before the `(`.
    let name_end = text[..paren].trim_end().len();
    let name_start = text[..name_end].bytes().rposition(|b| !(ident_byte(b) || b == b'.' || b == b':')).map_or(0, |x| x + 1);
    let callee = &text[name_start..name_end];
    let first = callee.split(['.', ':']).next().unwrap_or("");
    if !(plain_path(callee, ".") || plain_path(callee, "::")) || NOT_A_CALLEE.contains(&first) {
        return None;
    }
    // The statement: after the last `;`, `{` or `}`, past the comment lines
    // that sit before it.
    let term = text[..name_start].bytes().rposition(|b| matches!(b, b';' | b'{' | b'}'));
    let mut at = term.map_or(0, |x| x + 1);
    loop {
        while s.get(at).is_some_and(u8::is_ascii_whitespace) {
            at += 1;
        }
        if text[at..name_start].starts_with("//") {
            at += text[at..].find('\n')?;
        } else {
            break;
        }
    }
    let ins = at.min(name_start);
    let prefix = text[ins..name_start].trim_end();
    // Only the forms whose call runs exactly when the statement does.
    let auto_prefix = match prefix {
        "" | "return" => true,
        _ => {
            let body = prefix.strip_suffix('=')?.trim_end();
            if body.ends_with(['=', '!', '<', '>', '+', '-', '*', '/', '%', '&', '|', '^']) || body.contains(['"', '/', ';', '{', '}']) {
                return None;
            }
            match body.strip_prefix("let").filter(|r| r.starts_with(char::is_whitespace)) {
                Some(r) => {
                    let r = r.trim_start();
                    let r = r.strip_prefix("mut").filter(|r| r.starts_with(char::is_whitespace)).map_or(r, str::trim_start);
                    let (id, ty) = r.split_at(r.bytes().take_while(|&b| ident_byte(b)).count());
                    if !plain_path(id, ".") || id.contains('.') || !(ty.is_empty() || ty.trim_start().starts_with(':') && !ty.contains('=')) {
                        return None;
                    }
                    true
                }
                None => {
                    if !is_place(body) {
                        return None;
                    }
                    false
                }
            }
        }
    };
    let callee_shares_root = callee.contains('.') && {
        let cr = callee.split('.').next().unwrap_or("");
        let ar = text[alo..ahi].split(['.', '(']).next().unwrap_or("");
        !cr.is_empty() && cr == ar
    };
    let auto = auto_prefix && !callee_shares_root && list.args[..k].iter().all(|&(x, y)| inert(&text[x..y], true)) && simple_arg(text, (alo, ahi));
    // A fresh name: no `arg` anywhere in the file, so it shadows nothing a
    // later line uses.
    let name = std::iter::once("arg".to_string()).chain((2..100).map(|n| format!("arg{n}"))).find(|n| !has_word(text, n))?;
    let line = text[..ins].rfind('\n').map_or(0, |x| x + 1);
    let lead = &text[line..ins];
    let sep = if lead.bytes().all(|b| b == b' ' || b == b'\t') { format!("\n{lead}") } else { " ".to_string() };
    Some(Hoist {
        paren,
        k,
        edits: vec![
            Edit { start: ins as u32, end: ins as u32, replacement: format!("let {name} = {};{sep}", &text[alo..ahi]), auto },
            Edit { start: alo as u32, end: ahi as u32, replacement: name, auto },
        ],
    })
}

/// `assert!(cond)` gets its condition as the message: `assert!(cond,
/// "assertion failed: cond")`. The message is the condition's source text on
/// one line, where rustc prints its own layout of a long condition.
fn assert_message(text: &str, lo: usize) -> Option<Edit> {
    let (_, c) = scan_call(text, lo, &["assert"])?;
    let trailing = c.commas.last().copied().filter(|&k| text[k + 1..c.close].trim().is_empty());
    // Any other comma starts a message that is there already.
    if c.commas.len() > usize::from(trailing.is_some()) {
        return None;
    }
    let cond = text[c.open + 1..trailing.unwrap_or(c.close)].trim_end();
    if cond.trim().is_empty() {
        return None;
    }
    let at = c.open + 1 + cond.len();
    let mut msg = String::from(", \"assertion failed: ");
    for word in cond.split_whitespace() {
        if !msg.ends_with(": ") {
            msg.push(' ');
        }
        for ch in word.chars() {
            match ch {
                '\\' => msg.push_str("\\\\"),
                '"' => msg.push_str("\\\""),
                '{' => msg.push_str("{{"),
                '}' => msg.push_str("}}"),
                _ => msg.push(ch),
            }
        }
    }
    msg.push('"');
    Some(Edit { start: at as u32, end: at as u32, replacement: msg, auto: false })
}

/// `write!(dst, fmt, args..)` becomes `dst.write_all(format!(fmt,
/// args..).as_bytes())`, and `writeln!` the same with a newline at the end
/// of the format string. The writer then sees one `write_all` where
/// rustc's `write!` calls it once per piece of the format.
fn write_all(text: &str, lo: usize) -> Option<Edit> {
    let (which, c) = scan_call(text, lo, &["writeln", "write"])?;
    let line = which == 0;
    let first = c.commas.first().copied();
    let dst = text[c.open + 1..first.unwrap_or(c.close)].trim();
    let rest = first.map_or("", |k| text[k + 1..c.close].trim());
    let rest = rest.strip_suffix(',').map_or(rest, str::trim_end);
    if dst.is_empty() {
        return None;
    }
    // `write!` borrows its destination itself, and so does a method call.
    let recv = dst.strip_prefix("&mut").filter(|r| r.starts_with(char::is_whitespace)).map_or(dst, str::trim_start);
    let plain = recv.chars().all(|ch| ch.is_alphanumeric() || matches!(ch, '_' | '.' | ':'));
    let recv = if plain { recv.to_string() } else { format!("({recv})") };
    let call = match (line, rest.is_empty()) {
        (false, true) => return None,
        (true, true) => format!("{recv}.write_all(b\"\\n\")"),
        (false, false) => format!("{recv}.write_all(format!({rest}).as_bytes())"),
        (true, false) => {
            // The newline goes inside a plain string literal only.
            if !rest.starts_with('"') {
                return None;
            }
            let end = str_end(rest.as_bytes(), 0)?;
            format!("{recv}.write_all(format!({}\\n{}).as_bytes())", &rest[..end], &rest[end..])
        }
    };
    Some(Edit { start: lo as u32, end: c.close as u32 + 1, replacement: call, auto: false })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apply(text: &str, e: &Edit) -> String {
        format!("{}{}{}", &text[..e.start as usize], e.replacement, &text[e.end as usize..])
    }

    #[test]
    fn assert_gets_its_condition_as_the_message() {
        let t = "fn f() { assert!(a == 1 &&\n    b(\"x{}\", ',') == [1, 2]); }";
        let e = assert_message(t, t.find("assert").unwrap()).unwrap();
        assert_eq!(apply(t, &e), "fn f() { assert!(a == 1 &&\n    b(\"x{}\", ',') == [1, 2], \"assertion failed: a == 1 && b(\\\"x{{}}\\\", ',') == [1, 2]\"); }");
        assert!(!e.auto);
    }

    #[test]
    fn assert_keeps_a_trailing_comma_and_skips_what_it_cannot_edit() {
        let t = "assert!(a < b,)";
        assert_eq!(apply(t, &assert_message(t, 0).unwrap()), "assert!(a < b, \"assertion failed: a < b\",)");
        // A message, a comment, another macro.
        assert!(assert_message("assert!(a, \"m\")", 0).is_none());
        assert!(assert_message("assert!(a /* why */ && b)", 0).is_none());
        assert!(assert_message("assert_eq!(a, b)", 0).is_none());
        // A lifetime and a raw string do not end the scan early.
        let t = "assert!(f::<'a>(r#\"),\"#) == 'x')";
        assert_eq!(apply(t, &assert_message(t, 0).unwrap()), "assert!(f::<'a>(r#\"),\"#) == 'x', \"assertion failed: f::<'a>(r#\\\"),\\\"#) == 'x'\")");
    }

    #[test]
    fn lifetime_arguments_go() {
        let cut = |t: &str, lt: &str| {
            let lo = t.find(lt).unwrap();
            let e = drop_lifetime_arg(t, lo, lo + lt.len()).unwrap();
            assert!(e.auto);
            apply(t, &e)
        };
        assert_eq!(cut("pick::<'static>(&5)", "'static"), "pick(&5)");
        assert_eq!(cut("pick::<'static, i32>(&5)", "'static"), "pick::<i32>(&5)");
        assert_eq!(cut("pick::< 'static , i32 >(&5)", "'static"), "pick::< i32 >(&5)");
        assert_eq!(cut("x.get::<T, 'a>()", "'a"), "x.get::<T>()");
        assert_eq!(cut("two::<'a, 'b>(x)", "'a"), "two::<'b>(x)");
        // A type position has no `::` to take away.
        assert!(drop_lifetime_arg("Vec<'a>", 4, 6).is_none());
    }

    #[test]
    fn an_attribute_goes_with_its_line() {
        let t = "#![no_implicit_prelude]
fn main() {}
";
        assert_eq!(apply(t, &drop_attr(t, 0, 23).unwrap()), "fn main() {}
");
        let t = "#[a] #[b] fn f() {}";
        assert_eq!(apply(t, &drop_attr(t, 5, 9).unwrap()), "#[a]  fn f() {}");
    }

    #[test]
    fn a_closure_in_a_static_becomes_a_named_fn() {
        let fix = |t: &str, clo: &str| {
            let lo = t.find(clo).unwrap();
            closure_to_fn(t, lo, lo + clo.len()).map(|es| {
                // Back to front, as `lust fix` applies them.
                let mut out = t.to_string();
                for e in es.iter().rev() {
                    out = apply(&out, e);
                }
                out
            })
        };
        let t = "static F: fn(u32) -> u32 = |x| x + 1;
fn main() {}
";
        assert_eq!(fix(t, "|x| x + 1").unwrap(), "static F: fn(u32) -> u32 = f_fn;

fn f_fn(x: u32) -> u32 { x + 1 }
fn main() {}
");
        let t = "pub(crate) static TABLE: &[(&str, fn(&mut Vec<u8>, (u8, u8)))] = &[
    (\"a\", |v, (a, b)| { v.push(a); v.push(b) }),
];
";
        assert_eq!(
            fix(t, "|v, (a, b)| { v.push(a); v.push(b) }").unwrap(),
            "pub(crate) static TABLE: &[(&str, fn(&mut Vec<u8>, (u8, u8)))] = &[
    (\"a\", table_fn),
];

fn table_fn(v: &mut Vec<u8>, (a, b): (u8, u8)) { v.push(a); v.push(b) }
"
        );
        // A second closure of the same item gets another name.
        let t = "const C: [fn() -> u8; 2] = [c_fn, || 2];

fn c_fn() -> u8 { 1 }
";
        assert_eq!(fix(t, "|| 2").unwrap(), "const C: [fn() -> u8; 2] = [c_fn2, || 2];

fn c_fn2() -> u8 { 2 }

fn c_fn() -> u8 { 1 }
".replace("[c_fn2, || 2]", "[c_fn, c_fn2]"));
        // Not at the start of a line, two fn types, a typed closure, another arity.
        assert!(fix("impl S {
    const F: fn(u32) -> u32 = |x| x;
}
", "|x| x").is_none());
        assert!(fix("static F: (fn(u8), fn(u8)) = (|x| (), |x| ());
", "|x| ()").is_none());
        assert!(fix("static F: fn(u32) -> u32 = |x: u32| x;
", "|x: u32| x").is_none());
        assert!(fix("static F: fn(u32, u32) -> u32 = |x| x;
", "|x| x").is_none());
        assert!(fix("static F: unsafe fn(u32) = |x| ();
", "|x| ()").is_none());
    }

    #[test]
    fn write_becomes_one_write_all() {
        let t = "let _ = write!(c, \"a{}b{}\", 1, 2);";
        assert_eq!(apply(t, &write_all(t, 8).unwrap()), "let _ = c.write_all(format!(\"a{}b{}\", 1, 2).as_bytes());");
        let t = "writeln!(&mut self.out, \"x = {x}\",)?;";
        assert_eq!(apply(t, &write_all(t, 0).unwrap()), "self.out.write_all(format!(\"x = {x}\\n\").as_bytes())?;");
        let t = "writeln!(out)";
        assert_eq!(apply(t, &write_all(t, 0).unwrap()), "out.write_all(b\"\\n\")");
        let t = "write!(get(w), \"{}\", 1)";
        assert_eq!(apply(t, &write_all(t, 0).unwrap()), "(get(w)).write_all(format!(\"{}\", 1).as_bytes())");
        // A format that is not a plain literal cannot take the newline.
        assert!(write_all("writeln!(out, concat!(\"a\", \"b\"))", 0).is_none());
        assert!(write_all("write!(out)", 0).is_none());
    }

    fn hoisted(t: &str, loan: &str) -> Option<(String, bool)> {
        let lo = t.find(loan).unwrap();
        // The conflict is the name after the last `s.`.
        let c = t.rfind("s.").unwrap() + 2;
        let h = hoist(t, (lo, lo + loan.len()), (c, c + 1))?;
        let mut out = t.to_string();
        for e in h.edits.iter().rev() {
            out = apply(&out, e);
        }
        assert_eq!(h.edits[0].auto, h.edits[1].auto);
        Some((out, h.edits[0].auto))
    }

    #[test]
    fn a_conflicting_argument_is_hoisted() {
        let h = |t: &str| hoisted(t, "&mut s");
        assert_eq!(h("    put(&mut s, s.len());"), Some(("    let arg = s.len();\n    put(&mut s, arg);".into(), true)));
        assert_eq!(h("put(&mut s, x, s.apply(y));"), Some(("let arg = s.apply(y);\nput(&mut s, x, arg);".into(), true)));
        assert_eq!(h("put(&mut s, side(), s.apply(y));").unwrap().1, false);
        assert_eq!(h("    let r = put(&mut s, s.len());"), Some(("    let arg = s.len();\n    let r = put(&mut s, arg);".into(), true)));
        assert_eq!(h("    let mut r: u8 = put(&mut s, s.len());").unwrap().1, true);
        assert_eq!(h("    a.b = put(&mut s, s.len());"), Some(("    let arg = s.len();\n    a.b = put(&mut s, arg);".into(), false)));
        assert_eq!(h("    return put(&mut s, s.len());"), Some(("    let arg = s.len();\n    return put(&mut s, arg);".into(), true)));
        assert_eq!(h("    x.put(&mut s, s.len());").unwrap().0, "    let arg = s.len();\n    x.put(&mut s, arg);");
        assert_eq!(h("    S::put(&mut s, s.len());").unwrap().0, "    let arg = s.len();\n    S::put(&mut s, arg);");
        // A comment line before the statement stays above the new line.
        assert_eq!(h("    a();\n    // note\n    put(&mut s, s.len());").unwrap().0, "    a();\n    // note\n    let arg = s.len();\n    put(&mut s, arg);");
        // A statement that shares its line.
        assert_eq!(h("fn f() { put(&mut s, s.len()) }").unwrap().0, "fn f() { let arg = s.len(); put(&mut s, arg) }");
        // The name is free in the whole file.
        assert_eq!(h("put(&mut s, s.len());\nuse_it(arg);").unwrap().0, "let arg2 = s.len();\nput(&mut s, arg2);\nuse_it(arg);");
        // A multi-line call, and a string with a comma and a paren in it.
        assert_eq!(
            h("    put(\n        &mut s,\n        s.find(\"a,)\"),\n    );").unwrap(),
            ("    let arg = s.find(\"a,)\");\n    put(\n        &mut s,\n        arg,\n    );".to_string(), true)
        );
        // Not the simple shapes: an edit, not an `auto` one.
        assert_eq!(h("put(&mut s, s.get(&k).len());").unwrap(), ("let arg = s.get(&k).len();\nput(&mut s, arg);".to_string(), false));
        assert_eq!(h("put(&mut s, s.f(g(1)));").unwrap().1, false);
        // A `&mut` argument in the hoisted call or a shared receiver root could
        // mutate a value read earlier, so it requires `--all`.
        assert_eq!(h("put(&mut s, x, s.bump(&mut x));").unwrap(), ("let arg = s.bump(&mut x);\nput(&mut s, x, arg);".to_string(), false));
        assert_eq!(h("x.put(&mut s, s.bump(&mut x));").unwrap().1, false);
        assert_eq!(h("s.put(&mut s, s.bump());").unwrap().1, false);
        assert_eq!(h("put(&mut s, s.read(&mutx));").unwrap().1, true);
    }

    #[test]
    fn a_hoist_that_would_change_the_program_is_refused() {
        let h = |t: &str| hoisted(t, "&mut s");
        assert!(h("if c && put(&mut s, s.len()) {}").is_none());
        assert!(h("while put(&mut s, s.len()) {}").is_none());
        assert!(h("outer(f(), put(&mut s, s.len()));").is_none());
        assert!(h("match v { x => put(&mut s, s.len()), }").is_none());
        assert!(h("put(&mut s, s.f(/* c */ 1));").is_none());
        assert!(h("put(&mut s, s.f(1 // c\n));").is_none());
        assert!(h("let v = a || put(&mut s, s.len());").is_none());
        assert!(h("x += put(&mut s, s.len());").is_none());
        assert!(h("put(&mut s, f::<A, B>(s.len()));").is_none());
        assert!(h("foo!(put(&mut s, s.len()));").is_none());
        // The loan is not an argument, or comes after the conflict.
        let t = "let r = &mut s; put(r, s.len());";
        assert!(hoist(t, (8, 14), (t.find("len").unwrap(), t.find("len").unwrap() + 3)).is_none());
        let t = "put(s.len(), &mut s);";
        assert!(hoist(t, (13, 19), (6, 9)).is_none());
    }

    #[test]
    fn one_hoist_per_call() {
        let t = "put2(&mut s, s.len(), s.len());";
        let at = |n: usize| t.match_indices("len").nth(n).unwrap().0;
        let first = hoist(t, (5, 11), (at(0), at(0) + 3)).unwrap();
        let second = hoist(t, (5, 11), (at(1), at(1) + 3)).unwrap();
        assert_eq!((first.paren, first.k), (second.paren, 1));
        assert_eq!(second.k, 2);
    }
}
