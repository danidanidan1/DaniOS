# DaniOS

Română | **[English](README.md)**

**Ajustări reversibile și un desktop propriu pentru un Windows 11 obișnuit, cu licență.**
Protecția rămâne pornită. Fiecare ajustare spune ce face și ce poate strica.

DaniOS **nu este un sistem de operare** și nu conține fișiere Windows. Sunt scripturi PowerShell
și câteva programe mici în Rust, pe care le rulezi peste Windows-ul tău.

> **Proiect la început, prima versiune.** Nu a fost testat pe multe calculatoare. Încearcă-l întâi
> într-o mașină virtuală și fă o copie a fișierelor tale.

![Desktopul DaniOS: valuri în mișcare, ceas, carduri și dock](docs/images/desktop.png)

## Trei moduri de folosire

| | Ce primești | De unde începi |
| --- | --- | --- |
| **1. Doar optimizatorul** | Mai puține reclame și mai puține date trimise, pe calculatorul pe care îl ai deja. Nu se instalează altceva. | [docs/optimizer.md](docs/optimizer.md) |
| **2. Optimizator + desktop** | Cele de mai sus, plus fundal animat, dock, meniu Start, panou de volum și manager de activități | [docs/desktop.md](docs/desktop.md) |
| **3. ISO propriu** | Un script transformă ISO-ul oficial Microsoft, descărcat de **tine**, într-un ISO de instalare DaniOS | [docs/iso.md](docs/iso.md) |

Desktopul merge și singur, fără optimizator. **Nu trebuie să scrii comenzi:** `DaniOS.exe` din arhivă e o aplicație
mică pentru toate, în română și engleză ([docs/launcher.md](docs/launcher.md)).

![Aplicația DaniOS: profiluri, browser și fiecare setare cu butonul ei](docs/images/launcher-optimize-ro.png)

Documentația din `docs` este în engleză.

## Ce promitem

