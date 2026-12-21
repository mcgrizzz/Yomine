#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum UnidicTag {
    Daimeshi,     // Pronoun (代名詞)
    Fukushi,      // Adverb (副詞)
    Jodoushi,     // Auxiliary verb (助動詞)
    Doushi,       // Verb (動詞)
    Joshi,        // Particle (助詞)
    Meishi,       // Noun (名詞)
    Keiyoushi,    // Adjective (形容詞)
    Keijoushi,    // Adjectival noun (形状詞)
    Setsuzokushi, // Conjunction (接続詞)
    Kandoushi,    // Interjection (感動詞)
    Rentaishi,    // Adnominal (連体詞) (あの, この, etc)
    Kigou,        // Symbol (記号)
    Settouji,     // Prefix (接頭辞)
    Setsubiji,    // Suffix (接尾辞)
    Meishiteki,   // Nominal suffix (名詞的)
    Hojokigou,    // Supplementary symbols (補助記号)
    Kuuhaku,      // Whitespace (空白)

    Koyuumeishi,  // Proper noun (固有名詞)
    Futsuumeishi, // Common noun (普通名詞)
    Suushi,       // Numeral (数詞)

    Jinmei, // Person's name (人名)
    Mei,    // First name (名)
    Sei,    // Family name (姓)
    Chimei, // Place name (地名)
    Kuni,   // Country (国)

    Jodoushigokan,       // Auxiliary verb stem (助動詞語幹)
    Sahenkanou,          // Noun that can take "suru" (サ変可能)
    Sahenkeijoushikanou, // Adjectival noun that can take "suru" (サ変形状詞可能)

    Ippan,          // General (一般)
    Hijiritsukanou, // Bound word (非自立可能)
    Keijoushikanou, // Noun that can function as an adjectival noun (形状詞可能)
    Josuushikanou,  // Noun that can function as a counter (助数詞可能)
    Fukushikanou,   // Noun that can function as an adverb (副詞可能)

    Kakarijoshi,    // Binding particle (係助詞)
    Fukujoshi,      // Adverbial particle (副助詞)
    Setsuzokujoshi, // Conjunctive particle (接続助詞)
    Kakujoshi,      // Case-marking particle (格助詞)
    Juntaijoshi,    // Nominalizing particle (準体助詞)
    Shuujoshi,      // Sentence-ending particle (終助詞)

    Doushiteki,    // Verbal suffix (動詞的)
    Keiyoushiteki, // Adjectival suffix (形容詞的)
    Keijoushiteki, // Adjectival noun suffix (形状詞的)
    Josuushi,      // Counter (助数詞)

    Kuten,     // Period (句点)
    Kakkoaki,  // Opening bracket (括弧開)
    Kakkotoji, // Closing bracket (括弧閉)
    Touten,    // Comma (読点)
    Aa,        // ASCII Art (ＡＡ)
    Kaomoji,   // Emoticon (顔文字)

    Webgodatsu,    // Web-based errors (web誤脱)
    Hougen,        // Dialect (方言)
    Firaa,         // Filler (フィラー)
    Gidai,         // Hesitation (言いよどみ)
    Michigo,       // Unknown word (未知語)
    Shinkimichigo, // Newly discovered unknown word (新規未知語)
    Katakanabun,   // Sentence in all katakana (カタカナ文)
    Roumajibun,    // Sentence in Roman letters (ローマ字文)
    Kanbun,        // Classical Chinese (漢文)

    JodoushiDa,     // da, na (助動詞-ダ)
    JodoushiTa,     // ta (助動詞-タ)
    JodoushiNu,     // nu (助動詞-ヌ)
    JodoushiMai,    // mai (助動詞-マイ)
    JodoushiNai,    // nai (助動詞-ナイ)
    JodoushiTai,    // tai (助動詞-タイ)
    JodoushiDesu,   // desu (助動詞-デス)
    JodoushiRashii, // rashii (助動詞-ラシイ)
    JodoushiMasu,   // masu (助動詞-マス)
    JodoushiReru,   // reru (助動詞-レル)

    Kateikei,  // Conditional (仮定形-一般 / 仮定形-融合)
    Renyoukei, // Continuative (連用形-一般)

    BungojodoushiNari,  // 文語助動詞-ナリ-断定
    BungojodoushiBeshi, // 文語助動詞-ベシ

    Sagyouhenkaku, // サ行変格
    Kagyouhenkaku, // カ行変格

    Unset,
    Unknown,
}

