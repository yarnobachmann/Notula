# Live Teams vergaderassistent: ontwerp

## Doel

Een Windows-desktopprogramma dat tijdens een Teams-vergadering de microfoon van de gebruiker en het afgespeelde pc-geluid tegelijk vastlegt. Het toont een live transcriptie, bewaart beide bronnen apart en levert na afloop een volledige transcriptie en conceptnotulen.

## Gebruiker en succescriteria

De gebruiker wil tijdens een Teams-overleg kunnen deelnemen zonder zelf aantekeningen te hoeven maken. De app is geslaagd wanneer hij met één startknop de gekozen microfoon en pc-audio opneemt, lokale Whisper-modellen gebruikt, voortgang en tekst in een gewone Windows-GUI toont, en na afloop een volledige transcriptie plus bewerkbare/exporteerbare notulen oplevert.

## Omvang

- Een lokale Windows-GUI, geen browserinterface.
- Selectie en zichtbare test van een microfoon en Windows WASAPI loopback-uitvoer.
- Gelijktijdige opname naar afzonderlijke audiobestanden/sporen, zodat de eigen stem en het Teams-geluid onderscheidbaar blijven.
- Live transcriptieregels, herkenbaar gelabeld als **Jij (microfoon)** en **Vergadering (pc-geluid)**.
- Een eindverwerking van beide volledige sporen met het gekozen Whisper-model. Resultaten worden op tijd samengevoegd en houden het bronlabel. Exact overlappende, identieke herkenningen mogen als echo-dubbeling worden samengevouwen; verschillende tekst blijft zichtbaar.
- Na afloop een transcriptie, gestructureerde conceptnotulen (samenvatting, besluiten, acties met eigenaar/deadline als ze expliciet in het gesprek genoemd zijn), zichtbare fouten en export naar TXT/Markdown.
- Bestaande lokale audio- en videobestanden kunnen in batches worden getranscribeerd met bestandsnaam als bronlabel. De UI kan Nederlands, Engels, automatische taaldetectie of Whisper-vertaling naar Engels instellen. Transcripties kunnen worden geëxporteerd naar Markdown, TXT, SRT, WebVTT, JSON en HTML.
- Opnemen en transcriberen gebeurt lokaal; geen audiobestanden of transcripttekst worden zonder expliciete opt-in naar Microsoft of een andere cloud gestuurd.
- Een optionele vergaderlink kan handmatig in Chrome worden geopend. De app joint niet automatisch en voegt geen bot toe; eventuele deelname is een actie van de gebruiker in Teams.
- Optionele sprekerherkenning uit het zichtbare Teams-venster: combineer Windows UI Automation-toegankelijkheidsinformatie (sprekerindicator en tegelnaam) met audio-activiteit. Dit vereist geen bot of organisatierechten; de gebruiker neemt zelf deel aan Teams. Toon een naam alleen als indicator, naam en audio op elkaar aansluiten; anders toon **Onbekende deelnemer**. Teams op Chrome is best effort en moet apart getest worden; bij een verborgen/inactieve browsertab kan de toegankelijkheidsboom ontbreken. Er worden standaard geen screenshots opgeslagen.
- De app voert geen joinactie uit en triggert geen Teams-meetingintegratie.
- Een Microsoft Teams-koppeling is een latere, losstaande optie. Work IQ kan live transcripties mét namen aanbieden onder voorwaarden: Teams is al aan het transcriberen, de organisator staat AI toe, Work IQ is in de tenant toegestaan en de app handelt namens een aangemelde gebruiker met Entra-machtigingen. De tenantinstelling gaat volgens de Microsoft-documentatie op 14 november 2026 in. Na afloop kan Graph sprekerstoeschrijving leveren als de beheerder Graph-toegang en attributie aanzet.

## Grenzen en risico's

