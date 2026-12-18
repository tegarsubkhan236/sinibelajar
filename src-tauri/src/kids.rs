//! Rules for a project made for kids (YouTube's "made for kids"; YouTube Kids picks from these
//! videos). Sources, checked Dec 18, 2026:
//! - Made-for-kids videos have no comments, notification bell, cards, end screens or
//!   personalized ads: <https://support.google.com/youtube/answer/9632097>
//! - YouTube Kids content policies: no misleading or sensational titles and thumbnails, no
//!   keyword stuffing, no branded content or urging to buy:
//!   <https://support.google.com/youtube/answer/10938174>
//! - Upload: `status.selfDeclaredMadeForKids` must be true for such a video (Developer
//!   Policies III.J.2.2.b): <https://developers.google.com/youtube/terms/developer-policies>

/// Added to the narration prompt.
pub const NARRATION: &str = "\n\nPENONTON: ANAK-ANAK (video \"made for kids\" untuk YouTube Kids). Aturan ini \
wajib dan menang atas aturan lain:\n\
- Untuk anak usia sekitar 6 sampai 12 tahun: kata sehari-hari, kalimat pendek, satu gagasan per kalimat; \
istilah sulit dijelaskan dengan contoh yang dekat dengan anak.\n\
- Nada ramah, hangat, dan menyemangati. Tidak menakut-nakuti, tidak mengejek, tanpa kekerasan, darah, \
atau hal menyeramkan yang detail.\n\
- Jangan menyuruh anak mencoba hal berbahaya (api, listrik, bahan kimia, benda tajam, ketinggian, air \
dalam). Kalau ada percobaan, sebut jelas bahwa harus ditemani orang dewasa.\n\
- Tanpa merek, produk, iklan, ajakan membeli, tautan, atau alamat situs.\n\
- Jangan meminta data pribadi (nama, alamat, sekolah, foto) dan jangan mengajak berkomentar atau \
menyalakan lonceng notifikasi (YouTube mematikan keduanya di video anak).\n\
- Informasi harus benar; kalau ada yang belum pasti, katakan dengan sederhana.";

/// Added to the scene style rules (scenes and the 3D thumbnail).
pub const VISUAL: &str = "\n\nPENONTON: ANAK-ANAK. Gambar harus ramah anak: warna cerah dan lembut, \
bentuk membulat, suasana aman dan ceria. Jangan tampilkan senjata, darah, luka, kecelakaan, api besar, \
makhluk menyeramkan, atau kegelapan yang mencekam. Bahaya cukup ditunjukkan dengan tanda sederhana, \
bukan adegan yang menakutkan.";

/// Added to the caption prompt.
pub const CAPTION: &str = "\n\nPENONTON: ANAK-ANAK (video \"made for kids\"). Aturan ini wajib dan menang \
atas aturan lain:\n\
- Judul jujur dan jelas tentang apa yang dipelajari. Tanpa clickbait, tanpa kata sensasional \
(\"mengerikan\", \"gila\", \"tidak akan percaya\"), tanpa huruf kapital semua, tanpa \"!!\" atau tanda \
tanya berlebihan, emoji paling banyak satu.\n\
- Deskripsi menjelaskan isi video dengan kalimat sederhana, boleh menyebut bahwa video cocok ditonton \
bersama orang tua atau guru. Jangan menaruh tautan atau alamat situs.\n\
- Jangan mengajak berkomentar, subscribe sambil menyalakan lonceng, atau membeli apa pun: komentar dan \
notifikasi mati di video anak.\n\
- Hashtag umum dan aman tentang materinya, tanpa menumpuk kata kunci.\n\
- Pilihan \"Penasaran\" tetap jujur: pertanyaan yang benar-benar dijawab video.";

/// Added to the thumbnail prompt (its big text).
pub const THUMBNAIL_TEXT: &str = "\n\nPENONTON: ANAK-ANAK. Teks thumbnail jujur sesuai isi video (pertanyaan \
yang dijawab atau fakta yang benar), tanpa kata menakutkan atau sensasional dan tanpa \"!!\".";

/// The kids rules for the scene style, or nothing.
pub fn visual(for_kids: bool) -> &'static str {
    if for_kids { VISUAL } else { "" }
}

/// Part of the scene hash and the thumbnail key: switching the audience draws them again.
/// Empty for a regular project, so its old scenes keep their hashes.
pub fn key(for_kids: bool) -> &'static str {
    if for_kids { "\0anak" } else { "" }
}

const TLDS: [&str; 16] = [
    "com", "id", "net", "org", "co", "ly", "me", "io", "link", "xyz", "info", "tv", "app", "gg",
    "be", "site",
];

