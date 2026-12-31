//! Every text of the launcher, in English and Romanian. The default is the language of Windows.
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

/// (English, Română)
pub type Two = (&'static str, &'static str);

#[link(name = "kernel32")]
extern "system" {
    fn GetUserDefaultUILanguage() -> u16;
}
static RO: AtomicBool = AtomicBool::new(false);

pub fn windows_ro() -> bool {
    unsafe { GetUserDefaultUILanguage() & 0x3FF == 0x18 }
}
pub fn set_ro(ro: bool) {
    RO.store(ro, Relaxed);
}
pub fn ro() -> bool {
    RO.load(Relaxed)
}
pub fn t(x: Two) -> &'static str {
    if ro() {
        x.1
    } else {
        x.0
    }
}
/// Romanian says "de" from twenty on: 5 setări, 22 de setări.
pub fn count(n: usize, one: Two, many: Two) -> String {
    if n == 1 {
        return format!("1 {}", t(one));
    }
    let de = if ro() && n >= 20 && (n % 100 == 0 || n % 100 >= 20) { "de " } else { "" };
    format!("{n} {de}{}", t(many))
}
pub fn settings(n: usize) -> String {
    count(n, ("setting", "setare"), ("settings", "setări"))
}
pub fn changes(n: usize) -> String {
    count(n, ("change", "schimbare"), ("changes", "schimbări"))
}
/// Romanian writes a comma where English writes a point.
pub fn num(s: String) -> String {
    if ro() {
        s.replace('.', ",")
    } else {
        s
    }
}

pub const HOME: Two = ("Home", "Acasă");
pub const OPTIMIZE: Two = ("Optimize", "Optimizare");
pub const DESKTOP: Two = ("Desktop", "Desktop");
pub const DRIVERS: Two = ("Drivers", "Drivere");
pub const ISO: Two = ("Install ISO", "ISO de instalare");
pub const UNDO: Two = ("Undo", "Anulare");
pub const OTHER_LANGUAGE: Two = ("Română", "English");

pub const HOME_SUB: Two = ("Your Windows stays. You choose what changes, and you can take it all back.", "Windows-ul tău rămâne. Tu alegi ce se schimbă și poți da totul înapoi.");
pub const THIS_PC: Two = ("This PC", "Acest PC");
pub const WINDOWS: Two = ("Windows", "Windows");
pub const MEMORY: Two = ("Memory in use", "Memorie folosită");
pub const PROCESSES: Two = ("Processes", "Procese");
pub const CPU: Two = ("Processor", "Procesor");
pub const GPU: Two = ("Graphics card", "Placă video");
pub const OF: Two = ("of", "din");
pub const CHOICE_OPT: Two = ("Optimize this PC", "Optimizează acest PC");
pub const CHOICE_OPT_SUB: Two = ("Less noise and data collection. Pick a profile, look at it, then apply.", "Mai puțin zgomot și mai puține date trimise. Alegi un profil, te uiți, apoi aplici.");
pub const CHOICE_DESK: Two = ("Add the DaniOS desktop", "Adaugă desktopul DaniOS");
pub const CHOICE_DESK_SUB: Two = ("Dock, Start menu, wallpaper, volume panel and task manager.", "Dock, meniu Start, fundal, panou de volum și manager de activități.");
pub const CHOICE_ISO: Two = ("Make an install ISO", "Fă un ISO de instalare");
pub const CHOICE_ISO_SUB: Two = ("From your own Microsoft ISO, for a clean install.", "Din ISO-ul tău de la Microsoft, pentru o instalare curată.");
pub const APPLIED: Two = ("DaniOS has changes on this PC", "DaniOS are schimbări pe acest PC");
pub const APPLIED_DESK: Two = ("The DaniOS desktop is installed.", "Desktopul DaniOS este instalat.");
pub const NOT_UNDONE: Two = ("not undone", "neanulate");
pub const UNDO_ALL: Two = ("Undo everything", "Anulează tot");
pub const NOTHING_APPLIED: Two = ("Nothing from DaniOS is applied on this PC.", "Nimic de la DaniOS nu este aplicat pe acest PC.");
pub const LOADING: Two = ("Reading…", "Se citește…");
pub const NO_FOLDER: Two = ("The DaniOS files were not found. Keep DaniOS.exe in the unpacked folder, next to the optimizer folder.", "Fișierele DaniOS nu au fost găsite. Lasă DaniOS.exe în dosarul dezarhivat, lângă dosarul optimizer.");
pub const UNKNOWN: Two = ("unknown", "necunoscut");

