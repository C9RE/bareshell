<p align="center">
  <a href="https://bareshell.app"><img src="docs/readme/hero.webp" width="100%" alt="Bareshell. WinRust without the shit."></a>
</p>

<h3 align="center">A faster, lighter desktop for Windows. Built in Rust.</h3>

<p align="center">
  <a href="https://github.com/C9RE/bareshell/releases/latest/download/Bareshell.exe"><b>Download</b></a> &nbsp;&nbsp;&nbsp;
  <a href="https://bareshell.app">bareshell.app</a> &nbsp;&nbsp;&nbsp;
  <a href="https://github.com/C9RE/bareshell/releases">What's new</a> &nbsp;&nbsp;&nbsp;
  <a href="https://github.com/C9RE/bareshell/issues/new/choose">Report a problem</a>
</p>

<br>

Bareshell swaps the Windows taskbar, Start, desktop, File Explorer, search, Settings and Task Manager for small native programs. It is built on [WinRust](https://github.com/HuhDept/WinRust), with the bits that annoyed us fixed or taken out.

<br>

<p align="center"><img src="docs/readme/installer.webp" width="760" alt="The installer: Bareshell, with an Install button, a link to choose what to install and a link to try the taskbar for 15 minutes"></p>

## Install

1. [Download Bareshell.exe](https://github.com/C9RE/bareshell/releases/latest/download/Bareshell.exe). It is for Windows 10 and 11, 64-bit.
2. Make a restore point. Bareshell replaces parts of Windows, so try it on a spare PC first if you can.
3. Run it as administrator and press **Install**, or choose the parts you want.

Bareshell is not code-signed, so SmartScreen or your antivirus may object. When we scan a release with Microsoft Defender before it goes out, it finds nothing, but that can change.

A small card tells you when there is a new version. Nothing installs until you say so, and you can go back to the one you had. To remove Bareshell, run the same file again.

<br>

## What you get

| | |
|---|---|
| **Taskbar and Start** | Nine styles, window previews you can drag, tray icons, media and battery. |
| **Files** | Tabs, Quick Access, ZIP, RAR and TAR, and renaming many files at once with a preview. |
| **Search** | Finds files by name as you type. |
| **Settings** | Matches the style of your bar and works with the keyboard. |
| **Task Manager** | Processes, performance, startup programs and services. |

<p align="center"><img src="docs/readme/settings.webp" width="760" alt="The Settings window: a sidebar with coloured icons, nine bar styles to choose from and the colours of the current one"></p>

<p align="center"><img src="docs/readme/files.webp" width="49%" alt="The file manager with a tab, Quick Access, two drives and a folder"> <img src="docs/readme/tasks.webp" width="49%" alt="Task Manager showing processor use over the last minute"></p>

<br>

## What we changed

**Taken out**
- The tools that delete Windows apps and add Defender exceptions.
- The second Notepad, Calculator, Registry Editor and Device Manager. Windows has its own.
- Disk usage in the desktop menu, the junk cleaners in the taskbar menu, and the Windows 98 and Windows 7 styles.

**Put in**
- Run as administrator on shortcuts, not only on programs.
- A Copy button on notifications with a login code. The code stays out of the clipboard history.
- Drag a new screenshot from its notice straight into a chat or a folder.
- Our own installer, with updates signed by our own key.

**Made quieter**
- The bar no longer looks through every running program every two seconds. It waits for Windows to say something changed.
- Windows Explorer doesn't stay in memory after an app opens "This PC".

New fixes from WinRust are picked one by one. Anything that would make Bareshell slower or heavier stays out.

<br>

## Build it

You need Windows x64 and Rust with the MSVC toolchain.

```powershell
git clone https://github.com/C9RE/bareshell
cd bareshell
powershell -ExecutionPolicy Bypass -File scripts\build-plugins.ps1
cargo build --release --locked -p plugin-launcher
```

The installer lands in `target\release\plugin-launcher.exe`. [CONTRIBUTING](CONTRIBUTING.md) has the rest.

<br>

## Thank you, WinRust

None of this exists without WinRust. It is the work of [Lemxy](https://github.com/Lemxy), HuhDept and [its contributors](CONTRIBUTORS.md). They rebuilt the Windows shell in Rust and gave it away, and the speed is theirs. They didn't make this version and don't endorse it. The Files and Task Manager pictures above are theirs too.

The code is under [MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE), whichever you prefer. The WinRust authors also [refuse the use of their work for AI training by Anthropic](ANTHROPIC-AI-TRAINING-REFUSAL.md), and that notice stays with the code here.
