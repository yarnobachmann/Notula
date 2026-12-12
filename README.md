# Notula

Windows-programma (Rust) voor lokale opname, transcriptie en conceptnotulen van vergaderingen. Er neemt geen bot deel aan het gesprek: Notula neemt je microfoon en de Windows-uitvoer gelijktijdig op, elk op een eigen spoor. Audio en tekst blijven op je pc.

## Voor gebruikers

1. Start `Notula.exe`. Er is geen Python, .NET of andere voorinstallatie nodig.
2. Ontbreekt er iets, dan opent Notula op **Instellingen**. Klik **Alles installeren** (ongeveer 3 GB op een lege pc; daarna werkt alles offline).
3. Kies bij **Opname** je microfoon en pc-geluid en klik de grote knop. Gebruik bij voorkeur een headset.
4. **Stop en verwerk** maakt de definitieve transcriptie en, als Notulen is geïnstalleerd, de conceptnotulen.
5. Met **Toevoegen aan Startmenu** (onderaan Instellingen) komt Notula in het Startmenu.

`Notula.exe` is niet digitaal ondertekend. Windows SmartScreen kan daarom bij de eerste start waarschuwen: kies *Meer informatie → Toch uitvoeren*.

### Wat Notula installeert

| Onderdeel | Waarvoor | Bron |
|---|---|---|
| Visual C++-runtime | de onderstaande programma's starten | Microsoft |
| Silero spraakdetectie (bij whisper.cpp) | geen verzonnen zinnen bij ruis | Hugging Face |
| whisper.cpp en een model (Tiny, Small, Large v3 Turbo, Large v3) | spraak naar tekst | GitHub, Hugging Face |
| NVIDIA-versnelling (optioneel) | sneller transcriberen | GitHub |
| sherpa-onnx, Pyannote, TitaNet | sprekers groeperen | GitHub |
| FFmpeg | mp3, mp4 en andere formaten openen | GitHub |
| llama.cpp en Qwen 3 4B | conceptnotulen | GitHub, Hugging Face |

Alles staat in `%LOCALAPPDATA%\Notula\models`.

## Functies

- Live meelezen tijdens de opname, per blok van 10 seconden.
- Bestanden verwerken: sleep audio of video in het venster of gebruik **Ctrl+O**.
- Nederlands, Engels, automatisch, of vertalen naar Engels.
- Sprekers groeperen en namen bevestigen. Met bewaarde audio kun je fragmenten terugluisteren; bij video zie je het bijbehorende beeld.
- Notulen met letterlijke citaten. Klik op een citaat om naar die regel te springen.
- **Bibliotheek** met eerdere vergaderingen uit `Documenten\Notula-opnames`.
- Export naar Markdown, tekst, SRT, WebVTT, JSON en HTML.

Ruwe audio wordt na verwerking verwijderd tenzij **Audio bewaren** aan staat. Bij een fout blijft de audio bewaard.

Conceptnotulen zijn een concept: controleer elk punt aan de hand van het citaat. Neem alleen op met toestemming van de deelnemers.

## Ontwikkelen

```bat
start.bat
cargo test
target\release\Notula.exe --startup-check
target\release\Notula.exe --capture-check 3
target\release\Notula.exe --transcribe opname.wav
```

`start.bat` bouwt met `cargo` (Rust met de MSVC-toolchain) en kopieert het resultaat naar `dist\Notula.exe`; dat ene bestand kun je delen.

| Map | Inhoud |
|---|---|
| `src/audio.rs` | WASAPI-opname |
| `src/engine/` | installatie, whisper.cpp, sherpa-onnx, llama.cpp, verwerkingswachtrij |
| `src/model.rs` | transcript, notulen, export |
| `src/ui/` | interface (egui) |

De vorige versie (C# in `app/`, Python in `meeting_assistant/`, `start-csharp.bat`) staat er nog, maar wordt niet meer gebruikt.

## Licentie

[MIT](LICENSE). De motoren en modellen die Notula downloadt, hebben hun eigen licenties.