pub const OPT_SUB: Two = ("Pick a profile. Every switch below can be changed. Security is never turned off.", "Alege un profil. Orice comutator de mai jos se poate schimba. Securitatea nu se oprește niciodată.");
pub const PROFILE_NAMES: [Two; 4] = [("Safe", "Sigur"), ("Gaming", "Jocuri"), ("Lean", "Suplu"), ("Gaming Light", "Gaming Light")];
pub const PROFILE_TEXT: [Two; 4] = [
    ("Ads, suggestions and data collection off.", "Fără reclame, sugestii și colectare de date."),
    ("Safe, plus a few settings for games.", "Sigur, plus câteva setări pentru jocuri."),
    ("Removes some apps and Windows features.", "Scoate aplicații și funcții Windows."),
    ("Removes apps and features. The lowest memory use, with the game settings.", "Scoate aplicații și funcții. Cea mai puțină memorie, cu setările de jocuri."),
];
pub const SEARCH: Two = ("Type to search the settings", "Scrie ca să cauți în setări");
pub const NO_MATCH: Two = ("No setting matches. Press Esc to clear the search.", "Nicio setare găsită. Apasă Esc ca să ștergi căutarea.");
pub const ENGLISH_ONLY: Two = ("", "Descrierile setărilor vin din optimizator și sunt în engleză.");
pub const MAY_BREAK: Two = ("May break", "Ce se poate strica");
pub const RISK_NONE: Two = ("no risk", "fără risc");
pub const RISK_LOW: Two = ("low risk", "risc mic");
pub const RISK_MEDIUM: Two = ("medium risk", "risc mediu");
pub const RESTART: Two = ("needs restart", "cere repornire");
pub const SELECTED: Two = ("Selected", "Alese");
pub const PREVIEW: Two = ("Preview", "Previzualizare");
pub const APPLY: Two = ("Apply", "Aplică");
pub fn group(g: &str) -> &str {
    let two: Two = match g {
        "apps" => ("Apps", "Aplicații"),
        "background" => ("Background", "În fundal"),
        "gaming" => ("Games", "Jocuri"),
        "interface" => ("Interface", "Interfață"),
        "lowmemory" => ("Low memory", "Memorie puțină"),
        "privacy" => ("Privacy", "Confidențialitate"),
        "storage" => ("Storage", "Stocare"),
        _ => return g,
    };
    t(two)
}

pub const CANCEL: Two = ("Cancel", "Renunță");
pub const CLOSE: Two = ("Close", "Închide");
pub const YES_APPLY: Two = ("Yes, apply", "Da, aplică");
pub const YES_UNDO: Two = ("Yes, undo", "Da, anulează");
pub const YES_REMOVE: Two = ("Yes, remove", "Da, scoate");
pub const YES_INSTALL: Two = ("Yes, install", "Da, instalează");
pub const YES_BUILD: Two = ("Yes, build", "Da, construiește");
pub const CONFIRM_APPLY: Two = ("Apply these settings?", "Aplici aceste setări?");
pub const CONFIRM_APPLY_SUB: Two = ("Windows will ask for permission. Old values are saved first, so you can undo.", "Windows îți va cere permisiunea. Valorile vechi se salvează întâi, deci poți anula.");
pub const PREVIEW_TITLE: Two = ("Preview: nothing was changed", "Previzualizare: nu s-a schimbat nimic");
pub const PREVIEW_WOULD: Two = ("would be made on this PC", "s-ar face pe acest PC");
pub const PREVIEW_NONE: Two = ("Nothing to change: this PC already has these settings.", "Nimic de schimbat: PC-ul are deja aceste setări.");
pub const PREVIEW_ADMIN: Two = ("Some Windows features can only be read with administrator rights, so they may be listed although already set.", "Unele funcții Windows se citesc doar ca administrator, deci pot apărea deși sunt deja puse.");

pub const WORKING: Two = ("Working… please wait", "Lucrează… așteaptă");
pub const DONE: Two = ("Done", "Gata");
pub const FAILED: Two = ("Finished with problems", "Terminat cu probleme");
pub const DECLINED: Two = ("You said No to Windows, so nothing was changed.", "Ai spus Nu în Windows, deci nu s-a schimbat nimic.");
pub const START_FAILED: Two = ("Could not start PowerShell", "Nu am putut porni PowerShell");
pub const CHANGED_FILES: Two = ("The DaniOS files are not the ones this launcher was made with, or one is a link, so nothing was run. Unpack the zip again.", "Fișierele DaniOS nu sunt cele cu care a fost făcut programul sau unul este o legătură, deci nu a rulat nimic. Dezarhivează din nou.");
pub const CLOSE_BUSY: Two = ("Something is still running. It goes on even if you close this window. Close anyway?", "Ceva încă rulează. Continuă chiar dacă închizi fereastra. Închizi totuși?");
pub const RESTART_NOTE: Two = ("Some changes work after a restart.", "Unele schimbări se văd după repornire.");

