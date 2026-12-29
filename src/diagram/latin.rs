// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Cyrillic, Greek, Korean and Japanese kana in Latin letters.
//!
//! Each letter is written much as it sounds, by the same rule in every language that uses it. A
//! Greek letter on its own is a symbol, so its name is written: `β` is `beta`.

/// The letters from `а` to `џ`, less the capitals.
const CYRILLIC: [&str; 48] = [
    "a", "b", "v", "g", "d", "e", "zh", "z", "i", "y", "k", "l", "m", "n", "o", "p", "r", "s", "t",
    "u", "f", "kh", "ts", "ch", "sh", "shch", "", "y", "", "e", "yu", "ya", "e", "yo", "dj", "gj",
    "ye", "dz", "i", "yi", "j", "lj", "nj", "c", "kj", "i", "u", "dz",
];

/// The letters from `α` to `ω`, in a word and on their own.
const GREEK: [(&str, &str); 25] = [
    ("a", "alpha"),
    ("v", "beta"),
    ("g", "gamma"),
    ("d", "delta"),
    ("e", "epsilon"),
    ("z", "zeta"),
    ("i", "eta"),
    ("th", "theta"),
    ("i", "iota"),
    ("k", "kappa"),
    ("l", "lambda"),
    ("m", "mu"),
    ("n", "nu"),
    ("x", "xi"),
    ("o", "omicron"),
    ("p", "pi"),
    ("r", "rho"),
    ("s", "sigma"),
    ("s", "sigma"),
    ("t", "tau"),
    ("y", "upsilon"),
    ("f", "phi"),
    ("ch", "chi"),
    ("ps", "psi"),
    ("o", "omega"),
];

/// The consonant that starts a syllable, its vowel and the consonants that end it, before a
/// consonant and before a vowel.
const STARTS: [&str; 19] = [
    "g", "kk", "n", "d", "tt", "r", "m", "b", "pp", "s", "ss", "", "j", "jj", "ch", "k", "t", "p",
    "h",
];
const VOWELS: [&str; 21] = [
    "a", "ae", "ya", "yae", "eo", "e", "yeo", "ye", "o", "wa", "wae", "oe", "yo", "u", "wo", "we",
    "wi", "yu", "eu", "ui", "i",
];
const ENDS: [(&str, &str); 28] = [
    ("", ""),
    ("k", "g"),
    ("k", "kk"),
    ("k", "ks"),
    ("n", "n"),
    ("n", "nj"),
    ("n", "n"),
    ("t", "d"),
    ("l", "r"),
    ("k", "lg"),
    ("m", "lm"),
    ("l", "lb"),
    ("l", "ls"),
    ("l", "lt"),
    ("p", "lp"),
    ("l", "r"),
    ("m", "m"),
    ("p", "b"),
    ("p", "ps"),
    ("t", "s"),
    ("t", "ss"),
    ("ng", "ng"),
    ("t", "j"),
    ("t", "ch"),
    ("k", "k"),
    ("t", "t"),
    ("p", "p"),
    ("t", ""),
];

/// The kana from `ぁ` to `ゖ`; the katakana are in the same order.
const KANA: [&str; 86] = [
    "a", "a", "i", "i", "u", "u", "e", "e", "o", "o", "ka", "ga", "ki", "gi", "ku", "gu", "ke",
    "ge", "ko", "go", "sa", "za", "shi", "ji", "su", "zu", "se", "ze", "so", "zo", "ta", "da",
    "chi", "ji", "", "tsu", "zu", "te", "de", "to", "do", "na", "ni", "nu", "ne", "no", "ha", "ba",
    "pa", "hi", "bi", "pi", "fu", "bu", "pu", "he", "be", "pe", "ho", "bo", "po", "ma", "mi", "mu",
    "me", "mo", "ya", "ya", "yu", "yu", "yo", "yo", "ra", "ri", "ru", "re", "ro", "wa", "wa", "i",
    "e", "o", "n", "vu", "ka", "ke",
];

/// Where `c` is in a table that starts at `first`.
fn place(c: char, first: char) -> usize {
    (c as usize).wrapping_sub(first as usize)
}

/// A small Cyrillic letter in Latin ones.
fn cyrillic(small: char) -> Option<&'static str> {
    let rare = || {
        Some(match small {
            'ґ' | 'ғ' => "g",
            'ә' => "a",
            'қ' => "q",
            'ң' => "ng",
            'ө' => "o",
            'ү' | 'ұ' => "u",
            'һ' => "h",
            _ => return None,
        })
    };
    CYRILLIC.get(place(small, 'а')).copied().or_else(rare)
}