- WASAPI loopback legt alle audio van de gekozen Windows-uitvoer vast, niet alleen Teams. De GUI toont de gekozen uitvoer duidelijk.
- Een headset wordt aanbevolen. Bij luidsprekers kan Teams-geluid ook opnieuw via de microfoon worden opgenomen; softwarematige echoverwijdering is niet gegarandeerd.
- Teams past zijn UI regelmatig aan. UI Automation/OCR-herkenning kan daardoor stoppen of verkeerde namen lezen; toon herkenningsstatus/confidence en val terug op neutrale labels.
- De twee audiobronnen identificeren alleen **Jij** en **Vergadering**. Individuele externe personen worden gekoppeld via Teams' zichtbare sprekerindicator; zonder betrouwbare UI/indicator blijven zij **Onbekende deelnemer**.
- Live transcriptie verschijnt in batches en kan worden herzien door de eindverwerking.
- De conceptnotulen markeren afspraken/acties alleen wanneer de tekst daarvoor aanwijzingen bevat; controle door de gebruiker blijft nodig.
- Een echt Teams-botaccount dat als deelnemer inbelt is buiten scope: Microsoft beschrijft raw-media-bots als gespecialiseerde .NET/Windows Server-integratie met aanzienlijke infrastructuurvereisten.
- Tussentijdse audio blijft lokaal bewaard tot de volledige transcriptie en notulen klaar zijn. Daarna is **opname bewaren** een expliciete optie; standaard kan de gebruiker bronaudio verwijderen en alleen tekst bewaren. Bij afsluiten/crash blijft een onafgeronde sessie herstelbaar.

## Technische richting

- Native Windows Forms-GUI, gebouwd met de aanwezige .NET Framework-compiler en Windows Forms; geen webview of externe GUI-package.
- Windows WASAPI via ingebouwde COM-interfaces voor de geselecteerde microfoon en render-loopback; sla beide bronnen apart op als WAV.
- De eerste versie gebruikt neutrale labels `Jij (microfoon)` en `Vergadering (pc-geluid)`. Teams UI Automation/vision om een zichtbare sprekernaam te koppelen is nog niet geïmplementeerd; namen worden niet geraden.
- Een lokaal Python-workerproces gebruikt de al geïnstalleerde faster-whisper- of openai-whisper-engine en caches. Live segmenten komen in batches van 10 seconden; Stop maakt twee volledige WAV-sporen en start een eindpass.
- De eerste notulenversie maakt een extractief concept met voorzichtige herkenning van besluiten/acties. Lokale Qwen-generatie kan later opt-in worden toegevoegd zodra compatibiliteit en runtime op deze pc zijn bevestigd. Er is geen externe API-fallback.
- De Windows-app start direct vanuit `start.bat`. Audio, transcriptie en notulen blijven op dit apparaat.
- De huidige Flask-webinterface wordt vervangen door de Windows-app; `app.py` wordt een lokale transcriptie-worker.

## Gevonden referentieprojecten

- [`TalkTrack`](https://github.com/ObscureAintSecure/TalkTrack): MIT-gelicentieerde Windows-desktopapp met PyQt6, microfoon- en meetingcapture, lokale Faster Whisper, optionele pyannote-diarisatie, handmatig hernoemen van sprekers en notulen/actiepunten. Referentie voor de desktopworkflow en Windows-capture; gebruik geen externe samenvattingsprovider.
- [`meeting-audio-recorder`](https://github.com/zimba7768/meeting-audio-recorder): MIT, Python en WASAPI; neemt microfoon en meetingaudio op en voegt transcripties samen, maar noemt deelnemers alleen **You/Others** en noemt samenvattingen als toekomstig werk.
- [`meet-speaker-detector`](https://github.com/bidheyakthapa/meet-speaker-detector): Windows UIA + WASAPI-concept dat bij Teams' actieve-sprekerindicator de aangrenzende naam probeert te lezen. Dit toont aan dat lokale naamkoppeling zonder bot technisch mogelijk is. Het project is klein en heeft geen zichtbare licentieverklaring; gebruik als ontwerp-/testreferentie, niet als code om over te nemen totdat hergebruik is toegestaan.

## Open configuratie voor implementatie

Lokale capture is de standaard. De Teams-koppeling blijft opt-in en kan alleen worden geïmplementeerd nadat blijkt dat Work IQ/Graph beschikbaar is voor het account en de tenant. Als die toegang ontbreekt, blijft het programma volledig bruikbaar met bronlabels en eventueel neutrale sprekerlabels; het claimt geen identiteit.