pub const DESK_SUB: Two = ("Installed only for your account, without administrator rights.", "Se instalează doar pentru contul tău, fără drepturi de administrator.");
pub const INSTALLED: Two = ("Installed", "Instalat");
pub const NOT_INSTALLED: Two = ("Not installed", "Neinstalat");
pub const LOOK: Two = ("Look", "Aspect");
pub const AUTOSTART: Two = ("Start with Windows", "Pornește odată cu Windows");
pub const INSTALL: Two = ("Install", "Instalează");
pub const UPDATE: Two = ("Apply these choices", "Aplică alegerile");
pub const REMOVE: Two = ("Remove the desktop", "Scoate desktopul");
pub const CONFIRM_REMOVE: Two = ("Remove the DaniOS desktop?", "Scoți desktopul DaniOS?");
pub const CONFIRM_REMOVE_SUB: Two = ("The Windows taskbar, icons and lock screen come back. Your DaniOS settings and calendar notes are kept.", "Bara de activități, iconițele și ecranul de blocare Windows revin. Setările DaniOS și notițele din calendar se păstrează.");
pub const NO_DIST: Two = ("The desktop programs are missing (the dist folder). Use the release zip, or run build.ps1.", "Lipsesc programele desktopului (dosarul dist). Folosește arhiva din Releases sau rulează build.ps1.");
pub const ELEVATED: Two = ("This window runs as administrator. Close it and open DaniOS.exe normally to change the desktop.", "Fereastra rulează ca administrator. Închide-o și deschide DaniOS.exe normal ca să schimbi desktopul.");

pub const DRV_SUB: Two = ("Drivers from Windows Update only: signed by Microsoft. Nothing else is downloaded.", "Doar drivere din Windows Update, semnate de Microsoft. Nu se descarcă altceva.");
pub const DRV_CHECK: Two = ("Check for drivers", "Caută drivere");
pub const DRV_INSTALL: Two = ("Install drivers", "Instalează driverele");
pub const DRV_ASKING: Two = ("Asking Windows Update. This can take a minute or two…", "Întreb Windows Update. Poate dura un minut, două…");
pub const DRV_HINT: Two = ("Press \"Check for drivers\" to see what this PC is missing. Checking changes nothing.", "Apasă „Caută drivere” ca să vezi ce îi lipsește PC-ului. Căutarea nu schimbă nimic.");
pub const DRV_CONFIRM: Two = ("Install the drivers Windows Update offers?", "Instalezi driverele oferite de Windows Update?");
pub const DRV_CONFIRM_SUB: Two = ("Windows will ask for permission. The screen may flicker.", "Windows îți va cere permisiunea. Ecranul poate clipi.");
pub const DRV_MAKERS: Two = ("For games, the newest graphics driver comes from the maker:", "Pentru jocuri, cel mai nou driver grafic vine de la producător:");

pub const ISO_SUB: Two = ("We ship no Windows. You give your own official Microsoft ISO and licence; a new ISO is made on your PC.", "Nu oferim Windows. Tu dai ISO-ul oficial de la Microsoft și licența ta; noul ISO se face pe PC-ul tău.");
pub const ISO_SOURCE: Two = ("Your Windows 11 ISO", "ISO-ul tău Windows 11");
pub const ISO_TARGET: Two = ("New ISO file", "Fișierul ISO nou");
pub const CHOOSE: Two = ("Choose…", "Alege…");
pub const NOT_CHOSEN: Two = ("Not chosen", "Nealeasă");
pub const EDITION: Two = ("Edition (the one your licence is for)", "Ediția (cea pentru care ai licență)");
pub const PROFILE: Two = ("Tweaks at first start", "Setări la prima pornire");
pub const ISO_CHECK: Two = ("Check first", "Verifică întâi");
pub const ISO_BUILD: Two = ("Build ISO", "Construiește ISO");
pub const ISO_NEED: Two = ("Choose both files first. The new file must not exist yet.", "Alege întâi ambele fișiere. Fișierul nou nu trebuie să existe deja.");
pub const ISO_CONFIRM: Two = ("Build the ISO now?", "Construiești ISO-ul acum?");
pub const ISO_CONFIRM_SUB: Two = ("Windows will ask for permission. It takes a while and needs about 35 GB free. Do not share the result: it contains Windows.", "Windows îți va cere permisiunea. Durează și cere cam 35 GB liberi. Nu da mai departe rezultatul: conține Windows.");
pub const ISO_PREVIEW: Two = ("Apps left out of the ISO cannot be brought back by Undo (Lean and Gaming Light). Back up your files before installing Windows.", "Aplicațiile lăsate în afara ISO-ului nu revin prin Anulare (Suplu și Gaming Light). Fă copie de siguranță înainte să instalezi Windows.");

