# Build Seeberg Temps

[Readme](../README.en.md) · [Svenska](../README.md) · [Screenshots](screenshots.md)

Use a regular PowerShell session on x64 Windows. You need the stable Rust MSVC toolchain (`x86_64-pc-windows-msvc`, Rust 1.90 or later), rustfmt, Clippy, Visual Studio Build Tools with C++ support and the Windows SDK. Run these commands from the repository root.

```powershell
.\scripts\check.ps1
.\scripts\build.ps1
```

The build writes `dist\Seeberg Temps.exe` and prints its SHA-256 hash. Use `-Destination` to choose another folder. The executable links the C runtime statically.

For a quicker check, run `.\scripts\check.ps1 -Quick`. Both modes use the lockfile, check formatting, run Clippy with warnings treated as errors and run tests on one thread.

The full check also opens hidden Win32 windows and samples the sensors available on this PC for just over a minute. It covers missing readings, shared memory, AMD and Intel decoding, drive formats, the history buffer and the helper protocol. A passing test does not guarantee a reading from a particular CPU.

## Build the offline installer

```powershell
.\scripts\setup.ps1
```

This creates both `dist\Seeberg Temps.exe` and `dist\Seeberg Temps Setup.exe`. Setup embeds the MSI and the original [PawnIO Setup 2.2.0](https://github.com/namazso/PawnIO.Setup/releases/tag/2.2.0). The script checks the pinned downloads, the PawnIO signature, the MSI contents and service permissions, then runs tests with the embedded files. No install or elevation takes place during the build.

To use local copies, pass `-PawnSetup .\inputs\PawnIO_setup.exe -WixArchive .\inputs\wix314-binaries.zip`. See the [installer notes and test plan](../installer/README.md) for the version, product code, upgrade and removal checks. Windows Installer assigns a new package identity on each build, so two Setup files can have different hashes.

## Package the downloads

After building Setup, run `.\scripts\package.ps1`. The script checks the embedded product version and original filename of both files. It writes the following files to an empty `dist\release` folder.

- `Seeberg-Temps-x64.zip` with the portable app, quick start, [MIT license](../LICENSE) and [third-party notices](../THIRD-PARTY.txt), including the [PawnIO module sources](../third-party/pawnio/README.md)
- `Seeberg-Temps-Setup-x64.exe` with the offline installer
- `SHA256SUMS.txt` with the hash of each download

Use `-SourceFolder` for a custom build folder and `-Destination` for a fresh output folder. The scripts do not sign or publish the files.

## Before distributing a build

Test Setup in a disposable Windows environment with and without CPU support. Check UAC cancellation, installation, upgrades, removal and reuse of an existing PawnIO installation. On compatible physical AMD and Intel machines, compare the same sensor under the same load and check that the helper stops after 20 seconds of inactivity.

If you submit a change, include a short reproduction and the checks you ran. Replace personal information with sample data in screenshots and logs. See [how to report a security issue](../SECURITY.md).
