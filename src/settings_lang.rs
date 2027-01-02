//! Localized static C-string tables for the native VISE Settings page across all 13
//! supported languages.
//!
//! Every field uses compile-time `c"..."` literals so building or rebuilding the native
//! Settings page performs zero heap allocations and cannot fail on interior NUL checks.

use std::ffi::{c_char, CStr};

use crate::lang::Lang;

/// Brand title for the native VISE Settings page, kept invariant across locales so
/// `VISE Plugins -> Native First Person` navigation stays consistent in every language.
pub(crate) const PAGE_TITLE: &CStr = c"Native First Person";

/// One language's complete set of native VISE Settings UI strings.
pub(crate) struct SettingsStrings {
    pub tab_camera: &'static CStr,
    pub tab_options: &'static CStr,
    pub section_first_person_fov: &'static CStr,
    pub section_third_person_fov: &'static CStr,
    pub custom_on_foot_label: &'static CStr,
    pub custom_on_foot_help: &'static CStr,
    pub on_foot_fov_label: &'static CStr,
    pub on_foot_fov_help: &'static CStr,
    pub custom_in_vehicle_label: &'static CStr,
    pub custom_in_vehicle_help: &'static CStr,
    pub in_vehicle_fov_label: &'static CStr,
    pub in_vehicle_fov_help: &'static CStr,
    pub custom_third_person_label: &'static CStr,
    pub custom_third_person_help: &'static CStr,
    pub third_person_fov_label: &'static CStr,
    pub third_person_fov_help: &'static CStr,
    pub custom_third_person_vehicle_label: &'static CStr,
    pub custom_third_person_vehicle_help: &'static CStr,
    pub third_person_vehicle_fov_label: &'static CStr,
    pub third_person_vehicle_fov_help: &'static CStr,
    pub section_settings: &'static CStr,
    pub unlock_fov_cap_label: &'static CStr,
    pub unlock_fov_cap_help: &'static CStr,
    pub update_alerts_label: &'static CStr,
    pub update_alerts_help: &'static CStr,
    pub warn_outdated_vise_label: &'static CStr,
    pub warn_outdated_vise_help: &'static CStr,
    pub section_language: &'static CStr,
    pub language_label: &'static CStr,
    pub language_help: &'static CStr,
    pub language_options: [&'static CStr; 14],
}

/// Builds the 14-item language picker list (`Auto` + 13 native language autonyms) matching
/// [`crate::native_settings::lang_to_list_index`] order.
const fn language_options_with_auto(auto_label: &'static CStr) -> [&'static CStr; 14] {
    [
        auto_label,
        c"English",
        c"Français",
        c"Deutsch",
        c"Italiano",
        c"Español",
        c"Português",
        c"Polski",
        c"Русский",
        c"한국어",
        c"日本語",
        c"简体中文",
        c"繁體中文",
        c"Türkçe",
    ]
}

const fn cstr_ptrs<const N: usize>(items: [&'static CStr; N]) -> [*const c_char; N] {
    let mut out = [std::ptr::null(); N];
    let mut i = 0;
    while i < N {
        out[i] = items[i].as_ptr();
        i += 1;
    }
    out
}

const EN: SettingsStrings = SettingsStrings {
    tab_camera: c"Camera",
    tab_options: c"Options",
    section_first_person_fov: c"First-Person FOV",
    section_third_person_fov: c"Third-Person FOV",
    custom_on_foot_label: c"Custom On-Foot FOV",
    custom_on_foot_help: c"Override the horizontal field of view while walking or sprinting in first-person. Off uses the default 90 degrees.",
    on_foot_fov_label: c"On-Foot FOV",
    on_foot_fov_help: c"Horizontal field of view in degrees while on foot in first-person. Moving this slider enables Custom On-Foot FOV automatically.",
    custom_in_vehicle_label: c"Custom In-Vehicle FOV",
    custom_in_vehicle_help: c"Override the horizontal field of view while driving or riding in first-person. Off uses the default 90 degrees.",
    in_vehicle_fov_label: c"In-Vehicle FOV",
    in_vehicle_fov_help: c"Horizontal field of view in degrees while inside a vehicle in first-person. Moving this slider enables Custom In-Vehicle FOV automatically.",
    custom_third_person_label: c"Custom Third-Person FOV",
    custom_third_person_help: c"Override the horizontal field of view while on foot in third-person. Off keeps the default game camera.",
    third_person_fov_label: c"Third-Person FOV",
    third_person_fov_help: c"Horizontal field of view in degrees while on foot in third-person. Moving this slider enables Custom Third-Person FOV automatically.",
    custom_third_person_vehicle_label: c"Custom Vehicle Third-Person FOV",
    custom_third_person_vehicle_help: c"Use an independent horizontal field of view while driving in third-person. Off inherits Third-Person FOV.",
    third_person_vehicle_fov_label: c"Vehicle Third-Person FOV",
    third_person_vehicle_fov_help: c"Horizontal field of view in degrees while driving in third-person. Moving this slider enables Custom Vehicle Third-Person FOV automatically.",
    section_settings: c"Settings",
    unlock_fov_cap_label: c"Unlock Upper FOV Cap",
    unlock_fov_cap_help: c"Extend all FOV sliders from 120 degrees up to 150 degrees. Extreme values may clip character geometry.",
    update_alerts_label: c"Update Alerts",
    update_alerts_help: c"Check GitHub once per session and show an unobtrusive in-game toast when a newer NativeFirstPerson release is available.",
    warn_outdated_vise_label: c"Warn Outdated VISE",
    warn_outdated_vise_help: c"Show a startup warning if the installed VISE version is below this release's minimum or recommended version.",
    section_language: c"Language",
    language_label: c"Language",
    language_help: c"Language for this Settings page. Auto follows the game's own language; re-open this page to apply a change.",
    language_options: language_options_with_auto(c"Auto (Follow Game)"),
};

const FR: SettingsStrings = SettingsStrings {
    tab_camera: c"Caméra",
    tab_options: c"Options",
    section_first_person_fov: c"FOV à la première personne",
    section_third_person_fov: c"FOV à la troisième personne",
    custom_on_foot_label: c"FOV à pied personnalisé",
    custom_on_foot_help: c"Remplace le champ de vision horizontal à pied en vue subjective. Désactivé utilise la valeur par défaut de 90 degrés.",
    on_foot_fov_label: c"FOV à pied",
    on_foot_fov_help: c"Champ de vision horizontal en degrés à pied en vue subjective. Déplacer ce curseur active automatiquement le FOV à pied personnalisé.",
    custom_in_vehicle_label: c"FOV en véhicule personnalisé",
    custom_in_vehicle_help: c"Remplace le champ de vision horizontal en véhicule en vue subjective. Désactivé utilise la valeur par défaut de 90 degrés.",
    in_vehicle_fov_label: c"FOV en véhicule",
    in_vehicle_fov_help: c"Champ de vision horizontal en degrés en véhicule en vue subjective. Déplacer ce curseur active automatiquement le FOV en véhicule personnalisé.",
    custom_third_person_label: c"FOV 3e personne personnalisé",
    custom_third_person_help: c"Remplace le champ de vision horizontal à pied à la troisième personne. Désactivé conserve la caméra du jeu.",
    third_person_fov_label: c"FOV 3e personne",
    third_person_fov_help: c"Champ de vision horizontal en degrés à pied à la troisième personne. Déplacer ce curseur active automatiquement le FOV 3e personne personnalisé.",
    custom_third_person_vehicle_label: c"FOV 3e pers. véhicule personnalisé",
    custom_third_person_vehicle_help: c"Utilise un champ de vision horizontal indépendant en véhicule à la troisième personne. Désactivé hérite du FOV 3e personne.",
    third_person_vehicle_fov_label: c"FOV 3e pers. en véhicule",
    third_person_vehicle_fov_help: c"Champ de vision horizontal en degrés en véhicule à la troisième personne. Déplacer ce curseur active le FOV 3e pers. véhicule personnalisé.",
    section_settings: c"Paramètres",
    unlock_fov_cap_label: c"Débloquer la limite haute du FOV",
    unlock_fov_cap_help: c"Étend tous les curseurs de FOV de 120 à 150 degrés. Des valeurs extrêmes peuvent provoquer un découpage du personnage.",
    update_alerts_label: c"Alertes de mise à jour",
    update_alerts_help: c"Vérifie GitHub une fois par session et affiche une notification discrète lorsqu'une nouvelle version de NativeFirstPerson est disponible.",
    warn_outdated_vise_label: c"Avertir si VISE est obsolète",
    warn_outdated_vise_help: c"Afficher un avertissement au démarrage si la version installée de VISE est inférieure à la version minimale ou recommandée.",
    section_language: c"Langue",
    language_label: c"Langue",
    language_help: c"Langue de cette page de paramètres. Auto suit la langue du jeu ; rouvrez cette page pour appliquer un changement.",
    language_options: language_options_with_auto(c"Auto (suivre le jeu)"),
};

const DE: SettingsStrings = SettingsStrings {
    tab_camera: c"Kamera",
    tab_options: c"Optionen",
    section_first_person_fov: c"Ego-Sichtfeld (FOV)",
    section_third_person_fov: c"Third-Person-Sichtfeld (FOV)",
    custom_on_foot_label: c"Eigenes FOV zu Fuß",
    custom_on_foot_help: c"Überschreibt das horizontale Sichtfeld zu Fuß in der Ego-Perspektive. Aus nutzt den Standardwert von 90 Grad.",
    on_foot_fov_label: c"FOV zu Fuß",
    on_foot_fov_help: c"Horizontales Sichtfeld in Grad zu Fuß in der Ego-Perspektive. Bewegen des Reglers aktiviert automatisch Eigenes FOV zu Fuß.",
    custom_in_vehicle_label: c"Eigenes Fahrzeug-FOV",
    custom_in_vehicle_help: c"Überschreibt das horizontale Sichtfeld in Fahrzeugen in der Ego-Perspektive. Aus nutzt den Standardwert von 90 Grad.",
    in_vehicle_fov_label: c"Fahrzeug-FOV",
    in_vehicle_fov_help: c"Horizontales Sichtfeld in Grad in Fahrzeugen in der Ego-Perspektive. Bewegen des Reglers aktiviert Eigenes Fahrzeug-FOV.",
    custom_third_person_label: c"Eigenes Third-Person-FOV",
    custom_third_person_help: c"Überschreibt das horizontale Sichtfeld zu Fuß in der Third-Person-Ansicht. Aus behält die Standard-Spielkamera.",
    third_person_fov_label: c"Third-Person-FOV",
    third_person_fov_help: c"Horizontales Sichtfeld in Grad zu Fuß in der Third-Person-Ansicht. Bewegen des Reglers aktiviert Eigenes Third-Person-FOV.",
    custom_third_person_vehicle_label: c"Eigenes Fahrzeug-Third-Person-FOV",
    custom_third_person_vehicle_help: c"Nutzt ein eigenes horizontales Sichtfeld beim Fahren in Third-Person. Aus übernimmt das Third-Person-FOV.",
    third_person_vehicle_fov_label: c"Fahrzeug-Third-Person-FOV",
    third_person_vehicle_fov_help: c"Horizontales Sichtfeld in Grad beim Fahren in Third-Person. Bewegen des Reglers aktiviert Eigenes Fahrzeug-Third-Person-FOV.",
    section_settings: c"Einstellungen",
    unlock_fov_cap_label: c"FOV-Obergrenze entsperren",
    unlock_fov_cap_help: c"Erweitert alle FOV-Regler von 120 auf 150 Grad. Extreme Werte können Charaktergeometrie abschneiden.",
    update_alerts_label: c"Update-Hinweise",
    update_alerts_help: c"Prüft einmal pro Sitzung GitHub und zeigt einen dezenten Hinweis im Spiel, wenn eine neuere NativeFirstPerson-Version verfügbar ist.",
    warn_outdated_vise_label: c"Bei veraltetem VISE warnen",
    warn_outdated_vise_help: c"Zeigt beim Start eine Warnung an, wenn die installierte VISE-Version unter der Mindest- oder empfohlenen Version liegt.",
    section_language: c"Sprache",
    language_label: c"Sprache",
    language_help: c"Sprache dieser Einstellungsseite. Auto folgt der Spielsprache; zum Übernehmen Seite erneut öffnen.",
    language_options: language_options_with_auto(c"Auto (Spielsprache)"),
};

const IT: SettingsStrings = SettingsStrings {
    tab_camera: c"Visuale",
    tab_options: c"Opzioni",
    section_first_person_fov: c"FOV in prima persona",
    section_third_person_fov: c"FOV in terza persona",
    custom_on_foot_label: c"FOV a piedi personalizzato",
    custom_on_foot_help: c"Sostituisce il campo visivo orizzontale a piedi in prima persona. Disattivato usa il valore predefinito di 90 gradi.",
    on_foot_fov_label: c"FOV a piedi",
    on_foot_fov_help: c"Campo visivo orizzontale in gradi a piedi in prima persona. Spostando il cursore si attiva automaticamente il FOV a piedi personalizzato.",
    custom_in_vehicle_label: c"FOV in veicolo personalizzato",
    custom_in_vehicle_help: c"Sostituisce il campo visivo orizzontale in veicolo in prima persona. Disattivato usa il valore predefinito di 90 gradi.",
    in_vehicle_fov_label: c"FOV in veicolo",
    in_vehicle_fov_help: c"Campo visivo orizzontale in gradi in veicolo in prima persona. Spostando il cursore si attiva il FOV in veicolo personalizzato.",
    custom_third_person_label: c"FOV 3a persona personalizzato",
    custom_third_person_help: c"Sostituisce il campo visivo orizzontale a piedi in terza persona. Disattivato mantiene la visuale predefinita del gioco.",
    third_person_fov_label: c"FOV 3a persona",
    third_person_fov_help: c"Campo visivo orizzontale in gradi a piedi in terza persona. Spostando il cursore si attiva il FOV 3a persona personalizzato.",
    custom_third_person_vehicle_label: c"FOV veicolo 3a persona pers.",
    custom_third_person_vehicle_help: c"Usa un campo visivo orizzontale indipendente alla guida in terza persona. Disattivato eredita il FOV 3a persona.",
    third_person_vehicle_fov_label: c"FOV veicolo 3a persona",
    third_person_vehicle_fov_help: c"Campo visivo orizzontale in gradi alla guida in terza persona. Spostando il cursore si attiva il FOV veicolo 3a persona pers.",
    section_settings: c"Impostazioni",
    unlock_fov_cap_label: c"Sblocca limite massimo FOV",
    unlock_fov_cap_help: c"Estende tutti i cursori FOV da 120 a 150 gradi. Valori estremi possono causare compenetrazioni del personaggio.",
    update_alerts_label: c"Avvisi di aggiornamento",
    update_alerts_help: c"Controlla GitHub una volta per sessione e mostra un discreto avviso in gioco quando è disponibile una versione più recente di NativeFirstPerson.",
    warn_outdated_vise_label: c"Avvisa se VISE è obsoleto",
    warn_outdated_vise_help: c"Mostra un avviso all'avvio se la versione di VISE installata è inferiore a quella minima o consigliata.",
    section_language: c"Lingua",
    language_label: c"Lingua",
    language_help: c"Lingua di questa pagina di impostazioni. Auto segue la lingua del gioco; riapri la pagina per applicare la modifica.",
    language_options: language_options_with_auto(c"Auto (segui gioco)"),
};

const ES: SettingsStrings = SettingsStrings {
    tab_camera: c"Cámara",
    tab_options: c"Opciones",
    section_first_person_fov: c"FOV en primera persona",
    section_third_person_fov: c"FOV en tercera persona",
    custom_on_foot_label: c"FOV a pie personalizado",
    custom_on_foot_help: c"Reemplaza el campo de visión horizontal al caminar o correr en primera persona. Desactivado usa 90 grados por defecto.",
    on_foot_fov_label: c"FOV a pie",
    on_foot_fov_help: c"Campo de visión horizontal en grados a pie en primera persona. Mover el control activa automáticamente FOV a pie personalizado.",
    custom_in_vehicle_label: c"FOV en vehículo personalizado",
    custom_in_vehicle_help: c"Reemplaza el campo de visión horizontal en vehículos en primera persona. Desactivado usa 90 grados por defecto.",
    in_vehicle_fov_label: c"FOV en vehículo",
    in_vehicle_fov_help: c"Campo de visión horizontal en grados en vehículos en primera persona. Mover el control activa FOV en vehículo personalizado.",
    custom_third_person_label: c"FOV en 3.ª persona personalizado",
    custom_third_person_help: c"Reemplaza el campo de visión horizontal a pie en tercera persona. Desactivado mantiene la cámara predeterminada del juego.",
    third_person_fov_label: c"FOV en 3.ª persona",
    third_person_fov_help: c"Campo de visión horizontal en grados a pie en tercera persona. Mover el control activa FOV en 3.ª persona personalizado.",
    custom_third_person_vehicle_label: c"FOV vehículo 3.ª pers. pers.",
    custom_third_person_vehicle_help: c"Usa un campo de visión horizontal independiente al conducir en tercera persona. Desactivado hereda el FOV en 3.ª persona.",
    third_person_vehicle_fov_label: c"FOV vehículo en 3.ª persona",
    third_person_vehicle_fov_help: c"Campo de visión horizontal en grados al conducir en tercera persona. Mover el control activa FOV vehículo 3.ª pers. pers.",
    section_settings: c"Ajustes",
    unlock_fov_cap_label: c"Desbloquear límite máximo de FOV",
    unlock_fov_cap_help: c"Amplía todos los controles de FOV de 120 a 150 grados. Los valores extremos pueden recortar la geometría del personaje.",
    update_alerts_label: c"Avisos de actualización",
    update_alerts_help: c"Comprueba GitHub una vez por sesión y muestra un aviso discreto en el juego cuando haya una nueva versión de NativeFirstPerson.",
    warn_outdated_vise_label: c"Avisar si VISE está desactualizado",
    warn_outdated_vise_help: c"Muestra un aviso al iniciar si la versión instalada de VISE es anterior a la mínima o recomendada.",
    section_language: c"Idioma",
    language_label: c"Idioma",
    language_help: c"Idioma de esta página de ajustes. Auto sigue el idioma del juego; vuelve a abrir la página para aplicar el cambio.",
    language_options: language_options_with_auto(c"Auto (seguir juego)"),
};

const PT: SettingsStrings = SettingsStrings {
    tab_camera: c"Câmera",
    tab_options: c"Opções",
    section_first_person_fov: c"FOV em primeira pessoa",
    section_third_person_fov: c"FOV em terceira pessoa",
    custom_on_foot_label: c"FOV a pé personalizado",
    custom_on_foot_help: c"Substitui o campo de visão horizontal a pé em primeira pessoa. Desativado usa o padrão de 90 graus.",
    on_foot_fov_label: c"FOV a pé",
    on_foot_fov_help: c"Campo de visão horizontal em graus a pé em primeira pessoa. Mover este controle ativa automaticamente FOV a pé personalizado.",
    custom_in_vehicle_label: c"FOV em veículo personalizado",
    custom_in_vehicle_help: c"Substitui o campo de visão horizontal em veículos em primeira pessoa. Desativado usa o padrão de 90 graus.",
    in_vehicle_fov_label: c"FOV em veículo",
    in_vehicle_fov_help: c"Campo de visão horizontal em graus dentro de veículos em primeira pessoa. Mover este controle ativa FOV em veículo personalizado.",
    custom_third_person_label: c"FOV em 3ª pessoa personalizado",
    custom_third_person_help: c"Substitui o campo de visão horizontal a pé em terceira pessoa. Desativado mantém a câmera padrão do jogo.",
    third_person_fov_label: c"FOV em 3ª pessoa",
    third_person_fov_help: c"Campo de visão horizontal em graus a pé em terceira pessoa. Mover este controle ativa FOV em 3ª pessoa personalizado.",
    custom_third_person_vehicle_label: c"FOV veículo 3ª pessoa pers.",
    custom_third_person_vehicle_help: c"Usa um campo de visão horizontal independente ao dirigir em terceira pessoa. Desativado herda o FOV em 3ª pessoa.",
    third_person_vehicle_fov_label: c"FOV de veículo em 3ª pessoa",
    third_person_vehicle_fov_help: c"Campo de visão horizontal em graus ao dirigir em terceira pessoa. Mover este controle ativa FOV veículo 3ª pessoa pers.",
    section_settings: c"Configurações",
    unlock_fov_cap_label: c"Desbloquear limite máximo de FOV",
    unlock_fov_cap_help: c"Estende todos os controles de FOV de 120 para 150 graus. Valores extremos podem causar recortes no personagem.",
    update_alerts_label: c"Alertas de atualização",
    update_alerts_help: c"Verifica o GitHub uma vez por sessão e mostra um aviso discreto no jogo quando houver uma nova versão do NativeFirstPerson.",
    warn_outdated_vise_label: c"Avisar sobre VISE desatualizado",
    warn_outdated_vise_help: c"Exibe um aviso ao iniciar se a versão instalada do VISE for anterior à mínima ou recomendada para este lançamento.",
    section_language: c"Idioma",
    language_label: c"Idioma",
    language_help: c"Idioma desta página de configurações. Auto segue o idioma do jogo; reabra a página para aplicar a mudança.",
    language_options: language_options_with_auto(c"Auto (seguir jogo)"),
};

const PL: SettingsStrings = SettingsStrings {
    tab_camera: c"Kamera",
    tab_options: c"Opcje",
    section_first_person_fov: c"FOV pierwszej osoby",
    section_third_person_fov: c"FOV trzeciej osoby",
    custom_on_foot_label: c"Własne FOV pieszo",
    custom_on_foot_help: c"Zastępuje poziome pole widzenia podczas chodzenia i biegu w pierwszej osobie. Wyłączenie przywraca domyślne 90 stopni.",
    on_foot_fov_label: c"FOV pieszo",
    on_foot_fov_help: c"Poziome pole widzenia w stopniach pieszo w pierwszej osobie. Przesunięcie suwaka automatycznie włącza Własne FOV pieszo.",
    custom_in_vehicle_label: c"Własne FOV w pojeździe",
    custom_in_vehicle_help: c"Zastępuje poziome pole widzenia podczas jazdy w pierwszej osobie. Wyłączenie przywraca domyślne 90 stopni.",
    in_vehicle_fov_label: c"FOV w pojeździe",
    in_vehicle_fov_help: c"Poziome pole widzenia w stopniach w pojeździe w pierwszej osobie. Przesunięcie suwaka włącza Własne FOV w pojeździe.",
    custom_third_person_label: c"Własne FOV 3. osoby",
    custom_third_person_help: c"Zastępuje poziome pole widzenia pieszo w trzeciej osobie. Wyłączenie zachowuje domyślną kamerę gry.",
    third_person_fov_label: c"FOV 3. osoby",
    third_person_fov_help: c"Poziome pole widzenia w stopniach pieszo w trzeciej osobie. Przesunięcie suwaka automatycznie włącza Własne FOV 3. osoby.",
    custom_third_person_vehicle_label: c"Własne FOV pojazdu (3. os.)",
    custom_third_person_vehicle_help: c"Używa osobnego poziomego pola widzenia podczas jazdy w trzeciej osobie. Wyłączenie dziedziczy FOV 3. osoby.",
    third_person_vehicle_fov_label: c"FOV pojazdu (3. osoba)",
    third_person_vehicle_fov_help: c"Poziome pole widzenia w stopniach podczas jazdy w trzeciej osobie. Przesunięcie suwaka włącza Własne FOV pojazdu (3. os.).",
    section_settings: c"Ustawienia",
    unlock_fov_cap_label: c"Odblokuj górny limit FOV",
    unlock_fov_cap_help: c"Rozszerza wszystkie suwaki FOV ze 120 do 150 stopni. Skrajne wartości mogą ucinać geometrię postaci.",
    update_alerts_label: c"Alerty o aktualizacjach",
    update_alerts_help: c"Sprawdza GitHub raz na sesję i wyświetla dyskretne powiadomienie w grze, gdy dostępna jest nowsza wersja NativeFirstPerson.",
    warn_outdated_vise_label: c"Ostrzegaj o starym VISE",
    warn_outdated_vise_help: c"Pokazuje ostrzeżenie przy uruchomieniu, jeśli zainstalowana wersja VISE jest starsza niż minimalna lub zalecana.",
    section_language: c"Język",
    language_label: c"Język",
    language_help: c"Język tej strony ustawień. Auto dopasowuje się do języka gry; otwórz stronę ponownie, aby zastosować zmianę.",
    language_options: language_options_with_auto(c"Auto (język gry)"),
};

const RU: SettingsStrings = SettingsStrings {
    tab_camera: c"Камера",
    tab_options: c"Параметры",
    section_first_person_fov: c"Угол обзора от 1-го лица",
    section_third_person_fov: c"Угол обзора от 3-го лица",
    custom_on_foot_label: c"Свой FOV пешком",
    custom_on_foot_help: c"Задать свой горизонтальный угол обзора пешком от 1-го лица. Если выкл., используется 90 градусов.",
    on_foot_fov_label: c"FOV пешком",
    on_foot_fov_help: c"Горизонтальный угол обзора в градусах пешком от 1-го лица. Сдвиг ползунка автоматически включает «Свой FOV пешком».",
    custom_in_vehicle_label: c"Свой FOV в транспорте",
    custom_in_vehicle_help: c"Задать свой горизонтальный угол обзора в транспорте от 1-го лица. Если выкл., используется 90 градусов.",
    in_vehicle_fov_label: c"FOV в транспорте",
    in_vehicle_fov_help: c"Горизонтальный угол обзора в градусах в транспорте от 1-го лица. Сдвиг ползунка включает «Свой FOV в транспорте».",
    custom_third_person_label: c"Свой FOV от 3-го лица",
    custom_third_person_help: c"Задать свой горизонтальный угол обзора пешком от 3-го лица. Если выкл., остаётся стандартная камера игры.",
    third_person_fov_label: c"FOV от 3-го лица",
    third_person_fov_help: c"Горизонтальный угол обзора в градусах пешком от 3-го лица. Сдвиг ползунка включает «Свой FOV от 3-го лица».",
    custom_third_person_vehicle_label: c"Свой FOV авто от 3-го лица",
    custom_third_person_vehicle_help: c"Отдельный горизонтальный угол обзора в транспорте от 3-го лица. Если выкл., наследует «FOV от 3-го лица».",
    third_person_vehicle_fov_label: c"FOV авто от 3-го лица",
    third_person_vehicle_fov_help: c"Горизонтальный угол обзора в градусах в транспорте от 3-го лица. Сдвиг ползунка включает «Свой FOV авто от 3-го лица».",
    section_settings: c"Настройки",
    unlock_fov_cap_label: c"Снять лимит FOV 120°",
    unlock_fov_cap_help: c"Расширяет все ползунки FOV со 120 до 150 градусов. Слишком высокие значения могут обрезать модель персонажа.",
    update_alerts_label: c"Уведомления об обновлениях",
    update_alerts_help: c"Проверяет GitHub раз за сессию и показывает ненавязчивое уведомление, когда выходит новая версия NativeFirstPerson.",
    warn_outdated_vise_label: c"Предупреждать об устаревшем VISE",
    warn_outdated_vise_help: c"Показывать предупреждение при запуске, если установленная версия VISE ниже минимальной или рекомендуемой.",
    section_language: c"Язык",
    language_label: c"Язык",
    language_help: c"Язык этой страницы настроек. «Авто» следует языку игры; откройте страницу заново, чтобы применить изменение.",
    language_options: language_options_with_auto(c"Авто (язык игры)"),
};

const KO: SettingsStrings = SettingsStrings {
    tab_camera: c"카메라",
    tab_options: c"옵션",
    section_first_person_fov: c"1인칭 시야각 (FOV)",
    section_third_person_fov: c"3인칭 시야각 (FOV)",
    custom_on_foot_label: c"도보 사용자 지정 FOV",
    custom_on_foot_help: c"1인칭 도보 이동 시 수평 시야각을 직접 설정합니다. 끄면 기본값 90도를 사용합니다.",
    on_foot_fov_label: c"도보 FOV",
    on_foot_fov_help: c"1인칭 도보 상태의 수평 시야각(도)입니다. 슬라이더를 움직이면 도보 사용자 지정 FOV가 자동으로 켜집니다.",
    custom_in_vehicle_label: c"탑승 사용자 지정 FOV",
    custom_in_vehicle_help: c"1인칭 차량 탑승 시 수평 시야각을 직접 설정합니다. 끄면 기본값 90도를 사용합니다.",
    in_vehicle_fov_label: c"탑승 FOV",
    in_vehicle_fov_help: c"1인칭 차량 탑승 시 수평 시야각(도)입니다. 슬라이더를 움직이면 탑승 사용자 지정 FOV가 자동으로 켜집니다.",
    custom_third_person_label: c"3인칭 사용자 지정 FOV",
    custom_third_person_help: c"3인칭 도보 상태의 수평 시야각을 직접 설정합니다. 끄면 기본 게임 카메라를 유지합니다.",
    third_person_fov_label: c"3인칭 FOV",
    third_person_fov_help: c"3인칭 도보 상태의 수평 시야각(도)입니다. 슬라이더를 움직이면 3인칭 사용자 지정 FOV가 자동으로 켜집니다.",
    custom_third_person_vehicle_label: c"3인칭 차량 사용자 지정 FOV",
    custom_third_person_vehicle_help: c"3인칭 운전 시 별도의 수평 시야각을 사용합니다. 끄면 3인칭 FOV 값을 따릅니다.",
    third_person_vehicle_fov_label: c"3인칭 차량 FOV",
    third_person_vehicle_fov_help: c"3인칭 운전 시 수평 시야각(도)입니다. 슬라이더를 움직이면 3인칭 차량 사용자 지정 FOV가 자동으로 켜집니다.",
    section_settings: c"설정",
    unlock_fov_cap_label: c"FOV 상한 해제",
    unlock_fov_cap_help: c"모든 FOV 슬라이더의 최대치를 120도에서 150도로 확장합니다. 극단적인 값에서는 캐릭터가 잘려 보일 수 있습니다.",
    update_alerts_label: c"업데이트 알림",
    update_alerts_help: c"세션당 한 번 GitHub를 확인하여 새 NativeFirstPerson 버전이 출시되면 게임 내에 간단한 알림을 표시합니다.",
    warn_outdated_vise_label: c"구버전 VISE 경고",
    warn_outdated_vise_help: c"설치된 VISE 버전이 이 릴리스의 최소 또는 권장 버전보다 낮으면 시작 시 경고를 표시합니다.",
    section_language: c"언어",
    language_label: c"언어",
    language_help: c"이 설정 페이지의 언어입니다. 자동은 게임 언어를 따르며, 변경 후 페이지를 다시 열면 적용됩니다.",
    language_options: language_options_with_auto(c"자동 (게임 언어 따르기)"),
};

const JA: SettingsStrings = SettingsStrings {
    tab_camera: c"カメラ",
    tab_options: c"オプション",
    section_first_person_fov: c"一人称 FOV",
    section_third_person_fov: c"三人称 FOV",
    custom_on_foot_label: c"徒歩カスタム FOV",
    custom_on_foot_help: c"一人称での徒歩・ダッシュ時の水平視野角を上書きします。オフ時はデフォルトの90度を使用します。",
    on_foot_fov_label: c"徒歩 FOV",
    on_foot_fov_help: c"一人称で徒歩時の水平視野角（度）です。スライダーを動かすと「徒歩カスタム FOV」が自動でオンになります。",
    custom_in_vehicle_label: c"乗車時カスタム FOV",
    custom_in_vehicle_help: c"一人称での運転・乗車時の水平視野角を上書きします。オフ時はデフォルトの90度を使用します。",
    in_vehicle_fov_label: c"乗車時 FOV",
    in_vehicle_fov_help: c"一人称で乗車時の水平視野角（度）です。スライダーを動かすと「乗車時カスタム FOV」が自動でオンになります。",
    custom_third_person_label: c"三人称カスタム FOV",
    custom_third_person_help: c"三人称での徒歩時の水平視野角を上書きします。オフ時はゲーム標準のカメラを維持します。",
    third_person_fov_label: c"三人称 FOV",
    third_person_fov_help: c"三人称で徒歩時の水平視野角（度）です。スライダーを動かすと「三人称カスタム FOV」が自動でオンになります。",
    custom_third_person_vehicle_label: c"三人称乗車カスタム FOV",
    custom_third_person_vehicle_help: c"三人称での運転時に独立した水平視野角を使用します。オフ時は「三人称 FOV」を引き継ぎます。",
    third_person_vehicle_fov_label: c"三人称乗車 FOV",
    third_person_vehicle_fov_help: c"三人称で運転時の水平視野角（度）です。スライダーを動かすと「三人称乗車カスタム FOV」が自動でオンになります。",
    section_settings: c"設定",
    unlock_fov_cap_label: c"FOV 上限を解除",
    unlock_fov_cap_help: c"すべての FOV スライダーの上限を120度から150度へ拡張します。極端な値ではキャラクターが欠ける場合があります。",
    update_alerts_label: c"アップデート通知",
    update_alerts_help: c"セッションごとに一度 GitHub を確認し、新しい NativeFirstPerson がある場合に控えめな通知を表示します。",
    warn_outdated_vise_label: c"古い VISE を警告",
    warn_outdated_vise_help: c"インストール済みの VISE が最低要件または推奨バージョン未満の場合、起動時に警告を表示します。",
    section_language: c"言語",
    language_label: c"言語",
    language_help: c"この設定ページの表示言語です。自動はゲームの言語に従います。変更後はページを開き直すと反映されます。",
    language_options: language_options_with_auto(c"自動（ゲームに合わせる）"),
};

const ZH: SettingsStrings = SettingsStrings {
    tab_camera: c"镜头",
    tab_options: c"选项",
    section_first_person_fov: c"第一人称视野（FOV）",
    section_third_person_fov: c"第三人称视野（FOV）",
    custom_on_foot_label: c"自定义步行视野",
    custom_on_foot_help: c"覆盖第一人称步行或奔跑时的水平视野角度。关闭时使用默认 90 度。",
    on_foot_fov_label: c"步行视野",
    on_foot_fov_help: c"第一人称步行时的水平视野角度。拖动滑块会自动开启“自定义步行视野”。",
    custom_in_vehicle_label: c"自定义载具视野",
    custom_in_vehicle_help: c"覆盖第一人称驾驶或乘坐载具时的水平视野角度。关闭时使用默认 90 度。",
    in_vehicle_fov_label: c"载具视野",
    in_vehicle_fov_help: c"第一人称载具内的水平视野角度。拖动滑块会自动开启“自定义载具视野”。",
    custom_third_person_label: c"自定义第三人称视野",
    custom_third_person_help: c"覆盖第三人称步行时的水平视野角度。关闭时保持游戏默认镜头。",
    third_person_fov_label: c"第三人称视野",
    third_person_fov_help:
        c"第三人称步行时的水平视野角度。拖动滑块会自动开启“自定义第三人称视野”。",
    custom_third_person_vehicle_label: c"自定义载具第三人称视野",
    custom_third_person_vehicle_help:
        c"在第三人称驾驶时使用独立的水平视野角度。关闭时沿用“第三人称视野”。",
    third_person_vehicle_fov_label: c"载具第三人称视野",
    third_person_vehicle_fov_help:
        c"第三人称驾驶时的水平视野角度。拖动滑块会自动开启“自定义载具第三人称视野”。",
    section_settings: c"设置",
    unlock_fov_cap_label: c"解除视野上限",
    unlock_fov_cap_help:
        c"将所有视野滑块的上限从 120 度扩展至 150 度。过高数值可能导致角色模型穿帮。",
    update_alerts_label: c"更新提示",
    update_alerts_help:
        c"每次启动游戏检查一次 GitHub，若有新版 NativeFirstPerson 则在游戏中显示简短通知。",
    warn_outdated_vise_label: c"VISE 过旧警告",
    warn_outdated_vise_help:
        c"当已安装的 VISE 版本低于本版本最低要求或建议版本时，在启动时显示警告提示。",
    section_language: c"语言",
    language_label: c"语言",
    language_help: c"设置此页面的显示语言。“自动”将跟随游戏当前语言；更改后重新打开此页面生效。",
    language_options: language_options_with_auto(c"自动（跟随游戏）"),
};

const ZH_TW: SettingsStrings = SettingsStrings {
    tab_camera: c"鏡頭",
    tab_options: c"選項",
    section_first_person_fov: c"第一人稱視野（FOV）",
    section_third_person_fov: c"第三人稱視野（FOV）",
    custom_on_foot_label: c"自訂步行視野",
    custom_on_foot_help: c"覆寫第一人稱步行或奔跑時的水平視野角度。關閉時使用預設 90 度。",
    on_foot_fov_label: c"步行視野",
    on_foot_fov_help: c"第一人稱步行時的水平視野角度。拖曳滑桿會自動開啟「自訂步行視野」。",
    custom_in_vehicle_label: c"自訂載具視野",
    custom_in_vehicle_help: c"覆寫第一人稱駕駛或搭乘載具時的水平視野角度。關閉時使用預設 90 度。",
    in_vehicle_fov_label: c"載具視野",
    in_vehicle_fov_help: c"第一人稱載具內的水平視野角度。拖曳滑桿會自動開啟「自訂載具視野」。",
    custom_third_person_label: c"自訂第三人稱視野",
    custom_third_person_help: c"覆寫第三人稱步行時的水平視野角度。關閉時維持遊戲預設鏡頭。",
    third_person_fov_label: c"第三人稱視野",
    third_person_fov_help:
        c"第三人稱步行時的水平視野角度。拖曳滑桿會自動開啟「自訂第三人稱視野」。",
    custom_third_person_vehicle_label: c"自訂載具第三人稱視野",
    custom_third_person_vehicle_help:
        c"在第三人稱駕駛時使用獨立的水平視野角度。關閉時沿用「第三人稱視野」。",
    third_person_vehicle_fov_label: c"載具第三人稱視野",
    third_person_vehicle_fov_help:
        c"第三人稱駕駛時的水平視野角度。拖曳滑桿會自動開啟「自訂載具第三人稱視野」。",
    section_settings: c"設定",
    unlock_fov_cap_label: c"解除視野上限",
    unlock_fov_cap_help:
        c"將所有視野滑桿的上限從 120 度擴充至 150 度。過高數值可能導致角色模型穿幫。",
    update_alerts_label: c"更新提示",
    update_alerts_help:
        c"每次啟動遊戲檢查一次 GitHub，若有新版 NativeFirstPerson 則在遊戲中顯示簡短通知。",
    warn_outdated_vise_label: c"VISE 過舊警告",
    warn_outdated_vise_help:
        c"當已安裝的 VISE 版本低於本版本最低需求或建議版本時，在啟動時顯示警告提示。",
    section_language: c"語言",
    language_label: c"語言",
    language_help: c"設定此頁面的顯示語言。「自動」將跟隨遊戲目前語言；變更後重新開啟此頁面生效。",
    language_options: language_options_with_auto(c"自動（跟隨遊戲）"),
};

const TR: SettingsStrings = SettingsStrings {
    tab_camera: c"Kamera",
    tab_options: c"Seçenekler",
    section_first_person_fov: c"Birinci Şahıs FOV",
    section_third_person_fov: c"Üçüncü Şahıs FOV",
    custom_on_foot_label: c"Özel Yaya FOV",
    custom_on_foot_help: c"Birinci şahısta yürürken veya koşarken yatay görüş alanını değiştirir. Kapalıyken varsayılan 90 derece kullanılır.",
    on_foot_fov_label: c"Yaya FOV",
    on_foot_fov_help: c"Birinci şahıs yaya modunda derece cinsinden yatay görüş alanı. Kaydırıcıyı hareket ettirmek Özel Yaya FOV seçeneğini otomatik açar.",
    custom_in_vehicle_label: c"Özel Araç İçi FOV",
    custom_in_vehicle_help: c"Birinci şahısta araç sürerken veya yolcuyken yatay görüş alanını değiştirir. Kapalıyken varsayılan 90 derece kullanılır.",
    in_vehicle_fov_label: c"Araç İçi FOV",
    in_vehicle_fov_help: c"Birinci şahıs araç içinde derece cinsinden yatay görüş alanı. Kaydırıcıyı hareket ettirmek Özel Araç İçi FOV seçeneğini açar.",
    custom_third_person_label: c"Özel Üçüncü Şahıs FOV",
    custom_third_person_help: c"Üçüncü şahısta yaya iken yatay görüş alanını değiştirir. Kapalıyken varsayılan oyun kamerası korunur.",
    third_person_fov_label: c"Üçüncü Şahıs FOV",
    third_person_fov_help: c"Üçüncü şahıs yaya modunda derece cinsinden yatay görüş alanı. Kaydırıcıyı hareket ettirmek Özel Üçüncü Şahıs FOV seçeneğini açar.",
    custom_third_person_vehicle_label: c"Özel Araç Üçüncü Şahıs FOV",
    custom_third_person_vehicle_help: c"Üçüncü şahısta sürüş için ayrı bir yatay görüş alanı kullanır. Kapalıyken Üçüncü Şahıs FOV değerini devralır.",
    third_person_vehicle_fov_label: c"Araç Üçüncü Şahıs FOV",
    third_person_vehicle_fov_help: c"Üçüncü şahıs sürüşte derece cinsinden yatay görüş alanı. Kaydırıcıyı hareket ettirmek Özel Araç Üçüncü Şahıs FOV seçeneğini açar.",
    section_settings: c"Ayarlar",
    unlock_fov_cap_label: c"Üst FOV Sınırını Kaldır",
    unlock_fov_cap_help: c"Tüm FOV kaydırıcılarını 120 dereceden 150 dereceye çıkarır. Aşırı değerler karakter geometrisinde kırpılmaya yol açabilir.",
    update_alerts_label: c"Güncelleme Uyarıları",
    update_alerts_help: c"Oturum başına bir kez GitHub'ı denetler ve yeni bir NativeFirstPerson sürümü çıktığında oyun içi sade bir bildirim gösterir.",
    warn_outdated_vise_label: c"Eski VISE Uyarısı",
    warn_outdated_vise_help: c"Kurulu VISE sürümü bu sürümün minimum veya önerilen sürümünden eskiyse başlangıçta uyarı gösterir.",
    section_language: c"Dil",
    language_label: c"Dil",
    language_help: c"Bu ayarlar sayfasının dili. Otomatik, oyunun dilini izler; değişikliği uygulamak için sayfayı yeniden açın.",
    language_options: language_options_with_auto(c"Otomatik (Oyunu İzle)"),
};

/// Returns the localized native Settings string table for `lang`.
pub(crate) const fn table(lang: Lang) -> &'static SettingsStrings {
    match lang {
        Lang::En => &EN,
        Lang::Fr => &FR,
        Lang::De => &DE,
        Lang::It => &IT,
        Lang::Es => &ES,
        Lang::Pt => &PT,
        Lang::Pl => &PL,
        Lang::Ru => &RU,
        Lang::Ko => &KO,
        Lang::Ja => &JA,
        Lang::Zh => &ZH,
        Lang::ZhTw => &ZH_TW,
        Lang::Tr => &TR,
    }
}

/// Returns a `'static` C-pointer array matching `table(lang).language_options`.
pub(crate) const fn language_option_ptrs(lang: Lang) -> &'static [*const c_char; 14] {
    match lang {
        Lang::En => &const { cstr_ptrs(EN.language_options) },
        Lang::Fr => &const { cstr_ptrs(FR.language_options) },
        Lang::De => &const { cstr_ptrs(DE.language_options) },
        Lang::It => &const { cstr_ptrs(IT.language_options) },
        Lang::Es => &const { cstr_ptrs(ES.language_options) },
        Lang::Pt => &const { cstr_ptrs(PT.language_options) },
        Lang::Pl => &const { cstr_ptrs(PL.language_options) },
        Lang::Ru => &const { cstr_ptrs(RU.language_options) },
        Lang::Ko => &const { cstr_ptrs(KO.language_options) },
        Lang::Ja => &const { cstr_ptrs(JA.language_options) },
        Lang::Zh => &const { cstr_ptrs(ZH.language_options) },
        Lang::ZhTw => &const { cstr_ptrs(ZH_TW.language_options) },
        Lang::Tr => &const { cstr_ptrs(TR.language_options) },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL_LANGS: [Lang; 13] = [
        Lang::En,
        Lang::Fr,
        Lang::De,
        Lang::It,
        Lang::Es,
        Lang::Pt,
        Lang::Pl,
        Lang::Ru,
        Lang::Ko,
        Lang::Ja,
        Lang::Zh,
        Lang::ZhTw,
        Lang::Tr,
    ];

    impl SettingsStrings {
        fn scalar_fields(&self) -> [(&'static str, &'static CStr); 30] {
            [
                ("tab_camera", self.tab_camera),
                ("tab_options", self.tab_options),
                ("section_first_person_fov", self.section_first_person_fov),
                ("section_third_person_fov", self.section_third_person_fov),
                ("custom_on_foot_label", self.custom_on_foot_label),
                ("custom_on_foot_help", self.custom_on_foot_help),
                ("on_foot_fov_label", self.on_foot_fov_label),
                ("on_foot_fov_help", self.on_foot_fov_help),
                ("custom_in_vehicle_label", self.custom_in_vehicle_label),
                ("custom_in_vehicle_help", self.custom_in_vehicle_help),
                ("in_vehicle_fov_label", self.in_vehicle_fov_label),
                ("in_vehicle_fov_help", self.in_vehicle_fov_help),
                ("custom_third_person_label", self.custom_third_person_label),
                ("custom_third_person_help", self.custom_third_person_help),
                ("third_person_fov_label", self.third_person_fov_label),
                ("third_person_fov_help", self.third_person_fov_help),
                (
                    "custom_third_person_vehicle_label",
                    self.custom_third_person_vehicle_label,
                ),
                (
                    "custom_third_person_vehicle_help",
                    self.custom_third_person_vehicle_help,
                ),
                (
                    "third_person_vehicle_fov_label",
                    self.third_person_vehicle_fov_label,
                ),
                (
                    "third_person_vehicle_fov_help",
                    self.third_person_vehicle_fov_help,
                ),
                ("section_settings", self.section_settings),
                ("unlock_fov_cap_label", self.unlock_fov_cap_label),
                ("unlock_fov_cap_help", self.unlock_fov_cap_help),
                ("update_alerts_label", self.update_alerts_label),
                ("update_alerts_help", self.update_alerts_help),
                ("warn_outdated_vise_label", self.warn_outdated_vise_label),
                ("warn_outdated_vise_help", self.warn_outdated_vise_help),
                ("section_language", self.section_language),
                ("language_label", self.language_label),
                ("language_help", self.language_help),
            ]
        }
    }

    fn assert_valid_cstr(lang: Lang, name: &str, value: &CStr) {
        let text = value
            .to_str()
            .unwrap_or_else(|e| panic!("{lang:?}.{name} is not valid UTF-8: {e}"));
        assert!(!text.trim().is_empty(), "{lang:?}.{name} is empty");
        assert!(
            !text.chars().any(char::is_control),
            "{lang:?}.{name} contains control characters: {text:?}"
        );
        assert!(
            text.len() <= 254,
            "{lang:?}.{name} exceeds 254-byte Scaleform budget ({} bytes): {text:?}",
            text.len()
        );
    }

    #[test]
    fn page_title_is_invariant_brand_name() {
        assert_eq!(PAGE_TITLE.to_str().unwrap(), "Native First Person");
    }

    #[test]
    fn every_language_has_valid_non_empty_utf8_strings_and_expected_option_counts() {
        for lang in ALL_LANGS {
            let strings = table(lang);
            for (name, value) in strings.scalar_fields() {
                assert_valid_cstr(lang, name, value);
            }
            assert_eq!(strings.language_options.len(), 14);
            assert_eq!(language_option_ptrs(lang).len(), 14);
            for (idx, value) in strings.language_options.iter().enumerate() {
                assert_valid_cstr(lang, &format!("language_options[{idx}]"), value);
                assert_eq!(language_option_ptrs(lang)[idx], value.as_ptr());
            }
        }
    }

    #[test]
    fn non_english_tables_localize_ui_fields_and_preserve_language_autonyms() {
        let en = table(Lang::En);
        let en_fields = en.scalar_fields();
        for lang in ALL_LANGS {
            if lang == Lang::En {
                continue;
            }
            let strings = table(lang);
            for ((name, value), (_, en_value)) in
                strings.scalar_fields().iter().zip(en_fields.iter())
            {
                if lang == Lang::Fr && *name == "tab_options" {
                    assert_eq!(*value, c"Options");
                    continue;
                }
                assert_ne!(
                    value, en_value,
                    "{lang:?}.{name} was not localized (matches English)"
                );
            }
            assert_ne!(
                strings.language_options[0], en.language_options[0],
                "{lang:?}.language_options[0] (Auto) was not localized"
            );
            assert_eq!(
                &strings.language_options[1..],
                &en.language_options[1..],
                "{lang:?} language autonyms diverged from canonical order"
            );
        }
    }
}