pub const UNDO_SUB: Two = ("Every time you applied settings is kept here, with the old values.", "Fiecare aplicare de setări este păstrată aici, cu valorile vechi.");
pub const NO_RUNS: Two = ("No runs yet. When you apply settings, they appear here.", "Încă nimic. Când aplici setări, apar aici.");
pub const UNDO_ONE: Two = ("Undo this", "Anulează");
pub const ALL_UNDONE: Two = ("Undone", "Anulat");
pub const RUN_UNDONE: Two = ("undone", "anulate");
pub const RUN_FAILED: Two = ("failed", "nereușite");
pub const CONFIRM_UNDO: Two = ("Put the old values back?", "Pui înapoi valorile vechi?");
pub const CONFIRM_UNDO_SUB: Two = ("Windows will ask for permission. Removed apps may have to come from the Microsoft Store.", "Windows îți va cere permisiunea. Aplicațiile scoase pot trebui reinstalate din Microsoft Store.");
pub const CONFIRM_UNDO_DESK: Two = ("The DaniOS desktop is removed too; its settings are kept.", "Se scoate și desktopul DaniOS; setările lui se păstrează.");
pub const MEASURE: Two = ("Measure", "Măsurare");
pub const MEASURE_SUB: Two = ("Restart, wait a few minutes, close everything, then measure. Takes 30 seconds, changes nothing.", "Repornește, așteaptă câteva minute, închide tot, apoi măsoară. Durează 30 de secunde, nu schimbă nimic.");
pub const MEASURE_BEFORE: Two = ("Measure \"before\"", "Măsoară „înainte”");
pub const MEASURE_AFTER: Two = ("Measure \"after\"", "Măsoară „după”");
pub const MEASURING: Two = ("Measuring for 30 seconds. Please do not use the PC…", "Măsor 30 de secunde. Nu folosi PC-ul…");
pub const BEFORE: Two = ("Before", "Înainte");
pub const AFTER: Two = ("After", "După");
pub const METRICS: [(&str, Two); 6] = [
    ("ramInUseMB", ("Memory in use (MB)", "Memorie folosită (MB)")),
    ("processes", ("Processes", "Procese")),
    ("threads", ("Threads", "Fire de execuție")),
    ("servicesRunning", ("Running services", "Servicii pornite")),
    ("diskUsedGB", ("System drive used (GB)", "Ocupat pe discul de sistem (GB)")),
    ("idleCpuPercent", ("CPU while idle (%)", "Procesor în repaus (%)")),
];

pub const FEWEST: Two = ("Fewest changes", "Cele mai puține schimbări");
pub const WEAK: Two = ("For weak PCs and gaming", "Pentru PC-uri slabe și jocuri");
pub const MEDIUM_SWITCH: Two = ("Medium risk: switch off what you do not want", "Risc mediu: oprește ce nu vrei");
pub const RESTORE_ON: Two = ("System Protection is on: Windows can make a restore point first (at most one a day).", "Protecția sistemului e pornită: Windows poate face întâi un punct de restaurare (cel mult unul pe zi).");
pub const RESTORE_OFF: Two = ("System Protection is off, so there will be no Windows restore point. DaniOS Undo works either way.", "Protecția sistemului e oprită, deci nu va exista punct de restaurare Windows. Anularea din DaniOS merge oricum.");
pub const RESTORE_UNKNOWN: Two = ("Could not see whether System Protection is on. DaniOS Undo works either way.", "Nu pot vedea dacă Protecția sistemului e pornită. Anularea din DaniOS merge oricum.");
pub const RESTORE_OPEN: Two = ("Open System Protection", "Deschide Protecția sistemului");
pub const CHECKING: Two = ("Checking that the changes are in place…", "Verific dacă schimbările sunt puse…");
pub const CHECKED: Two = ("Checked: changes in place", "Verificat: schimbări puse");
pub const CHECK_FEATURES: Two = ("The rest are Windows features, which can only be checked as administrator.", "Restul sunt funcții Windows, care se pot verifica doar ca administrator.");
pub const CHECK_MISSING: Two = ("Some are not in place. Look at the lines above; you can undo.", "Unele nu sunt puse. Vezi rândurile de mai sus; poți anula.");
pub const CHECK_NONE: Two = ("No new run was saved: nothing was changed.", "Nu s-a salvat nicio aplicare nouă: nu s-a schimbat nimic.");

