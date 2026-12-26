<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="readme/hero-dark.svg">
    <img src="readme/hero-light.svg" width="100%" alt="WinRust without the shit. A desktop right-click menu closes up as its Disk usage entry disappears.">
  </picture>
</p>

<h3 align="center">The Windows shell rebuilt in Rust, with a few things put right.</h3>

<p align="center">
  An unofficial fork of <a href="https://github.com/HuhDept/WinRust">WinRust</a>, based on v0.8.9.
</p>

<p align="center">
  <a href="#download">Download</a> &nbsp;&nbsp;&nbsp;
  <a href="#what-we-changed">What we changed</a> &nbsp;&nbsp;&nbsp;
  <a href="#build-it">Build it</a> &nbsp;&nbsp;&nbsp;
  <a href="#before-you-install">Before you install</a> &nbsp;&nbsp;&nbsp;
  <a href="#credit-where-its-due">Credit</a>
</p>

<br>

## Download

<p align="center"><img src="readme/installer.webp" width="720" alt="The installer: WinRust without the shit, with an Install button, a link to choose what to install and a link to try the taskbar for 15 minutes"></p>

**[Download WinRust.exe](https://github.com/C9RE/winrust-without-the-shit/releases/latest/download/WinRust.exe)** for Windows 10 and 11, 64-bit. Run it as administrator, pick the parts you want, and press Install. Read [Before you install](#before-you-install) first.

When there is a new version, a small card tells you. Nothing installs until you say so, and you can go back to the version you had before.

<br>

## What we changed

We like WinRust. It swaps the Windows taskbar, File Explorer, search and Task Manager for small native programs. This fork keeps all of that and fixes the bits that annoyed us.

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

It's gone from the right-click menu of the desktop and of folder backgrounds. The disk map itself is still there: open WinRust Disk from Start.

### A shorter taskbar menu

Disk Cleaner, Safely Remove Hardware and Remove Windows junk no longer show when you right-click the taskbar. You can turn the first two back on in Bar settings. The third one belongs to purge, which is not inside.

### An installer of our own

One window to install, update, go back and remove. If your antivirus takes a file halfway, that part is undone and the window tells you which file it was. The two tools that delete Windows apps and add Defender exceptions, debloat and purge, are not inside.

### No second Notepad

The original can also install its own Notepad, Calculator, Registry Editor, Event Viewer, Device Manager, Disk Management and media player, which then open instead of the Windows ones. We left them out: this version is the taskbar, Start, the desktop, files, search, Settings and Task Manager. If you have them from the original, our installer gives Windows its own back.

### Settings that match your bar

The Settings window now uses the colours of the style you picked for the bar, with quieter cards and one coloured icon per page.

<p align="center"><img src="readme/settings.webp" width="720" alt="The Settings window: a sidebar with coloured icons, eleven bar styles to choose from and the colours of the current one"></p>

### No instructions under the tray icons

The panel behind the tray arrow shows your icons and nothing else. Middle click or Ctrl+click still moves an icon to the bar.

### Windows Explorer stays out of memory

Some apps open "This PC" in Windows' own Explorer, and that Explorer stays loaded after you close the window, at about 100 MB. "This PC" now opens in WinRust's file manager. An Explorer left without a window is closed after three quiet minutes, unless you still have something copied from it.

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
git clone https://github.com/C9RE/winrust-without-the-shit
cd winrust-without-the-shit
powershell -ExecutionPolicy Bypass -File scripts\build-plugins.ps1
cargo build --release --locked -p plugin-launcher
```

The first command builds the programs, the second the installer that carries them: `target\release\plugin-launcher.exe`.

<br>

## Before you install

**It replaces parts of Windows.** Make a restore point, and try it on a spare PC or a virtual machine first.

**Your antivirus or SmartScreen may object.** Neither the original nor this fork is code-signed. Microsoft Defender has flagged the official download on our own PCs. It found nothing in ours when we scanned it there, but that can change.

**Coming from the original?** Run our installer over it. Your settings stay, and from then on updates come from here. They are signed with our key, and a file that doesn't match is refused.

<br>

## How we keep up

The `clean` branch is an official WinRust release with our changes on top, each in its own commit. When a new release is worth having, we move our changes onto it.

Found a problem in something listed under [What we changed](#what-we-changed)? Tell us here. Anything else is best reported to [WinRust](https://github.com/HuhDept/WinRust/issues), where everyone gets the fix.

<br>

## Credit where it's due

WinRust is the work of [Lemxy](https://github.com/Lemxy), HuhDept and [its contributors](../CONTRIBUTORS.md). They didn't make this fork and don't endorse it. If you like what you see, [give the original a star](https://github.com/HuhDept/WinRust).

The code is under [MIT](../LICENSE-MIT) or [Apache 2.0](../LICENSE-APACHE), whichever you prefer. The WinRust authors also [refuse the use of their work for AI training by Anthropic](../ANTHROPIC-AI-TRAINING-REFUSAL.md), and that notice stays with the code here.
