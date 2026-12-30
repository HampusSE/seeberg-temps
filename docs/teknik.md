# Varifrån kommer temperaturerna?

[Programmet](../README.md) · [Bildguide](bilder.md) · [Installation](../installer/README.md) · [Bygg och testa](build.md)

Om en komponent saknar temperatur kan du välja **Anslut sensor** eller trycka på **F1**. Under **Sensorkällor** står det vad appen har kunnat läsa. Med **F5** söker du igen och återupptar mätningen.

| Komponent | Källa | Vad som kan saknas |
| --- | --- | --- |
| Processor | [PawnIO](https://pawnio.eu/) med en signerad AMD- eller Intel-modul. AMD Tctl är processorns styrtemperatur. Intel Package gäller processorpaketet. | Alla modeller och drivrutinsversioner ger inte ett värde. Behåll Windows säkerhetsskydd aktiverade. |
| Grafikkort | [WDDM via D3DKMT](https://learn.microsoft.com/en-us/windows-hardware/drivers/ddi/d3dkmthk/ne-d3dkmthk-_kmtqueryadapterinfotype) | Grafikdrivrutinen behöver rapportera temperaturen. |
| SSD och hårddisk | [Windows lagringsgränssnitt](https://learn.microsoft.com/en-us/windows/win32/api/winioctl/ns-winioctl-storage_temperature_data_descriptor), [NVMe SMART](https://learn.microsoft.com/en-us/windows/win32/api/nvme/ns-nvme-nvme_health_info_log) och [ATA SMART](https://learn.microsoft.com/en-us/windows-hardware/drivers/ddi/ntddstor/ni-ntddstor-ioctl_storage_predict_failure) | USB, RAID och lagringsstyrenheter kan dölja värden. En numrerad extragivare är en separat mätpunkt på samma disk. |
| Moderkort, minne och kärnor | HWiNFO, LibreHardwareMonitor eller OpenHardwareMonitor | Programmet behöver vara igång och dela just de värdena. |

## CPU-stöd med och utan installation

**Med Setup** väljer du **CPU-temperatur** för att installera hjälptjänsten och vid behov [PawnIO 2.2.0](https://github.com/namazso/PawnIO.Setup/releases/tag/2.2.0). Setup kräver Windows 10 version 1809 eller senare, eller Windows 11, på en x64-dator. Installationsfilen innehåller allt som behövs. Du kan köra den igen för att ändra valet.

När direkt åtkomst saknas frågar Temps tjänsten **Seeberg Temps CPU** efter temperaturen. Tjänsten startar vid behov och stannar efter 20 sekunder utan förfrågningar. Den delar ett mätvärde eller en felkod med tidsstämpel. Den tar inte emot valfria kommandon, filer eller registeradresser. [Drivrutinens behörigheter](https://github.com/namazso/PawnIO/blob/2.2.0/PawnIO/PawnIO.inf.in) lämnas orörda.

**Den portabla appen** kan använda ett redan installerat CPU-stöd. Ett annat alternativ är att öppna HWiNFO64 med sensorerna aktiva och slå på *Shared Memory Support*. Låt HWiNFO vara öppet och tryck på **F5** i Temps. Här beskriver HWiNFO [gränssnittet](https://www.hwinfo.com/forum/threads/shared-memory-interface-v2-extension-to-support-utf-8-strings.8462/) och [tidsgränsen i gratisversionen](https://www.hwinfo.com/forum/threads/streamdeck-sensors-no-longer-displaying.10105/). HWiNFO-värden äldre än 20 sekunder avvisas.

Windows ger ingen universell aktuell CPU-temperatur via [Win32_TemperatureProbe](https://learn.microsoft.com/en-us/windows/win32/cimwin32prov/win32-temperatureprobe). En allmän temperaturzon kan avse något annat. Saknade mätningar lämnar därför en lucka i kurvan.

## Hur ofta mäter Temps?

- Vanligtvis varannan sekund. I verktygsfältet kan du välja 1, 2 eller 5 sekunder.
- När fönstret är minimerat går det 10 sekunder mellan mätningarna. Lagring kontrolleras normalt var tionde sekund även i den vanliga vyn.
- Kurvan visar en eller fem minuter. **Lägst** och **Högst** gäller sedan start eller senaste nollställning.

[Historiken](../src/model.rs) finns bara i minnet. Temps sparar ingen mätlogg på disk och skickar ingen telemetri. Programmet ändrar inga fläktkurvor eller strömgränser.

## Kortkommandon

| Tangent | Funktion |
| --- | --- |
| G | Växla mellan graf och kompakt läge |
| P | Fäst eller lossa det kompakta fönstret |
| Blanksteg | Pausa eller återuppta |
| R | Nollställ historik, lägsta och högsta värde |
| ↑ ↓, Home, End, Page Up, Page Down | Välj mätpunkt |
| F1, Esc | Visa eller stäng hjälpen om sensorer |
| F5 | Sök efter sensorer på nytt |
