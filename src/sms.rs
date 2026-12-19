// GSM 03.38 default and extension tables. National language tables are
// carrier-dependent, so fall back to UTF-16 when the default table cannot encode.
fn septets(c: char) -> Option<usize> {
    match c {
        '\u{c}' | '^' | '{' | '}' | '\\' | '[' | ']' | '~' | '|' | '€' => Some(2),
        ' '..='?' | 'A'..='Z' | 'a'..='z' | '@' | '_' | '\r' | '\n' => Some(1),
        _ if "£¥èéùìòÇØøÅåΔΦΓΛΩΠΨΣΘΞÆæßÉ¤¡ÄÖÑÜ§¿äöñüà".contains(c) => {
            Some(1)
        }
        _ => None,
    }
}

pub(crate) fn parts(body: &str) -> Vec<&str> {
    let gsm = body.chars().all(|c| septets(c).is_some());
    let units = |c: char| {
        if gsm {
            septets(c).unwrap()
        } else {
            c.len_utf16()
        }
    };
    let (single, joined) = if gsm { (160, 153) } else { (70, 67) };
    if body.chars().map(units).sum::<usize>() <= single {
        return vec![body];
    }
    let mut result = Vec::new();
    let (mut start, mut used) = (0, 0);
    for (i, ch) in body.char_indices() {
        let width = units(ch);
        if used + width > joined {
            result.push(&body[start..i]);
            start = i;
            used = 0;
        }
        used += width;
    }
    result.push(&body[start..]);
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn segment_boundaries() {
        for (body, sizes) in [
            ("x".repeat(160), vec![160]),
            ("x".repeat(161), vec![153, 8]),
            ("€".repeat(80), vec![80]),
            ("^".repeat(81), vec![76, 5]),
            ("字".repeat(70), vec![70]),
            ("字".repeat(71), vec![67, 4]),
            ("a".repeat(66) + "𐐀end", vec![66, 4]),
        ] {
            let chunks = parts(&body);
            assert_eq!(chunks.concat(), body);
            assert_eq!(
                chunks.iter().map(|x| x.chars().count()).collect::<Vec<_>>(),
                sizes
            );
        }
    }
}
