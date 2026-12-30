# Seeberg Temps

**Svenska** · [English](README.en.md)

Hur varm blev processorn när du startade spelet? Med Seeberg Temps kan du följa temperaturen på processorn, grafikkortet och diskarna i Windows. Välj en komponent för att se den senaste minuten eller de senaste fem.

**[Hämta för Windows x64](https://github.com/HampusSE/seeberg-temps/releases/latest/download/Seeberg-Temps-Setup-x64.exe)** · [Portabel version (ZIP)](https://github.com/HampusSE/seeberg-temps/releases/latest/download/Seeberg-Temps-x64.zip) · [Se alla vyer](docs/bilder.md)

**Nu visar processorn 51,2 °C. För 24 sekunder sedan var den uppe i 76,5 °C.** För pekaren över kurvan för att se när toppen kom. Mätvärdena i exemplet är simulerade.

<a href="docs/bilder.md"><picture><source media="(prefers-reduced-motion: reduce)" srcset="docs/demo.png"><img width="100%" src="docs/demo.webp" alt="Pekaren visar toppen på 76,5 °C. Vyn växlar sedan till fem minuter och vidare till grafikkortet."></picture></a>

## Vill du se CPU-temperaturen?

Setup kräver Windows 10 (version 1809 eller senare) eller Windows 11 på en x64-dator. Öppna **Seeberg-Temps-Setup-x64.exe**, låt **CPU-temperatur** vara markerat och välj **Installera**. Windows ber om administratörsbehörighet. [Installationsprogrammet](docs/setup.png) innehåller en hjälptjänst och den signerade drivrutinen [PawnIO](https://github.com/namazso/PawnIO.Setup/releases/tag/2.2.0). Finns PawnIO redan används den installationen.

Efteråt provar Temps att läsa av processorn. På en processor som stöds behövs inget annat sensorprogram. Hjälptjänsten stängs efter 20 sekunder utan förfrågningar.

Vill du först se vad datorn redan rapporterar? Packa upp den portabla versionen och öppna **Seeberg Temps.exe**. Den installerar ingenting. Båda versionerna kräver Windows x64. Seebergs egna filer saknar kodsignatur, så Windows kan visa okänd utgivare.

## Följ temperaturen medan du spelar

Tryck **G** för att växla till det lilla fönstret och **P** för att fästa det överst. Tryck **G** igen för att gå tillbaka till kurvan.

[![Kompakt läge visar tre temperaturer i ett fönster som kan ligga överst. G växlar vy och P fäster fönstret.](docs/compact.sv.png)](docs/compact.png)

**R** nollställer kurvorna och de lägsta och högsta värdena. Du kan till exempel trycka på **R** precis innan du startar ett spel och sedan läsa av **Högst** när du är klar. Historiken finns bara i minnet.

## Om en temperatur saknas

Tryck **F1** för att se [vilka sensorer som går att ansluta](docs/sources.png). **F5** söker igen. Vad du kan läsa av beror på komponenten och drivrutinen. En tom avläsning betyder att Temps saknar ett värde.

Avinstallerar du Seeberg Temps försvinner även hjälptjänsten. PawnIO finns kvar eftersom andra program kan använda den. Du kan ta bort den separat i Windows.

[Sensorkällor](docs/teknik.md) · [Bygg med Rust](docs/build.md) · [Kontrollsummor](https://github.com/HampusSE/seeberg-temps/releases/latest/download/SHA256SUMS.txt) · [Rapportera problem](SECURITY.md) · [MIT-licens](LICENSE) · [Tredjepartslicenser](THIRD-PARTY.txt)
