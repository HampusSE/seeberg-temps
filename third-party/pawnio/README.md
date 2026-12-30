# Temperaturmoduler

Oförändrade moduler från [PawnIO.Modules 0.2.12](https://github.com/namazso/PawnIO.Modules/releases/tag/0.2.12), licensierade under LGPL 2.1 eller senare. Full licenstext finns i COPYING. Upphovsrätten till respektive modul hör till författarna som anges i källfilerna. Modulerna tillhandahålls utan garanti.

Arkivet `release_0_2_12.zip` verifierades mot GitHubs SHA-256 `09698897ce19b92f1043a2e322cfcf0b1fe823e0b576971b178a65244fb0af9d`. Programmet bäddar in två signerade .bin-filer. Motsvarande källkod och inkluderade filer finns här. Den här katalogen innehåller ingen drivrutin. Seeberg Temps använder bara modulernas temperaturfunktioner. I [installationsprogrammet](https://github.com/namazso/PawnIO.Setup/releases/tag/2.2.0) för PawnIO ingår drivrutinen. Seeberg Temps Setup bäddar separat in det programmet i oförändrat skick och erbjuder valfri installation tillsammans med en hjälptjänst.

Så bygger du om källfilerna med Pawn-kompilatorn från [samma utgåva](https://github.com/namazso/PawnIO.Modules/tree/0.2.12/_pawn), i den här katalogen.

```sh
pawncc AMDFamily17.p -iinclude -C64 '-;+' '-(+' -p
pawncc IntelMSR.p -iinclude -C64 '-;+' '-(+' -p
```

Signering sker separat hos PawnIO. För att länka om appen med andra signerade versioner kan du byta ut .bin-filerna, uppdatera SHA-256 i `src/sensor/reader.rs` och köra `./scripts/setup.ps1` i rotkatalogen. Rätten att ändra biblioteken och felsöka sådana ändringar begränsas inte. Se [byggstegen](https://github.com/namazso/PawnIO.Modules/blob/0.2.12/.github/workflows/ci.yml).
