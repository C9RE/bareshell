<p align="center">
  <a href="https://bareshell.app"><img src="readme/hero.webp" width="100%" alt="Bareshell. WinRust without the shit."></a>
</p>

<h3 align="center">A faster, lighter desktop for Windows. Built in Rust.</h3>

<p align="center">
  An unofficial version of <a href="https://github.com/HuhDept/WinRust">WinRust</a>, based on v0.8.9, with thanks to its authors.
</p>

<p align="center">
  <a href="https://bareshell.app"><b>bareshell.app</b></a> &nbsp;&nbsp;&nbsp;
  <a href="#download">Download</a> &nbsp;&nbsp;&nbsp;
  <a href="#what-we-changed">What we changed</a> &nbsp;&nbsp;&nbsp;
  <a href="#before-you-install">Before you install</a> &nbsp;&nbsp;&nbsp;
  <a href="#thank-you-winrust">Thank you, WinRust</a>
</p>

<br>

## Download

<p align="center"><img src="readme/installer.webp" width="720" alt="The installer: Bareshell, with an Install button, a link to choose what to install and a link to try the taskbar for 15 minutes"></p>

**[Download Bareshell](https://github.com/C9RE/bareshell/releases/latest/download/Bareshell.exe)** for Windows 10 and 11, 64-bit. Run it as administrator, pick the parts you want, and press Install. Read [Before you install](#before-you-install) first.

When there is a new version, a small card tells you. Nothing installs until you say so, and you can go back to the version you had before.

<br>

## What we changed

We like WinRust. It swaps the Windows taskbar, File Explorer, search and Task Manager for small native programs. Bareshell keeps all of that and fixes the bits that annoyed us.

It was called "WinRust without the shit" until version 1.1.0. That is still what it is. If you have an older version, the update card brings you here and your settings stay.

<br>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="readme/admin-dark.svg">
    <img src="readme/admin-light.svg" width="100%" alt="The right-click menu of a program shortcut, with Run as administrator selected.">
  </picture>
</p>

### Run as administrator, on shortcuts too

WinRust 0.8.9 offers it on programs and scripts, but not on shortcuts to them. Most desktop icons are shortcuts, so now they have it as well. The fix comes from [WinRust's own newer code](https://github.com/HuhDept/WinRust/commit/ecdb785673c25033e00e9677708458d60e5130d1).

### No Disk usage in the desktop menu

It's gone from the right-click menu of the desktop and of folder backgrounds. The disk map itself is still there: open Bareshell Disk from Start.

### A shorter taskbar menu

Disk Cleaner, Safely Remove Hardware and Remove Windows junk no longer show when you right-click the taskbar. You can turn the first two back on in Bar settings. The third one belongs to purge, which is not inside.

### An installer of our own

Dark and quiet, with one button that matters. One window to install, update, go back and remove. If your antivirus takes a file halfway, that part is undone and the window tells you which file it was. The two tools that delete Windows apps and add Defender exceptions, debloat and purge, are not inside.

### Small things that save time

- A login code in a notification gets a button that copies it. The code stays out of the clipboard history.
- Drag a new screenshot from its notice straight into a chat or a folder.
- Drag a window's preview off the taskbar and drop the window where you want it.
- Panels and previews move like something with weight, and turn round the moment you change your mind.

### Nine styles

The Windows 98 and Windows 7 looks are gone.

### No second Notepad

The original can also install its own Notepad, Calculator, Registry Editor, Event Viewer, Device Manager, Disk Management and media player, which then open instead of the Windows ones. We left them out: this version is the taskbar, Start, the desktop, files, search, Settings and Task Manager. If you have them from the original, our installer gives Windows its own back.

### Settings that match your bar

The Settings window now uses the colours of the style you picked for the bar, with quieter cards and one coloured icon per page.

<p align="center"><img src="readme/settings.webp" width="720" alt="The Settings window: a sidebar with coloured icons, nine bar styles to choose from and the colours of the current one"></p>

### Our mark on the Start button

The Start button wears the Bareshell mark instead of the Windows logo, in the colour of your bar style.

### No instructions under the tray icons

The panel behind the tray arrow shows your icons and nothing else. Middle click or Ctrl+click still moves an icon to the bar.

### Windows Explorer stays out of memory

Some apps open "This PC" in Windows' own Explorer, and that Explorer stays loaded after you close the window, at about 100 MB. "This PC" now opens in Bareshell's file manager. An Explorer left without a window is closed after three quiet minutes, unless you still have something copied from it.

### Quieter when you do nothing

The bar used to look through every running program every two seconds. The part that keeps the desktop running did the same every three, and went through every open window each second. Now they wait for Windows to say something changed, with a slow check behind that in case one gets missed.

### Newer fixes, picked by hand

WinRust's authors fix a lot between releases. We take the fixes that protect your files, your administrator rights and your patience, and leave the rest for their next release.

<br>

## What you get from WinRust

<p align="center"><img src="../docs/screenshots/explorer.webp" width="100%" alt="WinRust's file manager with tabs, Quick Access, drives and a folder of project files"></p>

A tabbed file manager, a taskbar with nine styles, instant file search and a new Task Manager. The [original README](../README.md) covers every part, with their benchmarks and how to uninstall it.

<sub>Screenshot by the WinRust project.</sub>

<br>

## Build it

You need Windows x64 and Rust with the MSVC toolchain.

```powershell
git clone https://github.com/C9RE/bareshell
cd bareshell
powershell -ExecutionPolicy Bypass -File scripts\build-plugins.ps1
cargo build --release --locked -p plugin-launcher
```

The first command builds the programs, the second the installer that carries them: `target\release\plugin-launcher.exe`.

<br>

## Before you install

**It replaces parts of Windows.** Make a restore point, and try it on a spare PC or a virtual machine first.

**Your antivirus or SmartScreen may object.** Neither the original nor Bareshell is code-signed. Microsoft Defender has flagged the official download on our own PCs. It found nothing in ours when we scanned it there, but that can change.

**Coming from the original?** Run our installer over it. Your settings stay, and from then on updates come from here. They are signed with our key, and a file that doesn't match is refused.

<br>

## How we keep up

The `clean` branch is an official WinRust release with our changes on top, each in its own commit. When a new release is worth having, we move our changes onto it.

Found a problem in something listed under [What we changed](#what-we-changed)? Tell us here. Anything else is best reported to [WinRust](https://github.com/HuhDept/WinRust/issues), where everyone gets the fix.

<br>

## Thank you, WinRust

None of this exists without WinRust. It is the work of [Lemxy](https://github.com/Lemxy), HuhDept and [its contributors](../CONTRIBUTORS.md). They rebuilt the Windows shell in Rust and gave it away, and the speed is theirs. They didn't make this version and don't endorse it.

The code is under [MIT](../LICENSE-MIT) or [Apache 2.0](../LICENSE-APACHE), whichever you prefer. The WinRust authors also [refuse the use of their work for AI training by Anthropic](../ANTHROPIC-AI-TRAINING-REFUSAL.md), and that notice stays with the code here.
