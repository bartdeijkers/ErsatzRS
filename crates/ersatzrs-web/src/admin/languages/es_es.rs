use crate::admin::i18n::{LanguageStrings, TextKey};

pub const SORT_ORDER: u16 = 130;
pub const CODE: &str = "es-es";
pub const LABEL: &str = "español (España)";
pub const ALIASES: &[&str] = &["es", "es-es", "es_es"];

pub struct SpanishStrings;

pub static STRINGS: SpanishStrings = SpanishStrings;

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

impl LanguageStrings for SpanishStrings {
    fn text(&self, key: TextKey) -> &'static str {
        text(key)
    }

    fn selected_count(&self, count: usize) -> String {
        format!("{count} seleccionados")
    }

    fn item_count(&self, count: u64) -> String {
        if count == 1 {
            "1 elemento".to_owned()
        } else {
            format!("{count} elementos")
        }
    }

    fn range_of(&self, start: u32, end: u32, total: u64) -> String {
        format!("{start}-{end} de {total}")
    }

    fn match_status(&self, matched: u64, total: u64) -> String {
        format!("{matched} de {total}")
    }

    fn rows_per_page(&self, page_size: u32) -> String {
        format!("Filas por página: {page_size}")
    }

    fn page_of(&self, page: u32, total: u32) -> String {
        format!("Página {page} de {total}")
    }

    fn save_failed(&self, error: &dyn std::fmt::Display) -> String {
        format!("No se ha podido guardar: {error}")
    }

    fn delete_failed(&self, error: &dyn std::fmt::Display) -> String {
        format!("No se ha podido eliminar: {error}")
    }

    fn empty_trash_failed(&self, error: &dyn std::fmt::Display) -> String {
        format!("No se ha podido vaciar la papelera: {error}")
    }

    fn search_count(&self, total: u32, label: &'static str) -> String {
        format!("{total} {label}")
    }

    fn selected_items_count(&self, count: usize) -> String {
        if count == 1 {
            "1 elemento seleccionado".to_owned()
        } else {
            format!("{count} elementos seleccionados")
        }
    }

    fn delete_selected_count(&self, count: usize) -> String {
        format!("Eliminar selección ({count})")
    }

    fn deleted_items_from_database(&self, count: u64) -> String {
        if count == 1 {
            "Se ha eliminado 1 elemento de la base de datos.".to_owned()
        } else {
            format!("Se han eliminado {count} elementos de la base de datos.")
        }
    }

    fn season_display_name(&self, number: i64) -> String {
        if number == 0 {
            "Especiales".to_owned()
        } else {
            format!("Temporada {number}")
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
        format!("Elemento multimedia n.º {id}")
    }

    fn schedule_item_fallback_label(&self, id: i64) -> String {
        format!("Elemento de programación n.º {id}")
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
            1 => "MPEG-TS (heredado)".to_owned(),
            2 => "HLS directo".to_owned(),
            4 => "Segmentador HLS".to_owned(),
            5 => "MPEG-TS".to_owned(),
            _ => format!("Desconocido ({mode})"),
        }
    }

    fn channel_language_label(&self, code: &str) -> String {
        match code.trim().to_ascii_lowercase().as_str() {
            "" => String::new(),
            "eng" | "en" => "Inglés".to_owned(),
            "nld" | "dut" | "nl" => "Neerlandés".to_owned(),
            "deu" | "ger" | "de" => "Alemán".to_owned(),
            "fra" | "fre" | "fr" => "Francés".to_owned(),
            "spa" | "es" => "Español".to_owned(),
            "ita" | "it" => "Italiano".to_owned(),
            "jpn" | "ja" => "Japonés".to_owned(),
            "kor" | "ko" => "Coreano".to_owned(),
            "zho" | "chi" | "zh" => "Chino".to_owned(),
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
            _ => "Desconocido",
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
            format!("{label} (no disponible en este sistema)")
        }
    }

    fn ffmpeg_tonemap_algorithm_label(&self, algorithm: i32) -> String {
        match algorithm {
            0 => "Lineal",
            1 => "Recorte",
            2 => "Gamma",
            3 => "Reinhard",
            4 => "Mobius",
            5 => "Hable",
            _ => return format!("Desconocido ({algorithm})"),
        }
        .to_owned()
    }

    fn ffmpeg_output_dynamic_range_label(&self, range: i32) -> String {
        match range {
            0 => "SDR (BT.709)",
            1 => "HDR10 (BT.2020 PQ)",
            _ => return format!("Desconocido ({range})"),
        }
        .to_owned()
    }

    fn ffmpeg_loudness_mode_label(&self, mode: i32) -> String {
        match mode {
            0 => text(TextKey::Off),
            1 => "loudnorm",
            _ => return format!("Desconocido ({mode})"),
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
        format!("Papelera vaciada: se han eliminado {count} elementos.")
    }

    fn select_collection_to_add_selected_items(&self, count: usize) -> String {
        format!("Selecciona la colección a la que añadir los {count} elementos seleccionados")
    }

    fn select_playlist_to_add_selected_items(&self, count: usize) -> String {
        format!(
            "Selecciona la lista de reproducción a la que añadir los {count} elementos seleccionados"
        )
    }

    fn added_items_to_collection(&self, count: u64) -> String {
        format!("Se han añadido {count} elementos a la colección")
    }

    fn added_items_to_playlist(&self, count: usize) -> String {
        format!("Se han añadido {count} elementos a la lista de reproducción")
    }

    fn add_to_collection_failed(&self, error: &dyn std::fmt::Display) -> String {
        format!("No se ha podido añadir a la colección: {error}")
    }

    fn add_to_playlist_failed(&self, error: &dyn std::fmt::Display) -> String {
        format!("No se ha podido añadir a la lista de reproducción: {error}")
    }

    fn no_media_source_configured(&self, provider: &'static str) -> String {
        format!(
            "No hay ninguna fuente de {provider} configurada. Haz clic en Configurar conexión para añadir una."
        )
    }

    fn provider_connection_title(&self, provider: &'static str) -> String {
        format!("Conexión de {provider}")
    }

    fn provider_libraries_title(&self, provider: &'static str) -> String {
        format!("Bibliotecas de {provider}")
    }

    fn provider_path_replacements_title(&self, provider: &'static str) -> String {
        format!("Sustituciones de rutas de {provider}")
    }

    fn provider_path_label(&self, provider: &'static str) -> String {
        format!("Ruta de {provider}")
    }

    fn health_summary(&self, errors: u32, warnings: u32) -> String {
        format!(
            "{} error{}, {} advertencia{}",
            errors,
            if errors == 1 { "" } else { "es" },
            warnings,
            if warnings == 1 { "" } else { "s" },
        )
    }

    fn classic_playout_state_message(&self, playouts: &str) -> String {
        format!(
            "El estado del playout clásico requiere atención para: {playouts}. Revisa los horarios de los programas y el estado de continuación guardado. Actualizar requiere un límite de programa verificado y un punto de control completo; las solicitudes inseguras no modifican los programas publicados."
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
            "El estado de actualización tras el análisis requiere atención: {unresolved_resolutions} resoluciones de impacto sin completar, {stale_resolutions} resoluciones de impacto estancadas, {failed_intents} solicitudes fallidas de actualización de playout y {stale_intents} solicitudes estancadas de actualización de playout. Consulta los registros del escáner y de programación y vuelve a intentar el análisis o la actualización de playout afectados."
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
            "{recent} canal(es) entregaron contenido HLS en directo más lentamente que el tiempo real durante los últimos {minutes} minutos; {active} aún no se habían recuperado en la última observación; {fallbacks} canal(es) usan una alternativa verificada de codificación por software y/o menor calidad durante un máximo de {fallback_hours} horas. Revisa los registros de streaming y ejecuta la prueba de reproducción TSDuck sensible a la velocidad de entrega antes de cambiar la configuración del proveedor."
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
            "La cardinalidad de las imágenes requiere atención: {show_duplicate_rows} fila(s) duplicada(s) de imágenes de serie, {season_duplicate_rows} fila(s) duplicada(s) de imágenes de temporada y {episode_duplicate_rows} fila(s) duplicada(s) de imágenes de episodio; los recuentos de la proyección de televisión son {published_items} elemento(s) de episodio publicado(s) de listas de complementos, {projection_rows} fila(s) de proyección, {distinct_episodes} episodio(s) proyectado(s) distinto(s), {complete_hierarchy_rows} proyección(es) completa(s) de la jerarquía y {hierarchy_episodes} episodio(s) de la jerarquía. Actualiza o vuelve a publicar las listas de televisión de complementos afectadas."
        )
    }

    fn unable_to_load_playback_troubleshooting(&self, error: &dyn std::fmt::Display) -> String {
        format!("No se ha podido cargar el contexto de diagnóstico de reproducción: {error}")
    }

    fn playout_reset_prompt(&self, channel: &str, schedule: &str) -> String {
        format!(
            "Introduce la hora a la que debe reiniciarse cada día la reproducción del canal {channel} con la programación {schedule}"
        )
    }
}

pub fn text(key: TextKey) -> &'static str {
    match key {
        TextKey::ShowExplanation => "Mostrar explicación",
        TextKey::HideExplanation => "Ocultar explicación",
        TextKey::Center => "Centro",
        TextKey::FilePath => "Ruta del archivo",
        TextKey::Format => "Formato",
        TextKey::GraphicsAuthoringInvalid => "Comprueba tipo, nombre, geometría, tiempos y valores YAML.",
        TextKey::GraphicsAuthoringPreviewFailed => "El renderizado nativo falló o superó el plazo. Comprueba el motor y los archivos.",
        TextKey::GraphicsBaseStyle => "Estilo base",
        TextKey::GraphicsDisappear => "Desaparecer",
        TextKey::GraphicsEndBehavior => "Comportamiento final",
        TextKey::GraphicsEpgEntries => "Entradas de la guía",
        TextKey::GraphicsExport => "Exportar YAML",
        TextKey::GraphicsFixedSize => "Tamaño fijo",
        TextKey::GraphicsFontDirectory => "Carpeta de fuentes",
        TextKey::GraphicsFontFamily => "Familia de fuente",
        TextKey::GraphicsFontSize => "Tamaño de fuente (píxeles)",
        TextKey::GraphicsGeometry => "Posición y capas",
        TextKey::GraphicsHold => "Mantener",
        TextKey::GraphicsHoldSeconds => "Espera (segundos)",
        TextKey::GraphicsLineHeight => "Altura de línea (píxeles)",
        TextKey::GraphicsLoop => "Repetir",
        TextKey::GraphicsLuaCommand => "Código Lua o archivo de script",
        TextKey::GraphicsMissingFont => "El archivo de fuente seleccionado falta o está vacío.",
        TextKey::GraphicsMissingMedia => "El archivo de imagen, vídeo o subtítulos seleccionado falta o está vacío.",
        TextKey::GraphicsMissingVariable => "Falta una variable. Selecciona canal/fecha o proporciona valores explícitos para la vista previa.",
        TextKey::GraphicsPixelX => "X (píxeles)",
        TextKey::GraphicsPixelY => "Y (píxeles)",
        TextKey::GraphicsPreviewVariables => "Variables de vista previa (objeto JSON)",
        TextKey::GraphicsRealPreview => "Vista previa gráfica real",
        TextKey::GraphicsScaleWidth => "Anchura de escala (%)",
        TextKey::GraphicsScriptArgs => "Argumentos del script (uno por línea)",
        TextKey::GraphicsSourceContent => "Situar dentro del contenido original",
        TextKey::GraphicsStartSeconds => "Inicio (segundos)",
        TextKey::GraphicsTextAlign => "Alineación del texto",
        TextKey::GraphicsTextColor => "Color del texto",
        TextKey::GraphicsTextFit => "Ajuste del texto",
        TextKey::GraphicsTextWidth => "Anchura del texto (%)",
        TextKey::GraphicsWrap => "Salto de línea",
        TextKey::GraphicsYaml => "YAML de gráficos",
        TextKey::Left => "Izquierda",
        TextKey::None => "Ninguno",
        TextKey::PixelFormat => "Formato de píxel",
        TextKey::ProgrammeSeekSeconds => "Posición desde el inicio del programa (segundos)",
        TextKey::Right => "Derecha",
        TextKey::GraphicsDrawvgTypography => "Drawvg utiliza caracteres bitmap integrados. No utiliza archivos, familias ni carpetas de fuentes. La anchura, el salto de línea y la escala usan esas métricas bitmap.",
        TextKey::GraphicsDrawtextTypography => "Drawtext utiliza la fuente real seleccionada a tamaño fijo. Anchura, salto de línea y escala no limitan el texto; inserta saltos explícitos. Comprueba títulos largos y no ASCII en la vista renderizada. El archivo de fuente tiene prioridad sobre la familia. La búsqueda por familia puede sustituir una fuente del sistema; usa un archivo para obtener la fuente exacta. Sin selección se usa Roboto incluido.",
        TextKey::GraphicsJpegXlHelp => "JPEG XL animado compacto se detecta automáticamente. Image se repite desde la fase del programa; Motion usa Inicio y el comportamiento final. La decodificación nativa conserva la transparencia y avanza por los fotogramas decodificados.",
        TextKey::GraphicsGeometryHelp => "Image, Text y Motion usan píxeles exactos de salida cuando se indican X e Y; estos sustituyen el anclaje, los márgenes y el relleno del contenido de origen. La escala y opacidad siguen las capacidades del motor nativo. La posición de Subtitle y Script proviene de ASS o Lua; los valores comunes se conservan sin aplicarse.",
        TextKey::GraphicsLuaHelp => "Lua se ejecuta en el motor gráfico nativo y devuelve un script VGS. No inicia comandos externos. Inicio y duración controlan la visibilidad. Formato y formato de píxel se conservan para compatibilidad YAML pero no cambian la salida VGS.",
        TextKey::GraphicsRealPreviewHelp => "Renderiza la definición sin guardar sobre un lienzo transparente con el motor nativo. Canal y fecha eligen el contexto real; la posición avanza desde ese instante. La vista previa no guarda ni modifica la emisión.",
        TextKey::GraphicsYamlHelp => "La importación valida y guarda el tipo elegido, sustituyendo esta definición al editar. La exportación incluye campos sin guardar. Se rechazan los campos YAML desconocidos.",

        TextKey::ExternalJsonPlayoutState => "Estado de la programación External JSON",
        TextKey::ExternalJsonDirectHelp => "El archivo de origen se lee directamente. Para activar las actualizaciones controladas, elige {refresh} o {reset} y desactiva una vez la conservación del programa. Esto puede interrumpir la reproducción.",
        TextKey::ExternalJsonAcceptedHelp => "{continue} solo añade programas. {refresh} y {reset} adoptan programas futuros sin cambiar los horarios externos. {reset} no puede restablecer la rotación del autor externo.",
        TextKey::ExternalJsonSourceHelp => "Tras activar las actualizaciones controladas, cambiar esta ruta conserva la programación aceptada. Usa {refresh} o {reset} para adoptar el archivo nuevo.",
        TextKey::ExternalJsonInvalidHelp => "La programación aceptada no es válida o no es compatible. Comprueba el archivo de origen y sustitúyela con {refresh} o {reset}, desactivando la conservación del programa.",
        TextKey::ExternalJsonSourceChangedHelp => "La ruta de origen ha cambiado. Se conserva la programación aceptada; usa {refresh} o {reset} para adoptar el archivo nuevo.",
        TextKey::ExternalJsonNextHelp => "Las actualizaciones External JSON requieren reproducción nativa en este canal y sus canales espejo. Next no lee programación externa.",
        TextKey::ExternalJsonExpiredHelp => "La programación aceptada no contiene programas futuros. Comprueba y amplía el archivo de origen y después actualiza la programación.",
        TextKey::ExternalJsonBuildFailedHelp => "No se pudo adoptar la programación externa. Comprueba el archivo de origen, los límites de los programas y la acción elegida. Se sigue usando la última programación aceptada.",
        TextKey::ExternalJsonDirect => "Actualizaciones directas del archivo",
        TextKey::ExternalJsonControlled => "Actualizaciones controladas",
        TextKey::AcceptedRevision => "Revisión aceptada",
        TextKey::BlockPlayoutEmpty => "No hay programas planificados. Comprueba las plantillas de bloques, el calendario y las colecciones de origen y vuelve a generar la programación.",
        TextKey::PlayoutContinuityUnavailable => "El punto de reanudación del programa falta o es incompatible. Usa Reset para crear un estado compatible; Refresh conservará la programación existente hasta entonces.",
        TextKey::BlockPlayoutState => "Estado de la programación por bloques",
        TextKey::YamlPlayoutState => "Estado de la programación YAML",
        TextKey::ScriptedPlayoutState => "Estado de la programación por script",
        TextKey::ScriptedTeletextOverrideUnavailable => "Canal {channel}: la selección activa de teletexto no está disponible. Se conserva la programación publicada.",
        TextKey::ScriptedTeletextGenerationUnavailable => "Canal {channel}: las páginas del perfil de teletexto activo no están listas. Se conserva la programación publicada.",
        TextKey::ScriptedTimelineRejected => "Se rechazó la línea temporal. Los programas publicados no cambian. Corrige el script e inténtalo de nuevo.",
        TextKey::ItemDetailsNotRequested => "Detalles sin obtener",
        TextKey::ItemDetailsFailed => "Error al obtener detalles",
        TextKey::ItemDetailsRetry => "Detalles pendientes de reintento",
        TextKey::ItemProviderPlayback => "Reproducción del proveedor",
        TextKey::ItemPosition => "Posición",
        TextKey::ItemPrevious => "Anterior",
        TextKey::ItemNext => "Siguiente",
        TextKey::ItemBack => "Volver a los elementos",
        TextKey::ItemTools => "Herramientas del elemento",
        TextKey::ItemEpisodePosition => "Posición del episodio",
        TextKey::ItemNumbered => "Temporada y episodio",
        TextKey::ItemUnnumberedHelp => "Este elemento no tendrá número de temporada ni de episodio al guardarlo.",
        TextKey::ItemNumberingHelp => "Un elemento numerado necesita ambos valores. La temporada 0 es para especiales.",
        TextKey::ItemMetadata => "Resumen, géneros y etiquetas",
        TextKey::ItemMetadataHelp => "Otros títulos, idiomas y créditos",
        TextKey::ItemSaveHelp => "Guarda los cambios para aplicarlos automáticamente.",
        TextKey::ItemEditNumbering => "Editar numeración en la lista",
        TextKey::ItemReplacementHelp => "Elegir o quitar un reemplazo modifica este borrador. Usa Guardar elemento para conservarlo.",
        TextKey::ItemReplacementPending => "El cambio de reemplazo no está guardado.",
        TextKey::ItemSearchReplacement => "Buscar medios locales",
        TextKey::ItemRemoveReplacement => "Quitar reemplazo",
        TextKey::ItemInformation => "Información y procedencia del medio",
        TextKey::ItemInformationHelp => "Audio, subtítulos, detalles del flujo y opciones del proveedor",
        TextKey::ItemSavedToolsHelp => "Estas acciones usan el elemento guardado. No incluyen los cambios sin guardar.",
        TextKey::ItemViewMedia => "Ver detalles del medio",
        TextKey::ItemSavedValue => "Guardado",
        TextKey::AddonWorkspaceSelectFirst => "Primero selecciona los elementos que quieres editar.",
        TextKey::AddonsNoneInstalled => "Todavía no hay complementos instalados.",
        TextKey::AddonsNoneAvailable => "Tus fuentes todavía no ofrecen complementos.",
        TextKey::AddonsSetupHelp => "Abre Fuentes para añadir un repositorio o instalar desde un archivo.",
        TextKey::AddonConfigurationSavedRecheck => "Guardado. El complemento está desactivado hasta que lo compruebes y actives de nuevo.",
        TextKey::AddonCheckRequired => "Configuración modificada. Comprueba el complemento de nuevo antes de activarlo.",
        TextKey::AddonCheckPending => "Comprobando complemento…",
        TextKey::AddonWorkspaceIncludeSelected => "Incluir elementos seleccionados",
        TextKey::AddonWorkspaceExcludeSelected => "Excluir elementos seleccionados",
        TextKey::AddonWorkspaceInclusionHelp => "Guarda los cambios de selección para aplicarlos automáticamente.",
        TextKey::AddonWorkspacePublicationFailed => "Error de publicación",
        TextKey::AddonWorkspacePublicationRestoredHelp => "Se ha restaurado la versión anterior. Los cambios guardados se conservan y se reintentan automáticamente. Actividad muestra los errores técnicos.",

        TextKey::AddonWorkspaceParentMetadataPreserved => "El procesamiento se detuvo para conservar los metadatos NFO principales modificados o no válidos. Corrige el archivo antes de reintentar.",

        TextKey::AddonWorkspaceImporting => "Importando lista…",
        TextKey::AddonWorkspaceImportingHelp => "La lista se abrirá automáticamente al terminar la búsqueda. Sin JavaScript, usa Actualizar.",
        TextKey::AddonWorkspaceImportSteps => "Importa la lista. Los metadatos y los medios necesarios se procesan y publican automáticamente.",
        TextKey::AddonWorkspaceChooseProvider => "Elige un complemento abajo si no se detecta ninguno para esta URL.",
        TextKey::AddonWorkspaceExcluded => "Excluido de la publicación",
        TextKey::AddonWorkspaceSort => "Ordenación",
        TextKey::AddonWorkspaceAscending => "Ascendente",
        TextKey::AddonWorkspaceDescending => "Descendente",
        TextKey::AddonWorkspaceItemDate => "Fecha",
        TextKey::AddonWorkspaceSelectVisible => "Seleccionar elementos visibles",
        TextKey::AddonWorkspaceDeselectVisible => "Deseleccionar elementos visibles",
        TextKey::ItemFromList => "De la lista",
        TextKey::ItemUseListSetting => "Usar ajuste de la lista",
        TextKey::ItemOverride => "Valor del elemento",
        TextKey::ItemPackageDefault => "Valor del paquete; aún sin activar",
        TextKey::ItemPreviewOptions => "Vista previa de cambios de opciones",
        TextKey::ItemAccessActive => "Ya hay una comprobación de acceso en curso.",
        TextKey::OpenItemInNewTab => "Abrir en una pestaña nueva",
        TextKey::BulkItemsToChange => "Elementos que cambiar",
        TextKey::BulkScopeHelp => "La numeración, la detección de temporadas y los cambios de tipo de medio usan estos elementos. El filtro de duración se aplica a la numeración y a la detección de temporadas.",
        TextKey::BulkDetectSeasons => "Detectar temporadas",
        TextKey::BulkFirstSeason => "Primera temporada",
        TextKey::BulkReviewChanges => "Revisar cambios",
        TextKey::BulkPreviewSaves => "Aplicar guarda estos valores; los cambios guardados se publican automáticamente.",
        TextKey::BulkPreviewNothing => "Esta propuesta no cambia nada.",
        TextKey::BulkApplyNumbering => "Aplicar numeración",
        TextKey::BulkApplyChanges => "Aplicar cambios",
        TextKey::BulkCancelPreview => "Cancelar vista previa",
        TextKey::ActiveFilter => "Filtro activo",
        TextKey::AddonWorkspaceLengthFilter => "Filtrar por duración",
        TextKey::AddonWorkspaceMinimumLength => "Duración mínima",
        TextKey::AddonWorkspaceMaximumLength => "Duración máxima",
        TextKey::AddonWorkspaceUnknownLength => "Incluir duraciones desconocidas",
        TextKey::AddonWorkspaceLengthHelp => "Minutos:segundos. Deja el campo vacío para no limitar.",
        TextKey::AddonWorkspaceReviewLatest => "Revisar la última versión guardada",
        TextKey::AddonWorkspaceReviewRetained => "Se conservan los datos introducidos. Compárelos con los últimos valores guardados antes de guardar. Revise las demás tareas abiertas por separado.",
        TextKey::AddonWorkspaceStreamHelp => "Reproducir directamente desde la fuente.",
        TextKey::AddonWorkspaceDownloadHelp => "Preparar cada vídeo antes de reproducirlo.",
        TextKey::AddonWorkspaceNoOptions => "Este complemento no ofrece ajustes de acceso ni de segmentos.",
        TextKey::AddonWorkspaceNewHelp => "Descargar los vídeos recién importados; transmitir los existentes.",
        TextKey::AddonWorkspaceSizeLimit => "Este formulario es demasiado grande. Vuelve a los datos introducidos y guarda una tarea más pequeña.",
        TextKey::AddonWorkspaceItems => "Elementos",
        TextKey::AddonWorkspaceSettings => "Ajustes de la lista",
        TextKey::AddonWorkspacePlayback => "Reproducción y acceso",
        TextKey::AddonWorkspaceActivity => "Actividad y recuperación",
        TextKey::AddonWorkspaceSections => "Secciones de la lista",
        TextKey::AddonWorkspaceSaveSettings => "Guardar ajustes",
        TextKey::AddonWorkspaceSaveItem => "Guardar elemento",
        TextKey::AddonWorkspaceSaveNumbering => "Guardar numeración",
        TextKey::AddonWorkspacePublish => "Publicar cambios guardados",
        TextKey::AddonWorkspacePublished => "La lista publicada está actualizada",
        TextKey::AddonWorkspacePending => "Los cambios guardados se aplican automáticamente",
        TextKey::AddonWorkspaceListBlockers => "Problemas de la lista",
        TextKey::AddonWorkspaceBlockedItems => "Elementos bloqueados",
        TextKey::AddonWorkspaceRecheckDraft => "El borrador guardado ha cambiado desde la publicación. La preparación vuelve a comprobar esta versión y puede reutilizar los archivos que sigan coincidiendo.",
        TextKey::AddonWorkspacePreparationRequired => "Los medios necesarios se preparan automáticamente",
        TextKey::AddonWorkspacePreparing => "Preparando medios para la publicación",
        TextKey::AddonWorkspaceAddIncomplete => "La lista se ha añadido, pero algunos ajustes no se han guardado. Abre Ajustes de la lista, revísalos y guarda de nuevo.",
        TextKey::AddonWorkspacePreparationFailed => "Ha fallado la preparación de medios",
        TextKey::RetryPreparation => "Reintentar preparación",
        TextKey::PreparationFailedItems => "Tareas de preparación",
        TextKey::PreparationFailureFailed => "El complemento no ha podido preparar los medios. Reintenta la preparación y revisa el complemento si sigue fallando.",
        TextKey::PreparationFailureInputChanged => "La solicitud de preparación ya no coincidía con la lista guardada ni con el complemento instalado. Reintenta la preparación.",
        TextKey::PreparationFailureInvalidRequest => "Las opciones guardadas no coinciden con el complemento instalado. Revisa Reproducción y acceso, guarda y reintenta la preparación.",
        TextKey::PreparationFailureCancelled => "Se ha cancelado la preparación. Reintenta la preparación para empezar de nuevo.",
        TextKey::PreparationFailureAttemptsExhausted => "La preparación se ha detenido tras varios intentos fallidos. Reintenta la preparación y revisa el complemento si sigue fallando.",
        TextKey::PreparationFailureStorageFull => "No había suficiente espacio de almacenamiento para preparar los medios. Libera espacio y reintenta la preparación.",
        TextKey::PreparationFailureUnsupported => "El complemento no puede preparar estos medios.",
        TextKey::PreviousSavedRevision => "Revisión guardada anterior",
        TextKey::AddonWorkspacePreparationActivity => "Preparación de medios",
        TextKey::AddonWorkspaceBulk => "Editar varios elementos",
        TextKey::AddonWorkspaceSelection => "Seleccionados para editar",
        TextKey::AddonWorkspaceOffPage => "En otras páginas",
        TextKey::AddonWorkspaceDiscard => "Descartar cambios",
        TextKey::AddonWorkspaceSelected => "Elementos seleccionados",
        TextKey::AddonWorkspaceMatching => "Todos los elementos coincidentes",
        TextKey::AddonWorkspacePage => "Página actual",
        TextKey::AddonWorkspaceAccess => "Acceso y segmentos",
        TextKey::AddonWorkspaceSaveConflict => "Los ajustes guardados han cambiado. Revise la versión actual antes de guardar.",
        TextKey::AddonWorkspaceSaveInvalid => "No se pudieron validar estos ajustes. Revise los datos e inténtelo de nuevo.",
        TextKey::AddonWorkspaceSaveStorage => "No se pudieron guardar los ajustes. Se conservan los datos; vuelva a guardar.",
        TextKey::AddonWorkspaceLoadIncomplete => "No se pudo cargar parte de la información del editor de forma coherente. Se conservan los datos. Revise la versión actual para reintentar.",
        TextKey::TechnicalDetails => "Detalles técnicos",
        TextKey::AddonPermissionNetworkHelp => "Conectarse a los hosts de red indicados",
        TextKey::AddonPermissionMediaHelp => "Leer los medios disponibles para ErsatzRS",
        TextKey::AddonPermissionFfmpegHelp => "Ejecutar la versión administrada de FFmpeg",
        TextKey::AddonPermissionCommandHelp => "Ejecutar los comandos externos indicados",
        TextKey::PreparationTasks => "Tareas de preparación",
        TextKey::PreparationAffectedItems => "Elementos afectados",
        TextKey::PreparationIntervals => "Tareas de intervalos / SponsorBlock",
        TextKey::PreparationDownloads => "Tareas de descarga",
        TextKey::PreparationSubtitles => "Tareas de subtítulos",
        TextKey::PreparationQueued => "En cola",
        TextKey::PreparationRunning => "En ejecución",
        TextKey::PreparationWaiting => "En espera",
        TextKey::PreparationNotQueued => "Sin programar",
        TextKey::LastActivity => "Última actividad",
        TextKey::AddonAccessUnknownFailure => "Se desconoce la causa de este error de acceso. Revise los ajustes de acceso guardados, pruebe la fuente en el navegador y repita la comprobación.",
        TextKey::AddonWorkspaceRetained => "No se pudieron guardar los cambios. Se han conservado los datos; revisa los errores o vuelve a cargar la revisión actual.",
        TextKey::AddonWorkspaceNavigation => "La navegación conserva los cambios sin guardar. Los cambios guardados se aplican automáticamente.",
        TextKey::AddonWorkspaceSeasonOnly => "Cambiar solo la temporada",
        TextKey::AddonWorkspaceSeasonPerYear => "Nueva temporada por año natural",
        TextKey::AddonWorkspaceYearDatesIncomplete => "Faltan fechas de subida. Espera a que lleguen los detalles o completa las fechas antes de agrupar las temporadas por año.",
        TextKey::AddonWorkspacePageSize => "Elementos por página",

        TextKey::AddonAccessTest => "Probar acceso",
        TextKey::AddonAccessHelp => {
            "Comprueba este elemento con las opciones guardadas del borrador. Se excluyen los cambios sin guardar; la reproducción publicada no cambia."
        }
        TextKey::AddonAccessSaveFirst => {
            "Guarda primero una opción para activar los ajustes del borrador antes de probar el acceso."
        }
        TextKey::AddonAccessError => {
            "No se pudo cargar o modificar la comprobación de acceso. Actualiza el elemento e inténtalo de nuevo."
        }
        TextKey::AddonAccessNotChecked => "Sin comprobar",
        TextKey::AddonAccessQueued => "Comprobación de acceso en cola",
        TextKey::AddonAccessRunning => "Comprobando acceso",
        TextKey::AddonAccessWaiting => "Esperando para volver a comprobar el acceso",
        TextKey::AddonAccessCancelled => "Comprobación de acceso cancelada",
        TextKey::AddonAccessStale => "Resultado de acceso caducado o ajustes modificados",
        TextKey::AddonAccessAccessible => "Accesible",
        TextKey::AddonAccessProfileUnavailable => "El perfil de navegador seleccionado no está disponible para el servidor. Revisa el perfil guardado y vuelve a comprobar el acceso.",
        TextKey::AddonAccessProfileLocked => "El perfil del navegador está bloqueado. Cierra el navegador que usa ese perfil y vuelve a comprobar el acceso.",
        TextKey::AddonAccessDecryptionFailed => "El servidor no pudo descifrar las credenciales del navegador. Revisa el perfil y la cuenta que ejecuta el servidor e inténtalo de nuevo.",
        TextKey::AddonDerivedMetadataLimited => "Los metadatos de la serie alcanzaron el límite de tamaño. Los de los episodios siguen completos.",
        TextKey::AddonOptionSchemaChanged => "Las opciones del complemento han cambiado. Revisa y vuelve a publicar la lista o restaura una versión compatible del complemento.",
        TextKey::AddonLocalPlaybackAvailable => "Copia local reproducible",
        TextKey::AddonAccessRestricted => "El proveedor restringió el acceso. Abre la fuente en el navegador para revisar las restricciones de cuenta o región y vuelve a comprobar el acceso.",
        TextKey::AddonAccessNextAttempt => "Próximo intento:",
        TextKey::AddonAccessExpires => "El resultado caduca:",
        TextKey::AddonAccessRefresh => "Actualizar estado",
        TextKey::AddonOptionsCurrentFilter => "Filtro actual",
        TextKey::AddonOptions => "Opciones del proveedor",
        TextKey::AddonOptionsDraftHelp => "Las opciones guardadas se aplican automáticamente. La reproducción actual sigue disponible durante el procesamiento.",
        TextKey::AddonOptionsProvisional => {
            "Estos valores predeterminados del paquete son provisionales. Guardar una opción los activa para este borrador."
        }
        TextKey::AddonOptionsListDefault => "Valor predeterminado de la lista",
        TextKey::AddonOptionsInherited => "Heredado",
        TextKey::AddonOptionsOverride => "Personalizado",
        TextKey::AddonOptionsFiniteOnly => {
            "No disponible para elementos en directo o de duración desconocida: esta opción requiere contenido de duración finita. La reproducción directa sigue disponible."
        }
        TextKey::AddonOptionsResetPackage => "Restablecer valor del paquete",
        TextKey::AddonOptionsResetList => "Restablecer valor de la lista",
        TextKey::AddonOptionsMixed => "Valores diferentes — elige un valor",
        TextKey::AddonOptionsPreviewHelp => {
            "Revisa estos elementos concretos antes de aplicar. Un cambio intermedio en el borrador o el esquema requiere una nueva vista previa."
        }
        TextKey::AddonOptionsBefore => "Antes",
        TextKey::AddonOptionsAfter => "Después",
        TextKey::AddonOptionsConflict => {
            "No se pudieron guardar o cargar las opciones. El borrador, la selección o el esquema del paquete pueden haber cambiado. Recarga el editor e inténtalo de nuevo."
        }
        TextKey::AddonOptionsNone => "Este paquete no define opciones.",
        TextKey::JukeboxPrepareCollection => "Preparar como colección de la gramola",
        TextKey::JukeboxCollections => "Colecciones de la gramola",
        TextKey::JukeboxChannel => "Gramola del canal",
        TextKey::JukeboxPublish => "Publicar códigos de videoclips",
        TextKey::JukeboxAutoApproval => "Aprobar automáticamente las peticiones del público",
        TextKey::JukeboxOpenViewer => "Abrir la gramola del público",
        TextKey::JukeboxRequests => "Peticiones del público",
        TextKey::JukeboxApprove => "Aprobar",
        TextKey::JukeboxReject => "Rechazar",
        TextKey::JukeboxPending => "Pendiente de revisión",
        TextKey::JukeboxAccepted => "Aprobada",
        TextKey::JukeboxRejected => "Rechazada",
        TextKey::JukeboxQueued => "En cola",
        TextKey::JukeboxPlayed => "Emitida",
        TextKey::JukeboxCancelled => "Cancelada",
        TextKey::JukeboxPublishHint => "Publica una colección de videoclips para asignar códigos de petición estables. Actualízala si cambia su contenido.",
        TextKey::JukeboxNoAddon => "Activa un complemento de gramola para el público en los ajustes.",
        TextKey::JukeboxCodes => "Códigos de videoclips",
        TextKey::JukeboxAttach => "Vincular al canal",
        TextKey::JukeboxEnableHint => "Selecciona la colección de gramola predeterminada del canal. Durante la emisión de un bloque, el público utiliza los códigos de la colección de gramola programada.",
        TextKey::JukeboxNoEligible => "La colección no contiene videoclips compatibles.",
        TextKey::JukeboxFull => "Una colección de gramola admite hasta 999 videoclips. Divide la colección antes de publicarla.",
        TextKey::JukeboxStale => "Esta petición ha cambiado. Comprueba su estado actual.",
        TextKey::JukeboxUnavailable => "Revisa la colección, el complemento de gramola activo y los ajustes de emisión del canal.",
        TextKey::JukeboxWorker => "Selecciona un motor Next que informe de la reproducción de la gramola.",
        TextKey::JukeboxEncoding => "Selecciona un perfil de codificación de vídeo que pueda mostrar la banda de la gramola.",
        TextKey::JukeboxIslands => "Intervalos de códigos reservados",
        TextKey::JukeboxIslandHint => "Reserva un intervalo para excluirlo de los nuevos códigos automáticos. Si lo eliminas, se conservan los códigos existentes.",
        TextKey::JukeboxFirst => "Primer código",
        TextKey::JukeboxLast => "Último código",
        TextKey::JukeboxDeskClips => "Clips y códigos",
        TextKey::JukeboxDeskContent => "Contenido y publicación",
        TextKey::JukeboxDeskIntervals => "Intervalos de repetición",
        TextKey::JukeboxDeskFind => "Buscar código, artista o título",
        TextKey::JukeboxDeskOwn => "Intervalo propio",
        TextKey::JukeboxDeskRanges => "Rangos de códigos",
        TextKey::JukeboxDeskHint => "Toca las filas y arrastra el control.",
        TextKey::JukeboxDeskSelected => "Selección",
        TextKey::JukeboxDeskOtherPage => "En otras páginas",
        TextKey::JukeboxDeskMove => "Mover a…",
        TextKey::JukeboxDeskInsert => "Insertar",
        TextKey::JukeboxDeskExchange => "Intercambiar",
        TextKey::JukeboxDeskShift => "Otros clips desplazados",
        TextKey::JukeboxDeskChanges => "Códigos modificados",
        TextKey::JukeboxDeskSave => "Guardar códigos",
        TextKey::JukeboxDeskPage => "Alternar selección de página",
        TextKey::JukeboxDeskPaste => "Pegar códigos",
        TextKey::JukeboxDeskNextFree => "Siguiente código libre",
        TextKey::JukeboxDeskPrevFree => "Código libre anterior",
        TextKey::JukeboxDeskCode => "Código de clip",
        TextKey::JukeboxDeskReady => "Pendiente de publicación",
        TextKey::JukeboxDeskWithdraw => "Se elimina al publicar",
        TextKey::JukeboxDeskDraftHint => "Guarda o cancela primero los cambios de códigos.",
        TextKey::JukeboxDeskExchangeHint => "Solo cambian los códigos de la selección y del destino.",
        TextKey::JukeboxDeskFree => "Libre",
        TextKey::JukeboxDeskSource => "Colección de origen",
        TextKey::JukeboxRearrange => "Reordenar códigos asignados",
        TextKey::JukeboxRearrangeHelp => "Pega dos columnas, código actual y nuevo, separadas por un espacio o tabulador. Usa cada código una vez por columna. El cambio afecta a todos los canales que usan esta edición.",
        TextKey::JukeboxRearrangeInvalid => "No se cambiaron los códigos. Ambas columnas deben contener los mismos códigos asignados sin duplicados.",
        TextKey::JukeboxSwap => "Intercambiar con el clip que usa este código",
        TextKey::JukeboxStart => "Código inicial",
        TextKey::JukeboxAssign => "Asignar códigos",
        TextKey::JukeboxBulk => "Selecciona los clips en el orden mostrado. Los códigos consecutivos empiezan en el número indicado.",
        TextKey::JukeboxOccupied => "Un código de destino está ocupado. Elige otro número o incluye ese clip.",
        TextKey::JukeboxCooldowns => "Intervalo de repetición",
        TextKey::JukeboxVideoMinutes => "Mismo vídeo (minutos)",
        TextKey::JukeboxArtistMinutes => "Mismo artista (minutos)",
        TextKey::JukeboxCooldownHint => "El intervalo se aplica a la rotación habitual y a las solicitudes. Deja el campo en blanco para heredar el ajuste. Introduce 0 para desactivar ese intervalo.",
        TextKey::JukeboxCooldownEffective => "En uso: {minutes} min ({source})",
        TextKey::JukeboxRequestGraphic => "Aviso de petición",
        TextKey::JukeboxShowRequestQr => "Mostrar código QR para peticiones",
        TextKey::JukeboxPageDefaultTitle => "Máquina de discos de vídeos",
        TextKey::JukeboxPageDefaultPrompt => "Escribe un código de tres cifras para pedir un vídeo.",
        TextKey::JukeboxPageCodeLabel => "¿Qué código ves en la tele?",
        TextKey::JukeboxPageCodeHint => "Tres cifras, del 001 al 999.",
        TextKey::JukeboxPageContinue => "Continuar",
        TextKey::JukeboxPageConfirmHeading => "¿Es correcto?",
        TextKey::JukeboxPageConfirmRequest => "Sí, pedirlo",
        TextKey::JukeboxPageOtherCode => "Otro código",
        TextKey::JukeboxPageAvailableVideos => "Vídeos disponibles",
        TextKey::JukeboxPageUnknownCode => "El código {code} no está en la lista. Revisa el código en la tele.",
        TextKey::JukeboxPageInvalidCode => "Escribe tres cifras, por ejemplo 005.",
        TextKey::JukeboxPageRateLimited => "Has enviado muchas peticiones. Vuelve a intentarlo dentro de un minuto.",
        TextKey::JukeboxPageChanged => "La lista de códigos acaba de cambiar. Revisa el código y vuelve a intentarlo.",
        TextKey::JukeboxPageCookies => "Esta página usa una cookie para seguir tus peticiones. Permite las cookies y vuelve a intentarlo.",
        TextKey::JukeboxPageClosed => "Ahora mismo no puedes pedir vídeos. Vuelve más tarde.",
        TextKey::JukeboxPageYourRequest => "Tu petición",
        TextKey::JukeboxPageStepReceived => "Recibida",
        TextKey::JukeboxPageStepApproved => "Aprobada",
        TextKey::JukeboxPageStepQueued => "En la cola",
        TextKey::JukeboxPageStepOnTv => "En la tele",
        TextKey::JukeboxPageStepStopped => "No se reproducirá",
        TextKey::JukeboxPageAroundTime => "En la tele hacia las {time}",
        TextKey::JukeboxPageWaitingApproval => "Esperando aprobación",
        TextKey::JukeboxPageWaitingSlot => "Esperando un hueco libre",
        TextKey::JukeboxPageDelayed => "Retrasada. El canal lo volverá a intentar solo.",
        TextKey::JukeboxPageCooling => "Este vídeo o artista se ha emitido hace poco. Espera restante: {minutes} min.",
        TextKey::JukeboxPagePlayingNow => "Sonando ahora",
        TextKey::JukeboxPagePlayedAt => "Se reprodujo a las {time}",
        TextKey::JukeboxPageAlreadyQueued => "Este vídeo ya está esperando para reproducirse.",
        TextKey::JukeboxPageNotApproved => "Esta petición no se ha aprobado. Puedes elegir otro vídeo.",
        TextKey::JukeboxPageCancelled => "Esta petición se ha cancelado.",
        TextKey::JukeboxPageExpired => "No ha habido sitio para esta petición. Vuelve a intentarlo más tarde.",
        TextKey::JukeboxPageFailed => "La reproducción ha fallado.",
        TextKey::JukeboxScheduleFailed => "El canal no ha podido programar tu solicitud. Inténtalo más tarde.",
        TextKey::JukeboxUnconfirmed => "El canal no ha podido confirmar la emisión.",
        TextKey::JukeboxEmptyQueue => "La cola está vacía.",
        TextKey::JukeboxRecentFinished => "Solicitudes finalizadas en las últimas 12 horas",
        TextKey::JukeboxPageAutoRefresh => "Esta página se actualiza sola.",
        TextKey::JukeboxPageUpdateNow => "Actualizar ahora",
        TextKey::JukeboxPageRequestAnother => "Pedir otro vídeo",
        TextKey::JukeboxPageYourRequests => "Tus peticiones",
        TextKey::JukeboxPageCodeNumber => "Código {code}",
        TextKey::JukeboxRequestPageTheme => "Tema de la página de peticiones",
        TextKey::JukeboxRequestPageThemeDefault => "Predeterminado de ErsatzRS",
        TextKey::JukeboxBuiltinDefault => "Valor predeterminado del sistema",
        TextKey::JukeboxCooldownInvalid => "Introduce un número entero de minutos entre 0 y {max}.",
        TextKey::JukeboxRange => "Los números deben estar entre 001 y 999 y dentro de un único intervalo. Comprueba si hay solapamientos.",
        TextKey::JukeboxInvalid => "Comprueba la selección, el código y el nombre del intervalo.",
        TextKey::JukeboxChanged => "Esta edición ha cambiado. Revisa los códigos actuales antes de volver a intentarlo.",
        TextKey::JukeboxSelectAll => "Seleccionar todos los clips",
        TextKey::Addon => "Complemento",
        TextKey::PrimaryFeature => "Película principal",
        TextKey::MovieExtra => "Extra de película",
        TextKey::NeedReview => "Avisos",

        TextKey::ReviewRecommended => "Revisión recomendada",
        TextKey::PublicationReadiness => "Preparación para publicar",
        TextKey::PublicationBlockers => "Bloqueos",
        TextKey::PublicationActivity => "Actividad",
        TextKey::PublicationJobs => "tareas de publicación",
        TextKey::PublicationEvents => "eventos",
        TextKey::NoPublicationActivity => "Aún no se ha registrado actividad de publicación.",
        TextKey::CopyRedactedDiagnostics => "Copiar diagnóstico censurado",
        TextKey::DownloadRedactedDiagnostics => "Descargar diagnóstico censurado",
        TextKey::RedactedDiagnosticsCopied => "Diagnóstico censurado copiado.",
        TextKey::PublicationGeneration => "Generación",
        TextKey::CorrelationId => "ID de correlación",
        TextKey::TargetPublishedRevision => "Revisión publicada de destino",
        TextKey::RelatedOperation => "Operación relacionada",
        TextKey::FilesystemTransition => "Transición del sistema de archivos",
        TextKey::RetryClass => "Clase de reintento",
        TextKey::RecoveryAction => "Acción de recuperación",
        TextKey::OperatingSystemErrorCode => "Código de error del sistema operativo",
        TextKey::PublicationOutcome => "Resultado",
        TextKey::PublicationExpired => "Caducada",
        TextKey::EventExistingJobAdopted => "Publicación existente adoptada",
        TextKey::EventEnqueued => "Publicación puesta en cola",
        TextKey::EventLeaseWaitStarted => "Esperando acceso a la biblioteca",
        TextKey::EventLeaseAcquired => "Acceso a la biblioteca obtenido",
        TextKey::EventLeaseReclaimed => {
            "Publicación reanudada tras una interrupción o concesión caducada"
        }
        TextKey::EventPhaseAdvanced => "Fase de publicación avanzada",
        TextKey::EventChildScanStarted => "Análisis de verificación iniciado",
        TextKey::EventChildScanCompleted => "Análisis de verificación completado",
        TextKey::EventChildScanFailed => "El análisis de verificación ha fallado",
        TextKey::EventOriginalFailure => "Fallo original de publicación",
        TextKey::EventRecoveryFailure => "Fallo de recuperación",
        TextKey::EventRetryScheduled => "Reintento de recuperación programado",
        TextKey::EventRecoveryRequested => "Recuperación solicitada",
        TextKey::EventCompleted => "Publicación completada",
        TextKey::EventHistoryTruncated => "La actividad anterior se ha truncado",
        TextKey::TriggerAutomaticRefresh => "Actualización programada",
        TextKey::TriggerOperator => "Solicitada por un operador",
        TextKey::TriggerRestoreRevision => "Solicitada al restaurar una revisión",
        TextKey::TestSource => "Probar fuente",
        TextKey::TestSourceHelp => "Comprueba la fuente guardada sin importar ni cambiar la lista.",
        TextKey::SourceTestQueued => "Prueba de fuente en cola",
        TextKey::SourceTestRunning => "Prueba de fuente en curso…",
        TextKey::SourceTestStale => {
            "La prueba está obsoleta porque sus entradas guardadas ya no coinciden con la lista, el paquete de complemento o los valores predeterminados actuales."
        }
        TextKey::SourceAvailable => "La fuente está disponible",
        TextKey::SourceUnsupported => "La fuente no es compatible",
        TextKey::SourceTestFailed => "Falló la prueba de fuente",
        TextKey::SourceRevision => "Revisión de la fuente",
        TextKey::LastSuccessfulPlayoutBuild => "Última generación correcta",
        TextKey::PlayoutRefreshPending => "Actualización pendiente",
        TextKey::PlayoutRefreshFailed => "La actualización ha fallado; se conserva la programación publicada.",
        TextKey::PlayoutSourceCheckPending => "Comprobando cambios en las fuentes",
        TextKey::PlayoutSourceCheckFailed => "La comparación de fuentes ha fallado; hay un reintento pendiente.",
        TextKey::FirstPageComplete => "Primera página completa",
        TextKey::ProviderIdentity => "Identidad del proveedor",
        TextKey::ReturnedFirstPageItems => "Elementos devueltos en la primera página",
        TextKey::ProviderTotalItemCount => "Total de elementos indicado por el proveedor",
        TextKey::DraftChanges => "Cambios del borrador guardado",
        TextKey::ExactDraftDiffHelp => {
            "Diferencias exactas entre el borrador guardado y la revisión publicada actual."
        }
        TextKey::DraftDiffUnavailable => {
            "La comparación exacta estará disponible tras publicar una revisión completa."
        }
        TextKey::MetadataChanges => "Cambios de metadatos",
        TextKey::ExcludedItems => "Elementos excluidos",
        TextKey::Conflicts => "Conflictos",
        TextKey::PendingRemovals => "Eliminaciones pendientes",
        TextKey::PendingRemovalHelp => {
            "No apareció una vez en una conciliación completa. Confirma la eliminación ahora o espera una segunda observación completa al menos 24 horas después."
        }
        TextKey::Reappearances => "Reapariciones",
        TextKey::RemovalCandidates => "Candidatos a eliminar",
        TextKey::ConfirmRemoval => "Confirmar eliminación",
        TextKey::RemovalConfirmed => "Eliminación confirmada.",
        TextKey::RemovalConfirmationFailed => "No se pudo confirmar la eliminación.",
        TextKey::RevisionHistory => "Historial de revisiones",
        TextKey::RevisionHistoryHelp => {
            "Restaurar sustituye el borrador actual y publica la instantánea elegida como una nueva revisión."
        }
        TextKey::NoRevisionHistory => "Aún no se conservan revisiones publicadas.",
        TextKey::Revision => "Revisión",
        TextKey::CompareRevisions => "Comparar revisiones",
        TextKey::RestoreRevision => "Restaurar revisión",
        TextKey::RestoreRevisionWarning => {
            "Esto sustituye el borrador actual y publica la revisión"
        }
        TextKey::RestoreRevisionQueued => "Restauración de revisión en cola",
        TextKey::RestoreRevisionFailed => "No se pudo restaurar la revisión.",
        TextKey::PublishedItems => "Elementos publicados",
        TextKey::GeneratedPlaylists => "Listas de reproducción generadas",
        TextKey::ActiveOrFuturePlayouts => "Emisiones activas o futuras",
        TextKey::EffectiveOptions => "Opciones efectivas",
        TextKey::Files => "Archivos",
        TextKey::Artifacts => "Artefactos",
        TextKey::Added => "Añadido",
        TextKey::Removed => "Eliminado",
        TextKey::Changed => "Cambiado",
        TextKey::FilesystemPreviousBackedUp => "Revisión anterior respaldada",
        TextKey::FilesystemCandidateCommitted => "Revisión candidata confirmada",
        TextKey::FilesystemPreviousRestored => "Revisión anterior restaurada",
        TextKey::FilesystemProjectionRestored => "Proyección de base de datos restaurada",
        TextKey::FilesystemRevisionVerified => "Revisión verificada",
        TextKey::FilesystemCleanupCompleted => "Limpieza de publicación completada",
        TextKey::RetryTransientRecovery => "Recuperación transitoria",
        TextKey::ErrorFilesystemIo => "E/S del sistema de archivos",
        TextKey::ErrorPermissionDenied => "Permiso denegado",
        TextKey::ErrorSharingViolation => "Infracción de uso compartido de archivos",
        TextKey::ErrorUnsafeFilesystemState => "Estado inseguro del sistema de archivos",
        TextKey::ErrorInvalidPublicationMarker => "Marcador de publicación no válido",
        TextKey::ErrorPublicationIntegrity => "Comprobación de integridad de publicación",
        TextKey::OutcomePublished => "Publicada",
        TextKey::OutcomeRestoredAfterFailure => "Revisión anterior restaurada tras el fallo",
        TextKey::ReviewRecommendations => "Recomendaciones de revisión",
        TextKey::OptionalDetails => "Detalles opcionales",
        TextKey::DraftSaved => "Borrador guardado",
        TextKey::SavedRevision => "Revisión guardada",
        TextKey::PublishList => "Publicar lista",
        TextKey::PreparePublication => "Preparar publicación",
        TextKey::ProcessedMediaRequired => "Tareas de preparación",
        TextKey::ProcessedMediaQueued => "Preparación de medios en cola",
        TextKey::PreparingProcessedMedia => "Preparando archivos multimedia",
        TextKey::PreparingPublication => "Preparando publicación",
        TextKey::Publishing => "Publicando…",
        TextKey::PublicationQueued => "Publicación en cola",
        TextKey::RestoringPublication => "Restaurando la revisión anterior…",
        TextKey::Published => "Publicado",
        TextKey::PublishSavedRevisionHelp => {
            "Se publicará exactamente la revisión guardada. Guarda primero los cambios de la lista."
        }
        TextKey::ChangesSavedImmediately => {
            "Los cambios de elementos y en bloque se guardan al instante y se pueden deshacer."
        }
        TextKey::ReviewItem => "Revisar elemento",
        TextKey::ShowFullDescription => "Mostrar descripción completa",
        TextKey::ShowLess => "Mostrar menos",
        TextKey::ImportAList => "Importar una lista",
        TextKey::ImportOverview => "Importar resumen",
        TextKey::AddonContextSelected => "Complemento seleccionado",
        TextKey::CompletedIn => "Completado en",
        TextKey::NoPublicationBlockers => "No hay bloqueos de publicación.",
        TextKey::BlockerOverviewIncomplete => "Debe verificarse el resumen completo.",
        TextKey::BlockerPublicationInProgress => "La publicación ya está en curso.",
        TextKey::BlockerRecoveryRequired => "Una publicación anterior aún requiere recuperación.",
        TextKey::BlockerCollectionTitleMissing => "La colección necesita un título.",
        TextKey::BlockerInvalidArtwork => {
            "Las imágenes deben usar una URL HTTPS válida y limitada."
        }
        TextKey::BlockerNoIncludedItems => "Incluye al menos un elemento.",
        TextKey::BlockerMoviePrimaryCount => {
            "La publicación de películas requiere exactamente una película principal."
        }
        TextKey::BlockerPlaybackDecisionRequired => "Elige reproducción finita o en directo.",
        TextKey::BlockerPlaybackDetailsUnavailable => {
            "Este complemento no ofrece los detalles de reproducción necesarios."
        }
        TextKey::BlockerPlaybackDetailsFailed => {
            "Los detalles del proveedor no contienen una duración positiva."
        }
        TextKey::BlockerUnavailableWithoutReplacement => {
            "El elemento no disponible necesita un reemplazo local válido."
        }
        TextKey::BlockerItemTitleMissing => "El elemento necesita un título.",
        TextKey::BlockerSeasonEpisodeMissing => "Introduce una temporada y un episodio válidos.",
        TextKey::BlockerArtistMissing => "Introduce al menos un artista.",
        TextKey::PublishUnsavedChanges => "Guarda los cambios antes de publicar esta revisión.",
        TextKey::PublicationBlocked => "La publicación está bloqueada.",
        TextKey::PublishBlocked => "Publicación bloqueada",
        TextKey::RetryRecovery => "Reintentar recuperación",
        TextKey::RestorePreviousRevision => "Restaurar revisión anterior",
        TextKey::PublicationPhase => "Fase de publicación",
        TextKey::PublicationAttempts => "Intentos",
        TextKey::LastProgress => "Último progreso",
        TextKey::FailureReason => "Motivo original",
        TextKey::RestrictedItemsExcluded => "Elementos restringidos excluidos de esta revisión",
        TextKey::RecoveryQueued => "Recuperación en cola",
        TextKey::RecoveryFailed => "No se pudo poner la recuperación en cola.",
        TextKey::PhaseAwaitingLease => "Esperando acceso a la biblioteca",
        TextKey::PhaseStaging => "Preparando revisión",
        TextKey::PhaseScanning => "Analizando la revisión preparada",
        TextKey::PhaseCommitting => "Confirmando revisión",
        TextKey::PhaseRestoringFiles => "Restaurando archivos",
        TextKey::PhaseRestoringProjection => "Restaurando la proyección de la base de datos",
        TextKey::PhaseReconciling => "Conciliando la revisión restaurada",
        TextKey::PhaseVerifying => "Verificando revisión",
        TextKey::PhaseCleaningUp => "Limpiando archivos de publicación",
        TextKey::PhaseComplete => "Completada",
        TextKey::InstallLeavesDisabled => {
            "Tras instalarlo, el complemento seguirá desactivado hasta que lo habilites."
        }
        TextKey::EnableActivatesPermissions => {
            "Al habilitarlo se activan los permisos declarados del complemento."
        }
        TextKey::FirstAired => "Primera emisión",
        TextKey::LoadItemDetailsAfterPublishing => "Cargar detalles automáticamente",
        TextKey::LoadItemDetailsHelp => {
            "Importa primero el resumen. Los detalles técnicos necesarios para reproducir se cargan antes de la primera publicación; los demás metadatos ampliados siguen a un ritmo controlado."
        }
        TextKey::OverviewOnlyManualDetailsHelp => {
            "Importa solo el resumen y solicita manualmente los detalles descriptivos. Los detalles técnicos necesarios para reproducir se preparan automáticamente antes de publicar."
        }
        TextKey::PlaybackDetailsQueued => "Detalles de reproducción en cola",
        TextKey::PublishAgainAfterDetails => "Los detalles completados se aplican automáticamente.",

        TextKey::FetchDetails => "Obtener detalles",
        TextKey::DetailsQueued => "Detalles en cola",
        TextKey::DetailsLoading => "Cargando detalles",
        TextKey::RetryDetails => "Reintentar detalles",
        TextKey::DetailsComplete => "Detalles completos",
        TextKey::DetailsSkipped => "Detalles omitidos",
        TextKey::FindingProgrammes => "Buscando programas",
        TextKey::CheckingOverview => "Comprobando el resumen",
        TextKey::ReadyToReview => "Procesamiento automático",

        TextKey::LoadingItemDetails => "Cargando detalles de elementos",
        TextKey::WaitingForProvider => "Esperando al proveedor",
        TextKey::OverviewOnly => "Solo resumen",
        TextKey::PauseImport => "Pausar importación",
        TextKey::ResumeImport => "Reanudar importación",
        TextKey::RetryImportNow => "Reintentar importación ahora",
        TextKey::EmptyImportNeedsRetry => "La importación vacía debe reintentarse",
        TextKey::EmptyImportRetryHelp => {
            "Esta importación completada no contiene elementos. Actualice el complemento y vuelva a intentarlo; se conservarán los ajustes y cambios de la lista."
        }
        TextKey::CancelImport => "Cancelar importación",
        TextKey::OtherPageItemsAffected => "Hay más elementos afectados en otras páginas",
        TextKey::ElapsedTime => "Tiempo transcurrido",
        TextKey::LastSuccessfulProgress => "Último avance correcto",
        TextKey::EstimatedRemainingTime => "Tiempo restante estimado",
        TextKey::PlaybackBehavior => "Comportamiento de reproducción",
        TextKey::UseProviderValue => "Usar valor del proveedor",
        TextKey::FiniteMedia => "Medio finito",
        TextKey::LiveSource => "Fuente en directo",
        TextKey::ProviderValueChanged => "Valor del proveedor modificado",
        TextKey::ApplyToSelected => "Aplicar a la selección",
        TextKey::ApplyToAllRemoteStreams => "Aplicar a todos los flujos remotos",
        TextKey::SelectItem => "Seleccionar elemento",
        TextKey::NumberEpisodes => "Numerar episodios",
        TextKey::NumberEpisodesHelp => {
            "Asigna una temporada y números de episodio consecutivos en el orden original del complemento. Se omiten los elementos excluidos y los fragmentos de capítulos."
        }
        TextKey::FirstEpisode => "Primer episodio",
        TextKey::NumberToAssign => "Cantidad a asignar",
        TextKey::AllRemaining => "Todos los restantes",
        TextKey::ReplaceExistingEpisodeNumbers => "Reemplazar números de episodio existentes",
        TextKey::AutoDetectSeasons => "Detectar temporadas por las fechas de emisión",
        TextKey::AutoDetectSeasonsHelp => {
            "Empieza una temporada nueva cuando el intervalo entre dos fechas de emisión conocidas alcanza el mínimo configurado. Los elementos sin fecha continúan en la temporada actual."
        }
        TextKey::MinimumSeasonGapDays => "Intervalo mínimo entre temporadas (días)",
        TextKey::NumberingStartsAt => "La numeración empieza en",
        TextKey::FirstIncludedItem => "Primer elemento incluido",
        TextKey::StartWithFirstItem => "Empezar por el primer elemento",
        TextKey::StartHere => "Empezar aquí",
        TextKey::SaveSeasonEpisode => "Guardar temporada y episodio",
        TextKey::BulkEdit => "Edición masiva",
        TextKey::Scope => "Ámbito",
        TextKey::AllItems => "Todos los elementos",
        TextKey::CurrentPage => "Página actual",
        TextKey::ItemsNeedingReview => "Elementos con avisos",

        TextKey::KeepCurrentValue => "Mantener el valor actual",
        TextKey::UndoLastChange => "Deshacer el último cambio",
        TextKey::Undo => "Deshacer",
        TextKey::ChangeUndone => "Cambio deshecho",
        TextKey::MetadataConflicts => "Conflictos de metadatos",
        TextKey::MetadataConflictsHelp => "El proveedor cambió campos personalizados. Tus valores guardados siguen en uso.",
TextKey::PreviousProviderValue => "Valor anterior del proveedor",
        TextKey::NewProviderValue => "Nuevo valor del proveedor",
        TextKey::OperatorValue => "Valor del operador",
        TextKey::Discovered => "Detectados",
        TextKey::Examined => "Examinados",
        TextKey::ArchivedSkipped => "Omitidos por estar archivados",
        TextKey::Emitted => "Emitidos",
        TextKey::EditMetadata => "Editar metadatos",
        TextKey::OneTagPerLine => "Una etiqueta por línea",
        TextKey::OriginalTitle => "Título original",
        TextKey::ReleaseDate => "Fecha de estreno",
        TextKey::Year => "Año",
        TextKey::SortTitle => "Título de ordenación",
        TextKey::MovieFilesAndExtras => "Archivos de película y extras",
        TextKey::MovieFilesAndExtrasHelp => {
            "Asigna exactamente una película principal. El orden de origen no decide el rol, por lo que un tráiler puede aparecer primero."
        }
        TextKey::EpisodesMetadataHelp => {
            "Revisa la identidad y numeración de episodios; el orden del proveedor no cambia."
        }
        TextKey::MusicVideosMetadataHelp => {
            "Artista, álbum y pista pertenecen a cada vídeo; las listas con varios artistas siguen siendo válidas."
        }
        TextKey::OtherVideosMetadataHelp => {
            "Usa este tipo para vídeos independientes y no para una película con extras."
        }
        TextKey::SongsMetadataHelp => {
            "Pista, disco, artista y álbum se editan por canción; el orden de la lista no sustituye el número de pista."
        }
        TextKey::ImagesMetadataHelp => {
            "El pie y el creador son editables; formato, dimensiones e identidad de origen siguen siendo datos objetivos."
        }
        TextKey::RemoteStreamsMetadataHelp => {
            "Edita aquí los metadatos de presentación; conectividad y protocolo siguen siendo datos de la fuente."
        }
        TextKey::CastAndCredits => "Reparto y créditos",
        TextKey::OneCreditPerLine => "Una persona por línea: nombre | rol",
        TextKey::Poster => "Póster",
        TextKey::Artwork => "Imágenes",
        TextKey::PublishMetadata => "Publicar",
        TextKey::IncludeItem => "Incluir",
        TextKey::IncludeInPublication => "Incluir en la publicación",
        TextKey::MetadataDraftNotice => "Los metadatos y cambios de selección guardados se aplican automáticamente.",
TextKey::ApplyToAllItemsPrompt => {
            "Cada elemento se reclasifica con el tipo de medio seleccionado y reemplaza los valores derivados por el complemento o definidos por ti."
        }
        TextKey::TelevisionEpisode => "Episodio de televisión",
        TextKey::CollectionTypeAuto => "Determinar a partir de los elementos",
        TextKey::CurrentLibraryType => "Tipo de biblioteca actual",
        TextKey::CollectionTypeChangeHelp => "Guarda para reorganizar automáticamente los elementos existentes. Se conservan el orden, la selección y los cambios de metadatos.",
TextKey::NonPlayableItems => "Elementos no reproducibles",
        TextKey::UnknownItems => "Elementos desconocidos",
        TextKey::PlayableItems => "Elementos reproducibles",
        TextKey::ApplyToAllItems => "Aplicar a todos los elementos",
        TextKey::ChangeAddon => "Cambiar complemento",
        TextKey::ChangeAddonHelp => {
            "Elige otro complemento para volver a importar la lista con él."
        }
        TextKey::ChangeAddonPrompt => {
            "La lista se vuelve a importar mediante el complemento seleccionado. Los metadatos de los elementos, los reemplazos y las correcciones de capítulos se derivan otra vez del nuevo proveedor."
        }
        TextKey::AddonAutoDetect => "Determinar a partir de la URL",
        TextKey::AddonAutoDetected => "Seleccionado automáticamente a partir de la URL.",
        TextKey::AddonMediaListNoAddonForUrl => {
            "Ningún complemento instalado procesa esta URL. Elige uno o define un procesador predeterminado de transmisiones remotas."
        }
        TextKey::DefaultRemoteStreamAddon => "Procesador predeterminado de transmisiones remotas",
        TextKey::DefaultRemoteStreamAddonHelp => {
            "Se usa para orígenes HTTP y HTTPS que ningún complemento instalado reclama. El complemento aún debe tener permiso para contactar al host."
        }
        TextKey::AddonDetailWait => "Ritmo de los detalles de elementos",
        TextKey::MinimumDetailWait => "Espera mínima para detalles",
        TextKey::MaximumDetailWait => "Espera máxima para detalles",
        TextKey::AddonDetailWaitHelp => {
            "Tras cada intento de cargar los detalles de un elemento, ErsatzRS espera un nuevo número aleatorio de segundos dentro de este intervalo global antes de que cualquier lista pueda volver a usar el mismo host del proveedor."
        }
        TextKey::AddonDetailWaitInvalid => {
            "Introduce segundos enteros positivos y asegúrate de que el mínimo no supere el máximo."
        }
        TextKey::Addons => "Complementos",
        TextKey::AddonOverview => "Resumen",
        TextKey::AddonUpdates => "Actualizaciones",
        TextKey::AddonSources => "Fuentes",
        TextKey::ManageAddonSources => "Gestionar fuentes",
        TextKey::AddonSetupRequired => "Requiere configuración",
        TextKey::ConfigureAddon => "Configurar",
        TextKey::ManageAddon => "Gestionar",
        TextKey::AllAddonSources => "Todas las fuentes",
        TextKey::AddonLocalFile => "Archivo local",
        TextKey::AddonDefaults => "Ajustes predeterminados",
        TextKey::AddonJustChanged => "Cambio reciente",
        TextKey::AddonUpdateAvailable => "Actualización disponible",
        TextKey::AddonMoreOptionsFor => "Más opciones para",
        TextKey::AddonUpdatesAvailable => "Actualizaciones disponibles",
        TextKey::AddonInstalled => "Instalado",
        TextKey::AddonInstallTitle => "Instalar complemento",
        TextKey::AddonUpdateTitle => "Actualizar complemento",
        TextKey::AddonEnableTitle => "Activar complemento",
        TextKey::AddonSetupTitle => "Configurar complemento",
        TextKey::AddonManageTitle => "Gestionar complemento",
        TextKey::AddonInstallComplete => "Instalación completada",
        TextKey::AddonLater => "Más tarde",
        TextKey::AddonUpdateHelp => "Tras una actualización, ErsatzRS solo reactiva un complemento que estaba activo si no requiere permisos nuevos y supera la comprobación.",
        TextKey::AddonEnableHelp => "ErsatzRS comprueba este complemento antes de activarlo.",
        TextKey::AddonSetupHelp => "Guarda los ajustes necesarios para continuar.",
        TextKey::AddonReviewAgain => "Actualizar y volver a revisar",
        TextKey::AddonNotFound => "No se encontró el complemento",
        TextKey::BackToAddons => "Volver a complementos",
        TextKey::AvailableVersion => "Versión disponible",
        TextKey::BrowseAddons => "Explorar complementos",
        TextKey::CheckForUpdates => "Buscar actualizaciones",
        TextKey::InstallFromFile => "Instalar desde archivo",
        TextKey::InstallRepositoryFromFile => "Instalar repositorio desde archivo",
        TextKey::License => "Licencia",
        TextKey::UnknownSources => "Orígenes desconocidos",
        TextKey::UnknownSourcesHelp => {
            "Permite complementos desde checkouts locales de Git y archivos ZIP. Los complementos se ejecutan con el acceso del usuario del servicio ErsatzRS."
        }
        TextKey::Verified => "Verificado",
        TextKey::Unverified => "Sin verificar",
        TextKey::Sideloaded => "Instalado localmente",
        TextKey::GitCheckout => "Checkout de Git",
        TextKey::FileZipLabel => "Archivo ZIP",
        TextKey::FileInstallHelp => "Elige un ZIP de complemento o de repositorio para revisar su contenido.",
        TextKey::FileReview => "Revisar archivo",
        TextKey::FileTrustDecision => "¿Permitir fuentes desconocidas en este servidor? Esto permite instalar desde archivos ZIP y repositorios Git locales. Habilítalo solo para fuentes de confianza.",
        TextKey::FileRepoReviewHelp => "Al añadir el repositorio podrás explorar sus ofertas y elegir qué complementos instalar.",
        TextKey::FileRepoImported => "Repositorio añadido. Explora sus ofertas para elegir un complemento.",
        TextKey::FilePackageInstalled => "Paquete instalado. Revisa los ajustes antes de activarlo.",
        TextKey::FileAdvancedGit => "Avanzado: repositorios Git locales",
        TextKey::FileGitHelp => "Clona repositorios en esta carpeta del servidor. Actualízalos con Git y vuelve a escanear la carpeta.",
        TextKey::FileCheckoutFolder => "Carpeta de copias de trabajo en el servidor",
        TextKey::FileRescan => "Volver a escanear la carpeta",
        TextKey::FileScanned => "Se ha vuelto a escanear la carpeta.",
        TextKey::FileRemoveSource => "Eliminar fuente",
        TextKey::FileRemoveHelp => "Se eliminarán la fuente y sus ofertas. Los complementos instalados, los ajustes y los datos guardados se conservarán.",
        TextKey::FileSourceRemoved => "Fuente eliminada. Se han conservado los complementos instalados y sus datos.",
        TextKey::FileInvalid => "Elige un ZIP válido de complemento o de repositorio con un único manifiesto en la raíz.",
        TextKey::FileMissing => "Elige primero un archivo ZIP.",
        TextKey::FileTooLarge => "El ZIP supera el límite de tamaño. Elige un paquete más pequeño.",
        TextKey::FileReviewExpired => "La revisión ha caducado. Vuelve a elegir el archivo.",
        TextKey::FileReviewConflict => "La fuente o el paquete ha cambiado. Revísalo antes de confirmar.",
        TextKey::FileUnavailable => "El servidor no pudo completar la acción. Revisa el registro del servidor y vuelve a intentarlo.",
        TextKey::FileReviewBusy => "Hay otra revisión de archivo en curso. Vuelve a intentarlo en breve.",
        TextKey::OfficialSource => "Repositorio oficial",
        TextKey::AdoptOfficialSource => "Usar el repositorio oficial",
        TextKey::OfficialSourceAdoptHelp => "Usa el catálogo incluido con ErsatzRS o la última copia descargada si es más reciente. Se conservarán los complementos instalados, los ajustes y los datos.",
        TextKey::OfficialLastDownloaded => "Último catálogo descargado",
        TextKey::OfficialSourceOwnedHelp => "Una fuente local ya usa este identificador de repositorio. Al cambiar, sus ofertas se sustituirán por las del catálogo oficial y se conservarán los archivos locales.",
        TextKey::OfficialSourceRemovalHelp => "¿Quitar el catálogo oficial de este perfil? Los complementos instalados, los ajustes y los datos seguirán disponibles.",
        TextKey::OfficialSourcePending => "No se ha podido inicializar el catálogo oficial. Comprueba que estén todos los archivos de la distribución y reinicia el servidor.",
        TextKey::OfficialSourceChanged => "La fuente ha cambiado. Revisa su estado actual y vuelve a intentarlo.",
        TextKey::OfficialSourceConflict => "El catálogo oficial entra en conflicto con el catálogo guardado o con las ofertas de la fuente actual. Revisa la fuente actual antes de cambiar.",
        TextKey::OfficialSourceFailed => "No se ha podido cambiar el repositorio. Consulta el registro del servidor y vuelve a intentarlo.",
        TextKey::OfficialCatalogBundled => "Incluido con ErsatzRS",
        TextKey::OfficialCatalogDownloaded => "Descargado",
        TextKey::OfficialAutoLabel => "Actualizar este repositorio automáticamente",
        TextKey::OfficialAutoHelp => "Las novedades aparecen automáticamente. Tú decides cuándo actualizar los complementos instalados.",
        TextKey::OfficialLastAttempt => "Último intento de comprobación",
        TextKey::OfficialLastSuccess => "Última comprobación correcta",
        TextKey::OfficialNextCheck => "Próxima comprobación prevista",
        TextKey::OfficialChecking => "Buscando actualizaciones…",
        TextKey::OfficialCheckQueued => "Hay una comprobación en cola.",
        TextKey::OfficialCheckRequested => "Se ha solicitado una comprobación de actualizaciones.",
        TextKey::OfficialCheckFailed => "La última comprobación ha fallado. El catálogo anterior sigue disponible.",
        TextKey::OfflineBundle => "Paquete sin conexión",
        TextKey::LegacyUnmanaged => "Catálogo anterior · sin administrar",
        TextKey::AdoptAddonSource => "Usar esta fuente",
        TextKey::LegacyAdoptionHelp => {
            "El complemento instalado se vinculará a la fuente seleccionada. Se conservarán la configuración y los datos."
        }
        TextKey::Enabled => "Activado",
        TextKey::Disabled => "Desactivado",
        TextKey::Source => "Fuente",
        TextKey::ViewSourceCode => "Ver el código fuente",
        TextKey::Version => "Versión",
        TextKey::NextVersion => "Versión del motor Next",
        TextKey::NoAddonsMatch => "Ningún complemento coincide con estos filtros.",
        TextKey::AddonsUpToDate => "Todo está actualizado.",
        TextKey::AddonRepositories => "Repositorios de complementos",
        TextKey::AvailableAddons => "Complementos disponibles",
        TextKey::InstalledAddons => "Complementos instalados",
        TextKey::AddRepository => "Añadir repositorio",
        TextKey::LastRefresh => "Último análisis",
        TextKey::NeverRefreshed => "Nunca",
        TextKey::ChooseFile => "Elegir archivo…",
        TextKey::NoFileSelected => "Ningún archivo seleccionado",
        TextKey::EditRepository => "Editar repositorio",
        TextKey::OfficialRepositoryProtected => "El repositorio oficial no se puede eliminar.",
        TextKey::UnknownSourcesRequired => "Habilita primero los orígenes desconocidos.",
        TextKey::NoRepositories => {
            "No se encontraron repositorios locales. Clona uno en la carpeta de checkout indicada arriba y actualiza."
        }
        TextKey::AddonPackage => "Paquete de complemento",
        TextKey::RepositoryPackage => "Paquete de repositorio",
        TextKey::NoSigningKeyPinned => "No hay ninguna clave de firma pública fijada.",
        TextKey::RepositoryUrl => "URL del repositorio",
        TextKey::PublicSigningKey => "Clave pública de firma",
        TextKey::DeploymentManagedRepositories => {
            "Los repositorios se administran mediante la configuración del despliegue."
        }
        TextKey::Refresh => "Actualizar",
        TextKey::Install => "Instalar",
        TextKey::UpdateAddon => "Actualizar",
        TextKey::Uninstall => "Desinstalar",
        TextKey::Configuration => "Configuración",
        TextKey::SecretReference => "Referencia de secreto",
        TextKey::EnvironmentVariable => "Variable de entorno",
        TextKey::SecretFile => "Archivo de secreto",
        TextKey::Incompatible => "Incompatible",
        TextKey::PackageUnavailable => "Paquete no disponible",
        TextKey::Official => "Oficial",
        TextKey::ThirdParty => "Repositorio de terceros",
        TextKey::Permissions => "Permisos",
        TextKey::Capabilities => "Capacidades",
        TextKey::Dependencies => "Dependencias",
        TextKey::Optional => "Opcional",
        TextKey::MediaReadAccess => "Acceso de lectura a archivos multimedia",
        TextKey::ExternalCommands => "Comandos externos",
        TextKey::ThirdPartyRepositoryWarning => {
            "Carga únicamente repositorios locales y archivos ZIP de confianza; los complementos se ejecutan como el usuario del servicio ErsatzRS."
        }
        TextKey::AddCustomResolution => "Añadir resolución personalizada",
        TextKey::AddBlock => "Añadir bloque",
        TextKey::AddBlockGroup => "Añadir grupo de bloques",
        TextKey::AddBlockItem => "Añadir elemento al bloque",
        TextKey::AddBlockToTemplate => "Añadir bloque a la plantilla",
        TextKey::AddCollection => "Añadir colección",
        TextKey::AddContent => "Añadir contenido",
        TextKey::AddFailed => "No se ha podido añadir",
        TextKey::AddFillerPreset => "Añadir preajuste de relleno",
        TextKey::AddMultiCollection => "Añadir multicolección",
        TextKey::AddPlaylist => "Añadir lista de reproducción",
        TextKey::AddPlaylistGroup => "Añadir grupo de listas de reproducción",
        TextKey::AddPlaylistItem => "Añadir elemento a la lista de reproducción",
        TextKey::AddRerunCollection => "Añadir colección de reposiciones",
        TextKey::AddTemplate => "Añadir plantilla",
        TextKey::AddTemplateGroup => "Añadir grupo de plantillas",
        TextKey::AddAddonMediaList => "Añadir lista de add-on",
        TextKey::AddToCollection => "Añadir a la colección",
        TextKey::AddToEllipsis => "Añadir a...",
        TextKey::AddToPlaylist => "Añadir a la lista de reproducción",
        TextKey::AddToSchedule => "Añadir a la programación",
        TextKey::Actions => "Acciones",
        TextKey::All => "Todo",
        TextKey::AreYouSureDelete => "¿Seguro que quieres eliminar {name}?",
        TextKey::Actors => "Intérpretes",
        TextKey::Artist => "Artista",
        TextKey::ArtistNotFound => "No se ha encontrado el artista",
        TextKey::AfterDurationEnd => "Después del final de la duración",
        TextKey::AutomaticRefresh => "Actualización automática",
        TextKey::AddonDeliveryMode => "Distribución",
        TextKey::AddonDeliveryStream => "Streaming",
        TextKey::AddonDeliveryDownloadAhead => "Descargar por adelantado",
        TextKey::AddonDeliveryNewVideos => "Descargar por adelantado — solo vídeos nuevos",
        TextKey::AddonDeliveryHelp => "Los cambios se aplican tras la próxima publicación. Solo se descargan los vídeos importados por primera vez después de la fecha límite guardada; los ya conocidos se reproducen en streaming. Reactivar este modo establece una nueva fecha límite. Solo el contenido de duración finita puede descargarse por adelantado. El contenido en directo y aquel cuya duración se desconoce sigue reproduciéndose en streaming.",
        TextKey::AddonDeliveryUnavailable => "La descarga requiere un complemento compatible y activado y contenido de duración finita.",
        TextKey::AddonSelectionInitialReview => "Seleccionar antes de la primera publicación",
        TextKey::AddonSelectionInitialReviewHelp => "Importe primero solo el resumen. Revise y guarde la selección antes de adquirir medios o publicar la lista.",
        TextKey::AddonSelectionReviewRequired => "Revise y guarde la selección inicial. La publicación automática y la adquisición están esperando.",
        TextKey::AddonSelectionEvaluatedAt => "Última evaluación de selección",
        TextKey::AddonSelection => "Selección continua",
        TextKey::AddonSelectionHelp => "Los límites vacíos permiten cualquier valor. Los términos se buscan en el título sin distinguir mayúsculas. Los elementos fijados omiten los filtros y no cuentan entre los N más recientes. Los archivos archivados se conservan.",
        TextKey::AddonSelectionEnabled => "Activar filtros de selección",
        TextKey::AddonSelectionPause => "Pausar consultas automáticas",
        TextKey::AddonSelectionAge => "Antigüedad máxima (días)",
        TextKey::AddonSelectionNewest => "Elementos más recientes (sin fijados)",
        TextKey::AddonSelectionMinimum => "Duración mínima (segundos)",
        TextKey::AddonSelectionMaximum => "Duración máxima (segundos)",
        TextKey::AddonSelectionInclude => "Términos del título a incluir (uno por línea)",
        TextKey::AddonSelectionExclude => "Términos del título a excluir (uno por línea)",
        TextKey::AddonSelectionActive => "Selección activa",
        TextKey::AddonSelectionArchived => "Selección archivada",
        TextKey::AddonSelectionPreviewHelp => "La vista previa no publica ni descarga. La tabla muestra hasta 100 elementos; todas las decisiones cuentan. Guardar aplica los filtros revisados mediante el servicio existente.",
        TextKey::AddonSelectionManual => "Selección manual",
        TextKey::AddonSelectionBatch => "Seleccionar por ID del proveedor",
        TextKey::AddonSelectionBatchHelp => "Pega un ID del proveedor por línea. Los botones de abajo aplican la elección de inmediato a todos los ID indicados. Guarda los demás ajustes y la selección inicial por separado.",
        TextKey::AddonSelectionBatchInvalid => "No se cambió ningún elemento. Introduce de 1 a 10 000 ID únicos del proveedor de esta lista, uno por línea. Comprueba las mayúsculas y minúsculas.",
        TextKey::AddonSelectionPinned => "Fijado",
        TextKey::AddonSelectionExcluded => "Excluido manualmente",
        TextKey::AddonSelectionAutomatic => "Seguir los filtros de selección",
        TextKey::AddonSelectionCutoff => "Límite de antigüedad efectivo",
        TextKey::AddonSelectionMissingDate => "Falta la fecha de publicación",
        TextKey::AddonSelectionFutureDate => "La fecha de publicación es futura",
        TextKey::AddonSelectionTooOld => "Fuera del intervalo de antigüedad",
        TextKey::AddonSelectionMissingDuration => "Falta la duración",
        TextKey::AddonSelectionTooShort => "Menor que la duración mínima",
        TextKey::AddonSelectionTooLong => "Mayor que la duración máxima",
        TextKey::AddonSelectionTitleNotIncluded => "Ningún término incluido coincide",
        TextKey::AddonSelectionTitleExcluded => "Coincide un término excluido",
        TextKey::AddonSelectionNewestLimit => "Fuera de los N más recientes",
        TextKey::AddonSelectionInvalid => "Compruebe los límites y términos, o vuelva a cargar tras un cambio simultáneo.",
        TextKey::AddonDeliveryCutoff => "Fecha límite de vídeos nuevos",
        TextKey::AddonDeliveryFreshCutoff => "Al guardar se registra una nueva fecha límite.",
        TextKey::AdaptiveRefreshUnavailable => {
            "La actualización adaptativa no está disponible porque este complemento ya no admite comprobaciones del origen. Elija otra frecuencia para reanudar la actualización automática."
        }
        TextKey::RefreshPublicationPolicy => "Publicación tras actualizar",
        TextKey::RefreshPublicationReview => "Revisar cada actualización",
        TextKey::RefreshPublicationAutomatic => "Aplicar automáticamente los cambios guardados",
        TextKey::RefreshPublicationPolicyHelp => "Las importaciones, actualizaciones, metadatos y cambios guardados se aplican automáticamente.",
        TextKey::AutoPublicationHeld => "El procesamiento automático requiere atención",
        TextKey::PreparationWorkerUnavailable => {
            "El proceso de preparación de medios no está disponible. Reinicie el servidor antes de volver a intentar la preparación."
        }
        TextKey::PreparationProcessRecoveryRequired => {
            "La preparación de medios requiere recuperar el estado de los procesos. Confirma que los procesos anteriores del proveedor se hayan detenido antes de recuperar el almacenamiento reservado y volver a intentar la preparación."
        }
        TextKey::AutoPublicationBaselineUnavailable => "No hay una base publicada disponible.",
        TextKey::AutoPublicationExistingChanges => "Los elementos existentes han cambiado.",
        TextKey::AutoPublicationConflicts => {
            "Hay conflictos de metadatos o sustituciones que revisar."
        }
        TextKey::AutoPublicationRemovals => "Se han eliminado elementos.",
        TextKey::AutoPublicationRestricted => {
            "Algunas incorporaciones tienen restricciones de acceso."
        }
        TextKey::AutoPublicationUnavailable => "Algunas incorporaciones no están disponibles.",
        TextKey::AutoPublicationOptionsChanged => "Las opciones de publicación han cambiado.",
        TextKey::AutoPublicationPreparationFailed => "La preparación de la publicación ha fallado.",
        TextKey::AutoPublicationConcurrentChange => "La lista ha cambiado durante la preparación.",
        TextKey::RefreshCadenceAdaptive => "Adaptativa",
        TextKey::RefreshCadenceDaily => "Diaria",
        TextKey::RefreshCadenceWeekly => "Semanal",
        TextKey::RefreshCadenceMonthly => "Mensual",
        TextKey::RefreshCadenceYearly => "Anual",
        TextKey::RefreshCadenceNever => "Nunca",
        TextKey::LastSuccessfulRefresh => "Última actualización correcta",
        TextKey::NextScheduledRefresh => "Próxima actualización programada",
        TextKey::RefreshRetryAt => "Reintento disponible a partir de",
        TextKey::Back => "Volver",
        TextKey::BackToSettings => "Volver a los ajustes",
        TextKey::BackToArtists => "Volver a los artistas",
        TextKey::BackToCollections => "Volver a las colecciones",
        TextKey::BackToMovies => "Volver a las películas",
        TextKey::BackToOtherVideos => "Volver a otros vídeos",
        TextKey::BackToTvShows => "Volver a las series",
        TextKey::BeforeDurationEnd => "Antes del final de la duración",
        TextKey::BackToTemplates => "Volver a las plantillas",
        TextKey::Block => "Bloque",
        TextKey::BlockGroup => "Grupo de bloques",
        TextKey::BlockCannotBeMoved => {
            "El bloque no puede moverse ahí porque se solaparía con otro o cruzaría la medianoche."
        }
        TextKey::BlockCopied => "Bloque copiado.",
        TextKey::BlockCreated => "Bloque creado.",
        TextKey::BlockDeleted => "Bloque eliminado.",
        TextKey::BlockGroupCreated => "Grupo de bloques creado.",
        TextKey::BlockGroupDeleted => "Grupo de bloques eliminado.",
        TextKey::BlockGroupName => "Nombre del grupo de bloques",
        TextKey::BlockGroups => "Grupos de bloques",
        TextKey::BlockItem => "Elemento de bloque",
        TextKey::BlockItems => "Elementos del bloque",
        TextKey::BlockName => "Nombre del bloque",
        TextKey::BlockNotFound => "No se ha encontrado el bloque.",
        TextKey::BlockPreviewFailed => {
            "No se ha podido generar la vista previa del bloque. Comprueba sus elementos e inténtalo de nuevo."
        }
        TextKey::Blocks => "Bloques",
        TextKey::BlockToRemove => "Bloque que se va a quitar",
        TextKey::BlockWillNotFit => {
            "El bloque no cabe en la hora de inicio seleccionada ni después."
        }
        TextKey::Cancel => "Cancelar",
        TextKey::Clear => "Limpiar",
        TextKey::Available => "Disponible",
        TextKey::UnknownAvailability => "Desconocido",
        TextKey::LocalReplacement => "Sustitución local",
        TextKey::NoReplacement => "Sin sustitución",
        TextKey::InvalidReplacement => "Sustitución no válida",
        TextKey::Channels => "Canales",
        TextKey::ChannelsDescription => "Gestiona los canales de TV, sus logotipos y los perfiles de FFmpeg asociados.",
        TextKey::Close => "Cerrar",
        TextKey::Collections => "Colecciones",
        TextKey::CollectionDeleted => "Colección eliminada.",
        TextKey::CollectionSaved => "Colección guardada.",
        TextKey::SaveCollection => "Guardar colección",
        TextKey::ComputingPreview => "Calculando la vista previa...",
        TextKey::Confirm => "Confirmar",
        TextKey::ConfirmDelete => "Confirmar eliminación",
        TextKey::CommentaryTracks => "Pistas de comentarios",
        TextKey::Content => "Contenido",
        TextKey::ContentVariantAcoustic => "Acústico",
        TextKey::ContentVariantAlternateVersion => "Versión",
        TextKey::ContentVariantBehindTheScenes => "Entre bastidores",
        TextKey::ContentVariantDeletedScene => "Escena eliminada",
        TextKey::ContentVariantDirectorsCut => "Montaje del director",
        TextKey::ContentVariantExtended => "Versión extendida",
        TextKey::ContentVariantExtra => "Extra",
        TextKey::ContentVariantFeaturette => "Reportaje",
        TextKey::ContentVariantInterview => "Entrevista",
        TextKey::ContentVariantLive => "En directo",
        TextKey::ContentVariantOfficialVideo => "Vídeo oficial",
        TextKey::ContentVariantOther => "Otro",
        TextKey::ContentVariantRemaster => "Remasterización",
        TextKey::ContentVariantRemix => "Remezcla",
        TextKey::ContentVariantScene => "Escena",
        TextKey::ContentVariantSearchHelp => {
            "Tokens de variante: content_kind:extra, content_kind:alternate_version, sub_kind:featurette, sub_kind:unplugged, parent_title:«Título de película», audio_title:commentary, subtitle_title:commentary, has_commentary:true"
        }
        TextKey::ContentVariantShort => "Cortometraje",
        TextKey::ContentVariantSpecialFeatures => "Extras / Contenido adicional",
        TextKey::ContentVariantTrailer => "Tráiler",
        TextKey::ContentVariantUnplugged => "Acústico",
        TextKey::ContentVariantVersions => "Versiones",
        TextKey::ContentRatings => "Clasificaciones por edades",
        TextKey::CustomResolutionHeight => "Altura de la resolución personalizada",
        TextKey::CustomResolutionWidth => "Anchura de la resolución personalizada",
        TextKey::CustomResolutions => "Resoluciones personalizadas",
        TextKey::Dark => "Oscuro",
        TextKey::DaysToBuild => "Días que se deben generar",
        TextKey::AddBreakContent => "Añadir contenido de pausa",
        TextKey::AddDeco => "Añadir decoración",
        TextKey::AddDecoGroup => "Añadir grupo de decoraciones",
        TextKey::AddDecoTemplate => "Añadir plantilla de decoración",
        TextKey::AddDecoTemplateGroup => "Añadir grupo de plantillas de decoración",
        TextKey::AtChapterMarkers => "En los marcadores de capítulo",
        TextKey::BackToDecos => "Volver a las decoraciones",
        TextKey::BackToDecoTemplates => "Volver a las plantillas de decoración",
        TextKey::BetweenBlockItems => "Entre elementos del bloque",
        TextKey::BlockFinish => "Final del bloque",
        TextKey::BlockStart => "Inicio del bloque",
        TextKey::BreakContent => "Contenido de pausa",
        TextKey::BreakContentBody => {
            "El contenido de pausa permite reproducir elementos concretos (mediante listas de reproducción) y completar los bloques hasta su duración configurada."
        }
        TextKey::BreakContentItem => "Elemento de contenido de pausa",
        TextKey::BreakContentMode => "Modo de contenido de pausa",
        TextKey::DeadAirFallback => "Contenido alternativo para interrupciones",
        TextKey::DeadAirFallbackBody => {
            "Cuando no haya ningún elemento del playout para la hora actual, se elegirá uno al azar de esta colección, se repetirá y recortará para que encaje exactamente hasta el inicio del siguiente elemento. Sustituye a la imagen «El canal está desconectado» que se mostraría de otro modo."
        }
        TextKey::DeadAirFallbackCollectionType => {
            "Tipo de colección alternativa para interrupciones"
        }
        TextKey::DeadAirFallbackMode => "Modo alternativo para interrupciones",
        TextKey::Deco => "Decoración",
        TextKey::DecoCannotBeAdded => {
            "La decoración no puede añadirse porque se solaparía con otra o cruzaría la medianoche."
        }
        TextKey::DecoCannotBeMoved => {
            "La decoración no puede moverse ahí porque se solaparía con otra o cruzaría la medianoche."
        }
        TextKey::DecoCreated => "Decoración creada.",
        TextKey::DecoDeleted => "Decoración eliminada.",
        TextKey::DecoGroup => "Grupo de decoraciones",
        TextKey::DecoGroupCreated => "Grupo de decoraciones creado.",
        TextKey::DecoGroupDeleted => "Grupo de decoraciones eliminado.",
        TextKey::DecoGroupName => "Nombre del grupo de decoraciones",
        TextKey::DecoGroups => "Grupos de decoraciones",
        TextKey::DecoName => "Nombre de la decoración",
        TextKey::DecoNotFound => "No se ha encontrado la decoración.",
        TextKey::DecoSaved => "Decoración guardada.",
        TextKey::Decos => "Decoraciones",
        TextKey::DecoTemplate => "Plantilla de decoración",
        TextKey::DecoTemplateCreated => "Plantilla de decoración creada.",
        TextKey::DecoTemplateDeleted => "Plantilla de decoración eliminada.",
        TextKey::DecoTemplateGroup => "Grupo de plantillas de decoración",
        TextKey::DecoTemplateGroupCreated => "Grupo de plantillas de decoración creado.",
        TextKey::DecoTemplateGroupDeleted => "Grupo de plantillas de decoración eliminado.",
        TextKey::DecoTemplateGroupName => "Nombre del grupo de plantillas de decoración",
        TextKey::DecoTemplateGroups => "Grupos de plantillas de decoración",
        TextKey::DecoTemplateName => "Nombre de la plantilla de decoración",
        TextKey::DecoTemplateNotFound => "No se ha encontrado la plantilla de decoración.",
        TextKey::DecoTemplateSaved => "Plantilla de decoración guardada.",
        TextKey::AddDecoToTemplate => "Añadir decoración a la plantilla",
        TextKey::DecoToRemove => "Decoración que se va a quitar",
        TextKey::DefaultFiller => "Contenido de relleno predeterminado",
        TextKey::DefaultFillerBody => {
            "Cuando se hayan programado todos los bloques, se hará una segunda pasada para completar el tiempo sin programar con elementos al azar de esta colección."
        }
        TextKey::DefaultFillerCollectionType => "Tipo de colección de relleno predeterminada",
        TextKey::DefaultFillerMode => "Modo de relleno predeterminado",
        TextKey::DeleteDeco => "Eliminar decoración",
        TextKey::DeleteDecoGroup => "Eliminar grupo de decoraciones",
        TextKey::DeleteDecoTemplate => "Eliminar plantilla de decoración",
        TextKey::DeleteDecoTemplateGroup => "Eliminar grupo de plantillas de decoración",
        TextKey::Disable => "Desactivar",
        TextKey::EditDeco => "Editar decoración",
        TextKey::EditDecoTemplate => "Editar plantilla de decoración",
        TextKey::GraphicsElementsMode => "Modo de elementos gráficos",
        TextKey::Inherit => "Heredar",
        TextKey::Merge => "Combinar",
        TextKey::NoDecosFound => "No se han encontrado decoraciones.",
        TextKey::NoDecoTemplatesFound => "No se han encontrado plantillas de decoración.",
        TextKey::Override => "Reemplazar",
        TextKey::RemoveBreakContent => "Quitar contenido de pausa",
        TextKey::RemoveDecoFromTemplate => "Quitar decoración de la plantilla",
        TextKey::Replace => "Sustituir",
        TextKey::SavedDecos => "Decoraciones guardadas",
        TextKey::SavedDecoTemplates => "Plantillas de decoración guardadas",
        TextKey::SearchForDecos => "Buscar decoraciones",
        TextKey::SearchForDecoTemplates => "Buscar plantillas de decoración",
        TextKey::TrimToFit => "Recortar para ajustar",
        TextKey::UseGraphicsElementsDuringFiller => "Usar elementos gráficos durante el relleno",
        TextKey::UseWatermarkDuringFiller => "Usar la marca de agua durante el relleno",
        TextKey::WatermarkMode => "Modo de marca de agua",
        TextKey::DecoTemplates => "Plantillas de decoración",
        TextKey::DefaultFfmpegProfile => "Perfil de FFmpeg predeterminado",
        TextKey::DefaultFfmpegProfileHelp => "Perfil de FFmpeg que se usará al crear canales",
        TextKey::DefaultMinimumLogLevel => "Nivel mínimo de registro predeterminado",
        TextKey::DefaultMpegTsScript => "Script MPEG-TS predeterminado",
        TextKey::DefaultMpegTsScriptHelp => "Elige la salida integrada para el teletexto creado en ErsatzRS. Los scripts controlan su propia salida.",
        TextKey::BuiltInMpegTsWrapper => "Salida MPEG-TS integrada",
        TextKey::Decorations => "Decoraciones",
        TextKey::Debug => "Depuración",
        TextKey::Delete => "Eliminar",
        TextKey::DeleteAll => "Eliminar todo",
        TextKey::DeleteBlock => "Eliminar bloque",
        TextKey::DeleteBlockGroup => "Eliminar grupo de bloques",
        TextKey::DeleteCustomResolution => "Eliminar resolución personalizada",
        TextKey::DeleteCollection => "Eliminar colección",
        TextKey::DeleteFillerPreset => "Eliminar preajuste de relleno",
        TextKey::DeleteMultiCollection => "Eliminar multicolección",
        TextKey::DeletePlaylist => "Eliminar lista de reproducción",
        TextKey::DeletePlaylistGroup => "Eliminar grupo de listas de reproducción",
        TextKey::DeleteRerunCollection => "Eliminar colección de reposiciones",
        TextKey::DeleteTemplate => "Eliminar plantilla",
        TextKey::DeleteTemplateGroup => "Eliminar grupo de plantillas",
        TextKey::DeleteAddonMediaList => "Eliminar lista de add-on",
        TextKey::DisabledCollectionsAlreadyPresent => {
            "Las colecciones desactivadas ya están presentes en esta multicolección"
        }
        TextKey::EmptyTrash => "Vaciar papelera",
        TextKey::ExtractEmbeddedSubtitles => "Extraer subtítulos de texto incrustados",
        TextKey::ErasedPlayoutItemsAndHistory => {
            "Se han borrado los elementos y el historial del playout."
        }
        TextKey::EraseFailed => "No se ha podido borrar",
        TextKey::EraseItemsAndHistory => "Borrar elementos e historial",
        TextKey::ErasePlayoutItemsAndHistoryConfirm => {
            "Esto eliminará todos los elementos y el historial de este playout secuencial. ¿Quieres continuar?"
        }
        TextKey::Episode => "Episodio",
        TextKey::FanArt => "fan art",
        TextKey::Ffmpeg => "FFmpeg",
        TextKey::FileNotFound => "No se ha encontrado el archivo",
        TextKey::Finish => "Finalizar",
        TextKey::Fatal => "Fatal",
        TextKey::FfmpegPath => "Ruta de FFmpeg",
        TextKey::FfmpegPathHelp => "Ruta completa del ejecutable ffmpeg",
        TextKey::FfmpegProfiles => "Perfiles de FFmpeg",
        TextKey::FfprobePath => "Ruta de FFprobe",
        TextKey::FfprobePathHelp => "Ruta completa del ejecutable ffprobe",
        TextKey::FillerPreset => "Preajuste de relleno",
        TextKey::FillerPresetActionFailed => "La acción del preajuste de relleno ha fallado.",
        TextKey::FillerPresetCouldNotBeSaved => {
            "No se ha podido guardar el preajuste de relleno. Comprueba los valores del formulario e inténtalo de nuevo."
        }
        TextKey::FillerPresetDeleted => "Preajuste de relleno eliminado.",
        TextKey::FillerPresetExpressionHelp => {
            "En el relleno intermedio, solo se añadirá contenido cuando esta expresión sea verdadera para un punto intermedio concreto."
        }
        TextKey::FillerPresetSaved => "Preajuste de relleno guardado.",
        TextKey::FillerPresets => "Preajustes de relleno",
        TextKey::Flags => "Indicadores",
        TextKey::GlobalFallbackFiller => "Relleno alternativo global",
        TextKey::GlobalWatermark => "Marca de agua global",
        TextKey::LocalLibraryNotFound => "No se encontró la biblioteca local {id}",
        TextKey::NewLocalLibrary => "Nueva biblioteca local",
        TextKey::NewChannel => "Nuevo canal",
        TextKey::HealthDatabaseMigration => "Migración de la base de datos",
        TextKey::HealthDatabaseMigrationChecksum => "Suma de verificación de la migración",
        TextKey::HealthDowngrade => "Regreso a una versión anterior de ErsatzTV",
        TextKey::HealthDynamicText => "Gráficos con texto dinámico",
        TextKey::HealthEmptySchedule => "Programación vacía",
        TextKey::HealthEpisodeMetadata => "Metadatos de episodios",
        TextKey::HealthFfmpegCapabilities => "Funciones de FFmpeg",
        TextKey::HealthFfmpegReports => "Informes de FFmpeg",
        TextKey::HealthFfmpegVersion => "Versión de FFmpeg",
        TextKey::HealthHardwareGraph => "Compatibilidad de hardware con grafos de filtros",
        TextKey::HealthJukeboxRequests => "Solicitudes de la videorocola",
        TextKey::HealthLocalTv => "Identificación de programas de televisión locales",
        TextKey::HealthMirrorChannels => "Canales espejo",
        TextKey::HealthMovieMetadata => "Metadatos de películas",
        TextKey::HealthPinnedStreams => "Selección de flujos fijados",
        TextKey::HealthProviderConnectivity => "Conexión con los proveedores",
        TextKey::HealthRemoteAddonReadiness => "Disponibilidad de complementos para flujos remotos",
        TextKey::HealthRemoteScheduleCompatibility => "Compatibilidad de la programación con los flujos remotos",
        TextKey::HealthSearchProjection => "Datos del índice de búsqueda",
        TextKey::HealthSourceOrientation => "Orientación del medio de origen",
        TextKey::HealthSqliteDefaults => "Valores predeterminados de conexión de SQLite",
        TextKey::HealthTsduck => "Diagnóstico de MPEG-TS con TSDuck",
        TextKey::HealthVaapiDevice => "Dispositivo VAAPI",
        TextKey::HealthZeroDuration => "Duración nula",
        TextKey::HealthSqliteDefaultsOk => "Las conexiones SQLite usan claves externas, un tiempo de espera de 30 segundos en caso de bloqueo, el registro WAL y el nivel de sincronización NORMAL.",
        TextKey::HealthSearchProjectionOk => "El índice de búsqueda incluye campos para la variante de contenido, el vínculo con el elemento principal y el título del flujo.",
        TextKey::TroubleshootingSettingsFor => "Ajustes · {subject}",
        TextKey::TeletextDiagnosticCandidate => "candidato {index}",
        TextKey::TeletextDiagnosticInvocation => "llamada {index}",
        TextKey::TeletextOpenPage => "Abrir página",
        TextKey::GoHome => "Ir al inicio",
        TextKey::HdHomeRun => "HDHomeRun",
        TextKey::HealthChecks => "Comprobaciones de estado",
        TextKey::Height => "Altura",
        TextKey::HlsDirectOutputFormat => "Formato de salida de HLS Direct",
        TextKey::HlsSegmenterIdleTimeout => "Tiempo de espera por inactividad del segmentador HLS",
        TextKey::HlsSegmenterIdleTimeoutHelp => {
            "Número de segundos durante los que se seguirá transcodificando un canal sin recibir solicitudes de ningún cliente"
        }
        TextKey::HlsSegmenterInitialSegmentCount => {
            "Número inicial de segmentos del segmentador HLS"
        }
        TextKey::HlsSegmenterInitialSegmentCountHelp => "Espera los segmentos iniciales de 4 segundos antes de reproducir. Los valores inferiores a 3 usan 3. Un número mayor retrasa el inicio y puede reducir las pausas de carga. Next usa como máximo 10.",

        TextKey::SetupTitle => "Configurar ErsatzRS",
        TextKey::SetupWelcome => "Elige el idioma del servidor. Después podrás elegir cómo configurar ErsatzRS.",
        TextKey::SetupResume => "Reanudar configuración",
        TextKey::SetupReturn => "Volver a la configuración",
        TextKey::SetupInstallation => "Tipo de instalación",
        TextKey::SetupConfigure => "Configuración",
        TextKey::SetupNew => "Nueva instalación",
        TextKey::SetupNewHint => "Añade bibliotecas locales o conecta un servidor multimedia.",
        TextKey::SetupFolder => "Introduce las rutas completas tal como las ve el servidor. Añade cada biblioteca por separado.",
        TextKey::SetupRemote => "Conectar un servidor multimedia",
        TextKey::SetupRemoteHint => "Abre un proveedor para conectarte y elegir las bibliotecas. Después elige Volver a la configuración.",
        TextKey::SetupImport => "Importar desde ErsatzTV/Tunarr",
        TextKey::SetupImportHint => "Reutiliza tus fuentes y gráficos compatibles. No se puede importar la base de datos completa.",
        TextKey::SetupImportHelp => "Vuelve a conectar tus carpetas o servidores. Para un elemento gráfico de ErsatzTV, pega su YAML en el editor y elige Importar. Vuelve a crear los canales y horarios por separado.",
        TextKey::SetupRestore => "Restaurar o reparar una instalación anterior de ErsatzRS",
        TextKey::SetupRestoreHint => "Comprueba este servidor o restaura una copia de seguridad sin conexión. Esta página no sustituye tus datos.",
        TextKey::SetupStop => "Comprueba la base de datos activa y el directorio de datos. Detén ErsatzRS antes de copiar y guarda los archivos actuales por separado.",
        TextKey::SetupCopy => "Restaura una copia coherente de la base de datos, el directorio de datos, la configuración y los scripts personalizados. Restaura las referencias a secretos y comprueba los permisos.",
        TextKey::SetupRestart => "Reinicia ErsatzRS y revisa el estado del sistema y los registros. Si el servidor ya está en marcha, empieza por estas comprobaciones.",
        TextKey::SetupLoadFailed => "No se pudo cargar el asistente. Actualiza la página o comprueba el estado del sistema.",
        TextKey::SetupBegin => "Guardar y continuar",
        TextKey::SetupSkip => "Configurar más tarde",
        TextKey::SetupScan => "Añadir y analizar",
        TextKey::SetupChanged => "La configuración ha cambiado. Revisa el paso actual antes de continuar.",
        TextKey::SetupInvalid => "Introduce un nombre de hasta 50 caracteres y la ruta completa a una carpeta existente fuera de otras bibliotecas.",
        TextKey::SetupScanFailed => "La biblioteca se ha guardado, pero el análisis no ha podido empezar. Comprueba el analizador e inténtalo de nuevo.",
        TextKey::SetupSaveFailed => "No se ha podido completar este paso. Comprueba el estado del sistema e inténtalo de nuevo.",
        TextKey::SetupOpen => "Iniciar configuración",
        TextKey::SetupProfile => "Perfil",
        TextKey::SetupProfileDefault => "Ubicación predeterminada del perfil",
        TextKey::SetupProfileCustom => "Elegir otra carpeta",
        TextKey::SetupProfilePortable => "Para el uso portátil, escribe un nombre como profile para guardar la carpeta junto al ejecutable del servidor. También puedes usar una ruta local absoluta.",
        TextKey::SetupProfileCheck => "Comprobar ubicación",
        TextKey::SetupProfileFound => "Ya hay un perfil de ErsatzRS en esta ubicación.",
        TextKey::SetupProfileEmpty => "No se encontró un perfil anterior aquí.",
        TextKey::SetupProfileFixed => "La configuración de inicio fija la ubicación. Puedes continuar con el perfil actual.",
        TextKey::SetupProfileUse => "Usar el perfil existente",
        TextKey::SetupProfileCreate => "Crear perfil nuevo",
        TextKey::SetupProfileReplace => "Sobrescribir con un perfil nuevo",
        TextKey::SetupProfileConfirm => "Quiero empezar de cero aquí al reiniciar ErsatzRS. Guardar el perfil anterior como copia de seguridad.",
        TextKey::SetupProfileRestart => "El cambio de perfil requiere reiniciar el servidor.",
        TextKey::SetupProfilePending => "Reinicia ErsatzRS y actualiza esta página para configurar las fuentes multimedia.",
        TextKey::SetupProfileInvalid => "Elige una carpeta local vacía o un perfil de ErsatzRS existente. No se admiten recursos compartidos de red ni rutas superiores (..).",
        TextKey::SetupProfileChanged => "Vuelve a comprobar la ubicación antes de confirmar tu elección.",
        TextKey::SetupProfileUnavailable => "Comprueba que ErsatzRS tenga acceso al perfil y pueda guardar ersatzrs-profile.json junto al ejecutable del servidor.",
        TextKey::SetupProviderScript => "Activa JavaScript para conectar un servidor multimedia y seleccionar sus bibliotecas.",
        TextKey::SetupFinish => "Finalizar configuración",
        TextKey::HomeRunning => "El servidor IPTV está en funcionamiento.",
        TextKey::ReleaseNotes => "Notas de la versión",
        TextKey::FullChangelog => "Registro completo de cambios",
        TextKey::HttpMinimumLogLevel => "Nivel mínimo del registro de solicitudes",
        TextKey::Id => "Id",
        TextKey::Images => "Imágenes",
        TextKey::ImageFolderDurations => "Duración por carpeta de imágenes",
        TextKey::ImageDurationHelp => "Deja la duración en blanco para usar el ajuste de la carpeta superior más cercana. El valor predeterminado es de 15 segundos.",
        TextKey::ImageDurationSaved => "Duración de imagen guardada.",
        TextKey::Item => "Elemento",
        TextKey::ItemActions => "Acciones del elemento",
        TextKey::ItemType => "Tipo de elemento",
        TextKey::Items => "Elementos",
        TextKey::Language => "Idioma",
        TextKey::Languages => "Idiomas",
        TextKey::MusicLabels => "Sellos discográficos",
        TextKey::LeaveEmptyToAutoDetect => "Déjalo vacío para detectarlo automáticamente",
        TextKey::Libraries => "Bibliotecas",
        TextKey::LibraryRefreshInterval => "Intervalo de actualización de la biblioteca",
        TextKey::Light => "Claro",
        TextKey::Lists => "Listas",
        TextKey::Loading => "Cargando...",
        TextKey::LoadingMembers => "Cargando miembros...",
        TextKey::Local => "Local",
        TextKey::Logging => "Registro",
        TextKey::LogRotation => "Rotación de registros",
        TextKey::LogEventsPerFile => "Eventos por archivo",
        TextKey::LogEventsPerFileHelp => "Tras este número de eventos se crea un archivo nuevo.",
        TextKey::LogRetainedFiles => "Archivos que se conservan",
        TextKey::LogRetainedFilesHelp => "Se incluye el archivo activo. Al superar el límite se eliminan los archivos más antiguos.",
        TextKey::InvalidLogRotationLimits => "Introduce números enteros entre 1 y 4294967295 para ambos límites del registro.",
        TextKey::M3u => "M3U",
        TextKey::Media => "Contenido multimedia",
        TextKey::MediaInfo => "Información multimedia",
        TextKey::MediaSources => "Fuentes multimedia",
        TextKey::Movie => "Película",
        TextKey::MovieNotFound => "No se ha encontrado la película",
        TextKey::Movies => "Películas",
        TextKey::MusicVideo => "Vídeo musical",
        TextKey::MultiCollections => "Multicolecciones",
        TextKey::ManualCollections => "Colecciones manuales",
        TextKey::MatchFailed => "No se ha podido encontrar una coincidencia",
        TextKey::MatchStatus => "Estado de coincidencia",
        TextKey::MatchAddonMediaListItems => {
            "Buscar coincidencias para los elementos de la lista de add-on"
        }
        TextKey::Members => "Miembros",
        TextKey::MultiCollection => "Multicolección",
        TextKey::MultiCollectionDeleted => "Multicolección eliminada.",
        TextKey::MultiCollectionItems => "Elementos de la multicolección",
        TextKey::MultiCollectionNameRequired => "El nombre de la multicolección es obligatorio.",
        TextKey::MultiCollectionNameTooLong => {
            "El nombre de la multicolección no puede superar los 50 caracteres."
        }
        TextKey::MultiCollectionSaved => "Multicolección guardada.",
        TextKey::Music => "Música",
        TextKey::Name => "Nombre",
        TextKey::NameRequired => "El nombre es obligatorio",
        TextKey::Networks => "Cadenas",
        TextKey::NewCollection => "(Nueva colección)",
        TextKey::NewCollectionTitle => "Nueva colección",
        TextKey::NewFillerPreset => "Nuevo preajuste de relleno",
        TextKey::NewMultiCollection => "Nueva multicolección",
        TextKey::NewTemplateGroup => "Nuevo grupo de plantillas",
        TextKey::NewTemplateName => "Nuevo nombre de plantilla",
        TextKey::Next24Hours => "Próximas 24 h",
        TextKey::NextPage => "Página siguiente",
        TextKey::NoFillerPresets => "Aún no hay preajustes de relleno.",
        TextKey::NoBlockItems => "No hay elementos en el bloque.",
        TextKey::NoItems => "No hay elementos.",
        TextKey::NoItemsToDisplay => "No hay elementos que mostrar.",
        TextKey::NoAddonMediaListsYet => "Aún no hay listas de add-on.",
        TextKey::No => "No",
        TextKey::NoCollections => "Aún no hay colecciones.",
        TextKey::NoMembers => "Aún no hay miembros.",
        TextKey::NoRerunCollections => "Aún no hay colecciones de reposiciones.",
        TextKey::NoRerunCollectionsHelp => "Una colección de reposiciones programa estrenos y reposiciones de la misma colección.",
        TextKey::EmptyListTitle => "Aún no hay nada que mostrar.",
        TextKey::EmptyListHelp => "Los elementos aparecerán aquí cuando los añadas.",
        TextKey::DateNotation => "Formato de fecha",
        TextKey::TimeNotation => "Formato de hora",
        TextKey::FollowLanguage => "Según el idioma",
        TextKey::DateNotationDmy => "Día-mes-año (31-12-2026)",
        TextKey::DateNotationMdy => "Mes/día/año (12/31/2026)",
        TextKey::DateNotationYmd => "Año-mes-día (2026-12-31)",
        TextKey::TimeNotation24h => "24 horas (23:05)",
        TextKey::TimeNotation12h => "12 horas (11:05 PM)",
        TextKey::DateTimeNotationHelp => "Las horas se muestran en la zona horaria del servidor, seguidas de la diferencia con UTC.",
        TextKey::NoMultiCollections => "Aún no hay multicolecciones.",
        TextKey::NoTemplatesFound => "No se han encontrado plantillas.",
        TextKey::NotFound => "No se ha encontrado la página.",
        TextKey::OtherVideo => "Otro vídeo",
        TextKey::OtherVideoNotFound => "No se ha encontrado el vídeo",
        TextKey::OtherVideos => "Otros vídeos",
        TextKey::OpenBrowser => "Abrir navegador",
        TextKey::Playout => "Playout",
        TextKey::PlayoutItemsAndHistory => "Elementos e historial del playout",
        TextKey::PlayoutNotFound => "No se ha encontrado el playout.",
        TextKey::Playouts => "Playouts",
        TextKey::AddPlayout => "Añadir playout",
        TextKey::ClassicScheduleMenu => "Programación clásica",
        TextKey::BlockScheduleMenu => "Programación por bloques",
        TextKey::SequentialScheduleMenu => "Programación secuencial",
        TextKey::ScriptedScheduleMenu => "Programación guionizada",
        TextKey::JsonDizqueTvScheduleMenu => "Programación JSON (dizqueTV)",
        TextKey::ResetAllPlayouts => "Reiniciar todos los playouts",
        TextKey::PlayoutBuildQueued => "Reconstrucción del playout en cola",
        TextKey::PlayoutBuildsQueued => "reconstrucciones de playouts en cola",
        TextKey::SearchForPlayouts => "Buscar playouts",
        TextKey::PlayoutDetail => "Detalle del playout",
        TextKey::ShowFiller => "Mostrar relleno",
        TextKey::EditPlayout => "Editar playout",
        TextKey::RefreshPlayout => "Actualizar playout",
        TextKey::ResetPlayout => "Reiniciar playout",
        TextKey::RebuildPlayout => "Actualizar playout",
        TextKey::PlayoutRebuildMode => "Acción",
        TextKey::ContinuePlayout => "Ampliar playout",
        TextKey::PlayoutContinueHelp => "Añadir programas después de la programación existente sin sustituirla.",
        TextKey::PlayoutRefreshHelp => "Reconstruir la programación futura continuando la rotación guardada.",
        TextKey::PlayoutResetHelp => "Iniciar una nueva rotación de programas.",
        TextKey::KeepCurrentProgramme => "Conservar el programa actual",
        TextKey::KeepCurrentProgrammeHelp => "Conservar el programa completo y los programas ya preparados por los reproductores. Los cambios se aplicarán después.",
        TextKey::ReplaceCurrentProgrammeHelp => "El programa actual puede interrumpirse.",
        TextKey::QueuePlayoutBuild => "Poner actualización en cola",
        TextKey::InvalidPlayoutBuildMode => "Elige una acción válida para el playout.",
        TextKey::PlayoutContinueStateIncomplete => "El estado guardado para continuar está incompleto. Se ha conservado la programación existente. Elige Actualizar o Reiniciar conservando el programa.",
        TextKey::PlayoutClassicTimelineRejected => "La programación contiene horarios de programas superpuestos o no válidos. Los programas publicados no cambian. Revisa la programación y vuelve a generarla desde un límite de programa verificado.",
        TextKey::ScheduleReset => "Reinicio de programación",
        TextKey::SchedulePlayoutReset => "Programar el reinicio del playout",
        TextKey::EditExternalJsonFile => "Editar archivo JSON externo",
        TextKey::DeletePlayout => "Eliminar playout",
        TextKey::Troubleshoot => "Solucionar problemas",
        TextKey::DailyResetTime => "Hora de reinicio diario",
        TextKey::DoNotAutomaticallyReset => "No reiniciar automáticamente",
        TextKey::SaveChanges => "Guardar cambios",
        TextKey::ExternalJsonFileLabel => "Archivo JSON externo",
        TextKey::EditExternalJsonFilePrompt => "Editar el archivo JSON externo del playout",
        TextKey::UnscheduledPlayoutItem => "NO PROGRAMADO",
        TextKey::DisabledChannelsAlreadyHavePlayout => {
            "Los canales deshabilitados ya tienen un playout"
        }
        TextKey::ProgramSchedule => "Programación de programas",
        TextKey::SequentialScheduleFileHelp => {
            "La ruta completa al archivo de programación secuencial (YAML)"
        }
        TextKey::BlockTemplatesAddedLater => "Las plantillas de bloques se añaden posteriormente",
        TextKey::UnsupportedPlayoutKind => "Tipo de playout no soportado.",
        TextKey::ClassicPlayout => "Playout clásico",
        TextKey::ClassicPlayoutState => "Estado del playout clásico",
        TextKey::ScanRefreshState => "Estado de actualización tras el análisis",
        TextKey::SubtitleEncoding => "Codificación de subtítulos",
        TextKey::SubtitleEncodingBrief => "{count} problemas de codificación de subtítulos; {unchecked} fuentes sin comprobar",
        TextKey::SubtitleEncodingMessage => "Los subtítulos locales programados requieren atención: {count} fuentes ilegibles o de codificación incierta; {unchecked} fuentes sin comprobar dentro del límite. Use el diagnóstico de reproducción para identificar los medios afectados. Convierta los subtítulos a UTF-8 o añada un archivo .charset con la codificación correcta y vuelva a ejecutar la comprobación de estado. Se comprueban los subtítulos locales de las próximas 24 horas; las fuentes remotas se comprueban al iniciar la reproducción.",
        TextKey::SubtitleCleanup => "Limpieza de subtítulos",
        TextKey::SubtitleCleanupMessage => "Limpieza pendiente: {count} registros de subtítulos sin propietario o de subtítulos externos sin ruta. La limpieza automática se ejecuta cada hora. Se conservan los archivos de subtítulos en caché.",
        TextKey::SubtitleCleanupBrief => "{count} registros de subtítulos pendientes de limpieza",
        TextKey::SubtitleCacheRepairPendingMessage => "La reparación de la caché de subtítulos no ha finalizado. Algunos subtítulos en caché podrían no mostrarse. El mantenimiento automático de la caché volverá a intentarlo. Si esta advertencia persiste, compruebe el acceso de escritura a la caché de subtítulos y el espacio disponible en el disco.",
        TextKey::SubtitleCacheRepairPendingBrief => "Reparación de la caché de subtítulos pendiente",
        TextKey::ArtworkOrphans => "Imágenes huérfanas",
        TextKey::ArtworkOrphansMessage => "Limpieza pendiente: {actors} registros de actores y {artwork} registros de imágenes sin propietario. La limpieza automática se ejecuta cada hora. Para solicitarla ahora, utilice POST /api/maintenance/clean_artwork. Se conservan los registros vinculados y las imágenes en caché referenciadas.",
        TextKey::ArtworkOrphansBrief => "{actors} registros de actores huérfanos y {artwork} registros de imágenes huérfanas",
        TextKey::ArtworkCardinality => "Cardinalidad de las imágenes",
        TextKey::Av1OutputCompatibility => "La salida AV1 requiere HLS nativo. Cambie el motor/modo del canal o seleccione H.264/HEVC en su perfil FFmpeg.",
        TextKey::HlsLiveDelivery => "Entrega HLS en directo",
        TextKey::BlockPlayout => "Playout por bloques",
        TextKey::ScriptedPlayout => "Programación guionizada",
        TextKey::AlternateSchedules => "Programaciones alternativas",
        TextKey::EditAlternateSchedules => "Editar programaciones alternativas",
        TextKey::PlayoutTemplates => "Plantillas de playout",
        TextKey::EditTemplates => "Editar plantillas",
        TextKey::DefaultDeco => "Deco por defecto",
        TextKey::EnableDefaultDeco => "Activar deco por defecto",
        TextKey::SaveDefaultDeco => "Guardar deco por defecto",
        TextKey::SaveScriptedSchedule => "Guardar programación guionizada",
        TextKey::EraseItems => "Borrar elementos",
        TextKey::ErasedPlayoutItems => "Elementos del playout borrados.",
        TextKey::SavedDefaultDeco => "Deco por defecto guardado.",
        TextKey::SavedScriptedSchedule => "Programación guionizada guardada.",
        TextKey::Maintenance => "Mantenimiento",
        TextKey::SaveAlternateSchedules => "Guardar programaciones alternativas",
        TextKey::AddAlternateSchedule => "Añadir programación alternativa",
        TextKey::SaveTemplates => "Guardar plantillas",
        TextKey::PreviewCalendar => "Vista previa del calendario",
        TextKey::EditContent => "Editar contenido",
        TextKey::PlayoutNestedCatchAllHelp => {
            "En orden de prioridad de arriba a abajo. La entrada inferior coincidirá siempre con todos los días y todos los meses como una red de seguridad."
        }
        TextKey::PlayoutNestedPriorityHelp => "En orden de prioridad de arriba a abajo.",
        TextKey::DaysOfWeek => "Días de la semana",
        TextKey::DaysOfMonth => "Días del mes",
        TextKey::Months => "Meses",
        TextKey::LimitToDateRange => "Limitar al rango de fechas",
        TextKey::StartDay => "Día de inicio",
        TextKey::EndDay => "Día de fin",
        TextKey::Enable => "Activar",
        TextKey::Up => "Arriba",
        TextKey::Down => "Abajo",
        TextKey::Weekdays => "Días laborables",
        TextKey::Weekends => "Fines de semana",
        TextKey::Sunday => "Domingo",
        TextKey::Monday => "Lunes",
        TextKey::Tuesday => "Martes",
        TextKey::Wednesday => "Miércoles",
        TextKey::Thursday => "Jueves",
        TextKey::Friday => "Viernes",
        TextKey::Saturday => "Sábado",
        TextKey::January => "Enero",
        TextKey::February => "Febrero",
        TextKey::March => "Marzo",
        TextKey::April => "Abril",
        TextKey::May => "Mayo",
        TextKey::June => "Junio",
        TextKey::July => "Julio",
        TextKey::August => "Agosto",
        TextKey::September => "Septiembre",
        TextKey::October => "Octubre",
        TextKey::November => "Noviembre",
        TextKey::December => "Diciembre",
        TextKey::JanuaryShort => "Ene",
        TextKey::FebruaryShort => "feb",
        TextKey::MarchShort => "mar",
        TextKey::AprilShort => "Abr",
        TextKey::MayShort => "may",
        TextKey::JuneShort => "jun",
        TextKey::JulyShort => "jul",
        TextKey::AugustShort => "Ago",
        TextKey::SeptemberShort => "sept",
        TextKey::OctoberShort => "oct",
        TextKey::NovemberShort => "nov",
        TextKey::DecemberShort => "Dic",
        TextKey::ElementGroups => "Grupos de elementos",
        TextKey::ElementGroupDescription => "Gestiona el teletexto y los gráficos de uno o varios canales en conjunto.",
        TextKey::ElementGroupAdd => "Añadir grupo",
        TextKey::ElementGroupSearch => "Grupo, elemento o canal",
        TextKey::ElementGroupAllTypes => "Todos los tipos",
        TextKey::ElementGroupWithText => "Con teletexto",
        TextKey::ElementGroupWithGraphics => "Con gráficos",
        TextKey::ElementGroupWithBoth => "Con ambos tipos",
        TextKey::ElementGroupAllChannels => "Todos los canales",
        TextKey::ElementGroupUnlinked => "Sin vincular",
        TextKey::ElementGroupLinkedTo => "Vinculado a",
        TextKey::ElementGroupItem => "elemento",
        TextKey::ElementGroupItems => "elementos",
        TextKey::ElementGroupPage => "página",
        TextKey::ElementGroupPages => "páginas",
        TextKey::ElementGroupGraphic => "gráfico",
        TextKey::ElementGroupGraphics => "gráficos",
        TextKey::ElementGroupChannel => "canal",
        TextKey::ElementGroupChannels => "canales",
        TextKey::ElementGroupOne => "grupo",
        TextKey::ElementGroupMany => "grupos",
        TextKey::ElementGroupLink => "Vincular",
        TextKey::ElementGroupExport => "Exportar",
        TextKey::ElementGroupEmpty => "No se han encontrado grupos",
        TextKey::ElementGroupHelp => "¿Qué ocurre con los elementos individuales?",
        TextKey::ElementGroupHelpBody => "Un elemento puede pertenecer a varios grupos. Al desvincular un grupo, se conservan los vínculos individuales y los de otros grupos. Puedes exportar un grupo incluso antes de vincularlo.",
        TextKey::ElementGroupJs => "Activa JavaScript para editar grupos, vincular canales y revisar las exportaciones.",
        TextKey::ElementGroupEdit => "Editar grupo",
        TextKey::ElementGroupName => "Nombre del grupo",
        TextKey::ElementGroupElements => "Elementos",
        TextKey::ElementGroupFind => "Buscar en la biblioteca",
        TextKey::ElementGroupByName => "Nombre o número de página",
        TextKey::ElementGroupSave => "Guardar grupo",
        TextKey::ElementGroupLinkChannels => "Vincular canales",
        TextKey::ElementGroupFindChannel => "Buscar canales",
        TextKey::ElementGroupByNumber => "Número o nombre del canal",
        TextKey::ElementGroupAlreadyLinked => "Ya vinculado",
        TextKey::ElementGroupLinkHelp => "Desmarca un canal para desvincularlo de este grupo. Revisa los efectos en cada canal antes de aplicar los cambios.",
        TextKey::ElementGroupReview => "Revisar cambios",
        TextKey::ElementGroupImpact => "Efectos por canal",
        TextKey::ElementGroupUsed => "Este número de página está ocupado. Se conservará la página actual.",
        TextKey::ElementGroupShared => "Esta página ya tiene un número en este canal. Comparte la página para conservarlo.",
        TextKey::ElementGroupResolve => "Elige una solución",
        TextKey::ElementGroupReuse => "Compartir la página",
        TextKey::ElementGroupUse => "Usar la página",
        TextKey::ElementGroupSkip => "Omitir este canal",
        TextKey::ElementGroupSkipped => "Omitido",
        TextKey::ElementGroupUnlink => "Desvincular grupo",
        TextKey::ElementGroupNewLink => "Nuevo vínculo",
        TextKey::ElementGroupUpdated => "Actualizar el contenido del grupo",
        TextKey::ElementGroupNoChange => "Sin cambios",
        TextKey::ElementGroupRetained => "Se conservan por otros vínculos",
        TextKey::ElementGroupRemoved => "Eliminados del grupo",
        TextKey::ElementGroupUnchanged => "Se conservan los programas actuales y los vínculos individuales.",
        TextKey::ElementGroupKeepItems => "Se conservarán los elementos de la biblioteca y las publicaciones pendientes.",
        TextKey::ElementGroupRename => "Para exportar, elige un nombre de grupo sin rutas, enlaces ni credenciales.",
        TextKey::ElementGroupStream => "Los gráficos se aplicarán al volver a iniciar la emisión si se transcodifica el vídeo. El vídeo copiado no cambiará.",
        TextKey::ElementGroupPending => "Teletexto pendiente de publicación",
        TextKey::ElementGroupPendingHelp => "La emisión actual se mantendrá hasta que publiques los cambios de cada canal.",
        TextKey::ElementGroupPublish => "Ir a la publicación",
        TextKey::ElementGroupExportTitle => "Exportar grupo",
        TextKey::ElementGroupInFile => "En el archivo del grupo",
        TextKey::ElementGroupFiles => "Archivos necesarios",
        TextKey::ElementGroupIncludes => "Páginas de teletexto y vínculos dentro del grupo",
        TextKey::ElementGroupImages => "Imágenes incluidas",
        TextKey::ElementGroupFonts => "Fuentes necesarias en el servidor de destino",
        TextKey::ElementGroupExcluded => "Se excluye de la exportación",
        TextKey::ElementGroupExportHelp => "El archivo utiliza los números de página originales. Los vínculos con canales, los números personalizados de cada canal, las bibliotecas multimedia, las rutas locales y las credenciales se quedan en este servidor.",
        TextKey::ElementGroupDownload => "Descargar ZIP",
        TextKey::ElementGroupMissing => "Falta un archivo",
        TextKey::ElementGroupMissingHelp => "Restaura los archivos que faltan o elimina los elementos afectados antes de vincular canales nuevos o exportar el grupo. Puedes seguir desvinculando canales.",
        TextKey::ElementGroupBlocked => "Exportación bloqueada",
        TextKey::ElementGroupLocal => "Requiere recursos locales",
        TextKey::ElementGroupInvalid => "Escribe un nombre para el grupo y selecciona al menos un elemento.",
        TextKey::ElementGroupDuplicate => "Ya existe un grupo con este nombre. Elige otro.",
        TextKey::ElementGroupDuplicatePage => "Elige una sola página de teletexto por número de página.",
        TextKey::ElementGroupStale => "El grupo o alguno de sus recursos ha cambiado. Vuelve a cargar la página y revisa los cambios de nuevo.",
        TextKey::ElementGroupUnavailable => "El grupo no está disponible. Vuelve a intentarlo más tarde.",
        TextKey::TeletextElementInGroup => "Un grupo de elementos utiliza esta página. Elimina la página del grupo o desvincula el canal antes de continuar.",
        TextKey::ElementGroupNoPublication => "No hace falta publicar",
        TextKey::ElementGroupOutputOff => "La emisión de teletexto está desactivada. Actívala en los ajustes del canal.",
        TextKey::ElementGroupNoFreePage => "No quedan números de página de teletexto libres en este canal.",
        TextKey::ElementGroupExportUnavailable => "No se ha podido exportar este grupo. Comprueba sus recursos y vuelve a revisar el grupo.",
        TextKey::TeletextElements => "Elementos de teletexto",
        TextKey::TeletextElementsHelp => "Páginas de teletexto propias, por ejemplo hechas con QTeletextMaker. Añádelas a un canal desde su página de teletexto.",
        TextKey::NoTeletextElements => "Aún no hay elementos de teletexto",
        TextKey::NoTeletextElementsHelp => "Sube un archivo TTI, por ejemplo de QTeletextMaker.",
        TextKey::UploadTeletextPage => "Subir página",
        TextKey::UploadTeletextPageHelp => "Verás una vista previa justo después de subirla. El nombre y el número de página salen del archivo; puedes cambiarlos después.",
        TextKey::TeletextElementChannelErrorElement => "Elige una página de la biblioteca.",
        TextKey::TeletextElementChannelErrorPageInUse => "Otra página propia ya usa este número de página en este canal.",
        TextKey::TeletextElementChannelSaved => "Página propia guardada.",
        TextKey::TeletextElementChannelRemoved => "Página propia quitada de este canal.",
        TextKey::TeletextElementChannelClash => "Se solapa con {addon}",
        TextKey::TeletextElementChannelLinked => "Sale al publicar",
        TextKey::TeletextElementChannelKind => "página propia",
        TextKey::TeletextElementChannelUnavailable => "Ahora no se pueden cargar las páginas propias.",
        TextKey::TeletextElementChannelOneOn => "1 activa",
        TextKey::TeletextElementChannelCountOn => "{count} activas",
        TextKey::TeletextElementChannelEmptyHelp => "Añade abajo una página de la biblioteca de elementos de teletexto.",
        TextKey::TeletextElementChannelNoLibrary => "La biblioteca está vacía. Sube primero una página.",
        TextKey::TeletextElementChannelAllLinked => "Todas las páginas de la biblioteca ya están en este canal.",
        TextKey::TeletextElementChannelElement => "Página de la biblioteca",
        TextKey::TeletextElementChannelPage => "Número de página en este canal",
        TextKey::TeletextElementChannelPageHelp => "Deja el número vacío para usar el del elemento.",
        TextKey::TeletextElementChannelAdd => "Añadir página",
        TextKey::TeletextElementChannelBroadcastHelp => "Las páginas activadas salen con Comprobar y publicar abajo. Los campos se rellenan al comprobar; la actualización automática tras publicar llegará más adelante.",
        TextKey::TeletextCustomPageIssuePageNumber => "Los números de página con letras no se pueden elegir en un receptor. Usa 100–899.",
        TextKey::TeletextCustomPageIssueUnsetField => "Un campo aún no tiene vínculo de datos. Configúralo en el elemento.",
        TextKey::TeletextCustomPageIssueUnreadable => "Esta página no se puede leer. Súbela de nuevo o desactívala.",
        TextKey::TeletextCustomPageIssueDoubleHeight => "Una línea de doble altura oculta texto en la fila de abajo o está en la fila 23 o 24. Vacía esa fila en el elemento.",
        TextKey::TeletextCustomPagesBlocked => "Algunas páginas propias aún no pueden salir. En Páginas propias verás el motivo de cada página.",
        TextKey::TeletextElementChannelLibrary => "Abrir elementos de teletexto",
        TextKey::TeletextElementChannelState => "En este canal",
        TextKey::TeletextElementChannelOn => "Activada",
        TextKey::TeletextElementAdvanced => "Avanzado",
        TextKey::TeletextElementCharacterSet => "Juego de caracteres (designación)",
        TextKey::TeletextElementCountChannels => "{count} canales",
        TextKey::TeletextElementOneChannel => "1 canal",
        TextKey::TeletextElementCountFieldsLinked => "{count} campos vinculados",
        TextKey::TeletextElementOneFieldLinked => "1 campo vinculado",
        TextKey::TeletextElementCountFieldsToChoose => "{count} campos por configurar",
        TextKey::TeletextElementOneFieldToChoose => "1 campo por configurar",
        TextKey::TeletextElementCountSubpages => "{count} subpáginas",
        TextKey::TeletextElementOneSubpage => "1 subpágina",
        TextKey::TeletextElementDeleteConfirm => "Sí, eliminar este elemento de teletexto.",
        TextKey::TeletextElementDeleteConfirmUsed => "Sí, eliminar. También se quitará de {count} canal(es).",
        TextKey::TeletextElementDeleteElement => "Eliminar elemento de teletexto",
        TextKey::TeletextElementDeleted => "Elemento de teletexto eliminado.",
        TextKey::TeletextElementDetails => "Detalles",
        TextKey::TeletextElementDownloadTti => "Descargar (TTI)",
        TextKey::TeletextElementEnhancementPackets => "Paquetes de mejora (X/26–X/28)",
        TextKey::TeletextElementErrorConfirmDelete => "Marca la casilla para confirmar la eliminación.",
        TextKey::TeletextElementErrorCycle => "Elige un tiempo entre 1 y 600 segundos.",
        TextKey::TeletextElementErrorDamaged => "Este archivo no contiene una página de teletexto legible.",
        TextKey::TeletextElementErrorDuplicateName => "Otro elemento de teletexto ya tiene este nombre.",
        TextKey::TeletextElementErrorEmpty => "Elige un archivo para subir.",
        TextKey::TeletextElementErrorFields => "No se pudieron guardar estas opciones de campos.",
        TextKey::TeletextElementErrorFormat => "Usa un archivo TTI, T42, EP1 o HTT.",
        TextKey::TeletextElementErrorName => "Escribe un nombre de 100 caracteres como máximo.",
        TextKey::TeletextElementErrorPageNumber => "Escribe un número de página de 100 a 899.",
        TextKey::TeletextElementErrorStale => "Otra persona cambió este elemento. Revisa la página y vuelve a intentarlo.",
        TextKey::TeletextElementErrorTooLarge => "El archivo supera los 256 KB.",
        TextKey::TeletextElementField => "Campo",
        TextKey::TeletextElementFieldChooseData => "Por elegir",
        TextKey::TeletextElementFieldData => "Datos",
        TextKey::TeletextElementFieldLinks => "Vínculos de datos",
        TextKey::TeletextElementFieldLinksHelp => "Elige qué datos escribe ErsatzRS en cada campo.",
        TextKey::TeletextElementFieldMarkerTip => "En tu editor, escribe un signo de porcentaje, un nombre y más signos donde irán los datos, por ejemplo %NOW%%%%%%. Toda la secuencia es el ancho del campo. Tras subirla eliges los datos de cada campo.",
        TextKey::TeletextElementFieldMarkerTipTitle => "Consejo: lugares para datos dinámicos",
        TextKey::TeletextElementFieldPosition => "subpágina {subpage}, fila {row}, columna {column}, {length} caracteres",
        TextKey::TeletextElementFieldsCutHelp => "El texto demasiado largo se corta en el ancho del campo para que el diseño no se mueva.",
        TextKey::TeletextElementFile => "Archivo",
        TextKey::TeletextElementFileFormatsHelp => "TTI, T42, EP1 o HTT · máximo 256 KB · una página, con o sin subpáginas",
        TextKey::TeletextElementFileHelp => "Para cambiar el diseño, descárgalo, edítalo en QTeletextMaker y sube la nueva versión.",
        TextKey::TeletextElementFileName => "Nombre de archivo",
        TextKey::TeletextElementHeaderRowHelp => "El canal rellena la fila de cabecera con su número de página y su reloj.",
        TextKey::TeletextElementLevel1PreviewNote => "La vista previa muestra la página de nivel 1. Las mejoras (X/26–X/28) se conservan en el archivo, pero no se dibujan aquí.",
        TextKey::TeletextElementLinked => "Activado",
        TextKey::TeletextElementNewVersion => "Nueva versión",
        TextKey::TeletextElementNewVersionHelp => "Las opciones de campos se mantienen si los mismos campos siguen en la página.",
        TextKey::TeletextElementNoFields => "No hay campos en esta página",
        TextKey::TeletextElementNotFound => "Este elemento de teletexto no existe (ya).",
        TextKey::TeletextElementNotUsed => "Sin usar",
        TextKey::TeletextElementOff => "Desactivado",
        TextKey::TeletextElementPageNumber => "Página",
        TextKey::TeletextElementPreviewAsDesigned => "Tal como se diseñó (sin datos)",
        TextKey::TeletextElementPreviewWith => "Vista previa con datos de",
        TextKey::TeletextElementRevision => "Revisión",
        TextKey::TeletextElementSaveDetails => "Guardar detalles",
        TextKey::TeletextElementSaveFieldLinks => "Guardar vínculos",
        TextKey::TeletextElementSavedDetails => "Detalles guardados.",
        TextKey::TeletextElementSavedFields => "Vínculos guardados.",
        TextKey::TeletextElementSavedReplaced => "Nueva versión subida.",
        TextKey::TeletextElementSavedUploaded => "Página subida. Revisa la vista previa y elige los datos de los campos.",
        TextKey::TeletextElementShowPreview => "Mostrar vista previa",
        TextKey::TeletextElementSourceChannelName => "Nombre del canal",
        TextKey::TeletextElementSourceChannelNumber => "Número del canal",
        TextKey::TeletextElementSourceDate => "Fecha",
        TextKey::TeletextElementSourceFormat => "Formato subido",
        TextKey::TeletextElementSourceNextStart => "A continuación: hora de inicio",
        TextKey::TeletextElementSourceNextTitle => "A continuación: título",
        TextKey::TeletextElementSourceNowStart => "Ahora: hora de inicio",
        TextKey::TeletextElementSourceNowTitle => "Ahora: título",
        TextKey::TeletextElementSourceStatic => "Texto fijo",
        TextKey::TeletextElementSourceTime => "Hora",
        TextKey::TeletextElementSourceUnset => "— Dejar como se diseñó —",
        TextKey::TeletextElementStaticTextPlaceholder => "Texto fijo",
        TextKey::TeletextElementStepPutOnChannel => "Poner en un canal",
        TextKey::TeletextElementStepUploaded => "Subido",
        TextKey::TeletextElementSteps => "Pasos",
        TextKey::TeletextElementSubpage => "subpágina",
        TextKey::TeletextElementSubpageCycle => "Tiempo por subpágina (segundos)",
        TextKey::TeletextElementSubpageCycleHelp => "Cuánto dura cada subpágina antes de mostrar la siguiente.",
        TextKey::TeletextElementSuggestedPageNumber => "Número de página sugerido",
        TextKey::TeletextElementSuggestedPageNumberHelp => "Un canal puede elegir otro número.",
        TextKey::TeletextElementUpdatedAt => "Último cambio",
        TextKey::TeletextElementUploadNewVersion => "Subir nueva versión",
        TextKey::TeletextElementUsageEmpty => "Aún no está en ningún canal. Añádelo desde la página de teletexto de un canal.",
        TextKey::TeletextElementUsedOn => "Usado en",
        TextKey::TeletextElementUsedOnHelp => "Canales que muestran esta página. Se vincula en la página de teletexto del canal.",
        TextKey::TeletextElementWarningEnhancements => "Los datos de mejora de este formato no se importaron; la página de nivel 1 está completa.",
        TextKey::TeletextElementWarningExtraPages => "El archivo tenía más de una página; solo se conservó la primera.",
        TextKey::TeletextElementWarningLanguage => "El código de idioma del archivo es desconocido; se usa el juego de caracteres inglés.",
        TextKey::TeletextElementWarningSkippedRecords => "Se omitieron algunas líneas ilegibles del archivo.",
        TextKey::TeletextElementWarningSubpages => "Solo se conservaron las primeras 64 subpáginas.",
        TextKey::PlayAll => "Reproducir todo",
        TextKey::Playlist => "Lista de reproducción",
        TextKey::PlaylistAdded => "Lista de reproducción añadida.",
        TextKey::PlaylistDeleted => "Lista de reproducción eliminada.",
        TextKey::PlaylistGroup => "Grupo de listas de reproducción",
        TextKey::PlaylistGroupAdded => "Grupo de listas de reproducción añadido.",
        TextKey::PlaylistGroupDeleted => "Grupo de listas de reproducción eliminado.",
        TextKey::PlaylistGroupName => "Nombre del grupo de listas de reproducción",
        TextKey::PlaylistGroups => "Grupos de listas de reproducción",
        TextKey::PlaylistItem => "Elemento de lista de reproducción",
        TextKey::PlaylistItems => "Elementos de lista de reproducción",
        TextKey::PlaylistName => "Nombre de la lista de reproducción",
        TextKey::PlaylistNotFound => "Lista de reproducción no encontrada.",
        TextKey::PlaylistPlayoutPreview => "Vista previa del playout de la lista de reproducción",
        TextKey::PlaylistPreviewEmpty => {
            "La vista previa del playout de la lista de reproducción no tiene elementos"
        }
        TextKey::Playlists => "Listas de reproducción",
        TextKey::ProbeForInterlacedFrames => "Búsqueda de tramas entrelazadas",
        TextKey::PreferredAudioLanguage => "Idioma de audio preferido",
        TextKey::DefaultSubtitleLanguage => "Idioma de subtítulos por defecto",
        TextKey::FallbackSubtitleLanguage => "Idioma de subtítulos de respaldo",
        TextKey::OriginalLanguageOption => "Original (und)",
        TextKey::UndefinedLanguageOption => "No definido (und)",
        TextKey::Previous24Hours => "Anterior 24h",
        TextKey::PreviousPage => "Página anterior",
        TextKey::RerunCollections => "Colecciones de retransmisiones",
        TextKey::RerunCollection => "Colección de retransmisiones",
        TextKey::RerunCollectionActionFailed => {
            "La acción de la colección de retransmisiones ha fallado."
        }
        TextKey::RerunCollectionDeleted => "Colección de retransmisiones eliminada.",
        TextKey::RerunCollectionNameRequired => {
            "¡El nombre de la colección de retransmisiones es obligatorio!"
        }
        TextKey::RerunCollectionSaved => "Colección de retransmisiones guardada.",
        TextKey::RerunPlaybackOrder => "Orden de reproducción de retransmisiones",
        TextKey::RemoteStreams => "Flujos remotos",
        TextKey::RemoteStream => "Flujo remoto",
        TextKey::PublishedOptions => "Opciones publicadas",
        TextKey::PlaybackHealth => "Estado de reproducción",
        TextKey::Configure => "Configurar",
        TextKey::Watch => "Ver",
        TextKey::RemoteStreamPlaylists => "Listas de reproducción de flujos remotos",
        TextKey::PlaylistUrl => "URL de la lista de reproducción",
        TextKey::Extractor => "Extractor",
        TextKey::DestinationFolder => "Carpeta de destino",
        TextKey::SyncInterval => "Intervalo de sincronización",
        TextKey::MaxItems => "Máximo de elementos",
        TextKey::RemovedEntries => "Entradas eliminadas",
        TextKey::CreateOrderedPlaylist => "Crear una lista de reproducción ordenada",
        TextKey::SyncNow => "Sincronizar ahora",
        TextKey::LastSync => "Última sincronización",
        TextKey::NeverSynced => "Nunca sincronizado",
        TextKey::ManagedManifestReadOnly => {
            "Este manifiesto creado manualmente es de solo lectura aquí."
        }
        TextKey::Truncated => "Truncado",
        TextKey::MissingDuration => "Falta duración",
        TextKey::Orphaned => "Huérfano",
        TextKey::Materialized => "Materializado",
        TextKey::State => "Estado",
        TextKey::Upstream => "Flujo ascendente",
        TextKey::NewestFirst => "Más reciente primero",
        TextKey::Keep => "Mantener",
        TextKey::ResetChannels => "Reiniciar canales",
        TextKey::RowsPerPage => "Filas por página",
        TextKey::Save => "Guardar",
        TextKey::SaveMultiCollection => "Guardar colección multi",
        TextKey::SavePlaylist => "Guardar lista de reproducción",
        TextKey::SaveTroubleshootingReportsToDisk => {
            "Guardar informes de solución de problemas en disco"
        }
        TextKey::SaveAsSmartCollection => "Guardar como colección inteligente",
        TextKey::SearchQueryRequired => "La consulta de búsqueda es obligatoria",
        TextKey::SaveSettings => "Guardar configuración",
        TextKey::Scanner => "Escáner",
        TextKey::ScanningMinimumLogLevel => "Nivel mínimo de registro de escaneo",
        TextKey::Scheduling => "Programación",
        TextKey::SchedulingMinimumLogLevel => "Nivel mínimo de registro de programación",
        TextKey::StartWithWindows => "Iniciar ErsatzRS cuando me conecto a Windows",
        TextKey::StartWithWindowsHelp => {
            "Iniciar automáticamente el lanzador de la bandeja para el usuario actual de Windows."
        }
        TextKey::Schedules => "Programaciones",
        TextKey::AddSchedule => "Añadir programación",
        TextKey::AddScheduleItem => "Añadir elemento de programación",
        TextKey::AddSmartCollection => "Añadir colección inteligente",
        TextKey::Album => "Álbum",
        TextKey::Chronological => "Cronológico",
        TextKey::CollectionSize => "Tamaño de colección",
        TextKey::CollectionType => "Tipo de colección",
        TextKey::Count => "Recuento",
        TextKey::CopySchedule => "Copiar programación",
        TextKey::CopyScheduleItem => "Copiar elemento de programación",
        TextKey::CustomTitle => "Título personalizado",
        TextKey::DeleteSchedule => "Eliminar programación",
        TextKey::DeleteScheduleItem => "Eliminar elemento de programación",
        TextKey::DeleteSmartCollection => "Eliminar colección inteligente",
        TextKey::DetailRowsPerPage => "Filas de detalle por página",
        TextKey::Director => "Dirección",
        TextKey::Directors => "Dirección",
        TextKey::DiscardToFillAttempts => "Intentos de descarte para completar",
        TextKey::Duration => "Duración",
        TextKey::Dynamic => "Dinámico",
        TextKey::EditFillerPreset => "Editar preajuste de relleno",
        TextKey::EditProperties => "Editar propiedades",
        TextKey::EditScheduleItems => "Editar elementos de programación",
        TextKey::EditSmartCollection => "Editar colección inteligente",
        TextKey::EnterNameForNewSchedule => "Introduce un nombre para la nueva programación",
        TextKey::Fixed => "Fijo",
        TextKey::FixedStartTimeBehavior => "Comportamiento de la hora de inicio fija",
        TextKey::Flood => "Rellenar",
        TextKey::Flexible => "Flexible",
        TextKey::FlexibleStartSoonAsPossible => "Flexible: iniciar lo antes posible",
        TextKey::FlexibleStartSoonAsPossibleAfterStartTime => {
            "Flexible: iniciar lo antes posible después de la hora de inicio"
        }
        TextKey::FillWithGroupMode => "Modo Completar con grupo (serie o artista)",
        TextKey::GraphicsElements => "Elementos gráficos",
        TextKey::AddGraphicsElement => "Añadir elemento gráfico",
        TextKey::DrawtextRendererOption => "Drawtext — dinámico/basado en archivo",
        TextKey::GraphicsMetadataRefreshSeconds => "Actualizar metadatos del programa (segundos)",
        TextKey::GraphicsMetadataRefreshHelp => "0 conserva los metadatos del inicio. 5–60 vuelve a cargar los detalles del programa y las variables del elemento. El reloj de Drawtext y la recarga del archivo de FFmpeg son independientes; drawvg usa los datos del inicio.",
        TextKey::GraphicsMetadataRefreshBounds => "Usa 0 para conservar los datos del inicio o 5–60 segundos para actualizar los metadatos.",
        TextKey::ProgrammeTemplateHelp => "CurrentProgramme, NextProgramme, ContinuingProgramme y LaterToday identifican programas completos. Oculta el texto no disponible con {{ NextProgramme.Title | default(\"\", true) }}. Epg sigue disponible.",
        TextKey::GraphicsItemVariables => "Variables de este elemento (JSON)",
        TextKey::GraphicsItemVariablesHelp => "Las sustituciones se aplican a los gráficos seleccionados de este elemento programado. Un objeto vacío usa los metadatos nativos del programa. El guardado diferido se aplica a los nuevos elementos generados.",
        TextKey::GraphicsPreviewAmbiguous => "Varios contenidos programados se superponen en esta fecha. No se puede elegir un programa de forma segura.",
        TextKey::GraphicsContextPreview => "Vista previa del texto del programa",
        TextKey::GraphicsContextPreviewHelp => "Resolver el borrador con el canal elegido, el contenido realmente programado y sus variables. Esta vista textual no muestra las medidas de la fuente ni la posición.",
        TextKey::GraphicsPreviewTimeHelp => "Introduzca una fecha ISO con desplazamiento horario, por ejemplo 2026-10-05T21:30:00+02:00. Las fechas históricas usan la programación guardada.",
        TextKey::GraphicsPreviewSavedHelp => "Sin JavaScript, la vista previa usa el texto guardado. Guarde el borrador antes de verlo.",
        TextKey::GraphicsItemVariablesInvalid => "Use objetos JSON para los elementos gráficos seleccionados, con un máximo de 64 KiB por elemento.",
        TextKey::DrawtextSettings => "Configuración de Drawtext",
        TextKey::DrawvgRendererOption => "Drawvg — estático/vectorial",
        TextKey::EditGraphicsElement => "Editar elemento gráfico",
        TextKey::FontFile => "Archivo de fuente",
        TextKey::FontFileOptionalHelp => {
            "Opcional. Déjalo vacío para usar la fuente Roboto incluida."
        }
        TextKey::GraphicsElement => "Elemento gráfico",
        TextKey::GraphicsElementConfigInvalid => {
            "Este elemento gráfico de texto tiene una configuración no válida y no se ha modificado."
        }
        TextKey::GraphicsElementKindImage => "Imagen",
        TextKey::GraphicsElementKindMotion => "Movimiento",
        TextKey::GraphicsElementKindScript => "Script",
        TextKey::GraphicsElementKindSubtitle => "Subtítulo",
        TextKey::GraphicsElementKindText => "Texto",
        TextKey::GraphicsElementNameTooLong => "El nombre debe tener 50 caracteres o menos.",
        TextKey::GraphicsElementNotEditable => "No editable aquí",
        TextKey::GraphicsElementNotFound => "No se encontró el elemento gráfico.",
        TextKey::GraphicsElementNotText => {
            "Aquí solo se pueden editar elementos gráficos de texto."
        }
        TextKey::GraphicsElementSaved => "Elemento gráfico guardado.",
        TextKey::GraphicsElementSaveFailed => "No se pudo guardar el elemento gráfico.",
        TextKey::GraphicsElementType => "Tipo",
        TextKey::GraphicsExistingDrawvgHelp => {
            "Los elementos existentes y los nuevos usan Drawvg de forma predeterminada."
        }
        TextKey::GraphicsStreamRestartHelp => {
            "Los cambios afectan a los flujos que se inicien después y no reinician los flujos activos."
        }
        TextKey::NoGraphicsElements => "No se encontraron elementos gráficos.",
        TextKey::RefreshPeriodBounds => {
            "El periodo de actualización debe estar entre 250 y 60000 milisegundos."
        }
        TextKey::RefreshPeriodMilliseconds => "Periodo de actualización (milisegundos)",
        TextKey::ReloadFrameInterval => "Intervalo de fotogramas para recarga",
        TextKey::ReloadFrameIntervalBounds => {
            "El intervalo de fotogramas para recarga debe ser al menos 1."
        }
        TextKey::Renderer => "Renderizador",
        TextKey::SaveGraphicsElement => "Guardar elemento gráfico",
        TextKey::TextTemplate => "Plantilla de texto",
        TextKey::TextTemplateRequired => "La plantilla de texto es obligatoria.",
        TextKey::TextTemplateTooLong => "La plantilla debe ser texto UTF-8 válido de hasta 64 KiB.",
        TextKey::GraphicsIds => "Id. de elementos gráficos",
        TextKey::Genres => "Géneros",
        TextKey::GroupName => "Nombre del grupo",
        TextKey::GroupMultiPartEpisodesHelp => "Agrupar episodios de varias partes al mezclar",
        TextKey::GuideMode => "Modo de guía",
        TextKey::KeepMultiPartEpisodesTogether => "Mantener juntos los episodios de varias partes",
        TextKey::Marathon => "Maratón",
        TextKey::MarathonBatchSize => "Tamaño del lote de maratón",
        TextKey::MarathonBatchSizeHelp => {
            "Número de elementos que se reproducirán de cada grupo antes de avanzar; si se deja vacío o se indica cero, se reproducirán todos"
        }
        TextKey::MarathonGroupBy => "Agrupar maratón por",
        TextKey::MarathonShuffleGroups => "Mezclar grupos del maratón",
        TextKey::MarathonShuffleItems => "Mezclar elementos del maratón",
        TextKey::MidRollFiller => "Relleno intermedio",
        TextKey::MidRoll => "Intermedio",
        TextKey::MoveDown => "Bajar",
        TextKey::MoveUp => "Subir",
        TextKey::ReorderPlaylistItem => "Arrastrar para reordenar el elemento de la lista",
        TextKey::MultiEpisodeGroupSize => "Tamaño del grupo de varios episodios",
        TextKey::MultiEpisodeShuffle => "Mezcla de varios episodios",
        TextKey::Multiple => "Múltiple",
        TextKey::MultipleCount => "Recuento múltiple",
        TextKey::MultipleCountHelp => {
            "Puede ser una expresión con 'count' (tamaño de la colección) y 'random' (de 0 a count-1)"
        }
        TextKey::MultipleMode => "Modo múltiple",
        TextKey::NewScheduleName => "Nuevo nombre de programación",
        TextKey::NewSmartCollection => "Nueva colección inteligente",
        TextKey::NoScheduleItems => "No hay elementos de programación.",
        TextKey::NoSchedules => "No hay programaciones.",
        TextKey::Normal => "Normal",
        TextKey::Offline => "Sin conexión",
        TextKey::One => "Uno",
        TextKey::OrderedGroups => "Grupos ordenados",
        TextKey::Playback => "Reproducción",
        TextKey::PlaybackOrder => "Orden de reproducción",
        TextKey::PlaybackOrderUpdateFailed => "No se ha podido actualizar el orden de reproducción",
        TextKey::PlaybackOrderUpdated => "Orden de reproducción actualizado.",
        TextKey::PlaylistItemSize => "Tamaño del elemento de lista de reproducción",
        TextKey::PlayoutDurationHours => "Horas de duración del playout",
        TextKey::PlayoutDurationMinutes => "Minutos de duración del playout",
        TextKey::PostRollFiller => "Relleno posterior",
        TextKey::PostRoll => "Posterior",
        TextKey::PreRollFiller => "Relleno previo",
        TextKey::PreRoll => "Previo",
        TextKey::Random => "Aleatorio",
        TextKey::RandomCount => "Recuento aleatorio",
        TextKey::RandomRotation => "Rotación aleatoria",
        TextKey::RemainingDurationHelp => {
            "duración del contenido después de este punto intermedio, en segundos"
        }
        TextKey::RandomStartPoint => "Punto de inicio aleatorio",
        TextKey::RemoveFailed => "No se ha podido quitar",
        TextKey::RemovedFromCollection => "Quitado de la colección.",
        TextKey::RemoveFromCollection => "Quitar de la colección",
        TextKey::Rename => "Renombrar",
        TextKey::RenameFailed => "No se ha podido renombrar",
        TextKey::ReorderFailed => "No se ha podido reordenar",
        TextKey::RerunFirstRun => "Reposición del primer pase",
        TextKey::RerunRerun => "Reposición repetida",
        TextKey::ReadOnlyTwentyFourHourPlayoutView => {
            "Vista de solo lectura de 24 horas de los elementos del playout programados."
        }
        TextKey::SaveSchedule => "Guardar programación",
        TextKey::SaveScheduleItems => "Guardar elementos de programación",
        TextKey::ScheduleSaveDeferred => "Guardar para la próxima ampliación",
        TextKey::ScheduleSaveAndRefresh => "Guardar y actualizar",
        TextKey::ScheduleDeferredHelp => "Guardar para la próxima ampliación conserva los programas publicados y la rotación. Admite cambios de relleno, gráficos, guía y pistas. Los cambios de fuentes, orden o estructura requieren Guardar y actualizar.",
        TextKey::ScheduleDeferredPending => "Esperando la próxima ampliación",
        TextKey::ScheduleDeferredApplied => "Aplicado desde",
        TextKey::ScheduleDeferredBoundary => "Ya programado hasta",
        TextKey::ScheduleDeferredLastBuild => "Última generación",
        TextKey::ScheduleDeferredBuildSucceeded => "Completada",
        TextKey::ScheduleDeferredSaved => "Guardado; los programas publicados no cambian.",
        TextKey::ScheduleDeferredIncompatible => "El guardado diferido no puede cambiar fuentes, orden de reproducción o estructura. Usa Guardar y actualizar para esos cambios.",
        TextKey::ScheduleDeferredBusy => "Hay una generación de playout activa. Espera a que termine y vuelve a intentarlo.",
        TextKey::ScheduleDeferredInvalidTimeline => "La programación publicada contiene horarios inválidos. Repárala antes de guardar un cambio diferido.",
        TextKey::SaveSmartCollection => "Guardar colección inteligente",
        TextKey::Schedule => "Programación",
        TextKey::ScheduleActionFailed => "La acción de programación ha fallado.",
        TextKey::ScheduleAsGroup => "Programar como grupo",
        TextKey::ScheduleKind => "Tipo de programación",
        TextKey::ScheduleKindBlock => "Bloque",
        TextKey::ScheduleKindClassic => "Clásica",
        TextKey::ScheduleKindExternalJson => "JSON (dizqueTV)",
        TextKey::ScheduleKindScripted => "Mediante script",
        TextKey::ScheduleKindSequential => "Secuencial",
        TextKey::SchedulingContext => "Contexto de programación",
        TextKey::ScheduleItem => "Elemento de programación",
        TextKey::ScheduleItemActionFailed => "La acción del elemento de programación ha fallado.",
        TextKey::ScheduleItemFiller => "Relleno del elemento de programación",
        TextKey::ScheduleItemFillerHelp => {
            "El relleno previo, intermedio y posterior se aplica a todos los elementos multimedia seleccionados por este elemento de programación. Para reproducir contenido una vez después de un bloque Múltiple, añádelo como siguiente elemento de programación."
        }
        TextKey::ScheduleItemOverrides => "Anulaciones del elemento de programación",
        TextKey::ScheduleItems => "Elementos de programación",
        TextKey::ScheduleNotFound => "No se ha encontrado la programación.",
        TextKey::ScheduleSaveFailed => "No se ha podido guardar la programación.",
        TextKey::SmartShuffle => "Mezcla inteligente",
        TextKey::SharedSpacingPresets => "Preajustes de separación compartidos",
        TextKey::SharedSpacingHelp => "Todos los elementos de bloque vinculados usarán las reglas guardadas en la próxima planificación.",
        TextKey::SmartShufflePreset => "Preajuste de separación",
        TextKey::Balanced => "Equilibrado",
        TextKey::SmartShuffleScope => "Compartir separación entre",
        TextKey::SmartShuffleScopePlayout => "Playout",
        TextKey::SmartShuffleScopeScheduleItem => "Elemento de programación",
        TextKey::SmartShuffleValidation => {
            "Elige un umbral de separación y al menos una regla de similitud."
        }
        TextKey::SmartShuffleScopeContentSource => "Origen del contenido",
        TextKey::SmartShuffleAfterItems => "Vídeos entre elementos similares",
        TextKey::SmartShuffleAfterDurationMinutes => "Minutos entre elementos similares",
        TextKey::SmartShuffleIncludeFiller => "Incluir relleno",
        TextKey::SmartShuffleInheritedBlock => {
            "Este elemento no tiene ninguna anulación de Mezcla inteligente y conserva cualquier política de playout heredada."
        }
        TextKey::SmartShuffleInactive => {
            "La Mezcla inteligente está inactiva porque este orden de reproducción no es aleatorio."
        }
        TextKey::SmartShuffleOverrideBlock => "Sustituir para este elemento de bloque",
        TextKey::SimilarityRules => "Reglas de similitud",
        TextKey::AlbumArtist => "Artista del álbum",
        TextKey::Apply => "Aplicar",
        TextKey::ContentParent => "Elemento principal o variante",
        TextKey::SmartShuffleFilterRules => "Reglas de filtrado",
        TextKey::SearchForSchedules => "Buscar programaciones",
        TextKey::SearchForManualCollections => "Buscar colecciones manuales",
        TextKey::SearchForRerunCollections => "Buscar colecciones de reposiciones",
        TextKey::SearchForSmartCollections => "Buscar colecciones inteligentes",
        TextKey::SearchForTemplates => "Buscar plantillas",
        TextKey::SearchForBlocks => "Buscar bloques",
        TextKey::SearchForMultiCollections => "Buscar multicolecciones",
        TextKey::SearchQuery => "Consulta de búsqueda",
        TextKey::BlockSearchQueryPlaceholder => "p. ej. genre:action",
        TextKey::SearchTitle => "Título de búsqueda",
        TextKey::SearchTitleDisplay => "Título de búsqueda (visualización)",
        TextKey::SearchSmartCollection => "Buscar colección inteligente",
        TextKey::Season => "Temporada",
        TextKey::SeasonEpisode => "Temporada, episodio",
        TextKey::Unnumbered => "Sin numerar",
        TextKey::SeasonNotFound => "No se ha encontrado la temporada",
        TextKey::Select => "Seleccionar",
        TextKey::SelectCollection => "Seleccionar colección",
        TextKey::SelectGroupForNewTemplate => "Selecciona un grupo para la nueva plantilla",
        TextKey::SelectScheduleItemPrompt => {
            "Selecciona un elemento de programación para editarlo o añade uno nuevo."
        }
        TextKey::SelectSchedule => "Selecciona una programación",
        TextKey::SelectSmartCollection => "Seleccionar colección inteligente",
        TextKey::Shuffle => "Mezclar",
        TextKey::ShuffleInOrder => "Mezclar en orden",
        TextKey::ShuffleScheduleItems => "Mezclar elementos de programación",
        TextKey::ShuffleScheduleItemsHelp => {
            "Nota: esto desactiva las horas de inicio fijas y el modo de relleno"
        }
        TextKey::ShuffledGroups => "Grupos mezclados",
        TextKey::Show => "Serie",
        TextKey::ShowNotFound => "No se ha encontrado la serie",
        TextKey::Shows => "Series",
        TextKey::Start => "Iniciar",
        TextKey::StartTime => "Hora de inicio",
        TextKey::StartTimeOnOrAfter => "Hora de inicio en o después de",
        TextKey::StartType => "Tipo de inicio",
        TextKey::Strict => "Estricto",
        TextKey::StrictAlwaysWaitExactStartTime => {
            "Estricto: esperar siempre a la hora de inicio exacta"
        }
        TextKey::StrictWaitExactStartTime => "Estricto: esperar a la hora de inicio exacta",
        TextKey::TailFiller => "Relleno de cola",
        TextKey::TailMode => "Modo de cola",
        TextKey::Tail => "Cola",
        TextKey::TelevisionSeason => "Temporada de televisión",
        TextKey::TelevisionShow => "Serie de televisión",
        TextKey::TreatCollectionsAsShows => "Tratar las colecciones como series",
        TextKey::TreatCollectionsAsShowsHelp => {
            "Resulta útil para episodios cruzados de varias partes"
        }
        TextKey::Type => "Tipo",
        TextKey::TypeToSearch => "Escribe para buscar...",
        TextKey::Search => "Buscar",
        TextKey::Filters => "Filtros",
        TextKey::ActiveFilters => "filtros activos",
        TextKey::ClearFilters => "Borrar filtros",
        TextKey::CreateSmartCollection => "Crear colección inteligente",
        TextKey::FromYear => "Desde el año",
        TextKey::ToYear => "Hasta el año",
        TextKey::CollectionComposer => "Editor de colecciones inteligentes",
        TextKey::CollectionDetails => "Detalles de la colección",
        TextKey::Rules => "Reglas",
        TextKey::Overview => "Resumen",
        TextKey::MatchAll => "Cumplir todas",
        TextKey::MatchAllHelp => "Todas las reglas de este grupo deben coincidir.",
        TextKey::MatchAny => "Cumplir alguna",
        TextKey::MatchAnyHelp => "Al menos una regla de este grupo debe coincidir.",
        TextKey::ExcludeAny => "Excluir coincidencias",
        TextKey::ExcludeAnyHelp => {
            "Se excluyen los elementos que coincidan con alguna regla de este grupo."
        }
        TextKey::AddRule => "Añadir regla",
        TextKey::EditRule => "Editar regla",
        TextKey::RemoveRule => "Eliminar regla",
        TextKey::RuleField => "Campo",
        TextKey::Genre => "Género",
        TextKey::Studio => "Estudio",
        TextKey::Network => "Cadena",
        TextKey::Actor => "Actor",
        TextKey::Writer => "Guionista",
        TextKey::SubtitleLanguage => "Idioma de subtítulos",
        TextKey::ShowTitle => "Título de la serie",
        TextKey::ContentKindLabel => "Tipo de contenido",
        TextKey::SubKindLabel => "Subtipo",
        TextKey::HasCommentary => "Tiene comentarios",
        TextKey::AllFields => "Todos los campos",
        TextKey::MatchType => "Tipo de coincidencia",
        TextKey::MatchValue => "Valor",
        TextKey::TextContains => "El texto contiene",
        TextKey::ExactPhrase => "Frase exacta",
        TextKey::Wildcard => "Comodín",
        TextKey::Fuzzy => "Aproximada",
        TextKey::Range => "Intervalo",
        TextKey::RangeStart => "Inicio del intervalo",
        TextKey::RangeEnd => "Fin del intervalo",
        TextKey::NestedGroup => "Grupo anidado",
        TextKey::NestedGroupHelp => {
            "Edita este grupo en modo de enfoque para mostrar un solo nivel booleano cada vez."
        }
        TextKey::AddNestedGroup => "Añadir grupo anidado",
        TextKey::EditNestedGroup => "Editar grupo anidado",
        TextKey::BackToRules => "Volver a las reglas",
        TextKey::BackToSearch => "Volver a la búsqueda",
        TextKey::CanonicalQuery => "Consulta canónica",
        TextKey::CanonicalQueryHelp => {
            "Esta consulta se usa en la búsqueda, la programación y la colección guardada."
        }
        TextKey::LivePreview => "Vista previa en directo",
        TextKey::MatchingItems => "elementos coincidentes",
        TextKey::QueryValid => "Consulta válida",
        TextKey::QueryInvalid => "La consulta requiere atención",
        TextKey::SearchRuleValueRequired => "Cada regla de búsqueda necesita un valor.",
        TextKey::SearchGroupRequired => "Añade al menos una regla a este grupo.",
        TextKey::SearchWildcardRequired => "Una regla con comodín debe contener * o ?.",
        TextKey::SavedSearches => "Búsquedas guardadas",
        TextKey::SavedSearchName => "Nombre de la búsqueda guardada",
        TextKey::SavedSearchHelp => {
            "Guarda esta búsqueda compleja para recuperarla y modificarla más adelante."
        }
        TextKey::ChooseSavedSearch => "Elegir una búsqueda guardada",
        TextKey::LoadSavedSearch => "Cargar búsqueda guardada",
        TextKey::SaveSavedSearch => "Guardar búsqueda",
        TextKey::UpdateSavedSearch => "Actualizar búsqueda guardada",
        TextKey::NewSavedSearch => "Nueva búsqueda guardada",
        TextKey::DeleteSavedSearch => "Eliminar búsqueda guardada",
        TextKey::SavedSearchSaved => "Búsqueda guardada.",
        TextKey::SavedSearchDeleted => "Búsqueda guardada eliminada.",
        TextKey::SavedSearchLoaded => "Búsqueda guardada cargada.",
        TextKey::SavedSearchNameRequired => "El nombre de la búsqueda guardada es obligatorio.",
        TextKey::SavedSearchNameTooLong => "El nombre debe tener 80 caracteres o menos.",
        TextKey::SavedSearchNameUnique => "El nombre de la búsqueda guardada debe ser único.",
        TextKey::NoSavedSearches => "Todavía no hay búsquedas guardadas.",
        TextKey::RefreshPreview => "Actualizar vista previa",
        TextKey::NoRules => "No hay reglas en este grupo.",
        TextKey::SearchFiltersHelp => {
            "Solo filtros habituales. Usa el editor de colecciones para la lógica anidada."
        }
        TextKey::SearchMedia => "Buscar contenido multimedia",
        TextKey::SearchMoviesOrShows => "Buscar películas o series...",
        TextKey::SearchAddonMediaList => "Buscar lista de add-on",
        TextKey::SearchingMinimumLogLevel => "Nivel mínimo de registro de búsquedas",
        TextKey::Settings => "Ajustes",
        TextKey::SettingsSaveFailed => "No se han podido guardar los ajustes",
        TextKey::ShowMediaInfo => "Mostrar información multimedia",
        TextKey::ScriptedScheduleTimeout => "Tiempo de espera de programación mediante script",
        TextKey::SkipMissingItems => "Omitir elementos ausentes",
        TextKey::SkipMissingItemsHelp => {
            "Controla si los elementos cuyo archivo no se encuentra o que no están disponibles deben incluirse en los playouts"
        }
        TextKey::SmartCollections => "Colecciones inteligentes",
        TextKey::SmartCollection => "Colección inteligente",
        TextKey::SmartCollectionDeleted => "Colección inteligente eliminada.",
        TextKey::SmartCollectionQueryPlaceholder => "p. ej. genre:action OR genre:comedy",
        TextKey::SmartCollectionSaved => "Colección inteligente guardada.",
        TextKey::SaveAddonMediaList => "Guardar lista de add-on",
        TextKey::Songs => "Canciones",
        TextKey::SplitTimeEvenly => "Dividir el tiempo de forma uniforme",
        TextKey::StreamingMinimumLogLevel => "Nivel mínimo de registro de emisiones",
        TextKey::Studios => "Estudios",
        TextKey::Support => "Compatibilidad",
        TextKey::Template => "Plantilla",
        TextKey::TemplateCopied => "Plantilla copiada.",
        TextKey::TemplateCreated => "Plantilla creada.",
        TextKey::TemplateDeleted => "Plantilla eliminada.",
        TextKey::TemplateGroup => "Grupo de plantillas",
        TextKey::TemplateGroupCreated => "Grupo de plantillas creado.",
        TextKey::TemplateGroupDeleted => "Grupo de plantillas eliminado.",
        TextKey::TemplateGroupName => "Nombre del grupo de plantillas",
        TextKey::TemplateGroups => "Grupos de plantillas",
        TextKey::TemplateName => "Nombre de la plantilla",
        TextKey::TemplateNotFound => "No se ha encontrado la plantilla.",
        TextKey::Templates => "Plantillas",
        TextKey::Theme => "Tema",
        TextKey::ThisActionCannotBeUndone => "Esta acción no se puede deshacer.",
        TextKey::ThisCollectionHasNoItemsYet => "Esta colección aún no contiene elementos.",
        TextKey::Thumbnail => "miniatura",
        TextKey::Title => "Título",
        TextKey::ToggleNavigation => "Mostrar u ocultar la navegación",
        TextKey::TotalDurationHelp => "duración total del contenido, en segundos",
        TextKey::TotalPointsHelp => "número total de posibles puntos intermedios",
        TextKey::TotalProgressHelp => "posición normalizada de 0 a 1",
        TextKey::AddonMediaList => "Lista de add-on",
        TextKey::AddonMediaListActionFailed => "La acción de la lista de add-on ha fallado.",
        TextKey::AddonMediaListAdded => "Lista de add-on añadida.",
        TextKey::AddonMediaListDeleted => "Lista de add-on eliminada.",
        TextKey::AddonMediaListMatched => {
            "Se han encontrado coincidencias para la lista de add-on."
        }
        TextKey::AddonMediaListNotFound => "No se ha encontrado la lista de add-on.",
        TextKey::AddonMediaListSaveFailed => "No se ha podido guardar la lista de add-on.",
        TextKey::AddonMediaListSaved => "Lista de add-on guardada.",
        TextKey::AddonMediaLists => "Listas de add-on",
        TextKey::AddonToolMaintenance => "Mantenimiento de herramientas",
        TextKey::AddonToolMaintenanceNone => "Aún no se ha intentado el mantenimiento.",
        TextKey::AddonToolUpdatePermission => "Permitir actualizaciones nativas de los ejecutables configurados",
        TextKey::AddonToolMaintenanceQueued => "En cola",
        TextKey::AddonToolMaintenanceRunning => "En ejecución",
        TextKey::AddonToolMaintenanceWaiting => "Esperando un nuevo intento",
        TextKey::AddonToolUpdated => "Actualizado",
        TextKey::AddonToolAlreadyCurrent => "Ya actualizado",
        TextKey::AddonToolManualUpdate => "Se requiere actualización manual",
        TextKey::AddonToolManualHelp => "Actualiza manualmente la herramienta configurada con su método de instalación original y comprueba el complemento.",
        TextKey::AddonToolFailedHelp => "La actualización falló. Comprueba la disponibilidad de la herramienta y el acceso a la red; el mantenimiento automático lo intentará más tarde.",
        TextKey::AddonToolUpdateFailedStale => "El programa no se pudo actualizar y hay una versión más reciente disponible. El mantenimiento automático lo intentará más tarde. Para actualizarlo ahora, utiliza su método de instalación original y después comprueba el complemento.",
        TextKey::AddonToolUpdateVersions => "{program}: versión instalada {installed}, última versión {latest}.",
        TextKey::AddonToolVersionHelp => "No se pudo leer la versión de la herramienta. Comprueba el ejecutable configurado y sus permisos.",
        TextKey::AddonToolUnavailableHelp => "El servidor no encuentra este programa. Comprueba la instalación y la ruta del ejecutable en el servidor, guarda el ajuste y vuelve a comprobar el complemento.",
        TextKey::AddonToolBusyHelp => "Esperando a que la herramienta quede libre; la reproducción activa no se interrumpe.",
        TextKey::AddonToolCleanupHelp => "Detén el servidor, el escáner y todos los procesos relacionados del proveedor y la herramienta. Desde el directorio de instalación del servidor, ejecuta la recuperación sin conexión de esta herramienta con confirmación explícita, sustituyendo <absolute-executable-path> por su ruta absoluta configurada. En Windows utiliza ersatzrs-web.exe. Para un perfil personalizado, añade --state-dir con su directorio absoluto. Solo entonces reinicia. Esto elimina el bloqueo de seguridad de procesos; no repara el ejecutable.",
        TextKey::AddonListDiskWarnings => "Avisos de uso del disco",
        TextKey::AddonListDiskWarningGb => "Esta lista: avisar a partir de (GB)",
        TextKey::AddonListsCombinedDiskWarningGb => "Todas las listas de complementos: avisar a partir de (GB)",
        TextKey::AddonListDiskWarningHelp => "GB decimales enteros (1 GB = 1.000.000.000 bytes). 0 desactiva solo este aviso. Alcanzar o superar el umbral solo muestra un aviso de estado; no detiene descargas ni elimina archivos.",
        TextKey::AddonListDiskWarningFailed => "No se pudo cargar o guardar el aviso de uso del disco. Recarga la página e inténtalo de nuevo.",
        TextKey::ScanWorkerTitle => "Servicio de escaneo",
        TextKey::ScanWorkerUnavailableBrief => "El servicio de escaneo no está disponible",
        TextKey::ScanWorkerUnavailableHelp => "El servicio de escaneo no está disponible. No se pueden ejecutar nuevos escaneos. Revise los registros y confirme que los procesos locales de FFprobe que queden se hayan detenido antes de reiniciar ErsatzRS.",
        TextKey::PlaybackDataAccessTitle => "Acceso a los datos de reproducción",
        TextKey::LegacyMpegTsCapacityBrief => "El modo MPEG-TS heredado requiere al menos dos plazas de transcodificación activas",
        TextKey::LegacyMpegTsCapacityHelp => "Un canal habilitado utiliza el modo MPEG-TS heredado nativo. Su proceso de encapsulado y el codificador del programa requieren dos plazas de transcodificación activas distintas. Aumenta el límite de transcodificaciones activas a un mínimo de 2 o selecciona otro modo de emisión.",
        TextKey::TeletextBroadcastCheck => "Comprobación de emisión",
        TextKey::TeletextStatusNotLive => "No está en emisión",
        TextKey::TeletextStatusLive => "En emisión",
        TextKey::TeletextStatusPublished => "Publicado",
        TextKey::TeletextStatusUnpublished => "Cambios sin publicar",
        TextKey::TeletextStatusNoSource => "Todavía no hay ninguna fuente activada en este canal. Activa una abajo.",
        TextKey::TeletextStatusRouteBlocked => "El modo de streaming de este canal no puede llevar teletexto. Abre la comprobación de emisión para ver la solución.",
        TextKey::TeletextStatusFailed => "El último intento de emisión ha fallado. Abre la comprobación de emisión para ver la causa.",
        TextKey::TeletextStatusNotPublished => "El teletexto está configurado pero aún no se ha publicado. Compruébalo y publícalo abajo.",
        TextKey::TeletextStatusPendingDetail => "El teletexto está publicado. Una comprobación más reciente espera su publicación.",
        TextKey::TeletextStatusLiveDetail => "El teletexto está publicado y se está enviando con este canal ahora.",
        TextKey::TeletextStatusPublishedIdle => "Publicación registrada. Comprueba por separado la disponibilidad y las salidas activas.",
        TextKey::TeletextPageSetTitle => "Conjunto de páginas",
        TextKey::TeletextPageSetHelp => "Todas las páginas que los espectadores pueden abrir en este canal.",
        TextKey::TeletextPageSetEmpty => "Todavía no hay páginas",
        TextKey::TeletextPageSetEmptyHelp => "Activa un complemento abajo para añadir páginas.",
        TextKey::TeletextPageSetPages => "Páginas",
        TextKey::TeletextPageSetSource => "Fuente",
        TextKey::TeletextPageSetStatus => "Estado",
        TextKey::TeletextPageSetAddon => "complemento",
        TextKey::TeletextPageSetRangeUnknown => "Definidas por el complemento",
        TextKey::TeletextPageSetStart => "Página de inicio para los espectadores:",
        TextKey::TeletextSourceOn => "Activado en este canal",
        TextKey::TeletextSourceOff => "Desactivado en este canal",
        TextKey::TeletextSourceDisabled => "Complemento no disponible",
        TextKey::TeletextSourceMissing => "Complemento no instalado",
        TextKey::TeletextSourceNeedsAttention => "Requiere atención",
        TextKey::TeletextSourceHelp => "Ajustes de las páginas que este complemento crea en este canal.",
        TextKey::TeletextSourceUnavailableHelp => "Este complemento no se puede usar ahora y no añade páginas. Este canal aún tiene una selección anterior para él.",
        TextKey::TeletextSourceFixAddon => "Gestionar complementos",
        TextKey::TeletextSourceEnable => "Activar en este canal",
        TextKey::TeletextSourceEnableHelp => "Empieza con los ajustes predeterminados del complemento. Puedes cambiarlos después.",
        TextKey::TeletextSourceSettings => "Ajustes",
        TextKey::TeletextGuideSetup => "Configurar guía de programación",
        TextKey::TeletextGuideRepair => "Reparar guía de programación",
        TextKey::TeletextGuideRepairHelp => "Usa los valores predeterminados del complemento actualizado para este canal. El perfil anterior se conserva.",
        TextKey::TeletextGuidePreviewAction => "Vista previa de la guía",
        TextKey::TeletextGuidePublished => "Guía de programación publicada en el canal {number}.",
        TextKey::TeletextGuidePublish => "Publicar en el canal {number}",
        TextKey::TeletextGuideAdvanced => "Ajustes avanzados y editor de páginas",
        TextKey::TeletextSourceAdvanced => "Otros conjuntos de ajustes",
        TextKey::TeletextSettingSource => "Valor",
        TextKey::TeletextSettingDefault => "Predeterminado del complemento",
        TextKey::TeletextSettingCustom => "Valor propio",
        TextKey::TeletextGuideSourceTitle => "Canales en la guía",
        TextKey::TeletextGuideSourceHelp => "Se guarda para este canal y se usa en cada comprobación.",
        TextKey::TeletextGuideSourceSummary => "Canales en la guía:",
        TextKey::TeletextGuideSourceNone => "ninguno (páginas sin datos de programación)",
        TextKey::TeletextCustomPagesTitle => "Páginas propias",
        TextKey::TeletextCustomPagesNone => "Ninguna todavía",
        TextKey::TeletextCustomPagesHelp => "Páginas que creas tú, por ejemplo en QTeletextMaker.",
        TextKey::TeletextCustomPagesEmpty => "Todavía no hay páginas propias en este canal",
        TextKey::TeletextPublishTitle => "Comprobar y publicar",
        TextKey::TeletextPublishHelp => "Nada se emite hasta que publiques.",
        TextKey::TeletextPublishAdvanced => "Avanzado: elección del script Lua y guía actual",
        TextKey::TeletextStepCheck => "Comprobar",
        TextKey::TeletextStepPreview => "Vista previa",
        TextKey::TeletextStepPublish => "Publicar",
        TextKey::TeletextCheckTechnical => "Detalles técnicos",
        TextKey::TeletextCheckTechnicalHelp => "Estos valores ya están rellenados. Cámbialos solo si sabes por qué.",
        TextKey::TeletextScriptNotice => "Un script Lua elige ahora el teletexto de este canal. Su comprobación está en Avanzado.",
        TextKey::TeletextChannelTitle => "Teletexto del canal",
        TextKey::TeletextChannelBaseHelp => "Elige qué páginas de teletexto reciben los espectadores en este canal. Guardar no emite nada; publicas por separado abajo.",
        TextKey::TeletextChannelEmpty => "No hay ningún complemento de teletexto disponible. Instala o habilita uno primero.",
        TextKey::TeletextChannelProfiles => "Perfiles",
        TextKey::TeletextProfileCreate => "Nuevo conjunto de ajustes",
        TextKey::TeletextProfileSave => "Guardar ajustes",
        TextKey::TeletextProfileName => "Nombre de este conjunto",
        TextKey::TeletextProfileSharedHelp => "Un conjunto de ajustes puede compartirse entre varios canales. Un cambio se aplica a cada canal que lo usa.",
        TextKey::TeletextBindingProfile => "Conjunto de ajustes que usa este canal",
        TextKey::TeletextBindingSave => "Usar este conjunto",
        TextKey::TeletextBindingOff => "Desactivar en este canal",
        TextKey::TeletextBindingNone => "Ningún perfil seleccionado",
        TextKey::TeletextProfileInheritHelp => "El predeterminado sigue el valor del complemento. Elige Valor propio para fijarlo aquí; un valor propio vacío no es lo mismo que el predeterminado.",
        TextKey::TeletextProfileOverride => "Sobrescribir",
        TextKey::TeletextProfileValue => "Valor personalizado",
        TextKey::TeletextProfileReference => "Ubicación del secreto",
        TextKey::TeletextProfileConfigured => "Configuración válida",
        TextKey::TeletextProfileMissingInstallation => "El paquete no está instalado",
        TextKey::TeletextProfileDisabledInstallation => "El paquete está desactivado",
        TextKey::TeletextProfileIncompatibleInstallation => "El paquete es incompatible",
        TextKey::TeletextProfileInvalidSettings => "Los ajustes del perfil no son válidos",
        TextKey::TeletextProfileDeleted => "El perfil se ha eliminado",
        TextKey::TeletextProfileStaleInstallation => "El paquete ha cambiado; revisa y guarda este perfil de nuevo",
        TextKey::TeletextAdminConflict => "Esta configuración ha cambiado. Revisa los valores actuales antes de volver a guardar.",
        TextKey::TeletextAdminInvalid => "No se pudieron guardar estos ajustes. Revisa el perfil, la selección y los valores de los campos.",
        TextKey::TeletextAdminUnavailable => "La configuración de teletexto no está disponible. Comprueba la aplicación y la base de datos e inténtalo de nuevo.",
        TextKey::TeletextAdminSaved => "Configuración base guardada. La validación y publicación de páginas siguen siendo pasos independientes.",
        TextKey::TeletextAdminWrongAddon => "El perfil no pertenece a este complemento. Revisa la selección.",
        TextKey::TeletextAdminLimit => "Estos ajustes superan los límites de configuración admitidos. Reduce los valores del perfil o las selecciones.",
        TextKey::TeletextProfileRedacted => "No se puede mostrar aquí un valor secreto guardado. Hereda un ajuste válido o sustitúyelo por la ubicación de un secreto.",
        TextKey::TeletextProfileRepairHelp => "Este perfil contiene ajustes que no se pueden editar de forma segura con el complemento actual. Crea un perfil nuevo con valores revisados y selecciónalo explícitamente. La selección actual del canal se puede seguir desactivando.",
        TextKey::TeletextEffectiveAuthoringTitle => "Páginas de la selección Scripted activa",
        TextKey::TeletextEffectiveAuthoringHelp => "Valida los perfiles seleccionados por el script actual y guarda un nuevo borrador. Puedes incluir los canales de la guía seleccionados abajo. Guardar no publica páginas.",
        TextKey::TeletextEffectiveAuthoringUnavailable => "Se requieren una selección Scripted activa y ajustes de diseño válidos.",
        TextKey::TeletextEffectiveAuthoringAbsent => "El script actual desactiva todo el teletexto. Guarda un borrador sin teletexto, sin dirección de página.",
        TextKey::TeletextEffectiveScopeExpiry => "Esta selección Scripted es válida hasta:",
        TextKey::TeletextPreviewAbsent => "Este borrador no selecciona páginas de teletexto. No hay ninguna página que mostrar.",
        TextKey::TeletextEffectiveEditorUnavailable => "La exportación e importación de borradores Scripted en el editor aún no están conectadas. El borrador guardado sigue disponible para vista previa y publicación validada.",
        TextKey::TeletextAuthoringTitle => "Diseños de páginas",
        TextKey::TeletextAuthoringHelp => "Comprobar crea todas las páginas con los ajustes actuales y las guarda como borrador con vista previa. La emisión no cambia. El nivel 2.5 es experimental.",
        TextKey::TeletextAuthoringStaticHelp => "Elige los canales de la guía abajo o deja todos sin seleccionar para páginas estáticas.",
        TextKey::TeletextGuideChannels => "Canales de la guía de TV (opcional)",
        TextKey::TeletextGuideChannelsHelp => "Selecciona los canales cuya guía de TV debe aparecer en este borrador. Sin selección, se crean páginas estáticas. Guardar no cambia la emisión. La publicación comprueba por separado que la guía guardada siga vigente.",
        TextKey::TeletextGuideChannelsUnavailable => "La preparación de la guía no está disponible. Los diseños de páginas estáticas siguen disponibles.",
        TextKey::TeletextAuthoringUnavailable => "La validación de borradores requiere una política de creación válida y configurada y una selección de perfiles habilitada.",
        TextKey::TeletextDesignName => "Nombre del borrador",
        TextKey::TeletextEntryProducer => "Complemento para la página inicial",
        TextKey::TeletextEntryPage => "Página inicial (100–899)",
        TextKey::TeletextEntrySubpage => "Subpágina inicial (hex)",
        TextKey::TeletextV1Region => "Región de caracteres de nivel 1",
        TextKey::TeletextV1WesternLatin => "Latín occidental",
        TextKey::TeletextResourceLifecycle => "Registros de actualización de recursos (JSON)",
        TextKey::TeletextResourceLifecycleHelp => "Proporciona un registro de actualización explícito para cada página de recursos. [] es válido cuando no hay recursos.",
        TextKey::TeletextValidateSaveDraft => "Comprobar",
        TextKey::TeletextDraftSaved => "Borrador guardado. La vista previa y la publicación son pasos independientes.",
        TextKey::TeletextEditorTitle => "Editar con QTeletextMaker",
        TextKey::TeletextEditorHelp => "Descarga un ZIP, extráelo y edita las páginas TTI en QTeletextMaker. La exportación incluye los metadatos originales y los archivos de recursos necesarios.",
        TextKey::TeletextEditorOwnershipHelp => "Solo pueden cambiar el contenido libre y las zonas personalizadas declaradas. La guía generada, las identidades de las páginas y las declaraciones de recursos están protegidas. Los cambios no admitidos se rechazan.",
        TextKey::TeletextEditorTemplateHelp => "Los cambios en plantillas del addon requieren una actualización explícita de su versión; importar un borrador no modifica los paquetes instalados.",
        TextKey::TeletextEditorImportHelp => "Selecciona los metadatos .ersatzrs.json sin cambios y todos los archivos .tti y .dvb de la misma exportación, incluidos los que no hayan cambiado. Conserva sus nombres originales.",
        TextKey::TeletextEditorNoPublicationHelp => "La importación valida y guarda un borrador sin publicar para la vista previa. Solicitar y confirmar la publicación siguen siendo acciones independientes.",
        TextKey::TeletextEditorUnavailable => "La exportación e importación del editor no están disponibles porque no se pudo verificar el estado actual del diseño. Recarga la vista previa.",
        TextKey::TeletextEditorExportPage => "Descargar esta página y subpágina",
        TextKey::TeletextEditorExportSet => "Descargar todas las páginas",
        TextKey::TeletextEditorSidecar => "Metadatos de exportación (.ersatzrs.json)",
        TextKey::TeletextEditorFiles => "Archivos de páginas y recursos (.tti, .dvb)",
        TextKey::TeletextEditorImport => "Validar e importar como borrador",
        TextKey::TeletextObjectCopyTitle => "Copiar definición de objeto",
        TextKey::TeletextObjectCopyHelp => "Crea una copia sin publicar en el mismo recurso. Edita una nueva exportación en QTeletextMaker y publícala por separado.",
        TextKey::TeletextObjectCopySource => "Objeto de origen",
        TextKey::TeletextObjectCopyNumber => "Número de objeto libre",
        TextKey::TeletextObjectCopyAction => "Crear copia de borrador",
        TextKey::TeletextObjectCopyCurrentHelp => "Abre la revisión actual del borrador para copiar un objeto.",
        TextKey::TeletextObjectCopyInvalid => "Selecciona un objeto de origen existente y un número de objeto libre en el mismo recurso.",
        TextKey::TeletextSecondaryDefaultTitle => "Acuerdo del segundo juego de caracteres",
        TextKey::TeletextSecondaryDefaultHelp => "Aplica una elección explícita a las páginas heredadas de este complemento. Se conservan las fuentes y los ajustes explícitos de página/revista. Guarda un borrador; publica por separado.",
        TextKey::TeletextSecondaryDefaultChoice => "Acuerdo",
        TextKey::TeletextSecondaryDefaultOriginal => "Original (según el receptor)",
        TextKey::TeletextSecondaryDefaultNone => "Sin segundo juego G0",
        TextKey::TeletextSecondaryDefaultDesignated => "Segundo juego G0 explícito",
        TextKey::TeletextSecondaryDefaultCode => "Código del juego (EN 300 706 tabla 33, dos dígitos hexadecimales)",
        TextKey::TeletextSecondaryDefaultSave => "Guardar acuerdo como borrador",
        TextKey::TeletextSecondaryDefaultCurrentHelp => "Abre la versión actual del borrador para modificar este acuerdo.",
        TextKey::TeletextSecondaryDefaultInvalid => "No se pudo guardar el acuerdo. Comprueba el código y el borrador actual; las páginas protegidas no cambian.",
        TextKey::TeletextObjectRemoveTitle => "Eliminar objeto sin usar",
        TextKey::TeletextObjectRemoveHelp => "Elimina una definición añadida sin usar de este borrador. Las definiciones originales y los objetos usados por una llamada o un valor predeterminado están protegidos. La emisión solo cambia tras una publicación explícita.",
        TextKey::TeletextObjectRemoveTarget => "Objeto añadido sin usar",
        TextKey::TeletextObjectRemoveAction => "Eliminar del borrador",
        TextKey::TeletextObjectRemoveCurrentHelp => "Abre la revisión actual del borrador para eliminar un objeto sin usar.",
        TextKey::TeletextObjectRemoveInvalid => "No se puede eliminar este objeto. Elige una definición añadida sin usar en el borrador actual; los objetos originales, referenciados y predeterminados siguen protegidos.",
        TextKey::TeletextObjectAddTitle => "Añadir definición de objeto",
        TextKey::TeletextObjectAddHelp => "Crea una definición vacía en un recurso POP/GPOP existente. Se convierte en un nuevo borrador; la publicación sigue siendo un paso independiente.",
        TextKey::TeletextObjectAddResource => "Recurso",
        TextKey::TeletextObjectAddType => "Tipo de objeto",
        TextKey::TeletextObjectAddAction => "Crear definición vacía",
        TextKey::TeletextObjectAddInvalid => "El recurso, el tipo o el nuevo número de objeto no es válido, pertenece a otro diseño o ya está en uso.",
        TextKey::TeletextResourceBankTitle => "Crear banco de recursos",
        TextKey::TeletextResourceBankHelp => "Crea un banco POP/GPOP vacío en un borrador nuevo. Introduce explícitamente todos los valores de actualización. Las páginas de origen y los paquetes instalados no cambian; publica por separado.",
        TextKey::TeletextResourceDisplay => "Página mostrada / subpágina",
        TextKey::TeletextResourceBankKind => "Tipo de recurso",
        TextKey::TeletextResourceBankPage => "Página de recurso (tres dígitos hexadecimales)",
        TextKey::TeletextResourceBankSubpage => "Subpágina lógica (S1)",
        TextKey::TeletextResourceBankCounter => "Contador de actualización",
        TextKey::TeletextResourceBankUpdate => "Estado de actualización",
        TextKey::TeletextResourceBankUnchanged => "Sin cambios",
        TextKey::TeletextResourceBankChanged => "Modificado",
        TextKey::TeletextResourceBankMoreSubpages => "Siguen más subpáginas",
        TextKey::TeletextResourceBankFinalSubpage => "Última subpágina",
        TextKey::TeletextResourceBankLastSubpage => "Última subpágina lógica",
        TextKey::TeletextResourceBankAction => "Crear banco en borrador",
        TextKey::TeletextResourceBankInvalid => "Comprueba la página mostrada, la dirección POP/GPOP y los valores explícitos de actualización. El banco debe ser nuevo y válido.",
        TextKey::TeletextSubpageAnnouncementTitle => "Anunciar subpágina de recurso",
        TextKey::TeletextSubpageAnnouncementHelp => "Selecciona una o más páginas mostradas y una subpágina de recurso existente. Solo puede ampliarse una página de recurso ya seleccionada. Se crea un borrador; publica por separado.",
        TextKey::TeletextSubpageAnnouncementDisplays => "Páginas mostradas / subpáginas (una o más)",
        TextKey::TeletextSubpageAnnouncementAction => "Guardar anuncio en borrador",
        TextKey::TeletextSubpageAnnouncementInvalid => "Selecciona páginas mostradas válidas y una subpágina existente de su recurso POP/GPOP seleccionado. No se ha guardado ningún cambio.",
        TextKey::TeletextObjectAttachmentTitle => "Vincular una página de recursos existente",
        TextKey::TeletextObjectAttachmentHelp => "Elige una página existente para un rol sin página seleccionada. Las llamadas a objetos existentes no cambian. Esta acción guarda un borrador. Publícalo por separado.",
        TextKey::TeletextObjectAttachmentAction => "Guardar el vínculo como borrador",
        TextKey::TeletextObjectAttachmentRestoreTitle => "Deshacer un vínculo a una página de recursos",
        TextKey::TeletextObjectAttachmentRestoreHelp => "Devuelve este rol a su estado original sin página seleccionada. Se conservan los demás cambios del borrador. Esta acción guarda un borrador. Publícalo por separado.",
        TextKey::TeletextObjectAttachmentRestoreAction => "Guardar la reversión como borrador",
        TextKey::TeletextObjectSelectionTitle => "Elegir páginas de recursos y llamadas a objetos",
        TextKey::TeletextObjectSelectionHelp => "Elija páginas POP/GPOP y DRCS/GDRCS ya presentes y actualice explícitamente las llamadas a recursos existentes de forma conjunta. Las llamadas nunca cambian automáticamente; coordine todos los usos afectados. Esto guarda un borrador. Publíquelo por separado.",
        TextKey::TeletextObjectSelectionPageTarget => "Página del recurso",
        TextKey::TeletextObjectSelectionMask => "Subpáginas necesarias (máscara hexadecimal)",
        TextKey::TeletextObjectSelectionMaskHelp => "Introduzca de 1 a 4 dígitos hexadecimales. El bit 0 anuncia S1=0, hasta el bit 15 para S1=15. Anuncie todas las subpáginas necesarias de la página elegida.",
        TextKey::TeletextObjectSelectionCalls => "Llamada al recurso",
        TextKey::TeletextObjectSelectionMainCalls => "Llamada Main explícita",
        TextKey::TeletextObjectSelectionCaller => "Objeto llamante",
        TextKey::TeletextObjectSelectionCommand => "Índice del comando (empieza en 0)",
        TextKey::TeletextObjectSelectionCurrentTarget => "Destino actual",
        TextKey::TeletextObjectSelectionOffset => "Desplazamiento del origen (fila, columna)",
        TextKey::TeletextObjectSelectionNoOffset => "Sin desplazamiento explícito",
        TextKey::TeletextObjectSelectionCallTarget => "Destino de la llamada",
        TextKey::TeletextObjectSelectionAction => "Guardar selección como borrador",
        TextKey::TeletextObjectSelectionInvalid => "Las páginas, máscaras de subpáginas o llamadas coordinadas no son válidas o ya no están actualizadas. No se ha guardado ningún cambio.",
        TextKey::TeletextResourceEditCurrentHelp => "Abre la revisión actual del borrador para cambiar bancos o anuncios de recursos.",
        TextKey::TeletextObjectAddCurrentHelp => "Abre la revisión actual del borrador para añadir una definición de objeto.",
        TextKey::TeletextObjectTypeActive => "Activo",
        TextKey::TeletextObjectTypeAdaptive => "Adaptativo",
        TextKey::TeletextObjectTypePassive => "Pasivo",
        TextKey::TeletextEditorLimit => "Los archivos del editor superan los límites configurados de tamaño o procesamiento. Reduce el conjunto de páginas admitidas o revisa los límites configurados. La emisión no cambia.",
        TextKey::TeletextEditorMismatch => "Importación rechazada: los archivos o metadatos no coinciden con la exportación original o el diseño actual. Recarga la vista previa y usa archivos de la misma exportación.",
        TextKey::TeletextEditorProtected => "Importación rechazada: se ha cambiado una parte protegida o no admitida. Edita solo contenido libre o zonas personalizadas declaradas.",
        TextKey::TeletextEditorNoChanges => "La importación no contiene cambios de página admitidos. Edita contenido libre o una zona personalizada antes de importar.",
        TextKey::TeletextEditorSyntax => "Importación rechazada: una página TTI no es válida o usa sintaxis no admitida. Revisa la página y posición indicadas.",
        TextKey::TeletextEditorMissingReceipt => "El comprobante de exportación original no está disponible. Exporta de nuevo el diseño antes de importar.",
        TextKey::TeletextDeliveryTitle => "Salida de emisiones activas",
        TextKey::TeletextDeliveryHelp => "Cada entrada describe una salida observada. La entrega no confirma la visualización en el cliente ni en otros espectadores. Recarga para actualizar; la última entrega confirmada es histórica.",
        TextKey::TeletextDeliveryUnavailable => "Observación de salida no disponible.",
        TextKey::TeletextDeliveryEmpty => "No se observa ninguna salida activa.",
        TextKey::TeletextDeliveryIncomplete => "No se pudieron registrar algunas salidas. Esta lista está incompleta.",
        TextKey::TeletextDeliveryLabel => "Salida",
        TextKey::TeletextDeliveryRequested => "Salida solicitada",
        TextKey::TeletextDeliveryConfirmed => "Última entrega confirmada",
        TextKey::TeletextDeliveryWaiting => "Esperando la entrega completa.",
        TextKey::TeletextDeliveryApplied => "Salida solicitada entregada.",
        TextKey::TeletextDeliveryRejected => "Cambio solicitado rechazado.",
        TextKey::TeletextDeliveryUnconfirmed => "Ninguna entrega confirmada.",
        TextKey::TeletextDeliveryAbsent => "Sin páginas de autor",
        TextKey::TeletextDeliveryGeneration => "Generación",
        TextKey::TeletextFieldRevision => "Actualización de campos",
        TextKey::TeletextFieldReady => "Campos vinculados actualizados.",
        TextKey::TeletextFieldFailed => "Campos dinámicos vacíos en las páginas {pages}: datos de programación no disponibles. Compruebe los datos. Las demás páginas y el audio/vídeo continúan.",
        TextKey::TeletextFieldLastFailure => "Últimos campos vacíos confirmados en las páginas {pages}, observados a las {at}. Se conserva hasta que una emisión confirmada posterior restablezca los campos.",
        TextKey::TeletextFieldHealthTitle => "Campos de teletexto personalizados",
        TextKey::TeletextFieldHealthBrief => "Las páginas personalizadas publicadas tienen campos dinámicos vacíos",
        TextKey::TeletextFieldHealthHelp => "Canal/páginas: {pages}. La última emisión confirmada contiene campos dinámicos vacíos porque los datos de programación no estaban disponibles. Abra la página de teletexto del canal y compruebe los datos. Las demás páginas y el audio/vídeo continúan. El aviso permanece hasta que una emisión confirmada posterior restablezca los campos.",
        TextKey::TeletextGuideRuntimeSnapshot => "Versión de la guía",
        TextKey::TeletextGuideInitialSeed => "Guía inicial",
        TextKey::TeletextGuideFresh => "Actualizada al observar",
        TextKey::TeletextGuideStaticOnly => "Solo páginas estáticas",
        TextKey::TeletextGuideFull => "Teletexto completo disponible",
        TextKey::TeletextGuideNoPages => "No hay páginas de teletexto válidas",
        TextKey::TeletextGuideUnavailable => "Guía no disponible",
        TextKey::TeletextGuideLastSuccess => "Última actualización correcta",
        TextKey::TeletextGuideLastFailure => "Último intento fallido",
        TextKey::TeletextGuideNext => "Próximo intento",
        TextKey::TeletextGuideRetry => "Reintento automático programado",
        TextKey::TeletextGuideSource => "Fuente modificada o no disponible",
        TextKey::TeletextGuidePreparation => "Error de preparación o capacidad ocupada",
        TextKey::TeletextGuideReview => "Revisión necesaria",
        TextKey::TeletextGuideReadLimit => "guide_limits.{counter} llegaría a {attempted} con un límite de {maximum}. Ten en cuenta la lectura inicial y ambas comprobaciones de vigencia. Valida e importa ambos archivos de capacidad para todos los canales y selecciona «{recheck}».",
        TextKey::TeletextGuideRecheck => "Volver a comprobar el mantenimiento",
        TextKey::TeletextGuideQueued => "Comprobación de mantenimiento programada",
        TextKey::TeletextGuideRevoked => "Autorización revocada",
        TextKey::TeletextGuideOverdue => "Mantenimiento atrasado",
        TextKey::TeletextGuideStale => "Guía antigua conservada",
        TextKey::TeletextGuideCapturedAt => "Guía capturada el",
        TextKey::TeletextGuideCurrentPreview => "Guía de TV actual",
        TextKey::TeletextGuideCurrentPreviewHelp => "Consulta la guía seleccionada por página y subpágina. Esta vista de solo lectura no cambia diseños guardados ni publica páginas. Una vista previa no confirma la entrega a un espectador.",
        TextKey::TeletextGuideMaintenanceTitle => "Mantenimiento de la guía de TV",
        TextKey::TeletextGuideMaintenanceDisabled => "La actualización automática no está activada. Esta comprobación no la activa.",
        TextKey::TeletextGuideMaintenanceEmpty => "No hay guías registradas para la actualización automática.",
        TextKey::TeletextGuideMaintenanceSummary => "Guías guardadas: actualizadas {fresh}, antiguas {stale}, no disponibles {unavailable}, revocadas {revoked}. Tareas: revisión necesaria {needs-review}, gestión activa {owned}. Datos inválidos {invalid metadata}; resumen incompleto: {incomplete}. Estas observaciones no confirman la entrega del flujo ni la visualización en el cliente.",
        TextKey::TeletextGuideAttentionChannels => "Comprueba la guía actual de estos canales (se muestran hasta 16): {numbers}.",
        TextKey::TeletextGuidePreviewUnavailable => "No hay vista previa de la guía actual. Comprueba la página y la subpágina y revisa el mantenimiento de la guía de TV en los controles de estado.",
        TextKey::TeletextGuideMaintenanceUnavailable => "No se pudo evaluar el mantenimiento de la guía. Revisa la configuración y el estado guardado.",
        TextKey::TeletextGuideMissingAuthorization => "{count} guías base seleccionadas carecen de autorización de actualización. Prepara de nuevo la guía, solicita su publicación y publícala explícitamente. La reproducción normal de audio y vídeo sigue disponible.",
        TextKey::TeletextPublicationTitle => "Publicar este diseño guardado",
        TextKey::TeletextPublicationHelp => "Solicita la publicación de esta revisión guardada y después publica la solicitud validada. Guardar o previsualizar un borrador no lo publica.",
        TextKey::TeletextPublicationUnrequested => "Esta revisión guardada no tiene una solicitud de publicación pendiente. Las páginas seleccionadas se mantienen sin cambios.",
        TextKey::TeletextPublicationPending => "Se ha solicitado la publicación de esta revisión guardada. Todavía no está seleccionada para las transmisiones.",
        TextKey::TeletextPublicationSelected => "Esta revisión guardada está seleccionada. Esto no confirma que un flujo la haya aplicado; cada salida compatible valida los cambios antes de aplicarlos.",
        TextKey::TeletextPublicationUnavailable => "La publicación no está disponible para esta revisión guardada. Revisa los ajustes actuales y la validación antes de volver a solicitarla.",
        TextKey::TeletextPublicationRequest => "Solicitar publicación",
        TextKey::TeletextPublicationPublish => "Publicar las páginas solicitadas",
        TextKey::TeletextPublicationConflict => "El diseño, la selección o el estado de publicación ha cambiado. Recarga esta revisión exacta y revísala antes de volver a intentarlo.",
        TextKey::TeletextPublicationRequestSaved => "Solicitud de publicación guardada. Las páginas seleccionadas para las transmisiones no han cambiado.",
        TextKey::TeletextPublicationSelectedSaved => "Las páginas solicitadas están seleccionadas. La aplicación real se comprueba por separado para cada salida compatible.",
        TextKey::TeletextPublicationReplacePending => "Solicitar esta revisión sustituye la solicitud pendiente de otro diseño. Las páginas actualmente seleccionadas para las transmisiones se mantienen sin cambios.",
        TextKey::TeletextPreviewTitle => "Vista previa",
        TextKey::TeletextPreviewHelp => "Esta vista previa utiliza el modelo validado. La cabecera del receptor, el vídeo y las áreas sin resolver se marcan por separado. El nivel 2.5 es experimental; la compatibilidad de los clientes puede ser incompleta.",
        TextKey::AtlasIndex => "Índice de páginas",
        TextKey::AtlasSave => "Guardar teletexto",
        TextKey::AtlasSettings => "Ajustes de página",
        TextKey::AtlasColours => "Botones de colores",
        TextKey::AtlasWhite => "Blanco",
        TextKey::AtlasMagenta => "Magenta",
        TextKey::AtlasBlue => "Azul",
        TextKey::AtlasNoLink => "Sin enlace",
        TextKey::AtlasReveal => "Mostrar texto",
        TextKey::AtlasHide => "Ocultar texto",
        TextKey::AtlasCycle => "Intervalo entre subpáginas (segundos)",
        TextKey::AtlasPause => "Pausar",
        TextKey::AtlasAddPages => "Añadir páginas",
        TextKey::AtlasTemplate => "Plantilla de teletexto",
        TextKey::AtlasSection => "Teletexto",
        TextKey::AtlasDraft => "Borrador",
        TextKey::AtlasPeriod => "Franja de programación",
        TextKey::AtlasPlay => "Reproducir subpáginas",
        TextKey::AtlasPublished => "Publicado",
        TextKey::AtlasAdvanced => "Edición avanzada",
        TextKey::AtlasGuideIndex => "Índice de la guía",
        TextKey::AtlasGuidePage => "Guía de programación",
        TextKey::AtlasBanner => "Texto de cabecera",
        TextKey::AtlasBannerColour => "Color de cabecera",
        TextKey::AtlasHeadingColour => "Color del título",
        TextKey::AtlasTheme => "Tema compartido de la guía de TV",
        TextKey::AtlasSubpages => "Subpáginas",
        TextKey::AtlasNone => "No hay páginas",
        TextKey::AtlasNoPreview => "Vista previa no disponible",
        TextKey::AtlasUnsaved => "Cambios sin guardar",
        TextKey::AtlasText => "Texto de la página",
        TextKey::AtlasChannelSource => "Fuente de la guía",
        TextKey::AtlasFrom => "Desde la página",
        TextKey::AtlasClear => "Borrar",
        TextKey::AtlasAuto => "Automático",
        TextKey::TeletextPreviewPage => "Página",
        TextKey::TeletextPreviewSubpage => "Subpágina",
        TextKey::TeletextPreviewLoad => "Mostrar vista previa",
        TextKey::TeletextPreviewDiagnostics => "Problemas de validación y visualización",
        TextKey::TeletextPreviewNoDiagnostics => "No hay problemas de visualización sin resolver en esta página.",
        TextKey::TeletextPreviewReceiverHeader => "Cabecera del receptor",
        TextKey::TeletextPreviewVideo => "Vídeo",
        TextKey::TeletextPreviewUnresolved => "Sin resolver",
        TextKey::TeletextDraftMissing => "El borrador o la versión solicitada no está disponible para este canal.",
        TextKey::TeletextLayoutLimit => "El diseño de páginas supera los 16 KiB. Acorta los textos o elimina páginas antes de guardar.",
        TextKey::TeletextPageEncodingFailed => "No se han podido generar las páginas de teletexto. Revisa el contenido y los perfiles de complementos seleccionados.",
        TextKey::TeletextWorkBusy => "Toda la capacidad de procesamiento de teletexto está en uso. Espera a que terminen las vistas previas, las actualizaciones de la guía o las publicaciones y vuelve a intentarlo.",
        TextKey::TeletextWorkExpired => "El límite de tiempo original ha vencido. Un borrador ya guardado permanece almacenado.",
        TextKey::TeletextAuthoringRejected => "No se pudieron validar los datos de página seleccionados. La emisión en curso no cambia.",
        TextKey::TeletextPreviewPosition => "Posición",
        TextKey::TeletextPreviewSource => "Fuente original",
        TextKey::TeletextPreviewReload => "Volver a abrir el borrador guardado",
        TextKey::TeletextPreviewEditorialTitle => "Límites de edición",
        TextKey::TeletextPreviewEditorialHelp => "Estos límites proceden de este original guardado. Las celdas fuera de las regiones declaradas permanecen protegidas; importar un borrador no modifica la plantilla.",
        TextKey::TeletextPreviewRegion => "Región",
        TextKey::TeletextPreviewArea => "Área de la página",
        TextKey::TeletextPreviewExtent => "Filas y columnas (numeradas desde cero)",
        TextKey::TeletextPreviewPermission => "Edición",
        TextKey::TeletextPreviewFree => "Contenido libre",
        TextKey::TeletextPreviewZone => "Zona rellenable",
        TextKey::TeletextPreviewGenerated => "Generado automáticamente",
        TextKey::TeletextPreviewDynamicField => "Campo dinámico",
        TextKey::TeletextPreviewBinding => "Vinculación",
        TextKey::TeletextPreviewNoEditorialMetadata => "No se han declarado regiones de edición para esta página guardada.",
        TextKey::TeletextPreviewPanelLeft => "Panel izquierdo",
        TextKey::TeletextPreviewPanelMain => "Página principal",
        TextKey::TeletextPreviewPanelRight => "Panel derecho",
        TextKey::TeletextNavIndex => "Índice",
        TextKey::TeletextNavRed => "Rojo",
        TextKey::TeletextNavGreen => "Verde",
        TextKey::TeletextNavYellow => "Amarillo",
        TextKey::TeletextNavCyan => "Cian",
        TextKey::TeletextAuthoringHealthTitle => "Configuración de creación de teletexto",
        TextKey::TeletextAuthoringHealthAbsentBrief => "La creación de teletexto no está configurada",
        TextKey::TeletextAuthoringHealthAbsentDetail => "No hay ninguna política de creación de teletexto configurada. La preparación de borradores y la vista previa no están disponibles; la reproducción normal no se ve afectada.",
        TextKey::TeletextAuthoringHealthValidBrief => "Los ajustes de creación de teletexto son válidos",
        TextKey::TeletextAuthoringHealthValidDetail => "Los ajustes de creación de teletexto son válidos. Cada borrador y vista previa sigue requiriendo una validación con límites definidos. Esta comprobación no verifica las páginas creadas, la publicación, la compatibilidad completa con el nivel 2.5 ni los límites de memoria.",
        TextKey::TeletextAuthoringHealthInvalidBrief => "Los ajustes de creación de teletexto no son válidos",
        TextKey::TeletextAuthoringHealthInvalidDetail => "Los ajustes de creación de teletexto no son válidos. La preparación de borradores y la vista previa no están disponibles; la reproducción normal no se ve afectada. Corrige los ajustes de creación de teletexto.",
        TextKey::TeletextAuthoringHealthUnreadableBrief => "No se han podido leer los ajustes de creación de teletexto",
        TextKey::TeletextAuthoringHealthUnreadableDetail => "No se han podido leer los ajustes de creación de teletexto. La preparación de borradores y la vista previa no están disponibles; la reproducción normal no se ve afectada. Comprueba la disponibilidad y el acceso a la base de datos.",
        TextKey::TeletextWorkTitle => "Configuración de tareas de teletexto",
        TextKey::TeletextWorkDefault => "Las tareas de teletexto se ejecutan de una en una de forma predeterminada. Esto no es un límite de memoria ni confirma que las páginas creadas estén listas para emitirse.",
        TextKey::TeletextWorkConfigured => "El límite configurado es de {count} tareas de teletexto simultáneas. Esto no es un límite de memoria ni confirma que las páginas creadas estén listas para emitirse.",
        TextKey::TeletextWorkInvalid => "El número de tareas de teletexto simultáneas debe ser un entero positivo. Las tareas no estarán disponibles hasta que se corrija este ajuste.",
        TextKey::TeletextSourceStorageInvalid => "La configuración de almacenamiento de las fuentes no es válida o no está disponible. Los subtítulos opcionales de teletexto de fuentes locales y proveedores no están disponibles; la reproducción habitual de audio y vídeo sigue disponible.",
        TextKey::TeletextOutputTitle => "Configuración de salida de teletexto",
        TextKey::TeletextOutputAbsentBrief => "La salida de teletexto no está configurada",
        TextKey::TeletextOutputAbsentHelp => "No hay ninguna política de salida de teletexto configurada. Los canales siguen reproduciéndose normalmente sin añadir teletexto.",
        TextKey::TeletextOutputConfiguredBrief => "Los ajustes de salida de teletexto son válidos",
        TextKey::TeletextOutputConfiguredHelp => "Los ajustes de salida de teletexto son válidos. La reproducción sigue comprobando las páginas aceptadas y la compatibilidad del flujo de cada canal. Esta comprobación no verifica la transmisión de teletexto, la compatibilidad completa con el nivel 2.5 ni los límites de memoria.",
        TextKey::TeletextOutputInvalidBrief => "Los ajustes de salida de teletexto no son válidos",
        TextKey::TeletextOutputInvalidHelp => "Los ajustes de salida de teletexto no son válidos. La reproducción normal continúa sin añadir teletexto. Corrige los ajustes para activar la salida de teletexto.",
        TextKey::TeletextOutputUnreadableBrief => "No se pudieron leer los ajustes de salida de teletexto",
        TextKey::TeletextOutputUnreadableHelp => "No se pudieron leer los ajustes de salida de teletexto. La reproducción normal continúa sin añadir teletexto. Comprueba la disponibilidad y el acceso a la base de datos.",
        TextKey::TeletextReadinessTitle => "Preparación del teletexto",
        TextKey::TeletextReadinessHelp => "Cada paso se comprueba por separado. Activado, validado, publicado y emitido son estados distintos. Aquí no se comprueba la visualización en un cliente.",
        TextKey::TeletextReadinessDone => "Listo",
        TextKey::TeletextReadinessMissing => "Acción necesaria",
        TextKey::TeletextReadinessAddon => "Complemento de teletexto activado para este canal",
        TextKey::TeletextReadinessAddonHelp => "Activa un complemento y elige un perfil válido en la sección de complementos de abajo.",
        TextKey::TeletextReadinessCapacity => "Capacidad de teletexto (políticas de creación y salida)",
        TextKey::TeletextCapacityProfileTvguide16 => "Guía de TV (nivel 1/1.5) · 16 páginas · 1.000 registros de origen",
        TextKey::TeletextCapacityProfileTvguide16Large => "Guía de TV (nivel 1/1.5) · 16 páginas · 24.576 registros de origen",
        TextKey::TeletextCapacityActive => "Ambas políticas coinciden con este perfil de capacidad:",
        TextKey::TeletextCapacityCustom => "Las dos políticas válidas no corresponden a un mismo perfil. Confirma su sustitución para cambiarlas.",
        TextKey::TeletextCapacityAbsent => "Falta una o ambas políticas de teletexto. Los canales se reproducen sin teletexto hasta que apliques un perfil de capacidad.",
        TextKey::TeletextCapacityInvalid => "Una o ambas políticas de teletexto no son válidas o no se pueden leer. La reproducción normal continúa sin teletexto.",
        TextKey::TeletextCapacityApplyHelp => "Al aplicar se escriben ambas políticas globales tras la validación del servidor. Cada límite es un máximo: una guía mayor se rechaza con un diagnóstico, nunca se recorta. Afecta a todos los canales con teletexto.",
        TextKey::TeletextCapacityConfirmScope => "Entiendo que esto cambia los ajustes de teletexto de todos los canales",
        TextKey::TeletextCapacityImport => "Importar archivos de capacidad",
        TextKey::TeletextCapacityImportReplace => "Sustituir los ajustes de capacidad existentes",
        TextKey::TeletextInvalidAuthoringFile => "El archivo de políticas de creación no es válido.",
        TextKey::TeletextInvalidOutputFile => "El archivo de políticas de salida no es válido.",
        TextKey::TeletextCapacityReplace => "Sustituir también las políticas existentes ajustadas manualmente",
        TextKey::TeletextCapacityApply => "Aplicar perfil de capacidad",
        TextKey::TeletextCapacitySaved => "Se aplicó el perfil de capacidad. Valida y publica las páginas para iniciar el teletexto.",
        TextKey::TeletextCapacityExists => "Los ajustes de capacidad existentes son diferentes. Confirma la sustitución para continuar.",
        TextKey::TeletextCapacityScopeUnconfirmed => "Confirma que el cambio se aplica a todos los canales antes de aplicar el perfil.",
        TextKey::TeletextReadinessRoute => "La ruta de salida transporta teletexto",
        TextKey::TeletextRouteLegacy => "MPEG-TS: el servidor añade teletexto a la emisión de este canal.",
        TextKey::TeletextRouteHybridBuiltin => "MPEG-TS Hybrid con el contenedor integrado: el servidor añade teletexto a la emisión final.",
        TextKey::TeletextRouteHybridScript => "MPEG-TS Hybrid usa el script MPEG-TS global indicado abajo, que crea la emisión final por sí mismo. El servidor no puede añadirle teletexto.",
        TextKey::TeletextRouteHls => "HLS Segmenter transmite teletexto DVB en segmentos MPEG-TS. HLS Direct y fMP4 no lo admiten.",
        TextKey::TeletextRouteFixChannel => "Solución solo para este canal: configura el modo de streaming en MPEG-TS en el editor del canal (motor Legacy). Los demás canales no cambian.",
        TextKey::TeletextRouteFixGlobal => "Alternativa de alcance global: no elijas ningún script MPEG-TS (contenedor integrado) en los ajustes de FFmpeg. Esto cambia la emisión Hybrid de todos los canales.",
        TextKey::TeletextRouteScript => "Script MPEG-TS",
        TextKey::TeletextReadinessPublished => "Páginas validadas publicadas",
        TextKey::TeletextReadinessPending => "Una revisión validada espera la publicación expresa.",
        TextKey::TeletextReadinessUnpublished => "Todavía no hay nada publicado. Prepara y valida un borrador abajo y luego publícalo expresamente.",
        TextKey::TeletextReadinessBroadcast => "Emisión confirmada por una salida activa",
        TextKey::TeletextReadinessNoOutputs => "No hay ninguna salida activa ahora. Inicia la emisión y vuelve a cargar esta página para confirmar la entrega.",
        TextKey::TeletextReadinessDelivering => "Salidas activas que confirman la entrega de teletexto",
        TextKey::TeletextReadinessFailed => "La última salida de teletexto de este canal se detuvo el",
        TextKey::TeletextFailureCapacity => "La salida de tasa constante dejó muy poco espacio junto a los picos de vídeo. Aumente moderadamente el margen de tasa de bits del perfil FFmpeg o reduzca su búfer de vídeo (VBV) y reinicie el canal. La reproducción normal sin teletexto sigue funcionando.",
        TextKey::TeletextFailureDeadline => "La salida no cumplió su plazo de entrega, normalmente porque el codificador o el cliente se retrasaron. Compruebe la carga del servidor y el perfil FFmpeg del canal y reinicie el canal.",
        TextKey::TeletextFailureSource => "La salida del codificador terminó o falló antes de poder transportar el teletexto. Revise el registro de FFmpeg de este canal.",
        TextKey::TeletextFailureTransport => "La salida MPEG-TS fue rechazada por las comprobaciones de transporte del teletexto (PSI, reloj o tramas). Compruebe que la ruta de salida anterior admite teletexto y reinicie el canal.",
        TextKey::TeletextDecoderTitle => "Decodificación del teletexto",
        TextKey::TeletextDecoderReady => "El motor FFmpeg seleccionado ha superado las comprobaciones de selección de páginas de teletexto, texto de subtítulos y decodificación de imágenes en color.",
        TextKey::TeletextDecoderMissing => "La decodificación del teletexto no está disponible. Seleccione un motor FFmpeg 9 compatible con teletexto mediante libzvbi.",
        TextKey::TeletextDecoderOptions => "El decodificador de teletexto carece de las opciones necesarias de selección de páginas o representación. Seleccione un motor FFmpeg 9 compatible.",
        TextKey::TeletextDecoderHelpFailed => "No se ha podido completar la comprobación del decodificador de teletexto. Revise la disponibilidad y los permisos del motor FFmpeg.",
        TextKey::TeletextDecoderTextFailed => "Ha fallado la decodificación de páginas de teletexto y texto de subtítulos. Seleccione un motor FFmpeg 9 compatible.",
        TextKey::TeletextDecoderOriginalPtsUnavailable => "El entorno puede descodificar teletexto, pero no conservar las marcas de tiempo originales de los subtítulos en directo. Los subtítulos de teletexto en directo no están disponibles; la reproducción normal sigue disponible.",
        TextKey::TeletextDecoderBitmapFailed => "Ha fallado la decodificación de imágenes de teletexto en color. Seleccione un motor FFmpeg 9 compatible.",
        TextKey::NextRuntimeAvailability => "Disponibilidad del motor Next",
        TextKey::NextEncoderUnknown => "Verificación incompleta del codificador de Next",
        TextKey::NextEncoderUnavailable => "Aceleración de Next no disponible. Se prevé procesamiento por software",
        TextKey::NextEncoderSoftware => "El codificador de Next no admite este formato o profundidad de bits. Se prevé codificación por software",
        TextKey::NextEncoderFailed => "Falló la prueba del codificador de Next. Se prevé codificación por software",
        TextKey::NextEncoderNvenc => "Next no puede cargar la biblioteca del codificador NVIDIA. Se prevé codificación por software",
        TextKey::NextOverlayInvalid => "La configuración superpuesta de Next no está disponible o no es válida",
        TextKey::NextOverlaySchema => "Las configuraciones superpuestas de Next requieren un URI de versión compatible ({versions}). Revisa los ajustes de copia antes de actualizar una configuración antigua.",
        TextKey::NextOverlayIncomplete => "La validación de la configuración superpuesta de Next está incompleta",
        TextKey::NextSessionContract => "No se pudieron verificar los controles de sesión del entorno Next. Los canales Next habilitados requieren un entorno validado que admita el tiempo de inactividad y el búfer de inicio.",
        TextKey::NextSessionContractBrief => "Los controles de sesión de Next no están disponibles",
        TextKey::JavascriptAudioSelectionTitle => "Selección de audio JavaScript",
        TextKey::JavascriptAudioSelectionHealthy => "No se han registrado errores de selección desde el inicio. Los scripts no ejecutados no están validados.",
        TextKey::JavascriptAudioSelectionFailures => "{count} errores de selección desde el inicio; se ha usado la selección de audio integrada. Revisa scripts/audio-stream-selector y los límites de ADR 0096. El contador se restablece al reiniciar.",
        TextKey::JellyfinStreamIndexesTitle => "Índices de flujos de Jellyfin",
        TextKey::JellyfinStreamIndexesRepairBrief => "Es necesario reparar los índices de flujos de Jellyfin",
        TextKey::JellyfinStreamIndexesRepair => "Es necesario reparar los índices de flujos de {count} versiones multimedia de Jellyfin. Vuelve a analizar sus bibliotecas para corregir la selección de audio, vídeo y subtítulos integrados. Se conservan las pistas seleccionadas. Las bibliotecas desactivadas permanecen desactivadas; activa el análisis solo si lo deseas.",
        TextKey::LocalDateAddedRepair => "{count} elementos multimedia locales no tienen fecha de incorporación. Vuelve a analizar sus bibliotecas para recuperar las fechas de creación de los archivos; los archivos no disponibles no se modifican. Estos elementos pueden faltar en las búsquedas de incorporaciones recientes hasta que se reparen.",
        TextKey::LocalDateAddedRepairBrief => "Hay que reparar las fechas de incorporación locales",
        TextKey::AddonListDiskUsageTitle => "Uso del disco de las listas de complementos",
        TextKey::AddonListDiskUsageBrief => "Aviso de uso del disco de las listas de complementos",
        TextKey::AddonListDiskUsageUnavailable => "No se pudo medir por completo el uso del disco de las listas de complementos. Comprueba el acceso al almacenamiento y repite la comprobación de estado.",
        TextKey::AddonListDiskUsageUnavailableBrief => "No se pudo medir el uso del disco de las listas de complementos.",
        TextKey::AddonListDiskUsageLine => "Lista n.º {id}: {used} GB usados; aviso a partir de {limit} GB.",
        TextKey::AddonListsCombinedDiskUsageLine => "Total: {used} GB usados; aviso a partir de {limit} GB.",
        TextKey::AddonMediaListUrl => "URL de la lista de add-on",
        TextKey::AddonMediaListFolder => "Carpeta de almacenamiento",
        TextKey::AddonMediaListFolderHelp => {
            "Opcional; si se omite, se deriva del nombre de la lista"
        }
        TextKey::DestructiveActions => "Acciones destructivas",
        TextKey::ReconcileEntireSource => "Conciliar toda la fuente",
        TextKey::ReconcileEntireSourceHelp => {
            "Compara una instantánea completa de la fuente sin cambiar la publicación actual ni los ajustes de los elementos."
        }
        TextKey::ReconcileQueued => "Conciliación completa de la fuente en cola.",
        TextKey::ReconcileFailed => "Falló la conciliación completa de la fuente.",
        TextKey::ResetAndReload => "Restablecer y volver a cargar",
        TextKey::ResetAddonMediaListHelp => {
            "Elimina todos los resultados generados para esta lista y después pone en cola una importación completa."
        }
        TextKey::SourceHost => "Host de origen",
        TextKey::ResetRemoves => "Este restablecimiento elimina",
        TextKey::ResetRemovesItems => {
            "Elementos importados, metadatos del proveedor, cambios del operador, numeración de episodios y sustituciones."
        }
        TextKey::ResetRemovesArtifacts => {
            "Medios generados, archivos NFO, imágenes, subtítulos, cachés y archivos guardados."
        }
        TextKey::ResetRemovesRuntime => {
            "Trabajos, puntos de control, artefactos de revisión, elementos de la lista de reproducción generada y medios proyectados."
        }
        TextKey::ResetRetains => "Este restablecimiento conserva",
        TextKey::ResetRetainsSettings => {
            "El nombre de la lista, los vínculos con el add-on, el origen y la biblioteca, la identidad de la lista de reproducción generada, las políticas de actualización y publicación, la cuota de artefactos y otros ajustes del operador."
        }
        TextKey::ResetReloadFailureWarning => {
            "Si falla la recarga, los canales y la lista de reproducción generada permanecen vacíos."
        }
        TextKey::TypeListNameToConfirm => "Escribe el nombre actual de la lista para confirmar",
        TextKey::ResetQueued => "Restablecimiento y recarga puestos en cola.",
        TextKey::ResetAddonMediaListFailed => "Ha fallado el restablecimiento y la recarga.",
        TextKey::ChapterInput => "Capítulos",
        TextKey::ChapterInputHelp => "Opcional, uno por línea: 0:00 Introducción",
        TextKey::RestoreProviderChapters => "Restaurar capítulos del proveedor",
        TextKey::ManagedByAddon => "Gestionado por un complemento",
        TextKey::Trash => "Papelera",
        TextKey::TrashAlreadyEmpty => "La papelera ya está vacía.",
        TextKey::TrashEmpty => "La papelera está vacía.",
        TextKey::TrashEmptyConfirm => {
            "¿Eliminar de la base de datos todos los elementos cuyo archivo no se encuentra?"
        }
        TextKey::TrashEmptyConfirmHelp => {
            "Esto elimina de forma permanente los elementos multimedia que faltan actualmente y sus filas de metadatos dependientes."
        }
        TextKey::TrashSubtitle => {
            "Elementos cuyos archivos de origen no se encuentran actualmente en el disco o en el proveedor."
        }
        TextKey::Troubleshooting => "Diagnóstico",
        TextKey::TunerCount => "Número de sintonizadores",
        TextKey::HdhrDisabledByJwt => "Elimina JWT__IssuerSigningKey / JWT:IssuerSigningKey y reinicia ErsatzRS para activar IPTV y HDHomeRun. Las emisiones son accesibles sin autenticación. Para el acceso remoto, utiliza una VPN o un proxy inverso con autenticación.",
        TextKey::TvShows => "Series",
        TextKey::Ui => "UI",
        TextKey::UnavailableLocalMediaMessage => "Hay {count} elementos no disponibles porque ErsatzRS no puede encontrarlos en el disco, entre ellos: {items}",
        TextKey::UnavailableRemoteStreamsMessage => "Hay {count} Remote Streams no disponibles porque su proveedor indica que no se pueden reproducir, entre ellos: {items}",
        TextKey::Unavailable => "No disponible",
        TextKey::UseActualTimes => "Usar horas reales",
        TextKey::UseCustomPlaybackOrder => "Usar orden de reproducción personalizado",
        TextKey::UseChaptersAsMediaItems => "Usar capítulos como elementos multimedia",
        TextKey::UseChaptersAsMediaItemsHelp => {
            "Programar capítulos individuales en lugar de archivos completos"
        }
        TextKey::UseEmbeddedSubtitles => "Usar subtítulos incrustados",
        TextKey::Uuid => "UUID",
        TextKey::UntitledItem => "Elemento sin título",
        TextKey::WindowsStartup => "Inicio con Windows",
        TextKey::WindowsStartupNeedsRepair => {
            "El comando de inicio guardado apunta a otra ubicación. Aplica este ajuste para repararlo."
        }
        TextKey::WindowsStartupUnavailable => {
            "El inicio con Windows no está disponible porque no se ha encontrado el iniciador incluido o no se ha podido leer el registro."
        }
        TextKey::ActiveTranscodeLimit => "Máximo de transcodificaciones de emisión simultáneas",
        TextKey::ActiveTranscodeLimitHelp => {
            "Límite estricto de transcodificaciones de emisión de FFmpeg. Cuando todas las ranuras están ocupadas, un nuevo espectador recibe una respuesta de que todas las emisiones están en uso hasta que se libera una; las emisiones activas no eluden el límite."
        }
        TextKey::ActiveTranscodeSuggestionHardware => {
            "Se ha detectado un codificador de hardware; es un valor recomendado, no un cambio automático."
        }
        TextKey::ActiveTranscodeSuggestionSoftware => {
            "Solo hay codificación por software; es un valor recomendado, no un cambio automático."
        }
        TextKey::Peak => "pico",
        TextKey::StreamsInUse => "Emisiones en uso",
        TextKey::SuggestedTranscodeLimit => "Valor recomendado",
        TextKey::Watermarks => "Marcas de agua",
        TextKey::Width => "Anchura",
        TextKey::WorkAheadSegmenterLimit => "Transcodificaciones HLS anticipadas",
        TextKey::WorkAheadSegmenterLimitHelp => {
            "Número de ranuras de transcodificación HLS que pueden adelantarse a máxima velocidad para crear búfer. El trabajo anticipado siempre cede ante las emisiones que se están viendo."
        }
        TextKey::AccelerationKind => "Tipo de aceleración",
        TextKey::AddFfmpegProfile => "Añadir perfil de FFmpeg",
        TextKey::AddProfile => "Añadir perfil",
        TextKey::AllowBFrames => "Permitir fotogramas B",
        TextKey::AllowWatermarks => "Permitir marcas de agua",
        TextKey::Audio => "Audio",
        TextKey::AudioBitrate => "Tasa de bits de audio (kbit/s)",
        TextKey::AudioBufferSize => "Tamaño del búfer de audio (kbit)",
        TextKey::AudioChannels => "Canales",
        TextKey::AudioFormat => "Formato de audio",
        TextKey::BitDepth => "Profundidad de bits",
        TextKey::Copy => "Copiar",
        TextKey::CopyBlock => "Copiar bloque",
        TextKey::CopyFailed => "No se ha podido copiar",
        TextKey::CopyNameSuffix => "Copiar",
        TextKey::CopyProfile => "Copiar perfil",
        TextKey::CopyTemplate => "Copiar plantilla",
        TextKey::Crop => "Recortar",
        TextKey::DeinterlaceVideo => "Desentrelazar vídeo",
        TextKey::Edit => "Editar",
        TextKey::EditBlock => "Editar bloque",
        TextKey::EditCollection => "Editar colección",
        TextKey::EditFfmpegProfile => "Editar perfil de FFmpeg",
        TextKey::EditMultiCollection => "Editar multicolección",
        TextKey::EditRerunCollection => "Editar colección de reposiciones",
        TextKey::EditTemplate => "Editar plantilla",
        TextKey::Expression => "Expresión",
        TextKey::Fallback => "Alternativo",
        TextKey::FillerKind => "Tipo de relleno",
        TextKey::General => "General",
        TextKey::HardwareAcceleration => "Aceleración por hardware",
        TextKey::HardwareIfPossible => "Hardware si es posible",
        TextKey::ProfileDeleteDefault => "El perfil FFmpeg predeterminado no se puede eliminar.",
        TextKey::ProfileDeleteInUse => "Un canal utiliza este perfil FFmpeg y no se puede eliminar.",
        TextKey::ProfileDeleteFailed => "No se pudo eliminar el perfil FFmpeg.",
        TextKey::NewProfileName => "Nuevo nombre de perfil",
        TextKey::NoneOption => "(Ninguno)",
        TextKey::NumHelp => "número del punto intermedio, empezando por 1",
        TextKey::OptionalDisplayTitle => "Título de visualización opcional...",
        TextKey::TranscodeAudio => "Transcodificar audio",
        TextKey::NormalizeColors => "Normalizar colores",
        TextKey::NormalizeFramerate => "Normalizar frecuencia de fotogramas",
        TextKey::NormalizeLoudness => "Normalizar sonoridad",
        TextKey::TranscodeVideo => "Transcodificar vídeo",
        TextKey::Off => "Desactivado",
        TextKey::Pad => "Completar",
        TextKey::PadNearestFifteenMinutes => "15 (:00, :15, :30, :45)",
        TextKey::PadNearestFiveMinutes => "5 (:00, :05, :10, :15, :20, etc.)",
        TextKey::PadNearestTenMinutes => "10 (:00, :10, :20, :30, :40, :50)",
        TextKey::PadNearestThirtyMinutes => "30 (:00, :30)",
        TextKey::PadMode => "Modo de ajuste",
        TextKey::PadToNearestMinute => "Completar hasta el minuto más cercano",
        TextKey::PointHelp => "posición del punto intermedio, en segundos",
        TextKey::ProfileCopied => "Perfil copiado.",
        TextKey::ProfileNotFound => "No se ha encontrado el perfil.",
        TextKey::QsvExtraHardwareFrames => "Fotogramas de hardware adicionales de QSV",
        TextKey::Resolution => "Resolución",
        TextKey::SampleRateKhz => "Frecuencia de muestreo (kHz)",
        TextKey::SaveDecoTemplate => "Guardar plantilla de decoración",
        TextKey::SaveProfile => "Guardar perfil",
        TextKey::SaveFillerPreset => "Guardar preajuste de relleno",
        TextKey::SaveRerunCollection => "Guardar colección de reposiciones",
        TextKey::SaveSequentialSchedule => "Guardar programación secuencial",
        TextKey::SaveTemplate => "Guardar plantilla",
        TextKey::SaveBlock => "Guardar bloque",
        TextKey::ScaleAndPad => "Escalar y completar",
        TextKey::ScalingBehavior => "Comportamiento de escalado",
        TextKey::Software => "Software",
        TextKey::Stretch => "Estirar",
        TextKey::TargetLoudnessLufs => "Sonoridad objetivo (LUFS)",
        TextKey::ThreadCountAuto => "Número de hilos (0 = automático)",
        TextKey::NativeEngineOnlyHelp => "Solo el motor nativo de ErsatzRS utiliza este ajuste. ErsatzTV Next lo ignora.",
        TextKey::OutputDynamicRange => "Rango dinámico de salida",
        TextKey::OutputDynamicRangeCopyHint => {
            "El vídeo se copia, por lo que la salida conserva el rango dinámico del origen."
        }
        TextKey::HdrStaticMetadataHint => {
            "Déjalo vacío para usar los valores predeterminados de HDR10 documentados. Solo se aplican cuando el origen no contiene metadatos HDR propios; la pantalla de masterización y los niveles de luz del origen siempre tienen prioridad."
        }
        TextKey::HdrMasteringDisplay => "Pantalla de masterización",
        TextKey::HdrMaxCll => "MaxCLL (cd/m²)",
        TextKey::HdrMaxFall => "MaxFALL (cd/m²)",
        TextKey::TonemapAlgorithm => "Algoritmo de mapeo de tonos",
        TextKey::VaapiDevicePath => "Ruta del dispositivo VAAPI",
        TextKey::VaapiDisplay => "Pantalla VAAPI",
        TextKey::VaapiDriver => "Controlador VAAPI",
        TextKey::Video => "Video",
        TextKey::VideoBitrate => "Tasa de bits de vídeo (kbit/s)",
        TextKey::VideoBufferSize => "Tamaño del búfer de vídeo (kbit)",
        TextKey::VideoFormat => "Formato de vídeo",
        TextKey::VideoPreset => "Preajuste de vídeo",
        TextKey::VideoTune => "Ajuste de vídeo",
        TextKey::VideoProfile => "Perfil de vídeo",
        TextKey::ViewCollection => "Ver colección",
        TextKey::ViewPlaylist => "Ver lista de reproducción",
        TextKey::AddAll => "Añadir todo",
        TextKey::AddAllToCollection => "Añadir todo a la colección",
        TextKey::AddAllToPlaylist => "Añadir todo a la lista de reproducción",
        TextKey::AddedItemToPlaylist => "Elemento añadido a la lista de reproducción.",
        TextKey::AddedArtistToSchedule => "Artista añadido a la programación",
        TextKey::AddedMovieToSchedule => "Película añadida a la programación",
        TextKey::AddedSeasonToSchedule => "Temporada añadida a la programación",
        TextKey::AddedShowToSchedule => "Serie añadida a la programación",
        TextKey::AddingItem => "Añadiendo elemento...",
        TextKey::AddingItemToPlaylist => "Añadiendo elemento a la lista de reproducción...",
        TextKey::Artists => "Artistas",
        TextKey::ClearSelection => "Borrar selección",
        TextKey::Collection => "Colección",
        TextKey::CollectionNameRequired => "El nombre de la colección es obligatorio",
        TextKey::CollectionNotFound => "No se ha encontrado la colección",
        TextKey::CollectionRenamed => "Colección renombrada.",
        TextKey::EditAddonMediaListProperties => "Editar propiedades de la lista de add-on",
        TextKey::EnterAddonMediaListUrl => "Introduce la URL de la lista de add-on",
        TextKey::EnterSearchQuery => "Introduce una consulta de búsqueda.",
        TextKey::Episodes => "Episodios",
        TextKey::LoadingCollections => "Cargando colecciones...",
        TextKey::LoadingPlaylistGroups => "Cargando grupos de listas de reproducción...",
        TextKey::LoadingPlaylists => "Cargando listas de reproducción...",
        TextKey::GeneratePlaylist => "Crear lista en el orden original",
        TextKey::GeneratePlaylistFromSortedAddonMediaListItems => {
            "Conservar el orden original del proveedor después de cada publicación"
        }
        TextKey::MusicVideos => "Vídeos musicales",
        TextKey::NewCollectionName => "Nuevo nombre de colección",
        TextKey::SearchPrimaryOnly => "Solo se buscan las versiones principales.",
        TextKey::SearchIncludeVersions => "Incluir versiones alternativas y extras",
        TextKey::NoMediaMatched => "No se han encontrado coincidencias multimedia.",
        TextKey::NoItemsToAdd => "No hay elementos que añadir.",
        TextKey::NoItemsToPreview => "No hay elementos que previsualizar.",
        TextKey::NoPlaylistsInGroup => "No hay listas de reproducción en este grupo.",
        TextKey::PleaseChoosePlaylist => "Elige una lista de reproducción.",
        TextKey::RequestFailed => "La solicitud ha fallado",
        TextKey::Released => "Publicado",
        TextKey::SaveAs => "Guardar como",
        TextKey::Seasons => "Temporadas",
        TextKey::SeeAll => "Ver todo >>",
        TextKey::SelectAll => "Seleccionar todo",
        TextKey::SelectGroup => "(Selecciona un grupo)",
        TextKey::SelectPlaylist => "(Selecciona una lista de reproducción)",
        TextKey::SelectSearchCollectionHelp => {
            "Selecciona la colección a la que añadir los resultados de búsqueda."
        }
        TextKey::SelectSearchPlaylistHelp => {
            "Selecciona la lista de reproducción a la que añadir los resultados de búsqueda."
        }
        TextKey::Selected => "Seleccionado",
        TextKey::SelectCollectionToAddThisMovie => {
            "Selecciona una colección a la que añadir esta película."
        }
        TextKey::SelectPlaylistToAddThisMovie => {
            "Selecciona una lista de reproducción a la que añadir esta película."
        }
        TextKey::Add => "Añadir",
        TextKey::AddLibrary => "Añadir biblioteca",
        TextKey::Address => "Dirección",
        TextKey::AddressRequired => "La dirección es obligatoria.",
        TextKey::ApiKey => "Clave de API",
        TextKey::ApiKeyRequired => "La clave de API es obligatoria.",
        TextKey::MediaServerDiscoveryFailed => "Comprueba la dirección del servidor, la clave de API y el acceso a las bibliotecas.",
        TextKey::AuthorizedRedirecting => "Autorizado; redirigiendo...",
        TextKey::CheckingEveryTwoSeconds => "Comprobando cada 2 segundos...",
        TextKey::ClickAuthorizePlex => "Haz clic aquí para autorizar en Plex.tv",
        TextKey::ClickPlayoutItemHelp => {
            "Haz clic en un elemento del playout para consultar su título, horarios y contexto de programación."
        }
        TextKey::SearchAddons => "Buscar en complementos",
        TextKey::SearchItems => "Buscar en elementos",
        TextKey::AllStatuses => "Todos los estados",
        TextKey::AddonListsWarningsOnly => "Mostrar solo listas con advertencias",
        TextKey::NoAddonListsWithWarnings => "No hay listas con advertencias.",
        TextKey::AddonListSourceId => "ID de origen",
        TextKey::JellyfinEmptyTitle => "No se ha configurado ninguna fuente de Jellyfin",
        TextKey::JellyfinSetupHelp => "Introduce la dirección del servidor y la clave de API de Jellyfin para elegir qué bibliotecas sincronizar.",
        TextKey::ScanAllLibraries => "Escanear todo",
        TextKey::ScanAllSummary => "En cola: {queued} · Omitidas: {skipped} · Fallidas: {failed}",
        TextKey::LibraryRemovalHelp => "Se eliminarán del catálogo la biblioteca y los elementos escaneados. Los archivos multimedia se conservarán en el disco.",
        TextKey::JellyfinRemovalHelp => "La conexión y sus bibliotecas se eliminarán de ErsatzRS.",
        TextKey::ConfigureConnection => "Configurar conexión",
        TextKey::Connection => "Conexión",
        TextKey::DeepScanCollections => "Analizar colecciones exhaustivamente",
        TextKey::DeepScanLibrary => "Analizar biblioteca exhaustivamente",
        TextKey::DeepScanConfirmationQuestion => "¿Quieres realizar un análisis exhaustivo de {name}?",
        TextKey::DeepScanConfirmationWarning => "Un análisis exhaustivo actualiza todo, incluso los elementos que parecen no haber cambiado, y puede tardar mucho más que un análisis normal.",
        TextKey::LibraryScanJavascriptRequired => "Se requiere JavaScript para analizar las bibliotecas y las colecciones externas. Activa JavaScript para revisar y confirmar un análisis exhaustivo.",
        TextKey::DeepScan => "Análisis exhaustivo",
        TextKey::EditLibrary => "Editar biblioteca",
        TextKey::EditPlaylist => "Editar lista de reproducción",
        TextKey::EnterOnePathPerLine => "Introduce una ruta por línea.",
        TextKey::Error => "Error",
        TextKey::ExternalCollections => "Colecciones externas",
        TextKey::Information => "Información",
        TextKey::Kind => "Tipo",
        TextKey::Library => "Biblioteca",
        TextKey::LibraryKind => "Tipo de biblioteca",
        TextKey::LibraryPaths => "Rutas de la biblioteca",
        TextKey::FolderPreview => "Examinar carpetas de series",
        TextKey::FolderPreviewHelp => "Para series de TV: examina hasta ocho rutas absolutas antes de guardar. La vista previa lee como máximo 10.000 entradas, 32 niveles y dos segundos de trabajo del sistema de archivos; no modifica archivos ni ajustes.",
        TextKey::FolderPreviewCandidates => "Son archivos candidatos, no medios decodificados. Se muestran hasta 40 ejemplos de diagnóstico por carpeta. Estructura esperada: biblioteca/serie/temporada/archivos; las carpetas intermedias no se exploran automáticamente.",
        TextKey::FolderPreviewPartial => "Vista previa parcial: se alcanzó un límite. Las cifras no abarcan toda la carpeta.",
        TextKey::FolderPreviewUnavailable => "Vista previa no disponible. Selecciona series de TV e introduce entre una y ocho rutas absolutas (máximo 4.096 bytes cada una). Comprueba el acceso y vuelve a intentarlo; puede haber otra vista previa en curso.",
        TextKey::FolderIgnoredExtension => "Extensión ignorada",
        TextKey::FolderUnsupportedNesting => "Anidamiento no compatible o vídeo mal ubicado",
        TextKey::FolderEmptyShow => "Series sin medios descubiertos",
        TextKey::FolderUnreadable => "Entrada ilegible",
        TextKey::FolderRepeated => "Carpeta repetida o ciclo de enlaces",
        TextKey::FolderDepthLimit => "Límite de profundidad de carpetas",
        TextKey::FolderInspected => "Entradas examinadas",
        TextKey::FolderExtras => "Vídeos adicionales candidatos",
        TextKey::FolderHidden => "Entradas ocultas",
        TextKey::LocalLibraryPathAbsolute => "La ruta [{path}] debe ser absoluta.",
        TextKey::LocalLibraryPathExists => "La ruta [{path}] debe ser una carpeta existente.",
        TextKey::LocalLibraryPathConflict => "La ruta [{path}] se solapa con una ruta de otra biblioteca.",
        TextKey::LocalLibraries => "Bibliotecas locales",
        TextKey::LocalPath => "Ruta local",
        TextKey::MediaKind => "Tipo de contenido multimedia",
        TextKey::NoLibrariesConfigured => {
            "No hay bibliotecas configuradas. Añade primero una fuente multimedia."
        }
        TextKey::NoSchedulingContext => "No hay contexto de programación",
        TextKey::NoPlayoutItemsInWindow => {
            "No hay elementos del playout en este intervalo de 24 horas"
        }
        TextKey::NoPlayoutsFound => "No se han encontrado playouts.",
        TextKey::NoPathReplacements => "No hay sustituciones de rutas.",
        TextKey::Paths => "Rutas",
        TextKey::PathReplacements => "Sustituciones de rutas",
        TextKey::PlexSignInHelp => "Inicia sesión en Plex para añadir una fuente multimedia.",
        TextKey::Remote => "Remoto",
        TextKey::RemotePath => "Ruta remota",
        TextKey::Remove => "Quitar",
        TextKey::RemoveBlockFromTemplate => "Quitar bloque de la plantilla",
        TextKey::RemoveContent => "Quitar contenido",
        TextKey::Retry => "Reintentar",
        TextKey::Saved => "Guardado.",
        TextKey::Saving => "Guardando...",
        TextKey::QuickScan => "Análisis rápido",
        TextKey::ScanCollections => "Analizar colecciones",
        TextKey::ScanFailed => "El análisis ha fallado",
        TextKey::ScanLibrary => "Analizar biblioteca",
        TextKey::ScanQueued => "Análisis en cola",
        TextKey::Scanning => "Analizando...",
        TextKey::Server => "Servidor",
        TextKey::ServerAddress => "Dirección del servidor",
        TextKey::PlexRefreshFailed => "No se pudieron actualizar las bibliotecas de Plex. Comprueba la conexión con el servidor e inténtalo de nuevo.",
        TextKey::ReauthenticatePlex => "Volver a iniciar sesión en Plex",
        TextKey::PlexMissingServer => "Servidor ausente en Plex",
        TextKey::PlexMissingHelp => "Este servidor ya no aparece en tu cuenta de Plex. Reclámalo de nuevo en Plex o elimínalo aquí. El contenido se conserva y los escaneos están pausados.",
        TextKey::PlexSignedOutHelp => "Vuelve a iniciar sesión para restablecer el acceso a Plex. Tus fuentes multimedia y el contenido sincronizado se conservan.",
        TextKey::PlexRemoveServerHelp => "Eliminar este servidor borra sus bibliotecas y el contenido sincronizado de ErsatzRS. Los archivos del servidor Plex no se eliminan.",
        TextKey::PlexSignInFailed => "El inicio de sesión en Plex ha fallado o ha caducado. Inténtalo de nuevo.",
        TextKey::SignIn => "Iniciar sesión",
        TextKey::SignOut => "Cerrar sesión",
        TextKey::SignedOut => "Has cerrado la sesión de ErsatzRS.",
        TextKey::SignInToPlex => "Iniciar sesión en Plex",
        TextKey::SignOutOfPlex => "Cerrar sesión en Plex",
        TextKey::Sync => "Sincronizar",
        TextKey::WaitingForPlexAuthorization => "Esperando la autorización de Plex.",
        TextKey::AddChannel => "Añadir canal",
        TextKey::ChannelPackageImport => "Importar paquete de canal",
        TextKey::ChannelPackageFile => "Archivo ZIP",
        TextKey::ChannelPackageHelp => "Elige un archivo ZIP de confianza (hasta 16 MiB) con channel.json, un logotipo PNG y una fuente incluida o disponible por HTTPS. La vista previa comprueba los archivos sin conexión.",
        TextKey::ChannelPackageReview => "Revisar paquete de canal",
        TextKey::ChannelPackageBundled => "Entradas de la fuente incluida",
        TextKey::ChannelPackageHost => "Servidor de la fuente HTTPS",
        TextKey::ChannelPackageScope => "Al confirmar, ErsatzRS asigna un número al canal, importa el logotipo y los elementos gráficos y descarga la fuente si usa HTTPS. Los proveedores activados suministran los programas. El canal se activa automáticamente al comprobar que la emisión está lista.",
        TextKey::ChannelPackageCreate => "Crear y programar el canal",
        TextKey::ChannelPackageCreated => "Canal guardado. Consulta «Comprobaciones de estado» para saber si la programación está lista.",
        TextKey::ChannelPackageManage => "Gestionar paquetes",
        TextKey::ChannelPackageNone => "No hay paquetes de canal vinculados.",
        TextKey::ChannelPackageManageHelp => "Actualiza aquí las fuentes HTTPS. Para reemplazar la programación, importa un nuevo archivo ZIP con el mismo ID de paquete.",
        TextKey::ChannelPackageManageFailed => "El paquete ha cambiado o la acción ha fallado. Comprueba el estado antes de volver a intentarlo.",
        TextKey::ChannelPackageRefresh => "Actualizar fuente ahora",
        TextKey::ChannelPackageRefreshQueued => "Actualización de la fuente en cola.",
        TextKey::ChannelPackageDailyStart => "Activar actualización diaria",
        TextKey::ChannelPackageDailyStop => "Detener actualización diaria",
        TextKey::ChannelPackageDailyEnabled => "Actualización diaria activada.",
        TextKey::ChannelPackageDailyDisabled => "Actualización diaria desactivada.",
        TextKey::ChannelPackageDetach => "Desvincular paquete",
        TextKey::ChannelPackageDetachScope => "Al desvincular el paquete se detienen las actualizaciones. El canal, la programación actual y todos los contenidos seguirán disponibles.",
        TextKey::ChannelPackageDetached => "Paquete desvinculado. Se conservan el canal y los contenidos.",
        TextKey::ChannelPackageReplace => "Reemplazar programación",
        TextKey::ChannelPackageReplaceScope => "Solo se reemplazará la programación de este canal. Se conservarán el canal, el logotipo, los elementos gráficos y las preferencias. Al confirmar, autorizas la descarga de la fuente y las solicitudes a los proveedores. Si el reemplazo se completa, se desactivará la actualización diaria.",
        TextKey::ChannelPackageReplaced => "Reemplazo en cola. Consulta el progreso en «Comprobaciones de estado».",
        TextKey::ChannelPackageImported => "Paquete importado. La programación aún no ha comenzado.",
        TextKey::ChannelPackageReady => "Programación actualizada.",
        TextKey::ChannelPackageActiveBundle => "Programación actual",
        TextKey::ChannelPackageLastAttempt => "Último intento",
        TextKey::ChannelPackageRetained => "Se conserva la programación anterior.",
        TextKey::ChannelPackageRecovery => "Vuelve a intentar procesar los programas individuales cuando sea posible. Para corregir la fuente, actualízala por HTTPS o importa un archivo ZIP corregido.",
        TextKey::ChannelPackageRetried => "Nuevo intento en cola.",
        TextKey::ChannelPackageNoProvider => "No hay un proveedor para esta fuente. Activa un complemento compatible.",
        TextKey::ChannelPackageAmbiguous => "Varios complementos gestionan esta fuente. Deja activo un solo proveedor compatible.",
        TextKey::ChannelPackageUnsupported => "Comprueba que el complemento pueda reproducir esta fuente y tenga los permisos necesarios.",
        TextKey::ChannelPackageProviderFailed => "La solicitud al proveedor falló. Comprueba el acceso y vuelve a intentarlo.",
        TextKey::ChannelPackageNotSingle => "La fuente debe apuntar a un solo programa.",
        TextKey::ChannelPackageUnavailable => "El proveedor indica que este programa no se puede reproducir. Comprueba la fuente.",
        TextKey::ChannelPackageUnknown => "No se pudo verificar la disponibilidad. Comprueba el proveedor.",
        TextKey::ChannelPackageInterrupted => "El procesamiento se interrumpió. Comprueba el estado del servidor y vuelve a intentarlo.",
        TextKey::ChannelProgramming => "Programación del canal",
        TextKey::ChannelProgrammingPending => "La programación del canal está pendiente.",
        TextKey::ChannelProgrammingFeed => "Comprueba la fuente del paquete y el acceso a los proveedores.",
        TextKey::ChannelProgrammingUnresolved => "No se ha encontrado una fuente para algunos programas. Comprueba el acceso a los proveedores.",
        TextKey::ChannelProgrammingPublication => "Comprueba la publicación gestionada y el horario de emisión del canal.",
        TextKey::ChannelPackageCancelled => "Importación cancelada. No se ha creado ningún canal.",
        TextKey::ChannelPackageInvalid => "Comprueba channel.json, los archivos PNG y, si está incluido, feed.ndjson. Después selecciona el archivo ZIP corregido.",
        TextKey::ChannelPackageTooLarge => "Elige un archivo ZIP de hasta 16 MiB.",
        TextKey::ChannelPackageStale => "Esta vista previa ya no es válida. Vuelve a seleccionar el archivo ZIP.",
        TextKey::ChannelPackageConflict => "Este identificador de paquete ya está en uso. Comprueba los canales o elige otro paquete.",
        TextKey::ChannelPackageFailed => "No se ha podido importar el paquete. Comprueba el estado del servidor y vuelve a intentarlo.",
        TextKey::ChannelPackageHealth => "Paquetes de canal",
        TextKey::ChannelPackageArtworkMissing => "Falta un logotipo o un elemento gráfico de un paquete de canal. Comprueba las imágenes y los elementos gráficos vinculados al canal.",
        TextKey::ChannelPackageArtworkMissingBrief => "Falta una imagen del paquete de canal",
        TextKey::Any => "Cualquiera",
        TextKey::BlockPlayoutTroubleshooting => "Diagnóstico del playout por bloques",
        TextKey::BlockPlayoutHistory => "Historial del playout por bloques",
        TextKey::Categories => "Categorías",
        TextKey::CategoriesHelp => "Lista de categorías separadas por comas",
        TextKey::Channel => "Canal",
        TextKey::ChannelCouldNotBeSaved => {
            "No se ha podido guardar el canal. Comprueba los valores del formulario e inténtalo de nuevo."
        }
        TextKey::ChannelDisabled => "Canal desactivado",
        TextKey::ChannelHiddenFromEpg => "Canal oculto en la EPG",
        TextKey::ChannelLogo => "Logotipo del canal",
        TextKey::ChannelLogoPreview => "Vista previa del logotipo del canal",
        TextKey::ChannelLogoUploadFailed => {
            "No se ha podido cargar el logotipo del canal. Comprueba el archivo e inténtalo de nuevo."
        }
        TextKey::Check => "Comprobar",
        TextKey::Continuous => "Continuo",
        TextKey::DateAndTime => "Fecha y hora",
        TextKey::DefaultOption => "Predeterminado",
        TextKey::DefaultSchedule => "Programación predeterminada",
        TextKey::DeleteChannel => "Eliminar canal",
        TextKey::DownloadMediaSample => "Descargar muestra multimedia",
        TextKey::DownloadResults => "Descargar resultados",
        TextKey::DisableWatermarks => "Desactivar marcas de agua",
        TextKey::EditChannel => "Editar canal",
        TextKey::EditChannelNumbers => "Editar números de canal",
        TextKey::EditNumbers => "Editar números",
        TextKey::ExternalLogoUrl => "URL externa del logotipo",
        TextKey::Fail => "Fallo",
        TextKey::FallbackFiller => "Relleno alternativo",
        TextKey::FfmpegProfile => "Perfil de FFmpeg",
        TextKey::FirstPage => "Primera página",
        TextKey::FirstRunPlaybackOrder => "Orden de reproducción del primer pase",
        TextKey::Forced => "Forzado",
        TextKey::GenerateSubtitles => "Generar subtítulos",
        TextKey::Generated => "Generado",
        TextKey::Details => "Detalles",
        TextKey::Full => "Completo",
        TextKey::Group => "Grupo",
        TextKey::FfmpegRuntime => "Entorno de ejecución de FFmpeg",
        TextKey::FfmpegRuntimeDownloaded => "Entorno de ejecución de FFmpeg descargado",
        TextKey::FfmpegRuntimeLatestRelease => "Última versión",
        TextKey::FfmpegRuntimeRelease => "Versión instalada",
        TextKey::FfmpegRuntimeSource => "Origen",
        TextKey::FfmpegRuntimeSourceDownloaded => "Descargado",
        TextKey::FfmpegRuntimeSourceManaged => "Gestionado",
        TextKey::FfmpegRuntimeSourceOverride => "Sustituir",
        TextKey::FfmpegRuntimeSourcePath => "PATH",
        TextKey::FfmpegRuntimeSourceUnknown => "Desconocido",
        TextKey::FfmpegRuntimeUpdateAvailable => "Actualización disponible",
        TextKey::FfmpegRuntimeUpdateCheckFailed => "La comprobación de actualizaciones ha fallado",
        TextKey::FfmpegRuntimeUpdateFailed => {
            "La actualización del entorno de ejecución de FFmpeg ha fallado"
        }
        TextKey::FfmpegRuntimeUpToDate => "Actualizado",
        TextKey::FfmpegRuntimeUpdated => "Entorno de ejecución de FFmpeg actualizado",
        TextKey::FfmpegRuntimeVersion => "Versión",
        TextKey::HealthNoPersistedRun => {
            "No hay comprobaciones de estado aplicables en este momento."
        }
        TextKey::MainNavigation => "Navegación principal",
        TextKey::SkipToMainContent => "Saltar al contenido principal",
        TextKey::HealthAutoRefresh => "Actualizar automáticamente tras un escaneo de medios",
        TextKey::HealthCheckResults => "Resultados de las comprobaciones",
        TextKey::HealthPersistedRunHelp => {
            "Los resultados se guardan durante cinco minutos. Actualiza para comprobar de nuevo ahora. Esta página también se actualiza cuando los análisis multimedia cambian el estado de los elementos."
        }
        TextKey::HistoryDetails => "Detalles del historial",
        TextKey::HlsDirect => "HLS directo",
        TextKey::HlsSegmenter => "Segmentador HLS",
        TextKey::Hours => "horas",
        TextKey::IdleBehavior => "Comportamiento en inactividad",
        TextKey::IdleBehaviorHelp => {
            "Controla cómo se comporta el proceso de transcodificación después de que se desconecten todos los clientes"
        }
        TextKey::Info => "Información",
        TextKey::Import => "Importar",
        TextKey::IsEnabled => "Está activado",
        TextKey::Json => "JSON",
        TextKey::KeepRunning => "Mantener en ejecución",
        TextKey::Key => "Clave",
        TextKey::LastMidFillerHelp => "segundos desde el último relleno intermedio",
        TextKey::LastPage => "Última página",
        TextKey::Level => "Nivel",
        TextKey::LoadingMediaInfo => "Cargando información multimedia...",
        TextKey::Logs => "Registros",
        TextKey::PlaybackSpeed => "Velocidad",
        TextKey::Logo => "Logotipo",
        TextKey::MediaItem => "Elemento multimedia",
        TextKey::Message => "Mensaje",
        TextKey::MissingMediaItemQueryParameter => "Falta el parámetro de consulta mediaItem",
        TextKey::Mirror => "Espejo",
        TextKey::MirrorOptionsHelp => {
            "Solo está disponible cuando el origen del playout está establecido en Espejo."
        }
        TextKey::MirrorSourceChannel => "Canal de origen del espejo",
        TextKey::MusicVideoCreditsMode => "Modo de créditos de vídeos musicales",
        TextKey::MusicVideoCreditsTemplate => "Plantilla de créditos de vídeos musicales",
        TextKey::NoMatchingRecordsFound => "No se han encontrado registros coincidentes",
        TextKey::NoFfmpegProfiles => "No se han encontrado perfiles de FFmpeg. Crea uno primero.",
        TextKey::NoBlockPlayoutSelected => {
            "Selecciona un playout por bloques para inspeccionar sus bloques."
        }
        TextKey::NoBlocks => "No se han encontrado bloques.",
        TextKey::NoHistory => "No se ha encontrado historial.",
        TextKey::NoMessages => "No hay mensajes.",
        TextKey::NvidiaCapabilitiesNotCollected => {
            "Aún no se han recopilado las capacidades de NVIDIA."
        }
        TextKey::Number => "Número",
        TextKey::OnDemand => "Bajo demanda",
        TextKey::MatchedPointsHelp => {
            "número de puntos intermedios que ya han cumplido la expresión"
        }
        TextKey::Pass => "Correcto",
        TextKey::ParityDebt => "Deuda de paridad",
        TextKey::PlaybackTroubleshooting => "Diagnóstico de reproducción",
        TextKey::Play => "Reproducir",
        TextKey::PlayoutTimeline => "Cronología del playout",
        TextKey::PlayoutMode => "Modo del playout",
        TextKey::PlayoutModeHelp => "Controla el avance del playout del canal",
        TextKey::PlayoutOffset => "Desplazamiento del playout",
        TextKey::PlayoutSource => "Origen del playout",
        TextKey::PlayoutSourceHelp => {
            "Controla el origen del contenido del canal. No puede cambiarse si el canal ya tiene un playout."
        }
        TextKey::Preview => "Vista previa",
        TextKey::PreviewBlockPlayout => "Vista previa del playout por bloques",
        TextKey::PreviewChannel => "Previsualizar canal",
        TextKey::ChannelPreview => "Vista previa del canal",
        TextKey::ReloadStream => "Recargar emisión",
        TextKey::StopPreview => "Detener vista previa",
        TextKey::OpenFullPlayer => "Abrir reproductor completo",
        TextKey::BackToChannels => "Volver a los canales",
        TextKey::NowPlaying => "En reproducción",
        TextKey::UpNext => "A continuación",
        TextKey::ProgrammeGuide => "Guía de programación",
        TextKey::EpgPreview => "Vista previa de la EPG",
        TextKey::EpgPreviewDescription => {
            "Consulta la guía publicada con dos horas de historial y las 24 horas siguientes."
        }
        TextKey::EpgBlockNames => "Nombres de bloques",
        TextKey::EpgZoom => "Ampliación",
        TextKey::EpgZoomIn => "Acercar",
        TextKey::EpgZoomOut => "Alejar",
        TextKey::EpgHourUnit => "h",
        TextKey::EpgNow => "Ahora",
        TextKey::NoEpgChannels => "No hay canales activados visibles en la EPG.",
        TextKey::ScheduleGap => "Hueco de programación",
        TextKey::Filler => "Relleno",
        TextKey::NoProgramming => "No hay programación prevista en este intervalo.",
        TextKey::ChannelDisabledPreview => "Este canal está desactivado.",
        TextKey::ChannelNotAiring => "Este canal no está emitiendo en este momento.",
        TextKey::ChannelNoPlayout => "Este canal no tiene ningún playout.",
        TextKey::PreviewIdle => "La vista previa se inicia automáticamente sin sonido.",
        TextKey::PreviewConnecting => "Conectando con la emisión en directo…",
        TextKey::PreviewErrorSlate => "Pantalla de error: no se pudo reproducir el programa.",
        TextKey::PreviewOutputUnknown => "El estado de salida del servidor no está disponible.",
        TextKey::PreviewLive => "La reproducción en directo está activa.",
        TextKey::PreviewPaused => "Vista previa en pausa.",
        TextKey::PreviewRecovering => "Recuperando la reproducción…",
        TextKey::PreviewStopped => "Vista previa detenida.",
        TextKey::PreviewUnsupported => "Este navegador no puede reproducir vídeo HLS.",
        TextKey::PreviewAuthorizationFailed => "Ha fallado la autorización de la vista previa.",
        TextKey::PreviewQueued => "Vista previa en cola",
        TextKey::PreviewRunning => "Procesando la vista previa",
        TextKey::PreviewCompleted => "Procesamiento completado",
        TextKey::PreviewCancelling => "Deteniendo la vista previa; limpieza en curso",
        TextKey::PreviewProgrammeSeek => "Segundos desde el inicio del programa",
        TextKey::PreviewProgrammeSeekHelp => "Deja vacío para empezar en la hora UTC elegida. La búsqueda permanece dentro del programa seleccionado.",
        TextKey::PreviewStartHelp => "El momento de la programación del canal que desea previsualizar. La fecha y la hora en UTC son obligatorias.",
        TextKey::PreviewStartRequired => "La fecha y la hora son obligatorias.",
        TextKey::PreviewStartInvalid => "Seleccione una fecha y una hora válidas en UTC.",
        TextKey::PreviewTimestamp => "Fecha y hora de la vista previa (UTC):",
        TextKey::PreviewAlreadyRunning => "Ya hay una vista previa de diagnóstico en curso. Espera a que termine antes de iniciar otra.",
        TextKey::PreviewCleanupUnconfirmed => "No se pudo confirmar la limpieza de la vista previa. Reinicia el servidor antes de intentarlo de nuevo.",
        TextKey::PreviewConfigurationInvalid => "El modo de emisión del canal no es válido. Guarda un modo compatible en el editor del canal y vuelve a intentarlo.",
        TextKey::PreviewStartupFailed => "La vista previa no pudo iniciarse. Consulta el error de inicio en el registro del servidor y comprueba el contenido y el perfil FFmpeg.",
        TextKey::PreviewUnavailable => "La emisión en directo no está disponible.",
        TextKey::PreviewCapacityReached => "Todas las ranuras de transcodificación están ocupadas.",
        TextKey::PreviewNetworkError => "La vista previa ha perdido la conexión de red.",
        TextKey::PreviewMediaError => {
            "El navegador no ha podido decodificar la salida configurada de este canal."
        }
        TextKey::PreviewDerivativeNote => {
            "La vista previa de administración usa una versión H.264/AAC compatible con el navegador; la salida configurada del canal no cambia."
        }
        TextKey::JavascriptRequiredPlayback => {
            "JavaScript es necesario para la reproducción interactiva."
        }
        TextKey::ConfirmStopTranscodeSession => {
            "¿Detener la sesión de transcodificación compartida de este canal?"
        }
        TextKey::PreviewPlaylistPlayout => "Vista previa del playout de la lista de reproducción",
        TextKey::PreferredAudioTitle => "Título de audio preferido",
        TextKey::PreferredSubtitleLanguage => "Idioma de subtítulos preferido",
        TextKey::QsvCapabilitiesNotCollected => "Aún no se han recopilado las capacidades de QSV.",
        TextKey::RemoveStoredLogo => "Quitar logotipo guardado",
        TextKey::SaveChannel => "Guardar canal",
        TextKey::SaveChannels => "Guardar canales",
        TextKey::Second => "segundo",
        TextKey::Seconds => "segundos",
        TextKey::SelectProfile => "- Selecciona un perfil -",
        TextKey::SequentialSchedule => "Programación secuencial",
        TextKey::SequentialScheduleValidation => "Validación de la programación secuencial",
        TextKey::SeekSeconds => "Segundos de desplazamiento",
        TextKey::Schema => "Esquema",
        TextKey::ShowDisabled => "Mostrar desactivados",
        TextKey::TeletextEnabled => "Teletexto activado",
        TextKey::XmltvBlockNames => "Mostrar nombres de bloques en lugar de clips individuales en XMLTV",
        TextKey::ShowInEpg => "Mostrar en la EPG",
        TextKey::SlugSeconds => "Segundos de separación",
        TextKey::SlugSecondsHelp => {
            "Segundos de vídeo negro y audio en silencio que se insertarán entre cada elemento del playout"
        }
        TextKey::Song => "Canción",
        TextKey::SongVideoMode => "Modo de vídeo de canciones",
        TextKey::SortById => "Ordenar por identificador",
        TextKey::SortByLevel => "Ordenar por nivel",
        TextKey::SortByName => "Ordenar por nombre",
        TextKey::SortByTimestamp => "Ordenar por marca de tiempo",
        TextKey::StopOnDisconnect => "Detener al desconectar",
        TextKey::StopScheduling => "Detener programación",
        TextKey::StopSchedulingBlockItems => "Dejar de programar elementos de bloque",
        TextKey::StopTranscodeSession => "Detener sesión de transcodificación",
        TextKey::StartFromBeginning => "Empezar desde el principio",
        TextKey::StreamSelector => "Selector de pistas",
        TextKey::StreamSelectorMode => "Modo del selector de pistas",
        TextKey::InvalidNextEngineTextSubtitleMode => "Modo de subtítulos de texto del motor Next no válido",
        TextKey::SourceTeletextDelivery => "Subtítulos de teletexto de la fuente",
        TextKey::SourceTeletextDeliveryHelp => "Elige cómo se entregan los subtítulos de teletexto seleccionados en la fuente. Las pistas DVB requieren actualmente una salida MPEG-TS nativa o Hybrid. Esto no cambia la selección de subtítulos ni las páginas de teletexto creadas.",
        TextKey::SourceTeletextDeliveryBurn => "Incrustar en el vídeo",
        TextKey::SourceTeletextDeliveryDvb => "Pista de subtítulos DVB",
        TextKey::InvalidSourceTeletextDelivery => "Entrega de subtítulos de teletexto de la fuente no válida",
        TextKey::SourceTeletextDeliveryUnsupported => "Los subtítulos DVB del teletexto requieren una salida MPEG-TS nativa o Hybrid",
        TextKey::TeletextCarriageReady => "Los requisitos para entregar subtítulos DVB están disponibles. Aún hay que validar la preparación por fuente y la visualización en el cliente.",
        TextKey::TeletextCarriageMissing => "La entrega de subtítulos DVB está configurada, pero falta la compatibilidad requerida con FFmpeg. Selecciona un entorno compatible; la reproducción normal sigue disponible.",
        TextKey::TeletextCarriageInvalid => "Un canal tiene ajustes no válidos para la entrega del teletexto de la fuente. Revisa su opción de entrega de subtítulos; la reproducción normal sigue disponible.",
        TextKey::TeletextCarriageOutput => "Un canal usa subtítulos DVB con un motor o una salida no compatibles. Selecciona MPEG-TS nativo o cambia la entrega de subtítulos; la reproducción normal sigue disponible.",
        TextKey::NextEngineTextSubtitleModeHelp => "Los subtítulos de texto convertidos solo están disponibles mediante HLS. Selecciona Incrustar para tener subtítulos en MPEG-TS.",
        TextKey::NextEngineTextSubtitleMode => "Modo de subtítulos de texto del motor Next",
        TextKey::SubtitleBurn => "Incrustar",
        TextKey::SubtitleConvertIfPossible => "Convertir si es posible",
        TextKey::PreviewCaptions => "Subtítulos",
        TextKey::StreamingEngine => "Motor de emisión",
        TextKey::InvalidStreamingEngine => "Motor de emisión no válido",
        TextKey::StreamingMode => "Modo de emisión",
        TextKey::Styles => "Estilos",
        TextKey::Subtitle => "Subtítulo",
        TextKey::SubtitleMode => "Modo de subtítulos",
        TextKey::UseChannelSetting => "Usar la configuración del canal",
        TextKey::ScheduleSubtitleModeHelp => "Si no eliges otro modo, se aplica el de la colección o el canal. (Ninguno) desactiva los subtítulos automáticos. Las pistas fijadas tienen prioridad.",
        TextKey::SubtitleModeHelp => {
            "«Forzado» solo muestra las pistas de narrativa forzada. Para mostrar siempre los subtítulos en tu idioma preferido, elige «Cualquiera»."
        }
        TextKey::Timestamp => "Marca de tiempo",
        TextKey::Timeline => "Cronología",
        TextKey::Target => "Objetivo",
        TextKey::Tags => "Etiquetas",
        TextKey::Tools => "Herramientas",
        TextKey::TranscodeMode => "Modo de transcodificación",
        TextKey::TranscodeModeHelp => "Controla cuándo está activo el proceso de transcodificación",
        TextKey::TroubleshootPlayback => "Diagnosticar reproducción",
        TextKey::TroubleshootChannel => "Diagnosticar canal",
        TextKey::TroubleshootingReports => "Informes de diagnóstico",
        TextKey::MpegTsTroubleshooting => "Diagnóstico de MPEG-TS",
        TextKey::InternalMpegTs => "MPEG-TS interno",
        TextKey::PublicMpegTs => "MPEG-TS público",
        TextKey::RetainRawSample => "Conservar muestra sin procesar",
        TextKey::TsdDuckVersion => "Versión de TSDuck",
        TextKey::Report => "Informe",
        TextKey::RunId => "Id. de ejecución",
        TextKey::Status => "Estado",
        TextKey::Summary => "Resumen",
        TextKey::SampleBytes => "Bytes de muestra",
        TextKey::RawSampleArchived => "Muestra sin procesar archivada",
        TextKey::ArchivePath => "Ruta del archivo",
        TextKey::SampleUrl => "URL de muestra",
        TextKey::StabilityMeter => "Medidor de estabilidad",
        TextKey::Stable => "Estable",
        TextKey::Packets => "paquetes",
        TextKey::Services => "Servicios",
        TextKey::Pids => "PIDs",
        TextKey::ContinuityFindings => "Hallazgos de continuidad",
        TextKey::PcrFindings => "Hallazgos de PCR",
        TextKey::Bitrate => "Tasa de bits",
        TextKey::AnalysisJson => "JSON de análisis",
        TextKey::StandardOutput => "Salida estándar",
        TextKey::StandardError => "Error estándar",
        TextKey::NotAvailable => "No disponible",
        TextKey::NotApplicable => "No aplicable",
        TextKey::Completed => "Completado",
        TextKey::Failed => "Fallido",
        TextKey::TroubleshootingPlaybackStartDebt => {
            "La vista previa de reproducción de elementos multimedia y canales ahora escribe informes de FFmpeg, registros, media_info.json, troubleshooting_info.json, el YAML del selector de pistas elegido y archivos de capacidades; además, ejecuta las reglas del selector de pistas y redirige a /iptv/session/.troubleshooting/live.m3u8."
        }
        TextKey::UnableToLoadMediaInfo => "No se ha podido cargar la información multimedia",
        TextKey::UnableToLoadPlaybackTroubleshooting => {
            "No se ha podido cargar el contexto de diagnóstico de reproducción"
        }
        TextKey::UploadLogo => "Cargar logotipo",
        TextKey::UploadLogoHelp => {
            "Elige una imagen local para sustituir el logotipo guardado del canal al guardar"
        }
        TextKey::Warning => "Advertencia",
        TextKey::Watermark => "Marca de agua",
        TextKey::WatermarkIds => "Id. de marcas de agua",
        TextKey::Window => "Ventana",
        TextKey::WithProgress => "Con progreso",
        TextKey::Writers => "Guionistas",
        TextKey::Validate => "Validar",
        TextKey::Yaml => "YAML",
        TextKey::YamlFile => "Archivo YAML",
        TextKey::Messages => "Mensajes",
        TextKey::CollectionName => "Nombre de la colección",
        TextKey::MediaItemType => "Tipo de elemento multimedia",
        TextKey::MediaItemTitle => "Título del elemento multimedia",
        TextKey::ActualSize => "Tamaño real",
        TextKey::AddWatermark => "Añadir marca de agua",
        TextKey::AspectRatioGuides => "Guías de relación de aspecto",
        TextKey::BottomLeft => "Abajo a la izquierda",
        TextKey::BottomMiddle => "Abajo en el centro",
        TextKey::BottomRight => "Abajo a la derecha",
        TextKey::CopyWatermark => "Copiar marca de agua",
        TextKey::CopyOf => "Copia de",
        TextKey::CurrentImage => "Imagen actual",
        TextKey::Custom => "Personalizado",
        TextKey::ChannelLogoPreviewUnavailable => {
            "Las vistas previas del logotipo requieren un contexto de canal. Elige aquí una imagen personalizada para previsualizarla."
        }
        TextKey::DeleteWatermark => "Eliminar marca de agua",
        TextKey::DurationSeconds => "Duración (segundos)",
        TextKey::EditWatermark => "Editar marca de agua",
        TextKey::EnableWatermarkToPreview => "Activa la marca de agua para ver su posición.",
        TextKey::Frequency => "Frecuencia",
        TextKey::GeneratingPreview => "Generando vista previa...",
        TextKey::HorizontalMarginPercent => "Margen horizontal (%)",
        TextKey::GuideFourThree => "Marco seguro 4:3",
        TextKey::Identity => "Identidad",
        TextKey::Image => "Imagen",
        TextKey::ImageSource => "Origen de la imagen",
        TextKey::Intermittent => "Intermitente",
        TextKey::IntermittentTiming => "Temporización intermitente",
        TextKey::LeftMiddle => "Centro izquierda",
        TextKey::Location => "Ubicación",
        TextKey::MiddleCenter => "Centro",
        TextKey::Mode => "Modo",
        TextKey::Minutes => "minutos",
        TextKey::Moods => "Estados de ánimo",
        TextKey::NewName => "Nuevo nombre",
        TextKey::NativeAssetDimensions => "Tamaño nativo y renderizado",
        TextKey::NextWatermark => "Marca de agua siguiente",
        TextKey::Opacity => "Opacidad",
        TextKey::OpacityExpression => "Expresión de opacidad",
        TextKey::OpacityOneToHundred => "Opacidad (1-100)",
        TextKey::Permanent => "Permanente",
        TextKey::PerPass => "por pasada",
        TextKey::PlaceWithinSourceContent => "Ubicación en el contenido de origen",
        TextKey::Placement => "Posición",
        TextKey::PlacementPreview => "Vista previa de la posición",
        TextKey::PreviewFailed => "La vista previa ha fallado",
        TextKey::PreviewReferenceFullHd => "Marco de referencia Full HD · 1920×1080",
        TextKey::PreviousWatermark => "Marca de agua anterior",
        TextKey::RightMiddle => "Centro derecha",
        TextKey::SaveWatermark => "Guardar marca de agua",
        TextKey::Scaled => "Escalado",
        TextKey::SelectCustomImageToPreview => {
            "Selecciona o carga una imagen personalizada para previsualizarla."
        }
        TextKey::Size => "Tamaño",
        TextKey::TopLeft => "Arriba a la izquierda",
        TextKey::TopMiddle => "Arriba en el centro",
        TextKey::TopRight => "Arriba a la derecha",
        TextKey::UploadFailed => "La carga ha fallado.",
        TextKey::UploadImage => "Cargar imagen",
        TextKey::UnsavedChanges => "Cambios sin guardar",
        TextKey::UnsavedWatermarkChangesMessage => {
            "¿Descartar los cambios de la marca de agua y abrir la marca seleccionada?"
        }
        TextKey::VerticalMarginPercent => "Margen vertical (%)",
        TextKey::WatermarkCopied => "Marca de agua copiada.",
        TextKey::WatermarkNotFound => "No se ha encontrado la marca de agua.",
        TextKey::WatermarkPlacementPreview => "vista previa de la posición de la marca de agua",
        TextKey::WatermarkPreview => "vista previa de la marca de agua",
        TextKey::WatermarkNavigation => "Navegación de marcas de agua",
        TextKey::WidthPercent => "Anchura (%)",
        TextKey::ZIndex => "Índice Z",
        TextKey::DiscardChanges => "Descartar cambios",
        TextKey::XmltvBlockBehavior => "Comportamiento de bloques XMLTV",
        TextKey::XmltvTimeZone => "Zona horaria de XMLTV",
        TextKey::Xmltv => "XMLTV",
        TextKey::Badge => "Insignia",
        TextKey::Buttons => "Botones",
        TextKey::CheckValue => "Comprobar",
        TextKey::ChannelName => "Nombre del canal",
        TextKey::ChannelNumber => "Número de canal",
        TextKey::ComponentGallery => "Galería de componentes de ErsatzRS",
        TextKey::DangerButton => "Peligro",
        TextKey::DeleteDialog => "Diálogo de eliminación",
        TextKey::Decrement => "Reducir",
        TextKey::Dialogs => "Diálogos",
        TextKey::DisabledButton => "Desactivado",
        TextKey::EnterName => "Introduce el nombre",
        TextKey::ErrorOccurred => "Se ha producido un error.",
        TextKey::ErrorToast => "Notificación de error",
        TextKey::ExampleModal => "Diálogo de ejemplo",
        TextKey::ExampleModalBody => "Este es el contenido de un diálogo de ejemplo.",
        TextKey::FormInputs => "Campos de formulario",
        TextKey::Icons => "Iconos",
        TextKey::IncrementBadge => "Aumentar insignia",
        TextKey::InfoToast => "Notificación informativa",
        TextKey::JustFyi => "Para tu información.",
        TextKey::LinkButton => "Botón de enlace",
        TextKey::ModalCancelled => "Cancelado.",
        TextKey::ModalConfirmed => "Confirmado.",
        TextKey::NumValue => "N.º",
        TextKey::OpenModal => "Abrir diálogo",
        TextKey::OperationSucceeded => "La operación se ha completado correctamente.",
        TextKey::PagedTableDemo => "PagedTable (5 filas por página, 7 en total)",
        TextKey::PrimaryButton => "Principal",
        TextKey::SecondaryButton => "Secundario",
        TextKey::SelectValue => "Seleccionar",
        TextKey::SomethingMightBeWrong => "Puede que algo no funcione correctamente.",
        TextKey::SuccessToast => "Notificación de éxito",
        TextKey::TextButton => "Texto",
        TextKey::TextValue => "Texto",
        TextKey::Toasts => "Notificaciones",
        TextKey::WarningToast => "Notificación de advertencia",
        TextKey::YamlScript => "Script YAML",
        TextKey::Yes => "Sí",
    }
}

fn schedule_error_message(error: &str) -> String {
    match error.trim() {
        "Schedule name is required!" => "El nombre de la programación es obligatorio.".to_owned(),
        "New Schedule Name is required." => "El nuevo nombre de la programación es obligatorio.".to_owned(),
        "Schedule name must be 50 characters or less." => {
            "El nombre de la programación no puede superar los 50 caracteres.".to_owned()
        }
        "Schedule name must be unique" => "El nombre de la programación debe ser único".to_owned(),
        "Schedule does not exist" => "La programación no existe".to_owned(),
        "[ProgramScheduleId] does not exist." => "[ProgramScheduleId] no existe.".to_owned(),
        "A collection must use the same playback order in every schedule item." => {
            "Una colección debe usar el mismo orden de reproducción en todos los elementos de la programación.".to_owned()
        }
        "Shuffle In Order cannot be used with Fill With Group Mode." => {
            "Mezclar en orden no puede usarse con el modo Completar con grupo.".to_owned()
        }
        "Fixed schedule items require a start time." => {
            "Los elementos fijos de la programación requieren una hora de inicio.".to_owned()
        }
        "Multi Collection items can only use Shuffle or Shuffle In Order." => {
            "Los elementos de una multicolección solo pueden usar Mezclar o Mezclar en orden.".to_owned()
        }
        "Playlist Item Size can only be used with Playlist schedule items." => {
            "El tamaño de elemento de lista solo puede usarse con elementos de programación de tipo lista de reproducción.".to_owned()
        }
        "Multiple playout mode with Count requires a count expression." => {
            "El modo de reproducción múltiple con recuento requiere una expresión de recuento.".to_owned()
        }
        "Duration playout mode requires a duration between 1 minute and 24 hours." => {
            "El modo de reproducción por duración requiere una duración de entre 1 minuto y 24 horas.".to_owned()
        }
        "Duration playout mode requires discard-to-fill attempts." => {
            "El modo de reproducción por duración requiere intentos de descarte para completar.".to_owned()
        }
        "Tail Mode Filler requires a tail filler preset." => {
            "El modo de cola Relleno requiere un preajuste de relleno de cola.".to_owned()
        }
        "Tail filler can only be set when Tail Mode is Filler." => {
            "El relleno de cola solo puede configurarse cuando el modo de cola es Relleno.".to_owned()
        }
        "Collection is required." => "La colección es obligatoria.".to_owned(),
        "Media item is required." => "El elemento multimedia es obligatorio.".to_owned(),
        "Multi Collection is required." => "La multicolección es obligatoria.".to_owned(),
        "Smart Collection is required." => "La colección inteligente es obligatoria.".to_owned(),
        "Playlist is required." => "La lista de reproducción es obligatoria.".to_owned(),
        "Rerun Collection is required." => "La colección de reposiciones es obligatoria.".to_owned(),
        "Search Query is required." => "La consulta de búsqueda es obligatoria.".to_owned(),
        "Only one pre-, mid-, or post-roll filler can pad to the nearest minute." => {
            "Solo un relleno previo, intermedio o posterior puede completar hasta el minuto más cercano.".to_owned()
        }
        "Padding filler requires a fallback filler." => {
            "El relleno de ajuste requiere un relleno alternativo.".to_owned()
        }
        _ => error.to_owned(),
    }
}

fn scheduling_content_error_message(error: &str) -> String {
    let trimmed = error.trim();
    if trimmed.starts_with("Block group name \"") && trimmed.ends_with("\" is invalid") {
        return "El nombre del grupo de bloques debe tener 50 caracteres o menos.".to_owned();
    }
    if trimmed.starts_with("Block name \"") && trimmed.ends_with("\" is invalid") {
        return "El nombre del bloque debe tener 50 caracteres o menos.".to_owned();
    }
    if trimmed.starts_with("Template name \"") && trimmed.ends_with("\" is invalid") {
        return "El nombre de la plantilla debe tener 50 caracteres o menos.".to_owned();
    }
    if trimmed.starts_with("A template named \"")
        && trimmed.ends_with("\" already exists in that template group")
    {
        return "Ya existe una plantilla con ese nombre en ese grupo de plantillas.".to_owned();
    }
    if trimmed.starts_with("Block from ") && trimmed.contains(" intersects block from ") {
        return "El bloque se solapa con otro bloque.".to_owned();
    }
    if trimmed.starts_with("TemplateGroup ") && trimmed.ends_with(" does not exist.") {
        return "El grupo de plantillas no existe.".to_owned();
    }
    if trimmed.starts_with("Template ") && trimmed.ends_with(" does not exist.") {
        return "La plantilla no existe.".to_owned();
    }
    if trimmed.starts_with("DecoGroup ") && trimmed.ends_with(" does not exist.") {
        return "El grupo de decoraciones no existe.".to_owned();
    }
    if trimmed.starts_with("Deco ") && trimmed.ends_with(" does not exist.") {
        return "La decoración no existe.".to_owned();
    }
    if trimmed.starts_with("DecoTemplateGroup ") && trimmed.ends_with(" does not exist.") {
        return "El grupo de plantillas de decoración no existe.".to_owned();
    }
    if trimmed.starts_with("DecoTemplate ") && trimmed.ends_with(" does not exist.") {
        return "La plantilla de decoración no existe.".to_owned();
    }
    if trimmed.starts_with("Deco name \"") && trimmed.ends_with("\" is invalid") {
        return "El nombre de la decoración no puede superar los 50 caracteres.".to_owned();
    }
    if trimmed.starts_with("A deco named \"")
        && trimmed.ends_with("\" already exists in that deco group")
    {
        return "Ya existe una decoración con ese nombre en el grupo.".to_owned();
    }
    if trimmed.starts_with("Deco template name \"") && trimmed.ends_with("\" is invalid") {
        return "El nombre de la plantilla de decoración no puede superar los 50 caracteres."
            .to_owned();
    }
    if trimmed.starts_with("A deco template named \"")
        && trimmed.ends_with("\" already exists in that deco template group")
    {
        return "Ya existe una plantilla de decoración con ese nombre en ese grupo de plantillas de decoración."
            .to_owned();
    }
    if trimmed.starts_with("Watermark ") && trimmed.ends_with(" does not exist.") {
        return "La marca de agua no existe.".to_owned();
    }
    if trimmed.starts_with("Graphics element ") && trimmed.ends_with(" does not exist.") {
        return "El elemento gráfico no existe.".to_owned();
    }
    if trimmed.starts_with("Deco from ") && trimmed.contains(" intersects deco from ") {
        return "La decoración se solapa con otra.".to_owned();
    }

    match trimmed {
        "Block does not exist." => "El bloque no existe.".to_owned(),
        "Block group name is required" => {
            "El nombre del grupo de bloques es obligatorio".to_owned()
        }
        "Block group name must be unique" => {
            "El nombre del grupo de bloques debe ser único".to_owned()
        }
        "Block name is required" => "El nombre del bloque es obligatorio".to_owned(),
        "A block named with that value already exists in that block group" => {
            "Ya existe un bloque con ese nombre en el grupo de bloques".to_owned()
        }
        "Block duration must be between 5 minutes and 24 hours" => {
            "La duración del bloque debe estar entre 5 minutos y 24 horas".to_owned()
        }
        "[Collection] is required for collection type 'Collection'" => {
            "[Collection] es obligatorio para el tipo de colección 'Collection'".to_owned()
        }
        "[MediaItem] is required for collection type 'TelevisionShow'" => {
            "[MediaItem] es obligatorio para el tipo de colección 'TelevisionShow'".to_owned()
        }
        "[MediaItem] is required for collection type 'TelevisionSeason'" => {
            "[MediaItem] es obligatorio para el tipo de colección 'TelevisionSeason'".to_owned()
        }
        "[MultiCollection] is required for collection type 'MultiCollection'" => {
            "[MultiCollection] es obligatorio para el tipo de colección 'MultiCollection'"
                .to_owned()
        }
        "[SmartCollection] is required for collection type 'SmartCollection'" => {
            "[SmartCollection] es obligatorio para el tipo de colección 'SmartCollection'"
                .to_owned()
        }
        "[SearchQuery] is required for collection type 'SearchQuery'" => {
            "[SearchQuery] es obligatorio para el tipo de colección 'SearchQuery'".to_owned()
        }
        "[CollectionType] is invalid" => "[CollectionType] no es válido".to_owned(),
        "[BlockId] does not exist." => "[BlockId] no existe.".to_owned(),
        "Template does not exist." => "La plantilla no existe.".to_owned(),
        "Template group name is required" => {
            "El nombre del grupo de plantillas es obligatorio".to_owned()
        }
        "Template group name must be 50 characters or fewer" => {
            "El nombre del grupo de plantillas no puede superar los 50 caracteres".to_owned()
        }
        "Template group name must be unique" => {
            "El nombre del grupo de plantillas debe ser único".to_owned()
        }
        "Template group does not exist." => "El grupo de plantillas no existe.".to_owned(),
        "[TemplateId] does not exist." => "[TemplateId] no existe.".to_owned(),
        "Template name is required" => "El nombre de la plantilla es obligatorio".to_owned(),
        "Template items cannot cross midnight." => {
            "Los elementos de la plantilla no pueden cruzar la medianoche.".to_owned()
        }
        "Deco group name is required" => {
            "El nombre del grupo de decoraciones es obligatorio".to_owned()
        }
        "Deco group name must be 50 characters or fewer" => {
            "El nombre del grupo de decoraciones no puede superar los 50 caracteres".to_owned()
        }
        "Deco group name must be unique" => {
            "El nombre del grupo de decoraciones debe ser único".to_owned()
        }
        "Deco group does not exist." => "El grupo de decoraciones no existe.".to_owned(),
        "Deco name is required" => "El nombre de la decoración es obligatorio".to_owned(),
        "Deco does not exist" => "La decoración no existe.".to_owned(),
        "Default filler has unsupported collection type." => {
            "El relleno predeterminado tiene un tipo de colección no compatible.".to_owned()
        }
        "Dead air fallback has unsupported collection type." => {
            "El contenido alternativo para interrupciones tiene un tipo de colección no compatible."
                .to_owned()
        }
        "Break content has unsupported collection type." => {
            "El contenido de pausa tiene un tipo de colección no compatible.".to_owned()
        }
        "Default filler must have valid item" => {
            "El relleno predeterminado debe tener un elemento válido".to_owned()
        }
        "Dead air fallback must have valid item" => {
            "El contenido alternativo para interrupciones debe tener un elemento válido".to_owned()
        }
        "Break content collection must have valid item" => {
            "La colección de contenido de pausa debe tener un elemento válido".to_owned()
        }
        "Break content multi collection must have valid item" => {
            "La multicolección de contenido de pausa debe tener un elemento válido".to_owned()
        }
        "Break content smart collection must have valid item" => {
            "La colección inteligente de contenido de pausa debe tener un elemento válido"
                .to_owned()
        }
        "Break content media item must have valid item" => {
            "El contenido multimedia de pausa debe tener un elemento válido".to_owned()
        }
        "Break content playlist must have valid item" => {
            "La lista de reproducción de contenido de pausa debe tener un elemento válido"
                .to_owned()
        }
        "Default filler item does not exist." => {
            "El elemento de relleno predeterminado no existe.".to_owned()
        }
        "Dead air fallback item does not exist." => {
            "El elemento alternativo para interrupciones no existe.".to_owned()
        }
        "Break content collection item does not exist." => {
            "El elemento de colección del contenido de pausa no existe.".to_owned()
        }
        "Break content multi collection item does not exist." => {
            "El elemento de multicolección del contenido de pausa no existe.".to_owned()
        }
        "Break content smart collection item does not exist." => {
            "El elemento de colección inteligente del contenido de pausa no existe.".to_owned()
        }
        "Break content media item item does not exist." => {
            "El elemento multimedia del contenido de pausa no existe.".to_owned()
        }
        "Break content playlist item does not exist." => {
            "La lista de reproducción del contenido de pausa no existe.".to_owned()
        }
        "Deco may only contain one [Block Start] break content" => {
            "La decoración solo puede contener un contenido de pausa de Inicio de bloque."
                .to_owned()
        }
        "Deco may only contain one [Between Block Items] break content" => {
            "La decoración solo puede contener un contenido de pausa Entre elementos del bloque."
                .to_owned()
        }
        "Deco may only contain one [At Chapter Markers] break content" => {
            "La decoración solo puede contener un contenido de pausa En marcadores de capítulo."
                .to_owned()
        }
        "Deco may only contain one [Block Finish] break content" => {
            "La decoración solo puede contener un contenido de pausa de Final de bloque.".to_owned()
        }
        "Deco template group name is required" => {
            "El nombre del grupo de plantillas de decoración es obligatorio".to_owned()
        }
        "Deco template group name must be 50 characters or fewer" => {
            "El nombre del grupo de plantillas de decoración no puede superar los 50 caracteres"
                .to_owned()
        }
        "Deco template group name must be unique" => {
            "El nombre del grupo de plantillas de decoración debe ser único".to_owned()
        }
        "Deco template group does not exist." => {
            "El grupo de plantillas de decoración no existe.".to_owned()
        }
        "[DecoTemplateId] does not exist." => "La plantilla de decoración no existe.".to_owned(),
        "Deco template name is required" => {
            "El nombre de la plantilla de decoración es obligatorio".to_owned()
        }
        "[DecoId] does not exist." => "La decoración no existe.".to_owned(),
        "Deco template items cannot be empty." => {
            "Los elementos de la plantilla de decoración no pueden estar vacíos.".to_owned()
        }
        _ => error.to_owned(),
    }
}

fn watermark_error_message(error: &str) -> String {
    let trimmed = error.trim();
    if trimmed.starts_with("Watermark ") && trimmed.ends_with(" does not exist.") {
        return "No se ha encontrado la marca de agua.".to_owned();
    }

    match trimmed {
        "Name is required" => "El nombre es obligatorio".to_owned(),
        "Name must be 50 characters or fewer" => {
            "El nombre no puede superar los 50 caracteres".to_owned()
        }
        "Watermark image is required" | "Watermark image is required!" => {
            "La imagen de la marca de agua es obligatoria".to_owned()
        }
        "Width must be between 0 and 100%" => {
            "La anchura debe estar entre el 0 y el 100 %".to_owned()
        }
        "Horizontal margin must be between 0 and 50%" => {
            "El margen horizontal debe estar entre el 0 y el 50 %".to_owned()
        }
        "Vertical margin must be between 0 and 50%" => {
            "El margen vertical debe estar entre el 0 y el 50 %".to_owned()
        }
        "Duration must be positive and less than frequency window" => {
            "La duración debe ser positiva e inferior al intervalo de frecuencia".to_owned()
        }
        "Opacity must be between 1 and 100" => "La opacidad debe estar entre 1 y 100".to_owned(),
        "Watermark name must be unique" | "ChannelWatermark name must be unique" => {
            "El nombre de la marca de agua debe ser único".to_owned()
        }
        "Watermark not found" | "Source watermark not found" | "Watermark does not exist." => {
            "No se ha encontrado la marca de agua.".to_owned()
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
        _ => return format!("Desconocido ({value})"),
    }
    .to_owned()
}

fn ffmpeg_profile_video_format_label(format: i32) -> String {
    match format {
        0 => "Ninguno",
        1 => "H264",
        2 => "H265 (HEVC)",
        3 => "MPEG-2",
        4 => "AV1",
        99 => text(TextKey::Copy),
        _ => return format!("Desconocido ({format})"),
    }
    .to_owned()
}

fn ffmpeg_profile_audio_format_label(format: i32) -> String {
    match format {
        0 => "Ninguno",
        1 => "AAC",
        2 => "AC3",
        3 => "AAC (LATM)",
        99 => text(TextKey::Copy),
        _ => return format!("Desconocido ({format})"),
    }
    .to_owned()
}

fn settings_error_message(error: &str) -> String {
    let trimmed = error.trim();
    let trimmed = trimmed
        .strip_prefix("update Windows startup registration is unavailable: ")
        .unwrap_or(trimmed);

    if let Some((current, limit)) = xmltv_days_error_parts(trimmed) {
        return format!(
            "Los días de XMLTV que se generarán ({current}) no pueden superar los días de reproducción que se generarán ({limit})"
        );
    }
    if let Some(name) = trimmed.strip_suffix(" path does not exist") {
        return format!("La ruta de {name} no existe");
    }
    if let Some(name) = trimmed
        .strip_prefix("Unable to verify ")
        .and_then(|value| value.strip_suffix(" version"))
    {
        return format!("No se ha podido verificar la versión de {name}");
    }
    if let Some(value) = trimmed.strip_prefix("Invalid option: ") {
        return format!("Opción no válida: {value}");
    }
    if trimmed.starts_with("Resolution ") && trimmed.ends_with(" does not exist.") {
        return "La resolución no existe.".to_owned();
    }

    match trimmed {
        "Windows startup registration is not supported on this platform" => {
            "El registro de inicio de Windows no es compatible con esta plataforma".to_owned()
        }
        "ErsatzRS.exe was not found next to ersatzrs-web.exe" => {
            "No se ha encontrado ErsatzRS.exe junto a ersatzrs-web.exe".to_owned()
        }
        "Unable to update Windows startup registration" => {
            "No se ha podido actualizar el registro de inicio de Windows".to_owned()
        }
        "Tuner count must be greater than zero" => {
            "El número de sintonizadores debe ser mayor que cero".to_owned()
        }
        "Library refresh interval must be 0 (do not refresh) or greater than zero" => {
            "El intervalo de actualización de la biblioteca debe ser 0 (no actualizar) o mayor que cero".to_owned()
        }
        "Library refresh interval must be less than 1,000,000. Use 0 to disable automatic refresh" => {
            "El intervalo de actualización de la biblioteca debe ser inferior a 1 000 000. Usa 0 para desactivar la actualización automática".to_owned()
        }
        "Playout days to build must be greater than zero" => {
            "Los días de reproducción que se generarán deben ser mayores que cero".to_owned()
        }
        "Scripted schedule timeout seconds must be at least 10" => {
            "El tiempo de espera de la programación mediante script debe ser de al menos 10 segundos".to_owned()
        }
        "XMLTV days to build must be greater than zero" => {
            "Los días de XMLTV que se generarán deben ser mayores que cero".to_owned()
        }
        "Resolution width or height is invalid" => {
            "La anchura o la altura de la resolución no es válida".to_owned()
        }
        "Resolution width and height must be unique" => {
            "La combinación de anchura y altura de la resolución debe ser única".to_owned()
        }
        "HLS Segmenter idle timeout must be greater than or equal to 30" => {
            "El tiempo de espera por inactividad del segmentador HLS debe ser mayor o igual que 30".to_owned()
        }
        "Work-Ahead HLS Segmenter limit must be greater than or equal to 0" => {
            "El límite anticipado del segmentador HLS debe ser mayor o igual que 0".to_owned()
        }
        "Active HLS transcode limit must be greater than or equal to 1" => {
            "El límite de transcodificaciones HLS activas debe ser mayor o igual que 1".to_owned()
        }
        "HLS Segmenter initial segment count must be greater than or equal to 1" => {
            "El número inicial de segmentos del segmentador HLS debe ser mayor o igual que 1".to_owned()
        }
        _ => error.to_owned(),
    }
}

fn media_action_error_message(error: &str) -> String {
    match error.trim() {
        "Collection name is required" => "El nombre de la colección es obligatorio".to_owned(),
        "Collection name must be 50 characters or less" => {
            "El nombre de la colección no puede superar los 50 caracteres".to_owned()
        }
        "Collection name must be unique" => "El nombre de la colección debe ser único".to_owned(),
        "Media item does not exist" => "El elemento multimedia no existe".to_owned(),
        "Collection does not exist" | "Collection does not exist." => {
            "La colección no existe.".to_owned()
        }
        "Playlist does not exist" | "Playlist does not exist." => {
            "La lista de reproducción no existe.".to_owned()
        }
        "Unable to locate media item" => {
            "No se ha podido localizar el elemento multimedia".to_owned()
        }
        "Media action failed" => "La acción multimedia ha fallado".to_owned(),
        _ => error.to_owned(),
    }
}

fn filler_error_message(error: &str) -> String {
    let trimmed = error.trim();
    if trimmed.starts_with("FillerPreset ") && trimmed.ends_with(" does not exist.") {
        return "El preajuste de relleno no existe.".to_owned();
    }

    match trimmed {
        "Filler preset does not exist" => "El preajuste de relleno no existe.".to_owned(),
        "Filler preset name must be unique" => "El nombre del preajuste de relleno debe ser único".to_owned(),
        "Name must not be empty" => "El nombre no puede estar vacío".to_owned(),
        "Name must be 50 characters or fewer" => "El nombre no puede superar los 50 caracteres".to_owned(),
        "Filler kind must not be None" => "El tipo de relleno no puede ser Ninguno".to_owned(),
        "Filler mode must not be None" => "El modo de relleno no puede ser Ninguno".to_owned(),
        "Count must be greater than or equal to 0" => {
            "El recuento debe ser mayor o igual que 0".to_owned()
        }
        "Duration must not be empty" => "La duración no puede estar vacía".to_owned(),
        "Pad To Nearest Minute must not be empty" => {
            "Completar hasta el minuto más cercano no puede estar vacío".to_owned()
        }
        "Use Chapters As Media Items must not be enabled for fallback filler" => {
            "Usar capítulos como elementos multimedia no puede activarse para el relleno alternativo".to_owned()
        }
        "Collection must not be empty" => "La colección no puede estar vacía".to_owned(),
        "Multi Collection must not be empty" => "La multicolección no puede estar vacía".to_owned(),
        "Smart Collection must not be empty" => "La colección inteligente no puede estar vacía".to_owned(),
        "Media item must not be empty" => "El elemento multimedia no puede estar vacío".to_owned(),
        _ => error.to_owned(),
    }
}

fn media_browser_error_message(error: &str) -> String {
    let trimmed = error.trim();
    if trimmed.ends_with("Collection does not contain the selected item.") {
        return "La colección no contiene el elemento seleccionado.".to_owned();
    }
    if trimmed.contains("collection with id ") && trimmed.ends_with(" not found") {
        return "La colección no existe.".to_owned();
    }
    if trimmed == "Pinned stream selection is invalid or no longer available." {
        return "La selección de pistas fijada no es válida o ya no está disponible.".to_owned();
    }
    if trimmed == "Movie was not found." {
        return "No se ha encontrado la película.".to_owned();
    }
    if trimmed.starts_with("Collection ") && trimmed.ends_with(" is already present.") {
        return "La colección ya está presente.".to_owned();
    }
    if trimmed.starts_with("Collection ") && trimmed.ends_with(" does not exist.") {
        return "La colección no existe.".to_owned();
    }
    if trimmed.starts_with("Smart collection ") && trimmed.ends_with(" is already present.") {
        return "La colección inteligente ya está presente.".to_owned();
    }
    if trimmed.starts_with("Smart collection ") && trimmed.ends_with(" does not exist.") {
        return "La colección inteligente no existe.".to_owned();
    }
    if trimmed.starts_with("MultiCollection ") && trimmed.ends_with(" does not exist.") {
        return "La multicolección no existe.".to_owned();
    }
    if trimmed.starts_with("Rerun collection ") && trimmed.ends_with(" does not exist.") {
        return "La colección de reposiciones no existe.".to_owned();
    }
    if trimmed.starts_with("Referenced item ") && trimmed.ends_with(" does not exist.") {
        return "El elemento referenciado no existe.".to_owned();
    }
    if trimmed.starts_with("PlaylistGroup ") && trimmed.ends_with(" does not exist.") {
        return "El grupo de listas de reproducción no existe.".to_owned();
    }
    if trimmed.starts_with("Playlist ") && trimmed.ends_with(" does not exist.") {
        return "La lista de reproducción no existe.".to_owned();
    }
    if trimmed.starts_with("Playlist name \"") && trimmed.ends_with("\" is invalid") {
        return "El nombre de la lista de reproducción no es válido.".to_owned();
    }
    if let Some(error) = trimmed.strip_prefix("Playlist preview failed: ") {
        return format!("La vista previa de la lista de reproducción ha fallado: {error}");
    }
    if trimmed.starts_with("Media item ") && trimmed.ends_with(" does not exist.") {
        return "El elemento multimedia no existe.".to_owned();
    }

    match trimmed {
        "Collection name is required" => "El nombre de la colección es obligatorio".to_owned(),
        "Collection name must be 50 characters or less" => {
            "El nombre de la colección no puede superar los 50 caracteres".to_owned()
        }
        "Collection name must be unique" => "El nombre de la colección debe ser único".to_owned(),
        "Collection does not exist." => "La colección no existe.".to_owned(),
        "Smart collection name is required" => {
            "El nombre de la colección inteligente es obligatorio".to_owned()
        }
        "Smart collection query is required" => {
            "La consulta de la colección inteligente es obligatoria".to_owned()
        }
        "SmartCollection name must be unique" => {
            "El nombre de la colección inteligente debe ser único".to_owned()
        }
        "MultiCollection does not exist." => "La multicolección no existe.".to_owned(),
        "Multi-collection name is required!" => {
            "El nombre de la multicolección es obligatorio.".to_owned()
        }
        "Multi-collection name cannot be longer than 50 characters." => {
            "El nombre de la multicolección no puede superar los 50 caracteres.".to_owned()
        }
        "MultiCollection name must be unique" => {
            "El nombre de la multicolección debe ser único".to_owned()
        }
        "Each multi-collection item must reference exactly one collection." => {
            "Cada elemento de la multicolección debe hacer referencia exactamente a una colección."
                .to_owned()
        }
        "Rerun collection does not exist." => "La colección de reposiciones no existe.".to_owned(),
        "[Name] is an empty string" | "[Name] must not be empty." => {
            "El nombre no puede estar vacío.".to_owned()
        }
        "[Name] must not be longer than 50" | "[Name] must not be longer than 50." => {
            "El nombre no puede superar los 50 caracteres.".to_owned()
        }
        "Rerun collection name must be unique" => {
            "El nombre de la colección de reposiciones debe ser único".to_owned()
        }
        "Unsupported collection type." => "Tipo de colección no compatible.".to_owned(),
        "[ProgramScheduleId] does not exist." => "La programación no existe.".to_owned(),
        "[MediaItem] does not exist." => "El elemento multimedia no existe.".to_owned(),
        "[PlaylistGroupId] does not exist." => {
            "El grupo de listas de reproducción no existe.".to_owned()
        }
        "Cannot delete system playlist group" => {
            "No se puede eliminar el grupo de listas de reproducción del sistema".to_owned()
        }
        "Cannot delete system (generated) playlist" => {
            "No se puede eliminar la lista de reproducción del sistema (generada)".to_owned()
        }
        "[PlaylistId] does not exist." => "La lista de reproducción no existe.".to_owned(),
        "Cannot save system (generated) playlist" => {
            "No se puede guardar la lista de reproducción del sistema (generada)".to_owned()
        }
        "Playlist playout preview has no items" => {
            "La vista previa de reproducción de la lista no contiene elementos".to_owned()
        }
        "Playlist name is required" => {
            "El nombre de la lista de reproducción es obligatorio".to_owned()
        }
        "[Collection] is required for collection type 'Collection'" => {
            "La colección es obligatoria.".to_owned()
        }
        "[MultiCollection] is required for collection type 'MultiCollection'" => {
            "La multicolección es obligatoria.".to_owned()
        }
        "[SmartCollection] is required for collection type 'SmartCollection'" => {
            "La colección inteligente es obligatoria.".to_owned()
        }
        "[CollectionType] is invalid" => "El tipo de colección no es válido.".to_owned(),
        _ => error.to_owned(),
    }
}

fn media_source_error_message(error: &str) -> String {
    let trimmed = error.trim();
    if let Some(error) = trimmed.strip_prefix("Could not reach Jellyfin: ") {
        return format!("No se ha podido contactar con Jellyfin: {error}");
    }

    match trimmed {
        "Address is required." => "La dirección es obligatoria.".to_owned(),
        "API key is required." => "La clave de API es obligatoria.".to_owned(),
        "'Address' must be a valid URL" => "'Address' debe ser una URL válida".to_owned(),
        _ => error.to_owned(),
    }
}

fn addon_operation_error_message(code: &str, detail: &str) -> String {
    let summary = match code {
        "missing-setting" => "Configura el ajuste obligatorio del add-on.",
        "missing-secret" => {
            "Configura la referencia secreta obligatoria en los ajustes del add-on."
        }
        "provider-unreachable" => "El add-on no pudo contactar con su proveedor.",
        "provider-rejected" => "El proveedor rechazó la solicitud del add-on.",
        "provider-rate-limited" => "El proveedor limitó temporalmente el add-on.",
        "not-found" => "No se encontró el elemento solicitado del add-on.",
        "unsupported-url" => "El add-on no admite esta URL.",
        _ => "El add-on notificó un fallo.",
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
        return format!("El add-on devolvió datos de lista no válidos: {error}");
    }
    if normalized.starts_with("add-on media list with id ") && normalized.ends_with(" not found") {
        return "La lista de add-on no existe.".to_owned();
    }

    if let Some(folder) =
        normalized.strip_prefix("another list of this add-on already uses the folder ")
    {
        return format!("Otra lista de este complemento ya usa la carpeta \"{folder}\".");
    }
    if let Some(folder) = normalized.strip_suffix(" is not usable as a folder name") {
        return format!("\"{folder}\" no se puede usar como nombre de carpeta.");
    }

    match normalized {
        "Invalid add-on list url" => "La URL de la lista de add-on no es válida.".to_owned(),
        "add-on API client is not configured for this operation" => {
            "El cliente de la API de add-on no está configurado para esta operación.".to_owned()
        }
        _ => error.to_owned(),
    }
}

fn upload_error_message(error: &str) -> String {
    let trimmed = error.trim();
    if let Some(error) = trimmed.strip_prefix("Cannot create upload directory: ") {
        return format!("No se puede crear el directorio de carga: {error}");
    }
    if let Some(error) = trimmed.strip_prefix("Write failed: ") {
        return format!("Error de escritura: {error}");
    }
    if let Some(error) = trimmed.strip_prefix("Read field: ") {
        return format!("No se ha podido leer el campo: {error}");
    }

    match trimmed {
        "Upload exceeds maximum allowed size" => {
            "La carga supera el tamaño máximo permitido.".to_owned()
        }
        "No file field" => "No se ha encontrado ningún campo de archivo.".to_owned(),
        _ => error.to_owned(),
    }
}

fn xmltv_days_error_parts(error: &str) -> Option<(&str, &str)> {
    let rest = error.strip_prefix("XMLTV days to build (")?;
    let (current, rest) = rest.split_once(") cannot be greater than Playout days to build (")?;
    let limit = rest.strip_suffix(')')?;
    Some((current, limit))
}

fn ffmpeg_profile_error_message(error: &str) -> String {
    let trimmed = error.trim();
    if trimmed.starts_with("An FFmpeg profile named \"") && trimmed.ends_with("\" already exists.")
    {
        let name = trimmed
            .strip_prefix("An FFmpeg profile named \"")
            .and_then(|value| value.strip_suffix("\" already exists."))
            .unwrap_or("");
        return format!("Ya existe un perfil de FFmpeg llamado \"{name}\".");
    }

    match trimmed {
        "An FFmpeg profile with this name already exists." => "Ya existe un perfil de FFmpeg con este nombre.".to_owned(),
        "The FFmpeg profile settings are invalid. Review the selected options." => "La configuración del perfil de FFmpeg no es válida. Revisa las opciones seleccionadas.".to_owned(),
        "The FFmpeg profile could not be saved. Check the application log." => "No se pudo guardar el perfil de FFmpeg. Consulta el registro de la aplicación.".to_owned(),

        "Profile name is required." => "El nombre del perfil es obligatorio.".to_owned(),
        "Profile name must be 50 characters or fewer." => {
            "El nombre del perfil no puede superar los 50 caracteres.".to_owned()
        }
        "Thread count must be 0 or greater." => "El número de hilos debe ser 0 o mayor.".to_owned(),
        "QSV supports formats (h264, hevc, mpeg2video)" => {
            "QSV admite los formatos (h264, hevc, mpeg2video).".to_owned()
        }
        "NVENC supports formats (h264, hevc, av1)" => {
            "NVENC admite los formatos (h264, hevc, av1).".to_owned()
        }
        "VAAPI supports formats (h264, hevc, av1, mpeg2video)" => {
            "VAAPI admite los formatos (h264, hevc, av1, mpeg2video).".to_owned()
        }
        "VideoToolbox supports formats (h264, hevc)" => {
            "VideoToolbox admite los formatos (h264, hevc).".to_owned()
        }
        "Amf supports formats (h264, hevc)" => "AMF admite los formatos (h264, hevc).".to_owned(),
        "V4L2 M2M supports formats (h264, hevc)" => {
            "V4L2 M2M admite los formatos (h264, hevc).".to_owned()
        }
        "Rkmpp supports formats (h264, hevc)" => "RKMPP admite los formatos (h264, hevc).".to_owned(),
        "Vulkan supports formats (h264, hevc)" => "Vulkan admite los formatos (h264, hevc).".to_owned(),
        "HDR10 output requires hevc or av1; h264 and mpeg2video cannot carry HDR10 static metadata" => {
            "La salida HDR10 requiere hevc o av1; h264 y mpeg2video no pueden transportar metadatos estáticos HDR10.".to_owned()
        }
        "HDR10 output requires 10-bit; 8-bit cannot represent a PQ signal without banding" => {
            "La salida HDR10 requiere 10 bits; 8 bits no pueden representar una señal PQ sin bandas de color.".to_owned()
        }
        "Mastering display must look like G(8500,39850)B(6550,2300)R(35400,14600)WP(15635,16450)L(10000000,1), with chromaticities up to 50000 and max luminance above min" => {
            "La pantalla de masterización debe tener el formato G(8500,39850)B(6550,2300)R(35400,14600)WP(15635,16450)L(10000000,1), con cromaticidades de hasta 50000 y una luminancia máxima superior a la mínima.".to_owned()
        }
        "MaxCLL and MaxFALL must both be set (or both left empty), at most 65535, with MaxFALL no greater than MaxCLL" => {
            "MaxCLL y MaxFALL deben definirse ambos (o dejarse ambos vacíos), con un máximo de 65535 y MaxFALL no superior a MaxCLL.".to_owned()
        }
        "Mpeg2Video does not support 10-bit content" => {
            "Mpeg2Video no admite contenido de 10 bits.".to_owned()
        }
        "VideoProfile must be high10 with 10-bit h264" => {
            "El perfil de vídeo debe ser high10 con h264 de 10 bits.".to_owned()
        }
        "VideoProfile must be high444p with NVIDIA 10-bit h264" => {
            "El perfil de vídeo debe ser high444p con h264 de 10 bits de NVIDIA.".to_owned()
        }
        "VideoProfile cannot be high10 with 8-bit h264" => {
            "El perfil de vídeo no puede ser high10 con h264 de 8 bits.".to_owned()
        }
        "Source profile not found." => "No se ha encontrado el perfil de origen.".to_owned(),
        "No FFmpeg resolutions are available; database bootstrap is incomplete" => {
            "No hay resoluciones de FFmpeg disponibles; la inicialización de la base de datos está incompleta".to_owned()
        }
        _ => error.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metadata_matches_spanish_spain_contract() {
        assert_eq!(SORT_ORDER, 130);
        assert_eq!(CODE, "es-es");
        assert_eq!(LABEL, "español (España)");
        assert_eq!(ALIASES, &["es", "es-es", "es_es"]);
    }

    #[test]
    fn representative_product_text_is_localized() {
        assert_eq!(STRINGS.text(TextKey::Addons), "Complementos");
        assert_eq!(
            STRINGS.text(TextKey::AddDecoToTemplate),
            "Añadir decoración a la plantilla"
        );
        assert_eq!(STRINGS.season_display_name(0), "Especiales");
        assert_eq!(STRINGS.season_display_name(2), "Temporada 2");
        assert_eq!(
            STRINGS.media_item_fallback_label(42),
            "Elemento multimedia n.º 42"
        );
    }

    #[test]
    fn dynamic_text_preserves_values_and_technical_identifiers() {
        assert_eq!(STRINGS.selected_count(3), "3 seleccionados");
        assert_eq!(STRINGS.page_of(2, 5), "Página 2 de 5");
        assert_eq!(STRINGS.channel_streaming_mode_label(2), "HLS directo");
        assert_eq!(
            STRINGS.hardware_acceleration_option_label("NVENC", false),
            "NVENC (no disponible en este sistema)"
        );
    }

    #[test]
    fn glossary_terms_are_used_consistently() {
        // Playout keeps the product noun so it cannot collide with Playback,
        // which is the term that owns "reproducción".
        assert_eq!(STRINGS.text(TextKey::Playout), "Playout");
        assert_eq!(STRINGS.text(TextKey::BlockPlayout), "Playout por bloques");
        assert_eq!(STRINGS.text(TextKey::PlayoutMode), "Modo del playout");
        assert_eq!(STRINGS.text(TextKey::Playback), "Reproducción");
        assert_eq!(
            STRINGS.text(TextKey::PlaybackOrder),
            "Orden de reproducción"
        );
        assert_eq!(STRINGS.text(TextKey::StreamingMode), "Modo de emisión");
    }

    #[test]
    fn backend_error_guards_return_localized_text() {
        assert_eq!(
            STRINGS.scheduling_content_error_message("Block from 1 intersects block from 2"),
            "El bloque se solapa con otro bloque."
        );
        assert_eq!(
            STRINGS.scheduling_content_error_message("TemplateGroup 3 does not exist."),
            "El grupo de plantillas no existe."
        );
        assert_eq!(
            STRINGS.scheduling_content_error_message("Block name \"x\" is invalid"),
            "El nombre del bloque debe tener 50 caracteres o menos."
        );
    }

    #[test]
    fn episode_display_subtitles_are_localized() {
        assert_eq!(
            STRINGS.episode_display_subtitle(Some("Serie"), Some(2), Some(5)),
            Some("Serie - S02E05".to_owned())
        );
        assert_eq!(
            STRINGS.episode_display_subtitle(None, Some(2), Some(5)),
            Some("S02E05".to_owned())
        );
    }

    #[test]
    fn unknown_server_errors_pass_through_unchanged() {
        let error = "opaque backend detail";
        assert_eq!(STRINGS.settings_error_message(error), error);
        assert_eq!(STRINGS.media_browser_error_message(error), error);
    }

    #[test]
    fn stable_server_errors_are_localized() {
        assert_eq!(
            STRINGS.ffmpeg_profile_error_message("Source profile not found."),
            "No se ha encontrado el perfil de origen."
        );
        assert_eq!(
            STRINGS.schedule_error_message("Schedule name is required!"),
            "El nombre de la programación es obligatorio."
        );
    }
}