/// The first thing in `text` that looks like a link or web address.
pub fn find_link(text: &str) -> Option<String> {
    for word in text.split_whitespace() {
        let token = word
            .trim_matches(|c: char| !c.is_alphanumeric() && c != '/' && c != '.')
            .trim_end_matches('.');
        let lower = token.to_lowercase();
        if lower.starts_with("http://")
            || lower.starts_with("https://")
            || lower.starts_with("www.")
        {
            return Some(token.to_string());
        }
        let host = lower.split('/').next().unwrap_or("");
        if let Some((name, tld)) = host.rsplit_once('.')
            && !name.is_empty()
            && name
                .chars()
                .all(|c| c.is_alphanumeric() || c == '-' || c == '.')
            && TLDS.contains(&tld)
        {
            return Some(token.to_string());
        }
    }
    None
}

/// A title written in capitals only (at least 6 letters).
pub fn shouting(text: &str) -> bool {
    let letters: Vec<char> = text.chars().filter(|c| c.is_alphabetic()).collect();
    letters.len() >= 6 && letters.iter().all(|c| !c.is_lowercase())
}

/// What a kids caption must not have. The message says what to fix (it goes back to Claude).
pub fn check_caption(n: usize, title: &str, hook: &str, description: &str) -> Result<(), String> {
    for (part, text) in [("judul", title), ("hook", hook), ("deskripsi", description)] {
        if let Some(link) = find_link(text) {
            return Err(format!(
                "Pilihan {n}: {part} memuat tautan \"{link}\". Video anak tidak boleh berisi tautan."
            ));
        }
    }
    if shouting(title) {
        return Err(format!(
            "Pilihan {n}: judul ditulis huruf kapital semua. Pakai huruf biasa untuk video anak."
        ));
    }
    if title.contains("!!") || title.contains("??") {
        return Err(format!(
            "Pilihan {n}: judul memakai \"!!\" atau \"??\". Tulis judul yang tenang dan jujur untuk video anak."
        ));
    }
    Ok(())
}

/// Checked again right before a kids upload, because the user may have edited the caption.
pub fn check_upload(title: &str, description: &str) -> Result<(), String> {
    for (part, text) in [("Judul", title), ("Deskripsi", description)] {
        if let Some(link) = find_link(text) {
            return Err(format!(
                "{part} memuat tautan \"{link}\". Video untuk anak tidak boleh berisi tautan; hapus di langkah Caption."
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_are_found_in_every_usual_shape() {
        assert_eq!(
            find_link("lihat https://contoh.com/a ya").as_deref(),
            Some("https://contoh.com/a")
        );
        assert_eq!(
            find_link("kunjungi www.sinibelajar.id.").as_deref(),
            Some("www.sinibelajar.id")
        );
        assert_eq!(
            find_link("main di (roblox.com)").as_deref(),
            Some("roblox.com")
        );
        assert_eq!(find_link("bit.ly/abc").as_deref(), Some("bit.ly/abc"));
        assert_eq!(
            find_link("Air mendidih di 100 derajat. Lalu menguap."),
            None
        );
        assert_eq!(find_link("nilai pi kira-kira 3.14"), None);
        assert_eq!(find_link("Kenapa langit biru?"), None);
    }

    #[test]
    fn capitals_only_titles_are_shouting() {
        assert!(shouting("KENAPA LANGIT BIRU?"));
        assert!(!shouting("Kenapa Langit Biru?"));
        assert!(!shouting("IPA"), "a short abbreviation is fine");
        assert!(!shouting("Belajar IPA: air"));
    }

    #[test]
    fn a_kids_caption_is_checked_for_links_capitals_and_shouting_marks() {
        assert!(
            check_caption(
                1,
                "Kenapa langit biru?",
                "Yuk cari tahu",
                "Video ini menjelaskan cahaya."
            )
            .is_ok()
        );
        let e = check_caption(2, "Langit biru", "", "Info lengkap di www.web.com").unwrap_err();
        assert!(
            e.contains("Pilihan 2") && e.contains("deskripsi") && e.contains("tautan"),
            "{e}"
        );
        assert!(
            check_caption(1, "LANGIT BIRU SEKALI", "", "x")
                .unwrap_err()
                .contains("kapital")
        );
        assert!(
            check_caption(1, "Langit biru!!", "", "x")
                .unwrap_err()
                .contains("!!")
        );
        assert!(check_upload("Judul", "Deskripsi biasa").is_ok());
        assert!(
            check_upload("Judul", "klik https://a.com")
                .unwrap_err()
                .contains("tautan")
        );
    }

    #[test]
    fn rules_say_what_youtube_turns_off() {
        assert!(NARRATION.contains("orang dewasa"));
        assert!(CAPTION.contains("komentar") && CAPTION.contains("notifikasi"));
        assert!(VISUAL.contains("ramah anak"));
    }
}