/// A small Greek letter in Latin ones, in a word and on its own.
fn greek(small: char) -> Option<(&'static str, &'static str)> {
    let plain = match small {
        'ά' => 'α',
        'έ' | 'ϵ' => 'ε',
        'ή' => 'η',
        'ί' | 'ϊ' | 'ΐ' => 'ι',
        'ό' => 'ο',
        'ύ' | 'ϋ' | 'ΰ' => 'υ',
        'ώ' => 'ω',
        'ϑ' => 'θ',
        'ϕ' => 'φ',
        letter => letter,
    };
    GREEK.get(place(plain, 'α')).copied()
}

/// A kana in Latin letters. A small `tsu` has none of its own.
fn kana(c: char) -> Option<&'static str> {
    let place = place(c, 'ぁ').min(place(c, 'ァ'));
    KANA.get(place).copied()
}

fn small(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

/// Whether [`spell`] writes `c`.
pub(super) fn is_spelt(c: char) -> bool {
    let letter = small(c);
    matches!(c, 'ー' | '가'..='힣')
        || kana(c).is_some()
        || greek(letter).is_some()
        || cyrillic(letter).is_some()
}

/// Whether `text` holds a Greek word: 3 letters or more in a row. In any other text a Greek
/// letter is a symbol, as in `Δθ`.
pub(super) fn is_greek_text(mut text: impl Iterator<Item = char>) -> bool {
    let mut run = 0;
    text.any(|c| {
        run = if greek(small(c)).is_some() {
            run + 1
        } else {
            0
        };
        run == 3
    })
}

/// Add `c`, which [`is_spelt`], to `text` in Latin letters, given the characters beside it and
/// whether they are from [`is_greek_text`].
pub(super) fn spell(
    text: &mut String,
    c: char,
    before: Option<char>,
    after: Option<char>,
    greek_text: bool,
) {
    if let '가'..='힣' = c {
        return spell_hangul(text, c, before, after);
    }
    if c == 'ー' || kana(c).is_some() {
        return spell_kana(text, c, before, after);
    }
    let letter = small(c);
    let latin = match (letter, greek(letter)) {
        // As in `ou`, `au` and `eu`.
        ('υ' | 'ύ', _) if greek_text && before.is_some_and(|c| "αεοΑΕΟ".contains(c)) => "u",
        // As in the unit `μs`.
        ('μ', _) if after.is_some_and(|c| c.is_ascii_alphabetic()) => "u",
        // Bulgarian has this letter for a vowel, and Russian only before a soft one.
        ('ъ', _) if after.is_none_or(|c| !"еёюяЕЁЮЯ".contains(c)) => "a",
        // In Greek text a letter alone is a symbol too, unless it is a word such as `ή`, or one
        // cut short, as in `π.χ.`, `Δ/νση` and `σ' αυτό`.
        (_, Some((in_word, name))) => {
            let is_greek = |c: Option<char>| c.is_some_and(|c| greek(small(c)).is_some());
            let beside = |c: Option<char>, marks: &str| c.is_some_and(|c| marks.contains(c));
            let joined = is_greek(before) || is_greek(after);
            let cut = beside(before, "./") || beside(after, "./'’");
            if greek_text && (joined || cut || "οόηή".contains(letter)) {
                in_word
            } else {
                *text += &name[..1].to_ascii_uppercase()[..usize::from(letter != c)];
                *text += &name[usize::from(letter != c)..];
                return;
            }
        }
        _ => cyrillic(letter).unwrap_or_default(),
    };
    // A capital beside another is in a word written in capitals.
    let capital = |c: Option<char>| c.is_some_and(char::is_uppercase);
    let capitals = match latin.len() {
        _ if letter == c => 0,
        length if capital(before) || capital(after) => length,
        length => length.min(1),
    };
    *text += &latin[..capitals].to_ascii_uppercase();
    *text += &latin[capitals..];
}

/// The end of a Korean syllable, by its place in [`ENDS`], and the start of the `next` syllable as
/// they are read together.
fn joined(end: usize, next: usize) -> (&'static str, &'static str) {
    let (alone, linked) = ENDS[end];
    let start = STARTS[next / 588];
    // Before `i` and `yeo`, a `d` is read as `j`, and a `t` as `ch`.
    let soft = matches!(next / 28 % 21, 6 | 20);
    match (alone, start) {
        ("t", "") if end == 7 && soft => ("", "j"),
        ("t", "") if end == 25 && soft => ("", "ch"),
        ("t", "h") if end == 7 && soft => ("", "ch"),
        (_, "") => (linked, ""),
        // An `h` makes the consonant beside it a strong one.
        (_, "h") if end == 5 => ("n", "ch"),
        (_, "h") if end == 9 => ("l", "k"),
        (_, "h") if end == 11 => ("l", "p"),
        (_, "h") if end == 22 => ("", "ch"),
        (_, "g" | "d" | "j" | "s") if matches!(end, 6 | 15 | 27) => {
            let strong = match start {
                "g" => "k",
                "d" => "t",
                "j" => "ch",
                _ => start,
            };
            (if end == 27 { "" } else { alone }, strong)
        }
        (_, "g") if end == 9 => ("l", "g"),
        ("n" | "l", "r") | ("l", "n") => ("l", "l"),
        ("k" | "ng", "r") => ("ng", "n"),
        ("t", "r") => ("n", "n"),
        ("p" | "m", "r") => ("m", "n"),
        ("k", "n" | "m") => ("ng", start),
        ("t", "n" | "m") => ("n", start),
        ("p", "n" | "m") => ("m", start),
        _ => (alone, start),
    }
}

/// Add a Korean syllable, given the characters beside it.
fn spell_hangul(text: &mut String, c: char, before: Option<char>, after: Option<char>) {
    let syllable = |c: Option<char>| {
        c.filter(|c| matches!(c, '가'..='힣'))
            .map(|c| place(c, '가'))
    };
    let place = place(c, '가');
    let start = STARTS[place / 588];
    *text += syllable(before).map_or(start, |before| joined(before % 28, place).1);
    *text += VOWELS[place / 28 % 21];
    let alone = ENDS[place % 28].0;
    *text += syllable(after).map_or(alone, |after| joined(place % 28, after).0);
}

/// Whether text ends in a sound that takes no `y` after it.
fn is_soft(text: &str) -> bool {
    ["sh", "ch", "j"].iter().any(|end| text.ends_with(end))
}

/// Add a kana, given the characters beside it.
fn spell_kana(text: &mut String, c: char, before: Option<char>, after: Option<char>) {
    let vowel = |text: &str| text.chars().next_back().filter(|c| "aiueo".contains(*c));
    let joins = before.is_some_and(|c| c == 'ー' || kana(c).is_some());
    let sound = kana(c).unwrap_or_default();
    match c {
        // A long vowel is written twice.
        'ー' if joins => text.extend(vowel(text)),
        'ー' => text.push('-'),
        // A small `tsu` doubles the consonant after it.
        'っ' | 'ッ' => {
            let next = after.and_then(kana).unwrap_or_default();
            let first = next.chars().next().filter(|c| !"aiueon".contains(*c));
            text.extend(first.map(|c| if next.starts_with("ch") { 't' } else { c }));
        }
        // A small vowel takes the place of the one before it where the 2 spell a sound of another
        // language, as in `fa`, `kwa`, `ti` and `nye`, and else makes it longer.
        'ぁ' | 'ぃ' | 'ぅ' | 'ぇ' | 'ぉ' | 'ァ' | 'ィ' | 'ゥ' | 'ェ' | 'ォ' if joins => {
            let one = match before {
                Some('て' | 'で' | 'テ' | 'デ') => sound == "i",
                Some('と' | 'ど' | 'ト' | 'ド') => sound == "u",
                _ if text.ends_with('u') => sound != "u",
                _ => text.ends_with('i') && sound == "e",
            };
            if one {
                let last = text.pop();
                *text += match before {
                    Some('う' | 'ウ' | 'く' | 'ク' | 'ぐ' | 'グ') => "w",
                    _ if last == Some('i') && !is_soft(text) => "y",
                    _ => "",
                };
            }
            *text += sound;
        }
        'ゃ' | 'ゅ' | 'ょ' | 'ャ' | 'ュ' | 'ョ' if joins && vowel(text).is_some() => {
            text.pop();
            *text += &sound[usize::from(is_soft(text))..];
        }
        _ => *text += sound,
    }
}

#[cfg(test)]
mod tests {
    use super::super::characters::ascii;

    #[test]
    fn letters_are_spelt() {
        let mut wrong = Vec::new();
        for (text, latin) in [
            // Cyrillic: a capital in a word of capitals, and letters of other languages.
            ("Проверка данных", "Proverka dannykh"),
            ("ЖИЗНЬ Щука Я БОРЩ", "ZHIZN Shchuka Ya BORSHCH"),
            ("Объект съёмки объявление", "Obekt syomki obyavlenie"),
            ("ОБЪЯТЬ адъютант ОБЪЮ СЪЁМ", "OBYAT adyutant OBYU SYOM"),
            ("Път Ъгъл ОБЪЕМ", "Pat Agal OBEM"),
            ("Їжак єднає ґанок і ў", "Yizhak yednaye ganok i u"),
            ("Љубав њива ћуп џем ђак", "Ljubav njiva cup dzem djak"),
            ("ќ ѓ ѕ ј ѐ ѝ", "kj gj dz j e i"),
            ("қала әке ғылым өң үй ұл һ", "qala ake gylym ong uy ul h"),
            ("абвгдеёжзийклмн", "abvgdeyozhziyklmn"),
            ("опрстуфхцчшщыьэюя", "oprstufkhtschshshchyeyuya"),
            // Greek: words, then symbols.
            ("Έλεγχος χρήστη", "Elegchos christi"),
            ("αυτό ευρώ ου ή όχι", "auto euro ou i ochi"),
            ("ΟΥΣΙΑ Θεός ΨΥΧΗ", "OUSIA Theos PSYCHI"),
            ("αβγδεζηθικλμνξοπρςστυφχψω", "avgdezithiklmnxoprsstyfchpso"),
            ("άέήίϊΐόύϋΰώ", "aeiiiioyyyo"),
            ("α, β1 Δθ ΣΔ", "alpha, beta1 Deltatheta SigmaDelta"),
            ("γ ε ζ η ι κ λ", "gamma epsilon zeta eta iota kappa lambda"),
            ("ν ξ ο π ρ ς σ τ", "nu xi omicron pi rho sigma sigma tau"),
            (
                "υ φ χ ψ ω Ω ϵ ϑ ϕ",
                "upsilon phi chi psi omega Omega epsilon theta phi",
            ),
            ("αυ, αβ", "alphaupsilon, alphabeta"),
            ("ΔT 4.7 MΩ", "DeltaT 4.7 MOmega"),
            ("ακούω τού αύριο εύρος άυλος", "akouo tou aurio euros aylos"),
            ("ΑΥΤΟ ΕΥΡΩ", "AUTO EURO"),
            ("ΤΟΎ ή ό η Ο β = Σ με", "TOU i o i O beta = Sigma me"),
            ("5 μs, 10 μm, μ = 0", "5 us, 10 um, mu = 0"),
            ("5 μs και μέσος", "5 us kai mesos"),
            ("π.χ. αρχείο κ. Φ.Π.Α.", "p.ch. archeio k. F.P.A."),
            ("σ' αυτό ν’ Δ/νση Α/Α", "s' auto n' D/nsi A/A"),
            ("αυτό (β) .γ '=δ", "auto (beta) .g '=delta"),
            // Accents written after their letters.
            ("ε\u{301}ξι Αυτο\u{301}ς νε\u{301}α", "exi Autos nea"),
            ("α\u{301}υλος προι\u{308}ο\u{301}ν", "aylos proion"),
            ("αυ\u{308}\u{301}πνι\u{301}α", "aypnia"),
            ("και\u{306} κρα\u{301}ϊ", "kai krai"),
            ("Мои\u{306} за\u{301}мок Е\u{308}ж", "Moy zamok Yozh"),
            ("І\u{308}жак і\u{308}ї у\u{306}", "Yizhak yiyi u"),
            ("г\u{301} К\u{301}", "gj Kj"),
            ("cafe\u{301} e\u{308}", "cafe e"),
            // Korean: each end before a pause and before a vowel, and the joins.
            ("사용자 로그인", "sayongja rogeuin"),
            ("각 갂 갃 간 갅 갆 갇", "gak gak gak gan gan gan gat"),
            ("갈 갉 갊 갋 갌 갍 갎 갏", "gal gak gam gal gal gal gap gal"),
            ("감 갑 값 갓 갔 강", "gam gap gap gat gat gang"),
            ("갖 갗 갘 같 갚 갛", "gat gat gak gat gap gat"),
            ("각아 갂아 갃아 간아 갅아", "gaga gakka gaksa gana ganja"),
            ("갆아 갇아 갈아 갉아 갊아", "gana gada gara galga galma"),
            ("갋아 갌아 갍아 갎아 갏아", "galba galsa galta galpa gara"),
            ("감아 갑아 값아 갓아 갔아", "gama gaba gapsa gasa gassa"),
            ("강아 갖아 갗아 갘아 같아", "ganga gaja gacha gaka gata"),
            ("갚아 갛아 갈다", "gapa gaa galda"),
            ("알림 합니다 국민 받는", "allim hamnida gungmin banneun"),
            ("관리 완료 종료 입력", "gwalli wallyo jongnyo imnyeok"),
            (
                "설날 담력 백령 몇리 앞날",
                "seollal damnyeok baengnyeong myeonni amnal",
            ),
            ("놓고 좋다 놓지 좋습니다", "noko jota nochi joseumnida"),
            ("많다 않고 잃지 않소 놓는", "manta anko ilchi anso nonneun"),
            ("있다 닭도 놓아", "itda dakdo noa"),
            ("읽기 읽고 밝히다 넓히다", "ilgi ilgo balkida neolpida"),
            ("맞히다 앉히다 닫힘 닫혀", "machida anchida dachim dachyeo"),
            ("해돋이 같이 붙여 맏아", "haedoji gachi buchyeo mada"),
            ("갖이 갚히 같아", "gaji gaphi gata"),
            (
                "개 갸 걔 거 게 겨 계 고 과 괘",
                "gae gya gyae geo ge gyeo gye go gwa gwae",
            ),
            (
                "괴 교 구 궈 궤 귀 규 그 긔",
                "goe gyo gu gwo gwe gwi gyu geu gui",
            ),
            (
                "까 나 다 따 라 마 바 빠 사",
                "kka na da tta ra ma ba ppa sa",
            ),
            ("싸 자 짜 차 카 타 파 하", "ssa ja jja cha ka ta pa ha"),
            // Kana: small letters and long vowels.
            ("ユーザー データベース", "yuuzaa deetabeesu"),
            ("がっこう マッチ ロジック", "gakkou matchi rojikku"),
            ("きゃく しゅ ちょ ジャ", "kyaku shu cho ja"),
            ("ファイル ウィ ヴァ ティ シェ", "fairu wi va ti she"),
            ("クォータ グァム イェ", "kwoota gwamu ye"),
            ("うぇ くぁ ぐぁ いぇ", "we kwa gwa ye"),
            ("ねぇ うぅ まぁ", "nee uu maa"),
            ("ニェ キェ チェ ジェ ヒェ", "nye kye che je hye"),
            ("もぅ おぃ でしょぅ すごぃ", "mou oi deshou sugoi"),
            ("トゥ どぅ とぃ ディ でぅ てぇ", "tu du toi di deu tee"),
            ("いぅ ウォ ツァ ぁ aィ aャ ンゃ", "iu wo tsa a ai aya nya"),
            ("ノード・エッジ、「はい」。", "noodo ejji,\"hai\"."),
            ("Ａ１？（ア）『ア』", "A1?(a)\"a\""),
            (
                "！＂＃＄％＆＇（）＊＋，－．／０１２３４５６７８９：；＜＝＞？＠",
                "!\"#$%&'()*+,-./0123456789:;<=>?@",
            ),
            (
                "ＡＢＣＤＥＦＧＨＩＪＫＬＭＮＯＰＱＲＳＴＵＶＷＸＹＺ",
                "ABCDEFGHIJKLMNOPQRSTUVWXYZ",
            ),
            (
                "［＼］＾＿｀ａｂｃｄｅｆｇｈｉｊｋｌｍｎｏｐｑｒｓｔｕｖｗｘｙｚ｛｜｝～",
                "[\\]^_`abcdefghijklmnopqrstuvwxyz{|}~",
            ),
            ("アッ アッA ゃ ぁ ンー a ー b", "a aA ya a n a - b"),
            (
                "あいうえおかがきぎくぐけげこご",
                "aiueokagakigikugukegekogo",
            ),
            ("さざしじすずせぜそぞ", "sazashijisuzusezesozo"),
            ("ただちぢつづてでとど", "tadachijitsuzutedetodo"),
            ("なにぬねのはばぱひびぴ", "naninunenohabapahibipi"),
            ("ふぶぷへべぺほぼぽ", "fubupuhebepehobopo"),
            ("まみむめもやゆよらりるれろ", "mamimumemoyayuyorarirurero"),
            ("わゐゑをん ゎ ヵ ヶ", "waieon wa ka ke"),
        ] {
            if ascii(text).as_deref() != Some(latin) {
                wrong.push((text, ascii(text), latin));
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    #[test]
    fn other_scripts_are_refused() {
        for text in [
            "中文",
            "漢字かな",
            "שלום",
            "ไทย",
            "\u{3040}",
            "\u{3097}",
            "\u{4ff}",
            "ϰ",
            "\u{d7a4}",
        ] {
            assert_eq!(ascii(text), None, "{text}");
        }
    }
}
