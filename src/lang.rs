//! Langues de l'interface.
//!
//! Le texte français sert de clé : `tr("Quitter")` renvoie le texte dans la langue en cours, ou la clé
//! si elle n'est pas traduite. Les réglages enregistrés ne contiennent que des clés, jamais des traductions,
//! sauf les titres d'onglets, qui appartiennent à l'utilisateur.
//!
//! Ajouter une langue : une entrée dans `LANGUAGES`, puis une colonne dans `TEXTS`.
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;
use windows::Win32::Globalization::GetUserDefaultUILanguage;

/// (code enregistré, nom affiché, identifiant Windows de la langue)
pub const LANGUAGES: [(&str, &str, u16); 7] =
    [("fr", "Français", 0x0c), ("en", "English", 0x09), ("es", "Español", 0x0a), ("de", "Deutsch", 0x07), ("it", "Italiano", 0x10), ("pt", "Português", 0x16),
     ("zh", "简体中文", 0x04)];
const ENGLISH: usize = 1;

static CURRENT: AtomicUsize = AtomicUsize::new(0);

/// Choisit la langue ; un code vide ou inconnu suit Windows, et à défaut l'anglais.
pub fn set(code: &str) {
    let i = LANGUAGES.iter().position(|l| l.0 == code).unwrap_or_else(|| {
        let id = unsafe { GetUserDefaultUILanguage() } & 0x3ff;
        LANGUAGES.iter().position(|l| l.2 == id).unwrap_or(ENGLISH)
    });
    CURRENT.store(i, Ordering::Relaxed);
}

/// Langue en cours, sous la forme attendue par DirectWrite.
pub fn locale() -> &'static str {
    match LANGUAGES[CURRENT.load(Ordering::Relaxed)].0 {
        "zh" => "zh-cn",
        code => code,
    }
}

