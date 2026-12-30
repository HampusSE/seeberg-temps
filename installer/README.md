# Seeberg Temps Setup

Kör `scripts/setup.ps1` från en vanlig PowerShell-session med [projektets byggverktyg](../docs/build.md). Resultatet består av två fristående filer. **Seeberg Temps Setup.exe** innehåller hela installationen. **Seeberg Temps.exe** är den portabla appen.

## Bygg från kontrollerade filer

Första bygget hämtar [PawnIO Setup 2.2.0](https://github.com/namazso/PawnIO.Setup/releases/tag/2.2.0) och [WiX Toolset 3.14.1](https://github.com/wixtoolset/wix3/releases/tag/wix3141rtm) till Cargos byggmapp. Skriptet kontrollerar båda filernas SHA-256 och kontrollerar även PawnIO-filens Windows-signatur och signerarens certifikatavtryck. WiX är enbart ett byggverktyg. För lokala indata och en redan fylld Cargo-cache kan du köra

```powershell
$env:CARGO_NET_OFFLINE = 'true'
.\scripts\setup.ps1 -PawnSetup .\indata\PawnIO_setup.exe -WixArchive .\indata\wix314-binaries.zip
```

Bygget skapar ett x64-paket med [Windows Installer](https://learn.microsoft.com/en-us/windows/win32/msi/serviceinstall-table) och kontrollerar det med WiX. [Verifieringsskriptet](../scripts/verify-msi.ps1) läser MSI-tabellerna, granskar funktioner och tjänstebehörigheter, packar upp kabinettet och jämför alla fyra filer med originalen. Därefter körs tester med båda inbäddade installationsfilerna. Byte av indata efter kontroll, förkortade filer, felaktig signatur eller felaktiga kontrollsummor stoppar användning av filerna.

Vid en ny version ändrar du versionsnumret i `Cargo.toml`, uppdaterar `Cargo.lock` och anger ett nytt unikt ProductCode i [product-code.txt](product-code.txt). Behåll UpgradeCode och komponenternas GUID. MSI får en egen paketidentitet vid varje bygge. Hela Setup-filens SHA-256 kan därför skilja sig mellan två byggen av samma källkod. Filerna som byggs här saknar Seebergs egen kodsignatur. För distribution behöver en eventuell signering av app och tjänst ske före paketeringen och signering av Setup sist.

## Vad installationen gör

1. Setup visar valet av CPU-stöd utan att begära högre behörighet. Efter klick på **Installera** eller **Verkställ** begär den behörighet för en av två fasta åtgärder. Ingen sökväg eller installationsfil tas emot från kommandoraden.
2. Installationsprocessen kontrollerar Windows-version, befintliga installationer, programmappen och eventuella namnkonflikter. Den lägger de valda filerna i en egen tillfällig mapp under Program Files. Den kontrollerar innehåll och [Windows-signatur](https://learn.microsoft.com/en-us/windows/win32/api/wintrust/nf-wintrust-winverifytrust) för PawnIO utan nedladdning. Den håller filerna skrivskyddade under körningen.
3. Om CPU-stöd är valt och ingen installerad PawnIO hittas körs leverantörens oförändrade installationsprogram med `-install -silent`. Appens MSI installeras sedan med antingen `Temps` eller `Temps,Cpu`. Windows Installer hanterar programfiler, genväg, avinstallation och hjälptjänst. Om MSI-steget misslyckas efter installation av PawnIO finns PawnIO kvar. Ett nytt försök återanvänder den.
4. Vid vanlig slutförd installation med CPU-stöd provar Setup att hämta ett verkligt mätvärde via tjänsten. Saknat värde och omstart är separata resultat. Datorn startas aldrig om av Setup.

Tjänsten `SeebergTempsCpu` körs som LocalSystem och [startas på begäran](https://learn.microsoft.com/en-us/windows/win32/msi/serviceinstall-table). [Behörigheterna](https://learn.microsoft.com/en-us/windows/win32/msi/msilockpermissionsex-table) låter en interaktiv inloggning fråga efter status och begära start. Skrivskyddat [delat minne](https://learn.microsoft.com/en-us/windows/win32/memory/file-mapping-security-and-access-rights) publicerar högst ett värde åt gången. En signal begär ny avläsning. Ingen extern kod eller modul skickas till tjänsten. [PawnIO-modulerna](../third-party/pawnio/README.md) är inbäddade och låsta till sina respektive kontrollsummor. För AMD följer avkodningen av Tctl temperaturfältet och de två varianterna av förskjutning i [k10temp](https://github.com/torvalds/linux/blob/master/drivers/hwmon/k10temp.c). För Intel krävs ett giltigt paketvärde och en rapporterad temperaturgräns.

## Prov inför distribution

De automatiska testerna aktiverar ingen installation. En provkörning av verklig UAC, Windows Installer, drivrutin och tjänst kräver en separat godkänd testmiljö. Följande är förväntade resultat.

| Prov | Förväntat resultat |
| --- | --- |
| Avbryt i första fönstret eller neka UAC | Ingen installationsåtgärd startar. |
| Installera utan CPU-stöd | Appen finns i Start-menyn. Ingen ny drivrutin eller tjänst tillkommer. |
| Lägg till CPU-stöd genom att öppna Setup igen | Hjälptjänsten installeras. En befintlig PawnIO återanvänds. |
| Starta från ett vanligt användarkonto | Temperaturen visas när processorn och drivrutinen stöds. Ingen ny UAC-fråga krävs. |
| Stäng alla läsare | Tjänsten går till stoppat läge efter cirka 20 sekunder. Nästa begäran startar den igen. |
| Jämför på fysisk AMD- och Intel-hårdvara | Jämför samma mätpunkt med ett referensverktyg vid samma belastning och tidpunkt. En virtuell dator kan sakna CPU-sensorn helt. |
| Ta bort CPU-stöd eller avinstallera Temps | Tjänsten tas bort. Den delade PawnIO-installationen lämnas kvar. |
