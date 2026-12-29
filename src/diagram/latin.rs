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
        // In Greek text a letter alone is a symbol too, unless it is a word such as `ή`.
        (_, Some((in_word, name))) => {
            let is_greek = |c: Option<char>| c.is_some_and(|c| greek(small(c)).is_some());
            let joined = is_greek(before) || is_greek(after);
            if greek_text && (joined || "οόηή".contains(letter)) {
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

/// The end of a Korean syllable, by its place in [`ENDS`], and the start of the next as they are
/// read together.
fn joined(end: usize, start: &'static str) -> (&'static str, &'static str) {
    let (alone, linked) = ENDS[end];
    match (alone, start) {
        (_, "") => (linked, ""),
        // An `h` at the end makes the next consonant a strong one.
        (_, "g" | "d" | "j" | "s") if matches!(end, 6 | 15 | 27) => {
            let strong = match start {
                "g" => "k",
                "d" => "t",
                "j" => "ch",
                _ => start,
            };
            (if end == 27 { "" } else { alone }, strong)
        }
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
    *text += syllable(before).map_or(start, |before| joined(before % 28, start).1);
    *text += VOWELS[place / 28 % 21];
    let next = syllable(after).map(|after| STARTS[after / 588]);
    *text += next.map_or(ENDS[place % 28].0, |next| joined(place % 28, next).0);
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
        // A small vowel takes the place of another before it, as in `fa`, `kwa` and `ye`.
        'ぁ' | 'ぃ' | 'ぅ' | 'ぇ' | 'ぉ' | 'ァ' | 'ィ' | 'ゥ' | 'ェ' | 'ォ'
            if joins && vowel(text).is_some_and(|last| !sound.starts_with(last)) =>
        {
            text.pop();
            text.push_str(match before {
                Some('う' | 'ウ' | 'く' | 'ク' | 'ぐ' | 'グ') => "w",
                Some('い' | 'イ') => "y",
                _ => "",
            });
            *text += sound;
        }
        'ゃ' | 'ゅ' | 'ょ' | 'ャ' | 'ュ' | 'ョ' if joins && vowel(text).is_some() => {
            text.pop();
            let soft = ["sh", "ch", "j"].iter().any(|end| text.ends_with(end));
            *text += &sound[usize::from(soft)..];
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
            ("ЖИЗНЬ Щука Я", "ZHIZN Shchuka Ya"),
            ("Объект съёмки", "Obekt syomki"),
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
            ("ΤΟΎ ή ό η Ο β = Σ με", "TOU i o i O beta = Sigma me"),
            ("5 μs, μ = 0", "5 us, mu = 0"),
            ("5 μs και μέσος", "5 us kai mesos"),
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
            ("ノード・エッジ、「はい」。", "noodo ejji,\"hai\"."),
            ("Ａ１？（ア）", "A1?(a)"),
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