fn table() -> &'static HashMap<&'static str, &'static [&'static str; 7]> {
    static MAP: OnceLock<HashMap<&'static str, &'static [&'static str; 7]>> = OnceLock::new();
    MAP.get_or_init(|| TEXTS.iter().map(|r| (r[0], r)).collect())
}

pub fn tr(key: &str) -> &str {
    table().get(key).map_or(key, |r| r[CURRENT.load(Ordering::Relaxed)])
}

/// Texte à trou : `value` remplace « {} ».
pub fn trf(key: &str, value: &str) -> String {
    tr(key).replacen("{}", value, 1)
}

/// Quantité accordée : en français et en portugais, zéro est au singulier.
pub fn count(n: usize, one: &str, many: &str) -> String {
    let zero_is_one = matches!(LANGUAGES[CURRENT.load(Ordering::Relaxed)].0, "fr" | "pt");
    trf(if n == 1 || n == 0 && zero_is_one { one } else { many }, &n.to_string())
}

/// Clé, parmi `keys`, dont `text` est la traduction dans la langue en cours.
pub fn key_of(text: &str, keys: &[&'static str]) -> Option<&'static str> {
    keys.iter().copied().find(|k| tr(k) == text)
}

/// Une ligne par texte, une colonne par langue, dans l'ordre de `LANGUAGES`.
#[rustfmt::skip]
pub const TEXTS: &[[&str; 7]] = &[
    ["Zones", "Zones", "Zonas", "Zonen", "Zone", "Zonas", "分区"],
    ["Apparence", "Appearance", "Apariencia", "Darstellung", "Aspetto", "Aparência", "外观"],
    ["Skins", "Skins", "Skins", "Skins", "Skin", "Skins", "皮肤"],
    ["Comportement", "Behavior", "Comportamiento", "Verhalten", "Comportamento", "Comportamento", "行为"],
    ["Règles de rangement", "Sorting rules", "Reglas de orden", "Sortierregeln", "Regole di ordine", "Regras de organização", "整理规则"],
    ["Dispositions", "Layouts", "Disposiciones", "Layouts", "Disposizioni", "Layouts", "布局"],
    ["À propos", "About", "Acerca de", "Info", "Informazioni", "Sobre", "关于"],
    ["Réglages", "Settings", "Ajustes", "Einstellungen", "Impostazioni", "Configurações", "设置"],
    ["Langue", "Language", "Idioma", "Sprache", "Lingua", "Idioma", "语言"],
    ["Automatique (langue de Windows)", "Automatic (Windows language)", "Automático (idioma de Windows)", "Automatisch (Windows-Sprache)", "Automatica (lingua di Windows)", "Automático (idioma do Windows)", "自动（Windows 语言）"],
    ["{} élément", "{} item", "{} elemento", "{} Element", "{} elemento", "{} item", "{} 个项目"],
    ["{} éléments", "{} items", "{} elementos", "{} Elemente", "{} elementi", "{} itens", "{} 个项目"],
    ["{} zone", "{} zone", "{} zona", "{} Zone", "{} zona", "{} zona", "{} 个分区"],
    ["{} zones", "{} zones", "{} zonas", "{} Zonen", "{} zone", "{} zonas", "{} 个分区"],
    [" – reçoit les éléments non classés", " – receives unsorted items", " – recibe los elementos sin clasificar", " – nimmt nicht zugeordnete Elemente auf", " – riceve gli elementi non classificati", " – recebe os itens não classificados", " – 接收未分类的项目"],
    ["Supprimer", "Delete", "Eliminar", "Löschen", "Elimina", "Excluir", "删除"],
    ["Aucune zone pour l'instant", "No zones yet", "Aún no hay zonas", "Noch keine Zonen", "Ancora nessuna zona", "Nenhuma zona ainda", "还没有分区"],
    ["Rangez votre Bureau automatiquement ou tracez votre première zone.", "Tidy your desktop automatically or draw your first zone.", "Ordena tu escritorio automáticamente o dibuja tu primera zona.", "Räumen Sie Ihren Desktop automatisch auf oder zeichnen Sie Ihre erste Zone.", "Riordina il desktop automaticamente o disegna la tua prima zona.", "Organize sua área de trabalho automaticamente ou desenhe sua primeira zona.", "自动整理桌面，或绘制您的第一个分区。"],
    ["Ranger mon Bureau", "Tidy my desktop", "Ordenar mi escritorio", "Meinen Desktop aufräumen", "Riordina il mio desktop", "Organizar minha área de trabalho", "整理我的桌面"],
    ["Crée une zone par type d'élément, avec des onglets par usage, et y transfère les raccourcis ainsi que les fichiers, déplacés dans « Documents\\Parcelles ». Les dossiers restent sur le Bureau, sauf si vous les glissez vous-même dans une zone. La disposition actuelle est conservée dans « Dispositions ».", "Creates one zone per type of item, with tabs by use, and transfers shortcuts and files into them; files are moved to “Documents\\Parcelles”. Folders stay on the desktop unless you drag them into a zone yourself. The current layout is kept in “Layouts”.", "Crea una zona por tipo de elemento, con pestañas por uso, y transfiere allí los accesos directos y los archivos, que se mueven a «Documentos\\Parcelles». Las carpetas se quedan en el escritorio, salvo que las arrastres tú a una zona. La disposición actual se guarda en «Disposiciones».", "Erstellt pro Elementtyp eine Zone mit Tabs nach Verwendung und überträgt Verknüpfungen und Dateien dorthin; Dateien werden nach „Dokumente\\Parcelles“ verschoben. Ordner bleiben auf dem Desktop, außer Sie ziehen sie selbst in eine Zone. Das aktuelle Layout bleibt unter „Layouts“ erhalten.", "Crea una zona per tipo di elemento, con schede per uso, e vi trasferisce i collegamenti e i file, spostati in «Documenti\\Parcelles». Le cartelle restano sul desktop, a meno che non le trascini tu in una zona. La disposizione attuale viene conservata in «Disposizioni».", "Cria uma zona por tipo de item, com abas por uso, e transfere para ela os atalhos e os arquivos, movidos para “Documentos\\Parcelles”. As pastas ficam na área de trabalho, a menos que você mesmo as arraste para uma zona. O layout atual é guardado em “Layouts”.", "按项目类型创建分区，并按用途分成标签页，然后将快捷方式和文件转移进去；文件会移动到“文档\\Parcelles”。文件夹会留在桌面上，除非您自己把它们拖入分区。当前布局会保存在“布局”中。"],
    ["Ranger", "Tidy up", "Ordenar", "Aufräumen", "Riordina", "Organizar", "整理"],
    ["Tracer une zone", "Draw a zone", "Dibujar una zona", "Zone zeichnen", "Disegna una zona", "Desenhar uma zona", "绘制分区"],
    ["Dessinez-la directement sur l'écran.", "Draw it directly on the screen.", "Dibújala directamente en la pantalla.", "Zeichnen Sie sie direkt auf dem Bildschirm.", "Disegnala direttamente sullo schermo.", "Desenhe-a diretamente na tela.", "直接在屏幕上绘制。"],
    ["Tracer", "Draw", "Dibujar", "Zeichnen", "Disegna", "Desenhar", "绘制"],
    ["Afficher un dossier", "Show a folder", "Mostrar una carpeta", "Ordner anzeigen", "Mostra una cartella", "Mostrar uma pasta", "显示文件夹"],
    ["La zone montre en direct le contenu d'un dossier.", "The zone shows the live contents of a folder.", "La zona muestra en directo el contenido de una carpeta.", "Die Zone zeigt den Inhalt eines Ordners live an.", "La zona mostra in tempo reale il contenuto di una cartella.", "A zona mostra em tempo real o conteúdo de uma pasta.", "分区会实时显示文件夹的内容。"],
    ["Choisir…", "Choose…", "Elegir…", "Auswählen…", "Scegli…", "Escolher…", "选择…"],
    ["Thème", "Theme", "Tema", "Design", "Tema", "Tema", "主题"],
    ["Clair", "Light", "Claro", "Hell", "Chiaro", "Claro", "浅色"],
    ["Sombre", "Dark", "Oscuro", "Dunkel", "Scuro", "Escuro", "深色"],
    ["Couleur générale", "General color", "Color general", "Allgemeine Farbe", "Colore generale", "Cor geral", "通用颜色"],
    ["Opacité des zones", "Zone opacity", "Opacidad de las zonas", "Deckkraft der Zonen", "Opacità delle zone", "Opacidade das zonas", "分区不透明度"],
    ["Flou d'arrière-plan", "Background blur", "Desenfoque del fondo", "Hintergrundunschärfe", "Sfocatura dello sfondo", "Desfoque do fundo", "背景模糊"],
    ["Adoucit le fond d'écran derrière les zones.", "Softens the wallpaper behind the zones.", "Suaviza el fondo de pantalla detrás de las zonas.", "Macht den Bildschirmhintergrund hinter den Zonen weicher.", "Ammorbidisce lo sfondo dietro le zone.", "Suaviza o papel de parede atrás das zonas.", "柔化分区后面的壁纸。"],
    ["Taille des icônes", "Icon size", "Tamaño de los iconos", "Symbolgröße", "Dimensione delle icone", "Tamanho dos ícones", "图标大小"],
    ["Afficher les noms", "Show names", "Mostrar los nombres", "Namen anzeigen", "Mostra i nomi", "Mostrar os nomes", "显示名称"],
    ["Animations", "Animations", "Animaciones", "Animationen", "Animazioni", "Animações", "动画"],
    ["Cliquez sur un skin pour l'appliquer aussitôt à toutes les zones. L'opacité et la couleur restent réglables dans « Apparence ».", "Click a skin to apply it to all zones right away. Opacity and color can still be adjusted in “Appearance”.", "Haz clic en un skin para aplicarlo al instante a todas las zonas. La opacidad y el color se pueden ajustar en «Apariencia».", "Klicken Sie auf einen Skin, um ihn sofort auf alle Zonen anzuwenden. Deckkraft und Farbe bleiben unter „Darstellung“ einstellbar.", "Fai clic su una skin per applicarla subito a tutte le zone. Opacità e colore restano regolabili in «Aspetto».", "Clique em um skin para aplicá-lo imediatamente a todas as zonas. A opacidade e a cor continuam ajustáveis em “Aparência”.", "点击皮肤即可立即应用到所有分区。不透明度和颜色仍可在“外观”中调整。"],
    ["Habillage d'origine", "Original look", "Aspecto original", "Ursprüngliches Aussehen", "Aspetto originale", "Visual original", "原始外观"],
    ["Sobre, il suit le thème sombre ou clair.", "Simple, it follows the dark or light theme.", "Sobrio, sigue el tema oscuro o claro.", "Schlicht, folgt dem dunklen oder hellen Design.", "Sobrio, segue il tema scuro o chiaro.", "Discreto, segue o tema escuro ou claro.", "简洁，跟随深色或浅色主题。"],
    ["Actif", "Active", "Activo", "Aktiv", "Attivo", "Ativo", "使用中"],
    ["Rétablir", "Restore", "Restablecer", "Wiederherstellen", "Ripristina", "Restaurar", "恢复"],
    ["Raccourci déjà utilisé par un autre logiciel.", "Shortcut already used by another program.", "Atajo ya utilizado por otro programa.", "Tastenkürzel wird bereits von einem anderen Programm verwendet.", "Scorciatoia già usata da un altro programma.", "Atalho já usado por outro programa.", "该快捷键已被其他程序占用。"],
    ["Masquer les icônes de Windows", "Hide Windows icons", "Ocultar los iconos de Windows", "Windows-Symbole ausblenden", "Nascondi le icone di Windows", "Ocultar os ícones do Windows", "隐藏 Windows 图标"],
    ["Tout le Bureau s'affiche alors dans vos zones. Les icônes d'origine reviennent quand vous quittez Parcelles.", "The whole desktop is then shown in your zones. The original icons come back when you quit Parcelles.", "Todo el escritorio se muestra entonces en tus zonas. Los iconos originales vuelven al salir de Parcelles.", "Der gesamte Desktop wird dann in Ihren Zonen angezeigt. Die ursprünglichen Symbole kehren zurück, wenn Sie Parcelles beenden.", "Tutto il desktop viene mostrato nelle zone. Le icone originali tornano quando esci da Parcelles.", "Toda a área de trabalho aparece então nas suas zonas. Os ícones originais voltam quando você sai do Parcelles.", "整个桌面将显示在您的分区中。退出 Parcelles 后，原来的图标会恢复。"],
    ["Double-clic sur le Bureau", "Double-click on the desktop", "Doble clic en el escritorio", "Doppelklick auf den Desktop", "Doppio clic sul desktop", "Clique duplo na área de trabalho", "双击桌面"],
    ["Masque ou réaffiche toutes les zones.", "Hides or shows all zones.", "Oculta o muestra todas las zonas.", "Blendet alle Zonen aus oder ein.", "Nasconde o mostra tutte le zone.", "Oculta ou mostra todas as zonas.", "隐藏或重新显示所有分区。"],
    ["Déplier au survol", "Expand on hover", "Desplegar al pasar el ratón", "Beim Überfahren aufklappen", "Espandi al passaggio del mouse", "Expandir ao passar o mouse", "悬停时展开"],
    ["Une zone repliée s'ouvre quand la souris passe dessus.", "A collapsed zone opens when the mouse moves over it.", "Una zona plegada se abre al pasar el ratón por encima.", "Eine eingeklappte Zone öffnet sich, wenn die Maus darüberfährt.", "Una zona ridotta si apre quando il mouse ci passa sopra.", "Uma zona recolhida se abre quando o mouse passa sobre ela.", "鼠标移到折叠的分区上时，分区会展开。"],
    ["Aimanter les zones", "Snap zones", "Imantar las zonas", "Zonen einrasten", "Aggancia le zone", "Alinhar as zonas", "分区吸附"],
    ["Aligne les bords pendant le déplacement.", "Aligns edges while moving.", "Alinea los bordes al mover.", "Richtet die Kanten beim Verschieben aus.", "Allinea i bordi durante lo spostamento.", "Alinha as bordas ao mover.", "移动时自动对齐边缘。"],
    ["Lancer au démarrage de Windows", "Start with Windows", "Iniciar con Windows", "Mit Windows starten", "Avvia con Windows", "Iniciar com o Windows", "随 Windows 启动"],
    ["Zones au premier plan", "Zones on top", "Zonas en primer plano", "Zonen im Vordergrund", "Zone in primo piano", "Zonas em primeiro plano", "分区置顶"],
    ["Masquer ou afficher les zones", "Hide or show the zones", "Ocultar o mostrar las zonas", "Zonen aus- oder einblenden", "Nascondi o mostra le zone", "Ocultar ou mostrar as zonas", "隐藏或显示分区"],
    ["Zone supprimée", "Deleted zone", "Zona eliminada", "Gelöschte Zone", "Zona eliminata", "Zona excluída", "分区已删除"],
    ["Vers « {} »", "To “{}”", "A «{}»", "Nach „{}“", "Verso «{}»", "Para “{}”", "移到“{}”"],
    ["Monter", "Move up", "Subir", "Nach oben", "Su", "Subir", "上移"],
    ["Aucune règle", "No rules", "Ninguna regla", "Keine Regeln", "Nessuna regola", "Nenhuma regra", "没有规则"],
    ["Créez d'abord une zone.", "Create a zone first.", "Crea primero una zona.", "Erstellen Sie zuerst eine Zone.", "Crea prima una zona.", "Crie uma zona primeiro.", "请先创建一个分区。"],
    ["Ajoutez-en une ci-dessous.", "Add one below.", "Añade una a continuación.", "Fügen Sie unten eine hinzu.", "Aggiungine una qui sotto.", "Adicione uma abaixo.", "请在下方添加一条。"],
    ["Motif personnalisé", "Custom pattern", "Patrón propio", "Eigenes Muster", "Modello personale", "Padrão próprio", "自定义模式"],
    ["Motif", "Pattern", "Patrón", "Muster", "Modello", "Padrão", "模式"],
    ["Noms acceptés, séparés par des points-virgules (* et ? autorisés)", "Accepted names, separated by semicolons (* and ? allowed)", "Nombres aceptados, separados por punto y coma (se admiten * y ?)", "Zulässige Namen, durch Semikolon getrennt (* und ? erlaubt)", "Nomi accettati, separati da punto e virgola (* e ? ammessi)", "Nomes aceitos, separados por ponto e vírgula (* e ? permitidos)", "接受的名称，用分号分隔（可使用 * 和 ?）"],
    ["Aucune zone", "No zone", "Ninguna zona", "Keine Zone", "Nessuna zona", "Nenhuma zona", "没有分区"],
    ["Les nouveaux éléments du Bureau rejoignent la zone de la première règle qui leur correspond.", "New desktop items go to the zone of the first rule that matches them.", "Los nuevos elementos del escritorio van a la zona de la primera regla que les corresponde.", "Neue Desktop-Elemente kommen in die Zone der ersten passenden Regel.", "I nuovi elementi del desktop vanno nella zona della prima regola corrispondente.", "Os novos itens da área de trabalho vão para a zona da primeira regra correspondente.", "桌面上的新项目会进入第一条匹配规则对应的分区。"],
    ["Nouvelle règle", "New rule", "Nueva regla", "Neue Regel", "Nuova regola", "Nova regra", "新规则"],
    ["Type d'élément, puis zone de destination.", "Type of item, then destination zone.", "Tipo de elemento y zona de destino.", "Elementtyp, dann Zielzone.", "Tipo di elemento, poi zona di destinazione.", "Tipo de item e zona de destino.", "先选项目类型，再选目标分区。"],
    ["Ajouter", "Add", "Añadir", "Hinzufügen", "Aggiungi", "Adicionar", "添加"],
    ["Appliquer aux éléments présents", "Apply to existing items", "Aplicar a los elementos presentes", "Auf vorhandene Elemente anwenden", "Applica agli elementi presenti", "Aplicar aos itens existentes", "应用到现有项目"],
    ["Range à nouveau tout le Bureau selon les règles.", "Sorts the whole desktop again using the rules.", "Vuelve a ordenar todo el escritorio según las reglas.", "Sortiert den gesamten Desktop erneut nach den Regeln.", "Riordina tutto il desktop secondo le regole.", "Reorganiza toda a área de trabalho conforme as regras.", "按规则重新整理整个桌面。"],
    ["Appliquer", "Apply", "Aplicar", "Anwenden", "Applica", "Aplicar", "应用"],
    [" – automatique", " – automatic", " – automática", " – automatisch", " – automatica", " – automático", " – 自动"],
    ["Restaurer", "Restore", "Restaurar", "Wiederherstellen", "Ripristina", "Restaurar", "还原"],
    ["Supprimer la disposition « {} » ?", "Delete the layout “{}”?", "¿Eliminar la disposición «{}»?", "Layout „{}“ löschen?", "Eliminare la disposizione «{}»?", "Excluir o layout “{}”?", "删除布局“{}”？"],
    ["Aucune disposition enregistrée", "No saved layouts", "Ninguna disposición guardada", "Keine gespeicherten Layouts", "Nessuna disposizione salvata", "Nenhum layout salvo", "没有已保存的布局"],
    ["Enregistrer la disposition actuelle", "Save the current layout", "Guardar la disposición actual", "Aktuelles Layout speichern", "Salva la disposizione attuale", "Salvar o layout atual", "保存当前布局"],
    ["Zones, onglets, contenus et règles.", "Zones, tabs, contents and rules.", "Zonas, pestañas, contenidos y reglas.", "Zonen, Tabs, Inhalte und Regeln.", "Zone, schede, contenuti e regole.", "Zonas, abas, conteúdos e regras.", "分区、标签页、内容和规则。"],
    ["Enregistrer…", "Save…", "Guardar…", "Speichern…", "Salva…", "Salvar…", "保存…"],
    ["Enregistrer la disposition", "Save the layout", "Guardar la disposición", "Layout speichern", "Salva la disposizione", "Salvar o layout", "保存布局"],
    ["Nom", "Name", "Nombre", "Name", "Nome", "Nome", "名称"],
    ["Ma disposition", "My layout", "Mi disposición", "Mein Layout", "La mia disposizione", "Meu layout", "我的布局"],
    ["Version du {}", "Version of {}", "Versión del {}", "Version vom {}", "Versione del {}", "Versão de {}", "版本日期：{}"],
    ["Raccourcis et fichiers", "Shortcuts and files", "Accesos directos y archivos", "Verknüpfungen und Dateien", "Collegamenti e file", "Atalhos e arquivos", "快捷方式和文件"],
    ["Ce que vous placez dans une zone quitte le Bureau et y revient quand la zone est supprimée. Fichiers et dossiers sont gardés dans « Documents\\Parcelles ». Une règle ne déplace jamais un dossier.", "What you put in a zone leaves the desktop and comes back when the zone is deleted. Files and folders are kept in “Documents\\Parcelles”. A rule never moves a folder.", "Lo que pones en una zona sale del escritorio y vuelve cuando se elimina la zona. Los archivos y carpetas se guardan en «Documentos\\Parcelles». Una regla nunca mueve una carpeta.", "Was Sie in eine Zone legen, verlässt den Desktop und kehrt zurück, wenn die Zone gelöscht wird. Dateien und Ordner liegen in „Dokumente\\Parcelles“. Eine Regel verschiebt nie einen Ordner.", "Ciò che metti in una zona lascia il desktop e vi ritorna quando la zona viene eliminata. File e cartelle sono conservati in «Documenti\\Parcelles». Una regola non sposta mai una cartella.", "O que você coloca em uma zona sai da área de trabalho e volta quando a zona é excluída. Arquivos e pastas ficam em “Documentos\\Parcelles”. Uma regra nunca move uma pasta.", "放入分区的内容会离开桌面，删除分区后会回到桌面。文件和文件夹保存在“文档\\Parcelles”中。规则绝不会移动文件夹。"],
    ["Quitter Parcelles", "Quit Parcelles", "Salir de Parcelles", "Parcelles beenden", "Esci da Parcelles", "Sair do Parcelles", "退出 Parcelles"],
    ["Les icônes de Windows sont rétablies.", "Windows icons are restored.", "Se restablecen los iconos de Windows.", "Die Windows-Symbole werden wiederhergestellt.", "Le icone di Windows vengono ripristinate.", "Os ícones do Windows são restaurados.", "Windows 图标会恢复显示。"],
    ["Quitter", "Quit", "Salir", "Beenden", "Esci", "Sair", "退出"],
    ["Manuel", "Manual", "Manual", "Manuell", "Manuale", "Manual", "手动"],
    ["Type", "Type", "Tipo", "Typ", "Tipo", "Tipo", "类型"],
    ["Date de modification", "Date modified", "Fecha de modificación", "Änderungsdatum", "Data di modifica", "Data de modificação", "修改日期"],
    ["Taille", "Size", "Tamaño", "Größe", "Dimensione", "Tamanho", "大小"],
    ["Impossible d'enregistrer la configuration : {}", "Could not save the configuration: {}", "No se pudo guardar la configuración: {}", "Konfiguration konnte nicht gespeichert werden: {}", "Impossibile salvare la configurazione: {}", "Não foi possível salvar a configuração: {}", "无法保存配置：{}"],
    ["Ces éléments, protégés par Windows ou ouverts dans un logiciel, restent aussi sur le Bureau : {}.", "These items, protected by Windows or open in a program, also stay on the desktop: {}.", "Estos elementos, protegidos por Windows o abiertos en un programa, siguen también en el escritorio: {}.", "Diese Elemente sind von Windows geschützt oder in einem Programm geöffnet und bleiben auch auf dem Desktop: {}.", "Questi elementi, protetti da Windows o aperti in un programma, restano anche sul desktop: {}.", "Estes itens, protegidos pelo Windows ou abertos em um programa, também permanecem na área de trabalho: {}.", "以下项目受 Windows 保护或正被程序打开，因此仍保留在桌面上：{}。"],
    ["Avant rangement automatique", "Before automatic tidying", "Antes del orden automático", "Vor dem automatischen Aufräumen", "Prima del riordino automatico", "Antes da organização automática", "自动整理之前"],
    ["Avant application des règles", "Before applying the rules", "Antes de aplicar las reglas", "Vor dem Anwenden der Regeln", "Prima di applicare le regole", "Antes de aplicar as regras", "应用规则之前"],
    ["Avant restauration", "Before restoring", "Antes de restaurar", "Vor der Wiederherstellung", "Prima del ripristino", "Antes da restauração", "还原之前"],
    ["Impossible d'ouvrir « {} ».", "Could not open “{}”.", "No se pudo abrir «{}».", "„{}“ konnte nicht geöffnet werden.", "Impossibile aprire «{}».", "Não foi possível abrir “{}”.", "无法打开“{}”。"],
    ["caractère interdit dans le nom", "forbidden character in the name", "carácter no permitido en el nombre", "unzulässiges Zeichen im Namen", "carattere non consentito nel nome", "caractere não permitido no nome", "名称中含有不允许的字符"],
    ["ce nom est déjà utilisé", "this name is already in use", "ese nombre ya está en uso", "dieser Name wird bereits verwendet", "questo nome è già in uso", "este nome já está em uso", "该名称已被使用"],
    ["Supprimer « {} » ?", "Delete “{}”?", "¿Eliminar «{}»?", "„{}“ löschen?", "Eliminare «{}»?", "Excluir “{}”?", "删除“{}”？"],
    ["Aucun fichier n'est effacé.", "No files are erased.", "No se borra ningún archivo.", "Es werden keine Dateien gelöscht.", "Nessun file viene cancellato.", "Nenhum arquivo é apagado.", "不会删除任何文件。"],
    ["Ses éléments rejoindront une autre zone.", "Its items will move to another zone.", "Sus elementos pasarán a otra zona.", "Die Elemente kommen in eine andere Zone.", "I suoi elementi passeranno in un'altra zona.", "Seus itens irão para outra zona.", "其中的项目将移到另一个分区。"],
    ["Ce qui a quitté le Bureau y revient.", "Whatever left the desktop comes back to it.", "Lo que salió del escritorio vuelve a él.", "Was den Desktop verlassen hat, kehrt dorthin zurück.", "Ciò che ha lasciato il desktop vi ritorna.", "O que saiu da área de trabalho volta para ela.", "离开桌面的内容会回到桌面。"],
    ["Renommer", "Rename", "Cambiar nombre", "Umbenennen", "Rinomina", "Renomear", "重命名"],
    ["Renommer…", "Rename…", "Cambiar nombre…", "Umbenennen…", "Rinomina…", "Renomear…", "重命名…"],
    ["Nouveau nom", "New name", "Nuevo nombre", "Neuer Name", "Nuovo nome", "Novo nome", "新名称"],
    ["Tracer une zone…", "Draw a zone…", "Dibujar una zona…", "Zone zeichnen…", "Disegna una zona…", "Desenhar uma zona…", "绘制分区…"],
    ["Afficher un dossier dans une zone…", "Show a folder in a zone…", "Mostrar una carpeta en una zona…", "Ordner in einer Zone anzeigen…", "Mostra una cartella in una zona…", "Mostrar uma pasta em uma zona…", "在分区中显示文件夹…"],
    ["Masquer les zones", "Hide the zones", "Ocultar las zonas", "Zonen ausblenden", "Nascondi le zone", "Ocultar as zonas", "隐藏分区"],
    ["Réglages…", "Settings…", "Ajustes…", "Einstellungen…", "Impostazioni…", "Configurações…", "设置…"],
    ["Ouvrir dans l'Explorateur", "Open in Explorer", "Abrir en el Explorador", "Im Explorer öffnen", "Apri in Esplora file", "Abrir no Explorador", "在资源管理器中打开"],
    ["Affichage", "View", "Vista", "Ansicht", "Visualizza", "Exibição", "视图"],
    ["Icônes", "Icons", "Iconos", "Symbole", "Icone", "Ícones", "图标"],
    ["Liste", "List", "Lista", "Liste", "Elenco", "Lista", "列表"],
    ["Trier par", "Sort by", "Ordenar por", "Sortieren nach", "Ordina per", "Ordenar por", "排序方式"],
    ["Couleur", "Color", "Color", "Farbe", "Colore", "Cor", "颜色"],
    ["Verrouiller la position", "Lock position", "Bloquear la posición", "Position sperren", "Blocca la posizione", "Bloquear a posição", "锁定位置"],
    ["Recevoir les éléments non classés", "Receive unsorted items", "Recibir los elementos sin clasificar", "Nicht zugeordnete Elemente aufnehmen", "Ricevi gli elementi non classificati", "Receber os itens não classificados", "接收未分类的项目"],
    ["Ajouter un onglet…", "Add a tab…", "Añadir una pestaña…", "Tab hinzufügen…", "Aggiungi una scheda…", "Adicionar uma aba…", "添加标签页…"],
    ["Nouvel onglet", "New tab", "Nueva pestaña", "Neuer Tab", "Nuova scheda", "Nova aba", "新标签页"],
    ["Nom de l'onglet", "Tab name", "Nombre de la pestaña", "Name des Tabs", "Nome della scheda", "Nome da aba", "标签页名称"],
    ["Ajouter un dossier en onglet…", "Add a folder as a tab…", "Añadir una carpeta como pestaña…", "Ordner als Tab hinzufügen…", "Aggiungi una cartella come scheda…", "Adicionar uma pasta como aba…", "将文件夹添加为标签页…"],
    ["Fusionner avec", "Merge with", "Fusionar con", "Zusammenführen mit", "Unisci con", "Mesclar com", "与以下分区合并"],
    ["Détacher cet onglet", "Detach this tab", "Separar esta pestaña", "Diesen Tab ablösen", "Stacca questa scheda", "Destacar esta aba", "分离此标签页"],
    ["Tracer une nouvelle zone…", "Draw a new zone…", "Dibujar una nueva zona…", "Neue Zone zeichnen…", "Disegna una nuova zona…", "Desenhar uma nova zona…", "绘制新分区…"],
    ["Supprimer cet onglet…", "Delete this tab…", "Eliminar esta pestaña…", "Diesen Tab löschen…", "Elimina questa scheda…", "Excluir esta aba…", "删除此标签页…"],
    ["Supprimer la zone…", "Delete the zone…", "Eliminar la zona…", "Zone löschen…", "Elimina la zona…", "Excluir a zona…", "删除分区…"],
    ["Ouvrir", "Open", "Abrir", "Öffnen", "Apri", "Abrir", "打开"],
    ["Vider la corbeille…", "Empty the Recycle Bin…", "Vaciar la papelera…", "Papierkorb leeren…", "Svuota il cestino…", "Esvaziar a lixeira…", "清空回收站…"],
    ["Exécuter en tant qu'administrateur", "Run as administrator", "Ejecutar como administrador", "Als Administrator ausführen", "Esegui come amministratore", "Executar como administrador", "以管理员身份运行"],
    ["Afficher dans l'Explorateur", "Show in Explorer", "Mostrar en el Explorador", "Im Explorer anzeigen", "Mostra in Esplora file", "Mostrar no Explorador", "在资源管理器中显示"],
    ["Ranger dans", "Move to", "Mover a", "Verschieben nach", "Sposta in", "Mover para", "移动到"],
    ["Remettre sur le Bureau", "Put back on the desktop", "Devolver al escritorio", "Zurück auf den Desktop", "Rimetti sul desktop", "Devolver à área de trabalho", "放回桌面"],
    ["Retirer de la zone", "Remove from the zone", "Quitar de la zona", "Aus der Zone entfernen", "Rimuovi dalla zona", "Remover da zona", "从分区中移除"],
    ["Copier le chemin", "Copy path", "Copiar la ruta", "Pfad kopieren", "Copia il percorso", "Copiar o caminho", "复制路径"],
    ["Renommage impossible : {}.", "Could not rename: {}.", "No se pudo cambiar el nombre: {}.", "Umbenennen nicht möglich: {}.", "Impossibile rinominare: {}.", "Não foi possível renomear: {}.", "无法重命名：{}。"],
    ["Mettre à la corbeille", "Move to the Recycle Bin", "Mover a la papelera", "In den Papierkorb", "Sposta nel cestino", "Mover para a lixeira", "移到回收站"],
    ["Propriétés", "Properties", "Propiedades", "Eigenschaften", "Proprietà", "Propriedades", "属性"],
    ["Annuler", "Cancel", "Cancelar", "Abbrechen", "Annulla", "Cancelar", "取消"],
    ["Valider", "OK", "Aceptar", "OK", "OK", "OK", "确定"],
    ["Fermer", "Close", "Cerrar", "Schließen", "Chiudi", "Fechar", "关闭"],
    ["Tracez la zone en maintenant le bouton gauche. Échap pour annuler.", "Draw the zone while holding the left button. Esc to cancel.", "Dibuja la zona manteniendo pulsado el botón izquierdo. Esc para cancelar.", "Zeichnen Sie die Zone mit gedrückter linker Maustaste. Esc zum Abbrechen.", "Disegna la zona tenendo premuto il pulsante sinistro. Esc per annullare.", "Desenhe a zona mantendo o botão esquerdo pressionado. Esc para cancelar.", "按住鼠标左键绘制分区。按 Esc 取消。"],
    ["Nouvelle zone", "New zone", "Nueva zona", "Neue Zone", "Nuova zona", "Nova zona", "新分区"],
    ["Nom de la zone", "Zone name", "Nombre de la zona", "Name der Zone", "Nome della zona", "Nome da zona", "分区名称"],
    ["Dossier vide ou inaccessible", "Folder empty or unavailable", "Carpeta vacía o inaccesible", "Ordner leer oder nicht verfügbar", "Cartella vuota o non accessibile", "Pasta vazia ou inacessível", "文件夹为空或无法访问"],
    ["Glissez ici des fichiers, des dossiers ou des raccourcis", "Drag files, folders or shortcuts here", "Arrastra aquí archivos, carpetas o accesos directos", "Ziehen Sie Dateien, Ordner oder Verknüpfungen hierher", "Trascina qui file, cartelle o collegamenti", "Arraste arquivos, pastas ou atalhos para cá", "将文件、文件夹或快捷方式拖到这里"],
    ["Dossier à afficher", "Folder to show", "Carpeta que mostrar", "Anzuzeigender Ordner", "Cartella da mostrare", "Pasta a mostrar", "要显示的文件夹"],
    ["Dossiers", "Folders", "Carpetas", "Ordner", "Cartelle", "Pastas", "文件夹"],
    ["Raccourcis et programmes", "Shortcuts and programs", "Accesos directos y programas", "Verknüpfungen und Programme", "Collegamenti e programmi", "Atalhos e programas", "快捷方式和程序"],
    ["Documents", "Documents", "Documentos", "Dokumente", "Documenti", "Documentos", "文档"],
    ["Images", "Pictures", "Imágenes", "Bilder", "Immagini", "Imagens", "图片"],
    ["Audio et vidéo", "Audio and video", "Audio y vídeo", "Audio und Video", "Audio e video", "Áudio e vídeo", "音频和视频"],
    ["Archives", "Archives", "Comprimidos", "Archive", "Archivi", "Compactados", "压缩包"],
    ["Autres", "Other", "Otros", "Andere", "Altri", "Outros", "其他"],
    ["PDF", "PDF", "PDF", "PDF", "PDF", "PDF", "PDF"],
    ["Tableurs", "Spreadsheets", "Hojas de cálculo", "Tabellen", "Fogli di calcolo", "Planilhas", "表格"],
    ["Textes", "Text", "Textos", "Texte", "Testi", "Textos", "文本"],
    ["Présentations", "Presentations", "Presentaciones", "Präsentationen", "Presentazioni", "Apresentações", "演示文稿"],
    ["Jeux", "Games", "Juegos", "Spiele", "Giochi", "Jogos", "游戏"],
    ["Dev et IA", "Dev and AI", "Dev e IA", "Dev und KI", "Dev e IA", "Dev e IA", "开发与 AI"],
    ["Internet", "Internet", "Internet", "Internet", "Internet", "Internet", "互联网"],
    ["Multimédia", "Multimedia", "Multimedia", "Multimedia", "Multimedia", "Multimídia", "多媒体"],
    ["Bureautique", "Office", "Ofimática", "Büro", "Ufficio", "Escritório", "办公"],
    ["Système", "System", "Sistema", "System", "Sistema", "Sistema", "系统"],
    ["Sites web", "Websites", "Sitios web", "Webseiten", "Siti web", "Sites", "网站"],
    ["Applications", "Apps", "Aplicaciones", "Apps", "Applicazioni", "Aplicativos", "应用"],
    ["Autres documents", "Other documents", "Otros documentos", "Andere Dokumente", "Altri documenti", "Outros documentos", "其他文档"],
    ["Non classés", "Unsorted", "Sin clasificar", "Nicht zugeordnet", "Non classificati", "Não classificados", "未分类"],
    ["Corbeille", "Recycle Bin", "Papelera de reciclaje", "Papierkorb", "Cestino", "Lixeira", "回收站"],
    ["Ce PC", "This PC", "Este equipo", "Dieser PC", "Questo PC", "Este Computador", "此电脑"],
    ["Dossier personnel", "Personal folder", "Carpeta personal", "Persönlicher Ordner", "Cartella personale", "Pasta pessoal", "个人文件夹"],
    ["Réseau", "Network", "Red", "Netzwerk", "Rete", "Rede", "网络"],
    ["Panneau de configuration", "Control Panel", "Panel de control", "Systemsteuerung", "Pannello di controllo", "Painel de Controle", "控制面板"],
    ["Mousse", "Moss", "Musgo", "Moos", "Muschio", "Musgo", "苔藓绿"],
    ["Lagune", "Lagoon", "Laguna", "Lagune", "Laguna", "Lagoa", "潟湖青"],
    ["Ciel", "Sky", "Cielo", "Himmel", "Cielo", "Céu", "天空蓝"],
    ["Lavande", "Lavender", "Lavanda", "Lavendel", "Lavanda", "Lavanda", "薰衣草紫"],
    ["Rose", "Pink", "Rosa", "Rosa", "Rosa", "Rosa", "粉色"],
    ["Brique", "Brick", "Ladrillo", "Ziegel", "Mattone", "Tijolo", "砖红"],
    ["Ocre", "Ochre", "Ocre", "Ocker", "Ocra", "Ocre", "赭黄"],
    ["Pierre", "Stone", "Piedra", "Stein", "Pietra", "Pedra", "石灰"],
    ["Moderne", "Modern", "Moderno", "Modern", "Moderno", "Moderno", "现代"],
    ["Fluo", "Neon", "Neón", "Neon", "Fluo", "Neon", "荧光"],
    ["Classique", "Classic", "Clásico", "Klassisch", "Classico", "Clássico", "经典"],
    ["Old school", "Old school", "Old school", "Old School", "Old school", "Old school", "复古"],
    ["Fantaisie", "Fantasy", "Fantasía", "Fantasie", "Fantasia", "Fantasia", "奇趣"],
    ["Notes", "Notes", "Notas", "Notizen", "Note", "Notas", "便笺"],
    ["Photos", "Photos", "Fotos", "Fotos", "Foto", "Fotos", "照片"],
    ["Verre fumé", "Smoked glass", "Vidrio ahumado", "Rauchglas", "Vetro fumé", "Vidro fumê", "烟熏玻璃"],
    ["Verre givré", "Frosted glass", "Vidrio esmerilado", "Milchglas", "Vetro satinato", "Vidro fosco", "磨砂玻璃"],
    ["Minuit", "Midnight", "Medianoche", "Mitternacht", "Mezzanotte", "Meia-noite", "午夜"],
    ["Graphite", "Graphite", "Grafito", "Graphit", "Grafite", "Grafite", "石墨"],
    ["Papier blanc", "White paper", "Papel blanco", "Weißes Papier", "Carta bianca", "Papel branco", "白纸"],
    ["Nordique", "Nordic", "Nórdico", "Nordisch", "Nordico", "Nórdico", "北欧"],
    ["Aurore", "Aurora", "Aurora", "Polarlicht", "Aurora", "Aurora", "极光"],
    ["Pêche", "Peach", "Melocotón", "Pfirsich", "Pesca", "Pêssego", "蜜桃"],
    ["Néo-brutal", "Neo-brutal", "Neobrutal", "Neobrutal", "Neo-brutal", "Neobrutal", "新粗野"],
    ["Monochrome", "Monochrome", "Monocromo", "Monochrom", "Monocromo", "Monocromático", "单色"],
    ["Cyberpunk", "Cyberpunk", "Cyberpunk", "Cyberpunk", "Cyberpunk", "Cyberpunk", "赛博朋克"],
    ["Néon cyan", "Cyan neon", "Neón cian", "Neon-Cyan", "Neon ciano", "Neon ciano", "霓虹青"],
    ["Néon rose", "Pink neon", "Neón rosa", "Neon-Pink", "Neon rosa", "Neon rosa", "霓虹粉"],
    ["Vert acide", "Acid green", "Verde ácido", "Giftgrün", "Verde acido", "Verde ácido", "酸性绿"],
    ["Orange électrique", "Electric orange", "Naranja eléctrico", "Elektro-Orange", "Arancio elettrico", "Laranja elétrico", "电光橙"],
    ["Ultraviolet", "Ultraviolet", "Ultravioleta", "Ultraviolett", "Ultravioletto", "Ultravioleta", "紫外线"],
    ["Synthwave", "Synthwave", "Synthwave", "Synthwave", "Synthwave", "Synthwave", "合成波"],
    ["Grille laser", "Laser grid", "Rejilla láser", "Lasergitter", "Griglia laser", "Grade laser", "激光网格"],
    ["Surligneur", "Highlighter", "Subrayador", "Textmarker", "Evidenziatore", "Marca-texto", "荧光笔"],
    ["Rave", "Rave", "Rave", "Rave", "Rave", "Rave", "锐舞"],
    ["Ardoise", "Slate", "Pizarra", "Schiefer", "Ardesia", "Ardósia", "板岩"],
    ["Ivoire", "Ivory", "Marfil", "Elfenbein", "Avorio", "Marfim", "象牙"],
    ["Acajou", "Mahogany", "Caoba", "Mahagoni", "Mogano", "Mogno", "桃花心木"],
    ["Bordeaux et or", "Burgundy and gold", "Burdeos y oro", "Bordeaux und Gold", "Bordeaux e oro", "Bordô e ouro", "酒红与金"],
    ["Bleu marine", "Navy blue", "Azul marino", "Marineblau", "Blu navy", "Azul-marinho", "海军蓝"],
    ["Vert anglais", "British green", "Verde inglés", "Englischgrün", "Verde inglese", "Verde inglês", "英伦绿"],
    ["Journal", "Newspaper", "Periódico", "Zeitung", "Giornale", "Jornal", "报纸"],
    ["Bureau gris", "Gray desk", "Escritorio gris", "Grauer Desktop", "Desktop grigio", "Mesa cinza", "灰色桌面"],
    ["Cuir", "Leather", "Cuero", "Leder", "Cuoio", "Couro", "皮革"],
    ["Aluminium", "Aluminum", "Aluminio", "Aluminium", "Alluminio", "Alumínio", "铝"],
    ["Bureau 95", "Desktop 95", "Escritorio 95", "Desktop 95", "Desktop 95", "Desktop 95", "桌面 95"],
    ["Bureau 98", "Desktop 98", "Escritorio 98", "Desktop 98", "Desktop 98", "Desktop 98", "桌面 98"],
    ["Luna bleue", "Blue Luna", "Luna azul", "Luna Blau", "Luna blu", "Luna azul", "蓝色 Luna"],
    ["Luna olive", "Olive Luna", "Luna oliva", "Luna Oliv", "Luna oliva", "Luna oliva", "橄榄 Luna"],
    ["Aqua", "Aqua", "Aqua", "Aqua", "Aqua", "Aqua", "Aqua"],
    ["Platine", "Platinum", "Platino", "Platin", "Platino", "Platina", "白金"],
    ["Bitmap noir et blanc", "Black & white bitmap", "Bitmap blanco y negro", "Bitmap Schwarz-Weiß", "Bitmap bianco e nero", "Bitmap preto e branco", "黑白位图"],
    ["Workbench", "Workbench", "Workbench", "Workbench", "Workbench", "Workbench", "Workbench"],
    ["Phosphore vert", "Green phosphor", "Fósforo verde", "Grüner Phosphor", "Fosforo verde", "Fósforo verde", "绿色荧光屏"],
    ["Phosphore ambre", "Amber phosphor", "Fósforo ámbar", "Bernstein-Phosphor", "Fosforo ambra", "Fósforo âmbar", "琥珀荧光屏"],
    ["Commandant bleu", "Blue Commander", "Comandante azul", "Blauer Commander", "Comandante blu", "Comandante azul", "蓝色指挥官"],
    ["Console portable", "Handheld console", "Consola portátil", "Handheld-Konsole", "Console portatile", "Console portátil", "掌上游戏机"],
    ["Bande dessinée", "Comic book", "Cómic", "Comic", "Fumetto", "Quadrinhos", "漫画"],
    ["Cahier d'écolier", "School notebook", "Cuaderno escolar", "Schulheft", "Quaderno di scuola", "Caderno escolar", "学生练习本"],
    ["Tableau noir", "Blackboard", "Pizarra de clase", "Schultafel", "Lavagna", "Quadro-negro", "黑板"],
    ["Plan d'architecte", "Blueprint", "Plano de arquitecto", "Blaupause", "Progetto d'architetto", "Planta de arquiteto", "建筑蓝图"],
    ["Nuit étoilée", "Starry night", "Noche estrellada", "Sternennacht", "Notte stellata", "Noite estrelada", "星空"],
    ["Océan", "Ocean", "Océano", "Ozean", "Oceano", "Oceano", "海洋"],
    ["Forêt", "Forest", "Bosque", "Wald", "Foresta", "Floresta", "森林"],
    ["Bonbon", "Candy", "Caramelo", "Bonbon", "Caramella", "Doce", "糖果"],
];
