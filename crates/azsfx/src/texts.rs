//! The self-extractor's few sentences, in the seven languages of Astra Zip.
//! It runs on PCs without Astra Zip, so it follows Windows' own language.

pub struct T {
    pub no_exe: &'static str,
    pub damaged: &'static str,
    pub password: &'static str,
    /// {name} {files} {size} {dest}
    pub question: &'static str,
    pub pick: &'static str,
    /// {name}
    pub extracting: &'static str,
    /// {files} {dest}
    pub done: &'static str,
    pub warnings: &'static str,
    pub open_folder: &'static str,
    pub failed: &'static str,
    pub cancel: &'static str,
    pub files: &'static str,
}

pub const ES: T = T {
    no_exe: "No se encuentra el propio programa:",
    damaged: "Este autoextraíble está dañado o incompleto.",
    password: "Este archivo tiene contraseña. Ábrelo con Astra Zip o 7-Zip.",
    question: "Extraer «{name}» ({files} archivos, {size}) en:\n\n{dest}\n\nSí: extraer ahí · No: elegir otra carpeta · Cancelar: salir",
    pick: "¿Dónde quieres extraer los archivos?",
    extracting: "Extrayendo «{name}»…",
    done: "Listo: {files} archivos en\n{dest}",
    warnings: "Avisos:",
    open_folder: "¿Abrir la carpeta?",
    failed: "No se pudo extraer.",
    cancel: "Cancelar",
    files: "archivos",
};

pub const EN: T = T {
    no_exe: "Can't find this program itself:",
    damaged: "This self-extracting archive is damaged or incomplete.",
    password: "This archive has a password. Open it with Astra Zip or 7-Zip.",
    question: "Extract “{name}” ({files} files, {size}) to:\n\n{dest}\n\nYes: extract there · No: choose another folder · Cancel: quit",
    pick: "Where do you want to extract the files?",
    extracting: "Extracting “{name}”…",
    done: "Done: {files} files in\n{dest}",
    warnings: "Warnings:",
    open_folder: "Open the folder?",
    failed: "Could not extract.",
    cancel: "Cancel",
    files: "files",
};

pub const CA: T = T {
    no_exe: "No es troba el mateix programa:",
    damaged: "Aquest autoextraïble està malmès o incomplet.",
    password: "Aquest arxiu té contrasenya. Obre'l amb Astra Zip o 7-Zip.",
    question: "Extreure «{name}» ({files} arxius, {size}) a:\n\n{dest}\n\nSí: extreure-ho allà · No: triar una altra carpeta · Cancel·la: sortir",
    pick: "On vols extreure els arxius?",
    extracting: "Extraient «{name}»…",
    done: "Fet: {files} arxius a\n{dest}",
    warnings: "Avisos:",
    open_folder: "Obrir la carpeta?",
    failed: "No s'ha pogut extreure.",
    cancel: "Cancel·la",
    files: "arxius",
};

pub const FR: T = T {
    no_exe: "Impossible de trouver ce programme :",
    damaged: "Cette archive auto-extractible est endommagée ou incomplète.",
    password: "Cette archive a un mot de passe. Ouvrez-la avec Astra Zip ou 7-Zip.",
    question: "Extraire « {name} » ({files} fichiers, {size}) dans :\n\n{dest}\n\nOui : extraire ici · Non : choisir un autre dossier · Annuler : quitter",
    pick: "Où voulez-vous extraire les fichiers ?",
    extracting: "Extraction de « {name} »…",
    done: "Terminé : {files} fichiers dans\n{dest}",
    warnings: "Avertissements :",
    open_folder: "Ouvrir le dossier ?",
    failed: "Extraction impossible.",
    cancel: "Annuler",
    files: "fichiers",
};

pub const DE: T = T {
    no_exe: "Dieses Programm wurde nicht gefunden:",
    damaged: "Dieses selbstentpackende Archiv ist beschädigt oder unvollständig.",
    password: "Dieses Archiv hat ein Kennwort. Öffnen Sie es mit Astra Zip oder 7-Zip.",
    question: "„{name}“ ({files} Dateien, {size}) entpacken nach:\n\n{dest}\n\nJa: dorthin entpacken · Nein: anderen Ordner wählen · Abbrechen: beenden",
    pick: "Wohin sollen die Dateien entpackt werden?",
    extracting: "„{name}“ wird entpackt…",
    done: "Fertig: {files} Dateien in\n{dest}",
    warnings: "Hinweise:",
    open_folder: "Ordner öffnen?",
    failed: "Entpacken fehlgeschlagen.",
    cancel: "Abbrechen",
    files: "Dateien",
};

pub const IT: T = T {
    no_exe: "Impossibile trovare il programma stesso:",
    damaged: "Questo archivio autoestraente è danneggiato o incompleto.",
    password: "Questo archivio ha una password. Aprilo con Astra Zip o 7-Zip.",
    question: "Estrarre «{name}» ({files} file, {size}) in:\n\n{dest}\n\nSì: estrai lì · No: scegli un'altra cartella · Annulla: esci",
    pick: "Dove vuoi estrarre i file?",
    extracting: "Estrazione di «{name}»…",
    done: "Fatto: {files} file in\n{dest}",
    warnings: "Avvisi:",
    open_folder: "Aprire la cartella?",
    failed: "Impossibile estrarre.",
    cancel: "Annulla",
    files: "file",
};

pub const PT: T = T {
    no_exe: "Não foi possível encontrar o próprio programa:",
    damaged: "Este arquivo autoextraível está danificado ou incompleto.",
    password: "Este arquivo tem senha. Abra-o com o Astra Zip ou o 7-Zip.",
    question: "Extrair «{name}» ({files} arquivos, {size}) para:\n\n{dest}\n\nSim: extrair aí · Não: escolher outra pasta · Cancelar: sair",
    pick: "Onde quer extrair os arquivos?",
    extracting: "Extraindo «{name}»…",
    done: "Pronto: {files} arquivos em\n{dest}",
    warnings: "Avisos:",
    open_folder: "Abrir a pasta?",
    failed: "Não foi possível extrair.",
    cancel: "Cancelar",
    files: "arquivos",
};

/// The catalogue for a Windows primary language id.
pub fn for_primary_lang(id: u16) -> &'static T {
    match id {
        0x0A => &ES,
        0x03 => &CA,
        0x0C => &FR,
        0x07 => &DE,
        0x10 => &IT,
        0x16 => &PT,
        0x2D | 0x56 => &ES, // Basque, Galician
        _ => &EN,
    }
}

#[cfg(windows)]
pub fn current() -> &'static T {
    let langid = unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() };
    for_primary_lang(langid & 0x3FF)
}