impl From<&str> for UnidicTag {
    fn from(value: &str) -> Self {
        match value {
            "代名詞" => Self::Daimeshi,
            "副詞" => Self::Fukushi,
            "助動詞" => Self::Jodoushi,
            "動詞" => Self::Doushi,
            "助詞" => Self::Joshi,
            "名詞" => Self::Meishi,
            "形容詞" => Self::Keiyoushi,
            "形状詞" => Self::Keijoushi,
            "接続詞" => Self::Setsuzokushi,
            "感動詞" => Self::Kandoushi,
            "連体詞" => Self::Rentaishi,
            "記号" => Self::Kigou,

            "固有名詞" => Self::Koyuumeishi,
            "普通名詞" => Self::Futsuumeishi,
            "数詞" => Self::Suushi,

            "人名" => Self::Jinmei,
            "名" => Self::Mei,
            "姓" => Self::Sei,
            "地名" => Self::Chimei,
            "国" => Self::Kuni,

            "助動詞語幹" => Self::Jodoushigokan,
            "サ変可能" => Self::Sahenkanou,
            "サ変形状詞可能" => Self::Sahenkeijoushikanou,

            "一般" => Self::Ippan,
            "非自立可能" => Self::Hijiritsukanou,
            "形状詞可能" => Self::Keijoushikanou,
            "助数詞可能" => Self::Josuushikanou,
            "副詞可能" => Self::Fukushikanou,

            "係助詞" => Self::Kakarijoshi,
            "副助詞" => Self::Fukujoshi,
            "接続助詞" => Self::Setsuzokujoshi,
            "格助詞" => Self::Kakujoshi,
            "準体助詞" => Self::Juntaijoshi,
            "終助詞" => Self::Shuujoshi,

            "補助記号" => Self::Hojokigou,
            "句点" => Self::Kuten,
            "括弧開" => Self::Kakkoaki,
            "括弧閉" => Self::Kakkotoji,
            "読点" => Self::Touten,
            "ＡＡ" => Self::Aa,
            "顔文字" => Self::Kaomoji,

            "接頭辞" => Self::Settouji,
            "接尾辞" => Self::Setsubiji,
            "名詞的" => Self::Meishiteki,
            "動詞的" => Self::Doushiteki,
            "形容詞的" => Self::Keiyoushiteki,
            "形状詞的" => Self::Keijoushiteki,
            "助数詞" => Self::Josuushi,

            "空白" => Self::Kuuhaku,
            "web誤脱" => Self::Webgodatsu,
            "方言" => Self::Hougen,
            "フィラー" => Self::Firaa,
            "言いよどみ" => Self::Gidai,
            "未知語" => Self::Michigo,
            "新規未知語" => Self::Shinkimichigo,
            "カタカナ文" => Self::Katakanabun,
            "ローマ字文" => Self::Roumajibun,
            "漢文" => Self::Kanbun,

            "助動詞-ダ" => Self::JodoushiDa,
            "助動詞-タ" => Self::JodoushiTa,
            "助動詞-ヌ" => Self::JodoushiNu,
            "助動詞-マイ" => Self::JodoushiMai,
            "助動詞-ナイ" => Self::JodoushiNai,
            "助動詞-タイ" => Self::JodoushiTai,
            "助動詞-デス" => Self::JodoushiDesu,
            "助動詞-ラシイ" => Self::JodoushiRashii,
            "助動詞-マス" => Self::JodoushiMasu,
            "助動詞-レル" => Self::JodoushiReru,

            "仮定形-一般" => Self::Kateikei,
            "仮定形-融合" => Self::Kateikei,
            "連用形-一般" => Self::Renyoukei,

            "文語助動詞-ナリ-断定" => Self::BungojodoushiNari,
            "文語助動詞-ベシ" => Self::BungojodoushiBeshi,

            "サ行変格" => Self::Sagyouhenkaku,
            "カ行変格" => Self::Kagyouhenkaku,

            "*" => Self::Unset,

            _ => UnidicTag::Unknown,
        }
    }
}
