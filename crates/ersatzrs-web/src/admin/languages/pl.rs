use crate::admin::i18n::{LanguageStrings, TextKey};

pub const SORT_ORDER: u16 = 20;
pub const CODE: &str = "pl";
pub const LABEL: &str = "Polski";
pub const ALIASES: &[&str] = &["pl"];

pub struct PolishStrings;

pub static STRINGS: PolishStrings = PolishStrings;

fn episode_display_subtitle(
    show_title: Option<&str>,
    season_number: Option<i64>,
    episode_number: Option<i64>,
) -> Option<String> {
    let show = show_title.unwrap_or("").trim();
    match (season_number, episode_number) {
        (Some(season), Some(episode)) if !show.is_empty() => {
            Some(format!("{show} - S{season:02}E{episode:02}"))
        }
        (Some(season), Some(episode)) => Some(format!("S{season:02}E{episode:02}")),
        _ => (!show.is_empty()).then(|| show.to_owned()),
    }
}

impl LanguageStrings for PolishStrings {
    fn text(&self, key: TextKey) -> &'static str {
        text(key)
    }

    fn selected_count(&self, count: usize) -> String {
        format!("Zaznaczono: {count}")
    }

    fn item_count(&self, count: u64) -> String {
        format!("Elementy: {count}")
    }

    fn element_group_count(&self, value: usize, one: TextKey, many: TextKey) -> String {
        let label = if value == 1 {
            text(one)
        } else if (2..=4).contains(&(value % 10)) && !(12..=14).contains(&(value % 100)) {
            match many {
                TextKey::ElementGroupItems => "elementy",
                TextKey::ElementGroupPages => "strony",
                TextKey::ElementGroupGraphics => "elementy graficzne",
                TextKey::ElementGroupChannels => "kanały",
                TextKey::ElementGroupMany => "grupy",
                _ => text(many),
            }
        } else {
            text(many)
        };
        format!("{value} {label}")
    }

    fn range_of(&self, start: u32, end: u32, total: u64) -> String {
        format!("{start}-{end} z {total}")
    }

    fn match_status(&self, matched: u64, total: u64) -> String {
        format!("{matched} z {total}")
    }

    fn rows_per_page(&self, page_size: u32) -> String {
        format!("Wierszy na stronę: {page_size}")
    }

    fn page_of(&self, page: u32, total: u32) -> String {
        format!("Strona {page} z {total}")
    }

    fn save_failed(&self, error: &dyn std::fmt::Display) -> String {
        format!("Zapisywanie nie powiodło się: {error}")
    }

    fn delete_failed(&self, error: &dyn std::fmt::Display) -> String {
        format!("Usuwanie nie powiodło się: {error}")
    }

    fn empty_trash_failed(&self, error: &dyn std::fmt::Display) -> String {
        format!("Opróżnianie kosza nie powiodło się: {error}")
    }

    fn search_count(&self, total: u32, label: &'static str) -> String {
        format!("{total} {label}")
    }

    fn selected_items_count(&self, count: usize) -> String {
        if count == 1 {
            "Zaznaczono 1 element".to_owned()
        } else {
            format!("Zaznaczono {count} elementów")
        }
    }

    fn delete_selected_count(&self, count: usize) -> String {
        format!("Usuń zaznaczone ({count})")
    }

    fn deleted_items_from_database(&self, count: u64) -> String {
        if count == 1 {
            "Usunięto 1 element z bazy danych.".to_owned()
        } else {
            format!("Usunięto {count} elementów z bazy danych.")
        }
    }

    fn season_display_name(&self, number: i64) -> String {
        if number == 0 {
            "Odcinki specjalne".to_owned()
        } else {
            format!("Sezon {number}")
        }
    }

    fn episode_display_subtitle(
        &self,
        show_title: Option<&str>,
        season_number: Option<i64>,
        episode_number: Option<i64>,
    ) -> Option<String> {
        episode_display_subtitle(show_title, season_number, episode_number)
    }

    fn media_item_fallback_label(&self, id: i64) -> String {
        format!("Element multimedialny #{id}")
    }

    fn schedule_item_fallback_label(&self, id: i64) -> String {
        format!("Element harmonogramu #{id}")
    }

    fn schedule_error_message(&self, error: &str) -> String {
        schedule_error_message(error)
    }

    fn scheduling_content_error_message(&self, error: &str) -> String {
        scheduling_content_error_message(error)
    }

    fn watermark_error_message(&self, error: &str) -> String {
        watermark_error_message(error)
    }

    fn channel_streaming_mode_label(&self, mode: i32) -> String {
        match mode {
            1 => "MPEG-TS (starszy)".to_owned(),
            2 => "HLS Direct".to_owned(),
            4 => "Segmenter HLS".to_owned(),
            5 => "MPEG-TS".to_owned(),
            _ => format!("Nieznany ({mode})"),
        }
    }

    fn channel_language_label(&self, code: &str) -> String {
        match code.trim().to_ascii_lowercase().as_str() {
            "" => String::new(),
            "eng" | "en" => "Angielski".to_owned(),
            "nld" | "dut" | "nl" => "Niderlandzki".to_owned(),
            "deu" | "ger" | "de" => "Niemiecki".to_owned(),
            "fra" | "fre" | "fr" => "Francuski".to_owned(),
            "spa" | "es" => "Hiszpański".to_owned(),
            "ita" | "it" => "Włoski".to_owned(),
            "jpn" | "ja" => "Japoński".to_owned(),
            "kor" | "ko" => "Koreański".to_owned(),
            "zho" | "chi" | "zh" => "Chiński".to_owned(),
            value => value.to_owned(),
        }
    }

    fn media_kind_label(&self, kind: i64) -> String {
        match kind {
            1 => text(TextKey::Movies),
            2 => text(TextKey::Shows),
            3 => text(TextKey::MusicVideos),
            4 => text(TextKey::OtherVideos),
            5 => text(TextKey::Songs),
            6 => text(TextKey::Images),
            7 => text(TextKey::RemoteStreams),
            _ => "Nieznane",
        }
        .to_owned()
    }

    fn playout_schedule_kind_label(&self, kind: i32) -> String {
        match kind {
            1 => text(TextKey::ScheduleKindClassic),
            2 => text(TextKey::ScheduleKindBlock),
            3 => text(TextKey::ScheduleKindSequential),
            4 => text(TextKey::ScheduleKindScripted),
            20 => text(TextKey::ScheduleKindExternalJson),
            _ => "",
        }
        .to_owned()
    }

    fn library_kind_label(&self, kind: &str) -> String {
        match kind {
            "Local" => text(TextKey::Local).to_owned(),
            "Plex" | "Jellyfin" | "Emby" => kind.to_owned(),
            _ => kind.to_owned(),
        }
    }

    fn hardware_acceleration_option_label(&self, label: &str, supported: bool) -> String {
        if supported {
            label.to_owned()
        } else {
            format!("{label} (niedostępne w tym systemie)")
        }
    }

    fn ffmpeg_tonemap_algorithm_label(&self, algorithm: i32) -> String {
        match algorithm {
            0 => "Liniowy",
            1 => "Przycięcie",
            2 => "Gamma",
            3 => "Reinhard",
            4 => "Mobius",
            5 => "Hable",
            _ => return format!("Nieznany ({algorithm})"),
        }
        .to_owned()
    }

    fn ffmpeg_output_dynamic_range_label(&self, range: i32) -> String {
        match range {
            0 => "SDR (BT.709)",
            1 => "HDR10 (BT.2020 PQ)",
            _ => return format!("Nieznany ({range})"),
        }
        .to_owned()
    }

    fn ffmpeg_loudness_mode_label(&self, mode: i32) -> String {
        match mode {
            0 => text(TextKey::Off),
            1 => "loudnorm",
            _ => return format!("Nieznany ({mode})"),
        }
        .to_owned()
    }

    fn ffmpeg_profile_video_format_label(&self, format: i32, hardware_acceleration: i32) -> String {
        let label = ffmpeg_profile_video_format_label(format);
        if hardware_acceleration == 0 {
            label
        } else {
            format!(
                "{} / {}",
                label,
                ffmpeg_profile_hardware_acceleration_label(hardware_acceleration)
            )
        }
    }

    fn ffmpeg_profile_audio_format_label(&self, format: i32) -> String {
        ffmpeg_profile_audio_format_label(format)
    }

    fn ffmpeg_profile_error_message(&self, error: &str) -> String {
        ffmpeg_profile_error_message(error)
    }

    fn settings_error_message(&self, error: &str) -> String {
        settings_error_message(error)
    }

    fn media_action_error_message(&self, error: &str) -> String {
        media_action_error_message(error)
    }

    fn filler_error_message(&self, error: &str) -> String {
        filler_error_message(error)
    }

    fn media_browser_error_message(&self, error: &str) -> String {
        media_browser_error_message(error)
    }

    fn media_source_error_message(&self, error: &str) -> String {
        media_source_error_message(error)
    }

    fn addon_media_list_error_message(&self, error: &str) -> String {
        addon_media_list_error_message(error)
    }

    fn addon_operation_error_message(&self, code: &str, detail: &str) -> String {
        addon_operation_error_message(code, detail)
    }

    fn upload_error_message(&self, error: &str) -> String {
        upload_error_message(error)
    }

    fn emptied_trash_count(&self, count: u64) -> String {
        format!("Opróżniono kosz: usunięto {count} elementów.")
    }

    fn select_collection_to_add_selected_items(&self, count: usize) -> String {
        format!("Wybierz kolekcję, do której dodać {count} zaznaczonych elementów")
    }

    fn select_playlist_to_add_selected_items(&self, count: usize) -> String {
        format!("Wybierz playlistę, do której dodać {count} zaznaczonych elementów")
    }

    fn added_items_to_collection(&self, count: u64) -> String {
        format!("Dodano {count} elementów do kolekcji")
    }

    fn added_items_to_playlist(&self, count: usize) -> String {
        format!("Dodano {count} elementów do playlisty")
    }

    fn add_to_collection_failed(&self, error: &dyn std::fmt::Display) -> String {
        format!("Dodawanie do kolekcji nie powiodło się: {error}")
    }

    fn add_to_playlist_failed(&self, error: &dyn std::fmt::Display) -> String {
        format!("Dodawanie do playlisty nie powiodło się: {error}")
    }

    fn no_media_source_configured(&self, provider: &'static str) -> String {
        format!(
            "Brak skonfigurowanego źródła {provider}. Kliknij Skonfiguruj połączenie, aby je dodać."
        )
    }

    fn provider_connection_title(&self, provider: &'static str) -> String {
        format!("Połączenie {provider}")
    }

    fn provider_libraries_title(&self, provider: &'static str) -> String {
        format!("Biblioteki {provider}")
    }

    fn provider_path_replacements_title(&self, provider: &'static str) -> String {
        format!("Zamienniki ścieżek {provider}")
    }

    fn provider_path_label(&self, provider: &'static str) -> String {
        format!("Ścieżka {provider}")
    }

    fn health_summary(&self, errors: u32, warnings: u32) -> String {
        format!("Błędy: {errors}, ostrzeżenia: {warnings}")
    }

    fn classic_playout_state_message(&self, playouts: &str) -> String {
        format!(
            "Stan klasycznej emisji wymaga uwagi dla: {playouts}. Sprawdź godziny programów i zapisany stan kontynuacji. Odświeżenie wymaga zweryfikowanej granicy programu i pełnego punktu kontrolnego; niebezpieczne żądania pozostawiają opublikowane programy bez zmian."
        )
    }

    fn scan_refresh_state_message(
        &self,
        unresolved_resolutions: u64,
        stale_resolutions: u64,
        failed_intents: u64,
        stale_intents: u64,
    ) -> String {
        format!(
            "Stan odświeżania po skanowaniu wymaga uwagi: {unresolved_resolutions} nierozwiązanych analiz wpływu, {stale_resolutions} nieaktualnych analiz wpływu, {failed_intents} nieudanych zleceń odświeżenia emisji i {stale_intents} nieaktualnych zleceń odświeżenia emisji. Sprawdź dzienniki skanera i harmonogramowania, a następnie ponów skanowanie lub odświeżenie emisji."
        )
    }

    fn hls_live_delivery_message(
        &self,
        recent: u64,
        minutes: u64,
        active: u64,
        fallbacks: u64,
        fallback_hours: u64,
    ) -> String {
        format!(
            "{recent} kanał(y) dostarczały multimedia HLS na żywo wolniej niż w czasie rzeczywistym w ciągu ostatnich {minutes} minut; {active} nie odzyskały prawidłowego tempa podczas ostatniej obserwacji; {fallbacks} kanał(y) korzystają ze zweryfikowanego trybu awaryjnego z kodowaniem programowym i/lub niższą jakością przez maksymalnie {fallback_hours} godziny. Sprawdź dzienniki strumieniowania i uruchom test odtwarzania TSDuck uwzględniający tempo dostarczania przed zmianą ustawień dostawcy."
        )
    }

    fn artwork_cardinality_message(
        &self,
        duplicate_rows: [i64; 3],
        projection_counts: [i64; 5],
    ) -> String {
        let [show_duplicate_rows, season_duplicate_rows, episode_duplicate_rows] = duplicate_rows;
        let [published_items, projection_rows, distinct_episodes, complete_hierarchy_rows, hierarchy_episodes] =
            projection_counts;
        format!(
            "Krotność grafik wymaga uwagi: {show_duplicate_rows} zduplikowanych wierszy grafik serialu, {season_duplicate_rows} zduplikowanych wierszy grafik sezonu i {episode_duplicate_rows} zduplikowanych wierszy grafik odcinka; liczby dla projekcji telewizyjnej to {published_items} opublikowanych pozycji odcinków z list dodatków, {projection_rows} wierszy projekcji, {distinct_episodes} różnych projektowanych odcinków, {complete_hierarchy_rows} projekcji z pełną hierarchią i {hierarchy_episodes} odcinków w hierarchii. Odśwież lub ponownie opublikuj odpowiednie telewizyjne listy dodatków."
        )
    }

    fn unable_to_load_playback_troubleshooting(&self, error: &dyn std::fmt::Display) -> String {
        format!("Nie można wczytać kontekstu diagnostyki odtwarzania: {error}")
    }

    fn playout_reset_prompt(&self, channel: &str, schedule: &str) -> String {
        format!(
            "Podaj godzinę, o której plan emisji na kanale {channel} z harmonogramem {schedule} ma być codziennie odbudowywany"
        )
    }
}

fn schedule_error_message(error: &str) -> String {
    match error.trim() {
        "Schedule name is required!" => "Nazwa harmonogramu jest wymagana!".to_owned(),
        "New Schedule Name is required." => "Nazwa nowego harmonogramu jest wymagana.".to_owned(),
        "Schedule name must be 50 characters or less." => {
            "Nazwa harmonogramu może mieć maksymalnie 50 znaków.".to_owned()
        }
        "Schedule name must be unique" => "Nazwa harmonogramu musi być unikalna".to_owned(),
        "Schedule does not exist" => "Harmonogram nie istnieje".to_owned(),
        "[ProgramScheduleId] does not exist." => "[ProgramScheduleId] nie istnieje.".to_owned(),
        "A collection must use the same playback order in every schedule item." => {
            "Kolekcja musi używać tej samej kolejności odtwarzania w każdym elemencie harmonogramu.".to_owned()
        }
        "Shuffle In Order cannot be used with Fill With Group Mode." => {
            "Kolejności losowej z zachowaniem porządku nie można używać z trybem wypełniania grupą.".to_owned()
        }
        "Fixed schedule items require a start time." => {
            "Stałe elementy harmonogramu wymagają godziny rozpoczęcia.".to_owned()
        }
        "Multi Collection items can only use Shuffle or Shuffle In Order." => {
            "Elementy multikolekcji mogą używać tylko kolejności losowej albo losowej z zachowaniem porządku.".to_owned()
        }
        "Playlist Item Size can only be used with Playlist schedule items." => {
            "Rozmiaru elementu playlisty można używać tylko z elementami harmonogramu typu playlista.".to_owned()
        }
        "Multiple playout mode with Count requires a count expression." => {
            "Tryb wielu odtworzeń z liczbą wymaga wyrażenia liczby.".to_owned()
        }
        "Duration playout mode requires a duration between 1 minute and 24 hours." => {
            "Tryb odtwarzania według czasu wymaga czasu od 1 minuty do 24 godzin.".to_owned()
        }
        "Duration playout mode requires discard-to-fill attempts." => {
            "Tryb odtwarzania według czasu wymaga liczby prób odrzucania do wypełnienia.".to_owned()
        }
        "Tail Mode Filler requires a tail filler preset." => {
            "Tryb końcówki Filler wymaga presetu fillera końcowego.".to_owned()
        }
        "Tail filler can only be set when Tail Mode is Filler." => {
            "Filler końcowy można ustawić tylko wtedy, gdy tryb końcówki to Filler.".to_owned()
        }
        "Collection is required." => "Kolekcja jest wymagana.".to_owned(),
        "Media item is required." => "Element multimedialny jest wymagany.".to_owned(),
        "Multi Collection is required." => "Multikolekcja jest wymagana.".to_owned(),
        "Smart Collection is required." => "Inteligentna kolekcja jest wymagana.".to_owned(),
        "Playlist is required." => "Playlista jest wymagana.".to_owned(),
        "Rerun Collection is required." => "Kolekcja powtórek jest wymagana.".to_owned(),
        "Search Query is required." => "Zapytanie wyszukiwania jest wymagane.".to_owned(),
        "Only one pre-, mid-, or post-roll filler can pad to the nearest minute." => {
            "Tylko jeden filler przed, w trakcie albo po może dopełniać do najbliższej minuty.".to_owned()
        }
        "Padding filler requires a fallback filler." => {
            "Filler dopełniający wymaga fillera awaryjnego.".to_owned()
        }
        _ => error.to_owned(),
    }
}

fn scheduling_content_error_message(error: &str) -> String {
    let trimmed = error.trim();
    if trimmed.starts_with("Block group name \"") && trimmed.ends_with("\" is invalid") {
        return "Nazwa grupy bloków może mieć maksymalnie 50 znaków.".to_owned();
    }
    if trimmed.starts_with("Block name \"") && trimmed.ends_with("\" is invalid") {
        return "Nazwa bloku może mieć maksymalnie 50 znaków.".to_owned();
    }
    if trimmed.starts_with("Template name \"") && trimmed.ends_with("\" is invalid") {
        return "Nazwa szablonu może mieć maksymalnie 50 znaków.".to_owned();
    }
    if trimmed.starts_with("A template named \"")
        && trimmed.ends_with("\" already exists in that template group")
    {
        return "Szablon o tej nazwie już istnieje w tej grupie szablonów.".to_owned();
    }
    if trimmed.starts_with("Block from ") && trimmed.contains(" intersects block from ") {
        return "Blok nakłada się na inny blok.".to_owned();
    }
    if trimmed.starts_with("TemplateGroup ") && trimmed.ends_with(" does not exist.") {
        return "Grupa szablonów nie istnieje.".to_owned();
    }
    if trimmed.starts_with("Template ") && trimmed.ends_with(" does not exist.") {
        return "Szablon nie istnieje.".to_owned();
    }
    if trimmed.starts_with("DecoGroup ") && trimmed.ends_with(" does not exist.") {
        return "Grupa dekoracji nie istnieje.".to_owned();
    }
    if trimmed.starts_with("Deco ") && trimmed.ends_with(" does not exist.") {
        return "Dekoracja nie istnieje.".to_owned();
    }
    if trimmed.starts_with("DecoTemplateGroup ") && trimmed.ends_with(" does not exist.") {
        return "Grupa szablonów dekoracji nie istnieje.".to_owned();
    }
    if trimmed.starts_with("DecoTemplate ") && trimmed.ends_with(" does not exist.") {
        return "Szablon dekoracji nie istnieje.".to_owned();
    }
    if trimmed.starts_with("Deco name \"") && trimmed.ends_with("\" is invalid") {
        return "Nazwa dekoracji może mieć maksymalnie 50 znaków.".to_owned();
    }
    if trimmed.starts_with("A deco named \"")
        && trimmed.ends_with("\" already exists in that deco group")
    {
        return "Dekoracja o tej nazwie już istnieje w tej grupie dekoracji.".to_owned();
    }
    if trimmed.starts_with("Deco template name \"") && trimmed.ends_with("\" is invalid") {
        return "Nazwa szablonu dekoracji może mieć maksymalnie 50 znaków.".to_owned();
    }
    if trimmed.starts_with("A deco template named \"")
        && trimmed.ends_with("\" already exists in that deco template group")
    {
        return "Szablon dekoracji o tej nazwie już istnieje w tej grupie szablonów dekoracji."
            .to_owned();
    }
    if trimmed.starts_with("Watermark ") && trimmed.ends_with(" does not exist.") {
        return "Znak wodny nie istnieje.".to_owned();
    }
    if trimmed.starts_with("Graphics element ") && trimmed.ends_with(" does not exist.") {
        return "Element graficzny nie istnieje.".to_owned();
    }
    if trimmed.starts_with("Deco from ") && trimmed.contains(" intersects deco from ") {
        return "Dekoracja nakłada się na inną dekorację.".to_owned();
    }

    match trimmed {
        "Block does not exist." => "Blok nie istnieje.".to_owned(),
        "Block group name is required" => "Nazwa grupy bloków jest wymagana".to_owned(),
        "Block group name must be unique" => "Nazwa grupy bloków musi być unikalna".to_owned(),
        "Block name is required" => "Nazwa bloku jest wymagana".to_owned(),
        "A block named with that value already exists in that block group" => {
            "Blok o tej nazwie już istnieje w tej grupie bloków.".to_owned()
        }
        "Block duration must be between 5 minutes and 24 hours" => {
            "Czas trwania bloku musi wynosić od 5 minut do 24 godzin.".to_owned()
        }
        "[Collection] is required for collection type 'Collection'" => {
            "Kolekcja jest wymagana dla typu kolekcji Kolekcja.".to_owned()
        }
        "[MediaItem] is required for collection type 'TelevisionShow'" => {
            "Element multimedialny jest wymagany dla typu kolekcji Serial.".to_owned()
        }
        "[MediaItem] is required for collection type 'TelevisionSeason'" => {
            "Element multimedialny jest wymagany dla typu kolekcji Sezon serialu.".to_owned()
        }
        "[MultiCollection] is required for collection type 'MultiCollection'" => {
            "Multikolekcja jest wymagana dla typu kolekcji Multikolekcja.".to_owned()
        }
        "[SmartCollection] is required for collection type 'SmartCollection'" => {
            "Inteligentna kolekcja jest wymagana dla typu kolekcji Inteligentna kolekcja."
                .to_owned()
        }
        "[SearchQuery] is required for collection type 'SearchQuery'" => {
            "Zapytanie wyszukiwania jest wymagane dla typu kolekcji Zapytanie wyszukiwania."
                .to_owned()
        }
        "[CollectionType] is invalid" => "Typ kolekcji jest nieprawidłowy.".to_owned(),
        "[BlockId] does not exist." => "Blok nie istnieje.".to_owned(),
        "Template does not exist." => "Szablon nie istnieje.".to_owned(),
        "Template group name is required" => "Nazwa grupy szablonów jest wymagana".to_owned(),
        "Template group name must be 50 characters or fewer" => {
            "Nazwa grupy szablonów może mieć maksymalnie 50 znaków.".to_owned()
        }
        "Template group name must be unique" => {
            "Nazwa grupy szablonów musi być unikalna".to_owned()
        }
        "Template group does not exist." => "Grupa szablonów nie istnieje.".to_owned(),
        "[TemplateId] does not exist." => "Szablon nie istnieje.".to_owned(),
        "Template name is required" => "Nazwa szablonu jest wymagana".to_owned(),
        "Template items cannot cross midnight." => {
            "Elementy szablonu nie mogą przekraczać północy.".to_owned()
        }
        "Deco group name is required" => "Nazwa grupy dekoracji jest wymagana".to_owned(),
        "Deco group name must be 50 characters or fewer" => {
            "Nazwa grupy dekoracji może mieć maksymalnie 50 znaków.".to_owned()
        }
        "Deco group name must be unique" => "Nazwa grupy dekoracji musi być unikalna".to_owned(),
        "Deco group does not exist." => "Grupa dekoracji nie istnieje.".to_owned(),
        "Deco name is required" => "Nazwa dekoracji jest wymagana".to_owned(),
        "Deco does not exist" => "Dekoracja nie istnieje.".to_owned(),
        "Default filler has unsupported collection type." => {
            "Domyślne wypełnienie ma nieobsługiwany typ kolekcji.".to_owned()
        }
        "Dead air fallback has unsupported collection type." => {
            "Awaryjna plansza martwej emisji ma nieobsługiwany typ kolekcji.".to_owned()
        }
        "Break content has unsupported collection type." => {
            "Treść przerwy ma nieobsługiwany typ kolekcji.".to_owned()
        }
        "Default filler must have valid item" => {
            "Domyślne wypełnienie musi mieć prawidłowy element.".to_owned()
        }
        "Dead air fallback must have valid item" => {
            "Awaryjna plansza martwej emisji musi mieć prawidłowy element.".to_owned()
        }
        "Break content collection must have valid item" => {
            "Kolekcja treści przerwy musi mieć prawidłowy element.".to_owned()
        }
        "Break content multi collection must have valid item" => {
            "Multikolekcja treści przerwy musi mieć prawidłowy element.".to_owned()
        }
        "Break content smart collection must have valid item" => {
            "Inteligentna kolekcja treści przerwy musi mieć prawidłowy element.".to_owned()
        }
        "Break content media item must have valid item" => {
            "Element multimedialny treści przerwy musi być prawidłowy.".to_owned()
        }
        "Break content playlist must have valid item" => {
            "Playlista treści przerwy musi mieć prawidłowy element.".to_owned()
        }
        "Default filler item does not exist." => {
            "Element domyślnego wypełnienia nie istnieje.".to_owned()
        }
        "Dead air fallback item does not exist." => {
            "Element awaryjnej planszy martwej emisji nie istnieje.".to_owned()
        }
        "Break content collection item does not exist." => {
            "Element kolekcji treści przerwy nie istnieje.".to_owned()
        }
        "Break content multi collection item does not exist." => {
            "Element multikolekcji treści przerwy nie istnieje.".to_owned()
        }
        "Break content smart collection item does not exist." => {
            "Element inteligentnej kolekcji treści przerwy nie istnieje.".to_owned()
        }
        "Break content media item item does not exist." => {
            "Element multimedialny treści przerwy nie istnieje.".to_owned()
        }
        "Break content playlist item does not exist." => {
            "Playlista treści przerwy nie istnieje.".to_owned()
        }
        "Deco may only contain one [Block Start] break content" => {
            "Dekoracja może zawierać tylko jedną treść przerwy na początku bloku.".to_owned()
        }
        "Deco may only contain one [Between Block Items] break content" => {
            "Dekoracja może zawierać tylko jedną treść przerwy między elementami bloku.".to_owned()
        }
        "Deco may only contain one [At Chapter Markers] break content" => {
            "Dekoracja może zawierać tylko jedną treść przerwy przy znacznikach rozdziałów."
                .to_owned()
        }
        "Deco may only contain one [Block Finish] break content" => {
            "Dekoracja może zawierać tylko jedną treść przerwy na końcu bloku.".to_owned()
        }
        "Deco template group name is required" => {
            "Nazwa grupy szablonów dekoracji jest wymagana".to_owned()
        }
        "Deco template group name must be 50 characters or fewer" => {
            "Nazwa grupy szablonów dekoracji może mieć maksymalnie 50 znaków.".to_owned()
        }
        "Deco template group name must be unique" => {
            "Nazwa grupy szablonów dekoracji musi być unikalna".to_owned()
        }
        "Deco template group does not exist." => {
            "Grupa szablonów dekoracji nie istnieje.".to_owned()
        }
        "[DecoTemplateId] does not exist." => "Szablon dekoracji nie istnieje.".to_owned(),
        "Deco template name is required" => "Nazwa szablonu dekoracji jest wymagana".to_owned(),
        "[DecoId] does not exist." => "Dekoracja nie istnieje.".to_owned(),
        "Deco template items cannot be empty." => {
            "Elementy szablonu dekoracji nie mogą być puste.".to_owned()
        }
        _ => error.to_owned(),
    }
}

fn watermark_error_message(error: &str) -> String {
    let trimmed = error.trim();
    if trimmed.starts_with("Watermark ") && trimmed.ends_with(" does not exist.") {
        return "Nie znaleziono znaku wodnego.".to_owned();
    }

    match trimmed {
        "Name is required" => "Nazwa jest wymagana".to_owned(),
        "Name must be 50 characters or fewer" => "Nazwa może mieć maksymalnie 50 znaków".to_owned(),
        "Watermark image is required" | "Watermark image is required!" => {
            "Obraz znaku wodnego jest wymagany".to_owned()
        }
        "Width must be between 0 and 100%" => {
            "Szerokość musi być z zakresu od 0 do 100%".to_owned()
        }
        "Horizontal margin must be between 0 and 50%" => {
            "Margines poziomy musi być z zakresu od 0 do 50%".to_owned()
        }
        "Vertical margin must be between 0 and 50%" => {
            "Margines pionowy musi być z zakresu od 0 do 50%".to_owned()
        }
        "Duration must be positive and less than frequency window" => {
            "Czas trwania musi być dodatni i krótszy niż okno częstotliwości".to_owned()
        }
        "Opacity must be between 1 and 100" => {
            "Przezroczystość musi być z zakresu od 1 do 100".to_owned()
        }
        "Watermark name must be unique" | "ChannelWatermark name must be unique" => {
            "Nazwa znaku wodnego musi być unikalna".to_owned()
        }
        "Watermark not found" | "Source watermark not found" | "Watermark does not exist." => {
            "Nie znaleziono znaku wodnego.".to_owned()
        }
        _ => error.to_owned(),
    }
}

fn ffmpeg_profile_hardware_acceleration_label(value: i32) -> String {
    match value {
        1 => "QSV",
        2 => "NVENC",
        3 => "VAAPI",
        4 => "VideoToolbox",
        5 => "AMF",
        6 => "V4L2M2M",
        7 => "RKMPP",
        _ => return format!("Nieznany ({value})"),
    }
    .to_owned()
}

fn ffmpeg_profile_video_format_label(format: i32) -> String {
    match format {
        0 => "Brak",
        1 => "H264",
        2 => "H265 (HEVC)",
        3 => "MPEG-2",
        4 => "AV1",
        99 => text(TextKey::Copy),
        _ => return format!("Nieznany ({format})"),
    }
    .to_owned()
}

fn ffmpeg_profile_audio_format_label(format: i32) -> String {
    match format {
        0 => "Brak",
        1 => "AAC",
        2 => "AC3",
        3 => "AAC (LATM)",
        99 => text(TextKey::Copy),
        _ => return format!("Nieznany ({format})"),
    }
    .to_owned()
}

fn ffmpeg_profile_error_message(error: &str) -> String {
    let trimmed = error.trim();
    if trimmed.starts_with("An FFmpeg profile named \"") && trimmed.ends_with("\" already exists.")
    {
        if let Some(name) = trimmed
            .strip_prefix("An FFmpeg profile named \"")
            .and_then(|value| value.strip_suffix("\" already exists."))
        {
            return format!("Profil FFmpeg o nazwie \"{name}\" już istnieje.");
        }
    }

    match trimmed {
        "An FFmpeg profile with this name already exists." => "Profil FFmpeg o tej nazwie już istnieje.".to_owned(),
        "The FFmpeg profile settings are invalid. Review the selected options." => "Ustawienia profilu FFmpeg są nieprawidłowe. Sprawdź wybrane opcje.".to_owned(),
        "The FFmpeg profile could not be saved. Check the application log." => "Nie udało się zapisać profilu FFmpeg. Sprawdź dziennik aplikacji.".to_owned(),

        "Profile name is required." => "Nazwa profilu jest wymagana.".to_owned(),
        "Profile name must be 50 characters or fewer." => {
            "Nazwa profilu może mieć maksymalnie 50 znaków.".to_owned()
        }
        "Thread count must be 0 or greater." => {
            "Liczba wątków musi wynosić 0 lub więcej.".to_owned()
        }
        "QSV supports formats (h264, hevc, mpeg2video)" => {
            "QSV obsługuje formaty (h264, hevc, mpeg2video).".to_owned()
        }
        "NVENC supports formats (h264, hevc, av1)" => {
            "NVENC obsługuje formaty (h264, hevc, av1).".to_owned()
        }
        "VAAPI supports formats (h264, hevc, av1, mpeg2video)" => {
            "VAAPI obsługuje formaty (h264, hevc, av1, mpeg2video).".to_owned()
        }
        "VideoToolbox supports formats (h264, hevc)" => {
            "VideoToolbox obsługuje formaty (h264, hevc).".to_owned()
        }
        "Amf supports formats (h264, hevc)" => "Amf obsługuje formaty (h264, hevc).".to_owned(),
        "V4L2 M2M supports formats (h264, hevc)" => {
            "V4L2 M2M obsługuje formaty (h264, hevc).".to_owned()
        }
        "Rkmpp supports formats (h264, hevc)" => "Rkmpp obsługuje formaty (h264, hevc).".to_owned(),
        "Vulkan supports formats (h264, hevc)" => "Vulkan obsługuje formaty (h264, hevc).".to_owned(),
        "HDR10 output requires hevc or av1; h264 and mpeg2video cannot carry HDR10 static metadata" => {
            "Wyjście HDR10 wymaga hevc lub av1; h264 i mpeg2video nie mogą przenosić statycznych metadanych HDR10.".to_owned()
        }
        "HDR10 output requires 10-bit; 8-bit cannot represent a PQ signal without banding" => {
            "Wyjście HDR10 wymaga 10 bitów; 8 bitów nie odwzoruje sygnału PQ bez pasmowania.".to_owned()
        }
        "Mastering display must look like G(8500,39850)B(6550,2300)R(35400,14600)WP(15635,16450)L(10000000,1), with chromaticities up to 50000 and max luminance above min" => {
            "Monitor masteringowy musi mieć postać G(8500,39850)B(6550,2300)R(35400,14600)WP(15635,16450)L(10000000,1), z chromatycznością do 50000 i luminancją maksymalną większą od minimalnej.".to_owned()
        }
        "MaxCLL and MaxFALL must both be set (or both left empty), at most 65535, with MaxFALL no greater than MaxCLL" => {
            "MaxCLL i MaxFALL muszą być ustawione oba (albo oba puste), maksymalnie 65535, przy czym MaxFALL nie może przekraczać MaxCLL.".to_owned()
        }
        "Mpeg2Video does not support 10-bit content" => {
            "Mpeg2Video nie obsługuje treści 10-bitowych.".to_owned()
        }
        "VideoProfile must be high10 with 10-bit h264" => {
            "Profil wideo musi być high10 dla 10-bitowego h264.".to_owned()
        }
        "VideoProfile must be high444p with NVIDIA 10-bit h264" => {
            "Profil wideo musi być high444p dla 10-bitowego h264 z NVIDIA.".to_owned()
        }
        "VideoProfile cannot be high10 with 8-bit h264" => {
            "Profil wideo nie może być high10 dla 8-bitowego h264.".to_owned()
        }
        "Source profile not found." => "Nie znaleziono profilu źródłowego.".to_owned(),
        "No FFmpeg resolutions are available; database bootstrap is incomplete" => {
            "Brak dostępnych rozdzielczości FFmpeg; bootstrap bazy danych jest niekompletny"
                .to_owned()
        }
        _ => error.to_owned(),
    }
}

fn settings_error_message(error: &str) -> String {
    let trimmed = error.trim();
    let trimmed = trimmed
        .strip_prefix("update Windows startup registration is unavailable: ")
        .unwrap_or(trimmed);

    if let Some((current, limit)) = xmltv_days_error_parts(trimmed) {
        return format!(
            "Liczba dni XMLTV do zbudowania ({current}) nie może być większa niż liczba dni playoutu do zbudowania ({limit})"
        );
    }
    if let Some(name) = trimmed.strip_suffix(" path does not exist") {
        return format!("Ścieżka {name} nie istnieje");
    }
    if let Some(name) = trimmed
        .strip_prefix("Unable to verify ")
        .and_then(|value| value.strip_suffix(" version"))
    {
        return format!("Nie można zweryfikować wersji {name}");
    }
    if let Some(value) = trimmed.strip_prefix("Invalid option: ") {
        return format!("Nieprawidłowa opcja: {value}");
    }
    if trimmed.starts_with("Resolution ") && trimmed.ends_with(" does not exist.") {
        return "Rozdzielczość nie istnieje.".to_owned();
    }

    match trimmed {
        "Windows startup registration is not supported on this platform" => {
            "Rejestracja uruchamiania z systemem Windows nie jest obsługiwana na tej platformie."
                .to_owned()
        }
        "ErsatzRS.exe was not found next to ersatzrs-web.exe" => {
            "Nie znaleziono ErsatzRS.exe obok ersatzrs-web.exe.".to_owned()
        }
        "Unable to update Windows startup registration" => {
            "Nie można zaktualizować rejestracji uruchamiania z systemem Windows.".to_owned()
        }
        "Tuner count must be greater than zero" => "Liczba tunerów musi być większa od zera.".to_owned(),
        "Library refresh interval must be 0 (do not refresh) or greater than zero" => {
            "Interwał odświeżania biblioteki musi wynosić 0 (bez odświeżania) albo więcej niż zero.".to_owned()
        }
        "Library refresh interval must be less than 1,000,000. Use 0 to disable automatic refresh" => {
            "Interwał odświeżania biblioteki musi być mniejszy niż 1 000 000. Użyj 0, aby wyłączyć automatyczne odświeżanie.".to_owned()
        }
        "Playout days to build must be greater than zero" => "Liczba dni playoutu do zbudowania musi być większa od zera.".to_owned(),
        "Scripted schedule timeout seconds must be at least 10" => {
            "Limit czasu harmonogramu skryptowego musi wynosić co najmniej 10 sekund.".to_owned()
        }
        "XMLTV days to build must be greater than zero" => "Liczba dni XMLTV do zbudowania musi być większa od zera.".to_owned(),
        "Resolution width or height is invalid" => "Szerokość lub wysokość rozdzielczości jest nieprawidłowa.".to_owned(),
        "Resolution width and height must be unique" => "Szerokość i wysokość rozdzielczości muszą być unikalne.".to_owned(),
        "HLS Segmenter idle timeout must be greater than or equal to 30" => {
            "Limit bezczynności segmentera HLS musi być większy lub równy 30.".to_owned()
        }
        "Work-Ahead HLS Segmenter limit must be greater than or equal to 0" => {
            "Limit wyprzedzającego segmentera HLS musi być większy lub równy 0.".to_owned()
        }
        "Active HLS transcode limit must be greater than or equal to 1" => {
            "Limit aktywnych transkodowań HLS musi być większy lub równy 1.".to_owned()
        }
        "HLS Segmenter initial segment count must be greater than or equal to 1" => {
            "Początkowa liczba segmentów segmentera HLS musi być większa lub równa 1.".to_owned()
        }
        _ => error.to_owned(),
    }
}

fn media_action_error_message(error: &str) -> String {
    match error.trim() {
        "Collection name is required" => "Nazwa kolekcji jest wymagana.".to_owned(),
        "Collection name must be 50 characters or less" => {
            "Nazwa kolekcji może mieć najwyżej 50 znaków.".to_owned()
        }
        "Collection name must be unique" => "Nazwa kolekcji musi być unikatowa.".to_owned(),
        "Media item does not exist" => "Element multimedialny nie istnieje.".to_owned(),
        "Collection does not exist" | "Collection does not exist." => {
            "Kolekcja nie istnieje.".to_owned()
        }
        "Playlist does not exist" | "Playlist does not exist." => {
            "Playlista nie istnieje.".to_owned()
        }
        "Unable to locate media item" => "Nie można znaleźć elementu multimedialnego.".to_owned(),
        "Media action failed" => "Akcja multimediów nie powiodła się.".to_owned(),
        _ => error.to_owned(),
    }
}

fn filler_error_message(error: &str) -> String {
    let trimmed = error.trim();
    if trimmed.starts_with("FillerPreset ") && trimmed.ends_with(" does not exist.") {
        return "Preset wypełniacza nie istnieje.".to_owned();
    }

    match trimmed {
        "Filler preset does not exist" => "Preset wypełniacza nie istnieje.".to_owned(),
        "Filler preset name must be unique" => {
            "Nazwa presetu wypełniacza musi być unikatowa.".to_owned()
        }
        "Name must not be empty" => "Nazwa nie może być pusta.".to_owned(),
        "Name must be 50 characters or fewer" => {
            "Nazwa może mieć najwyżej 50 znaków.".to_owned()
        }
        "Filler kind must not be None" => "Rodzaj wypełniacza nie może być pusty.".to_owned(),
        "Filler mode must not be None" => "Tryb wypełniacza nie może być pusty.".to_owned(),
        "Count must be greater than or equal to 0" => {
            "Liczba musi być większa lub równa 0.".to_owned()
        }
        "Duration must not be empty" => "Czas trwania nie może być pusty.".to_owned(),
        "Pad To Nearest Minute must not be empty" => {
            "Dopełnienie do najbliższej minuty nie może być puste.".to_owned()
        }
        "Use Chapters As Media Items must not be enabled for fallback filler" => {
            "Używanie rozdziałów jako elementów multimedialnych nie może być włączone dla wypełniacza awaryjnego.".to_owned()
        }
        "Collection must not be empty" => "Kolekcja nie może być pusta.".to_owned(),
        "Multi Collection must not be empty" => "Multi-kolekcja nie może być pusta.".to_owned(),
        "Smart Collection must not be empty" => {
            "Kolekcja inteligentna nie może być pusta.".to_owned()
        }
        "Media item must not be empty" => {
            "Element multimedialny nie może być pusty.".to_owned()
        }
        _ => error.to_owned(),
    }
}

fn media_browser_error_message(error: &str) -> String {
    let trimmed = error.trim();
    if trimmed.ends_with("Collection does not contain the selected item.") {
        return "Kolekcja nie zawiera wybranego elementu.".to_owned();
    }
    if trimmed.contains("collection with id ") && trimmed.ends_with(" not found") {
        return "Kolekcja nie istnieje.".to_owned();
    }
    if trimmed == "Pinned stream selection is invalid or no longer available." {
        return "Przypięty wybór strumienia jest nieprawidłowy lub niedostępny.".to_owned();
    }
    if trimmed == "Movie was not found." {
        return "Nie znaleziono filmu.".to_owned();
    }
    if trimmed.starts_with("Collection ") && trimmed.ends_with(" is already present.") {
        return "Kolekcja jest już obecna.".to_owned();
    }
    if trimmed.starts_with("Collection ") && trimmed.ends_with(" does not exist.") {
        return "Kolekcja nie istnieje.".to_owned();
    }
    if trimmed.starts_with("Smart collection ") && trimmed.ends_with(" is already present.") {
        return "Kolekcja inteligentna jest już obecna.".to_owned();
    }
    if trimmed.starts_with("Smart collection ") && trimmed.ends_with(" does not exist.") {
        return "Kolekcja inteligentna nie istnieje.".to_owned();
    }
    if trimmed.starts_with("MultiCollection ") && trimmed.ends_with(" does not exist.") {
        return "Multi-kolekcja nie istnieje.".to_owned();
    }
    if trimmed.starts_with("Rerun collection ") && trimmed.ends_with(" does not exist.") {
        return "Kolekcja powtórek nie istnieje.".to_owned();
    }
    if trimmed.starts_with("Referenced item ") && trimmed.ends_with(" does not exist.") {
        return "Element referencyjny nie istnieje.".to_owned();
    }
    if trimmed.starts_with("PlaylistGroup ") && trimmed.ends_with(" does not exist.") {
        return "Grupa playlist nie istnieje.".to_owned();
    }
    if trimmed.starts_with("Playlist ") && trimmed.ends_with(" does not exist.") {
        return "Playlista nie istnieje.".to_owned();
    }
    if trimmed.starts_with("Playlist name \"") && trimmed.ends_with("\" is invalid") {
        return "Nazwa playlisty jest nieprawidłowa.".to_owned();
    }
    if let Some(error) = trimmed.strip_prefix("Playlist preview failed: ") {
        return format!("Podgląd playlisty nie powiódł się: {error}");
    }
    if trimmed.starts_with("Media item ") && trimmed.ends_with(" does not exist.") {
        return "Element multimedialny nie istnieje.".to_owned();
    }

    match trimmed {
        "Collection name is required" => "Nazwa kolekcji jest wymagana.".to_owned(),
        "Collection name must be 50 characters or less" => {
            "Nazwa kolekcji może mieć najwyżej 50 znaków.".to_owned()
        }
        "Collection name must be unique" => "Nazwa kolekcji musi być unikatowa.".to_owned(),
        "Collection does not exist." => "Kolekcja nie istnieje.".to_owned(),
        "Smart collection name is required" => {
            "Nazwa kolekcji inteligentnej jest wymagana.".to_owned()
        }
        "Smart collection query is required" => {
            "Zapytanie kolekcji inteligentnej jest wymagane.".to_owned()
        }
        "SmartCollection name must be unique" => {
            "Nazwa kolekcji inteligentnej musi być unikatowa.".to_owned()
        }
        "MultiCollection does not exist." => "Multi-kolekcja nie istnieje.".to_owned(),
        "Multi-collection name is required!" => "Nazwa multi-kolekcji jest wymagana.".to_owned(),
        "Multi-collection name cannot be longer than 50 characters." => {
            "Nazwa multi-kolekcji może mieć najwyżej 50 znaków.".to_owned()
        }
        "MultiCollection name must be unique" => {
            "Nazwa multi-kolekcji musi być unikatowa.".to_owned()
        }
        "Each multi-collection item must reference exactly one collection." => {
            "Każdy element multi-kolekcji musi wskazywać dokładnie jedną kolekcję.".to_owned()
        }
        "Rerun collection does not exist." => "Kolekcja powtórek nie istnieje.".to_owned(),
        "[Name] is an empty string" | "[Name] must not be empty." => {
            "Nazwa nie może być pusta.".to_owned()
        }
        "[Name] must not be longer than 50" | "[Name] must not be longer than 50." => {
            "Nazwa może mieć najwyżej 50 znaków.".to_owned()
        }
        "Rerun collection name must be unique" => {
            "Nazwa kolekcji powtórek musi być unikatowa.".to_owned()
        }
        "Unsupported collection type." => "Nieobsługiwany typ kolekcji.".to_owned(),
        "[ProgramScheduleId] does not exist." => "Harmonogram nie istnieje.".to_owned(),
        "[MediaItem] does not exist." => "Element multimedialny nie istnieje.".to_owned(),
        "[PlaylistGroupId] does not exist." => "Grupa playlist nie istnieje.".to_owned(),
        "Cannot delete system playlist group" => {
            "Nie można usunąć systemowej grupy playlist.".to_owned()
        }
        "Cannot delete system (generated) playlist" => {
            "Nie można usunąć systemowej playlisty.".to_owned()
        }
        "[PlaylistId] does not exist." => "Playlista nie istnieje.".to_owned(),
        "Cannot save system (generated) playlist" => {
            "Nie można zapisać systemowej playlisty.".to_owned()
        }
        "Playlist playout preview has no items" => {
            "Podgląd emisji playlisty nie ma elementów.".to_owned()
        }
        "Playlist name is required" => "Nazwa playlisty jest wymagana.".to_owned(),
        "[Collection] is required for collection type 'Collection'" => {
            "Kolekcja jest wymagana.".to_owned()
        }
        "[MultiCollection] is required for collection type 'MultiCollection'" => {
            "Multi-kolekcja jest wymagana.".to_owned()
        }
        "[SmartCollection] is required for collection type 'SmartCollection'" => {
            "Kolekcja inteligentna jest wymagana.".to_owned()
        }
        "[CollectionType] is invalid" => "Typ kolekcji jest nieprawidłowy.".to_owned(),
        _ => error.to_owned(),
    }
}

fn media_source_error_message(error: &str) -> String {
    let trimmed = error.trim();
    if let Some(error) = trimmed.strip_prefix("Could not reach Jellyfin: ") {
        return format!("Nie można połączyć się z Jellyfin: {error}");
    }

    match trimmed {
        "Address is required." => "Adres jest wymagany.".to_owned(),
        "API key is required." => "Klucz API jest wymagany.".to_owned(),
        "'Address' must be a valid URL" => "Adres musi być prawidłowym adresem URL.".to_owned(),
        _ => error.to_owned(),
    }
}

fn addon_operation_error_message(code: &str, detail: &str) -> String {
    let summary = match code {
        "missing-setting" => "Skonfiguruj wymagane ustawienie dodatku.",
        "missing-secret" => "Skonfiguruj wymagane odwołanie do sekretu w ustawieniach dodatku.",
        "provider-unreachable" => "Dodatek nie mógł połączyć się z dostawcą.",
        "provider-rejected" => "Dostawca odrzucił żądanie dodatku.",
        "provider-rate-limited" => "Dostawca tymczasowo ograniczył dodatek.",
        "not-found" => "Nie znaleziono żądanego elementu dodatku.",
        "unsupported-url" => "Dodatek nie obsługuje tego adresu URL.",
        _ => "Dodatek zgłosił błąd.",
    };
    if detail.trim().is_empty() {
        summary.to_owned()
    } else {
        format!("{summary} {detail}")
    }
}

fn addon_media_list_error_message(error: &str) -> String {
    let trimmed = error.trim();
    let normalized = trimmed.strip_prefix("conflict: ").unwrap_or(trimmed);
    if let Some(error) = normalized.strip_prefix("failed to decode media-list add-on output: ") {
        return format!("Add-on zwrócił nieprawidłowe dane listy: {error}");
    }
    if normalized.starts_with("add-on media list with id ") && normalized.ends_with(" not found") {
        return "Lista add-on nie istnieje.".to_owned();
    }

    if let Some(folder) =
        normalized.strip_prefix("another list of this add-on already uses the folder ")
    {
        return format!("Inna lista tego dodatku już używa folderu \"{folder}\".");
    }
    if let Some(folder) = normalized.strip_suffix(" is not usable as a folder name") {
        return format!("\"{folder}\" nie nadaje się na nazwę folderu.");
    }

    match normalized {
        "Invalid add-on list url" => "Nieprawidłowy URL listy add-on.".to_owned(),
        "add-on API client is not configured for this operation" => {
            "Klient API add-on nie jest skonfigurowany dla tej operacji.".to_owned()
        }
        _ => error.to_owned(),
    }
}

fn upload_error_message(error: &str) -> String {
    let trimmed = error.trim();
    if let Some(error) = trimmed.strip_prefix("Cannot create upload directory: ") {
        return format!("Nie można utworzyć katalogu przesyłania: {error}");
    }
    if let Some(error) = trimmed.strip_prefix("Write failed: ") {
        return format!("Zapisywanie nie powiodło się: {error}");
    }
    if let Some(error) = trimmed.strip_prefix("Read field: ") {
        return format!("Odczyt pola nie powiódł się: {error}");
    }

    match trimmed {
        "Upload exceeds maximum allowed size" => {
            "Przesłany plik przekracza maksymalny dozwolony rozmiar.".to_owned()
        }
        "No file field" => "Nie znaleziono pola pliku.".to_owned(),
        _ => error.to_owned(),
    }
}

fn xmltv_days_error_parts(error: &str) -> Option<(&str, &str)> {
    let rest = error.strip_prefix("XMLTV days to build (")?;
    let (current, rest) = rest.split_once(") cannot be greater than Playout days to build (")?;
    let limit = rest.strip_suffix(')')?;
    Some((current, limit))
}

pub fn text(key: TextKey) -> &'static str {
    match key {
        TextKey::ShowExplanation => "Pokaż wyjaśnienie",
        TextKey::HideExplanation => "Ukryj wyjaśnienie",
        TextKey::Center => "Środek",
        TextKey::FilePath => "Ścieżka pliku",
        TextKey::Format => "Format",
        TextKey::GraphicsAuthoringInvalid => "Sprawdź rodzaj, nazwę, geometrię, czasy i wartości YAML.",
        TextKey::GraphicsAuthoringPreviewFailed => "Renderowanie natywne nie powiodło się lub przekroczyło limit czasu. Sprawdź silnik i pliki.",
        TextKey::GraphicsBaseStyle => "Styl bazowy",
        TextKey::GraphicsDisappear => "Zniknij",
        TextKey::GraphicsEndBehavior => "Zachowanie na końcu",
        TextKey::GraphicsEpgEntries => "Pozycje przewodnika",
        TextKey::GraphicsExport => "Eksportuj YAML",
        TextKey::GraphicsFixedSize => "Stały rozmiar",
        TextKey::GraphicsFontDirectory => "Katalog czcionek",
        TextKey::GraphicsFontFamily => "Rodzina czcionki",
        TextKey::GraphicsFontSize => "Rozmiar czcionki (piksele)",
        TextKey::GraphicsGeometry => "Położenie i warstwy",
        TextKey::GraphicsHold => "Zatrzymaj",
        TextKey::GraphicsHoldSeconds => "Zatrzymanie (sekundy)",
        TextKey::GraphicsLineHeight => "Wysokość wiersza (piksele)",
        TextKey::GraphicsLoop => "Powtarzaj",
        TextKey::GraphicsLuaCommand => "Kod Lua lub plik skryptu",
        TextKey::GraphicsMissingFont => "Wybrany plik czcionki nie istnieje lub jest pusty.",
        TextKey::GraphicsMissingMedia => "Wybrany plik obrazu, wideo lub napisów nie istnieje lub jest pusty.",
        TextKey::GraphicsMissingVariable => "Brakuje zmiennej. Wybierz kanał/czas lub podaj jawne wartości podglądu.",
        TextKey::GraphicsPixelX => "X (piksele)",
        TextKey::GraphicsPixelY => "Y (piksele)",
        TextKey::GraphicsPreviewVariables => "Zmienne podglądu (obiekt JSON)",
        TextKey::GraphicsRealPreview => "Rzeczywisty podgląd grafiki",
        TextKey::GraphicsScaleWidth => "Szerokość skalowania (%)",
        TextKey::GraphicsScriptArgs => "Argumenty skryptu (jeden na wiersz)",
        TextKey::GraphicsSourceContent => "Umieść w treści źródłowej",
        TextKey::GraphicsStartSeconds => "Początek (sekundy)",
        TextKey::GraphicsTextAlign => "Wyrównanie tekstu",
        TextKey::GraphicsTextColor => "Kolor tekstu",
        TextKey::GraphicsTextFit => "Dopasowanie tekstu",
        TextKey::GraphicsTextWidth => "Szerokość tekstu (%)",
        TextKey::GraphicsWrap => "Zawijanie",
        TextKey::GraphicsYaml => "YAML grafiki",
        TextKey::Left => "Lewo",
        TextKey::None => "Brak",
        TextKey::PixelFormat => "Format pikseli",
        TextKey::ProgrammeSeekSeconds => "Pozycja od początku programu (sekundy)",
        TextKey::Right => "Prawo",
        TextKey::GraphicsDrawvgTypography => "Drawvg używa wbudowanych znaków bitmapowych. Pliki, rodziny i katalogi czcionek nie są używane. Szerokość, zawijanie i skalowanie wykorzystują te metryki bitmapowe.",
        TextKey::GraphicsDrawtextTypography => "Drawtext używa wybranej prawdziwej czcionki o stałym rozmiarze. Szerokość, zawijanie i skala nie ograniczają tekstu; dodaj jawne podziały wierszy. Sprawdź długie tytuły i znaki spoza ASCII w renderowanym podglądzie. Plik czcionki ma pierwszeństwo przed rodziną. Wyszukiwanie rodziny może zastąpić czcionkę systemową; użyj pliku, aby wybrać dokładną czcionkę. Bez wyboru używana jest dołączona Roboto.",
        TextKey::GraphicsJpegXlHelp => "Kompaktowy animowany JPEG XL jest wykrywany automatycznie. Image powtarza od fazy programu; Motion używa początku i zachowania końcowego. Natywne dekodowanie zachowuje przezroczystość i przewija przez zdekodowane klatki.",
        TextKey::GraphicsGeometryHelp => "Image, Text i Motion używają dokładnych pikseli wyjściowych, gdy ustawiono X i Y; zastępują one kotwicę, marginesy i odstępy wokół treści źródłowej. Skala i krycie zależą od możliwości natywnego renderera. Położenie Subtitle i Script pochodzi z ASS lub Lua; wspólne wartości są zachowywane, ale nie stosowane.",
        TextKey::GraphicsLuaHelp => "Lua działa w natywnym silniku grafiki i zwraca skrypt VGS. Nie uruchamia zewnętrznych poleceń. Początek i czas trwania sterują widocznością. Format i format pikseli są zachowywane dla zgodności YAML, ale nie zmieniają wyjścia VGS.",
        TextKey::GraphicsRealPreviewHelp => "Renderuj niezapisaną definicję na przezroczystym płótnie natywnym silnikiem. Kanał i czas wybierają prawdziwy kontekst; pozycja przesuwa ten moment. Podgląd nie zapisuje danych ani nie zmienia emisji.",
        TextKey::GraphicsYamlHelp => "Import sprawdza i zapisuje wybrany rodzaj, zastępując tę definicję przy edycji. Eksport zawiera niezapisane pola. Nieznane pola YAML są odrzucane.",

        TextKey::ExternalJsonPlayoutState => "Stan ramówki External JSON",
        TextKey::ExternalJsonDirectHelp => "Plik źródłowy jest odczytywany bezpośrednio. Aby włączyć kontrolowane aktualizacje, wybierz {refresh} lub {reset} i jednorazowo wyłącz zachowanie programu. Może to przerwać odtwarzanie.",
        TextKey::ExternalJsonAcceptedHelp => "{continue} tylko dopisuje programy. {refresh} i {reset} przyjmują przyszłe programy bez zmiany zewnętrznych godzin. {reset} nie może zresetować kolejności ustalonej przez zewnętrznego autora.",
        TextKey::ExternalJsonSourceHelp => "Po włączeniu kontrolowanych aktualizacji zmiana tej ścieżki zachowuje przyjętą ramówkę. Użyj {refresh} lub {reset}, aby przyjąć nowy plik.",
        TextKey::ExternalJsonInvalidHelp => "Przyjęta ramówka jest nieprawidłowa lub nieobsługiwana. Sprawdź plik źródłowy, a następnie zastąp ją przez {refresh} lub {reset} z wyłączonym zachowaniem programu.",
        TextKey::ExternalJsonSourceChangedHelp => "Ścieżka źródłowa została zmieniona. Przyjęta ramówka pozostaje; użyj {refresh} lub {reset}, aby przyjąć nowy plik.",
        TextKey::ExternalJsonNextHelp => "Aktualizacje External JSON wymagają natywnego odtwarzania na tym kanale i jego kanałach lustrzanych. Next nie odczytuje zewnętrznych ramówek.",
        TextKey::ExternalJsonExpiredHelp => "Przyjęta ramówka nie zawiera przyszłych programów. Sprawdź i rozszerz plik źródłowy, a następnie zaktualizuj ramówkę.",
        TextKey::ExternalJsonBuildFailedHelp => "Nie udało się przyjąć zewnętrznej ramówki. Sprawdź plik źródłowy, granice programów i wybraną akcję. Ostatnia przyjęta ramówka nadal jest używana.",
        TextKey::ExternalJsonDirect => "Bezpośrednie aktualizacje z pliku",
        TextKey::ExternalJsonControlled => "Kontrolowane aktualizacje",
        TextKey::AcceptedRevision => "Przyjęta wersja",
        TextKey::BlockPlayoutEmpty => "Nie zaplanowano programów. Sprawdź szablony bloków, kalendarz i kolekcje źródłowe, a następnie ponownie utwórz ramówkę.",
        TextKey::PlayoutContinuityUnavailable => "Brak punktu wznowienia programu lub jest on niezgodny. Użyj Reset, aby utworzyć zgodny stan; Refresh zachowa do tego czasu istniejący harmonogram.",
        TextKey::BlockPlayoutState => "Stan emisji blokowej",
        TextKey::YamlPlayoutState => "Stan emisji YAML",
        TextKey::ScriptedPlayoutState => "Stan emisji sterowanej skryptem",
        TextKey::ScriptedTeletextOverrideUnavailable => "Kanał {channel}: aktywny wybór teletekstu jest niedostępny. Opublikowany plan emisji zostaje zachowany.",
        TextKey::ScriptedTeletextGenerationUnavailable => "Kanał {channel}: strony aktywnego profilu teletekstu nie są gotowe. Opublikowany plan emisji zostaje zachowany.",
        TextKey::ScriptedTimelineRejected => "Odrzucono oś czasu. Opublikowane programy pozostają bez zmian. Popraw skrypt i spróbuj ponownie.",
        TextKey::ItemDetailsNotRequested => "Nie pobrano szczegółów",
        TextKey::ItemDetailsFailed => "Pobieranie szczegółów nie powiodło się",
        TextKey::ItemDetailsRetry => "Szczegóły oczekują na ponowną próbę",
        TextKey::ItemProviderPlayback => "Odtwarzanie według dostawcy",
        TextKey::ItemPosition => "Pozycja",
        TextKey::ItemPrevious => "Poprzedni",
        TextKey::ItemNext => "Następny",
        TextKey::ItemBack => "Powrót do elementów",
        TextKey::ItemTools => "Narzędzia elementu",
        TextKey::ItemEpisodePosition => "Pozycja odcinka",
        TextKey::ItemNumbered => "Sezon i odcinek",
        TextKey::ItemUnnumberedHelp => "Po zapisaniu ten element nie będzie miał numeru sezonu ani odcinka.",
        TextKey::ItemNumberingHelp => "Numerowany element wymaga obu wartości. Sezon 0 oznacza odcinki specjalne.",
        TextKey::ItemMetadata => "Opis, gatunki i tagi",
        TextKey::ItemMetadataHelp => "Dodatkowe tytuły, języki i twórcy",
        TextKey::ItemSaveHelp => "Zapisz zmiany, aby zastosować je automatycznie.",
        TextKey::ItemEditNumbering => "Edytuj numerację na liście",
        TextKey::ItemReplacementHelp => "Wybranie lub usunięcie zamiennika zmienia ten szkic. Użyj Zapisz element, aby zachować zmianę.",
        TextKey::ItemReplacementPending => "Zmiana zamiennika nie została zapisana.",
        TextKey::ItemSearchReplacement => "Szukaj lokalnych mediów",
        TextKey::ItemRemoveReplacement => "Usuń zamiennik",
        TextKey::ItemInformation => "Informacje i pochodzenie mediów",
        TextKey::ItemInformationHelp => "Dźwięk, napisy, szczegóły strumienia i opcje dostawcy",
        TextKey::ItemSavedToolsHelp => "Te działania używają zapisanego elementu. Niezapisane zmiany nie są uwzględniane.",
        TextKey::ItemViewMedia => "Wyświetl szczegóły mediów",
        TextKey::ItemSavedValue => "Zapisana wartość",
        TextKey::AddonWorkspaceSelectFirst => "Najpierw zaznacz elementy do edycji.",
        TextKey::AddonsNoneInstalled => "Nie zainstalowano jeszcze żadnych dodatków.",
        TextKey::AddonsNoneAvailable => "Twoje źródła nie oferują jeszcze dodatków.",
        TextKey::AddonsSetupHelp => "Otwórz Źródła, aby dodać repozytorium lub zainstalować z pliku.",
        TextKey::AddonConfigurationSavedRecheck => "Zapisano. Dodatek jest wyłączony do czasu ponownego sprawdzenia i włączenia.",
        TextKey::AddonCheckRequired => "Konfiguracja zmieniona. Sprawdź dodatek ponownie przed jego włączeniem.",
        TextKey::AddonCheckPending => "Sprawdzanie dodatku…",
        TextKey::AddonWorkspaceIncludeSelected => "Uwzględnij zaznaczone elementy",
        TextKey::AddonWorkspaceExcludeSelected => "Wyklucz zaznaczone elementy",
        TextKey::AddonWorkspaceInclusionHelp => "Zapisz zmiany wyboru, aby zastosować je automatycznie.",
        TextKey::AddonWorkspacePublicationFailed => "Publikacja nie powiodła się",
        TextKey::AddonWorkspacePublicationRestoredHelp => "Przywrócono poprzednią wersję. Zapisane zmiany są zachowane i ponawiane automatycznie. Błędy techniczne są widoczne w Aktywności.",

        TextKey::AddonWorkspaceParentMetadataPreserved => "Przetwarzanie zatrzymano, aby zachować zmienione lub nieprawidłowe nadrzędne metadane NFO. Popraw plik przed ponowieniem.",

        TextKey::AddonWorkspaceImporting => "Importowanie listy…",
        TextKey::AddonWorkspaceImportingHelp => "Lista otworzy się automatycznie po zakończeniu wyszukiwania. Bez JavaScript użyj Odśwież.",
        TextKey::AddonWorkspaceImportSteps => "Zaimportuj listę. Metadane i wymagane multimedia są przetwarzane i publikowane automatycznie.",
        TextKey::AddonWorkspaceChooseProvider => "Wybierz dodatek poniżej, jeśli żaden nie zostanie wykryty dla tego adresu URL.",
        TextKey::AddonWorkspaceExcluded => "Wykluczony z publikacji",
        TextKey::AddonWorkspaceSort => "Kolejność sortowania",
        TextKey::AddonWorkspaceAscending => "Rosnąco",
        TextKey::AddonWorkspaceDescending => "Malejąco",
        TextKey::AddonWorkspaceItemDate => "Data",
        TextKey::AddonWorkspaceSelectVisible => "Zaznacz widoczne pozycje",
        TextKey::AddonWorkspaceDeselectVisible => "Odznacz widoczne pozycje",
        TextKey::ItemFromList => "Z listy",
        TextKey::ItemUseListSetting => "Użyj ustawienia listy",
        TextKey::ItemOverride => "Wartość elementu",
        TextKey::ItemPackageDefault => "Wartość pakietu; jeszcze nieaktywna",
        TextKey::ItemPreviewOptions => "Podgląd zmian opcji",
        TextKey::ItemAccessActive => "Sprawdzanie dostępu jest już w toku.",
        TextKey::OpenItemInNewTab => "Otwórz w nowej karcie",
        TextKey::BulkItemsToChange => "Elementy do zmiany",
        TextKey::BulkScopeHelp => "Numerowanie, wykrywanie sezonów i zmiany typu multimediów dotyczą tych elementów. Filtr długości dotyczy numerowania i wykrywania sezonów.",
        TextKey::BulkDetectSeasons => "Wykryj sezony",
        TextKey::BulkFirstSeason => "Pierwszy sezon",
        TextKey::BulkReviewChanges => "Sprawdź zmiany",
        TextKey::BulkPreviewSaves => "Zastosowanie zapisuje te wartości; zapisane zmiany są publikowane automatycznie.",
        TextKey::BulkPreviewNothing => "Ta propozycja niczego nie zmienia.",
        TextKey::BulkApplyNumbering => "Zastosuj numerację",
        TextKey::BulkApplyChanges => "Zastosuj zmiany",
        TextKey::BulkCancelPreview => "Anuluj podgląd",
        TextKey::ActiveFilter => "Aktywny filtr",
        TextKey::AddonWorkspaceLengthFilter => "Filtruj według długości",
        TextKey::AddonWorkspaceMinimumLength => "Minimalna długość",
        TextKey::AddonWorkspaceMaximumLength => "Maksymalna długość",
        TextKey::AddonWorkspaceUnknownLength => "Uwzględnij nieznaną długość",
        TextKey::AddonWorkspaceLengthHelp => "Minuty:sekundy. Pozostaw puste, aby nie ustawiać limitu.",
        TextKey::AddonWorkspaceReviewLatest => "Sprawdź najnowszą zapisaną wersję",
        TextKey::AddonWorkspaceReviewRetained => "Wprowadzone dane zostały zachowane. Przed zapisem porównaj je z najnowszymi wartościami. Pozostałe otwarte zadania sprawdź osobno.",
        TextKey::AddonWorkspaceStreamHelp => "Odtwarzaj bezpośrednio ze źródła.",
        TextKey::AddonWorkspaceDownloadHelp => "Przygotuj każdy film przed odtworzeniem.",
        TextKey::AddonWorkspaceNoOptions => "Ten dodatek nie udostępnia ustawień dostępu ani segmentów.",
        TextKey::AddonWorkspaceNewHelp => "Pobieraj nowo zaimportowane filmy; istniejące odtwarzaj strumieniowo.",
        TextKey::AddonWorkspaceSizeLimit => "Ten formularz jest zbyt duży. Wróć do wprowadzonych danych i zapisz mniejsze zadanie.",
        TextKey::AddonWorkspaceItems => "Elementy",
        TextKey::AddonWorkspaceSettings => "Ustawienia listy",
        TextKey::AddonWorkspacePlayback => "Odtwarzanie i dostęp",
        TextKey::AddonWorkspaceActivity => "Aktywność i odzyskiwanie",
        TextKey::AddonWorkspaceSections => "Sekcje listy",
        TextKey::AddonWorkspaceSaveSettings => "Zapisz ustawienia",
        TextKey::AddonWorkspaceSaveItem => "Zapisz element",
        TextKey::AddonWorkspaceSaveNumbering => "Zapisz numerację",
        TextKey::AddonWorkspacePublish => "Opublikuj zapisane zmiany",
        TextKey::AddonWorkspacePublished => "Opublikowana lista jest aktualna",
        TextKey::AddonWorkspacePending => "Zapisane zmiany są stosowane automatycznie",
        TextKey::AddonWorkspaceListBlockers => "Problemy z listą",
        TextKey::AddonWorkspaceBlockedItems => "Zablokowane elementy",
        TextKey::AddonWorkspaceRecheckDraft => "Zapisany szkic zmienił się od publikacji. Podczas przygotowania ta wersja zostanie ponownie sprawdzona. Pasujące multimedia mogą zostać użyte ponownie.",
        TextKey::AddonWorkspacePreparationRequired => "Wymagane multimedia są przygotowywane automatycznie",
        TextKey::AddonWorkspacePreparing => "Przygotowywanie multimediów do publikacji",
        TextKey::AddonWorkspaceAddIncomplete => "Lista została dodana, ale część ustawień nie została zapisana. Otwórz Ustawienia listy, sprawdź je i zapisz ponownie.",
        TextKey::AddonWorkspacePreparationFailed => "Przygotowanie multimediów nie powiodło się",
        TextKey::RetryPreparation => "Ponów przygotowanie",
        TextKey::PreparationFailedItems => "Zadania przygotowania",
        TextKey::PreparationFailureFailed => "Dodatek nie mógł przygotować multimediów. Ponów przygotowanie i sprawdź dodatek, jeśli błąd będzie się powtarzał.",
        TextKey::PreparationFailureInputChanged => "Żądanie przygotowania nie odpowiadało już zapisanej liście ani zainstalowanemu dodatkowi. Ponów przygotowanie.",
        TextKey::PreparationFailureInvalidRequest => "Zapisane opcje nie pasują do zainstalowanego dodatku. Sprawdź Odtwarzanie i dostęp, zapisz i ponów przygotowanie.",
        TextKey::PreparationFailureCancelled => "Przygotowanie zostało anulowane. Ponów przygotowanie, aby zacząć od nowa.",
        TextKey::PreparationFailureAttemptsExhausted => "Przygotowanie zatrzymało się po kilku nieudanych próbach. Ponów przygotowanie i sprawdź dodatek, jeśli błąd będzie się powtarzał.",
        TextKey::PreparationFailureStorageFull => "Zabrakło miejsca na dysku do przygotowania multimediów. Zwolnij miejsce i ponów przygotowanie.",
        TextKey::PreparationFailureUnsupported => "Dodatek nie może przygotować tych multimediów.",
        TextKey::PreviousSavedRevision => "Poprzednia zapisana rewizja",
        TextKey::AddonWorkspacePreparationActivity => "Przygotowanie multimediów",
        TextKey::AddonWorkspaceBulk => "Edytuj wiele elementów",
        TextKey::AddonWorkspaceSelection => "Wybrane do edycji",
        TextKey::AddonWorkspaceOffPage => "Na innych stronach",
        TextKey::AddonWorkspaceDiscard => "Odrzuć zmiany",
        TextKey::AddonWorkspaceSelected => "Wybrane elementy",
        TextKey::AddonWorkspaceMatching => "Wszystkie pasujące elementy",
        TextKey::AddonWorkspacePage => "Bieżąca strona",
        TextKey::AddonWorkspaceAccess => "Dostęp i segmenty",
        TextKey::AddonWorkspaceSaveConflict => "Zapisane ustawienia uległy zmianie. Sprawdź bieżącą wersję przed zapisaniem.",
        TextKey::AddonWorkspaceSaveInvalid => "Nie można zweryfikować tych ustawień. Sprawdź wprowadzone dane i spróbuj ponownie.",
        TextKey::AddonWorkspaceSaveStorage => "Nie można zapisać ustawień. Wprowadzone dane zostały zachowane; spróbuj zapisać ponownie.",
        TextKey::AddonWorkspaceLoadIncomplete => "Nie można spójnie wczytać części informacji edytora. Wprowadzone dane zostały zachowane. Sprawdź bieżącą wersję, aby spróbować ponownie.",
        TextKey::TechnicalDetails => "Szczegóły techniczne",
        TextKey::AddonPermissionNetworkHelp => "Łączenie z wymienionymi hostami sieciowymi",
        TextKey::AddonPermissionMediaHelp => "Odczyt multimediów dostępnych dla ErsatzRS",
        TextKey::AddonPermissionFfmpegHelp => "Uruchamianie zarządzanej wersji FFmpeg",
        TextKey::AddonPermissionCommandHelp => "Uruchamianie wymienionych poleceń zewnętrznych",
        TextKey::PreparationTasks => "Zadania przygotowania",
        TextKey::PreparationAffectedItems => "Elementy objęte zadaniami",
        TextKey::PreparationIntervals => "Zadania przedziałów / SponsorBlock",
        TextKey::PreparationDownloads => "Zadania pobierania",
        TextKey::PreparationSubtitles => "Zadania napisów",
        TextKey::PreparationQueued => "W kolejce",
        TextKey::PreparationRunning => "W toku",
        TextKey::PreparationWaiting => "Oczekujące",
        TextKey::PreparationNotQueued => "Poza kolejką",
        TextKey::LastActivity => "Ostatnia aktywność",
        TextKey::AddonAccessUnknownFailure => "Przyczyna tego błędu dostępu jest nieznana. Sprawdź zapisane ustawienia dostępu, przetestuj źródło w przeglądarce i ponów sprawdzenie.",
        TextKey::AddonWorkspaceRetained => "Nie udało się zapisać zmian. Wprowadzone dane zachowano; sprawdź błędy lub wczytaj bieżącą wersję.",
        TextKey::AddonWorkspaceNavigation => "Nawigacja zachowuje niezapisane zmiany. Zapisane zmiany są stosowane automatycznie.",
        TextKey::AddonWorkspaceSeasonOnly => "Zmień tylko sezon",
        TextKey::AddonWorkspaceSeasonPerYear => "Nowy sezon dla każdego roku kalendarzowego",
        TextKey::AddonWorkspaceYearDatesIncomplete => "Brakuje dat przesłania. Poczekaj na szczegóły lub uzupełnij brakujące daty przed grupowaniem sezonów według roku.",
        TextKey::AddonWorkspacePageSize => "Elementy na stronę",

        TextKey::AddonAccessTest => "Sprawdź dostęp",
        TextKey::AddonAccessHelp => {
            "Sprawdź ten element przy użyciu zapisanych opcji wersji roboczej. Niezapisane zmiany są pomijane; opublikowane odtwarzanie pozostaje bez zmian."
        }
        TextKey::AddonAccessSaveFirst => {
            "Najpierw zapisz opcję, aby aktywować ustawienia wersji roboczej przed sprawdzeniem dostępu."
        }
        TextKey::AddonAccessError => {
            "Nie można wczytać lub zmienić sprawdzania dostępu. Odśwież element i spróbuj ponownie."
        }
        TextKey::AddonAccessNotChecked => "Nie sprawdzono",
        TextKey::AddonAccessQueued => "Sprawdzenie dostępu w kolejce",
        TextKey::AddonAccessRunning => "Sprawdzanie dostępu",
        TextKey::AddonAccessWaiting => "Oczekiwanie na ponowne sprawdzenie dostępu",
        TextKey::AddonAccessCancelled => "Sprawdzenie dostępu anulowane",
        TextKey::AddonAccessStale => "Wynik dostępu wygasł lub ustawienia się zmieniły",
        TextKey::AddonAccessAccessible => "Dostępny",
        TextKey::AddonAccessProfileUnavailable => "Wybrany profil przeglądarki jest niedostępny dla serwera. Sprawdź zapisany profil i ponów sprawdzanie dostępu.",
        TextKey::AddonAccessProfileLocked => "Profil przeglądarki jest zablokowany. Zamknij przeglądarkę używającą tego profilu i ponów sprawdzanie dostępu.",
        TextKey::AddonAccessDecryptionFailed => "Serwer nie mógł odszyfrować danych logowania przeglądarki. Sprawdź profil i konto uruchamiające serwer, a następnie spróbuj ponownie.",
        TextKey::AddonDerivedMetadataLimited => "Metadane serialu osiągnęły limit rozmiaru. Metadane odcinków pozostają kompletne.",
        TextKey::AddonOptionSchemaChanged => "Opcje dodatku uległy zmianie. Sprawdź listę i opublikuj ją ponownie lub przywróć zgodną wersję dodatku.",
        TextKey::AddonLocalPlaybackAvailable => "Kopia lokalna gotowa do odtwarzania",
        TextKey::AddonAccessRestricted => "Dostawca ograniczył dostęp. Otwórz źródło w przeglądarce, sprawdź ograniczenia konta lub regionu i ponów sprawdzanie dostępu.",
        TextKey::AddonAccessNextAttempt => "Następna próba:",
        TextKey::AddonAccessExpires => "Wynik wygasa:",
        TextKey::AddonAccessRefresh => "Odśwież stan",
        TextKey::AddonOptionsCurrentFilter => "Bieżący filtr",
        TextKey::AddonOptions => "Opcje dostawcy",
        TextKey::AddonOptionsDraftHelp => "Zapisane opcje są stosowane automatycznie. Bieżące odtwarzanie pozostaje dostępne podczas przetwarzania.",
        TextKey::AddonOptionsProvisional => {
            "Te wartości domyślne pakietu są tymczasowe. Zapisanie opcji aktywuje je dla tej wersji roboczej."
        }
        TextKey::AddonOptionsListDefault => "Domyślna wartość listy",
        TextKey::AddonOptionsInherited => "Dziedziczona",
        TextKey::AddonOptionsOverride => "Nadpisana",
        TextKey::AddonOptionsFiniteOnly => {
            "Niedostępne dla transmisji na żywo lub elementów o nieznanym czasie trwania: ta opcja wymaga mediów o skończonym czasie trwania. Bezpośrednie odtwarzanie pozostaje dostępne."
        }
        TextKey::AddonOptionsResetPackage => "Przywróć wartość pakietu",
        TextKey::AddonOptionsResetList => "Przywróć wartość listy",
        TextKey::AddonOptionsMixed => "Różne wartości — wybierz wartość",
        TextKey::AddonOptionsPreviewHelp => {
            "Sprawdź te konkretne elementy przed zastosowaniem. Zmiana wersji roboczej lub schematu wymaga nowego podglądu."
        }
        TextKey::AddonOptionsBefore => "Przed",
        TextKey::AddonOptionsAfter => "Po",
        TextKey::AddonOptionsConflict => {
            "Nie można zapisać lub załadować opcji. Wersja robocza, wybór lub schemat pakietu mogły się zmienić. Odśwież edytor i spróbuj ponownie."
        }
        TextKey::AddonOptionsNone => "Ten pakiet nie definiuje opcji.",
        TextKey::JukeboxPrepareCollection => "Przygotuj jako kolekcję szafy grającej",
        TextKey::JukeboxCollections => "Kolekcje szafy grającej",
        TextKey::JukeboxChannel => "Szafa grająca kanału",
        TextKey::JukeboxPublish => "Opublikuj kody teledysków",
        TextKey::JukeboxAutoApproval => "Automatycznie zatwierdzaj życzenia widzów",
        TextKey::JukeboxOpenViewer => "Otwórz szafę grającą dla widzów",
        TextKey::JukeboxRequests => "Życzenia widzów",
        TextKey::JukeboxApprove => "Zatwierdź",
        TextKey::JukeboxReject => "Odrzuć",
        TextKey::JukeboxPending => "Do rozpatrzenia",
        TextKey::JukeboxAccepted => "Zaakceptowane",
        TextKey::JukeboxRejected => "Odrzucone",
        TextKey::JukeboxQueued => "W kolejce",
        TextKey::JukeboxPlayed => "Odtworzone",
        TextKey::JukeboxCancelled => "Anulowane",
        TextKey::JukeboxPublishHint => "Opublikuj kolekcję teledysków, aby nadać im stałe kody zamówień. Odśwież ją po zmianie zawartości.",
        TextKey::JukeboxNoAddon => "Włącz dodatek szafy grającej dla widzów w ustawieniach.",
        TextKey::JukeboxCodes => "Kody teledysków",
        TextKey::JukeboxAttach => "Powiąż z kanałem",
        TextKey::JukeboxEnableHint => "Wybierz domyślną kolekcję szafy grającej dla tego kanału. Podczas emisji bloku widzowie używają kodów z zaplanowanej kolekcji szafy grającej.",
        TextKey::JukeboxNoEligible => "Kolekcja nie zawiera odpowiednich teledysków.",
        TextKey::JukeboxFull => "Kolekcja szafy grającej obsługuje do 999 teledysków. Podziel ją przed publikacją.",
        TextKey::JukeboxStale => "To życzenie uległo zmianie. Sprawdź jego aktualny stan.",
        TextKey::JukeboxUnavailable => "Sprawdź kolekcję, włączony dodatek szafy grającej i ustawienia odtwarzania kanału.",
        TextKey::JukeboxWorker => "Wybierz proces Next raportujący odtwarzanie szafy grającej.",
        TextKey::JukeboxEncoding => "Wybierz profil kodowania wideo obsługujący pasek szafy grającej.",
        TextKey::JukeboxIslands => "Zarezerwowane zakresy kodów",
        TextKey::JukeboxIslandHint => "Zarezerwuj zakres, aby wykluczyć go z automatycznego nadawania nowych kodów. Usunięcie zakresu zachowuje istniejące kody.",
        TextKey::JukeboxFirst => "Pierwszy kod",
        TextKey::JukeboxLast => "Ostatni kod",
        TextKey::JukeboxDeskClips => "Klipy i kody",
        TextKey::JukeboxDeskContent => "Zawartość i publikacja",
        TextKey::JukeboxDeskIntervals => "Odstępy powtórzeń",
        TextKey::JukeboxDeskFind => "Szukaj kodu, wykonawcy lub tytułu",
        TextKey::JukeboxDeskOwn => "Własny odstęp",
        TextKey::JukeboxDeskRanges => "Zakresy kodów",
        TextKey::JukeboxDeskHint => "Dotknij wierszy i przeciągnij uchwyt.",
        TextKey::JukeboxDeskSelected => "Wybrano",
        TextKey::JukeboxDeskOtherPage => "Na innych stronach",
        TextKey::JukeboxDeskMove => "Przenieś do…",
        TextKey::JukeboxDeskInsert => "Wstaw",
        TextKey::JukeboxDeskExchange => "Zamień",
        TextKey::JukeboxDeskShift => "Pozostałe przesunięte klipy",
        TextKey::JukeboxDeskChanges => "Zmienione kody",
        TextKey::JukeboxDeskSave => "Zapisz kody",
        TextKey::JukeboxDeskPage => "Zaznacz lub odznacz stronę",
        TextKey::JukeboxDeskPaste => "Wklej kody",
        TextKey::JukeboxDeskNextFree => "Następny wolny kod",
        TextKey::JukeboxDeskPrevFree => "Poprzedni wolny kod",
        TextKey::JukeboxDeskCode => "Kod klipu",
        TextKey::JukeboxDeskReady => "Do opublikowania",
        TextKey::JukeboxDeskWithdraw => "Usuwane po publikacji",
        TextKey::JukeboxDeskDraftHint => "Najpierw zapisz lub anuluj zmiany kodów.",
        TextKey::JukeboxDeskExchangeHint => "Zmieniają się tylko kody wybranych i docelowych klipów.",
        TextKey::JukeboxDeskFree => "Wolny",
        TextKey::JukeboxDeskSource => "Kolekcja źródłowa",
        TextKey::JukeboxRearrange => "Zmień kolejność zajętych kodów",
        TextKey::JukeboxRearrangeHelp => "Wklej dwie kolumny z bieżącym i nowym kodem, rozdzielone spacją lub tabulatorem. Użyj każdego kodu raz w każdej kolumnie. Zapis dotyczy wszystkich kanałów używających tego wydania.",
        TextKey::JukeboxRearrangeInvalid => "Nie zmieniono kodów. Obie kolumny muszą zawierać te same zajęte kody bez powtórzeń.",
        TextKey::JukeboxSwap => "Zamień z teledyskiem, który używa tego kodu",
        TextKey::JukeboxStart => "Kod początkowy",
        TextKey::JukeboxAssign => "Przypisz kody",
        TextKey::JukeboxBulk => "Wybierz teledyski w wyświetlanej kolejności. Kolejne kody zaczynają się od poniższego numeru.",
        TextKey::JukeboxOccupied => "Kod docelowy jest zajęty. Wybierz inny numer lub zaznacz także ten teledysk.",
        TextKey::JukeboxCooldowns => "Odstęp między powtórzeniami",
        TextKey::JukeboxVideoMinutes => "Ten sam teledysk (minuty)",
        TextKey::JukeboxArtistMinutes => "Ten sam wykonawca (minuty)",
        TextKey::JukeboxCooldownHint => "Odstęp dotyczy zwykłej rotacji i utworów na życzenie. Zostaw puste pole, aby odziedziczyć ustawienie. Wpisz 0, aby wyłączyć ten odstęp.",
        TextKey::JukeboxCooldownEffective => "Obecnie: {minutes} min ({source})",
        TextKey::JukeboxRequestGraphic => "Powiadomienie o zgłoszeniu",
        TextKey::JukeboxShowRequestQr => "Pokaż kod QR do zgłoszeń",
        TextKey::JukeboxPageDefaultTitle => "Szafa grająca wideo",
        TextKey::JukeboxPageDefaultPrompt => "Wpisz trzycyfrowy kod, aby zamówić teledysk.",
        TextKey::JukeboxPageCodeLabel => "Jaki kod widzisz w telewizji?",
        TextKey::JukeboxPageCodeHint => "Trzy cyfry, od 001 do 999.",
        TextKey::JukeboxPageContinue => "Dalej",
        TextKey::JukeboxPageConfirmHeading => "Czy to ten?",
        TextKey::JukeboxPageConfirmRequest => "Tak, zamów",
        TextKey::JukeboxPageOtherCode => "Inny kod",
        TextKey::JukeboxPageAvailableVideos => "Dostępne teledyski",
        TextKey::JukeboxPageUnknownCode => "Kodu {code} nie ma na liście. Sprawdź kod w telewizji.",
        TextKey::JukeboxPageInvalidCode => "Wpisz trzy cyfry, na przykład 005.",
        TextKey::JukeboxPageRateLimited => "Wysłano dużo zamówień. Spróbuj ponownie za minutę.",
        TextKey::JukeboxPageChanged => "Lista kodów właśnie się zmieniła. Sprawdź kod i spróbuj ponownie.",
        TextKey::JukeboxPageCookies => "Ta strona używa pliku cookie, aby śledzić Twoje zamówienia. Zezwól na pliki cookie i spróbuj ponownie.",
        TextKey::JukeboxPageClosed => "W tej chwili nie można zamawiać teledysków. Zajrzyj później.",
        TextKey::JukeboxPageYourRequest => "Twoje zamówienie",
        TextKey::JukeboxPageStepReceived => "Przyjęte",
        TextKey::JukeboxPageStepApproved => "Zatwierdzone",
        TextKey::JukeboxPageStepQueued => "W kolejce",
        TextKey::JukeboxPageStepOnTv => "W telewizji",
        TextKey::JukeboxPageStepStopped => "Nie zostanie odtworzone",
        TextKey::JukeboxPageAroundTime => "W telewizji około {time}",
        TextKey::JukeboxPageWaitingApproval => "Czeka na zatwierdzenie",
        TextKey::JukeboxPageWaitingSlot => "Czeka na wolne miejsce",
        TextKey::JukeboxPageDelayed => "Opóźnione. Kanał spróbuje ponownie sam.",
        TextKey::JukeboxPageCooling => "Ten teledysk lub wykonawca był niedawno na antenie. Pozostały czas oczekiwania: {minutes} min.",
        TextKey::JukeboxPagePlayingNow => "Teraz na antenie",
        TextKey::JukeboxPagePlayedAt => "Odtworzone o {time}",
        TextKey::JukeboxPageAlreadyQueued => "Ten teledysk już czeka na odtworzenie.",
        TextKey::JukeboxPageNotApproved => "To zamówienie nie zostało zatwierdzone. Możesz wybrać inny teledysk.",
        TextKey::JukeboxPageCancelled => "To zamówienie zostało anulowane.",
        TextKey::JukeboxPageExpired => "Zabrakło miejsca na to zamówienie. Spróbuj później.",
        TextKey::JukeboxPageFailed => "Odtwarzanie nie powiodło się.",
        TextKey::JukeboxScheduleFailed => "Nie udało się zaplanować emisji. Spróbuj ponownie później.",
        TextKey::JukeboxUnconfirmed => "Stacja nie mogła potwierdzić emisji.",
        TextKey::JukeboxEmptyQueue => "Kolejka jest pusta.",
        TextKey::JukeboxRecentFinished => "Zakończone w ciągu ostatnich 12 godzin",
        TextKey::JukeboxPageAutoRefresh => "Ta strona odświeża się sama.",
        TextKey::JukeboxPageUpdateNow => "Odśwież teraz",
        TextKey::JukeboxPageRequestAnother => "Zamów kolejny teledysk",
        TextKey::JukeboxPageYourRequests => "Twoje zamówienia",
        TextKey::JukeboxPageCodeNumber => "Kod {code}",
        TextKey::JukeboxRequestPageTheme => "Motyw strony zamówień",
        TextKey::JukeboxRequestPageThemeDefault => "Domyślny ErsatzRS",
        TextKey::JukeboxBuiltinDefault => "Domyślna wartość systemowa",
        TextKey::JukeboxCooldownInvalid => "Wpisz całkowitą liczbę minut od 0 do {max}.",
        TextKey::JukeboxRange => "Numery muszą należeć do jednego zakresu od 001 do 999. Sprawdź, czy zakresy się nie pokrywają.",
        TextKey::JukeboxInvalid => "Sprawdź zaznaczenie, kod i nazwę zakresu.",
        TextKey::JukeboxChanged => "To wydanie uległo zmianie. Przed kolejną próbą sprawdź obecne kody.",
        TextKey::JukeboxSelectAll => "Wybierz wszystkie teledyski",
        TextKey::Addon => "Dodatek",
        TextKey::PrimaryFeature => "Film główny",
        TextKey::MovieExtra => "Materiał dodatkowy",
        TextKey::NeedReview => "Powiadomienia",

        TextKey::ReviewRecommended => "Zalecane sprawdzenie",
        TextKey::PublicationReadiness => "Gotowość do publikacji",
        TextKey::PublicationBlockers => "Blokady",
        TextKey::PublicationActivity => "Aktywność",
        TextKey::PublicationJobs => "zadania publikacji",
        TextKey::PublicationEvents => "zdarzenia",
        TextKey::NoPublicationActivity => "Nie zapisano jeszcze aktywności publikacji.",
        TextKey::CopyRedactedDiagnostics => "Kopiuj zredagowaną diagnostykę",
        TextKey::DownloadRedactedDiagnostics => "Pobierz zredagowaną diagnostykę",
        TextKey::RedactedDiagnosticsCopied => "Zredagowana diagnostyka została skopiowana.",
        TextKey::PublicationGeneration => "Generacja",
        TextKey::CorrelationId => "Identyfikator korelacji",
        TextKey::TargetPublishedRevision => "Docelowa opublikowana wersja",
        TextKey::RelatedOperation => "Powiązana operacja",
        TextKey::FilesystemTransition => "Zmiana systemu plików",
        TextKey::RetryClass => "Klasa ponowienia",
        TextKey::RecoveryAction => "Działanie odzyskiwania",
        TextKey::OperatingSystemErrorCode => "Kod błędu systemu operacyjnego",
        TextKey::PublicationOutcome => "Wynik",
        TextKey::PublicationExpired => "Wygasła",
        TextKey::EventExistingJobAdopted => "Przejęto istniejącą publikację",
        TextKey::EventEnqueued => "Publikacja dodana do kolejki",
        TextKey::EventLeaseWaitStarted => "Oczekiwanie na dostęp do biblioteki",
        TextKey::EventLeaseAcquired => "Uzyskano dostęp do biblioteki",
        TextKey::EventLeaseReclaimed => {
            "Publikację wznowiono po przerwaniu lub wygaśnięciu dzierżawy"
        }
        TextKey::EventPhaseAdvanced => "Przejście do kolejnej fazy publikacji",
        TextKey::EventChildScanStarted => "Rozpoczęto skanowanie weryfikacyjne",
        TextKey::EventChildScanCompleted => "Zakończono skanowanie weryfikacyjne",
        TextKey::EventChildScanFailed => "Skanowanie weryfikacyjne nie powiodło się",
        TextKey::EventOriginalFailure => "Pierwotny błąd publikacji",
        TextKey::EventRecoveryFailure => "Błąd odzyskiwania",
        TextKey::EventRetryScheduled => "Zaplanowano ponowienie odzyskiwania",
        TextKey::EventRecoveryRequested => "Zażądano odzyskiwania",
        TextKey::EventCompleted => "Publikacja zakończona",
        TextKey::EventHistoryTruncated => "Starsza aktywność została obcięta",
        TextKey::TriggerAutomaticRefresh => "Zaplanowane odświeżenie",
        TextKey::TriggerOperator => "Zażądane przez operatora",
        TextKey::TriggerRestoreRevision => "Zażądane przez przywrócenie wersji",
        TextKey::TestSource => "Testuj źródło",
        TextKey::TestSourceHelp => "Sprawdź zapisane źródło bez importowania ani zmiany listy.",
        TextKey::SourceTestQueued => "Test źródła w kolejce",
        TextKey::SourceTestRunning => "Trwa test źródła…",
        TextKey::SourceTestStale => {
            "Test jest nieaktualny, ponieważ zapisane dane wejściowe nie pasują już do bieżącej listy, pakietu dodatku lub wartości domyślnych."
        }
        TextKey::SourceAvailable => "Źródło jest dostępne",
        TextKey::SourceUnsupported => "Źródło nie jest obsługiwane",
        TextKey::SourceTestFailed => "Test źródła nie powiódł się",
        TextKey::SourceRevision => "Wersja źródła",
        TextKey::LastSuccessfulPlayoutBuild => "Ostatnie pomyślne wygenerowanie",
        TextKey::PlayoutRefreshPending => "Odświeżenie oczekuje",
        TextKey::PlayoutRefreshFailed => "Odświeżenie nie powiodło się; opublikowana ramówka zostaje zachowana.",
        TextKey::PlayoutSourceCheckPending => "Sprawdzanie zmian źródeł",
        TextKey::PlayoutSourceCheckFailed => "Porównanie źródeł nie powiodło się; ponowienie oczekuje.",
        TextKey::FirstPageComplete => "Pierwsza strona kompletna",
        TextKey::ProviderIdentity => "Tożsamość dostawcy",
        TextKey::ReturnedFirstPageItems => "Elementy zwrócone na pierwszej stronie",
        TextKey::ProviderTotalItemCount => "Łączna liczba elementów według dostawcy",
        TextKey::DraftChanges => "Zmiany zapisanego szkicu",
        TextKey::ExactDraftDiffHelp => {
            "Dokładne różnice między zapisanym szkicem a bieżącą opublikowaną wersją."
        }
        TextKey::DraftDiffUnavailable => {
            "Dokładne porównanie będzie dostępne po opublikowaniu pełnej wersji."
        }
        TextKey::MetadataChanges => "Zmiany metadanych",
        TextKey::ExcludedItems => "Wykluczone elementy",
        TextKey::Conflicts => "Konflikty",
        TextKey::PendingRemovals => "Oczekujące usunięcia",
        TextKey::PendingRemovalHelp => {
            "Brak po jednym pełnym uzgodnieniu. Potwierdź usunięcie teraz albo poczekaj na drugą pełną obserwację po co najmniej 24 godzinach."
        }
        TextKey::Reappearances => "Ponowne pojawienia",
        TextKey::RemovalCandidates => "Kandydaci do usunięcia",
        TextKey::ConfirmRemoval => "Potwierdź usunięcie",
        TextKey::RemovalConfirmed => "Usunięcie potwierdzone.",
        TextKey::RemovalConfirmationFailed => "Nie udało się potwierdzić usunięcia.",
        TextKey::RevisionHistory => "Historia wersji",
        TextKey::RevisionHistoryHelp => {
            "Przywrócenie zastępuje bieżący szkic i publikuje wybraną migawkę jako nową wersję."
        }
        TextKey::NoRevisionHistory => "Nie zachowano jeszcze opublikowanych wersji.",
        TextKey::Revision => "Wersja",
        TextKey::CompareRevisions => "Porównaj wersje",
        TextKey::RestoreRevision => "Przywróć wersję",
        TextKey::RestoreRevisionWarning => "To zastępuje bieżący szkic i publikuje wersję",
        TextKey::RestoreRevisionQueued => "Przywracanie wersji w kolejce",
        TextKey::RestoreRevisionFailed => "Nie udało się przywrócić wersji.",
        TextKey::PublishedItems => "Opublikowane elementy",
        TextKey::GeneratedPlaylists => "Wygenerowane listy odtwarzania",
        TextKey::ActiveOrFuturePlayouts => "Aktywne lub przyszłe emisje",
        TextKey::EffectiveOptions => "Obowiązujące opcje",
        TextKey::Files => "Pliki",
        TextKey::Artifacts => "Artefakty",
        TextKey::Added => "Dodano",
        TextKey::Removed => "Usunięto",
        TextKey::Changed => "Zmieniono",
        TextKey::FilesystemPreviousBackedUp => "Utworzono kopię poprzedniej wersji",
        TextKey::FilesystemCandidateCommitted => "Zatwierdzono wersję kandydującą",
        TextKey::FilesystemPreviousRestored => "Przywrócono poprzednią wersję",
        TextKey::FilesystemProjectionRestored => "Przywrócono projekcję bazy danych",
        TextKey::FilesystemRevisionVerified => "Wersja zweryfikowana",
        TextKey::FilesystemCleanupCompleted => "Zakończono czyszczenie publikacji",
        TextKey::RetryTransientRecovery => "Przejściowe odzyskiwanie",
        TextKey::ErrorFilesystemIo => "Wejście/wyjście systemu plików",
        TextKey::ErrorPermissionDenied => "Odmowa dostępu",
        TextKey::ErrorSharingViolation => "Naruszenie współdzielenia pliku",
        TextKey::ErrorUnsafeFilesystemState => "Niebezpieczny stan systemu plików",
        TextKey::ErrorInvalidPublicationMarker => "Nieprawidłowy znacznik publikacji",
        TextKey::ErrorPublicationIntegrity => "Kontrola integralności publikacji",
        TextKey::OutcomePublished => "Opublikowano",
        TextKey::OutcomeRestoredAfterFailure => "Po błędzie przywrócono poprzednią wersję",
        TextKey::ReviewRecommendations => "Zalecenia do sprawdzenia",
        TextKey::OptionalDetails => "Opcjonalne szczegóły",
        TextKey::DraftSaved => "Wersja robocza zapisana",
        TextKey::SavedRevision => "Zapisana rewizja",
        TextKey::PublishList => "Opublikuj listę",
        TextKey::PreparePublication => "Przygotuj publikację",
        TextKey::ProcessedMediaRequired => "Zadania przygotowania",
        TextKey::ProcessedMediaQueued => "Przygotowanie multimediów w kolejce",
        TextKey::PreparingProcessedMedia => "Przygotowywanie plików multimedialnych",
        TextKey::PreparingPublication => "Przygotowywanie publikacji",
        TextKey::Publishing => "Publikowanie…",
        TextKey::PublicationQueued => "Publikacja w kolejce",
        TextKey::RestoringPublication => "Przywracanie poprzedniej wersji…",
        TextKey::Published => "Opublikowano",
        TextKey::PublishSavedRevisionHelp => {
            "Publikowana jest dokładnie zapisana rewizja. Najpierw zapisz zmiany listy."
        }
        TextKey::ChangesSavedImmediately => {
            "Zmiany elementów i zmiany zbiorcze są zapisywane od razu i można je cofnąć."
        }
        TextKey::ReviewItem => "Sprawdź element",
        TextKey::ShowFullDescription => "Pokaż pełny opis",
        TextKey::ShowLess => "Pokaż mniej",
        TextKey::ImportAList => "Importuj listę",
        TextKey::ImportOverview => "Importuj przegląd",
        TextKey::AddonContextSelected => "Wybrany dodatek",
        TextKey::CompletedIn => "Ukończono w",
        TextKey::NoPublicationBlockers => "Brak blokad publikacji.",
        TextKey::BlockerOverviewIncomplete => "Pełny przegląd musi zostać zweryfikowany.",
        TextKey::BlockerPublicationInProgress => "Publikacja już trwa.",
        TextKey::BlockerRecoveryRequired => "Poprzednia publikacja nadal wymaga odzyskania.",
        TextKey::BlockerCollectionTitleMissing => "Kolekcja wymaga tytułu.",
        TextKey::BlockerInvalidArtwork => {
            "Grafika musi używać prawidłowego, ograniczonego adresu HTTPS."
        }
        TextKey::BlockerNoIncludedItems => "Uwzględnij co najmniej jeden element.",
        TextKey::BlockerMoviePrimaryCount => {
            "Publikacja filmów wymaga dokładnie jednego filmu głównego."
        }
        TextKey::BlockerPlaybackDecisionRequired => "Wybierz odtwarzanie skończone lub na żywo.",
        TextKey::BlockerPlaybackDetailsUnavailable => {
            "Ten dodatek nie udostępnia wymaganych szczegółów odtwarzania."
        }
        TextKey::BlockerPlaybackDetailsFailed => {
            "Szczegóły dostawcy nie zawierają dodatniego czasu trwania."
        }
        TextKey::BlockerUnavailableWithoutReplacement => {
            "Niedostępny element wymaga prawidłowego lokalnego zamiennika."
        }
        TextKey::BlockerItemTitleMissing => "Element wymaga tytułu.",
        TextKey::BlockerSeasonEpisodeMissing => "Podaj prawidłowy numer sezonu i odcinka.",
        TextKey::BlockerArtistMissing => "Podaj co najmniej jednego wykonawcę.",
        TextKey::PublishUnsavedChanges => "Zapisz zmiany przed opublikowaniem tej rewizji.",
        TextKey::PublicationBlocked => "Publikacja jest zablokowana.",
        TextKey::PublishBlocked => "Publikowanie zablokowane",
        TextKey::RetryRecovery => "Ponów odzyskiwanie",
        TextKey::RestorePreviousRevision => "Przywróć poprzednią wersję",
        TextKey::PublicationPhase => "Faza publikacji",
        TextKey::PublicationAttempts => "Próby",
        TextKey::LastProgress => "Ostatni postęp",
        TextKey::FailureReason => "Pierwotna przyczyna",
        TextKey::RestrictedItemsExcluded => "Elementy z ograniczeniami wykluczone z tej wersji",
        TextKey::RecoveryQueued => "Odzyskiwanie w kolejce",
        TextKey::RecoveryFailed => "Nie udało się dodać odzyskiwania do kolejki.",
        TextKey::PhaseAwaitingLease => "Oczekiwanie na dostęp do biblioteki",
        TextKey::PhaseStaging => "Przygotowywanie wersji",
        TextKey::PhaseScanning => "Skanowanie przygotowanej wersji",
        TextKey::PhaseCommitting => "Zatwierdzanie wersji",
        TextKey::PhaseRestoringFiles => "Przywracanie plików",
        TextKey::PhaseRestoringProjection => "Przywracanie projekcji bazy danych",
        TextKey::PhaseReconciling => "Uzgadnianie przywróconej wersji",
        TextKey::PhaseVerifying => "Weryfikowanie wersji",
        TextKey::PhaseCleaningUp => "Czyszczenie plików publikacji",
        TextKey::PhaseComplete => "Ukończona",
        TextKey::InstallLeavesDisabled => {
            "Po instalacji dodatek pozostaje wyłączony, dopóki go nie włączysz."
        }
        TextKey::EnableActivatesPermissions => {
            "Włączenie aktywuje zadeklarowane uprawnienia dodatku."
        }
        TextKey::FirstAired => "Pierwsza emisja",
        TextKey::LoadItemDetailsAfterPublishing => "Automatycznie pobieraj szczegóły",
        TextKey::LoadItemDetailsHelp => {
            "Najpierw zaimportuj przegląd. Szczegóły techniczne wymagane do odtwarzania są pobierane przed pierwszą publikacją, a pozostałe rozszerzone metadane później w kontrolowanym tempie."
        }
        TextKey::OverviewOnlyManualDetailsHelp => {
            "Zaimportuj tylko przegląd i ręcznie żądaj szczegółów opisowych. Szczegóły techniczne wymagane do odtwarzania są automatycznie przygotowywane przed publikacją."
        }
        TextKey::PlaybackDetailsQueued => "Szczegóły odtwarzania w kolejce",
        TextKey::PublishAgainAfterDetails => "Uzupełnione szczegóły są stosowane automatycznie.",
TextKey::FetchDetails => "Pobierz szczegóły",
        TextKey::DetailsQueued => "Szczegóły w kolejce",
        TextKey::DetailsLoading => "Pobieranie szczegółów",
        TextKey::RetryDetails => "Ponów szczegóły",
        TextKey::DetailsComplete => "Szczegóły kompletne",
        TextKey::DetailsSkipped => "Szczegóły pominięte",
        TextKey::FindingProgrammes => "Wyszukiwanie programów",
        TextKey::CheckingOverview => "Sprawdzanie przeglądu",
        TextKey::ReadyToReview => "Przetwarzanie automatyczne",

        TextKey::LoadingItemDetails => "Pobieranie szczegółów elementów",
        TextKey::WaitingForProvider => "Oczekiwanie na dostawcę",
        TextKey::OverviewOnly => "Tylko przegląd",
        TextKey::PauseImport => "Wstrzymaj import",
        TextKey::ResumeImport => "Wznów import",
        TextKey::RetryImportNow => "Ponów import teraz",
        TextKey::EmptyImportNeedsRetry => "Pusty import wymaga ponowienia",
        TextKey::EmptyImportRetryHelp => {
            "Ten zakończony import nie zawiera elementów. Zaktualizuj dodatek i ponów import; ustawienia oraz zmiany listy zostaną zachowane."
        }
        TextKey::CancelImport => "Anuluj import",
        TextKey::OtherPageItemsAffected => "Dodatkowe zmieniane elementy są na innych stronach",
        TextKey::ElapsedTime => "Czas trwania",
        TextKey::LastSuccessfulProgress => "Ostatni udany postęp",
        TextKey::EstimatedRemainingTime => "Szacowany pozostały czas",
        TextKey::PlaybackBehavior => "Sposób odtwarzania",
        TextKey::UseProviderValue => "Użyj wartości dostawcy",
        TextKey::FiniteMedia => "Materiał skończony",
        TextKey::LiveSource => "Źródło na żywo",
        TextKey::ProviderValueChanged => "Wartość dostawcy uległa zmianie",
        TextKey::ApplyToSelected => "Zastosuj do zaznaczonych",
        TextKey::ApplyToAllRemoteStreams => "Zastosuj do wszystkich strumieni zdalnych",
        TextKey::SelectItem => "Zaznacz element",
        TextKey::NumberEpisodes => "Numeruj odcinki",
        TextKey::NumberEpisodesHelp => {
            "Przypisz jeden sezon i kolejne numery odcinków w pierwotnej kolejności dodatku. Wykluczone elementy i fragmenty rozdziałów są pomijane."
        }
        TextKey::FirstEpisode => "Pierwszy odcinek",
        TextKey::NumberToAssign => "Liczba do przypisania",
        TextKey::AllRemaining => "Wszystkie pozostałe",
        TextKey::ReplaceExistingEpisodeNumbers => "Zastąp istniejące numery odcinków",
        TextKey::AutoDetectSeasons => "Automatycznie wykryj sezony z dat emisji",
        TextKey::AutoDetectSeasonsHelp => {
            "Nowy sezon zaczyna się, gdy odstęp między dwiema znanymi datami emisji osiąga ustawione minimum. Pozycje bez daty pozostają w bieżącym sezonie."
        }
        TextKey::MinimumSeasonGapDays => "Minimalny odstęp między sezonami (dni)",
        TextKey::NumberingStartsAt => "Numerowanie zaczyna się od",
        TextKey::FirstIncludedItem => "Pierwsza uwzględniona pozycja",
        TextKey::StartWithFirstItem => "Zacznij od pierwszej pozycji",
        TextKey::StartHere => "Zacznij tutaj",
        TextKey::SaveSeasonEpisode => "Zapisz sezon i odcinek",
        TextKey::BulkEdit => "Edycja zbiorcza",
        TextKey::Scope => "Zakres",
        TextKey::AllItems => "Wszystkie pozycje",
        TextKey::CurrentPage => "Bieżąca strona",
        TextKey::ItemsNeedingReview => "Elementy z powiadomieniami",

        TextKey::KeepCurrentValue => "Zachowaj bieżącą wartość",
        TextKey::UndoLastChange => "Cofnij ostatnią zmianę",
        TextKey::Undo => "Cofnij",
        TextKey::ChangeUndone => "Zmiana została cofnięta",
        TextKey::MetadataConflicts => "Konflikty metadanych",
        TextKey::MetadataConflictsHelp => "Dostawca zmienił dostosowane pola. Twoje zapisane wartości pozostają w użyciu.",
TextKey::PreviousProviderValue => "Poprzednia wartość dostawcy",
        TextKey::NewProviderValue => "Nowa wartość dostawcy",
        TextKey::OperatorValue => "Wartość operatora",
        TextKey::Discovered => "Wykryto",
        TextKey::Examined => "Sprawdzone",
        TextKey::ArchivedSkipped => "Pominięte jako zarchiwizowane",
        TextKey::Emitted => "Wyemitowane",
        TextKey::EditMetadata => "Edytuj metadane",
        TextKey::OneTagPerLine => "Jeden tag w wierszu",
        TextKey::OriginalTitle => "Tytuł oryginalny",
        TextKey::ReleaseDate => "Data wydania",
        TextKey::Year => "Rok",
        TextKey::SortTitle => "Tytuł sortowania",
        TextKey::MovieFilesAndExtras => "Pliki filmu i dodatki",
        TextKey::MovieFilesAndExtrasHelp => {
            "Przypisz dokładnie jeden film główny. Kolejność źródłowa nie określa roli, więc zwiastun może być pierwszy."
        }
        TextKey::EpisodesMetadataHelp => {
            "Sprawdź tożsamość i numerację odcinków; kolejność dostawcy pozostaje bez zmian."
        }
        TextKey::MusicVideosMetadataHelp => {
            "Wykonawca, album i utwór należą do każdego wideo; listy wielu wykonawców pozostają prawidłowe."
        }
        TextKey::OtherVideosMetadataHelp => {
            "Użyj tego typu dla niezależnych wideo, a nie jednego filmu z dodatkami."
        }
        TextKey::SongsMetadataHelp => {
            "Utwór, płyta, wykonawca i album są edytowane dla każdej piosenki; kolejność listy nie zastępuje numeru utworu."
        }
        TextKey::ImagesMetadataHelp => {
            "Podpis i autor są edytowalne; format, wymiary i tożsamość źródła pozostają danymi faktycznymi."
        }
        TextKey::RemoteStreamsMetadataHelp => {
            "Edytuj tu metadane prezentacji; łączność i protokół pozostają faktami źródła dostawcy."
        }
        TextKey::CastAndCredits => "Obsada i twórcy",
        TextKey::OneCreditPerLine => "Jedna osoba w wierszu: nazwa | rola",
        TextKey::Poster => "Plakat",
        TextKey::Artwork => "Grafiki",
        TextKey::PublishMetadata => "Opublikuj",
        TextKey::IncludeItem => "Uwzględnij",
        TextKey::IncludeInPublication => "Uwzględnij w publikacji",
        TextKey::MetadataDraftNotice => "Zapisane metadane i zmiany wyboru są stosowane automatycznie.",
TextKey::ApplyToAllItemsPrompt => {
            "Każda pozycja otrzyma wybrany rodzaj multimediów, zastępując wartości ustalone przez dodatek lub wprowadzone ręcznie."
        }
        TextKey::TelevisionEpisode => "Odcinek telewizyjny",
        TextKey::CollectionTypeAuto => "Ustal na podstawie pozycji",
        TextKey::CurrentLibraryType => "Bieżący typ biblioteki",
        TextKey::CollectionTypeChangeHelp => "Zapisz, aby automatycznie uporządkować istniejące elementy. Kolejność, wybór i zmiany metadanych zostaną zachowane.",
TextKey::NonPlayableItems => "Pozycje nieodtwarzalne",
        TextKey::UnknownItems => "Pozycje nieznane",
        TextKey::PlayableItems => "Pozycje odtwarzalne",
        TextKey::ApplyToAllItems => "Zastosuj do wszystkich pozycji",
        TextKey::ChangeAddon => "Zmień dodatek",
        TextKey::ChangeAddonHelp => {
            "Wybierz inny dodatek, aby ponownie zaimportować listę przy jego użyciu."
        }
        TextKey::ChangeAddonPrompt => {
            "Lista zostanie ponownie zaimportowana przy użyciu wybranego dodatku. Metadane pozycji, zamienniki i poprawki rozdziałów zostaną ponownie ustalone przez nowego dostawcę."
        }
        TextKey::AddonAutoDetect => "Ustal na podstawie adresu URL",
        TextKey::AddonAutoDetected => "Wybrany automatycznie na podstawie adresu URL.",
        TextKey::AddonMediaListNoAddonForUrl => {
            "Żaden zainstalowany dodatek nie obsługuje tego adresu URL. Wybierz dodatek lub ustaw domyślny procesor strumieni zdalnych."
        }
        TextKey::DefaultRemoteStreamAddon => "Domyślny procesor strumieni zdalnych",
        TextKey::DefaultRemoteStreamAddonHelp => {
            "Używany dla źródeł HTTP i HTTPS, do których nie zgłasza się żaden zainstalowany dodatek. Dodatek nadal musi mieć prawo łączenia się z tym hostem."
        }
        TextKey::AddonDetailWait => "Tempo pobierania szczegółów elementów",
        TextKey::MinimumDetailWait => "Minimalny czas oczekiwania na szczegóły",
        TextKey::MaximumDetailWait => "Maksymalny czas oczekiwania na szczegóły",
        TextKey::AddonDetailWaitHelp => {
            "Po każdej próbie pobrania szczegółów elementu ErsatzRS czeka nowo wylosowaną liczbę sekund z tego globalnego zakresu, zanim jakakolwiek lista będzie mogła ponownie użyć tego samego hosta dostawcy."
        }
        TextKey::AddonDetailWaitInvalid => {
            "Wprowadź dodatnią całkowitą liczbę sekund i upewnij się, że minimum nie przekracza maksimum."
        }
        TextKey::Addons => "Dodatki",
        TextKey::AddonOverview => "Przegląd",
        TextKey::AddonUpdates => "Aktualizacje",
        TextKey::AddonSources => "Źródła",
        TextKey::ManageAddonSources => "Zarządzaj źródłami",
        TextKey::AddonSetupRequired => "Wymaga konfiguracji",
        TextKey::ConfigureAddon => "Skonfiguruj",
        TextKey::ManageAddon => "Zarządzaj",
        TextKey::AllAddonSources => "Wszystkie źródła",
        TextKey::AddonLocalFile => "Plik lokalny",
        TextKey::AddonDefaults => "Ustawienia domyślne",
        TextKey::AddonJustChanged => "Ostatnia zmiana",
        TextKey::AddonUpdateAvailable => "Dostępna aktualizacja",
        TextKey::AddonMoreOptionsFor => "Więcej opcji dla",
        TextKey::AddonUpdatesAvailable => "Dostępne aktualizacje",
        TextKey::AddonInstalled => "Zainstalowany",
        TextKey::AddonInstallTitle => "Zainstaluj dodatek",
        TextKey::AddonUpdateTitle => "Zaktualizuj dodatek",
        TextKey::AddonEnableTitle => "Włącz dodatek",
        TextKey::AddonSetupTitle => "Skonfiguruj dodatek",
        TextKey::AddonManageTitle => "Zarządzaj dodatkiem",
        TextKey::AddonInstallComplete => "Instalacja zakończona",
        TextKey::AddonLater => "Później",
        TextKey::AddonUpdateHelp => "Po aktualizacji ErsatzRS ponownie włącza aktywny dodatek tylko wtedy, gdy nie wymaga on nowych uprawnień i pomyślnie przejdzie weryfikację.",
        TextKey::AddonEnableHelp => "ErsatzRS sprawdza ten dodatek przed włączeniem.",
        TextKey::AddonSetupHelp => "Zapisz wymagane ustawienia, aby kontynuować.",
        TextKey::AddonReviewAgain => "Odśwież i sprawdź ponownie",
        TextKey::AddonNotFound => "Nie znaleziono dodatku",
        TextKey::BackToAddons => "Wróć do dodatków",
        TextKey::AvailableVersion => "Dostępna wersja",
        TextKey::BrowseAddons => "Przeglądaj dodatki",
        TextKey::CheckForUpdates => "Sprawdź aktualizacje",
        TextKey::InstallFromFile => "Zainstaluj z pliku",
        TextKey::InstallRepositoryFromFile => "Zainstaluj repozytorium z pliku",
        TextKey::License => "Licencja",
        TextKey::UnknownSources => "Nieznane źródła",
        TextKey::UnknownSourcesHelp => {
            "Zezwala na dodatki z lokalnych checkoutów Git i plików ZIP. Dodatki działają z uprawnieniami użytkownika usługi ErsatzRS."
        }
        TextKey::Verified => "Zweryfikowany",
        TextKey::Unverified => "Niezweryfikowany",
        TextKey::Sideloaded => "Zainstalowany lokalnie",
        TextKey::GitCheckout => "Checkout Git",
        TextKey::FileZipLabel => "Plik ZIP",
        TextKey::FileInstallHelp => "Wybierz archiwum ZIP dodatku lub repozytorium, aby sprawdzić jego zawartość.",
        TextKey::FileReview => "Sprawdź plik",
        TextKey::FileTrustDecision => "Zezwolić na nieznane źródła na tym serwerze? Pozwoli to instalować dodatki z plików ZIP i lokalnych repozytoriów Git. Zezwalaj tylko na zaufane źródła.",
        TextKey::FileRepoReviewHelp => "Po dodaniu repozytorium możesz przejrzeć jego ofertę i wybrać dodatki do zainstalowania.",
        TextKey::FileRepoImported => "Dodano repozytorium. Przejrzyj ofertę i wybierz dodatek.",
        TextKey::FilePackageInstalled => "Zainstalowano pakiet. Sprawdź ustawienia przed włączeniem dodatku.",
        TextKey::FileAdvancedGit => "Zaawansowane: lokalne repozytoria Git",
        TextKey::FileGitHelp => "Sklonuj repozytoria do tego folderu na serwerze. Zaktualizuj je za pomocą Git, a następnie ponownie przeskanuj folder.",
        TextKey::FileCheckoutFolder => "Folder kopii roboczych na serwerze",
        TextKey::FileRescan => "Przeskanuj folder ponownie",
        TextKey::FileScanned => "Ponownie przeskanowano folder kopii roboczych.",
        TextKey::FileRemoveSource => "Usuń źródło",
        TextKey::FileRemoveHelp => "Źródło i jego oferta zostaną usunięte. Zainstalowane dodatki, ich ustawienia i zapisane dane zostaną zachowane.",
        TextKey::FileSourceRemoved => "Usunięto źródło. Zainstalowane dodatki i ich dane zostały zachowane.",
        TextKey::FileInvalid => "Wybierz poprawny plik ZIP dodatku lub repozytorium z jednym manifestem w katalogu głównym.",
        TextKey::FileMissing => "Najpierw wybierz plik ZIP.",
        TextKey::FileTooLarge => "Plik ZIP przekracza limit rozmiaru. Wybierz mniejszy pakiet.",
        TextKey::FileReviewExpired => "Czas na potwierdzenie upłynął. Wybierz plik ponownie.",
        TextKey::FileReviewConflict => "Źródło lub pakiet uległy zmianie. Sprawdź je ponownie przed potwierdzeniem.",
        TextKey::FileUnavailable => "Serwer nie mógł wykonać tej czynności. Sprawdź dziennik serwera i spróbuj ponownie.",
        TextKey::FileReviewBusy => "Trwa sprawdzanie innego pliku. Spróbuj ponownie za chwilę.",
        TextKey::OfficialSource => "Oficjalne repozytorium",
        TextKey::AdoptOfficialSource => "Użyj oficjalnego repozytorium",
        TextKey::OfficialSourceAdoptHelp => "Użyj katalogu dołączonego do ErsatzRS lub ostatnio pobranego, jeśli jest nowszy. Zainstalowane dodatki, ustawienia i dane zostaną zachowane.",
        TextKey::OfficialLastDownloaded => "Ostatnio pobrany katalog",
        TextKey::OfficialSourceOwnedHelp => "Lokalne źródło już używa tego identyfikatora repozytorium. Po przełączeniu jego oferta zostanie zastąpiona ofertą z oficjalnego katalogu. Pliki lokalne zostaną zachowane.",
        TextKey::OfficialSourceRemovalHelp => "Usunąć oficjalny katalog z tego profilu? Zainstalowane dodatki, ustawienia i dane pozostaną dostępne.",
        TextKey::OfficialSourcePending => "Nie udało się przygotować oficjalnego katalogu. Sprawdź, czy wszystkie pliki wydania są dostępne, i uruchom serwer ponownie.",
        TextKey::OfficialSourceChanged => "Źródło zostało zmienione. Sprawdź jego aktualny stan i spróbuj ponownie.",
        TextKey::OfficialSourceConflict => "Oficjalny katalog koliduje z zapisanym katalogiem lub ofertą bieżącego źródła. Przed przełączeniem sprawdź bieżące źródło.",
        TextKey::OfficialSourceFailed => "Nie udało się zmienić repozytorium. Sprawdź dziennik serwera i spróbuj ponownie.",
        TextKey::OfficialCatalogBundled => "Dołączone do ErsatzRS",
        TextKey::OfficialCatalogDownloaded => "Pobrane",
        TextKey::OfficialAutoLabel => "Automatycznie aktualizuj to repozytorium",
        TextKey::OfficialAutoHelp => "Nowe oferty pojawiają się automatycznie. Ty decydujesz, kiedy aktualizować zainstalowane dodatki.",
        TextKey::OfficialLastAttempt => "Ostatnia próba sprawdzenia",
        TextKey::OfficialLastSuccess => "Ostatnie pomyślne sprawdzenie",
        TextKey::OfficialNextCheck => "Następne zaplanowane sprawdzenie",
        TextKey::OfficialChecking => "Sprawdzanie aktualizacji…",
        TextKey::OfficialCheckQueued => "Sprawdzenie czeka w kolejce.",
        TextKey::OfficialCheckRequested => "Zlecono sprawdzenie aktualizacji.",
        TextKey::OfficialCheckFailed => "Ostatnie sprawdzenie nie powiodło się. Poprzedni katalog jest nadal dostępny.",
        TextKey::OfflineBundle => "Pakiet offline",
        TextKey::LegacyUnmanaged => "Starszy katalog · niezarządzany",
        TextKey::AdoptAddonSource => "Użyj tego źródła",
        TextKey::LegacyAdoptionHelp => {
            "Zainstalowany dodatek zostanie powiązany z wybranym źródłem. Ustawienia i dane zostaną zachowane."
        }
        TextKey::Enabled => "Włączony",
        TextKey::Disabled => "Wyłączony",
        TextKey::Source => "Źródło",
        TextKey::ViewSourceCode => "Zobacz kod źródłowy",
        TextKey::Version => "Wersja",
        TextKey::NextVersion => "Wersja silnika Next",
        TextKey::NoAddonsMatch => "Żaden dodatek nie pasuje do tych filtrów.",
        TextKey::AddonsUpToDate => "Wszystko jest aktualne.",
        TextKey::AddonRepositories => "Repozytoria dodatków",
        TextKey::AvailableAddons => "Dostępne dodatki",
        TextKey::InstalledAddons => "Zainstalowane dodatki",
        TextKey::AddRepository => "Dodaj repozytorium",
        TextKey::LastRefresh => "Ostatnie skanowanie",
        TextKey::NeverRefreshed => "Nigdy",
        TextKey::ChooseFile => "Wybierz plik…",
        TextKey::NoFileSelected => "Nie wybrano pliku",
        TextKey::EditRepository => "Edytuj repozytorium",
        TextKey::OfficialRepositoryProtected => "Oficjalnego repozytorium nie można usunąć.",
        TextKey::UnknownSourcesRequired => "Najpierw włącz nieznane źródła.",
        TextKey::NoRepositories => {
            "Nie znaleziono lokalnych repozytoriów. Sklonuj repozytorium do powyższego folderu checkoutu, a następnie odśwież."
        }
        TextKey::AddonPackage => "Pakiet dodatku",
        TextKey::RepositoryPackage => "Pakiet repozytorium",
        TextKey::NoSigningKeyPinned => "Nie przypięto publicznego klucza podpisu.",
        TextKey::RepositoryUrl => "Adres URL repozytorium",
        TextKey::PublicSigningKey => "Publiczny klucz podpisu",
        TextKey::DeploymentManagedRepositories => {
            "Repozytoria są zarządzane przez konfigurację wdrożenia."
        }
        TextKey::Refresh => "Odśwież",
        TextKey::Install => "Zainstaluj",
        TextKey::UpdateAddon => "Zaktualizuj",
        TextKey::Uninstall => "Odinstaluj",
        TextKey::Configuration => "Konfiguracja",
        TextKey::SecretReference => "Odwołanie do sekretu",
        TextKey::EnvironmentVariable => "Zmienna środowiskowa",
        TextKey::SecretFile => "Plik sekretu",
        TextKey::Incompatible => "Niezgodny",
        TextKey::PackageUnavailable => "Pakiet niedostępny",
        TextKey::Official => "Oficjalne",
        TextKey::ThirdParty => "Repozytorium zewnętrzne",
        TextKey::Permissions => "Uprawnienia",
        TextKey::Capabilities => "Możliwości",
        TextKey::Dependencies => "Zależności",
        TextKey::Optional => "Opcjonalne",
        TextKey::MediaReadAccess => "Dostęp do odczytu multimediów",
        TextKey::ExternalCommands => "Polecenia zewnętrzne",
        TextKey::ThirdPartyRepositoryWarning => {
            "Wczytuj tylko zaufane lokalne repozytoria i pliki ZIP; dodatki działają jako konto usługi ErsatzRS."
        }
        TextKey::AddCustomResolution => "Dodaj niestandardową rozdzielczość",
        TextKey::AddBlock => "Dodaj blok",
        TextKey::AddBlockGroup => "Dodaj grupę bloków",
        TextKey::AddBlockItem => "Dodaj element bloku",
        TextKey::AddBlockToTemplate => "Dodaj blok do szablonu",
        TextKey::AddCollection => "Dodaj kolekcję",
        TextKey::AddContent => "Dodaj zawartość",
        TextKey::AddFailed => "Dodawanie nie powiodło się",
        TextKey::AddMultiCollection => "Dodaj multi-kolekcję",
        TextKey::AddPlaylist => "Dodaj playlistę",
        TextKey::AddPlaylistGroup => "Dodaj grupę playlist",
        TextKey::AddPlaylistItem => "Dodaj element playlisty",
        TextKey::AddRerunCollection => "Dodaj kolekcję powtórek",
        TextKey::AddTemplate => "Dodaj szablon",
        TextKey::AddTemplateGroup => "Dodaj grupę szablonów",
        TextKey::AddAddonMediaList => "Dodaj listę add-on",
        TextKey::AddToCollection => "Dodaj do kolekcji",
        TextKey::AddToEllipsis => "Dodaj do ...",
        TextKey::AddToPlaylist => "Dodaj do playlisty",
        TextKey::AddToSchedule => "Dodaj do harmonogramu",
        TextKey::Actions => "Akcje",
        TextKey::All => "Wszystkie",
        TextKey::AreYouSureDelete => "Czy na pewno usunąć {name}?",
        TextKey::Actors => "Obsada",
        TextKey::Artist => "Artysta",
        TextKey::ArtistNotFound => "Nie znaleziono artysty",
        TextKey::AfterDurationEnd => "Po końcu czasu trwania",
        TextKey::AutomaticRefresh => "Automatyczne odświeżanie",
        TextKey::AddonDeliveryMode => "Dostarczanie",
        TextKey::AddonDeliveryStream => "Strumieniowanie",
        TextKey::AddonDeliveryDownloadAhead => "Pobierz wcześniej",
        TextKey::AddonDeliveryNewVideos => "Pobierz wcześniej — tylko nowe filmy",
        TextKey::AddonDeliveryHelp => "Zmiany obowiązują po następnej publikacji. Pobierane są tylko filmy zaimportowane po raz pierwszy po zapisanej dacie granicznej; znane wcześniej filmy są strumieniowane. Ponowne włączenie tego trybu ustala nową datę graniczną. Wcześniej można pobierać tylko materiały o skończonym czasie trwania. Materiały na żywo oraz materiały o nieznanym czasie trwania są nadal strumieniowane.",
        TextKey::AddonDeliveryUnavailable => "Pobieranie wymaga zgodnego, włączonego dodatku i materiałów o skończonym czasie trwania.",
        TextKey::AddonSelectionInitialReview => "Wybierz przed pierwszą publikacją",
        TextKey::AddonSelectionInitialReviewHelp => "Najpierw importuj tylko przegląd. Sprawdź i zapisz wybór przed pobraniem mediów lub publikacją listy.",
        TextKey::AddonSelectionReviewRequired => "Sprawdź i zapisz początkowy wybór. Automatyczna publikacja i pobieranie mediów czekają.",
        TextKey::AddonSelectionEvaluatedAt => "Ostatnia ocena wyboru",
        TextKey::AddonSelection => "Wybór kroczący",
        TextKey::AddonSelectionHelp => "Puste limity dopuszczają każdą wartość. Terminy są wyszukiwane w tytule bez rozróżniania wielkości liter. Przypięte pozycje pomijają filtry i nie liczą się do N najnowszych. Zarchiwizowane pliki pozostają zachowane.",
        TextKey::AddonSelectionEnabled => "Włącz filtry wyboru",
        TextKey::AddonSelectionPause => "Wstrzymaj automatyczne sprawdzanie",
        TextKey::AddonSelectionAge => "Maksymalny wiek (dni)",
        TextKey::AddonSelectionNewest => "Najnowsze pozycje (bez przypiętych)",
        TextKey::AddonSelectionMinimum => "Minimalny czas (sekundy)",
        TextKey::AddonSelectionMaximum => "Maksymalny czas (sekundy)",
        TextKey::AddonSelectionInclude => "Terminy tytułu do uwzględnienia (jeden w wierszu)",
        TextKey::AddonSelectionExclude => "Terminy tytułu do wykluczenia (jeden w wierszu)",
        TextKey::AddonSelectionActive => "Aktywny wybór",
        TextKey::AddonSelectionArchived => "Zarchiwizowany wybór",
        TextKey::AddonSelectionPreviewHelp => "Podgląd nie publikuje ani nie pobiera. Tabela pokazuje do 100 pozycji; wszystkie decyzje są liczone. Zapisz stosuje sprawdzone filtry przez istniejącą usługę.",
        TextKey::AddonSelectionManual => "Wybór ręczny",
        TextKey::AddonSelectionBatch => "Wybór według identyfikatora dostawcy",
        TextKey::AddonSelectionBatchHelp => "Wklej po jednym identyfikatorze dostawcy w każdym wierszu. Poniższe przyciski od razu zastosują wybór do wszystkich podanych identyfikatorów. Pozostałe ustawienia i pierwszy wybór zapisz osobno.",
        TextKey::AddonSelectionBatchInvalid => "Nie zmieniono żadnych pozycji. Wpisz od 1 do 10 000 unikatowych identyfikatorów dostawcy z tej listy, po jednym w wierszu. Wielkość liter ma znaczenie.",
        TextKey::AddonSelectionPinned => "Przypięta",
        TextKey::AddonSelectionExcluded => "Ręcznie wykluczona",
        TextKey::AddonSelectionAutomatic => "Stosuj filtry wyboru",
        TextKey::AddonSelectionCutoff => "Efektywna granica wieku materiału",
        TextKey::AddonSelectionMissingDate => "Brak daty publikacji",
        TextKey::AddonSelectionFutureDate => "Data publikacji w przyszłości",
        TextKey::AddonSelectionTooOld => "Poza zakresem wieku",
        TextKey::AddonSelectionMissingDuration => "Brak czasu trwania",
        TextKey::AddonSelectionTooShort => "Poniżej minimalnego czasu",
        TextKey::AddonSelectionTooLong => "Powyżej maksymalnego czasu",
        TextKey::AddonSelectionTitleNotIncluded => "Brak pasującego terminu do uwzględnienia",
        TextKey::AddonSelectionTitleExcluded => "Pasuje termin do wykluczenia",
        TextKey::AddonSelectionNewestLimit => "Poza N najnowszych",
        TextKey::AddonSelectionInvalid => "Sprawdź limity i terminy lub odśwież po równoczesnej zmianie.",
        TextKey::AddonDeliveryCutoff => "Data graniczna nowych filmów",
        TextKey::AddonDeliveryFreshCutoff => "Nowa data graniczna zostanie ustalona przy zapisie.",
        TextKey::AdaptiveRefreshUnavailable => {
            "Odświeżanie adaptacyjne jest niedostępne, ponieważ ten dodatek nie obsługuje już sprawdzania źródła. Wybierz inną częstotliwość, aby wznowić automatyczne odświeżanie."
        }
        TextKey::RefreshPublicationPolicy => "Publikacja po odświeżeniu",
        TextKey::RefreshPublicationReview => "Sprawdzaj każde odświeżenie",
        TextKey::RefreshPublicationAutomatic => "Automatycznie stosuj zapisane zmiany",
        TextKey::RefreshPublicationPolicyHelp => "Importy, aktualizacje, metadane i zapisane zmiany są stosowane automatycznie.",
        TextKey::AutoPublicationHeld => "Automatyczne przetwarzanie wymaga uwagi",
        TextKey::PreparationWorkerUnavailable => {
            "Proces przygotowywania multimediów jest niedostępny. Uruchom ponownie serwer przed ponowną próbą przygotowania."
        }
        TextKey::PreparationProcessRecoveryRequired => {
            "Przygotowanie multimediów wymaga odzyskania stanu procesów. Przed odzyskaniem zarezerwowanego miejsca i ponowieniem przygotowania upewnij się, że poprzednie procesy dostawcy zostały zatrzymane."
        }
        TextKey::AutoPublicationBaselineUnavailable => "Brak opublikowanej wersji bazowej.",
        TextKey::AutoPublicationExistingChanges => "Istniejące elementy zostały zmienione.",
        TextKey::AutoPublicationConflicts => {
            "Konflikty metadanych lub zamienników wymagają sprawdzenia."
        }
        TextKey::AutoPublicationRemovals => "Elementy zostały usunięte.",
        TextKey::AutoPublicationRestricted => "Niektóre dodatki mają ograniczenia dostępu.",
        TextKey::AutoPublicationUnavailable => "Niektóre dodatki są niedostępne.",
        TextKey::AutoPublicationOptionsChanged => "Opcje publikacji zostały zmienione.",
        TextKey::AutoPublicationPreparationFailed => "Przygotowanie publikacji nie powiodło się.",
        TextKey::AutoPublicationConcurrentChange => "Lista zmieniła się podczas przygotowania.",
        TextKey::RefreshCadenceAdaptive => "Adaptacyjnie",
        TextKey::RefreshCadenceDaily => "Codziennie",
        TextKey::RefreshCadenceWeekly => "Co tydzień",
        TextKey::RefreshCadenceMonthly => "Co miesiąc",
        TextKey::RefreshCadenceYearly => "Co rok",
        TextKey::RefreshCadenceNever => "Nigdy",
        TextKey::LastSuccessfulRefresh => "Ostatnie udane odświeżenie",
        TextKey::NextScheduledRefresh => "Następne zaplanowane odświeżenie",
        TextKey::RefreshRetryAt => "Ponowna próba możliwa od",
        TextKey::Back => "Wstecz",
        TextKey::BackToSettings => "Wróć do ustawień",
        TextKey::BackToArtists => "Wróć do artystów",
        TextKey::BackToCollections => "Wróć do kolekcji",
        TextKey::BackToMovies => "Wróć do filmów",
        TextKey::BackToOtherVideos => "Wróć do innych wideo",
        TextKey::BackToTvShows => "Wróć do seriali",
        TextKey::BeforeDurationEnd => "Przed końcem czasu trwania",
        TextKey::BackToTemplates => "Wróć do szablonów",
        TextKey::Block => "Blok",
        TextKey::BlockGroup => "Grupa bloków",
        TextKey::BlockCannotBeMoved => {
            "Nie można przenieść bloku w to miejsce, ponieważ nakładałby się albo przekraczał północ."
        }
        TextKey::BlockCopied => "Blok został skopiowany.",
        TextKey::BlockCreated => "Blok został utworzony.",
        TextKey::BlockDeleted => "Blok został usunięty.",
        TextKey::BlockGroupCreated => "Grupa bloków została utworzona.",
        TextKey::BlockGroupDeleted => "Grupa bloków została usunięta.",
        TextKey::BlockGroupName => "Nazwa grupy bloków",
        TextKey::BlockGroups => "Grupy bloków",
        TextKey::BlockItem => "Element bloku",
        TextKey::BlockItems => "Elementy bloku",
        TextKey::BlockName => "Nazwa bloku",
        TextKey::BlockNotFound => "Nie znaleziono bloku.",
        TextKey::BlockPreviewFailed => {
            "Nie udało się wygenerować podglądu bloku. Sprawdź elementy bloku i spróbuj ponownie."
        }
        TextKey::Blocks => "Bloki",
        TextKey::BlockToRemove => "Blok do usunięcia",
        TextKey::BlockWillNotFit => {
            "Blok nie zmieści się o wybranym czasie rozpoczęcia ani później."
        }
        TextKey::Cancel => "Anuluj",
        TextKey::Clear => "Wyczyść",
        TextKey::Available => "Dostępne",
        TextKey::UnknownAvailability => "Nieznane",
        TextKey::LocalReplacement => "Lokalny zamiennik",
        TextKey::NoReplacement => "Brak zamiennika",
        TextKey::InvalidReplacement => "Nieprawidłowy zamiennik",
        TextKey::Channels => "Kanały",
        TextKey::ChannelsDescription => "Zarządzaj kanałami telewizyjnymi, ich logo i powiązanymi profilami FFmpeg.",
        TextKey::Close => "Zamknij",
        TextKey::Collections => "Kolekcje",
        TextKey::CollectionDeleted => "Kolekcja została usunięta.",
        TextKey::CollectionSaved => "Kolekcja została zapisana.",
        TextKey::SaveCollection => "Zapisz kolekcję",
        TextKey::ComputingPreview => "Obliczanie podglądu...",
        TextKey::Confirm => "Potwierdź",
        TextKey::ConfirmDelete => "Potwierdź usunięcie",
        TextKey::CommentaryTracks => "Ścieżki komentarza",
        TextKey::Content => "Zawartość",
        TextKey::ContentVariantAcoustic => "Akustyczne",
        TextKey::ContentVariantAlternateVersion => "Wersja",
        TextKey::ContentVariantBehindTheScenes => "Za kulisami",
        TextKey::ContentVariantDeletedScene => "Scena usunięta",
        TextKey::ContentVariantDirectorsCut => "Wersja reżyserska",
        TextKey::ContentVariantExtended => "Rozszerzone",
        TextKey::ContentVariantExtra => "Dodatek",
        TextKey::ContentVariantFeaturette => "Featurette",
        TextKey::ContentVariantInterview => "Wywiad",
        TextKey::ContentVariantLive => "Na żywo",
        TextKey::ContentVariantOfficialVideo => "Oficjalne wideo",
        TextKey::ContentVariantOther => "Inne",
        TextKey::ContentVariantRemaster => "Remaster",
        TextKey::ContentVariantRemix => "Remiks",
        TextKey::ContentVariantScene => "Scena",
        TextKey::ContentVariantSearchHelp => {
            "Tokeny wariantów: content_kind:extra, content_kind:alternate_version, sub_kind:featurette, sub_kind:unplugged, parent_title:\"Tytuł filmu\", audio_title:commentary, subtitle_title:commentary, has_commentary:true"
        }
        TextKey::ContentVariantShort => "Krótki materiał",
        TextKey::ContentVariantSpecialFeatures => "Dodatki / materiały specjalne",
        TextKey::ContentVariantTrailer => "Zwiastun",
        TextKey::ContentVariantUnplugged => "Unplugged",
        TextKey::ContentVariantVersions => "Wersje",
        TextKey::ContentRatings => "Klasyfikacje treści",
        TextKey::CustomResolutionHeight => "Wysokość niestandardowej rozdzielczości",
        TextKey::CustomResolutionWidth => "Szerokość niestandardowej rozdzielczości",
        TextKey::CustomResolutions => "Niestandardowe rozdzielczości",
        TextKey::Dark => "Ciemny",
        TextKey::DaysToBuild => "Dni do zbudowania",
        TextKey::AddBreakContent => "Dodaj zawartość przerwy",
        TextKey::AddDeco => "Dodaj dekorację",
        TextKey::AddDecoGroup => "Dodaj grupę dekoracji",
        TextKey::AddDecoTemplate => "Dodaj szablon dekoracji",
        TextKey::AddDecoTemplateGroup => "Dodaj grupę szablonów dekoracji",
        TextKey::AtChapterMarkers => "Przy znacznikach rozdziałów",
        TextKey::BackToDecos => "Wróć do dekoracji",
        TextKey::BackToDecoTemplates => "Wróć do szablonów dekoracji",
        TextKey::BetweenBlockItems => "Między elementami bloku",
        TextKey::BlockFinish => "Koniec bloku",
        TextKey::BlockStart => "Początek bloku",
        TextKey::BreakContent => "Zawartość przerwy",
        TextKey::BreakContentBody => {
            "Zawartość przerwy może odtwarzać określone elementy (za pomocą playlist) i dopełniać bloki do pełnego skonfigurowanego czasu trwania."
        }
        TextKey::BreakContentItem => "Element zawartości przerwy",
        TextKey::BreakContentMode => "Tryb zawartości przerwy",
        TextKey::DeadAirFallback => "Awaryjne wypełnienie ciszy",
        TextKey::DeadAirFallbackBody => {
            "Gdy nie znaleziono elementu emisji dla bieżącego czasu, jeden element zostanie losowo wybrany z tej kolekcji, zapętlony i przycięty dokładnie do początku następnego elementu emisji. Zastępuje to obraz Kanał jest offline, który w innym przypadku byłby wyświetlany."
        }
        TextKey::DeadAirFallbackCollectionType => "Typ kolekcji awaryjnego wypełnienia ciszy",
        TextKey::DeadAirFallbackMode => "Tryb awaryjnego wypełnienia ciszy",
        TextKey::Deco => "Dekoracja",
        TextKey::DecoCannotBeAdded => {
            "Nie można dodać dekoracji, ponieważ nakładałaby się lub przekroczyłaby północ."
        }
        TextKey::DecoCannotBeMoved => {
            "Nie można przenieść dekoracji w to miejsce, ponieważ nakładałaby się lub przekroczyłaby północ."
        }
        TextKey::DecoCreated => "Dekoracja została utworzona.",
        TextKey::DecoDeleted => "Dekoracja została usunięta.",
        TextKey::DecoGroup => "Grupa dekoracji",
        TextKey::DecoGroupCreated => "Grupa dekoracji została utworzona.",
        TextKey::DecoGroupDeleted => "Grupa dekoracji została usunięta.",
        TextKey::DecoGroupName => "Nazwa grupy dekoracji",
        TextKey::DecoGroups => "Grupy dekoracji",
        TextKey::DecoName => "Nazwa dekoracji",
        TextKey::DecoNotFound => "Nie znaleziono dekoracji.",
        TextKey::DecoSaved => "Dekoracja została zapisana.",
        TextKey::Decos => "Dekoracje",
        TextKey::DecoTemplate => "Szablon dekoracji",
        TextKey::DecoTemplateCreated => "Szablon dekoracji został utworzony.",
        TextKey::DecoTemplateDeleted => "Szablon dekoracji został usunięty.",
        TextKey::DecoTemplateGroup => "Grupa szablonów dekoracji",
        TextKey::DecoTemplateGroupCreated => "Grupa szablonów dekoracji została utworzona.",
        TextKey::DecoTemplateGroupDeleted => "Grupa szablonów dekoracji została usunięta.",
        TextKey::DecoTemplateGroupName => "Nazwa grupy szablonów dekoracji",
        TextKey::DecoTemplateGroups => "Grupy szablonów dekoracji",
        TextKey::DecoTemplateName => "Nazwa szablonu dekoracji",
        TextKey::DecoTemplateNotFound => "Nie znaleziono szablonu dekoracji.",
        TextKey::DecoTemplateSaved => "Szablon dekoracji został zapisany.",
        TextKey::AddDecoToTemplate => "Dodaj dekorację do szablonu",
        TextKey::DecoToRemove => "Dekoracja do usunięcia",
        TextKey::DefaultFiller => "Domyślne wypełnienie",
        TextKey::DefaultFillerBody => {
            "Po zaplanowaniu wszystkich bloków drugi przebieg wypełni niezaplanowany czas losowymi elementami z tej kolekcji."
        }
        TextKey::DefaultFillerCollectionType => "Typ kolekcji domyślnego wypełnienia",
        TextKey::DefaultFillerMode => "Tryb domyślnego wypełnienia",
        TextKey::DeleteDeco => "Usuń dekorację",
        TextKey::DeleteDecoGroup => "Usuń grupę dekoracji",
        TextKey::DeleteDecoTemplate => "Usuń szablon dekoracji",
        TextKey::DeleteDecoTemplateGroup => "Usuń grupę szablonów dekoracji",
        TextKey::Disable => "Wyłącz",
        TextKey::EditDeco => "Edytuj dekorację",
        TextKey::EditDecoTemplate => "Edytuj szablon dekoracji",
        TextKey::GraphicsElementsMode => "Tryb elementów graficznych",
        TextKey::Inherit => "Dziedzicz",
        TextKey::Merge => "Scal",
        TextKey::NoDecosFound => "Nie znaleziono dekoracji.",
        TextKey::NoDecoTemplatesFound => "Nie znaleziono szablonów dekoracji.",
        TextKey::Override => "Nadpisz",
        TextKey::RemoveBreakContent => "Usuń zawartość przerwy",
        TextKey::RemoveDecoFromTemplate => "Usuń dekorację z szablonu",
        TextKey::Replace => "Zastąp",
        TextKey::SavedDecos => "Zapisane dekoracje",
        TextKey::SavedDecoTemplates => "Zapisane szablony dekoracji",
        TextKey::SearchForDecos => "Szukaj dekoracji",
        TextKey::SearchForDecoTemplates => "Szukaj szablonów dekoracji",
        TextKey::TrimToFit => "Przytnij do dopasowania",
        TextKey::UseGraphicsElementsDuringFiller => {
            "Używaj elementów graficznych podczas wypełnienia"
        }
        TextKey::UseWatermarkDuringFiller => "Używaj znaku wodnego podczas wypełnienia",
        TextKey::WatermarkMode => "Tryb znaku wodnego",
        TextKey::DecoTemplates => "Szablony dekoracji",
        TextKey::DefaultFfmpegProfile => "Domyślny profil FFmpeg",
        TextKey::DefaultFfmpegProfileHelp => {
            "Profil FFmpeg używany podczas tworzenia nowych kanałów"
        }
        TextKey::DefaultMinimumLogLevel => "Domyślny minimalny poziom logów",
        TextKey::DefaultMpegTsScript => "Domyślny skrypt MPEG-TS",
        TextKey::DefaultMpegTsScriptHelp => "Wybierz wbudowane wyjście dla teletekstu tworzonego w ErsatzRS. Skrypty sterują własnym wyjściem.",
        TextKey::BuiltInMpegTsWrapper => "Wbudowane wyjście MPEG-TS",
        TextKey::Decorations => "Dekoracje",
        TextKey::Debug => "Debug",
        TextKey::Delete => "Usuń",
        TextKey::DeleteAll => "Usuń wszystko",
        TextKey::DeleteBlock => "Usuń blok",
        TextKey::DeleteBlockGroup => "Usuń grupę bloków",
        TextKey::AddFillerPreset => "Dodaj szablon wypełniacza",
        TextKey::DeleteCustomResolution => "Usuń niestandardową rozdzielczość",
        TextKey::DeleteCollection => "Usuń kolekcję",
        TextKey::DeleteFillerPreset => "Usuń szablon wypełniacza",
        TextKey::DeleteMultiCollection => "Usuń multi-kolekcję",
        TextKey::DeletePlaylist => "Usuń playlistę",
        TextKey::DeletePlaylistGroup => "Usuń grupę playlist",
        TextKey::DeleteRerunCollection => "Usuń kolekcję powtórek",
        TextKey::DeleteTemplate => "Usuń szablon",
        TextKey::DeleteTemplateGroup => "Usuń grupę szablonów",
        TextKey::DeleteAddonMediaList => "Usuń listę add-on",
        TextKey::DisabledCollectionsAlreadyPresent => {
            "Wyłączone kolekcje są już obecne w tej multi-kolekcji"
        }
        TextKey::EmptyTrash => "Opróżnij kosz",
        TextKey::ExtractEmbeddedSubtitles => "Wyodrębnij osadzone napisy tekstowe",
        TextKey::ErasedPlayoutItemsAndHistory => "Usunięto elementy emisji i historię.",
        TextKey::EraseFailed => "Usuwanie nie powiodło się",
        TextKey::EraseItemsAndHistory => "Usuń elementy i historię",
        TextKey::ErasePlayoutItemsAndHistoryConfirm => {
            "Spowoduje to usunięcie wszystkich elementów emisji i historii dla tej emisji sekwencyjnej. Kontynuować?"
        }
        TextKey::Episode => "Odcinek",
        TextKey::FanArt => "fanart",
        TextKey::Ffmpeg => "FFmpeg",
        TextKey::FileNotFound => "Nie znaleziono pliku",
        TextKey::Finish => "Koniec",
        TextKey::Fatal => "Krytyczny",
        TextKey::FfmpegPath => "Ścieżka FFmpeg",
        TextKey::FfmpegPathHelp => "Pełna ścieżka do pliku wykonywalnego ffmpeg",
        TextKey::FfmpegProfiles => "Profile FFmpeg",
        TextKey::FfprobePath => "Ścieżka FFprobe",
        TextKey::FfprobePathHelp => "Pełna ścieżka do pliku wykonywalnego ffprobe",
        TextKey::FillerPreset => "Szablon wypełniacza",
        TextKey::FillerPresetActionFailed => "Akcja szablonu wypełniacza nie powiodła się.",
        TextKey::FillerPresetCouldNotBeSaved => {
            "Nie można zapisać szablonu wypełniacza. Sprawdź wartości formularza i spróbuj ponownie."
        }
        TextKey::FillerPresetDeleted => "Szablon wypełniacza został usunięty.",
        TextKey::FillerPresetExpressionHelp => {
            "Dla wypełniacza śródemisji dodawaj wypełniacz tylko wtedy, gdy to wyrażenie jest prawdziwe dla danego punktu śródemisji."
        }
        TextKey::FillerPresetSaved => "Szablon wypełniacza został zapisany.",
        TextKey::FillerPresets => "Szablony wypełniaczy",
        TextKey::Flags => "Flagi",
        TextKey::GlobalFallbackFiller => "Globalny wypełniacz awaryjny",
        TextKey::GlobalWatermark => "Globalny znak wodny",
        TextKey::LocalLibraryNotFound => "Nie znaleziono lokalnej biblioteki {id}",
        TextKey::NewLocalLibrary => "Nowa biblioteka lokalna",
        TextKey::NewChannel => "Nowy kanał",
        TextKey::HealthDatabaseMigration => "Migracja bazy danych",
        TextKey::HealthDatabaseMigrationChecksum => "Suma kontrolna migracji bazy danych",
        TextKey::HealthDowngrade => "Powrót do starszej wersji ErsatzTV",
        TextKey::HealthDynamicText => "Grafika z dynamicznym tekstem",
        TextKey::HealthEmptySchedule => "Pusty harmonogram",
        TextKey::HealthEpisodeMetadata => "Metadane odcinków",
        TextKey::HealthFfmpegCapabilities => "Możliwości FFmpeg",
        TextKey::HealthFfmpegReports => "Raporty FFmpeg",
        TextKey::HealthFfmpegVersion => "Wersja FFmpeg",
        TextKey::HealthHardwareGraph => "Sprzętowa obsługa grafów filtrów",
        TextKey::HealthJukeboxRequests => "Życzenia do szafy grającej wideo",
        TextKey::HealthLocalTv => "Identyfikacja lokalnych programów telewizyjnych",
        TextKey::HealthMirrorChannels => "Kanały lustrzane",
        TextKey::HealthMovieMetadata => "Metadane filmów",
        TextKey::HealthPinnedStreams => "Wybór przypiętych strumieni",
        TextKey::HealthProviderConnectivity => "Połączenie z dostawcami",
        TextKey::HealthRemoteAddonReadiness => "Gotowość dodatków do zdalnych strumieni",
        TextKey::HealthRemoteScheduleCompatibility => "Zgodność harmonogramów ze zdalnymi strumieniami",
        TextKey::HealthSearchProjection => "Dane w indeksie wyszukiwania",
        TextKey::HealthSourceOrientation => "Orientacja materiału źródłowego",
        TextKey::HealthSqliteDefaults => "Domyślne ustawienia połączeń SQLite",
        TextKey::HealthTsduck => "Diagnostyka MPEG-TS za pomocą TSDuck",
        TextKey::HealthVaapiDevice => "Urządzenie VAAPI",
        TextKey::HealthZeroDuration => "Zerowy czas trwania",
        TextKey::HealthSqliteDefaultsOk => "Połączenia SQLite używają kluczy obcych, 30-sekundowego czasu oczekiwania na blokadę, dziennika WAL i poziomu synchronizacji NORMAL.",
        TextKey::HealthSearchProjectionOk => "Indeks wyszukiwania zawiera pola wariantu treści, powiązania z elementem nadrzędnym i tytułu strumienia.",
        TextKey::TroubleshootingSettingsFor => "Ustawienia · {subject}",
        TextKey::TeletextDiagnosticCandidate => "kandydat {index}",
        TextKey::TeletextDiagnosticInvocation => "wywołanie {index}",
        TextKey::TeletextOpenPage => "Otwórz stronę",
        TextKey::GoHome => "Strona główna",
        TextKey::HdHomeRun => "HDHomeRun",
        TextKey::HealthChecks => "Diagnostyka",
        TextKey::Height => "Wysokość",
        TextKey::HlsDirectOutputFormat => "Bezpośredni format wyjściowy HLS",
        TextKey::HlsSegmenterIdleTimeout => "Limit bezczynności segmentera HLS",
        TextKey::HlsSegmenterIdleTimeoutHelp => {
            "Liczba sekund dalszego transkodowania kanału, gdy żaden klient nie wysyła żądań"
        }
        TextKey::HlsSegmenterInitialSegmentCount => "Początkowa liczba segmentów HLS",
        TextKey::HlsSegmenterInitialSegmentCountHelp => "Czeka na początkowe segmenty po 4 sekundy przed odtwarzaniem. Wartości poniżej 3 używają 3. Większe liczby opóźniają start i mogą ograniczyć buforowanie. Next używa najwyżej 10 segmentów.",

        TextKey::SetupTitle => "Konfiguracja ErsatzRS",
        TextKey::SetupWelcome => "Wybierz język serwera. Następnie wybierz sposób konfiguracji ErsatzRS.",
        TextKey::SetupResume => "Wznów konfigurację",
        TextKey::SetupReturn => "Wróć do konfiguracji",
        TextKey::SetupInstallation => "Typ instalacji",
        TextKey::SetupConfigure => "Konfiguracja",
        TextKey::SetupNew => "Nowa instalacja",
        TextKey::SetupNewHint => "Dodaj lokalne biblioteki lub połącz się z serwerem multimediów.",
        TextKey::SetupFolder => "Wpisz pełne ścieżki widoczne na serwerze. Dodaj każdą bibliotekę osobno.",
        TextKey::SetupRemote => "Połącz z serwerem multimediów",
        TextKey::SetupRemoteHint => "Otwórz dostawcę, aby nawiązać połączenie i wybrać biblioteki. Następnie wybierz Wróć do konfiguracji.",
        TextKey::SetupImport => "Import z ErsatzTV/Tunarr",
        TextKey::SetupImportHint => "Użyj dotychczasowych źródeł i zgodnych grafik. Import całej bazy danych jest niedostępny.",
        TextKey::SetupImportHelp => "Ponownie połącz foldery lub serwery. Aby zaimportować element graficzny ErsatzTV, wklej jego YAML w edytorze i wybierz Importuj. Kanały i harmonogramy trzeba utworzyć osobno.",
        TextKey::SetupRestore => "Przywróć lub napraw poprzednią instalację ErsatzRS",
        TextKey::SetupRestoreHint => "Sprawdź ten serwer lub przywróć kopię zapasową offline. Ta strona nie zastępuje danych.",
        TextKey::SetupStop => "Sprawdź aktywną bazę danych i katalog danych. Zatrzymaj ErsatzRS przed kopiowaniem i zachowaj bieżące pliki osobno.",
        TextKey::SetupCopy => "Przywróć spójną kopię bazy danych, katalogu danych, konfiguracji i własnych skryptów. Przywróć odwołania do sekretów i sprawdź prawa dostępu.",
        TextKey::SetupRestart => "Uruchom ponownie ErsatzRS i sprawdź stan systemu oraz dzienniki. Jeśli serwer już działa, zacznij od tych kontroli.",
        TextKey::SetupLoadFailed => "Nie udało się wczytać konfiguracji. Odśwież stronę lub sprawdź stan systemu.",
        TextKey::SetupBegin => "Zapisz i kontynuuj",
        TextKey::SetupSkip => "Skonfiguruj później",
        TextKey::SetupScan => "Dodaj i przeskanuj",
        TextKey::SetupChanged => "Konfiguracja się zmieniła. Sprawdź bieżący krok przed kontynuowaniem.",
        TextKey::SetupInvalid => "Wpisz nazwę do 50 znaków i pełną ścieżkę do istniejącego folderu poza innymi bibliotekami.",
        TextKey::SetupScanFailed => "Zapisano bibliotekę, ale nie udało się rozpocząć skanowania. Sprawdź skaner i spróbuj ponownie.",
        TextKey::SetupSaveFailed => "Nie udało się ukończyć tego kroku. Sprawdź stan systemu i spróbuj ponownie.",
        TextKey::SetupOpen => "Rozpocznij konfigurację",
        TextKey::SetupProfile => "Profil",
        TextKey::SetupProfileDefault => "Domyślna lokalizacja profilu",
        TextKey::SetupProfileCustom => "Wybierz inny folder",
        TextKey::SetupProfilePortable => "W wersji przenośnej wpisz nazwę folderu, np. profile. Folder znajdzie się obok pliku wykonywalnego serwera. Możesz też podać bezwzględną ścieżkę lokalną.",
        TextKey::SetupProfileCheck => "Sprawdź lokalizację",
        TextKey::SetupProfileFound => "Istnieje tu już profil ErsatzRS.",
        TextKey::SetupProfileEmpty => "Nie znaleziono wcześniejszego profilu.",
        TextKey::SetupProfileFixed => "Lokalizację określają ustawienia uruchamiania. Możesz kontynuować z bieżącym profilem.",
        TextKey::SetupProfileUse => "Użyj istniejącego profilu",
        TextKey::SetupProfileCreate => "Utwórz nowy profil",
        TextKey::SetupProfileReplace => "Nadpisz nowym profilem",
        TextKey::SetupProfileConfirm => "Po ponownym uruchomieniu ErsatzRS chcę zacząć tutaj od nowa. Zachowaj poprzedni profil jako kopię zapasową.",
        TextKey::SetupProfileRestart => "Zmiana profilu wymaga ponownego uruchomienia serwera.",
        TextKey::SetupProfilePending => "Uruchom ponownie ErsatzRS, a następnie odśwież tę stronę, aby skonfigurować źródła multimediów.",
        TextKey::SetupProfileInvalid => "Wybierz pusty folder lokalny lub istniejący profil ErsatzRS. Udziały sieciowe i ścieżki nadrzędne (..) są niedozwolone.",
        TextKey::SetupProfileChanged => "Ponownie sprawdź lokalizację przed potwierdzeniem wyboru.",
        TextKey::SetupProfileUnavailable => "Sprawdź, czy ErsatzRS ma dostęp do profilu i może zapisać ersatzrs-profile.json obok pliku wykonywalnego serwera.",
        TextKey::SetupProviderScript => "Włącz JavaScript, aby połączyć się z serwerem multimediów i wybrać biblioteki.",
        TextKey::SetupFinish => "Zakończ konfigurację",
        TextKey::HomeRunning => "Serwer IPTV działa.",
        TextKey::ReleaseNotes => "Informacje o wydaniu",
        TextKey::FullChangelog => "Pełna lista zmian",
        TextKey::HttpMinimumLogLevel => "Minimalny poziom logów żądań",
        TextKey::Id => "Id",
        TextKey::Images => "Obrazy",
        TextKey::ImageFolderDurations => "Czas wyświetlania według folderu obrazów",
        TextKey::ImageDurationHelp => "Pozostaw puste pole, aby użyć ustawienia z najbliższego folderu nadrzędnego. Domyślny czas to 15 sekund.",
        TextKey::ImageDurationSaved => "Zapisano czas wyświetlania obrazu.",
        TextKey::Item => "Element",
        TextKey::ItemActions => "Akcje elementu",
        TextKey::ItemType => "Typ elementu",
        TextKey::Items => "Elementy",
        TextKey::Language => "Język",
        TextKey::Languages => "Języki",
        TextKey::MusicLabels => "Wytwórnie muzyczne",
        TextKey::LeaveEmptyToAutoDetect => "Pozostaw puste, aby wykryć automatycznie",
        TextKey::Libraries => "Biblioteki",
        TextKey::LibraryRefreshInterval => "Interwał odświeżania biblioteki",
        TextKey::Light => "Jasny",
        TextKey::Lists => "Listy",
        TextKey::Loading => "Ładowanie...",
        TextKey::LoadingMembers => "Ładowanie elementów...",
        TextKey::Local => "Lokalne",
        TextKey::Logging => "Dzienniki zdarzeń",
        TextKey::LogRotation => "Rotacja dzienników",
        TextKey::LogEventsPerFile => "Zdarzenia na plik",
        TextKey::LogEventsPerFileHelp => "Po zapisaniu tylu zdarzeń powstaje nowy plik.",
        TextKey::LogRetainedFiles => "Liczba przechowywanych plików",
        TextKey::LogRetainedFilesHelp => "Limit obejmuje aktywny plik. Po przekroczeniu limitu najstarsze pliki są usuwane.",
        TextKey::InvalidLogRotationLimits => "Dla obu limitów dziennika podaj liczby całkowite od 1 do 4294967295.",
        TextKey::M3u => "M3U",
        TextKey::Media => "Multimedia",
        TextKey::MediaInfo => "Informacje o multimediach",
        TextKey::MediaSources => "Źródła multimediów",
        TextKey::Movie => "Film",
        TextKey::MovieNotFound => "Nie znaleziono filmu",
        TextKey::Movies => "Filmy",
        TextKey::MusicVideo => "Teledysk",
        TextKey::MultiCollections => "Multikolekcje",
        TextKey::ManualCollections => "Kolekcje ręczne",
        TextKey::MatchFailed => "Dopasowanie nie powiodło się",
        TextKey::MatchStatus => "Status dopasowania",
        TextKey::MatchAddonMediaListItems => "Dopasuj elementy listy add-on",
        TextKey::Members => "Elementy",
        TextKey::MultiCollection => "Multi-kolekcja",
        TextKey::MultiCollectionDeleted => "Multi-kolekcja została usunięta.",
        TextKey::MultiCollectionItems => "Elementy multi-kolekcji",
        TextKey::MultiCollectionNameRequired => "Nazwa multi-kolekcji jest wymagana!",
        TextKey::MultiCollectionNameTooLong => {
            "Nazwa multi-kolekcji nie może być dłuższa niż 50 znaków."
        }
        TextKey::MultiCollectionSaved => "Multi-kolekcja została zapisana.",
        TextKey::Music => "Muzyka",
        TextKey::Name => "Nazwa",
        TextKey::NameRequired => "Nazwa jest wymagana",
        TextKey::Networks => "Sieci",
        TextKey::NewCollection => "(Nowa kolekcja)",
        TextKey::NewCollectionTitle => "Nowa kolekcja",
        TextKey::NewFillerPreset => "Nowy szablon wypełniacza",
        TextKey::NewMultiCollection => "Nowa multi-kolekcja",
        TextKey::NewTemplateGroup => "Nowa grupa szablonów",
        TextKey::NewTemplateName => "Nowa nazwa szablonu",
        TextKey::Next24Hours => "Następne 24 godz.",
        TextKey::NextPage => "Następna strona",
        TextKey::NoFillerPresets => "Brak szablonów wypełniaczy.",
        TextKey::NoBlockItems => "Brak elementów bloku.",
        TextKey::NoItems => "Brak elementów.",
        TextKey::NoItemsToDisplay => "Brak elementów do wyświetlenia.",
        TextKey::NoAddonMediaListsYet => "Brak list add-on.",
        TextKey::No => "Nie",
        TextKey::NoCollections => "Brak kolekcji.",
        TextKey::NoMembers => "Brak elementów.",
        TextKey::NoRerunCollections => "Brak kolekcji powtórek.",
        TextKey::NoRerunCollectionsHelp => "Kolekcja powtórek planuje premiery i powtórki z tej samej kolekcji.",
        TextKey::EmptyListTitle => "Nie ma jeszcze nic do wyświetlenia.",
        TextKey::EmptyListHelp => "Elementy pojawią się tutaj po ich dodaniu.",
        TextKey::DateNotation => "Format daty",
        TextKey::TimeNotation => "Format godziny",
        TextKey::FollowLanguage => "Zgodnie z językiem",
        TextKey::DateNotationDmy => "Dzień-miesiąc-rok (31-12-2026)",
        TextKey::DateNotationMdy => "Miesiąc/dzień/rok (12/31/2026)",
        TextKey::DateNotationYmd => "Rok-miesiąc-dzień (2026-12-31)",
        TextKey::TimeNotation24h => "24-godzinny (23:05)",
        TextKey::TimeNotation12h => "12-godzinny (11:05 PM)",
        TextKey::DateTimeNotationHelp => "Godziny są pokazywane w strefie czasowej serwera, z przesunięciem względem UTC po godzinie.",
        TextKey::NoMultiCollections => "Brak multi-kolekcji.",
        TextKey::NoTemplatesFound => "Nie znaleziono szablonów.",
        TextKey::NotFound => "Nie znaleziono strony.",
        TextKey::OtherVideo => "Inne wideo",
        TextKey::OtherVideoNotFound => "Nie znaleziono innego wideo",
        TextKey::OtherVideos => "Inne wideo",
        TextKey::OpenBrowser => "Otwórz przeglądarkę",
        TextKey::Playout => "Emisja",
        TextKey::PlayoutItemsAndHistory => "Elementy emisji i historia",
        TextKey::PlayoutNotFound => "Nie znaleziono emisji.",
        TextKey::Playouts => "Plany emisji",
        TextKey::AddPlayout => "Dodaj plan emisji",
        TextKey::ClassicScheduleMenu => "Harmonogram klasyczny",
        TextKey::BlockScheduleMenu => "Harmonogram blokowy",
        TextKey::SequentialScheduleMenu => "Harmonogram sekwencyjny",
        TextKey::ScriptedScheduleMenu => "Harmonogram skryptowy",
        TextKey::JsonDizqueTvScheduleMenu => "Harmonogram JSON (dizqueTV)",
        TextKey::ResetAllPlayouts => "Odbuduj wszystkie plany emisji",
        TextKey::PlayoutBuildQueued => "Odbudowę planu emisji dodano do kolejki",
        TextKey::PlayoutBuildsQueued => "odbudów planów emisji dodano do kolejki",
        TextKey::SearchForPlayouts => "Szukaj planów emisji",
        TextKey::PlayoutDetail => "Szczegóły planu emisji",
        TextKey::ShowFiller => "Pokaż wypełniacze",
        TextKey::EditPlayout => "Edytuj plan emisji",
        TextKey::RefreshPlayout => "Odśwież plan emisji",
        TextKey::ResetPlayout => "Odbuduj plan emisji",
        TextKey::RebuildPlayout => "Aktualizuj plan emisji",
        TextKey::PlayoutRebuildMode => "Działanie",
        TextKey::ContinuePlayout => "Przedłuż plan emisji",
        TextKey::PlayoutContinueHelp => "Dodaj programy po istniejącym planie bez zastępowania go.",
        TextKey::PlayoutRefreshHelp => "Przebuduj przyszły plan, kontynuując zapisaną kolejność programów.",
        TextKey::PlayoutResetHelp => "Rozpocznij nową kolejność programów.",
        TextKey::KeepCurrentProgramme => "Zachowaj bieżący program",
        TextKey::KeepCurrentProgrammeHelp => "Zachowaj cały program oraz programy już przygotowane przez odtwarzacze. Zmiany zaczną obowiązywać po nich.",
        TextKey::ReplaceCurrentProgrammeHelp => "Bieżący program może zostać przerwany.",
        TextKey::QueuePlayoutBuild => "Dodaj aktualizację do kolejki",
        TextKey::InvalidPlayoutBuildMode => "Wybierz prawidłowe działanie dla planu emisji.",
        TextKey::PlayoutContinueStateIncomplete => "Zapisany stan kontynuacji jest niekompletny. Zachowano istniejący plan. Wybierz odświeżenie lub odbudowanie z zachowaniem programu.",
        TextKey::PlayoutClassicTimelineRejected => "Plan zawiera nakładające się lub nieprawidłowe godziny programów. Opublikowane programy pozostają bez zmian. Sprawdź plan i odbuduj go od zweryfikowanej granicy programu.",
        TextKey::ScheduleReset => "Zaplanuj odbudowę",
        TextKey::SchedulePlayoutReset => "Zaplanuj odbudowę planu emisji",
        TextKey::EditExternalJsonFile => "Edytuj zewnętrzny plik JSON",
        TextKey::DeletePlayout => "Usuń plan emisji",
        TextKey::Troubleshoot => "Diagnostyka",
        TextKey::DailyResetTime => "Godzina codziennej odbudowy",
        TextKey::DoNotAutomaticallyReset => "Nie odbudowuj automatycznie",
        TextKey::SaveChanges => "Zapisz zmiany",
        TextKey::ExternalJsonFileLabel => "Zewnętrzny plik JSON",
        TextKey::EditExternalJsonFilePrompt => "Edytuj zewnętrzny plik JSON planu emisji",
        TextKey::UnscheduledPlayoutItem => "NIEZAPLANOWANE",
        TextKey::DisabledChannelsAlreadyHavePlayout => "Wyłączone kanały mają już plan emisji",
        TextKey::ProgramSchedule => "Harmonogram programu",
        TextKey::SequentialScheduleFileHelp => {
            "Pełna ścieżka do pliku harmonogramu sekwencyjnego (YAML)"
        }
        TextKey::BlockTemplatesAddedLater => "Szablony bloków zostaną dodane później",
        TextKey::UnsupportedPlayoutKind => "Nieobsługiwany typ planu emisji.",
        TextKey::ClassicPlayout => "Klasyczna emisja",
        TextKey::ClassicPlayoutState => "Stan klasycznej emisji",
        TextKey::ScanRefreshState => "Stan odświeżania po skanowaniu",
        TextKey::SubtitleEncoding => "Kodowanie napisów",
        TextKey::SubtitleEncodingBrief => "{count} problemów z kodowaniem napisów; {unchecked} niesprawdzonych źródeł",
        TextKey::SubtitleEncodingMessage => "Zaplanowane lokalne napisy wymagają uwagi: {count} nieczytelnych źródeł lub źródeł o niepewnym kodowaniu; {unchecked} źródeł niesprawdzonych w limicie kontroli. Użyj diagnostyki odtwarzania, aby znaleźć odpowiednie materiały. Przekonwertuj napisy na UTF-8 lub dodaj plik .charset z prawidłowym kodowaniem, a następnie ponów kontrolę stanu. Kontrola obejmuje lokalne napisy na najbliższe 24 godziny; źródła zdalne są sprawdzane przy rozpoczęciu odtwarzania.",
        TextKey::SubtitleCleanup => "Czyszczenie napisów",
        TextKey::SubtitleCleanupMessage => "Oczekiwanie na czyszczenie: {count} rekordów napisów bez właściciela lub napisów zewnętrznych bez ścieżki. Automatyczne czyszczenie odbywa się co godzinę. Pliki napisów w pamięci podręcznej zostaną zachowane.",
        TextKey::SubtitleCleanupBrief => "{count} rekordów napisów oczekuje na czyszczenie",
        TextKey::SubtitleCacheRepairPendingMessage => "Naprawa pamięci podręcznej napisów nie została zakończona. Niektóre napisy w pamięci podręcznej mogą się nie wyświetlać. Automatyczna konserwacja pamięci podręcznej spróbuje ponownie. Jeśli ostrzeżenie nie ustępuje, sprawdź uprawnienia do zapisu w pamięci podręcznej napisów i dostępne miejsce na dysku.",
        TextKey::SubtitleCacheRepairPendingBrief => "Oczekiwanie na naprawę pamięci podręcznej napisów",
        TextKey::ArtworkOrphans => "Osierocone obrazy",
        TextKey::ArtworkOrphansMessage => "Oczekiwanie na czyszczenie: {actors} rekordów aktorów i {artwork} rekordów obrazów bez właściciela. Automatyczne czyszczenie odbywa się co godzinę. Aby uruchomić je teraz, użyj POST /api/maintenance/clean_artwork. Powiązane rekordy i używane obrazy w pamięci podręcznej zostaną zachowane.",
        TextKey::ArtworkOrphansBrief => "{actors} osieroconych rekordów aktorów i {artwork} osieroconych rekordów obrazów",
        TextKey::ArtworkCardinality => "Krotność grafik",
        TextKey::Av1OutputCompatibility => "Wyjście AV1 wymaga natywnego HLS. Zmień silnik/tryb kanału lub wybierz H.264/HEVC w jego profilu FFmpeg.",
        TextKey::HlsLiveDelivery => "Dostarczanie HLS na żywo",
        TextKey::BlockPlayout => "Emisja blokowa",
        TextKey::ScriptedPlayout => "Harmonogram skryptowy",
        TextKey::AlternateSchedules => "Harmonogramy alternatywne",
        TextKey::EditAlternateSchedules => "Edytuj harmonogramy alternatywne",
        TextKey::PlayoutTemplates => "Szablony emisji",
        TextKey::EditTemplates => "Edytuj szablony",
        TextKey::DefaultDeco => "Domyślne deco",
        TextKey::EnableDefaultDeco => "Włącz domyślne deco",
        TextKey::SaveDefaultDeco => "Zapisz domyślne deco",
        TextKey::SaveScriptedSchedule => "Zapisz harmonogram skryptowy",
        TextKey::EraseItems => "Usuń elementy",
        TextKey::ErasedPlayoutItems => "Usunięto elementy emisji.",
        TextKey::SavedDefaultDeco => "Zapisano domyślne deco.",
        TextKey::SavedScriptedSchedule => "Zapisano harmonogram skryptowy.",
        TextKey::Maintenance => "Konserwacja",
        TextKey::SaveAlternateSchedules => "Zapisz harmonogramy alternatywne",
        TextKey::AddAlternateSchedule => "Dodaj harmonogram alternatywny",
        TextKey::SaveTemplates => "Zapisz szablony",
        TextKey::PreviewCalendar => "Podgląd kalendarza",
        TextKey::EditContent => "Edytuj zawartość",
        TextKey::PlayoutNestedCatchAllHelp => {
            "W kolejności priorytetu od góry do dołu. Dolny wpis zawsze pasuje do wszystkich dni i miesięcy jako wpis domyślny."
        }
        TextKey::PlayoutNestedPriorityHelp => "W kolejności priorytetu od góry do dołu.",
        TextKey::DaysOfWeek => "Dni tygodnia",
        TextKey::DaysOfMonth => "Dni miesiąca",
        TextKey::Months => "Miesiące",
        TextKey::LimitToDateRange => "Ogranicz do zakresu dat",
        TextKey::StartDay => "Dzień początkowy",
        TextKey::EndDay => "Dzień końcowy",
        TextKey::Enable => "Włącz",
        TextKey::Up => "W górę",
        TextKey::Down => "W dół",
        TextKey::Weekdays => "Dni robocze",
        TextKey::Weekends => "Weekendy",
        TextKey::Sunday => "Niedziela",
        TextKey::Monday => "Poniedziałek",
        TextKey::Tuesday => "Wtorek",
        TextKey::Wednesday => "Środa",
        TextKey::Thursday => "Czwartek",
        TextKey::Friday => "Piątek",
        TextKey::Saturday => "Sobota",
        TextKey::January => "Styczeń",
        TextKey::February => "Luty",
        TextKey::March => "Marzec",
        TextKey::April => "Kwiecień",
        TextKey::May => "Maj",
        TextKey::June => "Czerwiec",
        TextKey::July => "Lipiec",
        TextKey::August => "Sierpień",
        TextKey::September => "Wrzesień",
        TextKey::October => "Październik",
        TextKey::November => "Listopad",
        TextKey::December => "Grudzień",
        TextKey::JanuaryShort => "Sty",
        TextKey::FebruaryShort => "Lut",
        TextKey::MarchShort => "Mar",
        TextKey::AprilShort => "Kwi",
        TextKey::MayShort => "Maj",
        TextKey::JuneShort => "Cze",
        TextKey::JulyShort => "Lip",
        TextKey::AugustShort => "Sie",
        TextKey::SeptemberShort => "Wrz",
        TextKey::OctoberShort => "Paź",
        TextKey::NovemberShort => "Lis",
        TextKey::DecemberShort => "Gru",
        TextKey::ElementGroups => "Grupy elementów",
        TextKey::ElementGroupDescription => "Zarządzaj telegazetą i grafiką dla jednego lub wielu kanałów w jednym miejscu.",
        TextKey::ElementGroupAdd => "Dodaj grupę",
        TextKey::ElementGroupSearch => "Grupa, element lub kanał",
        TextKey::ElementGroupAllTypes => "Wszystkie typy",
        TextKey::ElementGroupWithText => "Z telegazetą",
        TextKey::ElementGroupWithGraphics => "Z grafiką",
        TextKey::ElementGroupWithBoth => "Z oboma typami",
        TextKey::ElementGroupAllChannels => "Wszystkie kanały",
        TextKey::ElementGroupUnlinked => "Jeszcze nie powiązano",
        TextKey::ElementGroupLinkedTo => "Powiązane kanały",
        TextKey::ElementGroupItem => "element",
        TextKey::ElementGroupItems => "elementów",
        TextKey::ElementGroupPage => "strona",
        TextKey::ElementGroupPages => "stron",
        TextKey::ElementGroupGraphic => "element graficzny",
        TextKey::ElementGroupGraphics => "elementów graficznych",
        TextKey::ElementGroupChannel => "kanał",
        TextKey::ElementGroupChannels => "kanałów",
        TextKey::ElementGroupOne => "grupa",
        TextKey::ElementGroupMany => "grup",
        TextKey::ElementGroupLink => "Powiąż",
        TextKey::ElementGroupExport => "Eksportuj",
        TextKey::ElementGroupEmpty => "Nie znaleziono grup",
        TextKey::ElementGroupHelp => "Co się dzieje z pojedynczymi elementami?",
        TextKey::ElementGroupHelpBody => "Element może należeć do kilku grup. Po odłączeniu grupy pozostają powiązania indywidualne i powiązania z innych grup. Grupę można wyeksportować jeszcze przed powiązaniem jej z kanałem.",
        TextKey::ElementGroupJs => "Włącz JavaScript, aby edytować grupy, wiązać je z kanałami i sprawdzać zawartość eksportowanych plików.",
        TextKey::ElementGroupEdit => "Edytuj grupę",
        TextKey::ElementGroupName => "Nazwa grupy",
        TextKey::ElementGroupElements => "Elementy",
        TextKey::ElementGroupFind => "Przeszukaj bibliotekę",
        TextKey::ElementGroupByName => "Nazwa lub numer strony",
        TextKey::ElementGroupSave => "Zapisz grupę",
        TextKey::ElementGroupLinkChannels => "Powiąż kanały",
        TextKey::ElementGroupFindChannel => "Wyszukaj kanały",
        TextKey::ElementGroupByNumber => "Numer lub nazwa kanału",
        TextKey::ElementGroupAlreadyLinked => "Już powiązano",
        TextKey::ElementGroupLinkHelp => "Odznacz kanał, aby odłączyć od niego tę grupę. Przed zastosowaniem zmian sprawdź ich skutki dla każdego kanału.",
        TextKey::ElementGroupReview => "Sprawdź zmiany",
        TextKey::ElementGroupImpact => "Skutki dla poszczególnych kanałów",
        TextKey::ElementGroupUsed => "Ten numer strony jest zajęty. Dotychczasowa strona zostanie zachowana.",
        TextKey::ElementGroupShared => "Ta strona ma już numer na tym kanale. Aby go zachować, użyj wspólnej strony.",
        TextKey::ElementGroupResolve => "Wybierz rozwiązanie",
        TextKey::ElementGroupReuse => "Współdziel stronę",
        TextKey::ElementGroupUse => "Użyj strony",
        TextKey::ElementGroupSkip => "Pomiń ten kanał",
        TextKey::ElementGroupSkipped => "Pominięto",
        TextKey::ElementGroupUnlink => "Odłącz grupę",
        TextKey::ElementGroupNewLink => "Nowe powiązanie",
        TextKey::ElementGroupUpdated => "Zaktualizuj zawartość grupy",
        TextKey::ElementGroupNoChange => "Bez zmian",
        TextKey::ElementGroupRetained => "Zachowano dzięki innym powiązaniom",
        TextKey::ElementGroupRemoved => "Usunięto z grupy",
        TextKey::ElementGroupUnchanged => "Istniejące programy i powiązania indywidualne zostaną zachowane.",
        TextKey::ElementGroupKeepItems => "Elementy biblioteki i oczekujące publikacje zostaną zachowane.",
        TextKey::ElementGroupRename => "Aby wyeksportować grupę, wybierz nazwę bez ścieżek, linków i danych logowania.",
        TextKey::ElementGroupStream => "Grafika pojawi się po ponownym uruchomieniu strumienia z transkodowaniem wideo. Kopiowane wideo pozostanie bez zmian.",
        TextKey::ElementGroupPending => "Telegazeta czeka na publikację",
        TextKey::ElementGroupPendingHelp => "Bieżąca emisja pozostanie bez zmian do czasu opublikowania zmian dla każdego kanału.",
        TextKey::ElementGroupPublish => "Przejdź do publikacji",
        TextKey::ElementGroupExportTitle => "Eksportuj grupę",
        TextKey::ElementGroupInFile => "W pliku grupy",
        TextKey::ElementGroupFiles => "Wymagane pliki",
        TextKey::ElementGroupIncludes => "Strony telegazety i powiązania w obrębie grupy",
        TextKey::ElementGroupImages => "Dołączone obrazy",
        TextKey::ElementGroupFonts => "Czcionki wymagane na serwerze docelowym",
        TextKey::ElementGroupExcluded => "Pominięte przy eksporcie",
        TextKey::ElementGroupExportHelp => "Plik zawiera oryginalne numery stron. Powiązania z kanałami, numery nadane na poszczególnych kanałach, biblioteki multimediów, ścieżki lokalne i dane logowania pozostają na tym serwerze.",
        TextKey::ElementGroupDownload => "Pobierz ZIP",
        TextKey::ElementGroupMissing => "Brak pliku",
        TextKey::ElementGroupMissingHelp => "Przywróć brakujące pliki lub usuń powiązane z nimi elementy, zanim dodasz nowe kanały lub wyeksportujesz grupę. Nadal możesz odłączać kanały.",
        TextKey::ElementGroupBlocked => "Eksport zablokowany",
        TextKey::ElementGroupLocal => "Wymaga zasobów lokalnych",
        TextKey::ElementGroupInvalid => "Podaj nazwę grupy i wybierz co najmniej jeden element.",
        TextKey::ElementGroupDuplicate => "Grupa o tej nazwie już istnieje. Wybierz inną nazwę.",
        TextKey::ElementGroupDuplicatePage => "Wybierz tylko jedną stronę telegazety dla każdego numeru strony.",
        TextKey::ElementGroupStale => "Grupa lub jeden z jej zasobów uległ zmianie. Odśwież stronę i ponownie sprawdź zmiany.",
        TextKey::ElementGroupUnavailable => "Grupa jest niedostępna. Spróbuj ponownie później.",
        TextKey::TeletextElementInGroup => "Ta strona należy do grupy elementów. Aby kontynuować, usuń stronę z grupy lub odłącz kanał.",
        TextKey::ElementGroupNoPublication => "Publikacja nie jest potrzebna",
        TextKey::ElementGroupOutputOff => "Emisja telegazety jest wyłączona. Włącz ją w ustawieniach kanału.",
        TextKey::ElementGroupNoFreePage => "Na tym kanale nie ma już wolnych numerów stron telegazety.",
        TextKey::ElementGroupExportUnavailable => "Nie udało się wyeksportować grupy. Sprawdź jej zasoby i ponownie przejrzyj grupę.",
        TextKey::TeletextElements => "Elementy telegazety",
        TextKey::TeletextElementsHelp => "Własne strony telegazety, np. z QTeletextMaker. Dodasz je do kanału na jego stronie telegazety.",
        TextKey::NoTeletextElements => "Brak elementów telegazety",
        TextKey::NoTeletextElementsHelp => "Prześlij plik TTI, np. z QTeletextMaker.",
        TextKey::UploadTeletextPage => "Prześlij stronę",
        TextKey::UploadTeletextPageHelp => "Po przesłaniu od razu zobaczysz podgląd. Nazwa i numer strony pochodzą z pliku; możesz je potem zmienić.",
        TextKey::TeletextElementChannelErrorElement => "Wybierz stronę z biblioteki.",
        TextKey::TeletextElementChannelErrorPageInUse => "Inna własna strona używa już tego numeru na tym kanale.",
        TextKey::TeletextElementChannelSaved => "Własna strona zapisana.",
        TextKey::TeletextElementChannelRemoved => "Własną stronę usunięto z tego kanału.",
        TextKey::TeletextElementChannelClash => "Koliduje z {addon}",
        TextKey::TeletextElementChannelLinked => "Nadawana po publikacji",
        TextKey::TeletextElementChannelKind => "własna strona",
        TextKey::TeletextElementChannelUnavailable => "Nie można teraz wczytać własnych stron.",
        TextKey::TeletextElementChannelOneOn => "1 włączona",
        TextKey::TeletextElementChannelCountOn => "Włączone: {count}",
        TextKey::TeletextElementChannelEmptyHelp => "Dodaj poniżej stronę z biblioteki elementów telegazety.",
        TextKey::TeletextElementChannelNoLibrary => "Biblioteka jest pusta. Najpierw prześlij stronę.",
        TextKey::TeletextElementChannelAllLinked => "Wszystkie strony z biblioteki są już na tym kanale.",
        TextKey::TeletextElementChannelElement => "Strona z biblioteki",
        TextKey::TeletextElementChannelPage => "Numer strony na tym kanale",
        TextKey::TeletextElementChannelPageHelp => "Zostaw numer pusty, aby użyć numeru z elementu.",
        TextKey::TeletextElementChannelAdd => "Dodaj stronę",
        TextKey::TeletextElementChannelBroadcastHelp => "Włączone strony są nadawane po użyciu Sprawdź i opublikuj poniżej. Pola są wypełniane przy sprawdzaniu; automatyczne odświeżanie po publikacji pojawi się później.",
        TextKey::TeletextCustomPageIssuePageNumber => "Numerów stron z literami nie da się wybrać w odbiorniku. Użyj 100–899.",
        TextKey::TeletextCustomPageIssueUnsetField => "Pole nie ma jeszcze powiązania danych. Ustaw je w elemencie.",
        TextKey::TeletextCustomPageIssueUnreadable => "Tej strony nie da się odczytać. Prześlij ją ponownie albo ją wyłącz.",
        TextKey::TeletextCustomPageIssueDoubleHeight => "Wiersz o podwójnej wysokości zasłania tekst w wierszu poniżej albo jest w wierszu 23 lub 24. Wyczyść ten wiersz w elemencie.",
        TextKey::TeletextCustomPagesBlocked => "Niektóre własne strony nie mogą jeszcze być nadawane. W sekcji Własne strony jest powód dla każdej strony.",
        TextKey::TeletextElementChannelLibrary => "Otwórz elementy telegazety",
        TextKey::TeletextElementChannelState => "Na tym kanale",
        TextKey::TeletextElementChannelOn => "Włączona",
        TextKey::TeletextElementAdvanced => "Zaawansowane",
        TextKey::TeletextElementCharacterSet => "Zestaw znaków (oznaczenie)",
        TextKey::TeletextElementCountChannels => "Kanały: {count}",
        TextKey::TeletextElementOneChannel => "1 kanał",
        TextKey::TeletextElementCountFieldsLinked => "Połączone pola: {count}",
        TextKey::TeletextElementOneFieldLinked => "1 pole połączone",
        TextKey::TeletextElementCountFieldsToChoose => "Pola do ustawienia: {count}",
        TextKey::TeletextElementOneFieldToChoose => "1 pole do ustawienia",
        TextKey::TeletextElementCountSubpages => "Podstrony: {count}",
        TextKey::TeletextElementOneSubpage => "1 podstrona",
        TextKey::TeletextElementDeleteConfirm => "Tak, usuń ten element telegazety.",
        TextKey::TeletextElementDeleteConfirmUsed => "Tak, usuń. Zniknie też z kanałów: {count}.",
        TextKey::TeletextElementDeleteElement => "Usuń element telegazety",
        TextKey::TeletextElementDeleted => "Element telegazety usunięty.",
        TextKey::TeletextElementDetails => "Szczegóły",
        TextKey::TeletextElementDownloadTti => "Pobierz (TTI)",
        TextKey::TeletextElementEnhancementPackets => "Pakiety rozszerzeń (X/26–X/28)",
        TextKey::TeletextElementErrorConfirmDelete => "Zaznacz pole, aby potwierdzić usunięcie.",
        TextKey::TeletextElementErrorCycle => "Wybierz czas od 1 do 600 sekund.",
        TextKey::TeletextElementErrorDamaged => "Ten plik nie zawiera czytelnej strony telegazety.",
        TextKey::TeletextElementErrorDuplicateName => "Inny element telegazety ma już tę nazwę.",
        TextKey::TeletextElementErrorEmpty => "Wybierz plik do przesłania.",
        TextKey::TeletextElementErrorFields => "Nie udało się zapisać wyboru pól.",
        TextKey::TeletextElementErrorFormat => "Użyj pliku TTI, T42, EP1 lub HTT.",
        TextKey::TeletextElementErrorName => "Wpisz nazwę o długości do 100 znaków.",
        TextKey::TeletextElementErrorPageNumber => "Wpisz numer strony od 100 do 899.",
        TextKey::TeletextElementErrorStale => "Ktoś inny zmienił ten element. Sprawdź stronę i spróbuj ponownie.",
        TextKey::TeletextElementErrorTooLarge => "Plik jest większy niż 256 KB.",
        TextKey::TeletextElementField => "Pole",
        TextKey::TeletextElementFieldChooseData => "Do wyboru",
        TextKey::TeletextElementFieldData => "Dane",
        TextKey::TeletextElementFieldLinks => "Powiązania danych",
        TextKey::TeletextElementFieldLinksHelp => "Wybierz, jakie dane ErsatzRS wpisze w każde pole.",
        TextKey::TeletextElementFieldMarkerTip => "W edytorze wpisz w miejscu danych znak procentu, nazwę i kolejne znaki procentu, np. %NOW%%%%%%. Cały ciąg to szerokość pola. Po przesłaniu wybierzesz dane dla każdego pola.",
        TextKey::TeletextElementFieldMarkerTipTitle => "Wskazówka: miejsca na dane dynamiczne",
        TextKey::TeletextElementFieldPosition => "podstrona {subpage}, wiersz {row}, kolumna {column}, znaki: {length}",
        TextKey::TeletextElementFieldsCutHelp => "Zbyt długi tekst jest przycinany do szerokości pola, więc układ strony się nie przesuwa.",
        TextKey::TeletextElementFile => "Plik",
        TextKey::TeletextElementFileFormatsHelp => "TTI, T42, EP1 lub HTT · maks. 256 KB · jedna strona, opcjonalnie z podstronami",
        TextKey::TeletextElementFileHelp => "Aby zmienić projekt, pobierz go, edytuj w QTeletextMaker i prześlij nową wersję.",
        TextKey::TeletextElementFileName => "Nazwa pliku",
        TextKey::TeletextElementHeaderRowHelp => "Kanał wypełnia górny wiersz nagłówka własnym numerem strony i zegarem.",
        TextKey::TeletextElementLevel1PreviewNote => "Podgląd pokazuje stronę Level 1. Rozszerzenia (X/26–X/28) zostają w pliku, ale nie są tu rysowane.",
        TextKey::TeletextElementLinked => "Włączone",
        TextKey::TeletextElementNewVersion => "Nowa wersja",
        TextKey::TeletextElementNewVersionHelp => "Wybór pól zostaje, jeśli te same pola nadal są na stronie.",
        TextKey::TeletextElementNoFields => "Brak pól na tej stronie",
        TextKey::TeletextElementNotFound => "Ten element telegazety nie istnieje (już).",
        TextKey::TeletextElementNotUsed => "Nieużywany",
        TextKey::TeletextElementOff => "Wyłączone",
        TextKey::TeletextElementPageNumber => "Strona",
        TextKey::TeletextElementPreviewAsDesigned => "Jak zaprojektowano (bez danych)",
        TextKey::TeletextElementPreviewWith => "Podgląd z danymi z",
        TextKey::TeletextElementRevision => "Wersja",
        TextKey::TeletextElementSaveDetails => "Zapisz szczegóły",
        TextKey::TeletextElementSaveFieldLinks => "Zapisz powiązania",
        TextKey::TeletextElementSavedDetails => "Szczegóły zapisane.",
        TextKey::TeletextElementSavedFields => "Powiązania zapisane.",
        TextKey::TeletextElementSavedReplaced => "Nowa wersja przesłana.",
        TextKey::TeletextElementSavedUploaded => "Strona przesłana. Sprawdź podgląd i wybierz dane dla pól.",
        TextKey::TeletextElementShowPreview => "Pokaż podgląd",
        TextKey::TeletextElementSourceChannelName => "Nazwa kanału",
        TextKey::TeletextElementSourceChannelNumber => "Numer kanału",
        TextKey::TeletextElementSourceDate => "Data",
        TextKey::TeletextElementSourceFormat => "Przesłany format",
        TextKey::TeletextElementSourceNextStart => "Następnie: godzina rozpoczęcia",
        TextKey::TeletextElementSourceNextTitle => "Następnie: tytuł",
        TextKey::TeletextElementSourceNowStart => "Teraz: godzina rozpoczęcia",
        TextKey::TeletextElementSourceNowTitle => "Teraz: tytuł",
        TextKey::TeletextElementSourceStatic => "Stały tekst",
        TextKey::TeletextElementSourceTime => "Godzina",
        TextKey::TeletextElementSourceUnset => "— Pozostaw bez zmian —",
        TextKey::TeletextElementStaticTextPlaceholder => "Stały tekst",
        TextKey::TeletextElementStepPutOnChannel => "Dodaj do kanału",
        TextKey::TeletextElementStepUploaded => "Przesłano",
        TextKey::TeletextElementSteps => "Kroki",
        TextKey::TeletextElementSubpage => "podstrona",
        TextKey::TeletextElementSubpageCycle => "Czas podstron (sekundy)",
        TextKey::TeletextElementSubpageCycleHelp => "Jak długo każda podstrona jest widoczna przed następną.",
        TextKey::TeletextElementSuggestedPageNumber => "Proponowany numer strony",
        TextKey::TeletextElementSuggestedPageNumberHelp => "Kanał może wybrać inny numer.",
        TextKey::TeletextElementUpdatedAt => "Ostatnia zmiana",
        TextKey::TeletextElementUploadNewVersion => "Prześlij nową wersję",
        TextKey::TeletextElementUsageEmpty => "Jeszcze na żadnym kanale. Dodaj go na stronie telegazety kanału.",
        TextKey::TeletextElementUsedOn => "Używany na",
        TextKey::TeletextElementUsedOnHelp => "Kanały pokazujące tę stronę. Powiązanie ustawia się na stronie telegazety kanału.",
        TextKey::TeletextElementWarningEnhancements => "Danych rozszerzeń w tym formacie nie zaimportowano; strona Level 1 jest kompletna.",
        TextKey::TeletextElementWarningExtraPages => "Plik zawierał więcej stron; zachowano tylko pierwszą.",
        TextKey::TeletextElementWarningLanguage => "Kod języka pliku jest nieznany; użyto angielskiego zestawu znaków.",
        TextKey::TeletextElementWarningSkippedRecords => "Pominięto kilka nieczytelnych wierszy pliku.",
        TextKey::TeletextElementWarningSubpages => "Zachowano tylko pierwsze 64 podstrony.",
        TextKey::PlayAll => "Odtwórz wszystko",
        TextKey::Playlist => "Playlista",
        TextKey::PlaylistAdded => "Playlista została dodana.",
        TextKey::PlaylistDeleted => "Playlista została usunięta.",
        TextKey::PlaylistGroup => "Grupa playlist",
        TextKey::PlaylistGroupAdded => "Grupa playlist została dodana.",
        TextKey::PlaylistGroupDeleted => "Grupa playlist została usunięta.",
        TextKey::PlaylistGroupName => "Nazwa grupy playlist",
        TextKey::PlaylistGroups => "Grupy playlist",
        TextKey::PlaylistItem => "Element playlisty",
        TextKey::PlaylistItems => "Elementy playlisty",
        TextKey::PlaylistName => "Nazwa playlisty",
        TextKey::PlaylistNotFound => "Nie znaleziono playlisty.",
        TextKey::PlaylistPlayoutPreview => "Podgląd emisji playlisty",
        TextKey::PlaylistPreviewEmpty => "Podgląd emisji playlisty nie ma elementów",
        TextKey::Playlists => "Playlisty",
        TextKey::ProbeForInterlacedFrames => "Sprawdzaj klatki z przeplotem",
        TextKey::PreferredAudioLanguage => "Preferowany język audio",
        TextKey::DefaultSubtitleLanguage => "Domyślny język napisów",
        TextKey::FallbackSubtitleLanguage => "Zapasowy język napisów",
        TextKey::OriginalLanguageOption => "Oryginalny (und)",
        TextKey::UndefinedLanguageOption => "Niezdefiniowany (und)",
        TextKey::Previous24Hours => "Poprzednie 24 godz.",
        TextKey::PreviousPage => "Poprzednia strona",
        TextKey::RerunCollections => "Kolekcje powtórek",
        TextKey::RerunCollection => "Kolekcja powtórek",
        TextKey::RerunCollectionActionFailed => "Akcja kolekcji powtórek nie powiodła się.",
        TextKey::RerunCollectionDeleted => "Kolekcja powtórek została usunięta.",
        TextKey::RerunCollectionNameRequired => "Nazwa kolekcji powtórek jest wymagana!",
        TextKey::RerunCollectionSaved => "Kolekcja powtórek została zapisana.",
        TextKey::RerunPlaybackOrder => "Kolejność odtwarzania powtórek",
        TextKey::RemoteStreams => "Zdalne strumienie",
        TextKey::RemoteStream => "Zdalny strumień",
        TextKey::PublishedOptions => "Opublikowane opcje",
        TextKey::PlaybackHealth => "Stan odtwarzania",
        TextKey::Configure => "Konfiguruj",
        TextKey::Watch => "Oglądaj",
        TextKey::RemoteStreamPlaylists => "Playlisty zdalnych strumieni",
        TextKey::PlaylistUrl => "Adres URL playlisty",
        TextKey::Extractor => "Eksadd-onor",
        TextKey::DestinationFolder => "Folder docelowy",
        TextKey::SyncInterval => "Interwał synchronizacji",
        TextKey::MaxItems => "Maksymalna liczba elementów",
        TextKey::RemovedEntries => "Usunięte elementy",
        TextKey::CreateOrderedPlaylist => "Utwórz uporządkowaną playlistę",
        TextKey::SyncNow => "Synchronizuj teraz",
        TextKey::LastSync => "Ostatnia synchronizacja",
        TextKey::NeverSynced => "Nigdy nie synchronizowano",
        TextKey::ManagedManifestReadOnly => {
            "Ten ręcznie utworzony manifest jest tutaj tylko do odczytu."
        }
        TextKey::Truncated => "Skrócono",
        TextKey::MissingDuration => "Brak czasu trwania",
        TextKey::Orphaned => "Osierocony",
        TextKey::Materialized => "Utworzony",
        TextKey::State => "Stan",
        TextKey::Upstream => "Kolejność źródłowa",
        TextKey::NewestFirst => "Najnowsze najpierw",
        TextKey::Keep => "Zachowaj",
        TextKey::ResetChannels => "Resetuj kanały",
        TextKey::RowsPerPage => "Wierszy na stronę",
        TextKey::Save => "Zapisz",
        TextKey::SaveMultiCollection => "Zapisz multi-kolekcję",
        TextKey::SavePlaylist => "Zapisz playlistę",
        TextKey::SaveTroubleshootingReportsToDisk => "Zapisuj raporty diagnostyczne na dysku",
        TextKey::SaveAsSmartCollection => "Zapisz jako inteligentną kolekcję",
        TextKey::SearchQueryRequired => "Zapytanie wyszukiwania jest wymagane",
        TextKey::SaveSettings => "Zapisz ustawienia",
        TextKey::Scanner => "Skaner",
        TextKey::ScanningMinimumLogLevel => "Minimalny poziom logów skanowania",
        TextKey::Scheduling => "Planowanie",
        TextKey::SchedulingMinimumLogLevel => "Minimalny poziom logów planowania",
        TextKey::StartWithWindows => "Uruchamiaj ErsatzRS po zalogowaniu do systemu Windows",
        TextKey::StartWithWindowsHelp => {
            "Automatycznie uruchamiaj aplikację zasobnika dla bieżącego użytkownika systemu Windows."
        }
        TextKey::Schedules => "Harmonogramy",
        TextKey::AddSchedule => "Dodaj harmonogram",
        TextKey::AddScheduleItem => "Dodaj element harmonogramu",
        TextKey::AddSmartCollection => "Dodaj inteligentną kolekcję",
        TextKey::Album => "Album",
        TextKey::Chronological => "Chronologicznie",
        TextKey::CollectionSize => "Rozmiar kolekcji",
        TextKey::CollectionType => "Typ kolekcji",
        TextKey::Count => "Liczba",
        TextKey::CopySchedule => "Kopiuj harmonogram",
        TextKey::CopyScheduleItem => "Kopiuj element harmonogramu",
        TextKey::CustomTitle => "Tytuł niestandardowy",
        TextKey::DeleteSchedule => "Usuń harmonogram",
        TextKey::DeleteScheduleItem => "Usuń element harmonogramu",
        TextKey::DeleteSmartCollection => "Usuń inteligentną kolekcję",
        TextKey::DetailRowsPerPage => "Wiersze szczegółów na stronę",
        TextKey::Director => "Reżyser",
        TextKey::Directors => "Reżyserzy",
        TextKey::DiscardToFillAttempts => "Próby odrzucenia do wypełnienia",
        TextKey::Duration => "Czas trwania",
        TextKey::Dynamic => "Dynamiczny",
        TextKey::EditProperties => "Edytuj właściwości",
        TextKey::EditScheduleItems => "Edytuj elementy harmonogramu",
        TextKey::EditSmartCollection => "Edytuj inteligentną kolekcję",
        TextKey::EnterNameForNewSchedule => "Wprowadź nazwę nowego harmonogramu",
        TextKey::Fixed => "Stały",
        TextKey::FixedStartTimeBehavior => "Zachowanie stałego czasu rozpoczęcia",
        TextKey::Flood => "Flood",
        TextKey::Flexible => "Elastyczny",
        TextKey::FlexibleStartSoonAsPossible => "Elastycznie - rozpocznij jak najszybciej",
        TextKey::FlexibleStartSoonAsPossibleAfterStartTime => {
            "Elastycznie - rozpocznij jak najszybciej po czasie startu"
        }
        TextKey::FillWithGroupMode => "Tryb wypełniania grupami (serial lub wykonawca)",
        TextKey::GraphicsElements => "Elementy graficzne",
        TextKey::AddGraphicsElement => "Dodaj element graficzny",
        TextKey::DrawtextRendererOption => "Drawtext — dynamiczny/oparty na pliku",
        TextKey::GraphicsMetadataRefreshSeconds => "Odświeżanie metadanych programu (sekundy)",
        TextKey::GraphicsMetadataRefreshHelp => "0 zachowuje metadane z chwili uruchomienia. 5–60 ponownie wczytuje szczegóły programu i zmienne pozycji. Zegar Drawtext i ponowne wczytywanie pliku FFmpeg działają osobno; drawvg używa danych z chwili uruchomienia.",
        TextKey::GraphicsMetadataRefreshBounds => "Użyj 0, aby zachować dane początkowe, lub 5–60 sekund, aby odświeżać metadane.",
        TextKey::ProgrammeTemplateHelp => "CurrentProgramme, NextProgramme, ContinuingProgramme i LaterToday wskazują pełne programy. Ukryj niedostępny tekst za pomocą {{ NextProgramme.Title | default(\"\", true) }}. Dotychczasowe Epg pozostaje dostępne.",
        TextKey::GraphicsItemVariables => "Zmienne tej pozycji (JSON)",
        TextKey::GraphicsItemVariablesHelp => "Nadpisania dotyczą wybranych grafik tej pozycji harmonogramu. Pusty obiekt używa natywnych metadanych programu. Odroczony zapis dotyczy nowo wygenerowanych pozycji.",
        TextKey::GraphicsPreviewAmbiguous => "W tym czasie nakłada się kilka zaplanowanych pozycji. Nie można bezpiecznie wybrać programu.",
        TextKey::GraphicsContextPreview => "Podgląd tekstu programu",
        TextKey::GraphicsContextPreviewHelp => "Rozwiąż tekst roboczy dla wybranego kanału, faktycznie zaplanowanej pozycji i jej zmiennych. Ten podgląd tekstowy nie pokazuje wymiarów czcionki ani położenia.",
        TextKey::GraphicsPreviewTimeHelp => "Wprowadź znacznik czasu ISO z przesunięciem strefy, na przykład 2026-10-05T21:30:00+02:00. Historyczne daty korzystają z zapisanej ramówki.",
        TextKey::GraphicsPreviewSavedHelp => "Bez JavaScript podgląd używa zapisanego tekstu. Zapisz wersję roboczą przed podglądem.",
        TextKey::GraphicsItemVariablesInvalid => "Użyj obiektów JSON dla wybranych elementów graficznych, maksymalnie 64 KiB na element.",
        TextKey::DrawtextSettings => "Ustawienia Drawtext",
        TextKey::DrawvgRendererOption => "Drawvg — statyczny/wektorowy",
        TextKey::EditGraphicsElement => "Edytuj element graficzny",
        TextKey::FontFile => "Plik czcionki",
        TextKey::FontFileOptionalHelp => {
            "Opcjonalne. Pozostaw puste, aby użyć dołączonej czcionki Roboto."
        }
        TextKey::GraphicsElement => "Element graficzny",
        TextKey::GraphicsElementConfigInvalid => {
            "Ten tekstowy element graficzny ma nieprawidłową konfigurację i nie został zmieniony."
        }
        TextKey::GraphicsElementKindImage => "Obraz",
        TextKey::GraphicsElementKindMotion => "Ruch",
        TextKey::GraphicsElementKindScript => "Skrypt",
        TextKey::GraphicsElementKindSubtitle => "Napisy",
        TextKey::GraphicsElementKindText => "Tekst",
        TextKey::GraphicsElementNameTooLong => "Nazwa może mieć najwyżej 50 znaków.",
        TextKey::GraphicsElementNotEditable => "Nie można edytować tutaj",
        TextKey::GraphicsElementNotFound => "Nie znaleziono elementu graficznego.",
        TextKey::GraphicsElementNotText => {
            "Tutaj można edytować tylko tekstowe elementy graficzne."
        }
        TextKey::GraphicsElementSaved => "Element graficzny został zapisany.",
        TextKey::GraphicsElementSaveFailed => "Nie udało się zapisać elementu graficznego.",
        TextKey::GraphicsElementType => "Typ",
        TextKey::GraphicsExistingDrawvgHelp => {
            "Istniejące i nowe elementy domyślnie używają Drawvg."
        }
        TextKey::GraphicsStreamRestartHelp => {
            "Zmiany dotyczą nowo uruchomionych strumieni i nie uruchamiają ponownie aktywnych strumieni."
        }
        TextKey::NoGraphicsElements => "Nie znaleziono elementów graficznych.",
        TextKey::RefreshPeriodBounds => {
            "Okres odświeżania musi wynosić od 250 do 60000 milisekund."
        }
        TextKey::RefreshPeriodMilliseconds => "Okres odświeżania (milisekundy)",
        TextKey::ReloadFrameInterval => "Interwał klatek ponownego wczytania",
        TextKey::ReloadFrameIntervalBounds => {
            "Interwał klatek ponownego wczytania musi wynosić co najmniej 1."
        }
        TextKey::Renderer => "Mechanizm renderujący",
        TextKey::SaveGraphicsElement => "Zapisz element graficzny",
        TextKey::TextTemplate => "Szablon tekstu",
        TextKey::TextTemplateRequired => "Szablon tekstu jest wymagany.",
        TextKey::TextTemplateTooLong => {
            "Szablon musi być prawidłowym tekstem UTF-8 o rozmiarze do 64 KiB."
        }
        TextKey::GraphicsIds => "Identyfikatory grafiki",
        TextKey::Genres => "Gatunki",
        TextKey::GroupName => "Nazwa grupy",
        TextKey::GroupMultiPartEpisodesHelp => "Grupuj odcinki wieloczęściowe podczas tasowania",
        TextKey::GuideMode => "Tryb przewodnika",
        TextKey::KeepMultiPartEpisodesTogether => "Trzymaj odcinki wieloczęściowe razem",
        TextKey::Marathon => "Maraton",
        TextKey::MarathonBatchSize => "Rozmiar partii maratonu",
        TextKey::MarathonBatchSizeHelp => {
            "Ile elementów odtworzyć z każdej grupy przed przejściem dalej; puste lub zero odtworzy wszystkie elementy"
        }
        TextKey::MarathonGroupBy => "Grupuj maraton według",
        TextKey::MarathonShuffleGroups => "Tasuj grupy maratonu",
        TextKey::MarathonShuffleItems => "Tasuj elementy maratonu",
        TextKey::EditFillerPreset => "Edytuj szablon wypełniacza",
        TextKey::MidRollFiller => "Wypełniacz śródemisji",
        TextKey::MidRoll => "Śródemisja",
        TextKey::MoveDown => "Przenieś w dół",
        TextKey::MoveUp => "Przenieś w górę",
        TextKey::ReorderPlaylistItem => "Przeciągnij, aby zmienić kolejność elementu playlisty",
        TextKey::MultiEpisodeGroupSize => "Rozmiar grupy wielu odcinków",
        TextKey::MultiEpisodeShuffle => "Tasowanie wielu odcinków",
        TextKey::Multiple => "Wiele",
        TextKey::MultipleCount => "Liczba elementów",
        TextKey::MultipleCountHelp => {
            "Może być wyrażeniem z 'count' (rozmiar kolekcji) i 'random' (0 do count-1)"
        }
        TextKey::MultipleMode => "Tryb wielu elementów",
        TextKey::NewScheduleName => "Nazwa nowego harmonogramu",
        TextKey::NewSmartCollection => "Nowa inteligentna kolekcja",
        TextKey::NoScheduleItems => "Brak elementów harmonogramu.",
        TextKey::NoSchedules => "Brak harmonogramów.",
        TextKey::Normal => "Normalny",
        TextKey::Offline => "Offline",
        TextKey::One => "Jeden",
        TextKey::OrderedGroups => "Uporządkowane grupy",
        TextKey::Playback => "Odtwarzanie",
        TextKey::PlaybackOrder => "Kolejność odtwarzania",
        TextKey::PlaybackOrderUpdateFailed => {
            "Aktualizacja kolejności odtwarzania nie powiodła się"
        }
        TextKey::PlaybackOrderUpdated => "Zaktualizowano kolejność odtwarzania.",
        TextKey::PlaylistItemSize => "Rozmiar elementu playlisty",
        TextKey::PlayoutDurationHours => "Czas emisji w godzinach",
        TextKey::PlayoutDurationMinutes => "Czas emisji w minutach",
        TextKey::PostRollFiller => "Wypełniacz po emisji",
        TextKey::PostRoll => "Po emisji",
        TextKey::PreRollFiller => "Wypełniacz przed emisją",
        TextKey::PreRoll => "Przed emisją",
        TextKey::Random => "Losowo",
        TextKey::RandomCount => "Losowa liczba",
        TextKey::RandomRotation => "Losowa rotacja",
        TextKey::RemainingDurationHelp => {
            "czas trwania treści po tym punkcie śródemisji, w sekundach"
        }
        TextKey::RandomStartPoint => "Losowy punkt startu",
        TextKey::RemoveFailed => "Usuwanie nie powiodło się",
        TextKey::RemovedFromCollection => "Usunięto z kolekcji.",
        TextKey::RemoveFromCollection => "Usuń z kolekcji",
        TextKey::Rename => "Zmień nazwę",
        TextKey::RenameFailed => "Zmiana nazwy nie powiodła się",
        TextKey::ReorderFailed => "Zmiana kolejności nie powiodła się",
        TextKey::RerunFirstRun => "Powtórka - pierwsza emisja",
        TextKey::RerunRerun => "Powtórka - reemisja",
        TextKey::ReadOnlyTwentyFourHourPlayoutView => {
            "Tylko do odczytu: 24-godzinny widok zaplanowanych elementów emisji."
        }
        TextKey::SaveSchedule => "Zapisz harmonogram",
        TextKey::SaveScheduleItems => "Zapisz elementy harmonogramu",
        TextKey::ScheduleSaveDeferred => "Zapisz dla następnego rozszerzenia",
        TextKey::ScheduleSaveAndRefresh => "Zapisz i odśwież",
        TextKey::ScheduleDeferredHelp => "Zapis dla następnego rozszerzenia zachowuje opublikowane programy i kolejność odtwarzania. Obsługuje zmiany wypełniaczy, grafiki, przewodnika i ścieżek. Zmiany źródeł, kolejności lub struktury wymagają opcji Zapisz i odśwież.",
        TextKey::ScheduleDeferredPending => "Oczekiwanie na następne rozszerzenie",
        TextKey::ScheduleDeferredApplied => "Zastosowano od",
        TextKey::ScheduleDeferredBoundary => "Już zaplanowano do",
        TextKey::ScheduleDeferredLastBuild => "Ostatnie generowanie",
        TextKey::ScheduleDeferredBuildSucceeded => "Powodzenie",
        TextKey::ScheduleDeferredSaved => "Zapisano; opublikowane programy pozostają bez zmian.",
        TextKey::ScheduleDeferredIncompatible => "Zapis odroczony nie może zmieniać źródeł, kolejności odtwarzania ani struktury. Dla tych zmian użyj opcji Zapisz i odśwież.",
        TextKey::ScheduleDeferredBusy => "Trwa generowanie emisji. Poczekaj na zakończenie i spróbuj ponownie.",
        TextKey::ScheduleDeferredInvalidTimeline => "Opublikowany harmonogram zawiera nieprawidłowe godziny programów. Napraw go przed zapisaniem odroczonej zmiany.",
        TextKey::SaveSmartCollection => "Zapisz inteligentną kolekcję",
        TextKey::Schedule => "Harmonogram",
        TextKey::ScheduleActionFailed => "Akcja harmonogramu nie powiodła się.",
        TextKey::ScheduleAsGroup => "Planuj jako grupę",
        TextKey::ScheduleKind => "Typ harmonogramu",
        TextKey::ScheduleKindBlock => "Blokowy",
        TextKey::ScheduleKindClassic => "Klasyczny",
        TextKey::ScheduleKindExternalJson => "JSON (dizqueTV)",
        TextKey::ScheduleKindScripted => "Skryptowy",
        TextKey::ScheduleKindSequential => "Sekwencyjny",
        TextKey::SchedulingContext => "Kontekst planowania",
        TextKey::ScheduleItem => "Element harmonogramu",
        TextKey::ScheduleItemActionFailed => "Akcja elementu harmonogramu nie powiodła się.",
        TextKey::ScheduleItemFiller => "Wypełniacz elementu harmonogramu",
        TextKey::ScheduleItemFillerHelp => {
            "Wypełniacz przed, w trakcie i po emisji jest stosowany do każdego medium wybranego przez ten element harmonogramu. Aby odtworzyć zawartość raz po bloku wielu elementów, dodaj ją jako następny element harmonogramu."
        }
        TextKey::ScheduleItemOverrides => "Nadpisania elementu harmonogramu",
        TextKey::ScheduleItems => "Elementy harmonogramu",
        TextKey::ScheduleNotFound => "Nie znaleziono harmonogramu.",
        TextKey::ScheduleSaveFailed => "Zapis harmonogramu nie powiódł się.",
        TextKey::SmartShuffle => "Inteligentne losowanie",
        TextKey::SharedSpacingPresets => "Wspólne ustawienia odstępów",
        TextKey::SharedSpacingHelp => "Wszystkie powiązane elementy bloków użyją zapisanych reguł przy kolejnym planowaniu.",
        TextKey::SmartShufflePreset => "Ustawienie odstępu",
        TextKey::Balanced => "Zrównoważone",
        TextKey::SmartShuffleScope => "Zakres odstępu",
        TextKey::SmartShuffleScopePlayout => "Emisja",
        TextKey::SmartShuffleScopeScheduleItem => "Element harmonogramu",
        TextKey::SmartShuffleValidation => {
            "Wybierz próg odstępu i co najmniej jedną regułę podobieństwa."
        }
        TextKey::SmartShuffleScopeContentSource => "Źródło treści",
        TextKey::SmartShuffleAfterItems => "Filmy między podobnymi elementami",
        TextKey::SmartShuffleAfterDurationMinutes => "Czas odstępu (minuty)",
        TextKey::SmartShuffleIncludeFiller => "Uwzględnij wypełniacz",
        TextKey::SmartShuffleInheritedBlock => {
            "Ten element nie ma nadpisania Smart Shuffle i zachowuje ewentualną starszą zasadę emisji."
        }
        TextKey::SmartShuffleInactive => {
            "Inteligentne losowanie jest nieaktywne, ponieważ ta kolejność odtwarzania nie jest losowa."
        }
        TextKey::SmartShuffleOverrideBlock => "Nadpisz dla tego elementu bloku",
        TextKey::SimilarityRules => "Reguły podobieństwa",
        TextKey::AlbumArtist => "Wykonawca albumu",
        TextKey::Apply => "Zastosuj",
        TextKey::ContentParent => "Element nadrzędny lub wariant",
        TextKey::SmartShuffleFilterRules => "Reguły filtrów",
        TextKey::SearchForSchedules => "Szukaj harmonogramów",
        TextKey::SearchForManualCollections => "Szukaj kolekcji ręcznych",
        TextKey::SearchForRerunCollections => "Szukaj kolekcji powtórek",
        TextKey::SearchForSmartCollections => "Szukaj inteligentnych kolekcji",
        TextKey::SearchForTemplates => "Szukaj szablonów",
        TextKey::SearchForBlocks => "Szukaj bloków",
        TextKey::SearchForMultiCollections => "Szukaj multi-kolekcji",
        TextKey::SearchQuery => "Zapytanie wyszukiwania",
        TextKey::BlockSearchQueryPlaceholder => "np. genre:action",
        TextKey::SearchTitle => "Tytuł wyszukiwania",
        TextKey::SearchTitleDisplay => "Tytuł wyszukiwania (wyświetlany)",
        TextKey::SearchSmartCollection => "Szukaj inteligentnej kolekcji",
        TextKey::Season => "Sezon",
        TextKey::SeasonEpisode => "Sezon, odcinek",
        TextKey::Unnumbered => "Nienumerowany",
        TextKey::SeasonNotFound => "Nie znaleziono sezonu",
        TextKey::Select => "Zaznacz",
        TextKey::SelectCollection => "Wybierz kolekcję",
        TextKey::SelectGroupForNewTemplate => "Wybierz grupę dla nowego szablonu",
        TextKey::SelectScheduleItemPrompt => {
            "Wybierz element harmonogramu do edycji albo dodaj nowy element."
        }
        TextKey::SelectSchedule => "Wybierz harmonogram",
        TextKey::SelectSmartCollection => "Wybierz inteligentną kolekcję",
        TextKey::Shuffle => "Tasuj",
        TextKey::ShuffleInOrder => "Tasuj w kolejności",
        TextKey::ShuffleScheduleItems => "Tasuj elementy harmonogramu",
        TextKey::ShuffleScheduleItemsHelp => "Uwaga: wyłącza stałe czasy startu i tryb flood",
        TextKey::ShuffledGroups => "Tasowane grupy",
        TextKey::Show => "Serial",
        TextKey::ShowNotFound => "Nie znaleziono serialu",
        TextKey::Shows => "Seriale",
        TextKey::Start => "Start",
        TextKey::StartTime => "Czas rozpoczęcia",
        TextKey::StartTimeOnOrAfter => "Czas rozpoczęcia o lub po",
        TextKey::StartType => "Typ startu",
        TextKey::Strict => "Ścisły",
        TextKey::StrictAlwaysWaitExactStartTime => "Ściśle - zawsze czekaj na dokładny czas startu",
        TextKey::StrictWaitExactStartTime => "Ściśle - czekaj na dokładny czas startu",
        TextKey::TailFiller => "Wypełniacz końcowy",
        TextKey::TailMode => "Tryb końcówki",
        TextKey::Tail => "Końcówka",
        TextKey::TelevisionSeason => "Sezon TV",
        TextKey::TelevisionShow => "Serial TV",
        TextKey::TreatCollectionsAsShows => "add-onuj kolekcje jak seriale",
        TextKey::TreatCollectionsAsShowsHelp => "Przydatne dla wieloczęściowych odcinków crossover",
        TextKey::Type => "Typ",
        TextKey::TypeToSearch => "Wpisz, aby wyszukać...",
        TextKey::Search => "Szukaj",
        TextKey::Filters => "Filtry",
        TextKey::ActiveFilters => "aktywne filtry",
        TextKey::ClearFilters => "Wyczyść filtry",
        TextKey::CreateSmartCollection => "Utwórz inteligentną kolekcję",
        TextKey::FromYear => "Od roku",
        TextKey::ToYear => "Do roku",
        TextKey::CollectionComposer => "Edytor inteligentnej kolekcji",
        TextKey::CollectionDetails => "Szczegóły kolekcji",
        TextKey::Rules => "Reguły",
        TextKey::Overview => "Przegląd",
        TextKey::MatchAll => "Spełnij wszystkie",
        TextKey::MatchAllHelp => "Każda reguła w tej grupie musi być spełniona.",
        TextKey::MatchAny => "Spełnij dowolną",
        TextKey::MatchAnyHelp => "Co najmniej jedna reguła w tej grupie musi być spełniona.",
        TextKey::ExcludeAny => "Wyklucz dopasowania",
        TextKey::ExcludeAnyHelp => "Elementy spełniające dowolną regułę z tej grupy są wykluczane.",
        TextKey::AddRule => "Dodaj regułę",
        TextKey::EditRule => "Edytuj regułę",
        TextKey::RemoveRule => "Usuń regułę",
        TextKey::RuleField => "Pole",
        TextKey::Genre => "Gatunek",
        TextKey::Studio => "Studio",
        TextKey::Network => "Sieć",
        TextKey::Actor => "Aktor",
        TextKey::Writer => "Scenarzysta",
        TextKey::SubtitleLanguage => "Język napisów",
        TextKey::ShowTitle => "Tytuł serialu",
        TextKey::ContentKindLabel => "Typ treści",
        TextKey::SubKindLabel => "Podtyp",
        TextKey::HasCommentary => "Z komentarzem",
        TextKey::AllFields => "Wszystkie pola",
        TextKey::MatchType => "Typ dopasowania",
        TextKey::MatchValue => "Wartość",
        TextKey::TextContains => "Tekst zawiera",
        TextKey::ExactPhrase => "Dokładna fraza",
        TextKey::Wildcard => "Symbol wieloznaczny",
        TextKey::Fuzzy => "Przybliżone",
        TextKey::Range => "Zakres",
        TextKey::RangeStart => "Początek zakresu",
        TextKey::RangeEnd => "Koniec zakresu",
        TextKey::NestedGroup => "Grupa zagnieżdżona",
        TextKey::NestedGroupHelp => {
            "Edytuj tę grupę w trybie skupienia, aby widzieć jeden poziom logiczny naraz."
        }
        TextKey::AddNestedGroup => "Dodaj grupę zagnieżdżoną",
        TextKey::EditNestedGroup => "Edytuj grupę zagnieżdżoną",
        TextKey::BackToRules => "Wróć do reguł",
        TextKey::BackToSearch => "Wróć do wyszukiwania",
        TextKey::CanonicalQuery => "Zapytanie kanoniczne",
        TextKey::CanonicalQueryHelp => {
            "To zapytanie jest używane przez wyszukiwanie, planowanie i zapisaną kolekcję."
        }
        TextKey::LivePreview => "Podgląd na żywo",
        TextKey::MatchingItems => "pasujących elementów",
        TextKey::QueryValid => "Zapytanie prawidłowe",
        TextKey::QueryInvalid => "Zapytanie wymaga uwagi",
        TextKey::SearchRuleValueRequired => "Każda reguła wyszukiwania wymaga wartości.",
        TextKey::SearchGroupRequired => "Dodaj co najmniej jedną regułę do tej grupy.",
        TextKey::SearchWildcardRequired => "Reguła z symbolem wieloznacznym musi zawierać * lub ?.",
        TextKey::SavedSearches => "Zapisane wyszukiwania",
        TextKey::SavedSearchName => "Nazwa zapisanego wyszukiwania",
        TextKey::SavedSearchHelp => {
            "Zapisz to złożone wyszukiwanie, aby później je wczytać i zmienić."
        }
        TextKey::ChooseSavedSearch => "Wybierz zapisane wyszukiwanie",
        TextKey::LoadSavedSearch => "Wczytaj zapisane wyszukiwanie",
        TextKey::SaveSavedSearch => "Zapisz wyszukiwanie",
        TextKey::UpdateSavedSearch => "Aktualizuj zapisane wyszukiwanie",
        TextKey::NewSavedSearch => "Nowe zapisane wyszukiwanie",
        TextKey::DeleteSavedSearch => "Usuń zapisane wyszukiwanie",
        TextKey::SavedSearchSaved => "Wyszukiwanie zapisane.",
        TextKey::SavedSearchDeleted => "Zapisane wyszukiwanie usunięte.",
        TextKey::SavedSearchLoaded => "Zapisane wyszukiwanie wczytane.",
        TextKey::SavedSearchNameRequired => "Nazwa zapisanego wyszukiwania jest wymagana.",
        TextKey::SavedSearchNameTooLong => "Nazwa może mieć najwyżej 80 znaków.",
        TextKey::SavedSearchNameUnique => "Nazwa zapisanego wyszukiwania musi być unikalna.",
        TextKey::NoSavedSearches => "Brak zapisanych wyszukiwań.",
        TextKey::RefreshPreview => "Odśwież podgląd",
        TextKey::NoRules => "Brak reguł w tej grupie.",
        TextKey::SearchFiltersHelp => {
            "Tylko typowe filtry. Logikę zagnieżdżoną utwórz w edytorze kolekcji."
        }
        TextKey::SearchMedia => "Szukaj multimediów",
        TextKey::SearchMoviesOrShows => "Szukaj filmów lub seriali...",
        TextKey::SearchAddonMediaList => "Szukaj listy add-on",
        TextKey::SearchingMinimumLogLevel => "Minimalny poziom logów wyszukiwania",
        TextKey::Settings => "Ustawienia",
        TextKey::SettingsSaveFailed => "Nie udało się zapisać ustawień",
        TextKey::ShowMediaInfo => "Pokaż informacje o mediach",
        TextKey::ScriptedScheduleTimeout => "Limit czasu harmonogramu skryptowego",
        TextKey::SkipMissingItems => "Pomijaj brakujące elementy",
        TextKey::SkipMissingItemsHelp => {
            "Określa, czy elementy z brakującym plikiem lub niedostępne mają być uwzględniane w emisjach"
        }
        TextKey::SmartCollections => "Inteligentne kolekcje",
        TextKey::SmartCollection => "Inteligentna kolekcja",
        TextKey::SmartCollectionDeleted => "Inteligentna kolekcja została usunięta.",
        TextKey::SmartCollectionQueryPlaceholder => "np. genre:action OR genre:comedy",
        TextKey::SmartCollectionSaved => "Inteligentna kolekcja została zapisana.",
        TextKey::SaveAddonMediaList => "Zapisz listę add-on",
        TextKey::Songs => "Utwory",
        TextKey::SplitTimeEvenly => "Podziel czas równomiernie",
        TextKey::StreamingMinimumLogLevel => "Minimalny poziom logów strumieniowania",
        TextKey::Studios => "Studia",
        TextKey::Support => "Pomoc",
        TextKey::Template => "Szablon",
        TextKey::TemplateCopied => "Szablon został skopiowany.",
        TextKey::TemplateCreated => "Szablon został utworzony.",
        TextKey::TemplateDeleted => "Szablon został usunięty.",
        TextKey::TemplateGroup => "Grupa szablonów",
        TextKey::TemplateGroupCreated => "Grupa szablonów została utworzona.",
        TextKey::TemplateGroupDeleted => "Grupa szablonów została usunięta.",
        TextKey::TemplateGroupName => "Nazwa grupy szablonów",
        TextKey::TemplateGroups => "Grupy szablonów",
        TextKey::TemplateName => "Nazwa szablonu",
        TextKey::TemplateNotFound => "Nie znaleziono szablonu.",
        TextKey::Templates => "Szablony",
        TextKey::Theme => "Motyw",
        TextKey::ThisActionCannotBeUndone => "Tej czynności nie można cofnąć.",
        TextKey::ThisCollectionHasNoItemsYet => "Ta kolekcja nie ma jeszcze elementów.",
        TextKey::Thumbnail => "miniatura",
        TextKey::Title => "Tytuł",
        TextKey::ToggleNavigation => "Przełącz nawigację",
        TextKey::TotalDurationHelp => "łączny czas trwania treści, w sekundach",
        TextKey::TotalPointsHelp => "łączna liczba możliwych punktów śródemisji",
        TextKey::TotalProgressHelp => "znormalizowana pozycja od 0 do 1",
        TextKey::AddonMediaList => "Lista add-on",
        TextKey::AddonMediaListActionFailed => "Akcja listy add-on nie powiodła się.",
        TextKey::AddonMediaListAdded => "Lista add-on została dodana.",
        TextKey::AddonMediaListDeleted => "Lista add-on została usunięta.",
        TextKey::AddonMediaListMatched => "Lista add-on została dopasowana.",
        TextKey::AddonMediaListNotFound => "Nie znaleziono listy add-on.",
        TextKey::AddonMediaListSaveFailed => "Zapis listy add-on nie powiódł się.",
        TextKey::AddonMediaListSaved => "Lista add-on została zapisana.",
        TextKey::AddonMediaLists => "Listy add-on",
        TextKey::AddonToolMaintenance => "Konserwacja narzędzi",
        TextKey::AddonToolMaintenanceNone => "Nie podjęto jeszcze próby konserwacji.",
        TextKey::AddonToolUpdatePermission => "Zezwalaj na natywne aktualizacje skonfigurowanych programów",
        TextKey::AddonToolMaintenanceQueued => "W kolejce",
        TextKey::AddonToolMaintenanceRunning => "W toku",
        TextKey::AddonToolMaintenanceWaiting => "Oczekiwanie na ponowną próbę",
        TextKey::AddonToolUpdated => "Zaktualizowano",
        TextKey::AddonToolAlreadyCurrent => "Już aktualne",
        TextKey::AddonToolManualUpdate => "Wymagana ręczna aktualizacja",
        TextKey::AddonToolManualHelp => "Zaktualizuj skonfigurowane narzędzie ręcznie przy użyciu pierwotnej metody instalacji, a następnie sprawdź dodatek.",
        TextKey::AddonToolFailedHelp => "Aktualizacja nie powiodła się. Sprawdź dostępność narzędzia i dostęp do sieci; automatyczna konserwacja spróbuje później.",
        TextKey::AddonToolUpdateFailedStale => "Nie udało się zaktualizować programu, a dostępna jest nowsza wersja. Automatyczna konserwacja spróbuje później. Aby zaktualizować go teraz, użyj pierwotnej metody instalacji, a następnie sprawdź dodatek.",
        TextKey::AddonToolUpdateVersions => "{program}: zainstalowana wersja {installed}, najnowsza wersja {latest}.",
        TextKey::AddonToolVersionHelp => "Nie udało się odczytać wersji narzędzia. Sprawdź skonfigurowany program i jego uprawnienia.",
        TextKey::AddonToolUnavailableHelp => "Serwer nie może znaleźć tego programu. Sprawdź instalację i ścieżkę do pliku wykonywalnego na serwerze. Zapisz ustawienie i ponownie sprawdź dodatek.",
        TextKey::AddonToolBusyHelp => "Oczekiwanie na zwolnienie narzędzia; aktywne odtwarzanie nie jest przerywane.",
        TextKey::AddonToolCleanupHelp => "Zatrzymaj serwer, skaner oraz wszystkie powiązane procesy dostawcy i narzędzia. W katalogu instalacji serwera uruchom polecenie odzyskiwania offline dla tego narzędzia z jawnym potwierdzeniem, zastępując <absolute-executable-path> skonfigurowaną ścieżką bezwzględną. W systemie Windows użyj ersatzrs-web.exe. Dla własnego profilu dodaj --state-dir z jego katalogiem bezwzględnym. Dopiero potem uruchom ponownie. Usuwa to blokadę bezpieczeństwa procesów; nie naprawia programu.",
        TextKey::AddonListDiskWarnings => "Ostrzeżenia o użyciu dysku",
        TextKey::AddonListDiskWarningGb => "Ta lista: ostrzegaj od (GB)",
        TextKey::AddonListsCombinedDiskWarningGb => "Wszystkie listy dodatków łącznie: ostrzegaj od (GB)",
        TextKey::AddonListDiskWarningHelp => "Całkowite dziesiętne GB (1 GB = 1 000 000 000 bajtów). 0 wyłącza tylko to ostrzeżenie. Osiągnięcie lub przekroczenie progu wyświetla jedynie ostrzeżenie o stanie; nie zatrzymuje pobierania ani nie usuwa plików.",
        TextKey::AddonListDiskWarningFailed => "Nie udało się wczytać lub zapisać ostrzeżenia o użyciu dysku. Odśwież stronę i spróbuj ponownie.",
        TextKey::ScanWorkerTitle => "Usługa skanowania",
        TextKey::ScanWorkerUnavailableBrief => "Usługa skanowania jest niedostępna",
        TextKey::ScanWorkerUnavailableHelp => "Usługa skanowania jest niedostępna. Nie można uruchomić nowych skanów. Sprawdź dzienniki i upewnij się, że wszystkie pozostałe lokalne procesy FFprobe zostały zatrzymane przed ponownym uruchomieniem ErsatzRS.",
        TextKey::PlaybackDataAccessTitle => "Dostęp do danych odtwarzania",
        TextKey::LegacyMpegTsCapacityBrief => "Starszy tryb MPEG-TS wymaga co najmniej dwóch aktywnych miejsc transkodowania",
        TextKey::LegacyMpegTsCapacityHelp => "Włączony kanał korzysta z natywnego starszego trybu MPEG-TS. Proces opakowujący i koder programu wymagają dwóch oddzielnych aktywnych miejsc transkodowania. Zwiększ limit aktywnych transkodowań do co najmniej 2 lub wybierz inny tryb strumieniowania.",
        TextKey::TeletextBroadcastCheck => "Kontrola emisji",
        TextKey::TeletextStatusNotLive => "Nie na antenie",
        TextKey::TeletextStatusLive => "Na antenie",
        TextKey::TeletextStatusPublished => "Opublikowano",
        TextKey::TeletextStatusUnpublished => "Zmiany nieopublikowane",
        TextKey::TeletextStatusNoSource => "Dla tego kanału nie włączono jeszcze żadnego źródła. Włącz je poniżej.",
        TextKey::TeletextStatusRouteBlocked => "Tryb strumieniowania tego kanału nie przenosi teletekstu. Otwórz kontrolę emisji, aby zobaczyć rozwiązanie.",
        TextKey::TeletextStatusFailed => "Ostatnia próba emisji nie powiodła się. Otwórz kontrolę emisji, aby poznać przyczynę.",
        TextKey::TeletextStatusNotPublished => "Teletekst jest skonfigurowany, ale jeszcze nieopublikowany. Sprawdź i opublikuj go poniżej.",
        TextKey::TeletextStatusPendingDetail => "Teletekst jest opublikowany. Nowsze sprawdzenie czeka na publikację.",
        TextKey::TeletextStatusLiveDetail => "Teletekst jest opublikowany i właśnie nadawany z tym kanałem.",
        TextKey::TeletextStatusPublishedIdle => "Zapisano publikację. Sprawdź osobno dostępność i aktywne wyjścia.",
        TextKey::TeletextPageSetTitle => "Zestaw stron",
        TextKey::TeletextPageSetHelp => "Wszystkie strony, które widzowie mogą wywołać na tym kanale.",
        TextKey::TeletextPageSetEmpty => "Brak stron",
        TextKey::TeletextPageSetEmptyHelp => "Włącz poniżej dodatek, aby dodać strony.",
        TextKey::TeletextPageSetPages => "Strony",
        TextKey::TeletextPageSetSource => "Źródło",
        TextKey::TeletextPageSetStatus => "Stan",
        TextKey::TeletextPageSetAddon => "dodatek",
        TextKey::TeletextPageSetRangeUnknown => "Wybierane przez dodatek",
        TextKey::TeletextPageSetStart => "Strona startowa dla widzów:",
        TextKey::TeletextSourceOn => "Włączone dla tego kanału",
        TextKey::TeletextSourceOff => "Wyłączone dla tego kanału",
        TextKey::TeletextSourceDisabled => "Dodatek niedostępny",
        TextKey::TeletextSourceMissing => "Dodatek niezainstalowany",
        TextKey::TeletextSourceNeedsAttention => "Wymaga uwagi",
        TextKey::TeletextSourceHelp => "Ustawienia stron, które ten dodatek tworzy na tym kanale.",
        TextKey::TeletextSourceUnavailableHelp => "Tego dodatku nie można teraz użyć, więc nie dodaje stron. Ten kanał ma dla niego jeszcze starą selekcję.",
        TextKey::TeletextSourceFixAddon => "Zarządzaj dodatkami",
        TextKey::TeletextSourceEnable => "Włącz dla tego kanału",
        TextKey::TeletextSourceEnableHelp => "Zaczyna od domyślnych ustawień dodatku. Możesz je potem zmienić.",
        TextKey::TeletextSourceSettings => "Ustawienia",
        TextKey::TeletextGuideSetup => "Skonfiguruj przewodnik TV",
        TextKey::TeletextGuideRepair => "Napraw przewodnik TV",
        TextKey::TeletextGuideRepairHelp => "Użyj domyślnych ustawień zaktualizowanego dodatku dla tego kanału. Poprzedni profil zostanie zachowany.",
        TextKey::TeletextGuidePreviewAction => "Podgląd przewodnika TV",
        TextKey::TeletextGuidePublished => "Przewodnik po programach opublikowano na kanale {number}.",
        TextKey::TeletextGuidePublish => "Opublikuj na kanale {number}",
        TextKey::TeletextGuideAdvanced => "Ustawienia zaawansowane i edytor stron",
        TextKey::TeletextSourceAdvanced => "Inne zestawy ustawień",
        TextKey::TeletextSettingSource => "Wartość",
        TextKey::TeletextSettingDefault => "Domyślna wartość dodatku",
        TextKey::TeletextSettingCustom => "Własna wartość",
        TextKey::TeletextGuideSourceTitle => "Kanały w przewodniku",
        TextKey::TeletextGuideSourceHelp => "Zapisywane dla tego kanału i używane przy każdym sprawdzeniu.",
        TextKey::TeletextGuideSourceSummary => "Kanały w przewodniku:",
        TextKey::TeletextGuideSourceNone => "brak (strony bez danych programu)",
        TextKey::TeletextCustomPagesTitle => "Własne strony",
        TextKey::TeletextCustomPagesNone => "Jeszcze brak",
        TextKey::TeletextCustomPagesHelp => "Strony tworzone samodzielnie, na przykład w QTeletextMaker.",
        TextKey::TeletextCustomPagesEmpty => "Na tym kanale nie ma jeszcze własnych stron",
        TextKey::TeletextPublishTitle => "Sprawdź i opublikuj",
        TextKey::TeletextPublishHelp => "Nic nie trafia na antenę, dopóki nie opublikujesz.",
        TextKey::TeletextPublishAdvanced => "Zaawansowane: wybór skryptu Lua i bieżący przewodnik",
        TextKey::TeletextStepCheck => "Sprawdź",
        TextKey::TeletextStepPreview => "Podgląd",
        TextKey::TeletextStepPublish => "Opublikuj",
        TextKey::TeletextCheckTechnical => "Szczegóły techniczne",
        TextKey::TeletextCheckTechnicalHelp => "Te wartości są już wypełnione. Zmieniaj je tylko, jeśli wiesz dlaczego.",
        TextKey::TeletextScriptNotice => "Skrypt Lua wybiera teraz teletekst tego kanału. Jego sprawdzenie jest w sekcji Zaawansowane.",
        TextKey::TeletextChannelTitle => "Teletekst kanału",
        TextKey::TeletextChannelBaseHelp => "Wybierz, które strony teletekstu widzowie otrzymają na tym kanale. Zapisanie niczego nie emituje; publikujesz osobno poniżej.",
        TextKey::TeletextChannelEmpty => "Brak dostępnego dodatku teletekstu. Najpierw zainstaluj lub włącz dodatek.",
        TextKey::TeletextChannelProfiles => "Profile",
        TextKey::TeletextProfileCreate => "Nowy zestaw ustawień",
        TextKey::TeletextProfileSave => "Zapisz ustawienia",
        TextKey::TeletextProfileName => "Nazwa tego zestawu",
        TextKey::TeletextProfileSharedHelp => "Zestaw ustawień może być współdzielony przez kilka kanałów. Zmiana dotyczy każdego kanału, który go używa.",
        TextKey::TeletextBindingProfile => "Zestaw ustawień używany przez ten kanał",
        TextKey::TeletextBindingSave => "Użyj tego zestawu",
        TextKey::TeletextBindingOff => "Wyłącz dla tego kanału",
        TextKey::TeletextBindingNone => "Nie wybrano profilu",
        TextKey::TeletextProfileInheritHelp => "Domyślna wartość dodatku podąża za wartością dodatku. Wybierz Własna wartość, aby ustawić ją tutaj; pusta własna wartość to coś innego niż domyślna.",
        TextKey::TeletextProfileOverride => "Nadpisz",
        TextKey::TeletextProfileValue => "Wartość nadpisania",
        TextKey::TeletextProfileReference => "Lokalizacja sekretu",
        TextKey::TeletextProfileConfigured => "Konfiguracja poprawna",
        TextKey::TeletextProfileMissingInstallation => "Pakiet nie jest zainstalowany",
        TextKey::TeletextProfileDisabledInstallation => "Pakiet jest wyłączony",
        TextKey::TeletextProfileIncompatibleInstallation => "Pakiet jest niezgodny",
        TextKey::TeletextProfileInvalidSettings => "Ustawienia profilu są nieprawidłowe",
        TextKey::TeletextProfileDeleted => "Profil został usunięty",
        TextKey::TeletextProfileStaleInstallation => "Pakiet się zmienił; sprawdź i zapisz profil ponownie",
        TextKey::TeletextAdminConflict => "Ta konfiguracja się zmieniła. Sprawdź aktualne wartości przed ponownym zapisem.",
        TextKey::TeletextAdminInvalid => "Nie można zapisać ustawień. Sprawdź profil, wybór i wartości pól.",
        TextKey::TeletextAdminUnavailable => "Konfiguracja teletekstu jest niedostępna. Sprawdź dostępność aplikacji i bazy danych, a następnie spróbuj ponownie.",
        TextKey::TeletextAdminSaved => "Zapisano konfigurację podstawową. Walidacja i publikacja stron pozostają osobnymi krokami.",
        TextKey::TeletextAdminWrongAddon => "Profil nie należy do tego dodatku. Sprawdź wybór.",
        TextKey::TeletextAdminLimit => "Ustawienia przekraczają obsługiwane limity konfiguracji. Zmniejsz wartości profilu lub liczbę wyborów.",
        TextKey::TeletextProfileRedacted => "Zapisanej tajnej wartości nie można tutaj wyświetlić. Odziedzicz poprawne ustawienie lub zastąp je lokalizacją sekretu.",
        TextKey::TeletextProfileRepairHelp => "Ten profil zawiera ustawienia, których nie można bezpiecznie edytować z bieżącym dodatkiem. Utwórz nowy profil ze sprawdzonymi wartościami i wybierz go jawnie. Istniejący wybór kanału nadal można wyłączyć.",
        TextKey::TeletextEffectiveAuthoringTitle => "Strony aktywnego wyboru Scripted",
        TextKey::TeletextEffectiveAuthoringHelp => "Zweryfikuj profile wybrane przez bieżący skrypt i zapisz nowy szkic. Możesz uwzględnić wybrane poniżej kanały programu TV. Zapisanie nie publikuje stron.",
        TextKey::TeletextEffectiveAuthoringUnavailable => "Wymagany jest aktywny wybór Scripted i prawidłowe ustawienia projektowania.",
        TextKey::TeletextEffectiveAuthoringAbsent => "Bieżący skrypt wyłącza cały teletekst. Zapisz szkic bez teletekstu i bez adresu strony.",
        TextKey::TeletextEffectiveScopeExpiry => "Ten wybór Scripted jest ważny do:",
        TextKey::TeletextPreviewAbsent => "Ten szkic nie wybiera stron teletekstu. Nie ma strony do wyświetlenia.",
        TextKey::TeletextEffectiveEditorUnavailable => "Eksport i import szkiców Scripted w edytorze nie są jeszcze połączone. Zapisany szkic pozostaje dostępny do podglądu i sprawdzonej publikacji.",
        TextKey::TeletextAuthoringTitle => "Projekty stron",
        TextKey::TeletextAuthoringHelp => "Sprawdzenie buduje wszystkie strony z bieżących ustawień i zapisuje je jako szkic z podglądem. Emisja się nie zmienia. Poziom 2.5 jest eksperymentalny.",
        TextKey::TeletextAuthoringStaticHelp => "Wybierz poniżej kanały programu TV lub pozostaw je bez zaznaczenia, aby tworzyć strony statyczne.",
        TextKey::TeletextGuideChannels => "Kanały programu TV (opcjonalnie)",
        TextKey::TeletextGuideChannelsHelp => "Wybierz kanały, których program TV ma znaleźć się w tym szkicu. Bez zaznaczenia powstaną strony statyczne. Zapisanie nie zmienia emisji. Publikowanie osobno sprawdza, czy zapisany program jest nadal aktualny.",
        TextKey::TeletextGuideChannelsUnavailable => "Przygotowanie programu TV jest niedostępne. Projekty stron statycznych pozostają dostępne.",
        TextKey::TeletextAuthoringUnavailable => "Weryfikacja szkicu wymaga poprawnie skonfigurowanych zasad tworzenia i włączonego wyboru profili.",
        TextKey::TeletextDesignName => "Nazwa szkicu",
        TextKey::TeletextEntryProducer => "Dodatek strony początkowej",
        TextKey::TeletextEntryPage => "Strona początkowa (100–899)",
        TextKey::TeletextEntrySubpage => "Podstrona początkowa (hex)",
        TextKey::TeletextV1Region => "Region znaków poziomu 1",
        TextKey::TeletextV1WesternLatin => "Łaciński zachodni",
        TextKey::TeletextResourceLifecycle => "Rekordy aktualizacji zasobów (JSON)",
        TextKey::TeletextResourceLifecycleHelp => "Podaj jawny rekord aktualizacji dla każdej strony zasobów. [] jest poprawne, gdy nie ma zasobów.",
        TextKey::TeletextValidateSaveDraft => "Sprawdź",
        TextKey::TeletextDraftSaved => "Szkic zapisany. Podgląd i publikacja to osobne kroki.",
        TextKey::TeletextEditorTitle => "Edytuj w QTeletextMaker",
        TextKey::TeletextEditorHelp => "Pobierz ZIP, rozpakuj go i edytuj strony TTI w QTeletextMaker. Eksport zawiera oryginalne metadane i wymagane pliki zasobów.",
        TextKey::TeletextEditorOwnershipHelp => "Można zmieniać tylko swobodną treść i zadeklarowane własne strefy. Wygenerowany program, tożsamości stron i deklaracje zasobów są chronione. Nieobsługiwane zmiany są odrzucane.",
        TextKey::TeletextEditorTemplateHelp => "Zmiany szablonów dodatku wymagają jawnej aktualizacji jego wersji; import szkicu nie zmienia zainstalowanych pakietów.",
        TextKey::TeletextEditorImportHelp => "Wybierz niezmienione metadane .ersatzrs.json oraz wszystkie pliki .tti i .dvb z tego samego eksportu, także niezmienione. Zachowaj oryginalne nazwy plików.",
        TextKey::TeletextEditorNoPublicationHelp => "Import sprawdza i zapisuje nieopublikowany szkic do podglądu. Żądanie i potwierdzenie publikacji pozostają osobnymi czynnościami.",
        TextKey::TeletextEditorUnavailable => "Eksport i import dla edytora są niedostępne, ponieważ nie można było zweryfikować aktualnego stanu projektu. Odśwież podgląd.",
        TextKey::TeletextEditorExportPage => "Pobierz tę stronę i podstronę",
        TextKey::TeletextEditorExportSet => "Pobierz wszystkie strony",
        TextKey::TeletextEditorSidecar => "Metadane eksportu (.ersatzrs.json)",
        TextKey::TeletextEditorFiles => "Pliki stron i zasobów (.tti, .dvb)",
        TextKey::TeletextEditorImport => "Sprawdź i importuj jako szkic",
        TextKey::TeletextObjectCopyTitle => "Kopiuj definicję obiektu",
        TextKey::TeletextObjectCopyHelp => "Utwórz nieopublikowaną kopię w tym samym zasobie. Edytuj nowy eksport w QTeletextMaker i opublikuj go osobno.",
        TextKey::TeletextObjectCopySource => "Obiekt źródłowy",
        TextKey::TeletextObjectCopyNumber => "Wolny numer obiektu",
        TextKey::TeletextObjectCopyAction => "Utwórz kopię roboczą",
        TextKey::TeletextObjectCopyCurrentHelp => "Otwórz bieżącą wersję roboczą, aby skopiować obiekt.",
        TextKey::TeletextObjectCopyInvalid => "Wybierz istniejący obiekt źródłowy i wolny numer obiektu w tym samym zasobie.",
        TextKey::TeletextSecondaryDefaultTitle => "Uzgodnienie drugiego zestawu znaków",
        TextKey::TeletextSecondaryDefaultHelp => "Zastosuj jawny wybór do dziedziczących stron tego dodatku. Źródła i jawne ustawienia stron/magazynów pozostają bez zmian. Zapisz szkic; publikuj osobno.",
        TextKey::TeletextSecondaryDefaultChoice => "Uzgodnienie",
        TextKey::TeletextSecondaryDefaultOriginal => "Oryginalne (zależne od odbiornika)",
        TextKey::TeletextSecondaryDefaultNone => "Bez drugiego zestawu G0",
        TextKey::TeletextSecondaryDefaultDesignated => "Jawny drugi zestaw G0",
        TextKey::TeletextSecondaryDefaultCode => "Kod zestawu (EN 300 706 tabela 33, dwie cyfry szesnastkowe)",
        TextKey::TeletextSecondaryDefaultSave => "Zapisz uzgodnienie jako szkic",
        TextKey::TeletextSecondaryDefaultCurrentHelp => "Otwórz bieżącą wersję szkicu, aby zmienić uzgodnienie.",
        TextKey::TeletextSecondaryDefaultInvalid => "Nie można zapisać uzgodnienia. Sprawdź kod i bieżący szkic; chronione strony pozostają bez zmian.",
        TextKey::TeletextObjectRemoveTitle => "Usuń nieużywany obiekt",
        TextKey::TeletextObjectRemoveHelp => "Usuń z tego szkicu nieużywaną dodaną definicję. Oryginalne definicje oraz obiekty używane przez wywołanie lub ustawienie domyślne są chronione. Emisja zmienia się dopiero po jawnej publikacji.",
        TextKey::TeletextObjectRemoveTarget => "Nieużywany dodany obiekt",
        TextKey::TeletextObjectRemoveAction => "Usuń ze szkicu",
        TextKey::TeletextObjectRemoveCurrentHelp => "Otwórz bieżącą rewizję szkicu, aby usunąć nieużywany obiekt.",
        TextKey::TeletextObjectRemoveInvalid => "Nie można usunąć tego obiektu. Wybierz nieużywaną dodaną definicję w bieżącym szkicu; obiekty oryginalne, wskazywane i domyślne pozostają chronione.",
        TextKey::TeletextObjectAddTitle => "Dodaj definicję obiektu",
        TextKey::TeletextObjectAddHelp => "Utwórz pustą definicję w istniejącym zasobie POP/GPOP. Powstanie nowa wersja robocza; publikacja pozostaje osobnym krokiem.",
        TextKey::TeletextObjectAddResource => "Zasób",
        TextKey::TeletextObjectAddType => "Typ obiektu",
        TextKey::TeletextObjectAddAction => "Utwórz pustą definicję",
        TextKey::TeletextObjectAddInvalid => "Zasób, typ lub nowy numer obiektu jest nieprawidłowy, należy do innego projektu lub jest już używany.",
        TextKey::TeletextResourceBankTitle => "Utwórz bank zasobów",
        TextKey::TeletextResourceBankHelp => "Utwórz pusty bank POP/GPOP w nowym szkicu. Jawnie podaj wszystkie wartości aktualizacji. Strony źródłowe i zainstalowane pakiety pozostają bez zmian; publikuj osobno.",
        TextKey::TeletextResourceDisplay => "Strona wyświetlana / podstrona",
        TextKey::TeletextResourceBankKind => "Typ zasobu",
        TextKey::TeletextResourceBankPage => "Strona zasobu (trzy cyfry szesnastkowe)",
        TextKey::TeletextResourceBankSubpage => "Podstrona logiczna (S1)",
        TextKey::TeletextResourceBankCounter => "Licznik aktualizacji",
        TextKey::TeletextResourceBankUpdate => "Stan aktualizacji",
        TextKey::TeletextResourceBankUnchanged => "Bez zmian",
        TextKey::TeletextResourceBankChanged => "Zmieniono",
        TextKey::TeletextResourceBankMoreSubpages => "Dalej są kolejne podstrony",
        TextKey::TeletextResourceBankFinalSubpage => "Ostatnia podstrona",
        TextKey::TeletextResourceBankLastSubpage => "Ostatnia podstrona logiczna",
        TextKey::TeletextResourceBankAction => "Utwórz bank w szkicu",
        TextKey::TeletextResourceBankInvalid => "Sprawdź stronę wyświetlaną, adres POP/GPOP i jawne wartości aktualizacji. Bank musi być nowy i prawidłowy.",
        TextKey::TeletextSubpageAnnouncementTitle => "Zgłoś podstronę zasobu",
        TextKey::TeletextSubpageAnnouncementHelp => "Wybierz co najmniej jedną stronę wyświetlaną i istniejącą podstronę zasobu. Można rozszerzyć tylko już wybraną stronę zasobu. Powstanie szkic; publikuj osobno.",
        TextKey::TeletextSubpageAnnouncementDisplays => "Strony wyświetlane / podstrony (co najmniej jedna)",
        TextKey::TeletextSubpageAnnouncementAction => "Zapisz zgłoszenie w szkicu",
        TextKey::TeletextSubpageAnnouncementInvalid => "Wybierz prawidłowe strony wyświetlane i istniejącą podstronę ich wybranego zasobu POP/GPOP. Nie zapisano żadnych zmian.",
        TextKey::TeletextObjectAttachmentTitle => "Powiąż istniejącą stronę zasobów",
        TextKey::TeletextObjectAttachmentHelp => "Wybierz istniejącą stronę dla roli bez wybranej strony. Istniejące wywołania obiektów pozostają bez zmian. Ta operacja zapisuje szkic. Opublikuj go osobno.",
        TextKey::TeletextObjectAttachmentAction => "Zapisz powiązanie jako szkic",
        TextKey::TeletextObjectAttachmentRestoreTitle => "Cofnij powiązanie strony zasobów",
        TextKey::TeletextObjectAttachmentRestoreHelp => "Przywróć tej roli pierwotny stan bez wybranej strony. Pozostałe zmiany szkicu zostaną zachowane. Ta operacja zapisuje szkic. Opublikuj go osobno.",
        TextKey::TeletextObjectAttachmentRestoreAction => "Zapisz cofnięcie jako szkic",
        TextKey::TeletextObjectSelectionTitle => "Wybierz strony zasobów i wywołania obiektów",
        TextKey::TeletextObjectSelectionHelp => "Wybierz istniejące strony POP/GPOP i DRCS/GDRCS i jawnie zmień razem istniejące wywołania zasobów. Wywołania nigdy nie zmieniają się automatycznie; uwzględnij wszystkie miejsca użycia. Ta operacja zapisuje szkic. Opublikuj go osobno.",
        TextKey::TeletextObjectSelectionPageTarget => "Strona zasobu",
        TextKey::TeletextObjectSelectionMask => "Wymagane podstrony (maska szesnastkowa)",
        TextKey::TeletextObjectSelectionMaskHelp => "Wpisz 1–4 cyfry szesnastkowe. Bit 0 zgłasza S1=0, aż do bitu 15 dla S1=15. Zgłoś wszystkie wymagane podstrony wybranej strony.",
        TextKey::TeletextObjectSelectionCalls => "Wywołanie zasobu",
        TextKey::TeletextObjectSelectionMainCalls => "Jawne wywołanie Main",
        TextKey::TeletextObjectSelectionCaller => "Obiekt wywołujący",
        TextKey::TeletextObjectSelectionCommand => "Indeks polecenia (zaczyna się od 0)",
        TextKey::TeletextObjectSelectionCurrentTarget => "Bieżący cel",
        TextKey::TeletextObjectSelectionOffset => "Przesunięcie początku (wiersz, kolumna)",
        TextKey::TeletextObjectSelectionNoOffset => "Brak jawnego przesunięcia",
        TextKey::TeletextObjectSelectionCallTarget => "Cel wywołania",
        TextKey::TeletextObjectSelectionAction => "Zapisz wybór jako szkic",
        TextKey::TeletextObjectSelectionInvalid => "Wybrane strony, maski podstron lub skoordynowane wywołania są nieprawidłowe albo nieaktualne. Nie zapisano zmian.",
        TextKey::TeletextResourceEditCurrentHelp => "Otwórz bieżącą wersję szkicu, aby zmienić banki zasobów lub zgłoszenia.",
        TextKey::TeletextObjectAddCurrentHelp => "Otwórz bieżącą rewizję wersji roboczej, aby dodać definicję obiektu.",
        TextKey::TeletextObjectTypeActive => "Aktywny",
        TextKey::TeletextObjectTypeAdaptive => "Adaptacyjny",
        TextKey::TeletextObjectTypePassive => "Pasywny",
        TextKey::TeletextEditorLimit => "Pliki edytora przekraczają skonfigurowane limity rozmiaru lub przetwarzania. Zmniejsz zestaw obsługiwanych stron lub sprawdź skonfigurowane limity. Emisja pozostaje bez zmian.",
        TextKey::TeletextEditorMismatch => "Import odrzucony: pliki lub metadane nie pasują do oryginalnego eksportu lub aktualnego projektu. Odśwież podgląd i użyj plików z tego samego eksportu.",
        TextKey::TeletextEditorProtected => "Import odrzucony: zmieniono chronioną lub nieobsługiwaną część strony. Edytuj tylko swobodną treść lub zadeklarowane własne strefy.",
        TextKey::TeletextEditorNoChanges => "Import nie zawiera obsługiwanych zmian stron. Przed importem zmień swobodną treść lub własną strefę.",
        TextKey::TeletextEditorSyntax => "Import odrzucony: strona TTI jest nieprawidłowa lub używa nieobsługiwanej składni. Sprawdź wskazaną stronę i pozycję.",
        TextKey::TeletextEditorMissingReceipt => "Potwierdzenie oryginalnego eksportu jest niedostępne. Przed importem wyeksportuj projekt ponownie.",
        TextKey::TeletextDeliveryTitle => "Wyjście aktywnych strumieni",
        TextKey::TeletextDeliveryHelp => "Każdy wpis opisuje jedno obserwowane wyjście. Dostarczenie nie potwierdza wyświetlania w kliencie ani u innych widzów. Odśwież stronę; ostatnie potwierdzenie dotyczy wcześniejszego dostarczenia.",
        TextKey::TeletextDeliveryUnavailable => "Obserwacja wyjścia jest niedostępna.",
        TextKey::TeletextDeliveryEmpty => "Nie zaobserwowano aktywnego wyjścia.",
        TextKey::TeletextDeliveryIncomplete => "Niektórych wyjść nie zarejestrowano. Lista jest niepełna.",
        TextKey::TeletextDeliveryLabel => "Wyjście",
        TextKey::TeletextDeliveryRequested => "Żądane wyjście",
        TextKey::TeletextDeliveryConfirmed => "Ostatnie potwierdzone dostarczenie",
        TextKey::TeletextDeliveryWaiting => "Oczekiwanie na pełne dostarczenie.",
        TextKey::TeletextDeliveryApplied => "Żądane wyjście dostarczono.",
        TextKey::TeletextDeliveryRejected => "Żądaną zmianę odrzucono.",
        TextKey::TeletextDeliveryUnconfirmed => "Nie potwierdzono dostarczenia.",
        TextKey::TeletextDeliveryAbsent => "Brak autorskich stron",
        TextKey::TeletextDeliveryGeneration => "Generacja",
        TextKey::TeletextFieldRevision => "Odświeżenie pól",
        TextKey::TeletextFieldReady => "Powiązane pola odświeżone.",
        TextKey::TeletextFieldFailed => "Puste pola dynamiczne na stronach {pages}: dane programu niedostępne. Sprawdź dane programu. Pozostałe strony oraz dźwięk i obraz działają dalej.",
        TextKey::TeletextFieldLastFailure => "Ostatnie potwierdzone puste pola na stronach {pages}, zaobserwowane o {at}. Informacja pozostaje do przywrócenia pól w późniejszej potwierdzonej transmisji.",
        TextKey::TeletextFieldHealthTitle => "Własne pola teletekstu",
        TextKey::TeletextFieldHealthBrief => "Opublikowane własne strony mają puste pola dynamiczne",
        TextKey::TeletextFieldHealthHelp => "Kanał/strony: {pages}. Ostatnia potwierdzona transmisja zawiera puste pola dynamiczne, ponieważ dane programu były niedostępne. Otwórz stronę teletekstu kanału i sprawdź dane programu. Pozostałe strony oraz dźwięk i obraz działają dalej. Ostrzeżenie pozostaje do przywrócenia pól w późniejszej potwierdzonej transmisji.",
        TextKey::TeletextGuideRuntimeSnapshot => "Wersja przewodnika",
        TextKey::TeletextGuideInitialSeed => "Pierwotny przewodnik",
        TextKey::TeletextGuideFresh => "Aktualny w chwili obserwacji",
        TextKey::TeletextGuideStaticOnly => "Tylko strony statyczne",
        TextKey::TeletextGuideFull => "Pełny teletekst dostępny",
        TextKey::TeletextGuideNoPages => "Brak prawidłowych stron teletekstu",
        TextKey::TeletextGuideUnavailable => "Przewodnik niedostępny",
        TextKey::TeletextGuideLastSuccess => "Ostatnie udane odświeżenie",
        TextKey::TeletextGuideLastFailure => "Ostatnia nieudana próba",
        TextKey::TeletextGuideNext => "Następna próba",
        TextKey::TeletextGuideRetry => "Zaplanowano automatyczne ponowienie",
        TextKey::TeletextGuideSource => "Źródło zmienione lub niedostępne",
        TextKey::TeletextGuidePreparation => "Błąd przygotowania lub brak wolnych zasobów",
        TextKey::TeletextGuideReview => "Wymagana weryfikacja",
        TextKey::TeletextGuideReadLimit => "Wartość guide_limits.{counter} wyniosłaby {attempted} przy limicie {maximum}. Uwzględnij pierwszy odczyt i obie kontrole aktualności. Sprawdź i zaimportuj oba pliki limitów dla wszystkich kanałów, a następnie wybierz „{recheck}”.",
        TextKey::TeletextGuideRecheck => "Sprawdź ponownie konserwację",
        TextKey::TeletextGuideQueued => "Zaplanowano ponowną kontrolę",
        TextKey::TeletextGuideRevoked => "Cofnięto autoryzację",
        TextKey::TeletextGuideOverdue => "Opóźniona konserwacja",
        TextKey::TeletextGuideStale => "Zachowany nieaktualny przewodnik",
        TextKey::TeletextGuideCapturedAt => "Przewodnik pobrany o",
        TextKey::TeletextGuideCurrentPreview => "Aktualny przewodnik TV",
        TextKey::TeletextGuideCurrentPreviewHelp => "Przeglądaj wybrany przewodnik według strony i podstrony. Ten widok tylko do odczytu nie zmienia zapisanych projektów ani nie publikuje stron. Podgląd nie potwierdza dostarczenia widzowi.",
        TextKey::TeletextGuideMaintenanceTitle => "Utrzymanie przewodnika TV",
        TextKey::TeletextGuideMaintenanceDisabled => "Automatyczne odświeżanie nie jest włączone. Ta kontrola go nie włącza.",
        TextKey::TeletextGuideMaintenanceEmpty => "Brak przewodników zarejestrowanych do automatycznego odświeżania.",
        TextKey::TeletextGuideMaintenanceSummary => "Zapisane przewodniki: aktualne {fresh}, nieaktualne {stale}, niedostępne {unavailable}, wycofane {revoked}. Zadania: wymagana ocena {needs-review}, aktywna obsługa {owned}. Nieprawidłowe dane {invalid metadata}; niepełny przegląd: {incomplete}. Te obserwacje nie potwierdzają dostarczenia strumienia ani wyświetlania w kliencie.",
        TextKey::TeletextGuideAttentionChannels => "Sprawdź bieżący przewodnik tych kanałów (do 16): {numbers}.",
        TextKey::TeletextGuidePreviewUnavailable => "Podgląd bieżącego przewodnika jest niedostępny. Sprawdź stronę i podstronę, a następnie konserwację przewodnika TV w kontroli stanu.",
        TextKey::TeletextGuideMaintenanceUnavailable => "Nie udało się ocenić utrzymania przewodnika. Sprawdź konfigurację i zapisany stan.",
        TextKey::TeletextGuideMissingAuthorization => "Brak autoryzacji odświeżania dla {count} wybranych przewodników bazowych. Przygotuj przewodnik ponownie, poproś o publikację i opublikuj go jawnie. Zwykłe odtwarzanie dźwięku i obrazu pozostaje dostępne.",
        TextKey::TeletextPublicationTitle => "Opublikuj zapisany projekt",
        TextKey::TeletextPublicationHelp => "Poproś o publikację tej zapisanej wersji, a następnie opublikuj sprawdzony wniosek. Zapisanie lub podgląd szkicu nie publikuje go.",
        TextKey::TeletextPublicationUnrequested => "Ta zapisana wersja nie ma oczekującego wniosku o publikację. Dotychczas wybrane strony pozostają bez zmian.",
        TextKey::TeletextPublicationPending => "Złożono wniosek o publikację tej zapisanej wersji. Nie została jeszcze wybrana dla strumieni.",
        TextKey::TeletextPublicationSelected => "Ta zapisana rewizja jest wybrana. Nie potwierdza to jej zastosowania w strumieniu; każde zgodne wyjście sprawdza zmiany przed zastosowaniem.",
        TextKey::TeletextPublicationUnavailable => "Publikacja tej zapisanej wersji jest niedostępna. Sprawdź aktualne ustawienia i walidację przed ponownym wnioskiem.",
        TextKey::TeletextPublicationRequest => "Poproś o publikację",
        TextKey::TeletextPublicationPublish => "Opublikuj żądane strony",
        TextKey::TeletextPublicationConflict => "Projekt, wybór lub stan publikacji uległ zmianie. Ponownie wczytaj dokładnie tę wersję i sprawdź ją przed kolejną próbą.",
        TextKey::TeletextPublicationRequestSaved => "Zapisano wniosek o publikację. Strony wybrane dla strumieni nie zostały zmienione.",
        TextKey::TeletextPublicationSelectedSaved => "Żądane strony są wybrane. Rzeczywiste zastosowanie jest sprawdzane osobno dla każdego zgodnego wyjścia.",
        TextKey::TeletextPublicationReplacePending => "Wniosek dla tej wersji zastępuje oczekujący wniosek dla innego projektu. Strony obecnie wybrane dla strumieni pozostają bez zmian.",
        TextKey::TeletextPreviewTitle => "Podgląd",
        TextKey::TeletextPreviewHelp => "Ten podgląd używa zweryfikowanego modelu. Nagłówek odbiornika, obraz wideo i nierozwiązane obszary są oznaczone osobno. Poziom 2.5 jest eksperymentalny; obsługa w klientach może być niepełna.",
        TextKey::AtlasIndex => "Indeks stron",
        TextKey::AtlasSave => "Zapisz teletekst",
        TextKey::AtlasSettings => "Ustawienia strony",
        TextKey::AtlasColours => "Kolorowe przyciski",
        TextKey::AtlasWhite => "Biały",
        TextKey::AtlasMagenta => "Magenta",
        TextKey::AtlasBlue => "Niebieski",
        TextKey::AtlasNoLink => "Brak odsyłacza",
        TextKey::AtlasReveal => "Pokaż tekst",
        TextKey::AtlasHide => "Ukryj tekst",
        TextKey::AtlasCycle => "Czas wyświetlania podstrony (sekundy)",
        TextKey::AtlasPause => "Pauza",
        TextKey::AtlasAddPages => "Dodaj strony",
        TextKey::AtlasTemplate => "Szablon teletekstu",
        TextKey::AtlasSection => "Teletekst",
        TextKey::AtlasDraft => "Szkic",
        TextKey::AtlasPeriod => "Zakres programu",
        TextKey::AtlasPlay => "Odtwarzaj podstrony",
        TextKey::AtlasPublished => "Opublikowano",
        TextKey::AtlasAdvanced => "Edycja zaawansowana",
        TextKey::AtlasGuideIndex => "Indeks przewodnika",
        TextKey::AtlasGuidePage => "Program telewizyjny",
        TextKey::AtlasBanner => "Tekst banera",
        TextKey::AtlasBannerColour => "Kolor banera",
        TextKey::AtlasHeadingColour => "Kolor nagłówka",
        TextKey::AtlasTheme => "Wspólny motyw programu TV",
        TextKey::AtlasSubpages => "Podstrony",
        TextKey::AtlasNone => "Brak stron",
        TextKey::AtlasNoPreview => "Podgląd niedostępny",
        TextKey::AtlasUnsaved => "Niezapisane zmiany",
        TextKey::AtlasText => "Tekst strony",
        TextKey::AtlasChannelSource => "Źródło programu",
        TextKey::AtlasFrom => "Od strony",
        TextKey::AtlasClear => "Wyczyść",
        TextKey::AtlasAuto => "Automatycznie",
        TextKey::TeletextPreviewPage => "Strona",
        TextKey::TeletextPreviewSubpage => "Podstrona",
        TextKey::TeletextPreviewLoad => "Pokaż podgląd",
        TextKey::TeletextPreviewDiagnostics => "Problemy z weryfikacją i wyświetlaniem",
        TextKey::TeletextPreviewNoDiagnostics => "Brak nierozwiązanych problemów z wyświetlaniem tej strony.",
        TextKey::TeletextPreviewReceiverHeader => "Nagłówek odbiornika",
        TextKey::TeletextPreviewVideo => "Wideo",
        TextKey::TeletextPreviewUnresolved => "Nierozwiązane",
        TextKey::TeletextDraftMissing => "Żądany szkic lub wersja nie jest dostępna dla tego kanału.",
        TextKey::TeletextLayoutLimit => "Układ stron przekracza 16 KiB. Przed zapisem skróć tekst lub usuń strony.",
        TextKey::TeletextPageEncodingFailed => "Nie udało się wygenerować stron teletekstu. Sprawdź treść stron i wybrane profile dodatków.",
        TextKey::TeletextWorkBusy => "Wszystkie miejsca przetwarzania teletekstu są zajęte. Poczekaj na zakończenie podglądu, aktualizacji przewodnika lub publikacji i spróbuj ponownie.",
        TextKey::TeletextWorkExpired => "Pierwotny limit czasu upłynął. Wcześniej zapisany szkic nadal jest przechowywany.",
        TextKey::TeletextAuthoringRejected => "Nie udało się zweryfikować wybranych danych strony. Trwająca emisja pozostaje bez zmian.",
        TextKey::TeletextPreviewPosition => "Pozycja",
        TextKey::TeletextPreviewSource => "Oryginalne źródło",
        TextKey::TeletextPreviewReload => "Otwórz ponownie zapisany szkic",
        TextKey::TeletextPreviewEditorialTitle => "Granice edycji",
        TextKey::TeletextPreviewEditorialHelp => "Te granice pochodzą z tego zapisanego oryginału. Komórki poza zadeklarowanymi obszarami pozostają chronione; import wersji roboczej nie zmienia szablonu.",
        TextKey::TeletextPreviewRegion => "Obszar",
        TextKey::TeletextPreviewArea => "Obszar strony",
        TextKey::TeletextPreviewExtent => "Wiersze i kolumny (numerowane od zera)",
        TextKey::TeletextPreviewPermission => "Edycja",
        TextKey::TeletextPreviewFree => "Dowolna treść",
        TextKey::TeletextPreviewZone => "Obszar do wypełnienia",
        TextKey::TeletextPreviewGenerated => "Generowane automatycznie",
        TextKey::TeletextPreviewDynamicField => "Pole dynamiczne",
        TextKey::TeletextPreviewBinding => "Powiązanie",
        TextKey::TeletextPreviewNoEditorialMetadata => "Dla tej zapisanej strony nie zadeklarowano obszarów edycji.",
        TextKey::TeletextPreviewPanelLeft => "Lewy panel",
        TextKey::TeletextPreviewPanelMain => "Strona główna",
        TextKey::TeletextPreviewPanelRight => "Prawy panel",
        TextKey::TeletextNavIndex => "Indeks",
        TextKey::TeletextNavRed => "Czerwony",
        TextKey::TeletextNavGreen => "Zielony",
        TextKey::TeletextNavYellow => "Żółty",
        TextKey::TeletextNavCyan => "Cyjan",
        TextKey::TeletextAuthoringHealthTitle => "Konfiguracja tworzenia teletekstu",
        TextKey::TeletextAuthoringHealthAbsentBrief => "Tworzenie teletekstu nie jest skonfigurowane",
        TextKey::TeletextAuthoringHealthAbsentDetail => "Nie skonfigurowano zasad tworzenia teletekstu. Przygotowanie szkiców i podgląd są niedostępne; zwykłe odtwarzanie pozostaje bez zmian.",
        TextKey::TeletextAuthoringHealthValidBrief => "Ustawienia tworzenia teletekstu są prawidłowe",
        TextKey::TeletextAuthoringHealthValidDetail => "Ustawienia tworzenia teletekstu są prawidłowe. Każdy szkic i podgląd nadal wymaga walidacji w określonych granicach. Ta kontrola nie weryfikuje utworzonych stron, publikacji, pełnej obsługi poziomu 2.5 ani limitów pamięci.",
        TextKey::TeletextAuthoringHealthInvalidBrief => "Ustawienia tworzenia teletekstu są nieprawidłowe",
        TextKey::TeletextAuthoringHealthInvalidDetail => "Ustawienia tworzenia teletekstu są nieprawidłowe. Przygotowanie szkiców i podgląd są niedostępne; zwykłe odtwarzanie pozostaje bez zmian. Popraw ustawienia tworzenia teletekstu.",
        TextKey::TeletextAuthoringHealthUnreadableBrief => "Nie można odczytać ustawień tworzenia teletekstu",
        TextKey::TeletextAuthoringHealthUnreadableDetail => "Nie można odczytać ustawień tworzenia teletekstu. Przygotowanie szkiców i podgląd są niedostępne; zwykłe odtwarzanie pozostaje bez zmian. Sprawdź dostępność bazy danych i uprawnienia dostępu.",
        TextKey::TeletextWorkTitle => "Konfiguracja zadań teletekstu",
        TextKey::TeletextWorkDefault => "Domyślnie zadania teletekstu są wykonywane pojedynczo. Nie jest to limit pamięci ani potwierdzenie gotowości utworzonych stron do emisji.",
        TextKey::TeletextWorkConfigured => "Ustawiony limit to {count} jednoczesnych zadań teletekstu. Nie jest to limit pamięci ani potwierdzenie gotowości utworzonych stron do emisji.",
        TextKey::TeletextWorkInvalid => "Liczba jednoczesnych zadań teletekstu musi być dodatnią liczbą całkowitą. Zadania będą niedostępne do czasu poprawienia tego ustawienia.",
        TextKey::TeletextSourceStorageInvalid => "Konfiguracja przechowywania źródeł jest nieprawidłowa lub niedostępna. Opcjonalne napisy teletekstowe ze źródeł lokalnych i od dostawców są niedostępne; zwykłe odtwarzanie dźwięku i obrazu pozostaje dostępne.",
        TextKey::TeletextOutputTitle => "Konfiguracja wyjścia teletekstu",
        TextKey::TeletextOutputAbsentBrief => "Wyjście teletekstu nie jest skonfigurowane",
        TextKey::TeletextOutputAbsentHelp => "Nie skonfigurowano zasad wyjścia teletekstu. Kanały są nadal odtwarzane normalnie bez dodawania teletekstu.",
        TextKey::TeletextOutputConfiguredBrief => "Ustawienia wyjścia teletekstu są prawidłowe",
        TextKey::TeletextOutputConfiguredHelp => "Ustawienia wyjścia teletekstu są prawidłowe. Podczas odtwarzania nadal sprawdzane są zaakceptowane strony i zgodność strumienia każdego kanału. Ta kontrola nie potwierdza transmisji teletekstu, pełnej obsługi poziomu 2.5 ani limitów pamięci.",
        TextKey::TeletextOutputInvalidBrief => "Ustawienia wyjścia teletekstu są nieprawidłowe",
        TextKey::TeletextOutputInvalidHelp => "Ustawienia wyjścia teletekstu są nieprawidłowe. Normalne odtwarzanie trwa bez dodawania teletekstu. Popraw ustawienia, aby włączyć wyjście teletekstu.",
        TextKey::TeletextOutputUnreadableBrief => "Nie można odczytać ustawień wyjścia teletekstu",
        TextKey::TeletextOutputUnreadableHelp => "Nie można odczytać ustawień wyjścia teletekstu. Normalne odtwarzanie trwa bez dodawania teletekstu. Sprawdź dostępność bazy danych i uprawnienia dostępu.",
        TextKey::TeletextReadinessTitle => "Gotowość teletekstu",
        TextKey::TeletextReadinessHelp => "Każdy krok jest sprawdzany osobno. Włączony, zweryfikowany, opublikowany i nadawany to różne stany. Wyświetlanie w kliencie nie jest tu sprawdzane.",
        TextKey::TeletextReadinessDone => "Gotowe",
        TextKey::TeletextReadinessMissing => "Wymagane działanie",
        TextKey::TeletextReadinessAddon => "Dodatek teletekstu włączony dla tego kanału",
        TextKey::TeletextReadinessAddonHelp => "Włącz dodatek i wybierz prawidłowy profil w sekcji dodatków poniżej.",
        TextKey::TeletextReadinessCapacity => "Pojemność teletekstu (zasady tworzenia i wyjścia)",
        TextKey::TeletextCapacityProfileTvguide16 => "Program TV (poziom 1/1.5) · 16 stron · 1 000 rekordów źródłowych",
        TextKey::TeletextCapacityProfileTvguide16Large => "Program TV (poziom 1/1.5) · 16 stron · 24 576 rekordów źródłowych",
        TextKey::TeletextCapacityActive => "Obie zasady odpowiadają temu profilowi pojemności:",
        TextKey::TeletextCapacityCustom => "Obie prawidłowe zasady nie odpowiadają jednemu profilowi. Potwierdź zastąpienie, aby je zmienić.",
        TextKey::TeletextCapacityAbsent => "Brakuje jednej lub obu zasad teletekstu. Kanały są odtwarzane bez teletekstu, dopóki nie zastosujesz profilu pojemności.",
        TextKey::TeletextCapacityInvalid => "Jedna lub obie zasady teletekstu są nieprawidłowe lub nieczytelne. Normalne odtwarzanie trwa bez teletekstu.",
        TextKey::TeletextCapacityApplyHelp => "Zastosowanie zapisuje obie zasady globalne po weryfikacji przez serwer. Każdy limit jest górną granicą: większy program zostaje odrzucony z komunikatem, nigdy nie jest obcinany. Dotyczy to wszystkich kanałów z teletekstem.",
        TextKey::TeletextCapacityConfirmScope => "Rozumiem, że zmienia to ustawienia teletekstu wszystkich kanałów",
        TextKey::TeletextCapacityImport => "Importuj pliki limitów",
        TextKey::TeletextCapacityImportReplace => "Zastąp istniejące ustawienia limitów",
        TextKey::TeletextInvalidAuthoringFile => "Nieprawidłowy plik zasad tworzenia teletekstu.",
        TextKey::TeletextInvalidOutputFile => "Nieprawidłowy plik zasad wyjściowych teletekstu.",
        TextKey::TeletextCapacityReplace => "Zastąp także istniejące ręcznie dostrojone zasady",
        TextKey::TeletextCapacityApply => "Zastosuj profil pojemności",
        TextKey::TeletextCapacitySaved => "Zastosowano profil pojemności. Zweryfikuj i opublikuj strony, aby uruchomić teletekst.",
        TextKey::TeletextCapacityExists => "Istniejące ustawienia limitów różnią się. Potwierdź ich zastąpienie, aby kontynuować.",
        TextKey::TeletextCapacityScopeUnconfirmed => "Przed zastosowaniem profilu potwierdź, że zmiana dotyczy wszystkich kanałów.",
        TextKey::TeletextReadinessRoute => "Ścieżka wyjścia przenosi teletekst",
        TextKey::TeletextRouteLegacy => "MPEG-TS: serwer dodaje teletekst do strumienia tego kanału.",
        TextKey::TeletextRouteHybridBuiltin => "MPEG-TS Hybrid z wbudowanym wrapperem: serwer dodaje teletekst do końcowego strumienia.",
        TextKey::TeletextRouteHybridScript => "MPEG-TS Hybrid używa poniższego globalnego skryptu MPEG-TS, który sam tworzy końcowy strumień. Serwer nie może dodać do niego teletekstu.",
        TextKey::TeletextRouteHls => "HLS Segmenter przesyła teletekst DVB w segmentach MPEG-TS. HLS Direct i fMP4 nie obsługują tej funkcji.",
        TextKey::TeletextRouteFixChannel => "Poprawka tylko dla tego kanału: ustaw w edytorze kanału tryb przesyłania na MPEG-TS (silnik Legacy). Pozostałe kanały pozostają bez zmian.",
        TextKey::TeletextRouteFixGlobal => "Alternatywa o zasięgu globalnym: w ustawieniach FFmpeg nie wybieraj skryptu MPEG-TS (wbudowany wrapper). To zmienia strumień Hybrid każdego kanału.",
        TextKey::TeletextRouteScript => "Skrypt MPEG-TS",
        TextKey::TeletextReadinessPublished => "Zweryfikowane strony opublikowane",
        TextKey::TeletextReadinessPending => "Zweryfikowana wersja czeka na jawną publikację.",
        TextKey::TeletextReadinessUnpublished => "Nic nie zostało jeszcze opublikowane. Przygotuj i zweryfikuj poniżej wersję roboczą, a następnie jawnie ją opublikuj.",
        TextKey::TeletextReadinessBroadcast => "Nadawanie potwierdzone przez aktywne wyjście",
        TextKey::TeletextReadinessNoOutputs => "Brak aktywnego wyjścia. Uruchom strumień i odśwież tę stronę, aby potwierdzić dostarczanie.",
        TextKey::TeletextReadinessDelivering => "Aktywne wyjścia potwierdzające dostarczanie teletekstu",
        TextKey::TeletextReadinessFailed => "Ostatnie wyjście teletekstu na tym kanale zatrzymało się",
        TextKey::TeletextFailureCapacity => "Wyjście o stałej przepływności zostawiło za mało miejsca obok szczytów wideo. Umiarkowanie zwiększ zapas przepływności profilu FFmpeg lub zmniejsz jego bufor wideo (VBV), a następnie uruchom kanał ponownie. Zwykłe odtwarzanie bez teletekstu nadal działa.",
        TextKey::TeletextFailureDeadline => "Wyjście nie dotrzymało terminu dostarczenia, zwykle dlatego, że koder lub klient nie nadążał. Sprawdź obciążenie serwera i profil FFmpeg kanału, a następnie uruchom kanał ponownie.",
        TextKey::TeletextFailureSource => "Wyjście kodera zakończyło się lub zawiodło, zanim teletekst mógł zostać przesłany. Sprawdź dziennik FFmpeg tego kanału.",
        TextKey::TeletextFailureTransport => "Wyjście MPEG-TS zostało odrzucone przez kontrole transportu teletekstu (PSI, zegar lub ramkowanie). Sprawdź, czy powyższa ścieżka wyjścia obsługuje teletekst, a następnie uruchom kanał ponownie.",
        TextKey::TeletextDecoderTitle => "Dekodowanie teletekstu",
        TextKey::TeletextDecoderReady => "Wybrane środowisko FFmpeg pomyślnie przeszło testy wyboru stron teletekstu, tekstu napisów i dekodowania kolorowych bitmap.",
        TextKey::TeletextDecoderMissing => "Dekodowanie teletekstu jest niedostępne. Wybierz środowisko FFmpeg 9 z obsługą teletekstu libzvbi.",
        TextKey::TeletextDecoderOptions => "Dekoder teletekstu nie ma wymaganych opcji wyboru stron lub renderowania. Wybierz zgodne środowisko FFmpeg 9.",
        TextKey::TeletextDecoderHelpFailed => "Nie udało się ukończyć testu dekodera teletekstu. Sprawdź dostępność i uprawnienia środowiska FFmpeg.",
        TextKey::TeletextDecoderTextFailed => "Dekodowanie stron teletekstu i tekstu napisów nie powiodło się. Wybierz zgodne środowisko FFmpeg 9.",
        TextKey::TeletextDecoderOriginalPtsUnavailable => "Środowisko może dekodować teletekst, ale nie zachowuje oryginalnych znaczników czasu napisów na żywo. Napisy teletekstowe na żywo są niedostępne; zwykłe odtwarzanie pozostaje dostępne.",
        TextKey::TeletextDecoderBitmapFailed => "Dekodowanie kolorowych bitmap teletekstu nie powiodło się. Wybierz zgodne środowisko FFmpeg 9.",
        TextKey::NextRuntimeAvailability => "Dostępność silnika Next",
        TextKey::NextEncoderUnknown => "Niepełna weryfikacja kodera Next",
        TextKey::NextEncoderUnavailable => "Akceleracja Next niedostępna. Przewidywane przetwarzanie programowe",
        TextKey::NextEncoderSoftware => "Koder Next nie obsługuje tego formatu lub głębi bitowej. Przewidywane kodowanie programowe",
        TextKey::NextEncoderFailed => "Test kodera Next nie powiódł się. Przewidywane kodowanie programowe",
        TextKey::NextEncoderNvenc => "Next nie może wczytać biblioteki kodera NVIDIA. Przewidywane kodowanie programowe",
        TextKey::NextOverlayInvalid => "Nakładka konfiguracji Next jest niedostępna lub nieprawidłowa",
        TextKey::NextOverlaySchema => "Nakładki konfiguracji Next wymagają obsługiwanego identyfikatora URI wersji ({versions}). Sprawdź ustawienia kopiowania przed aktualizacją starszej nakładki.",
        TextKey::NextOverlayIncomplete => "Weryfikacja nakładki konfiguracji Next jest niekompletna",
        TextKey::NextSessionContract => "Nie można zweryfikować ustawień sesji środowiska Next. Włączone kanały Next wymagają zakwalifikowanego środowiska obsługującego limit bezczynności i bufor początkowy.",
        TextKey::NextSessionContractBrief => "Ustawienia sesji Next są niedostępne",
        TextKey::JavascriptAudioSelectionTitle => "Wybór dźwięku JavaScript",
        TextKey::JavascriptAudioSelectionHealthy => "Od uruchomienia nie zarejestrowano błędów wyboru. Niewykonane skrypty nie zostały zweryfikowane.",
        TextKey::JavascriptAudioSelectionFailures => "{count} błędów wyboru od uruchomienia; użyto wbudowanego wyboru dźwięku. Sprawdź scripts/audio-stream-selector i limity ADR 0096. Licznik jest zerowany przy ponownym uruchomieniu.",
        TextKey::JellyfinStreamIndexesTitle => "Indeksy strumieni Jellyfin",
        TextKey::JellyfinStreamIndexesRepairBrief => "Indeksy strumieni Jellyfin wymagają naprawy",
        TextKey::JellyfinStreamIndexesRepair => "Indeksy strumieni {count} wersji multimediów Jellyfin wymagają naprawy. Przeskanuj ponownie ich biblioteki, aby naprawić wybór ścieżek audio, wideo i osadzonych napisów. Zapisane wybory ścieżek zostaną zachowane. Wyłączone biblioteki pozostaną wyłączone; włącz skanowanie tylko wtedy, gdy tego chcesz.",
        TextKey::LocalDateAddedRepair => "{count} lokalnych elementów multimedialnych nie ma daty dodania. Przeskanuj ponownie ich biblioteki, aby odzyskać daty utworzenia plików; niedostępne pliki pozostaną bez zmian. Do czasu naprawy te elementy mogą nie pojawiać się w wynikach wyszukiwania ostatnio dodanych multimediów.",
        TextKey::LocalDateAddedRepairBrief => "Lokalne daty dodania wymagają naprawy",
        TextKey::AddonListDiskUsageTitle => "Użycie dysku przez listy dodatków",
        TextKey::AddonListDiskUsageBrief => "Ostrzeżenie o użyciu dysku przez listy dodatków",
        TextKey::AddonListDiskUsageUnavailable => "Nie udało się w pełni zmierzyć użycia dysku przez listy dodatków. Sprawdź dostęp do pamięci masowej i ponów kontrolę stanu.",
        TextKey::AddonListDiskUsageUnavailableBrief => "Nie udało się zmierzyć użycia dysku przez listy dodatków.",
        TextKey::AddonListDiskUsageLine => "Lista nr {id}: użyto {used} GB; ostrzeżenie od {limit} GB.",
        TextKey::AddonListsCombinedDiskUsageLine => "Łącznie: użyto {used} GB; ostrzeżenie od {limit} GB.",
        TextKey::AddonMediaListUrl => "URL listy add-on",
        TextKey::AddonMediaListFolder => "Folder magazynu",
        TextKey::AddonMediaListFolderHelp => {
            "Opcjonalne; w przeciwnym razie wywodzi się z nazwy listy"
        }
        TextKey::DestructiveActions => "Działania destrukcyjne",
        TextKey::ReconcileEntireSource => "Uzgodnij całe źródło",
        TextKey::ReconcileEntireSourceHelp => {
            "Porównaj pełną migawkę źródła bez zmieniania bieżącej publikacji ani ustawień elementów."
        }
        TextKey::ReconcileQueued => "Pełne uzgodnienie źródła dodano do kolejki.",
        TextKey::ReconcileFailed => "Pełne uzgodnienie źródła nie powiodło się.",
        TextKey::ResetAndReload => "Resetuj i wczytaj ponownie",
        TextKey::ResetAddonMediaListHelp => {
            "Usuwa wszystkie wygenerowane wyniki tej listy, a następnie kolejkuje pełny import."
        }
        TextKey::SourceHost => "Host źródłowy",
        TextKey::ResetRemoves => "Ten reset usuwa",
        TextKey::ResetRemovesItems => {
            "Zaimportowane elementy, metadane dostawcy, zmiany operatora, numerację odcinków i zamienniki."
        }
        TextKey::ResetRemovesArtifacts => {
            "Wygenerowane multimedia, pliki NFO, grafiki, napisy, pamięci podręczne i archiwa."
        }
        TextKey::ResetRemovesRuntime => {
            "Zadania, punkty kontrolne, artefakty wersji, elementy wygenerowanej listy odtwarzania i media projekcji."
        }
        TextKey::ResetRetains => "Ten reset zachowuje",
        TextKey::ResetRetainsSettings => {
            "Nazwę listy, powiązania z dodatkiem, źródłem i biblioteką, tożsamość wygenerowanej listy odtwarzania, zasady odświeżania i publikacji, limit artefaktów oraz inne ustawienia operatora."
        }
        TextKey::ResetReloadFailureWarning => {
            "Jeśli ponowne wczytanie się nie powiedzie, kanały i wygenerowana lista odtwarzania pozostaną puste."
        }
        TextKey::TypeListNameToConfirm => "Wpisz bieżącą nazwę listy, aby potwierdzić",
        TextKey::ResetQueued => "Resetowanie i ponowne wczytanie dodano do kolejki.",
        TextKey::ResetAddonMediaListFailed => "Resetowanie i ponowne wczytanie nie powiodło się.",
        TextKey::ChapterInput => "Rozdziały",
        TextKey::ChapterInputHelp => "Opcjonalnie, jeden na wiersz: 0:00 Wprowadzenie",
        TextKey::RestoreProviderChapters => "Przywróć rozdziały dostawcy",
        TextKey::ManagedByAddon => "Zarządzane przez dodatek",
        TextKey::Trash => "Kosz",
        TextKey::TrashAlreadyEmpty => "Kosz jest już pusty.",
        TextKey::TrashEmpty => "Kosz jest pusty.",
        TextKey::TrashEmptyConfirm => {
            "Usunąć z bazy danych wszystkie elementy, których plików nie znaleziono?"
        }
        TextKey::TrashEmptyConfirmHelp => {
            "To trwale usuwa obecnie brakujące elementy multimedialne i zależne wiersze metadanych."
        }
        TextKey::TrashSubtitle => {
            "Elementy, których plików źródłowych obecnie brakuje na dysku lub u dostawcy."
        }
        TextKey::Troubleshooting => "Rozwiązywanie problemów",
        TextKey::TunerCount => "Liczba tunerów",
        TextKey::HdhrDisabledByJwt => "Usuń JWT__IssuerSigningKey / JWT:IssuerSigningKey i uruchom ponownie ErsatzRS, aby włączyć IPTV i HDHomeRun. Strumienie są dostępne bez uwierzytelniania. Do dostępu zdalnego użyj sieci VPN lub odwrotnego serwera proxy z uwierzytelnianiem.",
        TextKey::TvShows => "Seriale",
        TextKey::Ui => "Interfejs",
        TextKey::UnavailableLocalMediaMessage => "{count} elementów jest niedostępnych, ponieważ ErsatzRS nie może ich znaleźć na dysku, w tym: {items}",
        TextKey::UnavailableRemoteStreamsMessage => "{count} Remote Streams jest niedostępnych, ponieważ dostawca zgłasza, że nie można ich odtworzyć, w tym: {items}",
        TextKey::Unavailable => "Niedostępne",
        TextKey::UseActualTimes => "Użyj rzeczywistych czasów",
        TextKey::UseCustomPlaybackOrder => "Użyj własnej kolejności odtwarzania",
        TextKey::UseChaptersAsMediaItems => "Używaj rozdziałów jako elementów multimedialnych",
        TextKey::UseChaptersAsMediaItemsHelp => "Planuj pojedyncze rozdziały zamiast całych plików",
        TextKey::UseEmbeddedSubtitles => "Używaj osadzonych napisów",
        TextKey::Uuid => "UUID",
        TextKey::UntitledItem => "Element bez tytułu",
        TextKey::WindowsStartup => "Uruchamianie z systemem Windows",
        TextKey::WindowsStartupNeedsRepair => {
            "Zapisane polecenie uruchamiania wskazuje inną lokalizację. Zastosuj ustawienie, aby je naprawić."
        }
        TextKey::WindowsStartupUnavailable => {
            "Uruchamianie z systemem Windows jest niedostępne, ponieważ nie znaleziono aplikacji uruchamiającej lub nie można odczytać rejestracji."
        }
        TextKey::ActiveTranscodeLimit => "Maksymalna liczba jednoczesnych transkodowań strumieni",
        TextKey::ActiveTranscodeLimitHelp => {
            "Twardy limit strumieniowych transkodowań FFmpeg. Gdy wszystkie miejsca są zajęte, nowy widz otrzymuje komunikat, że wszystkie strumienie są w użyciu, dopóki miejsce się nie zwolni; aktywne strumienie nie omijają limitu."
        }
        TextKey::ActiveTranscodeSuggestionHardware => {
            "Wykryto enkoder sprzętowy; to sugerowana wartość, a nie automatyczna zmiana."
        }
        TextKey::ActiveTranscodeSuggestionSoftware => {
            "Tylko kodowanie programowe; to sugerowana wartość, a nie automatyczna zmiana."
        }
        TextKey::Peak => "szczyt",
        TextKey::StreamsInUse => "Strumienie w użyciu",
        TextKey::SuggestedTranscodeLimit => "Sugerowana wartość",
        TextKey::Watermarks => "Znaki wodne",
        TextKey::Width => "Szerokość",
        TextKey::WorkAheadSegmenterLimit => "Transkodowania HLS z wyprzedzeniem",
        TextKey::WorkAheadSegmenterLimitHelp => {
            "Ile miejsc transkodowania HLS może pracować z wyprzedzeniem z maksymalną szybkością, aby zbudować bufor. Praca z wyprzedzeniem zawsze ustępuje oglądanym strumieniom."
        }
        TextKey::AccelerationKind => "Rodzaj akceleracji",
        TextKey::AddFfmpegProfile => "Dodaj profil FFmpeg",
        TextKey::AddProfile => "Dodaj profil",
        TextKey::AllowBFrames => "Zezwalaj na klatki B",
        TextKey::Audio => "Audio",
        TextKey::AudioBitrate => "Bitrate audio (kBit/s)",
        TextKey::AudioBufferSize => "Rozmiar bufora audio (kBit)",
        TextKey::AudioChannels => "Kanały",
        TextKey::AudioFormat => "Format audio",
        TextKey::BitDepth => "Głębia bitowa",
        TextKey::Copy => "Kopiuj",
        TextKey::CopyBlock => "Kopiuj blok",
        TextKey::CopyFailed => "Kopiowanie nie powiodło się",
        TextKey::CopyNameSuffix => "Kopia",
        TextKey::CopyProfile => "Kopiuj profil",
        TextKey::CopyTemplate => "Kopiuj szablon",
        TextKey::Crop => "Przytnij",
        TextKey::AllowWatermarks => "Zezwalaj na znaki wodne",
        TextKey::DeinterlaceVideo => "Usuwaj przeplot wideo",
        TextKey::Edit => "Edytuj",
        TextKey::EditBlock => "Edytuj blok",
        TextKey::EditCollection => "Edytuj kolekcję",
        TextKey::EditFfmpegProfile => "Edytuj profil FFmpeg",
        TextKey::EditMultiCollection => "Edytuj multi-kolekcję",
        TextKey::EditRerunCollection => "Edytuj kolekcję powtórek",
        TextKey::EditTemplate => "Edytuj szablon",
        TextKey::Expression => "Wyrażenie",
        TextKey::Fallback => "Awaryjny",
        TextKey::FillerKind => "Typ wypełniacza",
        TextKey::General => "Ogólne",
        TextKey::HardwareAcceleration => "Akceleracja sprzętowa",
        TextKey::HardwareIfPossible => "Sprzętowo, jeśli możliwe",
        TextKey::ProfileDeleteDefault => "Nie można usunąć domyślnego profilu FFmpeg.",
        TextKey::ProfileDeleteInUse => "Ten profil FFmpeg jest używany przez kanał i nie można go usunąć.",
        TextKey::ProfileDeleteFailed => "Nie udało się usunąć profilu FFmpeg.",
        TextKey::NewProfileName => "Nowa nazwa profilu",
        TextKey::NoneOption => "(Brak)",
        TextKey::NumHelp => "numer punktu śródemisji, zaczynając od 1",
        TextKey::OptionalDisplayTitle => "Opcjonalny tytuł wyświetlany...",
        TextKey::TranscodeAudio => "Transkoduj audio",
        TextKey::NormalizeColors => "Normalizuj kolory",
        TextKey::NormalizeFramerate => "Normalizuj liczbę klatek",
        TextKey::NormalizeLoudness => "Normalizuj głośność",
        TextKey::TranscodeVideo => "Transkoduj wideo",
        TextKey::Off => "Wyłączone",
        TextKey::Pad => "Dopełnij",
        TextKey::PadNearestFifteenMinutes => "15 (:00, :15, :30, :45)",
        TextKey::PadNearestFiveMinutes => "5 (:00, :05, :10, :15, :20 itd.)",
        TextKey::PadNearestTenMinutes => "10 (:00, :10, :20, :30, :40, :50)",
        TextKey::PadNearestThirtyMinutes => "30 (:00, :30)",
        TextKey::PadMode => "Tryb wypełniania",
        TextKey::PadToNearestMinute => "Dopełnij do najbliższej minuty",
        TextKey::PointHelp => "pozycja punktu śródemisji, w sekundach",
        TextKey::ProfileCopied => "Profil został skopiowany.",
        TextKey::ProfileNotFound => "Nie znaleziono profilu.",
        TextKey::QsvExtraHardwareFrames => "Dodatkowe klatki sprzętowe QSV",
        TextKey::Resolution => "Rozdzielczość",
        TextKey::SampleRateKhz => "Częstotliwość próbkowania (kHz)",
        TextKey::SaveDecoTemplate => "Zapisz szablon dekoracji",
        TextKey::SaveProfile => "Zapisz profil",
        TextKey::SaveFillerPreset => "Zapisz szablon wypełniacza",
        TextKey::SaveRerunCollection => "Zapisz kolekcję powtórek",
        TextKey::SaveSequentialSchedule => "Zapisz harmonogram sekwencyjny",
        TextKey::SaveTemplate => "Zapisz szablon",
        TextKey::SaveBlock => "Zapisz blok",
        TextKey::ScaleAndPad => "Skaluj i wypełnij",
        TextKey::ScalingBehavior => "Zachowanie skalowania",
        TextKey::Software => "Programowo",
        TextKey::Stretch => "Rozciągnij",
        TextKey::TargetLoudnessLufs => "Docelowa głośność (LUFS)",
        TextKey::ThreadCountAuto => "Liczba wątków (0 = auto)",
        TextKey::NativeEngineOnlyHelp => "Tylko natywny silnik ErsatzRS używa tego ustawienia. ErsatzTV Next je ignoruje.",
        TextKey::OutputDynamicRange => "Zakres dynamiki wyjścia",
        TextKey::OutputDynamicRangeCopyHint => {
            "Wideo jest kopiowane, więc wyjście zachowuje zakres dynamiki źródła."
        }
        TextKey::HdrStaticMetadataHint => {
            "Pozostaw puste, aby użyć udokumentowanych wartości domyślnych HDR10. Mają zastosowanie tylko wtedy, gdy źródło nie zawiera własnych metadanych HDR; monitor masteringowy i poziomy jasności źródła zawsze mają pierwszeństwo."
        }
        TextKey::HdrMasteringDisplay => "Monitor masteringowy",
        TextKey::HdrMaxCll => "MaxCLL (cd/m²)",
        TextKey::HdrMaxFall => "MaxFALL (cd/m²)",
        TextKey::TonemapAlgorithm => "Algorytm tonemappingu",
        TextKey::VaapiDevicePath => "Ścieżka urządzenia VAAPI",
        TextKey::VaapiDisplay => "Ekran VAAPI",
        TextKey::VaapiDriver => "Sterownik VAAPI",
        TextKey::Video => "Wideo",
        TextKey::VideoBitrate => "Bitrate wideo (kBit/s)",
        TextKey::VideoBufferSize => "Rozmiar bufora wideo (kBit)",
        TextKey::VideoFormat => "Format wideo",
        TextKey::VideoPreset => "Preset wideo",
        TextKey::VideoTune => "Dostrajanie wideo",
        TextKey::VideoProfile => "Profil wideo",
        TextKey::ViewCollection => "Zobacz kolekcję",
        TextKey::ViewPlaylist => "Zobacz playlistę",
        TextKey::AddAll => "Dodaj wszystko",
        TextKey::AddAllToCollection => "Dodaj wszystko do kolekcji",
        TextKey::AddAllToPlaylist => "Dodaj wszystko do playlisty",
        TextKey::AddedItemToPlaylist => "Dodano element do playlisty.",
        TextKey::AddedArtistToSchedule => "Dodano artystę do harmonogramu",
        TextKey::AddedMovieToSchedule => "Dodano film do harmonogramu",
        TextKey::AddedSeasonToSchedule => "Dodano sezon do harmonogramu",
        TextKey::AddedShowToSchedule => "Dodano serial do harmonogramu",
        TextKey::AddingItem => "Dodawanie elementu...",
        TextKey::AddingItemToPlaylist => "Dodawanie elementu do playlisty...",
        TextKey::Artists => "Artyści",
        TextKey::ClearSelection => "Wyczyść zaznaczenie",
        TextKey::Collection => "Kolekcja",
        TextKey::CollectionNameRequired => "Nazwa kolekcji jest wymagana",
        TextKey::CollectionNotFound => "Nie znaleziono kolekcji",
        TextKey::CollectionRenamed => "Zmieniono nazwę kolekcji.",
        TextKey::EditAddonMediaListProperties => "Edytuj właściwości listy add-on",
        TextKey::EnterAddonMediaListUrl => "Wpisz URL listy add-on",
        TextKey::EnterSearchQuery => "Wpisz zapytanie wyszukiwania.",
        TextKey::Episodes => "Odcinki",
        TextKey::LoadingCollections => "Ładowanie kolekcji...",
        TextKey::LoadingPlaylistGroups => "Ładowanie grup playlist...",
        TextKey::LoadingPlaylists => "Ładowanie playlist...",
        TextKey::GeneratePlaylist => "Utwórz playlistę w kolejności źródłowej",
        TextKey::GeneratePlaylistFromSortedAddonMediaListItems => {
            "Zachowaj oryginalną kolejność dostawcy po każdej publikacji"
        }
        TextKey::MusicVideos => "Teledyski",
        TextKey::NewCollectionName => "Nazwa nowej kolekcji",
        TextKey::SearchPrimaryOnly => "Wyszukiwanie obejmuje tylko wersje główne.",
        TextKey::SearchIncludeVersions => "Uwzględnij wersje alternatywne i dodatki",
        TextKey::NoMediaMatched => "Nie znaleziono pasujących multimediów.",
        TextKey::NoItemsToAdd => "Brak elementów do dodania.",
        TextKey::NoItemsToPreview => "Brak elementów do podglądu.",
        TextKey::NoPlaylistsInGroup => "Brak playlist w tej grupie.",
        TextKey::PleaseChoosePlaylist => "Wybierz playlistę.",
        TextKey::RequestFailed => "Żądanie nie powiodło się",
        TextKey::Released => "Premiera",
        TextKey::SaveAs => "Zapisz jako",
        TextKey::Seasons => "Sezony",
        TextKey::SeeAll => "Zobacz wszystko >>",
        TextKey::SelectAll => "Zaznacz wszystko",
        TextKey::SelectGroup => "(Wybierz grupę)",
        TextKey::SelectPlaylist => "(Wybierz playlistę)",
        TextKey::SelectSearchCollectionHelp => {
            "Wybierz kolekcję, do której dodać wyniki wyszukiwania."
        }
        TextKey::SelectSearchPlaylistHelp => {
            "Wybierz playlistę, do której dodać wyniki wyszukiwania."
        }
        TextKey::Selected => "Wybrano",
        TextKey::SelectCollectionToAddThisMovie => "Wybierz kolekcję, do której dodać ten film.",
        TextKey::SelectPlaylistToAddThisMovie => "Wybierz playlistę, do której dodać ten film.",
        TextKey::Add => "Dodaj",
        TextKey::AddLibrary => "Dodaj bibliotekę",
        TextKey::Address => "Adres",
        TextKey::AddressRequired => "Adres jest wymagany.",
        TextKey::ApiKey => "Klucz API",
        TextKey::ApiKeyRequired => "Klucz API jest wymagany.",
        TextKey::MediaServerDiscoveryFailed => "Sprawdź adres serwera, klucz API i dostęp do bibliotek.",
        TextKey::AuthorizedRedirecting => "Autoryzowano - przekierowywanie...",
        TextKey::CheckingEveryTwoSeconds => "Sprawdzanie co 2 sekundy...",
        TextKey::ClickAuthorizePlex => "Kliknij tutaj, aby autoryzować na Plex.tv",
        TextKey::ClickPlayoutItemHelp => {
            "Kliknij element emisji, aby sprawdzić jego tytuł, czasy i kontekst planowania."
        }
        TextKey::SearchAddons => "Szukaj w dodatkach",
        TextKey::SearchItems => "Szukaj w elementach",
        TextKey::AllStatuses => "Wszystkie stany",
        TextKey::AddonListsWarningsOnly => "Pokaż tylko listy z ostrzeżeniami",
        TextKey::NoAddonListsWithWarnings => "Nie ma list z ostrzeżeniami.",
        TextKey::AddonListSourceId => "Identyfikator źródła",
        TextKey::JellyfinEmptyTitle => "Nie skonfigurowano źródła Jellyfin",
        TextKey::JellyfinSetupHelp => "Wpisz adres serwera i klucz API Jellyfin, aby wybrać biblioteki do synchronizacji.",
        TextKey::ScanAllLibraries => "Skanuj wszystko",
        TextKey::ScanAllSummary => "W kolejce: {queued} · Pominięto: {skipped} · Błędy: {failed}",
        TextKey::LibraryRemovalHelp => "Biblioteka i zeskanowane elementy zostaną usunięte z katalogu. Pliki multimedialne pozostaną na dysku.",
        TextKey::JellyfinRemovalHelp => "Połączenie i powiązane biblioteki zostaną usunięte z ErsatzRS.",
        TextKey::ConfigureConnection => "Skonfiguruj połączenie",
        TextKey::Connection => "Połączenie",
        TextKey::DeepScanCollections => "Głębokie skanowanie kolekcji",
        TextKey::DeepScanLibrary => "Głębokie skanowanie biblioteki",
        TextKey::DeepScanConfirmationQuestion => "Czy na pewno chcesz przeprowadzić głębokie skanowanie {name}?",
        TextKey::DeepScanConfirmationWarning => "Głębokie skanowanie odświeża wszystko, nawet elementy, które wydają się niezmienione, i może trwać znacznie dłużej niż zwykłe skanowanie.",
        TextKey::LibraryScanJavascriptRequired => "Do skanowania bibliotek i kolekcji zewnętrznych wymagany jest JavaScript. Włącz JavaScript, aby sprawdzić i potwierdzić głębokie skanowanie.",
        TextKey::DeepScan => "Głębokie skanowanie",
        TextKey::EditLibrary => "Edytuj bibliotekę",
        TextKey::EditPlaylist => "Edytuj playlistę",
        TextKey::EnterOnePathPerLine => "Wpisz jedną ścieżkę w każdym wierszu.",
        TextKey::Error => "Błąd",
        TextKey::ExternalCollections => "Kolekcje zewnętrzne",
        TextKey::Information => "Informacja",
        TextKey::Kind => "Rodzaj",
        TextKey::Library => "Biblioteka",
        TextKey::LibraryKind => "Rodzaj biblioteki",
        TextKey::LibraryPaths => "Ścieżki biblioteki",
        TextKey::FolderPreview => "Sprawdź foldery seriali",
        TextKey::FolderPreviewHelp => "Dla seriali TV: sprawdź do ośmiu ścieżek bezwzględnych przed zapisaniem. Podgląd odczytuje najwyżej 10 000 wpisów, 32 poziomy i dwie sekundy pracy systemu plików; nie zmienia plików ani ustawień.",
        TextKey::FolderPreviewCandidates => "To kandydaci do wykrycia, nie zdekodowane multimedia. Wyświetlanych jest do 40 przykładów diagnostycznych na folder. Oczekiwany układ: biblioteka/serial/sezon/pliki; foldery pośrednie nie są przeszukiwane automatycznie.",
        TextKey::FolderPreviewPartial => "Częściowy podgląd: osiągnięto limit. Liczby nie obejmują całego folderu.",
        TextKey::FolderPreviewUnavailable => "Podgląd niedostępny. Wybierz seriale TV i podaj od jednej do ośmiu ścieżek bezwzględnych (maksymalnie 4096 bajtów każda). Sprawdź dostęp i spróbuj ponownie; inny podgląd może nadal działać.",
        TextKey::FolderIgnoredExtension => "Pominięte rozszerzenie",
        TextKey::FolderUnsupportedNesting => "Nieobsługiwane zagnieżdżenie lub niewłaściwie umieszczony film",
        TextKey::FolderEmptyShow => "Seriale bez wykrytych multimediów",
        TextKey::FolderUnreadable => "Nieczytelny wpis",
        TextKey::FolderRepeated => "Powtórzony folder lub cykl dowiązań",
        TextKey::FolderDepthLimit => "Limit głębokości folderów",
        TextKey::FolderInspected => "Sprawdzone wpisy",
        TextKey::FolderExtras => "Dodatkowe materiały wideo",
        TextKey::FolderHidden => "Ukryte wpisy",
        TextKey::LocalLibraryPathAbsolute => "Ścieżka [{path}] musi być bezwzględna.",
        TextKey::LocalLibraryPathExists => "Ścieżka [{path}] musi wskazywać istniejący katalog.",
        TextKey::LocalLibraryPathConflict => "Ścieżka [{path}] nakłada się na ścieżkę innej biblioteki.",
        TextKey::LocalLibraries => "Biblioteki lokalne",
        TextKey::LocalPath => "Ścieżka lokalna",
        TextKey::MediaKind => "Rodzaj multimediów",
        TextKey::NoLibrariesConfigured => {
            "Brak skonfigurowanych bibliotek. Najpierw dodaj źródło multimediów."
        }
        TextKey::NoSchedulingContext => "Brak kontekstu planowania",
        TextKey::NoPlayoutItemsInWindow => "Brak elementów emisji w tym 24-godzinnym oknie",
        TextKey::NoPlayoutsFound => "Nie znaleziono emisji.",
        TextKey::NoPathReplacements => "Brak zamienników ścieżek.",
        TextKey::Paths => "Ścieżki",
        TextKey::PathReplacements => "Zamienniki ścieżek",
        TextKey::PlexSignInHelp => "Zaloguj się do Plex, aby dodać źródło multimediów.",
        TextKey::Remote => "Zdalne",
        TextKey::RemotePath => "Ścieżka zdalna",
        TextKey::Remove => "Usuń",
        TextKey::RemoveBlockFromTemplate => "Usuń blok z szablonu",
        TextKey::RemoveContent => "Usuń zawartość",
        TextKey::Retry => "Ponów",
        TextKey::Saved => "Zapisano.",
        TextKey::Saving => "Zapisywanie...",
        TextKey::QuickScan => "Szybkie skanowanie",
        TextKey::ScanCollections => "Skanuj kolekcje",
        TextKey::ScanFailed => "Skanowanie nie powiodło się",
        TextKey::ScanLibrary => "Skanuj bibliotekę",
        TextKey::ScanQueued => "Skanowanie dodano do kolejki",
        TextKey::Scanning => "Skanowanie...",
        TextKey::Server => "Serwer",
        TextKey::ServerAddress => "Adres serwera",
        TextKey::PlexRefreshFailed => "Nie udało się odświeżyć bibliotek Plex. Sprawdź połączenie z serwerem i spróbuj ponownie.",
        TextKey::ReauthenticatePlex => "Zaloguj się ponownie do Plex",
        TextKey::PlexMissingServer => "Brak serwera w Plex",
        TextKey::PlexMissingHelp => "Ten serwer nie jest już widoczny na Twoim koncie Plex. Przypisz go ponownie w Plex lub usuń tutaj. Zawartość jest zachowana, a skanowanie wstrzymane.",
        TextKey::PlexSignedOutHelp => "Zaloguj się ponownie, aby przywrócić dostęp do Plex. Źródła multimediów i zsynchronizowana zawartość zostaną zachowane.",
        TextKey::PlexRemoveServerHelp => "Usunięcie tego serwera usuwa jego biblioteki i zsynchronizowaną zawartość z ErsatzRS. Pliki na serwerze Plex nie są usuwane.",
        TextKey::PlexSignInFailed => "Logowanie do Plex nie powiodło się lub wygasło. Spróbuj ponownie.",
        TextKey::SignIn => "Zaloguj się",
        TextKey::SignOut => "Wyloguj się",
        TextKey::SignedOut => "Wylogowano z ErsatzRS.",
        TextKey::SignInToPlex => "Zaloguj się do Plex",
        TextKey::SignOutOfPlex => "Wyloguj z Plex",
        TextKey::Sync => "Synchronizuj",
        TextKey::WaitingForPlexAuthorization => "Oczekiwanie na autoryzację Plex.",
        TextKey::AddChannel => "Dodaj kanał",
        TextKey::ChannelPackageImport => "Importuj pakiet kanału",
        TextKey::ChannelPackageFile => "Plik ZIP",
        TextKey::ChannelPackageHelp => "Wybierz zaufany plik ZIP (do 16 MiB) zawierający channel.json, logo PNG i źródło programów w pakiecie lub przez HTTPS. Podgląd sprawdza pliki bez dostępu do sieci.",
        TextKey::ChannelPackageReview => "Sprawdź pakiet kanału",
        TextKey::ChannelPackageBundled => "Liczba wpisów w pakiecie",
        TextKey::ChannelPackageHost => "Host źródła HTTPS",
        TextKey::ChannelPackageScope => "Po potwierdzeniu ErsatzRS przypisze numer kanału, zaimportuje logo i grafikę oraz pobierze listę audycji, jeśli korzysta ona z HTTPS. Audycje pochodzą od włączonych dostawców. Kanał włączy się automatycznie po sprawdzeniu gotowości do emisji.",
        TextKey::ChannelPackageCreate => "Utwórz kanał i zaplanuj emisję",
        TextKey::ChannelPackageCreated => "Zapisano kanał. W sekcji „Diagnostyka” sprawdzisz, czy ramówka jest gotowa.",
        TextKey::ChannelPackageManage => "Zarządzaj pakietami",
        TextKey::ChannelPackageNone => "Brak powiązanych pakietów kanałów.",
        TextKey::ChannelPackageManageHelp => "Tutaj możesz odświeżać listy audycji przez HTTPS. Aby zastąpić ramówkę, zaimportuj nowy plik ZIP z tym samym identyfikatorem pakietu.",
        TextKey::ChannelPackageManageFailed => "Pakiet uległ zmianie lub operacja nie powiodła się. Sprawdź bieżący stan przed ponowną próbą.",
        TextKey::ChannelPackageRefresh => "Odśwież listę teraz",
        TextKey::ChannelPackageRefreshQueued => "Odświeżanie listy dodano do kolejki.",
        TextKey::ChannelPackageDailyStart => "Włącz codzienne odświeżanie",
        TextKey::ChannelPackageDailyStop => "Zatrzymaj codzienne odświeżanie",
        TextKey::ChannelPackageDailyEnabled => "Włączono codzienne odświeżanie.",
        TextKey::ChannelPackageDailyDisabled => "Wyłączono codzienne odświeżanie.",
        TextKey::ChannelPackageDetach => "Odłącz pakiet",
        TextKey::ChannelPackageDetachScope => "Odłączenie zatrzyma odświeżanie. Kanał, bieżąca ramówka i wszystkie multimedia pozostaną dostępne.",
        TextKey::ChannelPackageDetached => "Odłączono pakiet. Zachowano kanał i multimedia.",
        TextKey::ChannelPackageReplace => "Zastąp ramówkę",
        TextKey::ChannelPackageReplaceScope => "Zmieniona zostanie tylko ramówka tego kanału. Kanał, logo, elementy graficzne i preferencje pozostaną bez zmian. Potwierdzenie zezwala na pobranie listy i wysyłanie żądań do dostawców. Po pomyślnej zmianie ramówki codzienne odświeżanie zostanie wyłączone.",
        TextKey::ChannelPackageReplaced => "Zmianę ramówki dodano do kolejki. Postęp możesz sprawdzić w sekcji „Diagnostyka”.",
        TextKey::ChannelPackageImported => "Pakiet zaimportowany. Tworzenie programu jeszcze się nie rozpoczęło.",
        TextKey::ChannelPackageReady => "Program zaktualizowany.",
        TextKey::ChannelPackageActiveBundle => "Bieżący program",
        TextKey::ChannelPackageLastAttempt => "Ostatnia próba",
        TextKey::ChannelPackageRetained => "Zachowano poprzedni program.",
        TextKey::ChannelPackageRecovery => "W miarę możliwości ponów próbę dla poszczególnych audycji. Aby poprawić dane, odśwież źródło przez HTTPS lub zaimportuj poprawiony plik ZIP.",
        TextKey::ChannelPackageRetried => "Ponowna próba w kolejce.",
        TextKey::ChannelPackageNoProvider => "Żaden dostawca nie obsługuje tego źródła. Włącz zgodny dodatek.",
        TextKey::ChannelPackageAmbiguous => "Kilka dodatków obsługuje to źródło. Pozostaw włączonego tylko jednego zgodnego dostawcę.",
        TextKey::ChannelPackageUnsupported => "Sprawdź, czy dodatek obsługuje odtwarzanie z tego źródła i ma wymagane uprawnienia.",
        TextKey::ChannelPackageProviderFailed => "Żądanie do dostawcy nie powiodło się. Sprawdź dostęp i ponów próbę.",
        TextKey::ChannelPackageNotSingle => "Źródło musi wskazywać dokładnie jedną audycję.",
        TextKey::ChannelPackageUnavailable => "Według dostawcy nie można odtworzyć tej audycji. Sprawdź źródło.",
        TextKey::ChannelPackageUnknown => "Nie można zweryfikować dostępności. Sprawdź dostawcę.",
        TextKey::ChannelPackageInterrupted => "Przetwarzanie przerwane. Sprawdź stan serwera i ponów próbę.",
        TextKey::ChannelProgramming => "Ramówka kanału",
        TextKey::ChannelProgrammingPending => "Ramówka kanału oczekuje na przygotowanie.",
        TextKey::ChannelProgrammingFeed => "Sprawdź źródło programu w pakiecie i dostęp do dostawców.",
        TextKey::ChannelProgrammingUnresolved => "Nie udało się ustalić źródła niektórych audycji. Sprawdź dostęp do dostawców.",
        TextKey::ChannelProgrammingPublication => "Sprawdź zarządzaną publikację i harmonogram emisji kanału.",
        TextKey::ChannelPackageCancelled => "Anulowano import. Nie utworzono kanału.",
        TextKey::ChannelPackageInvalid => "Sprawdź channel.json, pliki PNG i ewentualny plik feed.ndjson. Następnie wybierz poprawiony plik ZIP.",
        TextKey::ChannelPackageTooLarge => "Wybierz plik ZIP o rozmiarze do 16 MiB.",
        TextKey::ChannelPackageStale => "Ten podgląd wygasł. Wybierz ponownie plik ZIP.",
        TextKey::ChannelPackageConflict => "Ten identyfikator pakietu jest już zajęty. Sprawdź kanały lub wybierz inny pakiet.",
        TextKey::ChannelPackageFailed => "Import nie powiódł się. Sprawdź stan serwera i spróbuj ponownie.",
        TextKey::ChannelPackageHealth => "Pakiety kanałów",
        TextKey::ChannelPackageArtworkMissing => "Brakuje logo lub grafiki z pakietu kanału. Sprawdź powiązane obrazy i grafiki kanału.",
        TextKey::ChannelPackageArtworkMissingBrief => "Brak obrazu z pakietu kanału",
        TextKey::Any => "Dowolne",
        TextKey::BlockPlayoutTroubleshooting => "Diagnostyka emisji blokowej",
        TextKey::BlockPlayoutHistory => "Historia emisji blokowej",
        TextKey::Categories => "Kategorie",
        TextKey::CategoriesHelp => "Lista kategorii rozdzielona przecinkami",
        TextKey::Channel => "Kanał",
        TextKey::ChannelCouldNotBeSaved => {
            "Nie można zapisać kanału. Sprawdź wartości formularza i spróbuj ponownie."
        }
        TextKey::ChannelDisabled => "Kanał wyłączony",
        TextKey::ChannelHiddenFromEpg => "Kanał ukryty w EPG",
        TextKey::ChannelLogo => "Logo kanału",
        TextKey::ChannelLogoPreview => "Podgląd logo kanału",
        TextKey::ChannelLogoUploadFailed => {
            "Przesłanie logo kanału nie powiodło się. Sprawdź plik i spróbuj ponownie."
        }
        TextKey::Check => "Kontrola",
        TextKey::Continuous => "Ciągły",
        TextKey::DateAndTime => "Data i godzina",
        TextKey::DefaultOption => "Domyślne",
        TextKey::DefaultSchedule => "Domyślny harmonogram",
        TextKey::DeleteChannel => "Usuń kanał",
        TextKey::DownloadMediaSample => "Pobierz próbkę multimediów",
        TextKey::DownloadResults => "Pobierz wyniki",
        TextKey::DisableWatermarks => "Wyłącz znaki wodne",
        TextKey::EditChannel => "Edytuj kanał",
        TextKey::EditChannelNumbers => "Edytuj numery kanałów",
        TextKey::EditNumbers => "Edytuj numery",
        TextKey::ExternalLogoUrl => "Zewnętrzny URL logo",
        TextKey::Fail => "Błąd",
        TextKey::FallbackFiller => "Wypełniacz awaryjny",
        TextKey::FfmpegProfile => "Profil FFmpeg",
        TextKey::FirstPage => "Pierwsza strona",
        TextKey::FirstRunPlaybackOrder => "Kolejność odtwarzania pierwszej emisji",
        TextKey::Forced => "Wymuszone",
        TextKey::GenerateSubtitles => "Generuj napisy",
        TextKey::Generated => "Generowane",
        TextKey::Details => "Szczegóły",
        TextKey::Full => "Pełny",
        TextKey::Group => "Grupa",
        TextKey::FfmpegRuntime => "Runtime FFmpeg",
        TextKey::FfmpegRuntimeDownloaded => "Pobrano runtime FFmpeg",
        TextKey::FfmpegRuntimeLatestRelease => "Najnowsze wydanie",
        TextKey::FfmpegRuntimeRelease => "Zainstalowane wydanie",
        TextKey::FfmpegRuntimeSource => "Źródło",
        TextKey::FfmpegRuntimeSourceDownloaded => "Pobrano",
        TextKey::FfmpegRuntimeSourceManaged => "Zarządzane",
        TextKey::FfmpegRuntimeSourceOverride => "Nadpisanie",
        TextKey::FfmpegRuntimeSourcePath => "PATH",
        TextKey::FfmpegRuntimeSourceUnknown => "Nieznane",
        TextKey::FfmpegRuntimeUpdateAvailable => "Dostępna aktualizacja",
        TextKey::FfmpegRuntimeUpdateCheckFailed => "Sprawdzenie aktualizacji nie powiodło się",
        TextKey::FfmpegRuntimeUpdateFailed => "Aktualizacja runtime FFmpeg nie powiodła się",
        TextKey::FfmpegRuntimeUpToDate => "Aktualne",
        TextKey::FfmpegRuntimeUpdated => "Zaktualizowano runtime FFmpeg",
        TextKey::FfmpegRuntimeVersion => "Wersja",
        TextKey::HealthNoPersistedRun => "Brak obecnie odpowiednich kontroli diagnostycznych.",
        TextKey::MainNavigation => "Nawigacja główna",
        TextKey::SkipToMainContent => "Przejdź do głównej treści",
        TextKey::HealthAutoRefresh => "Aktualizuj automatycznie po skanowaniu multimediów",
        TextKey::HealthCheckResults => "Wyniki kontroli",
        TextKey::HealthPersistedRunHelp => {
            "Wyniki są przechowywane przez pięć minut. Wybierz Odśwież, aby sprawdzić ponownie teraz. Strona odświeża się również, gdy skanowanie mediów zmienia stan elementów."
        }
        TextKey::HistoryDetails => "Szczegóły historii",
        TextKey::HlsDirect => "HLS Direct",
        TextKey::HlsSegmenter => "Segmenter HLS",
        TextKey::Hours => "godz.",
        TextKey::IdleBehavior => "Zachowanie bezczynności",
        TextKey::IdleBehaviorHelp => {
            "Określa zachowanie transkodowania po rozłączeniu wszystkich klientów"
        }
        TextKey::Info => "Informacja",
        TextKey::Import => "Import",
        TextKey::IsEnabled => "Włączony",
        TextKey::Json => "JSON",
        TextKey::KeepRunning => "Nie zatrzymuj",
        TextKey::Key => "Klucz",
        TextKey::LastMidFillerHelp => "sekundy od ostatniego wypełniacza śródemisji",
        TextKey::LastPage => "Ostatnia strona",
        TextKey::Level => "Poziom",
        TextKey::LoadingMediaInfo => "Ładowanie informacji o multimediach...",
        TextKey::Logs => "Dzienniki",
        TextKey::PlaybackSpeed => "Prędkość",
        TextKey::Logo => "Logo",
        TextKey::MediaItem => "Element multimedialny",
        TextKey::Message => "Komunikat",
        TextKey::MissingMediaItemQueryParameter => "Brak parametru zapytania mediaItem",
        TextKey::Mirror => "Odbicie",
        TextKey::MirrorOptionsHelp => {
            "Dostępne tylko wtedy, gdy źródło emisji jest ustawione na Odbicie."
        }
        TextKey::MirrorSourceChannel => "Kanał źródłowy odbicia",
        TextKey::MusicVideoCreditsMode => "Tryb napisów końcowych teledysków",
        TextKey::MusicVideoCreditsTemplate => "Szablon napisów końcowych teledysków",
        TextKey::NoMatchingRecordsFound => "Nie znaleziono pasujących rekordów",
        TextKey::NoFfmpegProfiles => "Nie znaleziono profili FFmpeg. Najpierw utwórz profil.",
        TextKey::NoBlockPlayoutSelected => "Wybierz emisję blokową, aby sprawdzić jej bloki.",
        TextKey::NoBlocks => "Nie znaleziono bloków.",
        TextKey::NoHistory => "Nie znaleziono historii.",
        TextKey::NoMessages => "Brak komunikatów.",
        TextKey::NvidiaCapabilitiesNotCollected => "Możliwości NVIDIA nie zostały jeszcze zebrane.",
        TextKey::Number => "Numer",
        TextKey::OnDemand => "Na żądanie",
        TextKey::MatchedPointsHelp => "liczba punktów śródemisji, które już pasowały do wyrażenia",
        TextKey::Pass => "Sukces",
        TextKey::ParityDebt => "ParityDebt",
        TextKey::PlaybackTroubleshooting => "Diagnostyka odtwarzania",
        TextKey::Play => "Odtwórz",
        TextKey::PlayoutTimeline => "Oś czasu emisji",
        TextKey::PlayoutMode => "Tryb emisji",
        TextKey::PlayoutModeHelp => "Określa postęp emisji kanału",
        TextKey::PlayoutOffset => "Przesunięcie emisji",
        TextKey::PlayoutSource => "Źródło emisji",
        TextKey::PlayoutSourceHelp => {
            "Określa źródło treści kanału. Nie można tego zmienić, gdy kanał ma już emisję."
        }
        TextKey::Preview => "Podgląd",
        TextKey::PreviewBlockPlayout => "Podgląd emisji bloku",
        TextKey::PreviewChannel => "Podgląd kanału",
        TextKey::ChannelPreview => "Podgląd kanału",
        TextKey::ReloadStream => "Wczytaj transmisję ponownie",
        TextKey::StopPreview => "Zatrzymaj podgląd",
        TextKey::OpenFullPlayer => "Otwórz pełny odtwarzacz",
        TextKey::BackToChannels => "Wróć do kanałów",
        TextKey::NowPlaying => "Teraz",
        TextKey::UpNext => "Następnie",
        TextKey::ProgrammeGuide => "Program",
        TextKey::EpgPreview => "Podgląd EPG",
        TextKey::EpgPreviewDescription => {
            "Przeglądaj opublikowany program z dwiema godzinami historii i 24 godzinami do przodu."
        }
        TextKey::EpgBlockNames => "Nazwy bloków",
        TextKey::EpgZoom => "Powiększenie",
        TextKey::EpgZoomIn => "Powiększ",
        TextKey::EpgZoomOut => "Pomniejsz",
        TextKey::EpgHourUnit => "godz.",
        TextKey::EpgNow => "Teraz",
        TextKey::NoEpgChannels => "Brak włączonych kanałów widocznych w EPG.",
        TextKey::ScheduleGap => "Przerwa w harmonogramie",
        TextKey::Filler => "Wypełnienie",
        TextKey::NoProgramming => "W tym przedziale nie zaplanowano programu.",
        TextKey::ChannelDisabledPreview => "Ten kanał jest wyłączony.",
        TextKey::ChannelNotAiring => "Ten kanał obecnie nie nadaje.",
        TextKey::ChannelNoPlayout => "Ten kanał nie ma emisji.",
        TextKey::PreviewIdle => "Podgląd uruchamia się automatycznie z wyciszonym dźwiękiem.",
        TextKey::PreviewConnecting => "Łączenie z transmisją na żywo…",
        TextKey::PreviewErrorSlate => "Plansza błędu: odtwarzanie programu nie powiodło się.",
        TextKey::PreviewOutputUnknown => "Stan wyjścia serwera jest niedostępny.",
        TextKey::PreviewLive => "Transmisja na żywo jest odtwarzana.",
        TextKey::PreviewPaused => "Podgląd wstrzymany.",
        TextKey::PreviewRecovering => "Odzyskiwanie odtwarzania…",
        TextKey::PreviewStopped => "Podgląd zatrzymany.",
        TextKey::PreviewUnsupported => "Ta przeglądarka nie odtwarza wideo HLS.",
        TextKey::PreviewAuthorizationFailed => "Autoryzacja podglądu nie powiodła się.",
        TextKey::PreviewQueued => "Podgląd w kolejce",
        TextKey::PreviewRunning => "Renderowanie podglądu",
        TextKey::PreviewCompleted => "Renderowanie zakończone",
        TextKey::PreviewCancelling => "Zatrzymywanie podglądu; trwa sprzątanie",
        TextKey::PreviewProgrammeSeek => "Sekundy od początku programu",
        TextKey::PreviewProgrammeSeekHelp => "Pozostaw puste, aby rozpocząć o wybranej godzinie UTC. Przewijanie pozostaje w wybranym programie.",
        TextKey::PreviewStartHelp => "Punkt ramówki kanału do podglądu. Data i godzina w UTC są wymagane.",
        TextKey::PreviewStartRequired => "Data i godzina są wymagane.",
        TextKey::PreviewStartInvalid => "Wybierz prawidłową datę i godzinę w UTC.",
        TextKey::PreviewTimestamp => "Czas podglądu (UTC):",
        TextKey::PreviewAlreadyRunning => "Podgląd diagnostyczny już działa. Poczekaj na jego zakończenie przed uruchomieniem kolejnego.",
        TextKey::PreviewCleanupUnconfirmed => "Nie potwierdzono zakończenia sprzątania podglądu. Uruchom ponownie serwer przed kolejną próbą.",
        TextKey::PreviewConfigurationInvalid => "Tryb transmisji kanału jest nieprawidłowy. Zapisz obsługiwany tryb w edytorze kanału i spróbuj ponownie.",
        TextKey::PreviewStartupFailed => "Nie udało się uruchomić podglądu. Sprawdź błąd uruchomienia w dzienniku serwera oraz multimedia i profil FFmpeg.",
        TextKey::PreviewUnavailable => "Transmisja na żywo jest niedostępna.",
        TextKey::PreviewCapacityReached => "Wszystkie miejsca transkodowania są zajęte.",
        TextKey::PreviewNetworkError => "Podgląd utracił połączenie sieciowe.",
        TextKey::PreviewMediaError => {
            "Przeglądarka nie może zdekodować skonfigurowanego wyjścia kanału."
        }
        TextKey::PreviewDerivativeNote => {
            "Podgląd administracyjny używa zgodnej z przeglądarką wersji H.264/AAC; skonfigurowane wyjście kanału pozostaje bez zmian."
        }
        TextKey::JavascriptRequiredPlayback => {
            "JavaScript jest wymagany do interaktywnego odtwarzania."
        }
        TextKey::ConfirmStopTranscodeSession => {
            "Zatrzymać współdzieloną sesję transkodowania tego kanału?"
        }
        TextKey::PreviewPlaylistPlayout => "Podgląd emisji playlisty",
        TextKey::PreferredAudioTitle => "Preferowany tytuł audio",
        TextKey::PreferredSubtitleLanguage => "Preferowany język napisów",
        TextKey::QsvCapabilitiesNotCollected => "Możliwości QSV nie zostały jeszcze zebrane.",
        TextKey::RemoveStoredLogo => "Usuń zapisane logo",
        TextKey::SaveChannel => "Zapisz kanał",
        TextKey::SaveChannels => "Zapisz kanały",
        TextKey::Second => "sekunda",
        TextKey::Seconds => "sekundy",
        TextKey::SelectProfile => "- Wybierz profil -",
        TextKey::SequentialSchedule => "Harmonogram sekwencyjny",
        TextKey::SequentialScheduleValidation => "Walidacja harmonogramu sekwencyjnego",
        TextKey::SeekSeconds => "Sekundy przewijania",
        TextKey::Schema => "Schemat",
        TextKey::ShowDisabled => "Pokaż wyłączone",
        TextKey::TeletextEnabled => "Teletekst włączony",
        TextKey::XmltvBlockNames => "Pokazuj nazwy bloków zamiast pojedynczych klipów w XMLTV",
        TextKey::ShowInEpg => "Pokaż w EPG",
        TextKey::SlugSeconds => "Sekundy przerwy",
        TextKey::SlugSecondsHelp => {
            "Sekundy czarnego obrazu i ciszy dodawane między każdym elementem emisji"
        }
        TextKey::Song => "Utwór",
        TextKey::SongVideoMode => "Tryb wideo utworu",
        TextKey::SortById => "Sortuj według identyfikatora",
        TextKey::SortByLevel => "Sortuj według poziomu",
        TextKey::SortByName => "Sortuj według nazwy",
        TextKey::SortByTimestamp => "Sortuj według czasu",
        TextKey::StopOnDisconnect => "Zatrzymaj po rozłączeniu",
        TextKey::StopScheduling => "Zatrzymaj harmonogramowanie",
        TextKey::StopSchedulingBlockItems => "Zatrzymaj harmonogramowanie elementów bloku",
        TextKey::StopTranscodeSession => "Zatrzymaj transkodowanie",
        TextKey::StartFromBeginning => "Rozpocznij od początku",
        TextKey::StreamSelector => "Selektor strumienia",
        TextKey::StreamSelectorMode => "Tryb selektora strumienia",
        TextKey::InvalidNextEngineTextSubtitleMode => "Nieprawidłowy tryb napisów tekstowych silnika Next",
        TextKey::SourceTeletextDelivery => "Napisy z teletekstu źródłowego",
        TextKey::SourceTeletextDeliveryHelp => "Wybierz sposób dostarczania wybranych napisów z teletekstu źródłowego. Ścieżki DVB wymagają obecnie natywnego wyjścia MPEG-TS lub Hybrid. Nie zmienia to wyboru napisów ani utworzonych stron teletekstu.",
        TextKey::SourceTeletextDeliveryBurn => "Wtop w obraz",
        TextKey::SourceTeletextDeliveryDvb => "Ścieżka napisów DVB",
        TextKey::InvalidSourceTeletextDelivery => "Nieprawidłowy sposób dostarczania napisów z teletekstu źródłowego",
        TextKey::SourceTeletextDeliveryUnsupported => "Napisy DVB z teletekstu wymagają natywnego wyjścia MPEG-TS lub Hybrid",
        TextKey::TeletextCarriageReady => "Wymagania dotyczące dostarczania napisów DVB są spełnione. Przygotowanie napisów dla każdego źródła i wyświetlanie w kliencie nadal wymagają weryfikacji.",
        TextKey::TeletextCarriageMissing => "Dostarczanie napisów DVB jest skonfigurowane, ale brakuje wymaganej obsługi FFmpeg. Wybierz zgodne środowisko uruchomieniowe; zwykłe odtwarzanie pozostaje dostępne.",
        TextKey::TeletextCarriageInvalid => "Kanał ma nieprawidłowe ustawienia dostarczania teletekstu źródłowego. Sprawdź wybrany sposób dostarczania napisów; zwykłe odtwarzanie pozostaje dostępne.",
        TextKey::TeletextCarriageOutput => "Kanał używa napisów DVB z nieobsługiwanym silnikiem lub wyjściem. Wybierz natywny MPEG-TS albo zmień sposób dostarczania napisów; zwykłe odtwarzanie pozostaje dostępne.",
        TextKey::NextEngineTextSubtitleModeHelp => "Przekonwertowane napisy tekstowe są dostępne tylko przez HLS. Wybierz Wtop w obraz, aby uzyskać napisy w MPEG-TS.",
        TextKey::NextEngineTextSubtitleMode => "Tryb napisów tekstowych silnika Next",
        TextKey::SubtitleBurn => "Wtop w obraz",
        TextKey::SubtitleConvertIfPossible => "Konwertuj, jeśli to możliwe",
        TextKey::PreviewCaptions => "Napisy",
        TextKey::StreamingEngine => "Silnik strumieniowania",
        TextKey::InvalidStreamingEngine => "Nieprawidłowy silnik strumieniowania",
        TextKey::StreamingMode => "Tryb strumieniowania",
        TextKey::Styles => "Style",
        TextKey::Subtitle => "Napisy",
        TextKey::SubtitleMode => "Tryb napisów",
        TextKey::UseChannelSetting => "Użyj ustawienia kanału",
        TextKey::ScheduleSubtitleModeHelp => "Bez własnego ustawienia obowiązuje tryb kolekcji lub kanału. Opcja (Brak) wyłącza automatyczne napisy. Przypięte ścieżki mają pierwszeństwo.",
        TextKey::SubtitleModeHelp => {
            "Wymuszone pokazuje tylko wymuszone ścieżki narracyjne (forced narrative). Wybierz \
             Dowolne, aby zawsze wyświetlać napisy w preferowanym języku."
        }
        TextKey::Timestamp => "Czas",
        TextKey::Timeline => "Oś czasu",
        TextKey::Target => "Cel",
        TextKey::Tags => "Tagi",
        TextKey::Tools => "Narzędzia",
        TextKey::TranscodeMode => "Tryb transkodowania",
        TextKey::TranscodeModeHelp => "Określa, kiedy proces transkodowania jest aktywny",
        TextKey::TroubleshootPlayback => "Diagnozuj odtwarzanie",
        TextKey::TroubleshootChannel => "Diagnozuj kanał",
        TextKey::TroubleshootingReports => "Raporty diagnostyczne",
        TextKey::MpegTsTroubleshooting => "Diagnostyka MPEG-TS",
        TextKey::InternalMpegTs => "Wewnętrzny MPEG-TS",
        TextKey::PublicMpegTs => "Publiczny MPEG-TS",
        TextKey::RetainRawSample => "Zachowaj surową próbkę",
        TextKey::TsdDuckVersion => "Wersja TSDuck",
        TextKey::Report => "Raport",
        TextKey::RunId => "Identyfikator uruchomienia",
        TextKey::Status => "Status",
        TextKey::Summary => "Podsumowanie",
        TextKey::SampleBytes => "Bajty próbki",
        TextKey::RawSampleArchived => "Surowa próbka zarchiwizowana",
        TextKey::ArchivePath => "Ścieżka archiwum",
        TextKey::SampleUrl => "URL próbki",
        TextKey::StabilityMeter => "Miernik stabilności",
        TextKey::Stable => "Stabilne",
        TextKey::Packets => "pakiety",
        TextKey::Services => "Usługi",
        TextKey::Pids => "PID-y",
        TextKey::ContinuityFindings => "Wyniki ciągłości",
        TextKey::PcrFindings => "Wyniki PCR",
        TextKey::Bitrate => "Przepływność",
        TextKey::AnalysisJson => "JSON analizy",
        TextKey::StandardOutput => "Wyjście standardowe",
        TextKey::StandardError => "Błąd standardowy",
        TextKey::NotAvailable => "Niedostępne",
        TextKey::NotApplicable => "Nie dotyczy",
        TextKey::Completed => "Ukończono",
        TextKey::Failed => "Niepowodzenie",
        TextKey::TroubleshootingPlaybackStartDebt => {
            "Podgląd odtwarzania elementu multimedialnego i kanału zapisuje teraz raporty FFmpeg, logi, media_info.json, troubleshooting_info.json, wybrany YAML selektora strumienia i pliki możliwości, wykonuje reguły selektora strumienia oraz przekierowuje do /iptv/session/.troubleshooting/live.m3u8."
        }
        TextKey::UnableToLoadMediaInfo => "Nie można wczytać informacji o multimediach",
        TextKey::UnableToLoadPlaybackTroubleshooting => {
            "Nie można wczytać kontekstu diagnostyki odtwarzania"
        }
        TextKey::UploadLogo => "Prześlij logo",
        TextKey::UploadLogoHelp => {
            "Wybierz lokalny obraz, aby zastąpić zapisane logo kanału przy zapisie"
        }
        TextKey::Warning => "Ostrzeżenie",
        TextKey::Watermark => "Znak wodny",
        TextKey::WatermarkIds => "Identyfikatory znaków wodnych",
        TextKey::Window => "Okno",
        TextKey::WithProgress => "Z postępem",
        TextKey::Writers => "Scenarzyści",
        TextKey::Validate => "Waliduj",
        TextKey::Yaml => "YAML",
        TextKey::YamlFile => "Plik YAML",
        TextKey::Messages => "Komunikaty",
        TextKey::CollectionName => "Nazwa kolekcji",
        TextKey::MediaItemType => "Typ elementu multimedialnego",
        TextKey::MediaItemTitle => "Tytuł elementu multimedialnego",
        TextKey::ActualSize => "Rzeczywisty rozmiar",
        TextKey::AddWatermark => "Dodaj znak wodny",
        TextKey::AspectRatioGuides => "Prowadnice proporcji obrazu",
        TextKey::BottomLeft => "Na dole po lewej",
        TextKey::BottomMiddle => "Na dole pośrodku",
        TextKey::BottomRight => "Na dole po prawej",
        TextKey::CopyWatermark => "Kopiuj znak wodny",
        TextKey::CopyOf => "Kopia",
        TextKey::CurrentImage => "Bieżący obraz",
        TextKey::Custom => "Niestandardowy",
        TextKey::ChannelLogoPreviewUnavailable => {
            "Podgląd logo kanału wymaga kontekstu kanału. Wybierz tutaj niestandardowy obraz."
        }
        TextKey::DeleteWatermark => "Usuń znak wodny",
        TextKey::DurationSeconds => "Czas trwania (sekundy)",
        TextKey::EditWatermark => "Edytuj znak wodny",
        TextKey::EnableWatermarkToPreview => "Włącz znak wodny, aby zobaczyć jego położenie.",
        TextKey::Frequency => "Częstotliwość",
        TextKey::GeneratingPreview => "Generowanie podglądu...",
        TextKey::HorizontalMarginPercent => "Margines poziomy (%)",
        TextKey::GuideFourThree => "Bezpieczna ramka 4:3",
        TextKey::Identity => "Tożsamość",
        TextKey::Image => "Obraz",
        TextKey::ImageSource => "Źródło obrazu",
        TextKey::Intermittent => "Przerywany",
        TextKey::IntermittentTiming => "Czas przerywany",
        TextKey::LeftMiddle => "Po lewej pośrodku",
        TextKey::Location => "Położenie",
        TextKey::MiddleCenter => "Środek",
        TextKey::Mode => "Tryb",
        TextKey::Minutes => "minut",
        TextKey::Moods => "Nastroje",
        TextKey::NewName => "Nowa nazwa",
        TextKey::NativeAssetDimensions => "Rozmiar źródłowy i renderowany",
        TextKey::NextWatermark => "Następny znak wodny",
        TextKey::Opacity => "Przezroczystość",
        TextKey::OpacityExpression => "Wyrażenie przezroczystości",
        TextKey::OpacityOneToHundred => "Przezroczystość (1-100)",
        TextKey::Permanent => "Stały",
        TextKey::PerPass => "na przebieg",
        TextKey::PlaceWithinSourceContent => "Umieść w treści źródłowej",
        TextKey::Placement => "Umieszczenie",
        TextKey::PlacementPreview => "Podgląd umieszczenia",
        TextKey::PreviewFailed => "Podgląd nie powiódł się",
        TextKey::PreviewReferenceFullHd => "Ramka referencyjna Full HD · 1920×1080",
        TextKey::PreviousWatermark => "Poprzedni znak wodny",
        TextKey::RightMiddle => "Po prawej pośrodku",
        TextKey::SaveWatermark => "Zapisz znak wodny",
        TextKey::Scaled => "Skalowany",
        TextKey::SelectCustomImageToPreview => {
            "Wybierz lub prześlij niestandardowy obraz do podglądu."
        }
        TextKey::Size => "Rozmiar",
        TextKey::TopLeft => "Na górze po lewej",
        TextKey::TopMiddle => "Na górze pośrodku",
        TextKey::TopRight => "Na górze po prawej",
        TextKey::UploadFailed => "Przesyłanie nie powiodło się.",
        TextKey::UploadImage => "Prześlij obraz",
        TextKey::UnsavedChanges => "Niezapisane zmiany",
        TextKey::UnsavedWatermarkChangesMessage => {
            "Odrzucić zmiany znaku wodnego i otworzyć wybrany znak wodny?"
        }
        TextKey::VerticalMarginPercent => "Margines pionowy (%)",
        TextKey::WatermarkCopied => "Znak wodny został skopiowany.",
        TextKey::WatermarkNotFound => "Nie znaleziono znaku wodnego.",
        TextKey::WatermarkPlacementPreview => "podgląd położenia znaku wodnego",
        TextKey::WatermarkPreview => "podgląd znaku wodnego",
        TextKey::WatermarkNavigation => "Nawigacja po znakach wodnych",
        TextKey::WidthPercent => "Szerokość (%)",
        TextKey::ZIndex => "Indeks Z",
        TextKey::DiscardChanges => "Odrzuć zmiany",
        TextKey::XmltvBlockBehavior => "Zachowanie bloków XMLTV",
        TextKey::XmltvTimeZone => "Strefa czasowa XMLTV",
        TextKey::Xmltv => "XMLTV",
        TextKey::Badge => "Odznaka",
        TextKey::Buttons => "Przyciski",
        TextKey::CheckValue => "Zaznaczenie",
        TextKey::ChannelName => "Nazwa kanału",
        TextKey::ChannelNumber => "Numer kanału",
        TextKey::ComponentGallery => "Galeria komponentów ErsatzRS",
        TextKey::DangerButton => "Niebezpieczny",
        TextKey::DeleteDialog => "Okno usuwania",
        TextKey::Decrement => "Zmniejsz",
        TextKey::Dialogs => "Okna dialogowe",
        TextKey::DisabledButton => "Wyłączony",
        TextKey::EnterName => "Wpisz nazwę",
        TextKey::ErrorOccurred => "Wystąpił błąd.",
        TextKey::ErrorToast => "Komunikat błędu",
        TextKey::ExampleModal => "Przykładowe okno",
        TextKey::ExampleModalBody => "To jest przykładowa treść okna modalnego.",
        TextKey::FormInputs => "Pola formularza",
        TextKey::Icons => "Ikony",
        TextKey::IncrementBadge => "Zwiększ odznakę",
        TextKey::InfoToast => "Komunikat informacyjny",
        TextKey::JustFyi => "Tylko informacyjnie.",
        TextKey::LinkButton => "Przycisk linku",
        TextKey::ModalCancelled => "Anulowano.",
        TextKey::ModalConfirmed => "Potwierdzono!",
        TextKey::NumValue => "Liczba",
        TextKey::OpenModal => "Otwórz okno",
        TextKey::OperationSucceeded => "Operacja zakończona powodzeniem.",
        TextKey::PagedTableDemo => "PagedTable (5 wierszy na stronę, 7 łącznie)",
        TextKey::PrimaryButton => "Podstawowy",
        TextKey::SecondaryButton => "Drugorzędny",
        TextKey::SelectValue => "Wybór",
        TextKey::SomethingMightBeWrong => "Coś może być nie tak.",
        TextKey::SuccessToast => "Komunikat sukcesu",
        TextKey::TextButton => "Tekst",
        TextKey::TextValue => "Tekst",
        TextKey::Toasts => "Powiadomienia",
        TextKey::WarningToast => "Ostrzeżenie",
        TextKey::YamlScript => "Skrypt YAML",
        TextKey::Yes => "Tak",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::admin::i18n::{
        addon_media_list_error_text, episode_display_subtitle_text, ffmpeg_profile_error_text,
        ffmpeg_profile_video_format_text, ffmpeg_tonemap_algorithm_text, filler_error_text,
        hardware_acceleration_option_text, library_kind_text, log_level_text,
        media_action_error_text, media_browser_error_text, media_kind_text,
        media_source_error_text, playout_schedule_kind_text, schedule_error_text,
        scheduling_content_error_text, settings_error_text, upload_error_text,
        watermark_error_text, UiLanguage,
    };

    #[test]
    fn element_groups_use_the_correct_polish_count_form() {
        let groups =
            |n| STRINGS.element_group_count(n, TextKey::ElementGroupOne, TextKey::ElementGroupMany);
        assert_eq!(groups(0), "0 grup");
        assert_eq!(groups(1), "1 grupa");
        assert_eq!(groups(3), "3 grupy");
        assert_eq!(groups(12), "12 grup");
        assert_eq!(groups(21), "21 grup");
        assert_eq!(groups(24), "24 grupy");
    }

    #[test]
    fn season_display_names() {
        assert_eq!(STRINGS.season_display_name(0), "Odcinki specjalne");
    }

    #[test]
    fn episode_display_subtitles() {
        assert_eq!(
            episode_display_subtitle_text(UiLanguage::Polish, Some("Show"), Some(2), Some(5))
                .as_deref(),
            Some("Show - S02E05")
        );
    }

    #[test]
    fn fallback_item_labels() {
        assert_eq!(
            STRINGS.schedule_item_fallback_label(7),
            "Element harmonogramu #7"
        );
    }

    #[test]
    fn log_level_labels() {
        assert_eq!(log_level_text(UiLanguage::Polish, "Warning"), "Ostrzeżenie");
    }

    #[test]
    fn channel_labels() {
        assert_eq!(STRINGS.channel_streaming_mode_label(1), "MPEG-TS (starszy)");
    }

    #[test]
    fn media_and_library_kind_labels() {
        assert_eq!(media_kind_text(UiLanguage::Polish, 7), "Zdalne strumienie");
        assert_eq!(library_kind_text(UiLanguage::Polish, "Plex"), "Plex");
    }

    #[test]
    fn playout_schedule_kind_labels() {
        assert_eq!(playout_schedule_kind_text(UiLanguage::Polish, 2), "Blokowy");
    }

    #[test]
    fn hardware_acceleration_labels() {
        assert_eq!(
            hardware_acceleration_option_text(UiLanguage::Polish, "NVENC", false),
            "NVENC (niedostępne w tym systemie)"
        );
    }

    #[test]
    fn ffmpeg_option_labels() {
        assert_eq!(
            ffmpeg_tonemap_algorithm_text(UiLanguage::Polish, 0),
            "Liniowy"
        );
        assert_eq!(
            ffmpeg_profile_video_format_text(UiLanguage::Polish, 99, 0),
            "Kopiuj"
        );
    }

    #[test]
    fn deco_template_action_labels() {
        assert_eq!(
            STRINGS.text(TextKey::SaveDecoTemplate),
            "Zapisz szablon dekoracji"
        );
    }

    #[test]
    fn server_errors_follow_language() {
        assert_eq!(
            ffmpeg_profile_error_text(UiLanguage::Polish, "Thread count must be 0 or greater."),
            "Liczba wątków musi wynosić 0 lub więcej."
        );
        assert_eq!(
            schedule_error_text(UiLanguage::Polish, "Collection is required."),
            "Kolekcja jest wymagana."
        );
        assert_eq!(
            scheduling_content_error_text(UiLanguage::Polish, "Template group name must be unique"),
            "Nazwa grupy szablonów musi być unikalna"
        );
        assert_eq!(
            scheduling_content_error_text(
                UiLanguage::Polish,
                "Deco may only contain one [Block Start] break content"
            ),
            "Dekoracja może zawierać tylko jedną treść przerwy na początku bloku."
        );
        assert_eq!(
            watermark_error_text(UiLanguage::Polish, "Watermark name must be unique"),
            "Nazwa znaku wodnego musi być unikalna"
        );
        assert_eq!(
            settings_error_text(
                UiLanguage::Polish,
                "Library refresh interval must be 0 (do not refresh) or greater than zero"
            ),
            "Interwał odświeżania biblioteki musi wynosić 0 (bez odświeżania) albo więcej niż zero."
        );
        assert_eq!(
            media_action_error_text(UiLanguage::Polish, "Collection name is required"),
            "Nazwa kolekcji jest wymagana."
        );
        assert_eq!(
            filler_error_text(UiLanguage::Polish, "Duration must not be empty"),
            "Czas trwania nie może być pusty."
        );
        assert_eq!(
            media_browser_error_text(UiLanguage::Polish, "Smart collection query is required"),
            "Zapytanie kolekcji inteligentnej jest wymagane."
        );
        assert_eq!(
            media_browser_error_text(UiLanguage::Polish, "[MediaItem] does not exist."),
            "Element multimedialny nie istnieje."
        );
        assert_eq!(
            media_source_error_text(UiLanguage::Polish, "API key is required."),
            "Klucz API jest wymagany."
        );
        assert_eq!(
            addon_media_list_error_text(
                UiLanguage::Polish,
                &format!(
                    "invoke media-list add-on is unavailable: {}",
                    ersatzrs_addon_contract::AddonOperationError::new(
                        "missing-secret",
                        "Provider detail."
                    )
                )
            ),
            "Skonfiguruj wymagane odwołanie do sekretu w ustawieniach dodatku. Provider detail."
        );
        assert_eq!(
            upload_error_text(UiLanguage::Polish, "No file field"),
            "Nie znaleziono pola pliku."
        );
    }
}