pub const LOOK_NAMES: [Two; 3] = [("Basic", "Basic"), ("Simple", "Simplu"), ("Fancy", "Șmecher")];
pub const LOOK_TEXT: [Two; 3] = [
    ("Normal Windows, plus our wallpaper and a clear taskbar.", "Windows normal, plus fundalul nostru și bara transparentă."),
    ("Our dock and Start menu, a still picture, little memory.", "Dockul și meniul Start ale noastre, imagine fixă, memorie puțină."),
    ("The full desktop with a live wallpaper and effects.", "Desktopul complet, cu fundal animat și efecte."),
];
pub const TASK_MANAGER: Two = ("Our task manager", "Managerul nostru de activități");
pub const CHOICE_MISSING: Two = ("This copy of DaniOS cannot switch the look or the task manager yet.", "Această copie DaniOS nu poate schimba încă aspectul sau managerul de activități.");
pub const ISO_DEV: Two = ("This launcher was built without the desktop programs, so it cannot check them and will not make an ISO with the desktop. Build with build.ps1 or use the release zip.", "Programul a fost construit fără desktop, deci nu îl poate verifica și nu face ISO cu desktop. Construiește cu build.ps1 sau folosește arhiva din Releases.");
pub const BROWSER: Two = ("Browser", "Browser");
pub const BROWSER_SUB: Two = ("Install another browser from its maker.", "Instalează alt browser, de la producătorul lui.");
pub const APPS_LIST: Two = ("Apps that will be removed", "Aplicații care vor fi scoase");
pub const APPS_NOTE: Two = ("Undo tries to bring them back. If it cannot, install them from the Microsoft Store.", "La anulare se încearcă readucerea lor. Dacă nu merge, le instalezi din Microsoft Store.");
pub const NONE_MEDIUM: Two = ("No medium risk settings and no apps to remove.", "Nicio setare cu risc mediu și nicio aplicație de scos.");
pub const TAG_REMOVES: Two = ("removes an app", "scoate o aplicație");
pub const UNDO_THESE: Two = ("Undo these changes", "Anulează schimbările");
pub const ALSO_EDGE: Two = ("Then remove Microsoft Edge", "Apoi scoate Microsoft Edge");
pub const BROWSER_CONFIRM: Two = ("Install this browser?", "Instalezi acest browser?");
pub const BROWSER_CONFIRM_SUB: Two = ("Windows will ask for permission. It is downloaded from its maker with winget. Undo does not cover this; you remove it in Windows Settings.", "Windows îți va cere permisiunea. Se descarcă de la producător cu winget. Anularea nu acoperă asta; îl scoți din Setările Windows.");
pub const BROWSER_EDGE_NOTE: Two = ("Edge is removed only if Windows allows it here. WebView2 stays. You can get Edge back from microsoft.com/edge.", "Edge se scoate doar dacă Windows permite aici. WebView2 rămâne. Poți reinstala Edge de pe microsoft.com/edge.");
pub const EDGE_STAYS: Two = ("The browser is there. Edge stays: Windows does not allow removing it here.", "Browserul e instalat. Edge rămâne: Windows nu permite scoaterea lui aici.");
pub const START_NORMALLY: Two = ("Please start DaniOS normally", "Pornește DaniOS normal");
pub const START_NORMALLY_SUB: Two = ("It asks for permission by itself when it needs it. Close this window and open DaniOS.exe without \"Run as administrator\". Nothing was run.", "Cere singur permisiunea când are nevoie. Închide fereastra și deschide DaniOS.exe fără „Executare ca administrator”. Nu a rulat nimic.");
pub const ELEVATED_ALWAYS: Two = ("On this account every program runs as administrator, so the launcher does not install, change or remove the desktop.", "Pe acest cont toate programele rulează ca administrator, așa că programul nu instalează, nu schimbă și nu scoate desktopul.");
pub const VARIABLE_REFUSED: Two = ("Nothing was run as administrator: a setting on this PC would load other code into it. Remove this environment variable, sign out and in, then try again:", "Nu a rulat nimic ca administrator: o setare de pe PC ar încărca alt cod în el. Șterge această variabilă de mediu, ieși din cont și intră iar, apoi încearcă din nou:");