1. **Reversibil.** Optimizatorul salvează valoarea veche a fiecărei setări înainte s-o schimbe, iar
   anularea o pune la loc exact cum era (inclusiv „valoarea nu exista”). Excepțiile sunt la
   [Cum anulezi](#cum-anulezi).
2. **Protecția rămâne pornită.** Defender, SmartScreen, UAC, Windows Update, firewall-ul,
   semnarea driverelor, protecțiile procesorului și izolarea nucleului (VBS/HVCI) nu sunt oprite
   niciodată. Optimizatorul refuză o ajustare care încearcă asta
   ([forbidden.json](optimizer/forbidden.json)).
3. **Fără efect placebo.** Fără „network throttling index”, fără mituri despre temporizatoare sau
   `bcdedit`, fără oprirea fișierului de paginare, fără dezactivarea în masă a serviciilor. Nicio
   cifră de FPS pe care n-a măsurat-o nimeni.
4. **Întâi previzualizare.** `-List` și `-WhatIf` îți arată totul înainte să se schimbe ceva.
5. **Jocurile și anti-cheat-ul rămân neatinse.** Nu se injectează nimic în ele. (Desktopul,
   opțional, urmărește tasta Windows; vezi
   [ce face](SECURITY.md#what-the-desktop-does-on-your-pc).)

## Comparație

| | Windows 11 simplu | [Atlas](https://atlasos.net/) | DaniOS |
| --- | --- | --- | --- |
| Ce este | Windows așa cum îl livrează Microsoft | Un pachet aplicat peste Windows 11 de Atlas Manager | Scripturi și un desktop opțional |
| Unde se pune | - | Pe o [instalare curată](https://atlasos.net/docs/install/requirements/) | Pe un PC deja instalat sau pe ISO-ul tău |
| Ediții | Toate | Nu Home, LTSC sau Server | Windows 11 x64; încă netestat pe fiecare ediție |
| Cum îl scoți | - | [Reinstalezi Windows](https://atlasos.net/docs/faq/reverting/); unele alegeri se schimbă din dosarul lui | `-Undo`, cu excepțiile de mai jos |
| Defender, actualizări, protecții | Setările Microsoft | Defender rămâne implicit; setările acestea le [alegi](https://github.com/Atlas-OS/Atlas) la instalare | Nu sunt oprite; nu există nici opțiunea |
| Cât schimbă | Nimic | Mai mult decât DaniOS | Mai puțin, intenționat |
| Desktop propriu | Nu | Schimbă setările implicite ale interfeței | Opțional, al lui |
| Maturitate | - | Proiect stabilit, cu documentație și comunitate | Nou |
| Licență | Comercială | GPL-3.0 | MIT |

Verificat pe site-ul și depozitul oficial Atlas la 31 decembrie 2026; lucrurile se pot schimba,
așa că citește și la ei. Atlas este un proiect bun. Dacă vrei schimbări mai adânci și nu te
deranjează reinstalarea, uită-te la el. DaniOS e pentru cine vrea să rămână aproape de Windows-ul
normal și să poată da înapoi.

### Cifre măsurate

Nu afirmăm nimic până nu măsurăm, cu [optimizer/measure.ps1](optimizer/measure.ps1).

| Windows 11 curat (build 26200) în mașină virtuală, 6 GB RAM, 8 procesoare | Înainte | După Lean | După Gaming Light |
| --- | --- | --- | --- |
| Memorie folosită, la 4 minute după pornire | 2,26 GB | 2,06 GB | **1,95 GB** |
| Procese pornite | 120 | 114 | **83** |
| Timp de pornire | 59 s | 47 s | **35 s** |
| Procesor folosit în repaus | 5 % | 6 % | 5 % |

Fiecare cifră e media a două reporniri, fără internet și fără desktopul nostru. Două reporniri diferă cu până la
0,1 GB. Procesorul nu e mai liber decât înainte, iar Windows folosește mai multă memorie pe un PC care are mai multă.

Pe un PC virtual cu **4 GB RAM** și 4 procesoare, instalat dintr-un ISO DaniOS, Gaming Light **împreună cu** desktopul
nostru (Simplu) a folosit **2,01 GB** (media a două reporniri, cu Windows Update activ în fundal).

Nu te aștepta la mai multe FPS doar din ajustări.

### Trei aspecte, pe care le schimbi oricând

| Aspect | Ce primești | Memoria folosită de noi* |
| --- | --- | --- |
| **Basic** | Windows normal, cu fundalul nostru și bara transparentă | 2 MB |
| **Simplu** | Dockul, meniul Start și cardurile noastre pe o imagine fixă, fără animații | 23 MB |
| **Șmecher** | La fel, dar cu fundal viu și efecte | 39 MB |

*Memoria privată a tuturor programelor noastre, măsurată în mașina virtuală de mai sus. Un PC cu cel mult 4 GB de
memorie sau fără driver video pornește cu Simplu. Cât ești într-un joc pe tot ecranul nu se desenează nimic.

## Pornire rapidă

Descarcă arhiva zip de la secțiunea **Releases** a depozitului, verific-o cu fișierul `.sha256`
de lângă ea (`Get-FileHash`), și dezarhiveaz-o. Apoi pornește `DaniOS.exe` sau folosește PowerShell în acel dosar:

```powershell
# întâi te uiți: nu schimbă nimic
powershell -ExecutionPolicy Bypass -File .\optimizer\DaniOS.ps1 -List
powershell -ExecutionPolicy Bypass -File .\optimizer\DaniOS.ps1 -Apply -Profile Safe -WhatIf

# aplici (PowerShell „ca administrator”)
powershell -ExecutionPolicy Bypass -File .\optimizer\DaniOS.ps1 -Apply -Profile Safe

# desktopul, dacă îl vrei (PowerShell normal, fără administrator)
powershell -ExecutionPolicy Bypass -File .\install.ps1 -Look simple      # sau basic, fancy
```

Toate ajustările: [optimizer/TWEAKS.md](optimizer/TWEAKS.md) (în engleză). Profiluri: **Safe** (reclame, sugestii, date trimise), **Gaming** (Safe plus câteva setări pentru
jocuri), **Lean** (scoate și unele aplicații și funcții), **Gaming Light** (`-Profile Lite`: pentru PC-uri slabe, tot ce e mai sus plus mai puțin în fundal). Detalii:
[docs/optimizer.md](docs/optimizer.md).

Programele **nu sunt semnate digital**, așa că SmartScreen te poate avertiza. Nu opri
SmartScreen; verifică SHA-256 sau compilează din surse (mai jos).

## Cum anulezi

```powershell
# optimizatorul (ca administrator): ultima rulare sau toate
powershell -ExecutionPolicy Bypass -File .\optimizer\DaniOS.ps1 -Undo last
powershell -ExecutionPolicy Bypass -File .\optimizer\DaniOS.ps1 -Undo all

# desktopul
powershell -ExecutionPolicy Bypass -File .\uninstall.ps1
```

Dacă te grăbești: rulează `back-to-normal\Back to normal Windows.bat`.

**Ce nu poate fi adus complet înapoi:**
- **Aplicațiile scoase** (profilurile Lean și Gaming Light). Anularea încearcă să le înregistreze din nou; dacă nu
  reușește, le instalezi din Microsoft Store. Datele ținute doar în acea aplicație se pot pierde.
- **Aplicațiile lăsate pe dinafară din ISO-ul tău.** Nu au fost instalate niciodată; le iei din
  Store.
- **Fișierele temporare** șterse de Storage Sense după ce îl pornești.
- Ce ai schimbat **tu** din fereastra de setări a desktopului (mod întunecat, programe la pornire).

## Limite cunoscute

- Încă netestat pe multe calculatoare. Desktopul apare **doar pe monitorul principal**.
- Desktopul se bazează pe un comportament nedocumentat al Windows-ului; o actualizare îl poate
  strica.
- Programele vorbesc română și engleză; optimizatorul doar engleză.
- Mai multe (în engleză): [docs/desktop.md](docs/desktop.md#known-limits),
  [docs/faq.md](docs/faq.md).

## Compilare din surse

Îți trebuie [Rust](https://rustup.rs); Visual Studio nu e necesar.

```powershell
rustup toolchain install stable-x86_64-pc-windows-gnu
powershell -ExecutionPolicy Bypass -File .\build.ps1     # rezultatele ajung în dist\
```

## Ajută și tu

Sarcini mici și reale pentru începători: [docs/good-first-issues.md](docs/good-first-issues.md).
Cum adaugi o ajustare, cum compilezi și testezi: [CONTRIBUTING.md](CONTRIBUTING.md). O problemă de
securitate se raportează în privat: [SECURITY.md](SECURITY.md). Schimbări:
[CHANGELOG.md](CHANGELOG.md). Cum se leagă părțile: [docs/architecture.md](docs/architecture.md).

## Licență

MIT, vezi [LICENSE](LICENSE). Făcut cu ajutorul inteligenței artificiale.

DaniOS **nu este afiliat, aprobat sau susținut de Microsoft** și nici de proiectul Atlas. Windows
este marcă a Microsoft. Îți trebuie propria licență Windows; DaniOS nu activează și nu ocolește
nimic.
