# Seeberg Temps

[Svenska](README.md) · **English**

How hot did your CPU get when you launched the game? Seeberg Temps tracks your CPU, GPU and drive temperatures on Windows. Pick a component to see the last minute or the last five.

**[Download for Windows x64](https://github.com/HampusSE/seeberg-temps/releases/latest/download/Seeberg-Temps-Setup-x64.exe)** · [Portable version (ZIP)](https://github.com/HampusSE/seeberg-temps/releases/latest/download/Seeberg-Temps-x64.zip) · [See the walkthrough](docs/screenshots.md)

**The CPU reads 51.2 °C now. It hit 76.5 °C just 24 seconds ago.** Hover over the graph to find the peak. The readings in this example are simulated.

<a href="docs/screenshots.md"><picture><source media="(prefers-reduced-motion: reduce)" srcset="docs/demo.png"><img width="100%" src="docs/demo.webp" alt="The pointer shows a peak of 76.5 °C. The view switches to five minutes and then to the GPU."></picture></a>

## Want CPU temperatures?

Setup runs on x64 PCs with Windows 10 (version 1809 or later) or Windows 11. The interface is in Swedish. Open **Seeberg-Temps-Setup-x64.exe**, leave **CPU-temperatur** checked and click **Installera**. Windows will ask for administrator permission. [Setup](docs/setup.png) includes a small helper service and the signed [PawnIO driver](https://github.com/namazso/PawnIO.Setup/releases/tag/2.2.0). It reuses an existing PawnIO installation.

Setup then checks for a reading. On supported CPUs you don’t need a separate monitoring app. The helper stops after 20 seconds without a request.

Want to see what your PC already reports? Extract the portable ZIP and open **Seeberg Temps.exe**. It doesn’t install anything. Both versions require x64 Windows. Windows may show an unknown publisher because Seeberg’s own files aren’t code-signed.

## Keep an eye on temperatures while you play

Press **G** for compact view and **P** to keep it on top. Press **G** again to return to the graph.

[![Compact view shows three readings. G switches views and P pins the window.](docs/compact.en.png)](docs/compact.png)

Press **R** before you launch a game to reset the graphs and the minimum and maximum readings. Check the **Högst** column afterwards to see the highest temperature each sensor reported. History stays in memory.

## Missing a reading?

Press **F1** to check [sensor sources](docs/sources.png). **F5** scans again. Available readings depend on the component and its driver. A blank reading means Temps couldn’t get a value.

Uninstalling Seeberg Temps removes the helper service. PawnIO stays installed because other apps may use it. You can uninstall it separately in Windows.

[Sensor sources (Swedish)](docs/teknik.md) · [Build with Rust](docs/build.md) · [Checksums](https://github.com/HampusSE/seeberg-temps/releases/latest/download/SHA256SUMS.txt) · [Report a problem](SECURITY.md) · [MIT license](LICENSE) · [Third-party notices](THIRD-PARTY.txt)
