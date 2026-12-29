//! Автоцензура ников. Это первый фильтр, а не замена правилам проекта: всё изобретательное разбирает админ.

/// Ищутся в любом месте ника: в обычных словах и именах почти не встречаются.
const ANYWHERE: &[&str] = &[
    "shluh", "shluk", "shlyuh", "shalav", "blyad", "bliad", "blyat", "pizd", "yeban", "yobany", "zaeb", "vyeb", "ueban", "uebok", "dolboeb",
    "huesos", "nahui", "nahuy", "pohui", "pohuy", "ohuel", "ahuel", "pidor", "pidar", "pidr", "mudak", "mudil", "gandon", "zalup",
    "fuck", "nigger", "nigga", "faggot", "cunt", "whore", "slut", "bitch", "hitler", "porn", "penis", "vagina", "retard",
];

/// Только отдельным словом: внутри других слов они обычны (Asuka, Dickens, grape, peacock).
const WHOLE: &[&str] = &["suka", "suki", "hui", "huilo", "huy", "xuy", "xui", "ebal", "ebat", "manda", "chmo", "dick", "cock", "sex", "anal", "rape", "nazi", "kkk", "cum", "fag"];

/// Цифры вместо букв.
fn unleet(s: &str) -> String {
    s.chars().filter_map(|c| match c {
        '0' => Some('o'),
        '1' => Some('i'),
        '3' => Some('e'),
        '4' => Some('a'),
        '5' => Some('s'),
        '7' => Some('t'),
        c if c.is_ascii_alphabetic() => Some(c.to_ascii_lowercase()),
        _ => None,
    })
    .collect()
}

fn squeeze(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if !out.ends_with(c) {
            out.push(c);
        }
    }
    out
}

fn has_double(s: &str) -> bool {
    squeeze(s).len() != s.len()
}

pub fn is_rude(nick: &str) -> bool {
    let all = unleet(nick);
    let squeezed = squeeze(&all);
    // растянутые буквы («shluuuha») схлопываются, но не для слов с двойной буквой: иначе «Niger» под запретом
    if ANYWHERE.iter().any(|w| all.contains(w) || (!has_double(w) && squeezed.contains(w))) {
        return true;
    }
    let parts = nick.split('_').flat_map(|p| [unleet(p), unleet(p.trim_matches(|c: char| c.is_ascii_digit()))]);
    parts.chain([all.clone()]).any(|p| WHOLE.iter().any(|w| p == *w || (!has_double(w) && squeeze(&p) == *w)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catches_rude_nicks_and_spares_ordinary_ones() {
        for bad in ["sin_shluhi", "SinShluhi", "s_h_l_u_h_a", "shluuuha", "P1D0R", "xx_suka_xx", "suka228", "fuck_you", "n1gger", "PIZDEC", "s_u_k_a", "Hitler1945", "cock"] {
            assert!(is_rude(bad), "{bad}");
        }
        for ok in ["Hellpizza", "Asuka", "Dickens", "grape_fan", "Peacock", "Niger", "Nazim", "Sebald", "debate_king", "Essex", "Huilong", "Sukhoi", "Cucumber", "Steam120185", "Pizza_Lover", "Analyst"] {
            assert!(!is_rude(ok), "{ok}");
        }
    }
}
